mod scenes;
mod silence;
mod speech;

pub use scenes::SceneDetector;
pub use silence::silences;
pub use speech::Transcriber;

pub const SAMPLE_RATE: u32 = 16_000;
