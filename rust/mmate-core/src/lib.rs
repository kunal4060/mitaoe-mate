//! The app's core: one signed-in ERP client, its session and
//! a JSON cache in the app's data directory, and ready-to-draw records.
//!
//! # Lock Hierarchy
//!
//! Every `std::sync::Mutex` in this crate follows two hard rules and a strict nesting order:
//!
//! 1. **Never hold a `std::sync::Mutex` across a foreign/JNI callback** (`NetPort`, `CookiePort`,
//!    `SecretPort`, `SystemPort`, `AppEvents`, `ShellListener`, `PageListener`, `LiveListener`).
//!    Extract/clone what is needed under the lock, drop
//!    the guard, and then invoke the host call (wrapped in `catch_unwind` for listener callbacks).
//!    The one exception is the cookie store's dedicated gate (`store::cookies`), an `RwLock`
//!    held across `CookiePort` mutations so a clear/sign-out cannot interleave with an
//!    in-flight set and let it resurrect cookies; the platform ports never call back into it.
//! 2. **Never hold a hot state `Mutex` across blocking disk I/O (`write_atomic`/`fsync`)** when
//!    readers contend on the same state. File read-modify-writes serialize through dedicated file
//!    locks (`store::Locks` or `SettingsStore::write_lock`) so readers (`SettingsStore::get`,
//!    `PageWatch`, `ShellHub`) never stall on `fsync`.
//!
//! When locks must nest, acquire them strictly from outer to inner (never in reverse):
//!
//! 1. **Async serializers** (`Shared::session_turn`, `Shared::identity_turn`, `Shared::regno_ask`,
//!    `store::Locks::backup`, `Slot` `RwLock`) — may be held across `.await`; never acquired while holding a sync `Mutex`.
//!    `session_turn` serializes every async session transition (sign-in/out,
//!    Developer set-credentials/clear-session, entering demo
//!    preview) so cookie activation and slot install/uninstall never interleave with a
//!    sign-out's uninstall and cookie clear. The one synchronous transition,
//!    [`Core::current`]'s `Locked` → `In` restore, cannot wait on it (it runs under
//!    callers that already hold the turn, and under slot read locks): it instead
//!    captures `Shared::session_epoch` at install and activates cookies conditionally
//!    under the cookie gate (see [`Core::current`]).
//! 2. **Session slot** (`Core::slot`) — dropped before calling `account_changed()`
//!    or `identity_may_have_changed()`.
//! 3. **File locks** (`store::Locks`: `account` → `forwarding` → `erp_cache`; `changes`;
//!    `device`; `demo`; `regno`; `access`; `config`; `forwarding_leave`;
//!    `SettingsStore::write_lock`; `Shared::consent_write`; `Shared::docs_write`) — `account`
//!    may nest `forwarding` (`Core::forget_held`), which may nest `erp_cache` (ERP cache
//!    teardown); `SettingsStore::write_lock` may nest `SettingsStore::state`;
//!    `consent_write` may nest `Shared::consent`; `docs_write` may nest `Shared::docs`; `config`
//!    may nest `Shared::client_config`.
//! 4. **Cookie stores** (the shared store's gate → `store::cookies::Shared::active` →
//!    `SessionCookies`) — `active` and the session lock are never held across `CookiePort`
//!    JNI calls; only the gate is (see rule 1), and a mutation never holds the session
//!    lock while acquiring the gate.
//! 5. **Subsystem state locks** (`Shared::backend`, `Shared::route`, `Shared::consent`,
//!    `Shared::erp_gate` (its seal/open Keystore calls run outside it),
//!    `Shared::handover`, `Shared::docs`, `Shared::backup`,
//!    `Shared::client_config` (may nest `ShellHub` so its pushes stay in order), `Core::phase`,
//!    `SettingsStore::state`, `sync::watch::PageWatch::state`, `sync::flight::Inner::state`,
//!    `sync::activity::Activity::state`, `host::WsHub::listeners`) — independent siblings; never
//!    acquire two subsystem locks at once.
//! 6. **Leaf locks** (`ShellHub`, `ShellWatch`'s gate, `store::decoded::Decoded`, `obs::LOG`,
//!    `obs::REGNO`, `events::Shown`, `events::unattended`, `events::resumed`,
//!    `sync::Schedule::fetched`) — never acquire any other lock, never perform blocking I/O
//!    (except `obs::LOG`), and never call out over JNI. `ShellWatch::stop` waits on the gate's
//!    condvar (releasing it) for a push in flight, then takes the watch's task handle.

// Deep async futures (fetch_pages through traced and with_flow) nest
// deeper than the default 128 when the compiler proves them Send.
#![forbid(unsafe_code)]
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
#![cfg_attr(
    test,
    allow(
        clippy::let_underscore_must_use,
        reason = "test setup and cleanup ignore results on purpose"
    )
)]

#[macro_use]
mod macros;

mod assistant;
mod demo;
mod dev;
mod device;
mod docs;
pub mod erp_bridge;
mod erp_recent;
mod events;
mod guides;
mod host;
mod inspector;
mod now;
pub mod obs;
mod pages;
mod remote;
mod runtime;
mod semester_choice;
mod session;
mod settings;
mod shell;
mod store;
mod sync;
mod teardown;
#[cfg(test)]
mod test_edge;
#[cfg(test)]
mod test_erp;
mod transport;

#[cfg(test)]
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use erp_analytics::records::{Semester, Semesters};
use mmate_domain::client_config::page_scope;
use mmate_domain::foundations::secret::SecretString;
#[cfg(all(test, feature = "remote-server"))]
use mmate_domain::policy::page_state::PageId;
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::queue::RunKey;
use mmate_domain::policy::settings_rows::Settings;
use mmate_domain::policy::source_plan::SecondaryPolicy;
use page_client::inputs::{Password, Username};
use page_client::spec::{self, PageSpec, Query};
use page_client::sync::RwLock;
use page_client::types::{PersistedErpSession, SemesterData, SemesterInfo};
use page_client::{ErpError, PageClient};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tracing::field::Empty;
use tracing::{Instrument, Span, info, info_span, warn};

pub use events::{AppEvents, SecretBox, SecretError};
pub use host::{
    CookiePort, NetPort, PlatformCleanup, PlatformConfig, SecretOpen, SecretPort, SystemPort,
};
pub use inspector::LogView;
pub use inspector::history::activity_save;
pub use obs::log_event;
pub use remote::backend::{LiveListener, LiveWatch};
pub use remote::consent::{ConsentAnswer, ConsentAsk};
pub use remote::edge::default_server;
pub use remote::keys::pair_code;
pub use session::{LoginChallengeFetch, LoginChallengeView};
pub use settings::SettingsStore;
pub use shell::{ShellListener, ShellView, ShellWatch, shell_boot};
pub use store::account::{Opening, PasswordCipher, Sealing};
pub use sync::{PageListener, PageWatch};
pub use transport::erp_intermediate_ca;

const ACCOUNT: &str = "account.json";
const SESSION: &str = "session.json";
/// The login attempt gate's sealed secret (`erp_gate.sealed` in the data
/// folder, Keystore-sealed like `backup_session`). Deliberately
/// not one of [`STUDENT_FILES`]: signing out must not reset the
/// credential budget or a cooldown, in this process or the next.
const ERP_GATE_SECRET: &str = "erp_gate";
const SEMESTERS: &str = spec::SEMESTERS.file;
/// The semester the student picked; pages wait for it.
const SELECTED: &str = "semester.json";
/// Pages are cached per semester: `pages/<semester id>/<page>.json`.
const PAGES: &str = "pages";

/// A semester id that is exactly one plain folder name: no separators, no
/// `.`/`..`, no NUL. Ids are server-supplied and name cache folders on
/// every page read/write, so a traversal id (`../outside`) must never be
/// picked, selected or resolved — membership in the semester list alone
/// does not make it a safe path component.
pub(crate) fn plain_semester_id(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '/' | '\\'))
}

/// The semester-list id of a discovered current term: both ERP
/// labels escaped into one plain segment ([`plain_semester_id`]),
/// so a rollover to the same semester label in a new session is a
/// new id, never the old term's cache folder. Labels near the
/// [`erp_proto::term::TermKey`] length cap escape past 128 bytes;
/// those keep a readable prefix plus a hash of the whole pair, so
/// the id stays plain and distinct instead of failing the pick.
fn term_semester_id(term: &erp_proto::term::TermKey) -> String {
    let id = format!(
        "{}-{}",
        erp_proto::term::escape_cache_segment(term.session()),
        erp_proto::term::escape_cache_segment(term.semester())
    );
    if plain_semester_id(&id) {
        return id;
    }
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    term.session().hash(&mut hasher);
    term.semester().hash(&mut hasher);
    let prefix: String = id.chars().take(96).collect();
    format!("{prefix}-{:016x}", hasher.finish())
}
/// The semester list as stored: [`SemesterData`] plus the owner
/// stamp of the student it was fetched/discovered for
/// (`erp_bridge::cache_io::owner_stamp`, a username hash, never the
/// username). The extra field is additive — plain [`SemesterData`]
/// readers ignore it — so the list file stays readable by the
/// legacy/backup paths while a stamped list can no longer be
/// inherited by the next student on this phone when teardown
/// failed. Lists written before stamping carry no owner and read
/// as legacy (accepted once, re-stamped on the next write);
/// a stamp for anyone else reads as no list at all.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredSemesterList {
    semesters: Vec<SemesterInfo>,
    update_time: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
}

/// The signed-in student's own files, forgotten (with every cached page) on sign-out and when
/// another account signs in over the saved one.
const STUDENT_FILES: [&str; 10] = [
    SEMESTERS,
    SELECTED,
    remote::forwarding::FILE,
    remote::forwarding::PROGRESS_FILE,
    store::LEGACY_CHANGES_FILE,
    remote::consent::FILE,
    demo::FILE,
    erp_recent::FILE,
    remote::backup::FILE,
    // Legacy outing live-update standings (the outing pages are gone):
    // still forgotten with the student who left them.
    "live_outings.json",
];
const ATTENDANCE: &str = spec::ATTENDANCE.file;
const TIMETABLE: &str = spec::TIMETABLE.file;
const CALENDAR: &str = spec::ACADEMIC_CALENDAR.file;
/// One course's class-by-class history: `attendance_detail/<course key>.json`.
const ATTENDANCE_DETAIL: &str = spec::FULL_ATTENDANCE.file;

