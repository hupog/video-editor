use super::fcpxml::common_divisor;
use super::montage::{Cut, Lane, Medium, Montage, Shown};
use super::{FARTHEST, LONGEST_NAME, LONGEST_TEXT, MOST_CLIPS, MOST_MEDIA, file_name, shortened};
use contracts::LossKindDto;
use domain::{FrameRate, Speed, TICKS_PER_SECOND, TimeCode};
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::HashMap;
use std::path::PathBuf;

const DEEPEST: usize = 32;
const MOST_NODES: u32 = 1_000_000;
const SPEED_PARTS: i128 = 10_000;
const SLOWEST: i128 = SPEED_PARTS / 100;
const FASTEST: i128 = SPEED_PARTS * 100;
const ALIGNED: TimeCode = TimeCode::from_millis(1);

type Element<'a> = Node<'a, 'a>;

fn seconds(text: &str) -> Option<TimeCode> {
    let text = text.trim().strip_suffix('s').unwrap_or(text.trim());
    let (top, bottom) = text.split_once('/').unwrap_or((text, "1"));
    let bottom: i128 = bottom.trim().parse().ok().filter(|value| *value > 0)?;
    let (whole, part) = top.trim().split_once('.').unwrap_or((top.trim(), ""));
    if part.len() > 12 || bottom > i128::from(i64::MAX) {
        return None;
    }
    let digits: i128 = format!("{whole}{part}").parse().ok()?;
    let scale = 10_i128.checked_pow(u32::try_from(part.len()).ok()?)?;
    let ticks = digits.checked_mul(i128::from(TICKS_PER_SECOND))? / (bottom * scale);
    let time = TimeCode::from_ticks(i64::try_from(ticks).ok()?);
    (-FARTHEST <= time && time <= FARTHEST).then_some(time)
}

fn time(node: Element<'_>, name: &str) -> Result<Option<TimeCode>, String> {
    let Some(text) = node.attribute(name) else {
        return Ok(None);
    };
    let found = seconds(text);
    found
        .map(Some)
        .ok_or_else(|| format!("«{}» is not a valid time", shortened(text, 40)))
}

fn rate(frame: &str) -> Option<FrameRate> {
    let text = frame.trim().strip_suffix('s')?;
    let (den, num) = text.split_once('/').unwrap_or((text, "1"));
    let (num, den): (u64, u64) = (num.parse().ok()?, den.parse().ok()?);
    let common = common_divisor(num, den).max(1);
    let part = |value: u64| u32::try_from(value / common).ok();
    let rate = FrameRate::new(part(num)?, part(den)?).ok()?;
    (1..=240)
        .contains(&(rate.num() / rate.den()))
        .then_some(rate)
}

fn elements<'a>(node: Element<'a>) -> impl Iterator<Item = Element<'a>> {
    node.children().filter(Node::is_element)
}

fn child<'a>(node: Element<'a>, name: &str) -> Option<Element<'a>> {
    elements(node).find(|child| child.has_tag_name(name))
}

fn lane(node: Element<'_>) -> i32 {
    let lane = node.attribute("lane").and_then(|lane| lane.parse().ok());
    lane.unwrap_or(0_i32).clamp(-999, 999)
}

fn decibels(node: Element<'_>) -> f32 {
    let amount = child(node, "adjust-volume").and_then(|volume| volume.attribute("amount"));
    let amount = amount.and_then(|text| text.trim().strip_suffix("dB")?.trim().parse().ok());
    amount
        .filter(|value: &f32| value.is_finite())
        .map_or(0.0, |value| value.clamp(-96.0, 12.0))
}

struct Pace {
    source_start: TimeCode,
    speed: Speed,
}

struct Reader<'a> {
    media: HashMap<&'a str, usize>,
    clips: usize,
    found: Montage,
}

