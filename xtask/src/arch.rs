use serde_json::Value;
use std::process::Command;

const ADAPTERS: [&str; 6] = [
    "ai-providers",
    "audio",
    "media-analysis",
    "media-io",
    "storage",
    "web-media",
];

const CONFINED: [(&str, &[&str]); 10] = [
    ("tract-onnx", &["media-analysis"]),
    ("wgpu", &["render", "video-surface", "ui"]),
    ("iced", &["ui", "ui-kit", "app-desktop"]),
    ("ffmpeg-next", &["media-io"]),
    ("whisper-rs", &["media-analysis"]),
    ("rusqlite", &["storage"]),
    ("anthropic", &["ai-providers"]),
    ("reqwest", &["ai-providers", "web-media"]),
    ("cpal", &["audio"]),
    ("clap", &["cli", "app-cli"]),
];

fn allowed(package: &str) -> Option<Vec<&'static str>> {
    let all_adapters = || ADAPTERS.iter().copied().chain(["render", "pipeline"]);
    Some(match package {
        "domain" | "contracts" | "video-surface" | "ui-kit" | "xtask" => vec![],
        "application" => vec!["domain", "contracts"],
        "render" => vec!["domain", "video-surface"],
        "pipeline" => vec![
            "domain",
            "audio",
            "media-analysis",
            "media-io",
            "render",
            "video-surface",
        ],
        "ui" => vec!["contracts", "ui-kit", "video-surface"],
        "cli" | "contract-tests" => vec!["contracts"],
        "bootstrap" => all_adapters()
            .chain(["domain", "application", "contracts", "video-surface"])
            .collect(),
        "app-desktop" => vec!["bootstrap", "ui"],
        "app-cli" => vec!["bootstrap", "cli"],
        name if ADAPTERS.contains(&name) => vec!["domain"],
        _ => return None,
    })
}

pub(crate) fn check_workspace() -> Result<Vec<String>, String> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .map_err(|error| format!("cargo metadata could not run: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cargo metadata is not readable: {error}"))?;
    Ok(violations(&metadata))
}

fn violations(metadata: &Value) -> Vec<String> {
    let packages = metadata["packages"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let names: Vec<_> = packages
        .iter()
        .map(|package| text(&package["name"]))
        .collect();
    let mut found = Vec::new();
    for (package, name) in packages.iter().zip(&names) {
        let Some(allowed) = allowed(name) else {
            found.push(format!("{name} is not in the architecture table"));
            continue;
        };
        let dependencies = package["dependencies"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        for dependency in dependencies {
            let target = text(&dependency["name"]);
            let for_tests = dependency["kind"] == "dev";
            if names.contains(&target) {
                if !for_tests && !allowed.contains(&target.as_str()) {
                    found.push(format!("{name} must not depend on {target}"));
                }
            } else if let Some((_, homes)) = CONFINED
                .iter()
                .find(|(crate_name, _)| *crate_name == target)
                && !homes.contains(&name.as_str())
            {
                found.push(format!("{name} must not use {target}"));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn workspace(dependencies: &Value) -> Value {
        json!({"packages": [
            {"name": "application", "dependencies": dependencies},
            {"name": "domain", "dependencies": []},
            {"name": "storage", "dependencies": []},
        ]})
    }

    #[test]
    fn forbidden_dependencies_are_reported() {
        let bad = json!([{"name": "storage", "kind": null}, {"name": "wgpu", "kind": null}]);
        assert_eq!(
            violations(&workspace(&bad)),
            [
                "application must not depend on storage",
                "application must not use wgpu"
            ]
        );
        let unknown = json!({"packages": [{"name": "extra", "dependencies": []}]});
        assert_eq!(violations(&unknown).len(), 1);
    }

    #[test]
    fn allowed_and_test_only_dependencies_pass() {
        let good = json!([{"name": "domain", "kind": null}, {"name": "storage", "kind": "dev"}]);
        assert_eq!(violations(&workspace(&good)), Vec::<String>::new());
    }
}
