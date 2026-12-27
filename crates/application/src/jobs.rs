use crate::assistant;
use crate::facade::Events;
use contracts::{
    BoxStream, IntegrationEvent, JobId, JobKind, JobOutcome, JobState, JobStatusDto, Result,
    ServiceError,
};
use domain::CancelFlag;
use futures_util::{StreamExt, stream};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::{Semaphore, watch};
use tokio_stream::wrappers::WatchStream;
use uuid::Uuid;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Lane {
    Heavy,
    Network,
    Preview,
}

struct Job {
    cancel: CancelFlag,
    status: watch::Sender<JobStatusDto>,
}

#[derive(Clone)]
pub(crate) struct JobHandle {
    pub(crate) cancel: CancelFlag,
    status: watch::Sender<JobStatusDto>,
}

impl JobHandle {
    pub(crate) fn progress(&self, value: f32) {
        self.status.send_if_modified(|status| {
            let changed = match status.state {
                JobState::Running { progress } => (value - progress).abs() >= 0.01,
                _ => !status.state.is_final(),
            };
            if changed {
                status.state = JobState::Running { progress: value };
            }
            changed
        });
    }
}

pub(crate) struct Jobs {
    entries: Mutex<HashMap<JobId, Job>>,
    heavy: Arc<Semaphore>,
    network: Arc<Semaphore>,
    preview: Arc<Semaphore>,
    events: Arc<Events>,
}

impl Jobs {
    pub(crate) fn new(events: Arc<Events>) -> Self {
        Self {
            entries: Mutex::default(),
            heavy: Arc::new(Semaphore::new(1)),
            network: Arc::new(Semaphore::new(4)),
            preview: Arc::new(Semaphore::new(1)),
            events,
        }
    }

    pub(crate) fn spawn<F, Fut>(&self, kind: JobKind, lane: Lane, work: F) -> JobId
    where
        F: FnOnce(JobHandle) -> Fut + Send + 'static,
        Fut: Future<Output = Result<JobOutcome>> + Send,
    {
        let id = JobId(Uuid::now_v7());
        let cancel = CancelFlag::default();
        let (status, _) = watch::channel(JobStatusDto {
            id,
            kind,
            state: JobState::Queued,
        });
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                id,
                Job {
                    cancel: cancel.clone(),
                    status: status.clone(),
                },
            );
        let lane = match lane {
            Lane::Heavy => Arc::clone(&self.heavy),
            Lane::Network => Arc::clone(&self.network),
            Lane::Preview => Arc::clone(&self.preview),
        };
        let events = Arc::clone(&self.events);
        let handle = JobHandle {
            cancel: cancel.clone(),
            status: status.clone(),
        };
        tokio::spawn(async move {
            let permit = tokio::select! {
                biased;
                () = assistant::cancelled(&cancel) => None,
                permit = lane.acquire_owned() => permit.ok(),
            };
            let result = if permit.is_some() {
                handle.progress(0.0);
                work(handle).await
            } else {
                Err(ServiceError::Cancelled)
            };
            let state = match result {
                Ok(outcome) => JobState::Succeeded { outcome },
                Err(ServiceError::Cancelled) => JobState::Cancelled,
                Err(error) => JobState::Failed { error },
            };
            status.send_modify(|status| status.state = state.clone());
            events.publish(IntegrationEvent::JobFinished { job: id, state });
        });
        id
    }

    pub(crate) fn is_working(&self, kind: JobKind) -> bool {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .map(|job| job.status.borrow())
            .any(|status| status.kind == kind && !status.state.is_final())
    }

    fn with<T>(&self, id: JobId, action: impl FnOnce(&Job) -> T) -> Result<T> {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .map(action)
            .ok_or_else(|| ServiceError::NotFound {
                entity: "job".into(),
            })
    }

    pub(crate) fn status(&self, id: JobId) -> Result<JobStatusDto> {
        self.with(id, |job| job.status.borrow().clone())
    }

    pub(crate) fn cancel(&self, id: JobId) -> Result<()> {
        self.with(id, |job| job.cancel.cancel())
    }

    pub(crate) fn watch(&self, id: JobId) -> Result<BoxStream<JobStatusDto>> {
        self.with(id, |job| {
            let updates = WatchStream::new(job.status.subscribe());
            let until_final = stream::unfold(Some(updates), |updates| async {
                let mut updates = updates?;
                let status = updates.next().await?;
                let more = (!status.state.is_final()).then_some(updates);
                Some((status, more))
            });
            Box::pin(until_final) as BoxStream<_>
        })
    }
}
