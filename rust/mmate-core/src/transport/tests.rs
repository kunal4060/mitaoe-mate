use super::*;
use crate::remote::account_proof::{ProofFrame, ProofOpened};

/// Answers 200 with the `x-request-id` it got as the body.
struct Echo;

#[async_trait::async_trait]
impl NetPort for Echo {
    async fn http_send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        page_client::sync::sleep(std::time::Duration::from_millis(5)).await;
        let id = request.headers.iter().find(|h| h.name == "x-request-id");
        Ok(HttpResponse {
            status: 200,
            headers: Vec::new(),
            url: request.url,
            body: id.map_or_default(|h| h.value.clone().into_bytes()),
            saved_size: None,
        })
    }

    fn ws_open(&self, _id: u64, _url: String) {}
    fn ws_send(&self, _id: u64, _text: String) -> bool {
        false
    }
    fn ws_disconnect(&self, _id: u64) {}
    async fn proof_ws_open(
        &self,
        _url: String,
        _headers: Vec<Header>,
        _timeout_ms: u32,
    ) -> Result<ProofOpened, TransportError> {
        Err(TransportError::Other {
            reason: "unused".into(),
        })
    }
    async fn proof_ws_send(&self, _id: u64, _frame: ProofFrame) -> Result<(), TransportError> {
        Err(TransportError::Other {
            reason: "unused".into(),
        })
    }
    async fn proof_ws_receive(&self, _id: u64) -> Result<Option<ProofFrame>, TransportError> {
        Ok(None)
    }
    fn proof_ws_shutdown(&self, _id: u64) {}
}

#[tokio::test]
async fn each_flow_sends_its_own_request_id() {
    let transport = NetTransport(Arc::new(Echo));
    let hop = || Hop {
        method: "GET".into(),
        url: "https://example.invalid/".into(),
        headers: Vec::new(),
        body: Vec::new(),
        timeout: std::time::Duration::from_secs(1),
        connect_timeout: std::time::Duration::from_secs(1),
        download_to: None,
    };
    let sent = |flow: &'static str| {
        with_flow(flow.into(), async {
            let first = transport.send(hop()).await.unwrap().bytes().await.unwrap();
            let again = transport.send(hop()).await.unwrap().bytes().await.unwrap();
            (first, again)
        })
    };
    let (a, b) = tokio::join!(sent("a"), sent("b"));
    assert_eq!(a, (b"a".to_vec(), b"a".to_vec()));
    assert_eq!(b, (b"b".to_vec(), b"b".to_vec()));
    let outside = transport.send(hop()).await.unwrap().bytes().await.unwrap();
    assert!(outside.is_empty());
}

/// Records each hop's (whole, connect) budget and answers an
/// over-cap body carrying a session cookie.
struct Capturing {
    budgets: std::sync::Mutex<Vec<(u32, u32)>>,
}

#[async_trait::async_trait]
impl NetPort for Capturing {
    async fn http_send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        self.budgets
            .lock()
            .unwrap()
            .push((request.timeout_ms, request.connect_timeout_ms));
        Ok(HttpResponse {
            status: 200,
            headers: vec![Header {
                name: "Set-Cookie".into(),
                value: "sid=mock-session; Path=/; Secure; HttpOnly".into(),
            }],
            url: request.url,
            body: vec![b'x'; 1024],
            saved_size: None,
        })
    }

    fn ws_open(&self, _id: u64, _url: String) {}
    fn ws_send(&self, _id: u64, _text: String) -> bool {
        false
    }
    fn ws_disconnect(&self, _id: u64) {}
    async fn proof_ws_open(
        &self,
        _url: String,
        _headers: Vec<Header>,
        _timeout_ms: u32,
    ) -> Result<ProofOpened, TransportError> {
        Err(TransportError::Other {
            reason: "unused".into(),
        })
    }
    async fn proof_ws_send(&self, _id: u64, _frame: ProofFrame) -> Result<(), TransportError> {
        Err(TransportError::Other {
            reason: "unused".into(),
        })
    }
    async fn proof_ws_receive(&self, _id: u64) -> Result<Option<ProofFrame>, TransportError> {
        Ok(None)
    }
    fn proof_ws_shutdown(&self, _id: u64) {}
}

