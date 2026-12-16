// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

//! Background jobs: tasks on lanes of worker threads; results come back through one channel.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use arl_model::{GameId, SourceId};
use arl_observable::{Notifier, ObservableVec, Prop, Value, observable};

use crate::DeviceClass;

pub mod db;
pub mod task;

pub use db::Db;
pub use task::{Task, TaskContext};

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

/// Work done and total, where known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
}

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

/// Why a running job waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaitReason {
    Offline,
    /// A host is asked slowly on purpose (rate limit).
    AskingSlowly,
    /// Other jobs on the same lane run first.
    Queue,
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
        can_pause: bool,
        can_cancel: bool,
    }
    private {
        control: Arc<JobControl>,
    }
}

impl Job {
    pub(crate) fn new(id: JobId, spec: &JobSpec) -> Rc<Job> {
        Rc::new(Job {
            id,
            kind: spec.kind,
            subject: spec.subject.clone(),
            progress: Prop::new(Progress::default()),
            state: Prop::new(JobState::Queued),
            can_pause: spec.can_pause,
            can_cancel: spec.can_cancel,
            control: Arc::new(JobControl::default()),
            changed: Notifier::new(),
        })
    }

    pub fn pause(&self) {
        todo!()
    }

    pub fn resume(&self) {
        todo!()
    }

    pub fn cancel(&self) {
        todo!()
    }
}

/// Flags shared between a job and its running task.
#[derive(Debug, Default)]
pub(crate) struct JobControl {
    pub(crate) paused: AtomicBool,
    pub(crate) cancelled: AtomicBool,
}

/// What a worker sends back: the job and a boxed update or end.
pub(crate) struct Message {
    pub(crate) job: JobId,
    pub(crate) payload: Box<dyn Any + Send>,
}

/// The most important job and the number of visible jobs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobSummary {
    pub top: Option<Rc<Job>>,
    pub count: u32,
}

/// Runs tasks on lanes and applies their results on the main thread.
pub struct Jobs {
    device: DeviceClass,
    next_id: Cell<u64>,
    sender: mpsc::Sender<Message>,
    receiver: mpsc::Receiver<Message>,
    running: Rc<ObservableVec<Rc<Job>>>,
    history: Rc<ObservableVec<Rc<Job>>>,
    summary: Value<JobSummary>,
    waker: RefCell<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Jobs {
    pub fn new(device: DeviceClass) -> Rc<Jobs> {
        let (sender, receiver) = mpsc::channel();
        Rc::new(Jobs {
            device,
            next_id: Cell::new(1),
            sender,
            receiver,
            running: ObservableVec::new(),
            history: ObservableVec::new(),
            summary: Value::new(JobSummary::default()),
            waker: RefCell::new(None),
        })
    }

    /// Queues the task; `on_update` and `on_done` run on the main thread inside `pump()`.
    pub fn start<T: Task>(
        &self,
        spec: JobSpec,
        task: T,
        on_update: impl FnMut(T::Update) + 'static,
        on_done: impl FnOnce(JobEnd<T::Done>) + 'static,
    ) -> Rc<Job> {
        todo!()
    }

    /// The visible jobs that have not ended.
    pub fn running(&self) -> &Rc<ObservableVec<Rc<Job>>> {
        &self.running
    }

    /// The last 20 visible jobs that ended.
    pub fn history(&self) -> &Rc<ObservableVec<Rc<Job>>> {
        &self.history
    }

    pub fn summary(&self) -> &Value<JobSummary> {
        &self.summary
    }

    /// Applies worker results for at most `budget`; true if anything happened.
    pub fn pump(&self, budget: Duration) -> bool {
        todo!()
    }

    /// Blocks until a worker result is waiting, or the timeout passed.
    pub fn wait(&self, timeout: Option<Duration>) {
        todo!()
    }

    /// Called by workers after sending, so a waiting main loop wakes up.
    pub fn set_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        todo!()
    }
}
