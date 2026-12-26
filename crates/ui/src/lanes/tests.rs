use super::*;
use contracts::{
    ClipKind, ColorDto, LookDto, MarkerDto, TICKS_PER_SECOND, TextStyleDto, VolumeDto,
};

fn clip(start: i64, length: i64) -> ClipDto {
    ClipDto {
        id: Uuid::now_v7(),
        start_ticks: start * TICKS_PER_SECOND,
        duration_ticks: length * TICKS_PER_SECOND,
        kind: ClipKind::Title {
            text: String::new(),
        },
        link_id: None,
        disabled: false,
        speed_percent: 100.0,
        look: LookDto::default(),
        color: ColorDto::default(),
        volume: VolumeDto::default(),
        transition: None,
        lut: None,
        mask: None,
        keyframes: Vec::new(),
        effects: Vec::new(),
        blend: contracts::BlendDto::Normal,
        details: contracts::ClipDetailsDto::default(),
        color_steps: Vec::new(),
        camera: contracts::CameraLogDto::None,
        graphic: contracts::GraphicDto::default(),
    }
}

fn track(kind: TrackType, clips: Vec<ClipDto>) -> TrackDto {
    TrackDto {
        id: Uuid::now_v7(),
        kind,
        name: "T".into(),
        locked: false,
        muted: false,
        solo: false,
        hidden: false,
        gain_db: 0.0,
        effects: contracts::SoundEffectsDto::default(),
        clips,
    }
}

fn timeline() -> TimelineDto {
    TimelineDto {
        project_id: Uuid::now_v7(),
        revision: 1,
        width: 1080,
        height: 1920,
        frame_ticks: TICKS_PER_SECOND / 30,
        duration_ticks: 20 * TICKS_PER_SECOND,
        tracks: vec![
            track(TrackType::Video, vec![clip(0, 5), clip(5, 5)]),
            track(TrackType::Audio, vec![clip(0, 5), clip(8, 5)]),
            track(TrackType::Audio, Vec::new()),
        ],
        can_undo: false,
        can_redo: false,
        markers: Vec::new(),
        text_style: TextStyleDto::default(),
        is_branded: true,
        has_brand_clips: false,
        missing_font: None,
        nested: Vec::new(),
    }
}

#[test]
fn clips_are_reached_in_every_direction() {
    let timeline = timeline();
    let id = |track: usize, clip: usize| timeline.tracks[track].clips[clip].id;
    let from = |chosen: Uuid, way| step(&timeline, &HashSet::from([chosen]), 0, way);
    assert_eq!(from(id(0, 0), Step::Next), Some(id(0, 1)));
    assert_eq!(from(id(0, 1), Step::Next), None);
    assert_eq!(from(id(0, 1), Step::Previous), Some(id(0, 0)));
    assert_eq!(from(id(0, 1), Step::Below), Some(id(1, 0)));
    assert_eq!(from(id(1, 1), Step::Above), Some(id(0, 1)));
    assert_eq!(from(id(1, 1), Step::Below), None);
}

#[test]
fn enter_goes_through_the_clips_under_the_playhead() {
    let mut timeline = timeline();
    let at = TICKS_PER_SECOND;
    let first = step(&timeline, &HashSet::new(), at, Step::Here).unwrap();
    assert_eq!(first, timeline.tracks[0].clips[0].id);
    let second = step(&timeline, &HashSet::from([first]), at, Step::Here).unwrap();
    assert_eq!(second, timeline.tracks[1].clips[0].id);
    let again = step(&timeline, &HashSet::from([second]), at, Step::Here);
    assert_eq!(again, Some(first));
    timeline.tracks[0].locked = true;
    let after_the_end = step(&timeline, &HashSet::new(), 30 * at, Step::Previous);
    assert_eq!(after_the_end, Some(timeline.tracks[1].clips[1].id));
}

#[test]
fn the_menu_opens_beside_the_chosen_clip_or_the_playhead() {
    let mut timeline = timeline();
    let view = View {
        area: Rectangle::new(Point::new(10.0, 500.0), iced::Size::new(900.0, 200.0)),
        zoom: 50.0,
        scroll: 0.0,
        offset: 0.0,
    };
    let clip = timeline.tracks[0].clips[1].id;
    let (spot, at) = menu(&timeline, &HashSet::from([clip]), 0, &view);
    let start = 5 * TICKS_PER_SECOND;
    assert_eq!(spot, Spot::Clip { clip, at: start });
    assert!((at.x - (10.0 + HEADER + 250.0)).abs() < 0.1);
    assert!((500.0..=700.0).contains(&at.y));
    let track = timeline.tracks[0].id;
    let (spot, _) = menu(&timeline, &HashSet::new(), 0, &view);
    assert_eq!(spot, Spot::Lane { track, at: 0 });
    let marker = Uuid::now_v7();
    timeline.markers.push(MarkerDto {
        id: marker,
        at_ticks: 0,
        label: String::new(),
        note: String::new(),
        tint: None,
    });
    let (spot, _) = menu(&timeline, &HashSet::new(), 0, &view);
    let marker = Some(marker);
    assert_eq!(spot, Spot::Ruler { marker, at: 0 });
}
