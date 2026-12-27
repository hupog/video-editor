use super::{Scene, Unreadable, signed};
use audio::{Tape, VoiceCleaner, frames, time_of};
use domain::{Asset, CancelFlag, MediaError, TimeCode, TimeRange};
use media_io::{AudioFormat, SoundReader};
use std::ops::Range;
use std::path::Path;

const FORMAT: AudioFormat = AudioFormat {
    sample_rate: audio::SAMPLE_RATE,
    channels: 2,
};
const WARM_UP: usize = 1000;

pub(super) fn check(asset: &Asset) -> Result<(), MediaError> {
    SoundReader::open(&asset.path, TimeCode::ZERO, TimeCode::ZERO, FORMAT).map(drop)
}

fn readable<T>(
    result: Result<Option<T>, MediaError>,
    unreadable: Unreadable,
) -> Result<Option<T>, MediaError> {
    match result {
        Err(MediaError::Cancelled) => Err(MediaError::Cancelled),
        Err(error) if unreadable == Unreadable::Silence => {
            tracing::warn!(%error, "a clip will be silent");
            Ok(None)
        }
        other => other,
    }
}

pub(super) struct Recording<'a> {
    path: &'a Path,
    start: TimeCode,
    length: usize,
    clean: bool,
    unreadable: Unreadable,
    cancel: &'a CancelFlag,
    opened: Option<Opened<'a>>,
}

struct Opened<'a> {
    decoded: Decoded<'a>,
    cleaning: Option<Cleaning>,
}

struct Decoded<'a> {
    reader: Option<SoundReader>,
    later: Option<(i64, Vec<f32>)>,
    tape: Tape,
    unreadable: Unreadable,
    cancel: &'a CancelFlag,
}

struct Cleaning {
    cleaner: VoiceCleaner,
    cleaned: Tape,
    next: usize,
}

impl<'a> Recording<'a> {
    pub(super) fn new(scene: Scene<'a>, asset: &'a Asset, range: TimeRange, clean: bool) -> Self {
        Self {
            path: &asset.path,
            start: range.start(),
            length: frames(range.duration()),
            clean,
            unreadable: scene.unreadable,
            cancel: scene.cancel,
            opened: None,
        }
    }

    pub(super) const fn length(&self) -> usize {
        self.length
    }

    pub(super) fn close(&mut self) {
        self.opened = None;
    }

    fn open(&self, at: usize) -> Result<Opened<'a>, MediaError> {
        let warm = (at / VoiceCleaner::FRAME).saturating_sub(WARM_UP);
        let first = if self.clean {
            warm * VoiceCleaner::FRAME
        } else {
            at
        };
        let from = self.start + time_of(first);
        let reader = SoundReader::open(self.path, self.start, from, FORMAT);
        Ok(Opened {
            decoded: Decoded {
                reader: readable(reader.map(Some), self.unreadable)?,
                later: None,
                tape: Tape::starting(first),
                unreadable: self.unreadable,
                cancel: self.cancel,
            },
            cleaning: self.clean.then(|| Cleaning {
                cleaner: VoiceCleaner::default(),
                cleaned: Tape::starting(first),
                next: warm,
            }),
        })
    }

    pub(super) fn read(&mut self, range: Range<usize>) -> Result<&[[f32; 2]], MediaError> {
        if self.opened.is_none() {
            self.opened = Some(self.open(range.start)?);
        }
        let Some(Opened { decoded, cleaning }) = &mut self.opened else {
            return Ok(&[]);
        };
        if let Some(cleaning) = cleaning {
            cleaning.cleaned.forget(range.start);
            cleaning.fill(range.end, decoded, self.length)?;
            return Ok(cleaning.cleaned.get(range));
        }
        decoded.tape.forget(range.start);
        decoded.fill(range.end)?;
        Ok(decoded.tape.get(range))
    }
}

impl Decoded<'_> {
    fn fill(&mut self, until: usize) -> Result<(), MediaError> {
        while self.tape.end() < until {
            if self.later.is_none()
                && let Some(reader) = &mut self.reader
            {
                self.later = readable(reader.next_samples(self.cancel), self.unreadable)?;
                if self.later.is_none() {
                    self.reader = None;
                }
            }
            match self.later.take_if(|(at, _)| *at < signed(until)) {
                Some((at, values)) => self.tape.write(at, values.as_chunks::<2>().0),
                None => self.tape.silence(until),
            }
        }
        Ok(())
    }
}

impl Cleaning {
    fn fill(
        &mut self,
        until: usize,
        decoded: &mut Decoded<'_>,
        length: usize,
    ) -> Result<(), MediaError> {
        const FRAME: usize = VoiceCleaner::FRAME;
        while self.cleaned.end() < until {
            let start = self.next * FRAME;
            let range = start.min(length)..(start + FRAME).min(length);
            decoded.tape.forget(range.start);
            decoded.fill(range.end)?;
            let cleaned = self.cleaner.previous_cleaned(decoded.tape.get(range));
            if let Some(before) = start.checked_sub(FRAME) {
                self.cleaned.write(signed(before), &cleaned);
            }
            self.next += 1;
        }
        Ok(())
    }
}
