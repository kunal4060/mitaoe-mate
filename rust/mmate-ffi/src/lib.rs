//! Thin BoltFFI shell over `mmate-core` and `mmate-domain`.

// Deep async boltffi::export futures nest deeper than the default 128 when the
// compiler proves them Send.
#![recursion_limit = "256"]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::panic
    )
)]

mod account;
mod android_log;
mod host;
mod login;
mod pages;
mod remote;
mod tools;

use std::collections::HashMap;
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use futures::FutureExt;

use mmate_domain::dev::PlatformConfig;
use mmate_domain::policy::inspector_runs::{
    FlowDetail, FlowFilter, FlowList, LineSource, LogLevel, Run, SLOW_MS,
};
use mmate_domain::policy::page_state::PageId;
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::settings_rows::rows::SwitchKey;
use mmate_domain::policy::settings_rows::{SettingChange, Settings};
use mmate_domain::shell::OtpEntryView;

pub use host::{
    AppEvents, BiometricProgress, CookiePort, LiveListener, NetPort, OtpEntryListener,
    PageListener, SecretPort, ShellListener, SystemPort,
};
pub use login::{
    ErpLoginFlow, LoginCaptchaOutcome, LoginChallengeView, LoginFailureKind, LoginFetch,
    LoginManualReason, LoginSubmitOutcome,
};
pub use pages::{ChangesAction, OutingAction};
pub use remote::{BackupAction, ForwardingAction};
#[cfg(feature = "remote-server")]
pub use remote::{KeyAction, ServerAction};
pub use tools::{
    DevAction, DevOutcome, DocAction, DownloadAction, activity_save, attendance_threshold,
    biometric_backoff_secs, default_server, erp_intermediate_ca, gmail_parse_client, log_event,
    obs_init, otp_clipboard_candidate, otp_code_is_valid, otp_code_max_len, otp_lifetime_secs,
    pair_code,
};

boltffi::scaffolding!();

/// Panic payloads are diagnostics, not data: cap them before they are cloned
/// into the log line and the `CoreError` handed back to Kotlin, and flatten
/// control characters so a payload cannot forge extra logcat lines or carry
/// a multi-megabyte string across the boundary. (The obs pipeline scrubs
/// secrets from the logged copy; the returned reason gets this bound.)
const PANIC_REASON_MAX_CHARS: usize = 256;

