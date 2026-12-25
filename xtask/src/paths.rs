use std::process::Command;

const HOMES: [&str; 3] = ["/home/", "/Users/", "\\Users\\"];

fn has_drive(line: &str) -> bool {
    line.as_bytes().windows(3).enumerate().any(|(at, found)| {
        let starts = at == 0 || !line.as_bytes()[at - 1].is_ascii_alphanumeric();
        starts && found[0].is_ascii_alphabetic() && found[1] == b':' && b"\\/".contains(&found[2])
    })
}

fn is_personal(line: &str) -> bool {
    has_drive(line) || line.contains("/mnt/") || HOMES.iter().any(|home| line.contains(home))
}

pub(crate) fn check_files() -> Result<Vec<String>, String> {
    let listed = Command::new("git")
        .args(["ls-files", "--cached", "--others", "--exclude-standard"])
        .output()
        .map_err(|error| format!("git could not run: {error}"))?;
    if !listed.status.success() {
        return Err(String::from_utf8_lossy(&listed.stderr).into_owned());
    }
    let mut found = Vec::new();
    for path in String::from_utf8_lossy(&listed.stdout).lines() {
        let Ok(content) = std::fs::read_to_string(path) else {
            continue;
        };
        if path == "xtask/src/paths.rs" {
            continue;
        }
        for (line, number) in content.lines().zip(1..) {
            if is_personal(line) {
                found.push(format!("{path}:{number} has a path of one computer"));
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_of_one_computer_are_reported() {
        for personal in [
            "open(\"C:/Users/x/a.png\")",
            "D:\\media",
            "/mnt/c/dev",
            "/home/x/a",
        ] {
            assert!(is_personal(personal), "{personal}");
        }
        for shared in ["http://127.0.0.1", "crates/ui/src", "${TMPDIR:-/tmp}"] {
            assert!(!is_personal(shared), "{shared}");
        }
    }
}
