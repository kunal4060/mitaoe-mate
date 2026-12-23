use std::collections::HashSet;
use std::sync::Arc;

use super::*;

#[test]
fn secret_names_are_caught_and_plain_ones_kept() {
    for name in [
        "cookie",
        "cookies",
        "password",
        "otp",
        "otp_code",
        "pair_code",
        "csrf",
        "csrf_token",
        "token",
        "refresh_token",
        "key",
        "api_key",
        "seal_secret",
        "sealed",
        "session",
        "session_id",
        "external.cookie",
        "s-api-key",
        "S-API-KEY",
        "S-KEY-USER",
        "encData",
        "userEnc",
        "enc",
        "enc_data",
        "mpin",
        "fcm_token",
        "accessToken",
        "refreshToken",
        "pairCode",
        "otpCode",
        "clientSecret",
        "apiKey",
        "authorization",
        "bearerToken",
        "credentials",
        "jwt",
        "passphrase",
        "passcode",
        "captcha_answer",
        "signature",
        "outing_contact",
        "pan",
        "dob",
        "address",
        // Separator-free compounds: no part for the split to match.
        "userpassword",
        "sessioncookie",
        "mytokenvalue",
        "apikey",
        "accesskey",
        "privatekey",
        "otpcode",
        "paircode",
        "authcode",
        "useremail",
        "phonenumber",
        // The abbreviation the part split sees, and unambiguous PII/payment names.
        "pass",
        "pass_word",
        "passWord",
        "passport_number",
        "cvv",
        // Crypto material: bare, underscored and camelCase spellings.
        "nonce",
        "nonce_value",
        "modulus",
        "rsa_modulus",
        "rsaModulus",
        "exponent",
        "rsa_exponent",
        "rsa",
        // Percent-encoded spellings of the same names.
        "pass%77ord",
        "api%5fkey",
    ] {
        assert!(secret_name(name), "{name} kept");
    }
    for name in [
        "flow",
        "status",
        "code",
        "status_code",
        "error_code",
        "http_code",
        "statusCode",
        "errorCode",
        "path",
        "regno",
        "keyword",
        "monkey",
        "footprint",
        "panel",
        "outcome",
        "ms",
        "encoding",
    ] {
        assert!(!secret_name(name), "{name} redacted");
    }
}

/// Records each event's fields as the pipeline does.
struct Capture(Arc<Mutex<Map<String, Value>>>);

impl<S: Subscriber> Layer<S> for Capture {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        event.record(&mut Fields(&mut locked(&self.0)));
    }
}

#[test]
fn secret_text_fields_are_redacted() {
    let seen = Arc::new(Mutex::new(Map::new()));
    let subscriber = tracing_subscriber::registry().with(Capture(seen.clone()));
    tracing::subscriber::with_default(subscriber, || {
        let csrf = "csrf-secret";
        tracing::info!(
            flow = "f-1",
            status = 403,
            code = "mailbox_not_found",
            cookies = 3,
            password = "hunter2",
            otp_code = "493817",
            ?csrf,
            session = %"JSESSIONID=abc",
            "edge refused"
        );
    });
    let seen = locked(&seen);
    let text = Value::Object(seen.clone()).to_string();
    for secret in ["hunter2", "493817", "csrf-secret", "JSESSIONID"] {
        assert!(!text.contains(secret), "{secret} logged: {text}");
    }
    assert_eq!(seen["flow"], "f-1");
    assert_eq!(seen["status"], 403);
    assert_eq!(seen["code"], "mailbox_not_found");
    assert_eq!(seen["cookies"], 3);
    assert_eq!(seen["password"], REDACTED);
    assert_eq!(seen["message"], "edge refused");
}

#[test]
fn kotlin_secret_fields_are_redacted() {
    let fields = HashMap::from([
        ("password".to_string(), "hunter2".to_string()),
        ("otp_code".to_string(), "493817".to_string()),
        ("session".to_string(), "JSESSIONID=abc".to_string()),
        ("code".to_string(), "mailbox_not_found".to_string()),
        ("status".to_string(), "403".to_string()),
    ]);
    let seen = kotlin_fields(Some("f-1".into()), fields);
    let text = Value::Object(seen.clone()).to_string();
    for secret in ["hunter2", "493817", "JSESSIONID"] {
        assert!(!text.contains(secret), "{secret} logged: {text}");
    }
    assert_eq!(seen["password"], REDACTED);
    assert_eq!(seen["flow"], "f-1");
    assert_eq!(seen["code"], "mailbox_not_found");
    assert_eq!(seen["status"], "403");
}

