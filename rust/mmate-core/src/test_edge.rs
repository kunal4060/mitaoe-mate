//! A stand-in server for tests: a fake Convex backend answering the functions the app calls by
//! name, checking `signed` calls' signatures and that `jwt` calls go with a JWT, as the server
//! does; plus a local HTTP server for ERP's session check and the public HTTP actions. A core
//! whose server (`SERVER_FILE`) is one [`serve`] made uses its fake backend.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use futures::FutureExt;
use futures::future::BoxFuture;
use mmate_shared::device_sig;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::Core;
use crate::events::{SecretBox, SecretError};
#[cfg(feature = "remote-server")]
use crate::remote::backend::identity::Refresh;
use crate::remote::backend::{Backend, Kind};
#[cfg(not(feature = "remote-server"))]
use crate::remote::backend::{CallError, Served};
#[cfg(feature = "remote-server")]
use convex_client::{CallError, Served};
use mmate_domain::policy::server_code::ServerCode;
use std::sync::atomic::AtomicBool;

/// In-memory [`SecretBox`] for tests: `seal`/`open` can be made to fail
/// (keystore unavailable / not yet unlocked) through the two flags.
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

/// One call the fake server got.
pub(crate) struct Request {
    /// The function (`mail:inbox`), or an HTTP path.
    pub(crate) path: String,
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "only asserted on by the frozen remote-server tests"
        )
    )]
    pub(crate) flow: String,
    /// The arguments without `flow`; a signed call's payload.
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "only asserted on by the frozen remote-server tests"
        )
    )]
    pub(crate) body: Value,
    /// A signed call: its signature verified. Any other: it went with a JWT.
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "only asserted on by the frozen remote-server tests"
        )
    )]
    pub(crate) signed: bool,
}

/// A stand-in server: answers the functions the app calls, from `Edge`.
#[derive(Default)]
pub(crate) struct Edge {
    pub(crate) requests: Vec<Request>,
    /// Answers by function (or HTTP path), taken in order before the built-in ones; a status
    /// of 300 or more throws the body as a `ConvexError`.
    pub(crate) canned: HashMap<String, VecDeque<(u16, Value)>>,
    /// The `sealKey` the last `auth:token` sent.
    pub(crate) seal_key: Option<String>,
    pub(crate) sealed: Option<String>,
    pub(crate) gone: bool,
    /// Where `mail:join` finds the student's address once this install's went (`gone`); none:
    /// the student has no address.
    pub(crate) moved_to: Option<String>,
    /// The JWT the client goes with.
    pub(crate) auth: Option<String>,
    /// JWTs issued so far.
    pub(crate) issued: u32,
    /// Unreachable: every call fails as a closed socket does, and none is recorded.
    pub(crate) offline: bool,
    /// For each watch stopped, how many requests had come in by then.
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "only asserted on by the frozen remote-server tests"
        )
    )]
    pub(crate) unwatched: Vec<usize>,
    /// ERP mock state for burn-after-proving tests.
    pub(crate) erp_logged_out: bool,
    /// When set, `POST /erp/logout` returns this HTTP status without logging out.
    pub(crate) erp_logout_status: Option<u16>,
    /// When true, `POST /erp/logout` answers 302 but leaves the ERP session alive.
    pub(crate) erp_logout_ignored: bool,
    /// Every `/erp/...` path received by the mock HTTP server.
    pub(crate) erp_paths: Vec<String>,
}

pub(crate) const ID: &str = "k3f9x2ab7q";
/// The ticket `auth:proveStart` hands out.
pub(crate) const CHALLENGE: &str = "00112233445566778899aabbccddeeff";
/// The refresh token [`keep_token`] keeps.
#[cfg(feature = "remote-server")]
pub(crate) const REFRESH: &str = "vrt_kept";