fn sanitize_panic_reason(raw: &str) -> String {
    // Bidi overrides/isolates and other format chars are not `is_control`,
    // but they reorder or hide text in logcat and in the Kotlin error, so
    // they can forge a line just as a newline can; flatten them too.
    fn is_format(c: char) -> bool {
        matches!(
            c,
            '\u{00ad}'
                | '\u{034f}'
                | '\u{061c}'
                // Khmer inherent vowels: invisible marks.
                | '\u{17b4}'..='\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}'
                // Line/paragraph separators: not `is_control` (not Cc),
                // but log viewers break lines on them just like `\n`.
                | '\u{2028}'..='\u{2029}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206f}'
                // Variation selectors: invisible, hide/reorder glyphs.
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{fff0}'..='\u{fffb}'
                | '\u{e0100}'..='\u{e01ef}'
                // Shorthand and musical format controls (Cf, like the
                // bidi controls above, but outside the BMP ranges).
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d182}'
                // Tag characters: fully invisible, can hide a second
                // message inside the visible one.
                | '\u{e0001}'
                | '\u{e0020}'..='\u{e007f}'
        )
    }
    let cleaned: String = raw
        .chars()
        .take(PANIC_REASON_MAX_CHARS)
        .map(|c| {
            if c.is_control() || is_format(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    if cleaned.trim().is_empty() {
        "panic across FFI".to_owned()
    } else {
        cleaned
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        sanitize_panic_reason(s)
    } else if let Some(s) = payload.downcast_ref::<String>() {
        sanitize_panic_reason(s)
    } else {
        "panic across FFI".to_owned()
    }
}

/// A directory argument the core may write under: it must be the absolute
/// platform files/cache dir the caller resolved. Blank means the caller
/// never resolved it, and joining file names onto a blank or relative dir
/// would silently write relative to the process working directory (and,
/// for `obs_init`, latch the log file there for the process life); a
/// `..`/`.` component or an embedded control character is the same class
/// of caller bug. Mirrors the Kotlin `Settings` files-dir predicate, so
/// the bindings refuse what the shell already refuses. Every real caller
/// passes an absolute path (Android `filesDir`/`cacheDir`, iOS Documents/
/// Caches), so nothing legit is refused.
pub(crate) fn dir_is_usable(dir: &str) -> bool {
    dir.len() > 1
        && dir.starts_with('/')
        && !dir.starts_with("//")
        && !dir.chars().any(char::is_control)
        && !dir.split('/').any(|part| part == "." || part == "..")
}

pub(crate) fn log_async_panic(reason: &str) {
    android_log::ensure_sink();
    let mut fields = HashMap::new();
    fields.insert("reason".to_owned(), reason.to_owned());
    mmate_core::obs::log_event(
        "error".to_owned(),
        "mmate-ffi".to_owned(),
        None,
        "async FFI export panicked".to_owned(),
        fields,
    );
}

pub(crate) async fn catch_async_result_with<T, E, F>(
    fut: F,
    on_panic: impl FnOnce(String) -> E,
) -> Result<T, E>
where
    F: Future<Output = Result<T, E>>,
{
    match AssertUnwindSafe(fut).catch_unwind().await {
        Ok(result) => result,
        Err(payload) => {
            let reason = panic_message(payload);
            log_async_panic(&reason);
            Err(on_panic(reason))
        }
    }
}

pub(crate) async fn catch_async_result<T, F>(fut: F) -> Result<T, CoreError>
where
    F: Future<Output = Result<T, CoreError>>,
{
    catch_async_result_with(fut, |reason| CoreError::Other { reason }).await
}

pub(crate) async fn catch_async_unit<F>(fut: F)
where
    F: Future<Output = ()>,
{
    if let Err(payload) = AssertUnwindSafe(fut).catch_unwind().await {
        let reason = panic_message(payload);
        log_async_panic(&reason);
    }
}

pub(crate) async fn catch_async_default<T, F>(fut: F) -> T
where
    T: Default,
    F: Future<Output = T>,
{
    match AssertUnwindSafe(fut).catch_unwind().await {
        Ok(value) => value,
        Err(payload) => {
            let reason = panic_message(payload);
            log_async_panic(&reason);
            T::default()
        }
    }
}

pub(crate) async fn catch_async_or<T, F>(fut: F, fallback: impl FnOnce(String) -> T) -> T
where
    F: Future<Output = T>,
{
    match AssertUnwindSafe(fut).catch_unwind().await {
        Ok(value) => value,
        Err(payload) => {
            let reason = panic_message(payload);
            log_async_panic(&reason);
            fallback(reason)
        }
    }
}

/// Whether the running app said it is a debuggable build, recorded by
/// [`Core::new`] from `PlatformConfig.dev.debuggable` (Kotlin derives it from
/// `ApplicationInfo.FLAG_DEBUGGABLE`; iOS from its debug flag). The core
/// re-checks the same flag on every `dev_*` entry point
/// (`dev::require_debuggable` in mmate-core); this copy gates the dev-only
/// exports that have no core counterpart — the config preview, the
/// Inspector's flow reads, and enabling developer settings — so the bindings
/// surface itself fails closed in release instead of trusting the Kotlin
/// `DeveloperGate` alone. One `Core` per process in production, and the
/// latch only ever closes: once any successfully started core said
/// non-debuggable, a later `Core::new` claiming debuggable cannot reopen
/// the gate for the process (mixed flags mean a caller bug or spoof, and
/// the safe reading wins). Defaults to closed before any `Core` exists.
/// States: 0 = no core yet, 1 = debuggable, 2 = non-debuggable; `fetch_max`
/// makes 2 dominate 1 dominate 0 without a lock.
static DEBUGGABLE_STATE: AtomicU8 = AtomicU8::new(0);

#[cfg(test)]
fn debuggable_state_after(current: u8, debuggable: bool) -> u8 {
    current.max(if debuggable { 1 } else { 2 })
}

fn record_debuggable(debuggable: bool) {
    DEBUGGABLE_STATE.fetch_max(if debuggable { 1 } else { 2 }, Ordering::AcqRel);
}

pub(crate) fn debuggable() -> bool {
    DEBUGGABLE_STATE.load(Ordering::Acquire) == 1
}

/// The bindings-side gate, with the core gate's exact refusal message.
pub(crate) fn require_debuggable() -> Result<(), CoreError> {
    if debuggable() {
        Ok(())
    } else {
        Err(CoreError::Other {
            reason: "Developer tools are only available in debuggable builds.".to_string(),
        })
    }
}

/// A non-debuggable build gets the fresh-install developer defaults, whatever
/// the host handed over: a persisted tunable or the `debug.*` clock-shift
/// property from a debug install must not steer a release core (session
/// reuse, request timeout, shifted clock). Defaults match the tunable specs
/// (`SessionReuse` 0 = any age, `ErpTimeout` 30 s).
fn sanitize_dev_config(config: &mut PlatformConfig) {
    if !config.dev.debuggable {
        config.dev.session_reuse_minutes = 0;
        config.dev.request_timeout_s = 30;
        config.dev.clock_shift_min = 0;
    }
}

/// Developer-only settings a release caller must not switch on through the
/// bindings: the persisted developer unlock, Inspect Traffic (system proxy +
/// user CAs from the next launch), and tuned developer numbers. Switching
/// any of them off, and resetting a tunable, stays allowed in every build —
/// the release Developer screen clears a persisted unlock exactly that way.
/// `HttpEngine` is not gated: it is a transport choice the release build
/// already honours when persisted, not a trust downgrade.
fn dev_change_blocked(change: &SettingChange, debuggable: bool) -> bool {
    !debuggable
        && matches!(
            change,
            SettingChange::DeveloperEnabled { value: true }
                | SettingChange::InspectTraffic { value: true }
                | SettingChange::Switch {
                    key: SwitchKey::InspectTraffic,
                    value: true,
                }
                | SettingChange::Tunable { value: Some(_), .. }
        )
}

#[boltffi::export]
pub struct Core(pub(crate) Arc<mmate_core::Core>);

#[boltffi::export]
pub struct SettingsStore(Arc<mmate_core::SettingsStore>);

#[boltffi::export]
pub struct ShellWatch(Arc<mmate_core::ShellWatch>);

#[boltffi::export]
pub struct PageWatch(Arc<mmate_core::PageWatch>);

#[boltffi::export]
pub struct LiveWatch(pub(crate) Arc<mmate_core::LiveWatch>);

#[boltffi::export]
pub struct LogView(Arc<mmate_core::LogView>);

#[boltffi::export]
pub struct OtpEntry(Arc<mmate_core::OtpEntry>);

#[boltffi::export]
impl Core {
    #[expect(
        clippy::too_many_arguments,
        reason = "flat constructor avoids callback-bearing structs across FFI"
    )]
    pub fn new(
        flow: String,
        data_dir: String,
        cache_dir: String,
        mut config: PlatformConfig,
        net: Arc<dyn NetPort>,
        cookies: Arc<dyn CookiePort>,
        secrets: Arc<dyn SecretPort>,
        system: Arc<dyn SystemPort>,
    ) -> Result<Self, CoreError> {
        if !dir_is_usable(&data_dir) || !dir_is_usable(&cache_dir) {
            return Err(CoreError::Other {
                reason: "Core::new requires absolute data_dir and cache_dir".to_string(),
            });
        }
        android_log::ensure_sink();
        sanitize_dev_config(&mut config);
        let debuggable = config.dev.debuggable;
        // The login exports ride the same host transport; recorded
        // only for a core that actually starts (below, like the
        // debuggable latch), so a failed boot cannot leave the
        // login client pointed at a dead port.
        let login_net = net.clone();
        let core = mmate_core::Core::new(
            flow,
            data_dir,
            cache_dir,
            config,
            host::net_port(net),
            host::cookie_port(cookies),
            host::secret_port(secrets),
            host::system_port(system),
        )?;
        // Only a core that actually started may open the bindings-side gate,
        // and only if no earlier core already closed it (see the latch).
        record_debuggable(debuggable);
        login::record_net_port(login_net);
        Ok(Self(core))
    }

    /// The manual-captcha ERP login flow (see `login.rs`): wiring
    /// for the Kotlin `LoginFlowGateway`, unreachable while the
    /// Kotlin real-login gate is closed. `None` only before any
    /// `Core` has started, which cannot happen through this handle.
    pub fn login_flow(&self) -> Option<ErpLoginFlow> {
        ErpLoginFlow::shared()
    }

    pub fn set_events(&self, events: Arc<dyn AppEvents>) {
        self.0.set_events(host::app_events(events));
    }

    pub fn app_shown(&self, flow: String, shown: bool) {
        self.0.app_shown(flow, shown);
    }

    pub fn resumes(&self) -> u32 {
        self.0.resumes()
    }

    pub fn watch_shell(&self, listener: Arc<dyn ShellListener>) -> ShellWatch {
        ShellWatch(self.0.watch_shell(host::shell_listener(listener)))
    }

    pub fn page_watch(
        &self,
        flow: String,
        page: PageId,
        item: String,
        listener: Arc<dyn PageListener>,
    ) -> PageWatch {
        PageWatch(
            self.0
                .clone()
                .page_watch(flow, page, item, host::page_listener(listener)),
        )
    }

    pub fn ws_on_open(&self, id: u64) {
        debug_assert!(id > 0, "ws_on_open handle id must be > 0");
        self.0.ws_on_open(id);
    }

    pub fn ws_on_text(&self, id: u64, text: String) {
        debug_assert!(id > 0, "ws_on_text handle id must be > 0");
        self.0.ws_on_text(id, text);
    }

    pub fn ws_on_closed(&self, id: u64, reason: String) {
        debug_assert!(id > 0, "ws_on_closed handle id must be > 0");
        self.0.ws_on_closed(id, reason);
    }

    pub fn trim_memory(&self) {
        self.0.trim_memory();
    }
}

