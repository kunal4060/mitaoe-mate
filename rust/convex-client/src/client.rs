//! Drives `BaseConvexClient` with no async runtime. The socket's callbacks (the app's socket
//! threads) run under one mutex; one timer thread per client reconnects with backoff and drops a
//! silent socket. Socket calls (open, send, disconnect) never run under the mutex: they queue as
//! [`Io`], with the subscribers' updates, and one thread at a time runs the queue in order, so a
//! socket that calls its listener from inside them cannot deadlock the client and every
//! subscriber hears its results in the order they came. That one drainer is also the
//! client's only delivery path, so socket calls and callbacks (`on_update`,
//! `on_auth_error`) must not block: a stuck one stalls every queued frame and update
//! behind it (panics are caught, blocking cannot be).
//!
//! An open socket with no call or subscription for [`IDLE_MS`] closes, and the next call opens
//! another, so a phone in the background isn't woken by pings.
//!
//! Auth is handed in ([`ConvexClient::set_auth`]); the client keeps it across reconnects and,
//! when the server rejects it, drops it, reconnects without it and tells [`ConvexClient::new`]'s
//! `on_auth_error`, so the owner fetches a new one.

use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures::channel::oneshot;
use serde_json::Value;
use tracing::{Span, info, info_span, warn};

use super::base_client::{BaseConvexClient, FunctionResult, ServerMessage, SubscriberId};
use super::value::ConvexValue;
use super::wire::{AuthenticationToken, ClientMessage, SessionId, UdfPath, WireError};
use super::{ConvexNetwork, ConvexSocket, ConvexSocketListener};

const INITIAL_BACKOFF_MS: u64 = 500;
const MAX_BACKOFF_MS: u64 = 30_000;
/// Convex pings every ~15 s; a socket quiet for this long is dead.
const SILENCE_MS: u64 = 30_000;
/// An open socket with nothing to do closes after this.
const IDLE_MS: u64 = 60_000;
/// The timer thread looks again at least this often (and lets go of a dropped client).
const MAX_TIMER_WAIT: Duration = Duration::from_secs(5);
/// Cap an incoming WebSocket frame before JSON parsing so a malformed payload cannot OOM.
pub(crate) const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
/// Cap queued socket calls and subscriber updates so a stuck socket cannot OOM.
pub(crate) const MAX_IO_QUEUE: usize = 1024;
/// Cap concurrent tracked mutations/actions so a runaway caller cannot OOM.
pub(crate) const MAX_ONGOING_REQUESTS: usize = 256;
/// Cap live subscriptions (handles, callbacks and distinct queries alike) so
/// a runaway caller cannot grow the query set without bound. One below
/// [`MAX_IO_QUEUE`] so `close` can always queue its `Close` plus a `Closed`
/// update for every subscriber without shedding any of them.
pub(crate) const MAX_SUBSCRIPTIONS: usize = MAX_IO_QUEUE - 1;

/// Why a call has no value. Never holds arguments; `Convex` holds what the function threw.
#[derive(Clone, PartialEq)]
pub enum CallError {
    /// The client closed before the answer came.
    Closed,
    /// The function failed without a `ConvexError` (a bug, or a bad path or arguments).
    Message(String),
    /// `ConvexError(data)`: `{ code, error, ... }` by the contract.
    Convex { message: String, data: Value },
}

/// Never the message or data: server error text and thrown data can quote
/// student data, so a `CallError` in a log line must not carry them.
impl std::fmt::Debug for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Closed => f.write_str("Closed"),
            Self::Message(_) => f.write_str("Message(<redacted>)"),
            Self::Convex { .. } => f.write_str("Convex(<redacted>)"),
        }
    }
}

/// Monotonic milliseconds and backoff jitter, so tests can drive time.
pub(crate) trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
    /// A delay of about `ms`, never more.
    fn jitter(&self, ms: u64) -> u64;
}

pub(crate) struct SystemClock(Instant);

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        self.0.elapsed().as_millis() as u64
    }

    /// Between half of `ms` and all of it.
    fn jitter(&self, ms: u64) -> u64 {
        ms / 2 + random_u64() % (ms / 2 + 1)
    }
}

/// One subscriber's handle, for [`ConvexClient::unsubscribe`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SubscriptionId(pub u64);

/// Where a call's answer came from, for its log line.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Served {
    /// A query a live watch already holds: answered here, nothing sent.
    Local,
    Server,
}

type Update = Result<Value, CallError>;
type Callback = Arc<dyn Fn(Update) + Send + Sync>;

struct Subscription {
    subscriber: SubscriberId,
    on_update: Callback,
    /// The last result handed over, so only changes are.
    last: Option<FunctionResult>,
    /// An update for the current result was shed by a full io queue and is
    /// still owed; the drainer retries it once the queue empties, so a
    /// one-shot query can't hang on a result that already arrived.
    owed: bool,
}

/// A socket call or an update, run outside the lock.
enum Io {
    Open {
        epoch: u64,
    },
    /// A frame for socket `epoch`; dropped if that socket is gone by then.
    /// `action_id` is set for an action's frame, marked sent only as it is
    /// handed to the socket (see `BaseConvexClient::mark_action_sent`).
    Send {
        epoch: u64,
        text: String,
        action_id: Option<u32>,
    },
    Close(Arc<dyn ConvexSocket>),
    /// A subscriber update; the id (when it belongs to a live subscription)
    /// lets a queue shed mark that subscription as owed a retry.
    Update(Option<SubscriptionId>, Callback, Update),
    AuthError,
}

/// Connection lifecycle of the single Convex WebSocket.
enum Link {
    /// No socket and nothing scheduled; the next call wakes it via `Backoff { at_ms: now }`.
    Idle,
    /// Waiting until `at_ms` before opening the next socket.
    Backoff { at_ms: u64 },
    /// Opening socket `epoch`; `socket` arrives when `ConvexNetwork::open` returns, and `opened`
    /// records a synchronous `on_open` callback that arrived before `open` returned.
    Opening {
        epoch: u64,
        socket: Option<Arc<dyn ConvexSocket>>,
        opened: bool,
    },
    /// Socket `epoch` is open and carrying Convex sync frames.
    Open {
        epoch: u64,
        socket: Arc<dyn ConvexSocket>,
    },
    /// Permanently closed; no further calls or reconnects.
    Closed,
}

