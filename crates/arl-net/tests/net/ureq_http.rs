use std::net::TcpListener;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use arl_net::{
    Cached, Clock, FakeClock, Http, HttpError, Proceed, RateLimited, Request, RetryAfter, UreqHttp,
};

use crate::common::{TempFolder, TestServer, answer};

#[test]
fn gets_body_and_headers_with_our_user_agent() {
    let server = TestServer::start(|_| answer(200, &[("ETag", "\"v1\"")], b"hello"));
    let mut request = Request::new(format!("{}/list?page=2", server.address));
    request
        .headers
        .push(("Accept".into(), "application/json".into()));
    request.range = Some((0, 99));
    let response = UreqHttp::default().get(&request).unwrap();
    assert_eq!(
        (response.status, response.body.as_slice()),
        (200, b"hello".as_slice())
    );
    assert_eq!(response.header("etag"), Some("\"v1\""));
    let asked = &server.requests()[0];
    assert_eq!(asked.address, "/list?page=2");
    assert!(
        asked
            .header("User-Agent")
            .is_some_and(|agent| agent.starts_with("AmigaRocketLauncher/"))
    );
    assert_eq!(asked.header("Accept"), Some("application/json"));
    assert_eq!(asked.header("Range"), Some("bytes=0-99"));
}

#[test]
fn statuses_become_errors() {
    let server = TestServer::start(|request| match request.address.as_str() {
        "/gone" => answer(404, &[], b"not here"),
        "/busy" => answer(429, &[("Retry-After", "12")], b""),
        "/same" => answer(304, &[], b""),
        _ => answer(500, &[], b""),
    });
    let http = UreqHttp::default();
    let get = |path: &str| http.get(&Request::new(format!("{}{path}", server.address)));
    assert_eq!(get("/gone"), Err(HttpError::Status(404)));
    assert_eq!(
        get("/busy"),
        Err(HttpError::Busy {
            status: 429,
            retry_after: Some(RetryAfter::Seconds(12))
        })
    );
    assert_eq!(get("/same").map(|response| response.status), Ok(304));
    assert_eq!(get("/broken"), Err(HttpError::Status(500)));
}

#[test]
fn no_server_is_offline() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let result = UreqHttp::default().get(&Request::new(format!("http://127.0.0.1:{port}/")));
    assert_eq!(result, Err(HttpError::Offline));
}

