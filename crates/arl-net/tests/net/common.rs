use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use arl_net::{Clock, FakeClock, Http, HttpError, Proceed, Request, Response};

/// An empty folder under the system's temporary folder, removed when dropped.
pub struct TempFolder(PathBuf);

impl TempFolder {
    pub fn new() -> TempFolder {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "arl-net-test-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        TempFolder(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The names of the files in the folder.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn answer(status: u16, headers: &[(&str, &str)], body: &[u8]) -> Response {
    Response {
        status,
        headers: headers
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect(),
        body: body.to_vec(),
    }
}

/// An `Http` that answers from a script (200 "ok" when it is empty) and records each request with the
/// fake time it was sent at.
#[derive(Clone)]
pub struct Scripted {
    clock: Arc<FakeClock>,
    script: Arc<Mutex<Script>>,
}

#[derive(Default)]
struct Script {
    answers: VecDeque<Result<Response, HttpError>>,
    asked: Vec<(Request, Duration)>,
}

impl Scripted {
    pub fn new(clock: Arc<FakeClock>) -> Scripted {
        Scripted {
            clock,
            script: Arc::default(),
        }
    }

    pub fn add_answer(&self, answer: Result<Response, HttpError>) {
        self.script.lock().unwrap().answers.push_back(answer);
    }

    /// The requests so far, with their times.
    pub fn asked(&self) -> Vec<(Request, Duration)> {
        self.script.lock().unwrap().asked.clone()
    }

    pub fn times(&self) -> Vec<u64> {
        self.asked()
            .iter()
            .map(|(_, time)| time.as_secs())
            .collect()
    }
}

impl Http for Scripted {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        let mut script = self.script.lock().unwrap();
        script.asked.push((request.clone(), self.clock.monotonic()));
        script
            .answers
            .pop_front()
            .unwrap_or_else(|| Ok(answer(200, &[], b"ok")))
    }

    fn download(
        &self,
        request: &Request,
        into: &Path,
        _: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        let response = self.get(request)?;
        std::fs::write(into, &response.body).unwrap();
        Ok(response.body.len() as u64)
    }
}

/// An HTTP/1.1 server on 127.0.0.1 that answers by a function and records the requests (path and headers).
pub struct TestServer {
    pub address: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl TestServer {
    pub fn start(answer: impl Fn(&Request) -> Response + Send + 'static) -> TestServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let mut request = Request::new(line.split(' ').nth(1).unwrap_or("/"));
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    let Some((name, value)) = line.trim_end().split_once(':') else {
                        break;
                    };
                    request
                        .headers
                        .push((name.trim().to_string(), value.trim().to_string()));
                }
                let response = answer(&request);
                recorded.lock().unwrap().push(request);
                let mut head =
                    format!("HTTP/1.1 {} Test\r\nConnection: close\r\n", response.status);
                // An answer that names its own length can send less: a connection that breaks off.
                if response.header("Content-Length").is_none() {
                    head.push_str(&format!("Content-Length: {}\r\n", response.body.len()));
                }
                for (name, value) in &response.headers {
                    head.push_str(&format!("{name}: {value}\r\n"));
                }
                head.push_str("\r\n");
                // The client may hang up early (a cancelled download).
                let _ = stream
                    .write_all(head.as_bytes())
                    .and_then(|()| stream.write_all(&response.body));
            }
        });
        TestServer { address, requests }
    }

    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }
}
