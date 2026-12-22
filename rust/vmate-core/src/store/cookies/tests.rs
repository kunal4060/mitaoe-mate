use super::*;

/// A shared store in memory that counts its clears and flushes.
#[derive(Default)]
pub(crate) struct Memory {
    pub(crate) jar: ResettableJar,
    pub(crate) clears: Mutex<u32>,
    pub(crate) flushes: Mutex<u32>,
}

impl CookiePort for Memory {
    fn cookie(&self, url: String) -> Option<String> {
        self.jar.header_for(&url)
    }
    fn set_cookies(&self, url: String, set_cookies: Vec<String>) {
        self.jar
            .set_cookies(set_cookies.iter().map(String::as_str), &url);
    }
    fn clear(&self) {
        *lock(&self.clears) += 1;
        self.jar.clear();
    }
    fn flush(&self) {
        *lock(&self.flushes) += 1;
    }
}

/// A fresh shared store, and the core state that holds it.
pub(crate) fn with_shared() -> (Arc<Memory>, Shared) {
    let memory = Arc::new(Memory::default());
    (memory.clone(), Shared::new(memory))
}

const VTOP: &str = "https://vtop.example.in/vtop/content";

fn test_clock() -> Arc<dyn VtopClock> {
    Arc::new(vtop_client::SystemClock)
}

#[test]
fn only_the_active_session_uses_the_shared_store() {
    let (memory, shared) = with_shared();
    memory
        .jar
        .add_cookie_str("JSESSIONID=web; Path=/vtop", VTOP);

    // A sign-in collects its cookies apart; the store keeps the signed-in session's.
    let signing_in = SessionCookies::new(test_clock());
    signing_in.set_cookies(VTOP, &["JSESSIONID=new; Path=/vtop"]);
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=web")
    );

    // Restored at launch: the store's cookies stay and are this session's.
    let restored = SessionCookies::new(test_clock());
    restored.activate(&shared, false);
    assert!(restored.is_shared());
    assert_eq!(restored.header_for(VTOP).as_deref(), Some("JSESSIONID=web"));
    restored.set_cookies(VTOP, &["SERVERID=s1; Path=/"]);
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=web; SERVERID=s1")
    );

    // The sign-in is installed: its cookies replace the store's, the one before sees none
    // and can no longer clear or overwrite them.
    signing_in.activate(&shared, true);
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=new")
    );
    assert!(!restored.is_shared());
    assert_eq!(restored.header_for(VTOP), None);
    restored.set_cookies(VTOP, &["JSESSIONID=old; Path=/vtop"]);
    restored.clear();
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=new")
    );

    shared.sign_out();
    assert_eq!(memory.cookie(VTOP.into()), None);
    assert!(!signing_in.is_shared());
}

#[test]
fn without_a_shared_store_a_session_keeps_its_own_jar() {
    let cookies = SessionCookies::new(test_clock());
    cookies.activate(&Shared::default(), true);
    cookies.set_cookies(VTOP, &["JSESSIONID=a; Path=/vtop"]);
    assert!(!cookies.is_shared());
    assert_eq!(cookies.header_for(VTOP).as_deref(), Some("JSESSIONID=a"));
}

#[test]
fn activate_drops_place_lock_before_calling_cookie_port() {
    let session_slot: Arc<Mutex<Option<Arc<SessionCookies>>>> = Arc::default();
    struct ReentrantPort(Arc<Mutex<Option<Arc<SessionCookies>>>>);
    impl CookiePort for ReentrantPort {
        fn cookie(&self, _url: String) -> Option<String> {
            None
        }
        fn set_cookies(&self, _url: String, _cookies: Vec<String>) {
            // Re-entering SessionCookies during activate must not deadlock.
            if let Some(session) = self.0.lock().unwrap().as_ref() {
                assert!(session.is_shared());
            }
        }
        fn clear(&self) {}
        fn flush(&self) {}
    }
    let port = Arc::new(ReentrantPort(session_slot.clone()));
    let shared = Shared::new(port);
    let session = SessionCookies::new(test_clock());
    session.set_cookies(VTOP, &["JSESSIONID=reenter; Path=/vtop"]);
    *session_slot.lock().unwrap() = Some(session.clone());
    session.activate(&shared, true);
    assert!(session.is_shared());
}

