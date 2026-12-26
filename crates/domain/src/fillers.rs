use crate::media::{Analysis, TranscriptWord};
use crate::time::{TimeCode, TimeRange};

pub const KEPT_PAUSE: TimeCode = TimeCode::from_millis(300);
const LONG_SILENCE: TimeCode = TimeCode::from_millis(1000);
const ISOLATED: TimeCode = TimeCode::from_millis(250);
const LONGEST_FILLER: TimeCode = TimeCode::from_millis(1500);
const LONGEST_SPARE: TimeCode = TimeCode::from_millis(500);
const HUM: &str = "mm";
const SPANISH: [&str; 7] = ["eh", "em", "ehm", "um", "uh", "uhm", HUM];
const ENGLISH: [&str; 6] = ["uh", "um", "uhm", "erm", "ehm", HUM];
const DOUBTFUL_SPANISH: [&str; 4] = ["este", "esto", "bueno", "pues"];
const DOUBTFUL_ENGLISH: [&str; 3] = ["well", "so", "like"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filler {
    pub text: String,
    pub range: TimeRange,
    pub cut: TimeRange,
}

struct Neighbours {
    before: TimeCode,
    after: TimeCode,
}

fn plain(text: &str) -> String {
    let letters = text.chars().filter(|letter| letter.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

fn shortened(word: &str) -> String {
    if word.len() > 1 && word.chars().all(|letter| letter == 'm') {
        return HUM.into();
    }
    let mut letters: Vec<_> = word.chars().collect();
    letters.dedup();
    letters.into_iter().collect()
}

fn is_question_or_call(text: &str) -> bool {
    text.contains(['?', '¿', '!', '¡'])
}

fn trails_off(text: &str) -> bool {
    text.ends_with(['…', ',']) || text.ends_with("...")
}

fn is_filler(language: &str, text: &str, around: &Neighbours) -> bool {
    let (clear, doubtful): (&[&str], &[&str]) = match language {
        "es" => (&SPANISH, &DOUBTFUL_SPANISH),
        "en" => (&ENGLISH, &DOUBTFUL_ENGLISH),
        _ => return false,
    };
    let word = plain(text);
    let short = shortened(&word);
    let isolated = around.before >= ISOLATED && around.after >= ISOLATED;
    if is_question_or_call(text) {
        false
    } else if clear.contains(&short.as_str()) {
        short != HUM || isolated
    } else {
        doubtful.contains(&word.as_str()) && isolated && trails_off(text)
    }
}

fn placed(words: &[&TranscriptWord]) -> Vec<Option<(TimeCode, TimeCode)>> {
    let mut latest = TimeCode::ZERO;
    let before: Vec<_> = words
        .iter()
        .map(|word| {
            let previous = latest;
            latest = latest.max(word.range.end());
            previous
        })
        .collect();
    let mut earliest = TimeCode::from_ticks(i64::MAX);
    let mut after: Vec<_> = words
        .iter()
        .rev()
        .map(|word| {
            let next = earliest;
            earliest = earliest.min(word.range.start());
            next
        })
        .collect();
    after.reverse();
    let around = words.iter().zip(before.into_iter().zip(after));
    around
        .map(|(word, (before, after))| {
            let (start, end) = (word.range.start(), word.range.end());
            let in_order = before <= start && end <= after;
            let plausible = !start.is_negative() && word.range.duration() <= LONGEST_FILLER;
            (in_order && plausible).then_some((before, after))
        })
        .collect()
}

fn words(analysis: &Analysis) -> Vec<&TranscriptWord> {
    let segments = analysis.transcript.segments.iter();
    segments.flat_map(|segment| &segment.words).collect()
}

pub fn fillers(analysis: &Analysis) -> Vec<Filler> {
    let words = words(analysis);
    let places = placed(&words);
    words
        .iter()
        .zip(places)
        .filter_map(|(word, place)| {
            let (before, after) = place?;
            let (start, end) = (word.range.start(), word.range.end());
            let around = Neighbours {
                before: start - before,
                after: after - end,
            };
            if !is_filler(&analysis.transcript.language, &word.text, &around) {
                return None;
            }
            let kept = (KEPT_PAUSE - around.before).max(TimeCode::ZERO);
            let spare = (around.after - kept).max(TimeCode::ZERO).min(LONGEST_SPARE);
            Some(Filler {
                text: plain(&word.text),
                range: word.range,
                cut: TimeRange::new(start, end + spare).ok()?,
            })
        })
        .collect()
}

pub fn long_silences(analysis: &Analysis) -> Vec<TimeRange> {
    let words = words(analysis);
    if words.is_empty() {
        return Vec::new();
    }
    let margin = TimeCode::from_ticks(KEPT_PAUSE.ticks() / 2);
    let is_quiet = |range: &TimeRange| !words.iter().any(|word| word.range.overlaps(range));
    analysis
        .silences
        .iter()
        .map(|silence| silence.0)
        .filter(|range| range.duration() >= LONG_SILENCE && !range.start().is_negative())
        .filter(is_quiet)
        .filter_map(|range| TimeRange::new(range.start() + margin, range.end() - margin).ok())
        .collect()
}

#[cfg(test)]
mod tests;