#[boltffi::export]
impl SettingsStore {
    pub fn open(dir: String) -> Self {
        // Infallible export, so a blank dir cannot be refused like
        // `Core::new` refuses it: fail fast instead of silently reading
        // and writing `settings.json` relative to the working directory
        // in release (whitespace-only was not even debug-asserted).
        assert!(
            dir_is_usable(&dir),
            "SettingsStore::open requires an absolute dir"
        );
        Self(mmate_core::SettingsStore::open(dir))
    }

    pub fn get(&self) -> Settings {
        self.0.get()
    }

    /// `None` when the change did not land — refused below, or persisting
    /// failed (`set_checked`) — so the shell's `apply` cannot report a
    /// refused or unsaved write as landed. `Some` carries the snapshot
    /// after the write, a no-op write included.
    pub fn set(&self, change: SettingChange) -> Option<Settings> {
        if dev_change_blocked(&change, debuggable()) {
            return None;
        }
        self.0.set_checked(change)
    }
}

#[boltffi::export]
impl ShellWatch {
    pub fn stop(&self) {
        self.0.stop();
    }
}

#[boltffi::export]
impl PageWatch {
    pub async fn refresh(
        &self,
        flow: String,
        trigger: String,
        user: bool,
    ) -> Result<(), CoreError> {
        catch_async_result(self.0.clone().refresh(flow, trigger, user)).await
    }

