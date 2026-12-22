use super::*;

#[test]
fn system_jitter_stays_between_half_and_all() {
    let clock = SystemClock(Instant::now());
    for _ in 0..100 {
        let delay = clock.jitter(30_000);
        assert!((15_000..=30_000).contains(&delay), "{delay}");
    }
}

#[test]
fn sync_url_points_at_api_sync() {
    assert_eq!(sync_url("https://a.example/"), "wss://a.example/api/sync");
    assert_eq!(
        sync_url("http://127.0.0.1:3210"),
        "ws://127.0.0.1:3210/api/sync"
    );
    assert_eq!(
        sync_url("wss://a.example/api/sync"),
        "wss://a.example/api/sync"
    );
    assert_eq!(sync_url("HTTPS://a.example"), "wss://a.example/api/sync");
    assert_eq!(
        sync_url("https://a.example/?deployment=x"),
        "wss://a.example/api/sync"
    );
    assert_eq!(
        sync_url("wss://a.example/api/sync?x=1"),
        "wss://a.example/api/sync"
    );
    // A pasted config value's surrounding whitespace is not part of the URL.
    assert_eq!(
        sync_url("  https://a.example/\n"),
        "wss://a.example/api/sync"
    );
}

#[test]
fn cap_reason_and_call_error_debug_never_forge_or_leak() {
    assert_eq!(
        cap_reason("gone\nFAKE log line\r\u{1b}[31m".into()),
        "gone FAKE log line  [31m"
    );
    // U+2028/U+2029 break log lines without being control characters, and
    // the bidi marks reorder what a reader sees.
    assert_eq!(
        cap_reason("a\u{2028}b\u{2029}c\u{200e}d\u{200f}e\u{061c}f".into()),
        "a b c d e f"
    );
    assert_eq!(cap_reason("x".repeat(200)).chars().count(), 128);
    let error = CallError::Convex {
        message: "secret-jwt".into(),
        data: Value::String("23ABC0001".into()),
    };
    let shown = format!("{error:?}");
    assert!(!shown.contains("secret-jwt"), "{shown}");
    assert!(!shown.contains("23ABC0001"), "{shown}");
}

#[test]
fn session_ids_differ() {
    assert_ne!(*random_session_id(), *random_session_id());
}

