//! The app's one OS-neutral log pipeline, for Rust and host shells alike: JSON lines in
//! `<dir>/logs/app.jsonl` (the app passes its cache folder; fields `t l src msg flow regno`, plus
//! span fields and `ms` on span close; rolled to `.1` past [`MAX_BYTES`]), forwarded to the
//! platform [`LogSink`] (registered by the shell via [`init`] or [`set_sink`]; no-op by default).
//! `page-client`'s `log` records are bridged in. Lines before [`init`]/[`obs_init`] reach the
//! platform sink only.

use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::hash::BuildHasher;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once, OnceLock, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Subscriber};
use tracing_log::NormalizeEvent;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;

const MAX_BYTES: u64 = 1024 * 1024;
const LOG_FILE: &str = "app.jsonl";

/// Platform-specific log and span-trace output (registered by the platform shell; no-op by default).
pub trait LogSink: Send + Sync {
    fn log(&self, level: &str, line: &str);
    fn trace_begin(&self, name: &str);
    fn trace_end(&self);
}

/// No-op [`LogSink`] for platforms without a native log/trace backend.
pub struct NoopSink;

impl LogSink for NoopSink {
    fn log(&self, _level: &str, _line: &str) {}
    fn trace_begin(&self, _name: &str) {}
    fn trace_end(&self) {}
}

struct DynamicSink;

impl LogSink for DynamicSink {
    fn log(&self, level: &str, line: &str) {
        platform_sink().log(level, line);
    }

    fn trace_begin(&self, name: &str) {
        platform_sink().trace_begin(name);
    }

    fn trace_end(&self) {
        platform_sink().trace_end();
    }
}

fn logs_dir(cache_dir: &Path) -> PathBuf {
    cache_dir.join("logs")
}

/// The log files' size together, for the storage cap.
pub(crate) fn logs_bytes(cache_dir: &Path) -> u64 {
    fs::read_dir(logs_dir(cache_dir)).map_or(0, |entries| {
        entries
            .filter_map(|entry| entry.ok()?.metadata().ok())
            .map(|meta| meta.len())
            .sum()
    })
}

/// Drops the rolled log whole: the current one stays near [`MAX_BYTES`], so the older is what
/// can go.
pub(crate) fn drop_rolled_log(cache_dir: &Path) {
    let rolled = logs_dir(cache_dir).join(LOG_FILE).with_extension("jsonl.1");
    if let Err(error) = fs::remove_file(rolled)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(src = "store", %error, "rolled log not removed");
    }
}

/// Mints an 8-character lowercase hex flow ID matching Kotlin's `Flow.kt` format.
pub(crate) fn mint_flow_id(name: &str) -> String {
    #[cfg(test)]
    if let Some(id) = test_seeded_flow_id(name) {
        return id;
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let seq = NEXT.fetch_add(1, Ordering::Relaxed);
    #[expect(
        clippy::disallowed_methods,
        reason = "flow ID entropy uses wall clock, never domain time"
    )]
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as u64);
    let hash = RandomState::new().hash_one((name, seq, nanos));
    let id = ((hash ^ (hash >> 32)) as u32) ^ (seq as u32);
    format!("{id:08x}")
}

#[cfg(test)]
thread_local! {
    /// Per-thread deterministic `(seed, next_seq)` override for [`mint_flow_id`] in simulation
    /// tests, so parallel tests never share flow-ID counter state.
    static TEST_FLOW_SEED: std::cell::RefCell<Option<(u64, u64)>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn test_seeded_flow_id(name: &str) -> Option<String> {
    TEST_FLOW_SEED.with(|cell| {
        let mut slot = cell.borrow_mut();
        let (seed, seq) = slot.as_mut()?;
        *seq = seq.saturating_add(1);
        // Deterministic FNV-1a + SplitMix64 avalanche over (seed, seq, name).
        let mut h = *seed ^ (*seq).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for &byte in name.as_bytes() {
            h ^= u64::from(byte);
            h = h.wrapping_mul(0x1000_0000_01B3);
        }
        h ^= h >> 30;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 27;
        h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
        let id = ((h ^ (h >> 32)) as u32) ^ (*seq as u32);
        Some(format!("{id:08x}"))
    })
}

/// Runs `work` with [`mint_flow_id`] producing a deterministic 8-hex-char sequence seeded by
/// `seed` on the current thread, restoring the previous state on exit or panic.
#[cfg(test)]
pub(crate) fn with_seeded_flow_ids<T>(seed: u64, work: impl FnOnce() -> T) -> T {
    struct Restore(Option<(u64, u64)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_FLOW_SEED.with(|cell| {
                *cell.borrow_mut() = self.0;
            });
        }
    }
    let prev = TEST_FLOW_SEED.with(|cell| cell.borrow_mut().replace((seed, 0)));
    let _restore = Restore(prev);
    work()
}

#[cfg(test)]
thread_local! {
    /// Per-thread log capture for tests: while set, [`emit`] hands this thread's encoded
    /// lines here instead of the process-wide `app.jsonl`, so a test asserting on its own
    /// calls never races parallel tests appending to (and rolling over) the shared file.
    static TEST_LOG_CAPTURE: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs `work` capturing this thread's log lines (see [`TEST_LOG_CAPTURE`]) and returns
/// them with its result, restoring any previous capture on exit or panic. `work` must
/// stay on this thread (a current-thread runtime, as `#[tokio::test]` gives): lines other
/// threads emit meanwhile still go to the shared file and are not captured.
#[cfg(test)]
pub(crate) async fn with_captured_log_lines<T>(work: impl Future<Output = T>) -> (T, Vec<String>) {
    struct Restore(Option<Vec<String>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_LOG_CAPTURE.with(|cell| {
                *cell.borrow_mut() = self.0.take();
            });
        }
    }
    let prev = TEST_LOG_CAPTURE.with(|cell| cell.borrow_mut().replace(Vec::new()));
    let _restore = Restore(prev);
    let result = work.await;
    let lines = TEST_LOG_CAPTURE.with(|cell| cell.borrow_mut().take().unwrap_or_default());
    (result, lines)
}

/// Hands `encoded` (one JSON line, newline included) to this thread's test capture, if
/// one is running; reports whether it took the line.
#[cfg(test)]
fn capture_test_log_line(encoded: &[u8]) -> bool {
    TEST_LOG_CAPTURE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(lines) = slot.as_mut() else {
            return false;
        };
        lines.push(String::from_utf8_lossy(encoded).trim_end().to_owned());
        true
    })
}

struct LogFile {
    path: PathBuf,
    file: File,
    bytes_written: u64,
}

static LOG: Mutex<Option<LogFile>> = Mutex::new(None);
static REGNO: Mutex<Option<String>> = Mutex::new(None);
static SINK: OnceLock<Arc<dyn LogSink>> = OnceLock::new();
static NOOP_SINK: NoopSink = NoopSink;

fn platform_sink() -> &'static dyn LogSink {
    SINK.get().map_or(&NOOP_SINK, Arc::as_ref)
}

/// Registers the platform log and trace sink. Only the first registration takes effect.
pub fn set_sink(sink: Arc<dyn LogSink>) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a second sink registration keeps the first"
    )]
    let _ = SINK.set(sink);
}

