use crate::format::{EXTENSIONS, extension, file_stem};
use crate::{CONNECT_LIMIT, SILENCE_LIMIT, commons, hex, openverse};
use async_trait::async_trait;
use domain::{MediaKind, WebError, WebItem, WebLibrary, WebPage, WebQuery, WebSource};
use reqwest::header::CONTENT_TYPE;
use reqwest::redirect::Policy;
use reqwest::{Client, Response, StatusCode, Url};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;
use tokio::sync::Semaphore;

const COMMONS: &str = "https://commons.wikimedia.org/w/api.php";
const OPENVERSE: &str = "https://api.openverse.org/v1/";
const PICTURE_HOSTS: [&str; 3] = [
    "thumb.wikimedia.org",
    "upload.wikimedia.org",
    "api.openverse.org",
];
const ANSWER_LIMIT: Duration = Duration::from_secs(20);
const DOWNLOAD_LIMIT: Duration = Duration::from_mins(30);
const BUSY_PAUSES: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
];
const MOST_REDIRECTS: usize = 5;
const MEGABYTE: u64 = 1 << 20;
const ANSWER_BYTES: u64 = 8 * MEGABYTE;
const PICTURE_BYTES: u64 = 3 * MEGABYTE;
const HEAD: usize = 16;

pub struct Library {
    client: Result<Client, reqwest::Error>,
    commons: String,
    openverse: String,
    pauses: Vec<Duration>,
    is_local: bool,
    pictures: Semaphore,
}

fn is_public(url: &Url) -> bool {
    url.scheme() == "https"
        && url.domain().is_some_and(|name| {
            let last = name.rsplit_once('.').map(|(_, last)| last);
            last.is_some_and(|last| last != "local")
        })
}

fn failed(error: &reqwest::Error) -> WebError {
    match error.status() {
        Some(StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE) => WebError::Busy,
        Some(status) => WebError::Unexpected(status.to_string()),
        None if error.is_redirect() => WebError::Unexpected("a redirection".into()),
        None => WebError::Offline,
    }
}

const fn most_bytes(kind: MediaKind) -> u64 {
    match kind {
        MediaKind::Image => 60 * MEGABYTE,
        MediaKind::Audio => 200 * MEGABYTE,
        MediaKind::Video => 1024 * MEGABYTE,
    }
}

fn has_kind(response: &Response, kind: MediaKind) -> bool {
    let Some(name) = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|name| name.to_str().ok())
    else {
        return true;
    };
    let family = match kind {
        MediaKind::Image => "image/",
        MediaKind::Audio => "audio/",
        MediaKind::Video => "video/",
    };
    name.starts_with(family)
        || name.starts_with("application/octet-stream")
        || (kind != MediaKind::Image && name.starts_with("application/ogg"))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "only a progress bar uses the value"
)]
fn share(done: u64, total: Option<u64>) -> f32 {
    total
        .filter(|total| *total > 0)
        .map_or(0.0, |total| (done as f32 / total as f32).min(1.0))
}

impl Library {
    pub fn new(user_agent: &str) -> Self {
        Self::build(user_agent, COMMONS, OPENVERSE, &BUSY_PAUSES, false)
    }

    fn build(
        user_agent: &str,
        commons: &str,
        openverse: &str,
        pauses: &[Duration],
        is_local: bool,
    ) -> Self {
        let redirects = Policy::custom(move |attempt| {
            if attempt.previous().len() > MOST_REDIRECTS || !(is_local || is_public(attempt.url()))
            {
                attempt.error("the redirection is not allowed")
            } else {
                attempt.follow()
            }
        });
        Self {
            client: Client::builder()
                .user_agent(user_agent)
                .connect_timeout(CONNECT_LIMIT)
                .read_timeout(SILENCE_LIMIT)
                .redirect(redirects)
                .build(),
            commons: commons.into(),
            openverse: openverse.into(),
            pauses: pauses.to_vec(),
            is_local,
            pictures: Semaphore::new(2),
        }
    }

    async fn open(&self, url: Url, limit: Duration) -> Result<Response, WebError> {
        if !(self.is_local || is_public(&url)) {
            return Err(WebError::Unexpected("the address is not allowed".into()));
        }
        let client = self.client.as_ref().map_err(failed)?;
        let request = client.get(url).timeout(limit).send();
        let answer = request.await.and_then(Response::error_for_status);
        answer.map_err(|error| failed(&error))
    }

