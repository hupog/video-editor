use super::*;
use contracts::{
    CountDto, GraphicDto, MotionDto, MotionKindDto, ReadyGraphicDto, ShapeDto, ShapeKindDto,
    SubtitleFormatDto, SubtitleOutputDto, SubtitleService, TICKS_PER_SECOND, TextAlignDto,
    TimelineCommandDto as Do,
};

const SRT: &str = "1\n00:00:01,000 --> 00:00:03,000\nUno dos tres cuatro cinco seis siete\n\n2\n00:00:04,000 --> 00:00:05,000\n<b>Adiós</b>\n\n3\nroto --> 00:00:05,000\nnada\n\n4\n00:01:00,000 --> 00:01:02,000\nTarde\n";

async fn edit(setup: &Setup, commands: Vec<Do>) -> Result<Arc<TimelineDto>, ServiceError> {
    let revision = setup.core.snapshot(setup.project).await.unwrap().revision;
    setup.core.apply(setup.project, revision, commands).await
}

async fn with_video(seconds: i64) -> Setup {
    let setup = setup(Script::new(false, Vec::new())).await;
    let place = Do::PlaceAsset {
        asset: setup.core.assets(setup.project).await.unwrap()[0].id,
        source_start_ticks: 0,
        duration_ticks: seconds * TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Overwrite,
    };
    edit(&setup, vec![place]).await.unwrap();
    setup
}

fn captions(timeline: &TimelineDto) -> Vec<(i64, i64, String)> {
    let millis = |ticks| ticks / (TICKS_PER_SECOND / 1000);
    clips(timeline, TrackType::Caption)
        .into_iter()
        .map(|clip| match &clip.kind {
            ClipKind::Caption { text, .. } => (
                millis(clip.start_ticks),
                millis(clip.start_ticks + clip.duration_ticks),
                text.clone(),
            ),
            other => panic!("{other:?} is not a caption"),
        })
        .collect()
}

async fn imported(setup: &Setup) -> contracts::ImportedSubtitlesDto {
    let path = setup.folder.path().join("own.srt");
    std::fs::write(&path, SRT).unwrap();
    let path = path.to_string_lossy().into_owned();
    let core = &setup.core;
    core.import_subtitles(setup.project, path).await.unwrap()
}

#[tokio::test]
async fn subtitles_are_imported_in_one_step_and_edited_from_a_list() {
    let setup = with_video(20).await;
    let found = imported(&setup).await;
    assert_eq!((found.added, found.ignored), (2, 2));
    let shown = captions(&found.timeline);
    assert_eq!(shown[1], (4000, 5000, "Adiós".into()));
    let long = clips(&found.timeline, TrackType::Caption)[0].id;

    let split = Do::SplitCaption {
        clip: long,
        at_ticks: None,
    };
    let timeline = edit(&setup, vec![split]).await.unwrap();
    let texts: Vec<_> = captions(&timeline)
        .into_iter()
        .map(|(.., text)| text)
        .collect();
    assert_eq!(texts, ["Uno dos tres", "cuatro cinco seis siete", "Adiós"]);
    let join = Do::JoinCaption { clip: long };
    let timeline = edit(&setup, vec![join]).await.unwrap();
    assert_eq!(captions(&timeline), shown);

    let times = |start: i64, end: i64| Do::SetCaptionTimes {
        clip: long,
        start_ticks: start * TICKS_PER_SECOND,
        end_ticks: end * TICKS_PER_SECOND,
    };
    let timeline = edit(&setup, vec![times(2, 9)]).await.unwrap();
    assert_eq!(captions(&timeline)[0].0, 2000);
    assert_eq!(captions(&timeline)[0].1, 4000);
    assert!(edit(&setup, vec![times(3, 2)]).await.is_err());

    for _ in 0..4 {
        setup.core.undo(setup.project).await.unwrap();
    }
    let before = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!(captions(&before), []);
    assert_eq!(clips(&before, TrackType::Video).len(), 1);
}

