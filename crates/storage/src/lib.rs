mod calls;
mod files;

pub use files::DataFolder;

use domain::{
    AiChoices, Analysis, Asset, AssetId, BrandKit, Brief, ColorLook, Credit, Delta, DraftRecord,
    EditorialProfile, EffectPreset, Example, ExampleId, ExampleRepository, HistoryChange,
    ListChange, Origin, Post, Preference, Project, ProjectId, ProjectRepository, Revision,
    SettingsRepository, Still, StorageError, StoredProject, TextStyle, Timeline, ToolDefaults,
    ToolView, Version, VersionId, VoiceScript,
};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::available_parallelism;
use std::time::{Duration, Instant};
use uuid::Uuid;

const MIGRATIONS: &[&str] = &[include_str!("schema.sql"), include_str!("examples.sql")];
const DOCUMENT_VERSION: u32 = 1;
const BUSY_LIMIT: Duration = Duration::from_secs(5);
const BUSY_PAUSE: Duration = Duration::from_millis(5);
const FEWEST_STEPS: usize = 64;

type Result<T> = std::result::Result<T, StorageError>;

fn failed(error: impl std::error::Error + Send + Sync + 'static) -> StorageError {
    let error: Box<dyn std::error::Error + Send + Sync> = Box::new(error);
    let cause = error.downcast_ref::<rusqlite::Error>();
    if cause.and_then(rusqlite::Error::sqlite_error_code) == Some(ErrorCode::DiskFull) {
        StorageError::DiskFull
    } else {
        StorageError::Failed(error)
    }
}

#[derive(Serialize)]
struct Envelope<'a, T> {
    schema_version: u32,
    data: &'a T,
}

#[derive(Deserialize)]
struct Header {
    schema_version: u32,
}

#[derive(Deserialize)]
struct Opened<T> {
    schema_version: u32,
    data: T,
}

fn encode<T: Serialize>(data: &T) -> Result<String> {
    let envelope = Envelope {
        schema_version: DOCUMENT_VERSION,
        data,
    };
    serde_json::to_string(&envelope).map_err(failed)
}

fn decode<T: DeserializeOwned>(json: &str) -> Result<T> {
    let opened = serde_json::from_str::<Opened<T>>(json);
    let version = if let Ok(opened) = &opened {
        opened.schema_version
    } else {
        let header: Header = serde_json::from_str(json).map_err(failed)?;
        header.schema_version
    };
    if version != DOCUMENT_VERSION {
        return Err(StorageError::UnsupportedVersion(version));
    }
    opened.map(|opened| opened.data).map_err(failed)
}

type WrittenStep = (String, String);

fn decode_steps(written: &[WrittenStep]) -> Result<Vec<(Delta, Delta)>> {
    let decoded = |(forward, backward): &WrittenStep| Ok((decode(forward)?, decode(backward)?));
    let workers = available_parallelism().map_or(1, usize::from);
    let share = written.len().div_ceil(workers).max(FEWEST_STEPS);
    std::thread::scope(|scope| {
        let parts: Vec<_> = written
            .chunks(share)
            .map(|part| scope.spawn(move || part.iter().map(decoded).collect::<Result<Vec<_>>>()))
            .collect();
        let mut steps = Vec::with_capacity(written.len());
        for part in parts {
            steps.extend(part.join().unwrap_or_else(|panic| resume_unwind(panic))?);
        }
        Ok(steps)
    })
}

fn parse_id(text: &str) -> Result<Uuid> {
    Uuid::parse_str(text).map_err(failed)
}

fn use_write_ahead_log(connection: &Connection) -> rusqlite::Result<()> {
    let started = Instant::now();
    loop {
        match connection.execute_batch("PRAGMA journal_mode = WAL;") {
            Err(error)
                if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
                    && started.elapsed() < BUSY_LIMIT =>
            {
                std::thread::sleep(BUSY_PAUSE);
            }
            result => return result,
        }
    }
}

pub struct SqliteRepository {
    connection: Mutex<Connection>,
}