#[tokio::test]
async fn erp_hop_budgets_and_over_cap_cookie_passthrough() {
    use erp_client::Transport as _;

    let capturing = Arc::new(Capturing {
        budgets: std::sync::Mutex::new(Vec::new()),
    });
    let transport = ErpTransport::Net {
        net: capturing.clone(),
        timeout_ms: 30_000,
    };
    let request = || erp_proto::http::Request::get("https://mitaoe.mastersofterp.in/home");

    // Page fetch: 30 s whole, connect capped at 15 s. The body
    // is over the caller's 512-byte limit, yet the response is
    // handed on with its Set-Cookie so the client's hop can
    // store the cookie before rejecting the body.
    let response = transport
        .send(request(), 512)
        .await
        .expect("over-cap body handed on, not discarded with its cookies");
    assert_eq!(response.body.len(), 1024);
    assert_eq!(response.set_cookies.len(), 1);

    // Login path: 90 s whole, 15 s connect.
    transport
        .send_with_timeouts(
            request(),
            512,
            erp_client::HopTimeouts {
                connect: std::time::Duration::from_secs(15),
                whole: std::time::Duration::from_secs(90),
            },
        )
        .await
        .expect("login-budget hop");

    assert_eq!(
        *capturing.budgets.lock().unwrap(),
        vec![(30_000, 15_000), (90_000, 15_000)]
    );
}

/// Always fails with the scripted host error.
struct Failing(TransportError);

#[async_trait::async_trait]
impl NetPort for Failing {
    async fn http_send(&self, _request: HttpRequest) -> Result<HttpResponse, TransportError> {
        Err(self.0.clone())
    }

    fn ws_open(&self, _id: u64, _url: String) {}
    fn ws_send(&self, _id: u64, _text: String) -> bool {
        false
    }
    fn ws_disconnect(&self, _id: u64) {}
    async fn proof_ws_open(
        &self,
        _url: String,
        _headers: Vec<Header>,
        _timeout_ms: u32,
    ) -> Result<ProofOpened, TransportError> {
        Err(TransportError::Other {
            reason: "unused".into(),
        })
    }
    async fn proof_ws_send(&self, _id: u64, _frame: ProofFrame) -> Result<(), TransportError> {
        Err(TransportError::Other {
            reason: "unused".into(),
        })
    }
    async fn proof_ws_receive(&self, _id: u64) -> Result<Option<ProofFrame>, TransportError> {
        Ok(None)
    }
    fn proof_ws_shutdown(&self, _id: u64) {}
}

#[test]
fn transport_diag_parses_only_allowlisted_slug_fields() {
    let diag = TransportDiag::parse(
        "kind=oversize stack=httpengine exc=ResponseTooLargeException bytes=16777217 status=200 code=-105",
    );
    assert_eq!(diag.kind, Some("oversize"));
    assert_eq!(diag.stack, Some("httpengine"));
    assert_eq!(diag.exc.as_deref(), Some("ResponseTooLargeException"));
    assert_eq!(diag.bytes_read, Some(16_777_217));
    assert_eq!(diag.status, Some(200));
    assert_eq!(diag.code, Some(-105));
    assert_eq!(
        diag.slug().as_deref(),
        Some(
            "kind=oversize stack=httpengine exc=ResponseTooLargeException \
             bytes=16777217 status=200 code=-105"
        )
    );

    // Free text, a URL, a path-shaped exception, an out-of-range
    // status, an unknown kind/stack/key: all degrade to unknown,
    // never partially trusted.
    for reason in [
        "timed out after 90000 ms",
        "kind=timeout stack=urlconnection exc=SocketTimeoutException bytes=0 status=- https://mitaoe.mastersofterp.in/login?x=secret",
        "kind=io stack=urlconnection exc=java/io/IOException bytes=3 status=200",
        "kind=io stack=urlconnection exc=IOException bytes=3 status=99",
        "kind=io stack=urlconnection exc=IOException bytes=-1 status=200",
        "kind=bogus stack=urlconnection exc=IOException bytes=3 status=200",
        "kind=io stack=bogus exc=IOException bytes=3 status=200",
        "kind=io stack=urlconnection exc=IOException bytes=3 status=200 url=https://example.invalid/",
        "stack=urlconnection exc=IOException bytes=3 status=200",
        "",
    ] {
        assert_eq!(
            TransportDiag::parse(reason),
            TransportDiag::default(),
            "{reason}"
        );
    }
}

