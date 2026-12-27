use domain::{
    Clip, ClipId, Content, Direction, StyleId, TextStyle, TimeCode, TimeRange, Track, Transcript,
    Word,
};

const USUAL_LETTERS: usize = 24;
const MAX_GAP: TimeCode = TimeCode::from_millis(600);
const HOLD: TimeCode = TimeCode::from_millis(400);

pub(crate) fn longest(style: &TextStyle) -> usize {
    style.line_letters.map_or(USUAL_LETTERS, |letters| {
        usize::from(letters) * usize::from(style.caption_lines)
    })
}

pub(crate) fn moving_like(track: Option<&Track>, mut clips: Vec<Clip>) -> Vec<Clip> {
    if let Some(first) = track.and_then(|track| track.clips.first()) {
        for clip in &mut clips {
            clip.graphic.entrance = first.graphic.entrance;
            clip.graphic.exit = first.graphic.exit;
        }
    }
    clips
}

pub(crate) fn for_segment(
    transcript: &Transcript,
    source: TimeRange,
    at: TimeCode,
    (style, longest): (&StyleId, usize),
) -> Vec<Clip> {
    let mut groups: Vec<Vec<(String, TimeRange)>> = Vec::new();
    for word in transcript.words_within(source) {
        let Ok(range) = TimeRange::new(
            word.range.start().max(source.start()),
            word.range.end().min(source.end()),
        ) else {
            continue;
        };
        let text = word.text.trim();
        if text.is_empty() {
            continue;
        }
        let fits = groups.last().is_some_and(|group| {
            let length: usize = group
                .iter()
                .map(|(word, _)| word.chars().count() + 1)
                .sum::<usize>()
                + text.chars().count();
            group.last().is_some_and(|(previous, last)| {
                length <= longest
                    && range.start() - last.end() <= MAX_GAP
                    && !previous.ends_with(['.', '?', '!', '…'])
            })
        });
        let entry = (text.to_owned(), range);
        match groups.last_mut() {
            Some(group) if fits => group.push(entry),
            _ => groups.push(vec![entry]),
        }
    }
    groups.retain(|group| {
        let mut words = group.iter();
        words.any(|(word, _)| word.contains(char::is_alphanumeric))
    });
    let mut result: Vec<Clip> = Vec::new();
    let mut previous_end = TimeCode::ZERO;
    for group in groups {
        let (Some((_, first)), Some((_, last))) = (group.first(), group.last()) else {
            continue;
        };
        let start = first.start().max(previous_end);
        let end = last.end();
        if end <= start {
            continue;
        }
        previous_end = end;
        let words = group
            .iter()
            .map(|(text, range)| Word {
                text: text.clone(),
                start: (range.start() - start).max(TimeCode::ZERO),
                end: range.end() - start,
            })
            .collect();
        result.push(Clip::new(
            ClipId::generate(),
            at + start - source.start(),
            end - start,
            Content::Caption {
                words,
                style: style.clone(),
            },
        ));
    }
    hold(&mut result, at + source.duration());
    result
}

pub(crate) fn for_clip(
    transcript: &Transcript,
    clip: &Clip,
    design: (&StyleId, usize),
) -> Vec<Clip> {
    let (Content::Asset { .. }, Some(source)) = (&clip.content, clip.source_range()) else {
        return Vec::new();
    };
    if clip.pace.direction == Direction::Still {
        return Vec::new();
    }
    let shown = |time: TimeCode| clip.elapsed_at(source.start() + time).unwrap_or_default();
    let span = |start, end| {
        let (start, end) = (shown(start), shown(end));
        (
            start.min(end).max(TimeCode::ZERO),
            start.max(end).min(clip.duration),
        )
    };
    let mut placed: Vec<_> = for_segment(transcript, source, TimeCode::ZERO, design)
        .into_iter()
        .filter_map(|mut caption| {
            let from = caption.start;
            let (start, end) = span(from, caption.end());
            caption.start = clip.start + start;
            caption.duration = end - start;
            if let Content::Caption { words, .. } = &mut caption.content {
                for word in words.iter_mut() {
                    let (first, last) = span(from + word.start, from + word.end);
                    word.start = first - start;
                    word.end = last - start;
                }
                words.sort_by_key(|word| word.start);
            }
            (caption.duration > TimeCode::ZERO).then_some(caption)
        })
        .collect();
    placed.sort_by_key(|caption| caption.start);
    placed
}