/// Functions that take a signature, not a JWT.
const SIGNED: [&str; 5] = [
    "auth:proveStart",
    "auth:token",
    "erp:login",
    "erp:loginOtp",
    "erp:loginResend",
];
/// Functions anyone may call.
const PUBLIC: [&str; 4] = [
    "access:check",
    "guides:demo",
    "guides:updates",
    "guides:forwarding",
];

type EdgeEntry = (u64, String, Weak<Mutex<Edge>>);

/// The fake server behind every core whose server is one [`serve`] or [`BoundEdge`] made.
/// Weak entries are pruned automatically once a test finishes so parallel tests never leak or
/// collide across reused ephemeral ports.
static EDGES: Mutex<Vec<EdgeEntry>> = Mutex::new(Vec::new());
static NEXT_EDGE_ID: AtomicU64 = AtomicU64::new(1);

fn register_edge(url: String, edge: &Arc<Mutex<Edge>>) -> u64 {
    let id = NEXT_EDGE_ID.fetch_add(1, Ordering::Relaxed);
    let mut edges = EDGES.lock().unwrap_or_else(PoisonError::into_inner);
    edges.retain(|(_, _, weak)| weak.strong_count() > 0);
    edges.push((id, url, Arc::downgrade(edge)));
    id
}

fn unregister_edge(id: u64) {
    let mut edges = EDGES.lock().unwrap_or_else(PoisonError::into_inner);
    edges.retain(|(entry_id, _, weak)| *entry_id != id && weak.strong_count() > 0);
}

/// RAII-bound fake server with a unique per-instance URL; unregisters itself from `EDGES` (and
/// aborts any TCP listener task) on [`Drop`] so parallel tests never collide.
pub(crate) struct BoundEdge {
    id: u64,
    url: String,
    edge: Arc<Mutex<Edge>>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl BoundEdge {
    /// Registers an in-memory fake edge at a unique synthetic URL (no TCP socket bound).
    pub(crate) fn in_memory(edge: Arc<Mutex<Edge>>) -> Self {
        let seq = NEXT_EDGE_ID.fetch_add(1, Ordering::Relaxed);
        let url = format!("https://sim-edge-{}-{seq}.invalid", std::process::id());
        let id = register_edge(url.clone(), &edge);
        Self {
            id,
            url,
            edge,
            task: None,
        }
    }

    /// Binds a local HTTP listener and registers the fake edge until this handle is dropped.
    pub(crate) async fn serve(edge: Arc<Mutex<Edge>>) -> Self {
        let (url, task) = spawn_http_server(edge.clone()).await;
        let id = register_edge(url.clone(), &edge);
        Self {
            id,
            url,
            edge,
            task: Some(task),
        }
    }

    pub(crate) fn url(&self) -> &str {
        &self.url
    }

    pub(crate) fn backend(&self) -> Arc<dyn Backend> {
        Arc::new(Fake(self.edge.clone()))
    }
}

impl Drop for BoundEdge {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        unregister_edge(self.id);
    }
}

/// The fake backend of `server`, if [`serve`] or [`BoundEdge`] made it.
pub(crate) fn backend_for(server: &str) -> Option<Arc<dyn Backend>> {
    let mut edges = EDGES.lock().unwrap_or_else(PoisonError::into_inner);
    edges.retain(|(_, _, weak)| weak.strong_count() > 0);
    // The newest live registration for this URL.
    let edge = edges
        .iter()
        .rev()
        .find_map(|(_, url, weak)| (url == server).then(|| weak.upgrade()).flatten())?;
    Some(Arc::new(Fake(edge)))
}

struct Fake(Arc<Mutex<Edge>>);

