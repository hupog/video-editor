use reqwest::Client;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;
use thiserror::Error;

const CONNECT_LIMIT: Duration = Duration::from_secs(15);
const SILENCE_LIMIT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug)]
pub struct RemoteFile<'a> {
    pub url: &'a str,
    pub name: &'a str,
    pub bytes: u64,
    pub sha256: &'a str,
}

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("the server could not be reached")]
    Network(#[from] reqwest::Error),
    #[error("the file could not be written")]
    Disk(#[from] std::io::Error),
    #[error("the downloaded file is not the expected one")]
    Damaged,
    #[error("the download was cancelled")]
    Cancelled,
}

fn hex(digest: &[u8]) -> String {
    digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn is_expected(path: &Path, file: &RemoteFile<'_>) -> std::io::Result<bool> {
    if !path.is_file() || path.metadata()?.len() != file.bytes {
        return Ok(false);
    }
    let mut content = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let count = content.read(&mut buffer)?;
        if count == 0 {
            return Ok(hex(&hasher.finalize()) == file.sha256);
        }
        hasher.update(&buffer[..count]);
    }
}

pub fn download(
    file: &RemoteFile<'_>,
    folder: &Path,
    keep_going: impl Fn(u64) -> bool,
) -> Result<PathBuf, DownloadError> {
    std::fs::create_dir_all(folder)?;
    let target = folder.join(file.name);
    if is_expected(&target, file)? {
        return Ok(target);
    }
    let partial = NamedTempFile::new_in(folder)?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(fetch(file, &partial, keep_going))?;
    partial.persist(&target).map_err(|error| error.error)?;
    Ok(target)
}

async fn fetch(
    file: &RemoteFile<'_>,
    mut partial: &NamedTempFile,
    keep_going: impl Fn(u64) -> bool,
) -> Result<(), DownloadError> {
    let client = Client::builder()
        .connect_timeout(CONNECT_LIMIT)
        .read_timeout(SILENCE_LIMIT)
        .build()?;
    let mut response = client.get(file.url).send().await?.error_for_status()?;
    let mut hasher = Sha256::new();
    let mut done = 0;
    while let Some(part) = response.chunk().await? {
        done += part.len() as u64;
        if done > file.bytes {
            return Err(DownloadError::Damaged);
        }
        partial.write_all(&part)?;
        hasher.update(&part);
        if !keep_going(done) {
            return Err(DownloadError::Cancelled);
        }
    }
    partial.as_file().sync_all()?;
    if hex(&hasher.finalize()) == file.sha256 {
        Ok(())
    } else {
        Err(DownloadError::Damaged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use tempfile::TempDir;

    const HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn serve_once() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 1024]).unwrap();
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello")
                .unwrap();
        });
        format!("http://{address}/file")
    }

    const fn file<'a>(url: &'a str, sha256: &'a str) -> RemoteFile<'a> {
        RemoteFile {
            url,
            name: "model.bin",
            bytes: 5,
            sha256,
        }
    }

    fn is_empty(folder: &TempDir) -> bool {
        folder.path().read_dir().unwrap().next().is_none()
    }

    #[test]
    fn a_complete_file_is_kept_and_not_downloaded_again() {
        let folder = TempDir::new().unwrap();
        let path = download(&file(&serve_once(), HELLO), folder.path(), |_| true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"hello");
        let again = download(&file("http://127.0.0.1:1", HELLO), folder.path(), |_| true);
        assert_eq!(again.unwrap(), path);
    }

    #[test]
    fn a_different_or_cancelled_file_leaves_nothing_behind() {
        let folder = TempDir::new().unwrap();
        let other = "0".repeat(64);
        let damaged = download(&file(&serve_once(), &other), folder.path(), |_| true);
        assert!(matches!(damaged, Err(DownloadError::Damaged)));
        let cancelled = download(&file(&serve_once(), HELLO), folder.path(), |_| false);
        assert!(matches!(cancelled, Err(DownloadError::Cancelled)));
        assert!(is_empty(&folder));
    }
}
