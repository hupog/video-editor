use super::*;
use crate::ids::{ClipId, SequenceId, TrackId};
use crate::media::{TranscriptSegment, TranscriptWord};
use crate::time::{Speed, TimeRange};
use crate::timeline::{Canvas, Title, Transition, Word};

const fn ms(millis: i64) -> TimeCode {
    TimeCode::from_millis(millis)
}

fn shot(asset: AssetId, start: i64, duration: i64, source: i64) -> Clip {
    let content = Content::Asset {
        asset_id: asset,
        source_start: ms(source),
        speed: Speed::NORMAL,
    };
    Clip::new(ClipId::generate(), ms(start), ms(duration), content)
}

fn track(kind: TrackKind, clips: Vec<Clip>) -> Track {
    let mut track = Track::new(TrackId::generate(), kind, "track");
    track.clips = clips;
    track
}

fn timeline(tracks: Vec<Track>) -> Timeline {
    let mut timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    timeline.tracks = tracks;
    timeline
}

fn close(found: f64, expected: f64) -> bool {
    (found - expected).abs() < 0.01
}

fn talk(words: usize, every: i64) -> Transcript {
    let words: Vec<_> = (0..words)
        .zip((0..).step_by(usize::try_from(every).unwrap()))
        .map(|(number, start)| TranscriptWord {
            text: format!("w{number}"),
            range: TimeRange::new(ms(start), ms(start + every)).unwrap(),
        })
        .collect();
    Transcript {
        language: "es".into(),
        segments: vec![TranscriptSegment {
            text: "talk".into(),
            range: TimeRange::new(ms(0), words.last().unwrap().range.end()).unwrap(),
            words,
        }],
    }
}

fn analysis(transcript: Transcript, scene_cuts: Vec<TimeCode>) -> Analysis {
    Analysis {
        transcript,
        scene_cuts,
        ..Analysis::default()
    }
}

#[test]
fn shots_are_counted_and_placed_in_thirds() {
    let asset = AssetId::generate();
    let clips = vec![
        shot(asset, 0, 1000, 0),
        shot(asset, 1000, 2000, 5000),
        shot(asset, 3000, 3000, 9000),
        shot(asset, 6000, 6000, 20_000),
    ];
    let found = Fingerprint::of_timeline(
        &timeline(vec![track(TrackKind::Video, clips)]),
        &Analyses::new(),
    );
    assert_eq!((found.duration, found.shots), (ms(12_000), 4));
    assert_eq!(found.opening, ms(1000));
    assert_eq!(found.average_shot(), ms(3000));
    assert!(close(found.cuts_per_minute(), 15.0));
    assert_eq!(found.cuts_by_third, [2, 1, 0]);
}

#[test]
fn a_split_that_nobody_sees_is_not_a_cut() {
    let asset = AssetId::generate();
    let mut zoomed = shot(asset, 2000, 1000, 2000);
    zoomed.transform.scale = crate::Animated::Fixed(1.3);
    let clips = vec![
        shot(asset, 0, 1000, 0),
        shot(asset, 1000, 1000, 1000),
        zoomed,
    ];
    let found = Fingerprint::of_timeline(
        &timeline(vec![track(TrackKind::Video, clips)]),
        &Analyses::new(),
    );
    assert_eq!((found.shots, found.opening), (2, ms(2000)));
}

#[test]
fn only_the_picture_on_top_counts() {
    let (first, second) = (AssetId::generate(), AssetId::generate());
    let mut off = shot(first, 6000, 1000, 0);
    off.disabled = true;
    let mut inset = shot(first, 4000, 1000, 0);
    inset.transform.scale = crate::Animated::Fixed(0.3);
    let base = vec![shot(first, 0, 3000, 0), shot(first, 3000, 7000, 8000)];
    let mut hidden = track(TrackKind::Video, vec![shot(second, 8000, 1000, 0)]);
    hidden.state.hidden = true;
    let found = Fingerprint::of_timeline(
        &timeline(vec![
            track(TrackKind::Video, base),
            track(
                TrackKind::Video,
                vec![shot(second, 1000, 2500, 0), inset, off],
            ),
            hidden,
        ]),
        &Analyses::new(),
    );
    assert_eq!((found.shots, found.opening), (3, ms(1000)));
}