impl Link {
    fn is_live(&self) -> bool {
        matches!(self, Self::Opening { .. } | Self::Open { .. })
    }

    fn is_open(&self) -> bool {
        matches!(self, Self::Open { .. })
    }

    fn is_closed(&self) -> bool {
        matches!(self, Self::Closed)
    }

    fn is_idle(&self) -> bool {
        matches!(self, Self::Idle)
    }

    fn reconnect_at(&self) -> Option<u64> {
        match self {
            Self::Backoff { at_ms } => Some(*at_ms),
            _ => None,
        }
    }

    fn epoch(&self) -> Option<u64> {
        match self {
            Self::Opening { epoch, .. } | Self::Open { epoch, .. } => Some(*epoch),
            _ => None,
        }
    }

    fn has_epoch(&self, epoch: u64) -> bool {
        self.epoch() == Some(epoch)
    }

    fn socket_for(&self, epoch: u64) -> Option<Arc<dyn ConvexSocket>> {
        match self {
            Self::Opening {
                epoch: current,
                socket: Some(socket),
                ..
            }
            | Self::Open {
                epoch: current,
                socket,
            } if *current == epoch => Some(socket.clone()),
            _ => None,
        }
    }

    fn take_socket(&mut self) -> Option<Arc<dyn ConvexSocket>> {
        match self {
            Self::Opening { socket, .. } => socket.take(),
            Self::Open { .. } => {
                let prev = mem::replace(self, Self::Idle);
                match prev {
                    Self::Open { socket, .. } => Some(socket),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn debug_assert_invariants(&self) {
        debug_assert!(
            !matches!(
                self,
                Self::Opening {
                    opened: true,
                    socket: Some(_),
                    ..
                }
            ),
            "opening link with both socket and opened must transition to Open"
        );
    }
}

/// Pushes an `Io` item onto `io`, keeping its length at or below [`MAX_IO_QUEUE`].
///
/// Returns `false` when an `Io::Send` cannot fit even after pruning stale epochs and
/// shedding queued updates and stale `Close`s (the caller drops the stuck socket), or
/// when an `Io::Update` had to be shed; the second value is the subscription whose
/// queued update was shed to make room, so the caller can mark it owed a retry.
/// Shedding prefers a subscription's update (it is owed a retry), then a queued
/// `Close` (its epoch is already stale; the socket times out server-side), then —
/// never to make room for another update, whose caller is owed a retry or a direct
/// delivery instead — an update with no subscription behind it (a subscribe error:
/// shedding it loses the caller's only answer, so only a frame or a lifecycle item
/// that cannot be refused without worse damage may), then — for an
/// `Open`/`Close`/`AuthError` only, never to make room for a frame or an update, so
/// the owner still hears of it — a queued `AuthError`; never a live frame or
/// `Open`: dropping one of those would silently break the protocol version chain
/// or stall the reconnect, so a queue full of nothing but live frames refuses the
/// new item.
fn push_io(
    io: &mut VecDeque<Io>,
    current_epoch: Option<u64>,
    item: Io,
) -> (bool, Option<SubscriptionId>) {
    if io.len() >= MAX_IO_QUEUE {
        io.retain(|entry| match entry {
            Io::Send { epoch, .. } | Io::Open { epoch } => Some(*epoch) == current_epoch,
            Io::Close(_) | Io::Update(..) | Io::AuthError => true,
        });
    }
    let mut shed = None;
    if io.len() >= MAX_IO_QUEUE {
        if let Some(pos) = io
            .iter()
            .position(|entry| matches!(entry, Io::Update(Some(_), ..)))
        {
            if let Some(Io::Update(id, ..)) = io.get(pos) {
                shed = *id;
            }
            io.remove(pos);
        } else if let Some(pos) = io.iter().position(|entry| matches!(entry, Io::Close(_))) {
            // Even for an incoming frame or update: a stale `Close` is worth
            // less than a live socket (refusing the frame drops it) or an
            // answer a caller is waiting on (a shed one-shot update would
            // hang its query until the caller's timeout).
            io.remove(pos);
        } else if matches!(item, Io::Update(..)) {
            // Only subscription-less updates (subscribe errors, whose caller
            // has no owed retry) and live items are left: refuse this update
            // — its caller retries or delivers directly — rather than lose
            // an answer already queued.
            warn!(queued = io.len(), "convex io queue full; dropping update");
            return (false, None);
        } else if let Some(pos) = io.iter().position(|entry| matches!(entry, Io::Update(..))) {
            io.remove(pos);
        } else if matches!(item, Io::Send { .. }) {
            return (false, None);
        } else if let Some(pos) = io.iter().position(|entry| matches!(entry, Io::AuthError)) {
            io.remove(pos);
        } else {
            // Nothing but live frames/opens: refuse rather than drop one.
            return (false, None);
        }
    }
    io.push_back(item);
    debug_assert!(io.len() <= MAX_IO_QUEUE);
    (true, shed)
}

struct State {
    base: BaseConvexClient,
    session_id: SessionId,
    link: Link,
    /// Monotonic socket epoch; a listener's calls count only while its epoch matches `link`.
    next_epoch: u64,
    connection_count: u32,
    last_close_reason: String,
    backoff_ms: u64,
    /// When the current socket opened, if it has: a long-lived socket that
    /// drops earns the initial backoff again, not the grown one.
    opened_ms: Option<u64>,
    last_server_ms: u64,
    /// When a call was last made or a socket last opened.
    last_used_ms: u64,
    /// Calls waiting for their answer.
    pending: usize,
    next_subscription: u64,
    subscriptions: HashMap<SubscriptionId, Subscription>,
    /// Socket calls and updates waiting to run, in order.
    io: VecDeque<Io>,
    /// A thread is running `io`; others leave theirs to it.
    draining: bool,
    /// Something changed that the timer thread should look at.
    woken: bool,
    /// A new identity was sent and no transition has come since: a cached failure may be the
    /// old identity's (an expired JWT's `unauthenticated`), so it isn't handed out.
    auth_changed: bool,
}

impl State {
    fn push_io(&mut self, item: Io) -> bool {
        let (pushed, shed) = push_io(&mut self.io, self.link.epoch(), item);
        if let Some(id) = shed
            && let Some(subscription) = self.subscriptions.get_mut(&id)
        {
            subscription.owed = true;
        }
        pushed
    }

    fn debug_assert_invariants(&self) {
        self.link.debug_assert_invariants();
        // `close` alone may exceed the cap, by the `Closed` it owes every
        // subscriber (and the socket's `Close`) on top of the subscribe
        // errors already queued.
        debug_assert!(
            self.io.len()
                <= if self.link.is_closed() {
                    MAX_IO_QUEUE + MAX_SUBSCRIPTIONS + 1
                } else {
                    MAX_IO_QUEUE
                }
        );
        debug_assert!(self.base.ongoing_request_count() <= MAX_ONGOING_REQUESTS);
        if let Some(epoch) = self.link.epoch() {
            debug_assert!(epoch <= self.next_epoch);
        }
        if self.link.is_closed() {
            debug_assert!(self.subscriptions.is_empty());
            debug_assert_eq!(self.base.ongoing_request_count(), 0);
        }
    }
}

pub struct ConvexClient {
    url: String,
    network: Arc<dyn ConvexNetwork>,
    on_auth_error: Box<dyn Fn() + Send + Sync>,
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
    wake: Condvar,
    span: Span,
    me: Weak<ConvexClient>,
}

impl ConvexClient {
    /// A client for the deployment at `url`, connecting at once on its own timer thread.
    pub fn new(
        url: &str,
        network: Arc<dyn ConvexNetwork>,
        on_auth_error: impl Fn() + Send + Sync + 'static,
    ) -> Arc<Self> {
        let clock = Arc::new(SystemClock(Instant::now()));
        Self::with_clock(url, network, Box::new(on_auth_error), clock, true)
    }

    /// Without `timer`, nothing happens on time until [`Self::tick`] is called.
    pub(crate) fn with_clock(
        url: &str,
        network: Arc<dyn ConvexNetwork>,
        on_auth_error: Box<dyn Fn() + Send + Sync>,
        clock: Arc<dyn Clock>,
        timer: bool,
    ) -> Arc<Self> {
        let now = clock.now_ms();
        let client = Arc::new_cyclic(|me| Self {
            url: sync_url(url),
            network,
            on_auth_error,
            clock,
            state: Mutex::new(State {
                base: BaseConvexClient::new(),
                session_id: random_session_id(),
                link: Link::Backoff { at_ms: now },
                next_epoch: 0,
                connection_count: 0,
                last_close_reason: "InitialConnect".into(),
                backoff_ms: INITIAL_BACKOFF_MS,
                opened_ms: None,
                last_server_ms: now,
                last_used_ms: now,
                pending: 0,
                next_subscription: 0,
                subscriptions: HashMap::new(),
                io: VecDeque::new(),
                draining: false,
                woken: false,
                auth_changed: false,
            }),
            wake: Condvar::new(),
            // One client serves every flow: its own lines belong to none of them (each call's
            // line is logged in its flow by `remote::backend`).
            span: info_span!(parent: None, "convex", src = "convex"),
            me: me.clone(),
        });
        if timer {
            let me = Arc::downgrade(&client);
            let spawned = std::thread::Builder::new()
                .name("convex-timer".into())
                .spawn(move || run_timer(me));
            if let Err(error) = spawned {
                client
                    .span
                    .in_scope(|| warn!(%error, "convex timer not started"));
            }
        }
        client
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets go of the lock, wakes the timer thread, and runs queued socket calls and updates.
    fn finish(&self, state: MutexGuard<'_, State>) {
        self.finish_quietly(state, true);
    }

    fn finish_quietly(&self, mut state: MutexGuard<'_, State>, wake: bool) {
        state.debug_assert_invariants();
        state.woken |= wake;
        let drain = !state.draining && !state.io.is_empty();
        state.draining |= drain;
        drop(state);
        if wake {
            self.wake.notify_all();
        }
        if drain {
            self.drain();
        }
    }

    /// Runs queued socket calls and updates in order, without the lock, until none are left.
    fn drain(&self) {
        /// A foreign call that panics must not leave `draining` stuck on a thread that unwound
        /// (the workspace builds with `panic = "unwind"`).
        struct Draining<'a>(&'a ConvexClient);
        impl Drop for Draining<'_> {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    self.0.state().draining = false;
                }
            }
        }
        let _draining = Draining(self);
        loop {
            let mut state = self.state();
            let Some(io) = state.io.pop_front() else {
                // Updates shed by a full queue are owed a retry now that it
                // has emptied; without this a result that already arrived
                // might never be handed over (no further transition is due).
                queue_owed_updates(&mut state);
                if state.io.is_empty() {
                    state.draining = false;
                    return;
                }
                continue;
            };
            match io {
                Io::Open { epoch } => {
                    if !matches!(state.link, Link::Opening { epoch: e, .. } if e == epoch) {
                        continue;
                    }
                    drop(state);
                    let listener = Arc::new(Listener {
                        client: self.me.clone(),
                        epoch,
                    });
                    // A foreign panic must not unwind through the caller or
                    // leave the link `Opening` with no socket coming.
                    let socket = match panic::catch_unwind(AssertUnwindSafe(|| {
                        self.network.open(self.url.clone(), listener)
                    })) {
                        Ok(socket) => socket,
                        Err(_) => {
                            warn!("convex network open panicked");
                            let mut state = self.state();
                            if state.link.has_epoch(epoch) {
                                let now = self.clock.now_ms();
                                self.drop_socket(&mut state, now, "OpenPanicked".into());
                                state.woken = true;
                                drop(state);
                                self.wake.notify_all();
                            }
                            continue;
                        }
                    };
                    let mut state = self.state();
                    match &mut state.link {
                        Link::Opening {
                            epoch: current,
                            socket: slot,
                            opened,
                        } if *current == epoch => {
                            if *opened {
                                // `on_open` fired synchronously inside `network.open`: complete
                                // the transition now that the socket handle is stored.
                                state.link = Link::Open { epoch, socket };
                                self.enter_open(&mut state);
                                state.debug_assert_invariants();
                            } else {
                                *slot = Some(socket);
                                state.debug_assert_invariants();
                            }
                        }
                        _ => {
                            drop(state);
                            if panic::catch_unwind(AssertUnwindSafe(|| socket.disconnect()))
                                .is_err()
                            {
                                warn!("convex socket disconnect panicked");
                            }
                        }
                    }
                }
                Io::Send {
                    epoch,
                    text,
                    action_id,
                } => {
                    let Some(socket) = state.link.socket_for(epoch) else {
                        // The socket died before this frame went out: an action
                        // in it was never sent and may go on the next socket.
                        if let Some(action_id) = action_id {
                            state.base.mark_action_unsent(action_id);
                        }
                        continue;
                    };
                    // Mark before handing over, so a close racing the send
                    // still treats the action as in flight; a refused send
                    // unmarks it below.
                    if let Some(action_id) = action_id {
                        state.base.mark_action_sent(action_id);
                    }
                    drop(state);
                    // A panic mid-send is not a refused send: the frame may
                    // have gone out, so an action stays marked sent (a
                    // reconnect fails it rather than running it twice).
                    let sent = panic::catch_unwind(AssertUnwindSafe(|| socket.send(text)));
                    if !matches!(sent, Ok(true)) {
                        let mut state = self.state();
                        if matches!(sent, Ok(false))
                            && let Some(action_id) = action_id
                        {
                            state.base.mark_action_unsent(action_id);
                        }
                        if state.link.has_epoch(epoch) {
                            let now = self.clock.now_ms();
                            self.drop_socket(&mut state, now, "SendFailed".into());
                            state.woken = true;
                            drop(state);
                            self.wake.notify_all();
                        }
                    }
                }
                Io::Close(socket) => {
                    drop(state);
                    if panic::catch_unwind(AssertUnwindSafe(|| socket.disconnect())).is_err() {
                        warn!("convex socket disconnect panicked");
                    }
                }
                Io::Update(_, on_update, update) => {
                    drop(state);
                    // A panicking subscriber must not unwind through
                    // `subscribe`/`on_text` or stall the queue behind it.
                    if panic::catch_unwind(AssertUnwindSafe(|| on_update(update))).is_err() {
                        warn!("convex subscriber callback panicked");
                    }
                }
                Io::AuthError => {
                    drop(state);
                    if panic::catch_unwind(AssertUnwindSafe(|| (self.on_auth_error)())).is_err() {
                        warn!("convex auth-error callback panicked");
                    }
                }
            }
        }
    }

    /// Does whatever is due and returns when to call again (None: nothing will be due).
    pub(crate) fn tick(&self) -> Option<u64> {
        let _entered = self.span.enter();
        let now = self.clock.now_ms();
        let mut state = self.state();
        if state.link.is_closed() {
            return None;
        }
        if state.link.is_live() && now >= state.last_server_ms.saturating_add(SILENCE_MS) {
            self.drop_socket(&mut state, now, "InactiveServer".into());
        }
        let busy = state.pending > 0 || !state.subscriptions.is_empty();
        // Idle applies in every link state, not only `Open`: a client nobody
        // is using whose handshake never completes (or whose server stays
        // down) would otherwise reconnect forever, waking the phone on every
        // backoff, instead of going quiet until the next call.
        if !busy && !state.link.is_idle() && now >= state.last_used_ms.saturating_add(IDLE_MS) {
            info!("convex socket idle");
            Self::close_socket(&mut state, Link::Idle);
            state.last_close_reason = "Idle".into();
        }
        if matches!(state.link, Link::Backoff { at_ms } if now >= at_ms) {
            self.open_socket(&mut state, now);
        }
        let silence = state
            .link
            .is_live()
            .then_some(state.last_server_ms.saturating_add(SILENCE_MS));
        let reconnect = state.link.reconnect_at();
        let idle =
            (!busy && !state.link.is_idle()).then_some(state.last_used_ms.saturating_add(IDLE_MS));
        let next = silence.into_iter().chain(reconnect).chain(idle).min();
        self.finish_quietly(state, false);
        next
    }

    /// Sends `jwt` as this client's identity from now on, on this socket and every later one;
    /// None signs out.
    pub fn set_auth(&self, jwt: Option<String>) {
        let _entered = self.span.enter();
        let mut state = self.state();
        if state.link.is_closed() {
            // A closed client sends nothing again; storing the JWT would
            // only keep a live credential in memory for no purpose.
            return;
        }
        let token = jwt.map_or(AuthenticationToken::None, AuthenticationToken::User);
        state.base.set_auth(token);
        state.auth_changed = true;
        // Handing in a token is use: the socket it was just sent on must not
        // idle-close before the owner's next call rides it.
        state.last_used_ms = self.clock.now_ms();
        self.flush(&mut state);
        self.finish(state);
    }

    /// A call is made: an idle client opens a socket again.
    fn use_now(&self, state: &mut State) {
        let now = self.clock.now_ms();
        state.last_used_ms = now;
        if state.link.is_idle() {
            state.link = Link::Backoff { at_ms: now };
        }
    }

    fn next_backoff(&self, state: &mut State) -> u64 {
        let delay = self.clock.jitter(state.backoff_ms);
        state.backoff_ms = state.backoff_ms.saturating_mul(2).min(MAX_BACKOFF_MS);
        delay
    }

    /// Queues the next socket's opening.
    fn open_socket(&self, state: &mut State, now: u64) {
        state.next_epoch = state.next_epoch.saturating_add(1);
        let epoch = state.next_epoch;
        info!(connection = state.connection_count, "convex socket opening");
        state.link = Link::Opening {
            epoch,
            socket: None,
            opened: false,
        };
        state.push_io(Io::Open { epoch });
        state.last_server_ms = now;
    }

    /// Closes the socket, if any, and plans the next one after the backoff.
    fn drop_socket(&self, state: &mut State, now: u64, reason: String) {
        let reason = cap_reason(reason);
        info!(%reason, "convex socket closed");
        // A socket that stayed open a long while was healthy: its drop is a
        // fresh fault, not a continuation of the outage that grew the backoff
        // (a mutation-only client may never see the transition that resets it).
        if state
            .opened_ms
            .is_some_and(|opened| now.saturating_sub(opened) >= MAX_BACKOFF_MS)
        {
            state.backoff_ms = INITIAL_BACKOFF_MS;
        }
        let delay = self.next_backoff(state);
        Self::close_socket(
            state,
            Link::Backoff {
                at_ms: now.saturating_add(delay),
            },
        );
        state.last_close_reason = reason;
    }

    /// Closes the socket and schedules an immediate reconnect without inflating `backoff_ms`
    /// (for `AuthError`, where the server dropped the socket over a stale JWT, not a link fault).
    fn reconnect_now(&self, state: &mut State, now: u64, reason: String) {
        let reason = cap_reason(reason);
        info!(%reason, "convex socket closed");
        Self::close_socket(state, Link::Backoff { at_ms: now });
        state.last_close_reason = reason;
    }

    fn close_socket(state: &mut State, next: Link) {
        let socket = state.link.take_socket();
        state.next_epoch = state.next_epoch.saturating_add(1);
        state.link = next;
        state.opened_ms = None;
        // Drop queued frames/opens for dead epochs before queuing Close. An
        // action frame dropped here never went out, so it may be sent again
        // on the next socket instead of failing as in flight.
        let unsent_actions: Vec<u32> = state
            .io
            .iter()
            .filter_map(|entry| match entry {
                Io::Send { action_id, .. } => *action_id,
                _ => None,
            })
            .collect();
        state
            .io
            .retain(|entry| !matches!(entry, Io::Send { .. } | Io::Open { .. }));
        for action_id in unsent_actions {
            state.base.mark_action_unsent(action_id);
        }
        if let Some(socket) = socket {
            state.push_io(Io::Close(socket));
        }
        // Whatever was queued is sent again after the next Connect.
        state.base.clear_outgoing_messages();
    }

    /// Sends what the base client queued, while the socket is open.
    fn flush(&self, state: &mut State) {
        if !state.link.is_open() {
            // Rebuilt from canonical state in `enter_open` on the next socket.
            state.base.clear_outgoing_messages();
            return;
        }
        while let Some(message) = state.base.pop_next_message() {
            if !self.send(state, message) {
                return;
            }
        }
    }

    /// Queues `message` for the current socket. Returns `false` if the queue overflowed and the
    /// socket was dropped.
    fn send(&self, state: &mut State, message: ClientMessage) -> bool {
        let Some(epoch) = state.link.epoch() else {
            return false;
        };
        let kind: &str = message.as_ref();
        let kind = kind.to_owned();
        let action_id = match &message {
            ClientMessage::Action { request_id, .. } => Some(*request_id),
            _ => None,
        };
        let text = match Value::try_from(message) {
            Ok(json) => json.to_string(),
            Err(error) => {
                warn!(%kind, %error, "convex frame not written");
                return true;
            }
        };
        if !state.push_io(Io::Send {
            epoch,
            text,
            action_id,
        }) {
            warn!(
                queued = state.io.len(),
                "convex io queue full; dropping socket"
            );
            let now = self.clock.now_ms();
            self.drop_socket(state, now, "IoQueueFull".into());
            return false;
        }
        true
    }

    /// Runs the Convex `Connect` handshake and flushes ongoing work once `state.link` is `Open`.
    fn enter_open(&self, state: &mut State) {
        info!("convex socket open");
        state.last_used_ms = self.clock.now_ms();
        state.opened_ms = Some(state.last_used_ms);
        // The handshake completing is the server answering: the silence
        // deadline runs from here, not from when opening started, so a
        // slow handshake doesn't leave the fresh socket a second to live.
        state.last_server_ms = state.last_used_ms;
        state.base.clear_outgoing_messages();
        let connect = ClientMessage::Connect {
            session_id: state.session_id,
            connection_count: state.connection_count,
            last_close_reason: state.last_close_reason.clone(),
            max_observed_timestamp: state.base.max_observed_timestamp(),
            client_ts: Some(unix_ms()),
        };
        state.connection_count = state.connection_count.saturating_add(1);
        // A watch that failed (its JWT ran out while offline) hears the same error again on
        // this socket, so its owner renews instead of waiting on a change that never comes.
        for subscription in state.subscriptions.values_mut() {
            if !matches!(subscription.last, Some(FunctionResult::Value(_))) {
                subscription.last = None;
                // The re-delivery waits for this socket's transition, not the
                // drainer's owed-retry of the cached error.
                subscription.owed = false;
            }
        }
        if !self.send(state, connect) {
            return;
        }
        state.base.resend_ongoing_queries_mutations();
        self.flush(state);
    }

    fn on_open(&self, epoch: u64) {
        let _entered = self.span.enter();
        let mut state = self.state();
        match &mut state.link {
            Link::Opening {
                epoch: current,
                socket,
                opened,
            } if *current == epoch => {
                if let Some(socket) = socket.take() {
                    state.link = Link::Open { epoch, socket };
                    self.enter_open(&mut state);
                    self.finish(state);
                } else {
                    *opened = true;
                }
            }
            _ => {}
        }
    }

    fn on_text(&self, epoch: u64, text: String) {
        let _entered = self.span.enter();
        let mut state = self.state();
        if !state.link.has_epoch(epoch) {
            return;
        }
        if !state.link.is_open() {
            // A frame before `on_open` (callback reordering in the socket
            // layer) predates our `Connect`: applying it would corrupt the
            // protocol state the handshake is about to rebuild.
            warn!("convex frame before socket open; ignoring");
            return;
        }
        let now = self.clock.now_ms();
        state.last_server_ms = now;
        if text.len() > MAX_FRAME_BYTES {
            warn!(bytes = text.len(), "convex frame too large");
            self.drop_socket(&mut state, now, "FrameTooLarge".into());
            self.finish(state);
            return;
        }
        let message = serde_json::from_str::<Value>(&text)
            .map_err(WireError::from)
            .and_then(ServerMessage::try_from);
        match message {
            // The error can quote the frame: only that it failed is logged.
            Err(_) => {
                warn!("convex frame unreadable");
                self.drop_socket(&mut state, now, "ProtocolError".into());
            }
            Ok(ServerMessage::AuthError { base_version, .. }) => {
                // The server closes after it; reconnect at once without
                // inflating backoff_ms. But an `AuthError` for an identity a
                // newer `set_auth` has already superseded (its `base_version`
                // is behind the latest `Authenticate`) must not drop the
                // fresh token or tell the owner to fetch another: the next
                // socket simply resends the current identity.
                let stale = base_version
                    .is_some_and(|base| base.saturating_add(1) < state.base.identity_version());
                if stale {
                    warn!("convex token rejected for a superseded identity");
                    self.reconnect_now(&mut state, now, "AuthError".into());
                } else {
                    // The next socket goes without the token, and the owner
                    // hands in a new one.
                    warn!("convex token rejected");
                    state.base.set_auth(AuthenticationToken::None);
                    // Cached results are the rejected identity's: don't hand a
                    // value (or failure) from them to a new subscriber until a
                    // transition on the unauthenticated socket replaces them.
                    state.auth_changed = true;
                    self.reconnect_now(&mut state, now, "AuthError".into());
                    state.push_io(Io::AuthError);
                }
            }
            Ok(message) => {
                let transition_identity = match &message {
                    ServerMessage::Transition { end_version, .. } => Some(end_version.identity),
                    _ => None,
                };
                match state.base.receive_message(message) {
                    Ok(updated) => {
                        // A server that only fails or pings keeps the backoff growing.
                        if let Some(identity) = transition_identity {
                            state.backoff_ms = INITIAL_BACKOFF_MS;
                            // Only a transition at (or past) the latest identity
                            // proves cached results are the new identity's; one
                            // already in flight when `set_auth` ran is the old
                            // identity's and must not clear the withholding.
                            if identity >= state.base.identity_version() {
                                state.auth_changed = false;
                            }
                        }
                        if updated {
                            queue_updates(&mut state);
                        }
                    }
                    Err(reason) => {
                        // The reason can quote a server error message: cap it
                        // before it reaches the log or the next `Connect`.
                        let reason = cap_reason(reason);
                        warn!(%reason, "convex protocol restarts");
                        self.drop_socket(&mut state, now, reason);
                    }
                }
            }
        }
        self.finish(state);
    }

    fn on_closed(&self, epoch: u64, reason: String) {
        let _entered = self.span.enter();
        let mut state = self.state();
        if !state.link.has_epoch(epoch) {
            return;
        }
        let now = self.clock.now_ms();
        self.drop_socket(&mut state, now, reason);
        self.finish(state);
    }

    /// Follows the query `path(args)`; `on_update` gets each new result, on the socket's thread
    /// (or this one, for a result already known).
    pub fn subscribe(
        &self,
        path: &str,
        args: Value,
        on_update: impl Fn(Update) + Send + Sync + 'static,
    ) -> SubscriptionId {
        self.subscribe_served(path, args, on_update).0
    }

    /// [`Self::subscribe`], also saying whether a watch already held the first result.
    fn subscribe_served(
        &self,
        path: &str,
        args: Value,
        on_update: impl Fn(Update) + Send + Sync + 'static,
    ) -> (SubscriptionId, Served) {
        let _entered = self.span.enter();
        let mut state = self.state();
        let id = SubscriptionId(state.next_subscription);
        state.next_subscription = state.next_subscription.saturating_add(1);
        let on_update: Callback = Arc::new(on_update);
        let request = if state.link.is_closed() {
            Err(CallError::Closed)
        } else if state.subscriptions.len() >= MAX_SUBSCRIPTIONS {
            warn!(
                subscriptions = state.subscriptions.len(),
                "convex subscription limit reached"
            );
            Err(CallError::Message("too many subscriptions".into()))
        } else {
            parse_path(path).and_then(|path| Ok((path, parse_args(args)?)))
        };
        let (path, args) = match request {
            Ok(request) => request,
            Err(error) => {
                // No subscription is stored for this id, so a shed update
                // has no owed-retry to ride: deliver it directly once the
                // queue has had its chance, or a one-shot query hangs on
                // an error that was decided here. On a closed client the
                // queue holds `Closed`s owed to subscribers already taken
                // out of the map (no owed retry either), and queueing this
                // error could shed one of them, so it goes direct at once.
                let queued = !state.link.is_closed()
                    && state.push_io(Io::Update(None, on_update.clone(), Err(error.clone())));
                self.finish(state);
                if !queued
                    && panic::catch_unwind(AssertUnwindSafe(|| on_update(Err(error)))).is_err()
                {
                    warn!("convex subscriber callback panicked");
                }
                return (id, Served::Local);
            }
        };
        self.use_now(&mut state);
        let subscriber = state.base.subscribe(path, args);
        // While an identity change is unconfirmed, a cached result (value or
        // failure) may be the previous identity's: withhold it from a new
        // subscriber until a transition at the new identity lands.
        let last = state
            .base
            .latest_results()
            .get(&subscriber)
            .filter(|_| !state.auth_changed)
            .cloned();
        let served = if last.is_some() {
            Served::Local
        } else {
            Served::Server
        };
        let mut owed = false;
        if let Some(result) = &last {
            let update = Io::Update(Some(id), on_update.clone(), outcome_of(result.clone()));
            if !state.push_io(update) {
                // Shed by a full queue: owed a retry when it empties, and
                // `last` stays set so the retry is the same result.
                owed = true;
            }
        }
        state.subscriptions.insert(
            id,
            Subscription {
                subscriber,
                on_update,
                last,
                owed,
            },
        );
        self.flush(&mut state);
        self.finish(state);
        (id, served)
    }

    pub fn unsubscribe(&self, id: SubscriptionId) {
        let _entered = self.span.enter();
        let mut state = self.state();
        if let Some(subscription) = state.subscriptions.remove(&id) {
            // Updates already queued for this subscription are not
            // delivered after it ends (a drainer stuck elsewhere
            // would otherwise call back into a watch its owner has
            // torn down). Only when the subscription was live: after
            // `close`, the queued `Closed` for this id is a one-shot
            // query's only answer and must stay.
            state
                .io
                .retain(|entry| !matches!(entry, Io::Update(Some(queued), ..) if *queued == id));
            state.base.unsubscribe(subscription.subscriber);
            // The watch kept the socket busy until now: the idle grace
            // runs from its end, not from when it was subscribed.
            state.last_used_ms = self.clock.now_ms();
            self.flush(&mut state);
        }
        self.finish(state);
    }

    /// Closed: it makes no more calls.
    #[cfg(test)]
    pub(crate) fn closed(&self) -> bool {
        self.state().link.is_closed()
    }

    /// A query's current result: followed until its first result, then dropped.
    pub async fn query(&self, path: &str, args: Value) -> (Update, Served) {
        let (sender, receiver) = oneshot::channel();
        let sender = Mutex::new(Some(sender));
        let (id, served) = self.subscribe_served(path, args, move |update| {
            let sender = sender.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(sender) = sender {
                // The caller gave up (timed out): nobody wants the answer.
                #[expect(clippy::let_underscore_must_use, reason = "see above")]
                let _ = sender.send(update);
            }
        });
        /// Unsubscribes however the read ends (a caller that times out drops it).
        struct Unsubscribe<'a>(&'a ConvexClient, SubscriptionId);
        impl Drop for Unsubscribe<'_> {
            fn drop(&mut self) {
                self.0.unsubscribe(self.1);
            }
        }
        let _unsubscribe = Unsubscribe(self, id);
        (receiver.await.unwrap_or(Err(CallError::Closed)), served)
    }

    /// Runs a mutation; it resolves once the server's state includes it.
    pub async fn mutation(&self, path: &str, args: Value) -> Update {
        self.request(path, args, false).await
    }

    /// Runs an action; it resolves on its response.
    pub async fn action(&self, path: &str, args: Value) -> Update {
        self.request(path, args, true).await
    }

    async fn request(&self, path: &str, args: Value, action: bool) -> Update {
        let path = parse_path(path)?;
        let args = parse_args(args)?;
        let receiver = {
            let _entered = self.span.enter();
            let mut state = self.state();
            if state.link.is_closed() {
                return Err(CallError::Closed);
            }
            if state.base.ongoing_request_count() >= MAX_ONGOING_REQUESTS {
                warn!(
                    ongoing = state.base.ongoing_request_count(),
                    "convex ongoing request limit reached"
                );
                return Err(CallError::Message("too many ongoing requests".into()));
            }
            let receiver = if action {
                state.base.action(path, args)
            } else {
                state.base.mutation(path, args)
            };
            self.use_now(&mut state);
            state.pending = state.pending.saturating_add(1);
            self.flush(&mut state);
            self.finish(state);
            receiver
        };
        /// Counts the call as answered however it ends (a caller that times out drops it).
        struct Pending<'a>(&'a ConvexClient);
        impl Drop for Pending<'_> {
            fn drop(&mut self) {
                let mut state = self.0.state();
                state.pending = state.pending.saturating_sub(1);
                state.last_used_ms = self.0.clock.now_ms();
            }
        }
        let _pending = Pending(self);
        match receiver.await {
            Ok(result) => outcome_of(result),
            Err(_canceled) => Err(CallError::Closed),
        }
    }

    /// Closes the socket, fails pending calls and stops the timer thread.
    pub fn close(&self) {
        let _entered = self.span.enter();
        let mut state = self.state();
        if state.link.is_closed() {
            return;
        }
        info!("convex client closed");
        // Drop the JWT with the socket: a closed client never reconnects,
        // so keeping the credential in the base state only retains it in
        // memory. (`close_socket` below clears the queued `Authenticate`.)
        state.base.set_auth(AuthenticationToken::None);
        // A queued update with no subscription behind it is a subscribe
        // error, already that caller's terminal answer and owed no
        // `Closed` of its own. Take those out before `close_socket`:
        // queueing the socket's `Close` into a full queue would shed one
        // of them to make room, hanging that caller (see `push_io`).
        let mut kept: VecDeque<Io> = VecDeque::new();
        let mut rest: VecDeque<Io> = VecDeque::new();
        for entry in state.io.drain(..) {
            match entry {
                Io::Update(None, ..) => kept.push_back(entry),
                entry => rest.push_back(entry),
            }
        }
        state.io = rest;
        Self::close_socket(&mut state, Link::Closed);
        state.base.cancel_requests();
        // Queued subscription updates/auth-errors are superseded by
        // `Closed`; dropping them (keeping the socket's `Close`) plus the
        // subscription cap guarantees every subscriber's `Closed` fits the
        // queue unshed — a shed one would hang a one-shot query awaiting its
        // answer. The subscribe errors taken out above are kept ahead of
        // the `Closed`s, so a blocking subscriber cannot starve them: the
        // queue may then hold up to a cap of those plus a cap of `Closed`s
        // and the socket's `Close`, once, while it drains. Only the newest
        // socket's `Close` is kept: older queued closes are already-stale
        // sockets (the shedding tradeoff above), and keeping them all
        // could still overflow the queue past the cap.
        let mut newest_close = None;
        for entry in state.io.drain(..) {
            match entry {
                Io::Close(_) => newest_close = Some(entry),
                _ => {}
            }
        }
        if let Some(close) = newest_close {
            kept.push_back(close);
        }
        state.io = kept;
        for (id, subscription) in mem::take(&mut state.subscriptions) {
            let update = Io::Update(Some(id), subscription.on_update, Err(CallError::Closed));
            state.io.push_back(update);
        }
        debug_assert!(state.io.len() <= MAX_IO_QUEUE + MAX_SUBSCRIPTIONS + 1);
        self.finish(state);
    }
}

