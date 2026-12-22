use std::collections::{HashMap, VecDeque};
use std::fmt::{self, Write as _};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

use serde_json::json;
use tracing::field::{Field, Visit};
use tracing::span::Attributes;
use tracing::{Event, Id, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

use super::*;
use crate::events::{SecretBox, SecretError, UrlOpener};
use crate::host::NetPort;
use crate::remote::account_proof::{ProofFrame, ProofOpened};
use crate::runtime::{Clock, ManualClock};
use crate::transport::{Header, HttpRequest, HttpResponse, NetTransport, TransportError};

#[derive(Default)]
pub(crate) struct MemorySecrets(
    Mutex<HashMap<String, Vec<u8>>>,
    /// When set, `seal` fails (keystore unavailable).
    pub(crate) AtomicBool,
    /// When set, `open` fails (keystore not yet unlocked).
    pub(crate) AtomicBool,
);

impl SecretBox for MemorySecrets {
    fn seal(&self, name: String, bytes: Vec<u8>) -> Result<(), SecretError> {
        if self.1.load(Ordering::Relaxed) {
            return Err(SecretError::Unavailable {
                reason: "keystore unavailable".into(),
            });
        }
        self.0.lock().unwrap().insert(name, bytes);
        Ok(())
    }

    fn open(&self, name: String) -> Result<Option<Vec<u8>>, SecretError> {
        if self.2.load(Ordering::Relaxed) {
            return Err(SecretError::Unavailable {
                reason: "keystore locked".into(),
            });
        }
        Ok(self.0.lock().unwrap().get(&name).cloned())
    }

    fn remove(&self, name: String) -> Result<(), SecretError> {
        self.0.lock().unwrap().remove(&name);
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct FakeHttp {
    pub(crate) seen: Mutex<Vec<HttpRequest>>,
    responses: Mutex<VecDeque<Result<HttpResponse, TransportError>>>,
}

impl FakeHttp {
    pub(crate) fn push_json(&self, status: u16, body: Value) {
        self.responses.lock().unwrap().push_back(Ok(HttpResponse {
            status,
            headers: Vec::new(),
            url: String::new(),
            body: body.to_string().into_bytes(),
            saved_size: None,
        }));
    }

    fn push_err(&self, err: TransportError) {
        self.responses.lock().unwrap().push_back(Err(err));
    }
}

#[async_trait::async_trait]
impl NetPort for FakeHttp {
    async fn http_send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        self.seen.lock().unwrap().push(request);
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| {
                Err(TransportError::Other {
                    reason: "no canned response".into(),
                })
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

type OpenHook = Box<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct FakeUrls {
    opened: Mutex<Vec<String>>,
    on_open: Mutex<Option<OpenHook>>,
}

impl UrlOpener for FakeUrls {
    fn open(&self, url: String) {
        self.opened.lock().unwrap().push(url.clone());
        if let Some(cb) = self.on_open.lock().unwrap().as_ref() {
            cb(&url);
        }
    }
}

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<String>>);

impl Visit for Captured {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let _ = writeln!(self.0.lock().unwrap(), "{}={value:?}", field.name());
    }
}

impl<S: Subscriber> Layer<S> for Captured {
    fn on_new_span(&self, attrs: &Attributes<'_>, _id: &Id, _ctx: Context<'_, S>) {
        attrs.record(&mut self.clone());
    }
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        event.record(&mut self.clone());
    }
}

fn setup(
    name: &str,
) -> (
    Core,
    ManualClock,
    Arc<MemorySecrets>,
    Arc<FakeHttp>,
    Arc<FakeUrls>,
) {
    let dir = std::env::temp_dir().join(format!("mmate-core-gmail-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let clock = ManualClock::default();
    clock.advance(1_763_700_000_000);
    let secrets = Arc::new(MemorySecrets::default());
    let http = Arc::new(FakeHttp::default());
    let urls = Arc::new(FakeUrls::default());
    let shared = Shared {
        http: Some(Arc::new(NetTransport(http.clone()))),
        secrets: Some(secrets.clone()),
        urls: Some(urls.clone()),
        ..Shared::default()
    };
    let core = Core::for_test_with_clock(dir, shared, Arc::new(clock.clone()));
    (core, clock, secrets, http, urls)
}

pub(crate) fn sample_sealed_json(delete_after: bool, expires_at_ms: i64) -> Vec<u8> {
    json!({
        "email": "student.22bce0001@mitaoestudent.ac.in",
        "client_id": "1234567890-abcd.apps.googleusercontent.com",
        "client_secret": "GOCSPX-secret-value",
        "project": "mitaoe-mate",
        "refresh_token": "1//refresh-secret-tok",
        "access_token": "ya29.access-secret-tok",
        "expires_at_ms": expires_at_ms,
        "delete_after_reading": delete_after,
        "grant_ends_at_ms": 0,
        "ended": false,
    })
    .to_string()
    .into_bytes()
}

pub(crate) fn gmail_message_json(id: &str, internal_date_ms: i64, code: &str) -> Value {
    let body = URL_SAFE_NO_PAD.encode(format!("Your OTP is {code}"));
    json!({
        "id": id,
        "internalDate": internal_date_ms.to_string(),
        "snippet": "",
        "payload": {
            "headers": [{ "name": "From", "value": "ERP <noreply.sdc@mitaoe.ac.in>" }],
            "body": { "size": 18, "data": body }
        }
    })
}

fn fake_id_token(email: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
    let payload = URL_SAFE_NO_PAD.encode(json!({ "email": email }).to_string());
    format!("{header}.{payload}.sig")
}

#[test]
fn existing_sealed_token_reads_unchanged() {
    let (core, _clock, secrets, _http, _urls) = setup("read-existing");
    let raw = sample_sealed_json(false, 1_763_800_000_000);
    secrets.seal(SECRET_NAME.into(), raw).unwrap();

    let account = core.gmail_account("f".into()).expect("account loaded");
    assert_eq!(account.email, "student.22bce0001@mitaoestudent.ac.in");
    assert_eq!(
        account.client.id,
        "1234567890-abcd.apps.googleusercontent.com"
    );
    assert_eq!(
        account.client.secret.as_deref(),
        Some("GOCSPX-secret-value")
    );
    assert_eq!(account.client.project, "mitaoe-mate");
    assert_eq!(account.refresh_token, "1//refresh-secret-tok");
    assert!(!account.delete_after_reading);
    assert_eq!(account.grant_ends_at_ms, 0);
    assert!(!account.ended);
}

#[tokio::test]
async fn refreshes_when_expired_and_resaves() {
    let (core, clock, secrets, http, _urls) = setup("refresh");
    // Access token already expired relative to clock (1_763_700_000_000).
    let expired_at = clock.now_ms() - 10_000;
    secrets
        .seal(SECRET_NAME.into(), sample_sealed_json(true, expired_at))
        .unwrap();

    // 1) Token refresh, 2) message list (empty).
    http.push_json(
        200,
        json!({ "access_token": "ya29.fresh-token", "expires_in": 3600 }),
    );
    http.push_json(200, json!({ "messages": [] }));

    let otp = core
        .gmail_find_otp("f".into(), clock.now_ms(), vec![])
        .await
        .unwrap();
    assert!(otp.is_none());

    let seen = http.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].url, gmail_api::TOKEN_URL);
    assert!(
        seen[1]
            .url
            .starts_with(&format!("{}/messages?", gmail_api::API_BASE))
    );
    assert!(
        seen[1]
            .headers
            .iter()
            .any(|h| h.name == "Authorization" && h.value == "Bearer ya29.fresh-token")
    );

    // Re-saved into SecretBox with new access_token and updated expires_at_ms.
    let saved_bytes = secrets.open(SECRET_NAME.into()).unwrap().unwrap();
    let saved: StoredGmailAccount = serde_json::from_slice(&saved_bytes).unwrap();
    assert_eq!(saved.access_token, "ya29.fresh-token");
    assert_eq!(saved.expires_at_ms, clock.now_ms() + 3_600_000);
}

#[tokio::test]
async fn refused_refresh_reports_gmail_refused_code() {
    let (core, clock, secrets, http, _urls) = setup("refused-refresh");
    secrets
        .seal(SECRET_NAME.into(), sample_sealed_json(true, 0))
        .unwrap();
    http.push_json(400, json!({ "error": "invalid_grant" }));

    let err = core
        .gmail_find_otp("f".into(), clock.now_ms(), vec![])
        .await
        .unwrap_err();
    assert!(matches!(err, GmailError::Ended { .. }), "{err:?}");
    assert_eq!(err.id(), "ended");
    assert!(core.gmail_account("f".into()).unwrap().ended);

    // Also verify invalid_client reports "invalid_client" — including
    // as a 401, which is how Google commonly sends it: the body's
    // named failure wins over the status (page-client's
    // classify_error, pinned there too), or a misconfigured client is
    // reported as an expired token and the student reconnects forever
    // instead of fixing the setup file.
    let (core2, clock2, secrets2, http2, _urls2) = setup("refused-client");
    secrets2
        .seal(SECRET_NAME.into(), sample_sealed_json(true, 0))
        .unwrap();
    http2.push_json(401, json!({ "error": "invalid_client" }));
    let err2 = core2
        .gmail_find_otp("f".into(), clock2.now_ms(), vec![])
        .await
        .unwrap_err();
    assert_eq!(err2.id(), "invalid_client");

    let (core3, clock3, secrets3, http3, _urls3) = setup("refused-client-400");
    secrets3
        .seal(SECRET_NAME.into(), sample_sealed_json(true, 0))
        .unwrap();
    http3.push_json(400, json!({ "error": "invalid_client" }));
    let err3 = core3
        .gmail_find_otp("f".into(), clock3.now_ms(), vec![])
        .await
        .unwrap_err();
    assert_eq!(err3.id(), "invalid_client");

    // A 401 naming no failure is the expired-token case: unauthorized.
    let (core4, clock4, secrets4, http4, _urls4) = setup("refused-401");
    secrets4
        .seal(SECRET_NAME.into(), sample_sealed_json(true, 0))
        .unwrap();
    http4.push_json(401, json!({}));
    let err4 = core4
        .gmail_find_otp("f".into(), clock4.now_ms(), vec![])
        .await
        .unwrap_err();
    assert_eq!(err4.id(), "unauthorized");
}

#[tokio::test]
async fn find_otp_skips_tried_and_older_than_since() {
    let (core, clock, secrets, http, _urls) = setup("find-otp");
    let now_ms = clock.now_ms();
    secrets
        .seal(
            SECRET_NAME.into(),
            sample_sealed_json(true, now_ms + 3_600_000),
        )
        .unwrap();

    // List returns: m1 (already tried), m2 (older than since - 30s), m3 (fresh valid OTP).
    http.push_json(
        200,
        json!({ "messages": [{ "id": "m1" }, { "id": "m2" }, { "id": "m3" }] }),
    );
    http.push_json(200, gmail_message_json("m2", now_ms - 120_000, "111111"));
    http.push_json(200, gmail_message_json("m3", now_ms + 5_000, "654321"));

    let found = core
        .gmail_find_otp("f".into(), now_ms, vec!["m1".into()])
        .await
        .unwrap()
        .expect("should find m3");
    assert_eq!(found.message_id, "m3");
    assert_eq!(found.code, "654321");

    // Verify m1 was never fetched.
    let seen = http.seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert!(!seen.iter().any(|r| r.url.contains("/messages/m1")));
}

#[tokio::test]
async fn stray_redirect_with_wrong_state_does_not_end_sign_in() {
    let (core, _clock, _secrets, http, urls) = setup("wrong-state");
    *urls.on_open.lock().unwrap() = Some(Box::new(|url: &str| {
        // Parse redirect_uri and state from the auth URL; a stray request
        // with a wrong state arrives before Google's real redirect.
        let query = url.split_once('?').unwrap().1;
        let redirect = query
            .split('&')
            .find_map(|p| p.strip_prefix("redirect_uri="))
            .unwrap();
        let state = query
            .split('&')
            .find_map(|p| p.strip_prefix("state="))
            .unwrap();
        let addr = percent_decode(redirect)
            .strip_prefix("http://")
            .unwrap()
            .to_owned();
        let state = percent_decode(state);
        std::thread::spawn(move || {
            for req in [
                "GET /?code=abc123&state=wrong-state HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
                    .to_owned(),
                format!("GET /?code=real-code&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"),
            ] {
                let mut stream = TcpStream::connect(&addr).unwrap();
                stream.write_all(req.as_bytes()).unwrap();
                let mut buf = String::new();
                let _ = stream.read_to_string(&mut buf);
            }
        });
    }));
    http.push_json(
        200,
        json!({
            "access_token": "access",
            "refresh_token": "refresh",
            "expires_in": 3600,
            "scope": format!("openid email {SCOPE}"),
            "id_token": fake_id_token("student.22bce0001@mitaoestudent.ac.in"),
        }),
    );
    http.push_json(
        200,
        json!({ "emailAddress": "student.22bce0001@mitaoestudent.ac.in" }),
    );

    let client = GmailClient {
        id: "1234567890-abcd.apps.googleusercontent.com".into(),
        secret: None,
        project: "proj".into(),
    };
    let connected = core
        .gmail_connect("f".into(), client, "22BCE0001".into())
        .await
        .unwrap();
    assert_eq!(connected.email, "student.22bce0001@mitaoestudent.ac.in");
}

#[tokio::test]
async fn tidy_up_deletes_only_when_on() {
    let (core, clock, secrets, http, _urls) = setup("tidy-on");
    let now_ms = clock.now_ms();
    secrets
        .seal(
            SECRET_NAME.into(),
            sample_sealed_json(true, now_ms + 3_600_000),
        )
        .unwrap();
    http.push_json(200, json!({}));
    core.gmail_tidy_up(
        "f".into(),
        GmailOtp {
            code: "123456".into(),
            message_id: "msg-1".into(),
        },
    )
    .await;
    {
        let seen = http.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].url.ends_with("/messages/msg-1/trash"));
        assert!(seen[0].body.is_empty());
    }

    // Turn delete_after_reading off -> modifies UNREAD label instead of trashing.
    let updated = core
        .gmail_set_delete_after_reading("f".into(), false)
        .await
        .unwrap();
    assert!(!updated.delete_after_reading);
    http.push_json(200, json!({}));
    core.gmail_tidy_up(
        "f".into(),
        GmailOtp {
            code: "123456".into(),
            message_id: "msg-2".into(),
        },
    )
    .await;
    let seen = http.seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[1].url.ends_with("/messages/msg-2/modify"));
    assert_eq!(
        String::from_utf8_lossy(&seen[1].body),
        r#"{"removeLabelIds":["UNREAD"]}"#
    );
}

