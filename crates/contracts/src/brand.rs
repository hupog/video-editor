use crate::error::Result;
use crate::model::{CaptionLook, TextStyleDto, TimelineDto};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

pub const BRAND_EXTENSION: &str = "vebrand";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrandFileKindDto {
    Font,
    Logo,
    Clip,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrandFileDto {
    pub name: String,
    pub file: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrandColorDto {
    pub name: String,
    pub value: [u8; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrandTemplateDto {
    pub name: String,
    pub style: TextStyleDto,
    pub captions: CaptionLook,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CornerDto {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrandKitDto {
    pub name: String,
    pub colors: Vec<BrandColorDto>,
    pub fonts: Vec<BrandFileDto>,
    pub logos: Vec<BrandFileDto>,
    pub corner: CornerDto,
    pub logo_size: f32,
    pub intro: Option<BrandFileDto>,
    pub outro: Option<BrandFileDto>,
    pub templates: Vec<BrandTemplateDto>,
}

impl Default for BrandKitDto {
    fn default() -> Self {
        Self {
            name: String::new(),
            colors: Vec::new(),
            fonts: Vec::new(),
            logos: Vec::new(),
            corner: CornerDto::default(),
            logo_size: 0.18,
            intro: None,
            outro: None,
            templates: Vec::new(),
        }
    }
}

impl BrandKitDto {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[async_trait]
pub trait BrandService: Send + Sync {
    async fn brand(&self) -> Result<BrandKitDto>;
    async fn save_brand_kit(&self, kit: BrandKitDto) -> Result<()>;
    async fn add_brand_file(&self, kind: BrandFileKindDto, path: String) -> Result<BrandFileDto>;
    async fn export_brand(&self, path: String) -> Result<()>;
    async fn import_brand(&self, path: String) -> Result<BrandKitDto>;
    async fn set_branded(&self, project: Uuid, branded: bool) -> Result<Arc<TimelineDto>>;
}
