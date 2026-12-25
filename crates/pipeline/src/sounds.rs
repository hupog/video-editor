use audio::{SYNC_RATE, SoundPrint, offsets};
use domain::{Asset, CancelFlag, MediaError, SoundMatcher, TimeCode};
use media_io::{AudioFormat, read_audio};

const FORMAT: AudioFormat = AudioFormat {
    sample_rate: SYNC_RATE,
    channels: 1,
};
const AT_ONCE: usize = 4;
const LISTENING_SHARE: f32 = 0.95;

#[derive(Clone, Copy, Debug, Default)]
pub struct LocalSounds;

fn listen(asset: &Asset, cancel: &CancelFlag) -> Result<SoundPrint, MediaError> {
    read_audio(&asset.path, None, FORMAT, cancel).map(|samples| SoundPrint::of(&samples))
}

impl SoundMatcher for LocalSounds {
    fn offsets(
        &self,
        recordings: &[Asset],
        cancel: &CancelFlag,
        progress: &dyn Fn(f32),
    ) -> Result<Vec<TimeCode>, MediaError> {
        let share = recordings
            .len()
            .try_into()
            .map_or(1.0, |count: u16| LISTENING_SHARE / f32::from(count.max(1)));
        let mut prints = Vec::with_capacity(recordings.len());
        let mut done = 0.0;
        for group in recordings.chunks(AT_ONCE) {
            std::thread::scope(|scope| {
                let threads: Vec<_> = group
                    .iter()
                    .map(|asset| scope.spawn(|| listen(asset, cancel)))
                    .collect();
                for thread in threads {
                    prints.push(thread.join().unwrap_or_else(|_| {
                        Err(MediaError::Failed {
                            context: "listen to the recordings".into(),
                            source: "a thread stopped unexpectedly".into(),
                        })
                    })?);
                    done += share;
                    progress(done);
                }
                Ok(())
            })?;
        }
        offsets(&prints).map_err(|missing| {
            let name = recordings[missing].path.file_name().unwrap_or_default();
            MediaError::NoSharedSound(name.to_string_lossy().into_owned())
        })
    }
}