impl Backend for Fake {
    fn run<'a>(
        &'a self,
        kind: Kind,
        path: &'a str,
        args: Value,
    ) -> BoxFuture<'a, (Result<Value, CallError>, Served)> {
        Box::pin(
            self.answer(kind, path, args)
                .map(|answer| (answer, Served::Server)),
        )
    }

    fn set_auth(&self, jwt: Option<String>) {
        self.0.lock().unwrap().auth = jwt;
    }

    /// Answers once, at once, as the query's first result.
    fn watch(&self, path: &str, args: Value, on_update: crate::remote::backend::OnUpdate) -> u64 {
        let answer = self.answer(Kind::Query, path, args).now_or_never();
        on_update(answer.unwrap_or(Err(CallError::Closed)));
        0
    }

    fn unwatch(&self, _id: u64) {
        let mut edge = self.0.lock().unwrap();
        let sent = edge.requests.len();
        edge.unwatched.push(sent);
    }
}

impl Fake {
    fn answer<'a>(
        &'a self,
        _kind: Kind,
        path: &'a str,
        mut args: Value,
    ) -> BoxFuture<'a, Result<Value, CallError>> {
        let mut edge = self.0.lock().unwrap();
        if edge.offline {
            return Box::pin(async { Err(CallError::Closed) });
        }
        let flow = args
            .as_object_mut()
            .and_then(|args| args.remove("flow"))
            .and_then(|flow| flow.as_str().map(str::to_string))
            .unwrap_or_default();
        // A verified signature and a JWT are different credentials: a signed
        // function must not pass on a JWT alone (nor a JWT function on a
        // signature), or the fake masks a client sending the wrong one.
        let (body, verified, signed_payload) = match args.get("signed") {
            Some(signed) => {
                let payload = args["payload"].as_str().unwrap_or_default().to_string();
                let text = |key: &str| signed[key].as_str().unwrap_or_default().to_string();
                let time = signed["time"].as_i64().unwrap_or_default();
                if time.saturating_sub(now()).abs() > 120 {
                    let stale = json!({ "code": "stale_time", "serverTime": now() });
                    edge.requests.push(Request {
                        path: path.to_string(),
                        flow,
                        body: Value::Null,
                        signed: false,
                    });
                    return Box::pin(async move { Err(convex(stale)) });
                }
                let ok = device_sig::verify(
                    &text("key"),
                    &text("sig"),
                    "CALL",
                    &format!("/{path}"),
                    time,
                    payload.as_bytes(),
                );
                (
                    serde_json::from_str(&payload).unwrap_or(Value::Null),
                    ok,
                    true,
                )
            }
            None => (args, false, false),
        };
        let has_jwt = edge.auth.is_some();
        let signed = if signed_payload { verified } else { has_jwt };
        // Canned answers sit behind the same gate as the built-in ones
        // (`answer`): a canned reply must not let an unauthenticated call pass.
        let reply = if PUBLIC.contains(&path) {
            answer(&mut edge, path, &body)
        } else if SIGNED.contains(&path) {
            if verified {
                answer(&mut edge, path, &body)
            } else {
                Err(convex(
                    json!({ "code": "bad_signature", "error": "Bad signature." }),
                ))
            }
        } else if !has_jwt {
            Err(convex(
                json!({ "code": "unauthenticated", "error": "Sign in first." }),
            ))
        } else {
            answer(&mut edge, path, &body)
        };
        edge.requests.push(Request {
            path: path.to_string(),
            flow,
            body,
            signed,
        });
        Box::pin(async move { reply })
    }
}

fn convex(data: Value) -> CallError {
    CallError::Convex {
        message: "Uncaught ConvexError".into(),
        data,
    }
}