    pub fn reload_cache(&self, flow: String) {
        self.0.reload_cache(flow);
    }

    pub fn shown(&self, on: bool) {
        self.0.shown(on);
    }

    pub fn stop(&self) {
        self.0.stop();
    }

    pub fn key(&self) -> String {
        self.0.key()
    }
}

#[boltffi::export]
impl LiveWatch {
    pub fn stop(&self) {
        self.0.stop();
    }
}

#[boltffi::export]
impl LogView {
    pub fn new(cache_dir: String, max: u32) -> Self {
        // As `SettingsStore::open`: fail fast on a blank dir rather than
        // reading `logs/app.jsonl` relative to the working directory.
        assert!(
            dir_is_usable(&cache_dir),
            "LogView::new requires an absolute cache_dir"
        );
        Self(mmate_core::LogView::new(cache_dir, max))
    }

    pub fn poll(&self) -> bool {
        self.0.poll()
    }

    /// Inspector only, debuggable-only: raw flow lines are an exfiltration
    /// surface in release. `runs` below stays open — it backs the
    /// user-facing Activity sheet.
    pub fn flows(&self, min: LogLevel, text: String, filter: FlowFilter, since: i64) -> FlowList {
        if !debuggable() {
            return FlowList {
                flows: Vec::new(),
                total: 0,
                failed: 0,
                running: 0,
                slow: 0,
                slow_ms: SLOW_MS,
            };
        }
        self.0.flows(min, text, filter, since)
    }

