use std::path::Path;

/// A GET request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub address: String,
    pub headers: Vec<(String, String)>,
    /// First and last byte, inclusive.
    pub range: Option<(u64, u64)>,
}

impl Request {
    pub fn new(address: impl Into<String>) -> Request {
        Request { address: address.into(), headers: Vec::new(), range: None }
    }
}

/// An answer with its whole body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A blocking HTTP client; used on `Net` lanes only.
pub trait Http: Send + Sync {
    fn get(&self, request: &Request) -> Result<Response, HttpError>;
    /// Writes the body into a file; `progress` gets bytes done and total and can stop. Returns the size.
    fn download(
        &self,
        request: &Request,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError>;
}

/// Whether a download goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proceed {
    Continue,
    Stop,
}

/// Why a request failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    #[error("no network connection")]
    Offline,
    #[error("timed out")]
    Timeout,
    #[error("server answered {0}")]
    Status(u16),
    /// The host failed three times and is not asked again in this session.
    #[error("host suspended")]
    HostSuspended,
    /// The progress callback asked to stop.
    #[error("stopped")]
    Stopped,
    #[error("i/o: {0}")]
    Io(String),
}
