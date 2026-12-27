use super::*;
use contracts::CaptionLook;
use iced_test::Simulator;

const SECOND: i64 = TICKS_PER_SECOND;

fn timeline(count: i64) -> TimelineDto {
    let mut timeline = crate::nested::tests::nested_timeline();
    let mut track = timeline.tracks[0].clone();
    track.id = Uuid::now_v7();
    track.kind = TrackType::Caption;
    let model = track.clips[0].clone();
    track.clips = (0..count)
        .map(|index| ClipDto {
            id: Uuid::now_v7(),
            start_ticks: index * 2 * SECOND,
            duration_ticks: 2 * SECOND,
            kind: ClipKind::Caption {
                text: format!("Frase {index}"),
                style: CaptionLook::Block,
            },
            ..model.clone()
        })
        .collect();
    timeline.tracks.push(track);
    timeline
}

fn screen<'a>(captions: &'a Captions, timeline: &TimelineDto, at: i64) -> Simulator<'a, Message> {
    let view = captions.view(timeline, at, Language::Spanish);
    Simulator::with_size(
        iced::Settings::default(),
        iced::Size::new(260.0, 6000.0),
        view,
    )
}

fn pressed(captions: &Captions, timeline: &TimelineDto, label: &str) -> Message {
    let mut screen = screen(captions, timeline, 0);
    screen.click(label).unwrap();
    screen.into_messages().next().unwrap()
}

#[test]
fn a_text_and_its_times_are_saved_together() {
    let timeline = timeline(3);
    let (clip, _) = listed(&timeline)[1];
    let mut captions = Captions::default();
    for (field, written) in [(Field::Text, "Otra frase"), (Field::Start, "0:02,5")] {
        captions.update(&Message::Typed(clip.id, field, written.into()));
    }
    let accepted = pressed(&captions, &timeline, "Guardar");
    assert!(matches!(accepted, Message::Accepted(id) if id == clip.id));
    let commands = captions.accepted(&timeline, clip.id).unwrap();
    assert_eq!(
        commands,
        [
            TimelineCommandDto::SetText {
                clip: clip.id,
                text: "Otra frase".into()
            },
            TimelineCommandDto::SetCaptionTimes {
                clip: clip.id,
                start_ticks: SECOND * 5 / 2,
                end_ticks: 4 * SECOND
            },
        ]
    );
    assert!(captions.drafts.is_empty());
}

#[test]
fn a_wrong_time_is_not_accepted_and_stays_written() {
    let timeline = timeline(1);
    let id = listed(&timeline)[0].0.id;
    let mut captions = Captions::default();
    for wrong in ["ayer", "", "-3", "1e9", "99:99:99:99"] {
        captions.update(&Message::Typed(id, Field::End, wrong.into()));
        assert_eq!(captions.accepted(&timeline, id), None, "{wrong}");
        assert!(!captions.drafts.is_empty());
    }
    assert_eq!(moment("1:02:03.5"), Some(SECOND * 7447 / 2));
}

#[test]
fn a_long_list_opens_at_the_playhead_and_turns_its_pages() {
    let timeline = timeline(100);
    let captions = Captions::default();
    let mut shown = screen(&captions, &timeline, 90 * SECOND * 2);
    assert!(shown.find("81–100 / 100").is_ok());
    let mut first = screen(&captions, &timeline, 0);
    assert!(first.find("1–40 / 100").is_ok());
    assert!(matches!(
        pressed(&captions, &timeline, "›"),
        Message::PageChosen(1)
    ));
}

#[test]
fn an_empty_project_offers_to_import() {
    let empty = crate::nested::tests::nested_timeline();
    let captions = Captions::default();
    assert!(matches!(
        pressed(&captions, &empty, "Importar…"),
        Message::Import
    ));
    assert!(!has_any(&empty) && has_any(&timeline(1)));
}

#[test]
fn the_export_choice_keeps_the_format() {
    let chosen = SubtitleOutputDto::Apart(SubtitleFormatDto::Vtt);
    let view = outputs(chosen, Language::Spanish, |output| output);
    let mut screen = Simulator::new(view);
    screen.click("En los dos").unwrap();
    let sent: Vec<_> = screen.into_messages().collect();
    assert_eq!(sent, [SubtitleOutputDto::Both(SubtitleFormatDto::Vtt)]);
}