#[test]
fn push_io_caps_queue_and_rejects_send_overflow() {
    let mut io = VecDeque::new();
    let noop: Callback = Arc::new(|_| {});
    // Subscription-less updates (subscribe errors) have no owed retry, so
    // once the queue is full of them a further update is refused — its
    // caller delivers directly — instead of shedding an answer already
    // queued and hanging that caller.
    for i in 0..MAX_IO_QUEUE {
        assert!(
            push_io(
                &mut io,
                Some(1),
                Io::Update(None, noop.clone(), Ok(Value::from(i))),
            )
            .0
        );
    }
    for i in MAX_IO_QUEUE..(MAX_IO_QUEUE + 25) {
        assert!(
            !push_io(
                &mut io,
                Some(1),
                Io::Update(None, noop.clone(), Ok(Value::from(i))),
            )
            .0
        );
    }
    assert_eq!(io.len(), MAX_IO_QUEUE);
    assert!(
        matches!(io.front(), Some(Io::Update(None, _, Ok(value))) if value.as_i64() == Some(0)),
        "the oldest queued answer was not shed"
    );

    // A subscription's update is shed (and owed a retry) in preference to an
    // older subscribe error, even when the error queued first.
    io.clear();
    assert!(
        push_io(
            &mut io,
            Some(1),
            Io::Update(None, noop.clone(), Err(CallError::Closed)),
        )
        .0
    );
    for _ in 1..MAX_IO_QUEUE {
        assert!(
            push_io(
                &mut io,
                Some(1),
                Io::Update(Some(SubscriptionId(7)), noop.clone(), Ok(Value::Null)),
            )
            .0
        );
    }
    let (pushed, shed) = push_io(
        &mut io,
        Some(1),
        Io::Update(Some(SubscriptionId(8)), noop.clone(), Ok(Value::Null)),
    );
    assert!(pushed);
    assert_eq!(shed, Some(SubscriptionId(7)));
    assert!(
        matches!(io.front(), Some(Io::Update(None, ..))),
        "the subscribe error survived the shed"
    );

    // Filling with current-epoch Sends caps at MAX_IO_QUEUE and signals overflow on Send.
    io.clear();
    for i in 0..MAX_IO_QUEUE {
        assert!(
            push_io(
                &mut io,
                Some(2),
                Io::Send {
                    epoch: 2,
                    text: i.to_string(),
                    action_id: None,
                },
            )
            .0
        );
    }
    assert!(
        !push_io(
            &mut io,
            Some(2),
            Io::Send {
                epoch: 2,
                text: "overflow".into(),
                action_id: None,
            },
        )
        .0
    );
    assert_eq!(io.len(), MAX_IO_QUEUE);

    // Stale-epoch Sends are pruned to make room for the current epoch.
    assert!(
        push_io(
            &mut io,
            Some(3),
            Io::Send {
                epoch: 3,
                text: "fresh".into(),
                action_id: None,
            },
        )
        .0
    );
    assert_eq!(io.len(), 1);

    // A Send arriving at a queue full of updates sheds an update (reporting
    // its subscription as owed) instead of signalling overflow, which would
    // drop a healthy socket.
    io.clear();
    for _ in 0..MAX_IO_QUEUE {
        assert!(
            push_io(
                &mut io,
                Some(4),
                Io::Update(Some(SubscriptionId(7)), noop.clone(), Ok(Value::Null)),
            )
            .0
        );
    }
    let (pushed, shed) = push_io(
        &mut io,
        Some(4),
        Io::Send {
            epoch: 4,
            text: "frame".into(),
            action_id: None,
        },
    );
    assert!(pushed);
    assert_eq!(shed, Some(SubscriptionId(7)));
    assert_eq!(io.len(), MAX_IO_QUEUE);

    // An update sheds a stale queued Close rather than being dropped itself
    // (a dropped one-shot answer would hang its query), and a queue of
    // nothing but live frames refuses a new item instead of dropping a
    // live frame to make room.
    struct NoopSocket;
    impl ConvexSocket for NoopSocket {
        fn send(&self, _text: String) -> bool {
            true
        }
        fn disconnect(&self) {}
    }
    io.clear();
    assert!(push_io(&mut io, Some(5), Io::Close(Arc::new(NoopSocket))).0);
    for i in 1..MAX_IO_QUEUE {
        assert!(
            push_io(
                &mut io,
                Some(5),
                Io::Send {
                    epoch: 5,
                    text: i.to_string(),
                    action_id: None,
                },
            )
            .0
        );
    }
    assert_eq!(io.len(), MAX_IO_QUEUE);
    assert!(
        push_io(
            &mut io,
            Some(5),
            Io::Update(None, noop.clone(), Ok(Value::Null)),
        )
        .0,
        "the stale Close is shed for the update"
    );
    assert_eq!(io.len(), MAX_IO_QUEUE);
    assert!(
        !io.iter().any(|entry| matches!(entry, Io::Close(_))),
        "the Close, not a live frame, was shed"
    );
    // Now full of live sends plus that one update: shed the update for an
    // AuthError, then refuse a further update rather than drop a send (an
    // AuthError is not shed for an update: the owner must hear of it).
    assert!(push_io(&mut io, Some(5), Io::AuthError).0);
    assert!(
        !push_io(
            &mut io,
            Some(5),
            Io::Update(None, noop.clone(), Ok(Value::Null)),
        )
        .0
    );
    assert_eq!(io.len(), MAX_IO_QUEUE);
    assert_eq!(
        io.iter()
            .filter(|entry| matches!(entry, Io::Send { .. }))
            .count(),
        MAX_IO_QUEUE - 1,
        "no live frame was dropped"
    );

    // A frame sheds a stale queued Close too: refusing it would drop the
    // healthy live socket over a dead one's leftover close.
    io.clear();
    assert!(push_io(&mut io, Some(6), Io::Close(Arc::new(NoopSocket))).0);
    for i in 1..MAX_IO_QUEUE {
        assert!(
            push_io(
                &mut io,
                Some(6),
                Io::Send {
                    epoch: 6,
                    text: i.to_string(),
                    action_id: None,
                },
            )
            .0
        );
    }
    assert!(
        push_io(
            &mut io,
            Some(6),
            Io::Send {
                epoch: 6,
                text: "frame".into(),
                action_id: None,
            },
        )
        .0,
        "the stale Close is shed for the frame"
    );
    assert_eq!(io.len(), MAX_IO_QUEUE);
    assert!(
        !io.iter().any(|entry| matches!(entry, Io::Close(_))),
        "the Close, not the frame, was shed"
    );
}

