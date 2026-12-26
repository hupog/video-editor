use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SteadyDto {
    pub strength_percent: f32,
    pub zoom_percent: f32,
    pub is_measured: bool,
    pub is_too_shaky: bool,
}

impl SteadyDto {
    pub const USUAL_STRENGTH: f32 = 50.0;
}
