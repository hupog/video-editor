#![expect(clippy::unwrap_used, reason = "a failed setup must stop the test")]

use domain::{
    CancelFlag, Encoding, FrameRate, MediaKind, MediaProbe, TimeCode, TimeRange, VideoCodec,
};
use media_io::{AudioFormat, Mp4Writer, Nv12, Probe, VideoFormat, VideoReader, read_audio};
use std::path::{Path, PathBuf};

const SIZE: (u32, u32) = (320, 640);

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("media-io-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn write_seconds(writer: &mut Mp4Writer, seconds: usize) {
    let chroma = vec![128_u8; (SIZE.0 * SIZE.1 / 2) as usize];
    for frame in 0..seconds * 30 {
        let level = if frame % 30 < 3 { 235 } else { 16 };
        let luma = vec![level; (SIZE.0 * SIZE.1) as usize];
        writer
            .write_video(&Nv12 {
                luma: &luma,
                chroma: &chroma,
                stride: SIZE.0 as usize,
            })
            .unwrap();
        let sound: Vec<[f32; 2]> = (0..1600)
            .map(|index| {
                let loud = frame % 30 < 3 && index % 48 < 24;
                [if loud { 0.5 } else { 0.0 }; 2]
            })
            .collect();
        writer.write_audio(&sound).unwrap();
    }
}

fn create(path: &Path) -> Mp4Writer {
    create_with(path, VideoCodec::H264)
}

fn create_with(path: &Path, codec: VideoCodec) -> Mp4Writer {
    let encoding = Encoding {
        codec,
        ..Encoding::default()
    };
    Mp4Writer::create(
        path,
        VideoFormat {
            width: SIZE.0,
            height: SIZE.1,
            frame_rate: FrameRate::FPS_30,
            encoding,
        },
    )
    .unwrap()
}