#[tokio::test]
async fn never_logs_token_or_code() {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::registry().with(captured.clone());
    let _guard = tracing::subscriber::set_default(subscriber);

    let (core, clock, secrets, http, urls) = setup("no-secrets-in-logs");
    let secret_code = "987654";
    let secret_refresh = "1//super-secret-refresh-token";
    let secret_access = "ya29.super-secret-access-token";
    let secret_client = "GOCSPX-super-secret-client";
    let secret_email = "alice.22bce0001@mitaoestudent.ac.in";
    let secret_auth_code = "4/0A-super-secret-auth-code";

    // Full connect flow + find_otp + tidy_up + disconnect.
    *urls.on_open.lock().unwrap() = Some(Box::new(move |url: &str| {
        let query = url.split_once('?').unwrap().1;
        let redirect = query
            .split('&')
            .find_map(|p| p.strip_prefix("redirect_uri="))
            .unwrap();
        let state = query
            .split('&')
            .find_map(|p| p.strip_prefix("state="))
            .unwrap();
        let addr = percent_decode(redirect)
            .strip_prefix("http://")
            .unwrap()
            .to_owned();
        let state = percent_decode(state);
        std::thread::spawn(move || {
            let mut stream = TcpStream::connect(&addr).unwrap();
            let req = format!(
                "GET /?code={secret_auth_code}&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
            );
            stream.write_all(req.as_bytes()).unwrap();
            let mut buf = String::new();
            let _ = stream.read_to_string(&mut buf);
        });
    }));

    // 1) token exchange, 2) verify profile, 3) list messages, 4) get message, 5) trash, 6) revoke.
    http.push_json(
        200,
        json!({
            "access_token": secret_access,
            "refresh_token": secret_refresh,
            "expires_in": 3600,
            "scope": format!("openid email {SCOPE}"),
            "id_token": fake_id_token(secret_email),
        }),
    );
    http.push_json(200, json!({ "emailAddress": secret_email }));
    http.push_json(200, json!({ "messages": [{ "id": "m99" }] }));
    http.push_json(
        200,
        gmail_message_json("m99", clock.now_ms() + 1_000, secret_code),
    );
    http.push_json(200, json!({}));
    http.push_json(200, json!({}));

    assert_eq!(
        core.pause_sync_if_blocked("f-block".into()),
        Some(mmate_domain::policy::sync_health::PauseReason::NotSetUp)
    );
    core.set_sync_health(
        "f-pause".into(),
        mmate_domain::policy::sync_health::SyncHealth::Paused {
            reason: mmate_domain::policy::sync_health::PauseReason::GmailReconnect,
        },
    );

    let client = GmailClient {
        id: "1234567890-abcd.apps.googleusercontent.com".into(),
        secret: Some(secret_client.into()),
        project: "mitaoe-mate".into(),
    };
    let connected = core
        .gmail_connect("f-conn".into(), client, "22BCE0001".into())
        .await
        .unwrap();
    assert_eq!(connected.email, secret_email);
    assert_eq!(core.settings().otp_source, Some(OtpSource::Gmail));
    assert_eq!(
        core.sync_health(),
        mmate_domain::policy::sync_health::SyncHealth::OK
    );
    assert_eq!(core.pause_sync_if_blocked("f-ready".into()), None);
    let otp = core
        .gmail_find_otp("f-otp".into(), clock.now_ms(), vec![])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(otp.code, secret_code);
    core.gmail_tidy_up("f-tidy".into(), otp).await;
    core.gmail_disconnect("f-disc".into()).await;
    assert!(core.gmail_account("f-check".into()).is_none());
    assert_eq!(core.settings().otp_source, None);
    assert!(
        secrets
            .open(SECRET_NAME.into())
            .unwrap()
            .unwrap_or_default()
            .is_empty()
    );

    let logs = captured.0.lock().unwrap();
    for secret in [
        secret_code,
        secret_refresh,
        secret_access,
        secret_client,
        secret_email,
        secret_auth_code,
    ] {
        assert!(
            !logs.contains(secret),
            "secret leaked in logs ({secret}): {logs}"
        );
    }
}