/// Saved sign-in; on disk its password is sealed and whether ERP rejected it is kept beside it
/// ([`store::account`]). In memory a rejected password is the session's
/// [`SessionPhase::PasswordRejected`].
#[derive(Clone)]
struct Account {
    username: String,
    /// Always there: a saved account without one (another phone's) is a
    /// [`store::account::Saved`], never an `Account`.
    password: SecretString,
    /// ERP's registration number, saved at the first sign-in (the college email ends with it).
    registration_number: Option<String>,
}

/// Lifecycle of an installed ERP session slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SessionPhase {
    /// Normal session (signed in or restored cookies ready to validate/relogin).
    Active,
    /// ERP rejected the saved password; no automatic sign-in is tried again (repeated failures
    /// can lock the ERP account) until the student signs in with a new one.
    PasswordRejected,
}

struct Session {
    /// Legacy page-fetch client. It is built WITHOUT credentials
    /// (`with_session`, never `with_credentials`): a real password must
    /// never enter the legacy client, whose login auto-solves captchas and
    /// replays credentials. Sign-in is [`Session::erp`]'s alone; this
    /// client only fetches pages on cookies a real sign-in established
    /// (until the fetch path moves to `erp-client` too).
    client: PageClient,
    /// The real MasterSoft ERP client (manual captcha, one-permit
    /// `AttemptGate`, host-pinned jar), for every non-demo account with a
    /// transport. None for the demo account (it never touches ERP) and on
    /// a host with no `NetPort` (tests that never sign in for real).
    erp: Option<erp_client::ErpClient<transport::ErpTransport>>,
    /// When ERP last accepted this session's sign-in (unix seconds), for
    /// `ensure_fresh_session`'s age check — the legacy client's
    /// `logged_in_at` is never set now that it holds no credentials.
    erp_signed_in_at: Option<u64>,
    /// The client's cookies: the shared store's (the web view's) once this session is installed.
    cookies: Arc<store::cookies::SessionCookies>,
    account: Account,
    /// Bumped on every sign-in, so concurrent fetches re-login once.
    logins: u64,
    phase: SessionPhase,
}

impl Session {
    /// A session for `account`: the legacy page client without credentials
    /// (see [`Session::client`]) and, for a real account, the MasterSoft
    /// `erp-client` on the phone's transport, pinned to
    /// `https://mitaoe.mastersofterp.in` by construction. The attempt gate
    /// a previous session left in `Shared` (sign-out harvests it), or the
    /// sealed copy a previous process left, is restored into the new
    /// client, so signing out and back in — or the process dying —
    /// never resets the credential budget or a cooldown.
    fn new(account: Account, shared: &Arc<Shared>) -> Result<Self, CoreError> {
        Self::build(account, shared, true)
    }

    /// [`Session::new`], optionally leaving `Shared`'s harvested gate where
    /// it is: [`Session::restart`] carries its own client (and gate) over,
    /// so building its replacement must not consume the slot's gate into a
    /// client that then drops.
    fn build(account: Account, shared: &Arc<Shared>, take_gate: bool) -> Result<Self, CoreError> {
        // Local shape check only; neither value is handed to the legacy
        // client (the password goes to `erp-client` at submit time, from
        // `account`, and nowhere else).
        let _username =
            Username::parse(&account.username).map_err(|_| CoreError::InvalidCredentials)?;
        let _password = Password::parse(account.password.expose())
            .map_err(|_| CoreError::InvalidCredentials)?;
        let clock = shared.runtime.erp_clock();
        let cookies = store::cookies::SessionCookies::new(clock.clone());
        let client = PageClient::builder()
            .config(dev::erp_config(shared))
            .transport(transport::current(shared)?)
            .cookie_store(cookies.clone())
            .clock(clock)
            .with_session(&page_client::SessionState {
                cookies: String::new(),
                csrf_token: None,
                registration_number: account.registration_number.clone(),
                otp_issued_at: None,
                logged_in_at: None,
            })?;
        let erp = if demo::is(&account) {
            None
        } else {
            transport::erp_transport(shared).map(|transport| {
                let config = erp_client::ErpClientConfig::default();
                match take_gate.then(|| shared.take_erp_gate()).flatten() {
                    Some(gate) => erp_client::ErpClient::restore(
                        transport,
                        config,
                        erp_proto::login_flow::LoginFlow::from_gate(gate),
                        erp_client::CookieJar::new(erp_proto::ERP_HOST),
                    ),
                    None => erp_client::ErpClient::new(transport, config),
                }
            })
        };
        Ok(Self {
            client,
            erp,
            erp_signed_in_at: None,
            cookies,
            account,
            logins: 0,
            phase: SessionPhase::Active,
        })
    }

    #[cfg(test)]
    pub(crate) fn for_test(client: PageClient, account: Account) -> Self {
        Self {
            client,
            erp: None,
            erp_signed_in_at: None,
            cookies: store::cookies::SessionCookies::new(Arc::new(page_client::SystemClock)),
            account,
            logins: 0,
            phase: SessionPhase::Active,
        }
    }

    /// The session as saved: `rejected` when ERP had rejected its password.
    fn rejected(mut self, rejected: bool) -> Self {
        if rejected {
            self.phase = SessionPhase::PasswordRejected;
        }
        self
    }

    pub(crate) fn is_password_rejected(&self) -> bool {
        matches!(self.phase, SessionPhase::PasswordRejected)
    }

    pub(crate) fn mark_signed_in(&mut self) {
        self.phase = SessionPhase::Active;
        self.logins = self.logins.saturating_add(1);
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "production sets the phase in submit_login_in_turn; only tests mark a session rejected directly"
        )
    )]
    pub(crate) fn mark_password_rejected(&mut self) {
        page_client::session::CookieStore::clear(self.cookies.as_ref());
        self.phase = SessionPhase::PasswordRejected;
    }

    /// Starts over on a fresh client with no cookies: no half-finished login, cookies
    /// or CSRF token. A rejected password stays rejected. The cookie place is
    /// preserved: a session that had the shared store activates its fresh (empty)
    /// cookies there (the store's go too), while one still on its own jar — a sign-in
    /// as another student, not yet saved — stays on its own jar, so
    /// restarting it never clears or replaces the saved
    /// student's shared cookies before the switch is saved. Activating is a session
    /// transition: callers hold `Shared::session_turn` (Developer
    /// clear-session), so a sign-out cannot uninstall and clear between this
    /// activation and the swap below and leave the fresh cookies active signed-out.
    /// The epoch bump also invalidates a synchronous [`Core::current`] restore still
    /// waiting to activate.
    fn restart(&mut self, shared: &Arc<Shared>) -> Result<(), CoreError> {
        let mut fresh = Self::build(self.account.clone(), shared, self.erp.is_none())?
            .rejected(self.is_password_rejected());
        shared.session_epoch.fetch_add(1, Ordering::Release);
        if self.cookies.is_shared() {
            fresh.cookies.activate(&shared.cookies, true);
        }
        self.client = fresh.client;
        self.cookies = fresh.cookies;
        self.phase = fresh.phase;
        self.erp_signed_in_at = None;
        // The ERP client carries over (its jar/menu/pending challenge
        // cleared locally): a restart must not reset the attempt gate's
        // budget or cooldown. The fresh session's client — built only to
        // prove the transport still constructs — drops; if this session
        // had none (demo, or no transport at build time), the fresh one
        // takes its place.
        match self.erp.take() {
            Some(mut erp) => {
                erp.sign_out_local();
                self.erp = Some(erp);
            }
            None => self.erp = fresh.erp.take(),
        }
        Ok(())
    }
}

type Slot = RwLock<Session>;

/// Who [`Core`] is signed in as. `username` is the session's account's (fixed for a slot but
/// for Developer's in-place change, [`Core::rename_student`]), so the [`AccountStatus`] names
/// the installed student without asking the session's lock.
enum Signed {
    Out,
    /// An account is saved but the Keystore didn't open its password when the core opened:
    /// [`Core::current`] opens it again, so a Keystore hiccup doesn't sign the student out.
    Locked {
        username: String,
    },
    In {
        slot: Arc<Slot>,
        username: String,
    },
}

/// The attempt gate's in-process slot beside its sealed copy
/// ([`ERP_GATE_SECRET`]): the gate a harvested client left for the next
/// session, and the bookkeeping that keeps the sealed copy a
/// once-per-process restore, never a second live gate.
#[derive(Default)]
struct ErpGateSlot {
    /// The harvested gate, serialised, for the next real session.
    saved: Option<String>,
    /// The sealed copy's one read is spent (taken, or superseded by a
    /// gate kept/persisted in this process).
    loaded: bool,
    /// Opening the sealed copy failed: it may hold a budget this process
    /// never read, so nothing seals over it until the next process.
    load_failed: bool,
}

