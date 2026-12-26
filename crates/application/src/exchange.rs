mod edl;
mod fcpxml;
mod montage;
mod placing;
#[cfg(test)]
mod tests;
mod xml;

pub(crate) use montage::{Medium, Montage, taken};
pub(crate) use placing::{Found, placed, used_until};

use contracts::{ExchangeKindDto, LossDto, LossKindDto};
use domain::{FrameRate, TimeCode};
use std::collections::BTreeMap;

pub(crate) const LARGEST_FILE: u64 = 32 << 20;
const MOST_CLIPS: usize = 20_000;
const MOST_MEDIA: usize = 5_000;
const LONGEST_NAME: usize = 200;
const LONGEST_TEXT: usize = 2_000;
const FARTHEST: TimeCode = TimeCode::from_millis(48 * 3_600_000);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Losses(BTreeMap<LossKindDto, usize>);

impl Losses {
    pub(crate) fn add(&mut self, kind: LossKindDto) {
        self.add_many(kind, 1);
    }

    pub(crate) fn add_many(&mut self, kind: LossKindDto, count: usize) {
        if count > 0 {
            *self.0.entry(kind).or_default() += count;
        }
    }

    pub(crate) fn listed(&self) -> Vec<LossDto> {
        let losses = self.0.iter();
        losses
            .map(|(kind, count)| LossDto {
                kind: *kind,
                count: *count,
            })
            .collect()
    }
}

fn shortened(text: &str, longest: usize) -> String {
    text.trim()
        .chars()
        .filter(|letter| !letter.is_control() || *letter == '\n')
        .take(longest)
        .collect()
}

pub(crate) fn file_name(place: &str) -> String {
    let name = place.trim_end_matches(['/', '\\']);
    let name = name.rsplit(['/', '\\', ':']).next().unwrap_or_default();
    shortened(name, LONGEST_NAME)
}

pub(crate) fn written(kind: ExchangeKindDto, montage: &mut Montage) -> Result<String, String> {
    match kind {
        ExchangeKindDto::Fcpxml => Ok(fcpxml::written(montage)),
        ExchangeKindDto::Edl => edl::written(montage),
    }
}

pub(crate) fn read(
    kind: ExchangeKindDto,
    content: &str,
    rate: FrameRate,
) -> Result<Montage, String> {
    match kind {
        ExchangeKindDto::Fcpxml => xml::read(content),
        ExchangeKindDto::Edl => edl::read(content, rate),
    }
}