impl Drop for ConvexClient {
    fn drop(&mut self) {
        let state = self.state.get_mut().unwrap_or_else(PoisonError::into_inner);
        if let Some(socket) = state.link.take_socket()
            // A foreign panic in `drop` must not unwind (or abort, if this
            // drop is itself part of an unwind), as at every other
            // disconnect site.
            && panic::catch_unwind(AssertUnwindSafe(|| socket.disconnect())).is_err()
        {
            warn!("convex socket disconnect panicked");
        }
    }
}

/// Ticks on time until the client closes or is dropped. A foreign callback that panics is
/// caught (the workspace builds with `panic = "unwind"`), logged, and retried after the backoff.
fn run_timer(client: Weak<ConvexClient>) {
    loop {
        let Some(client) = client.upgrade() else {
            return;
        };
        let next = panic::catch_unwind(AssertUnwindSafe(|| client.tick())).unwrap_or_else(|_| {
            client
                .span
                .in_scope(|| warn!("convex timer: a callback panicked"));
            let mut state = client.state();
            Some(
                client
                    .clock
                    .now_ms()
                    .saturating_add(client.next_backoff(&mut state)),
            )
        });
        let mut state = client.state();
        if state.link.is_closed() {
            return;
        }
        if mem::take(&mut state.woken) {
            continue;
        }
        let wait = next.map_or(MAX_TIMER_WAIT, |at| {
            Duration::from_millis(at.saturating_sub(client.clock.now_ms())).min(MAX_TIMER_WAIT)
        });
        let (mut state, _) = client
            .wake
            .wait_timeout(state, wait)
            .unwrap_or_else(PoisonError::into_inner);
        state.woken = false;
    }
}

