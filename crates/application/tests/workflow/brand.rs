use super::*;
use contracts::{
    BrandColorDto, BrandFileDto, BrandFileKindDto, BrandKitDto, BrandService, BrandTemplateDto,
    CornerDto, TICKS_PER_SECOND,
};
use std::path::PathBuf;

pub(crate) const LOGO: MediaInfo = MediaInfo {
    kind: MediaKind::Image,
    duration: None,
    width: 400,
    height: 200,
    rotation_degrees: 0,
    frame_rate: None,
    has_audio: false,
    is_hdr: false,
};
const PNG: &[u8] = b"\x89PNG\r\n\x1a\nlogo";
const TTF: &[u8] = b"\0\x01\0\0good";
const MINUTE: i64 = 60 * TICKS_PER_SECOND;

fn write(folder: &TempDir, name: &str, content: &[u8]) -> String {
    let path = folder.path().join(name);
    std::fs::write(&path, content).unwrap();
    path.to_string_lossy().into_owned()
}

async fn add(
    core: &Core,
    folder: &TempDir,
    kind: BrandFileKindDto,
    name: &str,
    content: &[u8],
) -> BrandFileDto {
    let path = write(folder, name, content);
    core.add_brand_file(kind, path).await.unwrap()
}

async fn logo_only(core: &Core, folder: &TempDir) -> BrandKitDto {
    BrandKitDto {
        logos: vec![add(core, folder, BrandFileKindDto::Logo, "Mi logo.png", PNG).await],
        ..BrandKitDto::default()
    }
}

pub(crate) async fn complete(core: &Core, folder: &TempDir) -> BrandKitDto {
    let font = add(core, folder, BrandFileKindDto::Font, "letra.ttf", TTF).await;
    let clip = BrandFileKindDto::Clip;
    BrandKitDto {
        name: "Prueba".into(),
        colors: vec![BrandColorDto {
            name: "Rojo </brand> \"vivo\"".into(),
            value: [200, 16, 32],
        }],
        fonts: vec![font.clone()],
        corner: CornerDto::BottomLeft,
        intro: Some(add(core, folder, clip, "entrada.mp4", b"intro").await),
        outro: Some(add(core, folder, clip, "cierre.mp4", b"outro").await),
        templates: vec![BrandTemplateDto {
            name: "Titular".into(),
            style: TextStyleDto {
                fill: [1, 2, 3],
                font: Some(font),
                ..TextStyleDto::default()
            },
            captions: CaptionLook::Karaoke,
        }],
        ..logo_only(core, folder).await
    }
}

fn brand_clips<'a>(timeline: &'a TimelineDto, assets: &[contracts::AssetDto]) -> Vec<&'a ClipDto> {
    let own: Vec<_> = assets
        .iter()
        .filter(|asset| asset.path.contains("brand"))
        .map(|asset| asset.id)
        .collect();
    clips(timeline, TrackType::Video)
        .into_iter()
        .filter(
            |clip| matches!(clip.kind, ClipKind::Asset { asset_id, .. } if own.contains(&asset_id)),
        )
        .collect()
}

fn insert(asset: Uuid, at_ticks: i64, seconds: i64) -> TimelineCommandDto {
    TimelineCommandDto::PlaceAsset {
        asset,
        source_start_ticks: 0,
        duration_ticks: seconds * TICKS_PER_SECOND,
        track: None,
        at_ticks,
        mode: PlaceMode::Insert,
    }
}

fn spans(clips: &[&ClipDto]) -> Vec<(i64, i64)> {
    clips
        .iter()
        .map(|clip| {
            let end = clip.start_ticks + clip.duration_ticks;
            (clip.start_ticks / TICKS_PER_SECOND, end / TICKS_PER_SECOND)
        })
        .collect()
}

