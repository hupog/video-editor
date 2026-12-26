use domain::{OwnFiles, SpaceUse, StoredFile, UNFINISHED_PREFIX, UNFINISHED_SUFFIX};
use std::fs::{File, FileTimes, Metadata, OpenOptions, read_dir, remove_file, symlink_metadata};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};
use uuid::Uuid;

const LIGHT_COPIES: &str = "light-copies";
const WEB_MEDIA: &str = "web-media";
const SPEECH_MODELS: &str = "models";
const LOGS: &str = "logs";
const DATABASE: &str = "projects.sqlite";
const IN_USE: &str = "in-use.lock";
const HASH_LETTERS: usize = 64;
const MARK_LETTERS: usize = 8;
const ABANDONED_AFTER: Duration = Duration::from_mins(10);

pub struct DataFolder {
    root: PathBuf,
    presence: Mutex<Option<File>>,
}

struct Entry {
    name: String,
    path: PathBuf,
    metadata: Metadata,
}

fn is_real_folder(path: &Path) -> bool {
    symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

fn entries(folder: &Path) -> Vec<Entry> {
    if !is_real_folder(folder) {
        return Vec::new();
    }
    let Ok(found) = read_dir(folder) else {
        return Vec::new();
    };
    found
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            Some(Entry {
                name: entry.file_name().into_string().ok()?,
                metadata: symlink_metadata(&path).ok()?,
                path,
            })
        })
        .collect()
}

fn files(folder: &Path) -> impl Iterator<Item = Entry> + use<> {
    entries(folder)
        .into_iter()
        .filter(|entry| entry.metadata.is_file())
}

fn is_hexadecimal(text: &str, letters: usize) -> bool {
    text.len() == letters
        && text
            .bytes()
            .all(|letter| matches!(letter, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_light_copy(name: &str) -> bool {
    name.strip_suffix(".mp4")
        .is_some_and(|hash| is_hexadecimal(hash, HASH_LETTERS))
}

fn is_download(name: &str) -> bool {
    let Some((stem, ending)) = name.rsplit_once('.') else {
        return false;
    };
    let (title, mark) = stem.rsplit_once('-').unwrap_or(("", stem));
    is_hexadecimal(mark, MARK_LETTERS)
        && ending.chars().all(|letter| letter.is_ascii_alphanumeric())
        && title
            .chars()
            .all(|letter| letter.is_alphanumeric() || letter == '-')
}

fn is_project(name: &str) -> bool {
    Uuid::parse_str(name).is_ok_and(|id| id.to_string() == name)
}

fn is_unfinished_download(name: &str) -> bool {
    name.strip_prefix(UNFINISHED_PREFIX)
        .and_then(|rest| rest.strip_suffix(UNFINISHED_SUFFIX))
        .is_some_and(|mark| {
            !mark.is_empty() && mark.chars().all(|letter| letter.is_ascii_alphanumeric())
        })
}

fn is_unfinished_copy(name: &str) -> bool {
    name.strip_suffix(UNFINISHED_SUFFIX)
        .is_some_and(is_light_copy)
}

fn is_abandoned(entry: &Entry) -> bool {
    entry
        .metadata
        .modified()
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|elapsed| elapsed >= ABANDONED_AFTER)
}

fn stored(name: String, entry: Entry) -> StoredFile {
    StoredFile {
        name,
        path: entry.path,
        bytes: entry.metadata.len(),
        used_at: entry.metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
    }
}

fn remove_regular(folder: &Path, name: &str) -> bool {
    files(folder)
        .find(|entry| entry.name == name)
        .is_some_and(|entry| remove_file(entry.path).is_ok())
}

fn bytes(folder: &Path) -> u64 {
    files(folder).map(|entry| entry.metadata.len()).sum()
}

fn release(presence: &File) {
    if presence.unlock().is_err() {
        tracing::trace!("there was nothing to release");
    }
}

impl DataFolder {
    pub fn open(root: &Path) -> Self {
        let presence = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join(IN_USE))
            .ok();
        let folder = Self {
            root: root.to_owned(),
            presence: Mutex::new(presence),
        };
        folder.when_alone(&mut || folder.remove_abandoned());
        folder
    }

    pub fn light_copies_folder(&self) -> PathBuf {
        self.root.join(LIGHT_COPIES)
    }

    pub fn web_folder(&self) -> PathBuf {
        self.root.join(WEB_MEDIA)
    }

    fn projects_with_downloads(&self) -> impl Iterator<Item = Entry> {
        entries(&self.web_folder())
            .into_iter()
            .filter(|entry| entry.metadata.is_dir() && is_project(&entry.name))
    }

    fn remove_abandoned(&self) {
        let downloads = self
            .projects_with_downloads()
            .map(|project| project.path)
            .chain([self.root.join(SPEECH_MODELS)])
            .flat_map(|folder| files(&folder))
            .filter(|entry| is_unfinished_download(&entry.name));
        let copies =
            files(&self.light_copies_folder()).filter(|entry| is_unfinished_copy(&entry.name));
        for entry in downloads.chain(copies).filter(is_abandoned) {
            if remove_file(entry.path).is_err() {
                tracing::warn!("an unfinished file was not removed");
            }
        }
    }
}

impl OwnFiles for DataFolder {
    fn space(&self) -> SpaceUse {
        SpaceUse {
            light_copies: bytes(&self.light_copies_folder()),
            web_media: self
                .projects_with_downloads()
                .map(|project| bytes(&project.path))
                .sum(),
            speech_models: bytes(&self.root.join(SPEECH_MODELS)),
            projects: files(&self.root)
                .filter(|entry| entry.name.starts_with(DATABASE))
                .map(|entry| entry.metadata.len())
                .sum(),
            logs: bytes(&self.root.join(LOGS)),
        }
    }

    fn light_copies(&self) -> Vec<StoredFile> {
        files(&self.light_copies_folder())
            .filter(|entry| is_light_copy(&entry.name))
            .map(|entry| stored(entry.name.clone(), entry))
            .collect()
    }

    fn web_media(&self) -> Vec<StoredFile> {
        self.projects_with_downloads()
            .flat_map(|project| {
                files(&project.path)
                    .filter(|entry| is_download(&entry.name))
                    .map(|entry| stored(format!("{}/{}", project.name, entry.name), entry))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn mark_light_copy_used(&self, name: &str) {
        let path = self.light_copies_folder().join(name);
        if !is_light_copy(name) || !symlink_metadata(&path).is_ok_and(|found| found.is_file()) {
            return;
        }
        let marked = OpenOptions::new()
            .write(true)
            .open(path)
            .and_then(|file| file.set_times(FileTimes::new().set_modified(SystemTime::now())));
        if marked.is_err() {
            tracing::debug!("the last use of a light copy was not noted");
        }
    }

    fn remove_light_copy(&self, name: &str) -> bool {
        is_light_copy(name) && remove_regular(&self.light_copies_folder(), name)
    }

    fn remove_web_media(&self, name: &str) -> bool {
        let Some((project, file)) = name.split_once('/') else {
            return false;
        };
        is_project(project)
            && is_download(file)
            && self
                .projects_with_downloads()
                .any(|own| own.name == project && remove_regular(&own.path, file))
    }

    fn when_alone(&self, work: &mut dyn FnMut()) -> bool {
        let presence = self.presence.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(presence) = presence.as_ref() else {
            return false;
        };
        release(presence);
        let is_alone = presence.try_lock().is_ok();
        if is_alone {
            work();
        }
        release(presence);
        if presence.lock_shared().is_err() {
            tracing::warn!("other windows cannot see that this one is open");
        }
        is_alone
    }
}
