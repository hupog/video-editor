use super::{Core, Shared};
use crate::effects::preset;
use crate::manual::find;
use crate::mapping::{invalid, storage};
use async_trait::async_trait;
use contracts::{EffectPresetDto, EffectPresetService, Result, ServiceError};
use domain::{ClipId, EffectPreset, ProjectId};
use uuid::Uuid;

impl Shared {
    pub(super) fn effect_presets(&self) -> Result<Vec<EffectPreset>> {
        let saved = self.ports.settings.effect_presets();
        saved.map_err(storage("settings"))
    }
}

fn is_named(name: &str) -> impl Fn(&EffectPreset) -> bool {
    let wanted = name.to_lowercase();
    move |preset| preset.name.to_lowercase() == wanted
}

#[async_trait]
impl EffectPresetService for Core {
    async fn effect_presets(&self) -> Result<Vec<EffectPresetDto>> {
        self.shared.effect_presets()?.iter().map(preset).collect()
    }

    async fn save_effect_preset(&self, project: Uuid, clip: Uuid, name: String) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("the name is empty"));
        }
        let id = ProjectId::from_uuid(project);
        let (_, timeline) = self.shared.around(id, ClipId::from_uuid(clip))?;
        let effects = find(&timeline, clip)?.1.effects.clone();
        if effects.is_empty() {
            return Err(invalid("the clip has no effects"));
        }
        let preset = EffectPreset {
            name: name.into(),
            effects,
        };
        let settings = &self.shared.ports.settings;
        let saved = settings.change_effect_presets(&mut |presets| {
            presets.retain(|known| !is_named(name)(known));
            presets.push(preset.clone());
            true
        });
        saved.map(|_| ()).map_err(storage("settings"))
    }

    async fn forget_effect_preset(&self, name: String) -> Result<()> {
        let settings = &self.shared.ports.settings;
        let forgotten = settings.change_effect_presets(&mut |presets| {
            let before = presets.len();
            presets.retain(|known| !is_named(&name)(known));
            presets.len() < before
        });
        if forgotten.map_err(storage("settings"))? {
            Ok(())
        } else {
            Err(ServiceError::NotFound {
                entity: "effects".into(),
            })
        }
    }
}