/// A store whose first `set_cookies` blocks inside the port call until released, so a
/// test can hold a mutation in flight while a transition tries to run.
struct BlockingSet {
    memory: Memory,
    entered: std::sync::mpsc::Sender<()>,
    release: Mutex<std::sync::mpsc::Receiver<()>>,
    armed: Mutex<bool>,
}

impl BlockingSet {
    fn new() -> (
        Arc<Self>,
        Shared,
        std::sync::mpsc::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release) = std::sync::mpsc::channel();
        let port = Arc::new(Self {
            memory: Memory::default(),
            entered,
            release: Mutex::new(release),
            armed: Mutex::new(true),
        });
        let shared = Shared::new(port.clone());
        (port, shared, entered_rx, release_tx)
    }
}

impl CookiePort for BlockingSet {
    fn cookie(&self, url: String) -> Option<String> {
        self.memory.cookie(url)
    }
    fn set_cookies(&self, url: String, set_cookies: Vec<String>) {
        let block = std::mem::replace(&mut *lock(&self.armed), false);
        if block {
            self.entered.send(()).unwrap();
            lock(&self.release).recv().unwrap();
        }
        self.memory.set_cookies(url, set_cookies);
    }
    fn clear(&self) {
        self.memory.clear();
    }
    fn flush(&self) {}
}

/// Spawns a transition, gives it its chance to (incorrectly) finish while an
/// operation is held in flight, and asserts it is still waiting for the gate.
/// The handshake comes first: without it the negative wait can pass vacuously
/// on a loaded runner just because the thread had not been scheduled yet
/// (the same trap `session::tests::assert_still_waiting` documents).
fn spawn_transition<T: Send + 'static>(
    transition: impl FnOnce() -> T + Send + 'static,
) -> std::thread::JoinHandle<T> {
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        transition()
    });
    started_rx.recv().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(
        !handle.is_finished(),
        "transition ran past an in-flight cookie operation"
    );
    handle
}

#[test]
fn sign_out_waits_for_an_in_flight_set_then_wipes_it() {
    let (port, shared, entered, release) = BlockingSet::new();
    let shared = Arc::new(shared);
    let session = SessionCookies::new(test_clock());
    session.activate(&shared, false);

    let setting = {
        let session = session.clone();
        std::thread::spawn(move || {
            session.set_cookies(VTOP, &["JSESSIONID=live; Path=/vtop"]);
        })
    };
    entered.recv().unwrap();
    let signing_out = {
        let shared = shared.clone();
        spawn_transition(move || shared.sign_out())
    };
    release.send(()).unwrap();
    setting.join().unwrap();
    signing_out.join().unwrap();
    assert_eq!(port.cookie(VTOP.into()), None);
    assert!(!session.is_shared());
}

#[test]
fn clear_waits_for_an_in_flight_set_then_wipes_it() {
    let (port, shared, entered, release) = BlockingSet::new();
    let session = SessionCookies::new(test_clock());
    session.activate(&shared, false);

    let setting = {
        let session = session.clone();
        std::thread::spawn(move || {
            session.set_cookies(VTOP, &["JSESSIONID=live; Path=/vtop"]);
        })
    };
    entered.recv().unwrap();
    let clearing = {
        let session = session.clone();
        spawn_transition(move || session.clear())
    };
    release.send(()).unwrap();
    setting.join().unwrap();
    clearing.join().unwrap();
    assert_eq!(port.cookie(VTOP.into()), None);

    // The same session storing again after its clear (a re-login) still lands.
    session.set_cookies(VTOP, &["JSESSIONID=fresh; Path=/vtop"]);
    assert_eq!(
        port.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=fresh")
    );
}

