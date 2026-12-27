use domain::{Asset, CancelFlag, Face, FaceFinder, MediaError, TimeCode};
use media_analysis::{FACE_INPUT, FaceDetector};
use media_io::VideoReader;
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Default)]
pub struct LocalFaces {
    detector: Mutex<Option<Arc<FaceDetector>>>,
}

impl LocalFaces {
    fn detector(&self) -> Result<Arc<FaceDetector>, MediaError> {
        let mut loaded = self.detector.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(detector) = &*loaded {
            return Ok(Arc::clone(detector));
        }
        let detector = Arc::new(FaceDetector::load()?);
        *loaded = Some(Arc::clone(&detector));
        Ok(detector)
    }
}

impl FaceFinder for LocalFaces {
    fn faces(
        &self,
        asset: &Asset,
        times: &[TimeCode],
        cancel: &CancelFlag,
    ) -> Result<Vec<Vec<Face>>, MediaError> {
        let detector = self.detector()?;
        let mut reader = VideoReader::open(&asset.path)?;
        let mut found = Vec::with_capacity(times.len());
        for time in times {
            if cancel.is_cancelled() {
                return Err(MediaError::Cancelled);
            }
            reader.picture_at(*time)?;
            let faces = match reader.upright_within(FACE_INPUT)? {
                Some(image) => {
                    let side = |length| u16::try_from(length).unwrap_or(FACE_INPUT);
                    detector.find(&image.rgba, side(image.width), side(image.height))?
                }
                None => Vec::new(),
            };
            found.push(faces);
        }
        Ok(found)
    }
}
