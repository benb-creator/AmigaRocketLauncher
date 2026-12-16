use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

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
        Request {
            address: address.into(),
            headers: Vec::new(),
            range: None,
        }
    }

    /// The host name of the address, without user and port.
    pub fn host(&self) -> &str {
        let rest = self
            .address
            .split_once("://")
            .map_or(self.address.as_str(), |(_, rest)| rest);
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        // `[::1]:80` has a port, `[::1]` has none.
        match host.rsplit_once(':') {
            Some((name, port)) if port.bytes().all(|byte| byte.is_ascii_digit()) => name,
            _ => host,
        }
    }

    /// A header's value; names are compared without case.
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }
}

/// An answer with its whole body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// A header's value; names are compared without case.
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// The answer as `Http` returns it: 2xx and 304 pass, 429 and 503 are `Busy`, other codes `Status`.
    pub fn checked(self) -> Result<Response, HttpError> {
        match self.status {
            200..=299 | 304 => Ok(self),
            429 | 503 => Err(HttpError::Busy {
                status: self.status,
                retry_after: self.header("Retry-After").and_then(RetryAfter::parse),
            }),
            status => Err(HttpError::Status(status)),
        }
    }
}

fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// A blocking HTTP client; used on `Net` lanes only.
///
/// Both methods succeed only on 2xx and 304 answers; other answers are errors (see `Response::checked`).
pub trait Http: Send + Sync {
    fn get(&self, request: &Request) -> Result<Response, HttpError>;
    /// Writes the body into a file; `progress` gets bytes done and total and can stop. Returns the size.
    /// The file appears only when the body is complete; on any failure it is not there.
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
    /// The server asked to wait (429, 503); `RateLimited` waits and asks again.
    #[error("server busy ({status})")]
    Busy {
        status: u16,
        retry_after: Option<RetryAfter>,
    },
    /// The host failed three times and is not asked again in this session.
    #[error("host suspended")]
    HostSuspended,
    /// The progress callback asked to stop.
    #[error("stopped")]
    Stopped,
    /// The body broke off before its end, also when asked for again.
    #[error("the answer ended early")]
    Incomplete,
    #[error("i/o: {0}")]
    Io(String),
}

/// How long a busy server asks to wait (`Retry-After`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetryAfter {
    Seconds(u64),
    /// Seconds since 1970.
    At(i64),
}

impl RetryAfter {
    /// Reads delay seconds or an HTTP date (`Sun, 06 Nov 1994 08:49:37 GMT`).
    pub fn parse(text: &str) -> Option<RetryAfter> {
        let text = text.trim();
        if let Ok(seconds) = text.parse() {
            return Some(RetryAfter::Seconds(seconds));
        }
        // Only IMF-fixdate; the two obsolete date forms fall back to the limiter's own back-off.
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let fields: Vec<&str> = text.split_ascii_whitespace().collect();
        let [_, day, month, year, time, "GMT"] = fields[..] else {
            return None;
        };
        let month = MONTHS.iter().position(|name| *name == month)? as i64 + 1;
        let (day, year) = (day.parse::<i64>().ok()?, year.parse::<i64>().ok()?);
        let mut clock = time.split(':').map(|part| part.parse::<i64>().ok());
        let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);
        if !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
            return None;
        }
        // Days since 1970 of a civil date (H. Hinnant's algorithm, years starting in March).
        let shifted = if month <= 2 { year - 1 } else { year };
        let era = shifted.div_euclid(400);
        let year_of_era = shifted - era * 400;
        let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        let days = era * 146_097 + day_of_era - 719_468;
        Some(RetryAfter::At(
            days * 86_400 + hour * 3600 + minute * 60 + second,
        ))
    }

    /// The time to wait from `now` (seconds since 1970).
    pub fn wait(self, now: i64) -> Duration {
        match self {
            RetryAfter::Seconds(seconds) => Duration::from_secs(seconds),
            RetryAfter::At(time) => Duration::from_secs(time.saturating_sub(now).max(0) as u64),
        }
    }
}