/// Queues an update for each subscription whose result changed.
fn queue_updates(state: &mut State) {
    queue_updates_inner(state, false);
}

/// Queues the updates a full io queue shed earlier (see `Subscription::owed`).
fn queue_owed_updates(state: &mut State) {
    queue_updates_inner(state, true);
}

fn queue_updates_inner(state: &mut State, owed_only: bool) {
    let current_epoch = state.link.epoch();
    let State {
        base,
        subscriptions,
        io,
        auth_changed,
        ..
    } = state;
    // An unconfirmed identity change withholds cached results (see
    // `subscribe_served`); owed updates stay owed until it confirms.
    if *auth_changed {
        return;
    }
    let results = base.latest_results();
    // Shed/queued events in the order they happened, replayed below: a
    // subscription whose queued update was shed but which then queued the
    // current result in this same pass is not owed a duplicate retry, and
    // one whose fresh update was shed by a later push still is.
    let mut owed_events: Vec<(SubscriptionId, bool)> = Vec::new();
    for (id, subscription) in subscriptions.iter_mut() {
        if owed_only && !subscription.owed {
            continue;
        }
        let Some(result) = results.get(&subscription.subscriber) else {
            continue;
        };
        if subscription.last.as_ref() != Some(result) || subscription.owed {
            let (pushed, shed_id) = push_io(
                io,
                current_epoch,
                Io::Update(
                    Some(*id),
                    subscription.on_update.clone(),
                    outcome_of(result.clone()),
                ),
            );
            if let Some(shed_id) = shed_id {
                owed_events.push((shed_id, true));
            }
            if pushed {
                subscription.last = Some(result.clone());
                subscription.owed = false;
                owed_events.push((*id, false));
            } else {
                subscription.owed = true;
            }
        }
    }
    for (id, owed) in owed_events {
        if let Some(subscription) = subscriptions.get_mut(&id) {
            subscription.owed = owed;
        }
    }
}

