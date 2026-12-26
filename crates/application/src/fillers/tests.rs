use super::*;
use domain::{
    AssetFacts, AssetId, Canvas, LinkId, Placement, SequenceId, Span, Speed, StyleId, Track,
    TrackId, TrackState, Transcript, TranscriptSegment, TranscriptWord,
};

const fn ms(millis: i64) -> TimeCode {
    TimeCode::from_millis(millis)
}

fn range(start: i64, end: i64) -> TimeRange {
    TimeRange::new(ms(start), ms(end)).unwrap()
}

fn analysis(words: &[(&str, i64, i64)], silences: &[(i64, i64)]) -> Analysis {
    let words = words.iter().map(|(text, start, end)| TranscriptWord {
        text: (*text).into(),
        range: range(*start, *end),
    });
    Analysis {
        transcript: Transcript {
            language: "es".into(),
            segments: vec![TranscriptSegment {
                text: "dicho".into(),
                range: range(0, 20_000),
                words: words.collect(),
            }],
        },
        silences: silences
            .iter()
            .map(|(start, end)| Span(range(*start, *end)))
            .collect(),
        ..Analysis::default()
    }
}

struct Talk {
    timeline: Timeline,
    catalog: AssetCatalog,
    analyses: Analyses,
    tracks: [TrackId; 3],
}

const WORDS: [(&str, i64, i64); 5] = [
    ("Hola,", 0, 600),
    ("eh,", 600, 1000),
    ("vengo", 1000, 1500),
    ("hoy", 1500, 2000),
    ("aquí.", 4000, 5000),
];

fn talk(speed: Speed) -> Talk {
    let asset = AssetId::generate();
    let facts = AssetFacts {
        duration: Some(ms(20_000)),
        has_video: true,
        has_audio: true,
    };
    let tracks = std::array::from_fn(|_| TrackId::generate());
    let kinds = [TrackKind::Video, TrackKind::Audio, TrackKind::Caption];
    let mut commands: Vec<_> = tracks
        .into_iter()
        .zip(kinds)
        .map(|(id, kind)| crate::manual::add_track(id, kind, "T"))
        .collect();
    let analysis = analysis(&WORDS, &[(2000, 4000)]);
    let content = Content::Asset {
        asset_id: asset,
        source_start: TimeCode::ZERO,
        speed,
    };
    let length = speed.source_to_timeline(ms(5000));
    let link = Some(LinkId::generate());
    let mut clips: Vec<_> = tracks[..2]
        .iter()
        .map(|track| {
            let mut clip = Clip::new(ClipId::generate(), TimeCode::ZERO, length, content.clone());
            clip.link = link;
            (*track, clip)
        })
        .collect();
    let spoken = crate::captions::for_clip(
        &analysis.transcript,
        &clips[0].1,
        (&StyleId::new("block"), 24),
    );
    clips.extend(spoken.into_iter().map(|clip| (tracks[2], clip)));
    commands.push(EditCommand::AddClips {
        clips,
        placement: Placement::Strict,
    });
    let catalog = AssetCatalog::from([(asset, facts)]);
    let empty = Timeline::new(SequenceId::generate(), Canvas::VERTICAL).unwrap();
    Talk {
        timeline: domain::apply(&empty, &commands, &catalog).unwrap(),
        catalog,
        analyses: Analyses::from([(asset, analysis)]),
        tracks,
    }
}

const BOTH: PausesDto = PausesDto {
    fillers: true,
    silences: true,
};

impl Talk {
    fn cleaned(&self, pauses: PausesDto) -> Cleaned {
        let chosen = Chosen::new(&self.timeline, &[]);
        cleaned(
            &self.timeline,
            &chosen,
            pauses,
            &self.analyses,
            &self.catalog,
        )
    }

    fn applied(&self, pauses: PausesDto) -> Timeline {
        let commands = self.cleaned(pauses).commands;
        domain::apply(&self.timeline, &commands, &self.catalog).unwrap()
    }
}

fn sources(track: &Track) -> Vec<(i64, i64)> {
    let ranges = track.clips.iter().filter_map(Clip::source_range);
    ranges
        .map(|range| (range.start().as_millis(), range.end().as_millis()))
        .collect()
}

fn texts(track: &Track) -> Vec<String> {
    let clips = track.clips.iter();
    clips
        .map(|clip| match &clip.content {
            Content::Caption { words, .. } => {
                let words: Vec<_> = words.iter().map(|word| word.text.as_str()).collect();
                words.join(" ")
            }
            _ => String::new(),
        })
        .collect()
}

