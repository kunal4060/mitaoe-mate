//! Scripted in-memory transport for tests (feature `test-util`).
//!
//! Responses are queued in order; every request is recorded for
//! assertions (method, URL, headers, body — tests use invented
//! credentials only). An unscripted request fails as
//! `NeverSent` with a loud message, so a test that drives the
//! client somewhere unexpected fails instead of silently passing.
//! No sockets, no network: the whole login dance is fixture-driven.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use erp_proto::http::{Request, Response};

use crate::transport::{Transport, TransportError};

/// Poison-tolerant lock: a panicking test must not cascade into
/// every later scripted step.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

enum Step {
    Respond(Response),
    Fail(TransportError),
}

/// A [`Transport`] that replays a script. See module docs.
pub struct ScriptedTransport {
    steps: Mutex<VecDeque<Step>>,
    requests: Mutex<Vec<Request>>,
}

impl Default for ScriptedTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptedTransport {
    pub fn new() -> Self {
        Self {
            steps: Mutex::new(VecDeque::new()),
            requests: Mutex::new(Vec::new()),
        }
    }

    /// Queue one response (status, headers, set-cookies, body).
    pub fn push_response(
        &self,
        status: u16,
        headers: Vec<(String, String)>,
        set_cookies: Vec<String>,
        body: impl Into<Vec<u8>>,
    ) -> &Self {
        lock(&self.steps).push_back(Step::Respond(Response {
            status,
            headers,
            set_cookies,
            body: body.into(),
        }));
        self
    }

    /// Queue a 200 HTML page.
    pub fn push_html(&self, html: &str) -> &Self {
        self.push_response(
            200,
            vec![("Content-Type".to_string(), "text/html".to_string())],
            Vec::new(),
            html.as_bytes().to_vec(),
        )
    }

    /// Queue a redirect hop with optional `Set-Cookie` values.
    pub fn push_redirect(&self, location: &str, set_cookies: Vec<String>) -> &Self {
        self.push_response(
            302,
            vec![("Location".to_string(), location.to_string())],
            set_cookies,
            Vec::new(),
        )
    }

    /// Queue a transport failure (never-sent / sent-unknown / …).
    pub fn push_error(&self, error: TransportError) -> &Self {
        lock(&self.steps).push_back(Step::Fail(error));
        self
    }

    /// Every request sent so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        lock(&self.requests).clone()
    }

    /// Requests with this method (e.g. count login POSTs).
    pub fn count_method(&self, method: erp_proto::http::Method) -> usize {
        self.requests()
            .iter()
            .filter(|r| r.method == method)
            .count()
    }

    /// Scripted steps not yet consumed; a finished dance should
    /// leave zero.
    pub fn remaining(&self) -> usize {
        lock(&self.steps).len()
    }
}

/// Shared handle so a test can inspect the request log while the
/// client owns the transport.
impl Transport for std::sync::Arc<ScriptedTransport> {
    async fn send(&self, request: Request, body_limit: usize) -> Result<Response, TransportError> {
        (**self).send(request, body_limit).await
    }
}

impl Transport for ScriptedTransport {
    async fn send(&self, request: Request, body_limit: usize) -> Result<Response, TransportError> {
        lock(&self.requests).push(request);
        let mut steps = lock(&self.steps);
        let Some(step) = steps.pop_front() else {
            return Err(TransportError::never_sent(
                "scripted transport: unscripted request",
            ));
        };
        match step {
            // Over-cap bodies are handed on like the phone
            // transport does (its host stack already buffered
            // them): the client's hop stores Set-Cookie before
            // its caps check rejects the body. Rejecting here
            // would discard the session cookies with the body.
            Step::Respond(response) => {
                let _ = body_limit;
                Ok(response)
            }
            Step::Fail(error) => Err(error),
        }
    }
}