#[test]
fn parse_client_validates_google_cloud_json() {
    assert!(matches!(
        gmail_parse_client(vec![]),
        Err(GmailError::BadFile { .. })
    ));
    assert!(matches!(
        gmail_parse_client(b"not json".to_vec()),
        Err(GmailError::BadJson { .. })
    ));
    assert!(matches!(
        gmail_parse_client(br#"{"web":{"client_id":"123.apps.googleusercontent.com"}}"#.to_vec()),
        Err(GmailError::WrongClientType { .. })
    ));
    assert!(matches!(
        gmail_parse_client(br#"{"installed":{"client_id":"bad"}}"#.to_vec()),
        Err(GmailError::BadClientId { .. })
    ));
    // Same bounds gmail_connect enforces: an over-long or
    // whitespace-bearing id, and an over-long secret, are refused
    // at parse time, not after the browser flow.
    let long_id = format!("{}.apps.googleusercontent.com", "a".repeat(300));
    assert!(matches!(
        gmail_parse_client(
            json!({ "installed": { "client_id": long_id } })
                .to_string()
                .into_bytes()
        ),
        Err(GmailError::BadClientId { .. })
    ));
    assert!(matches!(
        gmail_parse_client(
            json!({ "installed": {
                "client_id": "1234567890-abcd.apps.googleusercontent.com",
                "client_secret": "x".repeat(600),
            } })
            .to_string()
            .into_bytes()
        ),
        Err(GmailError::BadFile { .. })
    ));
    let ok = gmail_parse_client(
        br#"{"installed":{"client_id":"1234567890-abcd.apps.googleusercontent.com","client_secret":"sec","project_id":"my-proj"}}"#
            .to_vec(),
    )
    .unwrap();
    assert_eq!(ok.id, "1234567890-abcd.apps.googleusercontent.com");
    assert_eq!(ok.secret.as_deref(), Some("sec"));
    assert_eq!(ok.project, "my-proj");
    // A multibyte project name is truncated to the byte bound
    // `gmail_connect` enforces, not 256 chars past it.
    let ok = gmail_parse_client(
        json!({ "installed": {
            "client_id": "1234567890-abcd.apps.googleusercontent.com",
            "project_id": "é".repeat(300),
        } })
        .to_string()
        .into_bytes(),
    )
    .unwrap();
    assert!(ok.project.len() <= 256, "{}", ok.project.len());
}

#[test]
fn unreachable_exchange_retries_until_reachable() {
    let (core, clock, _secrets, http, _urls) = setup("retry-unreachable");
    core.shared.gmail().reachable_window_ms_override = Some(60_000);
    http.push_err(TransportError::Connect {
        reason: "dns".into(),
    });
    http.push_json(
        200,
        json!({ "access_token": "ya29.ok", "refresh_token": "1//r" }),
    );

    let api = core.gmail_client().unwrap();
    let mut fut = Box::pin(core.gmail_until_reachable(|| async {
        api.exchange_code("code", "cid", None, "http://127.0.0.1:1", "v")
            .await
            .map_err(map_api_error)
    }));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut fut)).is_none());
    clock.advance(RETRY_BASE_MS);
    let res = futures_lite::future::block_on(fut).unwrap();
    assert_eq!(res.access_token, "ya29.ok");
}

