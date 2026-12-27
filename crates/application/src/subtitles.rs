use crate::captioning::divided;
use crate::captions::{longest, moving_like};
use crate::manual::{caption_destination, caption_style, caption_track, retimed};
use crate::mapping::invalid;
use contracts::{Result, SubtitleFormatDto};
use domain::{
    Clip, ClipId, Content, EditCommand, Placement, TICKS_PER_SECOND, TextStyle, TimeCode,
    TimeRange, Timeline, TrackKind,
};
use std::fmt::Write;

pub(crate) const LARGEST_FILE: u64 = 5 * 1024 * 1024;
const MOST_CUES: usize = 5000;
const LONGEST_TEXT: usize = 1000;
const LAST_HOUR: i64 = 24;
const ARROW: &str = "-->";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cue {
    pub(crate) start: TimeCode,
    pub(crate) end: TimeCode,
    pub(crate) text: String,
}

#[derive(Debug, Default)]
pub(crate) struct Read {
    pub(crate) cues: Vec<Cue>,
    pub(crate) ignored: usize,
}

const WESTERN: [char; 32] = [
    '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž',
    '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{fffd}',
    'ž', 'Ÿ',
];

fn decoded(data: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<_> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|two| unit(*two))
            .collect();
        String::from_utf16_lossy(&units)
    };
    match data {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => str::from_utf8(data).map_or_else(
            |_| {
                let western = |byte: &u8| match byte {
                    0x80..=0x9F => WESTERN[usize::from(byte - 0x80)],
                    _ => char::from(*byte),
                };
                data.iter().map(western).collect()
            },
            str::to_owned,
        ),
    }
}

fn number(text: &str, longest: usize) -> Option<i64> {
    let is_plain = !text.is_empty()
        && text.len() <= longest
        && text.bytes().all(|digit| digit.is_ascii_digit());
    is_plain.then(|| text.parse().ok()).flatten()
}

pub(crate) fn moment(text: &str) -> Option<TimeCode> {
    let (whole, part) = text.split_once([',', '.']).unwrap_or((text, "0"));
    let mut parts = whole.rsplit(':');
    let seconds = number(parts.next()?, 2)?;
    let minutes = number(parts.next()?, 2)?;
    let hours = parts.next().map_or(Some(0), |hours| number(hours, 2))?;
    let digits = u32::try_from(part.len()).ok()?;
    let millis = number(part, 3)? * 1000 / 10_i64.checked_pow(digits)?;
    let is_real = seconds < 60 && minutes < 60 && hours < LAST_HOUR && parts.next().is_none();
    let all = ((hours * 60 + minutes) * 60 + seconds) * 1000 + millis;
    is_real.then(|| TimeCode::from_millis(all))
}

fn times(line: &str) -> Option<(TimeCode, TimeCode)> {
    let (start, rest) = line.split_once(ARROW)?;
    let end = rest.split_whitespace().next()?;
    let (start, end) = (moment(start.trim())?, moment(end)?);
    (end > start).then_some((start, end))
}

fn without_marks(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    let mut closed = ['>', '}'].map(|close| text.contains(close));
    while let Some(place) = rest.find(['<', '{']) {
        let (before, marked) = rest.split_at(place);
        kept.push_str(before);
        let inside = marked[1..].chars().next();
        let (kind, close, is_mark) = if marked.starts_with('<') {
            let is_mark =
                inside.is_some_and(|letter| letter == '/' || letter.is_ascii_alphanumeric());
            (0, '>', is_mark)
        } else {
            (1, '}', inside == Some('\\'))
        };
        let is_mark = is_mark && closed[kind];
        let end = is_mark.then(|| marked.find(close)).flatten();
        closed[kind] &= end.is_some() || !is_mark;
        let next = end.map_or(1, |end| end + 1);
        if end.is_none() {
            kept.push_str(&marked[..1]);
        }
        rest = &marked[next..];
    }
    kept.push_str(rest);
    [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&nbsp;", " "),
        ("&lrm;", ""),
        ("&rlm;", ""),
        ("&amp;", "&"),
    ]
    .into_iter()
    .fold(kept, |text, (coded, plain)| text.replace(coded, plain))
}

