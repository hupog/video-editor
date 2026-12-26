#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Container {
    #[default]
    Mp4,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoCodec {
    #[default]
    H264,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    pub container: Container,
    pub codec: VideoCodec,
    pub video_bit_rate: usize,
}

impl Default for Encoding {
    fn default() -> Self {
        Self {
            container: Container::default(),
            codec: VideoCodec::default(),
            video_bit_rate: 12_000_000,
        }
    }
}
