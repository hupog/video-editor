use crate::captions::longest;
use crate::manual::find;
use crate::mapping::invalid;
use contracts::{Result, TimelineCommandDto};
use domain::{
    Clip, ClipId, Content, EditCommand, Placement, TextStyle, TimeCode, Timeline, Track, TrackId,
    TrackKind, Word,
};
use uuid::Uuid;

pub(crate) const fn owns(request: &TimelineCommandDto) -> bool {
    matches!(
        request,
        TimelineCommandDto::FitCaptions { .. }
            | TimelineCommandDto::SplitCaption { .. }
            | TimelineCommandDto::JoinCaption { .. }
            | TimelineCommandDto::SetCaptionTimes { .. }
    )
}

pub(crate) fn commands(
    request: TimelineCommandDto,
    timeline: &Timeline,
) -> Result<Vec<EditCommand>> {
    match request {
        TimelineCommandDto::FitCaptions {
            line_letters,
            lines,
        } => {
            let style = TextStyle {
                line_letters,
                caption_lines: lines,
                ..timeline.text_style().clone()
            };
            Ok(fitted(timeline, style))
        }
        TimelineCommandDto::SplitCaption { clip, at_ticks } => {
            split(timeline, clip, at_ticks.map(TimeCode::from_ticks))
        }
        TimelineCommandDto::JoinCaption { clip } => join(timeline, clip),
        TimelineCommandDto::SetCaptionTimes {
            clip,
            start_ticks,
            end_ticks,
        } => {
            let range = (
                TimeCode::from_ticks(start_ticks),
                TimeCode::from_ticks(end_ticks),
            );
            retimed(timeline, clip, range)
        }
        other => unreachable!("{other:?} does not change captions"),
    }
}

fn words(clip: &Clip) -> Result<&[Word]> {
    match &clip.content {
        Content::Caption { words, .. } => Ok(words),
        _ => Err(invalid("this clip is not a caption")),
    }
}

fn with_words(clip: &Clip, words: Vec<Word>) -> Content {
    match &clip.content {
        Content::Caption { style, .. } => Content::Caption {
            words,
            style: style.clone(),
        },
        other => other.clone(),
    }
}

fn replaced(track: TrackId, old: Vec<ClipId>, new: Vec<Clip>) -> [EditCommand; 2] {
    [
        EditCommand::RemoveClips {
            clips: old,
            ripple: false,
        },
        EditCommand::AddClips {
            clips: new.into_iter().map(|clip| (track, clip)).collect(),
            placement: Placement::Strict,
        },
    ]
}

fn fitted(timeline: &Timeline, style: TextStyle) -> Vec<EditCommand> {
    let limit = style.line_letters.map(|_| longest(&style));
    let mut commands = vec![EditCommand::SetTextStyle { style }];
    let tracks = timeline
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Caption && !track.state.locked);
    for track in tracks {
        let long = track.clips.iter().filter_map(|clip| {
            let parts = divided(clip, limit?);
            (parts.len() > 1).then_some((clip.id, parts))
        });
        let (old, new): (Vec<_>, Vec<_>) = long.unzip();
        if !old.is_empty() {
            commands.extend(replaced(track.id, old, new.into_iter().flatten().collect()));
        }
    }
    commands
}

pub(crate) fn divided(clip: &Clip, limit: usize) -> Vec<Clip> {
    let Content::Caption { words, .. } = &clip.content else {
        return Vec::new();
    };
    let mut groups: Vec<(usize, Vec<Word>)> = Vec::new();
    for word in words {
        let length = word.text.chars().count();
        match groups.last_mut() {
            Some((used, group)) if *used + 1 + length <= limit => {
                *used += 1 + length;
                group.push(word.clone());
            }
            _ => groups.push((length, vec![word.clone()])),
        }
    }
    let mut starts: Vec<_> = groups
        .iter()
        .map(|(_, group)| group[0].start)
        .chain([clip.duration])
        .collect();
    starts[0] = TimeCode::ZERO;
    let parts = groups.into_iter().zip(starts.windows(2));
    parts
        .filter(|(_, edges)| edges[1] > edges[0])
        .map(|((_, mut group), edges)| {
            for word in &mut group {
                word.start = word.start - edges[0];
                word.end = word.end - edges[0];
            }
            Clip {
                id: ClipId::generate(),
                start: clip.start + edges[0],
                duration: edges[1] - edges[0],
                content: with_words(clip, group),
                ..clip.clone()
            }
        })
        .collect()
}