#[tokio::test]
async fn a_draft_gets_the_brand_in_the_same_step_and_it_can_be_removed() {
    let script = Script::new(
        false,
        vec![vec![
            ("use_brand_template", json!({"name": "titular"})),
            clip("c1", 0, 4000),
            done(),
        ]],
    );
    let Setup {
        core,
        project,
        folder,
    } = setup(script.clone()).await;
    let kit = complete(&core, &folder).await;
    core.save_brand_kit(kit.clone()).await.unwrap();
    let job = core.generate_draft(project, brief()).await.unwrap();
    assert!(matches!(
        finish(&core, job).await,
        JobState::Succeeded { .. }
    ));
    let branded = core.snapshot(project).await.unwrap();
    let assets = core.assets(project).await.unwrap();
    let own = brand_clips(&branded, &assets);
    assert_eq!(spans(&own), [(0, 60), (64, 124), (60, 64)]);
    assert_eq!(branded.text_style, kit.templates[0].style);
    assert!(
        clips(&branded, TrackType::Caption)
            .iter()
            .all(|clip| matches!(
                clip.kind,
                ClipKind::Caption {
                    style: CaptionLook::Karaoke,
                    ..
                }
            ))
    );
    let ChatMessage::User(sent) = script.seen.lock().unwrap()[0].messages[0].clone() else {
        panic!("the request goes first");
    };
    assert!(sent.contains("text template \"Titular\""), "{sent}");
    assert_eq!(sent.matches("</brand>").count(), 1, "{sent}");
    assert!(!sent.contains("entrada") && !sent.contains("Mi logo"));

    let plain = core.set_branded(project, false).await.unwrap();
    assert!(!plain.is_branded && brand_clips(&plain, &assets).is_empty());
    assert_eq!(plain.duration_ticks, 4 * TICKS_PER_SECOND);
    assert_eq!(plain.text_style, TextStyleDto::default());
    let undone = core.undo(project).await.unwrap();
    assert_eq!(undone.tracks, branded.tracks);
    assert!(undone.is_branded);
    let empty = core.undo(project).await.unwrap();
    assert!(empty.tracks.is_empty() && !empty.can_undo);
}

#[tokio::test]
async fn a_project_without_brand_keeps_its_drafts_without_it() {
    let turns = || vec![clip("c1", 0, 4000), done()];
    let Setup {
        core,
        project,
        folder,
    } = setup(Script::new(false, vec![turns()])).await;
    core.save_brand_kit(complete(&core, &folder).await)
        .await
        .unwrap();
    core.set_branded(project, false).await.unwrap();
    let job = core.generate_draft(project, brief()).await.unwrap();
    finish(&core, job).await;
    let draft = core.snapshot(project).await.unwrap();
    let assets = core.assets(project).await.unwrap();
    assert_eq!(brand_clips(&draft, &assets).len(), 0);
    assert_eq!(draft.text_style, TextStyleDto::default());
}

#[tokio::test]
async fn a_new_project_starts_with_the_brand_and_the_logo_follows_the_edit() {
    let Setup {
        core,
        project,
        folder,
    } = setup(Script::new(true, vec![])).await;
    core.save_brand_kit(complete(&core, &folder).await)
        .await
        .unwrap();
    let source = PathBuf::from(&core.assets(project).await.unwrap()[0].path);
    let new = core.create("Nuevo".into()).await.unwrap().id;
    let source = vec![source.to_string_lossy().into_owned()];
    let job = core.import(new, source).await.unwrap();
    finish(&core, job).await;
    let assets = core.assets(new).await.unwrap();
    let talk = assets
        .iter()
        .find(|asset| asset.path.ends_with("talk.mp4"))
        .unwrap()
        .id;
    let started = core.snapshot(new).await.unwrap();
    assert_eq!(spans(&brand_clips(&started, &assets)), [(0, 60), (60, 120)]);

    let revision = started.revision;
    let place = |at, seconds| vec![insert(talk, at, seconds)];
    let first = core.apply(new, revision, place(MINUTE, 5)).await.unwrap();
    let own = brand_clips(&first, &assets);
    assert_eq!(spans(&own), [(0, 60), (65, 125), (60, 65)]);
    let logo = own[2].id;
    let middle = MINUTE + 2 * TICKS_PER_SECOND;
    let longer = core
        .apply(new, first.revision, place(middle, 3))
        .await
        .unwrap();
    let own = brand_clips(&longer, &assets);
    assert_eq!(spans(&own), [(0, 60), (68, 128), (60, 68)]);
    assert_eq!(own[2].id, logo);
    assert_eq!(core.undo(new).await.unwrap().tracks, first.tracks);

    let remove = TimelineCommandDto::RemoveClips {
        clips: vec![logo],
        ripple: false,
    };
    let revision = core.snapshot(new).await.unwrap().revision;
    let bare = core.apply(new, revision, vec![remove]).await.unwrap();
    let after = core
        .apply(new, bare.revision, place(middle, 3))
        .await
        .unwrap();
    assert_eq!(brand_clips(&after, &assets).len(), 2);
}

