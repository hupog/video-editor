mod path;
mod smooth;

#[cfg(test)]
mod tests;

pub use path::{CameraMove, CameraPath, MAX_CAMERA_STEPS, SeenFrame};

use crate::edit::{EditError, Outcome};
use crate::ids::ClipId;
use crate::time::{TimeCode, TimeRange};
use crate::timeline::{Clip, Content, SOURCE_TOLERANCE, Timeline, Violation};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

const MAX_PATHS: usize = 1000;
const USUAL: f32 = 0.98;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Steady {
    pub strength: f32,
    pub zoom: f32,
}

impl Steady {
    pub const MAX_ZOOM: f32 = 1.3;
    pub const USUAL_STRENGTH: f32 = 0.5;

    pub(crate) fn is_valid(self) -> bool {
        self.strength > 0.0 && self.strength <= 1.0 && (1.0..=Self::MAX_ZOOM).contains(&self.zoom)
    }

    pub fn is_at_the_limit(self) -> bool {
        self.zoom >= Self::MAX_ZOOM
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SteadyView {
    pub turn: f32,
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
}

impl SteadyView {
    pub fn source_of(self, [x, y]: [f32; 2], tallness: f32) -> [f32; 2] {
        let (sin, cos) = self.turn.sin_cos();
        let (across, down) = ((x - 0.5) / self.zoom, (y - 0.5) * tallness / self.zoom);
        [
            0.5 + across * cos - down * sin + self.x,
            0.5 + (across * sin + down * cos + self.y) / tallness,
        ]
    }

    pub fn shown_at(self, [x, y]: [f32; 2], tallness: f32) -> [f32; 2] {
        let (sin, cos) = self.turn.sin_cos();
        let (across, down) = (x - 0.5 - self.x, (y - 0.5) * tallness - self.y);
        [
            0.5 + (across * cos + down * sin) * self.zoom,
            0.5 + (down * cos - across * sin) * self.zoom / tallness,
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steadied {
    pub view: SteadyView,
    pub tallness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steadier<'a> {
    path: &'a CameraPath,
    steady: Steady,
}

impl Steadier<'_> {
    pub fn at(&self, source: TimeCode) -> Steadied {
        Steadied {
            view: smooth::view(self.path, self.steady, source),
            tallness: self.path.tallness(),
        }
    }
}

fn covers(path: &CameraPath, range: TimeRange) -> bool {
    path.range().start() <= range.start() + SOURCE_TOLERANCE
        && range.end() <= path.range().end() + SOURCE_TOLERANCE
}

fn shared(path: &CameraPath, range: TimeRange) -> TimeCode {
    path.range().end().min(range.end()) - path.range().start().max(range.start())
}

impl Timeline {
    pub fn camera_path(&self, clip: &Clip) -> Option<&Arc<CameraPath>> {
        let Content::Asset { asset_id, .. } = &clip.content else {
            return None;
        };
        let range = clip.source_range()?;
        self.paths
            .iter()
            .filter(|path| path.asset() == *asset_id)
            .max_by_key(|path| shared(path, range))
            .filter(|path| shared(path, range) > TimeCode::ZERO)
    }

    pub fn is_camera_known(&self, clip: &Clip) -> bool {
        let range = clip.source_range();
        self.camera_path(clip)
            .zip(range)
            .is_some_and(|(path, range)| covers(path, range))
    }

    pub fn steadier(&self, clip: &Clip) -> Option<Steadier<'_>> {
        let steady = clip.steady?;
        let path = self.camera_path(clip)?;
        Some(Steadier { path, steady })
    }

    pub fn steadied(&self, clip: &Clip, source: TimeCode) -> Option<Steadied> {
        self.steadier(clip).map(|own| own.at(source))
    }

    pub(crate) fn stabilise(
        &mut self,
        id: ClipId,
        strength: Option<f32>,
        path: Option<&Arc<CameraPath>>,
    ) -> Outcome {
        let (_, clip) = self.locate(id)?;
        if !matches!(clip.content, Content::Asset { .. }) {
            return Err(EditError::NotApplicable);
        }
        self.clip_mut(id)?.steady = None;
        if let Some(path) = path {
            self.paths
                .retain(|own| own.asset() != path.asset() || !covers(path, own.range()));
            self.paths.push(Arc::clone(path));
        }
        let Some(strength) = strength else {
            return Ok(());
        };
        let (_, clip) = self.locate(id)?;
        let zoom = self
            .camera_path(clip)
            .zip(clip.source_range())
            .map_or(1.0, |(path, range)| {
                smooth::zoom_needed(path, range, strength, USUAL)
            });
        self.clip_mut(id)?.steady = Some(Steady { strength, zoom });
        self.forget_unused_paths();
        Ok(())
    }

    fn forget_unused_paths(&mut self) {
        let used: HashSet<_> = self
            .scopes()
            .flatten()
            .flat_map(|track| &track.clips)
            .filter(|clip| clip.steady.is_some())
            .filter_map(|clip| self.camera_path(clip))
            .map(Arc::as_ptr)
            .collect();
        self.paths.retain(|path| used.contains(&Arc::as_ptr(path)));
    }

    pub(crate) fn check_paths(&self) -> Result<(), Violation> {
        let steps: usize = self.paths.iter().map(|path| path.len()).sum();
        if steps > MAX_CAMERA_STEPS || self.paths.len() > MAX_PATHS {
            return Err(Violation::TooMuchCamera);
        }
        Ok(())
    }
}
