use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::http::save;
use crate::{Http, HttpError, Proceed, Request, Response};

/// `Http` over `ureq` with timeouts and ARL's User-Agent.
pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new() -> UreqHttp {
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
}

impl Default for UreqHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl Http for UreqHttp {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        let (mut response, mut body) = self.send(request)?;
        // ureq's default limit of 10 MB is too small for Aminet's INDEX (7.3 MB in 2026, growing).
        response.body = body.with_config().limit(64 << 20).read_to_vec()?;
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
        let (_, body) = self.send(&request)?;
        let total = body.content_length();
        save(&mut body.into_reader(), total, into, progress)
    }
}

impl From<ureq::Error> for HttpError {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::Io(error) => match error.kind() {
                io::ErrorKind::TimedOut => HttpError::Timeout,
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