    pub fn flow(
        &self,
        id: String,
        min: LogLevel,
        text: String,
        source: LineSource,
        since: i64,
    ) -> Option<FlowDetail> {
        if !debuggable() {
            return None;
        }
        self.0.flow(id, min, text, source, since)
    }

    pub fn runs(&self, since: i64, otp_pending: bool, older: bool) -> Vec<Run> {
        self.0.runs(since, otp_pending, older)
    }
}

#[boltffi::export]
impl OtpEntry {
    pub fn new(message: String, issued_at: u64, listener: Arc<dyn OtpEntryListener>) -> Self {
        Self(mmate_core::OtpEntry::new(
            message,
            issued_at,
            host::otp_entry_listener(listener),
        ))
    }

    pub fn view(&self) -> OtpEntryView {
        self.0.view()
    }

    pub fn start(&self, core: &Core, flow: String) {
        self.0.clone().start(core.0.clone(), flow);
    }

    pub fn stop(&self) {
        self.0.stop();
    }

    pub async fn submit(&self, core: &Core, flow: String, code: String) -> Result<bool, CoreError> {
        catch_async_result(self.0.submit(core.0.clone(), flow, code)).await
    }

    pub async fn resend(&self, core: &Core, flow: String) -> bool {
        catch_async_default(self.0.resend(core.0.clone(), flow)).await
    }

    pub fn autofill(&self, core: &Core, src: String) {
        self.0.clone().autofill(core.0.clone(), src);
    }

    pub fn reissued(&self, issued_at: u64) {
        self.0.reissued(issued_at);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        debuggable_state_after, dev_change_blocked, dir_is_usable, sanitize_dev_config,
        sanitize_panic_reason,
    };
    use mmate_domain::dev::PlatformConfig;
    use mmate_domain::policy::settings_rows::rows::SwitchKey;
    use mmate_domain::policy::settings_rows::{SettingChange, TunableKey};

    #[test]
    fn release_config_gets_fresh_install_dev_defaults() {
        let mut config = PlatformConfig::default();
        config.dev.session_reuse_minutes = 10_080;
        config.dev.request_timeout_s = 180;
        config.dev.clock_shift_min = -540;
        sanitize_dev_config(&mut config);
        assert_eq!(config.dev.session_reuse_minutes, 0);
        assert_eq!(config.dev.request_timeout_s, 30);
        assert_eq!(config.dev.clock_shift_min, 0);
    }

    #[test]
    fn debuggable_config_is_left_alone() {
        let mut config = PlatformConfig::default();
        config.dev.debuggable = true;
        config.dev.session_reuse_minutes = 60;
        config.dev.request_timeout_s = 5;
        config.dev.clock_shift_min = -540;
        sanitize_dev_config(&mut config);
        assert_eq!(config.dev.session_reuse_minutes, 60);
        assert_eq!(config.dev.request_timeout_s, 5);
        assert_eq!(config.dev.clock_shift_min, -540);
    }

