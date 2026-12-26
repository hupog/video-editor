use super::montage::{Cut, Lane, Medium, Montage, Shown};
use super::{LONGEST_NAME, MOST_CLIPS, MOST_MEDIA, file_name, shortened};
use contracts::LossKindDto;
use domain::{FrameRate, Speed, TimeCode};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::PathBuf;

const MOST_EVENTS: usize = 999;
const FIRST_HOUR: i64 = 3600;
const REEL: usize = 8;

fn whole_rate(rate: FrameRate) -> i64 {
    i64::from(rate.num().div_ceil(rate.den()))
}

fn timecode(frame: i64, rate: FrameRate) -> String {
    let whole = whole_rate(rate);
    let (seconds, frames) = (frame / whole, frame % whole);
    format!(
        "{:02}:{:02}:{:02}:{frames:02}",
        seconds / 3600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn frame_of(text: &str, rate: FrameRate, drops: bool) -> Option<i64> {
    let parts: Option<Vec<i64>> = text
        .split([':', ';', '.'])
        .map(|part| part.parse().ok().filter(|value| (0..100).contains(value)))
        .collect();
    let [hours, minutes, seconds, frames] = parts?[..] else {
        return None;
    };
    let whole = whole_rate(rate);
    if minutes > 59 || seconds > 59 || frames >= whole {
        return None;
    }
    let count = ((hours * 60 + minutes) * 60 + seconds) * whole + frames;
    let is_dropped = (drops || text.contains(';')) && rate.den() == 1001 && whole % 30 == 0;
    let total = hours * 60 + minutes;
    let skipped = if is_dropped {
        whole / 15 * (total - total / 10)
    } else {
        0
    };
    Some(count - skipped)
}

fn reel(name: &str, taken: &[String]) -> String {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let letters = stem.chars().filter(char::is_ascii_alphanumeric);
    let short: String = letters.take(REEL).collect::<String>().to_ascii_uppercase();
    let short = if short.is_empty() {
        "REEL".into()
    } else {
        short
    };
    let is_free = |reel: &String| !taken.contains(reel) && reel != "BL" && reel != "AX";
    if is_free(&short) {
        return short;
    }
    let numbered = (2_u32..).map(|copy| {
        let copy = copy.to_string();
        let kept: String = short.chars().take(REEL - copy.len().min(REEL)).collect();
        kept + &copy
    });
    numbered.into_iter().find(is_free).unwrap_or(short)
}

pub(super) fn written(montage: &mut Montage) -> Result<String, String> {
    let rate = montage.rate.unwrap_or(FrameRate::FPS_30);
    let mut reels = Vec::new();
    for medium in &montage.media {
        reels.push(reel(&medium.name, &reels));
    }
    let mut events: Vec<(&Cut, &str)> = Vec::new();
    let mut losses = montage.losses.clone();
    let sound = montage.lanes.iter().filter(|lane| lane.number < 0);
    let sound = sound.map(|lane| lane.number).max();
    for lane in &montage.lanes {
        let channel = match lane.number {
            0 => "V",
            number if Some(number) == sound => "A",
            _ => {
                losses.add(LossKindDto::Tracks);
                continue;
            }
        };
        for cut in &lane.cuts {
            match cut.shown {
                Shown::Title(_) => losses.add(LossKindDto::Titles),
                Shown::Medium(_) if !cut.enabled => losses.add(LossKindDto::Disabled),
                Shown::Medium(_) => events.push((
                    cut,
                    if cut.has_picture && cut.has_sound {
                        "B"
                    } else {
                        channel
                    },
                )),
            }
        }
    }
    if events.len() > MOST_EVENTS {
        return Err(format!(
            "an EDL has at most {MOST_EVENTS} cuts and this edit has {}: use FCPXML",
            events.len()
        ));
    }
    events.sort_by_key(|(cut, channel)| (cut.start, *channel == "A"));
    losses.add_many(LossKindDto::SoundLevels, levels(&events));
    if !montage.markers.is_empty() {
        losses.add_many(LossKindDto::Unsupported, montage.markers.len());
    }
    let title: String = montage.name.lines().collect::<Vec<_>>().join(" ");
    let mut text = format!(
        "TITLE: {}\r\nFCM: NON-DROP FRAME\r\n",
        shortened(&title, 70)
    );
    let start = FIRST_HOUR * whole_rate(rate);
    for ((cut, channel), number) in events.iter().zip(1..) {
        let Shown::Medium(medium) = cut.shown else {
            continue;
        };
        let (reel, name) = (&reels[medium], &montage.media[medium].name);
        let event = event(cut, (number, reel, channel), rate, start);
        text.push_str(&event);
        write!(text, "* FROM CLIP NAME: {name}\r\n").map_err(|error| error.to_string())?;
    }
    montage.losses = losses;
    Ok(text)
}

fn levels(events: &[(&Cut, &str)]) -> usize {
    let changed = |cut: &Cut| cut.has_sound && cut.gain_db != 0.0;
    events.iter().filter(|(cut, _)| changed(cut)).count()
}

fn event(
    cut: &Cut,
    (number, reel, channel): (usize, &str, &str),
    rate: FrameRate,
    start: i64,
) -> String {
    let source = rate.nearest_frame(cut.source_start);
    let played = cut.speed.timeline_to_source(cut.duration);
    let length = rate.nearest_frame(played).max(1);
    let record = (rate.nearest_frame(cut.start), rate.nearest_frame(cut.end()));
    let code = |frame| timecode(frame, rate);
    let text = format!(
        "\r\n{number:03}  {reel:<8} {channel:<5} C        {} {} {} {}\r\n",
        code(source),
        code(source + length),
        code(start + record.0),
        code(start + record.1)
    );
    if cut.speed == Speed::NORMAL {
        return text;
    }
    let tenths = i64::from(cut.speed.num()) * whole_rate(rate) * 10;
    let tenths = tenths / i64::from(cut.speed.den());
    format!(
        "{text}M2   {reel:<8} {:03}.{}                {}\r\n",
        tenths / 10,
        tenths % 10,
        code(source)
    )
}

struct Event {
    is_cut: bool,
    reel: String,
    channels: String,
    source: (i64, i64),
    record: (i64, i64),
    name: Option<String>,
    pace: Option<f64>,
}

pub(super) fn read(content: &str, rate: FrameRate) -> Result<Montage, String> {
    let mut montage = Montage {
        rate: Some(rate),
        ..Montage::default()
    };
    let mut events: Vec<Event> = Vec::new();
    let mut drops = false;
    for line in content.lines() {
        let line = line.trim();
        let words: Vec<&str> = line.split_whitespace().take(16).collect();
        let Some(first) = words.first() else {
            continue;
        };
        if let Some(title) = line.strip_prefix("TITLE:") {
            montage.name = shortened(title, LONGEST_NAME);
        } else if line.starts_with("FCM:") {
            drops = !line.contains("NON");
        } else if *first == "M2" {
            let pace = words.iter().skip(1).find_map(|word| {
                let is_pace = word.contains('.') && !word.contains(':');
                word.parse().ok().filter(|_| is_pace)
            });
            if let Some(event) = events.last_mut() {
                event.pace = pace;
            }
        } else if let Some((arrives, name)) = clip_name(line) {
            if let Some(event) = events.last_mut().filter(|event| arrives || event.is_cut) {
                event.name.get_or_insert(name);
            }
        } else if first.bytes().all(|byte| byte.is_ascii_digit()) {
            if events.len() >= MOST_CLIPS {
                return Err("the edit has too many clips".into());
            }
            let known = words.get(3).is_some_and(|kind| *kind == "C");
            if !known {
                montage.losses.add(LossKindDto::Transitions);
            }
            match event_of(&words, rate, drops) {
                Some(event) if event.record.1 > event.record.0 => events.push(event),
                Some(_) => {}
                None => montage.losses.add(LossKindDto::Unsupported),
            }
        }
    }
    if events.is_empty() {
        return Err("the file has no cuts".into());
    }
    placed(&mut montage, &events, rate)?;
    Ok(montage)
}

fn clip_name(line: &str) -> Option<(bool, String)> {
    let comment = line.strip_prefix('*')?.trim();
    let labels = [
        ("FROM CLIP NAME:", false),
        ("SOURCE FILE:", false),
        ("FILE NAME:", false),
        ("TO CLIP NAME:", true),
    ];
    let named = labels
        .iter()
        .find_map(|(label, arrives)| Some((*arrives, comment.strip_prefix(label)?)));
    named
        .map(|(arrives, name)| (arrives, file_name(name)))
        .filter(|(_, name)| !name.is_empty())
}

fn event_of(words: &[&str], rate: FrameRate, drops: bool) -> Option<Event> {
    let codes = words.get(words.len().checked_sub(4)?..)?;
    let codes: Option<Vec<i64>> = codes
        .iter()
        .map(|code| frame_of(code, rate, drops))
        .collect();
    let [from, to, start, end] = codes?[..] else {
        return None;
    };
    (words.len() >= 8).then(|| Event {
        is_cut: words[3] == "C",
        reel: shortened(words[1], LONGEST_NAME),
        channels: words[2].to_ascii_uppercase(),
        source: (from, to),
        record: (start, end),
        name: None,
        pace: None,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a speed is limited before it becomes a whole number"
)]
fn pace(event: &Event, rate: FrameRate) -> Option<Speed> {
    let whole = whole_rate(rate);
    let Some(pace) = event.pace else {
        return Some(Speed::NORMAL);
    };
    let parts = pace * 1000.0 / f64::from(u32::try_from(whole).ok()?);
    let parts = parts.round().clamp(-1.0, 100_000.0) as i64;
    let common = super::fcpxml::common_divisor(u64::try_from(parts).ok()?, 1000);
    let part = |value: u64| u32::try_from(value / common.max(1)).ok();
    Speed::new(part(u64::try_from(parts).ok()?)?, part(1000)?).ok()
}

fn placed(montage: &mut Montage, events: &[Event], rate: FrameRate) -> Result<(), String> {
    let first = events.iter().map(|event| event.record.0).min();
    let first = first.unwrap_or(0);
    let mut media: HashMap<String, usize> = HashMap::new();
    let (mut pictures, mut sounds) = (Vec::new(), Vec::new());
    for event in events {
        if matches!(event.reel.as_str(), "BL" | "BLACK") {
            continue;
        }
        let name = event.name.as_ref().unwrap_or(&event.reel);
        let next = montage.media.len();
        let medium = *media.entry(name.clone()).or_insert(next);
        if medium >= MOST_MEDIA {
            return Err("the file names too many media files".into());
        }
        let picture = event.channels.contains(['V', 'B']);
        let sound = event.channels.contains(['A', 'B']);
        if !picture && !sound {
            continue;
        }
        if medium == next {
            montage.media.push(Medium {
                name: name.clone(),
                place: PathBuf::new(),
                start: TimeCode::ZERO,
                duration: None,
                size: None,
                rate: Some(rate),
                has_picture: false,
                has_sound: false,
            });
        }
        let known = &mut montage.media[medium];
        known.has_picture |= picture;
        known.has_sound |= sound;
        let speed = pace(event, rate).unwrap_or_else(|| {
            montage.losses.add(LossKindDto::Reversed);
            Speed::NORMAL
        });
        let at = |frame| rate.time_of_frame(frame);
        let start = at(event.record.0 - first);
        let cut = Cut {
            shown: Shown::Medium(medium),
            name: name.clone(),
            start,
            duration: at(event.record.1 - first) - start,
            source_start: at(event.source.0.min(event.source.1)),
            speed,
            enabled: true,
            has_picture: picture,
            has_sound: sound,
            fills: true,
            gain_db: 0.0,
        };
        if picture {
            pictures.push(cut);
        } else {
            sounds.push(cut);
        }
    }
    for (number, cuts) in [(-1, sounds), (0, pictures)] {
        if !cuts.is_empty() {
            montage.lanes.push(Lane { number, cuts });
        }
    }
    Ok(())
}
