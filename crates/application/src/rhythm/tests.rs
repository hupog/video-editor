use super::*;
use domain::{
    AssetFacts, Canvas, Placement, SequenceId, Speed, TrackId, TrackState, Transcript,
    TranscriptSegment, TranscriptWord,
};

const fn ms(millis: i64) -> TimeCode {
    TimeCode::from_millis(millis)
}

struct Montage {
    timeline: Timeline,
    catalog: AssetCatalog,
    beats: Beats,
    transcripts: Transcripts,
    film: AssetId,
    picture: TrackId,
}

fn media(asset: AssetId, start: i64, duration: i64, source: i64) -> Clip {
    let content = Content::Asset {
        asset_id: asset,
        source_start: ms(source),
        speed: Speed::NORMAL,
    };
    Clip::new(ClipId::generate(), ms(start), ms(duration), content)
}

fn edit(montage: &mut Montage, commands: &[EditCommand]) {
    montage.timeline = domain::apply(&montage.timeline, commands, &montage.catalog).unwrap();
}

fn montage(shots: &[(i64, i64, i64)]) -> Montage {
    let (film, song) = (AssetId::generate(), AssetId::generate());
    let facts = |has_video| AssetFacts {
        duration: Some(ms(20_000)),
        has_video,
        has_audio: true,
    };
    let [picture, sound, music] = std::array::from_fn(|_| TrackId::generate());
    let mut montage = Montage {
        timeline: Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap(),
        catalog: AssetCatalog::from([(film, facts(true)), (song, facts(false))]),
        beats: Beats::from([(song, (0..40).map(|beat| ms(beat * 500)).collect())]),
        transcripts: Transcripts::new(),
        film,
        picture,
    };
    let mut commands: Vec<_> = [
        (picture, TrackKind::Video, "V1"),
        (sound, TrackKind::Audio, "A1"),
        (music, TrackKind::Audio, "A2"),
    ]
    .into_iter()
    .map(|(id, kind, name)| crate::manual::add_track(id, kind, name))
    .collect();
    let mut clips = vec![(music, media(song, 0, 10_000, 0))];
    for (start, duration, source) in shots {
        let link = Some(LinkId::generate());
        for track in [picture, sound] {
            let mut clip = media(film, *start, *duration, *source);
            clip.link = link;
            clips.push((track, clip));
        }
    }
    commands.push(EditCommand::AddClips {
        clips,
        placement: Placement::Strict,
    });
    edit(&mut montage, &commands);
    montage
}

impl Montage {
    fn on_beat(&self, chosen: &[ClipId]) -> Result<Vec<EditCommand>, &'static str> {
        on_beat(
            &self.timeline,
            &Chosen::new(&self.timeline, chosen),
            &self.beats,
            &self.transcripts,
            &self.catalog,
        )
    }

    fn cut(&mut self) -> Vec<(i64, i64)> {
        let commands = self.on_beat(&[]).unwrap();
        edit(self, &commands);
        self.shots()
    }

    fn pictures(&self) -> &[Clip] {
        &self.timeline.track(self.picture).unwrap().clips
    }

    fn shots(&self) -> Vec<(i64, i64)> {
        let shots = self.pictures().iter();
        shots
            .map(|clip| (clip.start.as_millis(), clip.end().as_millis()))
            .collect()
    }

    fn say(&mut self, start: i64, end: i64) {
        let range = TimeRange::new(ms(start), ms(end)).unwrap();
        let word = TranscriptWord {
            text: "hola".into(),
            range,
        };
        let transcript = Transcript {
            language: "es".into(),
            segments: vec![TranscriptSegment {
                text: "hola".into(),
                range,
                words: vec![word],
            }],
        };
        self.transcripts.insert(self.film, transcript);
    }
}

#[test]
fn near_cuts_move_to_a_beat_without_gaps_and_far_ones_stay() {
    let mut montage = montage(&[(0, 2100, 1000), (2100, 1700, 5000), (3800, 2000, 9000)]);
    assert_eq!(montage.cut(), [(0, 2000), (2000, 4000), (4000, 5800)]);
    let again = montage.on_beat(&[]);
    assert_eq!(again, Err("the cuts are already on the beat"));
}

#[test]
fn a_cut_without_enough_source_takes_the_other_near_beat_or_stays() {
    let mut short = montage(&[(0, 1900, 18_100), (1900, 2000, 5000)]);
    assert_eq!(short.on_beat(&[]), Err("no cut can move to a beat"));
    short
        .beats
        .values_mut()
        .for_each(|beats| beats.push(ms(1800)));
    assert_eq!(short.cut(), [(0, 1800), (1800, 3900)]);
}

#[test]
fn only_the_cuts_of_the_chosen_clips_move() {
    let mut montage = montage(&[(0, 2100, 1000), (2100, 2000, 5000), (4100, 2000, 9000)]);
    let first = montage.pictures()[0].id;
    let commands = montage.on_beat(&[first]).unwrap();
    edit(&mut montage, &commands);
    assert_eq!(montage.shots(), [(0, 2000), (2000, 4100), (4100, 6100)]);
}

#[test]
fn a_cut_never_moves_over_a_word_that_is_heard() {
    let mut montage = montage(&[(0, 2100, 1000), (2100, 1900, 5000)]);
    montage.say(3000, 3050);
    assert_eq!(montage.on_beat(&[]), Err("no cut can move to a beat"));
    montage.say(2000, 2900);
    assert!(montage.on_beat(&[]).is_ok());
}

#[test]
fn locked_tracks_and_silent_music_change_nothing() {
    let shots = [(0, 2100, 1000), (2100, 1900, 5000)];
    let mut locked = montage(&shots);
    let state = |locked, muted| TrackState {
        locked,
        muted,
        ..TrackState::default()
    };
    for track in 0..2 {
        let id = locked.timeline.tracks()[track].id;
        let own = state(true, false);
        edit(
            &mut locked,
            &[EditCommand::SetTrackState { id, state: own }],
        );
        assert!(locked.on_beat(&[]).is_err());
        let open = state(false, false);
        edit(
            &mut locked,
            &[EditCommand::SetTrackState { id, state: open }],
        );
    }
    let id = locked.timeline.tracks()[2].id;
    let own = state(false, true);
    edit(
        &mut locked,
        &[EditCommand::SetTrackState { id, state: own }],
    );
    let silent = locked.on_beat(&[]);
    assert_eq!(silent, Err("no music with a clear beat is heard"));
}

#[test]
fn music_that_ended_with_the_picture_still_does_when_it_gets_shorter() {
    let mut after = montage(&[(0, 10_000, 0)]);
    let before = after.timeline.clone();
    let trim = EditCommand::Trim {
        clip: after.pictures()[0].id,
        edge: Edge::End,
        delta: ms(-3000),
        mode: TrimMode::Ripple,
    };
    edit(&mut after, &[trim]);
    let fitted = music_ended_with(&before, &after.timeline, |_| true);
    assert_eq!(music_ended_with(&before, &after.timeline, |_| false), []);
    edit(&mut after, &fitted);
    assert_eq!(after.timeline.duration(), ms(7000));
    assert_eq!(music_ended_with(&before, &after.timeline, |_| true), []);
}