#[test]
fn sign_out_waits_for_an_in_flight_activate_carry_then_wipes_it() {
    let (port, shared, entered, release) = BlockingSet::new();
    let shared = Arc::new(shared);
    let session = SessionCookies::new(test_clock());
    session.set_cookies(VTOP, &["JSESSIONID=carried; Path=/vtop"]);

    let activating = {
        let session = session.clone();
        let shared = shared.clone();
        std::thread::spawn(move || session.activate(&shared, true))
    };
    entered.recv().unwrap();
    let signing_out = {
        let shared = shared.clone();
        spawn_transition(move || shared.sign_out())
    };
    release.send(()).unwrap();
    activating.join().unwrap();
    signing_out.join().unwrap();
    assert_eq!(port.cookie(VTOP.into()), None);
    assert!(!session.is_shared());
}

#[test]
fn a_mutation_captured_before_a_transition_is_dropped() {
    let (memory, shared) = with_shared();
    let first = SessionCookies::new(test_clock());
    first.activate(&shared, false);
    first.set_cookies(VTOP, &["JSESSIONID=first; Path=/vtop"]);
    // Captured while `first` was active, applied only after it was replaced: the
    // delayed set must not resurrect its cookies, nor the delayed clear wipe the
    // session that replaced it.
    let stale_set = first.shared_snapshot().unwrap();
    let stale_clear = first.shared_snapshot().unwrap();

    let second = SessionCookies::new(test_clock());
    second.set_cookies(VTOP, &["JSESSIONID=second; Path=/vtop"]);
    second.activate(&shared, true);
    first.set_shared(
        stale_set,
        VTOP.into(),
        vec!["JSESSIONID=stale; Path=/vtop".into()],
    );
    first.clear_shared(stale_clear);
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=second")
    );

    // Same across a sign-out, and across the active session's own clear.
    let before_sign_out = second.shared_snapshot().unwrap();
    shared.sign_out();
    second.set_shared(
        before_sign_out,
        VTOP.into(),
        vec!["JSESSIONID=stale; Path=/vtop".into()],
    );
    assert_eq!(memory.cookie(VTOP.into()), None);

    let third = SessionCookies::new(test_clock());
    third.activate(&shared, false);
    third.set_cookies(VTOP, &["JSESSIONID=third; Path=/vtop"]);
    let before_clear = third.shared_snapshot().unwrap();
    third.clear();
    third.set_shared(
        before_clear,
        VTOP.into(),
        vec!["JSESSIONID=stale; Path=/vtop".into()],
    );
    assert_eq!(memory.cookie(VTOP.into()), None);
    third.set_cookies(VTOP, &["JSESSIONID=fresh; Path=/vtop"]);
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=fresh")
    );
}

#[test]
fn a_read_or_flush_captured_before_a_transition_is_dropped() {
    let (memory, shared) = with_shared();
    let flushes = || *lock(&memory.flushes);
    let first = SessionCookies::new(test_clock());
    first.activate(&shared, false);
    first.set_cookies(VTOP, &["JSESSIONID=first; Path=/vtop"]);
    assert_eq!(first.header_for(VTOP).as_deref(), Some("JSESSIONID=first"));
    first.flush();
    assert_eq!(flushes(), 1);
    // Captured while `first` was active, applied only after it was replaced: the
    // delayed read must not hand it the new student's header, nor the delayed
    // flush persist the new student's cookies.
    let stale_header = first.shared_snapshot().unwrap();
    let stale_flush = first.shared_snapshot().unwrap();

    let second = SessionCookies::new(test_clock());
    second.set_cookies(VTOP, &["JSESSIONID=second; Path=/vtop"]);
    second.activate(&shared, true);
    assert_eq!(first.header_shared(stale_header, VTOP.into()), None);
    let before = flushes();
    first.flush_shared(stale_flush);
    assert_eq!(flushes(), before);
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=second")
    );

    // Same across a sign-out, and across the active session's own clear.
    let stale_header = second.shared_snapshot().unwrap();
    let stale_flush = second.shared_snapshot().unwrap();
    shared.sign_out();
    assert_eq!(second.header_shared(stale_header, VTOP.into()), None);
    let before = flushes();
    second.flush_shared(stale_flush);
    assert_eq!(flushes(), before);

    let third = SessionCookies::new(test_clock());
    third.activate(&shared, false);
    third.set_cookies(VTOP, &["JSESSIONID=third; Path=/vtop"]);
    let stale_header = third.shared_snapshot().unwrap();
    let stale_flush = third.shared_snapshot().unwrap();
    third.clear();
    assert_eq!(third.header_shared(stale_header, VTOP.into()), None);
    let before = flushes();
    third.flush_shared(stale_flush);
    assert_eq!(flushes(), before);

    // The same session reading and flushing after its clear (a re-login) still works.
    third.set_cookies(VTOP, &["JSESSIONID=fresh; Path=/vtop"]);
    assert_eq!(third.header_for(VTOP).as_deref(), Some("JSESSIONID=fresh"));
    third.flush();
    assert_eq!(flushes(), before + 1);
}