#[tokio::test]
async fn erp_hop_failure_kinds_stay_distinct_and_sanitized() {
    use erp_client::Transport as _;
    use erp_client::TransportErrorKind;

    let request = || erp_proto::http::Request::get("https://mitaoe.mastersofterp.in/home");
    let run = |error: TransportError| async move {
        ErpTransport::Net {
            net: Arc::new(Failing(error)),
            timeout_ms: 30_000,
        }
        .send(request(), 512)
        .await
        .expect_err("scripted failure")
    };

    // Connect: never sent, slug kept for the hop log.
    let error = run(TransportError::Connect {
        reason: "kind=connect stack=urlconnection exc=ConnectException bytes=0 status=-".into(),
    })
    .await;
    assert_eq!(error.kind, TransportErrorKind::NeverSent);
    assert!(error.message.contains("kind=connect"), "{}", error.message);
    assert!(error.message.contains("exc=ConnectException"));

    // Timeout mid-body: sent-unknown for the gate, but the log
    // slug still says timeout with bytes/status — not collapsed
    // into the same line as a drop or an oversize.
    let error = run(TransportError::Timeout {
        reason: "kind=timeout stack=httpengine exc=WholeHopTimeout bytes=123456 status=200 code=-7"
            .into(),
    })
    .await;
    assert_eq!(error.kind, TransportErrorKind::SentUnknown);
    assert!(error.message.contains("kind=timeout"), "{}", error.message);
    assert!(error.message.contains("bytes=123456"));
    assert!(error.message.contains("status=200"));

    // Oversize: its own kind, not sent-unknown.
    let error = run(TransportError::Other {
        reason: "kind=oversize stack=urlconnection exc=ResponseTooLargeException bytes=16777217 status=302"
            .into(),
    })
    .await;
    assert_eq!(error.kind, TransportErrorKind::TooLarge);
    assert_eq!(error.kind.slug(), "too_large");
    assert!(error.message.contains("bytes=16777217"));

    // Plain io drop after headers: sent-unknown, slug distinct.
    let error = run(TransportError::Other {
        reason: "kind=io stack=urlconnection exc=EOFException bytes=4096 status=200".into(),
    })
    .await;
    assert_eq!(error.kind, TransportErrorKind::SentUnknown);
    assert!(error.message.contains("kind=io"), "{}", error.message);

    // A non-slug host reason (older platform free text quoting a
    // URL) is dropped wholesale: fixed message, no URL, no secret.
    let error = run(TransportError::Other {
        reason: "failed https://mitaoe.mastersofterp.in/login?token=secret".into(),
    })
    .await;
    assert_eq!(error.kind, TransportErrorKind::SentUnknown);
    assert_eq!(error.message, "ERP did not answer");
}

/// Answers past the host in-memory cap the way the Android stacks now
/// do: status/headers whole (session `Set-Cookie`, plus `Location` on
/// the redirect shape), a truncated prefix, and the `saved_size`
/// over-cap signal on a hop that asked for no download.
struct OverCap {
    status: u16,
}

