use audio::{BEAT_RATE, LONGEST_MUSIC, beats};
use domain::{
    Analysis, Asset, CancelFlag, MediaAnalyzer, MediaError, MediaKind, TimeCode, TimeRange,
};
use media_analysis::{SAMPLE_RATE, SceneDetector, Transcriber, align, pauses, silences};
use media_io::{AudioFormat, Depth, Picture, VideoReader, read_audio};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::ScopedJoinHandle;
use std::time::{Duration, Instant};

const SPEECH: AudioFormat = AudioFormat {
    sample_rate: SAMPLE_RATE,
    channels: 1,
};
const BREATH: TimeCode = TimeCode::from_millis(160);
const REPORT_EVERY: Duration = Duration::from_millis(100);

pub struct LocalAnalyzer {
    model: Option<PathBuf>,
    transcriber: Mutex<Option<Arc<Transcriber>>>,
}

impl LocalAnalyzer {
    pub const fn new(model: Option<PathBuf>) -> Self {
        Self {
            model,
            transcriber: Mutex::new(None),
        }
    }

    pub(crate) fn check_model(&self) -> Result<&Path, MediaError> {
        let model = self.model.as_deref().filter(|model| model.is_file());
        model.ok_or(MediaError::NoSpeechModel)
    }

    pub(crate) fn write_down(
        &self,
        samples: &[f32],
        cancel: &CancelFlag,
    ) -> Result<String, MediaError> {
        let transcript = self.transcriber()?.transcribe(samples, cancel, |_| {})?;
        let spoken: Vec<_> = transcript
            .segments
            .iter()
            .map(|segment| segment.text.trim())
            .collect();
        Ok(spoken.join(" "))
    }

    fn transcriber(&self) -> Result<Arc<Transcriber>, MediaError> {
        let mut loaded = self
            .transcriber
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(transcriber) = &*loaded {
            return Ok(Arc::clone(transcriber));
        }
        let transcriber = Arc::new(Transcriber::load(self.check_model()?)?);
        *loaded = Some(Arc::clone(&transcriber));
        Ok(transcriber)
    }

    fn listen(
        &self,
        path: &Path,
        cancel: &CancelFlag,
        percent: &Arc<AtomicU32>,
    ) -> Result<Analysis, MediaError> {
        let started = Instant::now();
        let samples = read_audio(path, None, SPEECH, cancel)?;
        let decoded = started.elapsed();
        let transcriber = self.transcriber()?;
        let loaded = started.elapsed();
        let percent = Arc::clone(percent);
        let transcript = transcriber.transcribe(&samples, cancel, move |value| {
            percent.store(value.to_bits(), Ordering::Relaxed);
        })?;
        tracing::info!(?decoded, ?loaded, total = ?started.elapsed(), "speech analyzed");
        Ok(Analysis {
            silences: silences(&samples),
            transcript: align(&transcript, &pauses(&samples, BREATH)),
            scene_cuts: Vec::new(),
            beats: Some(rhythm(&samples, cancel)?),
        })
    }
}

fn rhythm(samples: &[f32], cancel: &CancelFlag) -> Result<Vec<TimeCode>, MediaError> {
    const { assert!(SAMPLE_RATE == BEAT_RATE) };
    beats(samples, cancel).ok_or(MediaError::Cancelled)
}

pub(crate) fn brightness(picture: &Picture) -> (Cow<'_, [u8]>, usize) {
    match picture.depth {
        Depth::Eight => (picture.plane(0).into(), picture.stride(0)),
        Depth::Ten => {
            let samples = picture.plane(0).as_chunks::<2>().0.iter();
            let reduced: Vec<u8> = samples
                .map(|sample| (u16::from_le_bytes(*sample) >> 2).to_le_bytes()[0])
                .collect();
            (reduced.into(), picture.stride(0) / 2)
        }
    }
}

fn watch(path: &Path, cancel: &CancelFlag) -> Result<Vec<TimeCode>, MediaError> {
    let started = Instant::now();
    let mut reader = VideoReader::open(path)?;
    let mut detector = SceneDetector::default();
    while let Some(picture) = reader.next_picture()? {
        if cancel.is_cancelled() {
            return Err(MediaError::Cancelled);
        }
        let width = picture.width() as usize;
        let (light, stride) = brightness(picture);
        detector.push(picture.time, &light, stride, width);
    }
    tracing::info!(total = ?started.elapsed(), "scenes analyzed");
    Ok(detector.finish())
}

fn join<T>(thread: ScopedJoinHandle<'_, Result<T, MediaError>>) -> Result<T, MediaError> {
    thread.join().unwrap_or_else(|_| {
        Err(MediaError::Failed {
            context: "analyze the file".into(),
            source: "an analysis thread stopped unexpectedly".into(),
        })
    })
}

impl MediaAnalyzer for LocalAnalyzer {
    fn analyze(
        &self,
        asset: &Asset,
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<Analysis, MediaError> {
        let percent = Arc::new(AtomicU32::new(0));
        std::thread::scope(|scope| {
            let speech = scope.spawn(|| {
                if asset.info.has_audio {
                    self.listen(&asset.path, cancel, &percent)
                } else {
                    Ok(Analysis::default())
                }
            });
            let scenes = scope.spawn(|| {
                if asset.info.kind == MediaKind::Video {
                    watch(&asset.path, cancel)
                } else {
                    Ok(Vec::new())
                }
            });
            while !(speech.is_finished() && scenes.is_finished()) {
                progress(f32::from_bits(percent.load(Ordering::Relaxed)) * 0.99);
                std::thread::sleep(REPORT_EVERY);
            }
            let scene_cuts = join(scenes);
            let mut analysis = join(speech)?;
            analysis.scene_cuts = scene_cuts?;
            Ok(analysis)
        })
    }

    fn beats(&self, asset: &Asset, cancel: &CancelFlag) -> Result<Vec<TimeCode>, MediaError> {
        let length = asset
            .info
            .duration
            .map_or(LONGEST_MUSIC, |own| own.min(LONGEST_MUSIC));
        let Ok(range) = TimeRange::new(TimeCode::ZERO, length) else {
            return Ok(Vec::new());
        };
        if !asset.info.has_audio {
            return Ok(Vec::new());
        }
        rhythm(
            &read_audio(&asset.path, Some(range), SPEECH, cancel)?,
            cancel,
        )
    }
}
