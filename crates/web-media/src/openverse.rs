use crate::format::{page_address, plain};
use domain::{Credit, LicenseTerms, MediaKind, TimeCode, WebError, WebItem, WebPage, WebQuery};
use reqwest::Url;
use serde_json::Value;

pub(crate) fn address(base: &Url, query: &WebQuery) -> Option<Url> {
    let (kind, extensions) = match query.kind {
        MediaKind::Image => ("images", "jpg,jpeg,png,webp"),
        MediaKind::Audio => ("audio", ""),
        MediaKind::Video => return None,
    };
    let mut url = base.join(&format!("{kind}/")).ok()?;
    let mut pairs = url.query_pairs_mut();
    pairs
        .append_pair("q", &query.text)
        .append_pair("license", "by,by-sa,cc0,pdm")
        .append_pair("mature", "false")
        .append_pair("page_size", "20")
        .append_pair("page", &query.page.max(1).to_string());
    if !extensions.is_empty() {
        pairs.append_pair("extension", extensions);
    }
    drop(pairs);
    Some(url)
}

fn license_name(code: &str, version: &str) -> String {
    match code {
        "cc0" => "CC0".into(),
        "pdm" => "Public domain".into(),
        other => format!("CC {} {version}", other.to_uppercase())
            .trim_end()
            .to_owned(),
    }
}

fn item(result: &Value, kind: MediaKind) -> Option<WebItem> {
    let field = |name: &str| plain(result[name].as_str().unwrap_or(""));
    let code = field("license");
    let terms = LicenseTerms::from_code(&code)?;
    let author = field("creator");
    let license_url = field("license_url");
    if terms.needs_attribution() && (author.is_empty() || license_url.is_empty()) {
        return None;
    }
    let title = field("title");
    let size = |name: &str| u32::try_from(result[name].as_u64().unwrap_or(0)).unwrap_or(0);
    Some(WebItem {
        credit: Credit {
            title: if title.is_empty() { field("id") } else { title },
            author,
            license: license_name(&code, &field("license_version")),
            license_url,
            origin_url: page_address(result["foreign_landing_url"].as_str()?)?,
            terms,
        },
        kind,
        file_url: result["url"].as_str()?.to_owned(),
        preview_url: result["thumbnail"].as_str().map(str::to_owned),
        width: size("width"),
        height: size("height"),
        duration: result["duration"].as_i64().map(TimeCode::from_millis),
        bytes: result["filesize"].as_u64(),
    })
}

pub(crate) fn read(answer: &Value, kind: MediaKind) -> Result<WebPage, WebError> {
    let results = answer["results"]
        .as_array()
        .ok_or_else(|| WebError::Unexpected("there is no list of results".into()))?;
    Ok(WebPage {
        items: results
            .iter()
            .filter_map(|result| item(result, kind))
            .collect(),
        more: answer["page"].as_u64() < answer["page_count"].as_u64(),
    })
}
