use std::fs;
use std::path::{Path, PathBuf};

use crate::http::{copy, save};
use crate::{Http, HttpError, Proceed, Request, Response};

/// Answers from recorded files (`tests/fixtures/http/<site>/`); fails on any other address.
///
/// `answers.txt` in the folder has a line `<address> <answer>` per recorded address; other lines are
/// ignored. The answer is a file in the folder that holds a body, or a whole answer with status line
/// and headers as `curl -i` writes it; or one of `!offline`, `!timeout`, `!<status>`. The folder is read
/// on every request, so a test can change the answers between requests. Requests with `If-None-Match`
/// or `If-Modified-Since` that match the recording get 304; range requests get their part.
pub struct ReplayHttp {
    folder: PathBuf,
}

impl ReplayHttp {
    pub fn new(folder: PathBuf) -> ReplayHttp {
        ReplayHttp { folder }
    }

    /// A recorded answer: a body alone, or status line, headers, empty line and body.
    fn read(&self, name: &str) -> Result<Response, HttpError> {
        let file = self.folder.join(name);
        let data = fs::read(&file)
            .map_err(|error| HttpError::Io(format!("{}: {error}", file.display())))?;
        let mut response = Response {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
        };
        let mut rest = data.as_slice();
        // After a redirect or `100 Continue`, `curl -i` writes several heads; the last one counts.
        while rest.starts_with(b"HTTP/") {
            let mut lines = rest.split(|&byte| byte == b'\n');
            let status_line = lines.next().unwrap_or_default();
            response.status = String::from_utf8_lossy(status_line)
                .split_ascii_whitespace()
                .nth(1)
                .and_then(|status| status.parse().ok())
                .ok_or_else(|| HttpError::Io(format!("bad status line in {}", file.display())))?;
            response.headers.clear();
            let mut used = status_line.len() + 1;
            for line in lines {
                used += line.len() + 1;
                let line = String::from_utf8_lossy(line);
                let Some((name, value)) = line.split_once(':') else {
                    break;
                };
                response
                    .headers
                    .push((name.trim().to_string(), value.trim().to_string()));
            }
            rest = &rest[used.min(rest.len())..];
        }
        response.body = rest.to_vec();
        Ok(response)
    }
}

impl Http for ReplayHttp {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        let index = self.folder.join("answers.txt");
        let answers = fs::read_to_string(&index)
            .map_err(|error| HttpError::Io(format!("{}: {error}", index.display())))?;
        let Some(answer) = answers
            .lines()
            .filter_map(|line| line.split_once(char::is_whitespace))
            .find(|(address, _)| *address == request.address)
            .map(|(_, answer)| answer.trim())
        else {
            return Err(HttpError::Io(format!(
                "no recorded answer for {}",
                request.address
            )));
        };
        let mut response = match answer.strip_prefix('!') {
            None => self.read(answer)?,
            Some("offline") => return Err(HttpError::Offline),
            Some("timeout") => return Err(HttpError::Timeout),
            Some(status) => Response {
                status: status
                    .parse()
                    .map_err(|_| HttpError::Io(format!("bad recorded status {answer}")))?,
                headers: Vec::new(),
                body: Vec::new(),
            },
        };
        let matches = |condition: &str, validator: &str| {
            request
                .header(condition)
                .is_some_and(|value| response.header(validator) == Some(value))
        };
        if response.status == 200
            && (matches("If-None-Match", "ETag") || matches("If-Modified-Since", "Last-Modified"))
        {
            response.status = 304;
            response.body.clear();
        }
        if let (200, Some((first, last))) = (response.status, request.range) {
            let end = (last as usize).saturating_add(1).min(response.body.len());
            response.body = response
                .body
                .get(first as usize..end)
                .unwrap_or_default()
                .to_vec();
            response.status = 206;
        }
        response.checked()
    }

    fn download(
        &self,
        request: &Request,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        let response = self.get(request)?;
        let total = Some(response.body.len() as u64);
        save(into, |file| {
            let mut done = 0;
            copy(
                &mut response.body.as_slice(),
                file,
                &mut done,
                total,
                progress,
            )?;
            Ok(done)
        })
    }
}
