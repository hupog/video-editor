use crate::error::Result;
use crate::model::{JobId, LanguageDto};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseTermsDto {
    Free,
    Attribution,
    ShareAlike,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditDto {
    pub title: String,
    pub author: String,
    pub license: String,
    pub license_url: String,
    pub origin_url: String,
    pub terms: LicenseTermsDto,
}

impl CreditDto {
    pub fn needs_attribution(&self) -> bool {
        self.terms != LicenseTermsDto::Free
    }

    pub fn line(&self) -> String {
        let title = format!("«{}»", self.title);
        [
            &title,
            &self.author,
            &self.license,
            &self.license_url,
            &self.origin_url,
        ]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

pub fn credits_block(lines: impl Iterator<Item = String>, language: LanguageDto) -> Option<String> {
    let title = match language {
        LanguageDto::Spanish => "Material de otros autores, editado para este vídeo:",
        LanguageDto::English => "Material by other authors, edited for this video:",
    };
    let lines: Vec<_> = lines.collect();
    (!lines.is_empty()).then(|| format!("{title}\n{}", lines.join("\n")))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebKindDto {
    #[default]
    Image,
    Video,
    Audio,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebSourceDto {
    #[default]
    Commons,
    Openverse,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebQueryDto {
    pub text: String,
    pub kind: WebKindDto,
    pub source: WebSourceDto,
    pub page: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebItemDto {
    pub credit: CreditDto,
    pub kind: WebKindDto,
    pub file_url: String,
    pub preview_url: Option<String>,
    pub width: u32,
    pub height: u32,
    pub duration_ticks: Option<i64>,
    pub bytes: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebPageDto {
    pub items: Vec<WebItemDto>,
    pub more: bool,
}

#[async_trait]
pub trait WebMediaService: Send + Sync {
    async fn search_web(&self, query: WebQueryDto) -> Result<WebPageDto>;
    async fn web_picture(&self, url: String) -> Result<Vec<u8>>;
    async fn add_from_web(&self, project: Uuid, item: WebItemDto) -> Result<JobId>;
    async fn credits(&self, project: Uuid) -> Result<Vec<CreditDto>>;
}
