use crate::fingerprint::Fingerprint;
use crate::habits::Habit;
use crate::ids::{ExampleId, ProjectId};
use crate::project::EditorialProfile;
use crate::publishing::Rating;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const CLOSE_ENOUGH: f64 = 0.05;
const SUBJECT: f64 = 0.7;
const TITLE_WEIGHT: f64 = 3.0;
const LIKED: f64 = 1.5;
const SHORTEST_WORD: usize = 3;
const STEM: usize = 6;
const COMMON: &str = "\
al algo and clip como con cual cuando cuanto cuyo del desde donde dos ella ellos entre era esa ese eso esta \
estan estas este esto estos for fue haber hace hacer hacia hasta hay las les los mas mis mucho muy \
nos our para pero por porque que quien quiero ser sin sobre solo son sus tan that the this todo \
tus una uno unos video videos was want with you your";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Example {
    pub id: ExampleId,
    pub name: String,
    pub project: Option<ProjectId>,
    pub brief: String,
    pub profile: EditorialProfile,
    pub spoken: String,
    pub fingerprint: Fingerprint,
    #[serde(default)]
    pub rating: Option<Rating>,
}

impl Example {
    pub fn is_model(&self) -> bool {
        self.rating != Some(Rating::Disliked)
    }
}

fn plain(letter: char) -> char {
    match letter {
        'á' | 'à' | 'ä' => 'a',
        'é' | 'è' | 'ë' => 'e',
        'í' | 'ì' | 'ï' => 'i',
        'ó' | 'ò' | 'ö' => 'o',
        'ú' | 'ù' | 'ü' => 'u',
        other => other,
    }
}

type Weights = HashMap<String, f64>;

fn add_words(weights: &mut Weights, text: &str, weight: f64) {
    let text: String = text.to_lowercase().chars().map(plain).collect();
    let words = text
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| word.chars().count() >= SHORTEST_WORD)
        .filter(|word| !COMMON.split_whitespace().any(|common| common == *word));
    for word in words {
        *weights
            .entry(word.chars().take(STEM).collect())
            .or_default() += weight;
    }
}

fn described(example: &Example) -> Weights {
    let mut weights = Weights::new();
    add_words(&mut weights, &example.brief, TITLE_WEIGHT);
    add_words(&mut weights, &example.name, TITLE_WEIGHT);
    add_words(&mut weights, &example.spoken, 1.0);
    weights
}

fn weigh_rarity(mut texts: Vec<Weights>) -> Vec<Weights> {
    let mut seen: HashMap<String, u32> = HashMap::new();
    for word in texts.iter().flat_map(HashMap::keys) {
        *seen.entry(word.clone()).or_default() += 1;
    }
    let total = f64::from(u32::try_from(texts.len()).unwrap_or(u32::MAX));
    for (word, weight) in texts.iter_mut().flatten() {
        *weight = weight.ln_1p() * (total / f64::from(seen[word])).ln_1p();
    }
    texts
}

fn likeness(one: &Weights, other: &Weights) -> f64 {
    let length = |weights: &Weights| weights.values().map(|value| value * value).sum::<f64>();
    let shared: f64 = one
        .iter()
        .filter_map(|(word, weight)| Some(weight * other.get(word)?))
        .sum();
    let lengths = (length(one) * length(other)).sqrt();
    if lengths > 0.0 { shared / lengths } else { 0.0 }
}

fn traits(profile: &EditorialProfile) -> HashSet<String> {
    [
        &profile.content_types,
        &profile.audiences,
        &profile.goals,
        &profile.contexts,
        &profile.tones,
    ]
    .into_iter()
    .flatten()
    .map(|value| value.trim().to_lowercase())
    .collect()
}

fn shared_traits(one: &HashSet<String>, other: &HashSet<String>) -> f64 {
    let count = |amount: usize| f64::from(u32::try_from(amount).unwrap_or(u32::MAX));
    count(one.intersection(other).count()) / count(one.union(other).count().max(1))
}

pub fn closest<'a>(
    examples: &'a [Example],
    request: &str,
    profile: &EditorialProfile,
    limit: usize,
) -> Vec<&'a Example> {
    let mut wanted = Weights::new();
    add_words(&mut wanted, request, 1.0);
    let mut texts: Vec<_> = examples.iter().map(described).collect();
    texts.push(wanted);
    let texts = weigh_rarity(texts);
    let Some((wanted, texts)) = texts.split_last() else {
        return Vec::new();
    };
    let own = traits(profile);
    let mut scored: Vec<_> = examples
        .iter()
        .zip(texts)
        .map(|(example, text)| {
            let known = shared_traits(&own, &traits(&example.profile));
            let score = likeness(wanted, text) * SUBJECT + known * (1.0 - SUBJECT);
            (score, example)
        })
        .filter(|(score, example)| *score >= CLOSE_ENOUGH && example.is_model())
        .map(|(score, example)| match example.rating {
            Some(Rating::Liked) => (score * LIKED, example),
            _ => (score, example),
        })
        .collect();
    scored.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, example)| example)
        .collect()
}

pub fn resembling(mut habits: Vec<Habit>, style: &Fingerprint) -> Vec<Habit> {
    habits.retain(|habit| match habit {
        Habit::CaptionStyle(_) | Habit::NoCaptions => style.captions.is_none(),
        Habit::Transition(_) => style.transitions.is_none(),
        Habit::NoTitles => style.titles.is_none(),
        Habit::Spelling { .. } => true,
    });
    if let Some(captions) = &style.captions {
        habits.push(
            captions
                .style
                .clone()
                .map_or(Habit::NoCaptions, Habit::CaptionStyle),
        );
    }
    let usual = style.transitions.as_ref().and_then(|found| found.first());
    if let Some((kind, times)) = usual
        && times * 2 >= style.shots
    {
        habits.push(Habit::Transition(*kind));
    }
    if style.titles == Some(0) {
        habits.push(Habit::NoTitles);
    }
    habits
}

#[cfg(test)]
mod tests;
