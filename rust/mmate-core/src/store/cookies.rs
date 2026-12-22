//! ERP's cookies in the app's one cookie store, behind the platform [`CookiePort`]
//! (Android's sealed jar, lazily synced with the web view's `CookieManager`; iOS's
//! `HTTPCookieStorage` and web-view store), so the client and the web view are one
//! ERP session. page-client reads the `Cookie` header from it before each hop and
//! stores each hop's `Set-Cookie` in it, so a redirect's cookies land before the
//! next hop. Host pinning and persistence are the port's: its `clear` must remove
//! the persisted cookies too (a sign-out or clear here does not flush afterwards),
//! its `flush` persists what is held, and it never calls back into these
//! operations. One [`Shared`] per port: a second `Shared` over the same port has
//! its own gate and active session, so the two neither serialize against nor
//! revoke each other.
//!
//! The store is the core's (the app's one), sessions are not: a sign-in runs on a jar of its own until it is
//! installed (a rejected password leaves the signed-in session alone), and a replaced session
//! sees no cookies at all, so it can neither use nor clear the new one's. Without a shared
//! store set (host tests), the active session keeps its own jar, but replacement and
//! sign-out revoke it exactly as they would the shared store. Re-activating a replaced
//! session (or one from another store) starts from an empty store, never the cookies
//! that took its place. Values are never logged.
//!
//! An operation that was under way when its session was replaced, signed out, or cleared
//! must not land afterwards: a store must not resurrect the old cookies, and a read or
//! flush must not observe or persist the new session's. Two mechanisms together prevent
//! that: the shared store's gate (sets, reads, and flushes hold it shared, transitions
//! and clears hold it exclusively, in both cases across the `CookiePort` call, so a clear
//! either waits for an in-flight set and then wipes it, or runs first), and an epoch
//! captured when an operation starts and rechecked under the gate (so one that started
//! before the transition but reaches the gate after it is dropped instead of applied to
//! the new state). A synchronous restore that cannot take the core's session serializer
//! activates through [`SessionCookies::activate_if`], whose condition is likewise
//! checked under the gate.

use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, Weak,
};

use page_client::ErpClock;
use page_client::session::{CookieStore, ResettableJar};
use tracing::info;

use crate::host::CookiePort;

/// The shared store and the gate serializing access to it: a set, read, or flush holds
/// the gate shared across its `CookiePort` call; `activate`, sign-out, and `clear` hold
/// it exclusively across theirs. The place/active locks are never held across a port
/// call — only this dedicated gate is, and the platform ports never call back into
/// these operations.
#[derive(Clone)]
struct SharedStore {
    port: Arc<dyn CookiePort>,
    gate: Arc<RwLock<()>>,
}

/// The core's cookie store (none in host tests: the active session keeps its own
/// jar) and the session whose cookies are its.
#[derive(Default)]
pub(crate) struct Shared {
    /// This store's identity, so an own jar active in one no-store `Shared`
    /// is told apart from a private jar and from another store's active jar:
    /// only the store that holds a session may revoke it, and moving to
    /// another store never carries or inherits its cookies.
    id: Arc<()>,
    store: Option<SharedStore>,
    active: Mutex<Weak<SessionCookies>>,
    /// Serializes activations and sign-out when there is no shared store gate
    /// to do it, so two racing activations cannot resurrect the loser as an
    /// own jar after the winner revoked it. Unused with a store (its gate is
    /// the serializer); never held across a port call.
    transition: Mutex<()>,
}

impl Shared {
    pub(crate) fn new(store: Arc<dyn CookiePort>) -> Self {
        info!("cookies: shared");
        Self {
            id: Arc::new(()),
            store: Some(SharedStore {
                port: store,
                gate: Arc::default(),
            }),
            active: Mutex::default(),
            transition: Mutex::default(),
        }
    }