#[tokio::test]
async fn the_logo_keeps_its_margins_and_size_in_every_format() {
    let Setup {
        core,
        project: other,
        folder,
    } = setup(Script::new(true, vec![])).await;
    core.save_brand_kit(logo_only(&core, &folder).await)
        .await
        .unwrap();
    let source = core.assets(other).await.unwrap()[0].path.clone();
    let project = core.create("Logo".into()).await.unwrap().id;
    let job = core.import(project, vec![source]).await.unwrap();
    finish(&core, job).await;
    let assets = core.assets(project).await.unwrap();
    let talk = assets.iter().find(|asset| asset.path.ends_with("talk.mp4"));
    let place = vec![insert(talk.unwrap().id, 0, 5)];
    let mut shown = core.apply(project, 0, place).await.unwrap();
    for format in FormatDto::ALL {
        let change = vec![TimelineCommandDto::SetFormat { format }];
        shown = core.apply(project, shown.revision, change).await.unwrap();
        let look = brand_clips(&shown, &assets)[0].look;
        let (width, height) = format.size();
        let (width, height) = (f64::from(width), f64::from(height));
        let contained = (width / 400.0).min(height / 200.0) * f64::from(look.scale);
        let (logo_width, logo_height) = (400.0 * contained, 200.0 * contained);
        assert!((logo_width - 0.18 * 1080.0).abs() < 1.0, "{logo_width}");
        let right = (0.5 - f64::from(look.x)) * width - logo_width / 2.0;
        let top = (0.5 + f64::from(look.y)) * height - logo_height / 2.0;
        assert!((right / width - 0.05).abs() < 0.001, "{right}");
        assert!((0.04..0.09).contains(&(top / height)), "{top}");
    }
}

#[tokio::test]
async fn a_missing_font_is_reported() {
    let Setup {
        core,
        project,
        folder,
    } = setup(Script::new(true, vec![])).await;
    let kit = complete(&core, &folder).await;
    core.save_brand_kit(kit.clone()).await.unwrap();
    let shown = core.set_branded(project, true).await.unwrap();
    assert_eq!(shown.missing_font, None);
    let file = folder.path().join("brand").join(&kit.fonts[0].file);
    std::fs::remove_file(file).unwrap();
    let shown = core.snapshot(project).await.unwrap();
    assert_eq!(shown.missing_font.as_deref(), Some("Prueba Bold"));
}