pub(super) fn read(content: &str) -> Result<Montage, String> {
    if content.contains("<!ENTITY") {
        return Err("the file defines entities, which are not accepted".into());
    }
    let options = ParsingOptions {
        allow_dtd: true,
        nodes_limit: MOST_NODES,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(content, options)
        .map_err(|error| format!("the file is not valid XML: {error}"))?;
    let root = document.root_element();
    if !root.has_tag_name("fcpxml") {
        return Err("this XML is not an FCPXML".into());
    }
    let projects: Vec<_> = root
        .descendants()
        .filter(|node| node.has_tag_name("project"))
        .collect();
    let project = projects.first().ok_or("the file has no edit inside")?;
    let sequence = child(*project, "sequence").ok_or("the edit has no sequence")?;
    let mut reader = Reader {
        media: HashMap::new(),
        clips: 0,
        found: Montage {
            name: shortened(project.attribute("name").unwrap_or_default(), LONGEST_NAME),
            ..Montage::default()
        },
    };
    let versions = projects.len() - 1;
    (reader.found.losses).add_many(LossKindDto::OtherVersions, versions);
    reader.resources(root, sequence)?;
    let spine = child(sequence, "spine").ok_or("the edit has no clips")?;
    let origin = time(sequence, "tcStart")?.unwrap_or_default();
    let first = elements(spine).next();
    let first = first.map(|clip| time(clip, "offset")).transpose()?;
    let origin = match first.flatten() {
        Some(first) if first < origin => TimeCode::ZERO,
        _ => origin,
    };
    reader.spine(spine, (TimeCode::ZERO, origin), 0, 0)?;
    reader.found.lanes.sort_by_key(|lane| lane.number);
    Ok(reader.found)
}

impl<'a> Reader<'a> {
    fn lost(&mut self, kind: LossKindDto) {
        self.found.losses.add(kind);
    }

    fn resources(&mut self, root: Element<'a>, sequence: Element<'a>) -> Result<(), String> {
        let Some(resources) = child(root, "resources") else {
            return Ok(());
        };
        let formats: HashMap<_, _> = elements(resources)
            .filter(|node| node.has_tag_name("format"))
            .filter_map(|node| Some((node.attribute("id")?, node)))
            .collect();
        let format = |node: Element<'a>| {
            let found = node.attribute("format").and_then(|id| formats.get(id));
            let side = |name| found?.attribute(name)?.parse::<u32>().ok();
            let is_sensible = |side: &u32| (2..=16_384).contains(side);
            let size = side("width").filter(is_sensible);
            let size = size.zip(side("height").filter(is_sensible));
            let frame = found.and_then(|format| format.attribute("frameDuration"));
            (size, frame.and_then(rate))
        };
        (self.found.size, self.found.rate) = format(sequence);
        for asset in elements(resources).filter(|node| node.has_tag_name("asset")) {
            if self.found.media.len() >= MOST_MEDIA {
                return Err("the file names too many media files".into());
            }
            let Some(id) = asset.attribute("id") else {
                continue;
            };
            let place = child(asset, "media-rep").and_then(|media| media.attribute("src"));
            let place = decoded(place.or_else(|| asset.attribute("src")).unwrap_or_default());
            let named = file_name(&place);
            let own = file_name(asset.attribute("name").unwrap_or_default());
            let (size, rate) = format(asset);
            let has = |name| asset.attribute(name) == Some("1");
            self.media.insert(id, self.found.media.len());
            self.found.media.push(Medium {
                name: if named.is_empty() { own } else { named },
                place: PathBuf::new(),
                start: time(asset, "start")?.unwrap_or_default(),
                duration: time(asset, "duration")?.filter(|length| *length > TimeCode::ZERO),
                size,
                rate,
                has_picture: has("hasVideo"),
                has_sound: has("hasAudio"),
            });
        }
        Ok(())
    }

    fn spine(
        &mut self,
        spine: Element<'a>,
        (base, zero): (TimeCode, TimeCode),
        lane: i32,
        depth: usize,
    ) -> Result<(), String> {
        let mut at = base;
        for item in elements(spine) {
            if item.has_tag_name("transition") {
                self.lost(LossKindDto::Transitions);
                continue;
            }
            if let Some(offset) = time(item, "offset")? {
                at = base + offset - zero;
            }
            let length = self.item(item, at, lane, depth)?;
            at += length;
        }
        Ok(())
    }

    fn item(
        &mut self,
        item: Element<'a>,
        at: TimeCode,
        lane: i32,
        depth: usize,
    ) -> Result<TimeCode, String> {
        if depth > DEEPEST {
            return Err("the clips are nested too deep".into());
        }
        let medium = item.attribute("ref").and_then(|id| self.media.get(id));
        let medium = medium.copied();
        let whole = medium.and_then(|medium| self.found.media[medium].duration);
        let duration = time(item, "duration")?.or(whole).unwrap_or_default();
        let mut local = time(item, "start")?;
        match item.tag_name().name() {
            "gap" => {}
            "asset-clip" | "video" | "audio" => match medium {
                Some(medium) => {
                    let start = local.unwrap_or(self.found.media[medium].start);
                    local = Some(start);
                    self.cut(item, medium, (at, start, duration), lane)?;
                }
                None => self.lost(LossKindDto::Unsupported),
            },
            "clip" => {
                let start = local.unwrap_or_default();
                self.wrapped(item, (at, start, duration), lane)?;
            }
            "title" => self.title(item, (at, duration), lane)?,
            "audition" => {
                if let Some(chosen) = elements(item).next() {
                    return self.item(chosen, at, lane, depth + 1);
                }
            }
            "caption" => self.lost(LossKindDto::Captions),
            "spine" => {
                let base = (at, TimeCode::ZERO);
                self.spine(item, base, lane, depth + 1)?;
            }
            _ => self.lost(LossKindDto::Unsupported),
        }
        let local = local.unwrap_or_default();
        self.anchored(item, (at, local), lane, depth)?;
        Ok(duration)
    }

    fn anchored(
        &mut self,
        item: Element<'a>,
        (at, local): (TimeCode, TimeCode),
        own: i32,
        depth: usize,
    ) -> Result<(), String> {
        if item.has_tag_name("spine") {
            return Ok(());
        }
        for inside in elements(item) {
            if matches!(inside.tag_name().name(), "marker" | "chapter-marker") {
                self.marker(inside, at - local)?;
            } else if lane(inside) != 0 {
                let offset = time(inside, "offset")?.unwrap_or_default();
                self.item(inside, at + offset - local, own + lane(inside), depth + 1)?;
            }
        }
        Ok(())
    }

    fn marker(&mut self, marker: Element<'a>, zero: TimeCode) -> Result<(), String> {
        let at = zero + time(marker, "start")?.unwrap_or_default();
        if self.found.markers.len() < MOST_CLIPS && !at.is_negative() {
            let label = marker.attribute("value").unwrap_or_default();
            let label = shortened(label, LONGEST_NAME);
            self.found.markers.push((at, label));
        }
        Ok(())
    }

    fn wrapped(
        &mut self,
        clip: Element<'a>,
        (at, start, duration): (TimeCode, TimeCode, TimeCode),
        lane: i32,
    ) -> Result<(), String> {
        let is_source =
            |node: &Element<'_>| node.has_tag_name("video") || node.has_tag_name("audio");
        let plain = |node: &Element<'_>| self::lane(*node) == 0;
        let Some(source) = elements(clip).find(|node| is_source(node) && plain(node)) else {
            self.lost(LossKindDto::Unsupported);
            return Ok(());
        };
        let medium = source.attribute("ref").and_then(|id| self.media.get(id));
        let Some(medium) = medium.copied() else {
            self.lost(LossKindDto::Unsupported);
            return Ok(());
        };
        let own = time(source, "start")?.unwrap_or(self.found.media[medium].start);
        let offset = time(source, "offset")?.unwrap_or_default();
        let heard =
            source.has_tag_name("audio") || elements(source).any(|node| node.has_tag_name("audio"));
        let pace = self.pace(clip, start, duration)?;
        let begins = pace.source_start + own - offset - self.found.media[medium].start;
        let made = self.plain(clip, medium, (at, begins, duration), pace.speed);
        self.push(
            lane,
            Cut {
                has_sound: heard,
                has_picture: source.has_tag_name("video"),
                ..made
            },
        )
    }

    fn cut(
        &mut self,
        clip: Element<'a>,
        medium: usize,
        (at, start, duration): (TimeCode, TimeCode, TimeCode),
        lane: i32,
    ) -> Result<(), String> {
        let pace = self.pace(clip, start, duration)?;
        let source = pace.source_start - self.found.media[medium].start;
        let made = self.plain(clip, medium, (at, source, duration), pace.speed);
        let wanted = clip.attribute("srcEnable").unwrap_or("all");
        let (picture, sound) = match clip.tag_name().name() {
            "video" => (true, false),
            "audio" => (false, true),
            _ => (wanted != "audio", wanted != "video"),
        };
        self.push(
            lane,
            Cut {
                has_picture: picture && made.has_picture,
                has_sound: sound && made.has_sound,
                ..made
            },
        )
    }

    fn plain(
        &mut self,
        clip: Element<'a>,
        medium: usize,
        (start, source_start, duration): (TimeCode, TimeCode, TimeCode),
        speed: Speed,
    ) -> Cut {
        for (names, kind) in [
            (
                &[
                    "adjust-crop",
                    "adjust-corners",
                    "adjust-transform",
                    "adjust-blend",
                    "filter-video",
                    "filter-video-mask",
                ][..],
                LossKindDto::Looks,
            ),
            (
                &["filter-audio", "audio-channel-source", "adjust-panner"],
                LossKindDto::SoundLevels,
            ),
        ] {
            if elements(clip).any(|node| names.contains(&node.tag_name().name())) {
                self.lost(kind);
            }
        }
        let known = &self.found.media[medium];
        let conform = child(clip, "adjust-conform").and_then(|conform| conform.attribute("type"));
        Cut {
            shown: Shown::Medium(medium),
            name: shortened(clip.attribute("name").unwrap_or(&known.name), LONGEST_NAME),
            start,
            duration,
            source_start,
            speed,
            enabled: clip.attribute("enabled") != Some("0"),
            has_picture: known.has_picture,
            has_sound: known.has_sound,
            fills: conform == Some("fill"),
            gain_db: decibels(clip),
        }
    }

    fn title(
        &mut self,
        title: Element<'a>,
        (start, duration): (TimeCode, TimeCode),
        lane: i32,
    ) -> Result<(), String> {
        let texts = elements(title).filter(|node| node.has_tag_name("text"));
        let words = texts.flat_map(|text| text.descendants());
        let words = words.filter(Node::is_text).filter_map(|node| node.text());
        let text = shortened(&words.collect::<String>(), LONGEST_TEXT);
        if text.is_empty() {
            self.lost(LossKindDto::Titles);
            return Ok(());
        }
        let name = title.attribute("name").unwrap_or_default();
        self.push(
            lane,
            Cut {
                shown: Shown::Title(text),
                name: shortened(name, LONGEST_NAME),
                start,
                duration,
                source_start: TimeCode::ZERO,
                speed: Speed::NORMAL,
                enabled: title.attribute("enabled") != Some("0"),
                has_picture: true,
                has_sound: false,
                fills: true,
                gain_db: 0.0,
            },
        )
    }

    fn push(&mut self, number: i32, mut cut: Cut) -> Result<(), String> {
        self.clips += 1;
        if self.clips > MOST_CLIPS {
            return Err("the edit has too many clips".into());
        }
        if cut.start.is_negative() {
            cut.source_start += cut.speed.timeline_to_source(-cut.start);
            cut.duration += cut.start;
            cut.start = TimeCode::ZERO;
        }
        if cut.duration <= TimeCode::ZERO || !(cut.has_picture || cut.has_sound) {
            self.lost(LossKindDto::Unsupported);
            return Ok(());
        }
        let lanes = &mut self.found.lanes;
        if let Some(lane) = lanes.iter_mut().find(|lane| lane.number == number) {
            lane.cuts.push(cut);
        } else {
            lanes.push(Lane {
                number,
                cuts: vec![cut],
            });
        }
        Ok(())
    }

    fn pace(
        &mut self,
        clip: Element<'a>,
        start: TimeCode,
        duration: TimeCode,
    ) -> Result<Pace, String> {
        let untouched = Pace {
            source_start: start,
            speed: Speed::NORMAL,
        };
        let Some(map) = child(clip, "timeMap") else {
            return Ok(untouched);
        };
        let mut points = Vec::new();
        for point in elements(map).take(MOST_CLIPS) {
            let place = time(point, "time")?.zip(time(point, "value")?);
            points.extend(place);
        }
        points.sort_by_key(|(time, _)| *time);
        points.dedup_by_key(|(time, _)| *time);
        if points.len() < 2 || duration <= TimeCode::ZERO {
            return Ok(untouched);
        }
        let (from, to) = (mapped(&points, start), mapped(&points, start + duration));
        let Some(speed) = ratio(to - from, duration) else {
            self.lost(LossKindDto::Reversed);
            return Ok(Pace {
                source_start: from.min(to),
                speed: Speed::NORMAL,
            });
        };
        let is_steady = points
            .iter()
            .filter(|(time, _)| start < *time && *time < start + duration)
            .all(|(time, value)| {
                let expected = from + speed.timeline_to_source(*time - start);
                let distance = expected - *value;
                distance < ALIGNED && -ALIGNED < distance
            });
        if !is_steady {
            self.lost(LossKindDto::SpeedChanges);
        }
        Ok(Pace {
            source_start: from,
            speed,
        })
    }
}

