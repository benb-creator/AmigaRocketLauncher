// Stub declarations: remove this line when the bodies are written.
#![allow(unused_variables, dead_code)]

use std::path::Path;
use std::sync::Arc;

use crate::{Http, HttpError, Proceed, Request, Response};

/// `Http` over `ureq` with timeouts and ARL's User-Agent.
pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new() -> UreqHttp {
        // ureq's default provider is aws-lc-rs, which needs CMake per target; ARL uses ring.
        // rustls deprecates ring's provider since 0.23.48 for lack of post-quantum key exchange.
        #[allow(deprecated)]
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let config = ureq::Agent::config_builder().tls_config(tls).build();
        UreqHttp { agent: ureq::Agent::new_with_config(config) }
    }
}

impl Default for UreqHttp {
    fn default() -> Self {
        Self::new()
    }
}

impl Http for UreqHttp {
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