/// Starts the pipeline with `sink`, writing to `data_dir/logs/app.jsonl`. Safe to call more than
/// once.
pub fn init(data_dir: String, sink: Arc<dyn LogSink>) {
    set_sink(sink);
    obs_init(data_dir);
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A poisoned lock only means another write panicked; keep logging.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts the pipeline, writing to `data_dir/logs/app.jsonl` (the app passes its cache folder).
/// Safe to call more than once.
pub fn obs_init(data_dir: String) {
    static SUBSCRIBER: Once = Once::new();
    SUBSCRIBER.call_once(|| {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a second init keeps the first subscriber"
        )]
        let _ = tracing_subscriber::registry()
            .with(tracing_subscriber::filter::LevelFilter::INFO)
            .with(Pipeline::new(Arc::new(DynamicSink)))
            .try_init();
        // Bridge the `log` crate (page-client's auth/network lines) into the
        // pipeline above; without this those records go nowhere and the
        // documented `rust.auth` lines never reach app.jsonl.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a second logger registration keeps the first"
        )]
        let _ = tracing_log::LogTracer::init();
        // The release build unwinds, so the FFI boundary hands the host an exception for the one
        // call; this keeps the message and file:line in app.jsonl, scrubbed like every other
        // line. The previous (default) hook is chained only under test, so test runners still
        // capture and display panic output: in the app it would print the raw payload to
        // stderr/logcat, around the scrubber the tracing line just went through.
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            tracing::error!(target: "panic", "{info}");
            #[cfg(test)]
            previous(info);
            #[cfg(not(test))]
            let _ = &previous;
        }));
    });
    let mut log = locked(&LOG);
    if log.is_some() {
        return;
    }
    let path = logs_dir(Path::new(&data_dir)).join(LOG_FILE);
    let opened = fs::create_dir_all(path.parent().unwrap_or(&path))
        .and_then(|()| OpenOptions::new().create(true).append(true).open(&path));
    match opened {
        Ok(file) => {
            let bytes_written = file.metadata().map_or(0, |meta| meta.len());
            *log = Some(LogFile {
                path,
                file,
                bytes_written,
            });
        }
        // Straight to the sink (the file is what failed), but still through
        // the scrubber: this is the one line that bypasses `emit`.
        Err(error) => sink_call(|| {
            platform_sink().log(
                "error",
                &scrub_text(&format!("obs log file not opened: {error}")),
            )
        }),
    }
}

/// Writes one line from the host shell into the same file and platform sink, in order.
pub fn log_event(
    level: String,
    src: String,
    flow: Option<String>,
    msg: String,
    fields: HashMap<String, String>,
) {
    emit(
        platform_sink(),
        &level,
        &src,
        &msg,
        kotlin_fields(flow, fields),
    );
}

/// A Kotlin line's fields: all text, so redacted by name as `tracing`'s text fields are.
fn kotlin_fields(flow: Option<String>, fields: HashMap<String, String>) -> Map<String, Value> {
    let mut extra: Map<String, Value> = Map::new();
    for (key, value) in fields {
        let value = if secret_name(&key) {
            REDACTED.into()
        } else {
            value.into()
        };
        extra.insert(key, value);
    }
    // The call's own flow wins over a field of the same name, as `t`/`l`/
    // `src`/`msg` win in `format_line`: a field must not spoof the flow a
    // line is grouped under in the Inspector.
    if let Some(flow) = flow {
        extra.insert("flow".to_string(), flow.into());
    }
    extra
}

/// The signed-in student's registration number, used as fallback when no span records `regno`.
pub(crate) fn set_regno(regno: Option<String>) {
    *locked(&REGNO) = regno;
}

/// One log text value's cap: a huge server/error string (or a Kotlin
/// field) must not make a single line dwarf the 1 MiB roll-over cap and
/// the Inspector's read window. Truncated on a char boundary.
const MAX_LOG_TEXT: usize = 8192;

fn cap_log_text(text: &str) -> Cow<'_, str> {
    if text.len() <= MAX_LOG_TEXT {
        return Cow::Borrowed(text);
    }
    let mut end = MAX_LOG_TEXT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Cow::Owned(format!(
        "{}…[truncated]",
        text.get(..end).unwrap_or_default()
    ))
}

/// One field value scrubbed for the line: text under a secret name goes
/// whole (as `Fields`/`kotlin_fields` already arrange, so no producer is
/// the only line of defence), other text is value-scrubbed, a numeric
/// secret (`otp = 123456`, `pin = 4321`) is still a secret, and nested
/// arrays/objects are scrubbed entry by entry instead of riding through
/// as opaque values. Bools stay (flags).
fn scrub_value(key: &str, value: Value) -> Value {
    match value {
        Value::String(_) | Value::Number(_) if secret_name(key) => REDACTED.into(),
        Value::String(text) => Value::String(cap_log_text(&scrub_text(&text)).into_owned()),
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| scrub_value(key, item))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| {
                    let value = scrub_value(&key, value);
                    (cap_log_text(&scrub_text(&key)).into_owned(), value)
                })
                .collect(),
        ),
        other => other,
    }
}

fn format_line(
    level: &str,
    src: &str,
    msg: &str,
    fields: Map<String, Value>,
) -> (String, Map<String, Value>) {
    #[expect(
        clippy::disallowed_methods,
        reason = "log line timestamp uses wall clock"
    )]
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    // Name-based redaction (`secret_name`) cannot see a secret embedded in a
    // value: an error/server message, a URL query, a cookie pair in `msg`.
    // Scrub every text value here, the one choke point for Rust, bridged
    // `log`, Kotlin and panic lines alike, before either sink or file.
    let src = cap_log_text(&scrub_text(src)).into_owned();
    let msg = cap_log_text(&scrub_text(msg)).into_owned();
    // Field count capped too: a Kotlin caller handing over a huge map
    // must not make one line unbounded field by field. The identity
    // fields a line is grouped by (`flow`, per-instance `regno`) survive
    // the cap ahead of arbitrary fields — dropping `regno` here would
    // silently substitute the global one below — and spoofed
    // `t`/`l`/`src`/`msg` fields neither eat cap slots nor reach the
    // sink text as a second, fake identity.
    let mut fields = fields;
    let identity: Vec<(String, Value)> = ["flow", "regno"]
        .into_iter()
        .filter_map(|key| fields.remove(key).map(|value| (key.to_string(), value)))
        .collect();
    for key in ["t", "l", "src", "msg"] {
        fields.remove(key);
    }
    let keep = 64_usize.saturating_sub(identity.len());
    let fields: Map<String, Value> = fields
        .into_iter()
        .take(keep)
        .chain(identity)
        .map(|(key, value)| {
            let value = scrub_value(&key, value);
            // Keys are text reaching the line too: a key carrying a handle
            // or an assignment must not ride around the value scrub.
            let key = cap_log_text(&scrub_text(&key)).into_owned();
            (key, value)
        })
        .collect();
    let mut line = Map::new();
    line.insert("t".into(), millis.into());
    line.insert("l".into(), level.into());
    line.insert("src".into(), src.clone().into());
    line.insert("msg".into(), msg.clone().into());
    // Per-instance `regno` carried via span/event fields takes precedence over global `REGNO`.
    if !fields.contains_key("regno") {
        let regno = locked(&REGNO).clone();
        if let Some(regno) = regno {
            line.insert(
                "regno".into(),
                cap_log_text(&scrub_text(&regno)).into_owned().into(),
            );
        }
    }
    let mut sink_text = String::with_capacity(
        src.len()
            .saturating_add(msg.len())
            .saturating_add(fields.len().saturating_mul(16))
            .saturating_add(2),
    );
    sink_text.push_str(&src);
    sink_text.push(' ');
    sink_text.push_str(&msg);
    for (key, value) in &fields {
        sink_text.push(' ');
        sink_text.push_str(key);
        sink_text.push('=');
        match value.as_str() {
            Some(text) => sink_text.push_str(text),
            None => {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "writing to a String is infallible"
                )]
                let _ = write!(sink_text, "{value}");
            }
        }
    }
    line.extend(fields);
    // A field may not spoof the line's own identity fields.
    line.insert("t".into(), millis.into());
    line.insert("l".into(), level.into());
    line.insert("src".into(), src.clone().into());
    line.insert("msg".into(), msg.clone().into());
    (sink_text, line)
}

