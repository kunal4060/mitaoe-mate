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
async fn keep_regno_saves_the_regno_erp_gave() {
    let dir = std::env::temp_dir().join(format!("mmate-core-keep-regno-{}", std::process::id()));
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
/// session, and `http` as its transport.
fn turn_core(
    name: &str,
    http: Arc<dyn page_client::client::Transport>,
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
    let session = Session::new(
        Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: None,
        },
        &core.shared,
    )
    .unwrap();
    session.cookies.activate(&core.shared.cookies, false);
    core.install(session);
    (core, memory, dir, erp)
}

/// Sign-out clears the installed session and its shared cookies whole,
/// without deadlocking on the `session_turn` it itself holds.
#[tokio::test]
async fn sign_out_clears_cookies_without_deadlock() {
    use std::time::Duration;

    use crate::CookiePort as _;

    let (core, memory, dir, erp) = turn_core("sign-out", Arc::new(RefusingTransport), false);
    assert_eq!(
        memory.cookie(erp.clone()).as_deref(),
        Some("JSESSIONID=old")
    );
    tokio::time::timeout(Duration::from_secs(5), core.sign_out("f-out".into(), false))
        .await
        .expect("sign-out finished");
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

    let (core, _memory, dir, _erp) = turn_core("dev-demo", Arc::new(RefusingTransport), true);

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

    let (core, memory, dir, erp) = turn_core("demo-sign-in", Arc::new(RefusingTransport), false);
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
/// saved account over its own session, never the pending student's), and only
/// the save after ERP accepts the sign-in moves the new student's cookies
/// into the shared store.
#[tokio::test]
async fn pending_account_switch_keeps_saved_students_cookies_until_saved() {
    use crate::CookiePort as _;

    let (core, memory, dir, erp) = turn_core("pending-switch", Arc::new(RefusingTransport), false);
    core.write_account(
        &Account {
            username: "22BCE0001".into(),
            password: "pw".into(),
            registration_number: Some("22BCE0001".into()),
        },
        false,
    );
    // The pending switch, between its captcha challenge and ERP's answer: own jar.
    let pending = Session::new(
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
    let slot = core.install(pending);
    assert!(!slot.read().await.cookies.is_shared());
    assert_eq!(
        memory.cookie(erp.clone()).as_deref(),
        Some("JSESSIONID=old"),
        "pending student's cookies reached the shared store before the save"
    );

    // ERP accepted (authenticated on its own jar): the save writes the new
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
    assert_eq!(
        saved.csrf_token, None,
        "plaintext CSRF token left in session.json beside the sealed shared store"
    );
    let raw = fs::read_to_string(dir.join(SESSION)).unwrap();
    assert!(
        !raw.contains("csrf-2") && !raw.contains("JSESSIONID"),
        "session secret left in raw session.json: {raw}"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// `session.json` never holds the CSRF token, shared store or not:
/// with no shared store the ERP-scoped cookie header is the only
/// persisted copy restore needs, and a pre-fix file carrying a token
/// still deserialises (migration-safe read) — it is used on restore
/// and dropped by the next save, not rejected.
#[tokio::test]
async fn persisted_session_never_writes_the_csrf_token() {
    let (core, _memory, dir, _erp) =
        turn_core("csrf-not-persisted", Arc::new(RefusingTransport), false);
    let slot = core.current().unwrap();
    {
        let session = slot.write().await;
        session
            .client
            .resume_session(&page_client::SessionState {
                cookies: "JSESSIONID=in".into(),
                csrf_token: Some("csrf-secret".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        let saved = Core::persisted_session(&session, 1);
        assert_eq!(saved.csrf_token, None);
        assert_eq!(saved.username, "22BCE0001");
    }

    // A legacy file with the token still reads; re-saving its session
    // through `persisted_session` drops the token.
    let legacy: PersistedErpSession = serde_json::from_str(
        r#"{"username":"22BCE0001","saved_at_epoch_ms":1,"cookies":null,"csrf_token":"csrf-legacy","registration_number":"22BCE0001"}"#,
    )
    .unwrap();
    assert_eq!(legacy.csrf_token.as_deref(), Some("csrf-legacy"));
    let session = slot.read().await;
    session.client.restore_persisted_session(&legacy).unwrap();
    assert_eq!(Core::persisted_session(&session, 2).csrf_token, None);
    let _ = fs::remove_dir_all(&dir);
}

/// A `session.json` naming another student than the saved account (a kill mid-save
/// during a switch, a partial restore) lends this account nothing: no cookies, no
/// CSRF/regno, and the shared store it left behind is cleared on restore.
#[tokio::test]
async fn restore_drops_another_students_saved_session() {
    use crate::CookiePort as _;

    let (core, memory, dir, erp) =
        turn_core("restore-mismatch", Arc::new(RefusingTransport), false);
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
    core.finish_restore_cookies(pending.unwrap(), slot.try_write().as_deref_mut());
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
    let (core, _memory, dir, _erp) = turn_core("already-in", Arc::new(RefusingTransport), false);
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

    // Signed in already and fresh: nothing is asked of ERP again.
    {
        let mut session = slot.write().await;
        resume(&mut session, now);
        session.mark_signed_in();
    }
    assert!(slot.read().await.client.is_authenticated());
    core.ensure_fresh_session("f-fresh".into(), 3600)
        .await
        .unwrap();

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
    // client is never "fresh": the rejection is the answer, however
    // recent the restored sign-in stamp.
    {
        let mut session = slot.write().await;
        session.mark_password_rejected();
        resume(&mut session, now);
        assert!(session.client.is_authenticated());
    }
    assert_eq!(
        core.ensure_fresh_session("f-rejected".into(), 3600).await,
        Err(CoreError::InvalidCredentials)
    );
    let _ = fs::remove_dir_all(&dir);
}

/// `keep_regno` in the RAM demo preview must not save the demo username
/// as a regno over the real student's files, and signing out of the
/// preview restores the real student untouched.
#[tokio::test]
async fn demo_preview_never_overwrites_the_saved_account() {
    let (core, _memory, dir, _erp) = turn_core("demo-preview", Arc::new(RefusingTransport), false);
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
    let slot = core.current().unwrap();
    core.keep_regno(&slot).await;
    assert_eq!(core.saved_username().as_deref(), Some("22BCE0001"));
    assert_eq!(core.saved_regno().as_deref(), Some("22BCE0001"));

    // Signing out of the preview restores the real student untouched.
    core.sign_out("f-out".into(), false).await;
    assert!(!core.is_demo_preview());
    assert_eq!(core.student().as_deref(), Some("22BCE0001"));
    assert_eq!(core.saved_username().as_deref(), Some("22BCE0001"));

    let _ = fs::remove_dir_all(&dir);
}

/// The MasterSoft login dance on a scripted transport: invented
/// credentials, no network, the real ERP is never contacted.
mod erp_login {
    use super::*;
    use std::sync::Arc;

    use erp_client::mock::ScriptedTransport;
    use erp_proto::http::Method;

    use crate::events::SecretBox as _;
    use crate::test_edge::MemorySecrets;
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

    /// [`core_with`] with a secret box, so the attempt gate seals to it.
    fn core_with_secrets(
        name: &str,
        transport: Arc<ScriptedTransport>,
        secrets: Arc<MemorySecrets>,
    ) -> (Arc<Core>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "mmate-core-erp-login-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let core = core_restarted(&dir, transport, secrets);
        (core, dir)
    }

    /// A fresh core over an existing dir and secret box: the next
    /// process after a death, with nothing in memory carried over.
    fn core_restarted(
        dir: &std::path::Path,
        transport: Arc<ScriptedTransport>,
        secrets: Arc<MemorySecrets>,
    ) -> Arc<Core> {
        Core::for_test_on(
            dir,
            Shared {
                erp_test_transport: Some(transport),
                secrets: Some(secrets),
                ..Shared::default()
            },
        )
        .into_arc()
    }

    /// GET / -> login page -> captcha image. Cookies: one host-only,
    /// one parent-domain accepted and pinned host-only.
    fn script_challenge(transport: &ScriptedTransport) {
        transport.push_redirect(
            "/login",
            vec![
                "pre=mock-pre; Path=/; HttpOnly".to_string(),
                "shared=mock-shared; Domain=mastersofterp.in; Path=/".to_string(),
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
        // Mixed case with stray spaces: trim only, case preserved
        // verbatim to ERP (IDs are case-sensitive), never upper-cased.
        script_challenge(&transport);
        let fetch = core
            .fetch_login_challenge("f".into(), "  Mock0000001  ".into(), "mock-password".into())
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
        assert_eq!(core.student().as_deref(), Some("Mock0000001"));
        assert_eq!(core.saved_username().as_deref(), Some("Mock0000001"));
        assert_eq!(transport.remaining(), 0);

        // Exactly one POST, host-pinned, carrying the discovered fields
        // and the parent-domain cookie pinned host-only (sent to the
        // pinned host, never to the parent or a sibling tenant); no
        // payment URL was ever requested.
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
        assert!(body.contains("txtUserId=Mock0000001"), "{body}");
        assert!(body.contains("txtCaptcha=Ab3dE"), "{body}");
        assert!(body.contains("chkRememberMe=on"), "{body}");
        let cookie = post
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        assert!(cookie.contains("pre=mock-pre"), "{cookie}");
        assert!(
            cookie.contains("shared=mock-shared"),
            "parent-domain cookie must ride to the pinned host: {cookie}"
        );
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
        // One-call path too: trim only, mixed case preserved verbatim.
        let done = core
            .sign_in("f".into(), "  Mock0000001  ".into(), "mock-password".into())
            .await
            .unwrap();
        assert_eq!(done, SignIn::Done);
        assert_eq!(core.saved_username().as_deref(), Some("Mock0000001"));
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

    /// Process death is not a budget reset: the wrong captcha's
    /// cooldown is sealed at submit, and the next process — fresh
    /// core, same dir and secret box — restores it, refusing the
    /// retry before anything is sent.
    #[tokio::test]
    async fn cooldown_and_budget_survive_process_death() {
        let secrets = Arc::new(MemorySecrets::default());
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with_secrets("death", transport.clone(), secrets.clone());
        script_challenge(&transport);
        core.fetch_login_challenge("f".into(), "MOCK0000001".into(), "mock-password".into())
            .await
            .unwrap();
        transport.push_html(&format!("<p>Captcha entered is incorrect</p>{LOGIN_PAGE}"));
        let wrong = core.submit_login("f".into(), "zzzzz".into(), false).await;
        assert!(matches!(wrong, Err(CoreError::Other { .. })), "{wrong:?}");
        assert_eq!(transport.count_method(Method::Post), 1);

        // The failure is sealed, not just remembered.
        let sealed = secrets
            .open(crate::ERP_GATE_SECRET.into())
            .unwrap()
            .expect("gate sealed at submit");
        let gate: erp_proto::auth::AttemptGate = serde_json::from_slice(&sealed).unwrap();
        assert_eq!(gate.consecutive_credential_failures(), 1);
        assert!(gate.cooldown_until_unix() > 0);
        drop(core);

        // The next process restores it: a fresh challenge and an
        // immediate submit are refused by the gate, sending nothing.
        let transport = Arc::new(ScriptedTransport::new());
        let core = core_restarted(&dir, transport.clone(), secrets);
        script_challenge(&transport);
        core.fetch_login_challenge("f".into(), "MOCK0000001".into(), "mock-password".into())
            .await
            .unwrap();
        let cooled = core.submit_login("f".into(), "Ab3dE".into(), false).await;
        assert!(matches!(cooled, Err(CoreError::Other { .. })), "{cooled:?}");
        assert_eq!(
            transport.count_method(Method::Post),
            0,
            "restart reset nothing"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A `Shared` whose gate seals to `secrets`: one process, for the
    /// gate-persistence units below.
    fn shared_with_secrets(secrets: Arc<MemorySecrets>) -> Shared {
        Shared {
            secrets: Some(secrets),
            ..Shared::default()
        }
    }

    /// A gate with `failures` credential failures recorded, the last
    /// at `now` (each earlier one a cooldown before the next).
    fn gate_with_failures(failures: u32, now: u64) -> erp_proto::auth::AttemptGate {
        let mut gate = erp_proto::auth::AttemptGate::new();
        let mut at = now.saturating_sub(u64::from(failures) * 3600);
        for _ in 0..failures {
            at += 3600;
            let permit = gate.begin(true, at).unwrap();
            gate.record_failure(permit, erp_proto::auth::FailureKind::CaptchaWrong, None, at);
        }
        gate
    }

    #[test]
    fn sealed_gate_restores_once_and_never_twice() {
        let secrets = Arc::new(MemorySecrets::default());
        let now = u64::try_from(shared_with_secrets(secrets.clone()).unix_now()).unwrap();
        shared_with_secrets(secrets.clone()).keep_erp_gate(&gate_with_failures(1, now));

        let restarted = shared_with_secrets(secrets);
        let gate = restarted.take_erp_gate().expect("sealed gate restored");
        assert_eq!(gate.consecutive_credential_failures(), 1);
        assert!(gate.cooldown_until_unix() > now, "cooldown restored");
        assert!(
            restarted.take_erp_gate().is_none(),
            "the sealed copy never seeds a second client"
        );
    }

    #[test]
    fn a_kept_gate_supersedes_the_sealed_copy_and_is_taken_once() {
        let secrets = Arc::new(MemorySecrets::default());
        let now = u64::try_from(shared_with_secrets(secrets.clone()).unix_now()).unwrap();
        shared_with_secrets(secrets.clone()).keep_erp_gate(&gate_with_failures(1, now));

        // This process harvests a newer gate before any take: the
        // sealed older one must not come back after it is taken.
        let shared = shared_with_secrets(secrets);
        shared.keep_erp_gate(&gate_with_failures(2, now));
        let gate = shared.take_erp_gate().expect("kept gate taken");
        assert_eq!(gate.consecutive_credential_failures(), 2);
        assert!(shared.take_erp_gate().is_none());
    }

    #[test]
    fn an_attempt_in_flight_at_death_recovers_with_the_base_cooldown() {
        let secrets = Arc::new(MemorySecrets::default());
        let shared = shared_with_secrets(secrets.clone());
        let now = u64::try_from(shared.unix_now()).unwrap();
        let gate = erp_proto::auth::AttemptGate::new();
        shared.persist_erp_gate_attempt(&gate, now);
        assert!(!gate.attempt_in_flight(), "the live gate is untouched");

        // Death mid-POST: the outcome is unknown, ERP may have counted
        // it, so the restored gate cools down instead of reopening.
        let gate = shared_with_secrets(secrets)
            .take_erp_gate()
            .expect("sealed gate restored");
        assert!(!gate.attempt_in_flight());
        assert_eq!(gate.consecutive_credential_failures(), 0);
        assert!(gate.cooldown_until_unix() > now, "base cooldown applies");
        assert!(gate.cooldown_until_unix() <= now + 30);
    }

    #[test]
    fn a_success_reset_is_sealed_over_the_failure_budget() {
        let secrets = Arc::new(MemorySecrets::default());
        let shared = shared_with_secrets(secrets.clone());
        let now = u64::try_from(shared.unix_now()).unwrap();
        // One failure an hour ago: its cooldown has elapsed.
        let mut gate = gate_with_failures(1, now - 3600);
        shared.keep_erp_gate(&gate);
        let permit = gate.begin(true, now).unwrap();
        gate.record_success(permit);
        shared.persist_erp_gate(&gate);

        let gate = shared_with_secrets(secrets)
            .take_erp_gate()
            .expect("sealed gate restored");
        assert_eq!(gate.consecutive_credential_failures(), 0);
        assert_eq!(gate.cooldown_until_unix(), 0);
    }

    #[test]
    fn a_corrupt_sealed_gate_is_dropped_and_sealed_over() {
        let secrets = Arc::new(MemorySecrets::default());
        secrets
            .seal(crate::ERP_GATE_SECRET.into(), b"not a gate".to_vec())
            .unwrap();
        let shared = shared_with_secrets(secrets.clone());
        assert!(shared.take_erp_gate().is_none(), "never guessed");

        let now = u64::try_from(shared.unix_now()).unwrap();
        shared.keep_erp_gate(&gate_with_failures(1, now));
        let gate = shared_with_secrets(secrets)
            .take_erp_gate()
            .expect("fresh gate sealed over the corrupt copy");
        assert_eq!(gate.consecutive_credential_failures(), 1);
    }

    #[test]
    fn an_unreadable_sealed_gate_is_never_sealed_over() {
        let secrets = Arc::new(MemorySecrets::default());
        let now = u64::try_from(shared_with_secrets(secrets.clone()).unix_now()).unwrap();
        shared_with_secrets(secrets.clone()).keep_erp_gate(&gate_with_failures(1, now));

        // The Keystore cannot open just now: this process runs on a
        // fresh gate, but sealing it would erase the unread budget.
        secrets.2.store(true, std::sync::atomic::Ordering::Relaxed);
        let shared = shared_with_secrets(secrets.clone());
        assert!(shared.take_erp_gate().is_none());
        shared.keep_erp_gate(&erp_proto::auth::AttemptGate::new());
        shared.persist_erp_gate(&erp_proto::auth::AttemptGate::new());

        secrets.2.store(false, std::sync::atomic::Ordering::Relaxed);
        let gate = shared_with_secrets(secrets)
            .take_erp_gate()
            .expect("the unread budget survived");
        assert_eq!(gate.consecutive_credential_failures(), 1);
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

    /// Student Complete Detail parent page: the tab anchors a tab
    /// fetch resolves by label (hrefs invented, in-memory only).
    const TABS_PAGE: &str = r#"<!DOCTYPE html><html><body>
<div>Academic</div><div>Student Related</div>
<a href="/enc-session-1/student-complete-detail">Student Complete Detail</a>
<a href="/enc-session-1/tab/personal">Personal Details</a>
<a href="/enc-session-1/tab/fees">Fees Details</a>
<a href="/enc-session-1/tab/course-registered">Course Registered</a>
<a href="/enc-session-1/tab/attendance">Attendance Details</a>
<a href="/enc-session-1/tab/internal-marks">Internal Marks</a>
<a href="/enc-session-1/tab/results">Result Details</a>
</body></html>"#;

    async fn sign_in_mock(core: &Core, transport: &ScriptedTransport, username: &str) {
        script_challenge(transport);
        core.fetch_login_challenge("f".into(), username.into(), "mock-password".into())
            .await
            .unwrap();
        script_success(transport);
        core.submit_login("f".into(), "Ab3dE".into(), false)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn real_fetch_files_owner_stamped_envelope_for_whoever_logged_in() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("real-fetch", transport.clone());
        sign_in_mock(&core, &transport, "MOCK0000001").await;

        // Fees tab: parent page, then the fees fixture itself.
        transport.push_html(TABS_PAGE);
        transport.push_html(include_str!("../../../erp-proto/fixtures/fees.html"));
        let fees = core.fetch_fees("f".into()).await.unwrap();
        assert!(!fees.rows.is_empty(), "real fees rows served");
        assert!(core.cached_fees("f".into()).is_some(), "envelope filed");
        assert_eq!(transport.remaining(), 0);
        assert!(
            transport
                .requests()
                .iter()
                .all(|r| !r.url.contains("payment")),
            "payment pages are never navigated"
        );
        // Owner-stamped, username itself nowhere in the envelope.
        let raw = fs::read_to_string(dir.join("erp-pages/real/fees.json")).unwrap();
        assert!(raw.contains("\"owner\""), "{raw}");
        assert!(!raw.contains("MOCK0000001"), "username not stored: {raw}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// QUARANTINED mock-fixture assertion (FIX E, 23 Dec 2026):
    /// the attendance rows below come from the invented
    /// `data-mock-*` fixtures, not from any real MasterSoft page.
    /// Fix A: with no term stored, the fetch does not run
    /// discovery first and does not refuse — it fetches the page
    /// itself and files termless under `~current` (stamp `None`),
    /// and the cached read serves it with no term known. Real
    /// discovery composition is pinned by
    /// `tests_fix_e::real_shape_discovery_course_attendance_marks_composes_iii_december_2026`.
    #[tokio::test]
    async fn quarantined_mock_fixture_termless_fetch_stores_and_serves() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("termless-fetch", transport.clone());
        sign_in_mock(&core, &transport, "MOCK0000001").await;
        assert!(core.erp_current_term().is_none(), "no term stored yet");

        // Attendance tab only (parent + fixture): no Course
        // Registered discovery fetch precedes it.
        transport.push_html(TABS_PAGE);
        transport.push_html(include_str!("../../../erp-proto/fixtures/attendance.html"));
        let attendance = core.fetch_attendance("f".into()).await.unwrap();
        assert!(!attendance.courses.is_empty());
        assert!(
            core.erp_current_term().is_none(),
            "label stays optional: no term guessed or stored"
        );
        assert!(
            dir.join("erp-pages/real/~current/attendance.json").exists(),
            "filed under the termless bucket"
        );
        assert!(core.cached_attendance("f".into()).is_some());
        assert_eq!(transport.remaining(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn profile_photo_fetches_for_signed_in_student_only() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("profile-photo", transport.clone());
        // Signed out: fail-soft None, nothing sent.
        assert!(
            core.fetch_profile_photo("f".into())
                .await
                .unwrap()
                .is_none()
        );
        assert!(transport.requests().is_empty());

        sign_in_mock(&core, &transport, "MOCK0000001").await;
        transport.push_html(TABS_PAGE);
        transport.push_html(
            "<html><body><div class=\"card\"><div class=\"card-header\">Student Information</div>\
             <img id=\"imgStudentPhoto\" alt=\"Student Photo\" \
             src=\"/enc-session-1/photo?id=MOCK-TOKEN\">\
             <table><tr><td>Student Name</td><td>Mock Student</td></tr></table>\
             </div></body></html>",
        );
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        transport.push_response(
            200,
            vec![("Content-Type".to_string(), "image/jpeg".to_string())],
            Vec::new(),
            jpeg.clone(),
        );
        let photo = core
            .fetch_profile_photo("f".into())
            .await
            .unwrap()
            .expect("photo present");
        assert_eq!(photo.bytes, jpeg);
        assert_eq!(transport.remaining(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The login-bounce veto in `erp_get_html` is marker-based
    /// (`txt_password` / `btnLogin` / `txtcaptcha`), not "any
    /// password input": a signed-in profile page carrying a
    /// change-password modal still yields its photo, while a
    /// bounce to the actual login form still yields nothing —
    /// and never reaches the photo fetch.
    #[tokio::test]
    async fn profile_photo_survives_change_password_modal_but_not_login_bounce() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("profile-photo-modal", transport.clone());
        sign_in_mock(&core, &transport, "MOCK0000001").await;

        // Profile page + change-password modal (old/new/confirm
        // password inputs, its own button): not a login bounce.
        transport.push_html(TABS_PAGE);
        transport.push_html(
            "<html><body><div class=\"card\"><div class=\"card-header\">Student Information</div>\
             <img id=\"imgStudentPhoto\" alt=\"Student Photo\" \
             src=\"/enc-session-1/photo?id=MOCK-TOKEN\">\
             <table><tr><td>Student Name</td><td>Mock Student</td></tr></table></div>\
             <div id=\"changePasswordModal\"><form method=\"post\">\
             <input type=\"password\" name=\"txtOldPassword\" id=\"txtOldPassword\">\
             <input type=\"password\" name=\"txtNewPassword\" id=\"txtNewPassword\">\
             <input type=\"password\" name=\"txtConfirmPassword\" id=\"txtConfirmPassword\">\
             <input type=\"submit\" name=\"btnChangePassword\" value=\"Change\">\
             </form></div></body></html>",
        );
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        transport.push_response(
            200,
            vec![("Content-Type".to_string(), "image/jpeg".to_string())],
            Vec::new(),
            jpeg.clone(),
        );
        let photo = core
            .fetch_profile_photo("f".into())
            .await
            .unwrap()
            .expect("change-password modal must not veto the profile page");
        assert_eq!(photo.bytes, jpeg);
        assert_eq!(transport.remaining(), 0);

        // Bounce to the actual login form (captured markers):
        // no photo, and the scripted photo answer stays
        // unconsumed — the veto fires before any photo fetch,
        // even though the bounce page carries a photo element.
        transport.push_html(TABS_PAGE);
        transport.push_html(
            "<html><body><form method=\"post\">\
             <img id=\"imgStudentPhoto\" alt=\"Student Photo\" \
             src=\"/enc-session-1/photo?id=MOCK-TOKEN\">\
             <input type=\"text\" name=\"txt_username\" id=\"txt_username\">\
             <input type=\"password\" name=\"txt_password\" id=\"txt_password\">\
             <input type=\"text\" name=\"txtcaptcha\" id=\"txtcaptcha\">\
             <a id=\"btnLogin\" href=\"javascript:__doPostBack('btnLogin','')\">Sign In</a>\
             </form></body></html>",
        );
        transport.push_response(
            200,
            vec![("Content-Type".to_string(), "image/jpeg".to_string())],
            Vec::new(),
            jpeg,
        );
        assert!(
            core.fetch_profile_photo("f".into())
                .await
                .unwrap()
                .is_none(),
            "login bounce yields no photo"
        );
        assert_eq!(
            transport.remaining(),
            1,
            "photo fetch never sent on a login bounce"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn next_student_never_inherits_cache_docs_or_inbox() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("isolation-switch", transport.clone());
        sign_in_mock(&core, &transport, "MOCK0000001").await;
        transport.push_html(TABS_PAGE);
        transport.push_html(include_str!("../../../erp-proto/fixtures/fees.html"));
        core.fetch_fees("f".into()).await.unwrap();
        assert!(core.cached_fees("f".into()).is_some());
        // Docs library + inbox entries for student 1.
        fs::create_dir_all(dir.join("docs")).unwrap();
        fs::write(dir.join("docs/index.json"), "{}").unwrap();
        core.record_inbox_changes(
            crate::erp_bridge::cache_io::CacheNamespace::Real,
            vec![crate::erp_bridge::sweep::InboxChange::NewNotice {
                id: Some("n1".into()),
                title: "Mock notice".into(),
                date: None,
            }],
        );
        assert_eq!(core.changes("f".into()).len(), 1);

        core.sign_out("f-out".into(), false).await;
        assert!(!dir.join("docs").exists(), "docs torn down on sign-out");
        assert!(!dir.join("erp-pages").exists(), "erp cache torn down");

        sign_in_mock(&core, &transport, "MOCK0000002").await;
        assert!(core.cached_fees("f".into()).is_none(), "no inherited fees");
        assert!(core.docs("f".into()).is_empty(), "no inherited docs");
        assert!(core.changes("f".into()).is_empty(), "no inherited inbox");
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn orphan_cache_without_saved_account_is_torn_down_before_install() {
        // HIGH-2/MEDIUM-3: no saved username, but a previous
        // student's cache + docs survive on disk. The next login
        // tears them down before installing, never inherits them.
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("orphan-teardown", transport.clone());
        fs::create_dir_all(dir.join("erp-pages/real")).unwrap();
        fs::write(dir.join("erp-pages/real/fees.json"), "{}").unwrap();
        fs::create_dir_all(dir.join("docs")).unwrap();
        fs::write(dir.join("docs/index.json"), "{}").unwrap();
        assert!(core.saved_username().is_none());
        assert!(core.previous_student_teardown_needed("MOCK0000002"));

        sign_in_mock(&core, &transport, "MOCK0000002").await;
        assert!(!dir.join("erp-pages/real/fees.json").exists());
        assert!(!dir.join("docs").exists());
        assert!(core.cached_fees("f".into()).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn orphan_semester_files_without_saved_account_are_torn_down_before_install() {
        // A teardown that died after the ERP cache / Docs left but
        // before the semester files: no saved username, no cache,
        // no docs - only the previous student's pick (or list).
        // Either file alone must still trigger the teardown, or
        // the next login inherits that pick.
        for (name, file, contents) in [
            ("orphan-semester-pick", "semester.json", "\"AP2026271\""),
            (
                "orphan-semester-list",
                "semesters.json",
                "{\"semesters\":[{\"id\":\"AP2026271\",\"name\":\"Fall 2026\"}],\"update_time\":1}",
            ),
        ] {
            let transport = Arc::new(ScriptedTransport::new());
            let (core, dir) = core_with(name, transport.clone());
            fs::write(dir.join(file), contents).unwrap();
            assert!(core.saved_username().is_none(), "{file}");
            assert!(
                core.previous_student_teardown_needed("MOCK0000002"),
                "orphan {file} alone must need teardown"
            );

            sign_in_mock(&core, &transport, "MOCK0000002").await;
            assert!(
                !dir.join(file).exists(),
                "orphan {file} kept for the next student"
            );
            let _ = fs::remove_dir_all(&dir);
        }
    }

    #[tokio::test]
    async fn erp_refresh_all_skips_demo_and_signed_out() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("sweep-skip", transport.clone());
        assert!(
            core.erp_refresh_all("f".into(), false)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            transport.requests().is_empty(),
            "signed-out sweep sends nothing"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn erp_refresh_all_runs_real_sweep_and_returns_client() {
        // No scripted page answers after login: discovery and every
        // due fetch fail page-class, the sweep still reports (never
        // aborts into a credential replay), no payment URL is
        // requested, and the client comes back to the session.
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("sweep-real", transport.clone());
        sign_in_mock(&core, &transport, "MOCK0000001").await;
        let report = core
            .erp_refresh_all("f".into(), true)
            .await
            .unwrap()
            .expect("real sweep ran");
        assert!(
            report.stored + report.kept + report.failed + report.skipped > 0,
            "{report:?}"
        );
        assert!(
            transport
                .requests()
                .iter()
                .all(|r| !r.url.contains("payment")),
            "payment pages are never navigated"
        );
        // Client returned: a normal fetch still works after.
        transport.push_html(TABS_PAGE);
        transport.push_html(include_str!("../../../erp-proto/fixtures/fees.html"));
        assert!(core.fetch_fees("f".into()).await.is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    /// After a real sign-in the semester gate must not dead-end on
    /// the legacy list fetch (wrong origin): the list is the
    /// current term ERP itself names, already picked, so the shell
    /// can leave the picker.
    ///
    /// QUARANTINED mock-fixture assertion (FIX E, 23 Dec 2026):
    /// `Sem 5 (2026-27)` below is the invented `data-mock-*`
    /// fixture's label, not a real MasterSoft term (real: III /
    /// DECEMBER 2026, FIX H). Gate plumbing only; the real-shape
    /// discovery proof is in `tests_fix_e`.
    #[tokio::test]
    async fn quarantined_mock_fixture_fetch_semesters_names_and_picks_mock_sem5() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("semester-gate", transport.clone());
        sign_in_mock(&core, &transport, "MOCK0000001").await;
        assert!(core.selected_semester().is_none(), "no pick yet");

        // Term discovery: Course Registered parent + fixture.
        transport.push_html(TABS_PAGE);
        transport.push_html(include_str!(
            "../../../erp-proto/fixtures/course_registered.html"
        ));
        let semesters = core.fetch_semesters("f".into()).await.unwrap();
        assert_eq!(semesters.items.len(), 1, "{semesters:?}");
        assert_eq!(semesters.items[0].name, "Sem 5 (2026-27)");
        assert_eq!(
            semesters.selected.as_deref(),
            Some(semesters.items[0].id.as_str()),
            "the one term is picked, not left for the picker"
        );
        assert_eq!(
            core.selected_semester().as_deref(),
            Some(semesters.items[0].id.as_str())
        );
        assert_eq!(
            core.cached_semesters("f".into())
                .and_then(|cached| cached.selected)
                .as_deref(),
            Some(semesters.items[0].id.as_str()),
            "the pick survives in the cached list"
        );
        assert!(
            transport
                .requests()
                .iter()
                .all(|r| r.url.starts_with(crate::transport::ERP_ORIGIN)),
            "no legacy-origin request: {:?}",
            transport
                .requests()
                .iter()
                .map(|r| &r.url)
                .collect::<Vec<_>>()
        );
        assert_eq!(transport.remaining(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A restart restores the saved session's cookies into the ERP
    /// client too: it must not come back `SignedOut` over a live
    /// jar (every bridge fetch/sweep then demanded a manual
    /// sign-in). Adopted cookies are validated by the first fetch,
    /// and no credential is replayed.
    #[tokio::test]
    async fn restart_adopts_saved_cookies_into_the_erp_client() {
        let transport = Arc::new(ScriptedTransport::new());
        let (core, dir) = core_with("restart-adopt", transport.clone());
        sign_in_mock(&core, &transport, "MOCK0000001").await;
        drop(core);

        // The next process over the same data folder.
        let transport = Arc::new(ScriptedTransport::new());
        let core = Core::open(
            "f-open".into(),
            dir.to_string_lossy().into_owned(),
            dir.to_string_lossy().into_owned(),
            Shared {
                erp_test_transport: Some(transport.clone()),
                ..Shared::default()
            },
        )
        .unwrap();
        assert_eq!(core.student().as_deref(), Some("MOCK0000001"));
        let slot = core.current().unwrap();
        {
            let session = slot.read().await;
            let erp = session.erp.as_ref().expect("erp client restored");
            assert_eq!(
                erp.state(),
                erp_client::SessionState::Unknown,
                "restored cookies adopted, awaiting validation"
            );
        }
        // The first fetch validates the adopted jar (landing page
        // rebuilds the menu a restart does not restore) and serves.
        transport.push_html(DASHBOARD_PAGE);
        transport.push_html(TABS_PAGE);
        transport.push_html(include_str!("../../../erp-proto/fixtures/fees.html"));
        assert!(!core.fetch_fees("f".into()).await.unwrap().rows.is_empty());
        assert_eq!(
            transport.count_method(Method::Post),
            0,
            "no credential replay on restart"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The shared-store half of the same restore: `session.json`
    /// carries no cookies (the store holds them), and the ERP
    /// client adopts them from the store once it is this
    /// session's — the production shape on Android.
    #[tokio::test]
    async fn restart_adopts_shared_store_cookies_into_the_erp_client() {
        use crate::CookiePort as _;

        let dir =
            std::env::temp_dir().join(format!("mmate-core-restart-shared-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (memory, shared_cookies) = crate::store::cookies::tests::with_shared();
        memory.set_cookies(
            format!("{}/", crate::transport::ERP_ORIGIN),
            vec!["sid=mock-session; Path=/; Secure".into()],
        );
        let transport = Arc::new(ScriptedTransport::new());
        let core = Core::for_test_on(
            &dir,
            Shared {
                cookies: shared_cookies,
                erp_test_transport: Some(transport),
                ..Shared::default()
            },
        )
        .into_arc();
        core.write_account(
            &Account {
                username: "MOCK0000001".into(),
                password: "mock-password".into(),
                registration_number: None,
            },
            false,
        );
        fs::write(
            dir.join(SESSION),
            r#"{"username":"MOCK0000001","saved_at_epoch_ms":1,"cookies":null,"csrf_token":null,"registration_number":null}"#,
        )
        .unwrap();
        let (signed, pending) = core.prepare_restore_saved().unwrap();
        let crate::Signed::In { slot, .. } = signed else {
            panic!("saved account not restored");
        };
        core.finish_restore_cookies(pending.unwrap(), slot.try_write().as_deref_mut());
        let session = slot.read().await;
        assert_eq!(
            session.erp.as_ref().expect("erp client").state(),
            erp_client::SessionState::Unknown,
            "shared-store cookies adopted into the ERP client"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
