use super::{Core, Shared, blocking, file_name};
use crate::exchange::{self, Found, LARGEST_FILE, Medium, Montage};
use crate::formats::{frame_rate, unused};
use crate::mapping::{self, invalid};
use async_trait::async_trait;
use contracts::{
    ExchangeKindDto, ExchangeReportDto, ExchangeService, ImportEditDto, MediaReferenceDto, Result,
};
use domain::{Asset, AssetId, EditCommand, MediaInfo, MediaKind, Origin, ProjectId, TimeCode};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

const MISSING: &str = "0000000000000000";
const KEY_DIGITS: usize = 64;
const MOST_FILES: usize = 20_000;

enum Place {
    Own(Asset),
    File(PathBuf),
    Nowhere,
}

fn kind_of(path: &Path) -> Result<ExchangeKindDto> {
    let extension = path.extension().unwrap_or_default().to_string_lossy();
    ExchangeKindDto::ALL
        .into_iter()
        .find(|kind| kind.extension().eq_ignore_ascii_case(&extension))
        .ok_or_else(|| invalid("only .fcpxml and .edl files can be imported"))
}

fn content(path: &Path) -> Result<String> {
    let unreadable = |error: std::io::Error| invalid(format!("the file cannot be read: {error}"));
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let mut bytes = Vec::new();
    file.take(LARGEST_FILE + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > LARGEST_FILE {
        return Err(invalid("the file is too large"));
    }
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|error| error.into_bytes().into_iter().map(char::from).collect());
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

fn files_in(folders: &[String]) -> Vec<(String, PathBuf)> {
    let listed = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok());
    listed
        .flatten()
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .take(MOST_FILES)
        .collect()
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn is_same_name(name: &str, other: &str) -> bool {
    name.to_lowercase() == other.to_lowercase()
        || !name.contains('.') && stem(other).to_lowercase() == name.to_lowercase()
}

struct Named<T> {
    whole: HashMap<String, T>,
    stems: HashMap<String, T>,
}

impl<T: Copy> Named<T> {
    fn of(items: impl Iterator<Item = (String, T)>) -> Self {
        let (mut whole, mut stems) = (HashMap::new(), HashMap::new());
        for (name, item) in items {
            whole.entry(name.to_lowercase()).or_insert(item);
            stems.entry(stem(&name).to_lowercase()).or_insert(item);
        }
        Self { whole, stems }
    }

    fn find(&self, name: &str) -> Option<T> {
        let key = name.to_lowercase();
        let by_stem = || self.stems.get(&key).filter(|_| !name.contains('.'));
        self.whole.get(&key).or_else(by_stem).copied()
    }
}

fn is_placeholder(asset: &Asset) -> bool {
    asset.content_hash.starts_with(MISSING)
}

fn covers(real: &MediaInfo, expected: &MediaInfo) -> bool {
    let is_long = match (real.duration, expected.duration) {
        (Some(real), Some(expected)) => real + TimeCode::from_millis(50) >= expected,
        _ => true,
    };
    let has_picture = |info: &MediaInfo| info.kind != MediaKind::Audio;
    is_long
        && (has_picture(real) || !has_picture(expected))
        && (real.has_audio || !expected.has_audio)
}

fn placeholder(id: ProjectId, medium: &Medium, montage: &Montage, position: usize) -> Asset {
    let key = format!("{id}/{}/{position}", medium.name);
    let mut content_hash = format!("{MISSING}{:x}", Sha256::digest(key));
    content_hash.truncate(KEY_DIGITS);
    let (width, height) = medium.size.or(montage.size).unwrap_or((1920, 1080));
    let until = exchange::used_until(montage, position);
    Asset {
        id: AssetId::generate(),
        path: Path::new("missing").join(&medium.name),
        content_hash,
        info: MediaInfo {
            kind: if medium.has_picture {
                MediaKind::Video
            } else {
                MediaKind::Audio
            },
            duration: Some(until.max(TimeCode::from_millis(40))),
            width,
            height,
            rotation_degrees: 0,
            frame_rate: medium.rate,
            has_audio: medium.has_sound,
            is_hdr: false,
        },
    }
}

impl Shared {
    fn project_name(&self, id: ProjectId) -> Result<String> {
        let projects = self.ports.projects.list();
        let projects = projects.map_err(mapping::storage("project"))?;
        let project = projects.into_iter().find(|project| project.id == id);
        Ok(project.map_or_else(String::new, |project| project.name))
    }

    fn export_edit(
        &self,
        id: ProjectId,
        kind: ExchangeKindDto,
        output: &str,
        replaces: bool,
    ) -> Result<ExchangeReportDto> {
        let output = std::path::absolute(output).map_err(|error| mapping::internal(&error))?;
        let is_named = output
            .extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(kind.extension()));
        let mut path = output.clone().into_os_string();
        if !is_named {
            path.push(format!(".{}", kind.extension()));
        }
        let mut path = PathBuf::from(path);
        if !(replaces && is_named) {
            path = unused(&path, kind.extension(), &HashSet::new());
        }
        let assets = self.assets(id)?;
        let timeline = self.with_history(id, |history| Ok(Arc::clone(history.timeline())))?;
        if timeline.clips().next().is_none() {
            return Err(invalid("the timeline is empty"));
        }
        let mut montage = exchange::taken(&self.project_name(id)?, &timeline, &assets);
        let text = exchange::written(kind, &mut montage).map_err(invalid)?;
        let partial = path.with_extension("partial");
        let partial = unused(&partial, "partial", &HashSet::new());
        std::fs::write(&partial, text)
            .and_then(|()| std::fs::rename(&partial, &path))
            .map_err(|error| invalid(format!("the file cannot be written: {error}")))?;
        let clips = montage.lanes.iter().map(|lane| lane.cuts.len()).sum();
        let media = montage.media.iter().map(|medium| MediaReferenceDto {
            name: medium.name.clone(),
            found: medium.place.is_file(),
        });
        Ok(ExchangeReportDto {
            name: montage.name.clone(),
            path: path.display().to_string(),
            clips,
            media: media.collect(),
            losses: montage.losses.listed(),
        })
    }

    fn read_edit(&self, id: ProjectId, edit: &ImportEditDto) -> Result<(Montage, Vec<Place>)> {
        let path = Path::new(&edit.path);
        let kind = kind_of(path)?;
        let current =
            self.with_history(id, |history| Ok(history.timeline().canvas().frame_rate))?;
        let rate = edit.frame_rate.map_or(current, frame_rate);
        let mut montage = exchange::read(kind, &content(path)?, rate).map_err(invalid)?;
        if montage.name.is_empty() {
            montage.name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into();
        }
        let own = self.assets(id)?;
        let files = files_in(&edit.folders);
        let usable = own.iter().filter(|asset| asset.path.is_file());
        let own = Named::of(usable.map(|asset| (file_name(asset), asset)));
        let near = Named::of(files.iter().map(|(name, path)| (name.clone(), path)));
        let places = montage.media.iter().map(|medium| {
            let mine = own.find(&medium.name).cloned().map(Place::Own);
            let file = || near.find(&medium.name).cloned().map(Place::File);
            mine.or_else(file).unwrap_or(Place::Nowhere)
        });
        let places = places.collect();
        Ok((montage, places))
    }

    fn check_edit(&self, id: ProjectId, edit: &ImportEditDto) -> Result<ExchangeReportDto> {
        let (montage, places) = self.read_edit(id, edit)?;
        let media = montage.media.iter().zip(&places);
        Ok(ExchangeReportDto {
            name: montage.name.clone(),
            path: edit.path.clone(),
            clips: montage.lanes.iter().map(|lane| lane.cuts.len()).sum(),
            media: media
                .map(|(medium, place)| MediaReferenceDto {
                    name: medium.name.clone(),
                    found: !matches!(place, Place::Nowhere),
                })
                .collect(),
            losses: montage.losses.listed(),
        })
    }

    fn import_edit(&self, id: ProjectId, edit: &ImportEditDto) -> Result<ExchangeReportDto> {
        let (montage, places) = self.read_edit(id, edit)?;
        let mut found = Vec::with_capacity(places.len());
        for (position, place) in places.into_iter().enumerate() {
            let read = match place {
                Place::Own(asset) => {
                    found.push(Found {
                        asset,
                        is_missing: false,
                    });
                    continue;
                }
                Place::File(path) => self
                    .read_asset(&path.to_string_lossy())
                    .inspect_err(|error| tracing::warn!(%error, "a file of the edit is not usable"))
                    .ok(),
                Place::Nowhere => None,
            };
            let is_missing = read.is_none();
            let medium = &montage.media[position];
            let mut asset = read.unwrap_or_else(|| placeholder(id, medium, &montage, position));
            asset.id = self
                .ports
                .projects
                .add_asset(id, &asset)
                .map_err(mapping::storage("project"))?;
            found.push(Found { asset, is_missing });
        }
        let (timeline, revision) = self.with_history(id, |history| {
            Ok((Arc::clone(history.timeline()), history.revision()))
        })?;
        let made = exchange::placed(&montage, &timeline, &found);
        if made.clips == 0 {
            return Err(invalid("the edit has nothing that can be placed"));
        }
        let commands: Vec<EditCommand> = made.commands;
        self.edit(id, revision, &commands, Origin::User)?;
        Ok(ExchangeReportDto {
            name: montage.name.clone(),
            path: edit.path.clone(),
            clips: made.clips,
            media: found
                .iter()
                .zip(&montage.media)
                .map(|(found, medium)| MediaReferenceDto {
                    name: medium.name.clone(),
                    found: !found.is_missing,
                })
                .collect(),
            losses: made.losses.listed(),
        })
    }

    pub(super) fn recovered(&self, id: ProjectId, asset: Asset) -> Result<Asset> {
        let own = self.assets(id)?;
        let name = file_name(&asset);
        let lost = own.into_iter().find(|lost| {
            is_placeholder(lost)
                && !lost.path.is_file()
                && is_same_name(&file_name(lost), &name)
                && covers(&asset.info, &lost.info)
        });
        let Some(lost) = lost else {
            return Ok(asset);
        };
        if let Some(credit) = self.credit(&asset)? {
            let kept = self.ports.settings.save_credit(&lost.content_hash, &credit);
            kept.map_err(mapping::storage("asset"))?;
        }
        Ok(Asset {
            content_hash: lost.content_hash,
            ..asset
        })
    }
}

#[async_trait]
impl ExchangeService for Core {
    async fn export_edit(
        &self,
        project: Uuid,
        kind: ExchangeKindDto,
        output: String,
        replaces: bool,
    ) -> Result<ExchangeReportDto> {
        let shared = Arc::clone(&self.shared);
        let id = ProjectId::from_uuid(project);
        blocking(move || shared.export_edit(id, kind, &output, replaces)).await
    }

    async fn check_edit(&self, project: Uuid, edit: ImportEditDto) -> Result<ExchangeReportDto> {
        let shared = Arc::clone(&self.shared);
        let id = ProjectId::from_uuid(project);
        blocking(move || shared.check_edit(id, &edit)).await
    }

    async fn import_edit(&self, project: Uuid, edit: ImportEditDto) -> Result<ExchangeReportDto> {
        let shared = Arc::clone(&self.shared);
        let id = ProjectId::from_uuid(project);
        blocking(move || shared.import_edit(id, &edit)).await
    }
}