    async fn read(&self, url: Url, most: u64) -> Result<Vec<u8>, WebError> {
        let mut response = self.open(url, ANSWER_LIMIT).await?;
        let mut content = Vec::new();
        while let Some(part) = response.chunk().await.map_err(|error| failed(&error))? {
            if (content.len() + part.len()) as u64 > most {
                return Err(WebError::TooLarge);
            }
            content.extend_from_slice(&part);
        }
        Ok(content)
    }

    async fn ask(&self, query: &WebQuery) -> Result<WebPage, WebError> {
        let url = match query.source {
            WebSource::Commons => Some(commons::address(&parse(&self.commons)?, query)),
            WebSource::Openverse => openverse::address(&parse(&self.openverse)?, query),
        };
        let Some(url) = url else {
            return Ok(WebPage::default());
        };
        let content = self.read(url, ANSWER_BYTES).await?;
        let answer = serde_json::from_slice(&content)
            .map_err(|_| WebError::Unexpected("the answer is not readable".into()))?;
        match query.source {
            WebSource::Commons => commons::read(&answer, query.kind),
            WebSource::Openverse => openverse::read(&answer, query.kind),
        }
    }

    fn can_show(&self, address: &str) -> bool {
        self.is_local
            || Url::parse(address).is_ok_and(|url| {
                url.domain()
                    .is_some_and(|name| PICTURE_HOSTS.contains(&name))
            })
    }
}

fn parse(address: &str) -> Result<Url, WebError> {
    Url::parse(address).map_err(|_| WebError::Unexpected("the address is not valid".into()))
}

#[async_trait]
impl WebLibrary for Library {
    async fn search(&self, query: &WebQuery) -> Result<WebPage, WebError> {
        let mut answer = self.ask(query).await;
        if query.source == WebSource::Commons {
            for pause in &self.pauses {
                if !matches!(answer, Err(WebError::Busy)) {
                    break;
                }
                tokio::time::sleep(*pause).await;
                answer = self.ask(query).await;
            }
        }
        let mut page = answer?;
        page.items.retain(|item| {
            item.bytes
                .is_none_or(|bytes| bytes <= most_bytes(item.kind))
        });
        for item in &mut page.items {
            item.preview_url = item.preview_url.take().filter(|url| self.can_show(url));
        }
        Ok(page)
    }

    async fn picture(&self, url: &str) -> Result<Vec<u8>, WebError> {
        if !self.can_show(url) {
            return Err(WebError::Unexpected("the address is not allowed".into()));
        }
        let _permit = self.pictures.acquire().await;
        let content = self.read(parse(url)?, PICTURE_BYTES).await?;
        if extension(&content, MediaKind::Image).is_none() {
            return Err(WebError::WrongKind);
        }
        Ok(content)
    }

    async fn download(
        &self,
        item: &WebItem,
        folder: &Path,
        progress: &(dyn Fn(f32) + Send + Sync),
    ) -> Result<PathBuf, WebError> {
        let mark = hex(&Sha256::digest(item.file_url.as_bytes())[..4]);
        let stem = file_stem(&item.credit.title, &mark);
        let named = |ending: &str| folder.join(format!("{stem}.{ending}"));
        if let Some(known) = EXTENSIONS
            .iter()
            .map(|ending| named(ending))
            .find(|path| path.is_file())
        {
            return Ok(known);
        }
        let most = most_bytes(item.kind);
        let mut response = self.open(parse(&item.file_url)?, DOWNLOAD_LIMIT).await?;
        if !has_kind(&response, item.kind) {
            return Err(WebError::WrongKind);
        }
        let total = response.content_length();
        if total.is_some_and(|total| total > most) {
            return Err(WebError::TooLarge);
        }
        std::fs::create_dir_all(folder)?;
        let mut partial = NamedTempFile::new_in(folder)?;
        let mut head = Vec::with_capacity(HEAD);
        let mut done = 0;
        while let Some(part) = response.chunk().await.map_err(|error| failed(&error))? {
            done += part.len() as u64;
            if done > most {
                return Err(WebError::TooLarge);
            }
            head.extend(part.iter().take(HEAD - head.len()));
            partial.write_all(&part)?;
            progress(share(done, total));
        }
        let ending = extension(&head, item.kind).ok_or(WebError::WrongKind)?;
        partial.as_file().sync_all()?;
        let target = named(ending);
        partial.persist(&target).map_err(|error| error.error)?;
        Ok(target)
    }
}

#[cfg(test)]
mod tests;