#[derive(Default)]
struct MockSink {
    logs: Mutex<Vec<(String, String)>>,
    traces: Mutex<Vec<String>>,
}

impl LogSink for MockSink {
    fn log(&self, level: &str, line: &str) {
        locked(&self.logs).push((level.to_owned(), line.to_owned()));
    }

    fn trace_begin(&self, name: &str) {
        locked(&self.traces).push(format!("begin:{name}"));
    }

    fn trace_end(&self) {
        locked(&self.traces).push("end".to_owned());
    }
}

#[test]
fn pipeline_uses_log_sink_and_per_instance_span_regno() {
    let sink = Arc::new(MockSink::default());
    let subscriber = tracing_subscriber::registry().with(Pipeline::new(sink.clone()));
    tracing::subscriber::with_default(subscriber, || {
        let outer = tracing::info_span!("core", src = "core.fetch", regno = "22BCE9999");
        let _outer_guard = outer.enter();
        let inner = tracing::info_span!("page", src = "page.attendance", outcome = "ok");
        let _inner_guard = inner.enter();
        tracing::info!(flow = "ab12cd34", "loaded");
    });

    let traces = locked(&sink.traces).clone();
    assert_eq!(
        traces,
        vec!["begin:core.fetch", "begin:page.attendance", "end", "end",]
    );

    let logs = locked(&sink.logs).clone();
    assert!(
        logs.iter().any(|(level, line)| {
            level == "info"
                && line.contains("page.attendance loaded")
                && line.contains("regno=22BCE9999")
                && line.contains("flow=ab12cd34")
        }),
        "event line missing per-instance regno: {logs:?}"
    );
    assert!(
        logs.iter().any(|(level, line)| {
            level == "info"
                && line.contains("page.attendance done")
                && line.contains("regno=22BCE9999")
        }),
        "closed child span did not inherit regno: {logs:?}"
    );
}

#[test]
fn span_regno_overrides_global_regno_in_json_line() {
    let mut fields = Map::new();
    fields.insert("regno".into(), "22BCE7777".into());
    fields.insert("flow".into(), "f-1".into());
    let (_, line) = format_line("info", "core", "hi", fields);
    assert_eq!(line["regno"], "22BCE7777");

    // A field cannot spoof the line's own t/l/src/msg.
    let mut spoof = Map::new();
    spoof.insert("t".into(), 1.into());
    spoof.insert("l".into(), "error".into());
    spoof.insert("src".into(), "fake".into());
    spoof.insert("msg".into(), "fake".into());
    let (_, line) = format_line("info", "core", "hi", spoof);
    assert_ne!(line["t"], 1);
    assert_eq!(line["l"], "info");
    assert_eq!(line["src"], "core");
    assert_eq!(line["msg"], "hi");
}

#[test]
fn mint_flow_id_matches_eight_lowercase_hex_chars_and_varies() {
    let mut seen = HashSet::new();
    for _ in 0..64 {
        let id = mint_flow_id("page.refresh");
        assert_eq!(id.len(), 8, "unexpected length for {id}");
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "not lowercase hex: {id}"
        );
        seen.insert(id);
    }
    // 8 hex chars is a 32-bit space: 64 mints are not guaranteed distinct
    // (birthday bound ~5e-7 per run), so exact equality was a rare flake.
    // Near-total distinctness still catches a constant or low-entropy id.
    assert!(seen.len() > 60, "only {} distinct ids", seen.len());
}

#[test]
fn seeded_flow_ids_are_reproducible_and_scoped_per_thread() {
    let first = with_seeded_flow_ids(42, || {
        vec![
            mint_flow_id("sync"),
            mint_flow_id("sync"),
            mint_flow_id("page"),
        ]
    });
    let second = with_seeded_flow_ids(42, || {
        vec![
            mint_flow_id("sync"),
            mint_flow_id("sync"),
            mint_flow_id("page"),
        ]
    });
    let different_seed = with_seeded_flow_ids(99, || {
        vec![
            mint_flow_id("sync"),
            mint_flow_id("sync"),
            mint_flow_id("page"),
        ]
    });
    assert_eq!(first, second);
    assert_ne!(first, different_seed);
    for id in &first {
        assert_eq!(id.len(), 8);
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "unexpected flow id {id}"
        );
    }
    assert_ne!(first[0], first[1]);
}