/// A store whose first `cookie` blocks inside the port call until released, so a
/// test can hold a read in flight while a transition tries to run.
struct BlockingRead {
    memory: Memory,
    entered: std::sync::mpsc::Sender<()>,
    release: Mutex<std::sync::mpsc::Receiver<()>>,
    armed: Mutex<bool>,
}

impl BlockingRead {
    fn new() -> (
        Arc<Self>,
        Shared,
        std::sync::mpsc::Receiver<()>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (entered, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release) = std::sync::mpsc::channel();
        let port = Arc::new(Self {
            memory: Memory::default(),
            entered,
            release: Mutex::new(release),
            armed: Mutex::new(true),
        });
        let shared = Shared::new(port.clone());
        (port, shared, entered_rx, release_tx)
    }
}

impl CookiePort for BlockingRead {
    fn cookie(&self, url: String) -> Option<String> {
        let block = std::mem::replace(&mut *lock(&self.armed), false);
        if block {
            self.entered.send(()).unwrap();
            lock(&self.release).recv().unwrap();
        }
        self.memory.cookie(url)
    }
    fn set_cookies(&self, url: String, set_cookies: Vec<String>) {
        self.memory.set_cookies(url, set_cookies);
    }
    fn clear(&self) {
        self.memory.clear();
    }
    fn flush(&self) {
        self.memory.flush();
    }
}

#[test]
fn replacement_waits_for_an_in_flight_read() {
    let (port, shared, entered, release) = BlockingRead::new();
    let shared = Arc::new(shared);
    let first = SessionCookies::new(test_clock());
    first.activate(&shared, false);
    first.set_cookies(VTOP, &["JSESSIONID=first; Path=/vtop"]);
    let second = SessionCookies::new(test_clock());
    second.set_cookies(VTOP, &["JSESSIONID=second; Path=/vtop"]);

    // The read holds the gate shared across the port call, so installing the next
    // session waits: the read returns its own session's header, never the new one's.
    let reading = {
        let first = first.clone();
        std::thread::spawn(move || first.header_for(VTOP))
    };
    entered.recv().unwrap();
    let activating = {
        let second = second.clone();
        let shared = shared.clone();
        spawn_transition(move || second.activate(&shared, true))
    };
    release.send(()).unwrap();
    assert_eq!(reading.join().unwrap().as_deref(), Some("JSESSIONID=first"));
    activating.join().unwrap();
    assert_eq!(
        port.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=second")
    );
    assert_eq!(first.header_for(VTOP), None);
}

#[test]
fn a_stale_clear_does_not_wipe_a_relogin_after_an_intervening_clear() {
    let (memory, shared) = with_shared();
    let session = SessionCookies::new(test_clock());
    session.activate(&shared, false);
    session.set_cookies(VTOP, &["JSESSIONID=old; Path=/vtop"]);
    // Captured before the clear below, applied only after a re-login stored
    // fresh cookies: the delayed clear must not wipe those.
    let stale_clear = session.shared_snapshot().unwrap();
    session.clear();
    session.set_cookies(VTOP, &["JSESSIONID=fresh; Path=/vtop"]);
    session.clear_shared(stale_clear);
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=fresh")
    );
    // A clear started after the fresh store still clears.
    session.clear();
    assert_eq!(memory.cookie(VTOP.into()), None);
}