/// The core's state that every ERP client shares: the route plan, cookie consent, the
/// Developer config and what the app handed over in [`Core::new`]. Each client's transport
/// ([`remote::route::Routed`]) holds the same `Arc`. The platform's pieces are optional only so
/// host tests can leave out what they don't use; the app always sets every one.
#[derive(Default)]
struct Shared {
    route: Mutex<remote::route::State>,
    /// The server's client and its JWT.
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    backend: Mutex<remote::backend::State>,
    /// Runtime feature flags and live `access:check` subscription ([`remote::access`]).
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    access: Mutex<remote::access::State>,
    /// Lock-free snapshot of active [`mmate_domain::shell::FeatureFlags`].
    features: remote::access::FeatureFlagsCell,
    /// Evaluated remote client config and its live `config:status` watch ([`remote::config`]).
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    client_config: Mutex<remote::config::State>,
    /// This build's version code, name and install channel, for the client config.
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    client_runtime: mmate_domain::client_config::ClientRuntimeInfo,
    /// Pure-RAM temporary demo preview: zero disk writes, leaves real
    /// credentials and cached files untouched.
    demo_preview: Mutex<Option<demo::DemoPreview>>,
    /// One session transition at a time: sign-in/out, Developer
    /// set-credentials/clear-session and entering demo preview. Cookie activation and
    /// session install (and, signing out, uninstall and the cookie clear) are separate
    /// steps, so overlapping transitions could leave the installed session's cookies
    /// `Gone`, the shared store holding a session that is not installed, or cookies
    /// active after a sign-out. Not re-entrant: a transition already holding it calls
    /// the `*_in_turn` variant of anything it needs (see [`Core::sign_out`]).
    session_turn: futures::lock::Mutex<()>,
    /// Bumped by every session transition that installs, uninstalls, replaces or
    /// restarts the session in place ([`Core::put`], [`Core::current`]'s restore,
    /// demo-preview exit, Developer set-credentials in place, `Session::restart`).
    /// The synchronous [`Core::current`] restore captures it at install and activates
    /// its cookies only if it is unchanged under the cookie gate, which makes that
    /// activation atomic against a sign-out (whose uninstall bumps it before the
    /// cookie clear) without waiting on `session_turn`.
    session_epoch: AtomicU64,
    /// One identity fetch at a time ([`remote::backend`]): a refresh token works once.
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    identity_turn: futures::lock::Mutex<()>,
    /// Serialises `consent.json` disk writes outside [`Shared::consent`] (Level 3 → Level 5).
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    consent_write: Mutex<()>,
    consent: Mutex<remote::consent::State>,
    /// Connected apps' session requests and how far each got ([`remote::handover`]).
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    handover: Mutex<mmate_domain::policy::handover_board::Board>,
    /// One registration-number sheet at a time, and the flow that last said "Not now"
    /// ([`remote::regno`]).
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    regno_ask: futures::lock::Mutex<Option<String>>,
    dev: Option<mmate_domain::dev::DevConfig>,
    /// Without one (host tests), page-client's own.
    http: Option<Arc<dyn page_client::client::Transport>>,
    /// The phone's network port, for the real ERP client's transport
    /// ([`transport::ErpTransport`]). The legacy client reaches it through
    /// `http`; the ERP client needs the port itself so its one-hop,
    /// no-redirect, no-cookie-store contract is the adapter's, not the
    /// legacy hop shape's. None on a host with no platform.
    net: Option<Arc<dyn NetPort>>,
    /// Scripted ERP transport for host tests (records requests; test-only).
    #[cfg(test)]
    erp_test_transport: Option<Arc<erp_client::mock::ScriptedTransport>>,
    /// A sign-in between its captcha challenge and its submit: the session
    /// (account + ERP client with the pending challenge and the attempt
    /// gate) that is not installed yet — installing it would read as
    /// signed in before ERP accepted anything. Reused across challenge
    /// re-fetches so a wrong captcha cannot reset the gate by starting
    /// over. Taken (and installed) on a successful submit; dropped on
    /// sign-out.
    pending_login: Mutex<Option<Arc<Slot>>>,
    /// The attempt gate harvested from the last ERP client (sign-out, a
    /// replaced pending sign-in), serialised: the next real session
    /// restores it, so the credential budget and any cooldown survive
    /// sign-out/sign-in within the process. The same state is also sealed
    /// to disk ([`ERP_GATE_SECRET`]) on every change, and the first real
    /// session of a process restores it from there, so process death
    /// resets neither the budget nor a cooldown either.
    erp_gate: Mutex<ErpGateSlot>,
    /// The shared cookie store and which session's cookies it holds.
    cookies: store::cookies::Shared,
    #[cfg(feature = "remote-server")]
    convex: Option<Arc<dyn convex_client::ConvexNetwork>>,
    /// Routes handle-ID Convex WebSocket callbacks from [`Core::ws_on_open`]/`ws_on_text`/`ws_on_closed`.
    ws: Arc<host::WsHub>,
    #[cfg(feature = "remote-server")]
    proof: Option<Arc<dyn remote::account_proof::ProofNetwork>>,
    /// This phone's name on the server; `mitaoemate` when none was given.
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    label: Option<String>,
    /// Without one (host tests), the password is saved as it is.
    cipher: Option<Arc<dyn PasswordCipher>>,
    secrets: Option<Arc<dyn SecretBox>>,
    system: Option<Arc<dyn SystemPort>>,
    /// The Backup-AP backup's session, open sign-in and source plan (`remote/backup.rs`).
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "frozen remote-server state; stub keeps the Shared shape, nothing local reads it"
        )
    )]
    backup: Mutex<remote::backup::State>,
    /// This core's file locks and its copy of `device.json`.
    locks: store::Locks,
    /// Filesystem port for store, decoded cache and settings (`RealFs` in production,
    /// `InMemoryFs` in deterministic tests).
    fs: store::fs::Fs,
    /// The semester list, the pick and pages, kept decoded ([`store::decoded`]).
    decoded: store::decoded::Decoded,
    /// The password last sealed or opened ([`store::account`]).
    sealed: store::account::Sealed,
    /// Who hears [`AccountStatus`] changes, and what it heard last.
    account_watch: Mutex<store::account::Watch>,
    /// Bumped on every slot/account write so `account_changed` can read L2 `Core::slot` outside
    /// L5 `account_watch` without ever publishing a stale status over a newer transition.
    account_epoch: AtomicU64,
    /// Serialises `docs/` disk writes outside [`Shared::docs`] (Level 3 → Level 5).
    docs_write: Mutex<()>,
    /// The Docs index and download folder bookkeeping (`docs/`).
    docs: Mutex<docs::State>,
    /// App-wide event pushes and `app_shown` state (same `Arc` as `Core::events`).
    events: Arc<events::Events>,
    /// The core's executor and clock (same `Arc` as `Core::schedule.runtime`).
    runtime: Arc<runtime::Runtime>,
    /// Current app settings (same `Arc` as `Core::settings`), for consent timeouts and tunables.
    settings: Option<Arc<SettingsStore>>,
    /// Answers [`Core::page`] in place of ERP: spec name and argument values to its JSON.
    #[cfg(test)]
    test_pages: Option<TestPages>,
}

#[cfg(test)]
type TestPages = Arc<
    dyn Fn(
            &'static str,
            Vec<String>,
        ) -> futures::future::BoxFuture<'static, Result<serde_json::Value, CoreError>>
        + Send
        + Sync,
>;

impl Shared {
    /// This `Shared` as a debuggable build's: the `dev_*` surface and
    /// `saved_password` are debuggable-only (see `dev::require_debuggable`),
    /// so tests exercising them opt in explicitly; every other test core
    /// stays release-like (`dev: None`, gate closed).
    #[cfg(test)]
    fn debuggable_for_test(mut self) -> Self {
        self.dev = Some(mmate_domain::dev::DevConfig {
            debuggable: true,
            ..Default::default()
        });
        self
    }

    /// Takes the attempt gate for a new real session: the one harvested
    /// in this process if there is one, else — once per process — the
    /// sealed copy a previous process left, recovered for the restart
    /// (an attempt in flight when it died gets the base cooldown: ERP
    /// may have counted it). An unreadable copy is dropped, never
    /// guessed. The sealed copy is read at most once: after any gate is
    /// live, kept or persisted in this process it must never seed a
    /// second client beside the first, or the budget would split.
    fn take_erp_gate(&self) -> Option<erp_proto::auth::AttemptGate> {
        {
            let mut slot = self.erp_gate.lock().unwrap_or_else(PoisonError::into_inner);
            // Whatever this take answers, the sealed copy's one read is
            // spent: a harvested gate supersedes it, and a later take
            // finding the slot empty must not resurrect it.
            let load_sealed = !slot.loaded;
            slot.loaded = true;
            if let Some(saved) = slot.saved.take() {
                return serde_json::from_str(&saved).ok();
            }
            if !load_sealed {
                return None;
            }
        }
        // Outside the slot lock: opening calls the Keystore.
        let secrets = self.secrets.as_ref()?;
        match secrets.open(ERP_GATE_SECRET.into()) {
            Ok(Some(bytes)) => {
                let mut gate: erp_proto::auth::AttemptGate = serde_json::from_slice(&bytes).ok()?;
                let now = u64::try_from(self.unix_now()).unwrap_or(0);
                gate.recover_after_restart(now);
                Some(gate)
            }
            // None sealed yet, or the key went with a restore: the copy
            // is dead, and sealing a fresh gate over it loses nothing.
            Ok(None) => None,
            Err(error) => {
                // The sealed budget may still be there, just unreadable
                // right now. This process goes on with a fresh gate, but
                // must not seal it over the unread one — that would
                // reset the budget the seal exists to keep.
                warn!(%error, "attempt gate not opened; sealed copy kept");
                self.erp_gate
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .load_failed = true;
                None
            }
        }
    }

    /// Leaves `gate` for the next real session (see [`Shared::erp_gate`])
    /// and seals it for the next process, answering the saved form it
    /// left, if it could save one.
    fn keep_erp_gate(&self, gate: &erp_proto::auth::AttemptGate) -> Option<String> {
        let saved = serde_json::to_string(gate).ok()?;
        {
            let mut slot = self.erp_gate.lock().unwrap_or_else(PoisonError::into_inner);
            slot.saved = Some(saved.clone());
            slot.loaded = true;
        }
        self.seal_erp_gate(saved.as_bytes());
        Some(saved)
    }

    /// Seals `gate` as it stands — a login attempt's outcome (success
    /// reset, failure escalation, abandon cooldown) — without leaving
    /// it in the slot: the live client still owns it, and a slot copy
    /// could seed a second client beside it.
    fn persist_erp_gate(&self, gate: &erp_proto::auth::AttemptGate) {
        if let Ok(saved) = serde_json::to_string(gate) {
            self.erp_gate
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .loaded = true;
            self.seal_erp_gate(saved.as_bytes());
        }
    }

