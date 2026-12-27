use super::*;
use crate::fingerprint::CaptionUse;
use crate::ids::StyleId;
use crate::time::TimeCode;
use crate::timeline::TransitionKind;

fn example(name: &str, brief: &str, spoken: &str) -> Example {
    Example {
        id: ExampleId::generate(),
        name: name.into(),
        project: None,
        brief: brief.into(),
        profile: EditorialProfile::default(),
        spoken: spoken.into(),
        fingerprint: Fingerprint::of_video(TimeCode::from_millis(10_000), &[], None),
        rating: None,
    }
}

fn about(content: &str, tone: &str) -> EditorialProfile {
    EditorialProfile {
        content_types: vec![content.into()],
        tones: vec![tone.into()],
        ..EditorialProfile::default()
    }
}

fn names(found: &[&Example]) -> Vec<String> {
    found.iter().map(|example| example.name.clone()).collect()
}

fn library() -> Vec<Example> {
    vec![
        example(
            "recipe",
            "Una receta rápida de tortilla para la cena",
            "Batimos los huevos y los echamos a la sartén",
        ),
        example(
            "invoices",
            "Testimonio de una clienta sobre la facturación electrónica",
            "Desde que facturamos con el programa cerramos el mes en un día",
        ),
        example(
            "gym",
            "Anuncio del gimnasio con la oferta de enero",
            "Ven a entrenar y paga la mitad",
        ),
        example("video.mp4", "", "El cierre contable ya no es una pesadilla"),
    ]
}

#[test]
fn a_liked_work_goes_first_and_a_disliked_one_is_not_used() {
    let mut library = library();
    library.push(example("other", "receta de tortilla para la cena", ""));
    let find = |library: &[Example]| {
        let request = "receta de tortilla para la cena";
        names(&closest(library, request, &EditorialProfile::default(), 3))
    };
    assert_eq!(find(&library), ["other", "recipe"]);
    library[0].rating = Some(Rating::Liked);
    assert_eq!(find(&library), ["recipe", "other"]);
    library[0].rating = Some(Rating::Disliked);
    assert_eq!(find(&library), ["other"]);
}

#[test]
fn the_request_finds_works_about_the_same_subject() {
    let library = library();
    let find = |request| names(&closest(&library, request, &EditorialProfile::default(), 2));
    assert_eq!(
        find("Un reel con lo que dice un cliente de sus facturas electronicas")[0],
        "invoices"
    );
    assert_eq!(find("quiero un vídeo de recetas de tortillas"), ["recipe"]);
    assert_eq!(find("promoción de gimnasios"), ["gym"]);
    assert_eq!(find("cierre contable sin pesadillas")[0], "video.mp4");
}

#[test]
fn unrelated_works_are_not_offered() {
    let library = library();
    let found = closest(
        &library,
        "Quiero un vídeo para la boda",
        &EditorialProfile::default(),
        3,
    );
    assert_eq!(names(&found), Vec::<String>::new());
}

#[test]
fn the_profile_decides_between_equal_subjects_and_the_limit_is_kept() {
    let brief = "Presentar la nueva cafetera";
    let mut library = vec![
        example("formal", brief, ""),
        example("fun", brief, ""),
        example("other", brief, ""),
    ];
    library[0].profile = about("Demo de producto", "Formal");
    library[1].profile = about("demo de producto", "divertido");
    let found = closest(&library, brief, &about("Demo de producto", "Divertido"), 2);
    assert_eq!(names(&found), ["fun", "formal"]);
}

#[test]
fn a_chosen_example_replaces_the_habits_it_can_measure() {
    let spelling = Habit::Spelling {
        heard: "Lauraa".into(),
        written: "Laura".into(),
    };
    let habits = vec![
        Habit::CaptionStyle(StyleId::new("block")),
        Habit::Transition(TransitionKind::SlideLeft),
        Habit::NoTitles,
        spelling.clone(),
    ];
    let mut video = Fingerprint::of_video(TimeCode::from_millis(10_000), &[], None);
    assert_eq!(resembling(habits.clone(), &video), habits);
    video.shots = 4;
    video.captions = Some(CaptionUse {
        style: Some(StyleId::new("karaoke")),
        per_minute: 20.0,
        words_each: 4.0,
    });
    video.transitions = Some(vec![(TransitionKind::Dissolve, 2)]);
    video.titles = Some(3);
    let karaoke = Habit::CaptionStyle(StyleId::new("karaoke"));
    let dissolve = Habit::Transition(TransitionKind::Dissolve);
    assert_eq!(
        resembling(habits.clone(), &video),
        [spelling.clone(), karaoke, dissolve]
    );
    video.captions = Some(CaptionUse {
        style: None,
        per_minute: 0.0,
        words_each: 0.0,
    });
    video.transitions = Some(vec![(TransitionKind::Dissolve, 1)]);
    video.titles = Some(0);
    assert_eq!(
        resembling(habits, &video),
        [spelling, Habit::NoCaptions, Habit::NoTitles]
    );
}
