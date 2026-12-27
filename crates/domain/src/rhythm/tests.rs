use super::*;
use crate::ids::{ClipId, LinkId, SequenceId, TrackId};
use crate::media::Analysis;
use crate::time::Speed;
use crate::timeline::{Canvas, Track, TrackKind};

const fn ms(millis: i64) -> TimeCode {
    TimeCode::from_millis(millis)
}

fn every(gap: i64, count: i64) -> Vec<TimeCode> {
    (0..count).map(|number| ms(number * gap)).collect()
}

fn song(asset: AssetId, start: i64, duration: i64, speed: Speed) -> Clip {
    let content = Content::Asset {
        asset_id: asset,
        source_start: ms(1000),
        speed,
    };
    Clip::new(ClipId::generate(), ms(start), ms(duration), content)
}

#[test]
fn a_tempo_is_always_a_usual_number_or_unknown() {
    assert_eq!(tempo(&every(500, 9)), Some(120.0));
    for strange in [
        Vec::new(),
        every(500, 3),
        every(0, 9),
        every(1, 9),
        every(60_000, 9),
        every(-500, 9),
    ] {
        assert_eq!(tempo(&strange), None);
    }
}

#[test]
fn beats_follow_the_place_and_speed_of_the_clip() {
    let fast = song(AssetId::generate(), 5000, 1000, Speed::new(2, 1).unwrap());
    let shown = beats_in(&fast, &every(500, 20));
    assert_eq!(shown, [5000, 5250, 5500, 5750].map(ms));
}

#[test]
fn beats_of_a_reversed_or_still_clip_are_where_they_are_heard() {
    let mut back = song(AssetId::generate(), 5000, 1000, Speed::new(2, 1).unwrap());
    back.pace.direction = crate::pace::Direction::Backward;
    let shown = beats_in(&back, &[ms(1200), ms(2600)]);
    assert_eq!(shown, [5200, 5900].map(ms));
    back.pace.direction = crate::pace::Direction::Still;
    assert_eq!(beats_in(&back, &every(500, 20)), []);
}

#[test]
fn the_tempo_of_a_video_is_the_one_of_its_longest_music() {
    let (short, long) = (AssetId::generate(), AssetId::generate());
    let mut own = Track::new(TrackId::generate(), TrackKind::Audio, "A1");
    let mut filmed = song(short, 20_000, 60_000, Speed::NORMAL);
    filmed.link = Some(LinkId::generate());
    own.clips = vec![
        song(short, 0, 4000, Speed::NORMAL),
        song(long, 4000, 9000, Speed::NORMAL),
        filmed,
    ];
    let mut timeline = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    timeline.tracks = vec![own];
    let measured = |gap| Analysis {
        beats: Some(every(gap, 200)),
        ..Analysis::default()
    };
    let mut analyses = Analyses::from([(short, measured(600)), (long, measured(500))]);
    assert_eq!(music_tempo(&timeline, &analyses), Some(120.0));
    analyses.insert(long, Analysis::default());
    assert_eq!(music_tempo(&timeline, &analyses), Some(100.0));
}

#[test]
fn an_analysis_from_before_reads_as_not_measured() {
    let old = r#"{"transcript":{"language":"es","segments":[]},"silences":[],"scene_cuts":[]}"#;
    let read: Analysis = serde_json::from_str(old).unwrap();
    assert_eq!(read.beats, None);
}
