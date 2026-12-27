use super::examples::{draft, ready};
use super::publishing::Recorder;
use super::*;
use contracts::{
    DynamicRangeDto, ExchangeKindDto, ExchangeService, FileFormatDto, FrameRateDto, ImportEditDto,
    LossKindDto, PlatformDto, QualityDto, ResolutionDto,
};
use domain::{Container, DynamicRange, FrameRate, ProRes, VideoCodec};

const SECOND: i64 = contracts::TICKS_PER_SECOND;

async fn montage(recorder: &Arc<Recorder>) -> Setup {
    let turn = vec![clip("c1", 0, 4000), clip("c2", 10_000, 12_000), done()];
    let setup = ready(Script::new(false, vec![turn]), recorder.clone()).await;
    draft(&setup, setup.project, ExampleChoiceDto::None).await;
    setup
}

async fn exported(setup: &Setup, name: &str, settings: ExportSettingsDto) -> JobState {
    let output = setup.folder.path().join(name);
    let wanted = ExportDto {
        settings,
        ..options(output.to_string_lossy().into_owned())
    };
    let job = setup.core.export(setup.project, wanted).await.unwrap();
    finish(&setup.core, job).await
}

fn written(state: &JobState) -> String {
    let JobState::Succeeded {
        outcome: JobOutcome::Exported { paths },
    } = state
    else {
        panic!("{state:?}")
    };
    let path = Path::new(&paths[0]);
    path.file_name().unwrap().to_string_lossy().into_owned()
}

#[tokio::test]
async fn the_export_settings_reach_the_file_and_the_project_stays_as_it_was() {
    let recorder = Arc::new(Recorder::default());
    let setup = montage(&recorder).await;
    let before = setup.core.snapshot(setup.project).await.unwrap();
    let settings = ExportSettingsDto {
        file: FileFormatDto::ProResHq,
        resolution: Some(ResolutionDto::Uhd),
        frame_rate: Some(FrameRateDto::Fps23976),
        sample_rate: Some(96_000),
        range_ticks: Some((SECOND, 3 * SECOND)),
        ..ExportSettingsDto::default()
    };
    let state = exported(&setup, "corte.mp4", settings).await;
    assert_eq!(written(&state), "corte.mov");
    let made = recorder.0.lock().unwrap().pop().unwrap();
    let canvas = made.timeline.canvas();
    assert_eq!((canvas.width, canvas.height), (2160, 3840));
    assert_eq!(canvas.frame_rate, FrameRate::new(24_000, 1001).unwrap());
    let encoding = made.encoding;
    assert_eq!(encoding.codec, VideoCodec::ProRes(ProRes::Hq));
    assert_eq!(
        (encoding.container, encoding.sample_rate),
        (Container::Mov, 96_000)
    );
    let range = made.range.unwrap();
    let frame = |time| canvas.frame_rate.nearest_frame(time);
    assert_eq!((frame(range.start()), frame(range.end())), (24, 72));
    assert_eq!(setup.core.snapshot(setup.project).await.unwrap(), before);
}

#[tokio::test]
async fn an_export_replaces_a_file_only_after_it_was_confirmed() {
    let recorder = Arc::new(Recorder::default());
    let setup = montage(&recorder).await;
    let place = setup.folder.path().join("corte.mov");
    std::fs::write(&place, b"earlier").unwrap();
    let settings = ExportSettingsDto {
        file: FileFormatDto::ProRes422,
        ..ExportSettingsDto::default()
    };
    let state = exported(&setup, "corte.mov", settings).await;
    assert_eq!(written(&state), "corte (2).mov");
    let replaces = ExportSettingsDto {
        replaces: true,
        ..settings
    };
    let state = exported(&setup, "corte.mp4", replaces).await;
    assert_eq!(written(&state), "corte (3).mov");
    assert_eq!(std::fs::read(&place).unwrap(), b"earlier");
    let state = exported(&setup, "corte.mov", replaces).await;
    assert_eq!(written(&state), "corte.mov");
    assert_eq!(std::fs::read(&place).unwrap(), b"new");
}

