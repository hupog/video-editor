use crate::manual::{Transcripts, add_track};
use crate::manual::{caption_destination, caption_style, caption_track, spoken_captions};
use domain::{
    AssetId, Clip, ClipId, Content, EditCommand, Placement, Sound, Speed, TimeCode, Timeline,
    Track, TrackId, TrackKind,
};

const VOICE_TRACK: &str = "Voz";
const LOWERED_DB: f32 = 12.0;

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
) -> Attached {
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
    commands.extend(lowered_under(timeline, &voice));
    let style = caption_style(caption_track(timeline));
    let spoken = spoken_captions(transcripts, &voice, &style);
    let has_captions = !spoken.is_empty();
    if has_captions {
        let captions = caption_destination(timeline, &mut commands);
        commands.extend(captions_over(captions, &voice, spoken));
    }
    Attached {
        commands,
        has_captions,
    }
}

fn lowered_under(timeline: &Timeline, voice: &Clip) -> impl Iterator<Item = EditCommand> {
    timeline
        .tracks()
        .iter()
        .filter(|track| track.kind == TrackKind::Audio && !track.state.locked && !is_voice(track))
        .flat_map(|track| &track.clips)
        .filter(|clip| overlaps(clip, voice) && clip.sound.duck_db <= 0.0)
        .map(|clip| EditCommand::SetSound {
            clip: clip.id,
            sound: Sound {
                duck_db: LOWERED_DB,
                ..clip.sound.clone()
            },
        })
}
