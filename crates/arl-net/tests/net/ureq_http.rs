use std::net::TcpListener;
use std::sync::atomic::{AtomicU32, Ordering};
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
    let response = UreqHttp::new().get(&request).unwrap();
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
    let http = UreqHttp::new();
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
    let result = UreqHttp::new().get(&Request::new(format!("http://127.0.0.1:{port}/")));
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
    let size = UreqHttp::new().download(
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
    let result = UreqHttp::new().download(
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
    let result = UreqHttp::new().download(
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
        UreqHttp::new(),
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
