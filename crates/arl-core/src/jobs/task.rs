use std::marker::PhantomData;
use std::mem;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use arl_net::{Cancelled, Http, WorkContext};

use super::lanes::{Event, JobControl, Lanes};
use super::{JobFailure, JobId, Progress, Stage, WaitReason};

/// Work that can be queued, paused and cancelled (Command): plain input, `Update`s while running, `Done` at the end.
///
/// A task that stops at a cancelled checkpoint returns any value; its job ends as cancelled.
pub trait Task: Send + 'static {
    type Update: Send + 'static;
    type Done: Send + 'static;
    fn run(self: Box<Self>, ctx: &TaskContext<Self::Update>) -> Self::Done;

    /// The failure a result stands for: the job ends as `Failed` with it instead of `Done`.
    fn failure(_done: &Self::Done) -> Option<JobFailure>
    where
        Self: Sized,
    {
        None
    }
}

/// What a running task can do with its job.
pub struct TaskContext<U> {
    job: JobId,
    control: Arc<JobControl>,
    lanes: Arc<Lanes>,
    progress: Mutex<Sending>,
    update: PhantomData<fn(U)>,
}

/// The progress to send, whether the rate limit holds it back, and when progress was sent last.
#[derive(Default)]
struct Sending {
    progress: Progress,
    held: bool,
    sent: Option<Instant>,
}

impl<U: Send + 'static> TaskContext<U> {
    pub(crate) fn new(job: JobId, control: Arc<JobControl>, lanes: Arc<Lanes>) -> TaskContext<U> {
        TaskContext {
            job,
            control,
            lanes,
            progress: Mutex::new(Sending::default()),
            update: PhantomData,
        }
    }

    /// Waits while the job is paused; an error when it is cancelled.
    pub fn checkpoint(&self) -> Result<(), Cancelled> {
        self.control.checkpoint()
    }

    /// Sent at most 10 times a second; the last value is not lost.
    pub fn progress(&self, done: u64, total: Option<u64>) {
        self.update(|progress| (progress.done, progress.total) = (done, total));
    }

    /// What the job is doing now; sent with its progress, a stage of another kind at once.
    pub fn set_stage(&self, stage: Stage) {
        self.update(|progress| progress.stage = stage);
    }

    fn update(&self, change: impl FnOnce(&mut Progress)) {
        const INTERVAL: Duration = Duration::from_millis(100);
        let now = Instant::now();
        let mut state = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        let stage = mem::discriminant(&state.progress.stage);
        change(&mut state.progress);
        if stage == mem::discriminant(&state.progress.stage)
            && state
                .sent
                .is_some_and(|sent| now.duration_since(sent) < INTERVAL)
        {
            state.held = true;
            return;
        }
        (state.held, state.sent) = (false, Some(now));
        let progress = state.progress;
        drop(state);
        self.lanes.send(self.job, Event::Progress(progress));
    }

    pub fn send(&self, update: U) {
        self.lanes.send(self.job, Event::Update(Box::new(update)));
    }

    /// Shows why the job waits; none when it goes on.
    pub fn waiting(&self, reason: Option<WaitReason>) {
        self.lanes.send(self.job, Event::Waiting(reason));
    }

    /// Sends the progress the rate limit held back.
    pub(crate) fn flush(&self) {
        let mut state = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        if mem::take(&mut state.held) {
            let progress = state.progress;
            drop(state);
            self.lanes.send(self.job, Event::Progress(progress));
        }
    }
}

impl<U: Send + 'static> WorkContext for TaskContext<U> {
    fn http(&self) -> &dyn Http {
        self.lanes.http.as_ref()
    }

    fn checkpoint(&self) -> Result<(), Cancelled> {
        TaskContext::checkpoint(self)
    }

    fn cache_folder(&self) -> &Path {
        &self.lanes.cache
    }
}

/// A closure as a task, for small internal work: database calls, file writes.
pub(crate) struct Call<F>(pub(crate) F);

impl<F, R> Task for Call<F>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    type Update = ();
    type Done = R;

    fn run(self: Box<Self>, _ctx: &TaskContext<()>) -> R {
        (self.0)()
    }
}