fn answer(edge: &mut Edge, path: &str, body: &Value) -> Result<Value, CallError> {
    if let Some(canned) = edge.canned.get_mut(path).and_then(VecDeque::pop_front) {
        return match canned {
            (status, body) if status >= 300 => Err(convex(body)),
            (_, body) => Ok(body),
        };
    }
    let gone = || {
        Err(convex(
            json!({ "code": ServerCode::MailboxNotFound.as_str(), "error": "No such forwarding address." }),
        ))
    };
    match path {
        "access:check" => Ok(json!({
            "inviteOnly": false,
            "allowed": true,
            "message": null,
            "discordUrl": null,
            "flags": { "server_features": true },
        })),
        "auth:proveStart" => Ok(json!({ "ticket": CHALLENGE, "expiresAt": 0 })),
        "auth:token" => {
            if let Some(seal) = body["device"]["sealKey"].as_str() {
                edge.seal_key = Some(seal.to_string());
            }
            edge.issued += 1;
            let regno = if body["demo"] == json!(true) {
                "DEMO2026"
            } else {
                "22BCE0001"
            };
            let mut issued = json!({
                "jwt": format!("jwt-{}", edge.issued),
                "jwtExpiresAt": (now() + 900) * 1000,
                "regno": regno,
                "account": "acct1",
            });
            // A renewal starts no chain, so it hands out no refresh token.
            if body["renew"] != json!(true) {
                issued["refreshToken"] = json!(format!("vrt_{}", edge.issued));
            }
            Ok(issued)
        }
        "mail:register" => {
            let address = format!("otp+{ID}@");
            Ok(json!({ "id": ID, "address": address }))
        }
        "mail:join" if edge.gone => Ok(match &edge.moved_to {
            Some(id) => json!({ "id": id, "address": format!("otp+{id}@") }),
            None => Value::Null,
        }),
        _ if edge.gone && path.starts_with("mail:") => gone(),
        "mail:inbox" => match &edge.sealed {
            Some(sealed) => Ok(json!({ "sealed": sealed, "receivedAt": now() })),
            None => Ok(json!({ "sealed": null })),
        },
        "mail:remove" | "mail:leave" => Ok(Value::Null),
        // No session requests waiting, and an answer is taken.
        "sessions:pending" => Ok(json!([])),
        "sessions:answer" => Ok(json!({})),
        _ => Err(CallError::Message(format!(
            "Could not find public function for '{path}'"
        ))),
    }
}

/// A fake server: its URL, which also answers ERP's session check and the public HTTP
/// actions (from `canned`, by path).
#[cfg(feature = "remote-server")]
pub(crate) async fn serve(edge: Arc<Mutex<Edge>>) -> String {
    let (url, _task) = spawn_http_server(edge.clone()).await;
    register_edge(url.clone(), &edge);
    url
}

