use super::*;
use contracts::{
    AssetDto, BeatsDto, CaptionLook, ClipDto, ClipKind, Curve, EffectDto, EffectKindDto,
    EffectParameterDto, EffectValueDto, JobId, JobKind, JobState, JobStatusDto, KeyframeDto,
    LookProperty, MarkerDto, TICKS_PER_SECOND, ThumbnailDto, TimelineDto, TrackDto, TrackType,
};
use std::time::Instant;

const SECOND: i64 = TICKS_PER_SECOND;
const PICTURES: i64 = 170;
const FRAMES: usize = 200;

struct Material {
    videos: Vec<AssetDto>,
    song: AssetDto,
}

fn file(name: &str, seconds: i64, has_video: bool) -> AssetDto {
    AssetDto {
        id: Uuid::now_v7(),
        path: format!("material/{name}"),
        duration_ticks: Some(seconds * SECOND),
        width: 1920,
        height: 1080,
        has_video,
        has_audio: true,
        analyzed: true,
        available: true,
        credit: None,
    }
}

impl Material {
    fn new() -> Self {
        let videos = (1..=12).map(|number| file(&format!("Entrevista {number}.mp4"), 600, true));
        Self {
            videos: videos.collect(),
            song: file("Cancion.mp3", 400, false),
        }
    }

    fn all(&self) -> Vec<AssetDto> {
        let videos = self.videos.iter().cloned();
        videos.chain([self.song.clone()]).collect()
    }
}

fn clip(like: &ClipDto, start_ticks: i64, duration_ticks: i64, kind: ClipKind) -> ClipDto {
    ClipDto {
        id: Uuid::now_v7(),
        start_ticks,
        duration_ticks,
        kind,
        ..like.clone()
    }
}

fn effect() -> EffectDto {
    EffectDto {
        id: Uuid::now_v7(),
        kind: EffectKindDto::GaussianBlur,
        enabled: true,
        values: vec![EffectValueDto {
            parameter: EffectParameterDto::Amount,
            value: 0.2,
            least: 0.0,
            most: 1.0,
        }],
        colors: Vec::new(),
    }
}

fn long_montage(plain: &TimelineDto, material: &Material) -> TimelineDto {
    let like = &plain.tracks[0].clips[0];
    let track = |kind, name: &str, clips| TrackDto {
        id: Uuid::now_v7(),
        kind,
        name: name.into(),
        clips,
        ..plain.tracks[0].clone()
    };
    let mut pictures = Vec::new();
    let mut voices = Vec::new();
    for (index, asset) in (0..PICTURES).zip(material.videos.iter().cycle()) {
        let kind = ClipKind::Asset {
            asset_id: asset.id,
            source_start_ticks: index * SECOND,
        };
        let link_id = Some(Uuid::now_v7());
        let mut picture = clip(like, index * 2 * SECOND, 2 * SECOND, kind.clone());
        picture.link_id = link_id;
        if index % 5 == 0 {
            picture.effects = vec![effect(), effect()];
            picture.keyframes = (0..4)
                .map(|at| KeyframeDto {
                    property: LookProperty::Scale,
                    at_ticks: at * SECOND / 2,
                    value: 1.1,
                    curve: Curve::Smooth,
                })
                .collect();
        }
        pictures.push(picture);
        voices.push(ClipDto {
            link_id,
            ..clip(like, index * 2 * SECOND, 2 * SECOND, kind)
        });
    }
    let length = PICTURES * 2 * SECOND;
    let titles = (0..30).map(|index| {
        let text = format!("Título {index}");
        clip(
            like,
            index * 10 * SECOND,
            3 * SECOND,
            ClipKind::Title { text },
        )
    });
    let captions = (0..129).map(|index| {
        let kind = ClipKind::Caption {
            style: CaptionLook::Karaoke,
            text: format!("una frase del vídeo número {index}"),
        };
        clip(like, index * 5 * SECOND / 2, 2 * SECOND, kind)
    });
    let song = ClipKind::Asset {
        asset_id: material.song.id,
        source_start_ticks: 0,
    };
    let tracks = vec![
        track(TrackType::Video, "V1", pictures),
        track(TrackType::Video, "V2", titles.collect()),
        track(TrackType::Caption, "C1", captions.collect()),
        track(TrackType::Audio, "A1", voices),
        track(TrackType::Audio, "A2", vec![clip(like, 0, length, song)]),
    ];
    let markers = (0..40).map(|index| MarkerDto {
        id: Uuid::now_v7(),
        at_ticks: index * 8 * SECOND,
        label: format!("Marca {index}"),
        note: String::new(),
        tint: None,
    });
    TimelineDto {
        duration_ticks: length,
        tracks,
        markers: markers.collect(),
        ..plain.clone()
    }
}

fn thumbnail(asset: Uuid, at: i64) -> editor::Message {
    let image = ThumbnailDto {
        width: 128,
        height: 72,
        rgba: [90, 200, 40, 255].repeat(128 * 72),
    };
    editor::Message::Thumbnail(asset, at, Ok(image))
}

fn pictures(montage: &TimelineDto) -> Vec<(Uuid, i64)> {
    let clips = montage.tracks[0].clips.iter();
    clips
        .filter_map(|clip| match clip.kind {
            ClipKind::Asset {
                asset_id,
                source_start_ticks,
            } => Some((asset_id, source_start_ticks)),
            _ => None,
        })
        .collect()
}

