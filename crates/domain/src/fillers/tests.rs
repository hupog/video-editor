use super::*;
use crate::media::{Span, Transcript, TranscriptSegment};

fn range(start: i64, end: i64) -> TimeRange {
    TimeRange::new(TimeCode::from_millis(start), TimeCode::from_millis(end)).unwrap()
}

fn said(language: &str, words: &[(&str, i64, i64)]) -> Analysis {
    let words = words.iter().map(|(text, start, end)| TranscriptWord {
        text: (*text).into(),
        range: range(*start, *end),
    });
    Analysis {
        transcript: Transcript {
            language: language.into(),
            segments: vec![TranscriptSegment {
                text: String::new(),
                range: range(0, 60_000),
                words: words.collect(),
            }],
        },
        ..Analysis::default()
    }
}

fn found(analysis: &Analysis) -> Vec<(String, i64, i64)> {
    let fillers = fillers(analysis).into_iter();
    fillers
        .map(|filler| {
            let (start, end) = (filler.cut.start(), filler.cut.end());
            (filler.text, start.as_millis(), end.as_millis())
        })
        .collect()
}

#[test]
fn hesitations_are_found_in_spanish_and_english_only() {
    let spanish = [
        ("Hola,", 0, 400),
        ("eeeh,", 400, 700),
        ("vengo", 700, 1000),
        ("Emm…", 1000, 1300),
        ("ya", 1300, 1500),
    ];
    let expected = [("eeeh".into(), 400, 700), ("emm".into(), 1000, 1300)];
    assert_eq!(found(&said("es", &spanish)), expected);
    let english = [("So", 0, 200), ("um,", 200, 500), ("we", 500, 700)];
    assert_eq!(found(&said("en", &english)), [("um".into(), 200, 500)]);
    let german = [("Er", 0, 200), ("kommt", 200, 500), ("um", 500, 700)];
    assert_eq!(found(&said("de", &german)), []);
}

#[test]
fn questions_calls_units_and_words_with_meaning_stay() {
    let kept = [
        ("¿Vale,", 0, 300),
        ("eh?", 300, 500),
        ("¡Eh!", 1000, 1200),
        ("Mide", 1200, 1500),
        ("5", 1500, 1700),
        ("mm", 1700, 2000),
        ("este", 2000, 2200),
        ("producto", 2200, 2700),
        ("bueno,", 2700, 3000),
        ("y", 3000, 3100),
        ("barato.", 3100, 3600),
        ("¿Cuál?", 4000, 4300),
        ("Este.", 4700, 5000),
        ("Vale", 5500, 5800),
    ];
    assert_eq!(found(&said("es", &kept)), []);
}

#[test]
fn a_doubtful_word_goes_only_when_it_trails_off_between_pauses() {
    let alone = [("Es", 0, 300), ("este…", 700, 1000), ("azul", 1400, 1800)];
    assert_eq!(found(&said("es", &alone)), [("este".into(), 700, 1400)]);
    let joined = [("Es", 0, 300), ("este…", 700, 1000), ("azul", 1100, 1800)];
    assert_eq!(found(&said("es", &joined)), []);
}

#[test]
fn the_pause_after_a_filler_is_cut_but_a_breath_is_kept() {
    let close = [("Es", 0, 300), ("eh", 300, 600), ("azul", 1000, 1800)];
    assert_eq!(found(&said("es", &close)), [("eh".into(), 300, 700)]);
}

#[test]
fn words_with_impossible_times_are_never_cut() {
    for words in [
        vec![("uno", 0, 1000), ("eh", 500, 800), ("dos", 1000, 1500)],
        vec![("uno", 2000, 3000), ("eh", 1000, 1200), ("dos", 3000, 3500)],
        vec![("uno", 0, 300), ("eh", 300, 9000), ("dos", 9000, 9500)],
        vec![("eh", -500, 200), ("dos", 300, 500)],
    ] {
        assert_eq!(found(&said("es", &words)), []);
    }
}

#[test]
fn long_silences_leave_a_breath_and_need_speech_around() {
    let mut analysis = said("es", &[("uno", 0, 1000), ("dos", 3000, 3500)]);
    analysis.silences = [(1000, 3000), (3500, 4100), (2900, 4900)]
        .map(|(start, end)| Span(range(start, end)))
        .to_vec();
    assert_eq!(long_silences(&analysis), [range(1150, 2850)]);
    analysis.transcript.segments.clear();
    assert_eq!(long_silences(&analysis), []);
}
