use crate::format::{page_address, plain};
use domain::{Credit, LicenseTerms, MediaKind, TimeCode, WebError, WebItem, WebPage, WebQuery};
use reqwest::Url;
use serde_json::Value;

const PAGE: u32 = 20;
const FIELDS: &str = "ObjectName|Artist|Attribution|License|LicenseShortName|LicenseUrl|NonFree";

pub(crate) fn address(base: &Url, query: &WebQuery) -> Url {
    let kind = match query.kind {
        MediaKind::Image => "bitmap",
        MediaKind::Video => "video",
        MediaKind::Audio => "audio",
    };
    let mut url = base.clone();
    url.query_pairs_mut()
        .append_pair("action", "query")
        .append_pair("format", "json")
        .append_pair("formatversion", "2")
        .append_pair("generator", "search")
        .append_pair("gsrnamespace", "6")
        .append_pair("gsrlimit", &PAGE.to_string())
        .append_pair(
            "gsroffset",
            &(query.page.saturating_sub(1) * PAGE).to_string(),
        )
        .append_pair("gsrsearch", &format!("{} filetype:{kind}", query.text))
        .append_pair("prop", "imageinfo")
        .append_pair("iiprop", "url|size|mime|extmetadata")
        .append_pair("iiurlwidth", "250")
        .append_pair("iiextmetadatafilter", FIELDS)
        .append_pair("iiextmetadatalanguage", "en");
    url
}

fn is_usable(kind: MediaKind, format: &str) -> bool {
    match kind {
        MediaKind::Image => matches!(format, "image/jpeg" | "image/png" | "image/webp"),
        MediaKind::Video => matches!(format, "video/webm" | "video/ogg" | "application/ogg"),
        MediaKind::Audio => matches!(
            format,
            "audio/ogg"
                | "application/ogg"
                | "audio/webm"
                | "audio/mpeg"
                | "audio/wav"
                | "audio/x-wav"
                | "audio/flac"
                | "audio/x-flac"
        ),
    }
}

fn credit(title: &str, info: &Value) -> Option<Credit> {
    let field = |name: &str| plain(info["extmetadata"][name]["value"].as_str().unwrap_or(""));
    let terms = LicenseTerms::from_code(&field("License"))?;
    if !field("NonFree").is_empty() {
        return None;
    }
    let first = |choices: [String; 2]| {
        choices
            .into_iter()
            .find(|choice| !choice.is_empty())
            .unwrap_or_default()
    };
    let author = first([field("Attribution"), field("Artist")]);
    let license_url = field("LicenseUrl").replacen("http://", "https://", 1);
    if terms.needs_attribution() && (author.is_empty() || license_url.is_empty()) {
        return None;
    }
    let file = title.strip_prefix("File:").unwrap_or(title);
    Some(Credit {
        title: first([field("ObjectName"), plain(file)]),
        author,
        license: field("LicenseShortName"),
        license_url,
        origin_url: page_address(info["descriptionurl"].as_str()?)?,
        terms,
    })
}

fn item(page: &Value, kind: MediaKind) -> Option<WebItem> {
    let info = &page["imageinfo"][0];
    if !is_usable(kind, info["mime"].as_str()?) {
        return None;
    }
    let size = |name: &str| u32::try_from(info[name].as_u64().unwrap_or(0)).unwrap_or(0);
    Some(WebItem {
        credit: credit(page["title"].as_str()?, info)?,
        kind,
        file_url: info["url"].as_str()?.to_owned(),
        preview_url: info["thumburl"].as_str().map(str::to_owned),
        width: size("width"),
        height: size("height"),
        duration: info["duration"].as_f64().and_then(seconds),
        bytes: info["size"].as_u64(),
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the length was checked before the conversion"
)]
fn seconds(length: f64) -> Option<TimeCode> {
    (length > 0.0 && length < 1e9).then(|| TimeCode::from_millis((length * 1000.0) as i64))
}

pub(crate) fn read(answer: &Value, kind: MediaKind) -> Result<WebPage, WebError> {
    if let Some(code) = answer["error"]["code"].as_str() {
        let is_busy = code.contains("too-busy") || code.contains("ratelimited");
        return Err(if is_busy {
            WebError::Busy
        } else {
            WebError::Unexpected(plain(code))
        });
    }
    let mut found: Vec<_> = answer["query"]["pages"]
        .as_array()
        .map_or_else(Vec::new, |pages| pages.iter().collect());
    found.sort_by_key(|page: &&Value| page["index"].as_u64());
    Ok(WebPage {
        items: found
            .into_iter()
            .filter_map(|page| item(page, kind))
            .collect(),
        more: answer.get("continue").is_some(),
    })
}
