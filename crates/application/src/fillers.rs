use crate::rhythm::{Chosen, music_ended_with};
use contracts::{PauseCutDto, PausesDto};
use domain::{
    Analyses, Analysis, AssetCatalog, Clip, ClipId, Content, Direction, Edge, EditCommand,
    KEPT_PAUSE, TimeCode, TimeRange, Timeline, TrackKind, TrimMode, Word,
};
use std::collections::HashSet;

const SHORTEST_CUT: TimeCode = TimeCode::from_millis(80);
const SHORTEST_SILENCE: TimeCode = TimeCode::from_millis(500);

struct Cut {
    start: TimeCode,
    end: TimeCode,
    fillers: Vec<String>,
    silence: bool,
}

pub(crate) struct Cleaned {
    pub(crate) commands: Vec<EditCommand>,
    pub(crate) cuts: Vec<PauseCutDto>,
}

fn has_beats(analysis: &Analysis) -> bool {
    let beats = analysis.beats.as_ref();
    beats.is_some_and(|beats| !beats.is_empty())
}

fn is_song(clip: &Clip, analysis: &Analysis) -> bool {
    clip.link.is_none() && has_beats(analysis)
}

fn is_music(analysis: &Analysis) -> bool {
    let mut segments = analysis.transcript.segments.iter();
    has_beats(analysis) || segments.all(|segment| segment.words.is_empty())
}

fn speakers<'a>(
    timeline: &'a Timeline,
    chosen: &Chosen,
    analyses: &'a Analyses,
) -> Vec<(&'a Clip, &'a Analysis)> {
    let mut links = HashSet::new();
    domain::audible(timeline)
        .filter(|clip| chosen.has(clip))
        .filter_map(|clip| match &clip.content {
            Content::Asset { asset_id, .. } => Some((clip, analyses.get(asset_id)?)),
            _ => None,
        })
        .filter(|(clip, analysis)| !is_song(clip, analysis))
        .filter(|(clip, _)| clip.link.is_none_or(|link| links.insert(link)))
        .collect()
}

fn is_over_another_voice(voices: &[(&Clip, &Analysis)], clip: &Clip, cut: &Cut) -> bool {
    voices.iter().any(|(other, analysis)| {
        let is_other = other.id != clip.id && (other.link.is_none() || other.link != clip.link);
        let speaks = |shown| analysis.transcript.words_within(shown).next().is_some();
        is_other
            && other.start < cut.end
            && cut.start < other.end()
            && other.source_range().is_some_and(speaks)
    })
}

fn reaching_the_edges(analysis: &Analysis, cut: Cut, shown: TimeRange) -> Cut {
    let margin = TimeCode::from_ticks(KEPT_PAUSE.ticks() / 2);
    let is_empty = |from, to| {
        let left = TimeRange::new(from, to);
        left.is_ok_and(|left| {
            left.duration() <= margin && analysis.transcript.words_within(left).next().is_none()
        })
    };
    let reaches_start = cut.start <= shown.start() || is_empty(shown.start(), cut.start);
    let reaches_end = cut.end >= shown.end() || is_empty(cut.end, shown.end());
    Cut {
        start: if reaches_start {
            shown.start()
        } else {
            cut.start
        },
        end: if reaches_end { shown.end() } else { cut.end },
        ..cut
    }
}

fn wanted(analysis: &Analysis, shown: TimeRange, pauses: PausesDto) -> Vec<Cut> {
    let mut found = Vec::new();
    if pauses.fillers {
        let inside =
            |range: TimeRange| shown.start() <= range.start() && range.end() <= shown.end();
        let fillers = domain::fillers(analysis).into_iter();
        found.extend(
            fillers
                .filter(|filler| inside(filler.range))
                .map(|filler| Cut {
                    start: filler.cut.start(),
                    end: filler.cut.end().min(shown.end()),
                    fillers: vec![filler.text],
                    silence: false,
                }),
        );
    }
    if pauses.silences {
        let silences = domain::long_silences(analysis).into_iter();
        let shown = silences.filter(|own| own.overlaps(&shown)).map(|own| Cut {
            start: own.start().max(shown.start()),
            end: own.end().min(shown.end()),
            fillers: Vec::new(),
            silence: true,
        });
        found.extend(shown.filter(|cut| cut.end - cut.start >= SHORTEST_SILENCE));
    }
    found.sort_by_key(|cut| cut.start);
    let found = found
        .into_iter()
        .map(|cut| reaching_the_edges(analysis, cut, shown));
    found.fold(Vec::new(), |mut merged: Vec<Cut>, cut| {
        match merged.last_mut() {
            Some(last) if cut.start <= last.end => {
                last.end = last.end.max(cut.end);
                last.fillers.extend(cut.fillers);
                last.silence |= cut.silence;
            }
            _ => merged.push(cut),
        }
        merged
    })
}