#[tokio::test]
async fn connect_that_cannot_be_sealed_fails_and_revokes() {
    let (core, _clock, secrets, http, urls) = setup("seal-fails");
    secrets.1.store(true, Ordering::Relaxed);
    *urls.on_open.lock().unwrap() = Some(Box::new(|url: &str| {
        let query = url.split_once('?').unwrap().1;
        let redirect = query
            .split('&')
            .find_map(|p| p.strip_prefix("redirect_uri="))
            .unwrap();
        let state = query
            .split('&')
            .find_map(|p| p.strip_prefix("state="))
            .unwrap();
        let addr = percent_decode(redirect)
            .strip_prefix("http://")
            .unwrap()
            .to_owned();
        let state = percent_decode(state);
        std::thread::spawn(move || {
            let mut stream = TcpStream::connect(&addr).unwrap();
            let req =
                format!("GET /?code=real-code&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
            stream.write_all(req.as_bytes()).unwrap();
            let mut buf = String::new();
            let _ = stream.read_to_string(&mut buf);
        });
    }));
    // Token exchange, profile check, then the revoke of the grant
    // that could not be saved.
    http.push_json(
        200,
        json!({
            "access_token": "access",
            "refresh_token": "refresh",
            "expires_in": 3600,
            "scope": format!("openid email {SCOPE}"),
            "id_token": fake_id_token("student.22bce0001@mitaoestudent.ac.in"),
        }),
    );
    http.push_json(
        200,
        json!({ "emailAddress": "student.22bce0001@mitaoestudent.ac.in" }),
    );
    http.push_json(200, json!({}));

    let client = GmailClient {
        id: "1234567890-abcd.apps.googleusercontent.com".into(),
        secret: Some("sec".into()),
        project: "proj".into(),
    };
    let err = core
        .gmail_connect("f".into(), client, "22BCE0001".into())
        .await
        .unwrap_err();
    assert!(matches!(err, GmailError::Offline { .. }), "{err:?}");
    // Not connected in memory either, Gmail not selected as the OTP
    // source, and the unsaved grant was revoked (third call).
    assert!(core.gmail_account("f".into()).is_none());
    assert_eq!(core.settings().otp_source, None);
    assert_eq!(http.seen.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn negative_since_never_searches_the_whole_mailbox() {
    let (core, clock, secrets, http, _urls) = setup("negative-since");
    secrets
        .seal(
            SECRET_NAME.into(),
            sample_sealed_json(true, clock.now_ms() + 3_600_000),
        )
        .unwrap();
    // No canned responses: any mailbox search would error, so a
    // clean None proves nothing was searched.
    let otp = core.gmail_find_otp("f".into(), -1, vec![]).await.unwrap();
    assert!(otp.is_none());
    assert!(http.seen.lock().unwrap().is_empty());
}

#[test]
fn a_transient_secret_open_failure_is_not_cached_as_disconnected() {
    let (core, clock, secrets, _http, _urls) = setup("open-fails-then-heals");
    secrets
        .seal(
            SECRET_NAME.into(),
            sample_sealed_json(true, clock.now_ms() + 3_600_000),
        )
        .unwrap();
    // Keystore not yet unlocked at first load: no account shown,
    // but the failure must not be cached for the whole session.
    secrets.2.store(true, Ordering::Relaxed);
    assert!(core.gmail_account("f".into()).is_none());
    secrets.2.store(false, Ordering::Relaxed);
    assert!(
        core.gmail_account("f".into()).is_some(),
        "the next load retries the secret box instead of staying disconnected"
    );
}

#[test]
fn an_empty_auth_code_is_not_a_finished_sign_in() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let client = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .write_all(b"GET /?code=&state=expected HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .unwrap();
        let mut buf = String::new();
        let _ = stream.read_to_string(&mut buf);
    });
    let cancelled = AtomicBool::new(false);
    let result = accept_redirect(listener, "expected", &cancelled);
    client.join().unwrap();
    assert!(
        matches!(result, Err(GmailError::BadState { .. })),
        "{result:?}"
    );
}
