use super::{Core, Shared, blocking, catalog, fingerprint};
use crate::brand_store::BrandStore;
use crate::branding::{self, Branding, Media, Owned};
use crate::drafting::Drafting;
use crate::mapping::{self, brand as brand_mapping, invalid};
use async_trait::async_trait;
use contracts::{BrandFileDto, BrandFileKindDto, BrandKitDto, BrandService, Result, TimelineDto};
use domain::{
    Asset, AssetCatalog, AssetId, BrandFile, BrandKit, Brief, EditCommand, History, Origin,
    ProjectId, TimeCode, TimeRange, Timeline,
};
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

const SHORTEST_DRAFT: TimeCode = TimeCode::from_millis(1000);

impl Shared {
    fn store(&self) -> BrandStore<'_> {
        BrandStore {
            folder: &self.ports.brand_folder,
            probe: self.ports.probe.as_ref(),
            fonts: self.ports.fonts.as_ref(),
        }
    }

    pub(super) fn brand(&self) -> Result<BrandKit> {
        let kit = self.ports.settings.brand();
        Ok(kit
            .map_err(mapping::storage("settings"))?
            .unwrap_or_default())
    }

    fn save_brand(&self, kit: &BrandKit) -> Result<()> {
        self.ports
            .settings
            .save_brand(kit)
            .map_err(mapping::storage("settings"))
    }

    pub(super) fn owned(&self, assets: &[Asset]) -> Owned {
        Owned::among(assets, &self.ports.brand_folder)
    }

    pub(super) fn is_of_brand(&self, asset: &Asset) -> bool {
        branding::is_owned(asset, &self.ports.brand_folder)
    }

    fn read_media(&self, kit: &BrandKit) -> Result<Media> {
        let read = |file: &BrandFile| {
            let path = self.ports.brand_folder.join(&file.file);
            let content_hash =
                fingerprint(&path).map_err(|_| invalid("a brand file is missing"))?;
            let info = self.ports.probe.probe(&path).map_err(mapping::media)?;
            Ok(Asset {
                id: AssetId::generate(),
                path,
                content_hash,
                info,
            })
        };
        Ok(Media {
            logo: kit.logos.first().map(read).transpose()?,
            intro: kit.intro.as_ref().map(read).transpose()?,
            outro: kit.outro.as_ref().map(read).transpose()?,
        })
    }

    fn brand_media(&self, id: ProjectId, kit: &BrandKit) -> Result<Media> {
        let mut media = self.read_media(kit)?;
        let own = [&mut media.logo, &mut media.intro, &mut media.outro];
        for asset in own.into_iter().flatten() {
            let stored = self.ports.projects.add_asset(id, asset);
            asset.id = stored.map_err(mapping::storage("project"))?;
        }
        Ok(media)
    }

    fn branded(&self, id: ProjectId, timeline: &Timeline, texts: bool) -> Result<Vec<EditCommand>> {
        let kit = self.brand()?;
        let media = self.brand_media(id, &kit)?;
        let assets = self.assets(id)?;
        let branding = Branding {
            kit: &kit,
            media: &media,
            owned: &self.owned(&assets),
        };
        branding.applied(timeline, texts, &catalog(&assets))
    }

    fn unbranded(&self, id: ProjectId, timeline: &Timeline) -> Result<Vec<EditCommand>> {
        let owned = self.owned(&self.assets(id)?);
        Ok(branding::removed(timeline, &owned, &self.brand()?))
    }

    pub(super) fn set_branded(&self, id: ProjectId, branded: bool) -> Result<Arc<TimelineDto>> {
        if branded && self.brand()? == BrandKit::default() {
            return Err(invalid("the brand kit is empty"));
        }
        let (timeline, revision) = self.with_history(id, |history| {
            Ok((Arc::clone(history.timeline()), history.revision()))
        })?;
        let commands = if branded {
            self.branded(id, &timeline, true)?
        } else {
            self.unbranded(id, &timeline)?
        };
        self.edit(id, revision, &commands, Origin::User)
    }

    pub(super) fn start_branded(&self, id: ProjectId) {
        let started = self.brand().and_then(|kit| {
            if kit.files().next().is_some() {
                self.set_branded(id, true)?;
            }
            Ok(())
        });
        if let Err(error) = started {
            tracing::warn!(%error, "the new project starts without the brand");
        }
    }

    pub(super) fn brand_after(
        &self,
        id: ProjectId,
        drafting: &Drafting,
        extra: &[EditCommand],
        choice: Option<bool>,
    ) -> Vec<EditCommand> {
        let Some(branded) = choice else {
            return Vec::new();
        };
        let work = || {
            let known = catalog(&self.assets(id)?);
            let draft = domain::apply(drafting.whole(), extra, &known)
                .map_err(|error| mapping::edit(&error))?;
            if branded {
                self.branded(id, &draft, false)
            } else {
                self.unbranded(id, &draft)
            }
        };
        work().unwrap_or_else(|error| {
            tracing::warn!(%error, "the draft stays without the brand");
            Vec::new()
        })
    }

    pub(super) fn within_brand(&self, id: ProjectId, brief: &Brief) -> Result<Brief> {
        let timeline = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        let media = if timeline.is_branded() {
            self.read_media(&self.brand()?).unwrap_or_default()
        } else {
            Media::default()
        };
        let used = branding::length(&media, &timeline);
        let least = (brief.duration.start() - used).max(SHORTEST_DRAFT);
        let left = TimeRange::new(least, brief.duration.end() - used);
        Ok(match left {
            Ok(duration) if used > TimeCode::ZERO => Brief {
                duration,
                ..brief.clone()
            },
            _ => brief.clone(),
        })
    }

    pub(super) fn completed(
        &self,
        before: &Timeline,
        commands: &[EditCommand],
        assets: &[Asset],
        catalog: &AssetCatalog,
    ) -> Vec<EditCommand> {
        let mut all = commands.to_vec();
        let (Ok(kit), Ok(after)) = (self.brand(), domain::apply(before, commands, catalog)) else {
            return all;
        };
        let extra = branding::completed(before, &after, &self.owned(assets), &kit);
        if !extra.is_empty() && domain::apply(&after, &extra, catalog).is_ok() {
            all.extend(extra);
        }
        all
    }

    pub(super) fn described(&self, id: ProjectId, history: &History) -> Arc<TimelineDto> {
        let font = history.timeline().text_style().font.as_ref();
        let missing_font = font
            .filter(|font| !self.store().has(&font.file))
            .map(|font| font.name.clone());
        Arc::new(TimelineDto {
            missing_font,
            ..mapping::timeline(id, history)
        })
    }

    pub(super) fn start_after_intro(&self, id: ProjectId, timeline: &Timeline) -> Result<()> {
        if let Some(player) = &self.ports.player
            && let Some(at) = self.owned(&self.assets(id)?).first_free_moment(timeline)
        {
            player.seek(at);
        }
        Ok(())
    }

    pub(super) fn without_brand(&self, id: ProjectId, timeline: &Timeline) -> Result<Timeline> {
        let assets = self.assets(id)?;
        let commands = branding::cleared(timeline, &self.owned(&assets));
        let plain = domain::apply(timeline, &commands, &catalog(&assets));
        Ok(plain.unwrap_or_else(|_| timeline.clone()))
    }
}