#[tokio::test]
async fn exports_waiting_in_the_queue_never_share_a_file() {
    let recorder = Arc::new(Recorder::default());
    let setup = montage(&recorder).await;
    let output = setup.folder.path().join("a.mp4");
    let wanted = ExportDto {
        settings: ExportSettingsDto {
            replaces: true,
            ..ExportSettingsDto::default()
        },
        ..options(output.to_string_lossy().into_owned())
    };
    let mut jobs = Vec::new();
    for _ in 0..3 {
        let job = setup.core.export(setup.project, wanted.clone()).await;
        jobs.push(job.unwrap());
    }
    let mut names = Vec::new();
    for job in jobs {
        names.push(written(&finish(&setup.core, job).await));
    }
    names.sort();
    assert_eq!(names, ["a (2).mp4", "a (3).mp4", "a.mp4"]);
}

#[tokio::test]
async fn sound_pictures_and_a_still_have_their_own_name_and_part() {
    let recorder = Arc::new(Recorder::default());
    let setup = montage(&recorder).await;
    for (file, name, container) in [
        (FileFormatDto::Wav, "v.wav", Container::Wav),
        (FileFormatDto::Aac, "v.m4a", Container::M4a),
        (FileFormatDto::PngSequence, "v", Container::Images),
        (FileFormatDto::Still, "v.png", Container::Image),
    ] {
        let settings = ExportSettingsDto {
            file,
            range_ticks: (name == "v.png").then_some((5 * SECOND, 5 * SECOND)),
            ..ExportSettingsDto::default()
        };
        let state = exported(&setup, "v.mp4", settings).await;
        assert_eq!(written(&state), name);
        let made = recorder.0.lock().unwrap().pop().unwrap();
        assert_eq!(made.encoding.container, container);
        let frames = made.range.map(|range| {
            FrameRate::FPS_30.nearest_frame(range.start())
                ..FrameRate::FPS_30.nearest_frame(range.end())
        });
        let is_still = file == FileFormatDto::Still;
        assert_eq!(frames, is_still.then_some(150..151));
    }
}

