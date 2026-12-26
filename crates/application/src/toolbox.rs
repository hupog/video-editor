use crate::assistant::{limited, profile_text};
use crate::drafting::spec;
use crate::mapping;
use contracts::{
    Level, PickedByDto, ServiceError, StartSetDto, ToolOption, ToolViewDto, option, options,
};
use domain::{AiProvider, CancelFlag, ChatMessage, ChatRequest, EditorialProfile};
use schemars::JsonSchema;
use serde::Deserialize;
use std::time::Duration;

const TOOL: &str = "choose_options";
const LONGEST_REASON: usize = 160;
const TIME_LIMIT: Duration = Duration::from_secs(45);

const SYSTEM: &str = "\
You prepare the screen of a video editor for one project. Choose the smallest set of editing options that fits: basic for a simple or family video, social for videos for the internet, cinema for films. Then add only the few extra options outside that set that this request clearly needs; usually none. \
Every other option stays one click away. Answer only by calling the tool.";

const CINEMA: &[&str] = &[
    "cine",
    "cortometraje",
    "pelicula",
    "película",
    "documental",
    "documentary",
    "trailer",
    "tráiler",
    "videoclip",
    "movie",
];

const SOCIAL: &[&str] = &[
    "tiktok",
    "youtube",
    "youtuber",
    "reel",
    "instagram",
    "short",
    "vlog",
    "podcast",
    "stories",
    "redes",
    "social",
    "viral",
];

const NEEDS: &[(&[&str], &[&str])] = &[
    (&["croma", "chroma", "greenscreen"], &["effect.chroma"]),
    (&["subtit", "subtít", "caption"], &["title.caption-style"]),
    (
        &["pixel", "anonim", "anonym"],
        &["effect.pixelate", "effect.mask-face"],
    ),
    (&["ruido", "noise"], &["sound.clean-voice"]),
    (&["música", "musica", "music"], &["sound.duck"]),
    (&["ritmo", "beat"], &["edit.cut-on-beat"]),
    (
        &["silencio", "muletilla", "silence", "filler"],
        &["edit.remove-pauses"],
    ),
    (&["marca", "logo", "brand"], &["timeline.brand"]),
    (&["etalon", "grading"], &["color.wheels", "color.lut"]),
    (
        &["efecto", "effect"],
        &["effect.blur", "effect.glow", "effect.presets"],
    ),
    (
        &["transici", "transition"],
        &[
            "transition.push-left",
            "transition.wipe-left",
            "transition.zoom",
        ],
    ),
    (
        &["desenfo", "difumin", "blur"],
        &["effect.blur", "effect.background-fill"],
    ),
    (&["resplandor", "glow", "neón", "neon"], &["effect.glow"]),
    (&["glitch"], &["effect.glitch", "transition.glitch"]),
    (
        &["grano", "grain", "retro", "vintage"],
        &["effect.grain", "effect.light-leak"],
    ),
    (
        &["tembl", "sacud", "shak"],
        &["effect.shake", "effect.move-jolt"],
    ),
    (
        &["zoom"],
        &[
            "effect.move-zoom-in",
            "effect.move-punch-in",
            "transition.zoom",
        ],
    ),
    (&["destell", "flash"], &["effect.flash", "transition.flash"]),
    (&["espejo", "mirror"], &["effect.mirror"]),
    (&["sombra", "shadow"], &["effect.shadow"]),
    (&["borde"], &["effect.border", "effect.rounded-corners"]),
    (
        &["pegatin", "sticker"],
        &["title.sticker", "effect.outline", "effect.shadow"],
    ),
    (&["contorn", "outlin"], &["effect.outline", "title.outline"]),
    (&["fusión", "fusion", "blend"], &["effect.blend"]),
    (
        &[
            "srt",
            "vtt",
            "webvtt",
            "archiv subt",
            "ficher subt",
            "import subt",
            "export subt",
            "file subt",
            "file capt",
            "import capt",
            "export capt",
        ],
        &["title.import-subtitles", "export.subtitles"],
    ),
    (&["crédito", "credito", "credits"], &["title.credits"]),
    (
        &["rótulo", "rotulo", "lower third", "nombre cargo"],
        &["title.lower-third"],
    ),
    (
        &["emoji", "emotic", "títul anim", "titul anim", "title anim"],
        &["title.motion"],
    ),
    (
        &[
            "formas", "shape", "flecha", "arrow", "rectáng", "rectang", "círculo", "circulo",
            "circle", "elips", "ellips",
        ],
        &["title.shape"],
    ),
    (
        &[
            "contador",
            "countdown",
            "counter",
            "cuenta atrás",
            "cuenta atras",
        ],
        &["title.counter"],
    ),
    (&["barra progres", "progress bar"], &["title.progress-bar"]),
];

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Set {
    Basic,
    Social,
    Cinema,
    All,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct ChooseOptions {
    set: Set,
    #[schemars(description = "Ids of options outside the set that this video needs.")]
    #[serde(default)]
    extra: Vec<String>,
    #[schemars(
        description = "Why, for the person: at most 12 plain words in the language of the request, without ids."
    )]
    reason: String,
}

