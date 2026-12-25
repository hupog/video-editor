use domain::MediaKind;
use reqwest::Url;

const LONGEST_NAME: usize = 60;
const LONGEST_ENTITY: usize = 10;

pub(crate) const EXTENSIONS: [&str; 8] =
    ["jpg", "png", "webp", "webm", "ogg", "mp3", "wav", "flac"];

pub(crate) fn extension(head: &[u8], kind: MediaKind) -> Option<&'static str> {
    let at_eight = head.get(8..12);
    let found = match head {
        [0xFF, 0xD8, 0xFF, ..] => (MediaKind::Image, "jpg"),
        [0x89, b'P', b'N', b'G', ..] => (MediaKind::Image, "png"),
        [b'R', b'I', b'F', b'F', ..] if at_eight == Some(b"WEBP") => (MediaKind::Image, "webp"),
        [b'R', b'I', b'F', b'F', ..] if at_eight == Some(b"WAVE") => (MediaKind::Audio, "wav"),
        [0x1A, 0x45, 0xDF, 0xA3, ..] if kind != MediaKind::Image => (kind, "webm"),
        [b'O', b'g', b'g', b'S', ..] if kind != MediaKind::Image => (kind, "ogg"),
        [b'f', b'L', b'a', b'C', ..] => (MediaKind::Audio, "flac"),
        [b'I', b'D', b'3', ..] => (MediaKind::Audio, "mp3"),
        [0xFF, second, ..] if second & 0xE6 == 0xE2 => (MediaKind::Audio, "mp3"),
        _ => return None,
    };
    (found.0 == kind).then_some(found.1)
}

pub(crate) fn file_stem(title: &str, mark: &str) -> String {
    let words = title.split(|letter: char| !letter.is_alphanumeric());
    let joined = words
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let short: String = joined.chars().take(LONGEST_NAME).collect();
    format!("{short}-{mark}").trim_start_matches('-').to_owned()
}

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hexadecimal) => u32::from_str_radix(hexadecimal, 16),
                None => number.parse(),
            };
            char::from_u32(code.ok()?)
        }
    }
}

const fn is_hidden(letter: char) -> bool {
    matches!(letter, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

pub(crate) fn page_address(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.into())
}

pub(crate) fn plain(markup: &str) -> String {
    let mut text = String::new();
    let mut rest = markup;
    while let Some(at) = rest.find('<') {
        text.push_str(&rest[..at]);
        text.push(' ');
        rest = rest[at..].find('>').map_or("", |end| &rest[at + end + 1..]);
    }
    text.push_str(rest);
    let mut decoded = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let found = rest
            .bytes()
            .take(LONGEST_ENTITY)
            .position(|letter| letter == b';')
            .and_then(|end| Some((entity(&rest[..end])?, &rest[end + 1..])));
        if let Some((letter, after)) = found {
            decoded.push(letter);
            rest = after;
        } else {
            decoded.push('&');
        }
    }
    decoded.push_str(rest);
    decoded
        .replace(char::is_control, " ")
        .replace(is_hidden, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(200)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_its_content_and_must_be_the_promised_kind() {
        let wav = b"RIFF\0\0\0\0WAVEfmt ";
        assert_eq!(extension(wav, MediaKind::Audio), Some("wav"));
        assert_eq!(extension(wav, MediaKind::Image), None);
        assert_eq!(
            extension(&[0xFF, 0xD8, 0xFF, 0xE0], MediaKind::Image),
            Some("jpg")
        );
        assert_eq!(
            extension(&[0xFF, 0xFB, 0x90], MediaKind::Audio),
            Some("mp3")
        );
        assert_eq!(extension(b"OggS\0", MediaKind::Video), Some("ogg"));
        for unsafe_content in [
            &b"#EXTM3U\n"[..],
            b"<svg xmlns",
            b"<!DOCTYPE html>",
            b"MZ",
            b"",
        ] {
            for kind in [MediaKind::Audio, MediaKind::Image, MediaKind::Video] {
                assert_eq!(extension(unsafe_content, kind), None);
            }
        }
    }

    #[test]
    fn file_names_never_leave_the_folder() {
        assert_eq!(
            file_stem("../../Olas: Málaga?.exe", "ab12"),
            "Olas-Málaga-exe-ab12"
        );
        assert_eq!(file_stem("///", "ab12"), "ab12");
        assert!(file_stem(&"a".repeat(500), "ab12").len() < 80);
    }

    #[test]
    fn markup_becomes_plain_text() {
        assert_eq!(
            plain("<a href=\"//x\" title=\"a\">Tom &amp; Jerry</a>\n&#39;s <b>photo"),
            "Tom & Jerry 's photo"
        );
        assert_eq!(plain("a & b &unknown; \u{202E}c"), "a & b &unknown; c");
        assert_eq!(plain("broken <a href"), "broken");
    }

    #[test]
    fn many_ampersands_do_not_take_quadratic_time() {
        let started = std::time::Instant::now();
        assert_eq!(plain(&"&".repeat(2 << 20)), "&".repeat(200));
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }
}
