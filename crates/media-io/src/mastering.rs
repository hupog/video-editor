use crate::tag::opened_index;
use ffmpeg::Packet;
use ffmpeg_next as ffmpeg;
use std::io::{Error, ErrorKind, Result, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::Path;

pub(crate) const ROOM: &str = "................................................................";
const GREEN_BLUE_RED_WHITE: [[u16; 2]; 4] =
    [[8500, 39850], [6550, 2300], [35400, 14600], [15635, 16450]];
const BRIGHTEST: u32 = 10_000_000;
const DARKEST: u32 = 1;
const BRIGHTEST_PIXEL: u16 = 1000;
const UNKNOWN_AVERAGE: u16 = 0;
const ENTRY_PATH: [[u8; 4]; 5] = [*b"trak", *b"mdia", *b"minf", *b"stbl", *b"stsd"];
const HEADER: usize = 8;
const LIST_HEADER: usize = 16;

fn screen() -> Vec<u8> {
    let places = GREEN_BLUE_RED_WHITE.iter().flatten();
    let places = places.flat_map(|place| place.to_be_bytes());
    let limits = [BRIGHTEST, DARKEST].into_iter().flat_map(u32::to_be_bytes);
    places.chain(limits).collect()
}

fn light() -> Vec<u8> {
    [BRIGHTEST_PIXEL, UNKNOWN_AVERAGE]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect()
}

fn message() -> Vec<u8> {
    let mut content = vec![0x4e, 0x01];
    for (kind, payload) in [(137, screen()), (144, light())] {
        content.extend([kind, u8::try_from(payload.len()).unwrap_or(0)]);
        content.extend(payload);
    }
    content.push(0x80);
    let mut unit = vec![0, 0, 0, 1];
    let mut zeros = 0;
    for byte in content {
        if zeros >= 2 && byte <= 3 {
            unit.push(3);
            zeros = 0;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        unit.push(byte);
    }
    unit
}

fn first_picture(data: &[u8]) -> Option<usize> {
    let is_picture = |found: &[u8]| found[..3] == [0, 0, 1] && found[3] >> 1 < 32;
    let at = data.windows(4).position(is_picture)?;
    Some(if at > 0 && data[at - 1] == 0 {
        at - 1
    } else {
        at
    })
}

pub(crate) fn announced(packet: &Packet) -> Packet {
    let data = packet.data().unwrap_or_default();
    let starts = data.starts_with(&[0, 0, 1]) || data.starts_with(&[0, 0, 0, 1]);
    let Some(at) = first_picture(data).filter(|_| starts) else {
        return packet.clone();
    };
    let mut changed = Packet::copy(&[&data[..at], &message(), &data[at..]].concat());
    changed.set_pts(packet.pts());
    changed.set_dts(packet.dts());
    changed.set_duration(packet.duration());
    changed.set_flags(packet.flags());
    changed
}

fn size_at(content: &[u8], at: usize) -> Option<usize> {
    let bytes = content.get(at..at + 4)?.first_chunk::<4>()?;
    usize::try_from(u32::from_be_bytes(*bytes)).ok()
}

fn put_size(content: &mut [u8], at: usize, size: usize) -> Option<()> {
    let size = u32::try_from(size).ok()?;
    content
        .get_mut(at..at + 4)?
        .copy_from_slice(&size.to_be_bytes());
    Some(())
}

fn part(content: &[u8], within: Range<usize>, kind: [u8; 4]) -> Option<Range<usize>> {
    let mut at = within.start;
    while at + HEADER <= within.end {
        let size = size_at(content, at).filter(|size| *size >= HEADER)?;
        if content.get(at + 4..at + HEADER)? == kind.as_slice() {
            return Some(at..at + size).filter(|found| found.end <= within.end);
        }
        at += size;
    }
    None
}

fn described(mut content: Vec<u8>) -> Option<Vec<u8>> {
    let mut added = Vec::new();
    for (kind, payload) in [(b"mdcv", screen()), (b"clli", light())] {
        let size = u32::try_from(HEADER + payload.len()).ok()?;
        added.extend(size.to_be_bytes());
        added.extend(kind);
        added.extend(payload);
    }
    let whole = HEADER..content.len();
    let spare = part(&content, whole.clone(), *b"udta")?;
    let mut parents = Vec::new();
    let mut within = whole;
    for kind in ENTRY_PATH {
        let found = part(&content, within, kind)?;
        parents.push(found.start);
        within = found.start + HEADER..found.end;
    }
    let entry = within.start - HEADER + LIST_HEADER;
    parents.push(entry);
    let end = entry + size_at(&content, entry)?;
    if end > within.end || spare.start < end || spare.len() < added.len() + HEADER {
        return None;
    }
    for parent in parents {
        let size = size_at(&content, parent)? + added.len();
        put_size(&mut content, parent, size)?;
    }
    put_size(&mut content, spare.start, spare.len() - added.len())?;
    content[spare.start + 4..spare.start + HEADER].copy_from_slice(b"free");
    content.drain(spare.end - added.len()..spare.end);
    content.splice(end..end, added);
    Some(content)
}

pub(crate) fn describe(path: &Path) -> Result<()> {
    let missing = || Error::new(ErrorKind::InvalidData, "the HDR10 details do not fit");
    let (mut file, start, content) = opened_index(path)?.ok_or_else(missing)?;
    let content = described(content).ok_or_else(missing)?;
    file.seek(SeekFrom::Start(start))?;
    file.write_all(&content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffmpeg::codec::packet::Flags;

    fn boxed(kind: [u8; 4], content: &[u8]) -> Vec<u8> {
        let size = u32::try_from(content.len() + HEADER).unwrap();
        [&size.to_be_bytes()[..], &kind, content].concat()
    }

    fn index(spare: usize) -> Vec<u8> {
        let entry = boxed(*b"hvc1", &[7; 90]);
        let mut found = boxed(*b"stsd", &[&[0; 8][..], &entry].concat());
        for kind in [*b"stbl", *b"minf", *b"mdia", *b"trak"] {
            found = boxed(kind, &found);
        }
        boxed(
            *b"moov",
            &[found, boxed(*b"udta", &vec![1; spare])].concat(),
        )
    }

    #[test]
    fn the_index_gets_the_details_without_growing() {
        let before = index(60);
        let after = described(before.clone()).unwrap();
        assert_eq!(after.len(), before.len());
        let mut within = HEADER..after.len();
        let spare = part(&after, within.clone(), *b"free").unwrap();
        assert_eq!((spare.len(), spare.end), (24, after.len()));
        for kind in ENTRY_PATH {
            let found = part(&after, within, kind).unwrap();
            within = found.start + HEADER..found.end;
        }
        let entry = part(&after, within.start + 8..within.end, *b"hvc1").unwrap();
        let children = entry.start + HEADER + 90..entry.end;
        let screen_box = part(&after, children.clone(), *b"mdcv").unwrap();
        assert_eq!(after[screen_box.start + HEADER..screen_box.end], screen());
        let light_box = part(&after, children, *b"clli").unwrap();
        assert_eq!(after[light_box.start + HEADER..light_box.end], light());
        assert_eq!(described(index(20)), None);
        for broken in [&[][..], &[0; 40], &before[..60]] {
            assert_eq!(described(broken.to_vec()), None);
        }
    }

    #[test]
    fn a_whole_picture_is_announced_after_the_settings_and_before_the_image() {
        let settings = [0, 0, 0, 1, 0x42, 1, 9, 9];
        let image = [0, 0, 1, 0x26, 1, 5, 5];
        let mut packet = Packet::copy(&[&settings[..], &image].concat());
        packet.set_pts(Some(7));
        packet.set_flags(Flags::KEY);
        let changed = announced(&packet);
        let data = changed.data().unwrap();
        assert!(data.starts_with(&settings) && data.ends_with(&image));
        assert_eq!(data.len(), settings.len() + image.len() + message().len());
        assert_eq!((changed.pts(), changed.is_key()), (Some(7), true));
        let inside = &message()[4..];
        let is_start = |found: &[u8]| found[..2] == [0, 0] && found[2] < 3;
        assert!(!inside.windows(3).any(is_start));
        let unknown = Packet::copy(&[0, 0, 9, 1, 2]);
        assert_eq!(announced(&unknown).data(), unknown.data());
    }
}
