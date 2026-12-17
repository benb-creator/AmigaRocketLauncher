//! Background jobs: tasks on lanes of worker threads; results come back through one channel.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::panic::{self, AssertUnwindSafe};
use std::rc::{Rc, Weak};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use arl_model::{GameId, SourceId};
use arl_observable::{List, Notifier, ObservableVec, Prop, Value, observable};

use crate::{DeviceClass, Environment};

pub mod db;
pub(crate) mod file;
mod lanes;
mod progress;
pub mod task;
#[cfg(test)]
mod tests;

pub use db::Db;
pub use progress::{Estimate, Progress, Stage};
pub use task::{Task, TaskContext};

use lanes::{Entry, Event, JobControl, Lanes, Message};

/// A group of worker threads.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Lane {
    /// One thread per local source: scan, hashes, extraction, writing sidecar files.
    Disk(SourceId),
    /// One thread per host, at most three hosts at a time.
    Net(String),
    /// Two threads (one on small devices).
    Cpu,
    /// One thread that owns the SQLite connection.
    Db,
    /// One thread that waits for the emulator process.
    Emulator,
    /// One thread for ARL's own small files (settings, session): never behind a scan, which holds
    /// its source's disk lane for minutes.
    Files,
}

/// Which queued task runs first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Priority {
    /// The user waits: details, a chosen download, covers of visible rows.
    Interactive,
    Normal,
    /// Hashes, metadata for the library.
    Background,
}

/// How a job is run and shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobSpec {
    pub kind: JobKind,
    pub subject: JobSubject,
    pub lane: Lane,
    pub priority: Priority,
    /// Shown in the Activity panel.
    pub visible: bool,
    pub can_pause: bool,
    pub can_cancel: bool,
}

impl JobSpec {
    /// Small work nobody sees, waits for or stops: database calls, file writes.
    pub fn internal(lane: Lane) -> JobSpec {
        JobSpec {
            kind: JobKind::Internal,
            subject: JobSubject::Nothing,
            lane,
            priority: Priority::Normal,
            visible: false,
            can_pause: false,
            can_cancel: false,
        }
    }
}

/// What a job does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum JobKind {
    Scan,
    Hash,
    RomSearch,
    OnlineList,
    Metadata,
    Download,
    WhdloadFetch,
    StickPrep,
    /// Database reads, file writes and other small work.
    Internal,
}

/// What a job works on.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum JobSubject {
    Source(SourceId),
    Game(GameId),
    /// A number of games.
    Games(u32),
    Nothing,
}

/// How a task ended.
#[derive(Debug)]
pub enum JobEnd<D> {
    Done(D),
    Cancelled,
    /// The panic message.
    Panicked(String),
}

/// A job's id, unique while the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobId(pub u64);

/// The phase of a job.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Waiting(WaitReason),
    Done,
    Failed(JobFailure),
    Cancelled,
}

impl JobState {
    /// Done, failed or cancelled.
    pub fn is_ended(&self) -> bool {
        matches!(
            self,
            JobState::Done | JobState::Failed(_) | JobState::Cancelled
        )
    }
}

/// Why a running job waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaitReason {
    Offline,
    /// A host is asked slowly on purpose (rate limit).
    AskingSlowly,
    /// Other jobs on the same lane run first.
    Queue,
}

/// What a finished scan counted, for its row (`ux.md` 2.15: "412 games, 37 new").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct JobCounts {
    /// The games of the source.
    pub games: u32,
    /// Those the scan added.
    pub new: u32,
}

/// Why a job failed; the technical text travels along.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum JobFailure {
    Offline,
    StorageFull,
    ReadOnly,
    Damaged(Arc<str>),
    Failed(Arc<str>),
    /// The task panicked.
    Internal(Arc<str>),
}

observable! {
    /// A background job as the Activity panel shows it.
    pub struct Job: JobChange {
        id: JobId,
        kind: JobKind,
        subject: JobSubject,
        progress / set_progress: Progress => Progress,
        state / set_state: JobState => State,
        /// What it counted, once it is done; set a moment after its end.
        counts / set_counts: Option<JobCounts> => Counts,
        can_pause: bool,
        can_cancel: bool,
    }
    private {
        priority: Priority,
        /// The task has begun; a resumed job is running again, not queued.
        started: Cell<bool>,
        estimate: RefCell<Estimate>,
        control: Arc<JobControl>,
        lanes: Arc<Lanes>,
    }
}

