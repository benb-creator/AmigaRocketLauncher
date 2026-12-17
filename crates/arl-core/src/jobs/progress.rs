//! What a job has done, what it is doing now, and how long it still takes (`ux.md` 2.15).

use std::time::{Duration, Instant};

/// Work done and total, where known, and what the job is doing now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
    pub stage: Stage,
}

/// What a job is doing now, for the user; the UI words it (`ux.md` 2.15). In a count, `done` of a
/// step that works on one thing at a time is the number of the thing it works on: "Copying 37 of
/// 212 games".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stage {
    /// Nothing to say besides the job's kind.
    #[default]
    Working,
    /// A scan walks the folders: files listed so far, no amount known.
    Listing { files: u32 },
    /// A scan opens and recognises the game files that are new or changed.
    Reading { done: u32, total: u32 },
    /// The look at a stick: what is on it.
    ReadingStick,
    /// The look at a stick: which games can start and what they need.
    Checking { done: u32, total: u32 },
    /// Stick preparation fetches WHDLoad.
    GettingWhdload,
    /// The look at a stick fetches whdload.de's install archives, at most once a week: `done` is
    /// the number of the file asked for.
    GettingInstalls { done: u32, total: u32 },
    /// Stick preparation puts games on the stick as they are.
    Copying { done: u32, total: u32 },
    /// Stick preparation puts games on the stick in another format.
    Converting { done: u32, total: u32 },
    /// The covers of ARL on the THEA1200 that are not on the stick yet.
    Drawing { done: u32, total: u32 },
    /// The game lists of ARL and the Carousel.
    WritingLists,
    /// ARL's program, fonts, WHDLoad and the Kickstarts.
    CopyingArl,
    /// The start entry in the stick's Workbench.
    AddingToWorkbench,
    /// The stick stores what is still on its way.
    Finishing,
}

/// The time a job has run and the time it still needs. The speed since the start is mixed with the
/// speed of the last minute; the estimate is unknown until the job has run 10 s and done 3 % of
/// its work. The value given changes at most every 5 s and goes up only after the estimate has
/// been higher for 15 s, so that it reads steadily (`ux.md` 2.15).
#[derive(Clone, Debug, Default)]
pub struct Estimate {
    start: Option<Instant>,
    end: Option<Instant>,
    /// The last progress and when it came.
    last: Option<(Instant, u64)>,
    /// Work per second over about the last minute.
    recent: Option<f64>,
    /// The value given last and when it was set.
    given: Option<(Duration, Instant)>,
    /// Since when the estimate has been above the value given.
    higher: Option<Instant>,
}

impl Estimate {
    /// The job began.
    pub fn start(&mut self, now: Instant) {
        self.start = Some(now);
    }

    /// The job ended; the time stops.
    pub fn finish(&mut self, now: Instant) {
        self.end.get_or_insert(now);
    }

    /// The job reported `done` units of work (bytes or items).
    pub fn add(&mut self, done: u64, now: Instant) {
        const MINUTE: f64 = 60.0;
        self.start.get_or_insert(now);
        let Some((then, before)) = self.last.replace((now, done)) else {
            return;
        };
        let seconds = now.duration_since(then).as_secs_f64();
        // Progress that went back (a job that starts over) is a new base, not a speed.
        if done < before || seconds <= 0.0 {
            return;
        }
        let speed = (done - before) as f64 / seconds;
        let weight = 1.0 - (-seconds / MINUTE).exp();
        self.recent = Some(match self.recent {
            Some(recent) => recent + weight * (speed - recent),
            None => speed,
        });
    }

    /// How long the job has run, until it ended; zero before it began.
    pub fn elapsed(&self, now: Instant) -> Duration {
        self.start.map_or(Duration::ZERO, |start| {
            self.end.unwrap_or(now).saturating_duration_since(start)
        })
    }

