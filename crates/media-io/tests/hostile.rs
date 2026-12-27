#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{CancelFlag, MediaError, MediaProbe, TimeCode, TimeRange};
use ffmpeg_next as ffmpeg;
use media_io::{AudioFormat, PictureWriter, Probe, VideoReader, read_audio, visit_audio};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const MONO: AudioFormat = AudioFormat {
    sample_rate: 8000,
    channels: 1,
};

fn chunk(name: [u8; 4], body: &[u8]) -> Vec<u8> {
    let length = u32::try_from(body.len()).unwrap();
    let mut chunk = [&name[..], &length.to_le_bytes(), body].concat();
    if chunk.len() % 2 == 1 {
        chunk.push(0);
    }
    chunk
}

fn list(kind: [u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
    chunk(*b"LIST", &[&kind[..], &parts.concat()].concat())
}

fn sound(folder: &Path, name: &str) -> PathBuf {
    let samples = vec![0_u8; 16_000];
    let format = [
        &1_u16.to_le_bytes()[..],
        &1_u16.to_le_bytes(),
        &8000_u32.to_le_bytes(),
        &16_000_u32.to_le_bytes(),
        &2_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
    ]
    .concat();
    let body = [
        b"WAVE".to_vec(),
        chunk(*b"fmt ", &format),
        chunk(*b"data", &samples),
    ]
    .concat();
    let path = folder.join(name);
    std::fs::write(&path, chunk(*b"RIFF", &body)).unwrap();
    path
}

fn upside_down_video(folder: &Path) -> PathBuf {
    let words = |values: &[u32]| -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect()
    };
    let (side, frame) = (16_u32, 384_u32);
    let main = words(&[40_000, 0, 0, 0x10, 2, 0, 1, frame, side, side, 0, 0, 0, 0]);
    let stream = [
        b"vidsI420".to_vec(),
        words(&[0, 0, 0, 1, 25, 0, 2, frame, 0, 0, 0, 0]),
    ]
    .concat();
    let format = [
        words(&[40, side, side, 12 << 16 | 1]),
        b"I420".to_vec(),
        words(&[frame, 0, 0, 0, 0]),
        b"BottomUp\0".to_vec(),
    ]
    .concat();
    let picture = chunk(*b"00dc", &[100; 384]);
    let body = [
        b"AVI ".to_vec(),
        list(
            *b"hdrl",
            &[
                chunk(*b"avih", &main),
                list(
                    *b"strl",
                    &[chunk(*b"strh", &stream), chunk(*b"strf", &format)],
                ),
            ],
        ),
        list(*b"movi", &[picture.clone(), picture]),
    ]
    .concat();
    let path = folder.join("upside-down.avi");
    std::fs::write(&path, chunk(*b"RIFF", &body)).unwrap();
    path
}

fn sound_with_a_gap(folder: &Path, gap_ms: i64) -> PathBuf {
    ffmpeg::init().unwrap();
    let source = sound(folder, "source.wav");
    let path = folder.join("distant.mkv");
    let mut input = ffmpeg::format::input(&source).unwrap();
    let mut output = ffmpeg::format::output(&path).unwrap();
    let (parameters, base) = {
        let stream = input.stream(0).unwrap();
        (stream.parameters(), stream.time_base())
    };
    output
        .add_stream(ffmpeg::codec::Id::PCM_S16LE)
        .unwrap()
        .set_parameters(parameters);
    output.write_header().unwrap();
    let target = output.stream(0).unwrap().time_base();
    let mut packet = ffmpeg::Packet::empty();
    let mut distance = 0;
    while packet.read(&mut input).is_ok() {
        packet.rescale_ts(base, target);
        packet.set_pts(packet.pts().map(|at| at + distance));
        packet.set_dts(packet.pts());
        packet.set_stream(0);
        packet.write_interleaved(&mut output).unwrap();
        distance = gap_ms;
    }
    output.write_trailer().unwrap();
    path
}

fn picture(path: &Path, side: u32) {
    let mut writer = PictureWriter::single(path, (side, side)).unwrap();
    writer.write(&vec![[0; 4]; (side * side) as usize]).unwrap();
    writer.finish().unwrap();
}

fn sound_after_a_picture(folder: &Path, delay_ms: i64) -> PathBuf {
    ffmpeg::init().unwrap();
    let still = folder.join("still.png");
    picture(&still, 32);
    let path = folder.join("late.mkv");
    let mut inputs =
        [still, sound(folder, "source.wav")].map(|source| ffmpeg::format::input(&source).unwrap());
    let mut output = ffmpeg::format::output(&path).unwrap();
    for input in &inputs {
        let parameters = input.stream(0).unwrap().parameters();
        let id = parameters.id();
        output.add_stream(id).unwrap().set_parameters(parameters);
    }
    output.write_header().unwrap();
    for ((stream, delay), input) in [(0, 0), (1, delay_ms)].into_iter().zip(&mut inputs) {
        let mut packet = ffmpeg::Packet::empty();
        while packet.read(input).is_ok() {
            packet.set_pts(Some(delay));
            packet.set_dts(Some(delay));
            packet.set_stream(stream);
            packet.write_interleaved(&mut output).unwrap();
        }
    }
    output.write_trailer().unwrap();
    path
}