    /// Seals `gate` as it will stand once the attempt about to be sent
    /// begins, so a process death mid-POST restarts into
    /// `recover_after_restart`'s base cooldown instead of a clean gate.
    /// The attempt is begun on a copy, never the live gate; a gate that
    /// would refuse the attempt (cooldown, lockout) seals as it stands,
    /// since nothing is about to be sent. The outcome's
    /// [`Shared::persist_erp_gate`] overwrites this either way.
    fn persist_erp_gate_attempt(&self, gate: &erp_proto::auth::AttemptGate, now_unix: u64) {
        let Ok(saved) = serde_json::to_string(gate) else {
            return;
        };
        let Ok(mut copy) = serde_json::from_str::<erp_proto::auth::AttemptGate>(&saved) else {
            return;
        };
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a refusal seals the gate as it stands; the live submit answers it"
        )]
        let _ = copy.begin(true, now_unix);
        self.persist_erp_gate(&copy);
    }

    /// Seals the serialised gate under [`ERP_GATE_SECRET`], best effort:
    /// no secret box (host tests) or a Keystore failure leaves the
    /// in-process slot as the only copy, as before persistence existed —
    /// except after a failed load, where sealing would overwrite a
    /// budget this process never read (see [`Shared::take_erp_gate`]).
    /// Callers are serialised on `session_turn`, so seals land in the
    /// order the gate changed. Never called under the slot lock:
    /// sealing calls the Keystore.
    fn seal_erp_gate(&self, saved: &[u8]) {
        if self
            .erp_gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .load_failed
        {
            return;
        }
        let Some(secrets) = self.secrets.as_ref() else {
            return;
        };
        if let Err(error) = secrets.seal(ERP_GATE_SECRET.into(), saved.to_vec()) {
            warn!(%error, "attempt gate not sealed");
        }
    }

    /// Drops the harvested gate only while it is still exactly the
    /// `saved` form a caller left: the insurance copy a
    /// login-challenge fetch leaves in case its client is lost (see
    /// `session.rs`), taken back once the client returns, so no stale
    /// snapshot can seed a second client beside the live one. A
    /// different gate kept meanwhile stays. The sealed copy stays too:
    /// it equals the live client's gate as insured, so a death before
    /// the next change restarts from the right budget, and the next
    /// change seals over it.
    fn clear_erp_gate_if(&self, saved: &str) {
        let mut slot = self.erp_gate.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.saved.as_deref() == Some(saved) {
            slot.saved = None;
        }
    }

    /// Constructs a `Shared` with zero spawned runtime threads, wired directly to `fs` and
    /// `runtime` for deterministic single-threaded tests.
    #[cfg(test)]
    fn for_sim(fs: Arc<dyn store::fs::FileSystem>, runtime: Arc<runtime::Runtime>) -> Self {
        Self {
            route: Mutex::default(),
            backend: Mutex::default(),
            access: Mutex::default(),
            features: remote::access::FeatureFlagsCell::default(),
            client_config: Mutex::default(),
            client_runtime: mmate_domain::client_config::ClientRuntimeInfo::default(),
            demo_preview: Mutex::default(),
            session_turn: futures::lock::Mutex::default(),
            session_epoch: AtomicU64::new(0),
            identity_turn: futures::lock::Mutex::default(),
            consent_write: Mutex::default(),
            consent: Mutex::default(),
            handover: Mutex::default(),
            regno_ask: futures::lock::Mutex::default(),
            dev: None,
            http: None,
            net: None,
            #[cfg(test)]
            erp_test_transport: None,
            pending_login: Mutex::default(),
            erp_gate: Mutex::default(),
            cookies: store::cookies::Shared::default(),
            #[cfg(feature = "remote-server")]
            convex: None,
            ws: Arc::default(),
            #[cfg(feature = "remote-server")]
            proof: None,
            label: None,
            cipher: None,
            secrets: None,
            system: None,
            backup: Mutex::default(),
            locks: store::Locks::default(),
            fs: store::fs::Fs::new(fs),
            decoded: store::decoded::Decoded::default(),
            sealed: store::account::Sealed::default(),
            account_watch: Mutex::default(),
            account_epoch: AtomicU64::new(0),
            docs_write: Mutex::default(),
            docs: Mutex::default(),
            events: Arc::default(),
            runtime,
            settings: None,
            test_pages: None,
        }
    }

    fn from_platform(
        config: PlatformConfig,
        net: Arc<dyn NetPort>,
        cookies: Arc<dyn CookiePort>,
        secrets: Arc<dyn SecretPort>,
        system: Arc<dyn SystemPort>,
        data_dir: PathBuf,
    ) -> Self {
        let dev = &config.dev;
        info!(
            session_reuse_minutes = dev.session_reuse_minutes,
            request_timeout_s = dev.request_timeout_s,
            debuggable = dev.debuggable,
            clock_shift_min = dev.clock_shift_min,
            "platform: foreign"
        );
        let ws = Arc::new(host::WsHub::new());
        Self {
            client_runtime: mmate_domain::client_config::ClientRuntimeInfo {
                app_build: config.app_version_code,
                app_version: config.app_version_name,
                install_channel: config.install_channel,
            },
            dev: Some(config.dev),
            http: Some(Arc::new(transport::NetTransport(net.clone()))),
            net: Some(net.clone()),
            cookies: store::cookies::Shared::new(cookies),
            #[cfg(feature = "remote-server")]
            convex: Some(host::convex_network(net.clone(), ws.clone())),
            ws,
            #[cfg(feature = "remote-server")]
            proof: Some(host::proof_network(net)),
            label: Some(config.device_label.trim().chars().take(64).collect()),
            cipher: Some(host::password_cipher(secrets.clone())),
            secrets: Some(host::secret_box(secrets, data_dir)),
            system: Some(system),
            ..Self::default()
        }
    }
}

pub struct Core {
    dir: PathBuf,
    /// The cache folder Android may clear (logs, activity, the
    /// legacy inbox file; see [`Core::at`]).
    cache: PathBuf,
    slot: Mutex<Signed>,
    shared: Arc<Shared>,
    schedule: sync::Schedule,
    events: Arc<events::Events>,
    settings: Arc<SettingsStore>,
    /// The semester choice, sync health and class histories.
    sync: sync::SyncState,
    /// This core, for ERP requests that outlive their caller in the fetch queue ([`Core::page`]);
    /// unset on a host test's core that isn't [`Core::into_arc`]'s, which then asks ERP inline.
    me: std::sync::OnceLock<std::sync::Weak<Core>>,
    phase: teardown::Phase,
}

/// Every call takes the caller's flow id first; its span logs `ms` and
/// `outcome` on close.
impl Core {
    /// Opens the cache in `data_dir`, logs/activity in `cache_dir`, and
    /// restores the saved session, reaching the world through the 4 platform ports.
    #[expect(
        clippy::too_many_arguments,
        reason = "flat constructor avoids callback-bearing structs across FFI"
    )]
    pub fn new(
        flow: String,
        data_dir: String,
        cache_dir: String,
        config: PlatformConfig,
        net: Arc<dyn NetPort>,
        cookies: Arc<dyn CookiePort>,
        secrets: Arc<dyn SecretPort>,
        system: Arc<dyn SystemPort>,
    ) -> Result<Arc<Self>, CoreError> {
        let shared = Shared::from_platform(
            config,
            net,
            cookies,
            secrets,
            system,
            PathBuf::from(&data_dir),
        );
        Self::open(flow, data_dir, cache_dir, shared)
    }

    /// The cached semester list with the selected one, if a list was fetched.
    pub fn cached_semesters(&self, flow: String) -> Option<Semesters> {
        traced_sync("cached_semesters", &flow, || {
            Ok(self.read_semester_list().map(|list| self.semesters(list)))
        })
        .ok()
        .flatten()
    }

    /// Fetches the semester list and caches it.
    ///
    /// A real account never goes through the legacy page client here:
    /// its origin is not MasterSoft's, so the picker dead-ended after
    /// a real sign-in. MasterSoft names no semester list to pick
    /// from — only the student's current term, on the pages
    /// [`Core::discover_current_term`] reads — so the list is that
    /// one term, picked. Entry never waits on this: the shell is
    /// already up (direct entry) and discovery runs behind it.
    ///
    /// Stored term first: a term discovery already stored for this
    /// student answers at once (list/pick/state reconciled and the
    /// list re-stamped), with no ERP round-trip that could fail
    /// over a term ERP already named. Discovery runs only when no
    /// term is stored. The term is a background label, never a
    /// gate: labels absent everywhere (`Unnamed`) or label pages
    /// failing non-auth (`Failed`, drift/network/server, label
    /// conflict) answer `Ok` with empty items and no selection —
    /// the existing stored list and pick are left exactly as they
    /// are, nothing written, nothing wiped — while a term stored
    /// meanwhile by a page/sweep still answers first. Only an
    /// auth failure propagates (manual sign-in, never a credential
    /// replay). The demo bundle keeps its own list.
    pub async fn fetch_semesters(&self, flow: String) -> Result<Semesters, CoreError> {
        traced("fetch_semesters", &flow, async {
            if self.is_demo() || self.is_demo_preview() {
                let list: SemesterData = self.page(&spec::SEMESTERS, None, &[]).await?;
                if list.semesters.is_empty() {
                    return Err(ErpError::ParseError("ERP lists no semesters".into()).into());
                }
                self.write_semester_list(&list);
                info!(semesters = list.semesters.len(), "semesters");
                return Ok(self.semesters(list));
            }
            if self.student().is_none() {
                return Err(CoreError::NotSignedIn);
            }
            self.require_scope(&page_scope(spec::SEMESTERS.name))?;
            // `current` first: a Locked→In restore (Keystore opened
            // on this try) bumps the account epoch, so capturing it
            // before the restore made the post-discovery epoch check
            // refuse the first fetch after every unlock.
            let slot = self.current()?;
            let epoch = self
                .erp_gate_epoch(erp_bridge::cache_io::CacheNamespace::Real)
                .map_err(|_| CoreError::NotSignedIn)?;
            let now = u64::try_from(self.shared.unix_now()).unwrap_or(0);
            // Stored term first: ERP already named this student's
            // current term and it is owner-stamped on disk, so the
            // list is that term — no discovery round-trip, and no
            // dead session can strand the semester state over it.
            if let Some(term) = self.erp_current_term() {
                if !self.is_current(&slot)
                    || self
                        .erp_epoch_still(erp_bridge::cache_io::CacheNamespace::Real, epoch)
                        .is_err()
                {
                    return Err(CoreError::NotSignedIn);
                }
                let semesters = self.reconcile_discovered_term(&term, now);
                info!(semesters = semesters.items.len(), "semesters");
                return Ok(semesters);
            }
            let discovered = {
                let mut session = slot.write().await;
                if demo::is(&session.account) {
                    return Err(CoreError::NotSignedIn);
                }
                match self
                    .discover_current_term_outcome(&mut session, epoch, now)
                    .await
                {
                    Ok(erp_bridge::cache_io::TermDiscovery::Found(term)) => Ok(Some(term)),
                    Ok(erp_bridge::cache_io::TermDiscovery::Unnamed) => Ok(None),
                    // Label pages failed fetch/parse (page-class by
                    // construction): the termless answer below,
                    // unless a stored term appeared meanwhile.
                    Ok(erp_bridge::cache_io::TermDiscovery::Failed(error)) => Err(error),
                    Err(error) => Err(error),
                }
            };
            let term = match discovered {
                Ok(Some(term)) => term,
                Ok(None) | Err(_) => {
                    // Fallback on no-term and on error alike: a
                    // page fetch or sweep may have stored the term
                    // while discovery ran (or discovery stored it
                    // and then a later step errored) — that stored
                    // term answers before the termless/auth outcome.
                    if let Some(term) = self.erp_current_term() {
                        if !self.is_current(&slot)
                            || self
                                .erp_epoch_still(erp_bridge::cache_io::CacheNamespace::Real, epoch)
                                .is_err()
                        {
                            return Err(CoreError::NotSignedIn);
                        }
                        let semesters = self.reconcile_discovered_term(&term, now);
                        info!(semesters = semesters.items.len(), "semesters");
                        return Ok(semesters);
                    }
                    // Identity first: an answer (empty or auth)
                    // under the next student, or after sign-out,
                    // is the one outcome the epoch + current
                    // checks exist to refuse.
                    if !self.is_current(&slot)
                        || self
                            .erp_epoch_still(erp_bridge::cache_io::CacheNamespace::Real, epoch)
                            .is_err()
                    {
                        return Err(CoreError::NotSignedIn);
                    }
                    match discovered {
                        // Auth propagates: dead/locked session,
                        // captcha, credentials — manual sign-in,
                        // never a credential replay, and never
                        // flattened to the termless answer.
                        Err(error) if semester_choice::discovery_auth_failure(&error) => {
                            return Err(error);
                        }
                        // Unnamed, or a non-auth discovery failure
                        // (label pages drifted/unreachable, labels
                        // conflicting): the termless answer. Empty
                        // items, no selection, and — critically —
                        // no write: the stored list and pick stay
                        // exactly as they were for whenever the
                        // label lands. Pages sweep/read termless
                        // (`~current`) meanwhile.
                        _ => {
                            info!(semesters = 0, "semesters");
                            return Ok(Semesters {
                                items: Vec::new(),
                                selected: None,
                                updated_at: i64::try_from(now).unwrap_or(i64::MAX),
                            });
                        }
                    }
                }
            };
            // The identity may have moved while ERP answered: filing
            // this term's list/pick under the next student (or
            // resurrecting it after sign-out) is the one outcome the
            // epoch + current checks exist to refuse.
            if !self.is_current(&slot)
                || self
                    .erp_epoch_still(erp_bridge::cache_io::CacheNamespace::Real, epoch)
                    .is_err()
            {
                return Err(CoreError::NotSignedIn);
            }
            // Discovery already stored the term (which reconciled
            // list/pick/state); reconciling again is idempotent and
            // keeps this return the one-term list, picked.
            let semesters = self.reconcile_discovered_term(&term, now);
            info!(semesters = semesters.items.len(), "semesters");
            Ok(semesters)
        })
        .await
    }

    /// Picks the semester every page is fetched and cached for, until the
    /// student picks another. It must be in the cached list.
    pub fn select_semester(&self, flow: String, id: String) -> Result<(), CoreError> {
        traced_sync("select_semester", &flow, || {
            if !plain_semester_id(&id)
                || !self
                    .read_semester_list()
                    .is_some_and(|list| list.semesters.iter().any(|semester| semester.id == id))
            {
                return Err(CoreError::Other {
                    reason:
                        "That semester isn't available anymore. Refresh your semesters and try again."
                            .into(),
                });
            }
            self.try_write(SELECTED, &id)?;
            info!(semester = %id, "semester selected");
            Ok(())
        })
    }
}

