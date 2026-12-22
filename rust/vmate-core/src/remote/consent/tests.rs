use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use tracing::field::{Field, Visit};
use tracing::span::Attributes;
use tracing::{Event, Id, Subscriber};
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};

use super::*;
use crate::events::AppEvents;
use crate::runtime::ManualClock;
use crate::shell::{ShellListener, ShellView};
use crate::{ACCOUNT, Account, Session};
use vmate_domain::policy::consent::{HandoverAnswer, HandoverSheetPhase};
use vmate_domain::policy::problem::Problem;

/// Runs `future` on this thread.
fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(future)
}

/// Every log field, one per line.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<String>>);

impl Visit for Captured {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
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

/// Scripted answers (yes once the script runs out, or no with `deny`), whether flows are
/// attended, and how often it asked.
pub(crate) struct TestGate {
    shared: Weak<Shared>,
    pub(crate) attended: AtomicBool,
    pub(crate) deny: bool,
    pub(crate) answers: Mutex<VecDeque<CookieAnswer>>,
    pub(crate) payloads: Mutex<Vec<CookiePayload>>,
    pub(crate) asks: AtomicU32,
    /// The registration-number sheet's answers (Dismissed once they run out) and its asks.
    pub(crate) regno_answers: Mutex<VecDeque<RegnoAnswer>>,
    pub(crate) regno_asks: AtomicU32,
    /// What the approve sheet was asked (answered like `ask`), and the statuses it heard.
    pub(crate) handover_asks: Mutex<Vec<HandoverAsk>>,
    pub(crate) statuses: Mutex<Vec<HandoverStatus>>,
    /// The prompt it saw last, so each is answered once.
    seen: Mutex<ConsentAsk>,
}

impl TestGate {
    pub(crate) fn asks(&self) -> u32 {
        self.asks.load(Ordering::SeqCst)
    }

    fn on_consent(&self, ask: ConsentAsk) {
        let Some(shared) = self.shared.upgrade() else {
            return;
        };
        match ask {
            ConsentAsk::None => {}
            ConsentAsk::Cookie { id, payload, .. } => {
                self.asks.fetch_add(1, Ordering::SeqCst);
                self.payloads.lock().unwrap().push(payload);
                let next = self.answers.lock().unwrap().pop_front();
                let answer = next.unwrap_or(if self.deny {
                    CookieAnswer::Deny
                } else {
                    CookieAnswer::Allow { remember: false }
                });
                answer_shared(&shared, id, ConsentAnswer::Cookie { answer });
            }
            ConsentAsk::Regno { id, .. } => {
                self.regno_asks.fetch_add(1, Ordering::SeqCst);
                let next = self
                    .regno_answers
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or(RegnoAnswer::Dismissed);
                answer_shared(&shared, id, ConsentAnswer::Regno { answer: next });
            }
            ConsentAsk::Handover {
                id,
                ask,
                phase: HandoverSheetPhase::Asking,
                ..
            } => {
                self.asks.fetch_add(1, Ordering::SeqCst);
                self.handover_asks.lock().unwrap().push(ask);
                let next = self.answers.lock().unwrap().pop_front();
                let approve = next.map_or(!self.deny, |answer| {
                    matches!(answer, CookieAnswer::Allow { .. })
                });
                answer_shared(
                    &shared,
                    id,
                    ConsentAnswer::Handover {
                        answer: if approve {
                            HandoverAnswer::Approve
                        } else {
                            HandoverAnswer::Deny
                        },
                    },
                );
            }
            ConsentAsk::Handover { .. } => {}
        }
    }
}

impl ShellListener for TestGate {
    fn on_shell(&self, view: ShellView) {
        let ask = view.consent;
        if std::mem::replace(&mut *self.seen.lock().unwrap(), ask.clone()) != ask {
            self.on_consent(ask);
        }
    }
}

impl AppEvents for TestGate {
    fn on_background_problem(&self, _problem: Problem) {}

    fn on_handover_status(&self, _flow: String, _request_id: String, status: HandoverStatus) {
        self.statuses.lock().unwrap().push(status);
    }