impl SqliteRepository {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path).map_err(failed)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory().map_err(failed)?)
    }

    fn prepare(mut connection: Connection) -> Result<Self> {
        connection.busy_timeout(BUSY_LIMIT).map_err(failed)?;
        use_write_ahead_log(&connection).map_err(failed)?;
        connection
            .execute_batch(
                "PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;",
            )
            .map_err(failed)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(failed)?;
        let applied: usize = transaction
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(failed)?;
        let pending = MIGRATIONS.get(applied..).ok_or_else(|| {
            StorageError::UnsupportedVersion(u32::try_from(applied).unwrap_or(u32::MAX))
        })?;
        for migration in pending {
            transaction.execute_batch(migration).map_err(failed)?;
        }
        transaction
            .pragma_update(None, "user_version", MIGRATIONS.len())
            .map_err(failed)?;
        transaction.commit().map_err(failed)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

fn setting<T: DeserializeOwned>(connection: &Connection, name: &str) -> Result<Option<T>> {
    let stored: Option<String> = connection
        .query_row("SELECT value FROM setting WHERE name = ?1", [name], |row| {
            row.get(0)
        })
        .optional()
        .map_err(failed)?;
    stored.as_deref().map(decode).transpose()
}

fn store_setting<T: Serialize>(connection: &Connection, name: &str, value: &T) -> Result<()> {
    connection
        .execute(
            "INSERT INTO setting (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            params![name, encode(value)?],
        )
        .map_err(failed)?;
    Ok(())
}

impl SqliteRepository {
    fn read_setting<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        setting(&self.connection(), name)
    }

    fn write_setting<T: Serialize>(&self, name: &str, value: &T) -> Result<()> {
        store_setting(&self.connection(), name, value)
    }

    fn change_list<T: Serialize + DeserializeOwned>(
        &self,
        name: &str,
        change: impl FnOnce(&Transaction<'_>, &mut Vec<T>) -> Result<bool>,
    ) -> Result<bool> {
        let mut connection = self.connection();
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(failed)?;
        let mut known = setting(&transaction, name)?.unwrap_or_default();
        let is_changed = change(&transaction, &mut known)?;
        if is_changed {
            store_setting(&transaction, name, &known)?;
            transaction.commit().map_err(failed)?;
        }
        Ok(is_changed)
    }
}

impl SettingsRepository for SqliteRepository {
    fn profile(&self) -> Result<Option<EditorialProfile>> {
        self.read_setting("editorial_profile")
    }

    fn save_profile(&self, profile: &EditorialProfile) -> Result<()> {
        self.write_setting("editorial_profile", profile)
    }

    fn cloud_consent(&self) -> Result<bool> {
        Ok(self.read_setting("cloud_consent")?.unwrap_or(false))
    }

    fn set_cloud_consent(&self, granted: bool) -> Result<()> {
        self.write_setting("cloud_consent", &granted)
    }

    fn ai_choices(&self) -> Result<Option<AiChoices>> {
        self.read_setting("ai_choices")
    }

    fn save_ai_choices(&self, choices: &AiChoices) -> Result<()> {
        self.write_setting("ai_choices", choices)
    }

    fn preferences(&self) -> Result<Vec<Preference>> {
        Ok(self.read_setting("preferences")?.unwrap_or_default())
    }

    fn save_preferences(&self, preferences: &[Preference]) -> Result<()> {
        self.write_setting("preferences", &preferences)
    }

    fn brand(&self) -> Result<Option<BrandKit>> {
        if let Some(kit) = self.read_setting("brand_kit")? {
            return Ok(Some(kit));
        }
        let style: Option<TextStyle> = self.read_setting("brand")?;
        Ok(style.map(|style| BrandKit::default().with_style(style)))
    }

    fn save_brand(&self, brand: &BrandKit) -> Result<()> {
        self.write_setting("brand_kit", brand)
    }

    fn last_draft(&self, project: ProjectId) -> Result<Option<Timeline>> {
        self.read_setting(&format!("last_draft/{project}"))
    }

    fn save_last_draft(&self, project: ProjectId, draft: &Timeline) -> Result<()> {
        self.write_setting(&format!("last_draft/{project}"), draft)
    }

    fn versions(&self, project: ProjectId) -> Result<Vec<Version>> {
        let known = self.read_setting(&format!("versions/{project}"))?;
        Ok(known.unwrap_or_default())
    }

    fn version(&self, id: VersionId) -> Result<Option<Timeline>> {
        self.read_setting(&format!("version/{id}"))
    }

    fn save_version(
        &self,
        project: ProjectId,
        version: &Version,
        timeline: &Timeline,
    ) -> Result<()> {
        self.change_list(&format!("versions/{project}"), |transaction, known| {
            known.push(version.clone());
            store_setting(transaction, &format!("version/{}", version.id), timeline)?;
            Ok(true)
        })?;
        Ok(())
    }

    fn forget_version(&self, project: ProjectId, id: VersionId) -> Result<()> {
        self.change_list(&format!("versions/{project}"), |transaction, known| {
            known.retain(|version: &Version| version.id != id);
            let name = format!("version/{id}");
            transaction
                .execute("DELETE FROM setting WHERE name = ?1", [name])
                .map_err(failed)?;
            Ok(true)
        })?;
        Ok(())
    }

    fn credit(&self, content_hash: &str) -> Result<Option<Credit>> {
        self.read_setting(&format!("credit/{content_hash}"))
    }

    fn save_credit(&self, content_hash: &str, credit: &Credit) -> Result<()> {
        self.write_setting(&format!("credit/{content_hash}"), credit)
    }

    fn voice_script(&self, project: ProjectId) -> Result<Option<VoiceScript>> {
        self.read_setting(&format!("voice_script/{project}"))
    }

    fn save_voice_script(&self, project: ProjectId, script: &VoiceScript) -> Result<()> {
        self.write_setting(&format!("voice_script/{project}"), script)
    }

    fn tool_view(&self, project: ProjectId) -> Result<Option<ToolView>> {
        self.read_setting(&format!("tool_view/{project}"))
    }

    fn save_tool_view(&self, project: ProjectId, view: &ToolView) -> Result<()> {
        self.write_setting(&format!("tool_view/{project}"), view)
    }

    fn tool_defaults(&self) -> Result<Option<ToolDefaults>> {
        self.read_setting("tool_defaults")
    }

    fn save_tool_defaults(&self, defaults: &ToolDefaults) -> Result<()> {
        self.write_setting("tool_defaults", defaults)
    }
    fn posts(&self, project: ProjectId) -> Result<Vec<Post>> {
        let posts = self.read_setting(&format!("posts/{project}"))?;
        Ok(posts.unwrap_or_default())
    }

    fn save_posts(&self, project: ProjectId, posts: &[Post]) -> Result<()> {
        self.write_setting(&format!("posts/{project}"), &posts)
    }

    fn effect_presets(&self) -> Result<Vec<EffectPreset>> {
        Ok(self.read_setting("effect_presets")?.unwrap_or_default())
    }

    fn change_effect_presets(&self, change: ListChange<'_, EffectPreset>) -> Result<bool> {
        self.change_list("effect_presets", |_, known| Ok(change(known)))
    }

    fn color_looks(&self) -> Result<Vec<ColorLook>> {
        Ok(self.read_setting("color_looks")?.unwrap_or_default())
    }

    fn change_color_looks(&self, change: ListChange<'_, ColorLook>) -> Result<bool> {
        self.change_list("color_looks", |_, known| Ok(change(known)))
    }

    fn stills(&self, project: ProjectId) -> Result<Vec<Still>> {
        let saved = self.read_setting(&format!("stills:{project}"))?;
        Ok(saved.unwrap_or_default())
    }

    fn change_stills(&self, project: ProjectId, change: ListChange<'_, Still>) -> Result<bool> {
        self.change_list(&format!("stills:{project}"), |_, known| Ok(change(known)))
    }
}

fn require_row(changed: usize) -> Result<()> {
    if changed == 0 {
        return Err(StorageError::NotFound);
    }
    Ok(())
}

fn store_step(
    transaction: &Transaction<'_>,
    project: &str,
    position: usize,
    (forward, backward, origin): (&Delta, &Delta, Origin),
) -> Result<()> {
    transaction
        .execute(
            "DELETE FROM history_step WHERE project_id = ?1 AND position >= ?2",
            params![project, position],
        )
        .map_err(failed)?;
    let origin = match origin {
        Origin::User => "user",
        Origin::Assistant => "assistant",
    };
    transaction
        .execute(
            "INSERT INTO history_step (project_id, position, origin, forward, backward) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![project, position, origin, encode(forward)?, encode(backward)?],
        )
        .map_err(failed)?;
    Ok(())
}

impl ProjectRepository for SqliteRepository {
    fn create(&self, project: &Project, timeline: &Timeline) -> Result<()> {
        self.connection()
            .execute(
                "INSERT INTO project (id, name, timeline) VALUES (?1, ?2, ?3)",
                params![project.id.to_string(), project.name, encode(timeline)?],
            )
            .map_err(failed)?;
        Ok(())
    }

    fn list(&self) -> Result<Vec<Project>> {
        let connection = self.connection();
        let mut statement = connection
            .prepare("SELECT id, name FROM project ORDER BY created_at DESC, id DESC")
            .map_err(failed)?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))
            .map_err(failed)?;
        rows.map(|row| {
            let (id, name) = row.map_err(failed)?;
            Ok(Project {
                id: ProjectId::from_uuid(parse_id(&id)?),
                name,
            })
        })
        .collect()
    }

    fn load(&self, id: ProjectId) -> Result<StoredProject> {
        let connection = self.connection();
        let key = id.to_string();
        let (name, revision, cursor, timeline): (String, u64, usize, String) = connection
            .query_row(
                "SELECT name, revision, cursor, timeline FROM project WHERE id = ?1",
                [&key],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(failed)?
            .ok_or(StorageError::NotFound)?;
        let mut statement = connection
            .prepare(
                "SELECT forward, backward FROM history_step WHERE project_id = ?1 ORDER BY position",
            )
            .map_err(failed)?;
        let rows = statement
            .query_map([&key], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(failed)?;
        let written: Vec<WrittenStep> = rows.collect::<rusqlite::Result<_>>().map_err(failed)?;
        drop(statement);
        drop(connection);
        Ok(StoredProject {
            project: Project { id, name },
            steps: decode_steps(&written)?,
            timeline: decode(&timeline)?,
            revision: Revision(revision),
            cursor,
        })
    }

    fn commit(
        &self,
        id: ProjectId,
        expected: Revision,
        timeline: &Timeline,
        cursor: usize,
        change: &HistoryChange,
    ) -> Result<()> {
        let mut connection = self.connection();
        let transaction = connection.transaction().map_err(failed)?;
        let key = id.to_string();
        let changed = transaction
            .execute(
                "UPDATE project SET timeline = ?1, cursor = ?2, revision = revision + 1 WHERE id = ?3 AND revision = ?4",
                params![encode(timeline)?, cursor, key, expected.0],
            )
            .map_err(failed)?;
        if changed == 0 {
            let exists = transaction
                .query_row("SELECT 1 FROM project WHERE id = ?1", [&key], |_| Ok(()))
                .optional()
                .map_err(failed)?;
            return Err(exists.map_or(StorageError::NotFound, |()| StorageError::Stale(expected)));
        }
        if let HistoryChange::Applied {
            forward,
            backward,
            origin,
        } = change
        {
            let position = cursor.saturating_sub(1);
            store_step(&transaction, &key, position, (forward, backward, *origin))?;
        }
        transaction.commit().map_err(failed)
    }

    fn add_asset(&self, project: ProjectId, asset: &Asset) -> Result<AssetId> {
        let mut connection = self.connection();
        let transaction = connection.transaction().map_err(failed)?;
        let path = asset.path.to_string_lossy();
        let stored: String = transaction
            .query_row(
                "INSERT INTO asset (id, path, content_hash, info) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (content_hash) DO UPDATE SET path = excluded.path, info = excluded.info
                 RETURNING id",
                params![
                    asset.id.to_string(),
                    path,
                    asset.content_hash,
                    encode(&asset.info)?
                ],
                |row| row.get(0),
            )
            .map_err(failed)?;
        transaction
            .execute(
                "INSERT OR IGNORE INTO project_asset (project_id, asset_id) VALUES (?1, ?2)",
                params![project.to_string(), stored],
            )
            .map_err(failed)?;
        transaction.commit().map_err(failed)?;
        Ok(AssetId::from_uuid(parse_id(&stored)?))
    }

    fn asset_path(&self, content_hash: &str) -> Result<Option<PathBuf>> {
        self.connection()
            .query_row(
                "SELECT path FROM asset WHERE content_hash = ?1",
                [content_hash],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map(|path| path.map(PathBuf::from))
            .map_err(failed)
    }

    fn assets(&self, project: ProjectId) -> Result<Vec<Asset>> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT asset.id, path, content_hash, info FROM asset
                 JOIN project_asset ON asset_id = asset.id WHERE project_id = ?1 ORDER BY asset.id",
            )
            .map_err(failed)?;
        let rows = statement
            .query_map([project.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(failed)?;
        rows.map(|row| {
            let (id, path, content_hash, info) = row.map_err(failed)?;
            Ok(Asset {
                id: AssetId::from_uuid(parse_id(&id)?),
                path: path.into(),
                content_hash,
                info: decode(&info)?,
            })
        })
        .collect()
    }

    fn save_analysis(&self, asset: AssetId, analysis: &Analysis) -> Result<()> {
        let changed = self
            .connection()
            .execute(
                "INSERT INTO analysis (asset_id, result) VALUES (?1, ?2)
                 ON CONFLICT (asset_id) DO UPDATE SET result = excluded.result",
                params![asset.to_string(), encode(analysis)?],
            )
            .map_err(failed)?;
        require_row(changed)
    }

    fn analysis(&self, asset: AssetId) -> Result<Option<Analysis>> {
        let stored: Option<String> = self
            .connection()
            .query_row(
                "SELECT result FROM analysis WHERE asset_id = ?1",
                [asset.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(failed)?;
        stored.as_deref().map(decode).transpose()
    }

    fn record_draft(&self, project: ProjectId, draft: &DraftRecord) -> Result<()> {
        let changed = self
            .connection()
            .execute(
                "INSERT INTO ai_draft (project_id, record) VALUES (?1, ?2)",
                params![project.to_string(), encode(draft)?],
            )
            .map_err(failed)?;
        require_row(changed)
    }

    fn last_brief(&self, project: ProjectId) -> Result<Option<Brief>> {
        let stored: Option<String> = self
            .connection()
            .query_row(
                "SELECT record FROM ai_draft WHERE project_id = ?1 ORDER BY id DESC LIMIT 1",
                [project.to_string()],
                |row| row.get(0),
            )
            .optional()
            .map_err(failed)?;
        let draft: Option<DraftRecord> = stored.as_deref().map(decode).transpose()?;
        Ok(draft.map(|draft| draft.brief))
    }
}

impl ExampleRepository for SqliteRepository {
    fn examples(&self) -> Result<Vec<Example>> {
        let connection = self.connection();
        let mut statement = connection
            .prepare("SELECT record FROM example ORDER BY created_at DESC, id DESC")
            .map_err(failed)?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(failed)?;
        rows.map(|row| decode(&row.map_err(failed)?)).collect()
    }

    fn save_example(&self, example: &Example) -> Result<()> {
        self.connection()
            .execute(
                "INSERT INTO example (id, record) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET record = excluded.record, created_at = excluded.created_at",
                params![example.id.to_string(), encode(example)?],
            )
            .map_err(failed)?;
        Ok(())
    }

    fn forget_example(&self, id: ExampleId) -> Result<()> {
        let connection = self.connection();
        let changed = connection
            .execute("DELETE FROM example WHERE id = ?1", [id.to_string()])
            .map_err(failed)?;
        connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(failed)?;
        require_row(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_told_apart_from_other_failures() {
        let repository = SqliteRepository::in_memory().unwrap();
        repository
            .connection()
            .execute_batch("PRAGMA max_page_count = 1;")
            .unwrap();
        let profile = EditorialProfile {
            notes: "long ".repeat(100_000),
            ..EditorialProfile::default()
        };
        let refused = repository.save_profile(&profile);
        assert!(
            matches!(refused, Err(StorageError::DiskFull)),
            "{refused:?}"
        );
        assert_eq!(repository.profile().unwrap(), None);
    }

    #[test]
    fn a_document_is_refused_for_its_version_before_its_content() {
        let read = |json: &str| decode::<bool>(json);
        assert!(read(r#"{"schema_version":1,"data":true}"#).unwrap());
        for data in ["true", "[7]"] {
            let newer = format!(r#"{{"schema_version":2,"data":{data}}}"#);
            assert!(matches!(
                read(&newer),
                Err(StorageError::UnsupportedVersion(2))
            ));
        }
        for wrong in [r#"{"schema_version":1,"data":[7]}"#, "true", "{", ""] {
            assert!(matches!(read(wrong), Err(StorageError::Failed(_))));
        }
    }

    #[test]
    fn a_design_saved_by_an_earlier_version_becomes_the_first_template() {
        let repository = SqliteRepository::in_memory().unwrap();
        assert!(repository.brand().unwrap().is_none());
        let old = serde_json::json!({
            "fill": [1, 2, 3], "accent": [4, 5, 6], "size": 1.5, "caption_height": 0.6,
        });
        repository.write_setting("brand", &old).unwrap();
        let kit = repository.brand().unwrap().unwrap();
        assert_eq!(kit.templates[0].style.fill, [1, 2, 3]);
        let named = BrandKit {
            name: "Mía".into(),
            ..kit
        };
        repository.save_brand(&named).unwrap();
        assert_eq!(repository.brand().unwrap(), Some(named));
    }
    #[test]
    fn versions_saved_at_once_by_two_programs_are_all_kept() {
        const EACH: usize = 25;
        let folder = tempfile::TempDir::new().unwrap();
        let path = folder.path().join("data.db");
        let project = ProjectId::generate();
        let timeline = Timeline::new(domain::SequenceId::generate(), domain::Canvas::VERTICAL);
        let timeline = timeline.unwrap();
        let programs = [(); 2].map(|()| SqliteRepository::open(&path).unwrap());
        std::thread::scope(|scope| {
            for program in &programs {
                scope.spawn(|| {
                    for index in 0..EACH {
                        let version = Version {
                            id: VersionId::generate(),
                            name: index.to_string(),
                            saved_ms: 0,
                            duration: timeline.duration(),
                            clips: 0,
                        };
                        program.save_version(project, &version, &timeline).unwrap();
                    }
                });
            }
        });
        let known = programs[0].versions(project).unwrap();
        assert_eq!(known.len(), 2 * EACH);
        programs[1].forget_version(project, known[0].id).unwrap();
        assert_eq!(programs[0].versions(project).unwrap(), known[1..]);
        assert!(programs[0].version(known[0].id).unwrap().is_none());
    }

    #[test]
    fn stills_looks_and_effects_saved_at_once_by_two_programs_are_all_kept() {
        const EACH: usize = 25;
        let folder = tempfile::TempDir::new().unwrap();
        let path = folder.path().join("data.db");
        let project = ProjectId::generate();
        let timeline = Timeline::new(domain::SequenceId::generate(), domain::Canvas::VERTICAL);
        let timeline = timeline.unwrap();
        let programs = [(); 2].map(|()| SqliteRepository::open(&path).unwrap());
        std::thread::scope(|scope| {
            for program in &programs {
                scope.spawn(|| {
                    for index in 0..EACH {
                        let name = index.to_string();
                        let still = Still {
                            name: name.clone(),
                            at: domain::TimeCode::ZERO,
                            timeline: timeline.clone(),
                        };
                        let look = ColorLook {
                            name: name.clone(),
                            base: None,
                            steps: Vec::new(),
                        };
                        let preset = EffectPreset {
                            name,
                            effects: Vec::new(),
                        };
                        let kept = program.change_stills(project, &mut |known| {
                            known.push(still.clone());
                            true
                        });
                        assert!(kept.unwrap());
                        let kept = program.change_color_looks(&mut |known| {
                            known.push(look.clone());
                            true
                        });
                        assert!(kept.unwrap());
                        let kept = program.change_effect_presets(&mut |known| {
                            known.push(preset.clone());
                            true
                        });
                        assert!(kept.unwrap());
                    }
                });
            }
        });
        assert_eq!(programs[0].stills(project).unwrap().len(), 2 * EACH);
        assert_eq!(programs[0].color_looks().unwrap().len(), 2 * EACH);
        assert_eq!(programs[0].effect_presets().unwrap().len(), 2 * EACH);
        let refused = programs[0].change_stills(project, &mut |known| {
            known.clear();
            false
        });
        assert!(!refused.unwrap());
        assert_eq!(programs[1].stills(project).unwrap().len(), 2 * EACH);
    }
}
