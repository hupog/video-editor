use contracts::ThemeDto;
use iced::theme::Palette;
use iced::widget::{button, container, text};
use iced::{Border, Color, Shadow, Theme, Vector};

pub(crate) struct Colors {
    pub(crate) background: Color,
    pub(crate) panel: Color,
    pub(crate) raised: Color,
    pub(crate) line: Color,
    pub(crate) lane: Color,
    pub(crate) text: Color,
    pub(crate) muted: Color,
    pub(crate) accent: Color,
    pub(crate) highlight: Color,
    pub(crate) good: Color,
    pub(crate) warning: Color,
    pub(crate) danger: Color,
    pub(crate) video: Color,
    pub(crate) audio: Color,
    pub(crate) title: Color,
    pub(crate) caption: Color,
    pub(crate) alert: Color,
}

const DARK: Colors = Colors {
    background: Color::from_rgb8(22, 23, 27),
    panel: Color::from_rgb8(30, 32, 37),
    raised: Color::from_rgb8(42, 45, 52),
    line: Color::from_rgb8(54, 57, 66),
    lane: Color::from_rgb8(27, 28, 33),
    text: Color::from_rgb8(226, 228, 233),
    muted: Color::from_rgb8(163, 168, 179),
    accent: Color::from_rgb8(52, 104, 224),
    highlight: Color::from_rgb8(122, 162, 255),
    good: Color::from_rgb8(74, 178, 120),
    warning: Color::from_rgb8(228, 172, 70),
    danger: Color::from_rgb8(255, 110, 110),
    video: Color::from_rgb8(48, 86, 143),
    audio: Color::from_rgb8(38, 104, 84),
    title: Color::from_rgb8(124, 76, 146),
    caption: Color::from_rgb8(140, 94, 32),
    alert: Color::from_rgb8(92, 38, 42),
};

const LIGHT: Colors = Colors {
    background: Color::from_rgb8(232, 234, 239),
    panel: Color::from_rgb8(250, 250, 252),
    raised: Color::from_rgb8(226, 229, 235),
    line: Color::from_rgb8(200, 204, 213),
    lane: Color::from_rgb8(218, 221, 228),
    text: Color::from_rgb8(28, 30, 36),
    muted: Color::from_rgb8(82, 87, 99),
    accent: Color::from_rgb8(41, 88, 204),
    highlight: Color::from_rgb8(35, 78, 190),
    good: Color::from_rgb8(20, 108, 62),
    warning: Color::from_rgb8(135, 85, 0),
    danger: Color::from_rgb8(180, 28, 34),
    video: Color::from_rgb8(48, 86, 143),
    audio: Color::from_rgb8(38, 104, 84),
    title: Color::from_rgb8(124, 76, 146),
    caption: Color::from_rgb8(140, 94, 32),
    alert: Color::from_rgb8(150, 36, 42),
};

pub(crate) fn colors(theme: &Theme) -> &'static Colors {
    if theme.extended_palette().is_dark {
        &DARK
    } else {
        &LIGHT
    }
}

pub(crate) fn theme(chosen: ThemeDto) -> Theme {
    let colors = match chosen {
        ThemeDto::Dark => &DARK,
        ThemeDto::Light => &LIGHT,
    };
    Theme::custom(
        "Editor",
        Palette {
            background: colors.background,
            text: colors.text,
            primary: colors.highlight,
            success: colors.good,
            warning: colors.warning,
            danger: colors.danger,
        },
    )
}

pub(crate) fn muted(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(colors(theme).muted),
    }
}

pub(crate) fn danger(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(colors(theme).danger),
    }
}

