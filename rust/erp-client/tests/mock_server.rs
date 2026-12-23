//! Full dance over a real socket to a loopback mock ERP server.
//! 127.0.0.1 only — no external network, no real ERP, invented
//! credentials. This exercises the reqwest transport seam
//! (redirects unfollowed, streaming caps, Set-Cookie surfacing)
//! that the scripted transport cannot.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use erp_client::{
    ChallengeFetch, ErpClient, ErpClientConfig, LoginCredentials, Origin, ReqwestTransport,
    SessionState, Transport,
};
use erp_proto::http::{MAX_CAPTCHA_IMAGE_BYTES, Request};

const NOW: u64 = 1_800_000_000;

const LOGIN_PAGE: &str = r#"<!DOCTYPE html><html><body>
<form action="/auth" method="post">
  <input type="hidden" name="_token" value="mock-token">
  <input type="text" name="userId" placeholder="User ID">
  <input type="password" name="password">
  <img src="/captcha.png" alt="Captcha">
  <input type="text" name="captcha" placeholder="Enter captcha">
  <input type="submit" name="login" value="Login">
</form></body></html>"#;

const DASHBOARD_PAGE: &str = r#"<!DOCTYPE html><html><body>
<div>Academic</div>
<div>Student Related</div>
<a href="/s1/online-payment">Online Payment</a>
<a href="/s1/complete-detail">Student Complete Detail</a>
<a href="/s1/apply-exam-fees">Apply for Exam Fees</a>
<div>Attendance Management</div>
<a href="/s1/od-apply">OD Apply by Student</a>
<div>Examination</div>
<div>Student Related</div>
<a href="/s1/admit-card">ADMIT CARD</a>
</body></html>"#;

/// One recorded request line + headers + body.
#[derive(Debug, Clone)]
struct Recorded {
    method: String,
    path: String,
    cookie: Option<String>,
    body: String,
}

/// Spawn the mock ERP on an ephemeral loopback port. Routes:
/// GET / -> 302 /login (pre-cookie), GET /login, GET /captcha.png,
/// POST /auth (checks fields, 302 /home + session cookie),
/// GET /home (dashboard, requires session cookie),
/// GET /big (over-cap body).
fn spawn_mock() -> (u16, Arc<Mutex<Vec<Recorded>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("addr").port();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&recorded);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let sink = Arc::clone(&sink);
            std::thread::spawn(move || {
                let Some(request) = read_request(&mut stream) else {
                    return;
                };
                let response = route(&request);
                sink.lock().expect("recorded lock").push(request);
                drop(stream.write_all(&response));
                drop(stream.flush());
            });
        }
    });
    (port, recorded)
}