#[test]
fn reactivating_a_replaced_session_never_inherits_the_store() {
    let (memory, shared) = with_shared();
    let first = SessionCookies::new(test_clock());
    first.set_cookies(VTOP, &["JSESSIONID=first; Path=/vtop"]);
    first.activate(&shared, true);
    let second = SessionCookies::new(test_clock());
    second.set_cookies(VTOP, &["JSESSIONID=second; Path=/vtop"]);
    second.activate(&shared, true);

    // `first` is Gone; bringing it back, carry or not, starts empty rather
    // than handing it the second session's cookies.
    first.activate(&shared, true);
    assert!(first.is_shared());
    assert_eq!(memory.cookie(VTOP.into()), None);
    assert_eq!(first.header_for(VTOP), None);
    assert!(!second.is_shared());

    second.set_cookies(VTOP, &["JSESSIONID=second; Path=/vtop"]);
    first.set_cookies(VTOP, &["JSESSIONID=first-again; Path=/vtop"]);
    second.activate(&shared, false);
    assert_eq!(memory.cookie(VTOP.into()), None);
    assert_eq!(second.header_for(VTOP), None);
}

#[test]
fn moving_between_stores_starts_empty_and_old_sign_out_does_not_revoke() {
    let (memory_a, shared_a) = with_shared();
    let (memory_b, shared_b) = with_shared();
    let moving = SessionCookies::new(test_clock());
    moving.set_cookies(VTOP, &["JSESSIONID=a; Path=/vtop"]);
    moving.activate(&shared_a, true);
    let resident = SessionCookies::new(test_clock());
    resident.set_cookies(VTOP, &["JSESSIONID=b; Path=/vtop"]);
    resident.activate(&shared_b, true);

    // Arriving from another store carries nothing across and inherits nothing.
    moving.activate(&shared_b, true);
    assert_eq!(memory_b.cookie(VTOP.into()), None);
    assert!(!resident.is_shared());
    moving.set_cookies(VTOP, &["JSESSIONID=moved; Path=/vtop"]);

    // The old store's sign-out clears its own cookies but must not revoke the
    // session now active in the other store.
    shared_a.sign_out();
    assert_eq!(memory_a.cookie(VTOP.into()), None);
    assert!(moving.is_shared());
    assert_eq!(moving.header_for(VTOP).as_deref(), Some("JSESSIONID=moved"));
}

#[test]
fn without_a_shared_store_replacement_and_sign_out_revoke_the_own_jar() {
    let shared = Shared::default();
    let first = SessionCookies::new(test_clock());
    first.activate(&shared, true);
    first.set_cookies(VTOP, &["JSESSIONID=first; Path=/vtop"]);
    assert_eq!(first.header_for(VTOP).as_deref(), Some("JSESSIONID=first"));

    let second = SessionCookies::new(test_clock());
    second.set_cookies(VTOP, &["JSESSIONID=second; Path=/vtop"]);
    second.activate(&shared, true);
    assert_eq!(first.header_for(VTOP), None);
    first.set_cookies(VTOP, &["JSESSIONID=stale; Path=/vtop"]);
    assert_eq!(first.header_for(VTOP), None);
    assert_eq!(
        second.header_for(VTOP).as_deref(),
        Some("JSESSIONID=second")
    );

    shared.sign_out();
    assert_eq!(second.header_for(VTOP), None);
    second.set_cookies(VTOP, &["JSESSIONID=stale; Path=/vtop"]);
    assert_eq!(second.header_for(VTOP), None);

    // Re-activating after sign-out gets a fresh, empty jar.
    second.activate(&shared, false);
    assert_eq!(second.header_for(VTOP), None);
    second.set_cookies(VTOP, &["JSESSIONID=fresh; Path=/vtop"]);
    assert_eq!(second.header_for(VTOP).as_deref(), Some("JSESSIONID=fresh"));
}

