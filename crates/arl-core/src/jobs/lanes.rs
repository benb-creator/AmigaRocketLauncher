//! The worker side of `Jobs`: one queue for all lanes, threads started on demand, the channel back.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::mem::{self, Discriminant};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use arl_net::{Cancelled, Http};

use super::{JobId, JobState, Lane, Priority, Progress, WaitReason};

/// What a worker sends back about a job, or a feed to its handler.
pub(crate) struct Message {
    pub(crate) job: JobId,
    pub(crate) event: Event,
}

pub(crate) enum Event {
    Started,
    Progress(Progress),
    Waiting(Option<WaitReason>),
    Update(Box<dyn Any + Send>),
    /// The job's last state and its `JobEnd`.
    End(JobState, Box<dyn Any + Send>),
}

pub(crate) type Waker = Arc<dyn Fn() + Send + Sync>;

/// Runs a task (or, when its job was cancelled before, nothing) and sends the job's end.
pub(crate) type Run = Box<dyn FnOnce(&Arc<Lanes>) + Send>;

/// Shared by the main thread, the lane threads and the running tasks.
pub(crate) struct Lanes {
    sender: mpsc::Sender<Message>,
    waker: Mutex<Option<Waker>>,
    pub(crate) http: Arc<dyn Http>,
    pub(crate) cache: PathBuf,
    cpu_threads: usize,
    queue: Mutex<Queue>,
    /// Signalled when a lane thread ends.
    ended: Condvar,
}

#[derive(Default)]
struct Queue {
    entries: Vec<Entry>,
    next: u64,
    /// Live threads per kind of lane.
    threads: HashMap<Discriminant<Lane>, usize>,
    /// Lanes with a task running; all lanes but `Cpu` run one task at a time.
    busy: HashSet<Lane>,
}

/// A queued task.
pub(crate) struct Entry {
    pub(crate) job: JobId,
    pub(crate) lane: Lane,
    pub(crate) priority: Priority,
    pub(crate) control: Arc<JobControl>,
    pub(crate) run: Run,
    order: u64,
}

impl Entry {
    pub(crate) fn new(
        job: JobId,
        lane: Lane,
        priority: Priority,
        control: Arc<JobControl>,
        run: Run,
    ) -> Entry {
        Entry {
            job,
            lane,
            priority,
            control,
            run,
            order: 0,
        }
    }
}

impl Lanes {
    pub(crate) fn new(
        sender: mpsc::Sender<Message>,
        http: Arc<dyn Http>,
        cache: PathBuf,
        cpu_threads: usize,
    ) -> Lanes {
        Lanes {
            sender,
            waker: Mutex::new(None),
            http,
            cache,
            cpu_threads,
            queue: Mutex::new(Queue::default()),
            ended: Condvar::new(),
        }
    }

    pub(crate) fn set_waker(&self, waker: Waker) {
        *self.waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(waker);
    }

    /// Sends to the main thread and wakes it.
    pub(crate) fn send(&self, job: JobId, event: Event) {
        // The receiver is gone only with `Jobs`; then nobody waits for the result.
        let _ = self.sender.send(Message { job, event });
        let waker = self
            .waker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(waker) = waker {
            waker();
        }
    }

    pub(crate) fn push(self: &Arc<Self>, mut entry: Entry) {
        let mut queue = self.lock();
        entry.order = queue.next;
        queue.next += 1;
        let runnable = queue.runnable(&entry);
        let lane = entry.lane.clone();
        queue.entries.push(entry);
        if runnable {
            self.start_thread(&mut queue, &lane);
        }
    }

    /// The job's queued task may run now (it was resumed).
    pub(crate) fn wake(self: &Arc<Self>, job: JobId) {
        let mut queue = self.lock();
        let lane = queue
            .entries
            .iter()
            .find(|entry| entry.job == job)
            .filter(|entry| queue.runnable(entry))
            .map(|entry| entry.lane.clone());
        if let Some(lane) = lane {
            self.start_thread(&mut queue, &lane);
        }
    }

