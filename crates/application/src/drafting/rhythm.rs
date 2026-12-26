use super::{Drafting, spec};
use crate::fillers::cleaned;
use crate::manual::{Transcripts, add_track};
use crate::rhythm::{Beats, Chosen, music_ended_with, on_beat};
use contracts::PausesDto;
use domain::{
    Analyses, Analysis, Animated, AssetId, Clip, ClipId, Content, Edge, EditCommand, Placement,
    Sound, Speed, TimeCode, ToolSpec, TrackId, TrackKind, TrimMode,
};
use schemars::JsonSchema;
use serde::Deserialize;
use std::fmt::Write;

const MUSIC_TRACK: &str = "Música";
const MUSIC_VOLUME_DB: i8 = -6;
const LOWERED_DB: f32 = 12.0;
const FADE_OUT: TimeCode = TimeCode::from_millis(1000);
const SHORTEST_MUSIC: TimeCode = TimeCode::from_millis(400);

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SetMusic {
    #[schemars(
        description = "A sound of the material, such as m1. An empty string removes the music."
    )]
    asset_ref: String,
    #[schemars(description = "Where the song starts to play, in its own milliseconds.")]
    #[serde(default)]
    source_in_ms: i64,
    #[schemars(description = "From -40 to 12. Omit for the usual volume under a voice.")]
    #[serde(default)]
    volume_db: Option<i8>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct CutOnBeat {
    #[schemars(description = "Clips whose cuts may move. An empty list means all of them.")]
    refs: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RemovePauses {
    #[schemars(description = "Clips to clean. An empty list means all of them.")]
    refs: Vec<String>,
    #[schemars(description = "True removes words such as eh, em, um and uh.")]
    filler_words: bool,
    #[schemars(description = "True shortens the silences of more than one second.")]
    long_silences: bool,
}

pub(crate) struct OnlySound {
    pub(crate) name: String,
    pub(crate) duration: Option<TimeCode>,
    pub(crate) analysis: Option<Analysis>,
    pub(crate) beats: Vec<TimeCode>,
}

impl OnlySound {
    fn is_music(&self) -> bool {
        let is_said = |analysis: &Analysis| {
            let mut segments = analysis.transcript.segments.iter();
            segments.any(|segment| segment.text.contains(char::is_alphanumeric))
        };
        let is_wordless = self.analysis.as_ref().is_some_and(|own| !is_said(own));
        !self.beats.is_empty() || is_wordless
    }
}

#[derive(Default)]
pub(crate) struct Sounds {
    known: Vec<(AssetId, OnlySound)>,
    placed: Option<ClipId>,
}

impl Sounds {
    fn music(&self) -> impl Iterator<Item = (String, AssetId, &OnlySound)> {
        let music = self.known.iter().filter(|(_, sound)| sound.is_music());
        music
            .zip(1_usize..)
            .map(|((id, sound), number)| (format!("m{number}"), *id, sound))
    }

    fn describe(&self) -> String {
        self.music()
            .fold(String::new(), |mut text, (name, _, sound)| {
                let length = sound.duration.map_or(0, TimeCode::as_millis);
                let _ = write!(text, "Music {name}: {} ({length} ms), ", sound.name);
                let first = sound.beats.first().map_or(0, |beat| beat.as_millis());
                let _ = match domain::tempo(&sound.beats) {
                    Some(tempo) => writeln!(text, "{tempo:.0} BPM, first beat at {first} ms"),
                    None => writeln!(text, "without a clear beat"),
                };
                text
            })
    }
}

pub(super) fn tools() -> [ToolSpec; 3] {
    [
        spec::<SetMusic>(
            "set_music",
            "Puts one song under the whole video, replacing the previous one. It gets lower under voices and ends with the video. Call it after placing the clips.",
        ),
        spec::<CutOnBeat>(
            "cut_on_beat",
            "Moves the cuts that are close to a beat of the music to that beat. The length of the video does not change and words are not cut. Call it after set_music.",
        ),
        spec::<RemovePauses>(
            "remove_pauses",
            "Cuts filler words and long silences out of the clips and closes the gaps. Clips are divided and get new refs.",
        ),
    ]
}

impl Drafting {
    #[must_use]
    pub(crate) fn with_sounds(mut self, known: Vec<(AssetId, OnlySound)>) -> Self {
        self.sounds.known = known;
        self
    }

    pub(super) fn describe_sounds(&self) -> String {
        self.sounds.describe()
    }

    fn song_clips(&self) -> Vec<(&str, &Clip)> {
        let songs: Vec<_> = self.sounds.music().collect();
        domain::music(&self.timeline)
            .filter_map(|(clip, asset)| {
                let (_, _, song) = songs.iter().find(|(_, id, _)| *id == asset)?;
                Some((song.name.as_str(), clip))
            })
            .collect()
    }

    pub(super) fn describe_music(&self) -> String {
        let songs = self.song_clips().into_iter();
        songs.fold(String::new(), |mut text, (name, clip)| {
            let (start, end) = (clip.start.as_millis(), clip.end().as_millis());
            let _ = writeln!(text, "Music: {name}, heard at {start}-{end} ms");
            text
        })
    }

    fn music_track(&mut self) -> Result<TrackId, String> {
        let known = self.timeline.tracks().iter().find(|track| {
            track.kind == TrackKind::Audio && track.name == MUSIC_TRACK && !track.state.locked
        });
        if let Some(track) = known {
            return Ok(track.id);
        }
        let id = TrackId::generate();
        self.edit(vec![add_track(id, TrackKind::Audio, MUSIC_TRACK)])?;
        Ok(id)
    }

    pub(super) fn set_music(&mut self, request: &SetMusic) -> Result<String, String> {
        self.atomically(|draft| draft.replace_music(request))
    }

    fn replace_music(&mut self, request: &SetMusic) -> Result<(), String> {
        let is_locked = |clip: &Clip| {
            let found = self.timeline.clip(clip.id);
            found.is_some_and(|(track, _)| track.state.locked)
        };
        let old: Vec<_> = self
            .song_clips()
            .into_iter()
            .filter(|(_, clip)| !is_locked(clip))
            .map(|(_, clip)| clip.id)
            .collect();
        if !old.is_empty() {
            self.edit(vec![EditCommand::RemoveClips {
                clips: old,
                ripple: false,
            }])?;
        }
        self.sounds.placed = None;
        if request.asset_ref.trim().is_empty() {
            return Ok(());
        }
        let clip = self.song(request)?;
        self.sounds.placed = Some(clip.id);
        let track = self.music_track()?;
        self.edit(vec![EditCommand::AddClips {
            clips: vec![(track, clip)],
            placement: Placement::Overwrite,
        }])
    }

    fn song(&self, request: &SetMusic) -> Result<Clip, String> {
        let volume = request.volume_db.unwrap_or(MUSIC_VOLUME_DB);
        if !(-40..=12).contains(&volume) {
            return Err("the volume goes from -40 to 12".into());
        }
        let wanted = &request.asset_ref;
        let (_, asset, song) = self
            .sounds
            .music()
            .find(|(name, _, song)| name == wanted || song.name == *wanted)
            .ok_or_else(|| format!("{wanted} is not a music of the material"))?;
        let start = TimeCode::from_millis(request.source_in_ms);
        let end = self.main_end();
        if end == TimeCode::ZERO {
            return Err("add the clips before the music".into());
        }
        let left = song.duration.map_or(end, |duration| duration - start);
        if start.is_negative() || left < SHORTEST_MUSIC {
            return Err("the song must start inside its own length".into());
        }
        let content = Content::Asset {
            asset_id: asset,
            source_start: start,
            speed: Speed::NORMAL,
        };
        let mut clip = Clip::new(ClipId::generate(), TimeCode::ZERO, end.min(left), content);
        clip.sound = Sound {
            gain_db: Animated::Fixed(f32::from(volume)),
            fade_out: FADE_OUT.min(clip.duration),
            duck_db: LOWERED_DB,
            ..Sound::default()
        };
        Ok(clip)
    }

    pub(super) fn fit_music(&mut self) -> Result<(), String> {
        let placed = self.sounds.placed.and_then(|id| self.timeline.clip(id));
        let commands = if let Some((_, clip)) = placed {
            let length = self.sounds.music().find_map(|(_, id, song)| {
                let is_this =
                    matches!(clip.content, Content::Asset { asset_id, .. } if asset_id == id);
                song.duration.filter(|_| is_this)
            });
            let source_start = clip
                .source_range()
                .map_or(TimeCode::ZERO, |range| range.start());
            let limit = length.map(|length| clip.start + (length - source_start));
            let end = limit.map_or(self.main_end(), |limit| limit.min(self.main_end()));
            let delta = end - clip.end();
            let edge = Edge::End;
            let (clip, mode) = (clip.id, TrimMode::Normal);
            let trim = EditCommand::Trim {
                clip,
                edge,
                delta,
                mode,
            };
            if delta == TimeCode::ZERO {
                Vec::new()
            } else {
                vec![trim]
            }
        } else {
            let songs: Vec<_> = self.sounds.music().map(|(_, id, _)| id).collect();
            music_ended_with(&self.base, &self.timeline, |asset| songs.contains(&asset))
        };
        if commands.is_empty() {
            return Ok(());
        }
        self.edit(commands)
    }

    fn chosen(&self, refs: &[String]) -> Result<Chosen, String> {
        let clips: Vec<_> = refs
            .iter()
            .map(|name| self.find(name).map(|clip| clip.id))
            .collect::<Result<_, _>>()?;
        Ok(Chosen::new(&self.timeline, &clips))
    }

    fn analyses(&self) -> Analyses {
        let sources = self.sources.values();
        let filmed = sources.filter_map(|(id, source)| Some((*id, source.analysis.clone()?)));
        let sounds = self.sounds.known.iter().filter_map(|(id, sound)| {
            let mut analysis = sound.analysis.clone()?;
            analysis.beats = Some(sound.beats.clone());
            Some((*id, analysis))
        });
        filmed.chain(sounds).collect()
    }

    pub(super) fn cut_on_beat(&mut self, request: &CutOnBeat) -> Result<String, String> {
        let known = self.sounds.known.iter();
        let beats: Beats = known
            .map(|(id, sound)| (*id, sound.beats.clone()))
            .collect();
        let analyses = self.analyses().into_iter();
        let transcripts: Transcripts = analyses.map(|(id, own)| (id, own.transcript)).collect();
        let chosen = self.chosen(&request.refs)?;
        let commands = on_beat(&self.timeline, &chosen, &beats, &transcripts, &self.catalog)?;
        let moved = commands.len();
        self.edit(commands)?;
        Ok(format!(
            "ok, {moved} cuts moved\n{}",
            self.describe_timeline()
        ))
    }

    pub(super) fn remove_pauses(&mut self, request: &RemovePauses) -> Result<String, String> {
        let pauses = PausesDto {
            fillers: request.filler_words,
            silences: request.long_silences,
        };
        let chosen = self.chosen(&request.refs)?;
        let analyses = self.analyses();
        let found = cleaned(&self.timeline, &chosen, pauses, &analyses, &self.catalog);
        if found.cuts.is_empty() {
            return Ok("ok, there was nothing to remove".into());
        }
        self.edit(found.commands)?;
        self.name_new_clips();
        let words: usize = found.cuts.iter().map(|cut| cut.fillers.len()).sum();
        let silences = found.cuts.iter().filter(|cut| cut.silence).count();
        Ok(format!(
            "ok, {words} filler words and {silences} silences removed\n{}\n{}",
            self.status(),
            self.describe_timeline()
        ))
    }
}