struct Listener {
    client: Weak<ConvexClient>,
    epoch: u64,
}

impl ConvexSocketListener for Listener {
    fn on_open(&self) {
        if let Some(client) = self.client.upgrade() {
            client.on_open(self.epoch);
        }
    }

    fn on_text(&self, text: String) {
        if let Some(client) = self.client.upgrade() {
            client.on_text(self.epoch, text);
        }
    }

    fn on_closed(&self, reason: String) {
        if let Some(client) = self.client.upgrade() {
            client.on_closed(self.epoch, reason);
        }
    }
}

/// Caps and sanitizes a close reason before it is logged or echoed to the
/// server in the next `Connect`: socket/server error text is unbounded,
/// can quote more than a reason should carry, and must not forge log lines.
fn cap_reason(reason: String) -> String {
    const MAX_REASON_CHARS: usize = 128;
    super::sanitize_for_log(&reason, MAX_REASON_CHARS)
}

/// `https://host` → `wss://host/api/sync` (as convex-rs's `deployment_to_ws_url`).
fn sync_url(url: &str) -> String {
    // A configured URL can arrive with surrounding whitespace (a pasted
    // config value); a query/fragment on it is not part of the sync path,
    // and schemes are case-insensitive.
    let url = url.trim();
    let url = url.split(['?', '#']).next().unwrap_or(url);
    let url = url.trim_end_matches('/');
    let url = match url.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => format!("wss://{rest}"),
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => format!("ws://{rest}"),
        _ => url.to_owned(),
    };
    if url.ends_with("/api/sync") {
        url
    } else {
        format!("{url}/api/sync")
    }
}

