use crate::media::MediaKind;
use crate::time::TimeCode;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseTerms {
    Free,
    Attribution,
    ShareAlike,
}

impl LicenseTerms {
    pub fn from_code(code: &str) -> Option<Self> {
        let code = code.trim().to_ascii_lowercase();
        let code = code.strip_prefix("cc-").unwrap_or(&code);
        if matches!(code, "cc0" | "pdm" | "pd") || code.starts_with("pd-") {
            return Some(Self::Free);
        }
        let (terms, version) = if let Some(version) = code.strip_prefix("by-sa") {
            (Self::ShareAlike, version)
        } else {
            (Self::Attribution, code.strip_prefix("by")?)
        };
        let is_plain = version.is_empty()
            || version
                .strip_prefix('-')
                .is_some_and(|version| version.starts_with(|first: char| first.is_ascii_digit()));
        is_plain.then_some(terms)
    }

    pub const fn needs_attribution(self) -> bool {
        !matches!(self, Self::Free)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credit {
    pub title: String,
    pub author: String,
    pub license: String,
    pub license_url: String,
    pub origin_url: String,
    pub terms: LicenseTerms,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebSource {
    Commons,
    Openverse,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebQuery {
    pub text: String,
    pub kind: MediaKind,
    pub source: WebSource,
    pub page: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebItem {
    pub credit: Credit,
    pub kind: MediaKind,
    pub file_url: String,
    pub preview_url: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration: Option<TimeCode>,
    pub bytes: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebPage {
    pub items: Vec<WebItem>,
    pub more: bool,
}

#[derive(Debug, Error)]
pub enum WebError {
    #[error("the site could not be reached")]
    Offline,
    #[error("the site accepts no more requests for now")]
    Busy,
    #[error("the site did not answer as expected: {0}")]
    Unexpected(String),
    #[error("the file is too large")]
    TooLarge,
    #[error("the file is not the promised kind")]
    WrongKind,
    #[error("the file could not be written")]
    Disk(#[from] std::io::Error),
}

#[async_trait]
pub trait WebLibrary: Send + Sync {
    async fn search(&self, query: &WebQuery) -> Result<WebPage, WebError>;
    async fn picture(&self, url: &str) -> Result<Vec<u8>, WebError>;
    async fn download(
        &self,
        item: &WebItem,
        folder: &Path,
        progress: &(dyn Fn(f32) + Send + Sync),
    ) -> Result<PathBuf, WebError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_licenses_that_allow_selling_and_changing_are_known() {
        for (code, terms) in [
            ("cc0", LicenseTerms::Free),
            ("pdm", LicenseTerms::Free),
            ("pd", LicenseTerms::Free),
            ("PD-self", LicenseTerms::Free),
            ("by", LicenseTerms::Attribution),
            ("cc-by-3.0-es", LicenseTerms::Attribution),
            ("by-sa", LicenseTerms::ShareAlike),
            ("cc-by-sa-4.0", LicenseTerms::ShareAlike),
        ] {
            assert_eq!(LicenseTerms::from_code(code), Some(terms), "{code}");
        }
        for code in [
            "by-nc",
            "by-nd",
            "by-nc-sa",
            "cc-by-nc-4.0",
            "cc-by-nd-4.0",
            "cc-by-sa-nc-4.0",
            "gfdl",
            "sampling+",
            "",
        ] {
            assert_eq!(LicenseTerms::from_code(code), None, "{code}");
        }
    }
}
