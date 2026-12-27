use crate::focus::button;
use crate::style;
use crate::texts::Language;
use contracts::{
    DynamicRangeDto, ExportSettingsDto, FileFormatDto, FrameRateDto, QualityDto, ResolutionDto,
    TICKS_PER_SECOND,
};
use iced::widget::{Row, column, row, text, text_input};
use iced::{Center, Element, Fill};

type Files = [FileFormatDto];

const SOUNDS: [(u32, &str); 3] = [(44_100, "44,1 kHz"), (48_000, "48 kHz"), (96_000, "96 kHz")];
const FAMILIES: [(&str, &str, &Files); 6] = [
    ("H.264", "H.264", &[FileFormatDto::H264]),
    (
        "H.265",
        "H.265",
        &[FileFormatDto::H265, FileFormatDto::H265TenBits],
    ),
    (
        "ProRes",
        "ProRes",
        &[
            FileFormatDto::ProResProxy,
            FileFormatDto::ProResLt,
            FileFormatDto::ProRes422,
            FileFormatDto::ProResHq,
            FileFormatDto::ProRes4444,
        ],
    ),
    (
        "DNxHR",
        "DNxHR",
        &[
            FileFormatDto::DnxhrLb,
            FileFormatDto::DnxhrSq,
            FileFormatDto::DnxhrHq,
            FileFormatDto::DnxhrHqx,
            FileFormatDto::Dnxhr444,
        ],
    ),
    (
        "Solo sonido",
        "Sound only",
        &[FileFormatDto::Wav, FileFormatDto::Aac],
    ),
    (
        "Imágenes",
        "Pictures",
        &[FileFormatDto::PngSequence, FileFormatDto::Still],
    ),
];

#[derive(Clone, Debug)]
pub(crate) enum Message {
    Working(contracts::Result<Vec<FileFormatDto>>),
    File(FileFormatDto),
    DynamicRange(DynamicRangeDto),
    Resolution(Option<ResolutionDto>),
    FrameRate(Option<FrameRateDto>),
    Quality(QualityDto),
    KilobitsTyped(String),
    SampleRate(u32),
    StartHere,
    EndHere,
    Whole,
    MoreShown,
    OpenKept,
}

#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent parts of the panel that are shown one by one"
)]
pub(crate) struct Sections {
    pub(crate) format: bool,
    pub(crate) quality: bool,
    pub(crate) range: bool,
    pub(crate) edit: bool,
}

impl Sections {
    pub(crate) const ALL: Self = Self {
        format: true,
        quality: true,
        range: true,
        edit: true,
    };

    pub(crate) const fn is_whole(self) -> bool {
        self.format && self.quality && self.range && self.edit
    }
}

#[derive(Default)]
pub(crate) struct Delivery {
    settings: ExportSettingsDto,
    working: Vec<FileFormatDto>,
    kilobits: String,
    range: (Option<i64>, Option<i64>),
    pub(crate) is_expanded: bool,
    pub(crate) stays_open: bool,
}

fn chip<'a>(label: &'static str, active: bool, message: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([4, 10])
        .style(style::toggle(active))
        .on_press(message)
        .into()
}

fn line<'a>(title: &'static str, chips: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    row![
        text(title).size(12).width(150),
        Row::with_children(chips)
            .spacing(6)
            .align_y(Center)
            .wrap()
            .vertical_spacing(6),
    ]
    .spacing(8)
    .align_y(Center)
    .width(Fill)
    .into()
}

fn clock(ticks: i64) -> String {
    let tenths = ticks / (TICKS_PER_SECOND / 10);
    let (minutes, seconds) = (tenths / 600, tenths / 10 % 60);
    format!("{minutes:02}:{seconds:02}.{}", tenths % 10)
}

impl Delivery {
    pub(crate) fn between(marks: Option<(i64, i64)>) -> Self {
        Self {
            range: marks.unzip(),
            ..Self::default()
        }
    }

