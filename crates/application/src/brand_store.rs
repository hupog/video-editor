use crate::mapping::{self, internal, invalid};
use contracts::Result;
use domain::{BrandFile, BrandFileKind, BrandKit, FontReader, MediaKind, MediaProbe, TimeCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

const MAGIC: &[u8; 8] = b"VEBRAND1";
const PACKAGE_VERSION: u32 = 1;
const LARGEST_MANIFEST: u32 = 1 << 20;
const LARGEST_PACKAGE: u64 = 1 << 30;
const ARRIVALS: &str = ".arriving";
const BLOCK: usize = 1 << 16;
const LARGEST_SIDE: u32 = 8192;
const LARGEST_LOGO: u64 = 40_000_000;
const LONGEST_CLIP: TimeCode = TimeCode::from_millis(120_000);
const LONGEST_NAME: usize = 60;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const NOT_A_PACKAGE: &str = "this is not a brand package";
const DAMAGED: &str = "the brand package is damaged";
const TOO_LARGE: &str = "the brand file is too large";
const MISSING: &str = "a brand file is missing";

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    file: String,
    bytes: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    kit: BrandKit,
    files: Vec<Entry>,
}

#[derive(Clone, Copy)]
pub(crate) struct BrandStore<'a> {
    pub(crate) folder: &'a Path,
    pub(crate) probe: &'a dyn MediaProbe,
    pub(crate) fonts: &'a dyn FontReader,
}

struct Arrivals {
    _turn: MutexGuard<'static, ()>,
    folder: PathBuf,
    placed: Vec<PathBuf>,
    accepted: bool,
}

impl Arrivals {
    fn new(brand: &Path) -> Result<Self> {
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = brand.join(ARRIVALS);
        discard(&folder);
        std::fs::create_dir_all(&folder).map_err(|error| internal(&error))?;
        Ok(Self {
            _turn: turn,
            folder,
            placed: Vec::new(),
            accepted: false,
        })
    }

    fn place(&mut self, brand: &Path, file: &str) -> Result<()> {
        let (from, to) = (self.folder.join(file), brand.join(file));
        let length = |path: &Path| path.metadata().map(|known| known.len()).ok();
        if to.is_file() && length(&to) == length(&from) {
            return Ok(());
        }
        std::fs::rename(from, &to).map_err(|error| internal(&error))?;
        self.placed.push(to);
        Ok(())
    }
}

impl Drop for Arrivals {
    fn drop(&mut self) {
        discard(&self.folder);
        if !self.accepted {
            self.placed.iter().for_each(|file| discard(file));
        }
    }
}

fn discard(path: &Path) {
    let removed = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else if path.exists() {
        std::fs::remove_file(path)
    } else {
        return;
    };
    if let Err(error) = removed {
        tracing::warn!(%error, "a leftover of the brand kit was not removed");
    }
}

fn copy(source: &mut dyn Read, target: &Path, limit: u64) -> Result<(String, u64)> {
    let mut written = File::create_new(target).map_err(|error| internal(&error))?;
    let mut hasher = Sha256::new();
    let mut block = vec![0; BLOCK];
    let mut total = 0;
    loop {
        let read = source.read(&mut block).map_err(|error| internal(&error))?;
        if read == 0 {
            break;
        }
        total += u64::try_from(read).unwrap_or(u64::MAX);
        if total > limit {
            return Err(invalid(TOO_LARGE));
        }
        hasher.update(&block[..read]);
        written
            .write_all(&block[..read])
            .map_err(|error| internal(&error))?;
    }
    Ok((format!("{:x}", hasher.finalize()), total))
}

fn is_picture(start: &[u8], extension: &str) -> bool {
    match extension {
        "png" => start.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" => start.starts_with(&[0xFF, 0xD8, 0xFF]),
        "webp" => start.starts_with(b"RIFF") && start.get(8..12) == Some(b"WEBP"),
        _ => false,
    }
}

fn is_font(start: &[u8], extension: &str) -> bool {
    match extension {
        "ttf" => start.starts_with(&[0, 1, 0, 0]) || start.starts_with(b"true"),
        "otf" => start.starts_with(b"OTTO"),
        _ => false,
    }
}

