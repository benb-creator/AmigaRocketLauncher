// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Time for rate limits and caches; replaceable in tests.
pub trait Clock: Send + Sync {
    /// Seconds since 1970.
    fn now(&self) -> i64;
    fn monotonic(&self) -> Duration;
    fn sleep(&self, time: Duration);
}

/// The real clock.
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    pub fn new() -> SystemClock {
        SystemClock { start: Instant::now() }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> i64 {
        todo!()
    }

    fn monotonic(&self) -> Duration {
        todo!()
    }

    fn sleep(&self, time: Duration) {
        todo!()
    }
}

/// A clock for tests: time moves only when someone sleeps or advances it.
pub struct FakeClock {
    /// Seconds since 1970 at monotonic zero, and the monotonic time.
    state: Mutex<(i64, Duration)>,
}

impl FakeClock {
    pub fn new(now: i64) -> FakeClock {
        FakeClock { state: Mutex::new((now, Duration::ZERO)) }
    }

    pub fn advance(&self, time: Duration) {
        todo!()
    }
}

impl Clock for FakeClock {
    fn now(&self) -> i64 {
        todo!()
    }

    fn monotonic(&self) -> Duration {
        todo!()
    }

    fn sleep(&self, time: Duration) {
        todo!()
    }
}
