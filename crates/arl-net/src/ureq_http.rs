use std::io::{self, Cursor, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::http::{copy, save};
use crate::{Clock, Http, HttpError, Proceed, Request, Response, SystemClock};

/// `Http` over `ureq` with timeouts and ARL's User-Agent; a body that breaks off is asked for again.
pub struct UreqHttp {
    agent: ureq::Agent,
    /// Waits before a body is asked for again.
    clock: Arc<dyn Clock>,
}

impl UreqHttp {
    pub fn new(clock: Arc<dyn Clock>) -> UreqHttp {
        // ureq's default provider is aws-lc-rs, which needs CMake per target; ARL uses ring.
        // rustls deprecates ring's provider since 0.23.48 for lack of post-quantum key exchange,
        // which public game lists and files do not need.
        #[allow(deprecated)]
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(concat!(
                "AmigaRocketLauncher/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/benb-creator/AmigaRocketLauncher)"
            ))
            // `Response::checked` maps statuses; it needs the headers of 429 and 503.
            .http_status_as_error(false)
            .timeout_resolve(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            // No limit for a whole body, as downloads take long; a stalled read fails.
            .timeout_per_read(Some(Duration::from_secs(30)))
            .build();
        UreqHttp {
            agent: ureq::Agent::new_with_config(config),
            clock,
        }
    }

    /// Sends the request; returns the checked head of the answer and its unread body.
    fn send(&self, request: &Request) -> Result<(Response, ureq::Body), HttpError> {
        let mut builder = self.agent.get(&request.address);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        if let Some((first, last)) = request.range {
            builder = builder.header("Range", format!("bytes={first}-{last}"));
        }
        let (head, body) = builder.call()?.into_parts();
        let headers = head
            .headers
            .iter()
            .map(|(name, value)| {
                (
                    name.to_string(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();
        let response = Response {
            status: head.status.as_u16(),
            headers,
            body: Vec::new(),
        }
        .checked()?;
        Ok((response, body))
    }

    /// Sends the request and writes the body into `out`; returns the head of the answer and the
    /// size of the body. `limit` bounds each body read.
    ///
    /// A body that breaks off before its end (or before its `Content-Length`) is asked for again,
    /// a second later: the rest when the server sends ranges of this version of the file, else
    /// all of it. The wait doubles after each try that brings no new bytes; the third such try in
    /// a row ends with `Incomplete`. In 2026 aminet.net closed the connection of its 7 MB INDEX
    /// after 1 to 5 MB, for curl as well.
    fn receive(
        &self,
        request: &Request,
        out: &mut (impl Write + Seek),
        limit: u64,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<(Response, u64), HttpError> {
        let (mut head, mut body) = self.send(request)?;
        let mut size = body.content_length();
        // `continues`: the body goes on from the bytes kept (the first one, or the rest of a range).
        let (mut done, mut failures, mut continues) = (0, 0, true);
        loop {
            let before = done;
            let reader = &mut body.into_with_config().limit(limit).reader();
            match copy(reader, out, &mut done, size, progress) {
                Ok(()) if size.is_none_or(|size| done == size) => return Ok((head, done)),
                Ok(()) | Err(HttpError::Incomplete) => {}
                Err(error) => return Err(error),
            }
            let resume = match (head.header("ETag").or(head.header("Last-Modified")), size) {
                (Some(version), Some(size))
                    if request.range.is_none() && head.header("Accept-Ranges") == Some("bytes") =>
                {
                    Some((version.to_string(), size))
                }
                _ => None,
            };
            failures = if resume.is_some() && continues && done > before {
                0
            } else {
                failures + 1
            };
            if failures == 3 {
                log::warn!(
                    "{}: the answer broke off at {done} of {size:?} bytes three times",
                    request.address
                );
                return Err(HttpError::Incomplete);
            }
            log::info!(
                "{}: the answer broke off at {done} of {size:?} bytes; asking again",
                request.address
            );
            self.clock.sleep(Duration::from_secs(1 << failures));
            let mut again = request.clone();
            if let Some((version, size)) = &resume {
                again.range = Some((done, size - 1));
                again.headers.push(("If-Range".into(), version.clone()));
            }
            let (answer, rest) = self.send(&again)?;
            let from = format!("bytes {done}-");
            continues = resume.is_some()
                && answer.status == 206
                && answer
                    .header("Content-Range")
                    .is_some_and(|range| range.starts_with(&from));
            if !continues {
                // All of it again: from a server without ranges, of a new version, of the caller's range.
                if answer.status != head.status {
                    return Err(HttpError::Incomplete);
                }
                (done, size, head) = (0, rest.content_length(), answer);
            }
            out.seek(SeekFrom::Start(done))?;
            body = rest;
        }
    }
}

impl Default for UreqHttp {
    fn default() -> Self {
        Self::new(Arc::new(SystemClock::new()))
    }
}

impl Http for UreqHttp {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        let mut body = Cursor::new(Vec::new());
        // ureq's default limit of 10 MB is too small for Aminet's INDEX (7.3 MB in 2026, growing).
        let (mut response, size) =
            self.receive(request, &mut body, 64 << 20, &|_, _| Proceed::Continue)?;
        response.body = body.into_inner();
        // A try that started over may have left more behind.
        response.body.truncate(size as usize);
        Ok(response)
    }

    fn download(
        &self,
        request: &Request,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        // The file as it is, so that sizes and progress are those of the file, not of a compressed transfer.
        let mut request = request.clone();
        request
            .headers
            .push(("Accept-Encoding".into(), "identity".into()));
        save(into, |file| {
            Ok(self.receive(&request, file, u64::MAX, progress)?.1)
        })
    }
}

impl From<ureq::Error> for HttpError {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::Io(error) => match error.kind() {
                io::ErrorKind::TimedOut => HttpError::Timeout,
                // ureq's "Peer disconnected": the connection closed before the end of the answer.
                io::ErrorKind::UnexpectedEof => HttpError::Incomplete,
                io::ErrorKind::ConnectionRefused
                | io::ErrorKind::NetworkUnreachable
                | io::ErrorKind::NetworkDown
                | io::ErrorKind::HostUnreachable
                | io::ErrorKind::AddrNotAvailable => HttpError::Offline,
                _ => HttpError::Io(error.to_string()),
            },
            ureq::Error::HostNotFound
            | ureq::Error::ConnectionFailed
            | ureq::Error::Timeout(ureq::Timeout::Resolve) => HttpError::Offline,
            ureq::Error::Timeout(_) => HttpError::Timeout,
            ureq::Error::StatusCode(status) => HttpError::Status(status),
            error => HttpError::Io(error.to_string()),
        }
    }
}

/// ureq's body reader wraps its errors (timeouts) into `io::Error`; plain ones keep their kind.
impl From<io::Error> for HttpError {
    fn from(error: io::Error) -> Self {
        ureq::Error::from(error).into()
    }
}