pub(crate) fn panel(theme: &Theme) -> container::Style {
    let colors = colors(theme);
    container::Style {
        background: Some(colors.panel.into()),
        border: Border {
            color: colors.line,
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

pub(crate) fn notice(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(colors(theme).alert.into()),
        text_color: Some(Color::WHITE),
        border: Border {
            radius: 6.0.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub(crate) fn menu(theme: &Theme) -> container::Style {
    let colors = colors(theme);
    container::Style {
        background: Some(colors.raised.into()),
        border: Border {
            color: colors.line,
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

pub(crate) fn entry(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: hovered.then(|| colors.accent.into()),
        text_color: match status {
            button::Status::Disabled => colors.muted.scale_alpha(0.6),
            _ if hovered => Color::WHITE,
            _ => colors.text,
        },
        border: Border {
            radius: 4.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub(crate) fn quiet(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    let background = match status {
        button::Status::Hovered | button::Status::Pressed => colors.line,
        _ => colors.raised,
    };
    let faded = matches!(status, button::Status::Disabled);
    button::Style {
        background: Some(background.into()),
        text_color: if faded { colors.muted } else { colors.text },
        border: Border {
            radius: 5.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

pub(crate) fn chosen(theme: &Theme, status: button::Status) -> button::Style {
    let colors = colors(theme);
    if matches!(status, button::Status::Disabled) {
        return quiet(theme, status);
    }
    button::Style {
        background: Some(colors.accent.into()),
        text_color: Color::WHITE,
        ..quiet(theme, status)
    }
}

pub(crate) fn ring(theme: &Theme) -> [Color; 2] {
    let colors = colors(theme);
    [colors.text, colors.background]
}

pub(crate) fn toggle(active: bool) -> fn(&Theme, button::Status) -> button::Style {
    if active { chosen } else { quiet }
}

pub(crate) fn sample([red, green, blue]: [u8; 3]) -> impl Fn(&Theme) -> container::Style {
    move |theme| container::Style {
        background: Some(Color::from_rgb8(red, green, blue).into()),
        ..panel(theme)
    }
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
            color: Color::from_rgb8(150, 155, 166),
            width: 1.0,
            radius: 4.0.into(),
        },
        ..button::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(first: Color, second: Color) -> f32 {
        let (first, second) = (
            first.relative_luminance() + 0.05,
            second.relative_luminance() + 0.05,
        );
        (first / second).max(second / first)
    }

    #[test]
    fn every_text_is_readable_on_its_background() {
        for theme in [ThemeDto::Dark, ThemeDto::Light].map(theme) {
            let colors = colors(&theme);
            let written = [
                colors.text,
                colors.muted,
                colors.highlight,
                colors.good,
                colors.warning,
                colors.danger,
            ];
            for color in written {
                for behind in [colors.panel, colors.background] {
                    assert!(contrast(color, behind) >= 4.5, "{color:?} on {behind:?}");
                }
            }
            for behind in [colors.raised, colors.line] {
                assert!(contrast(colors.text, behind) >= 4.5, "{behind:?}");
            }
            assert!(contrast(colors.muted, colors.raised) >= 4.5);
            let filled = [
                colors.accent,
                colors.video,
                colors.audio,
                colors.title,
                colors.caption,
                colors.alert,
            ];
            for behind in filled {
                assert!(contrast(Color::WHITE, behind) >= 4.5, "{behind:?}");
            }
        }
    }

    #[test]
    fn the_focus_ring_stands_out_on_every_background() {
        for theme in [ThemeDto::Dark, ThemeDto::Light].map(theme) {
            let colors = colors(&theme);
            let [outer, inner] = ring(&theme);
            assert!(contrast(outer, inner) >= 3.0);
            for behind in [colors.panel, colors.background, colors.raised, colors.line] {
                assert!(contrast(outer, behind) >= 3.0, "{behind:?}");
            }
            let filled = [colors.accent, colors.video, colors.audio, colors.alert];
            let swatches = [[255; 3], [0; 3], [255, 220, 60], [90, 200, 250]]
                .map(|[red, green, blue]| Color::from_rgb8(red, green, blue));
            for behind in filled.into_iter().chain(swatches) {
                let best = contrast(outer, behind).max(contrast(inner, behind));
                assert!(best >= 3.0, "{behind:?}");
            }
        }
    }
}
