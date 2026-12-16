// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::{Path, PathBuf};

use crate::{Http, HttpError, Proceed, Request, Response};

/// Answers from recorded files (`tests/fixtures/http/<site>/`); fails on any other address.
pub struct ReplayHttp {
    folder: PathBuf,
}

impl ReplayHttp {
    pub fn new(folder: PathBuf) -> ReplayHttp {
        ReplayHttp { folder }
    }
}

impl Http for ReplayHttp {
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
