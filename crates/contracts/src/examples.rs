use crate::error::Result;
use crate::model::{CaptionLook, JobId, LanguageDto, TransitionStyle};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
pub enum ExampleChoiceDto {
    #[default]
    Similar,
    None,
    Like(Uuid),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaptionUseDto {
    pub look: Option<CaptionLook>,
    pub per_minute: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RatingDto {
    Liked,
    Disliked,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExampleDto {
    pub id: Uuid,
    pub name: String,
    pub brief: String,
    pub is_project: bool,
    pub seconds: f64,
    pub shots: usize,
    pub shot_seconds: f64,
    pub cuts_per_minute: f64,
    pub captions: Option<CaptionUseDto>,
    pub titles: Option<usize>,
    pub transitions: Option<Vec<(TransitionStyle, usize)>>,
    pub words_per_minute: Option<f64>,
    #[serde(default)]
    pub tempo: Option<f64>,
    #[serde(default)]
    pub rating: Option<RatingDto>,
}

#[async_trait]
pub trait ExampleService: Send + Sync {
    async fn examples(&self) -> Result<Vec<ExampleDto>>;
    async fn add_example(&self, path: String) -> Result<JobId>;
    async fn forget_example(&self, id: Uuid) -> Result<()>;
    async fn rate_example(&self, id: Uuid, rating: Option<RatingDto>) -> Result<()>;
}

impl ExampleDto {
    pub fn measures(&self, language: LanguageDto) -> String {
        let pick = |spanish, english| match language {
            LanguageDto::Spanish => spanish,
            LanguageDto::English => english,
        };
        let decimal = |value: f64| {
            let text = format!("{value:.1}");
            match language {
                LanguageDto::Spanish => text.replace('.', ","),
                LanguageDto::English => text,
            }
        };
        let mut parts = vec![format!("{:.0} s", self.seconds)];
        if self.shots == 1 {
            parts.push(pick("un solo plano", "a single shot").into());
        } else {
            parts.push(format!(
                "{} {} {} s",
                self.shots,
                pick("planos de", "shots of"),
                decimal(self.shot_seconds)
            ));
            parts.push(format!(
                "{:.0} {}",
                self.cuts_per_minute,
                pick("cortes por minuto", "cuts per minute")
            ));
        }
        if let Some(captions) = &self.captions {
            parts.push(match captions.look {
                None => pick("sin subtítulos", "no captions").into(),
                Some(look) => format!(
                    "{} ({:.0}/min)",
                    match look {
                        CaptionLook::Block => pick("subtítulos en bloque", "captions in blocks"),
                        CaptionLook::Karaoke => pick("subtítulos de karaoke", "karaoke captions"),
                        CaptionLook::Word =>
                            pick("subtítulos palabra a palabra", "word by word captions"),
                    },
                    captions.per_minute
                ),
            });
        }
        if let Some(titles) = self.titles.filter(|titles| *titles > 0) {
            parts.push(format!("{}: {titles}", pick("títulos", "titles")));
        }
        for (style, times) in self.transitions.iter().flatten() {
            let name = match style {
                TransitionStyle::Dissolve => pick("fundidos", "dissolves"),
                TransitionStyle::FadeThroughBlack => {
                    pick("fundidos a negro", "fades through black")
                }
                TransitionStyle::SlideLeft => pick("deslizamientos", "slides"),
                other => {
                    let name = other.name();
                    pick(name.spanish, name.english)
                }
            };
            parts.push(format!("{name}: {times}"));
        }
        if let Some(words) = self.words_per_minute {
            parts.push(format!(
                "{words:.0} {}",
                pick("palabras por minuto", "words per minute")
            ));
        }
        if let Some(tempo) = self.tempo {
            parts.push(match language {
                LanguageDto::Spanish => format!("música a {tempo:.0} BPM"),
                LanguageDto::English => format!("music at {tempo:.0} BPM"),
            });
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_is_told_in_plain_words_and_unknown_parts_are_left_out() {
        let project = ExampleDto {
            id: Uuid::nil(),
            name: "Demo".into(),
            brief: String::new(),
            is_project: true,
            seconds: 31.6,
            shots: 12,
            shot_seconds: 2.63,
            cuts_per_minute: 20.9,
            captions: Some(CaptionUseDto {
                look: Some(CaptionLook::Karaoke),
                per_minute: 22.0,
            }),
            titles: Some(2),
            transitions: Some(vec![(TransitionStyle::Dissolve, 3)]),
            rating: None,
            words_per_minute: Some(155.2),
            tempo: Some(123.98),
        };
        assert_eq!(
            project.measures(LanguageDto::Spanish),
            "32 s · 12 planos de 2,6 s · 21 cortes por minuto · subtítulos de karaoke (22/min) · títulos: 2 · fundidos: 3 · 155 palabras por minuto · música a 124 BPM"
        );
        let video = ExampleDto {
            shots: 1,
            captions: None,
            titles: None,
            transitions: None,
            words_per_minute: None,
            tempo: None,
            ..project
        };
        assert_eq!(video.measures(LanguageDto::English), "32 s · a single shot");
    }
}
