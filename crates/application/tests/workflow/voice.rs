use super::*;
use contracts::{TICKS_PER_SECOND, VoiceScriptDto, VoiceService};

fn spoken(words: usize) -> String {
    vec!["hola"; words].join(" ")
}

pub(super) fn script(words: usize) -> (&'static str, Value) {
    (
        "write_voice_script",
        json!({"script": spoken(words), "directions": "Voz cercana"}),
    )
}

fn sources(clips: &TimelineDto, name: &str) -> Vec<(i64, i64, f32)> {
    clips
        .tracks
        .iter()
        .filter(|track| track.name == name)
        .flat_map(|track| &track.clips)
        .map(|clip| (clip.start_ticks, clip.duration_ticks, clip.volume.duck_db))
        .collect()
}

fn captions(timeline: &TimelineDto) -> Vec<(i64, i64)> {
    timeline
        .tracks
        .iter()
        .filter(|track| track.kind == TrackType::Caption)
        .flat_map(|track| &track.clips)
        .map(|clip| (clip.start_ticks, clip.duration_ticks))
        .collect()
}

async fn place_video(setup: &Setup) -> Arc<TimelineDto> {
    let asset = setup.core.assets(setup.project).await.unwrap()[0].id;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: 20 * TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Overwrite,
    };
    let commands = vec![place, TimelineCommandDto::CreateCaptions];
    setup.core.apply(setup.project, 0, commands).await.unwrap()
}

async fn attach(setup: &Setup, name: &str, at: i64) -> (Arc<TimelineDto>, Option<ServiceError>) {
    let path = setup.folder.path().join(name);
    std::fs::write(&path, name).unwrap();
    let path = path.to_string_lossy().into_owned();
    let job = setup
        .core
        .attach_voice(setup.project, path, at * TICKS_PER_SECOND)
        .await
        .unwrap();
    let state = finish(&setup.core, job).await;
    let JobState::Succeeded {
        outcome: JobOutcome::VoiceAttached {
            without_captions, ..
        },
    } = state
    else {
        panic!("the voice must be attached: {state:?}");
    };
    let timeline = setup.core.snapshot(setup.project).await.unwrap();
    (timeline, without_captions)
}

#[tokio::test]
async fn a_script_is_corrected_to_the_length_and_remembered_with_the_edits_of_the_user() {
    let assistant = Script::new(false, vec![vec![script(2)], vec![script(10)]]);
    let Setup {
        core,
        project,
        folder,
    } = setup(assistant.clone()).await;
    let job = core.write_script(project, brief()).await.unwrap();
    let voice = VoiceScriptDto {
        script: spoken(10),
        directions: "Voz cercana".into(),
    };
    assert_eq!(
        finish(&core, job).await,
        JobState::Succeeded {
            outcome: JobOutcome::ScriptWritten {
                voice: voice.clone()
            }
        }
    );
    let seen = assistant.seen.lock().unwrap().clone();
    assert!(matches!(
        seen[1].messages.last(),
        Some(ChatMessage::ToolResults(results))
            if results[0].is_error && results[0].content.contains("between 7 and 15 words")
    ));
    assert_eq!(core.voice_script(project).await.unwrap(), voice);

    let edited = VoiceScriptDto {
        script: "Mi versión".into(),
        ..voice
    };
    core.save_voice_script(project, edited.clone())
        .await
        .unwrap();
    drop(core);
    let core = core_at(&folder, assistant);
    assert_eq!(core.voice_script(project).await.unwrap(), edited);
}

#[tokio::test]
async fn a_script_that_never_fits_fails_after_two_corrections() {
    let assistant = Script::new(false, vec![vec![script(90)], Vec::new(), vec![script(1)]]);
    let Setup { core, project, .. } = setup(assistant.clone()).await;
    let job = core.write_script(project, brief()).await.unwrap();
    assert!(matches!(
        finish(&core, job).await,
        JobState::Failed {
            error: ServiceError::AssistantFailed { .. }
        }
    ));
    assert_eq!(assistant.seen.lock().unwrap().len(), 3);
    let kept = core.voice_script(project).await.unwrap();
    assert_eq!(kept, VoiceScriptDto::default());
}

