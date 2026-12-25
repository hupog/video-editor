use super::*;
use domain::{Credit, LicenseTerms, TimeCode};
use serde_json::json;
use std::io::Read;
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use tempfile::TempDir;

const WAV: &[u8] = b"RIFF\x24\0\0\0WAVEfmt synthetic";

struct Site {
    address: String,
    requests: Receiver<String>,
}

fn answer(status: &str, kind: &str, body: &[u8]) -> Vec<u8> {
    let mut whole = format!(
        "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    whole.extend_from_slice(body);
    whole
}

fn site(answers: Vec<Vec<u8>>) -> Site {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let (sender, requests) = channel();
    std::thread::spawn(move || {
        for answer in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut part = [0; 1024];
            while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                let count = stream.read(&mut part).unwrap();
                request.extend_from_slice(&part[..count]);
            }
            let _ = sender.send(String::from_utf8(request).unwrap());
            let _ = stream.write_all(&answer);
        }
    });
    Site { address, requests }
}

fn library(site: &Site) -> Library {
    let pauses = [Duration::ZERO, Duration::ZERO];
    Library::build("test/1", &site.address, &site.address, &pauses, true)
}

fn query(kind: MediaKind, source: WebSource) -> WebQuery {
    WebQuery {
        text: "olas del mar".into(),
        kind,
        source,
        page: 2,
    }
}

fn sound(address: &str) -> WebItem {
    WebItem {
        credit: Credit {
            title: "../Olas".into(),
            author: "Ana".into(),
            license: "CC BY 4.0".into(),
            license_url: "https://creativecommons.org/licenses/by/4.0".into(),
            origin_url: "https://example.org/olas".into(),
            terms: LicenseTerms::Attribution,
        },
        kind: MediaKind::Audio,
        file_url: format!("{address}olas"),
        preview_url: None,
        width: 0,
        height: 0,
        duration: None,
        bytes: None,
    }
}

fn commons_page(index: u32, license: &str, mime: &str, size: u64) -> serde_json::Value {
    let value = |text: &str| json!({ "value": text });
    json!({
        "index": index,
        "title": format!("File:Wave {index}.webm"),
        "imageinfo": [{
            "size": size, "width": 1920, "height": 1080, "duration": 12.5, "mime": mime,
            "url": format!("https://upload.wikimedia.org/{index}.webm"),
            "thumburl": format!("https://thumb.wikimedia.org/{index}.jpg"),
            "descriptionurl": format!("https://commons.wikimedia.org/wiki/{index}"),
            "extmetadata": {
                "ObjectName": value(&format!("Wave {index}")),
                "Artist": value("<a href=\"//x\">Ana &amp; Luis</a>"),
                "License": value(license),
                "LicenseShortName": value("CC BY-SA 4.0"),
                "LicenseUrl": value("http://creativecommons.org/licenses/by-sa/4.0"),
            }
        }]
    })
}

#[tokio::test]
async fn commons_results_keep_author_license_and_origin_in_order() {
    let pages = [
        commons_page(3, "cc0", "video/webm", 10),
        commons_page(1, "cc-by-sa-4.0", "video/webm", 10),
        commons_page(2, "cc-by-nc-4.0", "video/webm", 10),
        commons_page(4, "cc-by-4.0", "image/svg+xml", 10),
        commons_page(5, "cc-by-4.0", "video/webm", 9 << 30),
    ];
    let body = json!({"continue": {"gsroffset": 40}, "query": {"pages": pages}});
    let site = site(vec![answer(
        "200 OK",
        "application/json",
        body.to_string().as_bytes(),
    )]);
    let found = library(&site)
        .search(&query(MediaKind::Video, WebSource::Commons))
        .await
        .unwrap();
    assert!(found.more);
    let titles: Vec<_> = found
        .items
        .iter()
        .map(|item| item.credit.title.as_str())
        .collect();
    assert_eq!(titles, ["Wave 1", "Wave 3"]);
    let first = &found.items[0];
    assert_eq!(first.credit.author, "Ana & Luis");
    assert_eq!(first.credit.terms, LicenseTerms::ShareAlike);
    assert_eq!(
        first.credit.license_url,
        "https://creativecommons.org/licenses/by-sa/4.0"
    );
    assert_eq!(first.duration, Some(TimeCode::from_millis(12_500)));
    let request = site.requests.recv().unwrap();
    assert!(request.contains("gsroffset=20") && request.contains("filetype%3Avideo"));
    assert!(request.to_lowercase().contains("user-agent: test/1\r\n"));
}