fn hold(captions: &mut [Clip], limit: TimeCode) {
    let starts: Vec<_> = captions.iter().map(|caption| caption.start).collect();
    for (index, caption) in captions.iter_mut().enumerate() {
        let next = starts.get(index + 1).copied().unwrap_or(limit);
        caption.duration = (caption.end() + HOLD).min(next) - caption.start;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{TranscriptSegment, TranscriptWord};

    fn range(start: i64, end: i64) -> TimeRange {
        TimeRange::new(TimeCode::from_millis(start), TimeCode::from_millis(end)).unwrap()
    }

    fn transcript(words: &[(&str, i64, i64)]) -> Transcript {
        let words: Vec<_> = words
            .iter()
            .map(|(text, start, end)| TranscriptWord {
                text: (*text).into(),
                range: range(*start, *end),
            })
            .collect();
        Transcript {
            language: "es".into(),
            segments: vec![TranscriptSegment {
                text: String::new(),
                range: range(0, 100_000),
                words,
            }],
        }
    }

    fn texts(clips: &[Clip]) -> Vec<String> {
        clips
            .iter()
            .map(|clip| match &clip.content {
                Content::Caption { words, .. } => words
                    .iter()
                    .map(|word| word.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => String::new(),
            })
            .collect()
    }

    #[test]
    fn groups_words_into_short_lines_and_breaks_at_sentences() {
        let source = transcript(&[
            ("Cada", 1000, 1200),
            ("cierre", 1200, 1500),
            ("era", 1500, 1700),
            ("una", 1700, 1800),
            ("pesadilla.", 1800, 2400),
            ("Ahora", 2450, 2700),
            ("no.", 2700, 2900),
        ]);
        let clips = for_segment(
            &source,
            range(1000, 3000),
            TimeCode::from_millis(5000),
            (&StyleId::new("block"), USUAL_LETTERS),
        );
        assert_eq!(
            texts(&clips),
            ["Cada cierre era una", "pesadilla.", "Ahora no."]
        );
        assert_eq!(clips[0].start, TimeCode::from_millis(5000));
        assert_eq!(clips[2].start, TimeCode::from_millis(6450));
        assert_eq!(clips[1].end(), clips[2].start);
        assert_eq!(clips[2].end(), TimeCode::from_millis(7000));
    }

    #[test]
    fn words_outside_the_cut_are_left_out() {
        let source = transcript(&[("uno", 0, 500), ("dos", 600, 900), ("tres", 2000, 2300)]);
        let clips = for_segment(
            &source,
            range(550, 1500),
            TimeCode::ZERO,
            (&StyleId::new("block"), USUAL_LETTERS),
        );
        assert_eq!(texts(&clips), ["dos"]);
    }

    #[test]
    fn captions_follow_the_speed_of_the_clip() {
        let source = transcript(&[("uno.", 1000, 1400), ("dos.", 2000, 2400)]);
        let content = Content::Asset {
            asset_id: domain::AssetId::generate(),
            source_start: TimeCode::from_millis(1000),
            speed: domain::Speed::new(2, 1).unwrap(),
        };
        let clip = Clip::new(
            ClipId::generate(),
            TimeCode::from_millis(5000),
            TimeCode::from_millis(1000),
            content,
        );
        let clips = for_clip(&source, &clip, (&StyleId::new("block"), USUAL_LETTERS));
        assert_eq!(texts(&clips), ["uno.", "dos."]);
        assert_eq!(clips[0].start, TimeCode::from_millis(5000));
        assert_eq!(clips[1].start, TimeCode::from_millis(5500));
        assert!(clips[1].end() <= clip.end());
    }
}
