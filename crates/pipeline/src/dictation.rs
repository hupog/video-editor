use crate::analyzer::LocalAnalyzer;
use audio::{RecordError, Recorder, SPEECH_RATE};
use domain::{CancelFlag, Dictation, MediaError};
use std::sync::{Arc, Mutex, PoisonError};

const SHORTEST_SAMPLES: usize = SPEECH_RATE as usize * 11 / 10;

pub struct LocalDictation {
    analyzer: Arc<LocalAnalyzer>,
    recording: Mutex<Option<Recorder>>,
}

fn failed(error: RecordError) -> MediaError {
    match error {
        RecordError::NoDevice => MediaError::NoMicrophone,
        other => MediaError::Failed {
            context: "record the microphone".into(),
            source: Box::new(other),
        },
    }
}

impl LocalDictation {
    pub const fn new(analyzer: Arc<LocalAnalyzer>) -> Self {
        Self {
            analyzer,
            recording: Mutex::new(None),
        }
    }

    fn take(&self) -> Option<Recorder> {
        self.recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

impl Dictation for LocalDictation {
    fn start(&self) -> Result<(), MediaError> {
        self.analyzer.check_model()?;
        let recorder = Recorder::start().map_err(failed)?;
        *self
            .recording
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(recorder);
        Ok(())
    }

    fn finish(&self) -> Result<String, MediaError> {
        let Some(recorder) = self.take() else {
            return Ok(String::new());
        };
        let mut samples = recorder.finish().map_err(failed)?;
        samples.resize(samples.len().max(SHORTEST_SAMPLES), 0.0);
        self.analyzer.write_down(&samples, &CancelFlag::default())
    }

    fn cancel(&self) {
        if let Some(Err(error)) = self.take().map(Recorder::finish) {
            tracing::warn!(%error, "the recording was not closed cleanly");
        }
    }
}
