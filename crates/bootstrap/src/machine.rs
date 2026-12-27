use crate::logs;
use domain::{Graphics, LogLine, Machine, SettingsFacts};
use std::path::PathBuf;
use std::process::Command;

pub(crate) struct LocalMachine {
    pub(crate) data_dir: PathBuf,
    pub(crate) settings: SettingsFacts,
}

const VERSION_COMMAND: (&str, &[&str]) = if cfg!(windows) {
    ("cmd", &["/c", "ver"])
} else if cfg!(target_os = "macos") {
    ("sw_vers", &["-productVersion"])
} else {
    ("uname", &["-r"])
};

fn system_version() -> String {
    let (program, arguments) = VERSION_COMMAND;
    let mut command = Command::new(program);
    command.args(arguments);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    let answer = command.output().map(|output| output.stdout);
    let text = String::from_utf8_lossy(&answer.unwrap_or_default()).into_owned();
    first_version(&text)
}

fn first_version(text: &str) -> String {
    let start = text.find(|letter: char| letter.is_ascii_digit());
    start.map_or_else(String::new, |start| {
        text[start..]
            .chars()
            .take_while(|letter| letter.is_ascii_digit() || *letter == '.')
            .collect()
    })
}

pub(crate) fn is_this_computer(address: &str) -> bool {
    let after_scheme = address.split_once("://").map_or(address, |(_, rest)| rest);
    let place = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = place.rsplit_once('@').map_or(place, |(_, host)| host);
    let host = host
        .strip_prefix('[')
        .and_then(|host| host.split_once(']'))
        .map_or_else(
            || host.split(':').next().unwrap_or_default(),
            |(host, _)| host,
        );
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

impl Machine for LocalMachine {
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }

    fn system(&self) -> String {
        let processors = std::thread::available_parallelism().map_or(0, usize::from);
        format!(
            "{} {} {}, {processors} CPU",
            std::env::consts::OS,
            system_version(),
            std::env::consts::ARCH,
        )
    }

    fn media_library(&self) -> String {
        media_io::library_version()
    }

    fn graphics(&self) -> Option<Graphics> {
        render::graphics()
    }

    fn settings(&self) -> SettingsFacts {
        self.settings
    }

    fn recent_log(&self) -> Vec<LogLine> {
        logs::recent(&self.data_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_read_from_any_language() {
        let answer = "\r\nMicrosoft Windows [Versi\u{FFFD}n 10.0.26100.1742]\r\n";
        assert_eq!(first_version(answer), "10.0.26100.1742");
        assert_eq!(first_version("nothing"), "");
    }

    #[test]
    fn an_address_with_a_password_is_only_told_apart() {
        assert!(is_this_computer("http://ana:secret@127.0.0.1:11434/api"));
        assert!(is_this_computer("http://[::1]:11434"));
        assert!(!is_this_computer("http://localhost@example.org:11434"));
        assert!(!is_this_computer("http://192.168.1.5:11434"));
    }

    #[test]
    fn this_computer_can_describe_itself() {
        let folder = tempfile::TempDir::new().unwrap();
        let machine = LocalMachine {
            data_dir: folder.path().to_owned(),
            settings: SettingsFacts {
                has_speech_model: false,
                is_ollama_local: true,
                announces_versions: true,
                custom_shortcuts: 0,
            },
        };
        println!("{} | {}", machine.system(), machine.media_library());
        println!("{:?}", machine.graphics());
        assert!(machine.media_library().contains("avcodec"));
        assert_eq!(machine.recent_log().len(), 0);
    }
}