fn parse_path(path: &str) -> Result<UdfPath, CallError> {
    path.parse()
        .map_err(|error| CallError::Message(format!("bad function path {path}: {error}")))
}

fn parse_args(args: Value) -> Result<BTreeMap<String, ConvexValue>, CallError> {
    let Value::Object(fields) = args else {
        return Err(CallError::Message("arguments must be an object".into()));
    };
    fields
        .into_iter()
        .map(|(key, value)| {
            // The top-level object is rebuilt from these fields, so a
            // `$`-prefixed name would turn the whole argument object into
            // a Convex tagged form (`{"$bytes": ..}` reads as bytes, not
            // as an object with that field) — the same refusal
            // `ConvexValue::try_from` applies to nested objects.
            if key.starts_with('$') {
                return Err(CallError::Message(
                    "argument names cannot start with '$'".into(),
                ));
            }
            let value = ConvexValue::try_from(value)
                .map_err(|error| CallError::Message(error.to_string()))?;
            Ok((key, value))
        })
        .collect()
}

fn outcome_of(result: FunctionResult) -> Update {
    match result {
        FunctionResult::Value(value) => Ok(value.0),
        FunctionResult::ErrorMessage(message) => Err(CallError::Message(message)),
        FunctionResult::ConvexError(error) => Err(CallError::Convex {
            message: error.message,
            data: error.data.0,
        }),
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// Random bits from std's per-process hash keys and the time (enough for jitter and a session
/// id; nothing secret).
fn random_u64() -> u64 {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos()),
    );
    hasher.finish()
}

fn random_session_id() -> SessionId {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&random_u64().to_le_bytes());
    bytes[8..].copy_from_slice(&random_u64().to_le_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    SessionId::from_bytes(bytes)
}

#[cfg(test)]
mod tests;
