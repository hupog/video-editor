use nnnoiseless::DenoiseState;

const FULL_SCALE: f32 = 32_768.0;

pub struct VoiceCleaner {
    channels: [Box<DenoiseState<'static>>; 2],
}

impl Default for VoiceCleaner {
    fn default() -> Self {
        Self {
            channels: [DenoiseState::new(), DenoiseState::new()],
        }
    }
}

impl VoiceCleaner {
    pub const FRAME: usize = DenoiseState::FRAME_SIZE;

    pub fn previous_cleaned(&mut self, frame: &[[f32; 2]]) -> [[f32; 2]; Self::FRAME] {
        let mut cleaned = [[0.0; 2]; Self::FRAME];
        for (channel, state) in self.channels.iter_mut().enumerate() {
            let mut input = [0.0; Self::FRAME];
            let mut output = [0.0; Self::FRAME];
            for (to, from) in input.iter_mut().zip(frame) {
                *to = from[channel] * FULL_SCALE;
            }
            state.process_frame(&mut output, &input);
            for (to, from) in cleaned.iter_mut().zip(&output) {
                to[channel] = from / FULL_SCALE;
            }
        }
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(samples: &[[f32; 2]]) -> f32 {
        samples.iter().flatten().map(|value| value * value).sum()
    }

    #[test]
    fn steady_noise_is_lowered() {
        let mut seed = 1_u32;
        let noise: Vec<_> = (0..240_000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let byte = u8::try_from(seed >> 24).unwrap();
                [(f32::from(byte) / 255.0 - 0.5) * 0.05; 2]
            })
            .collect();
        let mut cleaner = VoiceCleaner::default();
        let speech: Vec<_> = noise
            .chunks(VoiceCleaner::FRAME)
            .flat_map(|frame| cleaner.previous_cleaned(frame))
            .collect();
        let left = energy(&speech[192_000..]) / energy(&noise[192_000..]);
        assert!(left < 0.1, "{left} of the noise is left");
    }
}