/// A platform sink call, panic-contained: a Kotlin throw across FFI (or a
/// panicking sink) must not unwind the caller that merely logged — least of
/// all the panic hook, whose own log line would panic again inside it.
fn sink_call(call: impl FnOnce()) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a failed sink call only loses that line"
    )]
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(call));
}

fn emit(sink: &dyn LogSink, level: &str, src: &str, msg: &str, fields: Map<String, Value>) {
    // The level reaches both sinks verbatim and a host caller supplies it:
    // scrub and cap it like every other text on the line.
    let level = cap_log_text(&scrub_text(level)).into_owned();
    let (sink_text, line) = format_line(&level, src, msg, fields);
    sink_call(|| sink.log(&level, &sink_text));
    let Ok(mut encoded) = serde_json::to_vec(&Value::Object(line)) else {
        return;
    };
    encoded.push(b'\n');
    #[cfg(test)]
    if capture_test_log_line(&encoded) {
        return;
    }
    let mut guard = locked(&LOG);
    let Some(log) = guard.as_mut() else { return };
    // Logging never breaks the app: a full disk only loses lines.
    if log.bytes_written > MAX_BYTES {
        let rolled = log.path.with_extension("jsonl.1");
        let rotated = match fs::rename(&log.path, &rolled) {
            Ok(()) => true,
            // If `app.jsonl` (or its directory) was deleted externally, recreate it cleanly
            // instead of failing rotation on every write forever.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                if let Some(parent) = log.path.parent() {
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a failed mkdir shows up on File::create below"
                    )]
                    let _ = fs::create_dir_all(parent);
                }
                true
            }
            Err(_) => false,
        };
        if rotated {
            match File::create(&log.path) {
                Ok(file) => {
                    log.file = file;
                    log.bytes_written = 0;
                }
                Err(_) => {
                    // Opening the replacement failed; try reopening or close so we don't keep
                    // writing past the cap into the rolled file.
                    if let Ok(file) = OpenOptions::new().create(true).append(true).open(&log.path) {
                        log.bytes_written = file.metadata().map_or(0, |meta| meta.len());
                        log.file = file;
                    } else {
                        *guard = None;
                        return;
                    }
                }
            }
        } else if log.file.set_len(0).is_ok() {
            // Rotation failed (the rolled path is a directory, the folder
            // is not writable): writing on regardless grew the file past
            // the cap without bound. Truncating the open file keeps the
            // bound and keeps logging; history is what rotation would
            // have rolled away anyway.
            log.bytes_written = 0;
        } else {
            // Neither rotate nor truncate: drop the line rather than
            // grow past the cap.
            return;
        }
    }
    match log.file.write_all(&encoded) {
        Ok(()) => {
            log.bytes_written = log.bytes_written.saturating_add(encoded.len() as u64);
        }
        Err(_) => {
            // A partial write left half a JSON line in the file, which the
            // next line would merge into: roll back to the last whole line.
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a failed rollback only loses that line's cleanliness"
            )]
            let _ = log.file.set_len(log.bytes_written);
        }
    }
}

fn plain(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}

fn into_plain(value: Value) -> String {
    match value {
        Value::String(text) => text,
        other => other.to_string(),
    }
}

/// Fields and start time of an open span.
struct SpanData {
    fields: Map<String, Value>,
    started: Instant,
}

/// Field name parts whose text values never reach a log line.
const SECRET_PARTS: [&str; 49] = [
    "cookie",
    "password",
    "passwd",
    "pwd",
    "otp",
    "csrf",
    "token",
    "key",
    "secret",
    "sealed",
    "session",
    "sessionid",
    "jsessionid",
    "phpsessid",
    "encdata",
    "userenc",
    // The ERP's session-encrypted material rides under this bare name too
    // (`?enc=…`, an `enc` field); part-exact, so `encoding` stays.
    "enc",
    "mpin",
    "pin",
    "authorization",
    "bearer",
    "credential",
    "jwt",
    "auth",
    "private",
    "email",
    "phone",
    "mobile",
    "aadhaar",
    "aadhar",
    // Compound credential words the part split cannot see inside
    // (`passphrase`, `passcode`), the captcha answer, a request signature,
    // and the plainly personal fields a profile value rides in.
    "passphrase",
    "passcode",
    "captcha",
    "signature",
    "salt",
    // Crypto material (login RSA parameters, a one-time nonce): part-exact,
    // so `rsa_modulus` / `rsaModulus` / `nonce_value` go whole.
    "nonce",
    "modulus",
    "exponent",
    "rsa",
    "mnemonic",
    "totp",
    "pan",
    "dob",
    "birth",
    "address",
    "contact",
    // `pass` is the password abbreviation the split sees in `pass_word` /
    // `passWord` (neither contains `password`); a passport number and a
    // CVV are never diagnostics. Bools under these names still stay.
    "pass",
    "passport",
    "cvv",
];

/// Parts that make a `..._code` name an ordinary code (`status_code`, `error_code`).
const PLAIN_CODES: [&str; 3] = ["status", "error", "http"];

const REDACTED: &str = "[redacted]";

/// Whether a field named `name` may hold a secret. It goes by the name's `_`, `.`, `-` and
/// camelCase parts in any case (plural `s` dropped), so `flow`, `status` or `keyword` stay; a lone `code` is an edge or
/// HTTP error code, while `pair_code`, `pairCode` or `otp_code` is a secret. Bools are never
/// redacted (flags); text and numbers under a secret name are (an OTP or PIN is numeric).
fn secret_name(name: &str) -> bool {
    // A percent-encoded name (`pass%77ord`, from a URL/form body quoted in
    // an error) is the same name once decoded; judge the decoded spelling.
    if name.contains('%') {
        let bytes = name.as_bytes();
        let mut decoded = String::with_capacity(name.len());
        let mut i = 0;
        while i < bytes.len() {
            let hex = (bytes.get(i) == Some(&b'%') && i + 2 < bytes.len())
                .then(|| {
                    name.get(i + 1..i + 3)
                        .and_then(|h| u8::from_str_radix(h, 16).ok())
                })
                .flatten()
                .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
            match hex {
                Some(b) => {
                    decoded.push(b as char);
                    i += 3;
                }
                None => {
                    decoded.extend(bytes.get(i).map(|byte| *byte as char));
                    i += 1;
                }
            }
        }
        if decoded != name && secret_name(&decoded) {
            return true;
        }
    }
    // A separator-free compound (`userpassword`, `sessioncookie`,
    // `mytokenvalue`) has no part for the split below to match, so the
    // strong credential words also match anywhere in the name. The short
    // parts (`key`, `pin`, `pan`) stay part-exact: `monkey`/`panel` are
    // ordinary diagnostics, and a text field that merely mentions a token
    // losing its value is the cheap side of this trade.
    let lower = name.to_ascii_lowercase();
    if [
        "password",
        "passwd",
        "passphrase",
        "passcode",
        "credential",
        "jsessionid",
        "phpsessid",
        "aadhaar",
        "aadhar",
        "captcha",
        "cookie",
        "secret",
        "token",
        // Separator-free compounds of the part-exact words above/below:
        // `apikey`/`otpcode`/`useremail` have no `_`/camel boundary for
        // the split to match, so the compound itself is the marker. The
        // bare short words stay part-exact (`otp` alone would match
        // `footprint`, `key` would match `monkey`).
        "apikey",
        "accesskey",
        "privatekey",
        "sessionkey",
        "otpcode",
        "paircode",
        "authcode",
        "verificationcode",
        "resetcode",
        "useremail",
        "emailaddress",
        "phonenumber",
        "mobilenumber",
    ]
    .iter()
    .any(|word| lower.contains(word))
    {
        return true;
    }
    // Whole parts first (`encData`, `userEnc` match as one part), then the
    // camelCase split below.
    if name.split(['_', '.', '-']).any(|part| {
        let base = part.strip_suffix(['s', 'S']).unwrap_or(part);
        SECRET_PARTS
            .iter()
            .any(|word| part.eq_ignore_ascii_case(word) || base.eq_ignore_ascii_case(word))
    }) {
        return true;
    }
    // Split camelCase too: Kotlin field names arrive as `accessToken`, not
    // `access_token`, and a whole-name match would let them through.
    let mut spaced = String::with_capacity(name.len().saturating_add(4));
    let mut chars = name.chars().peekable();
    let mut prev: Option<char> = None;
    while let Some(c) = chars.next() {
        let boundary = c.is_uppercase()
            && prev.is_some_and(|p| {
                p.is_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_uppercase() && chars.peek().is_some_and(|n| n.is_lowercase()))
            });
        if boundary {
            spaced.push('_');
        }
        spaced.push(c);
        prev = Some(c);
    }
    let mut count = 0_usize;
    let mut has_code = false;
    let mut has_plain = false;
    for part in spaced.split(['_', '.', '-']) {
        count = count.saturating_add(1);
        let base = part.strip_suffix(['s', 'S']).unwrap_or(part);
        let is = |word: &&str| part.eq_ignore_ascii_case(word) || base.eq_ignore_ascii_case(word);
        if SECRET_PARTS.iter().any(is) {
            return true;
        }
        if is(&"code") {
            has_code = true;
        }
        if PLAIN_CODES.iter().any(is) {
            has_plain = true;
        }
    }
    count > 1 && has_code && !has_plain
}

