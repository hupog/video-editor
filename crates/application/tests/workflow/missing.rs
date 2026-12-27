use super::*;

struct Reading;

impl VideoExporter for Reading {
    fn export(
        &self,
        request: &ExportRequest,
        _: &CancelFlag,
        _: &dyn Fn(f32),
    ) -> Result<(), MediaError> {
        if request.output.ends_with("full.mp4") {
            return Err(MediaError::DiskFull);
        }
        for asset in request.assets.values() {
            std::fs::read(&asset.path).map_err(|error| MediaError::Failed {
                context: "open the file".into(),
                source: Box::new(error),
            })?;
        }
        Ok(())
    }
}

#[tokio::test]
async fn a_moved_video_is_named_and_importing_it_again_repairs_the_edit() {
    let folder = TempDir::new().unwrap();
    let source = folder.path().join("beach.mp4");
    std::fs::write(&source, b"media").unwrap();
    let core = core_with(&folder, Script::new(false, vec![]), None, Arc::new(Reading));
    let project = core.create("Demo".into()).await.unwrap().id;
    let import = async |path: &Path| {
        let paths = vec![path.to_string_lossy().into_owned()];
        let job = core.import(project, paths).await.unwrap();
        finish(&core, job).await
    };
    import(&source).await;
    let asset = core.assets(project).await.unwrap()[0].id;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        track: None,
        at_ticks: 0,
        source_start_ticks: 0,
        duration_ticks: contracts::TICKS_PER_SECOND,
        mode: PlaceMode::Overwrite,
    };
    let edited = core.apply(project, 0, vec![place]).await.unwrap();
    let moved = folder.path().join("moved.mp4");
    std::fs::rename(&source, &moved).unwrap();
    assert!(!core.assets(project).await.unwrap()[0].available);

    let export = async |name: &str| {
        let output = folder.path().join(name).to_string_lossy().into_owned();
        let job = core.export(project, options(output)).await.unwrap();
        finish(&core, job).await
    };
    let explained = |state: JobState| match state {
        JobState::Failed {
            error: ServiceError::Invalid { reason },
        } => reason,
        state => panic!("{state:?}"),
    };
    let reason = explained(export("out.mp4").await);
    assert_eq!(reason, "a media file is missing: beach.mp4");
    import(&moved).await;
    let done = export("out.mp4").await;
    assert!(matches!(done, JobState::Succeeded { .. }), "{done:?}");
    let same = core.snapshot(project).await.unwrap();
    assert_eq!(same.tracks, edited.tracks);
    assert_eq!(explained(export("full.mp4").await), "the disk is full");
}