    /// Takes the job's task out of the queue if it has not started, and reports its end at once.
    pub(crate) fn cancel(self: &Arc<Self>, job: JobId) {
        let mut queue = self.lock();
        let Some(at) = queue.entries.iter().position(|entry| entry.job == job) else {
            return;
        };
        let entry = queue.entries.remove(at);
        drop(queue);
        (entry.run)(self);
    }

    /// Waits until every lane thread has ended; false when `limit` passed first.
    pub(crate) fn wait_idle(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut queue = self.lock();
        while queue.threads.values().sum::<usize>() > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            queue = self
                .ended
                .wait_timeout(queue, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    /// Starts a thread for the lane's kind unless the kind has its number of threads.
    fn start_thread(self: &Arc<Self>, queue: &mut Queue, lane: &Lane) {
        let (name, limit) = match lane {
            Lane::Disk(_) => ("disk", usize::MAX),
            Lane::Net(_) => ("net", 3),
            Lane::Cpu => ("cpu", self.cpu_threads),
            Lane::Db => ("db", 1),
            Lane::Emulator => ("emulator", 1),
            Lane::Files => ("files", 1),
        };
        let kind = mem::discriminant(lane);
        let threads = queue.threads.entry(kind).or_default();
        if *threads >= limit {
            return;
        }
        let lanes = self.clone();
        match thread::Builder::new()
            .name(format!("lane-{name}"))
            .spawn(move || lanes.work(kind))
        {
            Ok(_) => *threads += 1,
            // The task waits for the next thread of its kind.
            Err(error) => log::error!("cannot start a {name} thread: {error}"),
        }
    }

    /// A lane thread: runs tasks of its kind until none can run, then ends.
    fn work(self: Arc<Self>, kind: Discriminant<Lane>) {
        let mut queue = self.lock();
        while let Some(entry) = queue.take(kind) {
            drop(queue);
            let lane = entry.lane.clone();
            (entry.run)(&self);
            queue = self.lock();
            queue.busy.remove(&lane);
        }
        if let Some(threads) = queue.threads.get_mut(&kind) {
            *threads -= 1;
        }
        drop(queue);
        self.ended.notify_all();
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Queue {
    /// The next task a thread of `kind` runs: the highest priority, then the oldest.
    fn take(&mut self, kind: Discriminant<Lane>) -> Option<Entry> {
        let at = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| mem::discriminant(&entry.lane) == kind && self.runnable(entry))
            .min_by_key(|(_, entry)| (entry.priority, entry.order))?
            .0;
        let entry = self.entries.remove(at);
        if entry.lane != Lane::Cpu {
            self.busy.insert(entry.lane.clone());
        }
        Some(entry)
    }

    /// A paused task waits in the queue without holding its lane; a cancelled one may always go.
    fn runnable(&self, entry: &Entry) -> bool {
        (entry.lane == Lane::Cpu || !self.busy.contains(&entry.lane)) && entry.control.may_start()
    }
}

/// Pause and cancel flags shared between a job and its task.
#[derive(Debug, Default)]
pub(crate) struct JobControl {
    flags: Mutex<Flags>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Flags {
    paused: bool,
    cancelled: bool,
}

impl JobControl {
    pub(crate) fn set_paused(&self, paused: bool) {
        self.flags().paused = paused;
        self.changed.notify_all();
    }

    pub(crate) fn cancel(&self) {
        self.flags().cancelled = true;
        self.changed.notify_all();
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.flags().cancelled
    }

    /// Waits while paused; an error when cancelled.
    pub(crate) fn checkpoint(&self) -> Result<(), Cancelled> {
        let mut flags = self.flags();
        while flags.paused && !flags.cancelled {
            flags = self
                .changed
                .wait(flags)
                .unwrap_or_else(PoisonError::into_inner);
        }
        if flags.cancelled {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }

    fn may_start(&self) -> bool {
        let flags = self.flags();
        !flags.paused || flags.cancelled
    }

    fn flags(&self) -> MutexGuard<'_, Flags> {
        self.flags.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
