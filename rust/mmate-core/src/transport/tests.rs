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