    /// Signed out: no session has the shared store, and its ERP cookies go. Held under
    /// the gate's exclusive side, so an in-flight set lands first and is wiped here, and
    /// an operation that starts later sees `Gone` (or a stale epoch) and is dropped.
    pub(crate) fn sign_out(&self) {
        let _gate = self.store.as_ref().map(|store| write(&store.gate));
        let _transition = self.store.is_none().then(|| lock(&self.transition));
        // Clear before revoking: if the port panics, the active session and its
        // place are untouched and the sign-out can be retried, instead of the
        // session being gone while its cookies stay in the store for the next
        // carry-less activation to inherit. Operations the active session
        // starts meanwhile wait on the gate and are dropped by the incarnation
        // bump below, exactly as when the revoke came first.
        if let Some(store) = &self.store {
            store.port.clear();
        }
        let before = std::mem::take(&mut *lock(&self.active));
        if let Some(before) = before.upgrade() {
            // Only the session this store actually holds: one that has since moved
            // to another store (or, with no store, to one) is not this sign-out's
            // to revoke, though this store's cookies still went above.
            before.mark_gone_from(self.held());
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read<T>(gate: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    gate.read().unwrap_or_else(PoisonError::into_inner)
}

fn write<T>(gate: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    gate.write().unwrap_or_else(PoisonError::into_inner)
}

/// Which store a transition revokes a session from: a shared store by its
/// gate, a no-store `Shared` by its identity.
#[derive(Clone, Copy)]
enum Held<'a> {
    Own(&'a Arc<()>),
    Shared(&'a Arc<RwLock<()>>),
}

impl Shared {
    fn held(&self) -> Held<'_> {
        match &self.store {
            Some(store) => Held::Shared(&store.gate),
            None => Held::Own(&self.id),
        }
    }
}

/// Where one session's cookies are.
enum Place {
    /// A jar of its own: `owner` is the no-store `Shared` it is active in,
    /// or `None` while it is not the app's session (yet).
    Own {
        jar: ResettableJar,
        owner: Option<Arc<()>>,
    },
    /// The signed-in session: the shared store.
    Shared(SharedStore),
    /// Replaced by another session: none, and nothing is stored.
    Gone,
}

/// A session's place and the epochs a shared-store operation is checked against.
/// `incarnation` changes whenever the session gains or loses the shared store (activate,
/// replacement, sign-out); `clears` changes on every `clear` by the active session, so
/// an operation captured before that clear is dropped while one captured after it (a
/// re-login on the same session) still lands.
struct Inner {
    place: Place,
    incarnation: u64,
    clears: u64,
    /// Kept so a session re-activated without a shared store after being replaced
    /// (its jar discarded with `Gone`) gets a fresh jar on the same clock.
    clock: Arc<dyn ErpClock>,
    /// Carried lines whose move into the shared store has not finished: the
    /// port panicked part-way through `activate`'s clear/set/flush, after this
    /// session already took the store and the session before was revoked.
    /// While set, this session's reads/flushes are dropped (the store
    /// still holds the old or half-carried cookies, neither of which it may
    /// use or persist) and re-activating redoes the whole move; without it
    /// the retry saw "already this store's session" and left the previous
    /// session's cookies in place for this one to inherit. A set landing
    /// while the move runs is appended here instead of dropped — it is
    /// this session's own cookie, racing its own activation, and the
    /// activation drains the queue before it lets go of the gate (a set
    /// after that takes the ordinary shared path). Queued lines ride the
    /// redo too: a panicked move replays them with the carried ones.
    pending: Option<Vec<(String, String)>>,
}

/// The shared store as one operation saw it when it started; rechecked under the gate
/// before the port is called, so an operation delayed past a transition is dropped.
struct Snapshot {
    store: SharedStore,
    incarnation: u64,
    clears: u64,
}

/// One session's cookies; see the module docs.
pub(crate) struct SessionCookies(Mutex<Inner>);

impl std::fmt::Debug for SessionCookies {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let place = match &lock(&self.0).place {
            Place::Own { .. } => "own",
            Place::Shared(_) => "shared",
            Place::Gone => "gone",
        };
        write!(formatter, "SessionCookies({place})")
    }
}

impl SessionCookies {
    /// A session's cookies before it is installed: a jar of its own, driven by `clock` so
    /// simulated tests never fall back to `SystemClock`.
    pub(crate) fn new(clock: Arc<dyn ErpClock>) -> Arc<Self> {
        Arc::new(Self(Mutex::new(Inner {
            place: Place::Own {
                jar: ResettableJar::with_clock(clock.clone()),
                owner: None,
            },
            incarnation: 0,
            clears: 0,
            clock,
            pending: None,
        })))
    }

    /// Makes this the session in the shared store; the one before sees no cookies from now on.
    /// With `carry`, the store's ERP cookies are replaced by what this session has collected
    /// (a sign-in, or a `session.json` from before the shared store, migrated once); else the
    /// store's stay (they are this session's, restored at launch) — unless this session was
    /// replaced or comes from another store, in which case the store starts empty either
    /// way. No shared store: this session's own jar becomes the active one, revoking the
    /// session before it.
    /// The whole transition, carry included, runs under the gate's exclusive side: a
    /// sign-out or another activation either completes first (and this then installs over
    /// it) or waits and then wipes/replaces what this carried — the carried cookies can
    /// never land after a later clear.
    pub(crate) fn activate(self: &Arc<Self>, shared: &Shared, carry: bool) {
        self.activate_if(shared, carry, || true);
    }

    /// [`Self::activate`], but only while `still` holds, checked under the gate's
    /// exclusive side: a transition that completed before the gate was reached (a
    /// sign-out's uninstall and clear, another session's install) makes `still`
    /// false and the activation does not land — this session never becomes the
    /// shared store's, and nothing it carried lands after the clear. One that lands
    /// after the check waits on the gate and then wipes/replaces what this carried,
    /// as with [`Self::activate`]. `still` must be cheap and non-blocking (an atomic
    /// load): it runs under the gate. False when skipped, and a skipped session's
    /// own cookies are revoked with it: it was superseded before it ever became
    /// active, so a holder of the session must not keep using its private jar
    /// (a restored session's migrated cookies) signed-out. With no shared store
    /// the same rules apply to the session's own jar: `still` is consulted, the
    /// session before is revoked, and sign-out revokes this one.
    pub(crate) fn activate_if(
        self: &Arc<Self>,
        shared: &Shared,
        carry: bool,
        still: impl FnOnce() -> bool,
    ) -> bool {
        let Some(store) = shared.store.clone() else {
            // No gate: the transition lock makes the `still` check, the active
            // swap, the revocation, and this session's place change one step
            // against another activation or a sign-out, as the gate does above.
            let _transition = lock(&shared.transition);
            if !still() {
                self.revoke_superseded_in(shared);
                return false;
            }
            // This session's place first, then the active swap and the
            // revocation: a panic building the fresh jar leaves the session
            // before still active and live, not revoked for an activation
            // that never landed.
            let mut inner = lock(&self.0);
            let keep = match &mut inner.place {
                // Already this store's session: its jar is the store's.
                Place::Own {
                    owner: Some(owner), ..
                } if Arc::ptr_eq(owner, &shared.id) => true,
                // A private jar carried in (a sign-in): it becomes this store's.
                Place::Own { owner, .. } if owner.is_none() && carry => {
                    *owner = Some(shared.id.clone());
                    true
                }
                _ => false,
            };
            inner.pending = None;
            if !keep {
                // Replaced, signed out, arriving from another store, or a
                // private jar not carried: start empty, never inherit.
                inner.place = Place::Own {
                    jar: ResettableJar::with_clock(inner.clock.clone()),
                    owner: Some(shared.id.clone()),
                };
                inner.incarnation = inner.incarnation.wrapping_add(1);
            }
            drop(inner);
            let before = std::mem::replace(&mut *lock(&shared.active), Arc::downgrade(self));
            if let Some(before) = before.upgrade()
                && !Arc::ptr_eq(&before, self)
            {
                before.mark_gone_from(shared.held());
            }
            return true;
        };
        let _gate = write(&store.gate);
        if !still() {
            self.revoke_superseded_in(shared);
            return false;
        }
        // The carried lines and this session's place first, then the active
        // swap and the revocation: a panic reading the private jar (its
        // clock, an allocation) leaves the session before still active and
        // live with its cookies in the store, not revoked while the store
        // still holds them for the next carry-less activation to inherit.
        // The gate is held throughout, so the before session's operations
        // wait and are then dropped by its revocation either way.
        let lines = {
            let mut inner = lock(&self.0);
            let lines = match &inner.place {
                Place::Own { jar, owner } if owner.is_none() && carry => {
                    Some(jar.set_cookie_lines())
                }
                Place::Own { owner, .. } if owner.is_none() => None,
                // Already this store's session: its cookies are the store's,
                // unless an earlier move into it panicked part-way (see
                // `Inner::pending`), which this activation redoes whole.
                Place::Shared(current) if Arc::ptr_eq(&current.gate, &store.gate) => {
                    inner.pending.clone()
                }
                // Replaced/signed out, or arriving from another store (shared
                // or own-jar): nothing of this session's is in this store, so
                // whatever is there is another session's and goes, `carry` or
                // not — never inherited, and its old cookies never carried in.
                Place::Own { .. } | Place::Shared(_) | Place::Gone => Some(Vec::new()),
            };
            // Re-activating the session that already has this store changes nothing an
            // in-flight set could resurrect, so its epoch (and those sets) stay valid.
            let moved = match &inner.place {
                Place::Shared(current) => !Arc::ptr_eq(&current.gate, &store.gate),
                _ => true,
            };
            if moved {
                inner.incarnation = inner.incarnation.wrapping_add(1);
            }
            inner.place = Place::Shared(store.clone());
            inner.pending = lines.clone();
            lines
        };
        let before = std::mem::replace(&mut *lock(&shared.active), Arc::downgrade(self));
        if let Some(before) = before.upgrade()
            && !Arc::ptr_eq(&before, self)
        {
            before.mark_gone_from(shared.held());
        }
        if let Some(lines) = lines {
            store.port.clear();
            for (url, line) in &lines {
                store.port.set_cookies(url.clone(), vec![line.clone()]);
            }
            store.port.flush();
            info!(cookies = lines.len(), "cookies moved to the shared store");
            // Sets that raced the move queued onto `pending` (see
            // `Inner::pending`): drain them under the gate still held,
            // until a check under the place lock finds none — that same
            // hold clears `pending`, so a set after it sees no queue
            // and stores through the gate instead of appending to a
            // queue nobody drains. A panic above or here leaves
            // `pending` set for the retry, queue included.
            let mut applied = lines.len();
            loop {
                let queued = {
                    let mut inner = lock(&self.0);
                    match &mut inner.pending {
                        Some(pending) if pending.len() > applied => {
                            let queued = pending
                                .get(applied..)
                                .map(<[_]>::to_vec)
                                .unwrap_or_default();
                            applied = pending.len();
                            queued
                        }
                        _ => {
                            inner.pending = None;
                            break;
                        }
                    }
                };
                for (url, line) in &queued {
                    store.port.set_cookies(url.clone(), vec![line.clone()]);
                }
                store.port.flush();
            }
        }
        true
    }

    /// Whether these are the shared store's cookies.
    pub(crate) fn is_shared(&self) -> bool {
        matches!(&lock(&self.0).place, Place::Shared(_))
    }

    /// Saves the shared store to disk (after a sign-in). A flush delayed past this
    /// session being replaced, signed out, or cleared is dropped rather than
    /// persisting the cookies that took their place.
    pub(crate) fn flush(&self) {
        if let Some(snapshot) = self.shared_snapshot() {
            self.flush_shared(snapshot);
        }
    }

    /// This session no longer has the store it was active in; operations it
    /// already started carry the old incarnation and are dropped when they
    /// reach the gate. A session that has since moved to a different store
    /// is left alone: the transition revoking it is not the one that holds
    /// its cookies now.
    fn mark_gone_from(&self, held: Held<'_>) {
        let mut inner = lock(&self.0);
        if Self::held_in(&inner.place, held) {
            inner.place = Place::Gone;
            inner.pending = None;
            inner.incarnation = inner.incarnation.wrapping_add(1);
        }
    }

    /// Whether `place` is active in the store `held` names.
    fn held_in(place: &Place, held: Held<'_>) -> bool {
        match (place, held) {
            (
                Place::Own {
                    owner: Some(owner), ..
                },
                Held::Own(id),
            ) => Arc::ptr_eq(owner, id),
            (Place::Shared(current), Held::Shared(gate)) => Arc::ptr_eq(&current.gate, gate),
            _ => false,
        }
    }

    /// A conditional activation into `shared` that lost to a transition:
    /// revoke this session's private jar (or its place in `shared`, if it
    /// somehow already had it), so the superseded session cannot keep using
    /// cookies the transition was meant to end. A session active in a
    /// different store is untouched. If this session was `shared`'s active
    /// one, its cookies go too and it stops being the active session:
    /// revoking it alone would leave its cookies in the store for the next
    /// carry-less activation to inherit. The caller holds `shared`'s gate
    /// (or its transition lock), so the clear cannot race a set.
    fn revoke_superseded_in(self: &Arc<Self>, shared: &Shared) {
        let revocable = {
            let inner = lock(&self.0);
            matches!(&inner.place, Place::Own { owner: None, .. })
                || Self::held_in(&inner.place, shared.held())
        };
        if !revocable {
            return;
        }
        // Clear before revoking, as in `sign_out`: a panicking port leaves
        // this session active and live for a retry, instead of gone with
        // its cookies still in the store. The caller holds the gate (or
        // the transition lock), so `active` cannot change under the check.
        let was_active = lock(&shared.active)
            .upgrade()
            .is_some_and(|active| Arc::ptr_eq(&active, self));
        if was_active && let Some(store) = &shared.store {
            store.port.clear();
        }
        {
            let mut inner = lock(&self.0);
            if matches!(&inner.place, Place::Own { owner: None, .. })
                || Self::held_in(&inner.place, shared.held())
            {
                inner.place = Place::Gone;
                inner.pending = None;
                inner.incarnation = inner.incarnation.wrapping_add(1);
            }
        }
        if was_active {
            let mut active = lock(&shared.active);
            if active
                .upgrade()
                .is_some_and(|active| Arc::ptr_eq(&active, self))
            {
                *active = Weak::new();
            }
        }
    }

    /// The shared store and epoch an operation starting now belongs to, if this session
    /// currently has the store.
    fn shared_snapshot(&self) -> Option<Snapshot> {
        Self::snapshot_locked(&lock(&self.0), false)
    }

    fn snapshot_locked(inner: &Inner, allow_pending: bool) -> Option<Snapshot> {
        if inner.pending.is_some() && !allow_pending {
            // The move into the store never finished (see `Inner::pending`):
            // what is in there is not this session's to read, add to, or
            // persist. A clear is allowed through: it ends the pending move.
            return None;
        }
        match &inner.place {
            Place::Shared(store) => Some(Snapshot {
                store: store.clone(),
                incarnation: inner.incarnation,
                clears: inner.clears,
            }),
            _ => None,
        }
    }

    /// Whether `snapshot` is still this session's current shared-store state. Checked
    /// with the gate held (shared for a set, read, or flush, exclusive for a clear),
    /// which is what makes the check and the port call that follows atomic against
    /// transitions and clears.
    fn still_current(&self, snapshot: &Snapshot) -> bool {
        let inner = lock(&self.0);
        matches!(&inner.place, Place::Shared(current) if Arc::ptr_eq(&current.gate, &snapshot.store.gate))
            && inner.incarnation == snapshot.incarnation
            && inner.clears == snapshot.clears
    }

    /// Stores into the shared store if `snapshot` is still current; a set delayed past
    /// a replacement, sign-out, or clear is dropped rather than resurrecting cookies.
    fn set_shared(&self, snapshot: Snapshot, url: String, lines: Vec<String>) {
        let _gate = read(&snapshot.store.gate);
        if self.still_current(&snapshot) {
            snapshot.store.port.set_cookies(url, lines);
        }
    }

    /// Reads the `Cookie` header from the shared store if `snapshot` is still current;
    /// a read delayed past a replacement, sign-out, or clear returns nothing rather
    /// than the header of the session that took this one's place.
    fn header_shared(&self, snapshot: Snapshot, url: String) -> Option<String> {
        let _gate = read(&snapshot.store.gate);
        if self.still_current(&snapshot) {
            snapshot
                .store
                .port
                .cookie(url)
                .filter(|header| !header.is_empty())
        } else {
            None
        }
    }

    /// Flushes the shared store if `snapshot` is still current; see [`Self::flush`].
    fn flush_shared(&self, snapshot: Snapshot) {
        let _gate = read(&snapshot.store.gate);
        if self.still_current(&snapshot) {
            snapshot.store.port.flush();
        }
    }

    /// Clears the shared store if `snapshot` is still current: a stale clear must
    /// not wipe the session that replaced it, nor the fresh cookies a re-login
    /// stored after an intervening clear (so `clears` is checked here too, not
    /// just bumped). Bumping `clears` first drops sets captured before this
    /// clear that have not reached the gate yet.
    fn clear_shared(&self, snapshot: Snapshot) {
        let _gate = write(&snapshot.store.gate);
        if self.still_current(&snapshot) {
            {
                let mut inner = lock(&self.0);
                inner.clears = inner.clears.wrapping_add(1);
            }
            snapshot.store.port.clear();
            // Only once the clear landed: `pending` may be blocking reads of
            // the previous session's cookies after a panicked move into the
            // store, and a clear that panics in the port must not unblock
            // them — the retry (allowed through despite `pending`) ends it.
            lock(&self.0).pending = None;
        }
    }
}

impl CookieStore for SessionCookies {
    // Each operation decides its place under one hold of the place lock: deciding
    // "not shared" and then re-locking to find the jar would drop the operation
    // whole if activation landed between the two (a set neither carried nor
    // stored, a header read as none, a clear lost). An own-jar operation runs
    // under the lock, so activation either captures its result or waits for it;
    // a shared one takes its snapshot there and runs under the gate, never the
    // place lock, as before.
    fn header_for(&self, url: &str) -> Option<String> {
        let snapshot = {
            let inner = lock(&self.0);
            match &inner.place {
                Place::Own { jar, .. } => return jar.header_for(url),
                Place::Shared(_) => Self::snapshot_locked(&inner, false),
                Place::Gone => return None,
            }
        };
        match snapshot {
            Some(snapshot) => self.header_shared(snapshot, url.to_string()),
            None => None,
        }
    }

    fn set_cookies(&self, url: &str, set_cookies: &[&str]) {
        if set_cookies.is_empty() {
            return;
        }
        let snapshot = {
            let mut inner = lock(&self.0);
            match &inner.place {
                Place::Own { jar, .. } => return CookieStore::set_cookies(jar, url, set_cookies),
                Place::Shared(_) => {
                    // The move into the store is still running (or
                    // panicked part-way): queue onto it rather than
                    // drop this session's own cookie for racing its
                    // own activation. The activation drains the queue
                    // before releasing the gate; a panicked move
                    // replays it on the retry (see `Inner::pending`).
                    if let Some(pending) = &mut inner.pending {
                        pending.extend(
                            set_cookies
                                .iter()
                                .map(|line| (url.to_owned(), (*line).to_owned())),
                        );
                        return;
                    }
                    Self::snapshot_locked(&inner, false)
                }
                Place::Gone => return,
            }
        };
        if let Some(snapshot) = snapshot {
            let lines = set_cookies.iter().map(|line| line.to_string()).collect();
            self.set_shared(snapshot, url.to_string(), lines);
        }
    }

    fn clear(&self) {
        let snapshot = {
            let inner = lock(&self.0);
            match &inner.place {
                Place::Own { jar, .. } => return jar.clear(),
                Place::Shared(_) => Self::snapshot_locked(&inner, true),
                Place::Gone => return,
            }
        };
        if let Some(snapshot) = snapshot {
            self.clear_shared(snapshot);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
