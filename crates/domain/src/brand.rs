use crate::ids::StyleId;
use crate::timeline::TextStyle;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ops::RangeInclusive;
use thiserror::Error;

const LONGEST_NAME: usize = 60;
const MOST_ENTRIES: usize = 24;
const HASH_DIGITS: usize = 64;
const LOGO_SIZES: RangeInclusive<f32> = 0.05..=0.5;
const FIRST_TEMPLATE: &str = "Principal";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrandFileKind {
    Font,
    Logo,
    Clip,
}

impl BrandFileKind {
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Font => &["ttf", "otf"],
            Self::Logo => &["png", "jpg", "webp"],
            Self::Clip => &["mp4", "mov", "m4v", "mkv", "webm"],
        }
    }

    pub const fn largest(self) -> u64 {
        match self {
            Self::Font | Self::Logo => 20 << 20,
            Self::Clip => 500 << 20,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub struct BrandFile {
    pub name: String,
    pub file: String,
}

impl BrandFile {
    pub fn is_valid(&self, kind: BrandFileKind) -> bool {
        let parts = self.file.split_once('.');
        is_name(&self.name)
            && parts.is_some_and(|(hash, extension)| {
                hash.len() == HASH_DIGITS
                    && hash
                        .bytes()
                        .all(|digit| digit.is_ascii_digit() || (b'a'..=b'f').contains(&digit))
                    && kind.extensions().contains(&extension)
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrandColor {
    pub name: String,
    pub value: [u8; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrandTemplate {
    pub name: String,
    pub style: TextStyle,
    pub captions: StyleId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BrandPart {
    Logo,
    Intro,
    Outro,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrandKit {
    pub name: String,
    pub colors: Vec<BrandColor>,
    pub fonts: Vec<BrandFile>,
    pub logos: Vec<BrandFile>,
    pub corner: Corner,
    pub logo_size: f32,
    pub intro: Option<BrandFile>,
    pub outro: Option<BrandFile>,
    pub templates: Vec<BrandTemplate>,
}

impl Default for BrandKit {
    fn default() -> Self {
        Self {
            name: String::new(),
            colors: Vec::new(),
            fonts: Vec::new(),
            logos: Vec::new(),
            corner: Corner::default(),
            logo_size: 0.18,
            intro: None,
            outro: None,
            templates: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum BrandError {
    #[error("a name in the brand kit is empty, repeated or too long")]
    Name,
    #[error("the brand kit has too many elements")]
    TooMany,
    #[error("a file in the brand kit is not valid")]
    File,
    #[error("a text template in the brand kit is not valid")]
    Template,
    #[error("the logo size in the brand kit is not valid")]
    LogoSize,
}

fn is_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= LONGEST_NAME
        && !name.chars().any(char::is_control)
}

fn same_name(one: &str, other: &str) -> bool {
    one.trim().to_lowercase() == other.trim().to_lowercase()
}

fn check_names<'a>(names: impl Iterator<Item = &'a str>) -> Result<(), BrandError> {
    let mut seen = HashSet::new();
    for name in names {
        if !is_name(name) || !seen.insert(name.trim().to_lowercase()) {
            return Err(BrandError::Name);
        }
    }
    Ok(())
}

impl BrandKit {
    #[must_use]
    pub fn with_style(mut self, style: TextStyle) -> Self {
        if let Some(first) = self.templates.first_mut() {
            first.style = style;
        } else {
            self.templates.push(BrandTemplate {
                name: FIRST_TEMPLATE.into(),
                style,
                captions: StyleId::new("block"),
            });
        }
        self
    }

    pub fn check(&self) -> Result<(), BrandError> {
        if !self.name.is_empty() {
            check_names(std::iter::once(self.name.as_str()))?;
        }
        check_names(self.colors.iter().map(|color| color.name.as_str()))?;
        check_names(self.templates.iter().map(|template| template.name.as_str()))?;
        let counts = [
            self.colors.len(),
            self.fonts.len(),
            self.logos.len(),
            self.templates.len(),
        ];
        if counts.iter().any(|count| *count > MOST_ENTRIES) {
            return Err(BrandError::TooMany);
        }
        if !LOGO_SIZES.contains(&self.logo_size) {
            return Err(BrandError::LogoSize);
        }
        if !self.files().all(|(kind, file)| file.is_valid(kind)) {
            return Err(BrandError::File);
        }
        let is_known = |font: &BrandFile| self.fonts.iter().any(|own| own.file == font.file);
        let looks = ["block", "karaoke", "word"];
        let is_usable = |template: &BrandTemplate| {
            template.style.is_valid()
                && template.style.font.as_ref().is_none_or(is_known)
                && looks.contains(&template.captions.as_str())
        };
        if !self.templates.iter().all(is_usable) {
            return Err(BrandError::Template);
        }
        Ok(())
    }

    pub fn files(&self) -> impl Iterator<Item = (BrandFileKind, &BrandFile)> {
        let of = |kind| move |file| (kind, file);
        self.fonts
            .iter()
            .map(of(BrandFileKind::Font))
            .chain(self.logos.iter().map(of(BrandFileKind::Logo)))
            .chain(self.intro.iter().map(of(BrandFileKind::Clip)))
            .chain(self.outro.iter().map(of(BrandFileKind::Clip)))
    }

    pub fn color(&self, name: &str) -> Option<[u8; 3]> {
        let mut colors = self.colors.iter();
        colors
            .find(|color| same_name(&color.name, name))
            .map(|color| color.value)
    }

    pub fn template(&self, name: &str) -> Option<&BrandTemplate> {
        let mut templates = self.templates.iter();
        templates.find(|template| same_name(&template.name, name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(extension: &str) -> BrandFile {
        BrandFile {
            name: "Mía".into(),
            file: format!("{}.{extension}", "a1".repeat(32)),
        }
    }

    fn kit() -> BrandKit {
        BrandKit {
            name: "Prueba".into(),
            colors: vec![BrandColor {
                name: "Rojo Vivo".into(),
                value: [200, 10, 10],
            }],
            fonts: vec![file("ttf")],
            logos: vec![file("png")],
            intro: Some(file("mp4")),
            ..BrandKit::default()
        }
        .with_style(TextStyle {
            font: Some(file("ttf")),
            ..TextStyle::default()
        })
    }

    #[test]
    fn a_complete_kit_is_valid_and_found_by_name() {
        let kit = kit();
        assert_eq!(kit.check(), Ok(()));
        assert_eq!(kit.color(" rojo vivo"), Some([200, 10, 10]));
        assert!(kit.template("PRINCIPAL").is_some());
        assert_eq!(BrandKit::default().check(), Ok(()));
    }

    #[test]
    fn file_names_that_could_leave_the_folder_are_refused() {
        let hash = "a1".repeat(32);
        for name in [
            "../../x.png".to_owned(),
            format!("{hash}.svg"),
            format!("{hash}.PNG"),
            format!("{hash}.png/.."),
            format!("{hash}.png:stream"),
            format!("{}.png", hash.to_uppercase()),
            format!("/{hash}.png"),
            "CON.png".to_owned(),
        ] {
            let logo = BrandFile {
                name: "Logo".into(),
                file: name.clone(),
            };
            assert!(!logo.is_valid(BrandFileKind::Logo), "{name}");
        }
        assert!(file("png").is_valid(BrandFileKind::Logo));
        assert!(!file("ttf").is_valid(BrandFileKind::Logo));
    }

    #[test]
    fn repeated_names_unknown_fonts_and_long_lists_are_refused() {
        let repeated = BrandKit {
            colors: ["Rojo", "rojo "]
                .map(|name| BrandColor {
                    name: name.into(),
                    value: [0; 3],
                })
                .into(),
            ..BrandKit::default()
        };
        assert_eq!(repeated.check(), Err(BrandError::Name));
        let broken = BrandKit {
            name: "Una\nregla".into(),
            ..BrandKit::default()
        };
        assert_eq!(broken.check(), Err(BrandError::Name));
        let mut orphan = kit();
        orphan.fonts.clear();
        assert_eq!(orphan.check(), Err(BrandError::Template));
        let long = BrandKit {
            logos: vec![file("png"); 25],
            ..BrandKit::default()
        };
        assert_eq!(long.check(), Err(BrandError::TooMany));
    }
}