    fn is_flow_unattended(&self, _flow: String) -> bool {
        !self.attended.load(Ordering::SeqCst)
    }
}

/// Gives `core` a fresh gate (and no remembered kinds).
pub(crate) fn install(core: &Core, attended: bool, deny: bool) -> Arc<TestGate> {
    let gate = Arc::new(TestGate {
        shared: Arc::downgrade(&core.shared),
        attended: AtomicBool::new(attended),
        deny,
        answers: Mutex::default(),
        payloads: Mutex::default(),
        asks: AtomicU32::new(0),
        regno_answers: Mutex::default(),
        regno_asks: AtomicU32::new(0),
        handover_asks: Mutex::default(),
        statuses: Mutex::default(),
        seen: Mutex::default(),
    });
    *core.shared.consent() = State::default();
    core.events.set_shown_for_test(attended);
    core.set_events(gate.clone());
    core.watch_shell_for_test(gate.clone());
    gate
}

/// An attended gate that says yes to everything.
pub(crate) fn yes(core: &Core) -> Arc<TestGate> {
    install(core, true, false)
}

/// An attended gate that says no to everything.
pub(crate) fn no(core: &Core) -> Arc<TestGate> {
    install(core, true, true)
}

/// Gives `core` a session (never used against VTOP before the gate).
pub(crate) fn signed_in(core: &Core) {
    let account = Account {
        username: "22BCE0001".into(),
        password: "pw".into(),
        registration_number: Some("22BCE0001".into()),
    };
    let session = Session::new(account, &core.shared).unwrap();
    core.install(session);
    crate::remote::regno::tests::shared(core, "22BCE0001");
}

/// Remembers the cookie-only settings scope for `kind` on the configured server.
pub(crate) fn remember(core: &Core, kind: CookieKind) {
    let scope = ConsentScope::settings_cookie(kind, &server_host(&core.forwarding_server()));
    core.shared.consent().machine.remember(scope);
}

/// Remembers one exact grant scope.
pub(crate) fn remember_scope(core: &Core, scope: ConsentScope) {
    core.shared.consent().machine.remember(scope);
}

fn core(name: &str) -> Core {
    let dir =
        std::env::temp_dir().join(format!("vmate-core-consent-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    // A configured server, so settings ticks scope to a recognisable identity
    // whether or not the build baked one in (`VMATE_SERVER_URL`).
    fs::write(dir.join(crate::remote::edge::SERVER_FILE), TEST_SERVER).unwrap();
    let core = Core::for_test(dir);
    load(&core);
    core
}

/// A directory no other test (or earlier run) shares. Bare
/// `std::env::temp_dir()` is not isolation: `SettingsStore::open` caches
/// process-wide by directory, so every core on it shares one settings
/// store and one `<temp>/settings.json` with parallel tests.
fn unique_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "vmate-core-consent-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A core on its own empty directory: nothing another test saved is read.
fn fresh() -> Core {
    Core::for_test(unique_dir("fresh"))
}

fn check(core: &Core, flow: &str, kind: CookieKind, ask: bool) -> bool {
    let shared = &core.shared;
    block_on(allowed(
        shared,
        flow,
        kind,
        CookiePayload::Cookie,
        "Test",
        TEST_SERVER,
        ask,
    ))
}

const YES_REMEMBER: CookieAnswer = CookieAnswer::Allow { remember: true };

/// A recognisable server for prompts/grants: an empty identity names no server, so
/// the gate rightly refuses it before ever asking.
const TEST_SERVER: &str = "https://example.com";

#[test]
fn remember_saves_only_that_kind() {
    let core = core("remember");
    let gate = yes(&core);
    load(&core);
    gate.answers.lock().unwrap().push_back(YES_REMEMBER);
    assert!(check(&core, "f1", CookieKind::Handover, true));
    assert_eq!(
        core.cookie_consent_remembered("f".into()),
        [CookieKind::Handover]
    );
    // Saved: a new start reads it back.
    core.shared.consent().machine.forget_all();
    load(&core);
    assert!(check(&core, "f2", CookieKind::Handover, false));
    // Another kind still asks.
    assert!(check(&core, "f2", CookieKind::Account, true));
    assert_eq!(gate.asks(), 2);
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn reset_forgets_remembered_kinds() {
    let core = core("reset");
    let gate = yes(&core);
    load(&core);
    gate.answers.lock().unwrap().push_back(YES_REMEMBER);
    assert!(check(&core, "f1", CookieKind::Account, true));
    assert!(core.at(FILE).exists());
    core.reset_cookie_consent("f".into()).unwrap();
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    assert!(!core.at(FILE).exists());
    // The flow's yes went too.
    assert!(!check(&core, "f1", CookieKind::Account, false));
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn forgetting_one_kind_keeps_the_others() {
    let core = core("forget-kind");
    let gate = yes(&core);
    load(&core);
    gate.answers.lock().unwrap().push_back(YES_REMEMBER);
    assert!(check(&core, "f1", CookieKind::Handover, true));
    core.remember_cookie_consent("f".into(), CookieKind::Account)
        .unwrap();
    core.forget_cookie_consent("f".into(), CookieKind::Handover)
        .unwrap();
    assert_eq!(
        core.cookie_consent_remembered("f".into()),
        [CookieKind::Account]
    );
    // The flow's yes for that kind went too; the file keeps the others, Account included.
    assert!(!check(&core, "f1", CookieKind::Handover, false));
    let saved = fs::read_to_string(core.at(FILE)).unwrap();
    assert!(
        saved.contains(r#""grants""#)
            && saved.contains(r#""kind":"account""#)
            && saved.contains(r#""payload":"cookie""#)
            && !saved.contains("handover")
            && !saved.contains("remembered"),
        "{saved}"
    );
    load(&core);
    assert_eq!(
        core.cookie_consent_remembered("f".into()),
        [CookieKind::Account]
    );
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn another_student_forgets_remembered_kinds() {
    let core = core("switch");
    let gate = yes(&core);
    load(&core);
    gate.answers.lock().unwrap().push_back(YES_REMEMBER);
    assert!(check(&core, "f", CookieKind::Handover, true));
    fs::write(
        core.at(ACCOUNT),
        r#"{"username":"21BCE0001","password":"x"}"#,
    )
    .unwrap();
    let account = Account {
        username: "21BCE0002".into(),
        password: "pw".into(),
        registration_number: None,
    };
    let slot = core.install(Session::new(account, &core.shared).unwrap());
    core.save(&slot, &block_on(slot.read()));
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    assert!(!core.at(FILE).exists());
    // Signing out forgets them too.
    gate.answers.lock().unwrap().push_back(YES_REMEMBER);
    assert!(check(&core, "f2", CookieKind::Account, true));
    core.sign_out_here("f");
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn consent_lines_carry_kind_and_decision_and_no_secret() {
    let captured = Captured::default();
    let _second = tracing::Dispatch::new(tracing_subscriber::registry());
    let subscriber = tracing_subscriber::registry().with(captured.clone());
    tracing::subscriber::with_default(subscriber, || {
        let core = fresh();
        let _gate = install(&core, false, false);
        block_on(allowed(
            &core.shared,
            "f",
            CookieKind::Account,
            CookiePayload::Cookie,
            "Fetch JSESSIONID=secret-cookie",
            "https://example.com/?token=secret-query",
            true,
        ));
    });
    let logs = captured.0.lock().unwrap();
    assert!(logs.contains("kind=\"account\""), "{logs}");
    assert!(logs.contains("decision=\"denied_unattended\""), "{logs}");
    assert!(logs.contains("message=cookie consent"), "{logs}");
    for secret in ["secret-cookie", "secret-query"] {
        assert!(!logs.contains(secret), "{secret}: {logs}");
    }
}

#[test]
fn remembering_consent_is_kept_for_its_exact_scope_only() {
    let core = core("choose");
    let gate = no(&core);
    load(&core);
    core.remember_cookie_consent("f".into(), CookieKind::Account)
        .unwrap();
    // The settings tick covers the cookie, for its canonical action, on the configured
    // server — no prompt there.
    let server = server_host(&core.forwarding_server());
    assert!(block_on(allowed(
        &core.shared,
        "f2",
        CookieKind::Account,
        CookiePayload::Cookie,
        vmate_domain::policy::consent::ACCOUNT_COOKIE_ACTION,
        &server,
        true,
    )));
    assert_eq!(gate.asks(), 0);
    // It does not cover the password, another action, or another server: each asks (and the
    // gate says no), and a quiet password call is refused without asking.
    for (payload, action, server) in [
        (
            CookiePayload::CookieAndPassword,
            vmate_domain::policy::consent::ACCOUNT_COOKIE_ACTION,
            server.as_str(),
        ),
        (CookiePayload::Cookie, "Test", server.as_str()),
        (
            CookiePayload::Cookie,
            vmate_domain::policy::consent::ACCOUNT_COOKIE_ACTION,
            "evil.example",
        ),
    ] {
        assert!(!block_on(allowed(
            &core.shared,
            "f3",
            CookieKind::Account,
            payload,
            action,
            server,
            true,
        )));
    }
    assert_eq!(gate.asks(), 3);
    assert!(!block_on(allowed(
        &core.shared,
        "f4",
        CookieKind::Account,
        CookiePayload::CookieAndPassword,
        vmate_domain::policy::consent::ACCOUNT_COOKIE_ACTION,
        &server,
        false,
    )));
    assert_eq!(gate.asks(), 3);
    // Saved, as a "Don't ask again" in the dialog is.
    assert!(core.at(FILE).exists());
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn cookie_only_yes_never_authorises_cookie_and_password() {
    let core = core("scope");
    let gate = yes(&core);
    load(&core);
    // Cookie-only, remembered, same action and server as the password send below.
    gate.answers.lock().unwrap().push_back(YES_REMEMBER);
    assert!(check(&core, "f1", CookieKind::Account, true));
    assert_eq!(gate.asks(), 1);
    // Later in the same flow, quiet: the flow + remembered grants are cookie-scoped, so the
    // password send is refused without a prompt.
    assert!(!block_on(allowed(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::CookieAndPassword,
        "Test",
        TEST_SERVER,
        false,
    )));
    assert_eq!(gate.asks(), 1);
    // Asked, it prompts afresh with the wider payload shown.
    assert!(block_on(allowed(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::CookieAndPassword,
        "Test",
        TEST_SERVER,
        true,
    )));
    assert_eq!(gate.asks(), 2);
    assert_eq!(
        *gate.payloads.lock().unwrap(),
        [CookiePayload::Cookie, CookiePayload::CookieAndPassword]
    );
    // A different action or server is likewise not covered by the remembered cookie grant.
    for (action, server) in [("Other", TEST_SERVER), ("Test", "evil.example")] {
        assert!(!block_on(allowed(
            &core.shared,
            "f2",
            CookieKind::Account,
            CookiePayload::Cookie,
            action,
            server,
            false,
        )));
    }
    assert_eq!(gate.asks(), 2);
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn ticks_replace_the_file_instead_of_rewriting_it_in_place() {
    let core = core("atomic");
    core.remember_cookie_consent("f".into(), CookieKind::Handover)
        .unwrap();
    // A second name for the old file: written in place, it would change too (and a crash
    // halfway would leave half a file).
    let old = core.at("consent.old.json");
    fs::hard_link(core.at(FILE), &old).unwrap();
    let before = fs::read_to_string(&old).unwrap();
    core.remember_cookie_consent("f".into(), CookieKind::Account)
        .unwrap();
    assert_eq!(fs::read_to_string(&old).unwrap(), before);
    let saved = fs::read_to_string(core.at(FILE)).unwrap();
    assert!(
        saved.contains("handover") && saved.contains("account"),
        "{saved}"
    );
    let _ = fs::remove_dir_all(&core.dir);
}

/// Shows prompts without answering them, for interactive prompt tests: reads them from the
/// shell, each step in order.
struct ManualEvents {
    shell: Arc<crate::shell::ShellHub>,
    unattended: Mutex<BTreeSet<String>>,
    /// When armed, the unattended callback marks the app not shown before answering:
    /// the app leaving while the shell callback runs.
    leave_during_callback: Mutex<Option<Arc<crate::events::Events>>>,
}

impl ManualEvents {
    fn current(&self) -> ConsentAsk {
        self.shell.view().consent.clone()
    }

    /// Each prompt shown, in order (a change of prompt counts once).
    fn pushed(&self) -> Vec<ConsentAsk> {
        let mut pushed: Vec<ConsentAsk> = Vec::new();
        for view in self.shell.history() {
            if pushed.last().unwrap_or(&ConsentAsk::None) != &view.consent {
                pushed.push(view.consent.clone());
            }
        }
        pushed
    }

    fn count(&self) -> usize {
        self.pushed().len()
    }
}

impl ShellListener for ManualEvents {
    fn on_shell(&self, _view: ShellView) {}
}

impl AppEvents for ManualEvents {
    fn on_background_problem(&self, _problem: Problem) {}
    fn on_handover_status(&self, _flow: String, _request_id: String, _status: HandoverStatus) {}
    fn is_flow_unattended(&self, flow: String) -> bool {
        let leave = self.leave_during_callback.lock().unwrap().take();
        if let Some(events) = leave {
            events.set_shown_for_test(false);
        }
        self.unattended.lock().unwrap().contains(&flow)
    }
}

fn manual_core() -> (Core, ManualClock, Arc<ManualEvents>) {
    let clock = ManualClock::default();
    let dir = unique_dir("manual");
    fs::write(dir.join(crate::remote::edge::SERVER_FILE), TEST_SERVER).unwrap();
    let core = Core::for_test_with_clock(dir, Shared::default(), Arc::new(clock.clone()));
    let events = Arc::new(ManualEvents {
        shell: core.events.shell.clone(),
        unattended: Mutex::default(),
        leave_during_callback: Mutex::default(),
    });
    core.set_events(events.clone());
    core.watch_shell_for_test(events.clone());
    (core, clock, events)
}

#[tokio::test]
async fn concurrent_asks_for_same_flow_and_scope_coalesce_into_one_prompt() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);

    let shared_a = core.shared.clone();
    let shared_b = core.shared.clone();
    let first = tokio::spawn(async move {
        allowed(
            &shared_a,
            "f-same",
            CookieKind::Account,
            CookiePayload::Cookie,
            "Check A",
            TEST_SERVER,
            true,
        )
        .await
    });
    while !matches!(events.current(), ConsentAsk::Cookie { .. }) {
        tokio::task::yield_now().await;
    }
    let second = tokio::spawn(async move {
        allowed(
            &shared_b,
            "f-same",
            CookieKind::Account,
            CookiePayload::Cookie,
            "Check A",
            TEST_SERVER,
            true,
        )
        .await
    });
    tokio::task::yield_now().await;
    let ConsentAsk::Cookie { id, .. } = events.current() else {
        panic!("expected cookie prompt");
    };
    core.consent_answer(
        "f-same".into(),
        id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: false },
        },
    );
    assert!(first.await.unwrap());
    assert!(second.await.unwrap());
    assert_eq!(events.current(), ConsentAsk::None);
    let cookie_pushes = events
        .pushed()
        .iter()
        .filter(|a| matches!(a, ConsentAsk::Cookie { .. }))
        .count();
    assert_eq!(cookie_pushes, 1);
}

#[test]
fn gate_receives_typed_payload() {
    let core = fresh();
    let gate = yes(&core);
    assert!(block_on(allowed(
        &core.shared,
        "f-pw",
        CookieKind::Account,
        CookiePayload::CookieAndPassword,
        "Save credentials",
        TEST_SERVER,
        true,
    )));
    assert_eq!(
        *gate.payloads.lock().unwrap(),
        [CookiePayload::CookieAndPassword]
    );
}

#[tokio::test]
async fn concurrent_cookie_yes_does_not_cover_a_password_ask() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let shared_a = core.shared.clone();
    let shared_b = core.shared.clone();
    // Same flow, kind, action and server; only the payload differs.
    let cookie = tokio::spawn(async move {
        allowed(
            &shared_a,
            "f-same",
            CookieKind::Account,
            CookiePayload::Cookie,
            "Check A",
            TEST_SERVER,
            true,
        )
        .await
    });
    while !matches!(events.current(), ConsentAsk::Cookie { .. }) {
        tokio::task::yield_now().await;
    }
    let password = tokio::spawn(async move {
        allowed(
            &shared_b,
            "f-same",
            CookieKind::Account,
            CookiePayload::CookieAndPassword,
            "Check A",
            TEST_SERVER,
            true,
        )
        .await
    });
    tokio::task::yield_now().await;
    // Two prompts, not one coalesced grant.
    assert_eq!(core.shared.consent().machine.cookie_prompt_count(), 2);
    let ConsentAsk::Cookie { id, payload, .. } = events.current() else {
        panic!("expected cookie prompt");
    };
    assert_eq!(payload, CookiePayload::Cookie);
    core.consent_answer(
        "f-same".into(),
        id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: false },
        },
    );
    assert!(cookie.await.unwrap());
    // The password ask is still waiting on its own prompt.
    let ConsentAsk::Cookie { id, payload, .. } = events.current() else {
        panic!("expected password prompt");
    };
    assert_eq!(payload, CookiePayload::CookieAndPassword);
    core.consent_answer(
        "f-same".into(),
        id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Deny,
        },
    );
    assert!(!password.await.unwrap());
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn unattended_flow_is_not_attended() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    assert!(attended(&core.shared, "f"));
    events.unattended.lock().unwrap().insert("f".into());
    assert!(!attended(&core.shared, "f"));
    events.unattended.lock().unwrap().remove("f");
    assert!(attended(&core.shared, "f"));
}

#[test]
fn not_shown_is_not_attended() {
    let (core, _clock, _events) = manual_core();
    core.app_shown("f".into(), true);
    assert!(attended(&core.shared, "f"));
    core.app_shown("f".into(), false);
    assert!(!attended(&core.shared, "f"));
}

#[test]
fn asks_of_one_action_share_one_dialog() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let mut first = Box::pin(ask_cookie(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    let mut second = Box::pin(ask_cookie(
        &core.shared,
        "f2",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut first)).is_none());
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut second)).is_none());
    assert_eq!(core.shared.consent().machine.cookie_prompt_count(), 1);
    let ConsentAsk::Cookie { id, .. } = events.current() else {
        panic!("expected cookie prompt");
    };
    core.consent_answer(
        "f1".into(),
        id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: false },
        },
    );
    assert_eq!(
        futures_lite::future::block_on(first),
        CookieAnswer::Allow { remember: false }
    );
    assert_eq!(
        futures_lite::future::block_on(second),
        CookieAnswer::Allow { remember: false }
    );
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn timeout_is_cancel() {
    let (core, clock, events) = manual_core();
    core.app_shown("f".into(), true);
    core.shared.consent().wait_ms_override = Some(500);
    let mut asked = Box::pin(ask_cookie(
        &core.shared,
        "f",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Load connected apps",
        TEST_SERVER,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    assert!(matches!(events.current(), ConsentAsk::Cookie { .. }));
    clock.advance(499);
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    clock.advance(1);
    assert_eq!(futures_lite::future::block_on(asked), CookieAnswer::Deny);
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn app_left_is_cancel() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let mut asked = Box::pin(ask_cookie(
        &core.shared,
        "f",
        CookieKind::Handover,
        CookiePayload::Cookie,
        "Give a connected app your VTOP session",
        TEST_SERVER,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    assert!(matches!(events.current(), ConsentAsk::Cookie { .. }));
    core.app_shown("f".into(), false);
    assert_eq!(futures_lite::future::block_on(asked), CookieAnswer::Deny);
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn cancelled_ask_takes_its_dialog_away() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    {
        let mut asked = Box::pin(ask_cookie(
            &core.shared,
            "f",
            CookieKind::Account,
            CookiePayload::Cookie,
            "Load your connected apps",
            TEST_SERVER,
        ));
        assert!(
            futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none()
        );
        assert!(matches!(events.current(), ConsentAsk::Cookie { .. }));
    }
    assert_eq!(events.current(), ConsentAsk::None);
    assert_eq!(core.shared.consent().machine.cookie_prompt_count(), 0);
}

#[test]
fn cancelled_ask_keeps_a_dialog_others_wait_on() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let mut first = Box::pin(ask_cookie(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    let mut second = Box::pin(ask_cookie(
        &core.shared,
        "f2",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut first)).is_none());
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut second)).is_none());
    drop(first);
    let ConsentAsk::Cookie { id, .. } = events.current() else {
        panic!("dialog should remain for second waiter");
    };
    core.consent_answer(
        "f2".into(),
        id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: false },
        },
    );
    assert_eq!(
        futures_lite::future::block_on(second),
        CookieAnswer::Allow { remember: false }
    );
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn ask_while_not_shown_answers_cancel_at_once() {
    let (core, _clock, events) = manual_core();
    let answer = futures_lite::future::block_on(ask_cookie(
        &core.shared,
        "f",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Load your connected apps",
        TEST_SERVER,
    ));
    assert_eq!(answer, CookieAnswer::Deny);
    assert_eq!(events.count(), 0);
}

