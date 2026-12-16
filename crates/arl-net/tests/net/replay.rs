use std::cell::Cell;
use std::fs;

use arl_net::{Http, HttpError, Proceed, ReplayHttp, Request, RetryAfter};

use crate::common::TempFolder;

/// A folder with recorded answers.
fn recorded() -> (ReplayHttp, TempFolder) {
    let folder = TempFolder::new();
    let path = folder.path();
    fs::write(
        path.join("answers.txt"),
        "# Recorded on 2026-12-16\n\
         https://aminet.net/INDEX   index.txt\n\
         https://aminet.net/game/shoot/FatalM2.readme head.txt\n\
         https://aminet.net/busy !503\n\
         https://aminet.net/gone !404\n\
         https://aminet.net/down !offline\n\
         https://aminet.net/slow !timeout\n\
         https://aminet.net/limited limited.txt\n",
    )
    .unwrap();
    fs::write(
        path.join("index.txt"),
        "A2KDeck.lha biz/dbase\nFatalM2.lha game/shoot\n",
    )
    .unwrap();
    fs::write(
        path.join("head.txt"),
        "HTTP/1.1 301 Moved Permanently\r\nLocation: https://aminet.net/x\r\n\r\n\
         HTTP/2 200\r\netag: \"r1\"\r\ncontent-type: text/plain\r\n\r\nShort: Shoot 'em up\n",
    )
    .unwrap();
    fs::write(
        path.join("limited.txt"),
        "HTTP/1.1 429 Too Many Requests\nRetry-After: 60\n\n",
    )
    .unwrap();
    (ReplayHttp::new(path.to_path_buf()), folder)
}

#[test]
fn answers_from_recorded_files() {
    let (replay, _folder) = recorded();
    let index = replay
        .get(&Request::new("https://aminet.net/INDEX"))
        .unwrap();
    assert_eq!(
        (index.status, index.body.as_slice()),
        (
            200,
            b"A2KDeck.lha biz/dbase\nFatalM2.lha game/shoot\n".as_slice()
        )
    );
    let readme = replay
        .get(&Request::new(
            "https://aminet.net/game/shoot/FatalM2.readme",
        ))
        .unwrap();
    assert_eq!(readme.status, 200);
    assert_eq!(readme.header("ETag"), Some("\"r1\""));
    assert_eq!(readme.header("Location"), None);
    assert_eq!(readme.body, b"Short: Shoot 'em up\n");
}

#[test]
fn simulates_failures() {
    let (replay, _folder) = recorded();
    let get = |address: &str| replay.get(&Request::new(address));
    assert_eq!(
        get("https://aminet.net/busy"),
        Err(HttpError::Busy {
            status: 503,
            retry_after: None
        })
    );
    assert_eq!(get("https://aminet.net/gone"), Err(HttpError::Status(404)));
    assert_eq!(get("https://aminet.net/down"), Err(HttpError::Offline));
    assert_eq!(get("https://aminet.net/slow"), Err(HttpError::Timeout));
    assert_eq!(
        get("https://aminet.net/limited"),
        Err(HttpError::Busy {
            status: 429,
            retry_after: Some(RetryAfter::Seconds(60))
        })
    );
}

#[test]
fn fails_on_other_addresses() {
    let (replay, _folder) = recorded();
    let Err(HttpError::Io(text)) = replay.get(&Request::new("https://aminet.net/RECENT")) else {
        panic!("an address that is not recorded must fail");
    };
    assert!(text.contains("https://aminet.net/RECENT"));
}

#[test]
fn answers_conditions_and_ranges() {
    let (replay, _folder) = recorded();
    let mut request = Request::new("https://aminet.net/game/shoot/FatalM2.readme");
    request
        .headers
        .push(("If-None-Match".into(), "\"r1\"".into()));
    let unchanged = replay.get(&request).unwrap();
    assert_eq!((unchanged.status, unchanged.body.len()), (304, 0));
    request.headers[0].1 = "\"r0\"".into();
    assert_eq!(replay.get(&request).unwrap().status, 200);
    let mut range = Request::new("https://aminet.net/INDEX");
    range.range = Some((2, 4));
    let part = replay.get(&range).unwrap();
    assert_eq!(
        (part.status, part.body.as_slice()),
        (206, b"KDe".as_slice())
    );
}

#[test]
fn downloads_with_progress() {
    let (replay, folder) = recorded();
    let into = folder.path().join("INDEX");
    let calls = Cell::new(Vec::new());
    let progress = |done: u64, total: Option<u64>| {
        let mut seen = calls.take();
        seen.push((done, total));
        calls.set(seen);
        Proceed::Continue
    };
    let size = replay
        .download(&Request::new("https://aminet.net/INDEX"), &into, &progress)
        .unwrap();
    assert_eq!(size, 45);
    assert_eq!(fs::read(&into).unwrap().len(), 45);
    let calls = calls.take();
    assert_eq!(calls.first(), Some(&(0, Some(45))));
    assert_eq!(calls.last(), Some(&(45, Some(45))));
}

#[test]
fn a_failed_download_leaves_no_file() {
    let (replay, folder) = recorded();
    let into = folder.path().join("gone");
    assert_eq!(
        replay.download(&Request::new("https://aminet.net/gone"), &into, &|_, _| {
            Proceed::Continue
        }),
        Err(HttpError::Status(404))
    );
    let stopped = replay.download(&Request::new("https://aminet.net/INDEX"), &into, &|_, _| {
        Proceed::Stop
    });
    assert_eq!(stopped, Err(HttpError::Stopped));
    assert!(!folder.names().iter().any(|name| name.starts_with("gone")));
}
