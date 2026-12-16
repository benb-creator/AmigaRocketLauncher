// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{Clock, Http, HttpError, Proceed, Request, Response};

/// One request per second and one connection per host; honours `Retry-After`, backs off, suspends.
pub struct RateLimited<H: Http> {
    inner: H,
    clock: Arc<dyn Clock>,
    /// Called with the host and the time a request will wait.
    waiting: Box<dyn Fn(&str, Duration) + Send + Sync>,
    hosts: Mutex<HashMap<String, HostState>>,
}

/// What the limiter knows about one host.
struct HostState {
    next: Duration,
    failures: u32,
    suspended: bool,
}

impl<H: Http> RateLimited<H> {
    pub fn new(
        inner: H,
        clock: Arc<dyn Clock>,
        waiting: impl Fn(&str, Duration) + Send + Sync + 'static,
    ) -> RateLimited<H> {
        RateLimited { inner, clock, waiting: Box::new(waiting), hosts: Mutex::new(HashMap::new()) }
    }
}

impl<H: Http> Http for RateLimited<H> {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        todo!()
    }

    fn download(
        &self,
        request: &Request,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        todo!()
    }
}
