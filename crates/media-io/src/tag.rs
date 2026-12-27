use std::fs::{File, OpenOptions};
use std::io::{Read, Result, Seek, SeekFrom, Write};
use std::path::Path;

const LARGEST_INDEX: u64 = 512 << 20;
const WRITTEN: &[u8; 10] = b"hev1\0\0\0\0\0\0";
const PLAYED_BY_APPLE: &[u8; 4] = b"hvc1";

fn index(file: &mut File) -> Result<Option<(u64, u64)>> {
    let whole = file.metadata()?.len();
    let mut at = 0;
    while at + 16 <= whole {
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0_u8; 16];
        file.read_exact(&mut head)?;
        let [a, b, c, d, kind @ .., _, _, _, _, _, _, _, _] = head;
        let short = u64::from(u32::from_be_bytes([a, b, c, d]));
        let long = head[8..]
            .iter()
            .fold(0, |sum, byte| sum << 8 | u64::from(*byte));
        let size = match short {
            0 => whole - at,
            1 => long,
            size => size,
        };
        if &kind == b"moov" {
            return Ok(Some((at, size.min(whole - at))));
        }
        at = at.saturating_add(size.max(8));
    }
    Ok(None)
}

pub(crate) fn opened_index(path: &Path) -> Result<Option<(File, u64, Vec<u8>)>> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let Some((start, size)) = index(&mut file)?.filter(|(_, size)| *size <= LARGEST_INDEX) else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(start))?;
    let mut content = Vec::new();
    Read::by_ref(&mut file)
        .take(size)
        .read_to_end(&mut content)?;
    Ok(Some((file, start, content)))
}

pub(crate) fn play_on_apple(path: &Path) -> Result<()> {
    let Some((mut file, start, content)) = opened_index(path)? else {
        return Ok(());
    };
    let found = content
        .windows(WRITTEN.len())
        .position(|window| window == WRITTEN);
    if let Some(found) = found {
        file.seek(SeekFrom::Start(start + found as u64))?;
        file.write_all(PLAYED_BY_APPLE)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(content: &[u8]) -> Vec<u8> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.mp4");
        std::fs::write(&path, content).unwrap();
        play_on_apple(&path).unwrap();
        std::fs::read(&path).unwrap()
    }

    #[test]
    fn only_the_name_of_the_codec_in_the_index_changes() {
        let mut file = b"\0\0\0\x10ftypmp42\0\0\0\0\0\0\0\x1amdat".to_vec();
        file.extend(WRITTEN);
        file.extend([7; 8]);
        file.extend(b"\0\0\0\x1amoovabcdefgh");
        file.extend(WRITTEN);
        let changed = written(&file);
        assert_eq!(changed.len(), file.len());
        let different: Vec<_> = (0..file.len())
            .filter(|index| file[*index] != changed[*index])
            .collect();
        assert_eq!(different, [59, 60]);
        assert_eq!(&changed[58..62], PLAYED_BY_APPLE);
        for broken in [&b""[..], b"\0\0\0\x01mdat", &[255; 40], &[0; 40]] {
            assert_eq!(written(broken), broken);
        }
    }
}