fn mentions(text: &str, stems: &[&str]) -> bool {
    let text = text.to_lowercase();
    let has = |stem: &str| {
        text.split(|letter: char| !letter.is_alphanumeric())
            .any(|word| word.starts_with(stem))
    };
    stems.iter().any(|stem| stem.split(' ').all(has))
}

fn start_for(text: &str) -> Option<StartSetDto> {
    if mentions(text, CINEMA) {
        Some(StartSetDto::Cinema)
    } else if mentions(text, SOCIAL) {
        Some(StartSetDto::Social)
    } else {
        None
    }
}

fn add<'a>(view: &mut ToolViewDto, ids: impl IntoIterator<Item = &'a str>) {
    let missing = ids
        .into_iter()
        .filter_map(option)
        .filter(|option| !view.start.includes(option))
        .map(|option| option.id.to_owned());
    view.shown = missing.collect();
}

pub(crate) fn by_rule(request: &str, profile: Option<&EditorialProfile>) -> ToolViewDto {
    let start = start_for(request)
        .or_else(|| start_for(&profile_text(profile)))
        .unwrap_or_default();
    let mut view = ToolViewDto::of(start, PickedByDto::Rule);
    let needed = NEEDS
        .iter()
        .filter(|(stems, _)| mentions(request, stems))
        .flat_map(|(_, ids)| ids.iter().copied());
    add(&mut view, needed);
    view
}

fn listed(level: Level) -> String {
    let name = |option: &ToolOption| format!("{} ({})", option.id, option.name.english);
    let own = options().filter(|option| option.level == level);
    own.map(name).collect::<Vec<_>>().join(", ")
}

fn message(request: &str, profile: Option<&EditorialProfile>) -> String {
    format!(
        "{}<request>\n{}\n</request>\n\nEvery set has the basic options: cut, move, delete, captions, titles, volume, light and speed.\nIn social and cinema: {}.\nOnly in social: {}.\nOnly in cinema: {}.",
        profile_text(profile),
        request.trim(),
        listed(Level::Shared),
        listed(Level::Creator),
        listed(Level::Cinema),
    )
}

fn chosen(answer: &ChooseOptions) -> ToolViewDto {
    let start = match answer.set {
        Set::Basic => StartSetDto::Basic,
        Set::Social => StartSetDto::Social,
        Set::Cinema => StartSetDto::Cinema,
        Set::All => StartSetDto::All,
    };
    let mut view = ToolViewDto::of(start, PickedByDto::Assistant);
    add(&mut view, answer.extra.iter().map(String::as_str));
    let reason: Vec<_> = answer.reason.split_whitespace().collect();
    view.reason = reason.join(" ").chars().take(LONGEST_REASON).collect();
    view
}

