use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use arl_net::{
    Clock, FakeClock, Http, HttpError, Proceed, RateLimited, Request, Response, RetryAfter,
};

use crate::common::{Scripted, TempFolder, answer};

/// The waits a limiter reported: host and seconds.
type Waits = Arc<Mutex<Vec<(String, u64)>>>;

/// A limiter over a scripted `Http`, with the waits it reported.
fn limiter() -> (RateLimited<Scripted>, Scripted, Arc<FakeClock>, Waits) {
    let clock = Arc::new(FakeClock::new(1_000_000));
    let scripted = Scripted::new(clock.clone());
    let waits = Arc::new(Mutex::new(Vec::new()));
    let reported = waits.clone();
    let limiter = RateLimited::new(
        scripted.clone(),
        clock.clone(),
        move |host: &str, wait: Duration| {
            reported
                .lock()
                .unwrap()
                .push((host.to_string(), wait.as_secs()))
        },
    );
    (limiter, scripted, clock, waits)
}

fn get(http: &impl Http, address: &str) -> Result<Response, HttpError> {
    http.get(&Request::new(address))
}

#[test]
fn one_request_per_second_per_host() {
    let (limiter, scripted, _, waits) = limiter();
    for address in [
        "https://a.org/1",
        "https://b.org/1",
        "https://A.org/2",
        "https://b.org/2",
        "https://a.org/3",
    ] {
        get(&limiter, address).unwrap();
    }
    // a.org waits for itself, not for b.org; the host name has no case.
    assert_eq!(scripted.times(), [0, 0, 1, 1, 2]);
    assert_eq!(
        *waits.lock().unwrap(),
        [("a.org".to_string(), 1), ("a.org".to_string(), 1)]
    );
}

#[test]
fn time_already_passed_is_not_waited_again() {
    let (limiter, scripted, clock, waits) = limiter();
    get(&limiter, "https://a.org/1").unwrap();
    clock.advance(Duration::from_secs(5));
    get(&limiter, "https://a.org/2").unwrap();
    assert_eq!(scripted.times(), [0, 5]);
    assert!(waits.lock().unwrap().is_empty());
}

#[test]
fn retry_after_seconds_is_honoured() {
    let (limiter, scripted, _, waits) = limiter();
    scripted.add_answer(Err(HttpError::Busy {
        status: 429,
        retry_after: Some(RetryAfter::Seconds(30)),
    }));
    assert_eq!(get(&limiter, "https://a.org/list").unwrap().body, b"ok");
    assert_eq!(scripted.times(), [0, 30]);
    assert_eq!(*waits.lock().unwrap(), [("a.org".to_string(), 30)]);
}

#[test]
fn retry_after_date_is_honoured() {
    let (limiter, scripted, clock, _) = limiter();
    scripted.add_answer(Err(HttpError::Busy {
        status: 503,
        retry_after: Some(RetryAfter::At(clock.now() + 90)),
    }));
    get(&limiter, "https://a.org/list").unwrap();
    assert_eq!(scripted.times(), [0, 90]);
}

#[test]
fn short_retry_after_keeps_the_spacing() {
    let (limiter, scripted, _, _) = limiter();
    scripted.add_answer(Err(HttpError::Busy {
        status: 429,
        retry_after: Some(RetryAfter::Seconds(0)),
    }));
    get(&limiter, "https://a.org/list").unwrap();
    assert_eq!(scripted.times(), [0, 1]);
}

#[test]
fn failures_back_off_and_success_resets() {
    let (limiter, scripted, _, waits) = limiter();
    scripted.add_answer(Err(HttpError::Status(502)));
    scripted.add_answer(Err(HttpError::Timeout));
    get(&limiter, "https://a.org/1").unwrap();
    // After a success the count starts again: two more failures do not suspend.
    scripted.add_answer(Err(HttpError::Busy {
        status: 503,
        retry_after: None,
    }));
    scripted.add_answer(Err(HttpError::Status(500)));
    get(&limiter, "https://a.org/2").unwrap();
    assert_eq!(scripted.times(), [0, 2, 6, 7, 9, 13]);
    let waits: Vec<u64> = waits
        .lock()
        .unwrap()
        .iter()
        .map(|(_, wait)| *wait)
        .collect();
    assert_eq!(waits, [2, 4, 1, 2, 4]);
}