    /// About how long the rest of `total` takes, as it is to be shown; none while not known.
    pub fn left(&mut self, done: u64, total: u64, now: Instant) -> Option<Duration> {
        const SOON: Duration = Duration::from_secs(10);
        const CHANGE: Duration = Duration::from_secs(5);
        const UP: Duration = Duration::from_secs(15);
        if self.end.is_some() {
            return Some(Duration::ZERO);
        }
        let elapsed = self.elapsed(now);
        if elapsed < SOON || done * 100 < total * 3 {
            return None;
        }
        let average = done as f64 / elapsed.as_secs_f64();
        let speed = (average + self.recent.unwrap_or(average)) / 2.0;
        let estimate =
            Duration::try_from_secs_f64(total.saturating_sub(done) as f64 / speed).ok()?;
        let Some((given, set)) = self.given else {
            self.given = Some((estimate, now));
            return Some(estimate);
        };
        let higher = match estimate > given {
            true => *self.higher.get_or_insert(now),
            false => {
                self.higher = None;
                now
            }
        };
        if now.duration_since(set) >= CHANGE
            && (estimate <= given || now.duration_since(higher) >= UP)
        {
            (self.given, self.higher) = (Some((estimate, now)), None);
            return Some(estimate);
        }
        Some(given)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An estimate fed (seconds since the start, done), and the start.
    fn fed(steps: impl IntoIterator<Item = (f64, u64)>) -> (Estimate, Instant) {
        let start = Instant::now();
        let mut estimate = Estimate::default();
        estimate.start(start);
        for (seconds, done) in steps {
            estimate.add(done, at(start, seconds));
        }
        (estimate, start)
    }

    fn at(start: Instant, seconds: f64) -> Instant {
        start + Duration::from_secs_f64(seconds)
    }

    /// `speed` units a second, ten times a second, from `from` to `to` seconds, after `base` units.
    fn steady(from: f64, to: f64, speed: f64, base: u64) -> Vec<(f64, u64)> {
        let steps = ((to - from) * 10.0) as u64;
        (0..=steps)
            .map(|i| {
                let seconds = from + i as f64 / 10.0;
                (seconds, base + ((seconds - from) * speed) as u64)
            })
            .collect()
    }

    #[test]
    fn unknown_until_10_s_and_3_percent() {
        let (mut estimate, start) = fed(steady(0.0, 9.0, 100.0, 0));
        assert_eq!(estimate.left(900, 10_000, at(start, 9.0)), None);
        let (mut estimate, start) = fed(steady(0.0, 12.0, 10.0, 0));
        assert_eq!(estimate.left(120, 10_000, at(start, 12.0)), None, "1.2 %");
        let (mut estimate, start) = fed(steady(0.0, 12.0, 100.0, 0));
        assert!(estimate.left(1200, 10_000, at(start, 12.0)).is_some());
    }

    #[test]
    fn a_steady_speed_gives_the_time_left() {
        let (mut estimate, start) = fed(steady(0.0, 20.0, 100.0, 0));
        let left = estimate.left(2000, 3000, at(start, 20.0)).unwrap();
        assert!((left.as_secs_f64() - 10.0).abs() < 0.5, "{left:?}");
    }

    #[test]
    fn one_slow_file_does_not_make_the_estimate_jump() {
        let mut steps = steady(0.0, 20.0, 100.0, 0);
        // A file that takes two seconds for 10 units.
        steps.push((22.0, 2010));
        let (mut estimate, start) = fed(steps);
        let left = estimate.left(2010, 4010, at(start, 22.0)).unwrap();
        // The last file alone says 400 s; at the steady speed it is 20 s.
        assert!(left.as_secs_f64() < 30.0, "{left:?}");
    }

    #[test]
    fn the_value_changes_at_most_every_5_s_and_goes_up_only_after_15_s() {
        let (mut estimate, start) = fed(steady(0.0, 20.0, 100.0, 0));
        let first = estimate.left(2000, 3000, at(start, 20.0)).unwrap();
        // Shortly after, the same value; after 5 s, a lower one.
        assert_eq!(estimate.left(2200, 3000, at(start, 22.0)), Some(first));
        let lower = estimate.left(2500, 3000, at(start, 25.0)).unwrap();
        assert!(lower < first);
        // The work slows down for good: the value stays for 15 s, then goes up.
        let mut slow = estimate.clone();
        for (seconds, done) in steady(25.1, 39.0, 1.0, 2500) {
            slow.add(done, at(start, seconds));
            assert_eq!(slow.left(done, 3000, at(start, seconds)), Some(lower));
        }
        for (seconds, done) in steady(39.1, 41.0, 1.0, 2514) {
            slow.add(done, at(start, seconds));
        }
        assert!(slow.left(2516, 3000, at(start, 41.0)).unwrap() > lower);
    }

    #[test]
    fn the_time_runs_until_the_end() {
        let (mut estimate, start) = fed([(1.0, 10)]);
        assert_eq!(estimate.elapsed(at(start, 5.0)), Duration::from_secs(5));
        estimate.finish(at(start, 6.0));
        assert_eq!(estimate.elapsed(at(start, 60.0)), Duration::from_secs(6));
        assert_eq!(estimate.left(10, 20, at(start, 60.0)), Some(Duration::ZERO));
        assert_eq!(Estimate::default().elapsed(start), Duration::ZERO);
    }
}