impl Core {
    /// [`Core::new`] on `shared` (host tests leave the platform out).
    fn open(
        flow: String,
        data_dir: String,
        cache_dir: String,
        mut shared: Shared,
    ) -> Result<Arc<Self>, CoreError> {
        obs::obs_init(cache_dir.clone());
        let settings = SettingsStore::open(data_dir.clone());
        let shift_ms = shared
            .dev
            .as_ref()
            .map_or(0, |dev| dev.clock_shift_min.saturating_mul(60_000));
        let runtime = Arc::new(runtime::Runtime::new(Arc::new(runtime::SystemClock(
            shift_ms,
        ))));
        let (events, schedule) = events::wired_on(runtime.clone(), settings.clone());
        shared.events = events.clone();
        shared.runtime = runtime;
        shared.settings = Some(settings.clone());
        let shared = Arc::new(shared);
        let phase = teardown::Phase::for_shared(&shared);
        let core = Self {
            dir: PathBuf::from(data_dir),
            cache: PathBuf::from(cache_dir),
            slot: Mutex::new(Signed::Out),
            shared,
            schedule,
            events,
            settings,
            sync: sync::SyncState::default(),
            me: std::sync::OnceLock::new(),
            phase,
        };
        traced_sync("new", &flow, || {
            core.shared.fs.create_dir_all(&core.dir)?;
            core.shared.fs.create_dir_all(&core.cache)?;
            core.sweep_temporary();
            remote::route::load(&core);
            remote::consent::load(&core);
            remote::access::init(&core);
            remote::config::init(&core);
            core.upgrade_account();
            let signed = core.restore_saved()?;
            *core.slot.lock().unwrap_or_else(PoisonError::into_inner) = signed;
            core.watch_account();
            core.push_unseen();
            core.push_docs();
            core.push_forwarding();
            Ok(())
        })?;
        let core = core.into_arc();
        remote::config::start(&core);
        Ok(core)
    }

    /// This core in an `Arc` that its queued ERP requests hold on to.
    fn into_arc(self) -> Arc<Self> {
        let core = Arc::new(self);
        #[expect(clippy::let_underscore_must_use, reason = "a new core's cell is empty")]
        let _ = core.me.set(Arc::downgrade(&core));
        core
    }

    /// Prepares the saved account's session from disk (`SecretPort::open` runs here, outside
    /// `self.slot`), returning the new `Signed` state and any cookie-activation work to run after
    /// installing it.
    fn prepare_restore_saved(
        &self,
    ) -> Result<(Signed, Option<session::PendingCookieRestore>), CoreError> {
        let Some(saved) = self.read_account() else {
            return Ok((Signed::Out, None));
        };
        let rejected = saved.rejected;
        let account = match saved.password {
            store::account::SavedPassword::Locked => {
                return Ok((
                    Signed::Locked {
                        username: saved.username,
                    },
                    None,
                ));
            }
            store::account::SavedPassword::Gone => return Ok((Signed::Out, None)),
            store::account::SavedPassword::Open(_) => saved.usable(),
        };
        let Some(mut account) = account else {
            return Ok((Signed::Out, None));
        };
        // An account saved before it kept the regno: this student's saved session has the one
        // ERP gave. Only in memory here; `Core::keep_regno` saves it after the next ERP call.
        if account.registration_number.is_none() {
            account.registration_number = self
                .read::<PersistedErpSession>(SESSION)
                .filter(|saved| saved.username.eq_ignore_ascii_case(&account.username))
                .and_then(|saved| saved.registration_number);
        }
        let username = account.username.clone();
        let session = Session::new(account, &self.shared)?.rejected(rejected);
        // Only this student's saved session: a `session.json` naming another (a kill
        // mid-save during an account switch, a partial restore) must not lend its
        // cookies, CSRF token or regno to this account. Dropped, the restore carries
        // its own empty jar over the shared store, clearing whatever the other
        // student's session left there, and the next fetch signs in afresh.
        let saved = self
            .read::<PersistedErpSession>(SESSION)
            .filter(|saved| saved.username.eq_ignore_ascii_case(&username))
            .filter(|saved| dev::reusable(&self.shared, saved));
        let pending = self.restore_client_only(&session, saved);
        Ok((
            Signed::In {
                username: session.account.username.clone(),
                slot: Arc::new(RwLock::new(session)),
            },
            Some(pending),
        ))
    }

    /// The saved account's session, restored at startup; no password (another phone's, or the key
    /// is gone): signed out. Activates the restored cookies before the caller installs
    /// the session, so callers must be pre-publication (startup, the core not yet
    /// shared) or hold `Shared::session_turn` (demo-preview exit, reached only from
    /// [`Core::sign_out`]); the synchronous [`Core::current`] restore, which can hold
    /// neither, uses the epoch-conditional activation instead.
    fn restore_saved(&self) -> Result<Signed, CoreError> {
        // A saved account that cannot build a session (a corrupt username
        // or password the parsers refuse) opens signed out, as
        // [`Core::current`]'s restore already does: propagating the error
        // failed `Core::open` itself, bricking the app until its data was
        // cleared instead of landing on the sign-in screen.
        let (signed, pending) = match self.prepare_restore_saved() {
            Ok(restored) => restored,
            Err(error) => {
                warn!(%error, "saved account not restored");
                return Ok(Signed::Out);
            }
        };
        if let Some(pending) = pending {
            // Not installed yet, so the slot is uncontended and the
            // restored session is reachable for the post-activation
            // resume.
            let mut session = match &signed {
                Signed::In { slot, .. } => slot.try_write(),
                Signed::Locked { .. } | Signed::Out => None,
            };
            self.finish_restore_cookies(pending, session.as_deref_mut());
        }
        Ok(signed)
    }

    /// A core on `dir` (its cache folder too), signed out, with no platform.
    #[cfg(test)]
    fn for_test(dir: impl Into<PathBuf>) -> Self {
        Self::for_test_on(dir, Shared::default())
    }

    /// [`Core::for_test`] with the platform pieces set in `shared`.
    #[cfg(test)]
    fn for_test_on(dir: impl Into<PathBuf>, mut shared: Shared) -> Self {
        let dir = dir.into();
        let settings = SettingsStore::open(dir.to_string_lossy().into_owned());
        let (events, schedule) = events::wired(settings.clone());
        shared.events = events.clone();
        shared.runtime = schedule.runtime.clone();
        shared.settings = Some(settings.clone());
        #[cfg(feature = "remote-server")]
        let all = mmate_domain::shell::FeatureFlags::all_enabled();
        #[cfg(not(feature = "remote-server"))]
        let all = mmate_domain::shell::FeatureFlags::default();
        shared.features.store(all);
        events.shell.set_features(all);
        let shared = Arc::new(shared);
        let phase = teardown::Phase::for_shared(&shared);
        Self {
            cache: dir.clone(),
            dir,
            slot: Mutex::new(Signed::Out),
            shared,
            schedule,
            events,
            settings,
            sync: sync::SyncState::default(),
            me: std::sync::OnceLock::new(),
            phase,
        }
    }

