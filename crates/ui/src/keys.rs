use crate::source::Mark;
use contracts::PlaceMode;
use iced::keyboard::key::Named;
use iced::keyboard::{Event, Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shortcut {
    PlayPause,
    Pause,
    Play,
    Back,
    Frames(i64),
    PreviousEdit,
    NextEdit,
    Start,
    End,
    Split,
    SplitAll,
    TrimStart,
    TrimEnd,
    Remove,
    RippleRemove,
    Undo,
    Redo,
    Copy,
    Cut,
    Duplicate,
    Dismiss,
    Paste,
    SelectAll,
    Marker,
    SelectTool,
    BladeTool,
    Snapping,
    Disable,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    Mark(Mark),
    Place(PlaceMode),
}

pub(crate) fn shortcut(event: &Event) -> Option<Shortcut> {
    let Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    match key {
        Key::Named(named) => navigation(*named, *modifiers),
        Key::Character(text) if modifiers.command() => with_command(text, *modifiers),
        Key::Character(text) => plain(text, *modifiers),
        Key::Unidentified => None,
    }
}

fn navigation(key: Named, modifiers: Modifiers) -> Option<Shortcut> {
    let step = if modifiers.shift() { 10 } else { 1 };
    Some(match key {
        Named::Space => Shortcut::PlayPause,
        Named::ArrowLeft => Shortcut::Frames(-step),
        Named::ArrowRight => Shortcut::Frames(step),
        Named::ArrowUp => Shortcut::PreviousEdit,
        Named::ArrowDown => Shortcut::NextEdit,
        Named::Escape => Shortcut::Dismiss,
        Named::Home => Shortcut::Start,
        Named::End => Shortcut::End,
        Named::Delete | Named::Backspace if modifiers.shift() => Shortcut::RippleRemove,
        Named::Delete | Named::Backspace => Shortcut::Remove,
        _ => return None,
    })
}

fn with_command(text: &str, modifiers: Modifiers) -> Option<Shortcut> {
    Some(match text.to_lowercase().as_str() {
        "z" if modifiers.shift() => Shortcut::Redo,
        "z" => Shortcut::Undo,
        "y" => Shortcut::Redo,
        "c" => Shortcut::Copy,
        "x" => Shortcut::Cut,
        "d" => Shortcut::Duplicate,
        "v" => Shortcut::Paste,
        "a" => Shortcut::SelectAll,
        "k" if modifiers.shift() => Shortcut::SplitAll,
        "k" => Shortcut::Split,
        _ => return None,
    })
}

fn plain(text: &str, modifiers: Modifiers) -> Option<Shortcut> {
    Some(match text.to_lowercase().as_str() {
        "j" => Shortcut::Back,
        "k" => Shortcut::Pause,
        "l" => Shortcut::Play,
        "q" => Shortcut::TrimStart,
        "w" => Shortcut::TrimEnd,
        "m" => Shortcut::Marker,
        "v" => Shortcut::SelectTool,
        "b" | "c" => Shortcut::BladeTool,
        "s" => Shortcut::Snapping,
        "d" => Shortcut::Disable,
        "z" if modifiers.shift() => Shortcut::ZoomFit,
        "i" => Shortcut::Mark(Mark::In),
        "o" => Shortcut::Mark(Mark::Out),
        "," => Shortcut::Place(PlaceMode::Insert),
        "." => Shortcut::Place(PlaceMode::Overwrite),
        "+" | "=" => Shortcut::ZoomIn,
        "-" => Shortcut::ZoomOut,
        _ => return None,
    })
}
