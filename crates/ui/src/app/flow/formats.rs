use super::*;
use crate::{delivery, exchange};
use contracts::{
    DynamicRangeDto, FileFormatDto, FrameRateDto, QualityDto, ResolutionDto, SubtitleFormatDto,
    SubtitleOutputDto, TimelineDto, TrackType,
};

fn exporting() -> Person {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    person.tab_to("Exportar");
    person.press(ENTER);
    person
}

fn save(person: &mut Person, name: &str) {
    person.tab_to("Guardar como…");
    person.press(ENTER);
    assert!(person.asked_where);
    let path = Some(PathBuf::from(name));
    person.tell(Message::Editor(editor::Message::ExportChosen(path)));
}

#[test]
fn a_cinema_file_is_chosen_with_the_keyboard_and_another_is_prepared_after_it() {
    let mut person = exporting();
    for choice in [
        "ProRes",
        "ProRes 422 HQ (MOV)",
        "4K",
        "23.976",
        "96 kHz",
        "Preparar otro después",
    ] {
        person.tab_to(choice);
        person.press(SPACE);
    }
    save(&mut person, "corte.mov");
    person.tab_to("H.265");
    person.press(SPACE);
    assert!(!person.look().shows("H.265 de 10 bits (MP4)"));
    person.tab_to("Alta");
    person.press(SPACE);
    person.tab_to("Preparar otro después");
    person.press(SPACE);
    save(&mut person, "corte.mp4");
    let exports = person.services.studio.exports.lock().unwrap().clone();
    let [first, second] = [exports[0].settings, exports[1].settings];
    assert_eq!(first.file, FileFormatDto::ProResHq);
    assert_eq!(first.resolution, Some(ResolutionDto::Uhd));
    assert_eq!(first.frame_rate, Some(FrameRateDto::Fps23976));
    assert_eq!((first.sample_rate, first.replaces), (Some(96_000), true));
    assert_eq!(second.file, FileFormatDto::H265);
    assert_eq!(second.quality, QualityDto::High);
    assert!(!person.look().shows("Guardar como…"));
}

#[test]
fn a_subtitle_file_beside_the_video_is_named_before_it_is_replaced() {
    let folder = std::env::temp_dir().join(format!("subtitles-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("corte.srt"), "mine").unwrap();
    let mut person = exporting();
    let before = block_on(person.services.snapshot(person.services.project)).unwrap();
    let mut timeline = TimelineDto::clone(&before);
    let mut captions = timeline.tracks[0].clone();
    captions.kind = TrackType::Caption;
    timeline.tracks.push(captions);
    let loaded = editor::Message::Loaded(Ok(Arc::new(timeline)));
    person.tell(Message::Editor(loaded));
    let chosen = SubtitleOutputDto::Apart(SubtitleFormatDto::Srt);
    let chosen = editor::Message::SubtitlesChosen(chosen);
    person.tell(Message::Editor(chosen));
    let sent = |person: &Person| person.services.studio.exports.lock().unwrap().clone();
    let video = folder.join("corte.mp4").display().to_string();
    save(&mut person, &video);
    assert_eq!(sent(&person), []);
    assert!(person.look().shows("«corte.srt» ya existe"));
    person.tab_to("Cancelar");
    person.press(ENTER);
    assert_eq!(sent(&person), []);
    person.tab_to("Preparar otro después");
    person.press(SPACE);
    save(&mut person, &video);
    person.tab_to("Guardar con un número");
    person.press(ENTER);
    save(&mut person, &video);
    person.tab_to("Reemplazar");
    person.press(ENTER);
    let other = folder.join("nuevo.mp4").display().to_string();
    save(&mut person, &other);
    std::fs::remove_dir_all(&folder).unwrap();
    let answers = sent(&person);
    let answers = answers.iter().map(|export| export.settings);
    let answers: Vec<_> = answers
        .map(|settings| settings.replaces_subtitles)
        .collect();
    assert_eq!(answers, [false, true, false]);
}

#[test]
fn hdr_is_offered_only_where_it_fits_and_the_panel_says_why() {
    let mut person = exporting();
    let toggle = editor::Message::Delivery(delivery::Message::MoreShown);
    person.tell(Message::Editor(toggle));
    assert!(
        person
            .look()
            .shows("El HDR necesita ProRes: este ordenador")
    );
    person.tab_to("ProRes");
    person.press(SPACE);
    person.tab_to("HDR10 (PQ)");
    person.press(SPACE);
    assert!(
        person
            .look()
            .shows("En esta pantalla lo ves en color normal")
    );
    person.tab_to("Preparar otro después");
    person.press(SPACE);
    save(&mut person, "corte.mov");
    person.tab_to("TikTok");
    person.press(SPACE);
    assert!(person.look().shows("Quita la plataforma"));
    save(&mut person, "corte.mov");
    person.tab_to("TikTok");
    person.press(SPACE);
    person.tab_to("HDR (HLG)");
    person.press(SPACE);
    person.tab_to("H.264");
    person.press(SPACE);
    save(&mut person, "corte.mp4");
    let exports = person.services.studio.exports.lock().unwrap().clone();
    let ranges = exports.iter().map(|made| made.settings.dynamic_range);
    let ranges: Vec<_> = ranges.collect();
    let normal = DynamicRangeDto::Sdr;
    assert_eq!(ranges, [DynamicRangeDto::Pq, normal, normal]);
}

#[test]
fn an_impossible_quality_cannot_be_exported() {
    let mut person = exporting();
    person.tab_to("Alta");
    let typed = delivery::Message::KilobitsTyped("12".into());
    person.tell(Message::Editor(editor::Message::Delivery(typed)));
    assert!(person.look().shows("Entre 500 y 200000 kb/s"));
}

#[test]
fn the_canvas_changes_to_cinema_from_the_options() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    let choice = crate::menu::Choice::Canvas;
    person.tell(Message::Editor(editor::Message::Chosen(choice)));
    person.tab_to("2.39:1");
    person.press(SPACE);
    person.tab_to("24");
    person.press(SPACE);
    person.tab_to("Aplicar");
    person.press(ENTER);
    let timeline = block_on(person.services.snapshot(person.services.project)).unwrap();
    assert_eq!((timeline.width, timeline.height), (2048, 858));
    let rate = FrameRateDto::of_frame(timeline.frame_ticks);
    assert_eq!(rate, Some(FrameRateDto::Fps24));
    assert!(!person.look().shows("2.39:1"));
}

#[test]
fn an_edit_of_another_editor_tells_what_is_missing_before_it_is_brought() {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    let choice = crate::menu::Choice::Exchange;
    person.tell(Message::Editor(editor::Message::Chosen(choice)));
    let path = Some(PathBuf::from("escena.fcpxml"));
    let chosen = exchange::Message::Chosen(path);
    person.tell(Message::Editor(editor::Message::Exchange(chosen)));
    assert!(person.look().shows("Escena 4"));
    let folder = Some(PathBuf::from("rodaje"));
    let folder = exchange::Message::FolderChosen(folder);
    person.tell(Message::Editor(editor::Message::Exchange(folder)));
    assert!(person.look().shows("transiciones"));
    person.tab_to("Traer al montaje");
    person.press(ENTER);
    let edits = person.services.studio.edits.lock().unwrap().clone();
    assert_eq!(edits[0].folders.last().map(String::as_str), Some("rodaje"));
    assert!(person.look().shows("Montaje añadido"));
}