    /// [`Core::for_test_on`] with a test [`runtime::Clock`] on `schedule` and `shared.runtime`.
    #[cfg(test)]
    fn for_test_with_clock(
        dir: impl Into<PathBuf>,
        mut shared: Shared,
        clock: Arc<dyn runtime::Clock>,
    ) -> Self {
        let dir = dir.into();
        let settings = SettingsStore::open(dir.to_string_lossy().into_owned());
        let runtime = Arc::new(runtime::Runtime::new(clock));
        let (events, schedule) = events::wired_on(runtime.clone(), settings.clone());
        shared.events = events.clone();
        shared.runtime = runtime;
        shared.settings = Some(settings.clone());
        #[cfg(feature = "remote-server")]
        let all = mmate_domain::shell::FeatureFlags::all_enabled();
        #[cfg(not(feature = "remote-server"))]
        let all = mmate_domain::shell::FeatureFlags::default();
        shared.features.store(all);
        events.shell.set_features(all);
        let shared = Arc::new(shared);
        let phase = teardown::Phase::for_shared(&shared);
        Self {
            cache: dir.clone(),
            dir,
            slot: Mutex::new(Signed::Out),
            shared,
            schedule,
            events,
            settings,
            sync: sync::SyncState::default(),
            me: std::sync::OnceLock::new(),
            phase,
        }
    }

    /// Boots a full [`Core`] over an arbitrary [`store::fs::FileSystem`] and [`runtime::Runtime`]
    /// without touching process-global `obs` or `SettingsStore` registries.
    #[cfg(test)]
    fn open_with_fs_and_runtime(
        dir: impl Into<PathBuf>,
        cache: impl Into<PathBuf>,
        fs: Arc<dyn store::fs::FileSystem>,
        runtime: Arc<runtime::Runtime>,
        mut shared: Shared,
    ) -> Result<Arc<Self>, CoreError> {
        let dir = dir.into();
        let cache = cache.into();
        let settings = SettingsStore::open_with_fs(dir.clone(), fs.clone());
        let (events, schedule) = events::wired_on(runtime.clone(), settings.clone());
        shared.fs = store::fs::Fs::new(fs);
        shared.events = events.clone();
        shared.runtime = runtime;
        shared.settings = Some(settings.clone());
        #[cfg(feature = "remote-server")]
        let all = mmate_domain::shell::FeatureFlags::all_enabled();
        #[cfg(not(feature = "remote-server"))]
        let all = mmate_domain::shell::FeatureFlags::default();
        shared.features.store(all);
        events.shell.set_features(all);
        let shared = Arc::new(shared);
        let phase = teardown::Phase::for_shared(&shared);
        let core = Self {
            dir,
            cache,
            slot: Mutex::new(Signed::Out),
            shared,
            schedule,
            events,
            settings,
            sync: sync::SyncState::default(),
            me: std::sync::OnceLock::new(),
            phase,
        };
        core.shared.fs.create_dir_all(&core.dir)?;
        core.shared.fs.create_dir_all(&core.cache)?;
        core.sweep_temporary();
        remote::route::load(&core);
        remote::consent::load(&core);
        remote::access::init(&core);
        remote::config::init(&core);
        core.upgrade_account();
        let signed = core.restore_saved()?;
        *core.slot.lock().unwrap_or_else(PoisonError::into_inner) = signed;
        core.watch_account();
        core.push_unseen();
        core.push_docs();
        core.push_forwarding();
        let core = core.into_arc();
        remote::config::start(&core);
        Ok(core)
    }

    /// Deterministic single-threaded [`Core`] over [`store::fs::InMemoryFs`] and a zero-thread
    /// simulated [`runtime::Runtime`], suitable for crash/restart and corruption tests.
    #[cfg(test)]
    fn open_simulated(
        dir: impl Into<PathBuf>,
        fs: Arc<store::fs::InMemoryFs>,
        clock: Arc<runtime::ManualClock>,
    ) -> Result<Arc<Self>, CoreError> {
        let dir = dir.into();
        let runtime = Arc::new(runtime::Runtime::simulated(clock));
        let fs_dyn: Arc<dyn store::fs::FileSystem> = fs;
        let shared = Shared::for_sim(fs_dyn.clone(), runtime.clone());
        Self::open_with_fs_and_runtime(dir.clone(), dir, fs_dyn, runtime, shared)
    }

    /// Current app settings from [`SettingsStore`].
    pub(crate) fn settings(&self) -> Settings {
        self.settings.get()
    }