#[test]
fn a_sound_that_starts_after_more_than_an_hour_is_refused() {
    let folder = TempDir::new().unwrap();
    let minutes = |count: i64| sound_after_a_picture(folder.path(), count * 60_000);
    let read = |path: &Path| read_audio(path, None, MONO, &CancelFlag::default());
    let length = read(&minutes(50)).unwrap().len() / 8000;
    assert!((3000..=3002).contains(&length), "{length}");
    let path = minutes(20 * 60);
    assert!(matches!(read(&path), Err(MediaError::Unsupported(_))));
    let visited = visit_audio(&path, MONO, &CancelFlag::default(), |_, _| {});
    assert!(matches!(visited, Err(MediaError::Unsupported(_))));
}

#[test]
fn a_sound_with_impossible_times_is_refused_without_reserving_its_length() {
    let folder = TempDir::new().unwrap();
    let path = sound_with_a_gap(folder.path(), 1_000_000_000_000);
    assert!(read_audio(&path, None, MONO, &CancelFlag::default()).is_err());
}

#[test]
fn a_silence_of_more_than_an_hour_inside_a_sound_is_refused() {
    let folder = TempDir::new().unwrap();
    let minutes = |count: i64| sound_with_a_gap(folder.path(), count * 60_000);
    let read = |path: &Path| read_audio(path, None, MONO, &CancelFlag::default());
    let length = read(&minutes(50)).unwrap().len() / 8000;
    assert!((3000..=3002).contains(&length), "{length}");
    let path = minutes(70);
    assert!(matches!(read(&path), Err(MediaError::Unsupported(_))));
    let visited = visit_audio(&path, MONO, &CancelFlag::default(), |_, _| {});
    assert!(matches!(visited, Err(MediaError::Unsupported(_))));
    let range = TimeRange::new(TimeCode::ZERO, TimeCode::from_millis(2000)).unwrap();
    let part = read_audio(&path, Some(range), MONO, &CancelFlag::default());
    assert_eq!(part.unwrap().len(), 16_000);
}

#[test]
fn a_picture_stored_upside_down_has_readable_rows() {
    let folder = TempDir::new().unwrap();
    let path = upside_down_video(folder.path());
    let mut reader = VideoReader::open(&path).unwrap();
    let picture = reader.picture_at(TimeCode::ZERO).unwrap().unwrap();
    assert!((16..1024).contains(&picture.stride(0)));
    assert_eq!(picture.plane(0).len(), picture.stride(0) * 16);
}

#[test]
fn a_file_that_only_points_to_other_files_is_refused() {
    let folder = TempDir::new().unwrap();
    let other = sound(folder.path(), "other.wav");
    let address = other.display().to_string().replace('\\', "/");
    let playlist =
        format!("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\n{address}\n#EXT-X-ENDLIST\n");
    let mut opened = Vec::new();
    for (name, content) in [
        ("joined.mp4", "ffconcat version 1.0\nfile other.wav\n"),
        ("list.m3u8", &playlist),
    ] {
        let path = folder.path().join(name);
        std::fs::write(&path, content).unwrap();
        if let Ok(info) = Probe.probe(&path) {
            opened.push((name, info));
        }
    }
    assert!(opened.is_empty(), "{opened:?}");
}

fn sound_of_one_sample_per_second(folder: &Path) -> PathBuf {
    let part = |name: &[u8], body: &[u8]| {
        let length = u32::try_from(body.len()).unwrap();
        [name, &length.to_be_bytes(), body].concat()
    };
    let common = [
        &1_u16.to_be_bytes()[..],
        &2048_u32.to_be_bytes(),
        &16_u16.to_be_bytes(),
        &[0x3F, 0xFF, 0x80, 0, 0, 0, 0, 0, 0, 0],
    ]
    .concat();
    let body = [
        b"AIFF".to_vec(),
        part(b"COMM", &common),
        part(b"SSND", &[0; 8 + 4096]),
    ]
    .concat();
    let path = folder.join("slow.aiff");
    std::fs::write(&path, part(b"FORM", &body)).unwrap();
    path
}