#[test]
fn queue_updates_does_not_advance_last_when_io_queue_is_saturated() {
    use super::super::value::ConvexValue;
    use super::super::wire::{
        LogLinesMessage, QueryId, StateModification, StateVersion, Timestamp,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mut base = BaseConvexClient::new();
    let path: UdfPath = "messages:list".parse().unwrap();
    let subscriber = base.subscribe(path, Default::default());
    let _ = base
        .receive_message(ServerMessage::Transition {
            start_version: StateVersion::initial(),
            end_version: StateVersion {
                query_set: 1,
                identity: 0,
                ts: Timestamp::try_from(1u64).unwrap(),
            },
            modifications: vec![StateModification::QueryUpdated {
                query_id: QueryId::new(0),
                value: ConvexValue(serde_json::json!({ "v": 1 })),
                log_lines: LogLinesMessage(Vec::new()),
                journal: None,
            }],
            client_clock_skew: None,
            server_ts: None,
        })
        .unwrap();

    let delivered = Arc::new(AtomicUsize::new(0));
    let delivered_cb = delivered.clone();
    let mut subscriptions = HashMap::new();
    subscriptions.insert(
        SubscriptionId(1),
        Subscription {
            subscriber,
            on_update: Arc::new(move |_| {
                delivered_cb.fetch_add(1, Ordering::SeqCst);
            }),
            last: None,
            owed: false,
        },
    );

    // Fill io with current-epoch Send items so `push_io` must reject `Io::Update`.
    let mut io = VecDeque::new();
    for i in 0..MAX_IO_QUEUE {
        assert!(
            push_io(
                &mut io,
                Some(1),
                Io::Send {
                    epoch: 1,
                    text: i.to_string(),
                    action_id: None,
                },
            )
            .0
        );
    }

    let mut state = State {
        base,
        session_id: random_session_id(),
        link: Link::Opening {
            epoch: 1,
            socket: None,
            opened: false,
        },
        next_epoch: 1,
        connection_count: 0,
        last_close_reason: String::new(),
        backoff_ms: INITIAL_BACKOFF_MS,
        opened_ms: None,
        last_server_ms: 0,
        last_used_ms: 0,
        pending: 0,
        next_subscription: 2,
        subscriptions,
        auth_changed: false,
        io,
        draining: false,
        woken: false,
    };

    queue_updates(&mut state);
    assert!(
        state.subscriptions[&SubscriptionId(1)].last.is_none(),
        "dropped update must not advance subscription.last"
    );
    assert!(
        state.subscriptions[&SubscriptionId(1)].owed,
        "dropped update is owed a retry"
    );

    // Once space opens up, the next queue_updates enqueues the update and advances `last`.
    state.io.clear();
    queue_updates(&mut state);
    assert!(state.subscriptions[&SubscriptionId(1)].last.is_some());
    assert_eq!(state.io.len(), 1);
    if let Some(Io::Update(_, cb, update)) = state.io.pop_front() {
        cb(update);
    }
    assert_eq!(delivered.load(Ordering::SeqCst), 1);
}

#[test]
fn a_popped_but_unsent_action_is_resent_after_reconnect() {
    use futures::FutureExt;

    // Popping a frame into the io queue is not sending it: if the socket
    // dies before the drainer hands it over, the action goes again on the
    // next socket instead of failing as in flight.
    let mut base = BaseConvexClient::new();
    let path: UdfPath = "vtop:fetch".parse().unwrap();
    let mut receiver = std::pin::pin!(base.action(path, Default::default()));
    let popped = base.pop_next_message().unwrap();
    assert!(matches!(
        popped,
        ClientMessage::Action { request_id: 0, .. }
    ));
    base.resend_ongoing_queries_mutations();
    assert!(
        receiver.as_mut().now_or_never().is_none(),
        "unsent action must not fail on reconnect"
    );
    let mut resent = Vec::new();
    while let Some(message) = base.pop_next_message() {
        resent.push(message);
    }
    assert!(
        resent
            .iter()
            .any(|m| matches!(m, ClientMessage::Action { request_id: 0, .. })),
        "unsent action is resent: {resent:?}"
    );

    // Once marked sent, the same reconnect fails it instead of resending.
    let mut base = BaseConvexClient::new();
    let path: UdfPath = "vtop:fetch".parse().unwrap();
    let mut receiver = std::pin::pin!(base.action(path, Default::default()));
    let _ = base.pop_next_message().unwrap();
    base.mark_action_sent(0);
    base.resend_ongoing_queries_mutations();
    assert!(matches!(
        receiver.as_mut().now_or_never(),
        Some(Ok(FunctionResult::ErrorMessage(ref msg)))
            if msg.contains("Connection lost")
    ));
}

#[test]
fn queue_updates_owes_exactly_the_subscription_whose_update_was_shed_last() {
    use super::super::value::ConvexValue;
    use super::super::wire::{
        LogLinesMessage, QueryId, StateModification, StateVersion, Timestamp,
    };

    let mut base = BaseConvexClient::new();
    let path: UdfPath = "messages:list".parse().unwrap();
    let subscriber = base.subscribe(path, Default::default());
    let _ = base
        .receive_message(ServerMessage::Transition {
            start_version: StateVersion::initial(),
            end_version: StateVersion {
                query_set: 1,
                identity: 0,
                ts: Timestamp::try_from(1u64).unwrap(),
            },
            modifications: vec![StateModification::QueryUpdated {
                query_id: QueryId::new(0),
                value: ConvexValue(serde_json::json!({ "v": 1 })),
                log_lines: LogLinesMessage(Vec::new()),
                journal: None,
            }],
            client_clock_skew: None,
            server_ts: None,
        })
        .unwrap();

    let noop: Callback = Arc::new(|_| {});
    let mut subscriptions = HashMap::new();
    for id in [1, 2] {
        subscriptions.insert(
            SubscriptionId(id),
            Subscription {
                subscriber,
                on_update: noop.clone(),
                last: None,
                owed: false,
            },
        );
    }
    // A queued update for subscription 1, then live frames to the cap: the
    // first subscription to queue sheds that update, the second sheds the
    // first's fresh one. Exactly one retry is owed — not a duplicate for
    // the subscription that re-queued after being shed.
    let mut io = VecDeque::new();
    io.push_back(Io::Update(Some(SubscriptionId(1)), noop, Ok(Value::Null)));
    for i in 1..MAX_IO_QUEUE {
        io.push_back(Io::Send {
            epoch: 1,
            text: i.to_string(),
            action_id: None,
        });
    }
    let mut state = State {
        base,
        session_id: random_session_id(),
        link: Link::Opening {
            epoch: 1,
            socket: None,
            opened: false,
        },
        next_epoch: 1,
        connection_count: 0,
        last_close_reason: String::new(),
        backoff_ms: INITIAL_BACKOFF_MS,
        opened_ms: None,
        last_server_ms: 0,
        last_used_ms: 0,
        pending: 0,
        next_subscription: 3,
        subscriptions,
        auth_changed: false,
        io,
        draining: false,
        woken: false,
    };

    queue_updates(&mut state);
    assert_eq!(
        state
            .io
            .iter()
            .filter(|entry| matches!(entry, Io::Update(..)))
            .count(),
        1,
        "one update survives in the queue"
    );
    assert_eq!(
        state
            .subscriptions
            .values()
            .filter(|subscription| subscription.owed)
            .count(),
        1,
        "exactly the shed subscription is owed a retry"
    );
}

#[test]
fn a_shed_subscribe_error_is_still_delivered() {
    struct Net;
    struct Sock;
    impl ConvexSocket for Sock {
        fn send(&self, _text: String) -> bool {
            true
        }
        fn disconnect(&self) {}
    }
    impl ConvexNetwork for Net {
        fn open(
            &self,
            _url: String,
            _listener: Arc<dyn ConvexSocketListener>,
        ) -> Arc<dyn ConvexSocket> {
            Arc::new(Sock)
        }
    }
    let client = ConvexClient::with_clock(
        "https://a.example",
        Arc::new(Net),
        Box::new(|| {}),
        Arc::new(SystemClock(Instant::now())),
        false,
    );
    // The queue is full of AuthErrors (never shed for an update) and a
    // drainer is stuck elsewhere, so the error update cannot queue.
    {
        let mut state = client.state();
        for _ in 0..MAX_IO_QUEUE {
            state.io.push_back(Io::AuthError);
        }
        state.draining = true;
    }
    let delivered = Arc::new(Mutex::new(Vec::new()));
    let sink = delivered.clone();
    client.subscribe(
        "bad path!",
        Value::Object(Default::default()),
        move |update| {
            sink.lock().unwrap().push(update);
        },
    );
    let delivered = delivered.lock().unwrap();
    assert_eq!(delivered.len(), 1, "the error reached the caller");
    assert!(delivered[0].is_err());
    drop(delivered);
    let mut state = client.state();
    state.io.clear();
    state.draining = false;
}

#[test]
fn close_still_delivers_a_queued_subscribe_error() {
    struct Net;
    struct Sock;
    impl ConvexSocket for Sock {
        fn send(&self, _text: String) -> bool {
            true
        }
        fn disconnect(&self) {}
    }
    impl ConvexNetwork for Net {
        fn open(
            &self,
            _url: String,
            _listener: Arc<dyn ConvexSocketListener>,
        ) -> Arc<dyn ConvexSocket> {
            Arc::new(Sock)
        }
    }
    let client = ConvexClient::with_clock(
        "https://a.example",
        Arc::new(Net),
        Box::new(|| {}),
        Arc::new(SystemClock(Instant::now())),
        false,
    );
    // A drainer is stuck elsewhere, so the subscribe error stays queued;
    // close() must not discard it with the superseded subscription updates
    // (it is that caller's only answer, owed no `Closed` of its own).
    client.state().draining = true;
    let delivered = Arc::new(Mutex::new(Vec::new()));
    let sink = delivered.clone();
    client.subscribe(
        "bad path!",
        Value::Object(Default::default()),
        move |update| {
            sink.lock().unwrap().push(update);
        },
    );
    assert!(delivered.lock().unwrap().is_empty(), "still queued");
    client.close();
    client.state().draining = false;
    client.drain();
    let delivered = delivered.lock().unwrap();
    assert_eq!(delivered.len(), 1, "the error reached the caller");
    assert!(delivered[0].is_err());
}

#[test]
fn cached_result_survives_a_reconnect_transition_without_modifications() {
    use super::super::value::ConvexValue;
    use super::super::wire::{
        LogLinesMessage, QueryId, StateModification, StateVersion, Timestamp,
    };

    let version = |query_set: u32, identity: u32, ts: u64| StateVersion {
        query_set,
        identity,
        ts: Timestamp::try_from(ts).unwrap(),
    };
    let transition = |start, end, modifications| ServerMessage::Transition {
        start_version: start,
        end_version: end,
        modifications,
        client_clock_skew: None,
        server_ts: None,
    };

    let mut base = BaseConvexClient::new();
    let path: UdfPath = "messages:list".parse().unwrap();
    let subscriber = base.subscribe(path.clone(), Default::default());
    base.receive_message(transition(
        version(0, 0, 0),
        version(1, 0, 5),
        vec![StateModification::QueryUpdated {
            query_id: QueryId::new(0),
            value: ConvexValue(serde_json::json!({ "v": 1 })),
            log_lines: LogLinesMessage(Vec::new()),
            journal: None,
        }],
    ))
    .unwrap();
    assert!(base.latest_results().get(&subscriber).is_some());

    // Reconnect: the query set is resent, and the server's first
    // transition carries no modifications (nothing changed since the
    // timestamp the `Connect` claimed). The cached result is still
    // the current one: dropping it would leave a subscriber joining
    // the same query now waiting for a change that may never come,
    // because joining an existing query sends nothing to the server.
    base.resend_ongoing_queries_mutations();
    while base.pop_next_message().is_some() {}
    base.receive_message(transition(version(0, 0, 0), version(1, 0, 5), vec![]))
        .unwrap();
    let late = base.subscribe(path, Default::default());
    assert_eq!(
        base.latest_results().get(&late),
        Some(&FunctionResult::Value(ConvexValue(
            serde_json::json!({ "v": 1 })
        ))),
        "a late subscriber is served the cached result"
    );

    // A removal the server does send still clears the cache.
    base.receive_message(transition(
        version(1, 0, 5),
        version(1, 0, 6),
        vec![StateModification::QueryRemoved {
            query_id: QueryId::new(0),
        }],
    ))
    .unwrap();
    assert_eq!(base.latest_results().get(&late), None);
}

#[test]
fn unsubscribe_purges_queued_updates_for_that_subscription() {
    struct Net;
    struct Sock;
    impl ConvexSocket for Sock {
        fn send(&self, _text: String) -> bool {
            true
        }
        fn disconnect(&self) {}
    }
    impl ConvexNetwork for Net {
        fn open(
            &self,
            _url: String,
            _listener: Arc<dyn ConvexSocketListener>,
        ) -> Arc<dyn ConvexSocket> {
            Arc::new(Sock)
        }
    }
    let client = ConvexClient::with_clock(
        "https://a.example",
        Arc::new(Net),
        Box::new(|| {}),
        Arc::new(SystemClock(Instant::now())),
        false,
    );
    let id = client.subscribe("messages:list", Value::Object(Default::default()), |_| {});
    // An update queued behind a drainer stuck elsewhere, plus one for
    // another subscription that must survive the purge.
    {
        let mut state = client.state();
        state.draining = true;
        let noop: Callback = Arc::new(|_| {});
        state
            .io
            .push_back(Io::Update(Some(id), noop.clone(), Ok(Value::Null)));
        state
            .io
            .push_back(Io::Update(Some(SubscriptionId(999)), noop, Ok(Value::Null)));
    }
    client.unsubscribe(id);
    let mut state = client.state();
    assert_eq!(
        state.io.len(),
        1,
        "only the other subscription's queued update remains"
    );
    assert!(matches!(
        state.io.front(),
        Some(Io::Update(Some(SubscriptionId(999)), ..))
    ));
    state.io.clear();
    state.draining = false;
}

#[test]
fn cap_reason_strips_invisible_format_characters() {
    // Zero-width and tag characters hide text in a log line without
    // being control characters or bidi controls.
    assert_eq!(
        cap_reason("a\u{200b}b\u{200c}c\u{200d}d\u{2060}e\u{00ad}f\u{e0041}g".into()),
        "a b c d e f g"
    );
    // The other invisible format characters: combining grapheme joiner,
    // Hangul/Khmer fillers, shorthand and musical format controls.
    assert_eq!(
        cap_reason("a\u{034f}b\u{115f}c\u{17b4}d\u{3164}e\u{ffa0}f\u{1bca0}g\u{1d173}h".into()),
        "a b c d e f g h"
    );
}

#[test]
fn close_on_a_full_queue_sheds_no_subscribe_error() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Net;
    struct Sock;
    impl ConvexSocket for Sock {
        fn send(&self, _text: String) -> bool {
            true
        }
        fn disconnect(&self) {}
    }
    impl ConvexNetwork for Net {
        fn open(
            &self,
            _url: String,
            _listener: Arc<dyn ConvexSocketListener>,
        ) -> Arc<dyn ConvexSocket> {
            Arc::new(Sock)
        }
    }
    let client = ConvexClient::with_clock(
        "https://a.example",
        Arc::new(Net),
        Box::new(|| {}),
        Arc::new(SystemClock(Instant::now())),
        false,
    );
    // A socket exists (opening), so `close` queues its `Close` too.
    client.tick();
    let closed = Arc::new(AtomicUsize::new(0));
    let closed_cb = closed.clone();
    client.subscribe(
        "messages:list",
        Value::Object(Default::default()),
        move |_| {
            closed_cb.fetch_add(1, Ordering::SeqCst);
        },
    );
    // A drainer stuck elsewhere and a queue full of subscribe errors:
    // queueing the socket's `Close` must not shed one of them, or that
    // caller hangs with no terminal answer.
    let errors = Arc::new(AtomicUsize::new(0));
    {
        let mut state = client.state();
        state.draining = true;
        for _ in 0..MAX_IO_QUEUE {
            let errors_cb = errors.clone();
            state.io.push_back(Io::Update(
                None,
                Arc::new(move |_| {
                    errors_cb.fetch_add(1, Ordering::SeqCst);
                }),
                Err(CallError::Closed),
            ));
        }
    }
    client.close();
    client.state().draining = false;
    client.drain();
    assert_eq!(
        errors.load(Ordering::SeqCst),
        MAX_IO_QUEUE,
        "every queued subscribe error was delivered"
    );
    assert_eq!(
        closed.load(Ordering::SeqCst),
        1,
        "the subscriber heard Closed"
    );
}