#[test]
fn unattended_never_sends_cookie_even_when_remembered() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    events.unattended.lock().unwrap().insert("bg".into());
    assert!(!futures_lite::future::block_on(allowed(
        &core.shared,
        "bg",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
        true,
    )));
    assert_eq!(events.count(), 0);
    // Remembered for exactly the scope checked below (the settings tick's canonical
    // action on the configured server), so only the unattended flow can refuse it.
    remember(&core, CookieKind::Account);
    let server = server_host(&core.forwarding_server());
    assert!(!futures_lite::future::block_on(allowed(
        &core.shared,
        "bg",
        CookieKind::Account,
        CookiePayload::Cookie,
        vmate_domain::policy::consent::ACCOUNT_COOKIE_ACTION,
        &server,
        true,
    )));
    assert_eq!(events.count(), 0);
}

#[test]
fn handover_expired_shows_expired() {
    let (core, clock, events) = manual_core();
    core.app_shown("f".into(), true);
    core.shared.consent().wait_ms_override = Some(60_000);
    let ask = HandoverAsk {
        request_id: "req-1".into(),
        asker: None,
        asked_at: Some(0),
        expires_at: Some(500),
        server: TEST_SERVER.into(),
    };
    let mut asked = Box::pin(ask_handover(&core.shared, "f", ask.clone()));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    assert!(matches!(
        events.current(),
        ConsentAsk::Handover {
            phase: HandoverSheetPhase::Asking,
            ..
        }
    ));
    clock.advance(500);
    assert!(!futures_lite::future::block_on(asked));
    let ConsentAsk::Handover {
        id,
        phase,
        ask: shown_ask,
        ..
    } = events.current()
    else {
        panic!("expected expired handover sheet");
    };
    assert_eq!(phase, HandoverSheetPhase::Expired);
    assert_eq!(shown_ask, ask);
    // Closing the expired sheet clears it.
    core.consent_answer(
        "f".into(),
        id,
        ConsentAnswer::Handover {
            answer: HandoverAnswer::Dismiss,
        },
    );
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn regno_answer_goes_back_and_sheet_goes() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let mut asked = Box::pin(ask_regno(&core.shared, "f"));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    let ConsentAsk::Regno { id, flow } = events.current() else {
        panic!("expected regno prompt");
    };
    assert_eq!(flow, "f");
    core.consent_answer(
        "f".into(),
        id,
        ConsentAnswer::Regno {
            answer: RegnoAnswer::Share,
        },
    );
    assert_eq!(futures_lite::future::block_on(asked), RegnoAnswer::Share);
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn regno_not_shown_is_dismissed_at_once() {
    let (core, _clock, events) = manual_core();
    assert_eq!(
        futures_lite::future::block_on(ask_regno(&core.shared, "f")),
        RegnoAnswer::Dismissed
    );
    assert_eq!(events.count(), 0);
}

#[test]
fn regno_timeout_is_dismissed() {
    let (core, clock, events) = manual_core();
    core.app_shown("f".into(), true);
    core.shared.consent().wait_ms_override = Some(250);
    let mut asked = Box::pin(ask_regno(&core.shared, "f"));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    clock.advance(250);
    assert_eq!(
        futures_lite::future::block_on(asked),
        RegnoAnswer::Dismissed
    );
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn regno_leaving_the_app_is_dismissed() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let mut asked = Box::pin(ask_regno(&core.shared, "f"));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    core.app_shown("f".into(), false);
    assert_eq!(
        futures_lite::future::block_on(asked),
        RegnoAnswer::Dismissed
    );
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn regno_cancelled_ask_takes_its_sheet_away() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    {
        let mut asked = Box::pin(ask_regno(&core.shared, "f"));
        assert!(
            futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none()
        );
        assert!(matches!(events.current(), ConsentAsk::Regno { .. }));
    }
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn newer_regno_ask_closes_older() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let mut first = Box::pin(ask_regno(&core.shared, "f1"));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut first)).is_none());
    let mut second = Box::pin(ask_regno(&core.shared, "f2"));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut second)).is_none());
    assert_eq!(
        futures_lite::future::block_on(first),
        RegnoAnswer::Dismissed
    );
    let ConsentAsk::Regno { id, flow } = events.current() else {
        panic!("expected second regno prompt");
    };
    assert_eq!(flow, "f2");
    core.consent_answer(
        "f2".into(),
        id,
        ConsentAnswer::Regno {
            answer: RegnoAnswer::NotNow,
        },
    );
    assert_eq!(futures_lite::future::block_on(second), RegnoAnswer::NotNow);
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn cookie_timeout_does_not_deny_a_coalesced_waiter() {
    let (core, clock, events) = manual_core();
    core.app_shown("f".into(), true);
    core.shared.consent().wait_ms_override = Some(500);
    let mut first = Box::pin(ask_cookie(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut first)).is_none());
    clock.advance(400);
    // The second flow coalesces onto the same dialog 400ms later; its wait ends at 900ms.
    let mut second = Box::pin(ask_cookie(
        &core.shared,
        "f2",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut second)).is_none());
    assert_eq!(core.shared.consent().machine.cookie_prompt_count(), 1);
    clock.advance(100);
    // The first waiter's time is up; the dialog stays for the second.
    assert_eq!(futures_lite::future::block_on(first), CookieAnswer::Deny);
    let ConsentAsk::Cookie { id, .. } = events.current() else {
        panic!("dialog should remain for second waiter");
    };
    core.consent_answer(
        "f2".into(),
        id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: false },
        },
    );
    assert_eq!(
        futures_lite::future::block_on(second),
        CookieAnswer::Allow { remember: false }
    );
    assert_eq!(events.current(), ConsentAsk::None);
}