fn split(timeline: &Timeline, clip: Uuid, at: Option<TimeCode>) -> Result<Vec<EditCommand>> {
    let (track, clip) = find(timeline, clip)?;
    let middle = TimeCode::from_ticks(clip.duration.ticks() / 2);
    let wanted = at.map_or(middle, |at| at - clip.start);
    let all = words(clip)?;
    let edges = all.iter().enumerate().skip(1);
    let (place, edge) = edges
        .map(|(index, word)| (index, word.start))
        .filter(|(_, edge)| *edge > TimeCode::ZERO && *edge < clip.duration)
        .min_by_key(|(_, edge)| (edge.ticks() - wanted.ticks()).abs())
        .ok_or_else(|| invalid("this caption has only one word"))?;
    let (before, after) = all.split_at(place);
    let before = before.iter().map(|word| Word {
        end: word.end.min(edge),
        ..word.clone()
    });
    let after = after.iter().map(|word| Word {
        text: word.text.clone(),
        start: word.start - edge,
        end: word.end - edge,
    });
    let left = Clip {
        duration: edge,
        content: with_words(clip, before.collect()),
        ..clip.clone()
    };
    let right = Clip {
        id: ClipId::generate(),
        start: clip.start + edge,
        duration: clip.duration - edge,
        content: with_words(clip, after.collect()),
        ..clip.clone()
    };
    Ok(replaced(track.id, vec![clip.id], vec![left, right]).into())
}

fn neighbours<'a>(track: &'a Track, clip: &Clip) -> (Option<&'a Clip>, Option<&'a Clip>) {
    let position = track.clips.iter().position(|other| other.id == clip.id);
    let at = |index: Option<usize>| index.and_then(|index| track.clips.get(index));
    (
        at(position.and_then(|index| index.checked_sub(1))),
        at(position.map(|index| index + 1)),
    )
}

fn join(timeline: &Timeline, clip: Uuid) -> Result<Vec<EditCommand>> {
    let (track, clip) = find(timeline, clip)?;
    let next = neighbours(track, clip).1;
    let next = next.ok_or_else(|| invalid("there is no caption after this one"))?;
    let later = next.start - clip.start;
    let mut all = words(clip)?.to_vec();
    all.extend(words(next)?.iter().map(|word| Word {
        text: word.text.clone(),
        start: word.start + later,
        end: word.end + later,
    }));
    let joined = Clip {
        duration: next.end() - clip.start,
        content: with_words(clip, all),
        ..clip.clone()
    };
    Ok(replaced(track.id, vec![clip.id, next.id], vec![joined]).into())
}

fn retimed(
    timeline: &Timeline,
    clip: Uuid,
    (start, end): (TimeCode, TimeCode),
) -> Result<Vec<EditCommand>> {
    let (track, clip) = find(timeline, clip)?;
    let (before, after) = neighbours(track, clip);
    let start = start.max(before.map_or(TimeCode::ZERO, Clip::end));
    let end = after.map_or(end, |after| end.min(after.start));
    if end <= start {
        return Err(invalid("the caption must end after it starts"));
    }
    let duration = end - start;
    let scaled = |at: TimeCode| at.scaled(duration.ticks(), clip.duration.ticks());
    let words = words(clip)?.iter().map(|word| Word {
        text: word.text.clone(),
        start: scaled(word.start),
        end: scaled(word.end),
    });
    let changed = Clip {
        start,
        duration,
        content: with_words(clip, words.collect()),
        ..clip.clone()
    };
    Ok(replaced(track.id, vec![clip.id], vec![changed]).into())
}