pub(crate) async fn by_assistant(
    provider: &dyn AiProvider,
    request: &str,
    profile: Option<&EditorialProfile>,
    cancel: &CancelFlag,
) -> Result<ToolViewDto, ServiceError> {
    let description = "Chooses the editing options that the person sees for this video.";
    let asked = ChatRequest {
        system: SYSTEM.into(),
        tools: vec![spec::<ChooseOptions>(TOOL, description)],
        messages: vec![ChatMessage::User(message(request, profile))],
    };
    let answer = limited(cancel, async {
        tokio::time::timeout(TIME_LIMIT, provider.converse(&asked))
            .await
            .map_err(|_| ServiceError::Timeout)?
            .map_err(|error| mapping::provider(&error))
    })
    .await?;
    answer
        .calls
        .into_iter()
        .find(|call| call.name == TOOL)
        .and_then(|call| serde_json::from_value(call.input).ok())
        .map(|answer| chosen(&answer))
        .ok_or_else(|| ServiceError::AssistantFailed {
            reason: "no options were chosen".into(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(context: &str) -> EditorialProfile {
        EditorialProfile {
            contexts: vec![context.into()],
            ..EditorialProfile::default()
        }
    }

    #[test]
    fn the_rule_follows_the_request_and_then_the_profile() {
        let start = |request, context| by_rule(request, Some(&profile(context))).start;
        assert_eq!(start("Un tráiler de cine", "TikTok"), StartSetDto::Cinema);
        assert_eq!(start("Un anuncio", "Instagram"), StartSetDto::Social);
        assert_eq!(start("Un vídeo corto", "Web"), StartSetDto::Basic);
        assert_eq!(start("A medicine leaflet", "Web"), StartSetDto::Basic);
        assert_eq!(by_rule("", None).start, StartSetDto::Basic);
    }

    #[test]
    fn the_rule_adds_what_the_request_names() {
        let view = by_rule("Saludo sobre croma, sin ruido", None);
        assert!(view.shows("effect.chroma") && view.shows("sound.clean-voice"));
        assert!(!view.shows("effect.mask"));
        let view = by_rule("Con efecto glitch y transiciones", None);
        for id in ["effect.glitch", "effect.glow", "transition.wipe-left"] {
            assert!(view.shows(id), "{id}");
        }
        let named = NEEDS.iter().flat_map(|(_, ids)| *ids);
        for id in named {
            assert!(option(id).is_some(), "{id}");
        }
    }

    #[test]
    fn the_rule_knows_subtitle_files_credits_name_labels_emoji_and_shapes() {
        let cases: &[(&str, &[&str])] = &[
            (
                "Quiero los subtítulos en un archivo aparte",
                &["export.subtitles", "title.import-subtitles"],
            ),
            ("Give me an SRT too", &["export.subtitles"]),
            ("Con créditos al final", &["title.credits"]),
            ("Un rótulo con mi nombre", &["title.lower-third"]),
            ("Add a lower third for Ana", &["title.lower-third"]),
            ("Pon emojis", &["title.add", "title.motion"]),
            ("Señala el botón con una flecha", &["title.shape"]),
            ("Draw some shapes", &["title.shape"]),
            ("Una cuenta atrás", &["title.counter"]),
            ("With a progress bar", &["title.progress-bar"]),
        ];
        for (request, ids) in cases {
            let view = by_rule(request, None);
            for id in *ids {
                assert!(view.shows(id), "{request}: {id}");
            }
        }
        let plain = by_rule("Subtítulos en formato vertical y baja la música", None);
        for id in ["export.subtitles", "title.shape", "title.lower-third"] {
            assert!(!plain.shows(id), "{id}");
        }
    }

    #[test]
    fn unknown_or_repeated_options_and_long_reasons_are_dropped() {
        let view = chosen(&ChooseOptions {
            set: Set::Social,
            extra: ["color.lut", "clip.disable", "edit.split", "made.up"]
                .map(String::from)
                .into(),
            reason: format!("Porque\nsí {}", "a".repeat(500)),
        });
        assert_eq!(view.shown, ["color.lut".to_owned()].into());
        assert!(view.reason.starts_with("Porque sí a"));
        assert_eq!(view.reason.chars().count(), LONGEST_REASON);
    }
}