#[tokio::test]
async fn the_preview_of_a_script_is_what_is_sent_after_consent() {
    let assistant = Script::new(true, vec![vec![script(10)], vec![script(10)]]);
    let Setup { core, project, .. } = setup(assistant.clone()).await;
    assert_eq!(
        core.write_script(project, brief()).await,
        Err(ServiceError::ConsentRequired)
    );
    core.set_cloud_consent(true).await.unwrap();
    let empty = core.create("Vacío".into()).await.unwrap().id;
    for (project, has_material) in [(project, true), (empty, false)] {
        let request = AiRequestDto::Script { brief: brief() };
        let preview = core.preview_outbound(project, request).await.unwrap();
        assert!(preview.contains("Un vídeo de prueba"));
        assert_eq!(preview.contains("talk.mp4: Hola a todos"), has_material);
        let job = core.write_script(project, brief()).await.unwrap();
        assert!(matches!(
            finish(&core, job).await,
            JobState::Succeeded { .. }
        ));
        let sent = assistant.seen.lock().unwrap().pop().unwrap().messages;
        assert_eq!(sent, [ChatMessage::User(preview)]);
    }
}

#[tokio::test]
async fn an_attached_voice_has_captions_lowers_the_rest_and_is_one_step() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let before = place_video(&setup).await;
    let second = TICKS_PER_SECOND;
    assert_eq!(captions(&before), [(0, 5 * second + second * 2 / 5)]);

    let (with_voice, warning) = attach(&setup, "voice.wav", 2).await;
    assert_eq!(warning, None);
    let voice = (2 * second, 3 * second, 0.0);
    let (from, to) = (second * 9 / 5, 6 * second);
    assert_eq!(sources(&with_voice, "Voz"), [voice]);
    let pieces = [
        (0, from, 0.0),
        (from, to - from, 12.0),
        (to, 14 * second, 0.0),
    ];
    assert_eq!(sources(&with_voice, "A1"), pieces);
    let expected = [(0, 2 * second), (2 * second, 3 * second)];
    assert_eq!(captions(&with_voice), expected);

    let again = TimelineCommandDto::CreateCaptions;
    let recreated = setup
        .core
        .apply(setup.project, with_voice.revision, vec![again])
        .await
        .unwrap();
    assert_eq!(captions(&recreated).last(), expected.last());
    setup.core.undo(setup.project).await.unwrap();

    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.tracks, before.tracks);
    setup.core.redo(setup.project).await.unwrap();

    let (twice, _) = attach(&setup, "other.wav", 4).await;
    let voices = twice.tracks.iter().filter(|track| track.name == "Voz");
    assert_eq!(
        voices.map(|track| track.clips.len()).collect::<Vec<_>>(),
        [1, 1]
    );
}

#[tokio::test]
async fn a_voice_without_speech_or_model_is_attached_and_the_reason_is_told() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let (_, warning) = attach(&setup, "hum.wav", 0).await;
    assert!(matches!(warning, Some(ServiceError::Invalid { .. })));
    let (timeline, warning) = attach(&setup, "unheard.wav", 3).await;
    assert!(matches!(
        warning,
        Some(ServiceError::Unavailable { service, .. }) if service == "speech"
    ));
    assert_eq!(sources(&timeline, "Voz").len(), 2);
    assert_eq!(captions(&timeline), []);
}

#[tokio::test]
async fn captions_come_from_the_voice_when_the_main_track_has_none() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let (attached, _) = attach(&setup, "voice.wav", 1).await;
    let expected = [(TICKS_PER_SECOND, 3 * TICKS_PER_SECOND)];
    assert_eq!(captions(&attached), expected);
    let clips = attached.tracks.iter().flat_map(|track| &track.clips);
    let written: Vec<_> = clips
        .filter(|clip| matches!(clip.kind, ClipKind::Caption { .. }))
        .map(|clip| clip.id)
        .collect();
    let commands = vec![
        TimelineCommandDto::RemoveClips {
            clips: written,
            ripple: false,
        },
        TimelineCommandDto::CreateCaptions,
    ];
    let recreated = setup
        .core
        .apply(setup.project, attached.revision, commands)
        .await
        .unwrap();
    assert_eq!(captions(&recreated), expected);
}