async fn spawn_http_server(edge: Arc<Mutex<Edge>>) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        'accept: loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let (head, body) = loop {
                // EOF or a read error before a whole request: drop the
                // connection. Reading on would spin on 0-byte reads forever
                // and wedge every later request behind this one.
                let n = match socket.read(&mut buf).await {
                    Ok(0) | Err(_) => continue 'accept,
                    Ok(n) => n,
                };
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > 16 * 1024 * 1024 {
                    continue 'accept;
                }
                let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
                    continue;
                };
                let head = String::from_utf8_lossy(&raw[..end]).to_string();
                let length = header(&head, "content-length")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                // Checked: a huge declared length must not overflow the
                // end offset (panic in debug, wrap in release) — it just
                // never completes, and the size cap above drops it.
                let Some(total) = end
                    .checked_add(4)
                    .and_then(|head_end| head_end.checked_add(length))
                else {
                    continue 'accept;
                };
                if raw.len() >= total {
                    break (head, raw[end + 4..total].to_vec());
                }
            };
            let path = head.split(' ').nth(1).unwrap_or("/").to_string();
            if path.starts_with("/erp/") {
                let response = {
                    let mut edge = edge.lock().unwrap();
                    edge.erp_paths.push(path.clone());
                    if path == "/erp/logout" {
                        if let Some(status) = edge.erp_logout_status {
                            format!(
                                "HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                            )
                        } else {
                            if !edge.erp_logout_ignored {
                                edge.erp_logged_out = true;
                            }
                            "HTTP/1.1 302 Found\r\nlocation: /erp/login\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                                .to_string()
                        }
                    } else if edge.erp_logged_out {
                        "HTTP/1.1 302 Found\r\nlocation: /erp/login\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                            .to_string()
                    } else {
                        // ERP itself, for the session check: signed in.
                        let page = r#"<html><input name="_csrf" value="csrf-1"><input type="hidden" name="authorizedIDX" value="22BCE0001"></html>"#;
                        format!(
                            "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}",
                            page.len()
                        )
                    }
                };
                let _ = socket.write_all(response.as_bytes()).await;
                continue;
            }
            let flow = header(&head, "x-request-id")
                .unwrap_or_default()
                .to_string();
            let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let (status, reply) = {
                let mut edge = edge.lock().unwrap();
                let reply = edge
                    .canned
                    .get_mut(&path)
                    .and_then(VecDeque::pop_front)
                    .unwrap_or((
                        404,
                        json!({ "code": "not_found", "error": "No such route." }),
                    ));
                edge.requests.push(Request {
                    path,
                    flow,
                    body: json,
                    signed: false,
                });
                reply
            };
            let text = if reply.is_null() {
                String::new()
            } else {
                reply.to_string()
            };
            let response = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                text.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    (url, task)
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

/// Runs `page-client`'s default reqwest transport on a Tokio runtime handle so futures polled from
/// `erp-rt` (`async-executor`) threads still have a Tokio reactor.
#[derive(Debug)]
struct TokioTransport {
    rt: tokio::runtime::Handle,
    inner: Arc<dyn page_client::client::Transport>,
}

impl page_client::client::Transport for TokioTransport {
    fn send(&self, hop: page_client::client::Hop) -> page_client::client::HopFuture<'_> {
        let rt = self.rt.clone();
        let inner = self.inner.clone();
        Box::pin(async move {
            let task = rt.spawn(async move {
                let response = inner.send(hop).await?;
                let status = response.status;
                let headers = response.headers.clone();
                let url = response.url.clone();
                // A download hop's body is already in its file: preserve
                // the saved size instead of asking for bytes (which
                // errors) or reporting an empty whole body as success.
                if let Some(size) = response.saved_size() {
                    return Ok::<_, page_client::client::TransportError>(
                        page_client::client::HopResponse::saved(status, headers, url, size),
                    );
                }
                let body = response.bytes().await?;
                Ok::<_, page_client::client::TransportError>(
                    page_client::client::HopResponse::whole(status, headers, url, body),
                )
            });
            task.await
                .map_err(|e| page_client::client::TransportError::Other(e.to_string()))?
        })
    }
}

/// A core signed in to ERP at `base` (the mock server also answers ERP's session check),
/// whose server is `base` too.
pub(crate) fn signed_in(dir: &std::path::Path, base: String) -> Core {
    use page_client::{ErpConfig, PageClient, SessionState};
    std::fs::write(dir.join(crate::remote::edge::SERVER_FILE), &base).unwrap();
    let config = ErpConfig {
        base_url: base,
        ..ErpConfig::default()
    };
    let mut builder = PageClient::builder().config(config.clone());
    if let Ok(rt) = tokio::runtime::Handle::try_current() {
        let inner = page_client::client::default_transport(&config).unwrap();
        builder = builder.transport(Arc::new(TokioTransport { rt, inner }));
    }
    let client = builder
        .with_session(&SessionState {
            // A 32-hex test session id, the shape ERP session cookies carry.
            cookies: "JSESSIONID=0123456789ABCDEF0123456789ABCDEF".into(),
            csrf_token: Some("csrf-1".into()),
            registration_number: Some("22BCE0001".into()),
            otp_issued_at: None,
            logged_in_at: None,
        })
        .unwrap();
    let session = crate::Session::for_test(
        client,
        crate::Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            // ERP named the student at sign-in; importing a cookie
            // header clears the client's copy, not the account's.
            registration_number: Some("22BCE0001".into()),
        },
    );
    let core = Core::for_test(dir);
    core.install(session);
    // The student said Share; `remote::regno`'s own tests start from Unasked.
    crate::remote::regno::tests::shared(&core, "22BCE0001");
    core
}

