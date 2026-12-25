use iced::theme::Palette;
use iced::widget::{button, container};
use iced::{Border, Color, Shadow, Theme, Vector};

pub(crate) const BACKGROUND: Color = Color::from_rgb8(22, 23, 27);
pub(crate) const PANEL: Color = Color::from_rgb8(30, 32, 37);
pub(crate) const RAISED: Color = Color::from_rgb8(42, 45, 52);
pub(crate) const LINE: Color = Color::from_rgb8(54, 57, 66);
pub(crate) const TEXT: Color = Color::from_rgb8(226, 228, 233);
pub(crate) const MUTED: Color = Color::from_rgb8(150, 155, 166);
pub(crate) const ACCENT: Color = Color::from_rgb8(92, 141, 255);
pub(crate) const GOOD: Color = Color::from_rgb8(74, 178, 120);
pub(crate) const PLAYHEAD: Color = Color::from_rgb8(255, 92, 92);
pub(crate) const VIDEO: Color = Color::from_rgb8(48, 86, 143);
pub(crate) const AUDIO: Color = Color::from_rgb8(38, 104, 84);
pub(crate) const TITLE: Color = Color::from_rgb8(124, 76, 146);
pub(crate) const CAPTION: Color = Color::from_rgb8(150, 104, 40);

pub(crate) fn theme() -> Theme {
    Theme::custom(
        "Editor",
        Palette {
            background: BACKGROUND,
            text: TEXT,
            primary: ACCENT,
            success: GOOD,
            warning: Color::from_rgb8(228, 172, 70),
            danger: PLAYHEAD,
        },
    )
}

pub(crate) fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(PANEL.into()),
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..container::Style::default()
    }
}

pub(crate) fn shade(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::BLACK.scale_alpha(0.6).into()),
        ..container::Style::default()
    }
}

pub(crate) fn notice(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(92, 38, 42).into()),
        text_color: Some(Color::WHITE),
        border: Border {
            radius: 6.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub(crate) fn menu(_: &Theme) -> container::Style {
    container::Style {
        background: Some(RAISED.into()),
        border: Border {
            color: LINE,
            width: 1.0,
            radius: 7.0.into(),
        },
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.5),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..container::Style::default()
    }
}

pub(crate) fn entry(_: &Theme, status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: hovered.then(|| ACCENT.into()),
        text_color: match status {
            button::Status::Disabled => MUTED.scale_alpha(0.6),
            _ if hovered => Color::WHITE,
            _ => TEXT,
        },
        border: Border {
            radius: 4.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub(crate) fn quiet(_: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => LINE,
        _ => RAISED,
    };
    let faded = matches!(status, button::Status::Disabled);
    button::Style {
        background: Some(background.into()),
        text_color: if faded { MUTED } else { TEXT },
        border: Border {
            radius: 5.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub(crate) fn chosen(theme: &Theme, status: button::Status) -> button::Style {
    if matches!(status, button::Status::Disabled) {
        return quiet(theme, status);
    }
    button::Style {
        background: Some(ACCENT.into()),
        text_color: Color::WHITE,
        ..quiet(theme, status)
    }
}

pub(crate) fn toggle(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active { chosen } else { quiet }
}

pub(crate) fn swatch([red, green, blue]: [u8; 3]) -> button::Style {
    let brightness = u32::from(red) * 3 + u32::from(green) * 6 + u32::from(blue);
    button::Style {
        background: Some(Color::from_rgb8(red, green, blue).into()),
        text_color: if brightness > 1300 {
            Color::BLACK
        } else {
            Color::WHITE
        },
        border: Border {
            color: MUTED,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..button::Style::default()
    }
}