#[tokio::test]
async fn long_captions_are_divided_and_new_ones_respect_the_limit() {
    let setup = with_video(20).await;
    imported(&setup).await;
    let fit = Do::FitCaptions {
        line_letters: Some(8),
        lines: 2,
    };
    let timeline = edit(&setup, vec![fit]).await.unwrap();
    let long = |text: &(i64, i64, String)| text.2.chars().count() > 16;
    assert!(!captions(&timeline).iter().any(long));
    assert_eq!(captions(&timeline).len(), 4);
    assert_eq!(captions(&imported(&setup).await.timeline).len(), 4);
}

#[tokio::test]
async fn unreadable_subtitle_files_change_nothing() {
    let setup = with_video(5).await;
    let before = setup.core.snapshot(setup.project).await.unwrap();
    let folder = setup.folder.path();
    std::fs::write(folder.join("empty.srt"), "").unwrap();
    std::fs::write(folder.join("huge.srt"), vec![b'a'; 5 * 1024 * 1024 + 1]).unwrap();
    for name in ["empty.srt", "huge.srt", "missing.srt", "."] {
        let path = folder.join(name).to_string_lossy().into_owned();
        let result = setup.core.import_subtitles(setup.project, path).await;
        assert!(
            matches!(result, Err(ServiceError::Invalid { .. })),
            "{name}"
        );
    }
    let after = setup.core.snapshot(setup.project).await.unwrap();
    assert_eq!(before.revision, after.revision);
}

struct Watching(Mutex<Vec<bool>>);

