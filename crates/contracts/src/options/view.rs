use super::{Level, ToolOption, Words, option, options};
use crate::error::Result;
use crate::model::LanguageDto;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use uuid::Uuid;

const NAMED: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartSetDto {
    #[default]
    Basic,
    Social,
    Cinema,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickedByDto {
    #[default]
    Start,
    User,
    Assistant,
    Rule,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolViewDto {
    pub start: StartSetDto,
    pub shown: BTreeSet<String>,
    pub hidden: BTreeSet<String>,
    pub picked: PickedByDto,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolDefaultsDto {
    pub start: StartSetDto,
    pub own: Option<ToolViewDto>,
    pub uses_own: bool,
}

#[async_trait]
pub trait ToolboxService: Send + Sync {
    async fn tool_view(&self, project: Uuid) -> Result<ToolViewDto>;
    async fn save_tool_view(&self, project: Uuid, view: ToolViewDto) -> Result<()>;
    async fn suggest_tools(&self, project: Uuid) -> Result<ToolViewDto>;
    async fn tool_defaults(&self) -> Result<ToolDefaultsDto>;
    async fn save_tool_defaults(&self, defaults: ToolDefaultsDto) -> Result<()>;
}

impl Words {
    pub const fn pick(self, language: LanguageDto) -> &'static str {
        match language {
            LanguageDto::Spanish => self.spanish,
            LanguageDto::English => self.english,
        }
    }
}

impl StartSetDto {
    pub const ALL: [Self; 4] = [Self::Basic, Self::Social, Self::Cinema, Self::All];

    pub fn includes(self, option: &ToolOption) -> bool {
        match self {
            Self::Basic => option.level == Level::Basic,
            Self::Social => option.level != Level::Cinema,
            Self::Cinema => option.level != Level::Creator,
            Self::All => true,
        }
    }

    pub const fn name(self) -> Words {
        let (spanish, english) = match self {
            Self::Basic => ("Básico", "Basic"),
            Self::Social => ("YouTube y TikTok", "YouTube and TikTok"),
            Self::Cinema => ("Cine", "Cinema"),
            Self::All => ("Todo", "Everything"),
        };
        Words { spanish, english }
    }
}

impl ToolViewDto {
    pub const fn of(start: StartSetDto, picked: PickedByDto) -> Self {
        Self {
            start,
            shown: BTreeSet::new(),
            hidden: BTreeSet::new(),
            picked,
            reason: String::new(),
        }
    }

    pub fn shows(&self, id: &str) -> bool {
        self.shown.contains(id)
            || !self.hidden.contains(id)
                && option(id).is_none_or(|option| self.start.includes(option))
    }

    pub fn pin(&mut self, option: &ToolOption, visible: bool) {
        self.shown.remove(option.id);
        self.hidden.remove(option.id);
        if visible != self.start.includes(option) {
            let changed = if visible {
                &mut self.shown
            } else {
                &mut self.hidden
            };
            changed.insert(option.id.into());
        }
        self.picked = PickedByDto::User;
        self.reason.clear();
    }

    pub fn visible(&self) -> impl Iterator<Item = &'static ToolOption> {
        options().filter(|option| self.shows(option.id))
    }

    pub fn explained(&self, language: LanguageDto) -> String {
        let pick = |spanish, english| Words { spanish, english }.pick(language);
        let start = self.start.name().pick(language);
        let mut extras: Vec<_> = self
            .shown
            .iter()
            .filter_map(|id| option(id))
            .map(|option| option.name.pick(language).to_owned())
            .collect();
        if extras.len() > NAMED {
            let more = extras.len() - NAMED;
            extras.truncate(NAMED);
            extras.push(format!("{more} {}", pick("más", "more")));
        }
        let mut set = start.to_owned();
        if !extras.is_empty() {
            set = format!("{start} + {}", extras.join(", "));
        }
        match self.picked {
            PickedByDto::Start => {
                format!(
                    "{}: {set}.",
                    pick("Opciones de partida", "Starting options")
                )
            }
            PickedByDto::User if self.start == StartSetDto::All && self.hidden.is_empty() => {
                pick("Se ven todas las opciones.", "Every option is shown.").into()
            }
            PickedByDto::User => {
                let chosen = self.visible().count();
                format!(
                    "{} {chosen} {} {}.",
                    pick("Has elegido", "You chose"),
                    pick("de", "of"),
                    options().count()
                )
            }
            PickedByDto::Assistant => format!(
                "{}: {set}. {}",
                pick("La IA ha elegido", "The AI chose"),
                self.reason
            ),
            PickedByDto::Rule => format!(
                "{}: {set}.",
                pick(
                    "Elegidas por tu petición y tu perfil",
                    "Chosen from your request and profile"
                )
            ),
        }
    }
}

impl ToolDefaultsDto {
    pub fn view(&self) -> ToolViewDto {
        match &self.own {
            Some(own) if self.uses_own => ToolViewDto {
                picked: PickedByDto::User,
                ..own.clone()
            },
            _ => ToolViewDto::of(self.start, PickedByDto::Start),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(id: &str) -> &'static ToolOption {
        option(id).unwrap()
    }

    #[test]
    fn each_starting_set_holds_what_its_kind_of_video_needs() {
        let shows = |start, id| ToolViewDto::of(start, PickedByDto::Start).shows(id);
        for start in StartSetDto::ALL {
            assert!(shows(start, "edit.split") && shows(start, "clip.delete"));
        }
        assert!(!shows(StartSetDto::Basic, "title.caption-style"));
        assert!(shows(StartSetDto::Social, "title.caption-style"));
        assert!(!shows(StartSetDto::Social, "color.wheels"));
        assert!(shows(StartSetDto::Cinema, "color.wheels"));
        assert!(!shows(StartSetDto::Cinema, "title.caption-style"));
        let all = ToolViewDto::of(StartSetDto::All, PickedByDto::User);
        assert_eq!(all.visible().count(), options().count());
    }

    #[test]
    fn a_pinned_option_is_the_choice_of_the_user_and_can_be_undone() {
        let mut view = ToolViewDto::of(StartSetDto::Basic, PickedByDto::Assistant);
        view.reason = "Es un anuncio".into();
        view.pin(found("color.lut"), true);
        view.pin(found("clip.scale"), false);
        assert!(view.shows("color.lut") && !view.shows("clip.scale"));
        assert_eq!((view.picked, view.reason.as_str()), (PickedByDto::User, ""));
        view.pin(found("color.lut"), false);
        view.pin(found("clip.scale"), true);
        assert!(view.shown.is_empty() && view.hidden.is_empty());
    }

    #[test]
    fn the_reason_names_what_was_picked_in_one_line() {
        let mut view = ToolViewDto::of(StartSetDto::Social, PickedByDto::Assistant);
        view.shown = ["color.lut", "effect.mask", "gone.option"]
            .map(String::from)
            .into();
        view.reason = "Pides un look de cine.".into();
        assert_eq!(
            view.explained(LanguageDto::Spanish),
            "La IA ha elegido: YouTube y TikTok + LUT, Máscara. Pides un look de cine."
        );
        view.picked = PickedByDto::Rule;
        assert_eq!(
            view.explained(LanguageDto::English),
            "Chosen from your request and profile: YouTube and TikTok + LUT, Mask."
        );
    }

    #[test]
    fn new_projects_start_with_the_set_that_the_user_saved() {
        let mut own = ToolViewDto::of(StartSetDto::Cinema, PickedByDto::Rule);
        own.pin(found("sound.duck"), true);
        let mut defaults = ToolDefaultsDto::default();
        assert_eq!(defaults.view().start, StartSetDto::Basic);
        defaults.own = Some(own);
        assert!(!defaults.view().shows("sound.duck"));
        defaults.uses_own = true;
        assert!(defaults.view().shows("sound.duck"));
        assert_eq!(defaults.view().picked, PickedByDto::User);
    }
}