#[async_trait]
impl BrandService for Core {
    async fn brand(&self) -> Result<BrandKitDto> {
        self.shared.brand().map(|kit| brand_mapping::kit(&kit))
    }

    async fn save_brand_kit(&self, kit: BrandKitDto) -> Result<()> {
        let kit = brand_mapping::kit_from(kit);
        self.shared.store().check(&kit)?;
        self.shared.save_brand(&kit)
    }

    async fn add_brand_file(&self, kind: BrandFileKindDto, path: String) -> Result<BrandFileDto> {
        let shared = Arc::clone(&self.shared);
        blocking(move || {
            let kind = brand_mapping::kind_from(kind);
            let added = shared.store().add(Path::new(&path), kind)?;
            Ok(brand_mapping::file(&added))
        })
        .await
    }

    async fn export_brand(&self, path: String) -> Result<()> {
        let shared = Arc::clone(&self.shared);
        blocking(move || {
            let kit = shared.brand()?;
            if kit == BrandKit::default() {
                return Err(invalid("the brand kit is empty"));
            }
            shared.store().export(&kit, Path::new(&path))
        })
        .await
    }

    async fn import_brand(&self, path: String) -> Result<BrandKitDto> {
        let shared = Arc::clone(&self.shared);
        blocking(move || {
            let accept = |kit: &BrandKit| shared.save_brand(kit);
            let kit = shared.store().import(Path::new(&path), accept)?;
            Ok(brand_mapping::kit(&kit))
        })
        .await
    }

    async fn set_branded(&self, project: Uuid, branded: bool) -> Result<Arc<TimelineDto>> {
        let shared = Arc::clone(&self.shared);
        blocking(move || shared.set_branded(ProjectId::from_uuid(project), branded)).await
    }
}
