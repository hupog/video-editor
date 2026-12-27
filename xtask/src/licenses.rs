use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) const WINDOWS: &str = "x86_64-pc-windows-msvc";
const NAMES: [&str; 5] = ["license", "licence", "copying", "notice", "unlicense"];

fn license_files(folder: &Path, depth: usize) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if path.is_dir() {
            if depth > 0 {
                found.extend(license_files(&path, depth - 1));
            }
        } else if NAMES.iter().any(|known| name.starts_with(known)) {
            found.push(path);
        }
    }
    found.sort();
    found
}

pub(crate) fn collect(platform: &str) -> Result<String, String> {
    let output = Command::new(env!("CARGO"))
        .args([
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            platform,
        ])
        .output()
        .map_err(|error| format!("cargo metadata could not run: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cargo metadata is not readable: {error}"))?;
    let packages = metadata["packages"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let mut list = String::from("Third-party software used by this program\n\n");
    let mut texts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for package in packages
        .iter()
        .filter(|package| !package["source"].is_null())
    {
        let text = |field: &str| package[field].as_str().unwrap_or_default().to_owned();
        let name = format!("{} {}", text("name"), text("version"));
        let license = package["license"].as_str().unwrap_or("see its text");
        let _ = writeln!(list, "{name}: {license}");
        let manifest = PathBuf::from(text("manifest_path"));
        let folder = manifest.parent().unwrap_or(Path::new("."));
        for file in license_files(folder, 1) {
            let content = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default())
                .replace("\r\n", "\n")
                .trim()
                .to_owned();
            let users = texts.entry(content).or_default();
            if !users.contains(&name) {
                users.push(name.clone());
            }
        }
    }
    for (content, users) in texts.iter().filter(|(content, _)| !content.is_empty()) {
        let line = "=".repeat(80);
        let _ = write!(
            list,
            "\n{line}\n{}\n{line}\n\n{content}\n",
            users.join(", ")
        );
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_lists_the_software_it_ships() {
        let mac = collect("aarch64-apple-darwin").unwrap();
        let windows = collect(WINDOWS).unwrap();
        for (list, own, other) in [
            (&mac, "\nmetal ", "\nwindows-sys "),
            (&windows, "\nwindows-sys ", "\nmetal "),
        ] {
            assert!(list.contains(own) && !list.contains(other), "{own}");
        }
    }
}