#[test]
fn flashes_and_beeps_stay_together_after_encoding() {
    let folder = folder("sync");
    let path = folder.join("out.mp4");
    let mut writer = create(&path);
    write_seconds(&mut writer, 4);
    writer.finish().unwrap();

    let info = Probe.probe(&path).unwrap();
    assert_eq!(
        (info.kind, info.width, info.height),
        (MediaKind::Video, SIZE.0, SIZE.1)
    );
    let length = info.duration.unwrap().as_millis();
    assert!((3990..=4040).contains(&length), "duration {length} ms");

    let mut reader = VideoReader::open(&path).unwrap();
    for second in [2_i64, 0, 3, 1] {
        for (offset, bright) in [(0, true), (90, true), (110, false), (900, false)] {
            let time = TimeCode::from_millis(second * 1000 + offset);
            let picture = reader.picture_at(time).unwrap().unwrap();
            assert_eq!(
                picture.plane(0)[0] > 120,
                bright,
                "{second} s + {offset} ms"
            );
        }
    }

    let format = AudioFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let range = TimeRange::new(TimeCode::from_millis(1500), TimeCode::from_millis(2500)).unwrap();
    let sound = read_audio(&path, Some(range), format, &CancelFlag::default()).unwrap();
    assert_eq!(sound.len(), 96_000);
    let onset = sound.iter().position(|value| value.abs() > 0.2).unwrap() / 2;
    assert!(
        (23_800..=24_200).contains(&onset),
        "beep starts at sample {onset}"
    );
    drop(reader);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_abandoned_export_leaves_no_files() {
    let folder = folder("abandoned");
    let mut writer = create(&folder.join("out.mp4"));
    write_seconds(&mut writer, 1);
    drop(writer);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_text_file_is_reported_as_unsupported() {
    let folder = folder("text");
    let path = folder.join("notes.mp4");
    std::fs::write(&path, "this is not a video").unwrap();
    assert!(matches!(
        Probe.probe(&path),
        Err(domain::MediaError::Unsupported(_))
    ));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_enormous_photo_is_reduced_to_what_the_gpu_accepts() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("panorama.ppm");
    let mut data = b"P6\n12000 300\n255\n".to_vec();
    data.resize(data.len() + 12_000 * 300 * 3, 200);
    std::fs::write(&path, data).unwrap();
    let mut reader = media_io::VideoReader::open(&path).unwrap();
    let picture = reader.picture_at(TimeCode::ZERO).unwrap().unwrap();
    assert_eq!((picture.width(), picture.height()), (8192, 204));
}

#[test]
fn a_sound_of_another_rate_is_read_in_its_place_and_whole() {
    let folder = tempfile::tempdir().unwrap();
    for rate in [22_050_u32, 44_100, 96_000] {
        let path = folder.path().join(format!("{rate}.wav"));
        let clicks = (0..rate * 4).map(|index| {
            let is_click = index % rate < rate / 100;
            if is_click { 16_000_i16 } else { 0 }
        });
        let samples: Vec<u8> = clicks.flat_map(i16::to_le_bytes).collect();
        let size = u32::try_from(samples.len()).unwrap();
        let mut file = b"RIFF".to_vec();
        file.extend((size + 36).to_le_bytes());
        file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        file.extend(rate.to_le_bytes());
        file.extend((rate * 2).to_le_bytes());
        file.extend(b"\x02\0\x10\0data");
        file.extend(size.to_le_bytes());
        file.extend(samples);
        std::fs::write(&path, file).unwrap();
        let format = AudioFormat {
            sample_rate: 48_000,
            channels: 1,
        };
        let sound = read_audio(&path, None, format, &CancelFlag::default()).unwrap();
        assert!(
            sound.len().abs_diff(192_000) <= 100,
            "{rate}: {}",
            sound.len()
        );
        for second in 0..4_usize {
            let from = second * 48_000;
            let near = &sound[from.saturating_sub(4800)..from + 4800];
            let start = near.iter().position(|level| *level > 0.2).unwrap();
            let start = i64::try_from(start + from.saturating_sub(4800)).unwrap();
            let away = start - i64::try_from(from).unwrap();
            assert!(
                away.abs() <= 10,
                "{rate}: click {second} is {away} samples away"
            );
        }
    }
}

#[test]
fn playing_backwards_shows_the_same_frames_as_forwards() {
    let folder = folder("backwards");
    let path = folder.join("out.mp4");
    let mut writer = create(&path);
    let chroma = vec![128_u8; (SIZE.0 * SIZE.1 / 2) as usize];
    for frame in 0..180_u32 {
        let level = u8::try_from(20 + frame * 37 % 200).unwrap();
        let luma = vec![level; (SIZE.0 * SIZE.1) as usize];
        let picture = Nv12 {
            luma: &luma,
            chroma: &chroma,
            stride: SIZE.0 as usize,
        };
        writer.write_video(&picture).unwrap();
        writer.write_audio(&[[0.0; 2]; 1600]).unwrap();
    }
    writer.finish().unwrap();

    let at = |frame: i64| FrameRate::FPS_30.time_of_frame(frame) + TimeCode::from_millis(1);
    let mut reader = VideoReader::open(&path).unwrap();
    let mut level = |frame| reader.picture_at(at(frame)).unwrap().unwrap().plane(0)[0];
    let forwards: Vec<_> = (0..180).map(&mut level).collect();
    for frame in (0..180).rev() {
        let expected = forwards[usize::try_from(frame).unwrap()];
        assert_eq!(level(frame), expected, "frame {frame}");
    }
    for frame in [60, 59, 59, 58, 59, 60, 61, 10, 9, 150, 149, 0] {
        let expected = forwards[usize::try_from(frame).unwrap()];
        assert_eq!(level(frame), expected, "frame {frame}");
    }
    drop(reader);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn thumbnails_of_one_reader_are_the_ones_of_a_new_reader() {
    let folder = folder("thumbnails");
    let path = folder.join("out.mp4");
    let mut writer = create(&path);
    let chroma = vec![128_u8; (SIZE.0 * SIZE.1 / 2) as usize];
    for frame in 0..360_u32 {
        let luma: Vec<u8> = (0..SIZE.0 * SIZE.1)
            .map(|index| if index % SIZE.0 < frame { 235 } else { 16 })
            .collect();
        let picture = Nv12 {
            luma: &luma,
            chroma: &chroma,
            stride: SIZE.0 as usize,
        };
        writer.write_video(&picture).unwrap();
    }
    writer.finish().unwrap();
    let mut reader = VideoReader::open_with_threads(&path, 2).unwrap();
    let times = [
        0, 400, 1400, 1433, 4900, 5000, 5900, 9100, 9200, 3000, 3100, 11_900, 20_000, 500,
    ];
    for time in times.map(TimeCode::from_millis) {
        let again = reader.thumbnail_at(time, 72).unwrap().unwrap();
        let mut fresh = VideoReader::open(&path).unwrap();
        fresh.picture_at(time).unwrap();
        let shown = fresh.current().unwrap().time;
        assert_eq!(reader.current().unwrap().time, shown, "{time:?}");
        let mut fresh = VideoReader::open(&path).unwrap();
        let expected = fresh.thumbnail_at(time, 72).unwrap().unwrap();
        assert!(again.rgba == expected.rgba, "{time:?}");
    }
    let at = |millis| TimeCode::from_millis(millis);
    reader.picture_at(at(5000)).unwrap();
    for millis in [4900, 4800, 4700] {
        reader.picture_at(at(millis)).unwrap();
    }
    let again = reader.thumbnail_at(at(4850), 72).unwrap().unwrap();
    let mut fresh = VideoReader::open(&path).unwrap();
    let expected = fresh.thumbnail_at(at(4850), 72).unwrap().unwrap();
    assert!(again.rgba == expected.rgba, "after playing backwards");
    drop((reader, fresh));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn h265_shows_the_same_pictures_with_any_encoder() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.mp4");
    let mut writer = create_with(&path, VideoCodec::H265);
    println!("encoder: {}", writer.encoder_name());
    write_seconds(&mut writer, 2);
    writer.finish().unwrap();
    let mut reader = VideoReader::open(&path).unwrap();
    for (moment, bright) in [(50, true), (500, false), (1050, true), (1900, false)] {
        let picture = reader.picture_at(TimeCode::from_millis(moment)).unwrap();
        let picture = picture.unwrap();
        assert_eq!(picture.plane(0)[0] > 120, bright, "{moment}");
        assert!(picture.plane(1)[0].abs_diff(128) <= 2);
    }
}