/// One URL path segment that is itself a credential or identifier (a reset
/// token, a `;jsessionid=` matrix parameter, an email/regno-shaped segment),
/// so keeping scheme/host/path for diagnosis does not keep the secret the
/// path was carrying.
fn secret_url_segment(segment: &str) -> bool {
    if segment.contains('@') {
        return true;
    }
    if let Some((name, _)) = segment.split_once('=') {
        let name = name.rsplit(';').next().unwrap_or(name);
        if secret_name(name) {
            return true;
        }
    }
    let bytes = segment.as_bytes();
    let uuid = segment.len() == 36
        && bytes.iter().enumerate().all(|(n, b)| {
            if matches!(n, 8 | 13 | 18 | 23) {
                *b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        });
    let long_hex = segment.len() >= 32 && bytes.iter().all(u8::is_ascii_hexdigit);
    let long_mixed = segment.len() >= 40
        && bytes.iter().any(u8::is_ascii_digit)
        && bytes.iter().any(u8::is_ascii_uppercase)
        && bytes.iter().any(u8::is_ascii_lowercase);
    let digit_run = segment.len() >= 10 && bytes.iter().all(u8::is_ascii_digit);
    uuid || long_hex || long_mixed || digit_run || pan_shaped(segment)
}

/// A segment shaped like session-encrypted material rather than a route
/// name: percent/base64 characters, a letter+digit or mixed-case mix, a
/// hex run, a vowelless letter run, or a long single-case letter run.
/// Plain route names (`student-complete-detail`, `captcha.png`, `tab`)
/// match none of these. This only ever supplements the first-segment rule
/// in [`path_segment_redacted`]: a short, single-case encrypted segment
/// can look exactly like a route word, so shape alone cannot clear the
/// segment the ERP puts its session material in.
fn enc_shaped_segment(segment: &str) -> bool {
    if segment.contains(['%', '+', '=']) {
        return true;
    }
    let bytes = segment.as_bytes();
    let digit = bytes.iter().any(u8::is_ascii_digit);
    let upper = bytes.iter().any(u8::is_ascii_uppercase);
    let lower = bytes.iter().any(u8::is_ascii_lowercase);
    let alpha = upper || lower;
    let all_alpha = !bytes.is_empty() && bytes.iter().all(u8::is_ascii_alphabetic);
    (segment.len() >= 6 && digit && alpha)
        || (segment.len() >= 6 && upper && lower)
        || (segment.len() >= 8 && bytes.iter().all(u8::is_ascii_hexdigit))
        || (segment.len() >= 5
            && all_alpha
            && !bytes.iter().any(|byte| {
                matches!(
                    byte.to_ascii_lowercase(),
                    b'a' | b'e' | b'i' | b'o' | b'u' | b'y'
                )
            }))
        || (segment.len() >= 16 && all_alpha)
}

/// Whether one path segment goes. The first segment of a path-like value
/// always goes unless it is the ERP's known pre-login root: the browser
/// log sites emit the full ERP path (`menu=/<enc>/student-complete-detail`),
/// the encrypted segment's length and charset are unproven, and a short or
/// single-case one passed every shape check into the shareable log. The
/// route names after it stay, unless one is itself secret- or
/// enc-shaped (a second piece of split encrypted material, a regno, …).
fn path_segment_redacted(segment: &str, first: bool) -> bool {
    if segment.is_empty() {
        return false;
    }
    if first {
        return !segment.eq_ignore_ascii_case("erp");
    }
    secret_url_segment(segment) || enc_shaped_segment(segment)
}

/// `path` with its segments judged by [`path_segment_redacted`], slashes
/// (leading, doubled, trailing) kept.
fn scrub_path(path: &str) -> String {
    let mut kept = String::with_capacity(path.len());
    let mut first = true;
    for (n, segment) in path.split('/').enumerate() {
        if n > 0 {
            kept.push('/');
        }
        if segment.is_empty() {
            continue;
        }
        kept.push_str(if path_segment_redacted(segment, first) {
            REDACTED
        } else {
            segment
        });
        first = false;
    }
    kept
}

/// A relative path token (`<enc>/home`, `menu=<enc>/home`) scrubbed, or
/// `None` when nothing in it goes. In value position (the whole text, or
/// after `=`/`:`/a quote) the first segment follows the path rule above;
/// in prose (`and/or`, `src/obs.rs`) only a secret- or enc-shaped segment
/// goes, so ordinary slash prose stays. An all-digit token is a date or
/// fraction, never encrypted material.
fn scrub_relative_path_token(token: &str, in_value_position: bool) -> Option<String> {
    if !token.contains('/') {
        return None;
    }
    let (prefix, path) = match token.split_once('/') {
        Some((head, _)) => match head.rsplit_once('=') {
            // `menu=<enc>/home` / `menu=/<enc>/home`: the name is a
            // label, the value (leading slash and all) is the path.
            Some((name, _value))
                if !name.is_empty()
                    && name.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-')
                    }) =>
            {
                (
                    format!("{name}="),
                    token.get(name.len() + 1..).unwrap_or_default(),
                )
            }
            _ => (String::new(), token),
        },
        None => (String::new(), token),
    };
    let segments: Vec<&str> = path.split('/').collect();
    if segments
        .iter()
        .all(|segment| segment.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let in_value_position = in_value_position || !prefix.is_empty();
    let mut changed = false;
    let mut first = true;
    let kept: Vec<&str> = segments
        .iter()
        .map(|segment| {
            if segment.is_empty() {
                return *segment;
            }
            let redact = if first && in_value_position {
                path_segment_redacted(segment, true)
            } else {
                secret_url_segment(segment) || enc_shaped_segment(segment)
            };
            first = false;
            if redact {
                changed = true;
                REDACTED
            } else {
                segment
            }
        })
        .collect();
    changed.then(|| format!("{prefix}{}", kept.join("/")))
}

