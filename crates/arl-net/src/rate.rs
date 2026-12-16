use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::{Clock, Http, HttpError, Proceed, Request, Response};

/// One request per second and one connection per host; honours `Retry-After`, backs off, suspends.
///
/// A failure (429, 503, another 5xx, a timeout) is answered by waiting and asking again: as long as
/// `Retry-After` says, else 2 and 4 s. The third failure in a row, or a `Retry-After` beyond an hour,
/// suspends the host for the session. No connection at all is the device's trouble, not the host's:
/// `Offline` is returned at once, like every other error.
pub struct RateLimited<H: Http> {
    inner: H,
    clock: Arc<dyn Clock>,
    waiting: Box<Waiting>,
    hosts: Hosts,
}

/// Called with the host and the time a request will wait.
type Waiting = dyn Fn(&str, Duration) + Send + Sync;

impl<H: Http> RateLimited<H> {
    pub fn new(
        inner: H,
        clock: Arc<dyn Clock>,
        waiting: impl Fn(&str, Duration) + Send + Sync + 'static,
    ) -> RateLimited<H> {
        let hosts = Hosts {
            states: Mutex::new(HashMap::new()),
            free: Condvar::new(),
        };
        RateLimited {
            inner,
            clock,
            waiting: Box::new(waiting),
            hosts,
        }
    }

    /// Runs `attempt` when the host is free and its wait is over, and again after each failure.
    fn send<T>(
        &self,
        request: &Request,
        attempt: impl Fn() -> Result<T, HttpError>,
    ) -> Result<T, HttpError> {
        let host = request.host().to_ascii_lowercase();
        loop {
            let (_slot, wait) = self.hosts.take(&host, self.clock.as_ref())?;
            if !wait.is_zero() {
                (self.waiting)(&host, wait);
                self.clock.sleep(wait);
            }
            let start = self.clock.monotonic();
            let result = attempt();
            let mut states = self.hosts.states();
            let state = states.get_mut(&host).expect("a taken host has a state");
            state.next = start + Duration::from_secs(1);
            let pause = match &result {
                Err(HttpError::Busy {
                    retry_after: Some(retry_after),
                    ..
                }) => retry_after.wait(self.clock.now()),
                Err(
                    HttpError::Busy {
                        retry_after: None, ..
                    }
                    | HttpError::Timeout
                    | HttpError::Status(500..),
                ) => Duration::from_secs(2 << state.failures),
                _ => {
                    state.failures = 0;
                    return result;
                }
            };
            state.failures += 1;
            if state.failures >= 3 || pause > Duration::from_secs(3600) {
                state.suspended = true;
                log::warn!(
                    "{host} suspended for this session after {} failures",
                    state.failures
                );
                return Err(HttpError::HostSuspended);
            }
            log::debug!(
                "{host} failed {} times; asking again in {pause:?}",
                state.failures
            );
            state.next = state.next.max(self.clock.monotonic() + pause);
        }
    }
}

impl<H: Http> Http for RateLimited<H> {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        self.send(request, || self.inner.get(request))
    }

    fn download(
        &self,
        request: &Request,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        self.send(request, || self.inner.download(request, into, progress))
    }
}

/// All hosts asked so far, and the rule of one connection per host.
struct Hosts {
    states: Mutex<HashMap<String, HostState>>,
    /// Signalled when a host is free again.
    free: Condvar,
}

/// What the limiter knows about one host.
#[derive(Default)]
struct HostState {
    /// Monotonic time before which no request starts.
    next: Duration,
    /// Failures in a row.
    failures: u32,
    suspended: bool,
    /// A request to the host is running.
    busy: bool,
}

impl Hosts {
    fn states(&self) -> MutexGuard<'_, HashMap<String, HostState>> {
        self.states.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until no request uses the host and takes it; also returns the time until it may be asked.
    fn take<'a>(
        &'a self,
        host: &'a str,
        clock: &dyn Clock,
    ) -> Result<(Slot<'a>, Duration), HttpError> {
        let mut states = self.states();
        loop {
            let state = states.entry(host.to_string()).or_default();
            if state.suspended {
                return Err(HttpError::HostSuspended);
            }
            if !state.busy {
                state.busy = true;
                return Ok((
                    Slot { hosts: self, host },
                    state.next.saturating_sub(clock.monotonic()),
                ));
            }
            states = self
                .free
                .wait(states)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

/// The connection to a host, held by one request; frees the host when dropped, also on a panic.
struct Slot<'a> {
    hosts: &'a Hosts,
    host: &'a str,
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        if let Some(state) = self.hosts.states().get_mut(self.host) {
            state.busy = false;
        }
        self.hosts.free.notify_all();
    }
}
