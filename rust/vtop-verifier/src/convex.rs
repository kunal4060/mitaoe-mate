//! Convex's two proof routes, with `Authorization: Bearer $VERIFIER_TOKEN`. All proof state
//! (tickets, proved marks, owner hashes) is Convex's; the verifier keeps none.

use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Uses up a ticket, `{ticket}` → `{device}`, or 404 when it is unknown, used or expired.
pub const PROOF_TICKET: &str = "/internal/proof-ticket";
/// The verdict on a ticket's proof ([`ProofDone`]).
pub const PROOF_DONE: &str = "/internal/proof-done";
/// Largest Convex response body read into memory. The ticket answer is one
/// short device id; anything bigger is not Convex answering normally.
const MAX_BODY: usize = 64 * 1024;

/// The verdict sent to [`PROOF_DONE`]: `{ticket, regno}`, or `{ticket, code}`. Convex asks the
/// engine for the regno's owner hash itself. `Debug` hides the ticket (a
/// bearer credential for the proof) and the regno.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofDone {
    pub ticket: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regno: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl std::fmt::Debug for ProofDone {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProofDone")
            .field("ticket", &"<redacted>")
            .field("regno", &self.regno.is_some())
            .field("code", &self.code)
            .finish()
    }
}

#[async_trait]
pub trait ConvexLink: Send + Sync {
    /// Uses up a proof ticket: the device it was issued to, or `None` when it is unknown,
    /// used or expired.
    async fn proof_ticket(&self, ticket: &str) -> Result<Option<String>, ConvexError>;
    /// The verdict on a ticket's proof.
    async fn proof_done(&self, done: &ProofDone) -> Result<(), ConvexError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvexError {
    Unavailable(String),
    /// Convex is at its proof cap for everyone (429).
    Busy,
}

pub struct HttpConvex {
    pub http: reqwest::Client,
    pub base_url: String,
    pub token: String,
}

impl HttpConvex {
    async fn post(
        &self,
        path: &str,
        body: &impl Serialize,
    ) -> Result<reqwest::Response, ConvexError> {
        self.http
            // `Config` strips the trailing slash, but a base built any
            // other way must not turn the route into `//internal/...`.
            .post(format!("{}{path}", self.base_url.trim_end_matches('/')))
            .bearer_auth(&self.token)
            .timeout(Duration::from_secs(40))
            .json(body)
            .send()
            .await
            .map_err(|error| ConvexError::Unavailable(error.without_url().to_string()))
    }
}

#[async_trait]
impl ConvexLink for HttpConvex {
    async fn proof_ticket(&self, ticket: &str) -> Result<Option<String>, ConvexError> {
        // A blank ticket names nothing Convex issued; do not spend a
        // bearer-authenticated call (or a log line there) on it.
        if ticket.trim().is_empty() {
            return Ok(None);
        }
        #[derive(Deserialize)]
        struct Ticketed {
            device: String,
        }
        let response = self
            .post(PROOF_TICKET, &json!({ "ticket": ticket }))
            .await?;
        match response.status().as_u16() {
            404 => return Ok(None),
            429 => return Err(ConvexError::Busy),
            _ => {}
        }
        succeeded(&response)?;
        let body = read_capped(response).await?;
        let body: Ticketed = serde_json::from_slice(&body)
            .map_err(|_| ConvexError::Unavailable("Convex sent a bad ticket answer".into()))?;
        Ok(Some(body.device))
    }

    async fn proof_done(&self, done: &ProofDone) -> Result<(), ConvexError> {
        if !verdict_is_sendable(done) {
            return Err(ConvexError::Unavailable(
                "refusing to send a verdict that is not exactly one of regno/code".into(),
            ));
        }
        let response = self.post(PROOF_DONE, done).await?;
        succeeded(&response)
    }
}

/// Reads a response body up to [`MAX_BODY`] bytes, refusing anything larger
/// instead of buffering an unbounded body from the network.
async fn read_capped(mut response: reqwest::Response) -> Result<Vec<u8>, ConvexError> {
    if response
        .content_length()
        .is_some_and(|len| len > MAX_BODY as u64)
    {
        return Err(ConvexError::Unavailable(
            "Convex sent an oversized answer".into(),
        ));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| ConvexError::Unavailable(error.without_url().to_string()))?
    {
        if body.len().saturating_add(chunk.len()) > MAX_BODY {
            return Err(ConvexError::Unavailable(
                "Convex sent an oversized answer".into(),
            ));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn succeeded(response: &reqwest::Response) -> Result<(), ConvexError> {
    if response.status().is_success() {
        Ok(())
    } else {
        Err(ConvexError::Unavailable(format!(
            "Convex answered {}",
            response.status()
        )))
    }
}

/// A verdict is exactly one of proved (`regno`) or failed (`code`)
/// for a named ticket. Both or neither is a bug in the caller, and
/// sending it would let Convex guess which verdict a proof got.
fn verdict_is_sendable(done: &ProofDone) -> bool {
    // Whitespace-only is empty: a blank regno/code/ticket would let
    // Convex record a verdict for nobody, or none at all.
    let exactly_one = matches!(
        (done.regno.as_deref(), done.code.as_deref()),
        (Some(regno), None) if !regno.trim().is_empty()
    ) || matches!(
        (done.regno.as_deref(), done.code.as_deref()),
        (None, Some(code)) if !code.trim().is_empty()
    );
    !done.ticket.trim().is_empty() && exactly_one
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_verdicts_are_never_sent() {
        for done in [
            ProofDone {
                ticket: "tk".into(),
                regno: Some("24BCE0001".into()),
                code: Some("proof_failed".into()),
            },
            ProofDone {
                ticket: "tk".into(),
                regno: None,
                code: None,
            },
            ProofDone {
                ticket: "tk".into(),
                regno: Some(String::new()),
                code: Some("proof_failed".into()),
            },
            ProofDone {
                ticket: String::new(),
                regno: Some("24BCE0001".into()),
                code: None,
            },
            ProofDone {
                ticket: "  ".into(),
                regno: Some("24BCE0001".into()),
                code: None,
            },
            ProofDone {
                ticket: "tk".into(),
                regno: Some("  ".into()),
                code: None,
            },
            ProofDone {
                ticket: "tk".into(),
                regno: None,
                code: Some("  ".into()),
            },
        ] {
            assert!(!verdict_is_sendable(&done), "{done:?}");
        }
        for done in [
            ProofDone {
                ticket: "tk".into(),
                regno: Some("24BCE0001".into()),
                code: None,
            },
            ProofDone {
                ticket: "tk".into(),
                regno: None,
                code: Some("proof_failed".into()),
            },
        ] {
            assert!(verdict_is_sendable(&done), "{done:?}");
        }
        let shown = format!(
            "{:?}",
            ProofDone {
                ticket: "tk-secret".into(),
                regno: Some("24BCE0001".into()),
                code: None,
            }
        );
        assert!(!shown.contains("tk-secret"), "{shown}");
        assert!(!shown.contains("24BCE0001"), "{shown}");
    }
}
