use super::*;
use contracts::{MarkerDto, MontageDto, TintDto};
use uuid::Uuid;

fn letter(name: &str) -> Key {
    Key::Character(name.into())
}

fn editing() -> Person {
    let mut person = Person::new();
    person.tab_to("Demo");
    person.press(ENTER);
    person
}

fn sent(person: &Person) -> Vec<MontageDto> {
    person.services.studio.montage.lock().unwrap().clone()
}

#[test]
fn a_version_is_saved_and_deleted_with_the_keyboard() {
    let mut person = editing();
    person.tab_to("Versiones");
    person.press(ENTER);
    person.tab_until("the name", |seen| seen.in_field);
    person.write("larga");
    person.tab_to("Guardar esta versión");
    person.press(ENTER);
    let saved = person.services.studio.versions.lock().unwrap().clone();
    assert_eq!(saved[0].name, "larga");
    assert!(person.look().shows("larga"));
    person.tab_to("Borrar");
    person.press(ENTER);
    assert!(person.services.studio.versions.lock().unwrap().is_empty());
    assert!(!person.look().shows("larga"));
    person.press(ESCAPE);
    assert!(!person.look().in_field);
    person.press(ESCAPE);
    assert!(!person.look().shows("Versiones del montaje"));
}

#[test]
fn marks_on_the_timeline_lift_and_extract() {
    let mut person = editing();
    let area = person.timeline_area();
    person.tab_until("the timeline", |seen| seen.focused() == Some(area));
    person.press(letter("i"));
    for _ in 0..3 {
        person.press(Key::Named(Named::ArrowRight));
    }
    person.press(letter("o"));
    assert!(person.look().shows("Extraer"));
    person.press(letter("'"));
    let [
        MontageDto::ClearRange {
            start_ticks: 0,
            end_ticks,
            close: true,
        },
    ] = sent(&person)[..]
    else {
        panic!("{:?}", sent(&person));
    };
    assert!(end_ticks > 0);
    assert!(!person.look().shows("Extraer"));
}

#[test]
fn the_settings_of_a_clip_are_pasted_only_where_and_what_is_chosen() {
    let mut person = editing();
    let area = person.timeline_area();
    person.tab_until("the timeline", |seen| seen.focused() == Some(area));
    person.press(ENTER);
    person.hold(letter("c"), Modifiers::COMMAND);
    person.hold(letter("v"), Modifiers::COMMAND | Modifiers::ALT);
    assert!(person.look().shows("Pegar ajustes"));
    person.tab_to("Sonido");
    person.press(SPACE);
    person.tab_to("Pegar en los clips elegidos");
    person.press(ENTER);
    let [MontageDto::PasteAttributes { clips, groups, .. }] = &sent(&person)[..] else {
        panic!("{:?}", sent(&person));
    };
    assert_eq!((clips.len(), groups.len()), (1, 7));
}

#[test]
fn a_marker_gets_a_name_a_note_and_a_color_from_the_list() {
    let mut person = editing();
    let mut timeline = crate::nested::tests::nested_timeline();
    let marker = Uuid::now_v7();
    timeline.markers.push(MarkerDto {
        id: marker,
        at_ticks: 0,
        label: "Gancho".into(),
        note: "más fuerte".into(),
        tint: None,
    });
    let loaded = editor::Message::Loaded(Ok(Arc::new(timeline)));
    person.tell(Message::Editor(loaded));
    person.tab_to("Marcadores");
    person.press(ENTER);
    assert!(person.look().shows("más fuerte"));
    person.tab_until("the marker", |seen| seen.label().contains("Gancho"));
    person.press(ENTER);
    person.tab_to("Verde");
    person.press(ENTER);
    let expected = MontageDto::SetMarker {
        marker,
        at_ticks: 0,
        label: "Gancho".into(),
        note: "más fuerte".into(),
        tint: Some(TintDto::Green),
    };
    assert_eq!(sent(&person), [expected]);
}

#[test]
fn the_assistant_is_told_to_change_only_the_chosen_clip() {
    let mut person = editing();
    let area = person.timeline_area();
    person.tab_until("the timeline", |seen| seen.focused() == Some(area));
    person.press(ENTER);
    let only = editor::Message::Montage(crate::montage::Message::LimitToClips);
    person.tell(Message::Editor(only));
    assert!(person.look().shows("Solo cambiará el clip elegido"));
    person.tab_to("Todo el montaje");
    person.press(ENTER);
    assert!(!person.look().shows("Solo cambiará el clip elegido"));
}

#[test]
fn a_project_is_duplicated_from_the_list() {
    let mut person = Person::new();
    person.tab_to("Duplicar");
    person.press(ENTER);
    assert!(person.look().shows("Demo (copia)"));
    assert!(person.app.editor.is_none());
}

#[test]
fn unnesting_a_changed_clip_says_what_is_lost_before_doing_it() {
    let mut person = editing();
    let mut timeline = crate::nested::tests::nested_timeline();
    let holder = &mut timeline.tracks[0].clips[0];
    holder.speed_percent = 200.0;
    holder.color.exposure = 0.5;
    let clip = holder.id;
    person.services.show(timeline.clone());
    let loaded = editor::Message::Loaded(Ok(Arc::new(timeline)));
    person.tell(Message::Editor(loaded));
    let unnest = || {
        let commands = vec![contracts::TimelineCommandDto::Unnest { clip }];
        let choice = crate::menu::Choice::Edit(commands);
        Message::Editor(editor::Message::Chosen(choice))
    };
    let question = "Al desanidar, este clip pierde sus ajustes propios: Color, Velocidad.";
    person.tell(unnest());
    assert!(person.look().shows(question));
    person.press(ESCAPE);
    assert!(!person.look().shows(question));
    assert_eq!(person.editor().clip_count(), 1);
    person.tell(unnest());
    person.tab_to("Desanidar igualmente");
    person.press(ENTER);
    assert!(!person.look().shows(question));
    assert_eq!(person.editor().clip_count(), 0);
}

#[test]
fn a_chosen_picture_is_imported_and_placed_as_a_sticker_where_it_was_asked() {
    use crate::editor::stickers::Event;
    let mut person = editing();
    let before = person.editor().clip_count();
    let chosen = Event::Chosen(6 * contracts::TICKS_PER_SECOND, Some("cat.png".into()));
    person.tell(Message::Editor(editor::Message::Sticker(chosen)));
    assert_eq!(person.editor().clip_count(), before + 1);
    assert!(!person.look().shows("No se puede hacer"));
    person.tab_to("Pegatina");
    person.press(ENTER);
    assert_eq!(person.editor().clip_count(), before + 2);
    let cancelled = Event::Chosen(0, None);
    person.tell(Message::Editor(editor::Message::Sticker(cancelled)));
    assert_eq!(person.editor().clip_count(), before + 2);
}
