use std::sync::Arc;

use arl_net::{Cached, FakeClock, Http, HttpError, Proceed, Request};

use crate::common::{Scripted, TempFolder, answer};

fn cached() -> (Cached<Scripted>, Scripted, TempFolder) {
    let scripted = Scripted::new(Arc::new(FakeClock::new(0)));
    let folder = TempFolder::new();
    (
        Cached::new(scripted.clone(), folder.path().join("http")),
        scripted,
        folder,
    )
}

const LIST: &str = "https://aminet.net/INDEX";

#[test]
fn not_modified_serves_the_stored_body() {
    let (cached, scripted, _folder) = cached();
    let headers = [
        ("ETag", "\"v1\""),
        ("Last-Modified", "Sun, 06 Nov 1994 08:49:37 GMT"),
        ("Content-Type", "text/plain"),
    ];
    scripted.add_answer(Ok(answer(200, &headers, b"FatalM2.lha game/shoot\n\nmore")));
    scripted.add_answer(Ok(answer(304, &[], b"")));
    let first = cached.get(&Request::new(LIST)).unwrap();
    let second = cached.get(&Request::new(LIST)).unwrap();
    assert_eq!(second, first);
    assert_eq!(second.status, 200);
    assert_eq!(second.header("content-type"), Some("text/plain"));
    let asked = scripted.asked();
    assert_eq!(asked[0].0.header("If-None-Match"), None);
    assert_eq!(asked[1].0.header("If-None-Match"), Some("\"v1\""));
    assert_eq!(
        asked[1].0.header("If-Modified-Since"),
        Some("Sun, 06 Nov 1994 08:49:37 GMT")
    );
}

#[test]
fn a_new_body_replaces_the_stored_one() {
    let (cached, scripted, _folder) = cached();
    scripted.add_answer(Ok(answer(200, &[("ETag", "\"v1\"")], b"old")));
    scripted.add_answer(Ok(answer(200, &[("ETag", "\"v2\"")], b"new")));
    scripted.add_answer(Ok(answer(304, &[], b"")));
    cached.get(&Request::new(LIST)).unwrap();
    assert_eq!(cached.get(&Request::new(LIST)).unwrap().body, b"new");
    assert_eq!(cached.get(&Request::new(LIST)).unwrap().body, b"new");
    assert_eq!(
        scripted.asked()[2].0.header("If-None-Match"),
        Some("\"v2\"")
    );
}

#[test]
fn answers_without_validators_are_not_kept() {
    let (cached, scripted, folder) = cached();
    cached.get(&Request::new(LIST)).unwrap();
    cached.get(&Request::new(LIST)).unwrap();
    assert!(
        scripted
            .asked()
            .iter()
            .all(|(request, _)| request.headers.is_empty())
    );
    assert!(folder.names().is_empty());
}

#[test]
fn addresses_are_kept_apart() {
    let (cached, scripted, _folder) = cached();
    scripted.add_answer(Ok(answer(200, &[("ETag", "\"a\"")], b"a")));
    scripted.add_answer(Ok(answer(200, &[("ETag", "\"b\"")], b"b")));
    scripted.add_answer(Ok(answer(304, &[], b"")));
    cached.get(&Request::new("https://a.org/x")).unwrap();
    cached.get(&Request::new("https://a.org/y")).unwrap();
    assert_eq!(
        cached.get(&Request::new("https://a.org/x")).unwrap().body,
        b"a"
    );
    assert_eq!(scripted.asked()[2].0.header("If-None-Match"), Some("\"a\""));
}

#[test]
fn a_damaged_entry_is_a_miss() {
    let (cached, scripted, folder) = cached();
    scripted.add_answer(Ok(answer(200, &[("ETag", "\"v1\"")], b"body")));
    cached.get(&Request::new(LIST)).unwrap();
    let http = folder.path().join("http");
    let entry = std::fs::read_dir(&http)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(&entry, b"https://aminet.net/INDEX\nno blank line").unwrap();
    cached.get(&Request::new(LIST)).unwrap();
    assert_eq!(scripted.asked()[1].0.header("If-None-Match"), None);
}

#[test]
fn errors_and_other_requests_pass_through() {
    let (cached, scripted, folder) = cached();
    scripted.add_answer(Err(HttpError::Status(404)));
    assert_eq!(cached.get(&Request::new(LIST)), Err(HttpError::Status(404)));
    let mut range = Request::new(LIST);
    range.range = Some((0, 9));
    scripted.add_answer(Ok(answer(206, &[("ETag", "\"v1\"")], b"part")));
    assert_eq!(cached.get(&range).unwrap().status, 206);
    let mut conditional = Request::new(LIST);
    conditional
        .headers
        .push(("If-None-Match".into(), "\"v0\"".into()));
    scripted.add_answer(Ok(answer(304, &[], b"")));
    assert_eq!(cached.get(&conditional).unwrap().status, 304);
    let into = folder.path().join("file");
    cached
        .download(&Request::new(LIST), &into, &|_, _| Proceed::Continue)
        .unwrap();
    assert!(!folder.path().join("http").exists());
}