#[async_trait::async_trait]
impl NetPort for OverCap {
    async fn http_send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        assert!(request.download_to.is_none());
        let mut headers = vec![Header {
            name: "Set-Cookie".into(),
            value: "JSESSIONID=mock-session; Path=/erp; Secure; HttpOnly".into(),
        }];
        if self.status == 302 {
            headers.push(Header {
                name: "Location".into(),
                value: "/erp/content".into(),
            });
        }
        Ok(HttpResponse {
            status: self.status,
            headers,
            url: request.url,
            // The 16 MiB prefix, shrunk for the test: the signal, not
            // the prefix length, is what marks the body truncated.
            body: vec![b'x'; 1024],
            saved_size: Some(16 * 1024 * 1024 + 1),
        })
    }

    fn ws_open(&self, _id: u64, _url: String) {}
    fn ws_send(&self, _id: u64, _text: String) -> bool {
        false
    }
    fn ws_disconnect(&self, _id: u64) {}
    async fn proof_ws_open(
        &self,
        _url: String,
        _headers: Vec<Header>,
        _timeout_ms: u32,
    ) -> Result<ProofOpened, TransportError> {
        Err(TransportError::Other {
            reason: "unused".into(),
        })
    }
    async fn proof_ws_send(&self, _id: u64, _frame: ProofFrame) -> Result<(), TransportError> {
        Err(TransportError::Other {
            reason: "unused".into(),
        })
    }
    async fn proof_ws_receive(&self, _id: u64) -> Result<Option<ProofFrame>, TransportError> {
        Ok(None)
    }
    fn proof_ws_shutdown(&self, _id: u64) {}
}

#[tokio::test]
async fn erp_over_cap_answer_preserves_cookies_instead_of_too_large_error() {
    use erp_client::Transport as _;

    let request = || erp_proto::http::Request::get("https://mitaoe.mastersofterp.in/home");
    let transport = |status| ErpTransport::Net {
        net: Arc::new(OverCap { status }),
        timeout_ms: 30_000,
    };

    // A 200 dashboard past the cap: handed on (never a TooLarge error
    // discarding the headers) with the session cookie intact and a
    // body one byte past the caller's limit, so the client's hop
    // stores the cookie before its cap check rejects the body.
    let response = transport(200)
        .send(request(), 512)
        .await
        .expect("over-cap answer preserved, not discarded");
    assert_eq!(response.status, 200);
    assert_eq!(
        response.set_cookies,
        ["JSESSIONID=mock-session; Path=/erp; Secure; HttpOnly"]
    );
    assert_eq!(response.body.len(), 513);

    // The login POST's 302 past the cap: cookie and Location survive
    // and the unread redirect body is dropped, so the hop accepts it
    // and the caller follows the redirect.
    let response = transport(302)
        .send(request(), 512)
        .await
        .expect("over-cap redirect preserved");
    assert_eq!(response.status, 302);
    assert_eq!(response.set_cookies.len(), 1);
    assert_eq!(response.header("location"), Some("/erp/content"));
    assert!(response.body.is_empty());
}

#[tokio::test]
async fn net_over_cap_answer_is_truncated_with_headers_whole() {
    let transport = NetTransport(Arc::new(OverCap { status: 302 }));
    let response = transport
        .send(Hop {
            method: "POST".into(),
            url: "https://example.invalid/login".into(),
            headers: Vec::new(),
            body: Vec::new(),
            timeout: std::time::Duration::from_secs(1),
            connect_timeout: std::time::Duration::from_secs(1),
            download_to: None,
        })
        .await
        .expect("over-cap answer preserved, not a generic Other");
    assert_eq!(response.status, 302);
    assert!(response.is_truncated());
    assert_eq!(response.saved_size(), None);
    assert_eq!(response.content_length(), Some(16 * 1024 * 1024 + 1));
    // Head/headers whole: page-client stores the cookie and follows
    // the redirect from exactly this.
    let head = response.head();
    assert!(
        head.headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("set-cookie")
                && value.contains("JSESSIONID=mock-session"))
    );
    assert_eq!(response.header("location"), Some("/erp/content"));
    // Reading the body fails closed as too large, at any limit: the
    // prefix is never handed out as the whole page.
    assert!(response.bytes_limited(64 * 1024 * 1024).await.is_err());
}
