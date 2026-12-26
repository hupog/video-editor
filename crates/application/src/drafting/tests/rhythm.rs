use super::*;

fn sound(seconds: i64, beats: Vec<TimeCode>, analysis: Option<Analysis>) -> OnlySound {
    OnlySound {
        name: "song.mp3".into(),
        duration: Some(ms(seconds * 1000)),
        analysis,
        beats,
    }
}

fn beats() -> Vec<TimeCode> {
    (0..60).map(|beat| ms(beat * 500)).collect()
}

fn with_song(seconds: i64) -> Drafting {
    let (film, song) = (AssetId::generate(), AssetId::generate());
    let mut draft = drafting_on(&base(), film, Some(&brief()));
    let facts = AssetFacts {
        duration: Some(ms(seconds * 1000)),
        has_video: false,
        has_audio: true,
    };
    let mut catalog = AssetCatalog::clone(&draft.catalog);
    catalog.insert(song, facts);
    draft.catalog = Arc::new(catalog);
    draft.with_sounds(vec![(song, sound(seconds, beats(), None))])
}

fn music(draft: &Drafting) -> Vec<(i64, i64)> {
    domain::music(&draft.timeline)
        .map(|(clip, _)| (clip.start.as_millis(), clip.end().as_millis()))
        .collect()
}

fn use_music(draft: &mut Drafting, name: &str) -> Result<String, String> {
    draft.call("set_music", &json!({"asset_ref": name}))
}

#[test]
fn the_material_lists_music_with_its_tempo_but_not_voices() {
    let draft = with_song(30);
    let described = draft.describe_sources();
    let line = "Music m1: song.mp3 (30000 ms), 120 BPM, first beat at 0 ms";
    assert!(described.contains(line), "{described}");
    let voice = sound(30, Vec::new(), Some(analysis()));
    let unheard = sound(30, Vec::new(), None);
    let known = [voice, unheard].map(|own| (AssetId::generate(), own));
    let draft = draft.with_sounds(known.into());
    assert!(!draft.describe_sources().contains("Music"));
}

#[test]
fn one_song_plays_under_the_video_and_ends_with_it() {
    let mut draft = with_song(30);
    assert!(use_music(&mut draft, "m1").is_err());
    add(&mut draft, "c1", 0, 4000);
    use_music(&mut draft, "m1").unwrap();
    use_music(&mut draft, "song.mp3").unwrap();
    assert_eq!(music(&draft), [(0, 4000)]);
    add(&mut draft, "c2", 10_000, 13_000);
    draft
        .call("finish_draft", &json!({"summary": "Listo"}))
        .unwrap();
    assert_eq!(music(&draft), [(0, 7000)]);
    draft
        .call(
            "trim_clip",
            &json!({"ref": "c2", "source_in_ms": 10_000, "source_out_ms": 12_000}),
        )
        .unwrap();
    draft
        .call("finish_draft", &json!({"summary": "Listo"}))
        .unwrap();
    assert_eq!(music(&draft), [(0, 6000)]);
    use_music(&mut draft, "").unwrap();
    assert_eq!(music(&draft), []);
}

#[test]
fn a_short_song_ends_before_and_a_wrong_start_is_refused() {
    let mut draft = with_song(3);
    add(&mut draft, "c1", 0, 6000);
    for start in [-1, 2900, i64::MAX] {
        let input = json!({"asset_ref": "m1", "source_in_ms": start});
        assert!(draft.call("set_music", &input).is_err());
    }
    use_music(&mut draft, "m1").unwrap();
    draft
        .call("finish_draft", &json!({"summary": "Listo"}))
        .unwrap();
    assert_eq!(music(&draft), [(0, 3000)]);
}

#[test]
fn a_shorter_edit_also_shortens_the_music_it_already_had() {
    let mut first = with_song(30);
    add(&mut first, "c1", 0, 4000);
    add(&mut first, "c2", 10_000, 13_000);
    use_music(&mut first, "m1").unwrap();
    let (catalog, film) = (Arc::clone(&first.catalog), first.sources["a1"].0);
    let source = Source {
        name: "talk.mp4".into(),
        duration: Some(ms(60_000)),
        has_audio: true,
        analysis: Some(analysis()),
    };
    let (song, _) = domain::music(&first.timeline)
        .map(|(clip, asset)| (asset, clip.id))
        .next()
        .unwrap();
    let known = vec![(song, sound(30, beats(), None))];
    let mut next = Drafting::new(&first.project, None, catalog, vec![(film, source)], None)
        .unwrap()
        .with_sounds(known);
    assert!(
        next.describe_timeline()
            .contains("Music: song.mp3, heard at 0-7000 ms")
    );
    next.call("remove_clip", &json!({"ref": "c2"})).unwrap();
    next.call("finish_draft", &json!({"summary": "Listo"}))
        .unwrap();
    assert_eq!(music(&next), [(0, 4000)]);
}

#[test]
fn cuts_go_to_the_beat_and_pauses_are_removed_with_new_refs() {
    let mut draft = with_song(30);
    add(&mut draft, "c1", 0, 2900);
    add(&mut draft, "c2", 10_900, 13_900);
    assert!(draft.call("cut_on_beat", &json!({"refs": []})).is_err());
    use_music(&mut draft, "m1").unwrap();
    let moved = draft.call("cut_on_beat", &json!({"refs": ["c1"]})).unwrap();
    assert!(moved.starts_with("ok, 1 cuts moved"), "{moved}");
    assert_eq!(order(&draft)[1].0, 3000);
    let nothing = json!({"refs": [], "filler_words": true, "long_silences": true});
    let same = draft.call("remove_pauses", &nothing).unwrap();
    assert_eq!(same, "ok, there was nothing to remove");
}

#[test]
fn removed_pauses_leave_every_piece_with_its_own_ref() {
    let film = AssetId::generate();
    let mut draft = drafting_on(&base(), film, Some(&brief()));
    let (_, source) = draft.sources.get_mut("a1").unwrap();
    let words = &mut source.analysis.as_mut().unwrap().transcript.segments[0].words;
    words[1].text = "eh,".into();
    add(&mut draft, "c1", 0, 6000);
    let input = json!({"refs": ["c1"], "filler_words": true, "long_silences": false});
    let reply = draft.call("remove_pauses", &input).unwrap();
    assert!(
        reply.contains("1 filler words and 0 silences removed"),
        "{reply}"
    );
    assert_eq!(order(&draft).len(), 2);
    let named = draft.clips.values().collect::<HashSet<_>>();
    assert_eq!(named.len(), 2);
}