#[tokio::test]
async fn a_busy_site_is_asked_again_and_then_reported() {
    let busy = json!({"error": {"code": "cirrussearch-too-busy-error"}}).to_string();
    let busy = answer("200 OK", "application/json", busy.as_bytes());
    let empty = answer("200 OK", "application/json", b"{\"batchcomplete\":true}");
    let recovered = site(vec![busy.clone(), empty]);
    let query = query(MediaKind::Image, WebSource::Commons);
    let found = library(&recovered).search(&query).await.unwrap();
    assert_eq!(found, WebPage::default());
    let blocked = site(vec![busy.clone(), busy.clone(), busy]);
    let result = library(&blocked).search(&query).await;
    assert!(matches!(result, Err(WebError::Busy)));
}

#[tokio::test]
async fn openverse_results_exclude_licenses_that_forbid_selling_or_changing() {
    let result = |license: &str, creator: Option<&str>| {
        json!({
            "id": "a", "title": license, "creator": creator, "license": license,
            "license_version": "4.0", "license_url": "https://creativecommons.org/x",
            "url": "https://cdn.example.org/a.mp3", "foreign_landing_url": "https://example.org/a",
            "duration": 1500, "filesize": 100, "thumbnail": null,
        })
    };
    let results = [
        result("by", Some("Ana")),
        result("by", None),
        result("by-nc", Some("Ana")),
        result("cc0", None),
    ];
    let body = json!({"page": 2, "page_count": 2, "results": results}).to_string();
    let limited = answer("429 Too Many Requests", "application/json", b"{}");
    let site = site(vec![
        answer("200 OK", "application/json", body.as_bytes()),
        limited,
    ]);
    let library = library(&site);
    let query = query(MediaKind::Audio, WebSource::Openverse);
    let found = library.search(&query).await.unwrap();
    let licenses: Vec<_> = found
        .items
        .iter()
        .map(|item| item.credit.license.as_str())
        .collect();
    assert_eq!(licenses, ["CC BY 4.0", "CC0"]);
    assert!(!found.more);
    assert_eq!(found.items[0].duration, Some(TimeCode::from_millis(1500)));
    let request = site.requests.recv().unwrap();
    assert!(request.starts_with("GET /audio/?q=olas+del+mar&license=by%2Cby-sa%2Ccc0%2Cpdm"));
    assert!(matches!(library.search(&query).await, Err(WebError::Busy)));
}

#[tokio::test]
async fn openverse_is_not_asked_for_videos_and_no_connection_is_told() {
    let nowhere = Library::build(
        "test/1",
        "http://127.0.0.1:1/",
        "http://127.0.0.1:1/",
        &[],
        true,
    );
    let videos = query(MediaKind::Video, WebSource::Openverse);
    assert_eq!(nowhere.search(&videos).await.unwrap(), WebPage::default());
    let images = query(MediaKind::Image, WebSource::Commons);
    let failed = nowhere.search(&images).await;
    assert!(matches!(failed, Err(WebError::Offline)));
}

#[tokio::test]
async fn a_download_gets_a_safe_name_and_is_not_repeated() {
    let folder = TempDir::new().unwrap();
    let site = site(vec![answer("200 OK", "audio/x-wav", WAV)]);
    let library = library(&site);
    let item = sound(&site.address);
    let inside = folder.path().join("web");
    let path = library.download(&item, &inside, &|_| ()).await.unwrap();
    assert_eq!(path.parent(), Some(inside.as_path()));
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("Olas-") && path.extension().is_some_and(|end| end == "wav"));
    assert_eq!(std::fs::read(&path).unwrap(), WAV);
    assert_eq!(
        library.download(&item, &inside, &|_| ()).await.unwrap(),
        path
    );
}