    /// Active runtime feature flags (lock-free read).
    #[cfg_attr(
        not(feature = "remote-server"),
        expect(
            dead_code,
            reason = "only the frozen remote-server routes read the flags in a local-only build"
        )
    )]
    pub(crate) fn feature_flags(&self) -> mmate_domain::shell::FeatureFlags {
        self.shared.features.load()
    }

    #[cfg(test)]
    pub(crate) fn set_feature_flags_for_test(&self, flags: mmate_domain::shell::FeatureFlags) {
        self.apply_feature_flags(flags);
    }

    /// Makes `session` the signed-in one, in its own slot. Callers hold
    /// `Shared::session_turn` (or are pre-publication/tests): installing is half of a
    /// transition whose other half is cookie activation, and a sign-out landing
    /// between the two must not leave either half behind.
    fn install(&self, session: Session) -> Arc<Slot> {
        let username = session.account.username.clone();
        let slot = Arc::new(RwLock::new(session));
        self.put(Signed::In {
            slot: slot.clone(),
            username,
        });
        slot
    }

    /// Drops the signed-in session (a sign-out).
    fn uninstall(&self) {
        self.put(Signed::Out);
    }

    fn put(&self, signed: Signed) {
        {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            *slot = signed;
            // Under the slot lock with the assignment, so a [`Core::current`] restore
            // capturing the epoch at its own install either sees this transition
            // whole (and does not install) or is invalidated by the bump.
            self.shared.session_epoch.fetch_add(1, Ordering::Release);
            self.shared.account_epoch.fetch_add(1, Ordering::Release);
        }
        self.shared.identity_may_have_changed();
        self.account_changed();
    }

    /// Whether an account is signed in (its password perhaps not opened yet).
    fn has_account(&self) -> bool {
        !matches!(
            *self.slot.lock().unwrap_or_else(PoisonError::into_inner),
            Signed::Out
        )
    }

    /// The signed-in session. A password the Keystore didn't open at start is opened again here
    /// outside `self.slot` (never holding a mutex across Keystore or CookiePort JNI calls); when
    /// it turns out gone, the student hears they are signed out.
    ///
    /// This restore is synchronous and runs under callers that may already hold
    /// `Shared::session_turn` (the Developer paths) or a slot read lock
    /// ([`Core::is_current`] from a wait), so it cannot take the turn. Instead the
    /// install captures `Shared::session_epoch` (bumped by every transition, under
    /// `self.slot` where the assignment happens) and the cookie activation that
    /// follows is conditional on the epoch being unchanged, checked under the cookie
    /// gate. That makes install+activate atomic against a sign-out: either the
    /// activation lands first and the sign-out's clear (which waits on the gate, its
    /// uninstall having already bumped the epoch) wipes it, or the uninstall lands
    /// first and the epoch check skips the activation — the restored cookies never
    /// become active signed-out, and a session installed meanwhile is never
    /// overwritten in the shared store. The returned slot may still be one a
    /// sign-out has since uninstalled; callers that act on it recheck
    /// ([`Core::is_current`], `lock_account_if_current`) as before.
    fn current(&self) -> Result<Arc<Slot>, CoreError> {
        let locked_user = {
            let signed = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            match &*signed {
                Signed::In { slot, .. } => return Ok(slot.clone()),
                Signed::Out => return Err(CoreError::NotSignedIn),
                Signed::Locked { username } => username.clone(),
            }
        };
        let (restored, pending) = self.prepare_restore_saved().unwrap_or_else(|error| {
            warn!(%error, "saved account not restored");
            (Signed::Out, None)
        });
        // Hold the brand-new slot's async write lock before publishing it so concurrent callers
        // wait until shared cookie activation completes outside `self.slot`.
        let new_slot = match &restored {
            Signed::In { slot, .. } => Some(slot.clone()),
            Signed::Locked { .. } | Signed::Out => None,
        };
        let mut hold = new_slot.as_ref().and_then(|slot| slot.try_write());
        let (current, installed_epoch, changed) = {
            let mut signed = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let still_locked = matches!(
                &*signed,
                Signed::Locked { username } if username == &locked_user
            );
            // The epoch this install leaves behind, when it installs a session: the
            // cookie activation below runs only while no other transition has
            // bumped it since (see the doc above).
            let mut installed_epoch = None;
            let mut changed = false;
            if still_locked {
                if matches!(restored, Signed::In { .. }) {
                    info!("saved password opened on a later try");
                    changed = true;
                } else if matches!(restored, Signed::Out) {
                    changed = true;
                } else if matches!(
                    &restored,
                    Signed::Locked { username } if username != &locked_user
                ) {
                    // The saved account changed under the lock and its
                    // password is locked too: the assignment below swaps
                    // the named student, so it is a transition like any
                    // other — without the epoch bump and account_changed,
                    // watchers kept naming the previous student.
                    changed = true;
                }
                let installs = matches!(restored, Signed::In { .. });
                *signed = restored;
                if changed {
                    self.shared.session_epoch.fetch_add(1, Ordering::Release);
                    self.shared.account_epoch.fetch_add(1, Ordering::Release);
                    if installs {
                        installed_epoch = Some(self.shared.session_epoch.load(Ordering::Acquire));
                    }
                }
            }
            let current = match &*signed {
                Signed::In { slot, .. } => Ok(slot.clone()),
                Signed::Locked { .. } => Err(CoreError::PasswordLocked),
                Signed::Out => Err(CoreError::NotSignedIn),
            };
            (current, installed_epoch, changed)
        };
        if let (Some(epoch), Some(pending)) = (installed_epoch, pending) {
            // `hold` is the new slot's write lock, taken before it was
            // published: the restored session, for the
            // post-activation resume.
            self.finish_restore_cookies_if(pending, epoch, hold.as_deref_mut());
        }
        drop(hold);
        // Outside the slot's lock: the status reads it.
        if changed {
            self.account_changed();
        }
        current
    }

    /// Acquires `locks.account` iff `slot` is still the active signed-in session, preserving
    /// strict L2 (`self.slot`) → L3 (`locks.account`) lock order, then releases `self.slot`
    /// immediately so no disk I/O runs while holding `self.slot`.
    fn lock_account_if_current(&self, slot: &Arc<Slot>) -> Option<store::account::AccountFile<'_>> {
        let signed = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let matches =
            matches!(&*signed, Signed::In { slot: current, .. } if Arc::ptr_eq(current, slot));
        if !matches {
            return None;
        }
        let file = self.lock_account();
        drop(signed);
        Some(file)
    }

    /// Acquires `locks.forwarding` iff `slot` is still the active signed-in session, preserving
    /// strict L2 (`self.slot`) → L3 (`locks.forwarding`) lock order, then releases `self.slot`
    /// immediately so no disk I/O runs while holding `self.slot`.
    #[cfg(feature = "remote-server")]
    fn lock_forwarding_if_current(
        &self,
        slot: &Arc<Slot>,
    ) -> Option<std::sync::MutexGuard<'_, ()>> {
        let signed = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let matches =
            matches!(&*signed, Signed::In { slot: current, .. } if Arc::ptr_eq(current, slot));
        if !matches {
            return None;
        }
        let guard = self
            .shared
            .locks
            .forwarding
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        drop(signed);
        Some(guard)
    }

    /// The signed-in student's username (their password perhaps not opened yet); None signed out.
    fn student(&self) -> Option<String> {
        match &*self.slot.lock().unwrap_or_else(PoisonError::into_inner) {
            Signed::Out => None,
            Signed::Locked { username } | Signed::In { username, .. } => Some(username.clone()),
        }
    }

    /// `slot`'s account took `username` in place (Developer → Set credentials).
    fn rename_student(&self, slot: &Arc<Slot>, username: &str) {
        if let Signed::In {
            slot: current,
            username: named,
        } = &mut *self.slot.lock().unwrap_or_else(PoisonError::into_inner)
            && Arc::ptr_eq(current, slot)
        {
            username.clone_into(named);
            self.shared.account_epoch.fetch_add(1, Ordering::Release);
        }
    }

    /// Whether `slot` is still the signed-in one (not signed out meanwhile).
    fn is_current(&self, slot: &Arc<Slot>) -> bool {
        self.current()
            .is_ok_and(|current| Arc::ptr_eq(&current, slot))
    }

    // Test-only: no production caller remains; the frozen remote-server backup tests
    // still drive a fetch through this semester-cache path, so the fetch family
    // compiles only for them.
    /// Page `spec` of the selected semester, fetched and cached at `file` (by default the
    /// spec's) under that semester.
    #[cfg(all(test, feature = "remote-server"))]
    async fn fetch<T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        spec: &'static PageSpec<T>,
        file: Option<&str>,
        args: &[(&str, &str)],
    ) -> Result<T, CoreError> {
        self.fetch_as(None, spec, file, args).await
    }

    /// [`Core::fetch`] queued under `key` (a page's own [`RunKey`]) when given, else under
    /// [`Core::request_key`].
    #[cfg(all(test, feature = "remote-server"))]
    async fn fetch_as<T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        key: Option<RunKey>,
        spec: &'static PageSpec<T>,
        file: Option<&str>,
        args: &[(&str, &str)],
    ) -> Result<T, CoreError> {
        self.current()?; // Signed out wins over no pick.
        let semester = self.semester_of("")?;
        let path = format!("{PAGES}/{semester}/{}", file.unwrap_or(spec.file));
        self.saved_as(key, spec, Some(&semester), args, Some(path))
            .await
    }

    /// Page `spec` of `semester` (empty: the selected one), fetched and cached under it. One
    /// not selected queues under `page`'s key for it, the key its page watch waits on.
    #[cfg(all(test, feature = "remote-server"))]
    async fn fetch_in<T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        page: PageId,
        spec: &'static PageSpec<T>,
        semester: &str,
    ) -> Result<T, CoreError> {
        if semester.is_empty() {
            return self.fetch(spec, None, &[]).await;
        }
        self.current()?;
        let semester = self.semester_of(semester)?;
        let path = format!("{PAGES}/{semester}/{}", spec.file);
        let key = self.run_key(page, semester.as_str());
        self.saved_as(Some(key), spec, Some(&semester), &[], Some(path))
            .await
    }

    /// `requested` when ERP lists it, else (when empty) the selected semester.
    fn semester_of(&self, requested: &str) -> Result<String, CoreError> {
        let list = self.read_semester_list().ok_or(CoreError::SemesterNeeded)?;
        if requested.is_empty() {
            return self.pick(&list).ok_or(CoreError::SemesterNeeded);
        }
        if plain_semester_id(requested)
            && list
                .semesters
                .iter()
                .any(|semester| semester.id == requested)
        {
            Ok(requested.to_owned())
        } else {
            Err(CoreError::Other {
                reason:
                    "That semester isn't available anymore. Refresh your semesters and try again."
                        .into(),
            })
        }
    }

    /// Page `spec` from ERP (or demo data); not cached.
    async fn page<T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        spec: &'static PageSpec<T>,
        semester: Option<&str>,
        args: &[(&str, &str)],
    ) -> Result<T, CoreError> {
        self.saved(spec, semester, args, None).await
    }

    /// [`Core::page`], then saved at `save` (under the data folder). Every ERP read goes through
    /// here and the fetch queue ([`sync::Flight::request`]) under [`Core::request_key`], so
    /// callers that ask for the same page at once share one request, and one save.
    async fn saved<T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        spec: &'static PageSpec<T>,
        semester: Option<&str>,
        args: &[(&str, &str)],
        save: Option<String>,
    ) -> Result<T, CoreError> {
        self.saved_as(None, spec, semester, args, save).await
    }

    /// [`Core::saved`] queued under `key` when given: a page fetched with arguments (a course's
    /// history, a semester's grades) names its page's key, so a direct fetch
    /// and that page's watch or sync share one request.
    async fn saved_as<T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        key: Option<RunKey>,
        spec: &'static PageSpec<T>,
        semester: Option<&str>,
        args: &[(&str, &str)],
        save: Option<String>,
    ) -> Result<T, CoreError> {
        self.saved_with(SecondaryPolicy::Allow, key, spec, semester, args, save)
            .await
    }

    /// [`Core::saved_as`], from ERP alone when `policy` skips the Backup backup.
    async fn saved_with<T: Serialize + DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        policy: SecondaryPolicy,
        key: Option<RunKey>,
        spec: &'static PageSpec<T>,
        semester: Option<&str>,
        args: &[(&str, &str)],
        save: Option<String>,
    ) -> Result<T, CoreError> {
        let Some(core) = self.me.get().and_then(std::sync::Weak::upgrade) else {
            return Box::pin(self.page_now(policy, spec, semester, args, save.as_deref())).await;
        };
        let mut key = key.unwrap_or_else(|| self.request_key(spec.name, semester, args));
        if policy == SecondaryPolicy::Skip {
            // The queue hands a joiner the first caller's result: a
            // ERP-only request (Wrapped's older-semester attendance)
            // joining an Allow run of the same page could be served the
            // Backup backup's running-semester data and cache it under
            // the older semester for good. Its own key keeps it apart
            // while the lane limit still applies.
            key = match key {
                RunKey::Page {
                    page,
                    mut item,
                    semester,
                } => {
                    item.push_str("#erp-only");
                    RunKey::Page {
                        page,
                        item,
                        semester,
                    }
                }
                RunKey::Spec {
                    name,
                    mut args,
                    semester,
                } => {
                    args.push_str("#erp-only");
                    RunKey::Spec {
                        name,
                        args,
                        semester,
                    }
                }
                _ => RunKey::Spec {
                    name: spec.name,
                    args: "#erp-only".to_owned(),
                    semester: semester.map(str::to_owned),
                },
            };
        }
        let flow = transport::flow();
        let span = Span::current();
        let semester = semester.map(str::to_owned);
        let args: Vec<(String, String)> = args
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let make = || {
            let (core, flow, semester, args, save) = (
                core.clone(),
                flow.clone(),
                semester.clone(),
                args.clone(),
                save.clone(),
            );
            let work = async move {
                let args: Vec<(&str, &str)> = args
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.as_str()))
                    .collect();
                core.page_now(policy, spec, semester.as_deref(), &args, save.as_deref())
                    .await
            };
            transport::with_flow(flow, work.instrument(span.clone()))
        };
        // Boxed: page futures nest deep, and debug builds keep each on the stack.
        Box::pin(self.schedule.flight.request(key, &flow, make)).await
    }

    /// The queue key of a request: its page's when it has a
    /// [`PageId`](mmate_domain::policy::page_state::PageId) (the key a page watch
    /// or sync fetches it under), else the spec's own.
    fn request_key(
        &self,
        name: &'static str,
        semester: Option<&str>,
        args: &[(&str, &str)],
    ) -> RunKey {
        let semester = semester
            .map(str::to_owned)
            .or_else(|| self.selected_semester());
        if name == spec::SEMESTERS.name {
            return RunKey::Semesters { semester };
        }
        match sync::watch::of_spec(name) {
            Some((page, item)) if args.is_empty() => RunKey::Page {
                page,
                item: item.to_owned(),
                semester,
            },
            _ => RunKey::Spec {
                name,
                // Length-prefixed name=value pairs: joining values with ","
                // collided distinct argument lists (`a="x,y",b="z"` vs
                // `a="x",b="y,z"`, or the same values under other names),
                // so the queue could hand one caller another request's page.
                args: args
                    .iter()
                    .map(|(arg, value)| format!("{}:{arg}={}:{value}", arg.len(), value.len()))
                    .collect::<Vec<_>>()
                    .join(","),
                semester,
            },
        }
    }

    /// One page read now, saved at `save`; a quick one widens the fetch queue's lanes, a slow
    /// one narrows them ([`sync::Flight::fetched`]).
    async fn page_now<T: Serialize + DeserializeOwned + Send + Sync + Clone + 'static>(
        &self,
        policy: SecondaryPolicy,
        spec: &PageSpec<T>,
        semester: Option<&str>,
        args: &[(&str, &str)],
        save: Option<&str>,
    ) -> Result<T, CoreError> {
        let clock = self.schedule.runtime.clock().clone();
        let start = clock.now_ms();
        let data = Box::pin(self.page_here(policy, spec, semester, args, save)).await?;
        let flow = transport::flow();
        self.schedule.flight.fetched(&flow, clock.now_ms() - start);
        if let Some(path) = save {
            self.make_folder_of(path);
            self.write(path, &data);
        }
        Ok(data)
    }

    /// The page from ERP, or from the Backup backup when it is on and ERP is down or wants a
    /// new sign-in ([`remote::backup`]). `save`: the cached copy Backup's answer builds on.
    async fn page_here<T: Serialize + DeserializeOwned + Send>(
        &self,
        policy: SecondaryPolicy,
        spec: &PageSpec<T>,
        semester: Option<&str>,
        args: &[(&str, &str)],
        save: Option<&str>,
    ) -> Result<T, CoreError> {
        let query = Query { semester, args };
        // Cached copies (`cached_x`) never come here, so a paused page still shows what was saved.
        if let Err(paused) = self.require_scope(&page_scope(spec.name)) {
            // A pause is about ERP: the Backup backup, when on and not paused, may still answer.
            if policy == SecondaryPolicy::Allow
                && let Some(data) = Box::pin(self.backup_only(spec, &query, save)).await?
            {
                return Ok(data);
            }
            return Err(paused);
        }
        #[cfg(test)]
        if let Some(pages) = &self.shared.test_pages {
            let values = args.iter().map(|(_, value)| (*value).to_owned()).collect();
            let json = pages(spec.name, values).await?;
            return serde_json::from_value(json).map_err(|error| CoreError::Other {
                reason: error.to_string(),
            });
        }
        if let Some(page) = self.demo_page(spec.name, semester, args).await {
            return page;
        }
        if policy == SecondaryPolicy::Allow {
            match Box::pin(self.page_without_relogin(spec, &query, save)).await? {
                remote::backup::SecondaryOutcome::Served(data) => return Ok(data),
                remote::backup::SecondaryOutcome::ErpFailed(error) => return Err(error),
                remote::backup::SecondaryOutcome::ErpNeedsRelogin { slot, seen_logins } => {
                    self.ensure_proxy(&transport::flow()).await;
                    Box::pin(self.relogin(&slot, seen_logins)).await?;
                    let data =
                        {
                            let session = slot.read().await;
                            session.client.fetch(spec, &query).await.map_err(
                                |error| match error {
                                    ErpError::SessionExpired => CoreError::Other {
                                        reason: "ERP ended the session right after signing in"
                                            .to_string(),
                                    },
                                    error => self.erp_error(error),
                                },
                            )?
                        };
                    if !self.is_current(&slot) {
                        return Err(CoreError::NotSignedIn);
                    }
                    self.keep_regno(&slot).await;
                    self.erp_answered();
                    self.record_demo(spec.name, semester, args, &data);
                    return Ok(data);
                }
                remote::backup::SecondaryOutcome::UseErp => {}
            }
        }
        self.ensure_proxy(&transport::flow()).await;
        let data = signed_in!(self, |client| client.fetch(spec, &query))?;
        self.erp_answered();
        self.record_demo(spec.name, semester, args, &data);
        Ok(data)
    }

    /// Converts a [`ErpError`] into a [`CoreError`], checking OS connectivity only on
    /// `ErpError::NetworkError` so a ERP outage on an online phone isn't reported as offline.
    pub(crate) fn erp_error(&self, error: ErpError) -> CoreError {
        let internet_validated = matches!(error, ErpError::NetworkError)
            && self
                .shared
                .system
                .as_ref()
                .is_some_and(|system| system.connectivity().validated);
        CoreError::from_erp(error, internet_validated)
    }

    /// The owner stamp this identity's semester list carries: the
    /// demo stamp on the demo account / RAM preview (whose list is
    /// the bundle's, never a real student's), the signed-in
    /// student's stamp otherwise, none signed out.
    fn semester_list_stamp(&self) -> Option<String> {
        if self.is_demo() || self.is_demo_preview() {
            Some(erp_bridge::cache_io::owner_stamp(demo::USERNAME))
        } else {
            self.erp_owner_stamp()
        }
    }

    /// The stored semester list, owner-checked: a list stamped for
    /// another student (or for a real student while signed out /
    /// in demo) reads as no list, so a failed teardown cannot hand
    /// the next account the previous student's semesters or pick.
    /// An unstamped list is a pre-stamping legacy file and reads
    /// as-is; the next write stamps it.
    pub(crate) fn read_semester_list(&self) -> Option<SemesterData> {
        let stored = self.read_kept::<StoredSemesterList>(SEMESTERS)?;
        if let Some(owner) = &stored.owner
            && self.semester_list_stamp().as_deref() != Some(owner.as_str())
        {
            return None;
        }
        Some(SemesterData {
            semesters: stored.semesters,
            update_time: stored.update_time,
        })
    }

    /// Stores `list` owner-stamped for this identity (see
    /// [`StoredSemesterList`]).
    pub(crate) fn write_semester_list(&self, list: &SemesterData) {
        self.write(
            SEMESTERS,
            &StoredSemesterList {
                semesters: list.semesters.clone(),
                update_time: list.update_time,
                owner: self.semester_list_stamp(),
            },
        );
    }

    /// Reconciles the semester list, pick and shell state with a
    /// current term discovery stored (or already had stored): the
    /// term's entry is in the list (first, owner-stamped), a pick
    /// the list still offers is kept — a backup/legacy list's
    /// entries and pick are not stomped by a page/sweep discovery
    /// — and with no valid pick the term is picked, so no surface
    /// keeps a missing/stale list or no pick beside a stored
    /// term. The shell state shows the reconciled list Ready.
    /// Returns the list as shown. Caller has identity/epoch-
    /// checked the term for this student; demo/preview never
    /// reconciles a real term.
    pub(crate) fn reconcile_discovered_term(
        &self,
        term: &erp_proto::term::TermKey,
        now: u64,
    ) -> Semesters {
        let id = term_semester_id(term);
        let existing = self.read_semester_list();
        let mut semesters = vec![SemesterInfo {
            id: id.clone(),
            name: format!("{} ({})", term.semester(), term.session()),
        }];
        if let Some(existing) = &existing {
            semesters.extend(
                existing
                    .semesters
                    .iter()
                    .filter(|semester| semester.id != id)
                    .cloned(),
            );
        }
        let list = SemesterData {
            semesters,
            update_time: now,
        };
        self.write_semester_list(&list);
        // A valid pick stands; otherwise the discovered term is
        // the pick — leaving it unset strands every page with no
        // semester over a term ERP already named.
        if self.pick(&list).is_none() {
            self.write(SELECTED, &id);
        }
        let semesters = self.semesters(list);
        self.apply_reconciled_semesters(semesters.clone());
        semesters
    }

    /// The student's pick, if `list` still has it.
    fn pick(&self, list: &SemesterData) -> Option<String> {
        let selected = self.read_kept::<String>(SELECTED)?;
        (plain_semester_id(&selected)
            && list
                .semesters
                .iter()
                .any(|semester| semester.id == selected))
        .then_some(selected)
    }

    fn semesters(&self, list: SemesterData) -> Semesters {
        Semesters {
            selected: self.pick(&list),
            // Saturate, never wrap: a corrupt/huge u64 cast `as i64` went
            // negative, so every later list looked older than the one shown
            // and refresh/cache updates were suppressed as stale.
            updated_at: i64::try_from(list.update_time).unwrap_or(i64::MAX),
            items: list
                .semesters
                .into_iter()
                .map(|semester| Semester::new(semester.id, semester.name))
                .collect(),
        }
    }

    /// A cached page of the selected semester.
    fn read_page<T: DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        file: &str,
    ) -> Option<T> {
        self.read_page_in("", file)
    }

    /// A cached page of `semester` (empty: the selected one); none for one ERP doesn't list.
    fn read_page_in<T: DeserializeOwned + Clone + Send + Sync + 'static>(
        &self,
        semester: &str,
        file: &str,
    ) -> Option<T> {
        let semester = self.semester_of(semester).ok()?;
        self.read_kept(&format!("{PAGES}/{semester}/{file}"))
    }

    /// Drops evictable in-memory caches (`Decoded` JSON copies and the Backup
    /// registered-courses cache) when the host OS signals memory pressure or
    /// backgrounding. Disk caches remain untouched. (The change inbox holds
    /// no in-memory copy: every read is from its namespace file.)
    pub fn trim_memory(&self) {
        self.shared.decoded.clear();
        self.clear_backup_cache();
    }
}

