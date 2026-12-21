//! Axum HTTP helpers shared by HTTP server crates (`vtop-engine`, `vtop-verifier`, `vtop-mcp`).

use axum::Json;
use axum::http::{HeaderMap, header};
use axum::routing::{MethodRouter, get};

/// Returns a `GET` handler answering `{ "status": "ok", "service": service }` with
/// `Cache-Control: no-store`.
pub fn healthz<S: Clone + Send + Sync + 'static>(service: &'static str) -> MethodRouter<S> {
    get(move || async move {
        (
            [(header::CACHE_CONTROL, "no-store")],
            Json(serde_json::json!({ "status": "ok", "service": service })),
        )
    })
}

/// Extracts a trimmed, non-empty bearer token from `Authorization: Bearer <token>`.
/// The auth scheme is case-insensitive (RFC 7235 §2.1), so `bearer` and
/// `BEARER` are accepted too. More than one `Authorization` header is
/// refused rather than silently taking the first: which one a proxy or
/// a downstream check would honour is ambiguous.
pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let value = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    let (scheme, token) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim_ascii();
    // No whitespace or control inside the token itself: `Bearer a b`
    // (or a comma-joined pair of headers a proxy folded into one) is
    // not one token, and accepting the whole string would let this
    // check and a downstream one disagree about what was presented.
    (!token.is_empty()
        && token
            .bytes()
            .all(|byte| !byte.is_ascii_whitespace() && !byte.is_ascii_control()))
    .then_some(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::http::{HeaderValue, Request, StatusCode};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[test]
    fn bearer_token_parses_valid_headers() {
        let mut headers = HeaderMap::new();
        assert_eq!(bearer_token(&headers), None);

        headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Basic abc"));
        assert_eq!(bearer_token(&headers), None);

        headers.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer   "));
        assert_eq!(bearer_token(&headers), None);

        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer  secret-token "),
        );
        assert_eq!(bearer_token(&headers), Some("secret-token"));

        // Scheme case does not matter; a lookalike scheme does.
        for value in ["bearer secret-token", "BEARER secret-token"] {
            headers.insert(header::AUTHORIZATION, HeaderValue::from_static(value));
            assert_eq!(bearer_token(&headers), Some("secret-token"), "{value}");
        }
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearers secret-token"),
        );
        assert_eq!(bearer_token(&headers), None);

        // Whitespace inside the token: not one token, refuse it whole
        // rather than comparing (or truncating to) a piece of it.
        for value in ["Bearer a b", "Bearer a\tb", "Bearer a, Bearer b"] {
            headers.insert(header::AUTHORIZATION, HeaderValue::from_static(value));
            assert_eq!(bearer_token(&headers), None, "{value}");
        }

        // Two Authorization headers: refuse, do not pick the first.
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer first"),
        );
        headers.append(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer second"),
        );
        assert_eq!(bearer_token(&headers), None);
    }

    #[tokio::test]
    async fn healthz_returns_no_store_json() {
        let app: Router = Router::new().route("/healthz", healthz("demo-service"));
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/healthz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body,
            serde_json::json!({ "status": "ok", "service": "demo-service" })
        );
    }
}
