use nnnoiseless::DenoiseState;

const FULL_SCALE: f32 = 32_768.0;

pub fn clean_voice(samples: &mut [f32], channels: usize) {
    const FRAME: usize = DenoiseState::FRAME_SIZE;
    let length = samples.len() / channels.max(1);
    for channel in 0..channels {
        let mut state = DenoiseState::new();
        let mut input = [0.0_f32; FRAME];
        let mut output = [0.0_f32; FRAME];
        for block in 0..=length.div_ceil(FRAME) {
            for (offset, value) in input.iter_mut().enumerate() {
                let index = (block * FRAME + offset) * channels + channel;
                *value = samples.get(index).copied().unwrap_or(0.0) * FULL_SCALE;
            }
            state.process_frame(&mut output, &input);
            let Some(previous) = block.checked_sub(1) else {
                continue;
            };
            for (offset, value) in output.iter().enumerate() {
                let index = (previous * FRAME + offset) * channels + channel;
                if let Some(sample) = samples.get_mut(index) {
                    *sample = value / FULL_SCALE;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(samples: &[f32]) -> f32 {
        samples.iter().map(|value| value * value).sum::<f32>()
    }

    #[test]
    fn steady_noise_is_lowered_and_the_length_is_kept() {
        let mut seed = 1_u32;
        let mut samples: Vec<f32> = (0..240_001)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let byte = u8::try_from(seed >> 24).unwrap();
                (f32::from(byte) / 255.0 - 0.5) * 0.05
            })
            .collect();
        let before = energy(&samples[192_000..]);
        clean_voice(&mut samples, 1);
        assert_eq!(samples.len(), 240_001);
        let left = energy(&samples[192_000..]) / before;
        assert!(left < 0.1, "{left} of the noise is left");
    }
}