fn clean(lines: &[&str]) -> String {
    let text = without_marks(&lines.join(" "));
    let is_unsafe = |letter: char| {
        letter.is_control() || matches!(letter, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
    };
    let words = text.split_whitespace().map(|word| {
        let word: String = word.chars().filter(|letter| !is_unsafe(*letter)).collect();
        word
    });
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ").chars().take(LONGEST_TEXT).collect()
}

pub(crate) fn read(data: &[u8]) -> Result<Read> {
    let text = decoded(data).replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    let marks: Vec<_> = (0..lines.len())
        .filter(|index| lines[*index].contains(ARROW))
        .collect();
    if marks.len() > MOST_CUES {
        return Err(invalid(format!(
            "the file has more than {MOST_CUES} subtitles"
        )));
    }
    let mut found = Read::default();
    for (position, mark) in marks.iter().enumerate() {
        let next = marks.get(position + 1).copied().unwrap_or(lines.len());
        let own = &lines[mark + 1..next];
        let end = own.iter().position(|line| line.is_empty());
        let text = clean(&own[..end.unwrap_or(own.len())]);
        match times(lines[*mark]).filter(|_| !text.is_empty()) {
            Some((start, end)) => found.cues.push(Cue { start, end, text }),
            None => found.ignored += 1,
        }
    }
    found.cues.sort_by_key(|cue| cue.start);
    found.cues = in_turns(found.cues);
    if found.cues.is_empty() {
        return Err(invalid("the file has no subtitles that can be read"));
    }
    Ok(found)
}

fn in_turns(cues: Vec<Cue>) -> Vec<Cue> {
    let mut result: Vec<Cue> = Vec::with_capacity(cues.len());
    for cue in cues {
        match result.last_mut() {
            Some(last) if last.start == cue.start => {
                last.end = last.end.max(cue.end);
                let used = last.text.chars().count();
                let more = format!(" {}", cue.text);
                last.text.extend(more.chars().take(LONGEST_TEXT - used));
            }
            Some(last) => {
                last.end = last.end.min(cue.start);
                result.push(cue);
            }
            None => result.push(cue),
        }
    }
    result
}

pub(crate) fn placed(timeline: &Timeline, read: &mut Read) -> Result<Vec<EditCommand>> {
    let content = timeline
        .clips()
        .filter(|(track, _)| track.kind != TrackKind::Caption)
        .map(|(_, clip)| clip.end())
        .max();
    let limit = content.unwrap_or(TimeCode::from_millis(LAST_HOUR * 3_600_000));
    let known = caption_track(timeline);
    let style = caption_style(known);
    let design = timeline.text_style();
    let longest = design.line_letters.map(|_| longest(design));
    let before = read.cues.len();
    read.cues.retain(|cue| cue.start < limit);
    read.ignored += before - read.cues.len();
    if read.cues.is_empty() {
        return Err(invalid("every subtitle starts after the end of the video"));
    }
    let clips = read.cues.iter().flat_map(|cue| {
        let duration = cue.end.min(limit) - cue.start;
        let content = Content::Caption {
            words: retimed(&[], &cue.text, duration),
            style: style.clone(),
        };
        let clip = Clip::new(ClipId::generate(), cue.start, duration, content);
        longest.map_or_else(|| vec![clip.clone()], |longest| divided(&clip, longest))
    });
    let clips = moving_like(known, clips.collect());
    let mut commands = Vec::new();
    let track = caption_destination(timeline, &mut commands);
    commands.push(EditCommand::ClearCaptions {
        start: TimeCode::ZERO,
        end: timeline.duration(),
    });
    commands.push(EditCommand::AddClips {
        clips: clips.into_iter().map(|clip| (track, clip)).collect(),
        placement: Placement::Strict,
    });
    Ok(commands)
}

pub(crate) fn cues(timeline: &Timeline) -> Vec<Cue> {
    let flat = timeline.unnested();
    let mut cues: Vec<_> = flat
        .clips()
        .filter(|(track, clip)| track.kind == TrackKind::Caption && !clip.disabled)
        .filter_map(|(_, clip)| {
            let Content::Caption { words, .. } = &clip.content else {
                return None;
            };
            let words: Vec<_> = words.iter().map(|word| word.text.as_str()).collect();
            Some(Cue {
                start: clip.start,
                end: clip.end(),
                text: in_lines(&words, timeline.text_style()),
            })
        })
        .collect();
    cues.sort_by_key(|cue| cue.start);
    cues
}

pub(crate) fn within(cues: Vec<Cue>, part: TimeRange) -> Vec<Cue> {
    let cut = |cue: Cue| Cue {
        start: cue.start.max(part.start()) - part.start(),
        end: cue.end.min(part.end()) - part.start(),
        ..cue
    };
    let cut = cues.into_iter().map(cut);
    cut.filter(|cue| cue.start < cue.end).collect()
}

fn in_lines(words: &[&str], style: &TextStyle) -> String {
    let limit = style.line_letters.map_or(usize::MAX, usize::from);
    let mut text = String::new();
    let mut used = 0;
    for word in words {
        let length = word.chars().count();
        if used > 0 {
            let fits = used + 1 + length <= limit;
            text.push(if fits { ' ' } else { '\n' });
            used = if fits { used + 1 } else { 0 };
        }
        text.push_str(word);
        used += length;
    }
    text
}

fn clock(at: TimeCode, mark: char) -> String {
    let millis = at.ticks() / (TICKS_PER_SECOND / 1000);
    let (seconds, millis) = (millis / 1000, millis % 1000);
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    format!(
        "{hours:02}:{minutes:02}:{:02}{mark}{millis:03}",
        seconds % 60
    )
}

pub(crate) fn written(cues: &[Cue], format: SubtitleFormatDto) -> String {
    let mut text = String::new();
    if format == SubtitleFormatDto::Vtt {
        text.push_str("WEBVTT\n\n");
    }
    for (cue, number) in cues.iter().zip(1..) {
        let (mark, content) = match format {
            SubtitleFormatDto::Srt => (',', cue.text.replace(ARROW, "->")),
            SubtitleFormatDto::Vtt => {
                let safe = cue.text.replace('&', "&amp;").replace('<', "&lt;");
                ('.', safe.replace('>', "&gt;"))
            }
        };
        let (start, end) = (clock(cue.start, mark), clock(cue.end, mark));
        let _ = writeln!(text, "{number}\n{start} {ARROW} {end}\n{content}\n");
    }
    text
}

#[cfg(test)]
mod tests;
