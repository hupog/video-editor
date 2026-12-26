use super::*;
use crate::toolbox::Visible;
use contracts::{BrandKitDto, CaptionLook, TrackType};
use iced_test::Simulator;
use std::sync::Arc;

fn inspected(kind: ClipKind, graphic: GraphicDto) -> Inspected {
    let mut timeline = crate::nested::tests::nested_timeline();
    let track = match kind {
        ClipKind::Caption { .. } => TrackType::Caption,
        _ => TrackType::Video,
    };
    let clip = &mut timeline.tracks[0].clips[0];
    clip.kind = kind;
    clip.graphic = graphic;
    let clip = clip.clone();
    Inspected::new(track, &clip, &timeline).with_kit(Arc::new(BrandKitDto::default()))
}

fn title() -> ClipKind {
    ClipKind::Title {
        text: "Hola".into(),
    }
}

fn pressed(inspected: &Inspected, label: &str) -> TimelineCommandDto {
    let size = iced::Size::new(420.0, 3200.0);
    let view = inspected.view(Language::Spanish, 0, None, Box::leak(Box::default()));
    let mut screen: Simulator<'_, Message> =
        Simulator::with_size(iced::Settings::default(), size, view);
    screen.click(label).unwrap();
    match screen.into_messages().next() {
        Some(Message::Edit(command)) => command,
        other => panic!("{label} sent {other:?}"),
    }
}

fn design(command: &TimelineCommandDto) -> &TextStyleDto {
    match command {
        TimelineCommandDto::SetGraphic { graphic, .. } => graphic.design.as_deref().unwrap(),
        other => panic!("{other:?} does not change one text"),
    }
}

#[test]
fn a_text_gets_its_own_design_and_then_only_it_changes() {
    let shared = inspected(title(), GraphicDto::default());
    assert!(matches!(
        pressed(&shared, "Sombra"),
        TimelineCommandDto::SetTextStyle { style } if style.shadow.is_some()
    ));
    let own = pressed(&shared, "Propio");
    assert_eq!(design(&own), &shared.text_style);
    let TimelineCommandDto::SetGraphic { graphic, .. } = own else {
        panic!("a title must get its own design");
    };
    let alone = inspected(title(), graphic);
    let boxed = pressed(&alone, "Fondo detrás del texto");
    assert!(design(&boxed).background.is_some());
    let back = pressed(&alone, "El del vídeo");
    assert!(matches!(
        back,
        TimelineCommandDto::SetGraphic { graphic, .. } if graphic.design.is_none()
    ));
}

#[test]
fn a_slider_changes_the_design_of_its_text() {
    let own = GraphicDto {
        design: Some(Box::default()),
        ..GraphicDto::default()
    };
    let mut alone = inspected(title(), own);
    let spacing = Property::Drawn(Amount::LineSpacing);
    alone.set(spacing, 150.0);
    let command = alone.command(spacing, 0).unwrap();
    assert!((design(&command).line_spacing - 1.5).abs() < 1e-6);
}

#[test]
fn captions_move_all_together_and_a_shape_has_no_letters_to_write() {
    let caption = ClipKind::Caption {
        text: "Hola a todos".into(),
        style: CaptionLook::Block,
    };
    let captions = inspected(caption, GraphicDto::default());
    let command = pressed(&captions, "Máquina de escribir");
    assert!(matches!(
        command,
        TimelineCommandDto::SetMotion {
            whole_track: true,
            entrance: Some(_),
            exit: None,
            ..
        }
    ));
    let limit = pressed(&captions, "Limitar las letras por línea");
    assert!(matches!(
        limit,
        TimelineCommandDto::FitCaptions {
            line_letters: Some(30),
            lines: 2
        }
    ));
    let arrow = ClipKind::Shape {
        shape: ShapeDto::new(ShapeKindDto::Arrow),
    };
    let arrow = inspected(arrow, GraphicDto::default());
    let view = arrow.view(Language::Spanish, 0, None, Box::leak(Box::default()));
    let size = iced::Size::new(420.0, 3200.0);
    let mut screen: Simulator<'_, Message> =
        Simulator::with_size(iced::Settings::default(), size, view);
    assert!(screen.find("Rebote").is_ok() && screen.find("Máscara").is_ok());
    assert!(screen.find("Máquina de escribir").is_err());
}

#[test]
fn a_shape_changes_its_kind_and_loses_its_fill() {
    let shape = ShapeDto::new(ShapeKindDto::Rectangle);
    let kind = ClipKind::Shape { shape };
    let rectangle = inspected(kind, GraphicDto::default());
    assert!(matches!(
        pressed(&rectangle, "Elipse"),
        TimelineCommandDto::SetShape { shape: own, .. }
            if own.kind == ShapeKindDto::Ellipse && own.fill == shape.fill
    ));
    assert!(matches!(
        pressed(&rectangle, "Relleno"),
        TimelineCommandDto::SetShape { shape: own, .. } if own.fill.is_none()
    ));
}

#[test]
fn enter_saves_a_title_and_shift_enter_adds_a_line() {
    use iced::keyboard::{Modifiers, key::Named};
    let mut inspected = inspected(title(), GraphicDto::default());
    inspected.show_only(Visible::default());
    inspected.write(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
    inspected.write(text_editor::Action::Edit(text_editor::Edit::Enter));
    inspected.write(text_editor::Action::Edit(text_editor::Edit::Insert('!')));
    assert_eq!(inspected.text.as_deref(), Some("Hola\n!"));
    let sent = |modifiers: Modifiers| {
        let size = iced::Size::new(420.0, 3200.0);
        let view = inspected.view(Language::Spanish, 0, None, Box::leak(Box::default()));
        let mut screen: Simulator<'_, Message> =
            Simulator::with_size(iced::Settings::default(), size, view);
        screen.point_at(iced::Point::new(60.0, 60.0));
        let _ = screen.simulate(iced_test::simulator::click());
        let press = iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: Named::Enter.into(),
            modified_key: Named::Enter.into(),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Enter),
            location: iced::keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        });
        let _ = screen.simulate([
            iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)),
            press,
        ]);
        screen.into_messages().last()
    };
    assert!(matches!(
        sent(Modifiers::empty()),
        Some(Message::TextAccepted)
    ));
    assert!(matches!(
        sent(Modifiers::SHIFT),
        Some(Message::TextEdited(text_editor::Action::Edit(
            text_editor::Edit::Enter
        )))
    ));
}
