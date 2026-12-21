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