/// Whether the token at `start` sits where a value sits: the whole
/// (space-free) text, or after `=`/`:`/a quote/bracket, spaces aside —
/// as opposed to mid-prose, where a slash is usually just prose.
fn value_position(text: &str, start: usize) -> bool {
    if start == 0 {
        return !text.trim().contains(char::is_whitespace);
    }
    let bytes = text.as_bytes();
    let mut j = start;
    while j > 0 && matches!(bytes.get(j - 1), Some(b' ' | b'\t')) {
        j -= 1;
    }
    j > 0
        && matches!(
            bytes.get(j - 1),
            Some(b'=' | b':' | b'"' | b'\'' | b'(' | b'[' | b'{')
        )
}

/// The end of the query/fragment starting at `at` (`?`/`#`), for dropping
/// it whole as a URL's is dropped: a query value under an ordinary name
/// (`?next=…`) is still session material when the path before it is.
fn query_fragment_end(bytes: &[u8], at: usize) -> usize {
    let mut end = at;
    while end < bytes.len()
        && !bytes
            .get(end)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        && !matches!(
            bytes.get(end),
            Some(b'"' | b'\'' | b'<' | b'>' | b')' | b']' | b'}' | b',' | b';' | b'|' | b'\\')
        )
    {
        end += 1;
    }
    end
}

/// An Indian PAN (`ABCDE1234F`): five letters, four digits, a letter.
fn pan_shaped(token: &str) -> bool {
    let bytes = token.as_bytes();
    bytes.len() == 10
        && bytes
            .get(..5)
            .unwrap_or_default()
            .iter()
            .all(u8::is_ascii_alphabetic)
        && bytes
            .get(5..9)
            .unwrap_or_default()
            .iter()
            .all(u8::is_ascii_digit)
        && bytes.get(9).is_some_and(|byte| byte.is_ascii_alphabetic())
}