    #[test]
    fn release_cannot_enable_developer_settings() {
        for change in [
            SettingChange::DeveloperEnabled { value: true },
            SettingChange::InspectTraffic { value: true },
            SettingChange::Switch {
                key: SwitchKey::InspectTraffic,
                value: true,
            },
            SettingChange::Tunable {
                key: TunableKey::FetchLanes,
                value: Some(40),
            },
        ] {
            assert!(dev_change_blocked(&change, false), "{change:?}");
            assert!(!dev_change_blocked(&change, true), "{change:?}");
        }
    }

    #[test]
    fn release_can_still_turn_developer_settings_off() {
        for change in [
            SettingChange::DeveloperEnabled { value: false },
            SettingChange::InspectTraffic { value: false },
            SettingChange::Switch {
                key: SwitchKey::InspectTraffic,
                value: false,
            },
            SettingChange::Tunable {
                key: TunableKey::FetchLanes,
                value: None,
            },
            SettingChange::HttpEngine { value: true },
        ] {
            assert!(!dev_change_blocked(&change, false), "{change:?}");
        }
    }

    #[test]
    fn panic_reason_is_capped_and_flattened() {
        let long = "x".repeat(10_000);
        assert_eq!(sanitize_panic_reason(&long).chars().count(), 256);
        assert_eq!(
            sanitize_panic_reason("boom\nforged log line\r\t"),
            "boom forged log line  "
        );
        // Bidi override / zero-width format chars flatten like controls.
        assert_eq!(
            sanitize_panic_reason("boom\u{202e}desrever\u{200b}line"),
            "boom desrever line"
        );
        // Invisible tag characters flatten too.
        assert_eq!(sanitize_panic_reason("boom\u{e0041}line"), "boom line");
        // Line/paragraph separators and variation selectors flatten too:
        // neither is `is_control`, both forge or hide log text.
        assert_eq!(
            sanitize_panic_reason("boom\u{2028}forged\u{2029}line\u{fe0f}"),
            "boom forged line "
        );
        // Invisible marks and non-BMP format controls flatten too.
        assert_eq!(
            sanitize_panic_reason("boom\u{17b4}\u{180f}\u{1bca0}\u{1d173}line"),
            "boom    line"
        );
        assert_eq!(sanitize_panic_reason(""), "panic across FFI");
        assert_eq!(sanitize_panic_reason(" \n "), "panic across FFI");
    }

    #[test]
    fn debuggable_latch_only_closes() {
        // Unset: the first core decides.
        assert_eq!(debuggable_state_after(0, true), 1);
        assert_eq!(debuggable_state_after(0, false), 2);
        // A later debuggable claim cannot reopen a closed gate.
        assert_eq!(debuggable_state_after(2, true), 2);
        // A later non-debuggable core closes an open gate.
        assert_eq!(debuggable_state_after(1, false), 2);
        assert_eq!(debuggable_state_after(1, true), 1);
    }

    #[test]
    fn blank_and_relative_dirs_are_not_usable() {
        assert!(!dir_is_usable(""));
        assert!(!dir_is_usable("  "));
        assert!(!dir_is_usable("/"));
        assert!(!dir_is_usable("//data/user/0/app/files"));
        // Relative or traversing dirs write under the working directory or
        // outside the app sandbox, exactly what the blank check exists to
        // prevent; a control character can never be a real platform dir.
        assert!(!dir_is_usable("files"));
        assert!(!dir_is_usable("./files"));
        assert!(!dir_is_usable("../files"));
        assert!(!dir_is_usable("/data/../etc"));
        assert!(!dir_is_usable("/data/./files"));
        assert!(!dir_is_usable("/data/user/0/app/files\0"));
        assert!(!dir_is_usable("/data/user/0/app/files\n"));
        assert!(dir_is_usable("/data/user/0/app/files"));
        assert!(dir_is_usable(
            "/var/mobile/Containers/Data/Application/x/Documents"
        ));
        assert!(dir_is_usable("/data/user/0/app/cache/"));
    }
}