fn read_request(stream: &mut std::net::TcpStream) -> Option<Recorded> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let path = parts.next()?.to_string();
    let mut cookie = None;
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("cookie") {
                cookie = Some(value.trim().to_string());
            } else if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    // A bogus Content-Length must not make the mock buffer
    // unboundedly, and bytes past it are not part of this body.
    if content_length > 1024 * 1024 {
        return None;
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Some(Recorded {
        method,
        path,
        cookie,
        body: String::from_utf8_lossy(&body).to_string(),
    })
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn respond(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    // Bytes end to end: lossy UTF-8 conversion corrupted the
    // binary captcha body (0x89 became a 3-byte replacement char)
    // while Content-Length still named the original length, so
    // clients read a truncated, altered image.
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n", body.len()).into_bytes();
    for (name, value) in headers {
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    out.extend_from_slice(b"Connection: close\r\n\r\n");
    out.extend_from_slice(body);
    out
}

fn route(request: &Recorded) -> Vec<u8> {
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => respond(
            "302 Found",
            &[
                ("Location", "/login"),
                ("Set-Cookie", "pre=mock-pre; Path=/; HttpOnly"),
                ("Set-Cookie", "shared=evil; Domain=mastersofterp.in; Path=/"),
            ],
            b"",
        ),
        ("GET", "/login") => respond(
            "200 OK",
            &[("Content-Type", "text/html")],
            LOGIN_PAGE.as_bytes(),
        ),
        ("GET", "/captcha.png") => respond(
            "200 OK",
            &[("Content-Type", "image/png")],
            b"\x89PNG-mock-captcha",
        ),
        ("POST", "/auth") => {
            let ok = request.body.contains("userId=MOCK0000001")
                && request.body.contains("password=mock-password")
                && request.body.contains("captcha=Ab3dE")
                && request.body.contains("_token=mock-token")
                && request.cookie.as_deref().is_some_and(|c| {
                    // The jar here pins to the loopback host, so
                    // Domain=mastersofterp.in is a foreign domain
                    // (not the pinned host's parent) and must still
                    // be rejected. Parent-domain acceptance for the
                    // real ERP pin is covered in login_dance.rs.
                    c.contains("pre=mock-pre") && !c.contains("shared=")
                });
            if ok {
                respond(
                    "302 Found",
                    &[
                        ("Location", "/home"),
                        ("Set-Cookie", "sid=mock-session; Path=/; HttpOnly"),
                    ],
                    b"",
                )
            } else {
                respond(
                    "200 OK",
                    &[("Content-Type", "text/html")],
                    LOGIN_PAGE
                        .replace("<form", "<p>Invalid username or password</p><form")
                        .as_bytes(),
                )
            }
        }
        ("GET", "/home") => {
            if request
                .cookie
                .as_deref()
                .is_some_and(|c| c.contains("sid=mock-session"))
            {
                respond(
                    "200 OK",
                    &[("Content-Type", "text/html")],
                    DASHBOARD_PAGE.as_bytes(),
                )
            } else {
                respond("302 Found", &[("Location", "/login")], b"")
            }
        }
        ("GET", "/big") => respond(
            "200 OK",
            &[("Content-Type", "image/png")],
            &vec![b'x'; MAX_CAPTCHA_IMAGE_BYTES + 1],
        ),
        _ => respond("404 Not Found", &[], b"not found"),
    }
}

#[tokio::test]
async fn login_dance_over_loopback_mock_server() {
    let (port, recorded) = spawn_mock();
    let origin = Origin::parse(&format!("http://127.0.0.1:{port}")).expect("loopback origin");
    let transport = ReqwestTransport::new().expect("transport");
    let mut client = ErpClient::new(transport, ErpClientConfig::loopback(origin));

    let fetch = client
        .fetch_login_challenge_default_solver(NOW)
        .await
        .expect("challenge over socket");
    let ChallengeFetch::Challenge(challenge) = fetch else {
        panic!("expected a challenge");
    };
    // Exact bytes: the mock must not corrupt its binary body.
    assert_eq!(
        challenge.captcha_image.as_deref(),
        Some(b"\x89PNG-mock-captcha".as_slice())
    );

    client
        .submit_login(
            &LoginCredentials {
                identifier: "MOCK0000001",
                password: "mock-password",
                captcha_answer: "Ab3dE",
                remember_me: false,
            },
            true,
            NOW,
        )
        .await
        .expect("login over socket");
    assert_eq!(client.state(), SessionState::Active);
    assert!(
        client
            .menu()
            .resolve("Academic", "Attendance Management", "OD Apply by Student")
            .is_ok()
    );
    for label in ["Online Payment", "Apply for Exam Fees"] {
        assert!(
            client
                .menu()
                .resolve("Academic", "Student Related", label)
                .is_err(),
            "{label} must never resolve"
        );
    }

    let requests = recorded.lock().expect("recorded lock").clone();
    let posts: Vec<_> = requests.iter().filter(|r| r.method == "POST").collect();
    assert_eq!(posts.len(), 1, "exactly one login POST: {requests:?}");
    assert!(
        requests.iter().all(|r| !r.path.contains("payment")),
        "payment page never requested: {requests:?}"
    );
    let paths: Vec<&str> = requests.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(paths, ["/", "/login", "/captcha.png", "/auth", "/home"]);
}

#[tokio::test]
async fn reqwest_transport_never_follows_redirects_and_enforces_caps() {
    let (port, _recorded) = spawn_mock();
    let transport = ReqwestTransport::new().expect("transport");

    // A 302 comes back as a 302 with Location + Set-Cookie intact.
    let response = transport
        .send(
            Request::get(format!("http://127.0.0.1:{port}/")),
            erp_proto::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await
        .expect("hop");
    assert_eq!(response.status, 302);
    assert_eq!(response.header("location"), Some("/login"));
    assert_eq!(response.set_cookies.len(), 2);

    // Over-cap body aborts as TooLarge, not a buffered response.
    let error = transport
        .send(
            Request::get(format!("http://127.0.0.1:{port}/big")),
            MAX_CAPTCHA_IMAGE_BYTES,
        )
        .await
        .expect_err("over cap");
    assert_eq!(error.kind, erp_client::TransportErrorKind::TooLarge);

    // Connection refused = never sent (gate-free failure).
    let dead = TcpListener::bind("127.0.0.1:0").expect("bind");
    let dead_port = dead.local_addr().expect("addr").port();
    drop(dead);
    let error = transport
        .send(
            Request::form(format!("http://127.0.0.1:{dead_port}/auth"), &[("a", "b")]),
            erp_proto::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await
        .expect_err("refused");
    assert_eq!(error.kind, erp_client::TransportErrorKind::NeverSent);
}