#[tokio::test]
async fn a_file_that_is_not_what_it_says_leaves_nothing_behind() {
    let folder = TempDir::new().unwrap();
    let cut = b"HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ncontent-length: 900\r\n\r\nRIFF";
    let huge = b"HTTP/1.1 200 OK\r\ncontent-type: audio/wav\r\ncontent-length: 90000000000\r\n\r\n";
    let site = site(vec![
        answer("200 OK", "text/html", WAV),
        answer("200 OK", "audio/wav", b"#EXTM3U\nfile:///secret"),
        cut.to_vec(),
        huge.to_vec(),
        answer("404 Not Found", "audio/wav", WAV),
    ]);
    let library = library(&site);
    let item = sound(&site.address);
    let mut failures = Vec::new();
    for _ in 0..5 {
        let result = library.download(&item, folder.path(), &|_| ()).await;
        failures.push(result.unwrap_err());
    }
    assert!(matches!(
        failures[..],
        [
            WebError::WrongKind,
            WebError::WrongKind,
            WebError::Offline,
            WebError::TooLarge,
            WebError::Unexpected(_)
        ]
    ));
    assert!(folder.path().read_dir().unwrap().next().is_none());
}

#[tokio::test]
async fn only_public_secure_addresses_are_opened() {
    let library = Library::new("test/1");
    let folder = TempDir::new().unwrap();
    for address in [
        "http://example.org/",
        "https://127.0.0.1/",
        "https://[::1]/",
        "https://localhost/",
        "file:///etc/",
    ] {
        let result = library
            .download(&sound(address), folder.path(), &|_| ())
            .await;
        assert!(matches!(result, Err(WebError::Unexpected(_))), "{address}");
    }
    let picture = library.picture("https://example.org/a.jpg").await;
    assert!(matches!(picture, Err(WebError::Unexpected(_))));
}

#[tokio::test]
#[ignore = "asks the real sites and downloads small files; run it with --ignored --nocapture"]
async fn the_real_sites_answer_and_give_usable_files() {
    let library = Library::new(concat!("video-editor/", env!("CARGO_PKG_VERSION")));
    let folder = TempDir::new().unwrap();
    for (kind, source, text) in [
        (MediaKind::Image, WebSource::Commons, "waves"),
        (MediaKind::Audio, WebSource::Openverse, "piano"),
    ] {
        let query = WebQuery {
            text: text.into(),
            page: 1,
            ..query(kind, source)
        };
        let found = library.search(&query).await.unwrap();
        println!("{source:?}: {} results", found.items.len());
        let small = |item: &&WebItem| item.bytes.is_none_or(|bytes| bytes < 2 * MEGABYTE);
        let item = found.items.iter().find(small).unwrap();
        println!("{:?}", item.credit);
        if let Some(address) = &item.preview_url {
            let picture = library.picture(address).await.unwrap();
            println!("picture: {} bytes", picture.len());
        }
        let path = library
            .download(item, folder.path(), &|_| ())
            .await
            .unwrap();
        println!("{} bytes {path:?}", path.metadata().unwrap().len());
    }
}

#[tokio::test]
async fn an_origin_address_cannot_add_lines_or_other_schemes_to_the_credits() {
    let result = |origin: &str| {
        json!({
            "id": "a", "title": "Olas", "creator": "Ana", "license": "by",
            "license_version": "4.0", "license_url": "https://creativecommons.org/x",
            "url": "https://cdn.example.org/a.mp3", "foreign_landing_url": origin,
        })
    };
    let results = [
        result("https://example.org/a\nhttps://evil.example \u{1b}[31m\u{202e}"),
        result("file:///c:/secret"),
    ];
    let mut page = commons_page(1, "cc-by-4.0", "audio/ogg", 10);
    page["imageinfo"][0]["descriptionurl"] = json!("https://commons.wikimedia.org/a\n\u{1b}b");
    let body = json!({"results": results}).to_string();
    let other = json!({"query": {"pages": [page]}}).to_string();
    let site = site(vec![
        answer("200 OK", "application/json", body.as_bytes()),
        answer("200 OK", "application/json", other.as_bytes()),
    ]);
    let library = library(&site);
    for source in [WebSource::Openverse, WebSource::Commons] {
        let found = library
            .search(&query(MediaKind::Audio, source))
            .await
            .unwrap();
        assert_eq!(found.items.len(), 1);
        let origin = &found.items[0].credit.origin_url;
        assert!(
            origin.is_ascii() && !origin.contains(char::is_control),
            "{origin:?}"
        );
    }
}
