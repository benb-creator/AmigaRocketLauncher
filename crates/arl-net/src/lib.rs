//! HTTP for worker threads: blocking, polite (one request per second per host), cached.

pub mod cache;
pub mod clock;
pub mod http;
pub mod rate;
pub mod replay;
pub mod ureq_http;
pub mod work;

pub use cache::Cached;
pub use clock::{Clock, FakeClock, SystemClock};
pub use http::{Http, HttpError, Proceed, Request, Response, RetryAfter};
pub use rate::RateLimited;
pub use replay::ReplayHttp;
pub use ureq_http::UreqHttp;
pub use work::{Cancelled, WorkContext};
