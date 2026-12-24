mod align;
mod scenes;
mod silence;
mod speech;

pub use align::align;
pub use scenes::SceneDetector;
pub use silence::{pauses, silences};
pub use speech::Transcriber;

pub const SAMPLE_RATE: u32 = 16_000;
