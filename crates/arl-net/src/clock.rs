use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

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
        SystemClock {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> i64 {
        // A clock set before 1970 counts as 1970.
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |time| time.as_secs() as i64)
    }

    fn monotonic(&self) -> Duration {
        self.start.elapsed()
    }

    fn sleep(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// A clock for tests: time moves only when someone sleeps or advances it.
pub struct FakeClock {
    /// Seconds since 1970 at monotonic zero, and the monotonic time.
    state: Mutex<(i64, Duration)>,
}

impl FakeClock {
    pub fn new(now: i64) -> FakeClock {
        FakeClock {
            state: Mutex::new((now, Duration::ZERO)),
        }
    }

    pub fn advance(&self, time: Duration) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).1 += time;
    }
}

impl Clock for FakeClock {
    fn now(&self) -> i64 {
        let (start, monotonic) = *self.state.lock().unwrap_or_else(PoisonError::into_inner);
        start + monotonic.as_secs() as i64
    }

    fn monotonic(&self) -> Duration {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).1
    }

    fn sleep(&self, time: Duration) {
        self.advance(time);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_clock_moves_by_sleep_and_advance() {
        let clock = FakeClock::new(1_000);
        assert_eq!((clock.now(), clock.monotonic()), (1_000, Duration::ZERO));
        clock.sleep(Duration::from_millis(1_500));
        clock.advance(Duration::from_millis(600));
        assert_eq!(
            (clock.now(), clock.monotonic()),
            (1_002, Duration::from_millis(2_100))
        );
    }

    #[test]
    fn system_clock_is_after_2025() {
        let clock = SystemClock::new();
        assert!(clock.now() > 1_735_689_600);
        assert!(clock.monotonic() < Duration::from_secs(60));
    }
}
