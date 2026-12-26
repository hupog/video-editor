use super::*;
use crate::editor::Message as Outer;
use crate::nested::tests::clip;
use contracts::ClipKind;
use iced_test::Simulator;

fn graded(steps: Vec<ColorStepDto>) -> ClipDto {
    ClipDto {
        color_steps: steps,
        ..clip(ClipKind::Adjustment, 0, 4)
    }
}

fn pressed(coloring: &Coloring, clip: &ClipDto, label: &str) -> Message {
    let shown = Column::with_children(coloring.panel(clip, &|_| true, Language::Spanish));
    let size = iced::Size::new(420.0, 2600.0);
    let mut screen = Simulator::with_size(iced::Settings::default(), size, shown);
    screen.click(label).unwrap_or_else(|_| panic!("{label}"));
    let mut messages = screen.into_messages();
    match messages.next() {
        Some(Outer::Coloring(message)) => message,
        other => panic!("{label}: {other:?}"),
    }
}

fn chosen(message: Message) -> Vec<ColorStepDto> {
    match message {
        Message::Chosen(steps) => steps,
        other => panic!("expected new steps, got {other:?}"),
    }
}

#[test]
fn steps_are_added_with_a_tone_reordered_turned_off_and_removed() {
    let mut coloring = Coloring::default();
    let clip = graded(Vec::new());
    let skin = chosen(pressed(&coloring, &clip, "+ Solo la piel"));
    assert_eq!(skin[0].tone, Some(ToneDto::SKIN));
    let first = ColorStepDto {
        name: "Base".into(),
        ..ColorStepDto::default()
    };
    let clip = graded(vec![first.clone(), skin[0].clone()]);
    let off = chosen(pressed(&coloring, &clip, "Sí"));
    assert!(!off[0].enabled && off[1].enabled);
    let moved = chosen(pressed(&coloring, &clip, "▼"));
    assert_eq!(moved[1].id, first.id);
    assert_eq!(chosen(pressed(&coloring, &clip, "✕")).len(), 1);
    let opened = pressed(&coloring, &clip, "Base");
    assert!(matches!(opened, Message::Opened(Some(id)) if id == first.id));
    coloring.opened = Some(first.id);
    let sky = chosen(pressed(&coloring, &clip, "Cielo"));
    assert_eq!(sky[0].tone, Some(ToneDto::SKY));
    let picking = pressed(&coloring, &clip, "Cuentagotas");
    assert!(matches!(picking, Message::Picking(Some(id)) if id == first.id));
    let red = pressed(&coloring, &clip, "Rojo");
    assert!(matches!(red, Message::Line(ColorLineDto::Red)));
    let point = chosen(pressed(&coloring, &clip, "+ Punto"));
    assert_eq!(point[0].curves.light, [[0.5, 0.5]]);
}

#[test]
fn the_shown_tone_the_looks_and_the_comparison_have_their_buttons() {
    let mut coloring = Coloring {
        looks: vec![ColorLookDto {
            name: "Mío".into(),
            english: None,
            content: "{}".into(),
        }],
        stills: vec![StillDto {
            name: "Tarde".into(),
            at_ticks: 0,
        }],
        ..Coloring::default()
    };
    let step = ColorStepDto {
        tone: Some(ToneDto::SKIN),
        ..ColorStepDto::default()
    };
    let clip = graded(vec![step.clone()]);
    coloring.opened = Some(step.id);
    let shown = pressed(&coloring, &clip, "Ver la selección");
    assert!(matches!(shown, Message::Shown(Some(id)) if id == step.id));
    let rest = chosen(pressed(&coloring, &clip, "Cambiar todo lo demás"));
    assert!(rest[0].tone.is_some_and(|tone| tone.inverted));
    coloring.unfold(Part::Looks);
    assert!(matches!(pressed(&coloring, &clip, "Mío"), Message::Use(_)));
    coloring.unfold(Part::Match);
    let still = pressed(&coloring, &clip, "Imagen: Tarde");
    assert!(matches!(still, Message::Match(ColorSourceDto::Still(name)) if name == "Tarde"));
    coloring.unfold(Part::Compare);
    let before = pressed(&coloring, &clip, "Antes y después");
    let Message::Compare(Some(compared)) = before else {
        panic!("expected a comparison, got {before:?}");
    };
    assert_eq!(compared.still, None);
    assert!(coloring.divider(Language::Spanish).is_none());
    coloring.compared = Some(compared);
    assert!(coloring.divider(Language::Spanish).is_some());
    let off = pressed(&coloring, &clip, "Antes y después");
    assert!(matches!(off, Message::Compare(None)));
}

#[test]
fn a_wheel_and_a_slider_change_the_draft_before_they_are_kept() {
    let step = ColorStepDto::default();
    let clip = graded(vec![step.clone()]);
    let mut coloring = Coloring {
        opened: Some(step.id),
        ..Coloring::default()
    };
    let moved = ColorStepDto {
        exposure: 1.5,
        ..step
    };
    coloring.draft = Some(vec![moved]);
    let shown = Column::with_children(coloring.panel(&clip, &|_| true, Language::Spanish));
    let size = iced::Size::new(420.0, 2600.0);
    let mut screen = Simulator::with_size(iced::Settings::default(), size, shown);
    assert!(screen.find("1.50").is_ok());
}