#[test]
fn an_unused_client_stops_reconnecting_once_idle() {
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

    struct FakeClock(AtomicU64);
    impl Clock for FakeClock {
        fn now_ms(&self) -> u64 {
            self.0.load(Ordering::SeqCst)
        }
        fn jitter(&self, ms: u64) -> u64 {
            ms
        }
    }
    struct Net(Arc<AtomicUsize>);
    struct Sock;
    impl ConvexSocket for Sock {
        fn send(&self, _text: String) -> bool {
            true
        }
        fn disconnect(&self) {}
    }
    impl ConvexNetwork for Net {
        fn open(
            &self,
            _url: String,
            _listener: Arc<dyn ConvexSocketListener>,
        ) -> Arc<dyn ConvexSocket> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Arc::new(Sock)
        }
    }
    let opens = Arc::new(AtomicUsize::new(0));
    let clock = Arc::new(FakeClock(AtomicU64::new(0)));
    let client = ConvexClient::with_clock(
        "https://a.example",
        Arc::new(Net(opens.clone())),
        Box::new(|| {}),
        clock.clone(),
        false,
    );
    // The handshake never completes (`on_open` never fires) and nobody is
    // using the client: past the idle grace it must go quiet instead of
    // dropping and reopening the socket on every backoff forever.
    client.tick();
    assert_eq!(opens.load(Ordering::SeqCst), 1);
    clock.0.store(IDLE_MS + 1, Ordering::SeqCst);
    assert_eq!(client.tick(), None, "nothing is due once idle");
    assert!(client.state().link.is_idle());
    clock.0.store(IDLE_MS + 600_000, Ordering::SeqCst);
    assert_eq!(client.tick(), None);
    assert_eq!(opens.load(Ordering::SeqCst), 1, "no reconnect while idle");
}