/// Writes a file through `<into>.part`, which `write` fills from its start and sizes; the part is
/// renamed to `into` when `write` succeeds, else removed.
pub(crate) fn save(
    into: &Path,
    write: impl FnOnce(&mut File) -> Result<u64, HttpError>,
) -> Result<u64, HttpError> {
    let mut part = into.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let written = File::create(&part)
        .map_err(HttpError::from)
        .and_then(|mut file| {
            let size = write(&mut file)?;
            // A try that started over may have left more behind.
            file.set_len(size)?;
            // Downloads go to sticks that may be pulled out right after.
            file.sync_all()?;
            fs::rename(&part, into)?;
            Ok(size)
        });
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

/// Copies a body into `out` and counts it in `done`; `progress` gets bytes done and total before
/// each read and can stop.
pub(crate) fn copy(
    body: &mut dyn Read,
    out: &mut dyn Write,
    done: &mut u64,
    total: Option<u64>,
    progress: &dyn Fn(u64, Option<u64>) -> Proceed,
) -> Result<(), HttpError> {
    let mut buffer = vec![0; 64 * 1024];
    while progress(*done, total) == Proceed::Continue {
        let count = body.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        out.write_all(&buffer[..count])?;
        *done += count as u64;
    }
    Err(HttpError::Stopped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_drops_scheme_user_port_and_path() {
        let host = |address: &str| Request::new(address).host().to_string();
        assert_eq!(host("https://aminet.net/INDEX"), "aminet.net");
        assert_eq!(host("http://127.0.0.1:8080/a?b=c"), "127.0.0.1");
        assert_eq!(host("https://user:secret@example.org:443"), "example.org");
        assert_eq!(host("http://example.org?query"), "example.org");
        assert_eq!(host("http://[::1]:80/x"), "[::1]");
        assert_eq!(host("http://[::1]/x"), "[::1]");
    }

    #[test]
    fn headers_are_found_without_case() {
        let mut request = Request::new("http://example.org/");
        request
            .headers
            .push(("If-None-Match".into(), "\"a\"".into()));
        assert_eq!(request.header("if-none-match"), Some("\"a\""));
        assert_eq!(request.header("ETag"), None);
    }

    #[test]
    fn checked_maps_statuses() {
        let answer = |status: u16, headers: &[(&str, &str)]| Response {
            status,
            headers: headers
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            body: Vec::new(),
        };
        assert!(answer(200, &[]).checked().is_ok());
        assert!(answer(206, &[]).checked().is_ok());
        assert!(answer(304, &[]).checked().is_ok());
        assert_eq!(answer(404, &[]).checked(), Err(HttpError::Status(404)));
        assert_eq!(answer(500, &[]).checked(), Err(HttpError::Status(500)));
        assert_eq!(
            answer(429, &[("retry-after", "120")]).checked(),
            Err(HttpError::Busy {
                status: 429,
                retry_after: Some(RetryAfter::Seconds(120))
            })
        );
        assert_eq!(
            answer(503, &[("Retry-After", "soon")]).checked(),
            Err(HttpError::Busy {
                status: 503,
                retry_after: None
            })
        );
    }

    #[test]
    fn retry_after_reads_seconds_and_dates() {
        assert_eq!(RetryAfter::parse(" 30 "), Some(RetryAfter::Seconds(30)));
        // The example of RFC 9110, 5.6.7.
        assert_eq!(
            RetryAfter::parse("Sun, 06 Nov 1994 08:49:37 GMT"),
            Some(RetryAfter::At(784_111_777))
        );
        assert_eq!(
            RetryAfter::parse("Thu, 01 Jan 1970 00:00:00 GMT"),
            Some(RetryAfter::At(0))
        );
        assert_eq!(
            RetryAfter::parse("Tue, 29 Feb 2028 23:59:59 GMT"),
            Some(RetryAfter::At(1_835_481_599))
        );
        assert_eq!(RetryAfter::parse("Sunday, 06-Nov-94 08:49:37 GMT"), None);
        assert_eq!(RetryAfter::parse("Sun, 06 Foo 1994 08:49:37 GMT"), None);
        assert_eq!(RetryAfter::parse("Sun, 06 Nov 1994 25:49:37 GMT"), None);
        assert_eq!(RetryAfter::parse("-5"), None);
        assert_eq!(RetryAfter::parse(""), None);
    }

    #[test]
    fn retry_after_waits_from_now() {
        assert_eq!(RetryAfter::Seconds(5).wait(1000), Duration::from_secs(5));
        assert_eq!(RetryAfter::At(1060).wait(1000), Duration::from_secs(60));
        assert_eq!(RetryAfter::At(900).wait(1000), Duration::ZERO);
    }
}