#[test]
fn fillers_and_silences_go_with_their_sound_and_captions() {
    let talk = talk(Speed::NORMAL);
    let after = talk.applied(BOTH);
    let expected = [(0, 600), (1000, 2166), (3866, 5000)];
    for track in &talk.tracks[..2] {
        assert_eq!(sources(after.track(*track).unwrap()), expected);
    }
    assert_eq!(after.duration(), ms(2900));
    let captions = texts(after.track(talk.tracks[2]).unwrap());
    assert_eq!(captions, ["Hola,", "vengo hoy", "aquí."]);
}

#[test]
fn the_proposal_counts_exactly_what_is_cut() {
    let talk = talk(Speed::NORMAL);
    let cuts = talk.cleaned(BOTH).cuts;
    let found: Vec<_> = cuts
        .iter()
        .map(|cut| {
            (
                cut.fillers.join(" "),
                cut.silence,
                TimeCode::from_ticks(cut.at_ticks),
            )
        })
        .collect();
    let silence = TimeCode::from_ticks(cuts[1].at_ticks);
    assert_eq!(
        found,
        [
            ("eh".into(), false, ms(600)),
            (String::new(), true, silence)
        ]
    );
    let removed: i64 = cuts.iter().map(|cut| cut.duration_ticks).sum();
    let after = talk.applied(BOTH).duration();
    assert_eq!(
        talk.timeline.duration() - after,
        TimeCode::from_ticks(removed)
    );
    let only = |fillers, silences| talk.cleaned(PausesDto { fillers, silences }).cuts.len();
    assert_eq!(
        (only(true, false), only(false, true), only(false, false)),
        (1, 1, 0)
    );
}

#[test]
fn a_faster_clip_is_cut_at_the_same_words() {
    let talk = talk(Speed::new(2, 1).unwrap());
    let after = talk.applied(PausesDto {
        fillers: true,
        silences: false,
    });
    let picture = sources(after.track(talk.tracks[0]).unwrap());
    assert_eq!(picture, [(0, 600), (1000, 5000)]);
}

#[test]
fn locked_sound_is_never_separated_from_its_picture() {
    let talk = talk(Speed::NORMAL);
    let lock = EditCommand::SetTrackState {
        id: talk.tracks[1],
        state: TrackState {
            locked: true,
            ..TrackState::default()
        },
    };
    let timeline = domain::apply(&talk.timeline, &[lock], &talk.catalog).unwrap();
    let locked = Talk { timeline, ..talk };
    assert_eq!(locked.cleaned(BOTH).cuts.len(), 0);
}

#[test]
fn the_words_of_a_song_are_not_fillers() {
    let mut talk = talk(Speed::NORMAL);
    let unlink = EditCommand::SetLink {
        clips: talk.timeline.clips().map(|(_, clip)| clip.id).collect(),
        link: None,
    };
    talk.timeline = domain::apply(&talk.timeline, &[unlink], &talk.catalog).unwrap();
    for analysis in talk.analyses.values_mut() {
        analysis.beats = Some(vec![ms(0), ms(500)]);
    }
    assert_eq!(talk.cleaned(BOTH).cuts.len(), 0);
}

#[test]
fn a_pause_is_kept_while_another_person_speaks() {
    let mut talk = talk(Speed::NORMAL);
    let other = AssetId::generate();
    let facts = AssetFacts {
        duration: Some(ms(20_000)),
        has_video: false,
        has_audio: true,
    };
    talk.catalog.insert(other, facts);
    let answer = analysis(&[("Claro", 2200, 3800)], &[(4000, 20_000)]);
    talk.analyses.insert(other, answer);
    let track = TrackId::generate();
    let content = Content::Asset {
        asset_id: other,
        source_start: TimeCode::ZERO,
        speed: Speed::NORMAL,
    };
    let clip = Clip::new(ClipId::generate(), TimeCode::ZERO, ms(5000), content);
    let commands = [
        crate::manual::add_track(track, TrackKind::Audio, "B"),
        EditCommand::AddClips {
            clips: vec![(track, clip)],
            placement: Placement::Strict,
        },
    ];
    talk.timeline = domain::apply(&talk.timeline, &commands, &talk.catalog).unwrap();
    let after = talk.applied(BOTH);
    let voice = sources(after.track(talk.tracks[1]).unwrap());
    assert_eq!(voice, [(0, 5000)]);
    assert_eq!(sources(after.track(track).unwrap()), [(0, 5000)]);
}