fn on_timeline(timeline: &Timeline, clip: &Clip, cut: Cut) -> Option<Cut> {
    let shown = clip.source_range()?;
    if clip.pace.direction != Direction::Forward {
        return None;
    }
    let rate = timeline.canvas().frame_rate;
    let place = |at: TimeCode| {
        if at <= shown.start() {
            clip.start
        } else if at >= shown.end() {
            clip.end()
        } else {
            rate.snap(clip.start + clip.elapsed_at(at).unwrap_or(clip.duration))
        }
    };
    let (start, end) = (place(cut.start), place(cut.end));
    let inside = clip.start <= start && end <= clip.end();
    (inside && end - start >= SHORTEST_CUT).then_some(Cut { start, end, ..cut })
}

fn plain(text: &str) -> String {
    let letters = text.chars().filter(|letter| letter.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

fn silenced_captions(timeline: &Timeline, cut: &Cut) -> Vec<EditCommand> {
    let is_cut = |clip: &Clip, word: &Word| {
        let middle = TimeCode::from_ticks(i64::midpoint(word.start.ticks(), word.end.ticks()));
        let at = clip.start + middle;
        cut.start <= at && at < cut.end && cut.fillers.contains(&plain(&word.text))
    };
    let captions = timeline
        .clips()
        .filter(|(track, _)| track.kind == TrackKind::Caption && !track.state.locked);
    captions
        .filter(|(_, clip)| clip.start < cut.end && cut.start < clip.end())
        .filter_map(|(_, clip)| {
            let Content::Caption { words, .. } = &clip.content else {
                return None;
            };
            let kept: Vec<_> = words
                .iter()
                .filter(|word| !is_cut(clip, word))
                .cloned()
                .collect();
            if kept.len() == words.len() {
                return None;
            }
            Some(if kept.is_empty() {
                EditCommand::RemoveClips {
                    clips: vec![clip.id],
                    ripple: false,
                }
            } else {
                EditCommand::SetCaptionWords {
                    clip: clip.id,
                    words: kept,
                }
            })
        })
        .collect()
}

fn removal(
    draft: &Timeline,
    id: ClipId,
    cut: &Cut,
    catalog: &AssetCatalog,
) -> Option<(Vec<EditCommand>, Timeline)> {
    let (_, clip) = draft.clip(id)?;
    let trim = |edge, delta| EditCommand::Trim {
        clip: id,
        edge,
        delta,
        mode: TrimMode::Ripple,
    };
    let remove = |clip| EditCommand::RemoveClips {
        clips: vec![clip],
        ripple: true,
    };
    let mut commands = silenced_captions(draft, cut);
    let last = match (cut.start <= clip.start, cut.end >= clip.end()) {
        (true, true) => remove(id),
        (true, false) => trim(Edge::Start, cut.end - clip.start),
        (false, true) => trim(Edge::End, cut.start - clip.end()),
        (false, false) => {
            commands.extend([cut.end, cut.start].map(|at| EditCommand::Split { clip: id, at }));
            let split = domain::apply(draft, &commands, catalog).ok()?;
            let (track, _) = split.clip(id)?;
            remove(track.clip_at(cut.start)?.id)
        }
    };
    commands.push(last);
    let next = domain::apply(draft, &commands, catalog).ok()?;
    Some((commands, next))
}

pub(crate) fn cleaned(
    timeline: &Timeline,
    chosen: &Chosen,
    pauses: PausesDto,
    analyses: &Analyses,
    catalog: &AssetCatalog,
) -> Cleaned {
    let voices = speakers(timeline, &Chosen::new(timeline, &[]), analyses);
    let mut wanted: Vec<_> = speakers(timeline, chosen, analyses)
        .into_iter()
        .filter_map(|(clip, analysis)| Some((clip, analysis, clip.source_range()?)))
        .flat_map(|(clip, analysis, shown)| {
            let cuts = wanted(analysis, shown, pauses).into_iter();
            let placed = cuts.filter_map(|cut| on_timeline(timeline, clip, cut));
            let alone: Vec<_> = placed
                .filter(|cut| !is_over_another_voice(&voices, clip, cut))
                .map(|cut| (clip.id, cut))
                .collect();
            alone
        })
        .collect();
    wanted.sort_by_key(|(_, cut)| std::cmp::Reverse(cut.start));
    let mut draft = timeline.clone();
    let mut cleaned = Cleaned {
        commands: Vec::new(),
        cuts: Vec::new(),
    };
    for (clip, cut) in wanted {
        let Some((commands, next)) = removal(&draft, clip, &cut, catalog) else {
            continue;
        };
        draft = next;
        cleaned.commands.extend(commands);
        cleaned.cuts.push(PauseCutDto {
            at_ticks: cut.start.ticks(),
            duration_ticks: (cut.end - cut.start).ticks(),
            fillers: cut.fillers,
            silence: cut.silence,
        });
    }
    let is_music = |asset| analyses.get(&asset).is_some_and(is_music);
    let shortened = music_ended_with(timeline, &draft, is_music);
    if domain::apply(&draft, &shortened, catalog).is_ok() {
        cleaned.commands.extend(shortened);
    }
    cleaned.cuts.reverse();
    cleaned
}

#[cfg(test)]
mod tests;
