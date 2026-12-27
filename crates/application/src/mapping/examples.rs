use super::caption_look;
use crate::effects::transition_style;
use contracts::{CaptionUseDto, ExampleDto};
use domain::Example;

pub(crate) fn example(example: &Example) -> ExampleDto {
    let style = &example.fingerprint;
    let joined = |found: &Vec<_>| {
        let named = found.iter();
        named
            .map(|(kind, times)| (transition_style(*kind), *times))
            .collect()
    };
    ExampleDto {
        id: *example.id.as_uuid(),
        name: example.name.clone(),
        brief: example.brief.clone(),
        is_project: example.project.is_some(),
        seconds: style.duration.as_seconds(),
        shots: style.shots,
        shot_seconds: style.average_shot().as_seconds(),
        cuts_per_minute: style.cuts_per_minute(),
        captions: style.captions.as_ref().map(|captions| CaptionUseDto {
            look: captions.style.as_ref().map(caption_look),
            per_minute: captions.per_minute,
        }),
        titles: style.titles,
        transitions: style.transitions.as_ref().map(joined),
        words_per_minute: style.words_per_minute,
        tempo: style.tempo,
        rating: example.rating.map(super::posts::rating),
    }
}
