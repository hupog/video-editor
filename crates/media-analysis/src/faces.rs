use domain::{Face, MediaError};
use std::io::Cursor;
use std::sync::Arc;
use tract_onnx::prelude::*;

const MODEL: &[u8] = include_bytes!("../models/face_detection_yunet_2023mar.onnx");
const STRIDES: [u16; 3] = [8, 16, 32];
const CERTAINTY: f32 = 0.7;
const OPAQUE: usize = 4;

pub const FACE_INPUT: u16 = 640;

pub struct FaceDetector {
    model: Arc<TypedRunnableModel>,
}

fn failed(error: TractError) -> MediaError {
    MediaError::Failed {
        context: "find faces".into(),
        source: error.into(),
    }
}

impl FaceDetector {
    pub fn load() -> Result<Self, MediaError> {
        let side = usize::from(FACE_INPUT);
        let model = tract_onnx::onnx()
            .model_for_read(&mut Cursor::new(MODEL))
            .and_then(|model| model.with_input_fact(0, f32::fact([1, 3, side, side]).into()))
            .and_then(InferenceModelExt::into_optimized)
            .and_then(TypedModel::into_runnable)
            .map_err(failed)?;
        Ok(Self { model })
    }

    pub fn find(&self, rgba: &[u8], width: u16, height: u16) -> Result<Vec<Face>, MediaError> {
        let side = usize::from(FACE_INPUT);
        let columns = usize::from(width);
        let mut input = vec![0.0_f32; 3 * side * side];
        for (y, row) in rgba.chunks_exact(columns * OPAQUE).take(side).enumerate() {
            for (x, pixel) in row.as_chunks::<OPAQUE>().0.iter().take(side).enumerate() {
                for channel in 0..3 {
                    input[channel * side * side + y * side + x] = f32::from(pixel[2 - channel]);
                }
            }
        }
        let input = Tensor::from_shape(&[1, 3, side, side], &input).map_err(failed)?;
        let outputs = self.model.run(tvec!(input.into())).map_err(failed)?;
        let values = |index: usize| {
            outputs[index]
                .to_plain_array_view::<f32>()
                .map(|view| view.iter().copied().collect::<Vec<_>>())
                .map_err(failed)
        };
        let mut found: Vec<(f32, Face)> = Vec::new();
        for (level, stride) in STRIDES.into_iter().enumerate() {
            let cells = FACE_INPUT / stride;
            let (classes, objects, boxes) =
                (values(level)?, values(level + 3)?, values(level + 6)?);
            let places = (0..cells).flat_map(|row| (0..cells).map(move |column| (column, row)));
            for (index, (column, row)) in places.enumerate() {
                let certainty = (classes[index] * objects[index]).max(0.0).sqrt();
                if certainty < CERTAINTY {
                    continue;
                }
                let cell = &boxes[index * 4..index * 4 + 4];
                let step = f32::from(stride);
                found.push((
                    certainty,
                    Face {
                        x: (f32::from(column) + cell[0]) * step / f32::from(width),
                        y: (f32::from(row) + cell[1]) * step / f32::from(height),
                        width: cell[2].exp() * step / f32::from(width),
                    },
                ));
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut faces: Vec<Face> = Vec::new();
        for (_, face) in found {
            let repeated = |known: &Face| {
                (known.x - face.x).abs() < known.width / 2.0
                    && (known.y - face.y).abs() < known.width
            };
            if !faces.iter().any(repeated) {
                faces.push(face);
            }
        }
        Ok(faces)
    }
}
