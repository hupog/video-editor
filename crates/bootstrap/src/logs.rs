use domain::LogLine;
use serde_json::Value;
use std::fs::{File, OpenOptions, create_dir_all, read_to_string, rename};
use std::io::{Result, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tracing::Level;
use tracing_subscriber::filter::{EnvFilter, FilterExt, filter_fn};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{Layer, fmt, registry};

pub(crate) const FOLDER: &str = "logs";
const LEVEL: &str = "VIDEO_EDITOR_LOG";
const FILE_BYTES: u64 = 1_000_000;
const OLD_FILES: usize = 4;
const RECENT_LINES: usize = 150;
const PLACE_PARTS: usize = 3;
const OWN: [&str; 15] = [
    "ai_providers",
    "application",
    "audio",
    "bootstrap",
    "cli",
    "media_analysis",
    "media_io",
    "pipeline",
    "render",
    "storage",
    "ui",
    "video_editor",
    "video_editor_desktop",
    "video_surface",
    "web_media",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogSource {
    Window,
    Commands,
}

impl LogSource {
    const fn name(self) -> &'static str {
        match self {
            Self::Window => "editor",
            Self::Commands => "commands",
        }
    }
}

struct Rotating {
    folder: PathBuf,
    name: &'static str,
    most: u64,
    file: Option<File>,
    written: u64,
}

fn numbered(folder: &Path, name: &str, number: usize) -> PathBuf {
    match number {
        0 => folder.join(format!("{name}.log")),
        _ => folder.join(format!("{name}.{number}.log")),
    }
}

impl Rotating {
    fn open(folder: &Path, name: &'static str, most: u64) -> Result<Self> {
        create_dir_all(folder)?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(numbered(folder, name, 0))?;
        Ok(Self {
            folder: folder.to_owned(),
            name,
            most,
            written: file.metadata()?.len(),
            file: Some(file),
        })
    }

    fn rotate(&mut self) -> Result<()> {
        self.file = None;
        for number in (0..OLD_FILES).rev() {
            let from = numbered(&self.folder, self.name, number);
            if from.is_file() {
                let _ = rename(from, numbered(&self.folder, self.name, number + 1));
            }
        }
        self.file = Some(File::create(numbered(&self.folder, self.name, 0))?);
        self.written = 0;
        Ok(())
    }
}

impl Write for Rotating {
    fn write(&mut self, line: &[u8]) -> Result<usize> {
        let length = u64::try_from(line.len()).unwrap_or(u64::MAX);
        if self.file.is_none() || (self.written > 0 && self.written + length > self.most) {
            self.rotate()?;
        }
        if let Some(file) = &mut self.file {
            file.write_all(line)?;
        }
        self.written += length;
        Ok(line.len())
    }

    fn flush(&mut self) -> Result<()> {
        self.file.as_mut().map_or(Ok(()), Write::flush)
    }
}

fn is_own(target: &str) -> bool {
    target
        .split("::")
        .next()
        .is_some_and(|name| OWN.contains(&name))
}

fn chosen(usual: &str) -> EnvFilter {
    EnvFilter::try_from_env(LEVEL).unwrap_or_else(|_| usual.into())
}

pub fn record(data_dir: &Path, source: LogSource) {
    let file = Rotating::open(&data_dir.join(FOLDER), source.name(), FILE_BYTES).ok();
    let without_noise = filter_fn(|event| *event.level() <= Level::WARN || is_own(event.target()));
    let to_file = file.map(|file| {
        fmt::layer()
            .json()
            .with_writer(Mutex::new(file))
            .with_filter(chosen("warn").and(without_noise))
    });
    let to_screen = (source == LogSource::Commands).then(|| {
        fmt::layer()
            .with_writer(std::io::stderr)
            .with_filter(chosen("error"))
    });
    let started = registry().with(to_file).with(to_screen).try_init();
    if started.is_ok() {
        note_panics();
    }
}

fn note_panics() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |stop| {
        let place = stop
            .location()
            .map(|place| format!("{}:{}", short(place.file()), place.line()));
        tracing::error!(place, "the application stopped unexpectedly");
        usual(stop);
    }));
}

fn short(path: &str) -> String {
    let parts: Vec<_> = path.split(['/', '\\']).collect();
    parts[parts.len().saturating_sub(PLACE_PARTS)..].join("/")
}

fn is_code_place(place: &str) -> bool {
    place.contains(".rs:")
        && place
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "/._-:".contains(letter))
}

fn parsed(line: &str) -> Option<LogLine> {
    let event: Value = serde_json::from_str(line).ok()?;
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let origin = text(&event["target"]);
    let fields = &event["fields"];
    let is_own = is_own(&origin);
    Some(LogLine {
        at: text(&event["timestamp"]),
        level: text(&event["level"]),
        message: if is_own {
            text(&fields["message"])
        } else {
            String::new()
        },
        place: Some(text(&fields["place"]))
            .filter(|place| is_own && is_code_place(place))
            .unwrap_or_default(),
        origin,
    })
}

pub(crate) fn recent(data_dir: &Path) -> Vec<LogLine> {
    let folder = data_dir.join(FOLDER);
    let mut lines: Vec<_> = [LogSource::Window, LogSource::Commands]
        .into_iter()
        .flat_map(|source| [1, 0].map(|number| numbered(&folder, source.name(), number)))
        .filter_map(|path| read_to_string(path).ok())
        .flat_map(|content| content.lines().filter_map(parsed).collect::<Vec<_>>())
        .collect();
    lines.sort_by(|one, other| one.at.cmp(&other.at));
    lines.split_off(lines.len().saturating_sub(RECENT_LINES))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn a_full_log_starts_another_file_and_the_oldest_is_lost() {
        let folder = TempDir::new().unwrap();
        for number in 0..8 {
            let mut log = Rotating::open(folder.path(), "editor", 10).unwrap();
            log.write_all(format!("line {number}\n").as_bytes())
                .unwrap();
        }
        let kept = |number| read_to_string(numbered(folder.path(), "editor", number));
        assert_eq!(kept(0).unwrap(), "line 7\n");
        assert_eq!(kept(4).unwrap(), "line 3\n");
        assert!(kept(5).is_err());
    }

    #[test]
    fn the_previous_log_is_kept_after_a_restart() {
        let folder = TempDir::new().unwrap();
        for line in ["before\n", "after\n"] {
            let mut log = Rotating::open(folder.path(), "editor", 100).unwrap();
            log.write_all(line.as_bytes()).unwrap();
        }
        let content = read_to_string(numbered(folder.path(), "editor", 0)).unwrap();
        assert_eq!(content, "before\nafter\n");
    }

    #[test]
    fn only_known_fields_of_a_log_line_are_read() {
        let own = r#"{"timestamp":"t","level":"WARN","fields":{"message":"a clip will be silent","error":"D:\\media\\ana\\Boda.mp4","place":"D:/media/ana:1"},"target":"pipeline::mixer"}"#;
        let line = parsed(own).unwrap();
        assert_eq!(line.message, "a clip will be silent");
        assert_eq!(line.place, "");
        assert!(!format!("{line:?}").contains("ana"));
        let other = own.replace("pipeline::mixer", "hyper::client");
        assert_eq!(parsed(&other).unwrap().message, "");
        assert_eq!(parsed("not a log"), None);
    }

    #[test]
    fn a_place_in_the_code_is_short() {
        let place = short("D:\\media\\ana\\.cargo\\iced\\src\\lib.rs");
        assert_eq!(place, "iced/src/lib.rs");
        assert!(is_code_place("iced/src/lib.rs:12"));
    }
}