#[test]
fn close_drops_the_jwt_and_set_auth_after_close_stores_nothing() {
    struct Net;
    struct Sock;
    impl ConvexSocket for Sock {
        fn send(&self, _text: String) -> bool {
            true
        }
        fn disconnect(&self) {}
    }
    impl ConvexNetwork for Net {
        fn open(
            &self,
            _url: String,
            _listener: Arc<dyn ConvexSocketListener>,
        ) -> Arc<dyn ConvexSocket> {
            Arc::new(Sock)
        }
    }
    let client = ConvexClient::with_clock(
        "https://a.example",
        Arc::new(Net),
        Box::new(|| {}),
        Arc::new(SystemClock(Instant::now())),
        false,
    );
    // Whatever a reconnect would resend must not carry a user token once
    // the client is closed, even if `set_auth` is called again after it.
    let resends_a_user_token = |client: &ConvexClient| {
        let mut state = client.state();
        state.base.resend_ongoing_queries_mutations();
        let mut found = false;
        while let Some(message) = state.base.pop_next_message() {
            if matches!(
                message,
                ClientMessage::Authenticate {
                    token: AuthenticationToken::User(_),
                    ..
                }
            ) {
                found = true;
            }
        }
        found
    };
    client.set_auth(Some("jwt".into()));
    assert!(
        resends_a_user_token(&client),
        "the token is held while open"
    );
    client.close();
    assert!(!resends_a_user_token(&client), "close dropped the token");
    client.set_auth(Some("jwt".into()));
    assert!(
        !resends_a_user_token(&client),
        "set_auth after close stored nothing"
    );
}