impl Job {
    fn new(id: JobId, spec: &JobSpec, lanes: &Arc<Lanes>) -> Rc<Job> {
        Rc::new(Job {
            id,
            kind: spec.kind,
            subject: spec.subject.clone(),
            progress: Prop::new(Progress::default()),
            state: Prop::new(JobState::Queued),
            counts: Prop::new(None),
            can_pause: spec.can_pause,
            can_cancel: spec.can_cancel,
            priority: spec.priority,
            started: Cell::new(false),
            estimate: RefCell::new(Estimate::default()),
            control: Arc::new(JobControl::default()),
            lanes: lanes.clone(),
            changed: Notifier::new(),
        })
    }

    /// A queued task stays queued and leaves its lane to others; a running one stops at its next checkpoint.
    pub fn pause(&self) {
        if self.can_pause
            && matches!(
                self.state(),
                JobState::Queued | JobState::Running | JobState::Waiting(_)
            )
        {
            self.control.set_paused(true);
            self.set_state(JobState::Paused);
        }
    }

    pub fn resume(&self) {
        if self.state() != JobState::Paused {
            return;
        }
        self.control.set_paused(false);
        self.set_state(if self.started.get() {
            JobState::Running
        } else {
            JobState::Queued
        });
        self.lanes.wake(self.id);
    }

    /// The job ends as cancelled with the next `pump()`; a running task ends at its next checkpoint.
    pub fn cancel(&self) {
        if !self.can_cancel || self.state().is_ended() {
            return;
        }
        self.control.cancel();
        self.lanes.cancel(self.id);
    }

    /// How long the job has run, until it ended; zero while it is queued.
    pub fn elapsed(&self) -> Duration {
        self.estimate.borrow().elapsed(Instant::now())
    }

    /// About how long the job still runs; none while its total is not known or too little is done.
    pub fn left(&self) -> Option<Duration> {
        let progress = self.progress();
        let total = progress.total?;
        self.estimate
            .borrow_mut()
            .left(progress.done, total, Instant::now())
    }
}

/// The most important job and the number of visible jobs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobSummary {
    pub top: Option<Rc<Job>>,
    pub count: u32,
}

/// Runs tasks on lanes and applies their results on the main thread.
pub struct Jobs {
    lanes: Arc<Lanes>,
    next_id: Cell<u64>,
    receiver: mpsc::Receiver<Message>,
    /// A message `wait()` took out of the channel; `pump()` applies it first.
    waiting: Cell<Option<Message>>,
    handlers: RefCell<HashMap<JobId, Handler>>,
    running: Rc<ObservableVec<Rc<Job>>>,
    history: Rc<ObservableVec<Rc<Job>>>,
    summary: Value<JobSummary>,
}

/// The main-thread half of a job or a feed.
struct Handler {
    /// None for a feed.
    job: Option<Rc<Job>>,
    visible: bool,
    on_update: Box<dyn FnMut(Box<dyn Any + Send>)>,
    on_done: Box<dyn FnOnce(Box<dyn Any + Send>)>,
}

impl Jobs {
    pub fn new(environment: &Environment) -> Rc<Jobs> {
        let (sender, receiver) = mpsc::channel();
        let cpu_threads = match environment.device_class() {
            DeviceClass::Small => 1,
            DeviceClass::Standard | DeviceClass::Large => 2,
        };
        let lanes = Lanes::new(
            sender,
            environment.http.clone(),
            environment.paths.cache.clone(),
            cpu_threads,
        );
        Rc::new_cyclic(|this: &Weak<Jobs>| {
            let running = ObservableVec::tracking();
            running.changed().attach({
                let this = this.clone();
                move |_| {
                    if let Some(jobs) = this.upgrade() {
                        jobs.update_summary();
                    }
                }
            });
            Jobs {
                lanes: Arc::new(lanes),
                next_id: Cell::new(1),
                receiver,
                waiting: Cell::new(None),
                handlers: RefCell::new(HashMap::new()),
                running,
                // Tracking: a scan's counts come after its end.
                history: ObservableVec::tracking(),
                summary: Value::new(JobSummary::default()),
            }
        })
    }