impl VideoExporter for Watching {
    fn export(
        &self,
        request: &ExportRequest,
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> Result<(), MediaError> {
        let flat = request.timeline.unnested();
        let shown = flat
            .clips()
            .any(|(track, _)| track.kind == domain::TrackKind::Caption && !track.state.hidden);
        self.0.lock().unwrap().push(shown);
        std::fs::write(&request.output, b"video").unwrap();
        Ok(())
    }
}

#[tokio::test]
async fn subtitles_are_burned_or_written_beside_the_video() {
    let before = with_video(20).await;
    imported(&before).await;
    let Setup {
        core,
        project,
        folder,
    } = before;
    drop(core);
    let watching = Arc::new(Watching(Mutex::default()));
    let script = Script::new(false, Vec::new());
    let core = core_with(&folder, script, None, watching.clone());
    let output = folder.path().join("video.mp4");
    let export = async |subtitles| {
        let wanted = ExportDto {
            subtitles,
            ..options(output.to_string_lossy().into_owned())
        };
        let job = core.export(project, wanted).await.unwrap();
        match finish(&core, job).await {
            JobState::Succeeded {
                outcome: JobOutcome::Exported { paths },
            } => paths,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(export(SubtitleOutputDto::InVideo).await.len(), 1);
    std::fs::remove_file(&output).unwrap();
    std::fs::write(folder.path().join("video.srt"), "mine").unwrap();
    let paths = export(SubtitleOutputDto::Apart(SubtitleFormatDto::Srt)).await;
    assert!(paths[1].ends_with("video (2).srt"), "{paths:?}");
    let written = std::fs::read_to_string(&paths[1]).unwrap();
    assert!(written.contains("00:00:04,000 --> 00:00:05,000\nAdiós"));
    let paths = export(SubtitleOutputDto::Both(SubtitleFormatDto::Vtt)).await;
    let written = std::fs::read_to_string(&paths[1]).unwrap();
    assert!(written.starts_with("WEBVTT"));
    assert_eq!(*watching.0.lock().unwrap(), [true, false, true]);
    assert!(output.exists());
    let again = async |settings| {
        let wanted = ExportDto {
            subtitles: SubtitleOutputDto::Apart(SubtitleFormatDto::Srt),
            settings,
            ..options(output.to_string_lossy().into_owned())
        };
        let job = core.export(project, wanted).await.unwrap();
        match finish(&core, job).await {
            JobState::Succeeded {
                outcome: JobOutcome::Exported { paths },
            } => paths,
            other => panic!("{other:?}"),
        }
    };
    let only_the_video = ExportSettingsDto {
        replaces: true,
        ..ExportSettingsDto::default()
    };
    let paths = again(only_the_video).await;
    assert!(paths[0].ends_with("video.mp4"), "{paths:?}");
    assert!(paths[1].ends_with("video (3).srt"), "{paths:?}");
    let own = folder.path().join("video.srt");
    assert_eq!(std::fs::read_to_string(&own).unwrap(), "mine");
    let both = ExportSettingsDto {
        replaces_subtitles: true,
        ..only_the_video
    };
    let paths = again(both).await;
    assert!(paths[1].ends_with("video.srt"), "{paths:?}");
    assert!(std::fs::read_to_string(&own).unwrap().contains("Adiós"));
    let part = ExportDto {
        subtitles: SubtitleOutputDto::Both(SubtitleFormatDto::Srt),
        settings: ExportSettingsDto {
            range_ticks: Some((4_500 * TICKS_PER_SECOND / 1000, 10 * TICKS_PER_SECOND)),
            ..ExportSettingsDto::default()
        },
        ..options(folder.path().join("parte.mp4").display().to_string())
    };
    let job = core.export(project, part).await.unwrap();
    finish(&core, job).await;
    let part = std::fs::read_to_string(folder.path().join("parte.srt")).unwrap();
    assert!(
        part.starts_with("1\n00:00:00,000 --> 00:00:00,500\nAdiós"),
        "{part}"
    );
    let text = folder.path().join("aparte.vtt").display().to_string();
    let save = async |replaces| {
        let saved = core.export_subtitles(project, text.clone(), replaces);
        saved.await.unwrap()
    };
    assert_eq!(save(false).await, text);
    assert_eq!(std::fs::read_to_string(&text).unwrap(), written);
    std::fs::write(&text, "mine").unwrap();
    assert!(save(false).await.ends_with("aparte (2).vtt"));
    assert_eq!(std::fs::read_to_string(&text).unwrap(), "mine");
    assert_eq!(save(true).await, text);
    assert_eq!(std::fs::read_to_string(&text).unwrap(), written);
    let wrong = folder.path().join("aparte.txt").display().to_string();
    assert!(core.export_subtitles(project, wrong, false).await.is_err());
}

fn on_top(timeline: &TimelineDto) -> ClipDto {
    let clips = clips(timeline, TrackType::Video);
    let is_own = |clip: &&&ClipDto| !matches!(clip.kind, ClipKind::Asset { .. });
    ClipDto::clone(clips.iter().rfind(is_own).unwrap())
}

#[tokio::test]
async fn ready_made_graphics_are_normal_clips() {
    let setup = with_video(12).await;
    let ready = |graphic| Do::PlaceGraphic {
        graphic,
        at_ticks: TICKS_PER_SECOND,
    };
    let rotulo = ready(ReadyGraphicDto::LowerThird {
        name: "Ana García".into(),
        role: "Directora".into(),
    });
    let clip = on_top(&edit(&setup, vec![rotulo]).await.unwrap());
    assert_eq!(
        clip.kind,
        ClipKind::Title {
            text: "Ana García\nDirectora".into()
        }
    );
    let design = clip.graphic.design.unwrap();
    assert_eq!(design.align, TextAlignDto::Left);
    assert!(design.background.is_some() && clip.graphic.entrance.is_some());

    let count = ready(ReadyGraphicDto::Counter { from: 5, to: 1 });
    let clip = on_top(&edit(&setup, vec![count]).await.unwrap());
    assert_eq!(clip.duration_ticks, 5 * TICKS_PER_SECOND);
    let expected = CountDto {
        from: 5,
        to: 1,
        clock: false,
    };
    assert_eq!(clip.graphic.count, Some(expected));

    let credits = ready(ReadyGraphicDto::Credits {
        text: "Dirección\nAna".into(),
    });
    assert!(
        on_top(&edit(&setup, vec![credits]).await.unwrap())
            .graphic
            .rolls
    );
    let empty = ready(ReadyGraphicDto::Credits { text: " ".into() });
    assert!(edit(&setup, vec![empty]).await.is_err());

    let timeline = edit(&setup, vec![ready(ReadyGraphicDto::ProgressBar)]).await;
    let bar = on_top(&timeline.unwrap());
    let ClipKind::Shape { shape } = bar.kind else {
        panic!("the bar must be a shape");
    };
    assert!(shape.fills_up && (shape.width - 1.0).abs() < 1e-6);
    assert_eq!(bar.duration_ticks, 12 * TICKS_PER_SECOND);
    let format = Do::SetFormat {
        format: FormatDto::Horizontal,
    };
    let bar = on_top(&edit(&setup, vec![format]).await.unwrap());
    let ClipKind::Shape { shape } = bar.kind else {
        panic!("the bar must be a shape");
    };
    assert!((shape.width - 16.0 / 9.0).abs() < 1e-3);
}

#[tokio::test]
async fn the_widest_shape_does_not_stop_a_change_of_format() {
    let setup = with_video(12).await;
    let wide = Do::PlaceShape {
        shape: ShapeDto {
            width: 8.0,
            ..ShapeDto::new(ShapeKindDto::Rectangle)
        },
        at_ticks: 0,
        duration_ticks: TICKS_PER_SECOND,
    };
    edit(&setup, vec![wide]).await.unwrap();
    let format = Do::SetFormat {
        format: FormatDto::Horizontal,
    };
    let shape = on_top(&edit(&setup, vec![format]).await.unwrap()).kind;
    assert!(matches!(shape, ClipKind::Shape { shape } if (shape.width - 8.0).abs() < 1e-3));
}

#[tokio::test]
async fn a_title_keeps_the_design_of_the_video_until_it_has_its_own() {
    let setup = with_video(12).await;
    let title = |at: i64| Do::PlaceTitle {
        text: "Hola".into(),
        at_ticks: at * TICKS_PER_SECOND,
        duration_ticks: 2 * TICKS_PER_SECOND,
    };
    let timeline = edit(&setup, vec![title(0), title(4)]).await.unwrap();
    let clip = on_top(&timeline);
    assert_eq!(clip.graphic, GraphicDto::default());
    let motion = MotionDto {
        kind: MotionKindDto::Pop,
        duration_ticks: TICKS_PER_SECOND / 2,
    };
    let own = TextStyleDto {
        fill: [1, 2, 3],
        ..timeline.text_style.clone()
    };
    let graphic = GraphicDto {
        design: Some(Box::new(own.clone())),
        entrance: Some(motion),
        ..GraphicDto::default()
    };
    let set = Do::SetGraphic {
        clip: clip.id,
        graphic: graphic.clone(),
    };
    let whole = Do::SetTextStyle {
        style: TextStyleDto {
            fill: [9, 9, 9],
            ..TextStyleDto::default()
        },
    };
    let timeline = edit(&setup, vec![set, whole]).await.unwrap();
    let titles = clips(&timeline, TrackType::Video);
    let of = |id| titles.iter().find(|clip| clip.id == id).unwrap();
    assert_eq!(of(clip.id).graphic, graphic);
    let other = titles
        .iter()
        .find(|other| matches!(other.kind, ClipKind::Title { .. }) && other.id != clip.id);
    assert_eq!(other.unwrap().graphic, GraphicDto::default());
    let video = titles
        .iter()
        .find(|clip| matches!(clip.kind, ClipKind::Asset { .. }));
    let wrong = Do::SetGraphic {
        clip: video.unwrap().id,
        graphic,
    };
    assert!(edit(&setup, vec![wrong]).await.is_err());
}

#[tokio::test]
async fn captions_move_together_and_new_ones_move_the_same() {
    let setup = with_video(20).await;
    let found = imported(&setup).await;
    let first = clips(&found.timeline, TrackType::Caption)[0].id;
    let motion = MotionDto {
        kind: MotionKindDto::WordByWord,
        duration_ticks: TICKS_PER_SECOND / 2,
    };
    let moved = Do::SetMotion {
        clip: first,
        entrance: Some(motion),
        exit: None,
        whole_track: true,
    };
    edit(&setup, vec![moved]).await.unwrap();
    let split = Do::SplitCaption {
        clip: first,
        at_ticks: None,
    };
    let divided = edit(&setup, vec![split]).await.unwrap();
    let halves = clips(&divided, TrackType::Caption);
    assert_eq!(halves[0].graphic, halves[1].graphic);
    let again = imported(&setup).await;
    let follows = |clip: &&ClipDto| clip.graphic.entrance == Some(motion);
    let all = clips(&again.timeline, TrackType::Caption);
    assert_eq!(all.iter().filter(|clip| follows(clip)).count(), 2);
}

#[tokio::test]
async fn shapes_are_drawn_changed_and_kept_inside_a_nested_clip() {
    let setup = with_video(10).await;
    let place = Do::PlaceShape {
        shape: ShapeDto::new(ShapeKindDto::Arrow),
        at_ticks: 0,
        duration_ticks: 2 * TICKS_PER_SECOND,
    };
    let clip = on_top(&edit(&setup, vec![place]).await.unwrap());
    let changed = ShapeDto {
        width: 0.8,
        ..ShapeDto::new(ShapeKindDto::Ellipse)
    };
    let commands = vec![
        Do::SetShape {
            clip: clip.id,
            shape: changed,
        },
        Do::Nest {
            clips: vec![clip.id],
        },
    ];
    let timeline = edit(&setup, commands).await.unwrap();
    let inner = &timeline.nested[0].tracks;
    let kept = inner.iter().flat_map(|track| &track.clips).next().unwrap();
    assert_eq!(kept.kind, ClipKind::Shape { shape: changed });
    let wrong = Do::PlaceShape {
        shape: ShapeDto {
            height: f32::NAN,
            ..changed
        },
        at_ticks: 0,
        duration_ticks: TICKS_PER_SECOND,
    };
    assert!(edit(&setup, vec![wrong]).await.is_err());
}

#[tokio::test]
async fn a_picture_becomes_a_small_sticker_over_the_video_and_a_video_does_not() {
    let setup = with_video(20).await;
    let (core, project) = (&setup.core, setup.project);
    let path = setup.folder.path().join("cat.png");
    std::fs::write(&path, b"\x89PNG\r\n\x1a\ncat").unwrap();
    let video = core.assets(project).await.unwrap()[0].id;
    let paths = vec![path.to_string_lossy().into_owned()];
    let job = core.import(project, paths).await.unwrap();
    let state = finish(core, job).await;
    let JobState::Succeeded {
        outcome: JobOutcome::AssetsImported { assets },
    } = state
    else {
        panic!("{state:?}");
    };
    let place = |asset, at: i64| Do::PlaceSticker {
        asset,
        at_ticks: at * TICKS_PER_SECOND,
        duration_ticks: 5 * TICKS_PER_SECOND,
    };
    let refused = edit(&setup, vec![place(video, 0)]).await.unwrap_err();
    assert!(
        refused.to_string().contains("must be a picture"),
        "{refused}"
    );
    let one = edit(&setup, vec![place(assets[0], 2)]).await.unwrap();
    let two = edit(&setup, vec![place(assets[0], 9)]).await.unwrap();
    let is_video = |track: &&contracts::TrackDto| track.kind == TrackType::Video;
    assert_eq!(two.tracks.iter().filter(is_video).count(), 2);
    let track = one.tracks.iter().rfind(is_video).unwrap();
    let [sticker] = &track.clips[..] else {
        panic!("{track:?}");
    };
    assert_eq!(sticker.start_ticks, 2 * TICKS_PER_SECOND);
    assert!(
        (sticker.look.scale - 0.35).abs() < 0.01,
        "{:?}",
        sticker.look
    );
    assert!(
        sticker.look.x > 0.1 && sticker.look.y < -0.1,
        "{:?}",
        sticker.look
    );
    let enter = Do::ApplyMove {
        clip: sticker.id,
        style: contracts::MoveDto::EnterRight,
        at_ticks: 0,
    };
    let moved = edit(&setup, vec![enter]).await.unwrap();
    let moved = moved.tracks.iter().flat_map(|track| &track.clips);
    let moved = moved
        .into_iter()
        .find(|clip| clip.id == sticker.id)
        .unwrap();
    assert!(moved.is_animated(LookProperty::X));
}