    pub(crate) fn update(&mut self, message: Message, playhead: i64) {
        let settings = &mut self.settings;
        match message {
            Message::Working(Ok(working)) => self.working = working,
            Message::Working(Err(error)) => {
                tracing::warn!(%error, "the file formats could not be checked");
            }
            Message::File(file) => {
                settings.file = file;
                if !file.carries_hdr() {
                    settings.dynamic_range = DynamicRangeDto::Sdr;
                }
            }
            Message::DynamicRange(range) => settings.dynamic_range = range,
            Message::Resolution(resolution) => settings.resolution = resolution,
            Message::FrameRate(rate) => settings.frame_rate = rate,
            Message::Quality(quality) => settings.quality = quality,
            Message::KilobitsTyped(typed) => {
                settings.quality = match typed.trim().parse() {
                    Ok(kilobits) => QualityDto::BitRate { kilobits },
                    Err(_) => QualityDto::Usual,
                };
                self.kilobits = typed;
            }
            Message::SampleRate(rate) => settings.sample_rate = Some(rate),
            Message::StartHere => {
                let end = self.range.1.filter(|end| *end > playhead);
                self.range = (Some(playhead), end);
            }
            Message::EndHere => {
                let start = self.range.0.filter(|start| *start < playhead);
                self.range = (start, Some(playhead));
            }
            Message::Whole => self.range = (None, None),
            Message::MoreShown => self.is_expanded = !self.is_expanded,
            Message::OpenKept => self.stays_open = !self.stays_open,
        }
    }

    pub(crate) const fn without_hdr(&mut self) {
        self.settings.dynamic_range = DynamicRangeDto::Sdr;
    }

    pub(crate) const fn file(&self) -> FileFormatDto {
        self.settings.file
    }

    pub(crate) fn has_valid_quality(&self) -> bool {
        match self.settings.quality {
            QualityDto::BitRate { kilobits } if self.file().takes_quality() => {
                QualityDto::KILOBITS.contains(&kilobits)
            }
            _ => true,
        }
    }

    pub(crate) fn settings(&self, playhead: i64, duration: i64) -> ExportSettingsDto {
        let range = match (self.settings.file, self.range) {
            (FileFormatDto::Still, _) => Some((playhead, playhead)),
            (_, (None, None)) => None,
            (_, (start, end)) => Some((start.unwrap_or(0), end.unwrap_or(duration))),
        };
        ExportSettingsDto {
            range_ticks: range,
            replaces: true,
            ..self.settings
        }
    }