    /// Queues the task; `on_update` and `on_done` run on the main thread inside `pump()`.
    pub fn start<T: Task>(
        &self,
        spec: JobSpec,
        task: T,
        mut on_update: impl FnMut(T::Update) + 'static,
        on_done: impl FnOnce(JobEnd<T::Done>) + 'static,
    ) -> Rc<Job> {
        let id = self.next_id();
        let job = Job::new(id, &spec, &self.lanes);
        self.handlers.borrow_mut().insert(
            id,
            Handler {
                job: Some(job.clone()),
                visible: spec.visible,
                on_update: Box::new(move |update| {
                    if let Ok(update) = update.downcast::<T::Update>() {
                        on_update(*update);
                    }
                }),
                on_done: Box::new(move |end| {
                    if let Ok(end) = end.downcast::<JobEnd<T::Done>>() {
                        on_done(*end);
                    }
                }),
            },
        );
        if spec.visible {
            self.running.push(job.clone());
        }
        let control = job.control.clone();
        let run = Box::new({
            let control = control.clone();
            move |lanes: &Arc<Lanes>| {
                let ctx = TaskContext::new(id, control.clone(), lanes.clone());
                let end = if control.is_cancelled() {
                    JobEnd::Cancelled
                } else {
                    lanes.send(id, Event::Started);
                    match panic::catch_unwind(AssertUnwindSafe(|| Box::new(task).run(&ctx))) {
                        Ok(_) if control.is_cancelled() => JobEnd::Cancelled,
                        Ok(done) => JobEnd::Done(done),
                        Err(panic) => {
                            let message = panic
                                .downcast_ref::<&str>()
                                .map(|text| text.to_string())
                                .or_else(|| panic.downcast_ref::<String>().cloned())
                                .unwrap_or_else(|| "panic".to_string());
                            log::error!("job {} panicked: {message}", id.0);
                            JobEnd::Panicked(message)
                        }
                    }
                };
                let state = match &end {
                    JobEnd::Done(done) => T::failure(done).map_or(JobState::Done, JobState::Failed),
                    JobEnd::Cancelled => JobState::Cancelled,
                    JobEnd::Panicked(message) => {
                        JobState::Failed(JobFailure::Internal(message.as_str().into()))
                    }
                };
                ctx.flush();
                lanes.send(id, Event::End(state, Box::new(end)));
            }
        });
        self.lanes
            .push(Entry::new(id, spec.lane, spec.priority, control, run));
        job
    }

