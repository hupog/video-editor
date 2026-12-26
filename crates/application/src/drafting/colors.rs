use super::Drafting;
use crate::colors::{dressed, named_look, placed};
use domain::{CameraLog, Clip, ClipId, ColorLook, ColorStep, EditCommand, SequenceId, ready_looks};

const GUIDE: &str = "color is a look name, optionally with its strength (\"Faded film 60\"); \"auto\" balances whites and exposure; \"match c2\" copies the color of another clip or still; \"camera s_log3\" (c_log3, v_log, d_log, none) reads log footage; \"none\" removes every step; or JSON, an array of up to 8 steps applied in order that replaces the current ones. A step has only the values to change: name, enabled, strength 0..1, exposure -3..3, contrast and saturation 0..2 (1 is untouched), temperature and tint -0.5..0.5, shadows and highlights -2..2, shadow_tint, midtone_tint and highlight_tint [r,g,b] -0.25..0.25, curves {light, red, green, blue: [[in,out],...] 0..1; hue_hue, hue_saturation, hue_light, saturation_saturation: [[place 0..1, change -1..1],...]; hue 0 red, 0.33 green, 0.67 blue}, tone {hue 0..360, width, saturation [low,high], light [low,high], softness, inverted} to change one color only (skin: hue 22, width 44, saturation [0.15,0.75]; sky: hue 210, width 70), mask {shape rectangle or ellipse, x, y, width, height, feather 0..1, inverted}.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Wanted {
    Balance,
    Clip(ClipId),
    Still(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Recolored {
    pub(crate) scope: Option<SequenceId>,
    pub(crate) clip: ClipId,
    pub(crate) wanted: Wanted,
}

#[derive(Default)]
pub(crate) struct Palette {
    pub(crate) looks: Vec<ColorLook>,
    pub(crate) stills: Vec<String>,
    pub(super) asked: Vec<Recolored>,
}

impl Palette {
    pub(super) const fn count(&self) -> usize {
        self.asked.len()
    }

    pub(super) fn forget_after(&mut self, count: usize) {
        self.asked.truncate(count);
    }
}

fn with_strength(text: &str) -> (&str, f32) {
    let split = text.rsplit_once(' ');
    let known = split.and_then(|(name, share)| {
        let share: f32 = share.trim_end_matches('%').parse().ok()?;
        (0.0..=100.0)
            .contains(&share)
            .then_some((name, share / 100.0))
    });
    known.unwrap_or((text, 1.0))
}

fn camera(name: &str) -> Result<CameraLog, String> {
    let found = serde_json::from_value(name.trim().to_lowercase().into());
    found.map_err(|_| "the camera is none, s_log3, c_log3, v_log or d_log".into())
}

impl Drafting {
    pub(crate) fn with_colors(self, looks: Vec<ColorLook>, stills: Vec<String>) -> Self {
        let palette = Palette {
            looks,
            stills,
            asked: Vec::new(),
        };
        Self { palette, ..self }
    }

    pub(crate) fn recolored(&self) -> &[Recolored] {
        &self.palette.asked
    }

    fn color_help(&self, clip: &Clip) -> String {
        let ready = ready_looks().into_iter().map(|(english, _)| english);
        let own = self.palette.looks.iter().map(|look| look.name.clone());
        let looks: Vec<_> = ready.chain(own).collect();
        let steps = serde_json::to_string(&clip.color_steps).unwrap_or_default();
        format!(
            "{GUIDE}\nlooks: {}\nstills: {}\nsteps of this clip: {steps}",
            looks.join(", "),
            self.palette.stills.join(", "),
        )
    }

    fn ask_color(&mut self, clip: ClipId, wanted: Wanted) {
        self.palette.asked.push(Recolored {
            scope: self.scope,
            clip,
            wanted,
        });
    }

    pub(super) fn recolor(&mut self, name: &str, asked: &str) -> Result<(), String> {
        let clip = self.target(name)?;
        let asked = asked.trim();
        let lower = asked.to_lowercase();
        if lower == "help" {
            return Err(self.color_help(&clip));
        }
        if self.is_protected(clip.id) {
            return Err("that clip is protected in this change".into());
        }
        if lower == "auto" {
            self.ask_color(clip.id, Wanted::Balance);
            return Ok(());
        }
        if let Some(source) = lower.strip_prefix("match ") {
            let is_wanted = |still: &&String| still.to_lowercase() == source.trim();
            let still = self.palette.stills.iter().find(is_wanted).cloned();
            let wanted = match still {
                Some(still) => Wanted::Still(still),
                None => Wanted::Clip(self.target(source.trim())?.id),
            };
            if wanted == Wanted::Clip(clip.id) {
                return Err("a clip cannot be matched to itself".into());
            }
            self.ask_color(clip.id, wanted);
            return Ok(());
        }
        let commands = if let Some(log) = lower.strip_prefix("camera ") {
            vec![EditCommand::SetCamera {
                clip: clip.id,
                camera: camera(log)?,
            }]
        } else if lower == "none" {
            vec![placed(&clip, Vec::new()).map_err(super::options::told)?]
        } else if asked.starts_with('[') {
            let steps: Vec<ColorStep> =
                serde_json::from_str(asked).map_err(|error| format!("{error}. {GUIDE}"))?;
            vec![placed(&clip, steps).map_err(super::options::told)?]
        } else {
            let (look, share) = with_strength(asked);
            let known = named_look(&self.palette.looks, asked).map(|look| (look, 1.0));
            let known =
                known.or_else(|| named_look(&self.palette.looks, look).map(|look| (look, share)));
            let (look, share) = known.ok_or_else(|| self.color_help(&clip))?;
            dressed(&clip, &look, share).map_err(super::options::told)?
        };
        self.edit(commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strength_follows_the_name_and_the_cameras_have_names() {
        assert_eq!(with_strength("Faded film 60").0, "Faded film");
        assert!((with_strength("Faded film 60%").1 - 0.6).abs() < 1e-6);
        assert_eq!(with_strength("Kodak 5000").0, "Kodak 5000");
        for (name, log) in [
            ("s_log3", CameraLog::SLog3),
            ("c_log3", CameraLog::CLog3),
            ("v_log", CameraLog::VLog),
            ("d_log", CameraLog::DLog),
            ("none", CameraLog::None),
        ] {
            assert_eq!(camera(name), Ok(log));
        }
        assert!(camera("arri").is_err());
    }
}
