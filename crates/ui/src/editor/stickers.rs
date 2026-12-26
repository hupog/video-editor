use super::{Editor, Message, STILL_SECONDS};
use crate::texts::Language;
use contracts::{
    AssetDto, JobId, JobOutcome, JobState, JobStatusDto, Result, TICKS_PER_SECOND,
    TimelineCommandDto,
};
use iced::Task;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Asked(i64),
    Chosen(i64, Option<PathBuf>),
    Started(i64, Result<JobId>),
    Placed(Uuid),
}

async fn choose() -> Option<PathBuf> {
    let dialog = rfd::AsyncFileDialog::new().add_filter("PNG, WebP", &["png", "webp"]);
    dialog.pick_file().await.map(|file| file.path().to_owned())
}

impl Editor {
    pub(super) fn sticker_changed(&mut self, event: Event, language: Language) -> Task<Message> {
        match event {
            Event::Asked(at) => Task::perform(choose(), move |path| {
                Message::Sticker(Event::Chosen(at, path))
            }),
            Event::Chosen(_, None) => Task::none(),
            Event::Chosen(at, Some(path)) => {
                let services = Arc::clone(&self.services);
                let id = self.project.id;
                let files = vec![path.to_string_lossy().into_owned()];
                Task::perform(
                    async move { services.import(id, files).await },
                    move |started| Message::Sticker(Event::Started(at, started)),
                )
            }
            Event::Started(at, Ok(job)) => {
                self.stickers.insert(job, at);
                self.watch(job)
            }
            Event::Started(_, Err(error)) => {
                self.fail(&error, language);
                Task::none()
            }
            Event::Placed(asset) => self.place_sticker(asset, self.playhead),
        }
    }

    pub(super) fn sticker_imported(&mut self, status: &JobStatusDto) -> Task<Message> {
        if matches!(status.state, JobState::Queued | JobState::Running { .. }) {
            return Task::none();
        }
        match (self.stickers.remove(&status.id), &status.state) {
            (
                Some(at),
                JobState::Succeeded {
                    outcome: JobOutcome::AssetsImported { assets },
                },
            ) => {
                let placed = assets.first();
                placed.map_or_else(Task::none, |asset| self.place_sticker(*asset, at))
            }
            _ => Task::none(),
        }
    }

    pub(super) fn offers_sticker(&self, asset: &AssetDto) -> bool {
        let is_picture = asset.has_video && asset.duration_ticks.is_none();
        is_picture && self.toolbox.shows("title.sticker")
    }

    fn place_sticker(&mut self, asset: Uuid, at_ticks: i64) -> Task<Message> {
        self.apply(vec![TimelineCommandDto::PlaceSticker {
            asset,
            at_ticks,
            duration_ticks: STILL_SECONDS * TICKS_PER_SECOND,
        }])
    }
}