    /// A way to the main thread for threads that are not tasks (the volume watcher): each value
    /// reaches `on_value` inside `pump()`, in order. It ends when the last clone of the feed is dropped.
    pub fn feed<T: Send + 'static>(&self, mut on_value: impl FnMut(T) + 'static) -> Feed<T> {
        let id = self.next_id();
        self.handlers.borrow_mut().insert(
            id,
            Handler {
                job: None,
                visible: false,
                on_update: Box::new(move |value| {
                    if let Ok(value) = value.downcast::<T>() {
                        on_value(*value);
                    }
                }),
                on_done: Box::new(|_| {}),
            },
        );
        Feed {
            end: Arc::new(FeedEnd {
                id,
                lanes: self.lanes.clone(),
            }),
            value: PhantomData,
        }
    }

    /// Runs `work` in a later `pump()`, after the results that wait now: long work on the main
    /// thread goes in parts, and the loop draws frames between them.
    pub fn later(&self, work: impl FnOnce() + 'static) {
        let id = self.next_id();
        self.handlers.borrow_mut().insert(
            id,
            Handler {
                job: None,
                visible: false,
                on_update: Box::new(|_| {}),
                on_done: Box::new(move |_| work()),
            },
        );
        self.lanes
            .send(id, Event::End(JobState::Done, Box::new(())));
    }

    /// The visible jobs that have not ended.
    pub fn running(&self) -> &Rc<ObservableVec<Rc<Job>>> {
        &self.running
    }

    /// The last 20 visible jobs that ended, the latest first.
    pub fn history(&self) -> &Rc<ObservableVec<Rc<Job>>> {
        &self.history
    }

    pub fn summary(&self) -> &Value<JobSummary> {
        &self.summary
    }

    /// Applies worker results for at most `budget` (at least one, if any waits); true if anything happened.
    pub fn pump(&self, budget: Duration) -> bool {
        let start = Instant::now();
        let mut worked = false;
        while let Some(message) = self
            .waiting
            .take()
            .or_else(|| self.receiver.try_recv().ok())
        {
            worked = true;
            self.apply(message);
            if start.elapsed() >= budget {
                break;
            }
        }
        worked
    }

    /// Blocks until a worker result is waiting, or the timeout passed.
    pub fn wait(&self, timeout: Option<Duration>) {
        let message = match self.waiting.take() {
            Some(message) => Some(message),
            None => match timeout {
                Some(timeout) => self.receiver.recv_timeout(timeout).ok(),
                None => self.receiver.recv().ok(),
            },
        };
        self.waiting.set(message);
    }

    /// Called by workers after sending, so a waiting main loop wakes up.
    pub fn set_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        self.lanes.set_waker(waker);
    }

    /// Cancels what can be cancelled and lets the rest finish (file and database writes); waits for
    /// the lanes at most a few seconds. Results that arrive afterwards are not applied.
    pub fn shutdown(&self) {
        const LIMIT: Duration = Duration::from_secs(5);
        let jobs: Vec<Rc<Job>> = self
            .handlers
            .borrow()
            .values()
            .filter_map(|handler| handler.job.clone())
            .collect();
        for job in jobs {
            if job.can_cancel {
                job.cancel();
            } else {
                job.resume();
            }
        }
        if !self.lanes.wait_idle(LIMIT) {
            log::warn!("background work still runs at shutdown");
        }
    }

    fn next_id(&self) -> JobId {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        JobId(id)
    }

    fn apply(&self, Message { job: id, event }: Message) {
        // Out of the map while it runs: a handler may start jobs.
        let Some(mut handler) = self.handlers.borrow_mut().remove(&id) else {
            return;
        };
        let job = handler.job.clone();
        match event {
            Event::Started => {
                if let Some(job) = job {
                    job.started.set(true);
                    job.estimate.borrow_mut().start(Instant::now());
                    if job.state() == JobState::Queued {
                        job.set_state(JobState::Running);
                    }
                }
            }
            Event::Progress(progress) => {
                if let Some(job) = job {
                    job.estimate.borrow_mut().add(progress.done, Instant::now());
                    job.set_progress(progress);
                }
            }
            Event::Waiting(reason) => {
                if let Some(job) = job {
                    match (job.state(), reason) {
                        (JobState::Running | JobState::Waiting(_), Some(reason)) => {
                            job.set_state(JobState::Waiting(reason))
                        }
                        (JobState::Waiting(_), None) => job.set_state(JobState::Running),
                        _ => {}
                    }
                }
            }
            Event::Update(update) => (handler.on_update)(update),
            Event::End(state, end) => {
                if let Some(job) = job {
                    job.estimate.borrow_mut().finish(Instant::now());
                    job.set_state(state);
                    if handler.visible {
                        self.add_history(&job);
                    }
                }
                (handler.on_done)(end);
                return;
            }
        }
        self.handlers.borrow_mut().insert(id, handler);
    }

    fn add_history(&self, job: &Rc<Job>) {
        const LENGTH: usize = 20;
        self.running.remove(job);
        self.history.insert(0, job.clone());
        if self.history.len() > LENGTH {
            self.history.remove_at(LENGTH);
        }
    }

    /// Active jobs first, then queued, then paused; within those the higher priority, then the older.
    fn update_summary(&self) {
        let jobs = self.running.snapshot();
        let top = jobs
            .iter()
            .min_by_key(|job| {
                let rank = match job.state() {
                    JobState::Running | JobState::Waiting(_) => 0,
                    JobState::Queued => 1,
                    JobState::Paused => 2,
                    JobState::Done | JobState::Failed(_) | JobState::Cancelled => 3,
                };
                (rank, job.priority, job.id)
            })
            .cloned();
        self.summary.set(JobSummary {
            top,
            count: jobs.len() as u32,
        });
    }
}

/// Sends values from any thread to a handler on the main thread (`Jobs::feed`).
pub struct Feed<T> {
    end: Arc<FeedEnd>,
    value: PhantomData<fn(T)>,
}

/// Ends the feed's handler when the last clone is dropped.
struct FeedEnd {
    id: JobId,
    lanes: Arc<Lanes>,
}

impl<T: Send + 'static> Feed<T> {
    pub fn send(&self, value: T) {
        self.end
            .lanes
            .send(self.end.id, Event::Update(Box::new(value)));
    }
}

impl<T> Clone for Feed<T> {
    fn clone(&self) -> Self {
        Feed {
            end: self.end.clone(),
            value: PhantomData,
        }
    }
}

impl Drop for FeedEnd {
    fn drop(&mut self) {
        self.lanes
            .send(self.id, Event::End(JobState::Done, Box::new(())));
    }
}