impl Shared {
    /// Unix seconds on the runtime's clock, so tests drive it by hand.
    fn unix_now(&self) -> i64 {
        self.runtime.clock().now_ms().div_euclid(1000)
    }
}

fn span(call: &str, flow: &str) -> Span {
    info_span!("core", src = %format_args!("core.{call}"), flow, outcome = Empty, error = Empty)
}

/// What a failed call logs as its `error`: the sanitized slug,
/// never the error's display text — a reason can carry ERP
/// wording, a URL, a cookie or an OTP, and none of that belongs
/// in the log (the student-facing message is built canonically
/// in `mmate_domain`'s `Problem::of`).
fn logged_error(error: &CoreError) -> &'static str {
    error.log_slug()
}

/// Puts how a call ended on its span, for the close line.
fn close<T>(span: &Span, result: &Result<T, CoreError>) {
    match result {
        Ok(_) => span.record("outcome", "ok"),
        Err(error) => span
            .record("outcome", error.kind())
            .record("error", logged_error(error)),
    };
}

async fn traced<T>(
    call: &str,
    flow: &str,
    work: impl Future<Output = Result<T, CoreError>>,
) -> Result<T, CoreError> {
    let span = span(call, flow);
    // Log in-flight fetches, downloads and sign-ins for Activity.
    if (call.starts_with("fetch_") || call.starts_with("download_") || call == "sign_in")
        && !call.contains("forward")
    {
        span.in_scope(|| info!("start"));
    }
    let result = transport::with_flow(flow.to_string(), work.instrument(span.clone())).await;
    close(&span, &result);
    result
}

fn traced_sync<T>(
    call: &str,
    flow: &str,
    work: impl FnOnce() -> Result<T, CoreError>,
) -> Result<T, CoreError> {
    let span = span(call, flow);
    let result = span.in_scope(work);
    close(&span, &result);
    result
}

/// `value[key] = item`, without the panic `IndexMut` has when `value` is not an object.
#[cfg(feature = "remote-server")]
pub(crate) fn json_set(value: &mut serde_json::Value, key: &str, item: serde_json::Value) {
    if value.is_null() {
        *value = serde_json::Value::Object(serde_json::Map::new());
    }
    if let Some(map) = value.as_object_mut() {
        map.insert(key.to_owned(), item);
    }
}

#[cfg(test)]
mod tests;
#[cfg(all(test, feature = "remote-server"))]
mod vopr_tests;
