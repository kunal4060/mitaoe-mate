use std::fs;

use super::*;

/// Gives a spawned transition every chance to (incorrectly) run past the
/// held `session_turn`, then asserts it is still waiting. Yielding is the
/// proof it was scheduled — a bare 250–300 ms sleep on a loaded runner
/// can pass without the task ever being polled — and the short sleep
/// after lets any timer-driven step it wrongly took land. Every
/// transition here takes `session_turn` before its first other await, so
/// a correct one is parked on the lock within the first yields.
async fn assert_still_waiting<T>(handle: &tokio::task::JoinHandle<T>, what: &str) {
    for _ in 0..64 {
        tokio::task::yield_now().await;
        assert!(!handle.is_finished(), "{what}");
    }
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert!(!handle.is_finished(), "{what}");
}

#[tokio::test]
async fn keep_regno_skips_saving_while_session_awaits_otp() {
    let dir =
        std::env::temp_dir().join(format!("mmate-core-keep-regno-otp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = crate::test_edge::signed_in(&dir, "http://127.0.0.1:9".into());
    core.write_account(
        &Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: None,
        },
        false,
    );
    assert_eq!(core.saved_regno(), None);
    let slot = core.current().unwrap();
    slot.write().await.begin_otp("Enter OTP".into(), 100);
    core.keep_regno(&slot).await;
    assert_eq!(core.saved_regno(), None);

    slot.write().await.mark_signed_in();
    core.keep_regno(&slot).await;
    assert_eq!(core.saved_regno().as_deref(), Some("22BCE0001"));
    let _ = fs::remove_dir_all(&dir);
}

/// Sign-in and sign-out never overlap (`Shared::session_turn`): while a sign-in's login
/// is still under way, a sign-out waits instead of uninstalling and clearing cookies
/// between the new session's cookie activation and its install (which would leave the
/// installed session's cookies `Gone`); and a sign-in started during a sign-out waits
/// its turn likewise.
#[tokio::test]
async fn sign_out_waits_for_an_in_flight_sign_in() {
    // `sign_in`'s future is not `Send` today (erp-client's captcha
    // solver trait object carries no `Send` bound), so the spawns below
    // run on a local set; the turn behaviour under test is the same.
    tokio::task::LocalSet::new()
        .run_until(sign_out_waits_for_an_in_flight_sign_in_inner())
        .await;
}

async fn sign_out_waits_for_an_in_flight_sign_in_inner() {
    use std::time::Duration;

    use crate::host::NetPort;
    use crate::remote::account_proof::{ProofFrame, ProofOpened};
    use crate::store::cookies;
    use crate::transport::{Header, HttpRequest, HttpResponse, TransportError};
    use crate::{CookiePort as _, Shared};

    /// An ERP hop that waits until the test drops the release sender, then refuses.
    struct BlockingLogin {
        entered: async_channel::Sender<()>,
        hold: async_channel::Receiver<()>,
    }
    #[async_trait::async_trait]
    impl NetPort for BlockingLogin {
        async fn http_send(&self, _request: HttpRequest) -> Result<HttpResponse, TransportError> {
            let _ = self.entered.try_send(());
            let _ = self.hold.recv().await;
            Err(TransportError::Connect {
                reason: "connection refused".into(),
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

    let dir = std::env::temp_dir().join(format!(
        "mmate-core-sign-in-out-turn-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (memory, shared_cookies) = cookies::tests::with_shared();
    let erp = format!("{}/erp", page_client::config::DEFAULT_BASE_URL);
    memory.set_cookies(erp.clone(), vec!["JSESSIONID=old; Path=/".into()]);
    let (entered_tx, entered_rx) = async_channel::unbounded();
    let (release_tx, hold_rx) = async_channel::bounded(1);
    let core = Core::for_test_on(
        &dir,
        Shared {
            cookies: shared_cookies,
            net: Some(Arc::new(BlockingLogin {
                entered: entered_tx,
                hold: hold_rx,
            })),
            ..Shared::default()
        },
    )
    .into_arc();
    let old = Session::new(
        Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: None,
        },
        &core.shared,
    )
    .unwrap();
    old.cookies.activate(&core.shared.cookies, false);
    let old_cookies = old.cookies.clone();
    core.install(old);
    assert!(old_cookies.is_shared());

    // A second student's sign-in blocks inside its login, holding the turn.
    let signing_in = {
        let core = core.clone();
        tokio::task::spawn_local(async move {
            core.sign_in("f-in".into(), "22BCE0002".into(), "pw-2".into())
                .await
        })
    };
    tokio::time::timeout(Duration::from_secs(5), entered_rx.recv())
        .await
        .expect("login reached the transport")
        .unwrap();

    // Sign-out must wait: the installed session and its cookies stay untouched.
    let signing_out = {
        let core = core.clone();
        tokio::task::spawn_local(async move { core.sign_out("f-out".into(), false).await })
    };
    assert_still_waiting(&signing_out, "sign-out ran while a sign-in was in flight").await;
    assert_eq!(core.student().as_deref(), Some("22BCE0001"));
    assert!(
        old_cookies.is_shared(),
        "installed session lost its cookies"
    );
    assert_eq!(
        memory.cookie(erp.clone()).as_deref(),
        Some("JSESSIONID=old")
    );

    // The login refuses; the sign-in ends and the waiting sign-out then runs whole.
    drop(release_tx);
    assert!(signing_in.await.unwrap().is_err());
    tokio::time::timeout(Duration::from_secs(5), signing_out)
        .await
        .expect("sign-out finished after the sign-in")
        .unwrap();
    assert_eq!(core.student(), None);
    assert!(!old_cookies.is_shared());
    assert_eq!(memory.cookie(erp), None);

    // The other direction: a sign-in started while the turn is held waits too.
    let turn = core.shared.session_turn.lock().await;
    let waiting = {
        let core = core.clone();
        tokio::task::spawn_local(async move {
            core.sign_in("f-demo".into(), "DEMO2026".into(), "mitaoemate-demo".into())
                .await
        })
    };
    assert_still_waiting(&waiting, "sign-in ran while the session turn was held").await;
    drop(turn);
    assert!(waiting.await.unwrap().is_ok());
    let _ = fs::remove_dir_all(&dir);
}

/// A transport that refuses every hop at once.
#[derive(Debug)]
struct RefusingTransport;
impl page_client::client::Transport for RefusingTransport {
    fn send(&self, _hop: page_client::client::Hop) -> page_client::client::HopFuture<'_> {
        Box::pin(async {
            Err(page_client::client::TransportError::Connect(
                "connection refused".into(),
            ))
        })
    }
}

/// A core with the shared cookie store holding `JSESSIONID=old` for an installed
/// session (awaiting its OTP when `awaiting`), and `http` as its transport.
fn turn_core(
    name: &str,
    http: Arc<dyn page_client::client::Transport>,
    awaiting: bool,
    debuggable: bool,
) -> (
    Arc<Core>,
    Arc<crate::store::cookies::tests::Memory>,
    std::path::PathBuf,
    String,
) {
    use crate::CookiePort as _;
    use crate::Shared;

    let dir = std::env::temp_dir().join(format!(
        "mmate-core-session-turn-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (memory, shared_cookies) = crate::store::cookies::tests::with_shared();
    let erp = format!("{}/erp", page_client::config::DEFAULT_BASE_URL);
    memory.set_cookies(erp.clone(), vec!["JSESSIONID=old; Path=/".into()]);
    let shared = Shared {
        cookies: shared_cookies,
        http: Some(http),
        ..Shared::default()
    };
    let shared = if debuggable {
        shared.debuggable_for_test()
    } else {
        shared
    };
    let core = Core::for_test_on(&dir, shared).into_arc();
    let mut session = Session::new(
        Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: None,
        },
        &core.shared,
    )
    .unwrap();
    session.cookies.activate(&core.shared.cookies, false);
    if awaiting {
        session.begin_otp("Enter OTP".into(), 7);
    }
    core.install(session);
    (core, memory, dir, erp)
}

/// The OTP paths restart the session in place, activating fresh cookies: they take
/// `session_turn` like sign-in/out, so a sign-out cannot uninstall and clear
/// between the restart's activation and its swap and leave cookies active
/// signed-out. (The sign-in that asked for the code freed the turn when it
/// returned `NeedsOtp`, so answering it cannot deadlock.)
#[tokio::test]
async fn otp_paths_wait_for_the_session_turn() {
    use crate::CookiePort as _;

    let (core, memory, dir, erp) = turn_core("otp", Arc::new(RefusingTransport), true, false);
    assert_eq!(
        memory.cookie(erp.clone()).as_deref(),
        Some("JSESSIONID=old")
    );

    // Cancel: waits, the pending challenge and its cookies untouched meanwhile.
    let turn = core.shared.session_turn.lock().await;
    let cancelling = {
        let core = core.clone();
        tokio::spawn(async move { core.cancel_otp("f-cancel".into()).await })
    };
    assert_still_waiting(
        &cancelling,
        "cancel_otp ran while the session turn was held",
    )
    .await;
    assert_eq!(
        memory.cookie(erp.clone()).as_deref(),
        Some("JSESSIONID=old")
    );
    drop(turn);
    cancelling.await.unwrap().unwrap();
    assert_eq!(memory.cookie(erp.clone()), None, "restart cleared them");
    assert!(!core.current().unwrap().read().await.is_awaiting_otp());

    // Submit and resend likewise (both sign in afresh here, which the transport
    // refuses once their turn comes).
    let turn = core.shared.session_turn.lock().await;
    let submitting = {
        let core = core.clone();
        tokio::spawn(async move { core.submit_otp("f-submit".into(), "123456".into()).await })
    };
    assert_still_waiting(
        &submitting,
        "submit_otp ran while the session turn was held",
    )
    .await;
    drop(turn);
    assert!(submitting.await.unwrap().is_err());

    let turn = core.shared.session_turn.lock().await;
    let resending = {
        let core = core.clone();
        tokio::spawn(async move { core.resend_otp("f-resend".into()).await })
    };
    assert_still_waiting(&resending, "resend_otp ran while the session turn was held").await;
    drop(turn);
    assert!(resending.await.unwrap().is_err());
    let _ = fs::remove_dir_all(&dir);
}

/// A stray OTP answer never starts a sign-in (MasterSoft has no emailed
/// OTP; the old fresh sign-in was the legacy credential replay): it
/// refuses locally, no hop reaches any transport, and a following
/// sign-out clears whole.
#[tokio::test]
async fn otp_submit_refuses_locally_then_sign_out_clears_cookies() {
    use crate::CookiePort as _;

    let (core, memory, dir, erp) =
        turn_core("otp-sign-out", Arc::new(RefusingTransport), true, false);
    assert_eq!(
        memory.cookie(erp.clone()).as_deref(),
        Some("JSESSIONID=old")
    );
    assert!(matches!(
        core.submit_otp("f-submit".into(), "123456".into()).await,
        Err(CoreError::Other { .. })
    ));
    assert!(matches!(
        core.resend_otp("f-resend".into()).await,
        Err(CoreError::Other { .. })
    ));
    core.sign_out("f-out".into(), false).await;
    assert_eq!(core.student(), None);
    assert_eq!(memory.cookie(erp), None);
    let _ = fs::remove_dir_all(&dir);
}

/// Sign-out drops the pending OTP challenge through the in-turn cancel: holding
/// `session_turn` while calling the public `cancel_otp` would deadlock sign-out
/// against itself.
#[tokio::test]
async fn sign_out_with_a_pending_otp_does_not_deadlock() {
    use std::time::Duration;

    use crate::CookiePort as _;

    let (core, memory, dir, erp) =
        turn_core("otp-deadlock", Arc::new(RefusingTransport), true, false);
    tokio::time::timeout(Duration::from_secs(5), core.sign_out("f-out".into(), false))
        .await
        .expect("sign-out finished with an OTP pending");
    assert_eq!(core.student(), None);
    assert_eq!(memory.cookie(erp), None);
    let _ = fs::remove_dir_all(&dir);
}

/// Developer set-credentials/clear-session and entering demo preview are session
/// transitions too (activate/install/restart): they wait on `session_turn`
/// instead of interleaving with a sign-out.
#[tokio::test]
async fn dev_and_demo_preview_wait_for_the_session_turn() {
    use std::time::Duration;

    let (core, _memory, dir, _erp) =
        turn_core("dev-demo", Arc::new(RefusingTransport), false, true);

    let turn = core.shared.session_turn.lock().await;
    let setting = {
        let core = core.clone();
        tokio::spawn(async move {
            core.dev_set_account("f-dev".into(), "other".into(), "pw-2".into())
                .await
        })
    };
    assert_still_waiting(
        &setting,
        "dev_set_account ran while the session turn was held",
    )
    .await;
    assert_eq!(core.student().as_deref(), Some("22BCE0001"));
    drop(turn);
    setting.await.unwrap().unwrap();
    assert_eq!(core.student().as_deref(), Some("OTHER"));

    let turn = core.shared.session_turn.lock().await;
    let clearing = {
        let core = core.clone();
        tokio::spawn(async move { core.dev_clear_session("f-clear".into()).await })
    };
    assert_still_waiting(
        &clearing,
        "dev_clear_session ran while the session turn was held",
    )
    .await;
    drop(turn);
    clearing.await.unwrap().unwrap();

    let turn = core.shared.session_turn.lock().await;
    let entering = {
        let core = core.clone();
        tokio::spawn(async move { core.enter_demo_preview("f-demo".into()).await })
    };
    assert_still_waiting(
        &entering,
        "enter_demo_preview ran while the session turn was held",
    )
    .await;
    assert!(!core.is_demo_preview());
    drop(turn);
    entering.await.unwrap().unwrap();
    assert!(core.is_demo_preview());

    // Signing out of the preview exits it (under the turn sign_out holds) and
    // restores the saved account.
    tokio::time::timeout(Duration::from_secs(5), core.sign_out("f-out".into(), false))
        .await
        .expect("sign-out exited the preview");
    assert!(!core.is_demo_preview());
    assert_eq!(core.student().as_deref(), Some("OTHER"));
    let _ = fs::remove_dir_all(&dir);
}

/// The persistent demo sign-in replaces the saved account, so the previous
/// student's shared cookies are cleared and their session marked gone, as a real
/// sign-in's activation does (the RAM preview alone preserves them).
#[tokio::test]
async fn demo_sign_in_clears_the_previous_students_cookies() {
    use crate::CookiePort as _;

    let (core, memory, dir, erp) =
        turn_core("demo-sign-in", Arc::new(RefusingTransport), false, false);
    let old_slot = core.current().unwrap();
    core.sign_in(
        "f-demo".into(),
        demo::USERNAME.into(),
        demo::PASSWORD.into(),
    )
    .await
    .unwrap();
    assert_eq!(core.student().as_deref(), Some(demo::USERNAME));
    assert_eq!(memory.cookie(erp), None);
    assert!(!old_slot.read().await.cookies.is_shared());
    assert!(core.current().unwrap().read().await.cookies.is_shared());
    let _ = fs::remove_dir_all(&dir);
}

/// The synchronous `Locked` → `In` restore in [`Core::current`] cannot take
/// `session_turn`, so its cookie activation is epoch-conditional under the cookie
/// gate: a sign-out that uninstalls after the restore installed (but before it
/// could activate) is never overwritten — the restored cookies do not become
/// active signed-out, whichever of the two reaches the gate first.
#[test]
fn current_restore_does_not_activate_over_a_sign_out() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use crate::store::account::{Opening, PasswordCipher, Sealing};
    use crate::{CookiePort as _, Shared};

    /// Reverses the text behind a tag; both directions fail while `down`.
    struct FlakyCipher {
        down: AtomicBool,
    }
    impl PasswordCipher for FlakyCipher {
        fn seal(&self, plain: String) -> Sealing {
            if self.down.load(Ordering::SeqCst) {
                return Sealing::Unavailable;
            }
            Sealing::Sealed {
                sealed: format!("tag:{}", plain.chars().rev().collect::<String>()),
            }
        }
        fn open(&self, sealed: String) -> Opening {
            if self.down.load(Ordering::SeqCst) {
                return Opening::Unavailable;
            }
            match sealed.strip_prefix("tag:") {
                Some(text) => Opening::Opened {
                    plain: text.chars().rev().collect(),
                },
                None => Opening::WrongKey,
            }
        }
    }

    /// A shared store whose first clear blocks inside the port call, holding the
    /// cookie gate, until released.
    struct BlockingClear {
        memory: crate::store::cookies::tests::Memory,
        entered: std::sync::mpsc::Sender<()>,
        release: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
        armed: AtomicBool,
    }
    impl crate::CookiePort for BlockingClear {
        fn cookie(&self, url: String) -> Option<String> {
            self.memory.cookie(url)
        }
        fn set_cookies(&self, url: String, set_cookies: Vec<String>) {
            self.memory.set_cookies(url, set_cookies);
        }
        fn clear(&self) {
            if self.armed.swap(false, Ordering::SeqCst) {
                let _ = self.entered.send(());
                let _ = self
                    .release
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .recv();
            }
            self.memory.clear();
        }
        fn flush(&self) {
            self.memory.flush();
        }
    }

    let dir = std::env::temp_dir().join(format!(
        "mmate-core-current-restore-race-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let cipher = Arc::new(FlakyCipher {
        down: AtomicBool::new(false),
    });
    let account = Account {
        username: "22BCE0001".into(),
        password: "pw".into(),
        registration_number: Some("22BCE0001".into()),
    };
    let first = Core::for_test_on(
        &dir,
        Shared {
            cipher: Some(cipher.clone() as Arc<dyn PasswordCipher>),
            ..Shared::default()
        },
    );
    first.write_account(&account, false);
    drop(first);
    fs::write(
        dir.join(SESSION),
        r#"{"username":"22BCE0001","saved_at_epoch_ms":1,"cookies":"JSESSIONID=restored","registration_number":"22BCE0001"}"#,
    )
    .unwrap();

    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let port = Arc::new(BlockingClear {
        memory: crate::store::cookies::tests::Memory::default(),
        entered: entered_tx,
        release: std::sync::Mutex::new(release_rx),
        armed: AtomicBool::new(true),
    });
    let erp = format!("{}/erp", page_client::config::DEFAULT_BASE_URL);
    port.set_cookies(erp.clone(), vec!["JSESSIONID=old; Path=/".into()]);

    // The Keystore fails at start: the core opens Locked, nothing activated.
    cipher.down.store(true, Ordering::SeqCst);
    let core = Core::open(
        "f".into(),
        dir.to_string_lossy().into(),
        crate::tests::shared_cache(),
        Shared {
            cipher: Some(cipher.clone() as Arc<dyn PasswordCipher>),
            cookies: crate::store::cookies::Shared::new(port.clone()),
            ..Shared::default()
        },
    )
    .unwrap();
    assert_eq!(core.student().as_deref(), Some("22BCE0001"));
    assert!(matches!(core.current(), Err(CoreError::PasswordLocked)));
    cipher.down.store(false, Ordering::SeqCst);

    // Hold the cookie gate with an in-flight clear, so the restore below installs
    // its session but cannot activate yet.
    let gate_holder = {
        let core = core.clone();
        std::thread::spawn(move || core.shared.cookies.sign_out())
    };
    entered_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("gate held by the blocking clear");

    let epoch = core.shared.session_epoch.load(Ordering::Acquire);
    let restoring = {
        let core = core.clone();
        std::thread::spawn(move || core.current())
    };
    // Wait until the restore has installed (its epoch bump), still blocked on the
    // gate before activating.
    let deadline = Instant::now() + Duration::from_secs(5);
    while core.shared.session_epoch.load(Ordering::Acquire) == epoch {
        assert!(Instant::now() < deadline, "restore never installed");
        std::thread::sleep(Duration::from_millis(5));
    }

    // Sign out meanwhile: uninstall bumps the epoch, its clear queues on the gate.
    let signing_out = {
        let core = core.clone();
        std::thread::spawn(move || core.sign_out_here("f-out"))
    };
    let installed_epoch = core.shared.session_epoch.load(Ordering::Acquire);
    let deadline = Instant::now() + Duration::from_secs(5);
    while core.shared.session_epoch.load(Ordering::Acquire) == installed_epoch {
        assert!(Instant::now() < deadline, "sign-out never uninstalled");
        std::thread::sleep(Duration::from_millis(5));
    }

    // Release the gate: whichever of the restore's activation and the sign-out's
    // clear runs first, the restored cookies must not end up active signed-out.
    release_tx.send(()).unwrap();
    gate_holder.join().unwrap();
    let slot = restoring.join().unwrap().expect("restore installed a slot");
    signing_out.join().unwrap();

    assert_eq!(core.student(), None);
    assert!(!core.is_current(&slot));
    assert_eq!(port.cookie(erp.clone()), None);
    let cookies = futures_lite::future::block_on(slot.read()).cookies.clone();
    assert!(
        !cookies.is_shared(),
        "restored session's cookies became active signed-out"
    );
    // And nothing it sets later reaches the shared store.
    page_client::session::CookieStore::set_cookies(
        cookies.as_ref(),
        &erp,
        &["JSESSIONID=back; Path=/"],
    );
    assert_eq!(port.cookie(erp), None);
    let _ = fs::remove_dir_all(&dir);
}

/// A sign-in as another student waiting on its OTP lives on its own jar: the saved
/// student's shared cookies stay untouched (so a kill during the wait restarts the
/// saved account over its own session, never the pending student's), cancelling
/// the challenge keeps them too, and only the save after the OTP moves the new
/// student's cookies into the shared store.
#[tokio::test]
async fn pending_account_switch_keeps_saved_students_cookies_until_saved() {
    use crate::CookiePort as _;

    let (core, memory, dir, erp) =
        turn_core("pending-switch", Arc::new(RefusingTransport), false, false);
    core.write_account(
        &Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: Some("22BCE0001".into()),
        },
        false,
    );
    // The pending switch, as `sign_in` installs it on `NeedsOtp`: own jar, OTP open.
    let mut pending = Session::new(
        Account {
            username: "22BCE0002".into(),
            password: "pw-2".into(),
            registration_number: None,
        },
        &core.shared,
    )
    .unwrap();
    page_client::session::CookieStore::set_cookies(
        pending.cookies.as_ref(),
        &erp,
        &["JSESSIONID=new; Path=/"],
    );
    pending.begin_otp("Enter OTP".into(), 7);
    let slot = core.install(pending);
    assert!(!slot.read().await.cookies.is_shared());
    assert_eq!(
        memory.cookie(erp.clone()).as_deref(),
        Some("JSESSIONID=old"),
        "pending student's cookies reached the shared store before the OTP"
    );

    // Cancelling restarts the pending session on its own jar, not over the store.
    core.cancel_otp("f-cancel".into()).await.unwrap();
    assert!(!slot.read().await.cookies.is_shared());
    assert_eq!(
        memory.cookie(erp.clone()).as_deref(),
        Some("JSESSIONID=old"),
        "cancelling the pending switch cleared the saved student's cookies"
    );

    // The OTP answered (authenticated on its own jar): the save writes the new
    // account first, then activates its cookies over the old student's.
    {
        let mut session = slot.write().await;
        session
            .client
            .resume_session(&page_client::SessionState {
                cookies: "JSESSIONID=new".into(),
                csrf_token: Some("csrf-2".into()),
                registration_number: Some("22BCE0002".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        session.mark_signed_in();
        core.save(&slot, &session);
    }
    assert!(slot.read().await.cookies.is_shared());
    assert_eq!(
        memory.cookie(erp).as_deref(),
        Some("JSESSIONID=new"),
        "saved switch did not move its cookies into the shared store"
    );
    assert_eq!(core.saved_username().as_deref(), Some("22BCE0002"));
    let saved = core.read::<PersistedErpSession>(SESSION).unwrap();
    assert_eq!(saved.username, "22BCE0002");
    assert_eq!(
        saved.cookies, None,
        "cookie header copy left in session.json"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A `session.json` naming another student than the saved account (a kill mid-save
/// during a switch, a partial restore) lends this account nothing: no cookies, no
/// CSRF/regno, and the shared store it left behind is cleared on restore.
#[tokio::test]
async fn restore_drops_another_students_saved_session() {
    use crate::CookiePort as _;

    let (core, memory, dir, erp) = turn_core(
        "restore-mismatch",
        Arc::new(RefusingTransport),
        false,
        false,
    );
    core.write_account(
        &Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: None,
        },
        false,
    );
    fs::write(
        dir.join(SESSION),
        r#"{"username":"22BCE0002","saved_at_epoch_ms":1,"cookies":null,"csrf_token":"csrf-2","registration_number":"22BCE0002"}"#,
    )
    .unwrap();
    let (signed, pending) = core.prepare_restore_saved().unwrap();
    let crate::Signed::In { slot, username } = signed else {
        panic!("saved account not restored");
    };
    assert_eq!(username, "22BCE0001");
    core.finish_restore_cookies(pending.unwrap(), slot.try_read().as_deref());
    let session = slot.read().await;
    assert!(
        !session.client.is_authenticated(),
        "another student's session authenticated this account"
    );
    assert!(session.client.registration_number().is_err());
    assert_eq!(
        memory.cookie(erp),
        None,
        "another student's shared cookies survived the restore"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A reserved demo username with a wrong password, a resend after the code
/// was accepted elsewhere, and `ensure_fresh_session` over a pending OTP or
/// a future-dated sign-in: none of them may reach ERP as a fresh sign-in,
/// restart the signed-in session, or call it fresh.
#[tokio::test]
async fn signed_in_and_reserved_sessions_are_not_signed_in_again() {
    let (core, _memory, dir, _erp) =
        turn_core("already-in", Arc::new(RefusingTransport), false, false);
    let slot = core.current().unwrap();
    let now = u64::try_from(core.shared.unix_now()).unwrap();
    let resume = |session: &mut Session, logged_in_at: u64| {
        session
            .client
            .resume_session(&page_client::SessionState {
                cookies: "JSESSIONID=in".into(),
                csrf_token: Some("csrf".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: Some(logged_in_at),
            })
            .unwrap();
    };

    // Wrong demo password: refused locally, the installed session untouched
    // (the refusing transport would answer anything else with a network error).
    assert_eq!(
        core.sign_in("f-demo".into(), demo::USERNAME.into(), "wrong".into())
            .await,
        Err(CoreError::InvalidCredentials)
    );
    assert_eq!(core.student().as_deref(), Some("22BCE0001"));

    // Signed in already: a resend mails nothing and restarts nothing.
    {
        let mut session = slot.write().await;
        resume(&mut session, now);
        session.mark_signed_in();
    }
    assert_eq!(core.resend_otp("f-resend".into()).await, Ok(None));
    assert!(slot.read().await.client.is_authenticated());

    // A pending OTP is not fresh however recent the last sign-in was.
    slot.write().await.begin_otp("Enter OTP".into(), now);
    assert!(matches!(
        core.ensure_fresh_session("f-fresh".into(), 3600).await,
        Err(CoreError::OtpRequired { .. })
    ));

    // A sign-in stamped in the future is unknown age, not age zero: it
    // signs in again (and the refusing transport answers), never `Ok`.
    {
        let mut session = slot.write().await;
        session.mark_signed_in();
        resume(&mut session, now + 86_400);
    }
    assert!(
        core.ensure_fresh_session("f-future".into(), 3600)
            .await
            .is_err()
    );

    // A rejected password with a restored, still-authenticated-looking
    // client: a submitted code is not "no longer needed" — it must not
    // answer Ok and close the prompt on the dead sign-in.
    {
        let mut session = slot.write().await;
        session.mark_password_rejected();
        resume(&mut session, now);
        assert!(session.client.is_authenticated());
    }
    assert_eq!(
        core.submit_otp("f-rejected".into(), "123456".into()).await,
        Err(CoreError::InvalidCredentials)
    );
    let _ = fs::remove_dir_all(&dir);
}

/// The demo account has no ERP OTP challenge: a stray code or resend in the
/// RAM preview (auto-fill, a stale prompt) must be refused locally, never
/// sign in afresh with the reserved demo credentials — a rejection there
/// wrote the demo account over the real student's saved one. `keep_regno`
/// in the preview likewise must not save the demo username as a regno over
/// the real student's files. The persistent demo sign-in is refused too.
#[tokio::test]
async fn demo_otp_paths_never_sign_in_or_overwrite_the_saved_account() {
    let (core, _memory, dir, _erp) =
        turn_core("demo-otp", Arc::new(RefusingTransport), false, false);
    core.write_account(
        &Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: Some("22BCE0001".into()),
        },
        false,
    );
    core.enter_demo_preview("f-preview".into()).await.unwrap();
    assert!(core.is_demo_preview());
    // The refusing transport would answer a real sign-in attempt with a
    // network error; the demo refusal is local and immediate.
    assert!(matches!(
        core.submit_otp("f-submit".into(), "123456".into()).await,
        Err(CoreError::Other { .. })
    ));
    assert!(matches!(
        core.resend_otp("f-resend".into()).await,
        Err(CoreError::Other { .. })
    ));
    let slot = core.current().unwrap();
    core.keep_regno(&slot).await;
    assert_eq!(core.saved_username().as_deref(), Some("22BCE0001"));
    assert_eq!(core.saved_regno().as_deref(), Some("22BCE0001"));

    // Signing out of the preview restores the real student untouched.
    core.sign_out("f-out".into(), false).await;
    assert!(!core.is_demo_preview());
    assert_eq!(core.student().as_deref(), Some("22BCE0001"));
    assert_eq!(core.saved_username().as_deref(), Some("22BCE0001"));

    // The persistent demo account likewise never answers or resends a code.
    core.sign_in(
        "f-demo".into(),
        demo::USERNAME.into(),
        demo::PASSWORD.into(),
    )
    .await
    .unwrap();
    assert!(matches!(
        core.submit_otp("f-submit".into(), "123456".into()).await,
        Err(CoreError::Other { .. })
    ));
    assert!(matches!(
        core.resend_otp("f-resend".into()).await,
        Err(CoreError::Other { .. })
    ));
    let _ = fs::remove_dir_all(&dir);
}

/// The MasterSoft login dance on a scripted transport: invented
/// credentials, no network, the real ERP is never contacted.
mod erp_login {
    use super::*;
    use std::sync::Arc;

    use erp_client::mock::ScriptedTransport;
    use erp_proto::http::Method;

    use crate::{LoginChallengeFetch, Shared};

    const LOGIN_PAGE: &str = r#"<!DOCTYPE html><html><body>
<h1>Student Login</h1>
<form action="/enc-session-1/authenticate" method="post">
  <input type="hidden" name="_token" value="mock-token-1">
  <input type="text" name="txtUserId" placeholder="User ID">
  <input type="password" name="txtPassword">
  <img src="/enc-session-1/captcha.png" alt="Captcha">
  <input type="text" name="txtCaptcha" placeholder="Enter captcha">
  <label><input type="checkbox" name="chkRememberMe"> Remember Me</label>
  <input type="submit" name="btnLogin" value="Login">
</form>
</body></html>"#;

    const LOGIN_PAGE_NO_CAPTCHA: &str = r#"<!DOCTYPE html><html><body>
<form action="/enc-session-1/authenticate" method="post">
  <input type="hidden" name="_token" value="mock-token-1">
  <input type="text" name="txtUserId" placeholder="User ID">
  <input type="password" name="txtPassword">
  <input type="submit" name="btnLogin" value="Login">
</form>
</body></html>"#;

    const DASHBOARD_PAGE: &str = r#"<!DOCTYPE html><html><body>
<div>Academic</div>
<a href="/enc-session-1/online-payment">Online Payment</a>
<a href="/enc-session-1/student-complete-detail">Student Complete Detail</a>
<a href="/enc-session-1/od-apply">OD Apply by Student</a>
</body></html>"#;

    fn core_with(name: &str, transport: Arc<ScriptedTransport>) -> (Arc<Core>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "mmate-core-erp-login-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let core = Core::for_test_on(
            &dir,
            Shared {
                erp_test_transport: Some(transport),
                ..Shared::default()
            },
        )
        .into_arc();
        (core, dir)
    }

    /// GET / -> login page -> captcha image.
    fn script_challenge(transport: &ScriptedTransport) {
        transport.push_redirect(
            "/login",
            vec![
                "pre=mock-pre; Path=/; HttpOnly".to_string(),
                "shared=evil; Domain=mastersofterp.in; Path=/".to_string(),
            ],
        );
        transport.push_html(LOGIN_PAGE);
        transport.push_response(
            200,
            vec![("Content-Type".to_string(), "image/png".to_string())],
            Vec::new(),
            b"\x89PNG-mock-captcha".to_vec(),
        );
    }

    fn script_success(transport: &ScriptedTransport) {
        transport.push_redirect(
            "/enc-session-1/home",
            vec!["sid=mock-session; Path=/; Secure; HttpOnly".to_string()],
        );
        transport.push_html(DASHBOARD_PAGE);
    }

    /// Sign-in futures stay `Send`: the runtime and the remote
    /// routes drive them across threads. The challenge fetch/refresh
    /// futures inside `erp-client` are not `Send` (the captcha
    /// solver is held as `&dyn CaptchaSolver`, a trait with no
    /// `Sync` bound), so `Core::erp_challenge` runs those on a
    /// dedicated thread — this guard fails at compile time if one
    /// leaks back into a sign-in future.
    #[test]
    fn sign_in_futures_are_send() {
        fn assert_send<T: Send>(_: &T) {}
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("send", transport);
        assert_send(&core.sign_in("f".into(), "MOCK0000001".into(), "mock-password".into()));
        assert_send(&core.fetch_login_challenge(
            "f".into(),
            "MOCK0000001".into(),
            "mock-password".into(),
        ));
        assert_send(&core.submit_login("f".into(), "Ab3dE".into(), false));
        assert_send(&core.refresh_login_captcha("f".into()));
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn manual_captcha_sign_in_one_permit_one_post() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("dance", transport.clone());
        script_challenge(&transport);

        // The one-call sign-in refuses to submit without the manual
        // captcha: challenge pending, zero POSTs, password nowhere.
        let refused = core
            .sign_in("f".into(), "mock0000001".into(), "mock-password".into())
            .await;
        assert!(
            matches!(refused, Err(CoreError::Other { .. })),
            "{refused:?}"
        );
        assert_eq!(transport.count_method(Method::Post), 0);
        assert_eq!(core.student(), None, "not installed before ERP accepts");

        // Fetch the challenge for the screen, then the student submits.
        script_challenge(&transport);
        let fetch = core
            .fetch_login_challenge("f".into(), "MOCK0000001".into(), "mock-password".into())
            .await
            .unwrap();
        let LoginChallengeFetch::Challenge(challenge) = fetch else {
            panic!("expected a challenge");
        };
        assert!(challenge.has_captcha && challenge.has_remember_me);
        assert!(challenge.captcha_image.is_some());

        script_success(&transport);
        let done = core
            .submit_login("f".into(), "Ab3dE".into(), true)
            .await
            .unwrap();
        assert_eq!(done, SignIn::Done);
        assert_eq!(core.student().as_deref(), Some("MOCK0000001"));
        assert_eq!(core.saved_username().as_deref(), Some("MOCK0000001"));
        assert_eq!(transport.remaining(), 0);

        // Exactly one POST, host-pinned, carrying the discovered fields;
        // the parent-domain cookie never rode along; no payment URL was
        // ever requested.
        let requests = transport.requests();
        let posts: Vec<_> = requests
            .iter()
            .filter(|r| r.method == Method::Post)
            .collect();
        assert_eq!(posts.len(), 1);
        let post = posts[0];
        assert!(
            post.url.starts_with("https://mitaoe.mastersofterp.in/"),
            "{}",
            post.url
        );
        let body = String::from_utf8_lossy(&post.body);
        assert!(body.contains("txtCaptcha=Ab3dE"), "{body}");
        assert!(body.contains("chkRememberMe=on"), "{body}");
        let cookie = post
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        assert!(cookie.contains("pre=mock-pre"), "{cookie}");
        assert!(!cookie.contains("shared=evil"), "{cookie}");
        assert!(
            requests.iter().all(|r| !r.url.contains("payment")),
            "payment pages are never navigated"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn no_captcha_login_page_signs_in_in_one_call() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("no-captcha", transport.clone());
        transport.push_html(LOGIN_PAGE_NO_CAPTCHA);
        script_success(&transport);
        let done = core
            .sign_in("f".into(), "MOCK0000001".into(), "mock-password".into())
            .await
            .unwrap();
        assert_eq!(done, SignIn::Done);
        assert_eq!(transport.count_method(Method::Post), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn wrong_captcha_cools_down_and_the_gate_survives_sign_out() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("cooldown", transport.clone());
        script_challenge(&transport);
        core.fetch_login_challenge("f".into(), "MOCK0000001".into(), "mock-password".into())
            .await
            .unwrap();
        // ERP bounces back to the login form: captcha incorrect.
        transport.push_html(&format!("<p>Captcha entered is incorrect</p>{LOGIN_PAGE}"));
        let wrong = core.submit_login("f".into(), "zzzzz".into(), false).await;
        assert!(matches!(wrong, Err(CoreError::Other { .. })), "{wrong:?}");
        assert_eq!(transport.count_method(Method::Post), 1);

        // An immediate retry is refused by the gate before anything is
        // sent — and signing out and fetching a fresh challenge does
        // not reset that: the gate is harvested and restored.
        script_challenge(&transport);
        core.fetch_login_challenge("f".into(), "MOCK0000001".into(), "mock-password".into())
            .await
            .unwrap();
        let cooled = core.submit_login("f".into(), "Ab3dE".into(), false).await;
        assert!(matches!(cooled, Err(CoreError::Other { .. })), "{cooled:?}");
        assert_eq!(transport.count_method(Method::Post), 1, "gate sent nothing");

        core.sign_out("f-out".into(), false).await;
        script_challenge(&transport);
        core.fetch_login_challenge("f".into(), "MOCK0000001".into(), "mock-password".into())
            .await
            .unwrap();
        let still_cooled = core.submit_login("f".into(), "Ab3dE".into(), false).await;
        assert!(
            matches!(still_cooled, Err(CoreError::Other { .. })),
            "{still_cooled:?}"
        );
        assert_eq!(
            transport.count_method(Method::Post),
            1,
            "sign-out reset nothing"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn expired_session_never_replays_the_saved_password() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("no-replay", transport.clone());
        script_challenge(&transport);
        core.fetch_login_challenge("f".into(), "MOCK0000001".into(), "mock-password".into())
            .await
            .unwrap();
        script_success(&transport);
        core.submit_login("f".into(), "Ab3dE".into(), false)
            .await
            .unwrap();
        let sent = transport.requests().len();

        // A fetch wanting a fresher session, and a relogin after expiry:
        // both refuse for a manual sign-in and send nothing at all.
        let slot = core.current().unwrap();
        slot.write().await.erp_signed_in_at = Some(1);
        assert!(core.ensure_fresh_session("f".into(), 0).await.is_err());
        let seen = slot.read().await.logins;
        assert!(core.relogin(&slot, seen).await.is_err());
        assert_eq!(transport.requests().len(), sent, "no replay hop was sent");
        const { assert!(!erp_proto::auth::AUTOMATIC_CREDENTIAL_REPLAY) };
        let _ = fs::remove_dir_all(&dir);
    }
}