fn mp2(rate: i32, level: i16) -> Vec<u8> {
    const LENGTH: usize = 1152;
    ffmpeg::init().unwrap();
    let codec = ffmpeg::encoder::find(ffmpeg::codec::Id::MP2).unwrap();
    let context = ffmpeg::codec::context::Context::new_with_codec(codec);
    let mut encoder = context.encoder().audio().unwrap();
    let stored = ffmpeg::format::Sample::I16(ffmpeg::format::sample::Type::Packed);
    encoder.set_rate(rate);
    encoder.set_time_base((1, rate));
    encoder.set_format(stored);
    encoder.set_channel_layout(ffmpeg::ChannelLayout::MONO);
    encoder.set_bit_rate(64_000);
    let mut encoder = encoder.open().unwrap();
    let mut frame = ffmpeg::frame::Audio::new(stored, LENGTH, ffmpeg::ChannelLayout::MONO);
    frame.set_rate(u32::try_from(rate).unwrap());
    for (index, bytes) in (0_i16..).zip(frame.data_mut(0).as_chunks_mut::<2>().0) {
        *bytes = (if index % 48 < 24 { level } else { -level }).to_ne_bytes();
    }
    let mut packet = ffmpeg::Packet::empty();
    let mut stream = Vec::new();
    for index in 0..40 {
        frame.set_pts(Some(index * i64::try_from(LENGTH).unwrap()));
        encoder.send_frame(&frame).unwrap();
        while encoder.receive_packet(&mut packet).is_ok() {
            stream.extend_from_slice(packet.data().unwrap());
        }
    }
    stream
}

#[test]
fn a_sound_that_changes_its_sample_rate_is_heard_to_the_end() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("changes.mp2");
    std::fs::write(&path, [mp2(48_000, 8000), mp2(44_100, 8000)].concat()).unwrap();
    let heard = read_audio(&path, None, MONO, &CancelFlag::default()).unwrap();
    let last = &heard[heard.len() - 4000..heard.len() - 1000];
    assert!(heard.len() > 15_000, "{}", heard.len());
    assert!(last.iter().any(|sample| sample.abs() > 0.1));
}

#[test]
fn a_sound_with_an_impossible_sample_rate_is_refused_without_reserving_its_length() {
    let folder = TempDir::new().unwrap();
    let path = sound_of_one_sample_per_second(folder.path());
    let format = AudioFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let range = TimeRange::new(TimeCode::ZERO, TimeCode::from_millis(1000)).unwrap();
    assert!(read_audio(&path, Some(range), format, &CancelFlag::default()).is_err());
}

#[test]
fn a_sound_with_impossible_values_only_gives_values_that_can_be_mixed() {
    let folder = TempDir::new().unwrap();
    let samples: Vec<_> = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, 0.5]
        .into_iter()
        .cycle()
        .take(8000)
        .flat_map(f32::to_le_bytes)
        .collect();
    let format = [
        &3_u16.to_le_bytes()[..],
        &1_u16.to_le_bytes(),
        &8000_u32.to_le_bytes(),
        &32_000_u32.to_le_bytes(),
        &4_u16.to_le_bytes(),
        &32_u16.to_le_bytes(),
    ]
    .concat();
    let body = [
        b"WAVE".to_vec(),
        chunk(*b"fmt ", &format),
        chunk(*b"data", &samples),
    ]
    .concat();
    let path = folder.path().join("impossible.wav");
    std::fs::write(&path, chunk(*b"RIFF", &body)).unwrap();
    let heard = read_audio(&path, None, MONO, &CancelFlag::default()).unwrap();
    assert!(heard.iter().all(|sample| sample.abs() <= 1000.0));
    assert!(heard.iter().any(|sample| (sample - 0.5).abs() < 1e-3));
}

#[test]
fn a_small_file_that_opens_as_a_huge_picture_is_refused_before_decoding() {
    let folder = TempDir::new().unwrap();
    let path = folder.path().join("bomb.png");
    let side = 40_000_u32.to_be_bytes();
    let header = [&b"IHDR"[..], &side, &side, &[8, 6, 0, 0, 0]].concat();
    let start = b"\x89PNG\r\n\x1a\n";
    let picture = [&start[..], &13_u32.to_be_bytes(), &header, &[0; 4]].concat();
    std::fs::write(&path, picture).unwrap();
    assert!(matches!(Probe.probe(&path), Err(MediaError::TooLarge)));
    assert!(matches!(
        VideoReader::open(&path),
        Err(MediaError::TooLarge)
    ));
}

#[test]
fn a_percent_sign_in_the_name_of_a_picture_is_only_a_name() {
    let folder = TempDir::new().unwrap();
    let saved = |name: &str, side: u32| {
        let path = folder.path().join(name);
        picture(&path, side);
        path
    };
    let wanted = saved("oferta 20%dto.png", 32);
    assert_eq!(Probe.probe(&wanted).unwrap().width, 32);
    saved("oferta 201to.png", 64);
    assert_eq!(Probe.probe(&wanted).unwrap().width, 32);
    let mut reader = VideoReader::open(&wanted).unwrap();
    let picture = reader.picture_at(TimeCode::ZERO).unwrap().unwrap();
    assert_eq!(picture.width(), 32);
}
