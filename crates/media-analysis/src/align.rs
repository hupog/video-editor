use domain::{Span, TimeCode, TimeRange, Transcript, TranscriptSegment, TranscriptWord};

const LONGEST_WORD: TimeCode = TimeCode::from_millis(1200);
const SHORTEST_WORD: TimeCode = TimeCode::from_millis(40);
const LEAD: TimeCode = TimeCode::from_millis(80);
const TAIL: TimeCode = TimeCode::from_millis(120);

pub fn align(transcript: &Transcript, pauses: &[Span]) -> Transcript {
    let words: Vec<&TranscriptWord> = transcript
        .segments
        .iter()
        .flat_map(|segment| &segment.words)
        .collect();
    let starts = starts(&words, pauses);
    let ranges: Vec<Option<TimeRange>> = starts
        .iter()
        .enumerate()
        .map(|(index, start)| {
            let latest = *start + LONGEST_WORD;
            let next = starts.get(index + 1).copied().unwrap_or(latest);
            let spoken = next.min(latest).max(*start + SHORTEST_WORD);
            let end = pauses
                .iter()
                .map(|pause| pause.0.start())
                .find(|pause| *pause >= *start + SHORTEST_WORD)
                .map_or(spoken, |pause| pause.min(spoken));
            TimeRange::new(*start, end).ok()
        })
        .collect();
    let mut remaining = words.iter().zip(ranges);
    let mut segments: Vec<TranscriptSegment> = Vec::new();
    for segment in &transcript.segments {
        let words: Vec<_> = remaining
            .by_ref()
            .take(segment.words.len())
            .filter_map(|(word, range)| {
                Some(TranscriptWord {
                    text: word.text.clone(),
                    range: range?,
                })
            })
            .collect();
        let (Some(first), Some(last)) = (words.first(), words.last()) else {
            continue;
        };
        if let Ok(range) = TimeRange::new(first.range.start(), last.range.end()) {
            segments.push(TranscriptSegment {
                text: segment.text.clone(),
                range,
                words,
            });
        }
    }
    add_margins(&mut segments);
    Transcript {
        language: transcript.language.clone(),
        segments,
    }
}

fn starts(words: &[&TranscriptWord], pauses: &[Span]) -> Vec<TimeCode> {
    let mut previous = TimeCode::ZERO;
    words
        .iter()
        .map(|word| {
            let heard = word.range.start().max(previous);
            let start = pauses
                .iter()
                .find(|pause| pause.0.contains(heard))
                .map_or(heard, |pause| pause.0.end());
            previous = start + SHORTEST_WORD;
            start
        })
        .collect()
}

fn add_margins(segments: &mut [TranscriptSegment]) {
    let spoken: Vec<_> = segments.iter().map(|segment| segment.range).collect();
    for (index, segment) in segments.iter_mut().enumerate() {
        let before = index
            .checked_sub(1)
            .map_or(TimeCode::ZERO, |previous| spoken[previous].end());
        let after = spoken.get(index + 1).map(TimeRange::start);
        let start = (segment.range.start() - LEAD).max(before);
        let end = segment.range.end() + TAIL;
        let end = after.map_or(end, |after| end.min(after));
        if let Ok(range) = TimeRange::new(start, end) {
            segment.range = range;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: i64, end: i64) -> TimeRange {
        TimeRange::new(TimeCode::from_millis(start), TimeCode::from_millis(end)).unwrap()
    }

    fn segment(from: i64, to: i64, words: &[(&str, i64, i64)]) -> TranscriptSegment {
        TranscriptSegment {
            text: "text".into(),
            range: range(from, to),
            words: words
                .iter()
                .map(|(text, start, end)| TranscriptWord {
                    text: (*text).into(),
                    range: range(*start, *end),
                })
                .collect(),
        }
    }

    fn times(range: TimeRange) -> (i64, i64) {
        (range.start().as_millis(), range.end().as_millis())
    }

    #[test]
    fn sentences_start_and_end_with_the_voice() {
        let transcript = Transcript {
            language: "es".into(),
            segments: vec![
                segment(0, 5000, &[("Hola", 200, 900), ("mundo.", 900, 5000)]),
                segment(5000, 8000, &[("Otra", 4000, 5300), ("vez.", 5300, 8000)]),
            ],
        };
        let pauses = [Span(range(1500, 4800)), Span(range(6000, 9000))];
        let aligned = align(&transcript, &pauses);
        let found: Vec<_> = aligned
            .segments
            .iter()
            .map(|segment| times(segment.range))
            .collect();
        assert_eq!(found, [(120, 1620), (4720, 6120)]);
        let words: Vec<_> = aligned.segments[1]
            .words
            .iter()
            .map(|word| times(word.range))
            .collect();
        assert_eq!(words, [(4800, 5300), (5300, 6000)]);
    }

    #[test]
    fn words_keep_their_order_even_with_equal_times() {
        let transcript = Transcript {
            language: "es".into(),
            segments: vec![segment(
                0,
                1000,
                &[("a", 100, 101), ("b", 100, 101), ("c", 100, 900)],
            )],
        };
        let aligned = align(&transcript, &[]);
        let starts: Vec<_> = aligned.segments[0]
            .words
            .iter()
            .map(|word| word.range.start().as_millis())
            .collect();
        assert_eq!(starts, [100, 140, 180]);
    }
}
