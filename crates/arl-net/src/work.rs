use std::path::Path;

use crate::Http;

/// What a network task can ask of its job; implemented by `TaskContext` in arl-core.
pub trait WorkContext {
    fn http(&self) -> &dyn Http;
    /// Waits while the job is paused; an error when it is cancelled.
    fn checkpoint(&self) -> Result<(), Cancelled>;
    fn cache_folder(&self) -> &Path;
}

/// The job was cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;