#[tokio::test]
async fn a_voice_can_be_attached_over_sounds_that_are_linked() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let placed = place_video(&setup).await;
    let asset = setup.core.assets(setup.project).await.unwrap()[0].id;
    let apply = |revision, command| setup.core.apply(setup.project, revision, vec![command]);
    let add = TimelineCommandDto::AddTrack {
        kind: TrackType::Audio,
    };
    let added = apply(placed.revision, add).await.unwrap();
    let is_empty =
        |track: &&contracts::TrackDto| track.kind == TrackType::Audio && track.clips.is_empty();
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: 20 * TICKS_PER_SECOND,
        track: Some(added.tracks.iter().find(is_empty).unwrap().id),
        at_ticks: 0,
        mode: PlaceMode::Overwrite,
    };
    let both = apply(added.revision, place).await.unwrap();
    let clips = clips(&both, TrackType::Audio)
        .iter()
        .map(|clip| clip.id)
        .collect::<Vec<_>>();
    assert_eq!(clips.len(), 2);
    let link = TimelineCommandDto::Link { clips };
    apply(both.revision, link).await.unwrap();

    let (attached, _) = attach(&setup, "voice.wav", 2).await;
    let audio = attached
        .tracks
        .iter()
        .filter(|track| track.kind == TrackType::Audio && track.name != "Voz");
    for track in audio {
        let ducked: Vec<_> = track.clips.iter().map(|clip| clip.volume.duck_db).collect();
        assert_eq!(ducked, [0.0, 12.0, 0.0]);
    }
}

#[tokio::test]
async fn a_voice_can_be_attached_over_linked_sounds_of_other_lengths() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let placed = place_video(&setup).await;
    let asset = setup.core.assets(setup.project).await.unwrap()[0].id;
    let apply = |revision, command| setup.core.apply(setup.project, revision, vec![command]);
    let add = TimelineCommandDto::AddTrack {
        kind: TrackType::Audio,
    };
    let added = apply(placed.revision, add).await.unwrap();
    let is_empty =
        |track: &&contracts::TrackDto| track.kind == TrackType::Audio && track.clips.is_empty();
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: 4 * TICKS_PER_SECOND,
        track: Some(added.tracks.iter().find(is_empty).unwrap().id),
        at_ticks: 0,
        mode: PlaceMode::Overwrite,
    };
    let both = apply(added.revision, place).await.unwrap();
    let clips = clips(&both, TrackType::Audio)
        .iter()
        .map(|clip| clip.id)
        .collect::<Vec<_>>();
    assert_eq!(clips.len(), 2);
    let link = TimelineCommandDto::Link { clips };
    apply(both.revision, link).await.unwrap();

    let (attached, _) = attach(&setup, "voice.wav", 2).await;
    assert_eq!(sources(&attached, "Voz").len(), 1);
}

#[tokio::test]
async fn a_voice_over_a_multicam_lowers_its_sound_and_keeps_the_angles() {
    let setup = setup(Script::new(false, Vec::new())).await;
    let created = multicam(&setup, &["cam-0.mp4", "other-0.mp4"]).await;
    let switch = angle(&created, 2, 3 * TICKS_PER_SECOND);
    let switched = setup
        .core
        .apply(setup.project, created.revision, vec![switch])
        .await
        .unwrap();
    let before = seen(&switched);
    let (attached, _) = attach(&setup, "voice.wav", 2).await;
    assert_eq!(seen(&attached), before);
    assert_eq!(sources(&attached, "Voz").len(), 1);
    let lowered = attached
        .tracks
        .iter()
        .filter(|track| track.kind == TrackType::Audio && !track.muted && track.name != "Voz")
        .flat_map(|track| &track.clips)
        .any(|clip| clip.volume.duck_db > 0.0 && clip.contains(3 * TICKS_PER_SECOND));
    assert!(lowered);
    let undone = setup.core.undo(setup.project).await.unwrap();
    assert_eq!(undone.tracks, switched.tracks);
}
