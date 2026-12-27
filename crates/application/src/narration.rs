use crate::captions::{longest, moving_like};
use crate::manual::{Transcripts, add_track};
use crate::manual::{caption_destination, caption_style, caption_track, spoken_captions};
use domain::{
    AssetCatalog, AssetId, Clip, ClipId, Content, EditCommand, EditError, Placement, Sound, Speed,
    TimeCode, Timeline, Track, TrackId, TrackKind,
};
use std::collections::HashSet;

const VOICE_TRACK: &str = "Voz";
const LOWERED_DB: f32 = 12.0;
const LOWERING: TimeCode = TimeCode::from_millis(200);
const RAISING: TimeCode = TimeCode::from_millis(1000);
const SHORTEST_PIECE: TimeCode = TimeCode::from_millis(500);

fn is_voice(track: &Track) -> bool {
    track.kind == TrackKind::Audio && track.name == VOICE_TRACK
}

fn overlaps(clip: &Clip, other: &Clip) -> bool {
    clip.start < other.end() && other.start < clip.end()
}

pub(crate) fn voice_clips(timeline: &Timeline) -> impl Iterator<Item = &Clip> {
    timeline
        .tracks()
        .iter()
        .filter(|track| is_voice(track))
        .flat_map(|track| &track.clips)
}

pub(crate) fn captions_over(
    captions: TrackId,
    voice: &Clip,
    spoken: Vec<Clip>,
) -> [EditCommand; 2] {
    [
        EditCommand::ClearCaptions {
            start: voice.start,
            end: voice.end(),
        },
        EditCommand::AddClips {
            clips: spoken.into_iter().map(|clip| (captions, clip)).collect(),
            placement: Placement::Overwrite,
        },
    ]
}

pub(crate) struct Attached {
    pub(crate) commands: Vec<EditCommand>,
    pub(crate) has_captions: bool,
}

pub(crate) fn attach(
    timeline: &Timeline,
    (asset, duration): (AssetId, TimeCode),
    at: TimeCode,
    transcripts: &Transcripts,
    catalog: &AssetCatalog,
) -> Result<Attached, EditError> {
    let content = Content::Asset {
        asset_id: asset,
        source_start: TimeCode::ZERO,
        speed: Speed::NORMAL,
    };
    let voice = Clip::new(ClipId::generate(), at, duration, content);
    let mut commands = Vec::new();
    let free = timeline.tracks().iter().find(|track| {
        is_voice(track)
            && !track.state.locked
            && !track.clips.iter().any(|clip| overlaps(clip, &voice))
    });
    let track = free.map_or_else(
        || {
            let id = TrackId::generate();
            commands.push(add_track(id, TrackKind::Audio, VOICE_TRACK));
            id
        },
        |track| track.id,
    );
    commands.push(EditCommand::AddClips {
        clips: vec![(track, voice.clone())],
        placement: Placement::Strict,
    });
    commands.extend(lowered_under(timeline, &voice, transcripts, catalog)?);
    let known = caption_track(timeline);
    let design = (&caption_style(known), longest(timeline.text_style()));
    let spoken = moving_like(known, spoken_captions(transcripts, &voice, design));
    let has_captions = !spoken.is_empty();
    if has_captions {
        let captions = caption_destination(timeline, &mut commands);
        commands.extend(captions_over(captions, &voice, spoken));
    }
    Ok(Attached {
        commands,
        has_captions,
    })
}

fn competing<'a>(timeline: &'a Timeline, voice: &'a Clip) -> impl Iterator<Item = &'a Clip> {
    timeline
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Audio && !track.state.locked && !is_voice(track))
        .flat_map(|track| &track.clips)
        .filter(|clip| overlaps(clip, voice) && clip.sound.duck_db <= 0.0)
}

fn may_speak(clip: &Clip, transcripts: &Transcripts) -> bool {
    let (Content::Asset { asset_id, .. }, Some(source)) = (&clip.content, clip.source_range())
    else {
        return false;
    };
    transcripts.get(asset_id).is_none_or(|transcript| {
        transcript
            .words_within(source)
            .any(|word| word.text.contains(char::is_alphanumeric))
    })
}

fn can_be_split(timeline: &Timeline, clip: &Clip, at: TimeCode) -> bool {
    let is_free = |(track, other): (&Track, &Clip)| {
        clip.link.is_none()
            || other.link != clip.link
            || (!track.state.locked && other.start < at && at < other.end())
    };
    at - clip.start >= SHORTEST_PIECE
        && clip.end() - at >= SHORTEST_PIECE
        && timeline.clips().all(is_free)
}

fn lowered_under(
    timeline: &Timeline,
    voice: &Clip,
    transcripts: &Transcripts,
    catalog: &AssetCatalog,
) -> Result<Vec<EditCommand>, EditError> {
    let frames = timeline.canvas().frame_rate;
    let mut draft = timeline.clone();
    let mut commands = Vec::new();
    for edge in [voice.start - LOWERING, voice.end() + RAISING] {
        let at = frames.snap(edge);
        let mut divided = HashSet::new();
        let splits: Vec<_> = competing(&draft, voice)
            .filter(|clip| may_speak(clip, transcripts) && can_be_split(&draft, clip, at))
            .filter(|clip| clip.link.is_none_or(|link| divided.insert(link)))
            .map(|clip| EditCommand::Split { clip: clip.id, at })
            .collect();
        draft = domain::apply(&draft, &splits, catalog)?;
        commands.extend(splits);
    }
    commands.extend(competing(&draft, voice).map(|clip| EditCommand::SetSound {
        clip: clip.id,
        sound: Sound {
            duck_db: LOWERED_DB,
            ..clip.sound.clone()
        },
    }));
    Ok(commands)
}
