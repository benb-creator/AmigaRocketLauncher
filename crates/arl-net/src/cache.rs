use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Http, HttpError, Proceed, Request, Response};

/// Keeps bodies with `ETag` and `Last-Modified` in a folder; asks conditionally; serves the body on 304.
///
/// Only 200 answers with one of the two headers are kept. Range requests, requests the caller made
/// conditional and downloads pass through.
pub struct Cached<H: Http> {
    inner: H,
    folder: PathBuf,
    /// Numbers temporary files, so that two threads never write the same one.
    writes: AtomicU64,
}

impl<H: Http> Cached<H> {
    /// `folder` is the cache's own folder (`<cache>/http`); it is created with the first entry.
    pub fn new(inner: H, folder: PathBuf) -> Cached<H> {
        Cached {
            inner,
            folder,
            writes: AtomicU64::new(0),
        }
    }

    /// The stored answer for an address; `None` when there is none or the file is damaged.
    fn read(&self, file: &Path, address: &str) -> Option<Response> {
        // The file is the address, the headers as `name: value`, an empty line, the body.
        let mut data = fs::read(file).ok()?;
        let end = data.windows(2).position(|pair| pair == b"\n\n")?;
        let body = data.split_off(end + 2);
        let head = std::str::from_utf8(&data[..end]).ok()?;
        let mut lines = head.lines();
        if lines.next()? != address {
            return None;
        }
        let headers = lines
            .map(|line| {
                line.split_once(": ")
                    .map(|(name, value)| (name.to_string(), value.to_string()))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Response {
            status: 200,
            headers,
            body,
        })
    }

    /// Stores an answer through a temporary file; a failure only costs the next request its condition.
    fn write(&self, file: &Path, address: &str, response: &Response) {
        let mut data = format!("{address}\n").into_bytes();
        for (name, value) in &response.headers {
            if !name.contains(['\r', '\n']) && !value.contains(['\r', '\n']) {
                data.extend_from_slice(format!("{name}: {value}\n").as_bytes());
            }
        }
        data.push(b'\n');
        data.extend_from_slice(&response.body);
        let part = file.with_extension(format!(
            "{}.tmp",
            self.writes.fetch_add(1, Ordering::Relaxed)
        ));
        let written = fs::create_dir_all(&self.folder)
            .and_then(|()| fs::write(&part, &data))
            .and_then(|()| fs::rename(&part, file));
        if let Err(error) = written {
            let _ = fs::remove_file(&part);
            log::warn!("cannot keep {address} in the cache: {error}");
        }
    }
}

impl<H: Http> Http for Cached<H> {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        if request.range.is_some()
            || request.header("If-None-Match").is_some()
            || request.header("If-Modified-Since").is_some()
        {
            return self.inner.get(request);
        }
        // FNV-1a gives a stable file name; the file repeats the address, so a collision is only a miss.
        let name = request
            .address
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
            });
        let file = self.folder.join(format!("{name:016x}"));
        let stored = self.read(&file, &request.address);
        let mut conditional = request.clone();
        if let Some(stored) = &stored {
            if let Some(tag) = stored.header("ETag") {
                conditional
                    .headers
                    .push(("If-None-Match".into(), tag.into()));
            }
            if let Some(time) = stored.header("Last-Modified") {
                conditional
                    .headers
                    .push(("If-Modified-Since".into(), time.into()));
            }
        }
        let response = self.inner.get(&conditional)?;
        match (response.status, stored) {
            (304, Some(stored)) => Ok(stored),
            (200, _)
                if response.header("ETag").is_some()
                    || response.header("Last-Modified").is_some() =>
            {
                self.write(&file, &request.address, &response);
                Ok(response)
            }
            _ => Ok(response),
        }
    }

    fn download(
        &self,
        request: &Request,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        self.inner.download(request, into, progress)
    }
}