#[test]
fn a_superseded_conditional_activation_revokes_the_private_jar() {
    let (memory, shared) = with_shared();
    let active = SessionCookies::new(test_clock());
    active.set_cookies(VTOP, &["JSESSIONID=active; Path=/vtop"]);
    active.activate(&shared, true);

    // A restore that loses to a sign-out/replacement never becomes active, and
    // its migrated cookies must not stay usable through its private jar.
    let restored = SessionCookies::new(test_clock());
    restored.set_cookies(VTOP, &["JSESSIONID=restored; Path=/vtop"]);
    assert!(!restored.activate_if(&shared, true, || false));
    assert!(!restored.is_shared());
    assert_eq!(restored.header_for(VTOP), None);
    restored.set_cookies(VTOP, &["JSESSIONID=back; Path=/vtop"]);
    assert_eq!(restored.header_for(VTOP), None);
    // The session that won is untouched.
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=active")
    );

    // Same with no shared store: `still` is consulted there too.
    let no_store = Shared::default();
    let private = SessionCookies::new(test_clock());
    private.set_cookies(VTOP, &["JSESSIONID=private; Path=/vtop"]);
    assert!(!private.activate_if(&no_store, true, || false));
    assert_eq!(private.header_for(VTOP), None);
}

#[test]
fn a_set_racing_activation_is_carried_or_stored_never_dropped() {
    // The set either lands in the own jar before activation captures it (and
    // is carried) or decides after the place became Shared (and stores under
    // the gate, after the carry). It must never fall between the two.
    for _ in 0..50 {
        let (memory, shared) = with_shared();
        let shared = Arc::new(shared);
        let session = SessionCookies::new(test_clock());
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let setting = {
            let session = session.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                session.set_cookies(VTOP, &["JSESSIONID=raced; Path=/vtop"]);
            })
        };
        barrier.wait();
        session.activate(&shared, true);
        setting.join().unwrap();
        assert_eq!(
            memory.cookie(VTOP.into()).as_deref(),
            Some("JSESSIONID=raced")
        );
    }
}

#[test]
fn racing_no_store_activations_leave_exactly_one_session_live() {
    for _ in 0..50 {
        let shared = Arc::new(Shared::default());
        let first = SessionCookies::new(test_clock());
        let second = SessionCookies::new(test_clock());
        let barrier = Arc::new(std::sync::Barrier::new(3));
        let mut handles = Vec::new();
        for session in [&first, &second] {
            let session = session.clone();
            let shared = shared.clone();
            let barrier = barrier.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                session.activate(&shared, true);
            }));
        }
        barrier.wait();
        for handle in handles {
            handle.join().unwrap();
        }
        first.set_cookies(VTOP, &["JSESSIONID=first; Path=/vtop"]);
        second.set_cookies(VTOP, &["JSESSIONID=second; Path=/vtop"]);
        let live = [first.header_for(VTOP), second.header_for(VTOP)]
            .iter()
            .filter(|header| header.is_some())
            .count();
        assert_eq!(live, 1, "exactly one racing activation stays live");
        shared.sign_out();
        assert_eq!(first.header_for(VTOP), None);
        assert_eq!(second.header_for(VTOP), None);
    }
}

#[test]
fn moving_between_no_store_stores_starts_empty_and_old_store_cannot_revoke() {
    let store_a = Shared::default();
    let store_b = Shared::default();
    let moving = SessionCookies::new(test_clock());
    moving.activate(&store_a, true);
    moving.set_cookies(VTOP, &["JSESSIONID=a; Path=/vtop"]);

    // Arriving from another store carries nothing across, `carry` or not.
    moving.activate(&store_b, true);
    assert_eq!(moving.header_for(VTOP), None);
    moving.set_cookies(VTOP, &["JSESSIONID=moved; Path=/vtop"]);

    // The old store's sign-out, replacement, and a superseded activation
    // into it must not revoke the session now active in the other store.
    store_a.sign_out();
    assert_eq!(moving.header_for(VTOP).as_deref(), Some("JSESSIONID=moved"));
    let resident = SessionCookies::new(test_clock());
    resident.activate(&store_a, true);
    assert_eq!(moving.header_for(VTOP).as_deref(), Some("JSESSIONID=moved"));
    assert!(!moving.activate_if(&store_a, true, || false));
    assert_eq!(moving.header_for(VTOP).as_deref(), Some("JSESSIONID=moved"));

    // Same into a shared store: a superseded activation leaves it alone,
    // and a real one starts empty instead of carrying the own jar in.
    let (memory, shared) = with_shared();
    memory
        .jar
        .add_cookie_str("JSESSIONID=web; Path=/vtop", VTOP);
    assert!(!moving.activate_if(&shared, true, || false));
    assert_eq!(moving.header_for(VTOP).as_deref(), Some("JSESSIONID=moved"));
    moving.activate(&shared, true);
    assert_eq!(memory.cookie(VTOP.into()), None);
    assert_eq!(moving.header_for(VTOP), None);
}