fn read_start(path: &Path) -> Result<Vec<u8>> {
    let mut start = Vec::new();
    File::open(path)
        .and_then(|file| file.take(16).read_to_end(&mut start))
        .map_err(|error| internal(&error))?;
    Ok(start)
}

fn shown_name(name: &str) -> String {
    let plain = name.chars().filter(|letter| !letter.is_control());
    let name: String = plain.take(LONGEST_NAME).collect();
    let name = name.trim();
    if name.is_empty() {
        "—".into()
    } else {
        name.into()
    }
}

fn extension_of(path: &Path, kind: BrandFileKind) -> Option<&'static str> {
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    let extension = if extension == "jpeg" {
        "jpg"
    } else {
        &extension
    };
    let mut allowed = kind.extensions().iter().copied();
    allowed.find(|known| *known == extension)
}

const fn not_usable(kind: BrandFileKind) -> &'static str {
    match kind {
        BrandFileKind::Font => "the font must be a valid .ttf or .otf file",
        BrandFileKind::Logo => "the logo must be a PNG, JPG or WebP picture",
        BrandFileKind::Clip => "the intro and outro must be videos of up to two minutes",
    }
}

impl BrandStore<'_> {
    fn checked(&self, path: &Path, kind: BrandFileKind) -> Result<Option<String>> {
        let refused = || invalid(not_usable(kind));
        let extension = extension_of(path, kind).ok_or_else(refused)?;
        if kind == BrandFileKind::Font {
            let data = std::fs::read(path).map_err(|error| internal(&error))?;
            let name = is_font(&data, extension)
                .then(|| self.fonts.font_name(&data))
                .flatten();
            return name.map(Some).ok_or_else(refused);
        }
        if kind == BrandFileKind::Logo && !is_picture(&read_start(path)?, extension) {
            return Err(refused());
        }
        let info = self.probe.probe(path).map_err(mapping::media)?;
        let pixels = u64::from(info.width) * u64::from(info.height);
        let has_size = pixels > 0 && info.width.max(info.height) <= LARGEST_SIDE;
        let is_usable = match kind {
            BrandFileKind::Logo => info.kind == MediaKind::Image && pixels <= LARGEST_LOGO,
            _ => {
                info.kind == MediaKind::Video
                    && info
                        .duration
                        .is_some_and(|length| length > TimeCode::ZERO && length <= LONGEST_CLIP)
            }
        };
        if has_size && is_usable {
            Ok(None)
        } else {
            Err(refused())
        }
    }

    pub(crate) fn add(&self, path: &Path, kind: BrandFileKind) -> Result<BrandFile> {
        let extension = extension_of(path, kind).ok_or_else(|| invalid(not_usable(kind)))?;
        let mut arrivals = Arrivals::new(self.folder)?;
        let mut source = File::open(path).map_err(|_| invalid(MISSING))?;
        let new = arrivals.folder.join(format!("new.{extension}"));
        let (hash, _) = copy(&mut source, &new, kind.largest())?;
        let font_name = self.checked(&new, kind)?;
        let file = format!("{hash}.{extension}");
        std::fs::rename(&new, arrivals.folder.join(&file)).map_err(|error| internal(&error))?;
        arrivals.place(self.folder, &file)?;
        arrivals.accepted = true;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        Ok(BrandFile {
            name: shown_name(font_name.as_deref().unwrap_or(&stem)),
            file,
        })
    }

    pub(crate) fn has(&self, file: &str) -> bool {
        self.folder.join(file).is_file()
    }

    pub(crate) fn check(&self, kit: &BrandKit) -> Result<()> {
        kit.check().map_err(|error| invalid(error.to_string()))?;
        if kit.files().all(|(_, file)| self.has(&file.file)) {
            Ok(())
        } else {
            Err(invalid(MISSING))
        }
    }

    pub(crate) fn export(&self, kit: &BrandKit, output: &Path) -> Result<()> {
        self.check(kit)?;
        let mut files: Vec<Entry> = Vec::new();
        for (_, file) in kit.files() {
            if files.iter().all(|known| known.file != file.file) {
                let path = self.folder.join(&file.file);
                let length = path.metadata().map_err(|error| internal(&error))?.len();
                files.push(Entry {
                    file: file.file.clone(),
                    bytes: length,
                });
            }
        }
        if files.iter().map(|entry| entry.bytes).sum::<u64>() > LARGEST_PACKAGE {
            return Err(invalid(TOO_LARGE));
        }
        let mut name = output.file_name().unwrap_or_default().to_owned();
        name.push(".part");
        let partial = output.with_file_name(name);
        let written = self
            .write(kit, files, &partial)
            .and_then(|()| std::fs::rename(&partial, output));
        written.map_err(|error| {
            discard(&partial);
            internal(&error)
        })
    }

    fn write(&self, kit: &BrandKit, files: Vec<Entry>, output: &Path) -> std::io::Result<()> {
        let manifest = Manifest {
            version: PACKAGE_VERSION,
            kit: kit.clone(),
            files,
        };
        let header = serde_json::to_vec(&manifest)?;
        let length = u32::try_from(header.len()).map_err(std::io::Error::other)?;
        let mut package = File::create(output)?;
        package.write_all(MAGIC)?;
        package.write_all(&length.to_le_bytes())?;
        package.write_all(&header)?;
        for entry in &manifest.files {
            let mut file = File::open(self.folder.join(&entry.file))?;
            std::io::copy(&mut file, &mut package)?;
        }
        package.sync_all()
    }

    pub(crate) fn import(
        &self,
        package: &Path,
        accept: impl FnOnce(&BrandKit) -> Result<()>,
    ) -> Result<BrandKit> {
        let file = File::open(package).map_err(|_| invalid(NOT_A_PACKAGE))?;
        let mut package = BufReader::new(file);
        let manifest = manifest(&mut package)?;
        let kinds = expected(&manifest)?;
        let mut arrivals = Arrivals::new(self.folder)?;
        for entry in &manifest.files {
            let path = arrivals.folder.join(&entry.file);
            let mut content = (&mut package).take(entry.bytes);
            let (hash, bytes) = copy(&mut content, &path, entry.bytes)?;
            let is_intact = bytes == entry.bytes && entry.file.starts_with(&hash);
            if !is_intact {
                return Err(invalid(DAMAGED));
            }
        }
        if package.read(&mut [0]).map_err(|error| internal(&error))? != 0 {
            return Err(invalid(DAMAGED));
        }
        for (file, kind) in kinds {
            self.checked(&arrivals.folder.join(file), kind)?;
        }
        for entry in &manifest.files {
            arrivals.place(self.folder, &entry.file)?;
        }
        accept(&manifest.kit)?;
        arrivals.accepted = true;
        Ok(manifest.kit)
    }
}