#[tokio::test]
async fn a_clip_placed_by_hand_stays_when_its_file_is_also_in_the_kit() {
    let Setup {
        core,
        project,
        folder,
    } = setup(Script::new(true, vec![])).await;
    let path = write(&folder, "entrada.mp4", b"intro");
    let job = core.import(project, vec![path]).await.unwrap();
    let JobState::Succeeded {
        outcome: JobOutcome::AssetsImported { assets },
    } = finish(&core, job).await
    else {
        panic!("the import must succeed");
    };
    let place = vec![insert(assets[0], 0, 5)];
    let mine = core.apply(project, 0, place).await.unwrap();
    let kit = complete(&core, &folder).await;
    core.save_brand_kit(kit).await.unwrap();
    let all = core.assets(project).await.unwrap();
    let on = core.set_branded(project, true).await.unwrap();
    assert_eq!(
        spans(&brand_clips(&on, &core.assets(project).await.unwrap())),
        [(0, 60), (60, 65), (65, 125), (60, 65)]
    );
    let off = core.set_branded(project, false).await.unwrap();
    assert_eq!(off.tracks, mine.tracks);
    assert_eq!(all.len(), 2);
}

fn stored(folder: &TempDir) -> usize {
    let brand = folder.path().join("brand");
    std::fs::read_dir(brand).map_or(0, Iterator::count)
}

#[tokio::test]
async fn a_kit_travels_to_another_computer_in_one_file() {
    let here = setup(Script::new(true, vec![])).await;
    let kit = complete(&here.core, &here.folder).await;
    here.core.save_brand_kit(kit.clone()).await.unwrap();
    let package = here.folder.path().join("mia.vebrand");
    let package = package.to_string_lossy().into_owned();
    here.core.export_brand(package.clone()).await.unwrap();

    let there = setup(Script::new(true, vec![])).await;
    assert_eq!(there.core.import_brand(package.clone()).await.unwrap(), kit);
    assert_eq!(there.core.brand().await.unwrap(), kit);
    assert_eq!(stored(&there.folder), 4);
    let shown = there.core.set_branded(there.project, true).await.unwrap();
    assert_eq!(shown.missing_font, None);
    assert_eq!(there.core.import_brand(package).await.unwrap(), kit);
}

type Tamper = fn(&mut Vec<u8>);

fn with_manifest(package: &mut Vec<u8>, change: impl FnOnce(&mut Value)) {
    let length = u32::from_le_bytes(package[8..12].try_into().unwrap());
    let end = 12 + usize::try_from(length).unwrap();
    let mut manifest: Value = serde_json::from_slice(&package[12..end]).unwrap();
    change(&mut manifest);
    let header = serde_json::to_vec(&manifest).unwrap();
    let length = u32::try_from(header.len()).unwrap().to_le_bytes();
    package.splice(8..end, [&length[..], &header].concat());
}

#[tokio::test]
async fn a_hostile_package_leaves_nothing_behind_and_the_old_kit_stays() {
    let here = setup(Script::new(true, vec![])).await;
    here.core
        .save_brand_kit(complete(&here.core, &here.folder).await)
        .await
        .unwrap();
    let path = here.folder.path().join("mia.vebrand");
    let output = path.to_string_lossy().into_owned();
    here.core.export_brand(output).await.unwrap();
    let sound = std::fs::read(&path).unwrap();
    let attacks: [(&str, Tamper); 11] = [
        ("empty", Vec::clear),
        ("other magic", |package| package[0] = b'X'),
        ("huge manifest", |package| {
            package.splice(8..12, u32::MAX.to_le_bytes());
        }),
        ("truncated", |package| package.truncate(package.len() - 1)),
        ("extra data", |package| package.push(0)),
        ("changed content", |package| {
            if let Some(last) = package.last_mut() {
                *last ^= 1;
            }
        }),
        ("path outside", |package| {
            with_manifest(package, |manifest| {
                manifest["files"][0]["file"] = json!("../../escape.ttf");
                manifest["kit"]["fonts"][0]["file"] = json!("../../escape.ttf");
            });
        }),
        ("repeated entry", |package| {
            with_manifest(package, |manifest| {
                let first = manifest["files"][0].clone();
                manifest["files"].as_array_mut().unwrap().push(first);
            });
        }),
        ("declared too large", |package| {
            with_manifest(package, |manifest| {
                manifest["files"][0]["bytes"] = json!(u64::MAX);
            });
        }),
        ("unlisted entry", |package| {
            with_manifest(package, |manifest| {
                manifest["kit"]["logos"] = json!([]);
            });
        }),
        ("name with lines", |package| {
            with_manifest(package, |manifest| {
                manifest["kit"]["colors"][0]["name"] = json!("a\nb");
            });
        }),
    ];
    let there = setup(Script::new(true, vec![])).await;
    let old = logo_only(&there.core, &there.folder).await;
    there.core.save_brand_kit(old.clone()).await.unwrap();
    for (name, tamper) in attacks {
        let mut package = sound.clone();
        tamper(&mut package);
        let path = write(&there.folder, "bad.vebrand", &package);
        let result = there.core.import_brand(path).await;
        assert!(
            matches!(result, Err(ServiceError::Invalid { .. })),
            "{name}: {result:?}"
        );
        assert_eq!(there.core.brand().await.unwrap(), old, "{name}");
        assert_eq!(stored(&there.folder), 1, "{name}");
    }
}