fn ratio(source: TimeCode, shown: TimeCode) -> Option<Speed> {
    let (source, shown) = (i128::from(source.ticks()), i128::from(shown.ticks()));
    if source <= 0 || shown <= 0 {
        return None;
    }
    let parts = (source * SPEED_PARTS + shown / 2) / shown;
    let parts = parts.clamp(SLOWEST, FASTEST);
    let common = common_divisor(u64::try_from(parts).ok()?, u64::try_from(SPEED_PARTS).ok()?);
    let part = |value: i128| u32::try_from(value / i128::from(common)).ok();
    Speed::new(part(parts)?, part(SPEED_PARTS)?).ok()
}

fn mapped(points: &[(TimeCode, TimeCode)], at: TimeCode) -> TimeCode {
    let after = points.partition_point(|(time, _)| *time <= at);
    let after = after.clamp(1, points.len() - 1);
    let ((t0, v0), (t1, v1)) = (points[after - 1], points[after]);
    let (span, rise) = ((t1 - t0).ticks(), (v1 - v0).ticks());
    let passed = i128::from((at - t0).ticks()) * i128::from(rise) / i128::from(span.max(1));
    v0 + TimeCode::from_ticks(i64::try_from(passed).unwrap_or(0))
}

fn decoded(address: &str) -> String {
    let mut bytes = Vec::with_capacity(address.len());
    let mut rest = address.as_bytes().iter();
    while let Some(&byte) = rest.next() {
        let digits = rest.as_slice().get(..2).filter(|_| byte == b'%');
        let value = digits
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        if value.is_some() {
            rest.nth(1);
        }
        bytes.push(value.unwrap_or(byte));
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