fn manifest(package: &mut dyn Read) -> Result<Manifest> {
    let not_a_package = |_| invalid(NOT_A_PACKAGE);
    let mut magic = [0; MAGIC.len()];
    package.read_exact(&mut magic).map_err(not_a_package)?;
    let mut length = [0; 4];
    package.read_exact(&mut length).map_err(not_a_package)?;
    let length = u32::from_le_bytes(length);
    if &magic != MAGIC || length > LARGEST_MANIFEST {
        return Err(invalid(NOT_A_PACKAGE));
    }
    let mut header = Vec::new();
    package
        .take(u64::from(length))
        .read_to_end(&mut header)
        .map_err(|error| internal(&error))?;
    serde_json::from_slice(&header).map_err(|_| invalid(DAMAGED))
}

fn expected(manifest: &Manifest) -> Result<HashMap<&str, BrandFileKind>> {
    if manifest.version != PACKAGE_VERSION {
        return Err(invalid(NOT_A_PACKAGE));
    }
    let kit = &manifest.kit;
    kit.check().map_err(|error| invalid(error.to_string()))?;
    let kinds: HashMap<_, _> = kit
        .files()
        .map(|(kind, file)| (file.file.as_str(), kind))
        .collect();
    let mut left = kinds.clone();
    let mut total = 0_u64;
    for entry in &manifest.files {
        let kind = left
            .remove(entry.file.as_str())
            .ok_or_else(|| invalid(DAMAGED))?;
        total = total.saturating_add(entry.bytes);
        if entry.bytes > kind.largest() || total > LARGEST_PACKAGE {
            return Err(invalid(TOO_LARGE));
        }
    }
    if left.is_empty() {
        Ok(kinds)
    } else {
        Err(invalid(DAMAGED))
    }
}