#[tokio::test]
async fn hdr_reaches_only_the_files_that_can_carry_it() {
    let recorder = Arc::new(Recorder::default());
    let setup = montage(&recorder).await;
    let usual = ExportSettingsDto {
        dynamic_range: DynamicRangeDto::Pq,
        ..ExportSettingsDto::default()
    };
    for (file, name) in FileFormatDto::ALL.into_iter().zip(0..) {
        let settings = ExportSettingsDto { file, ..usual };
        let output = setup.folder.path().join(format!("{name}.mp4"));
        let wanted = ExportDto {
            settings,
            ..options(output.display().to_string())
        };
        let started = setup.core.export(setup.project, wanted).await;
        assert_eq!(started.is_ok(), file.carries_hdr(), "{file:?}");
        if let Ok(job) = started {
            finish(&setup.core, job).await;
            let made = recorder.0.lock().unwrap().pop().unwrap();
            assert_eq!(made.encoding.range, DynamicRange::Pq);
        }
    }
    let settings = ExportSettingsDto {
        file: FileFormatDto::ProResHq,
        ..usual
    };
    let for_platform = ExportDto {
        settings,
        platform: Some(PlatformDto::ALL[0]),
        ..options(setup.folder.path().join("x.mov").display().to_string())
    };
    let refused = setup.core.export(setup.project, for_platform).await;
    assert!(matches!(refused, Err(ServiceError::Invalid { .. })));
    let old: ExportSettingsDto = serde_json::from_str(r#"{"file":"h265"}"#).unwrap();
    assert_eq!(old.dynamic_range, DynamicRangeDto::Sdr);
}

#[tokio::test]
async fn wrong_settings_are_refused_before_anything_is_written() {
    let recorder = Arc::new(Recorder::default());
    let setup = montage(&recorder).await;
    let usual = ExportSettingsDto::default();
    for settings in [
        ExportSettingsDto {
            sample_rate: Some(8000),
            ..usual
        },
        ExportSettingsDto {
            quality: QualityDto::BitRate { kilobits: 1 },
            ..usual
        },
        ExportSettingsDto {
            range_ticks: Some((3 * SECOND, SECOND)),
            ..usual
        },
        ExportSettingsDto {
            range_ticks: Some((90 * SECOND, 95 * SECOND)),
            ..usual
        },
    ] {
        let wanted = ExportDto {
            settings,
            ..options(setup.folder.path().join("x.mp4").display().to_string())
        };
        let result = setup.core.export(setup.project, wanted).await;
        assert!(
            matches!(result, Err(ServiceError::Invalid { .. })),
            "{result:?}"
        );
    }
    assert!(recorder.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_canvas_and_the_frame_rate_change_in_one_step_and_clips_stay_in_their_second() {
    let setup = montage(&Arc::new(Recorder::default())).await;
    let before = setup.core.snapshot(setup.project).await.unwrap();
    let change = |width, height, frame_rate| {
        vec![TimelineCommandDto::SetCanvas {
            width,
            height,
            frame_rate,
        }]
    };
    let wide = change(1920, 804, Some(FrameRateDto::Fps24));
    let after = setup
        .core
        .apply(setup.project, before.revision, wide)
        .await
        .unwrap();
    assert_eq!((after.width, after.height), (1920, 804));
    assert_eq!(
        FrameRateDto::of_frame(after.frame_ticks),
        Some(FrameRateDto::Fps24)
    );
    let times = |timeline: &TimelineDto| -> Vec<_> {
        let clips = timeline.tracks.iter().flat_map(|track| &track.clips);
        clips
            .map(|clip| (clip.id, clip.start_ticks, clip.duration_ticks))
            .collect()
    };
    assert_eq!(times(&after), times(&before));
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!((undone.width, undone.height), (1080, 1920));
    assert_eq!(undone.frame_ticks, before.frame_ticks);
    let odd = change(1921, 804, None);
    let refused = setup.core.apply(setup.project, undone.revision, odd).await;
    assert!(matches!(refused, Err(ServiceError::Invalid { .. })));
}

#[tokio::test]
async fn an_edit_travels_to_another_project_and_missing_files_can_be_imported_later() {
    let setup = montage(&Arc::new(Recorder::default())).await;
    let folder = setup.folder.path();
    let output = folder.join("corte").display().to_string();
    let kind = ExchangeKindDto::Fcpxml;
    let mine = folder.join("corte.partial");
    std::fs::write(&mine, "mine").unwrap();
    let sent = setup.core.export_edit(setup.project, kind, output, false);
    let sent = sent.await.unwrap();
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "mine");
    assert!(sent.path.ends_with("corte.fcpxml"));
    assert_eq!((sent.clips, sent.media.len()), (2, 1));
    let other = setup.core.create("Otro".into()).await.unwrap().id;
    let edit = ImportEditDto {
        path: sent.path.clone(),
        folders: Vec::new(),
        frame_rate: None,
    };
    let seen = setup.core.check_edit(other, edit.clone()).await.unwrap();
    assert!(!seen.media[0].found);
    let empty = setup.core.snapshot(other).await.unwrap();
    assert_eq!((empty.tracks.len(), empty.revision), (0, 0));
    let done = setup.core.import_edit(other, edit.clone()).await.unwrap();
    assert_eq!(done.losses[0].kind, LossKindDto::MissingMedia);
    let assets = setup.core.assets(other).await.unwrap();
    assert!(!assets[0].available && assets[0].path.ends_with("talk.mp4"));
    let placed = setup.core.snapshot(other).await.unwrap();
    assert_eq!(placed.revision, 1);
    let source = folder.join("talk.mp4").display().to_string();
    let job = setup.core.import(other, vec![source]).await.unwrap();
    finish(&setup.core, job).await;
    let found = setup.core.assets(other).await.unwrap();
    assert_eq!((found.len(), found[0].id), (1, assets[0].id));
    assert!(found[0].available);
    let undone = setup.core.undo(other).await.unwrap();
    assert_eq!(undone.duration_ticks, 0);

    let third = setup.core.create("Tercero".into()).await.unwrap().id;
    let edit = ImportEditDto {
        folders: vec![folder.display().to_string()],
        ..edit
    };
    let done = setup.core.import_edit(third, edit).await.unwrap();
    assert!(done.media[0].found && done.losses.is_empty(), "{done:?}");
}