#[test]
fn third_failure_suspends_the_host() {
    let (limiter, scripted, _, _) = limiter();
    for _ in 0..3 {
        scripted.add_answer(Err(HttpError::Status(500)));
    }
    assert_eq!(
        get(&limiter, "https://a.org/1"),
        Err(HttpError::HostSuspended)
    );
    assert_eq!(scripted.times(), [0, 2, 6]);
    // Not asked again in this session; other hosts are.
    assert_eq!(
        get(&limiter, "https://a.org/2"),
        Err(HttpError::HostSuspended)
    );
    assert!(get(&limiter, "https://b.org/1").is_ok());
    assert_eq!(scripted.asked().len(), 4);
}

#[test]
fn retry_after_beyond_an_hour_suspends_at_once() {
    let (limiter, scripted, _, waits) = limiter();
    scripted.add_answer(Err(HttpError::Busy {
        status: 429,
        retry_after: Some(RetryAfter::Seconds(7200)),
    }));
    assert_eq!(
        get(&limiter, "https://a.org/1"),
        Err(HttpError::HostSuspended)
    );
    assert_eq!(scripted.asked().len(), 1);
    assert!(waits.lock().unwrap().is_empty());
}

#[test]
fn other_errors_are_returned_at_once() {
    let (limiter, scripted, _, _) = limiter();
    scripted.add_answer(Err(HttpError::Status(404)));
    scripted.add_answer(Err(HttpError::Offline));
    scripted.add_answer(Err(HttpError::Io("reset".into())));
    assert_eq!(
        get(&limiter, "https://a.org/1"),
        Err(HttpError::Status(404))
    );
    assert_eq!(get(&limiter, "https://a.org/2"), Err(HttpError::Offline));
    assert_eq!(
        get(&limiter, "https://a.org/3"),
        Err(HttpError::Io("reset".into()))
    );
    assert_eq!(scripted.times(), [0, 1, 2]);
}

#[test]
fn downloads_are_limited_and_retried_too() {
    let (limiter, scripted, _, _) = limiter();
    let folder = TempFolder::new();
    let into = folder.path().join("game.lha");
    scripted.add_answer(Err(HttpError::Busy {
        status: 503,
        retry_after: Some(RetryAfter::Seconds(10)),
    }));
    scripted.add_answer(Ok(answer(200, &[], b"archive")));
    let size = limiter.download(&Request::new("https://a.org/game.lha"), &into, &|_, _| {
        Proceed::Continue
    });
    assert_eq!(size, Ok(7));
    assert_eq!(std::fs::read(&into).unwrap(), b"archive");
    assert_eq!(scripted.times(), [0, 10]);
}

/// An `Http` whose requests take real time; records the most requests running at once to one host.
#[derive(Clone, Default)]
struct Slow {
    running: Arc<Mutex<Vec<String>>>,
    most: Arc<AtomicU32>,
}

impl Http for Slow {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        let host = request.host().to_string();
        let same = {
            let mut running = self.running.lock().unwrap();
            running.push(host.clone());
            running.iter().filter(|other| **other == host).count() as u32
        };
        self.most.fetch_max(same, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(20));
        let mut running = self.running.lock().unwrap();
        let index = running.iter().position(|other| *other == host).unwrap();
        running.remove(index);
        Ok(answer(200, &[], b""))
    }

    fn download(
        &self,
        _: &Request,
        _: &Path,
        _: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        unimplemented!()
    }
}

#[test]
fn one_connection_per_host() {
    let clock = Arc::new(FakeClock::new(0));
    let slow = Slow::default();
    let limiter = Arc::new(RateLimited::new(
        slow.clone(),
        clock.clone(),
        |_: &str, _: Duration| {},
    ));
    let threads: Vec<_> = (0..6)
        .map(|index| {
            let limiter = limiter.clone();
            let host = if index % 2 == 0 { "a.org" } else { "b.org" };
            std::thread::spawn(move || {
                get(limiter.as_ref(), &format!("https://{host}/{index}")).unwrap()
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    assert_eq!(slow.most.load(Ordering::SeqCst), 1);
    // The third request to a host starts two seconds after the first.
    assert!(clock.monotonic() >= Duration::from_secs(2));
}