#[test]
fn downloads_into_a_file_with_progress() {
    let body: Vec<u8> = (0..300_000u32).map(|index| index as u8).collect();
    let served = body.clone();
    let server = TestServer::start(move |_| answer(200, &[], &served));
    let folder = TempFolder::new();
    let into = folder.path().join("game.lha");
    let calls = Mutex::new(Vec::new());
    let progress = |done: u64, total: Option<u64>| {
        calls.lock().unwrap().push((done, total));
        Proceed::Continue
    };
    let size = UreqHttp::default().download(
        &Request::new(format!("{}/game.lha", server.address)),
        &into,
        &progress,
    );
    assert_eq!(size, Ok(300_000));
    assert_eq!(std::fs::read(&into).unwrap(), body);
    assert_eq!(folder.names(), ["game.lha"]);
    let calls = calls.into_inner().unwrap();
    assert!(calls.len() > 2);
    assert_eq!(calls.last(), Some(&(300_000, Some(300_000))));
    assert!(calls.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    // Sizes are those of the file, never of a compressed transfer.
    assert_eq!(
        server.requests()[0].header("Accept-Encoding"),
        Some("identity")
    );
}

#[test]
fn a_cancelled_download_leaves_no_file() {
    let server = TestServer::start(|_| answer(200, &[], &vec![7; 4 << 20]));
    let folder = TempFolder::new();
    let into = folder.path().join("game.adf");
    let result = UreqHttp::default().download(
        &Request::new(format!("{}/game.adf", server.address)),
        &into,
        &|done, _| {
            if done > 0 {
                Proceed::Stop
            } else {
                Proceed::Continue
            }
        },
    );
    assert_eq!(result, Err(HttpError::Stopped));
    assert!(folder.names().is_empty());
}

#[test]
fn a_failed_download_leaves_no_file() {
    let server = TestServer::start(|_| answer(404, &[], b"not here"));
    let folder = TempFolder::new();
    let into = folder.path().join("game.adf");
    let result = UreqHttp::default().download(
        &Request::new(format!("{}/game.adf", server.address)),
        &into,
        &|_, _| Proceed::Continue,
    );
    assert_eq!(result, Err(HttpError::Status(404)));
    assert!(folder.names().is_empty());
}

#[test]
fn the_stack_waits_retries_and_serves_the_cache() {
    let count = Arc::new(AtomicU32::new(0));
    let counted = count.clone();
    let server = TestServer::start(
        move |request| match counted.fetch_add(1, Ordering::SeqCst) {
            0 => answer(503, &[("Retry-After", "7")], b""),
            _ if request.header("If-None-Match") == Some("\"v1\"") => answer(304, &[], b""),
            _ => answer(200, &[("ETag", "\"v1\"")], b"the list"),
        },
    );
    let clock = Arc::new(FakeClock::new(1_800_000_000));
    let waits = Arc::new(Mutex::new(Vec::new()));
    let reported = waits.clone();
    let limited = RateLimited::new(
        UreqHttp::new(clock.clone()),
        clock.clone(),
        move |host: &str, wait: Duration| reported.lock().unwrap().push((host.to_string(), wait)),
    );
    let folder = TempFolder::new();
    let http = Cached::new(limited, folder.path().join("http"));
    let request = Request::new(format!("{}/list", server.address));
    assert_eq!(http.get(&request).unwrap().body, b"the list");
    let again = http.get(&request).unwrap();
    assert_eq!(
        (again.status, again.body.as_slice()),
        (200, b"the list".as_slice())
    );
    assert_eq!(server.requests().len(), 3);
    // Seven seconds for Retry-After, one between the last two requests.
    assert_eq!(clock.monotonic(), Duration::from_secs(8));
    let host = "127.0.0.1".to_string();
    assert_eq!(
        *waits.lock().unwrap(),
        [
            (host.clone(), Duration::from_secs(7)),
            (host, Duration::from_secs(1))
        ]
    );
}

/// A server of `body` with `ETag`, and with ranges when `ranges`, whose `n`th answer sends at most
/// `sends[n]` bytes before it hangs up.
fn breaking_server(body: Vec<u8>, ranges: bool, sends: Vec<usize>) -> TestServer {
    let count = AtomicUsize::new(0);
    TestServer::start(move |request| {
        let from = (request.header("Range"))
            .filter(|_| ranges)
            .and_then(|range| {
                range
                    .strip_prefix("bytes=")?
                    .split_once('-')?
                    .0
                    .parse()
                    .ok()
            })
            .unwrap_or(0);
        let rest = &body[from..];
        let length = rest.len().to_string();
        let sent = sends
            .get(count.fetch_add(1, Ordering::SeqCst))
            .map_or(rest, |&send| &rest[..send.min(rest.len())]);
        let range = format!("bytes {from}-{}/{}", body.len() - 1, body.len());
        let mut headers = vec![("ETag", "\"v1\""), ("Content-Length", length.as_str())];
        if ranges {
            headers.push(("Accept-Ranges", "bytes"));
        }
        match from {
            0 => answer(200, &headers, sent),
            _ => {
                headers.push(("Content-Range", range.as_str()));
                answer(206, &headers, sent)
            }
        }
    })
}

#[test]
fn a_body_that_breaks_off_is_resumed_where_it_stopped() {
    let body: Vec<u8> = (0..300_000u32).map(|index| (index % 251) as u8).collect();
    let server = breaking_server(body.clone(), true, vec![100_000, 50_000]);
    let clock = Arc::new(FakeClock::new(1_800_000_000));
    let http = UreqHttp::new(clock.clone());
    let request = Request::new(format!("{}/INDEX", server.address));
    let response = http.get(&request).unwrap();
    assert!(response.body == body, "{} bytes", response.body.len());
    let asked = server.requests();
    let ranges: Vec<Option<&str>> = asked.iter().map(|asked| asked.header("Range")).collect();
    assert_eq!(
        ranges,
        [
            None,
            Some("bytes=100000-299999"),
            Some("bytes=150000-299999")
        ]
    );
    assert!(
        asked[1..]
            .iter()
            .all(|asked| asked.header("If-Range") == Some("\"v1\""))
    );
    // A second before each request again.
    assert_eq!(clock.monotonic(), Duration::from_secs(2));
}

#[test]
fn a_download_that_breaks_off_is_resumed_into_its_file() {
    let body: Vec<u8> = (0..300_000u32).map(|index| (index % 253) as u8).collect();
    let server = breaking_server(body.clone(), true, vec![70_000]);
    let folder = TempFolder::new();
    let into = folder.path().join("game.lha");
    let calls = Mutex::new(Vec::new());
    let progress = |done: u64, total: Option<u64>| {
        calls.lock().unwrap().push((done, total));
        Proceed::Continue
    };
    let http = UreqHttp::new(Arc::new(FakeClock::new(1_800_000_000)));
    let request = Request::new(format!("{}/game.lha", server.address));
    assert_eq!(http.download(&request, &into, &progress), Ok(300_000));
    assert!(std::fs::read(&into).unwrap() == body);
    assert_eq!(folder.names(), ["game.lha"]);
    let calls = calls.into_inner().unwrap();
    assert_eq!(calls.last(), Some(&(300_000, Some(300_000))));
    assert!(calls.windows(2).all(|pair| pair[0].0 <= pair[1].0));
}

#[test]
fn a_server_without_ranges_is_asked_for_all_of_it_again() {
    let body = vec![9; 200_000];
    let server = breaking_server(body.clone(), false, vec![120_000]);
    let clock = Arc::new(FakeClock::new(1_800_000_000));
    let request = Request::new(format!("{}/INDEX", server.address));
    let response = UreqHttp::new(clock.clone()).get(&request).unwrap();
    assert_eq!(response.body.len(), body.len());
    let asked = server.requests();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1].header("Range"), None);
    assert_eq!(clock.monotonic(), Duration::from_secs(2));
}

#[test]
fn a_body_that_keeps_breaking_off_is_incomplete_and_leaves_no_file() {
    let server = breaking_server(vec![5; 100_000], true, vec![1000, 0, 0, 0, 0]);
    let clock = Arc::new(FakeClock::new(1_800_000_000));
    let http = UreqHttp::new(clock.clone());
    let folder = TempFolder::new();
    let into = folder.path().join("game.adf");
    let request = Request::new(format!("{}/game.adf", server.address));
    let result = http.download(&request, &into, &|_, _| Proceed::Continue);
    assert_eq!(result, Err(HttpError::Incomplete));
    assert!(folder.names().is_empty());
    // One try that brought bytes, then three without: 1, 2 and 4 s apart.
    assert_eq!(server.requests().len(), 4);
    assert_eq!(clock.monotonic(), Duration::from_secs(7));
}
