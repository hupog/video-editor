mod brand;
mod color;
mod current;
mod editing;
mod effects;
mod formats;
mod publishing;
mod rhythm;
mod sound;
mod steady;
mod titles;
mod used;
mod view;

use serde::{Deserialize, Serialize};

pub use used::is_in_use;
pub use view::{PickedByDto, StartSetDto, ToolDefaultsDto, ToolViewDto, ToolboxService};

const TABLES: &[&[ToolOption]] = &[
    brand::OPTIONS,
    color::OPTIONS,
    current::OPTIONS,
    editing::OPTIONS,
    effects::OPTIONS,
    formats::OPTIONS,
    publishing::OPTIONS,
    rhythm::OPTIONS,
    sound::OPTIONS,
    titles::OPTIONS,
    steady::OPTIONS,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Clip,
    Edit,
    Speed,
    Effect,
    Transition,
    Color,
    Sound,
    Title,
    Track,
    Timeline,
    Export,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Basic,
    Creator,
    Cinema,
    Shared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipType {
    Video,
    Sound,
    Title,
    Caption,
    Adjustment,
    Nested,
    Shape,
}

impl ClipType {
    pub const NONE: &[Self] = &[];
    pub const ANY: &[Self] = &[
        Self::Video,
        Self::Sound,
        Self::Title,
        Self::Caption,
        Self::Adjustment,
        Self::Nested,
        Self::Shape,
    ];
    pub const PICTURE: &[Self] = &[Self::Video, Self::Title, Self::Nested, Self::Shape];
    pub const GRADED: &[Self] = &[Self::Video, Self::Adjustment, Self::Nested];
    pub const PLAYED: &[Self] = &[Self::Video, Self::Sound, Self::Nested];
    pub const HEARD: &[Self] = &[Self::Sound, Self::Nested];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Words {
    pub spanish: &'static str,
    pub english: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ToolOption {
    pub id: &'static str,
    pub level: Level,
    pub clips: &'static [ClipType],
    pub name: Words,
    pub purpose: Words,
}

impl Area {
    pub const ALL: [Self; 11] = [
        Self::Clip,
        Self::Edit,
        Self::Speed,
        Self::Effect,
        Self::Transition,
        Self::Color,
        Self::Sound,
        Self::Title,
        Self::Track,
        Self::Timeline,
        Self::Export,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Clip => "clip",
            Self::Edit => "edit",
            Self::Speed => "speed",
            Self::Effect => "effect",
            Self::Transition => "transition",
            Self::Color => "color",
            Self::Sound => "sound",
            Self::Title => "title",
            Self::Track => "track",
            Self::Timeline => "timeline",
            Self::Export => "export",
        }
    }

    pub const fn name(self) -> Words {
        let (spanish, english) = match self {
            Self::Clip => ("Clip", "Clip"),
            Self::Edit => ("Montaje", "Editing"),
            Self::Speed => ("Velocidad", "Speed"),
            Self::Effect => ("Efectos", "Effects"),
            Self::Transition => ("Transiciones", "Transitions"),
            Self::Color => ("Color", "Color"),
            Self::Sound => ("Sonido", "Sound"),
            Self::Title => ("Títulos y subtítulos", "Titles and captions"),
            Self::Track => ("Pistas", "Tracks"),
            Self::Timeline => ("Línea de tiempo", "Timeline"),
            Self::Export => ("Exportación", "Export"),
        };
        Words { spanish, english }
    }
}

impl ToolOption {
    pub const fn new(
        id: &'static str,
        level: Level,
        clips: &'static [ClipType],
        name: (&'static str, &'static str),
        purpose: (&'static str, &'static str),
    ) -> Self {
        Self {
            id,
            level,
            clips,
            name: Words {
                spanish: name.0,
                english: name.1,
            },
            purpose: Words {
                spanish: purpose.0,
                english: purpose.1,
            },
        }
    }

    pub fn area(&self) -> Option<Area> {
        let (area, _) = self.id.split_once('.')?;
        Area::ALL.into_iter().find(|known| known.id() == area)
    }
}

pub fn options() -> impl Iterator<Item = &'static ToolOption> {
    TABLES.iter().copied().flatten()
}

pub fn option(id: &str) -> Option<&'static ToolOption> {
    options().find(|option| option.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_option_has_its_own_id_a_known_area_and_words_in_both_languages() {
        let mut seen = HashSet::new();
        for option in options() {
            let id = option.id;
            assert!(seen.insert(id), "{id} is repeated");
            assert!(option.area().is_some(), "{id} has no known area");
            let (_, name) = id.split_once('.').unwrap();
            let plain = |letter: char| letter.is_ascii_lowercase() || letter == '-';
            assert!(!name.is_empty() && name.chars().all(plain), "{id}");
            for words in [option.name, option.purpose] {
                assert!(!words.spanish.is_empty() && !words.english.is_empty());
            }
            assert!(option.purpose.spanish.ends_with('.'), "{id}");
            assert!(option.purpose.english.ends_with('.'), "{id}");
        }
    }
}
