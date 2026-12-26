use super::{Choice, Context, Entry, edit, item, item_if};
use crate::captions;
use crate::texts::Language;
use contracts::{
    ClipDto, ClipKind, ReadyGraphicDto, ShapeDto, ShapeKindDto, TICKS_PER_SECOND,
    TimelineCommandDto,
};

const SHAPE_SECONDS: i64 = 5;

pub(super) fn sticker(language: Language, at: i64) -> Entry {
    let label = language.pick("Añadir pegatina aquí…", "Add sticker here…");
    item(label, "", Choice::Sticker(at)).of("title.sticker")
}

pub(super) fn ready(context: &Context<'_>, at: i64) -> Vec<Entry> {
    let pick =
        |spanish: &'static str, english: &'static str| context.language.pick(spanish, english);
    let end = context.timeline.duration_ticks;
    let place = |graphic, at_ticks| edit(TimelineCommandDto::PlaceGraphic { graphic, at_ticks });
    let count = |from, to| place(ReadyGraphicDto::Counter { from, to }, at);
    vec![
        item(
            pick("Añadir rótulo con nombre aquí", "Add lower third here"),
            "",
            place(
                ReadyGraphicDto::LowerThird {
                    name: pick("Nombre", "Name").into(),
                    role: pick("Cargo", "Role").into(),
                },
                at,
            ),
        )
        .of("title.lower-third"),
        item(
            pick("Añadir cuenta atrás aquí", "Add countdown here"),
            "",
            count(5, 1),
        )
        .of("title.counter"),
        item(
            pick("Añadir contador aquí", "Add counter here"),
            "",
            count(0, 100),
        )
        .of("title.counter"),
        item(
            pick("Añadir créditos al final", "Add credits at the end"),
            "",
            place(
                ReadyGraphicDto::Credits {
                    text: pick(
                        "Dirección\nNombre\n\nCámara\nNombre\n\nGracias por ver el vídeo",
                        "Directed by\nName\n\nCamera\nName\n\nThanks for watching",
                    )
                    .into(),
                },
                end,
            ),
        )
        .of("title.credits"),
        item_if(
            end > 0,
            pick("Añadir barra de progreso", "Add progress bar"),
            "",
            place(ReadyGraphicDto::ProgressBar, 0),
        )
        .of("title.progress-bar"),
    ]
}

pub(super) fn shapes(language: Language, at_ticks: i64) -> [Entry; 4] {
    let kinds = [
        (
            language.pick("Añadir rectángulo aquí", "Add rectangle here"),
            ShapeKindDto::Rectangle,
        ),
        (
            language.pick("Añadir elipse aquí", "Add ellipse here"),
            ShapeKindDto::Ellipse,
        ),
        (
            language.pick("Añadir línea aquí", "Add line here"),
            ShapeKindDto::Line,
        ),
        (
            language.pick("Añadir flecha aquí", "Add arrow here"),
            ShapeKindDto::Arrow,
        ),
    ];
    kinds.map(|(label, kind)| {
        let place = TimelineCommandDto::PlaceShape {
            shape: ShapeDto::new(kind),
            at_ticks,
            duration_ticks: SHAPE_SECONDS * TICKS_PER_SECOND,
        };
        item(label, "", edit(place)).of("title.shape")
    })
}

pub(super) fn on_caption(context: &Context<'_>, clip: &ClipDto, at: i64) -> Vec<Entry> {
    let ClipKind::Caption { text, .. } = &clip.kind else {
        return Vec::new();
    };
    let pick = |spanish, english| context.language.pick(spanish, english);
    let end = clip.start_ticks + clip.duration_ticks;
    let has_next = context.timeline.tracks.iter().any(|track| {
        let mut clips = track.clips.iter();
        clips.any(|own| own.id == clip.id) && track.clips.iter().any(|next| next.start_ticks >= end)
    });
    let split = TimelineCommandDto::SplitCaption {
        clip: clip.id,
        at_ticks: Some(at),
    };
    let entries = [
        item(
            pick("Abrir la lista de subtítulos", "Open the caption list"),
            "",
            Choice::Captions,
        ),
        item_if(
            text.split_whitespace().nth(1).is_some(),
            pick("Dividir entre dos palabras", "Split between two words"),
            "",
            edit(split),
        ),
        item_if(
            has_next,
            pick(
                "Unir con el subtítulo siguiente",
                "Join with the next caption",
            ),
            "",
            edit(TimelineCommandDto::JoinCaption { clip: clip.id }),
        ),
    ];
    std::iter::once(Entry::Separator)
        .chain(entries.map(|entry| entry.of("title.caption-list")))
        .collect()
}

pub(super) fn files(context: &Context<'_>) -> [Entry; 3] {
    let pick = |spanish, english| context.language.pick(spanish, english);
    let has_captions = captions::has_any(context.timeline);
    [
        item(
            pick("Abrir la lista", "Open the list"),
            "",
            Choice::Captions,
        )
        .of("title.caption-list"),
        item(
            pick("Importar SRT o VTT…", "Import SRT or VTT…"),
            "",
            Choice::ImportSubtitles,
        )
        .of("title.import-subtitles"),
        item_if(has_captions, pick("Exportar", "Export"), "", Choice::Export)
            .of("export.subtitles"),
    ]
}
