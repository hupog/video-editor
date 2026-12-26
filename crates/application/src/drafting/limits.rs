use super::Drafting;
use domain::{AssetCatalog, ClipId, EditCommand, Fence, TimeCode, Timeline, apply};
use serde_json::Value;
use std::fmt::Write;

#[derive(Clone, Debug)]
pub(crate) enum Limit {
    Clips(Vec<ClipId>),
    Range(TimeCode, TimeCode),
}

impl Drafting {
    pub(crate) fn limited(mut self, limit: &Limit) -> Result<Self, String> {
        let fence = match limit {
            Limit::Clips(clips) => Fence::around(&self.project, self.scope, clips),
            Limit::Range(start, end) => {
                let cuts = [start, end].map(|at| EditCommand::SplitAll { at: *at });
                self.edit(cuts.to_vec())?;
                let scope = self.scope;
                self.enter(scope)?;
                Fence::between(&self.project, self.scope, *start, *end)
            }
        };
        self.fence = Some(fence.ok_or("choose at least one clip")?);
        self.prepared = self.commands.len();
        Ok(self)
    }

    pub(crate) fn protected_base(&self) -> Option<&Timeline> {
        self.fence.as_ref().map(Fence::base)
    }

    pub(crate) fn respects_limits(&self) -> Result<(), String> {
        self.fence.as_ref().map_or(Ok(()), |fence| {
            fence.check(&self.project).map_err(|error| {
                format!("{error}; only the chosen part can change, what follows may only move")
            })
        })
    }

    pub(super) fn is_protected(&self, clip: ClipId) -> bool {
        self.fence
            .as_ref()
            .is_some_and(|fence| fence.protects(clip))
    }

    pub(crate) fn respects_limits_after(
        &self,
        commands: &[EditCommand],
        known: &AssetCatalog,
    ) -> Result<(), String> {
        let Some(fence) = &self.fence else {
            return Ok(());
        };
        let after = apply(&self.project, commands, known).map_err(|error| error.to_string())?;
        fence.check(&after).map_err(|error| error.to_string())
    }

    pub(super) fn call_within_limits(
        &mut self,
        name: &str,
        input: &Value,
    ) -> Result<String, String> {
        let saved = (
            self.project.clone(),
            self.commands.len(),
            self.clips.clone(),
            self.scope,
            self.outer.clone(),
        );
        let (style, followed) = (self.style.clone(), self.followed.len());
        let recolored = self.palette.asked.len();
        let result = self
            .call_tool(name, input)
            .and_then(|answer| self.respects_limits().map(|()| answer));
        if result.is_err() {
            let (project, commands, clips, scope, outer) = saved;
            self.project = project;
            self.commands.truncate(commands);
            if self.scope != scope {
                self.enter(scope)?;
            }
            self.outer = outer;
            self.clips = clips;
            self.style = style;
            self.followed.truncate(followed);
            self.palette.asked.truncate(recolored);
            self.look();
        }
        result
    }

    pub(super) fn first_protected_after(&self) -> Option<ClipId> {
        let fence = self.fence.as_ref().filter(|_| self.outer.is_empty())?;
        let main = self.timeline.track(self.main)?;
        main.clips
            .iter()
            .find(|clip| fence.is_after(clip.id))
            .map(|clip| clip.id)
    }

    pub(crate) fn describe_limits(&self) -> String {
        let Some(fence) = &self.fence else {
            return String::new();
        };
        let main = self.timeline.track(self.main);
        let clips: Vec<_> = main
            .into_iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| fence.contains(clip.id))
            .map(|clip| self.name_of(clip.id))
            .collect();
        let mut text = String::from("\n<limits>\nOnly a part of the edit can change");
        if !clips.is_empty() {
            let _ = write!(text, ": {}", clips.join(" "));
        }
        text.push_str(". Every other clip, the design and the caption style are protected: a tool that touches them is refused. New clips go inside that part.\n</limits>\n");
        text
    }
}