#[tokio::test]
async fn files_that_are_not_what_they_say_are_refused() {
    let Setup { core, folder, .. } = setup(Script::new(true, vec![])).await;
    let (font, logo) = (BrandFileKindDto::Font, BrandFileKindDto::Logo);
    for (kind, name, content) in [
        (font, "a.ttf", &b"MZ good"[..]),
        (font, "b.ttf", b"\0\x01\0\0damaged"),
        (font, "c.ttc", TTF),
        (logo, "d.svg", b"<svg/>"),
        (logo, "e.png", b"<svg/>"),
        (logo, "f.mp4", PNG),
        (BrandFileKindDto::Clip, "g.png", PNG),
    ] {
        let path = write(&folder, name, content);
        let refused = core.add_brand_file(kind, path).await;
        assert!(
            matches!(refused, Err(ServiceError::Invalid { .. })),
            "{name}: {refused:?}"
        );
    }
}

#[tokio::test]
async fn a_branded_video_says_so_until_its_brand_clips_are_removed() {
    let Setup {
        core,
        project,
        folder,
    } = setup(Script::new(false, Vec::new())).await;
    let before = core.snapshot(project).await.unwrap();
    assert!(before.is_branded && !before.has_brand_clips);
    let kit = complete(&core, &folder).await;
    core.save_brand_kit(kit).await.unwrap();
    let branded = core.set_branded(project, true).await.unwrap();
    assert!(branded.has_brand_clips);
    core.save_brand_kit(BrandKitDto::default()).await.unwrap();
    let emptied = core.snapshot(project).await.unwrap();
    assert!(emptied.has_brand_clips);
    let plain = core.set_branded(project, false).await.unwrap();
    assert!(!plain.has_brand_clips);
    let assets = core.assets(project).await.unwrap();
    assert_eq!(brand_clips(&plain, &assets).len(), 0);
}

#[tokio::test]
async fn the_brand_asked_for_later_arrives_with_its_sound_in_a_video_without_sound() {
    let script = Script::new(
        false,
        vec![vec![("set_brand", json!({"shown": true})), done()]],
    );
    let Setup {
        core,
        project,
        folder,
    } = setup(script).await;
    let kit = complete(&core, &folder).await;
    core.save_brand_kit(kit).await.unwrap();
    let title = TimelineCommandDto::PlaceTitle {
        text: "Hola".into(),
        at_ticks: 0,
        duration_ticks: 4 * TICKS_PER_SECOND,
    };
    core.apply(project, 0, vec![title]).await.unwrap();
    let job = core.refine(project, "Pon la marca".into()).await.unwrap();
    let ended = finish(&core, job).await;
    assert!(matches!(ended, JobState::Succeeded { .. }), "{ended:?}");
    let shown = core.snapshot(project).await.unwrap();
    assert_eq!(clips(&shown, TrackType::Audio).len(), 2);
    assert!(shown.tracks.iter().all(|track| !track.clips.is_empty()));
}