    pub(crate) fn view<'a>(
        &self,
        sections: Sections,
        duration: i64,
        has_platform: bool,
        language: Language,
    ) -> Element<'a, Message> {
        let shown = if self.is_expanded {
            Sections::ALL
        } else {
            sections
        };
        let file = self.settings.file;
        let is_range = shown.range && file != FileFormatDto::Still;
        let quality = shown.quality.then(|| self.quality(language));
        column![
            shown.format.then(|| self.formats(language)),
            (shown.format && file.has_picture()).then(|| self.colors(has_platform, language)),
            quality,
            is_range.then(|| self.part(duration, language)),
        ]
        .spacing(8)
        .into()
    }

    fn formats<'a>(&self, language: Language) -> Element<'a, Message> {
        let chosen = self.settings.file;
        let works = |file: &&FileFormatDto| self.working.is_empty() || self.working.contains(file);
        let families = FAMILIES.iter().filter_map(|(spanish, english, files)| {
            let usual = match files {
                [_, _, standard, ..] => *standard,
                [first, ..] => *first,
                [] => return None,
            };
            let first = files.iter().find(works)?;
            let start = if works(&&usual) { usual } else { *first };
            let label = language.pick(spanish, english);
            let is_chosen = files.contains(&chosen);
            Some(chip(label, is_chosen, Message::File(start)))
        });
        let own = FAMILIES
            .iter()
            .find(|(_, _, files)| files.contains(&chosen));
        let kinds = own.map_or(&[][..], |(_, _, files)| files);
        let kinds: Vec<_> = kinds
            .iter()
            .filter(works)
            .map(|file| {
                let label = file.name(language.into());
                chip(label, *file == chosen, Message::File(*file))
            })
            .collect();
        let families = line(
            language.pick("Tipo de archivo", "File type"),
            families.collect(),
        );
        let kinds = (kinds.len() > 1).then(|| line(language.pick("Variante", "Variant"), kinds));
        column![families, kinds].spacing(8).into()
    }

    fn colors<'a>(&self, has_platform: bool, language: Language) -> Element<'a, Message> {
        let chosen = self.settings.dynamic_range;
        let is_possible = self.settings.file.carries_hdr() && !has_platform;
        let chips = DynamicRangeDto::ALL.into_iter().map(|range| {
            let is_open = is_possible || range == DynamicRangeDto::Sdr;
            button(text(range.name()).size(12))
                .padding([4, 10])
                .style(style::toggle(chosen == range))
                .on_press_maybe(is_open.then_some(Message::DynamicRange(range)))
                .into()
        });
        let told = self.colors_note(has_platform, language);
        let told = told.map(|told| Element::from(text(told).size(12).style(style::muted)));
        line(language.pick("Color", "Color"), chips.chain(told).collect())
    }

    fn colors_note(&self, has_platform: bool, language: Language) -> Option<&'static str> {
        let ten_bits = FileFormatDto::H265TenBits;
        let has_ten_bits = self.working.is_empty() || self.working.contains(&ten_bits);
        if has_platform {
            return Some(language.pick(
                "Los ajustes de una plataforma no son HDR. Quita la plataforma para elegirlo.",
                "The settings of a platform are not HDR. Remove the platform to choose it.",
            ));
        }
        if !self.settings.file.carries_hdr() {
            return Some(if has_ten_bits {
                language.pick(
                    "El HDR necesita H.265 de 10 bits o ProRes.",
                    "HDR needs 10-bit H.265 or ProRes.",
                )
            } else {
                language.pick(
                    "El HDR necesita ProRes: este ordenador no puede crear H.265 de 10 bits.",
                    "HDR needs ProRes: this computer cannot create 10-bit H.265.",
                )
            });
        }
        (self.settings.dynamic_range != DynamicRangeDto::Sdr).then(|| {
            language.pick(
                "En esta pantalla lo ves en color normal; el archivo guarda más brillo y más color.",
                "On this screen you see it in normal color; the file keeps more brightness and color.",
            )
        })
    }

    fn quality<'a>(&self, language: Language) -> Element<'a, Message> {
        let settings = self.settings;
        let same = language.pick("Como el proyecto", "As the project");
        let has_picture = settings.file.has_picture();
        let sizes = has_picture.then(|| {
            let known = ResolutionDto::ALL.into_iter().map(|resolution| {
                let is_chosen = settings.resolution == Some(resolution);
                let message = Message::Resolution(Some(resolution));
                chip(resolution.name(), is_chosen, message)
            });
            let own = chip(
                same,
                settings.resolution.is_none(),
                Message::Resolution(None),
            );
            line(
                language.pick("Tamaño", "Size"),
                std::iter::once(own).chain(known).collect(),
            )
        });
        let has_rate = has_picture && settings.file != FileFormatDto::Still;
        let rates = has_rate.then(|| {
            let known = FrameRateDto::ALL.into_iter().map(|rate| {
                let is_chosen = settings.frame_rate == Some(rate);
                chip(rate.name(), is_chosen, Message::FrameRate(Some(rate)))
            });
            let own = chip(
                same,
                settings.frame_rate.is_none(),
                Message::FrameRate(None),
            );
            line(
                language.pick("Fotogramas por segundo", "Frames per second"),
                std::iter::once(own).chain(known).collect(),
            )
        });
        let levels = settings.file.takes_quality().then(|| {
            let known = [QualityDto::Small, QualityDto::Usual, QualityDto::High];
            let known = known.into_iter().map(|quality| {
                let label = quality.name(language.into());
                chip(
                    label,
                    settings.quality == quality,
                    Message::Quality(quality),
                )
            });
            let typed = text_input("kb/s", &self.kilobits)
                .on_input(Message::KilobitsTyped)
                .size(12)
                .width(90);
            let wrong = (!self.has_valid_quality()).then(|| {
                let range = language.pick("Entre 500 y 200000 kb/s", "Between 500 and 200000 kb/s");
                Element::from(text(range).size(12).style(text::warning))
            });
            line(
                language.pick("Calidad", "Quality"),
                known.chain([typed.into()]).chain(wrong).collect(),
            )
        });
        let sounds = settings.file.has_sound().then(|| {
            let chosen = settings.sample_rate.unwrap_or(48_000);
            let known = SOUNDS
                .into_iter()
                .map(|(rate, label)| chip(label, chosen == rate, Message::SampleRate(rate)));
            line(language.pick("Sonido", "Sound"), known.collect())
        });
        column![sizes, rates, levels, sounds].spacing(8).into()
    }

    fn part<'a>(&self, duration: i64, language: Language) -> Element<'a, Message> {
        let whole = self.range == (None, None);
        let (start, end) = (self.range.0.unwrap_or(0), self.range.1.unwrap_or(duration));
        let told = if whole {
            clock(duration)
        } else {
            format!("{} - {}", clock(start), clock(end))
        };
        line(
            language.pick("Parte", "Part"),
            vec![
                chip(
                    language.pick("Todo el montaje", "The whole edit"),
                    whole,
                    Message::Whole,
                ),
                chip(
                    language.pick("Empezar en este punto", "Start at this point"),
                    self.range.0.is_some(),
                    Message::StartHere,
                ),
                chip(
                    language.pick("Acabar en este punto", "End at this point"),
                    self.range.1.is_some(),
                    Message::EndHere,
                ),
                text(told).size(12).style(style::muted).into(),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_has_a_family_and_a_still_takes_the_current_moment() {
        for file in FileFormatDto::ALL {
            let families = FAMILIES
                .iter()
                .filter(|(_, _, files)| files.contains(&file));
            assert_eq!(families.count(), 1, "{file:?}");
        }
        let marked = Delivery::between(Some((20, 60)));
        assert_eq!(marked.settings(10, 100).range_ticks, Some((20, 60)));
        let mut delivery = Delivery::between(None);
        delivery.update(Message::StartHere, 50);
        delivery.update(Message::EndHere, 80);
        assert_eq!(delivery.settings(10, 100).range_ticks, Some((50, 80)));
        delivery.update(Message::StartHere, 90);
        assert_eq!(delivery.settings(10, 100).range_ticks, Some((90, 100)));
        delivery.update(Message::File(FileFormatDto::Still), 0);
        assert_eq!(delivery.settings(10, 100).range_ticks, Some((10, 10)));
        delivery.update(Message::Whole, 0);
        delivery.update(Message::File(FileFormatDto::Wav), 0);
        assert_eq!(delivery.settings(10, 100).range_ticks, None);
    }

    #[test]
    fn an_impossible_bit_rate_is_noticed_only_where_it_matters() {
        let mut delivery = Delivery::default();
        delivery.update(Message::KilobitsTyped("20".into()), 0);
        assert!(!delivery.has_valid_quality());
        delivery.update(Message::File(FileFormatDto::ProResHq), 0);
        assert!(delivery.has_valid_quality());
        delivery.update(Message::File(FileFormatDto::H265), 0);
        delivery.update(Message::KilobitsTyped("20000".into()), 0);
        assert!(delivery.has_valid_quality());
    }
}
