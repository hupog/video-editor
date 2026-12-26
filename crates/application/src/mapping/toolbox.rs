use contracts::{PickedByDto, StartSetDto, ToolDefaultsDto, ToolViewDto};
use domain::{PickedBy, StartSet, ToolDefaults, ToolView};

pub(crate) fn view(view: ToolView) -> ToolViewDto {
    ToolViewDto {
        start: match view.start {
            StartSet::Basic => StartSetDto::Basic,
            StartSet::Social => StartSetDto::Social,
            StartSet::Cinema => StartSetDto::Cinema,
            StartSet::All => StartSetDto::All,
        },
        shown: view.shown,
        hidden: view.hidden,
        picked: match view.picked {
            PickedBy::Start => PickedByDto::Start,
            PickedBy::User => PickedByDto::User,
            PickedBy::Assistant => PickedByDto::Assistant,
            PickedBy::Rule => PickedByDto::Rule,
        },
        reason: view.reason,
    }
}

const fn start_from(start: StartSetDto) -> StartSet {
    match start {
        StartSetDto::Basic => StartSet::Basic,
        StartSetDto::Social => StartSet::Social,
        StartSetDto::Cinema => StartSet::Cinema,
        StartSetDto::All => StartSet::All,
    }
}

pub(crate) fn view_from(view: ToolViewDto) -> ToolView {
    ToolView {
        start: start_from(view.start),
        shown: view.shown,
        hidden: view.hidden,
        picked: match view.picked {
            PickedByDto::Start => PickedBy::Start,
            PickedByDto::User => PickedBy::User,
            PickedByDto::Assistant => PickedBy::Assistant,
            PickedByDto::Rule => PickedBy::Rule,
        },
        reason: view.reason,
    }
}

pub(crate) fn defaults(defaults: ToolDefaults) -> ToolDefaultsDto {
    let start = ToolView {
        start: defaults.start,
        ..ToolView::default()
    };
    ToolDefaultsDto {
        start: view(start).start,
        own: defaults.own.map(view),
        uses_own: defaults.uses_own,
    }
}

pub(crate) fn defaults_from(defaults: ToolDefaultsDto) -> ToolDefaults {
    ToolDefaults {
        start: start_from(defaults.start),
        own: defaults.own.map(view_from),
        uses_own: defaults.uses_own,
    }
}
