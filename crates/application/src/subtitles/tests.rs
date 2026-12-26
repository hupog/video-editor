use super::*;
use domain::{Canvas, SequenceId};

fn ms(value: i64) -> TimeCode {
    TimeCode::from_millis(value)
}

fn cue(start: i64, end: i64, text: &str) -> Cue {
    Cue {
        start: ms(start),
        end: ms(end),
        text: text.into(),
    }
}

#[test]
fn srt_and_vtt_are_read_without_their_marks() {
    let srt = "1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Hola</i>,\r\n{\\an8}¿qué tal?\r\n\r\n2\r\n00:01:00,5 --> 00:01:02,000\r\n3 < 4 & {así}\r\n";
    let found = read(srt.as_bytes()).unwrap();
    let expected = [
        cue(1000, 2500, "Hola, ¿qué tal?"),
        cue(60_500, 62_000, "3 < 4 & {así}"),
    ];
    assert_eq!((found.cues.as_slice(), found.ignored), (&expected[..], 0));
    let vtt = "WEBVTT - prueba\n\nSTYLE\n::cue { color: red }\n\nNOTE nada\n\nuno\n00:01.000 --> 00:02.500 align:start position:0%\n<v Ana>Hola <00:01.500><c.big>a</c> todos &amp;lt; &lt;3\n";
    let found = read(vtt.as_bytes()).unwrap();
    assert_eq!(found.cues, [cue(1000, 2500, "Hola a todos &lt; <3")]);
}

#[test]
fn old_and_wide_encodings_keep_their_accents() {
    let text = "1\n00:00:00,000 --> 00:00:01,000\nmañana “sí” 5 €\n";
    let western: Vec<u8> = text
        .chars()
        .map(|letter| match letter {
            '“' => 0x93,
            '”' => 0x94,
            '€' => 0x80,
            other => u8::try_from(u32::from(other)).unwrap(),
        })
        .collect();
    let wide = |order: fn(u16) -> [u8; 2], mark: [u8; 2]| -> Vec<u8> {
        let units = text.encode_utf16().flat_map(order);
        mark.into_iter().chain(units).collect()
    };
    for data in [
        western,
        [&[0xEF, 0xBB, 0xBF], text.as_bytes()].concat(),
        wide(u16::to_le_bytes, [0xFF, 0xFE]),
        wide(u16::to_be_bytes, [0xFE, 0xFF]),
    ] {
        assert_eq!(read(&data).unwrap().cues[0].text, "mañana “sí” 5 €");
    }
}

#[test]
fn broken_cues_are_counted_and_the_rest_is_kept() {
    let text = "00:00:05,000 --> 00:00:04,000\nal revés\n\n99:00:00,000 --> 99:00:01,000\ntarde\n\n00:61:00,000 --> 00:62:00,000\nminuto\n\n00:00:01,000 --> 00:00:02,000\n\n\n-1:00 --> 00:02\nmenos\n\n00:00:01,000 --> 00:00:02,000\n\u{202E}bien\u{7}\n";
    let found = read(text.as_bytes()).unwrap();
    assert_eq!(found.cues, [cue(1000, 2000, "bien")]);
    assert_eq!(found.ignored, 5);
}

#[test]
fn a_file_without_subtitles_or_with_too_many_is_refused() {
    for data in [
        &b""[..],
        b"hola",
        b"\xFF\xFE\x00",
        b"-->",
        b"\x00\x01\x02 --> \xFF",
    ] {
        assert!(read(data).is_err());
    }
    let many = "00:00:01,000 --> 00:00:02,000\na\n\n".repeat(MOST_CUES + 1);
    assert!(read(many.as_bytes()).is_err());
}

#[test]
fn cues_at_the_same_time_take_turns_in_one_track() {
    let text = "00:01.000 --> 00:04.000\nuno\n\n00:01.000 --> 00:03.000\ndos\n\n00:02.000 --> 00:05.000\ntres\n";
    let found = read(text.as_bytes()).unwrap();
    assert_eq!(
        found.cues,
        [cue(1000, 2000, "uno dos"), cue(2000, 5000, "tres")]
    );
}

#[test]
fn what_is_written_is_read_again() {
    let empty = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    let cues_in = vec![
        cue(0, 1500, "Uno & <dos>"),
        cue(3_661_004, 3_662_000, "tres --> cuatro"),
    ];
    let mut known = Read {
        cues: cues_in.clone(),
        ignored: 0,
    };
    let commands = placed(&empty, &mut known).unwrap();
    let timeline = domain::apply(&empty, &commands, &domain::AssetCatalog::new()).unwrap();
    assert_eq!(cues(&timeline), cues_in);
    let vtt = written(&cues(&timeline), SubtitleFormatDto::Vtt);
    assert!(vtt.contains("01:01:01.004 --> 01:01:02.000"), "{vtt}");
    assert_eq!(read(vtt.as_bytes()).unwrap().cues, cues_in);
    let srt = written(&cues(&timeline), SubtitleFormatDto::Srt);
    assert!(srt.contains("00:00:00,000 --> 00:00:01,500"), "{srt}");
    assert_eq!(read(srt.as_bytes()).unwrap().cues[1].text, "tres -> cuatro");
}

#[test]
fn marks_that_are_never_closed_do_not_hold_the_reading() {
    for mark in ["<a", "{\\"] {
        let content = format!("00:01.000 --> 00:02.000\n{}\n", mark.repeat(500_000));
        let started = std::time::Instant::now();
        let read = read(content.as_bytes()).unwrap();
        assert_eq!(read.cues[0].text.chars().count(), 1000);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }
}

#[test]
fn many_subtitles_at_the_same_moment_do_not_join_into_an_endless_text() {
    let cue = format!("00:01.000 --> 00:02.000\n{}\n\n", "palabra ".repeat(100));
    let read = read(cue.repeat(1000).as_bytes()).unwrap();
    assert_eq!(read.cues.len(), 1);
    assert!(read.cues[0].text.chars().count() <= 1000);
}