/// Value-level scrub for text that reaches a log line, whatever field (or
/// `msg`) carries it: `name=value` / `name: value` / `"name":"value"` pairs
/// (escaped-JSON spellings included) whose name [`secret_name`] flags,
/// `Bearer …`/`Basic …`, JWTs, emails and UPI handles, URL
/// userinfo/query/fragment, the first segment of any path-like value
/// (the ERP's session-encrypted segment, whatever its shape) and any
/// secret- or enc-shaped segment after it, UUIDs, PANs, long
/// hex/base64 blobs and 10+ digit runs (phone/Aadhaar/card, incl.
/// `1234 1234 1234 1234`). Ordinary diagnostics stay: regnos, course codes,
/// route names, status codes, short counts and prose. Byte-wise: every trigger
/// is ASCII, other bytes copy through, so UTF-8 is preserved. Returns the
/// input borrowed when nothing matched.
fn scrub_text(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut changed = false;
    let mut i = 0_usize;
    let boundary = |i: usize| {
        i == 0
            || !bytes
                .get(i - 1)
                .is_some_and(|byte| byte.is_ascii_alphanumeric())
    };
    while i < bytes.len() {
        // The scan steps byte-wise, so `i` can sit inside a multi-byte
        // character (a ₹ or a Hindi name in a log line): those bytes copy
        // through untouched, and only a char boundary may slice `text`.
        if !text.is_char_boundary(i) {
            out.extend(bytes.get(i).copied());
            i += 1;
            continue;
        }
        let rest = text.get(i..).unwrap_or_default();
        // URL: keep scheme://host/path, drop userinfo, query and fragment.
        // Scheme case varies in server/error text (`HTTPS://…?token=…`).
        let url_scheme = ["https://", "http://", "wss://", "ws://"]
            .iter()
            .any(|scheme| {
                rest.len() >= scheme.len()
                    && rest
                        .as_bytes()
                        .get(..scheme.len())
                        .unwrap_or_default()
                        .eq_ignore_ascii_case(scheme.as_bytes())
            });
        if boundary(i) && url_scheme {
            let end = rest
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']')
                })
                .unwrap_or(rest.len());
            let url = rest.get(..end).unwrap_or_default();
            let after_scheme = url.find("://").map_or(0, |p| p + 3);
            // The authority ends at the first `/`, `?` or `#`: a query or
            // fragment with no path (`https://host?token=…`) is not part of
            // the host and must be dropped with the rest of the query.
            let host_end = url
                .get(after_scheme..)
                .unwrap_or_default()
                .find(['/', '?', '#'])
                .map_or(url.len(), |p| after_scheme + p);
            let mut kept = String::with_capacity(url.len());
            kept.push_str(url.get(..after_scheme).unwrap_or_default());
            let host = url.get(after_scheme..host_end).unwrap_or_default();
            kept.push_str(host.rsplit('@').next().unwrap_or(host));
            let path = url.get(host_end..).unwrap_or_default();
            let path = path.split(['?', '#']).next().unwrap_or(path);
            // The path itself can carry the credential: its first
            // segment is where the ERP puts the session-encrypted
            // material (`/<enc>/home`), whatever shape that takes, and a
            // later segment can be a reset token or `;jsessionid=…`.
            // Redact those, keep the route names after them.
            kept.push_str(&scrub_path(path));
            if kept != url {
                changed = true;
            }
            out.extend_from_slice(kept.as_bytes());
            i += end;
            continue;
        }
        // A bare path-like value (`menu=/<enc>/student-complete-detail`,
        // `path=/erp/login`): the ERP browser log sites emit the full
        // path with no scheme or host for the URL rule above to see, so
        // the first segment goes here too (see `path_segment_redacted`),
        // with any query/fragment dropped as a URL's is. A slash after
        // a word or digit is prose or a date (`and/or`, `12/21`), not a
        // path start, and never reaches this branch.
        if bytes.get(i) == Some(&b'/')
            && (i == 0
                || matches!(
                    bytes.get(i - 1),
                    Some(
                        b' ' | b'\t'
                            | b'\r'
                            | b'\n'
                            | b'='
                            | b':'
                            | b'"'
                            | b'\''
                            | b'('
                            | b'['
                            | b'{'
                            | b';'
                            | b','
                            | b'<'
                            | b'.'
                    )
                ))
        {
            let mut end = i;
            while end < bytes.len()
                && (bytes
                    .get(end)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric())
                    || matches!(
                        bytes.get(end),
                        Some(
                            b'/' | b'.'
                                | b'_'
                                | b'-'
                                | b'~'
                                | b'%'
                                | b'+'
                                | b'='
                                | b'@'
                                | b':'
                                | b'?'
                                | b'#'
                                | b'&'
                        )
                    ))
            {
                end += 1;
            }
            let token = text.get(i..end).unwrap_or_default();
            let path = token.split(['?', '#']).next().unwrap_or(token);
            // Protocol-relative (`//host/<enc>/home`): the authority is
            // a host, not the encrypted segment; judge the path after it.
            let kept = match path.strip_prefix("//") {
                Some(rest) => {
                    let authority_end = rest.find('/').unwrap_or(rest.len());
                    let authority = rest.get(..authority_end).unwrap_or_default();
                    if authority.contains(['.', '@', ':']) {
                        let host = authority.rsplit('@').next().unwrap_or(authority);
                        format!(
                            "//{host}{}",
                            scrub_path(rest.get(authority_end..).unwrap_or_default())
                        )
                    } else {
                        scrub_path(path)
                    }
                }
                None => scrub_path(path),
            };
            if kept != token {
                changed = true;
            }
            out.extend_from_slice(kept.as_bytes());
            i = end;
            continue;
        }
        // Bearer token (no `=`/`:` for the assignment rule to catch).
        // `Basic …` is the same shape (base64 user:password); the length
        // floor keeps prose ("basic setup", "bearer of news") intact.
        // Any run of spaces/tabs may separate scheme and token in pasted
        // headers (`Bearer\t<token>`, `Bearer  <token>`).
        let scheme_word = if boundary(i)
            && bytes.len() - i > 6
            && bytes
                .get(i..i + 6)
                .unwrap_or_default()
                .eq_ignore_ascii_case(b"bearer")
            && matches!(bytes.get(i + 6), Some(b' ' | b'\t'))
        {
            Some(6)
        } else if boundary(i)
            && bytes.len() - i > 5
            && bytes
                .get(i..i + 5)
                .unwrap_or_default()
                .eq_ignore_ascii_case(b"basic")
            && matches!(bytes.get(i + 5), Some(b' ' | b'\t'))
        {
            Some(5)
        } else {
            None
        };
        if let Some(scheme_word) = scheme_word {
            let mut scheme_len = scheme_word;
            while matches!(bytes.get(i + scheme_len), Some(b' ' | b'\t')) {
                scheme_len += 1;
            }
            let token_len = rest
                .get(scheme_len..)
                .unwrap_or_default()
                .bytes()
                .take_while(|b| {
                    b.is_ascii_alphanumeric()
                        || matches!(b, b'.' | b'_' | b'~' | b'+' | b'/' | b'=' | b'-')
                })
                .count();
            if token_len >= 8 {
                out.extend_from_slice(bytes.get(i..i + scheme_len).unwrap_or_default());
                out.extend_from_slice(REDACTED.as_bytes());
                changed = true;
                i += scheme_len + token_len;
                continue;
            }
        }
        if bytes.get(i).is_some_and(|byte| byte.is_ascii_alphabetic())
            || bytes.get(i) == Some(&b'_')
        {
            // Identifier, then maybe an assignment.
            let start = i;
            while i < bytes.len()
                && (bytes
                    .get(i)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric())
                    || matches!(bytes.get(i), Some(b'_' | b'.' | b'-' | b'%' | b'+')))
            {
                i += 1;
            }
            let name = text.get(start..i).unwrap_or_default();
            // JWT: three base64url parts, header starts `eyJ`.
            if name.starts_with("eyJ") {
                let mut end = i;
                while end < bytes.len()
                    && (bytes
                        .get(end)
                        .is_some_and(|byte| byte.is_ascii_alphanumeric())
                        || matches!(bytes.get(end), Some(b'.' | b'_' | b'-')))
                {
                    end += 1;
                }
                let token = text.get(start..end).unwrap_or_default();
                if token.matches('.').count() == 2 && token.len() >= 30 {
                    out.extend_from_slice(REDACTED.as_bytes());
                    changed = true;
                    i = end;
                    continue;
                }
            }
            // Email or UPI handle: local@host (the identifier scan stopped
            // at `@`). No dot required — `name@okaxis` is a payment handle,
            // not prose — but a one/two-letter host (`a@b`, `icon@2x`)
            // stays. Sentence punctuation after the host is not part of it.
            if i < bytes.len() && bytes.get(i) == Some(&b'@') {
                let mut end = i + 1;
                while end < bytes.len()
                    && (bytes
                        .get(end)
                        .is_some_and(|byte| byte.is_ascii_alphanumeric())
                        || matches!(bytes.get(end), Some(b'.' | b'-')))
                {
                    end += 1;
                }
                while end > i + 1 && matches!(bytes.get(end - 1), Some(b'.' | b'-')) {
                    end -= 1;
                }
                let host = text.get(i + 1..end).unwrap_or_default();
                if host.len() >= 3
                    && host
                        .as_bytes()
                        .first()
                        .is_some_and(|byte| byte.is_ascii_alphabetic())
                    && !host.starts_with('.')
                {
                    out.extend_from_slice(REDACTED.as_bytes());
                    changed = true;
                    i = end;
                    continue;
                }
            }
            // Percent-encoded assignment (`password%3Dhunter2`, double-
            // encoded `%253D` too): the identifier scan swallowed the
            // whole pair as one name, so no `=` ever reaches the rule
            // below and the encoded value rode through verbatim.
            {
                let lower_name = name.to_ascii_lowercase();
                let encoded = ["%253d", "%253a", "%3d", "%3a"].iter().find_map(|sep| {
                    lower_name
                        .find(sep)
                        .filter(|at| secret_name(name.get(..*at).unwrap_or_default()))
                        .map(|at| (at, sep.len()))
                });
                if let Some((at, sep_len)) = encoded {
                    let mut end = i;
                    while end < bytes.len()
                        && !bytes
                            .get(end)
                            .is_some_and(|byte| byte.is_ascii_whitespace())
                        && !matches!(
                            bytes.get(end),
                            Some(b';' | b',' | b'&' | b'}' | b']' | b')' | b'"' | b'\'')
                        )
                    {
                        end += 1;
                    }
                    out.extend_from_slice(
                        bytes.get(start..start + at + sep_len).unwrap_or_default(),
                    );
                    out.extend_from_slice(REDACTED.as_bytes());
                    changed = true;
                    i = end;
                    continue;
                }
            }
            // Assignment: name, optional closing quote (JSON, escaped or
            // not — a server body embedded in an error string arrives as
            // `\"password\":\"…\"`), `=`/`:`/`=>`, optional opening quote,
            // then the value. Whitespace either side of the separator
            // includes newlines: a pretty-printed body puts the value
            // (or the colon) on the next line, and stopping at the
            // newline left that value in the log whole.
            let mut j = i;
            // A form-array suffix (`password[0]=…`, `password[]=…`) is part
            // of the name, not a separator: stopping at `[` left the value
            // to be scanned as ordinary text. Only a short plain index is
            // skipped, so a stray bracket cannot swallow the assignment.
            if bytes.get(j) == Some(&b'[') {
                let mut k = j + 1;
                while k < bytes.len()
                    && k - j <= 32
                    && (bytes
                        .get(k)
                        .is_some_and(|byte| byte.is_ascii_alphanumeric())
                        || matches!(bytes.get(k), Some(b'_' | b'-' | b'"' | b'\'')))
                {
                    k += 1;
                }
                if bytes.get(k) == Some(&b']') {
                    j = k + 1;
                }
            }
            if j + 1 < bytes.len()
                && bytes.get(j) == Some(&b'\\')
                && matches!(bytes.get(j + 1), Some(b'"' | b'\''))
            {
                j += 2;
            } else if j < bytes.len() && matches!(bytes.get(j), Some(b'"' | b'\'')) {
                j += 1;
            }
            while j < bytes.len() && matches!(bytes.get(j), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                j += 1;
            }
            // `>` is the XML-element spelling (`<password>hunter2</password>`
            // in a server body quoted by an error); prose comparisons
            // (`otp > 3`) lose the compared value, the cheap side.
            if j < bytes.len()
                && matches!(bytes.get(j), Some(b'=' | b':' | b'>'))
                && secret_name(name)
            {
                let mut k = j + 1;
                if bytes.get(j) == Some(&b'=') && k < bytes.len() && bytes.get(k) == Some(&b'>') {
                    k += 1;
                }
                while k < bytes.len() && matches!(bytes.get(k), Some(b' ' | b'\t' | b'\r' | b'\n'))
                {
                    k += 1;
                }
                // The opening quote, plain or escaped; remember which, so
                // the value scan stops at its own closing quote and not at
                // the other quote character inside the value (an apostrophe
                // in a quoted password used to end the redaction early and
                // leave the rest of the password in the line).
                let (quoted, escaped) = if k + 1 < bytes.len()
                    && bytes.get(k) == Some(&b'\\')
                    && matches!(bytes.get(k + 1), Some(b'"' | b'\''))
                {
                    (bytes.get(k + 1).copied(), true)
                } else if k < bytes.len() && matches!(bytes.get(k), Some(b'"' | b'\'')) {
                    (bytes.get(k).copied(), false)
                } else {
                    (None, false)
                };
                if quoted.is_some() {
                    k += if escaped { 2 } else { 1 };
                }
                let value_start = k;
                if let Some(quote) = quoted {
                    while k < bytes.len() {
                        if escaped
                            && bytes.get(k) == Some(&b'\\')
                            && k + 1 < bytes.len()
                            && bytes.get(k + 1) == Some(&quote)
                        {
                            // `\"` closes only where a JSON value can end;
                            // inside the value it is content, and stopping
                            // there would leak the tail.
                            let after = bytes
                                .get(k + 2..)
                                .unwrap_or_default()
                                .iter()
                                .find(|b| **b != b' ')
                                .copied();
                            if matches!(after, None | Some(b',' | b'}' | b']' | b':' | b';')) {
                                break;
                            }
                            k += 2;
                        } else if !escaped && bytes.get(k) == Some(&b'\\') && k + 1 < bytes.len() {
                            k += 2;
                        } else if bytes.get(k) == Some(&quote) {
                            break;
                        } else {
                            k += 1;
                        }
                    }
                } else if [
                    "cookie",
                    "cookies",
                    "set-cookie",
                    "set_cookie",
                    "set_cookies",
                ]
                .iter()
                .any(|header| name.eq_ignore_ascii_case(header))
                {
                    // A cookie header's value is every `name=value` pair
                    // after the colon: stopping at the first `;` (the
                    // generic rule below) left the later pairs — often
                    // the session one — in the line. The header owns the
                    // rest of its line.
                    while k < bytes.len() && bytes.get(k) != Some(&b'\n') {
                        k += 1;
                    }
                } else {
                    while k < bytes.len()
                        && !bytes.get(k).is_some_and(|byte| byte.is_ascii_whitespace())
                        && !matches!(bytes.get(k), Some(b';' | b',' | b'&' | b'}' | b']' | b')'))
                    {
                        k += 1;
                    }
                }
                // `Authorization: Bearer <token>`: the scheme word is not
                // the secret, the token after it is.
                if quoted.is_none()
                    && (text
                        .get(value_start..k)
                        .unwrap_or_default()
                        .eq_ignore_ascii_case("bearer")
                        || text
                            .get(value_start..k)
                            .unwrap_or_default()
                            .eq_ignore_ascii_case("basic"))
                {
                    while k < bytes.len()
                        && matches!(bytes.get(k), Some(b' ' | b'\t' | b'\r' | b'\n'))
                    {
                        k += 1;
                    }
                    while k < bytes.len()
                        && !bytes.get(k).is_some_and(|byte| byte.is_ascii_whitespace())
                        && !matches!(bytes.get(k), Some(b';' | b',' | b'&' | b'}' | b']' | b')'))
                    {
                        k += 1;
                    }
                }
                if k > value_start {
                    out.extend_from_slice(bytes.get(start..value_start).unwrap_or_default());
                    out.extend_from_slice(REDACTED.as_bytes());
                    changed = true;
                    i = k;
                    continue;
                }
            }
            // Long blob / UUID as a bare token.
            let mut end = i;
            while end < bytes.len()
                && (bytes
                    .get(end)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric())
                    || matches!(bytes.get(end), Some(b'_' | b'+' | b'/' | b'=' | b'-')))
            {
                end += 1;
            }
            let token = text.get(start..end).unwrap_or_default();
            // A relative path token: the encrypted segment can arrive
            // without its leading slash (`menu=<enc>/home` in a quoted
            // line, an enc-shaped `<enc>/home` in prose). Segment-wise,
            // so the route name after it survives — the long-blob rule
            // below would take the whole token or, for a short
            // single-case segment, nothing at all.
            let kept_relative = scrub_relative_path_token(token, value_position(text, start));
            // A path-like token's query/fragment goes whole, as a URL's
            // does (`path=/<enc>/home?next=…`): the token scan stops at
            // `?`, and an ordinary query name would let its value ride
            // through the assignment rule. Slash prose (`and/or?really`)
            // is not path-like here and keeps its punctuation.
            if token.contains('/')
                && (kept_relative.is_some() || value_position(text, start) || token.contains('='))
                && matches!(bytes.get(end), Some(b'?' | b'#'))
            {
                out.extend_from_slice(kept_relative.as_deref().unwrap_or(token).as_bytes());
                changed = true;
                i = query_fragment_end(bytes, end);
                continue;
            }
            if let Some(kept) = kept_relative {
                out.extend_from_slice(kept.as_bytes());
                changed = true;
                i = end;
                continue;
            }
            let uuid = token.len() == 36
                && token.bytes().enumerate().all(|(n, b)| {
                    if matches!(n, 8 | 13 | 18 | 23) {
                        b == b'-'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                });
            let long_hex = token.len() >= 32 && token.bytes().all(|b| b.is_ascii_hexdigit());
            let long_mixed = token.len() >= 40
                && token.bytes().any(|b| b.is_ascii_digit())
                && token.bytes().any(|b| b.is_ascii_uppercase())
                && token.bytes().any(|b| b.is_ascii_lowercase());
            if uuid || long_hex || long_mixed || pan_shaped(token) {
                out.extend_from_slice(REDACTED.as_bytes());
                changed = true;
                i = end;
                continue;
            }
            out.extend_from_slice(bytes.get(start..end).unwrap_or_default());
            i = end;
            continue;
        }
        if bytes.get(i).is_some_and(|byte| byte.is_ascii_digit()) && boundary(i) {
            let start = i;
            // A digit-led token can still be a UUID, email or long blob;
            // check the whole token before the digit-run rule below.
            let mut end = i;
            while end < bytes.len()
                && (bytes
                    .get(end)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric())
                    || matches!(
                        bytes.get(end),
                        Some(b'_' | b'.' | b'-' | b'%' | b'+' | b'@')
                    ))
            {
                end += 1;
            }
            let token = text.get(start..end).unwrap_or_default();
            let uuid = token.len() == 36
                && token.bytes().enumerate().all(|(n, b)| {
                    if matches!(n, 8 | 13 | 18 | 23) {
                        b == b'-'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                });
            // Same handle rule as the letter-led branch: no dot required, so a
            // digit-led UPI handle (`12345@okaxis`) goes too, while a short
            // host (`123@2x`) stays.
            let email = token.split_once('@').is_some_and(|(local, host)| {
                let host = host.trim_end_matches(['.', '-']);
                !local.is_empty()
                    && host.len() >= 3
                    && host
                        .as_bytes()
                        .first()
                        .is_some_and(|byte| byte.is_ascii_alphabetic())
            });
            let long_hex = token.len() >= 32 && token.bytes().all(|b| b.is_ascii_hexdigit());
            // A digit-led blob is the same credential as a letter-led one;
            // without this the digit run alone was judged and the rest rode
            // through as an ordinary identifier.
            let long_mixed = token.len() >= 40
                && token.bytes().any(|b| b.is_ascii_digit())
                && token.bytes().any(|b| b.is_ascii_uppercase())
                && token.bytes().any(|b| b.is_ascii_lowercase());
            if uuid || email || long_hex || long_mixed {
                out.extend_from_slice(REDACTED.as_bytes());
                changed = true;
                i = end;
                continue;
            }
            // A digit-led encrypted segment heading a relative path
            // (`12ab/home` as a value, `123abc/home` anywhere): the
            // digit-run rule below would judge only its digits and let
            // the rest ride through. An all-digit head is a date or
            // fraction and stays.
            if bytes.get(end) == Some(&b'/')
                && token.bytes().any(|byte| byte.is_ascii_alphabetic())
                && (value_position(text, start)
                    || secret_url_segment(token)
                    || enc_shaped_segment(token))
            {
                out.extend_from_slice(REDACTED.as_bytes());
                changed = true;
                // Keep the route after it, drop its query/fragment
                // whole (`12ab/home?next=…`), as above.
                let mut path_end = end;
                while path_end < bytes.len()
                    && (bytes
                        .get(path_end)
                        .is_some_and(|byte| byte.is_ascii_alphanumeric())
                        || matches!(
                            bytes.get(path_end),
                            Some(
                                b'/' | b'.' | b'_' | b'-' | b'~' | b'%' | b'+' | b'=' | b'@' | b':'
                            )
                        ))
                {
                    path_end += 1;
                }
                if matches!(bytes.get(path_end), Some(b'?' | b'#')) {
                    let route = text.get(end..path_end).unwrap_or_default();
                    out.extend_from_slice(
                        scrub_relative_path_token(route, false)
                            .as_deref()
                            .unwrap_or(route)
                            .as_bytes(),
                    );
                    i = query_fragment_end(bytes, path_end);
                } else {
                    i = end;
                }
                continue;
            }
            while i < bytes.len() && bytes.get(i).is_some_and(|byte| byte.is_ascii_digit()) {
                i += 1;
            }
            let run = i - start;
            // Grouped digits: Aadhaar 4-4-4, a card 4-4-4-4, a phone
            // 5-5 — but also 3-3-4, 0-prefixed 6-5, a landline 3-8, and
            // any of them with doubled spaces or tabs between groups
            // (`1234  1234  1234` is the same Aadhaar). The old exact
            // 4/5-group shapes leaked every other grouping whole, so
            // the rule is the digit total: groups joined by a run
            // of space/tab/hyphen/dot carrying 10+ digits are one
            // number. A date (8 digits) and ordinary counts stay; a
            // date-plus-time or a long count list goes, the cheap side.
            let grouped_end = {
                let mut end = i;
                let mut digits = run;
                let mut groups = 1_usize;
                loop {
                    let mut sep_end = end;
                    while sep_end < bytes.len()
                        && matches!(bytes.get(sep_end), Some(b' ' | b'\t' | b'-' | b'.'))
                    {
                        sep_end += 1;
                    }
                    if sep_end == end
                        || sep_end >= bytes.len()
                        || !bytes.get(sep_end).is_some_and(|byte| byte.is_ascii_digit())
                    {
                        break;
                    }
                    end = sep_end;
                    while end < bytes.len()
                        && bytes.get(end).is_some_and(|byte| byte.is_ascii_digit())
                    {
                        end += 1;
                        digits += 1;
                    }
                    groups += 1;
                }
                (groups > 1 && digits >= 10).then_some(end)
            };
            if let Some(end) = grouped_end {
                out.extend_from_slice(REDACTED.as_bytes());
                changed = true;
                i = end;
                continue;
            }
            // 10+ digits: phone, Aadhaar, card, account, IMEI. A 13-digit
            // epoch-ms in prose goes too — the line's own `t` carries time.
            if run >= 10 {
                out.extend_from_slice(REDACTED.as_bytes());
                changed = true;
                continue;
            }
            out.extend_from_slice(bytes.get(start..i).unwrap_or_default());
            continue;
        }
        out.extend(bytes.get(i).copied());
        i += 1;
    }
    if changed {
        Cow::Owned(String::from_utf8_lossy(&out).into_owned())
    } else {
        Cow::Borrowed(text)
    }
}

