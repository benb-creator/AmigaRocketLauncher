// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::{Path, PathBuf};

use crate::{Http, HttpError, Proceed, Request, Response};

/// Keeps bodies with `ETag` and `Last-Modified` in a folder; asks conditionally; serves the body on 304.
pub struct Cached<H: Http> {
    inner: H,
    folder: PathBuf,
}

impl<H: Http> Cached<H> {
    pub fn new(inner: H, folder: PathBuf) -> Cached<H> {
        Cached { inner, folder }
    }
}

impl<H: Http> Http for Cached<H> {
    fn get(&self, request: &Request) -> Result<Response, HttpError> {
        todo!()
    }

    fn download(
        &self,
        request: &Request,
        into: &Path,
        progress: &dyn Fn(u64, Option<u64>) -> Proceed,
    ) -> Result<u64, HttpError> {
        todo!()
    }
}