#[test]
fn a_superseded_activation_of_the_active_session_clears_its_cookies() {
    let (memory, shared) = with_shared();
    let active = SessionCookies::new(test_clock());
    active.set_cookies(VTOP, &["JSESSIONID=active; Path=/vtop"]);
    active.activate(&shared, true);
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=active")
    );

    // Revoking the session alone would leave its cookies in the store for
    // the next carry-less activation to inherit.
    assert!(!active.activate_if(&shared, true, || false));
    assert!(!active.is_shared());
    assert_eq!(active.header_for(VTOP), None);
    assert_eq!(memory.cookie(VTOP.into()), None);

    let restored = SessionCookies::new(test_clock());
    restored.activate(&shared, false);
    assert_eq!(restored.header_for(VTOP), None);
}

/// A store whose first `clear` panics, so a test can prove a transition
/// that fails in the port leaves the active session live for a retry
/// instead of gone with its cookies still in the store.
struct PanicClear {
    memory: Memory,
    armed: Mutex<bool>,
}

impl PanicClear {
    fn new() -> (Arc<Self>, Shared) {
        let port = Arc::new(Self {
            memory: Memory::default(),
            armed: Mutex::new(false),
        });
        let shared = Shared::new(port.clone());
        (port, shared)
    }

    fn arm(&self) {
        *lock(&self.armed) = true;
    }
}

impl CookiePort for PanicClear {
    fn cookie(&self, url: String) -> Option<String> {
        self.memory.cookie(url)
    }
    fn set_cookies(&self, url: String, set_cookies: Vec<String>) {
        self.memory.set_cookies(url, set_cookies);
    }
    fn clear(&self) {
        assert!(
            !std::mem::replace(&mut *lock(&self.armed), false),
            "clear panics once"
        );
        self.memory.clear();
    }
    fn flush(&self) {
        self.memory.flush();
    }
}

#[test]
fn a_panicking_clear_leaves_sign_out_and_revocation_retryable() {
    let (port, shared) = PanicClear::new();
    let session = SessionCookies::new(test_clock());
    session.set_cookies(VTOP, &["JSESSIONID=live; Path=/vtop"]);
    session.activate(&shared, true);

    // The sign-out fails in the port: the session is still the store's,
    // with its cookies, and a retry completes the sign-out.
    port.arm();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared.sign_out()));
    assert!(panicked.is_err());
    assert!(session.is_shared());
    assert_eq!(session.header_for(VTOP).as_deref(), Some("JSESSIONID=live"));
    shared.sign_out();
    assert!(!session.is_shared());
    assert_eq!(port.cookie(VTOP.into()), None);

    // Same for a superseded activation of the active session.
    let active = SessionCookies::new(test_clock());
    active.set_cookies(VTOP, &["JSESSIONID=active; Path=/vtop"]);
    active.activate(&shared, true);
    port.arm();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        active.activate_if(&shared, true, || false)
    }));
    assert!(panicked.is_err());
    assert!(active.is_shared());
    assert_eq!(
        active.header_for(VTOP).as_deref(),
        Some("JSESSIONID=active")
    );
    assert!(!active.activate_if(&shared, true, || false));
    assert!(!active.is_shared());
    assert_eq!(port.cookie(VTOP.into()), None);
}

/// A clock that panics while armed, to fail reading a private jar's
/// carried lines part-way through an activation.
struct PanicClock {
    armed: Mutex<bool>,
}

impl VtopClock for PanicClock {
    fn now_unix(&self) -> u64 {
        assert!(!*lock(&self.armed), "clock panics while armed");
        1_700_000_000
    }
    fn sleep(
        &self,
        _dur: std::time::Duration,
    ) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async {})
    }
}

