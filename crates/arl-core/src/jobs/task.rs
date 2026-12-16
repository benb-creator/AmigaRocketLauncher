// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use arl_net::{Cancelled, Http, WorkContext};

use super::{JobControl, JobId, Message, WaitReason};

/// Work that can be queued, paused and cancelled (Command): plain input, `Update`s while running, `Done` at the end.
pub trait Task: Send + 'static {
    type Update: Send + 'static;
    type Done: Send + 'static;
    fn run(self: Box<Self>, ctx: &TaskContext<Self::Update>) -> Self::Done;
}

/// What a running task can do with its job.
pub struct TaskContext<U> {
    job: JobId,
    control: Arc<JobControl>,
    sender: mpsc::Sender<Message>,
    waker: Option<Arc<dyn Fn() + Send + Sync>>,
    http: Arc<dyn Http>,
    cache: PathBuf,
    update: PhantomData<fn(U)>,
}

impl<U: Send + 'static> TaskContext<U> {
    /// Waits while the job is paused; an error when it is cancelled.
    pub fn checkpoint(&self) -> Result<(), Cancelled> {
        todo!()
    }

    /// Sent at most 10 times a second.
    pub fn progress(&self, done: u64, total: Option<u64>) {
        todo!()
    }

    pub fn send(&self, update: U) {
        todo!()
    }

    /// Shows why the job waits; none when it goes on.
    pub fn waiting(&self, reason: Option<WaitReason>) {
        todo!()
    }
}

impl<U: Send + 'static> WorkContext for TaskContext<U> {
    fn http(&self) -> &dyn Http {
        self.http.as_ref()
    }

    fn checkpoint(&self) -> Result<(), Cancelled> {
        TaskContext::checkpoint(self)
    }

    fn cache_folder(&self) -> &Path {
        &self.cache
    }
}