/// Keeps refresh token [`REFRESH`] for 22BCE0001 on `server`, as a proof would, so jwt calls
/// go without proving.
#[cfg(feature = "remote-server")]
pub(crate) fn keep_token(core: &Core, server: &str) {
    core.keep_refresh(Some(Refresh {
        server: server.into(),
        token: REFRESH.into(),
        regno: "22BCE0001".into(),
    }));
}

/// The functions (and paths) the fake server got, in order.
pub(crate) fn paths(edge: &Arc<Mutex<Edge>>) -> Vec<String> {
    let edge = edge.lock().unwrap();
    edge.requests.iter().map(|r| r.path.clone()).collect()
}

#[expect(
    clippy::disallowed_methods,
    reason = "test fake edge mints JWT expiry against wall clock"
)]
pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bound_edges_are_isolated_and_unregister_on_drop() {
        let edge_a = Arc::new(Mutex::new(Edge::default()));
        let edge_b = Arc::new(Mutex::new(Edge::default()));
        edge_a.lock().unwrap().canned.insert(
            "guides:updates".into(),
            VecDeque::from([(200, json!({"v": 1}))]),
        );
        edge_b.lock().unwrap().canned.insert(
            "guides:updates".into(),
            VecDeque::from([(200, json!({"v": 2}))]),
        );

        let bound_a = BoundEdge::in_memory(edge_a.clone());
        let bound_b = BoundEdge::serve(edge_b.clone()).await;
        let url_a = bound_a.url().to_owned();
        let url_b = bound_b.url().to_owned();
        assert_ne!(url_a, url_b);

        let (res_a, _) = backend_for(&url_a)
            .expect("edge_a registered")
            .run(Kind::Query, "guides:updates", json!({}))
            .await;
        let (res_b, _) = bound_b
            .backend()
            .run(Kind::Query, "guides:updates", json!({}))
            .await;
        assert_eq!(res_a.unwrap(), json!({"v": 1}));
        assert_eq!(res_b.unwrap(), json!({"v": 2}));
        assert_eq!(paths(&edge_a), vec!["guides:updates"]);
        assert_eq!(paths(&edge_b), vec!["guides:updates"]);

        drop(bound_a);
        drop(bound_b);
        assert!(backend_for(&url_a).is_none());
        assert!(backend_for(&url_b).is_none());
    }

    #[tokio::test]
    async fn fake_edge_rejects_the_wrong_credential() {
        // A JWT must not stand in for a signature on a signed function, and a
        // canned answer must not let a JWT function pass without a JWT (nor
        // be consumed by the rejected call).
        let edge = Arc::new(Mutex::new(Edge::default()));
        edge.lock().unwrap().canned.insert(
            "mail:inbox".into(),
            VecDeque::from([(200, json!({ "sealed": "x" }))]),
        );
        let bound = BoundEdge::in_memory(edge.clone());
        let backend = bound.backend();

        let (res, _) = backend.run(Kind::Mutation, "mail:inbox", json!({})).await;
        assert!(res.is_err(), "canned answer served without a JWT: {res:?}");
        assert_eq!(
            edge.lock().unwrap().canned["mail:inbox"].len(),
            1,
            "rejected call consumed the canned answer"
        );

        backend.set_auth(Some("jwt-1".into()));
        let (res, _) = backend.run(Kind::Mutation, "auth:token", json!({})).await;
        assert!(res.is_err(), "signed function passed on a JWT: {res:?}");

        let (res, _) = backend.run(Kind::Mutation, "mail:inbox", json!({})).await;
        assert_eq!(res.unwrap(), json!({ "sealed": "x" }));
    }
}
