//! A statement: one request, the start of the page it must return, and which
//! claims must agree. `check_plain` is the verifier's (and prover's local)
//! whole HTTP/HTML policy; it is pure and tested without TLS.

use std::collections::BTreeMap;

use crate::{
    error::{ProofError, ProofResult},
    http,
    pattern::{self, Found, Seg},
};

#[derive(Clone, Debug)]
pub struct Statement {
    /// Server name the certificate must be valid for, and the host the verifier dials.
    pub host: String,
    /// The whole request, every byte accounted for.
    pub request: Vec<Seg>,
    /// The page body from its first byte, up to the last claim it proves.
    pub page: Vec<Seg>,
    /// Pairs `(request claim, page claim)` that must be equal.
    pub same: Vec<(&'static str, &'static str)>,
}

/// What the verifier learned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proven {
    pub request: BTreeMap<String, String>,
    pub page: BTreeMap<String, String>,
    /// Lengths of the page holes.
    pub hole_lengths: BTreeMap<String, usize>,
}

fn claims(f: &Found) -> BTreeMap<String, String> {
    f.claims
        .iter()
        .map(|(n, v)| ((*n).to_string(), v.clone()))
        .collect()
}

fn proven(req: &Found, page: &Found) -> Proven {
    Proven {
        request: claims(req),
        page: claims(page),
        hole_lengths: page
            .holes
            .iter()
            .map(|(n, r)| ((*n).to_string(), r.len()))
            .collect(),
    }
}

impl Statement {
    /// The request half of [`Self::check_plain`]: the whole of `sent` matches
    /// the request pattern, with no CR/LF smuggled inside a hole or claim.
    fn check_request(&self, sent: &[u8]) -> ProofResult<Found> {
        let req = pattern::match_plain(sent, &self.request)
            .map_err(|e| ProofError::Statement(format!("request: {e}")))?;
        if req.end != sent.len() {
            return Err(ProofError::Statement(
                "request has bytes after the pattern".into(),
            ));
        }
        for (name, range) in &req.holes {
            let hole = sent.get(range.clone()).unwrap_or_default();
            if hole.iter().any(|&b| b == b'\r' || b == b'\n') {
                return Err(ProofError::Statement(format!(
                    "request hole {name} contains CR or LF"
                )));
            }
        }
        for (name, value) in &req.claims {
            if value.bytes().any(|b| b == b'\r' || b == b'\n') {
                return Err(ProofError::Statement(format!(
                    "request claim {name} contains CR or LF"
                )));
            }
        }
        if let Some((n, body_start)) = req.content_length
            && n != sent.len().saturating_sub(body_start)
        {
            return Err(ProofError::Statement(
                "Content-Length does not match the body".into(),
            ));
        }
        Ok(req)
    }

    /// Renders the request bytes for these hole and claim values, refusing
    /// values the verifier's own request check would reject (wrong length or
    /// charset, CR/LF header smuggling) instead of emitting them.
    pub fn render(&self, values: &BTreeMap<&str, &str>) -> ProofResult<Vec<u8>> {
        let mut head = Vec::new();
        let mut body = Vec::new();
        let mut in_body = false;
        let mut cl_at = None;
        for seg in &self.request {
            let out = if in_body { &mut body } else { &mut head };
            match seg {
                Seg::Lit(l) => out.extend_from_slice(l),
                Seg::Hole { name, .. } | Seg::Claim { name, .. } => {
                    let val = values
                        .get(name)
                        .ok_or_else(|| ProofError::Statement(format!("no value for {name}")))?;
                    out.extend_from_slice(val.as_bytes());
                }
                Seg::ContentLength => {
                    if in_body {
                        return Err(ProofError::Statement(
                            "Content-Length inside the body".into(),
                        ));
                    }
                    cl_at = Some(out.len());
                }
                Seg::BodyStart => in_body = true,
                Seg::Ws => {
                    return Err(ProofError::Statement(
                        "whitespace in a request pattern".into(),
                    ));
                }
            }
        }
        if let Some(at) = cl_at {
            let n = body.len().to_string();
            head.splice(at..at, n.bytes());
        }
        head.extend_from_slice(&body);
        self.check_request(&head)?;
        Ok(head)
    }

    /// Checks a plaintext request and response against this statement.
    ///
    /// Rejects extra request bytes, CR/LF inside request holes or claims (header smuggling),
    /// non-200 status, `Set-Cookie`, compressed or malformed HTTP responses, and
    /// any page that does not match `self.page` from body byte 0.
    pub fn check_plain(&self, sent: &[u8], recv: &[u8]) -> ProofResult<Proven> {
        let req = self.check_request(sent)?;

        let framed =
            http::frame(recv).map_err(|e| ProofError::Statement(format!("response: {e}")))?;
        if framed.status != 200 {
            return Err(ProofError::Statement(format!(
                "response status is {}",
                framed.status
            )));
        }
        let page = pattern::match_plain(&framed.body, &self.page)
            .map_err(|e| ProofError::Statement(format!("page: {e}")))?;

        let proven = proven(&req, &page);
        for (a, b) in &self.same {
            if !proven.request.contains_key(*a) || proven.request.get(*a) != proven.page.get(*b) {
                return Err(ProofError::Statement(format!(
                    "request {a} and page {b} differ"
                )));
            }
        }
        Ok(proven)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::{Content, binding};

    #[test]
    fn render_refuses_values_the_verifier_would_reject() {
        let stmt = Content::new(binding(
            "00112233445566778899aabbccddeeff",
            "0123456789abcdef0123456789abcdef",
        ))
        .statement()
        .unwrap();
        let good: BTreeMap<&str, &str> =
            [("JSESSIONID", "0123456789ABCDEF0123456789ABCDEF")].into();
        assert!(stmt.render(&good).is_ok());
        // Header smuggling, a short id and a non-hex id must not render at all,
        // not merely fail later at the verifier.
        for bad in [
            "0123456789ABCDEF0123456789ABCDE\r\nInjected: 1",
            "0123456789ABCDEF",
            "0123456789ABCDEF0123456789ABCDEZ",
        ] {
            let values: BTreeMap<&str, &str> = [("JSESSIONID", bad)].into();
            assert!(stmt.render(&values).is_err(), "{bad:?}");
        }
    }
}
