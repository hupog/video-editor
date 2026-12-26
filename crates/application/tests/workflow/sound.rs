use super::*;
use contracts::{EqualizerPresetDto, SoundEffectDto, SoundEffectsDto, SoundValueDto};

fn sounding(timeline: &TimelineDto) -> &contracts::TrackDto {
    let mut tracks = timeline.tracks.iter();
    tracks
        .find(|track| track.kind == TrackType::Audio && !track.clips.is_empty())
        .unwrap()
}

#[tokio::test]
async fn the_effects_of_a_clip_and_a_track_are_one_undo_step_each() {
    let Setup { core, project, .. } = setup(Script::new(true, vec![])).await;
    let asset = core.assets(project).await.unwrap()[0].id;
    let place = TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: contracts::TICKS_PER_SECOND,
        track: None,
        at_ticks: 0,
        mode: PlaceMode::Insert,
    };
    let placed = core.apply(project, 0, vec![place]).await.unwrap();
    let (track, clip) = (sounding(&placed), &sounding(&placed).clips[0]);
    let on_clip = |effects| TimelineCommandDto::SetVolume {
        clip: clip.id,
        volume: VolumeDto {
            effects,
            ..clip.volume
        },
    };
    let phone = SoundEffectsDto {
        equalizer: Some(EqualizerPresetDto::Phone.equalizer()),
        ..SoundEffectsDto::default()
    };
    let worked = core.apply(project, 1, vec![on_clip(phone)]).await.unwrap();
    assert_eq!(sounding(&worked).clips[0].volume.effects, phone);
    let echo = SoundEffectsDto::default().with(SoundEffectDto::Reverb, true);
    let mut own = track.clone();
    own.effects = echo;
    let both = core.apply(project, 2, vec![own.command()]).await.unwrap();
    assert_eq!(sounding(&both).effects, echo);
    for wrong in [f32::NAN, f32::INFINITY, 400.0] {
        let mut broken = phone;
        broken.set(SoundValueDto::Pan, wrong);
        let refused = core.apply(project, 3, vec![on_clip(broken)]).await;
        assert!(matches!(refused, Err(ServiceError::Invalid { .. })));
        own.effects = broken;
        assert!(core.apply(project, 3, vec![own.command()]).await.is_err());
    }
    let undone = core.undo(project).await.unwrap();
    assert!(sounding(&undone).effects.is_untouched());
    assert_eq!(sounding(&undone).clips[0].volume.effects, phone);
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, placed.tracks);
}