#[test]
fn cuts_inside_the_recording_count_when_they_are_shown() {
    let asset = AssetId::generate();
    let cuts = vec![ms(1000), ms(4000), ms(5100), ms(9000)];
    let analyses = Analyses::from([(asset, analysis(Transcript::default(), cuts))]);
    let clips = vec![shot(asset, 0, 3000, 3000), shot(asset, 3000, 2000, 5050)];
    let found =
        Fingerprint::of_timeline(&timeline(vec![track(TrackKind::Video, clips)]), &analyses);
    assert_eq!((found.shots, found.opening), (4, ms(1000)));
}

#[test]
fn captions_titles_and_transitions_are_measured_in_a_project() {
    let asset = AssetId::generate();
    let caption = |start, words: usize| {
        let word = Word {
            text: "uno".into(),
            start: ms(0),
            end: ms(100),
        };
        let content = Content::Caption {
            words: vec![word; words],
            style: StyleId::new("karaoke"),
        };
        Clip::new(ClipId::generate(), ms(start), ms(1000), content)
    };
    let title = Content::Title {
        title: Title {
            text: "Hola".into(),
            style: StyleId::new("title"),
        },
    };
    let mut joined = shot(asset, 5000, 5000, 0);
    joined.transition_in = Some(Transition {
        kind: TransitionKind::Dissolve,
        duration: ms(500),
    });
    let found = Fingerprint::of_timeline(
        &timeline(vec![
            track(TrackKind::Video, vec![shot(asset, 0, 5000, 0), joined]),
            track(
                TrackKind::Video,
                vec![Clip::new(ClipId::generate(), ms(0), ms(1000), title)],
            ),
            track(TrackKind::Caption, vec![caption(0, 2), caption(2000, 4)]),
        ]),
        &Analyses::new(),
    );
    let captions = found.captions.unwrap();
    assert_eq!(captions.style, Some(StyleId::new("karaoke")));
    assert!(close(captions.per_minute, 12.0) && close(captions.words_each, 3.0));
    assert_eq!(found.titles, Some(1));
    assert_eq!(found.transitions, Some(vec![(TransitionKind::Dissolve, 1)]));
}

#[test]
fn only_words_that_are_heard_count() {
    let asset = AssetId::generate();
    let sounds = vec![shot(asset, 0, 1000, 1000), shot(asset, 1000, 2000, 5000)];
    let mut muted = track(TrackKind::Audio, vec![shot(asset, 0, 3000, 0)]);
    muted.state.muted = true;
    let timeline = timeline(vec![track(TrackKind::Audio, sounds), muted]);
    let analyses = Analyses::from([(asset, analysis(talk(20, 500), Vec::new()))]);
    assert_eq!(spoken(&timeline, &analyses), "w2 w3 w10 w11 w12 w13");
    let found = Fingerprint::of_timeline(&timeline, &analyses);
    assert!(close(found.words_per_minute.unwrap(), 120.0));
}

#[test]
fn speech_stays_empty_when_a_recording_was_not_analyzed() {
    let clips = vec![shot(AssetId::generate(), 0, 1000, 0)];
    let timeline = timeline(vec![track(TrackKind::Audio, clips)]);
    let found = Fingerprint::of_timeline(&timeline, &Analyses::new());
    assert_eq!(found.words_per_minute, None);
}

#[test]
fn a_finished_video_only_has_what_can_be_measured() {
    let cuts = [ms(2000), ms(5000), ms(9000)];
    let found = Fingerprint::of_video(ms(10_000), &cuts, Some(&talk(20, 500)));
    assert_eq!((found.shots, found.opening), (4, ms(2000)));
    assert_eq!(found.cuts_by_third, [1, 1, 1]);
    assert!(close(found.words_per_minute.unwrap(), 120.0));
    assert_eq!(
        (found.captions, found.titles, found.transitions),
        (None, None, None)
    );
    let silent = Fingerprint::of_video(ms(10_000), &[], None);
    assert_eq!((silent.shots, silent.words_per_minute), (1, None));
}