struct Fields<'a>(&'a mut Map<String, Value>);

impl Visit for Fields<'_> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.insert_text(field, &format!("{value:?}"));
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        self.insert_text(field, value);
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.insert(field, value.into());
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.insert(field, value.into());
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.insert(field, value.into());
    }
}

impl Fields<'_> {
    /// A text value, unless its name says it may be a secret.
    fn insert_text(&mut self, field: &Field, value: &str) {
        let value = if secret_name(field.name()) {
            REDACTED
        } else {
            value
        };
        self.insert(field, value.into());
    }

    fn insert(&mut self, field: &Field, value: Value) {
        // tracing-log's own fields (log.target, log.file, ...).
        if !field.name().starts_with("log.") {
            self.0.insert(field.name().to_string(), value);
        }
    }
}

fn level_name(level: &Level) -> &'static str {
    match *level {
        Level::TRACE => "trace",
        Level::DEBUG => "debug",
        Level::INFO => "info",
        Level::WARN => "warn",
        Level::ERROR => "error",
    }
}

/// Builds every line from `tracing` events and span closes and forwards to a [`LogSink`].
struct Pipeline {
    sink: Arc<dyn LogSink>,
}

impl Pipeline {
    fn new(sink: Arc<dyn LogSink>) -> Self {
        Self { sink }
    }
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Pipeline {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut fields = Map::new();
        attrs.record(&mut Fields(&mut fields));
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(SpanData {
                fields,
                started: Instant::now(),
            });
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(id) else { return };
        if let Some(data) = span.extensions_mut().get_mut::<SpanData>() {
            values.record(&mut Fields(&mut data.fields));
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let normalized = event.normalized_metadata();
        let meta = normalized.as_ref().unwrap_or_else(|| event.metadata());
        let mut line = Map::new();
        for span in ctx
            .event_scope(event)
            .into_iter()
            .flat_map(|scope| scope.from_root())
        {
            if let Some(data) = span.extensions().get::<SpanData>() {
                for (key, value) in &data.fields {
                    // A span's outcome/error belong to its close line only.
                    if key != "outcome" && key != "error" {
                        line.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        let span_src = line.remove("src");
        let mut fields = Map::new();
        event.record(&mut Fields(&mut fields));
        let msg = fields.remove("message").map_or_default(into_plain);
        // Our own events take the call's src; page-client's keep their target.
        let src = match (fields.remove("src"), span_src) {
            (Some(src), _) => into_plain(src),
            (None, Some(src))
                if meta.target().starts_with("mmate_core")
                    || meta.target().starts_with("mmate_ffi") =>
            {
                into_plain(src)
            }
            _ => meta.target().to_string(),
        };
        line.extend(fields);
        emit(
            self.sink.as_ref(),
            level_name(meta.level()),
            &src,
            &msg,
            line,
        );
    }

    fn on_close(&self, id: Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(&id) else { return };
        let Some(SpanData {
            mut fields,
            started,
        }) = span.extensions_mut().remove::<SpanData>()
        else {
            return;
        };
        if !fields.contains_key("regno")
            && let Some(regno) = span
                .parent()
                .into_iter()
                .flat_map(|parent| parent.scope())
                .find_map(|ancestor| {
                    ancestor
                        .extensions()
                        .get::<SpanData>()
                        .and_then(|data| data.fields.get("regno").cloned())
                })
        {
            fields.insert("regno".into(), regno);
        }
        let src = fields
            .remove("src")
            .map_or_else(|| span.name().to_string(), into_plain);
        let failed = fields.get("outcome").is_some_and(|outcome| outcome != "ok");
        fields.insert("ms".into(), (started.elapsed().as_millis() as u64).into());
        emit(
            self.sink.as_ref(),
            if failed { "warn" } else { "info" },
            &src,
            "done",
            fields,
        );
    }

    fn on_enter(&self, id: &Id, ctx: Context<'_, S>) {
        let Some(span) = ctx.span(id) else { return };
        let name = {
            let ext = span.extensions();
            match ext
                .get::<SpanData>()
                .and_then(|data| data.fields.get("src"))
            {
                Some(Value::String(name)) if !name.is_empty() => name.clone(),
                Some(Value::String(_)) | None => span.name().to_string(),
                Some(other) => plain(other),
            }
        };
        // The trace name reaches the platform sink like a log line's `src`:
        // scrub and cap it the same way instead of handing it over raw
        // (and the extensions guard is dropped before the sink call).
        let name = cap_log_text(&scrub_text(&name)).into_owned();
        sink_call(|| self.sink.trace_begin(&name));
    }

    fn on_exit(&self, _id: &Id, _ctx: Context<'_, S>) {
        sink_call(|| self.sink.trace_end());
    }
}

#[cfg(test)]
mod tests;
