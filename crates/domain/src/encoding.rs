#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Container {
    #[default]
    Mp4,
    Mov,
    Wav,
    M4a,
    Images,
    Image,
}

impl Container {
    pub const fn has_picture(self) -> bool {
        !matches!(self, Self::Wav | Self::M4a)
    }

    pub const fn has_sound(self) -> bool {
        !matches!(self, Self::Images | Self::Image)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProRes {
    Proxy,
    Lt,
    Standard,
    Hq,
    FourFours,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DnxHr {
    Lb,
    Sq,
    Hq,
    Hqx,
    FourFours,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoCodec {
    #[default]
    H264,
    H265,
    H265TenBits,
    ProRes(ProRes),
    DnxHr(DnxHr),
}

impl VideoCodec {
    pub const ALL: [Self; 13] = [
        Self::H264,
        Self::H265,
        Self::H265TenBits,
        Self::ProRes(ProRes::Proxy),
        Self::ProRes(ProRes::Lt),
        Self::ProRes(ProRes::Standard),
        Self::ProRes(ProRes::Hq),
        Self::ProRes(ProRes::FourFours),
        Self::DnxHr(DnxHr::Lb),
        Self::DnxHr(DnxHr::Sq),
        Self::DnxHr(DnxHr::Hq),
        Self::DnxHr(DnxHr::Hqx),
        Self::DnxHr(DnxHr::FourFours),
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DynamicRange {
    #[default]
    Sdr,
    Hlg,
    Pq,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Encoding {
    pub container: Container,
    pub codec: VideoCodec,
    pub video_bit_rate: usize,
    pub sample_rate: u32,
    pub range: DynamicRange,
}

impl Default for Encoding {
    fn default() -> Self {
        Self {
            container: Container::default(),
            codec: VideoCodec::default(),
            video_bit_rate: 12_000_000,
            sample_rate: 48_000,
            range: DynamicRange::default(),
        }
    }
}
