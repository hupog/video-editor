mod single;

use crate::error::Result;
use crate::formats::FrameRateDto;
use crate::model::LanguageDto;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExchangeKindDto {
    Fcpxml,
    Edl,
}

impl ExchangeKindDto {
    pub const ALL: [Self; 2] = [Self::Fcpxml, Self::Edl];

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Fcpxml => "fcpxml",
            Self::Edl => "edl",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Fcpxml => "FCPXML",
            Self::Edl => "EDL (CMX3600)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LossKindDto {
    MissingMedia,
    NoPicture,
    NoSound,
    OutsideMedia,
    MovedByTimecode,
    SpeedChanges,
    Reversed,
    Transitions,
    Looks,
    SoundLevels,
    Titles,
    Disabled,
    Captions,
    Adjustments,
    Tracks,
    Overlaps,
    Unsupported,
    OtherVersions,
    FrameRate,
    Nested,
    Shapes,
    PacedNested,
    KeptPitch,
    SoundEffects,
}

impl LossKindDto {
    pub const fn explained(self, language: LanguageDto) -> &'static str {
        let (spanish, english) = self.words();
        match language {
            LanguageDto::Spanish => spanish,
            LanguageDto::English => english,
        }
    }

    const fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::MissingMedia => (
                "archivos que no se han encontrado: sus clips se ven como «No se encuentra el archivo» hasta que importes un archivo con el mismo nombre",
                "files that were not found: their clips are shown as missing until you import a file with the same name",
            ),
            Self::NoPicture => (
                "clips sin imagen, porque su archivo no la tiene",
                "clips without a picture, because their file has none",
            ),
            Self::NoSound => (
                "clips sin sonido, porque su archivo no lo tiene",
                "clips without sound, because their file has none",
            ),
            Self::OutsideMedia => (
                "clips recortados o quitados, porque piden una parte que su archivo no tiene",
                "clips shortened or removed, because they ask for a part their file does not have",
            ),
            Self::MovedByTimecode => (
                "archivos leídos desde su principio, porque su código de tiempo no empieza en cero",
                "files read from their start, because their timecode does not start at zero",
            ),
            Self::SpeedChanges => (
                "clips de velocidad variable, que quedan con su velocidad media",
                "clips with variable speed, kept at their average speed",
            ),
            Self::Reversed => (
                "clips al revés o parados, que quedan hacia delante a velocidad normal",
                "reversed or frozen clips, kept forward at normal speed",
            ),
            Self::Transitions => (
                "transiciones, que quedan como cortes",
                "transitions, kept as cuts",
            ),
            Self::Looks => (
                "clips con color, efectos, diseño, máscara, posición o animación, que no se llevan",
                "clips with color, effects, design, mask, position or animation, which are not carried over",
            ),
            Self::SoundLevels => (
                "clips con volumen, fundidos o limpieza de voz, que no se llevan",
                "clips with volume, fades or voice cleaning, which are not carried over",
            ),
            Self::Titles => (
                "títulos, que no se llevan",
                "titles, which are not carried over",
            ),
            Self::Disabled => (
                "clips desactivados, que no se llevan",
                "disabled clips, which are not carried over",
            ),
            Self::Captions => (
                "subtítulos, que no se llevan",
                "captions, which are not carried over",
            ),
            Self::Adjustments => (
                "capas de ajuste, que no se llevan",
                "adjustment layers, which are not carried over",
            ),
            Self::Tracks => (
                "cortes o pistas que no caben",
                "cuts or tracks that do not fit",
            ),
            Self::Overlaps => (
                "clips cambiados de pista, porque coincidían con otro",
                "clips moved to another track, because they were on top of another one",
            ),
            Self::Shapes => (
                "formas, que no se llevan",
                "shapes, which are not carried over",
            ),
            Self::KeptPitch => (
                "clips que conservan el tono de la voz, que hay que volver a activar en el otro programa",
                "clips that keep the pitch of the voice, which must be turned on again in the other program",
            ),
            Self::PacedNested => (
                "clips anidados al revés, congelados o de velocidad variable, que no se llevan",
                "nested clips that are reversed, frozen or of variable speed, which are not carried over",
            ),
            Self::SoundEffects => (
                "clips o pistas con efectos de sonido, que no se llevan",
                "clips or tracks with sound effects, which are not carried over",
            ),
            Self::Unsupported => (
                "elementos que este editor no conoce",
                "items this editor does not know",
            ),
            Self::OtherVersions => (
                "montajes más en el archivo: solo se ha leído el primero",
                "more edits in the file: only the first one was read",
            ),
            Self::FrameRate => (
                "fotogramas por segundo distintos de los del proyecto: los clips siguen en su segundo exacto",
                "frame rate different from the project: clips stay at their exact second",
            ),
            Self::Nested => (
                "clips anidados, que van desplegados",
                "nested clips, which are unfolded",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LossDto {
    pub kind: LossKindDto,
    pub count: usize,
}

impl LossDto {
    pub fn explained(self, language: LanguageDto) -> String {
        if self.count == 1 {
            let (spanish, english) = self.kind.single();
            let told = match language {
                LanguageDto::Spanish => spanish,
                LanguageDto::English => english,
            };
            return told.into();
        }
        format!("{} {}", self.count, self.kind.explained(language))
    }
}

pub fn clip_count(count: usize) -> String {
    let noun = if count == 1 { "clip" } else { "clips" };
    format!("{count} {noun}")
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaReferenceDto {
    pub name: String,
    pub found: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExchangeReportDto {
    pub name: String,
    pub path: String,
    pub clips: usize,
    pub media: Vec<MediaReferenceDto>,
    pub losses: Vec<LossDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportEditDto {
    pub path: String,
    pub folders: Vec<String>,
    pub frame_rate: Option<FrameRateDto>,
}

#[async_trait]
pub trait ExchangeService: Send + Sync {
    async fn export_edit(
        &self,
        project: Uuid,
        kind: ExchangeKindDto,
        output: String,
        replaces: bool,
    ) -> Result<ExchangeReportDto>;
    async fn check_edit(&self, project: Uuid, edit: ImportEditDto) -> Result<ExchangeReportDto>;
    async fn import_edit(&self, project: Uuid, edit: ImportEditDto) -> Result<ExchangeReportDto>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_item_is_told_in_singular_and_more_in_plural() {
        let told = |count, language| {
            let kind = LossKindDto::Transitions;
            LossDto { kind, count }.explained(language)
        };
        let (es, en) = (LanguageDto::Spanish, LanguageDto::English);
        assert_eq!(told(1, es), "1 transición, que queda como corte");
        assert_eq!(told(2, es), "2 transiciones, que quedan como cortes");
        assert_eq!(told(1, en), "1 transition, kept as a cut");
        assert_eq!(told(2, en), "2 transitions, kept as cuts");
        assert_eq!(clip_count(1), "1 clip");
        assert_eq!(clip_count(0), "0 clips");
    }

    #[test]
    fn a_different_frame_rate_is_not_counted() {
        let loss = LossDto {
            kind: LossKindDto::FrameRate,
            count: 1,
        };
        let told = loss.explained(LanguageDto::Spanish);
        assert!(told.starts_with("Los fotogramas"), "{told}");
    }
}