#[test]
fn a_panic_reading_the_carried_jar_leaves_the_session_before_live() {
    let (memory, shared) = with_shared();
    let before = SessionCookies::new(test_clock());
    before.set_cookies(VTOP, &["JSESSIONID=before; Path=/vtop"]);
    before.activate(&shared, true);

    let clock = Arc::new(PanicClock {
        armed: Mutex::new(false),
    });
    let signing_in = SessionCookies::new(clock.clone());
    signing_in.set_cookies(VTOP, &["JSESSIONID=new; Path=/vtop"]);
    *lock(&clock.armed) = true;
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        signing_in.activate(&shared, true);
    }));
    assert!(panicked.is_err());
    *lock(&clock.armed) = false;

    // The activation never landed: the session before is still active
    // with its cookies in the store, and the sign-in kept its jar.
    assert!(before.is_shared());
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=before")
    );
    assert_eq!(
        signing_in.header_for(VTOP).as_deref(),
        Some("JSESSIONID=new")
    );

    signing_in.activate(&shared, true);
    assert!(!before.is_shared());
    assert_eq!(
        memory.cookie(VTOP.into()).as_deref(),
        Some("JSESSIONID=new")
    );
}

#[test]
fn a_panic_moving_cookies_into_the_store_is_redone_on_retry() {
    let (port, shared) = PanicClear::new();
    let before = SessionCookies::new(test_clock());
    before.set_cookies(VTOP, &["JSESSIONID=before; Path=/vtop"]);
    before.activate(&shared, true);
    let signing_in = SessionCookies::new(test_clock());
    signing_in.set_cookies(VTOP, &["JSESSIONID=new; Path=/vtop"]);

    // The move panics in the port's clear, after `signing_in` took the
    // store and `before` was revoked: the old cookies are still in there,
    // but the new session must neither read nor persist them.
    port.arm();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        signing_in.activate(&shared, true);
    }));
    assert!(panicked.is_err());
    assert!(signing_in.is_shared());
    assert_eq!(signing_in.header_for(VTOP), None);
    assert!(!before.is_shared());

    // Retrying the activation redoes the whole move instead of seeing
    // "already this store's session" and inheriting the old cookies.
    signing_in.activate(&shared, true);
    assert_eq!(port.cookie(VTOP.into()).as_deref(), Some("JSESSIONID=new"));
    assert_eq!(
        signing_in.header_for(VTOP).as_deref(),
        Some("JSESSIONID=new")
    );
}

#[test]
fn a_panicking_clear_does_not_unblock_a_pending_move() {
    let (port, shared) = PanicClear::new();
    let before = SessionCookies::new(test_clock());
    before.set_cookies(VTOP, &["JSESSIONID=before; Path=/vtop"]);
    before.activate(&shared, true);
    let signing_in = SessionCookies::new(test_clock());
    signing_in.set_cookies(VTOP, &["JSESSIONID=new; Path=/vtop"]);

    // The move panics in the port's clear: `pending` blocks the new
    // session from the previous one's cookies still in the store.
    port.arm();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        signing_in.activate(&shared, true);
    }));
    assert!(panicked.is_err());
    assert_eq!(signing_in.header_for(VTOP), None);

    // A clear that itself panics must not end the pending move: the old
    // cookies are still there and still not this session's to read.
    port.arm();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        signing_in.clear();
    }));
    assert!(panicked.is_err());
    assert_eq!(signing_in.header_for(VTOP), None);
    signing_in.set_cookies(VTOP, &["JSESSIONID=fresh; Path=/vtop"]);
    assert_eq!(signing_in.header_for(VTOP), None);

    // The retried clear lands, ends the pending move, and the session
    // can store its own cookies again.
    signing_in.clear();
    assert_eq!(port.cookie(VTOP.into()), None);
    signing_in.set_cookies(VTOP, &["JSESSIONID=fresh; Path=/vtop"]);
    assert_eq!(
        signing_in.header_for(VTOP).as_deref(),
        Some("JSESSIONID=fresh")
    );
}