/// A loaded core (so consent persists to its own dir) with manual prompt events.
fn loaded_manual_core(name: &str) -> (Core, Arc<ManualEvents>) {
    let core = core(name);
    let events = Arc::new(ManualEvents {
        shell: core.events.shell.clone(),
        unattended: Mutex::default(),
        leave_during_callback: Mutex::default(),
    });
    core.set_events(events.clone());
    core.watch_shell_for_test(events.clone());
    core.app_shown("f".into(), true);
    (core, events)
}

#[test]
fn revoking_a_kind_after_a_remembered_yes_does_not_resurrect_it() {
    let (core, events) = loaded_manual_core("revoke-after-yes");
    let mut asked = Box::pin(allowed(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
        true,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    let ConsentAsk::Cookie { id, .. } = events.current() else {
        panic!("expected cookie prompt");
    };
    // The student says yes-and-remember, but the leader has not acted on it yet when the
    // kind is revoked in Settings: the revocation wins, on disk and in memory.
    core.consent_answer(
        "f1".into(),
        id,
        ConsentAnswer::Cookie {
            answer: YES_REMEMBER,
        },
    );
    core.forget_cookie_consent("f".into(), CookieKind::Account)
        .unwrap();
    assert!(!futures_lite::future::block_on(asked));
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    let saved = fs::read_to_string(core.at(FILE)).unwrap();
    assert!(!saved.contains("account"), "{saved}");
    // The revocation promised "asks every time again": the refused leader must not
    // leave a synthetic flow deny behind that suppresses the next ask in this flow.
    let mut asked_again = Box::pin(allowed(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
        true,
    ));
    assert!(
        futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked_again)).is_none()
    );
    let ConsentAsk::Cookie { id, .. } = events.current() else {
        panic!("expected cookie prompt");
    };
    core.consent_answer(
        "f1".into(),
        id,
        ConsentAnswer::Cookie {
            answer: CookieAnswer::Allow { remember: false },
        },
    );
    assert!(futures_lite::future::block_on(asked_again));
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn forgetting_a_kind_denies_its_open_prompt() {
    let (core, events) = loaded_manual_core("forget-open-prompt");
    let mut asked = Box::pin(ask_cookie(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    assert!(matches!(events.current(), ConsentAsk::Cookie { .. }));
    core.forget_cookie_consent("f".into(), CookieKind::Account)
        .unwrap();
    assert_eq!(futures_lite::future::block_on(asked), CookieAnswer::Deny);
    assert_eq!(events.current(), ConsentAsk::None);
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn forget_cancels_open_prompts() {
    // Cookie prompt.
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let mut asked = Box::pin(ask_cookie(
        &core.shared,
        "f",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    forget(&core.shared);
    assert_eq!(futures_lite::future::block_on(asked), CookieAnswer::Deny);
    assert_eq!(events.current(), ConsentAsk::None);
    // Regno sheet.
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let mut asked = Box::pin(ask_regno(&core.shared, "f"));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    forget(&core.shared);
    assert_eq!(
        futures_lite::future::block_on(asked),
        RegnoAnswer::Dismissed
    );
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn handover_already_expired_shows_expired_without_asking() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let ask = HandoverAsk {
        request_id: "req-old".into(),
        asker: None,
        asked_at: Some(0),
        expires_at: Some(0),
        server: TEST_SERVER.into(),
    };
    assert!(!futures_lite::future::block_on(ask_handover(
        &core.shared,
        "f",
        ask.clone()
    )));
    let ConsentAsk::Handover {
        phase,
        ask: shown_ask,
        ..
    } = events.current()
    else {
        panic!("expected expired handover sheet");
    };
    assert_eq!(phase, HandoverSheetPhase::Expired);
    assert_eq!(shown_ask, ask);
}

#[test]
fn remembered_handover_does_not_revive_an_expired_request() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    remember(&core, CookieKind::Handover);
    let ask = HandoverAsk {
        request_id: "req-old".into(),
        asker: None,
        asked_at: Some(0),
        expires_at: Some(0),
        server: server_host(&core.forwarding_server()),
    };
    assert!(!futures_lite::future::block_on(allowed_handover(
        &core.shared,
        "f",
        ask
    )));
    assert!(matches!(
        events.current(),
        ConsentAsk::Handover {
            phase: HandoverSheetPhase::Expired,
            ..
        }
    ));
}

#[test]
fn remembered_scope_names_the_canonical_origin_only() {
    let core = core("bare-host");
    let gate = yes(&core);
    load(&core);
    gate.answers.lock().unwrap().push_back(YES_REMEMBER);
    assert!(block_on(allowed(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        "https://user:secret@Example.COM/path?token=secret-query",
        true,
    )));
    // The remembered scope is the canonical origin: the same origin spelled with a
    // path/default port sends quietly, but a bare host, a downgraded scheme and —
    // critically — a different HTTPS server are different scopes and never ride on
    // this yes (a scope collapsed to "https:" once authorised all of them).
    assert!(block_on(allowed(
        &core.shared,
        "f2",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        "https://example.com:443/other",
        false,
    )));
    for other in ["example.com", "http://example.com", "https://evil.example"] {
        assert!(
            !block_on(allowed(
                &core.shared,
                "f2",
                CookieKind::Account,
                CookiePayload::Cookie,
                "Check server account",
                other,
                false,
            )),
            "{other} must not ride on the example.com grant"
        );
    }
    assert_eq!(gate.asks(), 1);
    let saved = fs::read_to_string(core.at(FILE)).unwrap();
    assert!(saved.contains("https://example.com"), "{saved}");
    for secret in ["user", "secret", "token", "Example.COM"] {
        assert!(!saved.contains(secret), "{secret}: {saved}");
    }
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn remembering_before_load_is_an_error_not_a_silent_session_grant() {
    let core = fresh();
    // A usable server, so the error is the missing load, not the missing server.
    fs::write(core.at(crate::remote::edge::SERVER_FILE), TEST_SERVER).unwrap();
    assert!(
        core.remember_cookie_consent("f".into(), CookieKind::Account)
            .is_err()
    );
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    assert!(!core.at(FILE).exists());
}

#[test]
fn load_drops_collapsed_and_secret_bearing_grants_and_flow_yeses() {
    let core = core("load-sanitize");
    let _gate = yes(&core);
    load(&core);
    // A flow yes in this session, before the reload below.
    assert!(check(&core, "f1", CookieKind::Account, true));
    // On disk: a scope collapsed to a bare scheme, one still carrying userinfo and a
    // path, one whose action carries a bidi character the prompt would have cleaned,
    // one naming no server, and one exact canonical grant. Only the last may load.
    fs::write(
        core.at(FILE),
        r#"{"grants":[
            {"kind":"account","payload":"cookie","action":"Check","server":"https:"},
            {"kind":"handover","payload":"cookie","action":"Check","server":"https://user:secret@evil.example/path"},
            {"kind":"handover","payload":"cookie","action":"Check\u202e","server":"https://example.com"},
            {"kind":"account","payload":"cookie","action":"Check","server":""},
            {"kind":"account","payload":"cookie","action":"Check","server":"https://example.com"}
        ]}"#,
    )
    .unwrap();
    load(&core);
    assert_eq!(
        core.cookie_consent_remembered("f".into()),
        [CookieKind::Account]
    );
    // The file itself is cleaned at load: the dropped secret-bearing grant does
    // not sit on disk waiting for some later write to happen to replace it.
    let saved = fs::read_to_string(core.at(FILE)).unwrap();
    assert!(saved.contains("https://example.com"), "{saved}");
    for dropped in ["secret", "evil.example", "handover", r#""https:""#] {
        assert!(!saved.contains(dropped), "{dropped}: {saved}");
    }
    // The pre-load flow yes does not survive the reload.
    assert!(!check(&core, "f1", CookieKind::Account, false));
    // The canonical grant sends quietly for its exact scope; the dropped ones do not.
    assert!(block_on(allowed(
        &core.shared,
        "f2",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check",
        "https://example.com",
        false,
    )));
    assert!(!block_on(allowed(
        &core.shared,
        "f2",
        CookieKind::Handover,
        CookiePayload::Cookie,
        "Check",
        "https://evil.example",
        false,
    )));
    // The bidi-action grant was not cleaned into a live handover yes either.
    assert!(!block_on(allowed(
        &core.shared,
        "f2",
        CookieKind::Handover,
        CookiePayload::Cookie,
        "Check",
        "https://example.com",
        false,
    )));
    // The next persist writes only what loaded: no secret, no collapsed scope.
    core.remember_cookie_consent("f".into(), CookieKind::Account)
        .unwrap();
    let saved = fs::read_to_string(core.at(FILE)).unwrap();
    assert!(saved.contains("https://example.com"), "{saved}");
    for dropped in ["secret", "evil.example", "handover", r#""https:""#] {
        assert!(!saved.contains(dropped), "{dropped}: {saved}");
    }
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn forgetting_or_resetting_denies_an_open_handover_sheet() {
    for (name, reset) in [
        ("forget-handover-sheet", false),
        ("reset-handover-sheet", true),
    ] {
        let (core, events) = loaded_manual_core(name);
        let ask = HandoverAsk {
            request_id: "req-1".into(),
            asker: None,
            asked_at: Some(0),
            expires_at: None,
            server: TEST_SERVER.into(),
        };
        let mut asked = Box::pin(ask_handover(&core.shared, "f", ask));
        assert!(
            futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none()
        );
        assert!(matches!(
            events.current(),
            ConsentAsk::Handover {
                phase: HandoverSheetPhase::Asking,
                ..
            }
        ));
        // Revoking the handover kind (or resetting) denies its open sheet at once:
        // it does not stay up inviting an approve the epoch would then refuse.
        if reset {
            core.reset_cookie_consent("f".into()).unwrap();
        } else {
            core.forget_cookie_consent("f".into(), CookieKind::Handover)
                .unwrap();
        }
        assert!(!futures_lite::future::block_on(asked));
        assert_eq!(events.current(), ConsentAsk::None);
        let _ = fs::remove_dir_all(&core.dir);
    }
}

#[test]
fn remembering_with_no_usable_server_is_an_error_and_writes_nothing() {
    let core = core("remember-no-server");
    load(&core);
    fs::write(core.at(crate::remote::edge::SERVER_FILE), "https://").unwrap();
    assert!(
        core.remember_cookie_consent("f".into(), CookieKind::Account)
            .is_err()
    );
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    assert!(!core.at(FILE).exists());
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn waiter_does_not_reask_after_revocation_when_leader_cancelled() {
    let (core, events) = loaded_manual_core("waiter-revoke");
    let mut leader = Box::pin(allowed(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
        true,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut leader)).is_none());
    assert!(matches!(events.current(), ConsentAsk::Cookie { .. }));
    // Same flow and scope: waits on the leader instead of prompting itself.
    let mut waiter = Box::pin(allowed(
        &core.shared,
        "f1",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
        true,
    ));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut waiter)).is_none());
    // The leader is cancelled and the kind revoked before the waiter re-evaluates:
    // it must be denied, not open a fresh prompt in the new epoch for the call the
    // student just revoked.
    drop(leader);
    core.forget_cookie_consent("f".into(), CookieKind::Account)
        .unwrap();
    assert_eq!(
        futures_lite::future::block_on(futures_lite::future::poll_once(&mut waiter)),
        Some(false)
    );
    assert_eq!(events.current(), ConsentAsk::None);
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn cancelled_handover_after_approve_closes_the_sending_sheet() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    let ask = HandoverAsk {
        request_id: "req-1".into(),
        asker: None,
        asked_at: Some(0),
        expires_at: None,
        server: TEST_SERVER.into(),
    };
    let mut asked = Box::pin(ask_handover(&core.shared, "f", ask));
    assert!(futures_lite::future::block_on(futures_lite::future::poll_once(&mut asked)).is_none());
    let ConsentAsk::Handover { id, .. } = events.current() else {
        panic!("expected handover sheet");
    };
    core.consent_answer(
        "f".into(),
        id,
        ConsentAnswer::Handover {
            answer: HandoverAnswer::Approve,
        },
    );
    assert!(matches!(
        events.current(),
        ConsentAsk::Handover {
            phase: HandoverSheetPhase::Sending,
            ..
        }
    ));
    // Cancelled after the approve but before the answer is acted on: nobody will
    // send or report a status, so the Sending sheet must not stay up forever.
    drop(asked);
    assert_eq!(events.current(), ConsentAsk::None);
}

#[test]
fn unattended_flow_never_opens_a_prompt() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    core.shared
        .consent()
        .machine
        .mark_unattended("bg".to_owned());
    // Each ask answers at once (poll_once is ready) and shows nothing, even though
    // the app is on screen and a shell is watching.
    let mut cookie = Box::pin(ask_cookie(
        &core.shared,
        "bg",
        CookieKind::Account,
        CookiePayload::Cookie,
        "Check server account",
        TEST_SERVER,
    ));
    assert_eq!(
        futures_lite::future::block_on(futures_lite::future::poll_once(&mut cookie)),
        Some(CookieAnswer::Deny)
    );
    let mut regno = Box::pin(ask_regno(&core.shared, "bg"));
    assert_eq!(
        futures_lite::future::block_on(futures_lite::future::poll_once(&mut regno)),
        Some(RegnoAnswer::Dismissed)
    );
    let ask = HandoverAsk {
        request_id: "req-bg".into(),
        asker: None,
        asked_at: Some(0),
        expires_at: None,
        server: TEST_SERVER.into(),
    };
    let mut handover = Box::pin(ask_handover(&core.shared, "bg", ask));
    assert_eq!(
        futures_lite::future::block_on(futures_lite::future::poll_once(&mut handover)),
        Some(false)
    );
    assert_eq!(events.count(), 0);
}

#[test]
fn gate_decides_on_facts_read_after_the_shell_callback() {
    let (core, _clock, events) = manual_core();
    core.app_shown("f".into(), true);
    remember(&core, CookieKind::Account);
    let server = server_host(&core.forwarding_server());
    // The app leaves while the shell's unattended callback runs: the remembered
    // grant must not send on the attended facts captured before that callback.
    *events.leave_during_callback.lock().unwrap() = Some(core.events.clone());
    assert!(!futures_lite::future::block_on(allowed(
        &core.shared,
        "f",
        CookieKind::Account,
        CookiePayload::Cookie,
        vmate_domain::policy::consent::ACCOUNT_COOKIE_ACTION,
        &server,
        true,
    )));
    assert_eq!(events.count(), 0);
}

#[test]
fn forget_removes_the_file_itself() {
    let core = core("forget-file");
    load(&core);
    core.remember_cookie_consent("f".into(), CookieKind::Account)
        .unwrap();
    assert!(core.at(FILE).exists());
    // Sign-out's forget removes the file under `consent_write` itself, so no
    // later sweep can delete a grant remembered after it while memory keeps it.
    forget(&core.shared);
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    assert!(!core.at(FILE).exists());
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn load_rewrites_an_oversized_consent_file_instead_of_reading_it_whole() {
    let core = core("load-oversized");
    fs::write(core.at(FILE), vec![b'x'; 300_000]).unwrap();
    load(&core);
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    // Replaced with the cleaned (empty) grants, so the next start is not
    // handed the same oversized file again.
    assert!(fs::metadata(core.at(FILE)).unwrap().len() < 1024);
    let _ = fs::remove_dir_all(&core.dir);
}

#[test]
fn load_rewrites_a_corrupt_consent_file() {
    let core = core("load-corrupt");
    fs::write(
        core.at(FILE),
        r#"{"grants":[{"kind":"account","secret":"x""#,
    )
    .unwrap();
    load(&core);
    assert!(core.cookie_consent_remembered("f".into()).is_empty());
    let saved = fs::read_to_string(core.at(FILE)).unwrap();
    assert!(!saved.contains("secret"), "{saved}");
    let _ = fs::remove_dir_all(&core.dir);
}
