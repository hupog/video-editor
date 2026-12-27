use crate::ids::AssetId;
use crate::time::{FrameRate, TimeCode, TimeRange};
use crate::timeline::AssetFacts;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Video,
    Audio,
    Image,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaInfo {
    pub kind: MediaKind,
    pub duration: Option<TimeCode>,
    pub width: u32,
    pub height: u32,
    pub rotation_degrees: i32,
    pub frame_rate: Option<FrameRate>,
    pub has_audio: bool,
    pub is_hdr: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    pub id: AssetId,
    pub path: PathBuf,
    pub content_hash: String,
    pub info: MediaInfo,
}

impl Asset {
    pub fn facts(&self) -> AssetFacts {
        AssetFacts {
            duration: self.info.duration,
            has_video: self.info.kind != MediaKind::Audio,
            has_audio: self.info.has_audio,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptWord {
    pub text: String,
    pub range: TimeRange,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub text: String,
    pub range: TimeRange,
    pub words: Vec<TranscriptWord>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transcript {
    pub language: String,
    pub segments: Vec<TranscriptSegment>,
}

impl Transcript {
    pub fn words_within(&self, range: TimeRange) -> impl Iterator<Item = &TranscriptWord> {
        self.segments
            .iter()
            .flat_map(|segment| &segment.words)
            .filter(move |word| range.overlaps(&word.range))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Span(pub TimeRange);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Analysis {
    pub transcript: Transcript,
    pub silences: Vec<Span>,
    pub scene_cuts: Vec<TimeCode>,
    #[serde(default)]
    pub beats: Option<Vec<TimeCode>>,
}