#[tokio::test]
async fn captured_log_lines_are_this_threads_only() {
    let ((), lines) = with_captured_log_lines(async {
        log_event(
            "info".into(),
            "ui.test".into(),
            Some("capture-own".into()),
            "shown".into(),
            HashMap::new(),
        );
        // A parallel test's line: same pipeline, another thread, not captured.
        std::thread::spawn(|| {
            log_event(
                "info".into(),
                "ui.test".into(),
                Some("capture-other".into()),
                "shown".into(),
                HashMap::new(),
            );
        })
        .join()
        .unwrap();
    })
    .await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(r#""flow":"capture-own""#), "{}", lines[0]);
    // The capture is restored afterwards: a later one starts empty.
    let ((), lines) = with_captured_log_lines(async {}).await;
    assert!(lines.is_empty(), "{lines:?}");
}

#[test]
fn scrub_text_redacts_embedded_secrets_and_pii() {
    for (input, secret) in [
        ("failed JSESSIONID=abc123; retry", "abc123"),
        ("server said password=hunter2 no", "hunter2"),
        (r#"{"access_token":"tok-123","code":"x"}"#, "tok-123"),
        ("Authorization: Bearer abc.def-123", "abc.def-123"),
        (
            "mail a.b+tag@example.co.in bounced",
            "a.b+tag@example.co.in",
        ),
        // URL userinfo/query are dropped outright, no marker (checked below).
        (
            "GET https://user:pw@erp.example/erp/x?token=abc#y 500",
            "token=abc",
        ),
        ("phone 9876543210 called", "9876543210"),
        ("aadhaar 1234 1234 1234 seen", "1234 1234 1234"),
        (
            "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.signaturepart",
            "eyJhbGciOiJIUzI1NiJ9",
        ),
        (
            "install 123e4567-e89b-12d3-a456-426614174000 removed",
            "123e4567-e89b-12d3-a456-426614174000",
        ),
        ("email=someone@example.com", "someone@example.com"),
        ("GET HTTPS://erp.example/x?token=sekrit99 500", "sekrit99"),
        ("Authorization: Bearer\tabc12345", "abc12345"),
        ("Authorization: Bearer  abc12345", "abc12345"),
    ] {
        let scrubbed = scrub_text(input);
        assert!(!scrubbed.contains(secret), "{input} -> {scrubbed}");
        assert!(
            scrubbed.contains(REDACTED) || input.contains("://"),
            "{input} -> {scrubbed}"
        );
    }
    // URL keeps scheme/host/path for diagnosis.
    assert_eq!(
        scrub_text("GET https://erp.example/erp/x?token=abc 500"),
        "GET https://erp.example/erp/x 500"
    );
    // No path: the query/fragment is not part of the host.
    assert_eq!(
        scrub_text("GET https://erp.example?token=abc 500"),
        "GET https://erp.example 500"
    );
    assert_eq!(
        scrub_text("GET https://erp.example#token=abc 500"),
        "GET https://erp.example 500"
    );
}

#[test]
fn scrub_text_redacts_escaped_grouped_and_path_secrets() {
    for (input, secret) in [
        // A server body embedded in an error string: escaped JSON.
        (r#"body {\"password\":\"hunter2\"} refused"#, "hunter2"),
        // An apostrophe inside a quoted value must not end the redaction.
        ("password: \"it's-hunter2\" refused", "hunter2"),
        ("passphrase => correct-horse refused", "correct-horse"),
        ("captcha_answer=xy7z refused", "xy7z"),
        ("Authorization: Basic dXNlcjpwYXNz refused", "dXNlcjpwYXNz"),
        ("card 4111 1111 1111 1111 seen", "4111 1111 1111 1111"),
        ("card 4111111111111111 seen", "4111111111111111"),
        ("aadhaar 1234-1234-1234 seen", "1234-1234-1234"),
        ("phone 98765 43210 called", "98765 43210"),
        ("pan ABCDE1234F seen", "ABCDE1234F"),
        ("upi someone@okaxis seen", "someone@okaxis"),
        // Digit-led handles/blobs follow the letter-led rules.
        ("upi 12345@okaxis seen", "12345@okaxis"),
        (
            "blob 1aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789abcd seen",
            "1aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789abcd",
        ),
        // A form-array suffix is part of the secret's name.
        ("body password[0]=hunter2 refused", "hunter2"),
        ("body password[]=hunter2 refused", "hunter2"),
        ("mail someone@example.com.", "someone@example.com"),
        (
            "GET https://erp.example/reset/0123456789abcdef0123456789abcdef 500",
            "0123456789abcdef0123456789abcdef",
        ),
        (
            "GET https://erp.example/erp/x;jsessionid=abc123 500",
            "abc123",
        ),
        ("wss://erp.example/proof?ticket=abc123 closed", "abc123"),
        // Separator-free compound names in prose.
        ("apikey=xyz-secret refused", "xyz-secret"),
        ("otpcode=493817 refused", "493817"),
        // Percent-encoded assignment and name.
        ("body password%3Dhunter2 refused", "hunter2"),
        ("body password%253Dhunter2 refused", "hunter2"),
        ("body pass%77ord=hunter2 refused", "hunter2"),
        // XML-element spelling in a quoted server body.
        ("<password>hunter2</password> refused", "hunter2"),
        ("pass_word=hunter2 refused", "hunter2"),
        // A cookie header owns every pair after the colon, not just
        // the first one before the `;`.
        ("Cookie: theme=dark; JSESSIONID=abc123 seen", "abc123"),
        ("Set-Cookie: a=1; session=abc123; Path=/ seen", "abc123"),
        // Dot-grouped and over-long grouped numbers.
        ("aadhaar 1234.1234.1234 seen", "1234.1234.1234"),
        // Groupings the old exact 4/5 shapes leaked whole: 3-3-4 and
        // 0-prefixed phones, a landline, doubled/tab separators.
        ("phone 555-123-4567 called", "555-123-4567"),
        ("phone 098765 43210 called", "098765 43210"),
        ("phone 080 12345678 called", "080 12345678"),
        ("aadhaar 1234  1234  1234 seen", "1234  1234  1234"),
        ("phone 98765\t43210 called", "98765\t43210"),
        // A pretty-printed body: value (or colon) on the next line.
        (
            "body {\n  \"password\":\n  \"hunter2\"\n} refused",
            "hunter2",
        ),
        ("password\n: hunter2 refused", "hunter2"),
        (
            "card 4111 1111 1111 1111 1111 seen",
            "4111 1111 1111 1111 1111",
        ),
        ("aadhaar 1234 1234 12345 seen", "12345"),
    ] {
        let scrubbed = scrub_text(input);
        assert!(!scrubbed.contains(secret), "{input} -> {scrubbed}");
    }
    // The route survives; only the secret segment goes.
    assert_eq!(
        scrub_text("GET https://erp.example/erp/attendance 500"),
        "GET https://erp.example/erp/attendance 500"
    );
}

#[test]
fn scrub_text_keeps_ordinary_diagnostics() {
    for input in [
        "page.attendance loaded regno=22BCE9999 flow=ab12cd34",
        "course CSE2007 status_code=403 ms=142",
        "path=/erp/content semester=WIN2026-27",
        // A date is 8 grouped digits, under the 10-digit floor.
        "exam on 2026-12-21 room 407",
        "session expired, signing in again",
        "otp accepted",
        "basic setup done, bearer of news",
        "icon@2x loaded",
        // Multi-byte text copies through whole: the byte-wise scan must
        // never slice inside a character.
        "fee ₹500 paid by कुणाल — ok",
    ] {
        assert_eq!(scrub_text(input), input);
    }
    // A secret after multi-byte text still redacts.
    let scrubbed = scrub_text("कुणाल password=hunter2 ₹");
    assert!(!scrubbed.contains("hunter2"), "{scrubbed}");
    assert!(scrubbed.contains('₹'), "{scrubbed}");
}

#[test]
fn scrub_text_redacts_short_enc_path_segment_and_keeps_route() {
    // The ERP browser log shape: the full path, whose first segment is
    // session-encrypted material of unproven length/charset. A short
    // letter+digit segment, and even a single-case word-shaped one,
    // must not reach the shareable log; the route after it stays.
    for (input, expected) in [
        (
            "page menu=/x7k2p9/student-complete-detail depth=2",
            "page menu=/[redacted]/student-complete-detail depth=2",
        ),
        (
            "page menu=/abcdef/home depth=1",
            "page menu=/[redacted]/home depth=1",
        ),
        (
            "page menu=/qzxvbn/attendance depth=1",
            "page menu=/[redacted]/attendance depth=1",
        ),
        (
            "GET https://erp.example/x7k2p9/home 200",
            "GET https://erp.example/[redacted]/home 200",
        ),
        (
            "redirect //erp.example/x7k2p9/home",
            "redirect //erp.example/[redacted]/home",
        ),
        // No leading slash: a path in value position, and an enc-shaped
        // segment in prose, follow the same rule.
        ("menu=abcdef/home", "menu=[redacted]/home"),
        ("abcdef/home", "[redacted]/home"),
        ("12ab/home", "[redacted]/home"),
        ("redirect x7k2p9/home", "redirect [redacted]/home"),
        // An enc-shaped segment after the known root goes too, and a
        // bare path's query is dropped like a URL's.
        (
            "path=/erp/x7k2p9abc/attendance",
            "path=/erp/[redacted]/attendance",
        ),
        ("path=/x7k2p9/home?enc=zzz", "path=/[redacted]/home"),
        ("path=/erp/home?next=abcdef", "path=/erp/home"),
        ("12ab/home?next=abcdef", "[redacted]/home"),
    ] {
        assert_eq!(scrub_text(input), expected, "{input}");
    }
    // The same line through the field choke point the log sites use.
    let mut fields = Map::new();
    fields.insert("menu".into(), "/x7k2p9/student-complete-detail".into());
    let (sink, line) = format_line("info", "ui.erp", "page", fields);
    assert_eq!(line["menu"], "/[redacted]/student-complete-detail");
    assert!(!sink.contains("x7k2p9"), "{sink}");
}

#[test]
fn scrub_text_keeps_menu_label_and_known_route() {
    for input in [
        // A normal menu label is prose, not a path.
        "menu=Student Complete Detail",
        "menu=Attendance Details",
        // The ERP's known pre-login root and the route names after it.
        "page menu=/erp/student-complete-detail depth=2",
        "path=/erp/login",
        "path=/erp/attendance",
        "GET https://erp.example/erp/attendance 200",
        // Slash prose and dates are not path-like values.
        "and/or src/obs.rs exam on 2026/12/21",
    ] {
        assert_eq!(scrub_text(input), input);
    }
}

#[test]
fn format_line_scrubs_msg_and_field_values() {
    let mut fields = Map::new();
    fields.insert("error".into(), "upstream JSESSIONID=abc123 refused".into());
    fields.insert("path".into(), "/erp/x?csrf=zzz".into());
    // A numeric OTP under a secret name is redacted like a text one; an
    // ordinary count is not.
    fields.insert("otp".into(), 123_456.into());
    fields.insert("pulls".into(), 3.into());
    let (sink, line) = format_line("warn", "core", "mail a@b.example failed", fields);
    assert_eq!(line["otp"], Value::String(REDACTED.into()));
    assert_eq!(line["pulls"], Value::from(3));
    for secret in ["abc123", "zzz", "a@b.example", "123456"] {
        assert!(!sink.contains(secret), "{secret} in sink: {sink}");
        assert!(
            !Value::Object(line.clone()).to_string().contains(secret),
            "{secret} in line: {line:?}"
        );
    }
}

#[test]
fn format_line_redacts_secret_named_and_nested_values() {
    let mut fields = Map::new();
    // Text under a secret name goes whole at the choke point too, not only
    // where the producer remembered to redact it.
    fields.insert("password".into(), "hunter2".into());
    fields.insert(
        "detail".into(),
        serde_json::json!({"otp": "493817", "note": "mail a@b.example", "pulls": 3}),
    );
    fields.insert("codes".into(), serde_json::json!(["mail a@b.example", 7]));
    fields.insert("someone@example.com".into(), "x".into());
    let (sink, line) = format_line("warn", "core", "hi", fields);
    let text = Value::Object(line).to_string();
    for secret in ["hunter2", "493817", "a@b.example", "someone@example.com"] {
        assert!(!sink.contains(secret), "{secret} in sink: {sink}");
        assert!(!text.contains(secret), "{secret} in line: {text}");
    }
    assert!(
        text.contains("\"pulls\":3"),
        "ordinary nested count kept: {text}"
    );
}

#[test]
fn plural_cookie_header_value_is_redacted_whole() {
    let line = "Cookies: theme=dark; session=abc123secret; other=xyz";
    let scrubbed = scrub_text(line);
    assert!(!scrubbed.contains("abc123secret"), "{scrubbed}");
    assert!(!scrubbed.contains("xyz"), "{scrubbed}");
}

#[test]
fn format_line_cap_keeps_flow_and_regno_and_drops_spoof_fields() {
    let mut fields = Map::new();
    for n in 0..100 {
        fields.insert(format!("a{n:02}"), n.into());
    }
    fields.insert("flow".into(), "f-1".into());
    fields.insert("regno".into(), "22BCE7777".into());
    fields.insert("src".into(), "fake".into());
    fields.insert("msg".into(), "fake".into());
    let (sink, line) = format_line("info", "core", "hi", fields);
    assert_eq!(line["flow"], "f-1");
    assert_eq!(line["regno"], "22BCE7777");
    assert_eq!(line["src"], "core");
    assert_eq!(line["msg"], "hi");
    assert!(!sink.contains("fake"), "spoof field in sink: {sink}");
    // t/l/src/msg plus at most 64 fields.
    assert!(line.len() <= 68, "{}", line.len());
}