fn working() -> (Person, Arc<TimelineDto>) {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    let material = Material::new();
    let plain = block_on(person.services.snapshot(person.services.project)).unwrap();
    let montage = Arc::new(long_montage(&plain, &material));
    let clips: usize = montage.tracks.iter().map(|track| track.clips.len()).sum();
    assert_eq!(clips, 500);
    let mut tell = |message| person.tell(Message::Editor(message));
    tell(editor::Message::AssetsLoaded(Ok(material.all())));
    tell(editor::Message::Loaded(Ok(Arc::clone(&montage))));
    for asset in material.all() {
        let peaks = vec![120; 600 * 50];
        tell(editor::Message::Waveform(asset.id, Ok(peaks)));
        tell(thumbnail(asset.id, 0));
    }
    for (asset, at) in pictures(&montage) {
        tell(thumbnail(asset, at));
    }
    let beats = BeatsDto {
        tempo: Some(120.0),
        at_ticks: (0..800).map(|beat| beat * SECOND / 2).collect(),
    };
    let measured = crate::rhythm::Message::Measured(material.song.id, Ok(beats));
    tell(editor::Message::Rhythm(measured));
    (person, montage)
}

fn hundredth(count: usize) -> f32 {
    f32::from(u16::try_from(count % 100).unwrap()) / 100.0
}

fn measure(label: &str, person: &mut Person, mut before: impl FnMut(&mut Person, usize)) {
    let jobs = [JobKind::Analysis, JobKind::Export].map(|kind| (JobId(Uuid::now_v7()), kind));
    let mut taken: Vec<_> = (0..FRAMES)
        .map(|frame| {
            let started = Instant::now();
            before(person, frame);
            if frame.is_multiple_of(3) {
                for (id, kind) in jobs {
                    let state = JobState::Running {
                        progress: hundredth(frame / 3),
                    };
                    let status = JobStatusDto { id, kind, state };
                    person.tell(Message::Editor(editor::Message::JobChanged(status)));
                }
            }
            let (ready, _) = person.screen.draw(person.app.view());
            (started.elapsed(), ready - started)
        })
        .collect();
    taken.sort();
    let mut own: Vec<_> = taken.iter().map(|(_, own)| *own).collect();
    own.sort();
    let (middle, high) = (FRAMES / 2, FRAMES * 95 / 100);
    println!(
        "{label}: median {:?}, p95 {:?}; without the graphics card {:?}, {:?}",
        taken[middle].0, taken[high].0, own[middle], own[high]
    );
}

fn play(person: &mut Person, frame: usize) {
    let mut playback = person.services.studio.playback.lock().unwrap();
    playback.playing = true;
    playback.position_ticks = i64::try_from(frame).unwrap() * SECOND / 60;
    drop(playback);
    person.tell(Message::Frame);
}

#[test]
#[ignore = "measures time; run it with --release --ignored --nocapture"]
fn the_editor_is_drawn_within_a_frame_while_it_analyzes_and_exports() {
    let (mut person, montage) = working();
    let keys = pictures(&montage);
    let arriving = |label, person: &mut Person| {
        measure(label, person, |person, frame| {
            play(person, frame);
            let (asset, at) = keys[frame % keys.len()];
            person.tell(Message::Editor(thumbnail(asset, at)));
        });
    };
    measure("playing", &mut person, play);
    arriving("thumbnails arriving", &mut person);
    person.tell(Message::Editor(editor::Message::ZoomChosen(3.4)));
    measure("playing, everything visible", &mut person, play);
    arriving("thumbnails arriving, everything visible", &mut person);
    let clips = montage.tracks.iter().flat_map(|track| &track.clips);
    let shown: Vec<_> = clips.map(|clip| clip.id).collect();
    let chosen = |clips| {
        let gesture = crate::timeline::Gesture::Choose(clips);
        Message::Editor(editor::Message::Gesture(gesture))
    };
    person.tell(chosen(vec![shown[0]]));
    measure("a clip with effects chosen", &mut person, play);
    let everything = chosen(shown.clone());
    let started = Instant::now();
    person.tell(everything);
    println!("choosing everything: {:?}", started.elapsed());
    measure("everything chosen", &mut person, play);
    person.tell(chosen(Vec::new()));
    let list = crate::captions::Message::Shown(true);
    person.tell(Message::Editor(editor::Message::Captions(list)));
    measure("list of captions", &mut person, play);
    let zoom = |frame: usize| if frame.is_multiple_of(2) { 60.0 } else { 61.0 };
    measure("zooming", &mut person, |person, frame| {
        person.tell(Message::Editor(editor::Message::ZoomChosen(zoom(frame))));
    });
}

#[test]
fn a_thumbnail_is_seen_in_the_timeline_as_soon_as_it_arrives() {
    let (mut person, montage) = working();
    let keys = pictures(&montage);
    let zoomed = |zoom| Message::Editor(editor::Message::ZoomChosen(zoom));
    let mut seen_at_once = Vec::new();
    for (zoom, key) in [(60.0, keys[1]), (60.0, keys[100]), (3.4, keys[1])] {
        person.tell(zoomed(zoom));
        let (_, before) = person.screen.draw(person.app.view());
        let blue = ThumbnailDto {
            width: 128,
            height: 72,
            rgba: [10, 20, 250, 255].repeat(128 * 72),
        };
        let arrived = editor::Message::Thumbnail(key.0, key.1, Ok(blue));
        person.tell(Message::Editor(arrived));
        let (_, now) = person.screen.draw(person.app.view());
        person.tell(zoomed(zoom));
        let (_, drawn_again) = person.screen.draw(person.app.view());
        assert!(now == drawn_again);
        seen_at_once.push(now != before);
    }
    assert_eq!(seen_at_once, [true, false, false]);
}
