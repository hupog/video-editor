use domain::MediaError;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

const LARGEST_PICTURE: u64 = 200_000_000;
const MOST_PARTS: usize = 4_000;

type Size = (u32, u32);

fn bytes<const COUNT: usize>(file: &mut impl Read) -> Option<[u8; COUNT]> {
    let mut read = [0; COUNT];
    file.read_exact(&mut read).ok()?;
    Some(read)
}

fn png(file: &mut impl Read) -> Option<Size> {
    let [_, _, _, _, b'I', b'H', b'D', b'R'] = bytes(file)? else {
        return None;
    };
    let width = u32::from_be_bytes(bytes(file)?);
    Some((width, u32::from_be_bytes(bytes(file)?)))
}

fn jpeg(file: &mut (impl Read + Seek)) -> Option<Size> {
    for _ in 0..MOST_PARTS {
        let [mut marker] = bytes(file)?;
        while marker != 0xFF {
            [marker] = bytes(file)?;
        }
        while marker == 0xFF {
            [marker] = bytes(file)?;
        }
        match marker {
            0x00 | 0x01 | 0xD0..=0xD8 => continue,
            0xDA => return None,
            _ => {}
        }
        let length = u16::from_be_bytes(bytes(file)?);
        let is_size = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_size {
            let [_, tall, high, wide, across] = bytes(file)?;
            let side = |first, second| u32::from(u16::from_be_bytes([first, second]));
            return Some((side(wide, across), side(tall, high)));
        }
        let rest = i64::from(length).checked_sub(2)?;
        file.seek(SeekFrom::Current(rest)).ok()?;
    }
    None
}

fn webp(file: &mut (impl Read + Seek)) -> Option<Size> {
    let mut largest: Option<Size> = None;
    for _ in 0..MOST_PARTS {
        let Some(name) = bytes::<4>(file) else {
            break;
        };
        let length = u32::from_le_bytes(bytes(file)?);
        let start = file.stream_position().ok()?;
        let found = match &name {
            b"VP8X" => {
                let sides: [u8; 10] = bytes(file)?;
                let side = |at: usize| {
                    u32::from_le_bytes([sides[at], sides[at + 1], sides[at + 2], 0]) + 1
                };
                Some((side(4), side(7)))
            }
            b"VP8L" => {
                let [_]: [u8; 1] = bytes(file)?;
                let sides = u32::from_le_bytes(bytes(file)?);
                Some(((sides & 0x3FFF) + 1, (sides >> 14 & 0x3FFF) + 1))
            }
            b"VP8 " => {
                let sides: [u8; 10] = bytes(file)?;
                let side = |at| u32::from(u16::from_le_bytes([sides[at], sides[at + 1]]) & 0x3FFF);
                Some((side(6), side(8)))
            }
            _ => None,
        };
        largest = largest
            .into_iter()
            .chain(found)
            .max_by_key(|size| pixels(*size));
        let next = start + u64::from(length) + u64::from(length % 2);
        file.seek(SeekFrom::Start(next)).ok()?;
    }
    largest
}

fn pixels((width, height): Size) -> u64 {
    u64::from(width) * u64::from(height)
}

fn written_size(path: &Path) -> Option<Size> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let start = bytes::<4>(&mut file)?;
    match start {
        [0x89, b'P', b'N', b'G'] => {
            file.seek(SeekFrom::Start(8)).ok()?;
            png(&mut file)
        }
        [0xFF, 0xD8, 0xFF, _] => {
            file.seek(SeekFrom::Start(2)).ok()?;
            jpeg(&mut file)
        }
        [b'R', b'I', b'F', b'F'] => {
            let [_, _, _, _, b'W', b'E', b'B', b'P'] = bytes(&mut file)? else {
                return None;
            };
            webp(&mut file)
        }
        _ => None,
    }
}

pub(crate) fn check_size(size: Size) -> Result<(), MediaError> {
    if pixels(size) > LARGEST_PICTURE {
        return Err(MediaError::TooLarge);
    }
    Ok(())
}

pub(crate) fn check(path: &Path) -> Result<(), MediaError> {
    written_size(path).map_or(Ok(()), check_size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn every_kind_of_picture_says_its_size_before_it_is_decoded() {
        let header = [&[0, 0, 0, 13][..], b"IHDR", &[0, 0, 1, 0, 0, 0, 0, 9]].concat();
        assert_eq!(png(&mut &header[..]), Some((256, 9)));
        let comment = [&[0xFF, 0xFE, 0, 4, 1, 2][..], &[0xFF, 0xC2, 0, 17, 8]].concat();
        let photo = [&comment[..], &[0xFF, 0xDC, 0x40, 0x00]].concat();
        assert_eq!(jpeg(&mut Cursor::new(photo)), Some((0x4000, 0xFFDC)));
        let extended = [&b"VP8X"[..], &[10, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 4, 0, 0]].concat();
        let own = [&b"VP8L"[..], &[5, 0, 0, 0, 0x2F, 0xFF, 0xFF, 0xFF, 0x0F]].concat();
        assert_eq!(webp(&mut Cursor::new(&extended)), Some((10, 5)));
        let hidden = [extended, own].concat();
        assert_eq!(webp(&mut Cursor::new(hidden)), Some((16_384, 16_384)));
        let lossy = [
            &b"VP8 "[..],
            &[10, 0, 0, 0, 0, 0, 0, 0x9D, 1, 0x2A, 8, 0, 4, 0],
        ]
        .concat();
        assert_eq!(webp(&mut Cursor::new(lossy)), Some((8, 4)));
    }

    #[test]
    fn a_photo_of_the_largest_phones_is_accepted() {
        assert!(check_size((16_320, 12_240)).is_ok());
        assert!(check_size((40_000, 40_000)).is_err());
        assert!(check_size((u32::MAX, u32::MAX)).is_err());
    }
}
