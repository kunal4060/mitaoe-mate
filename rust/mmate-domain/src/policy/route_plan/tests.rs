use super::*;

const NOW: i64 = 1_000_000;

/// (chosen, results so far as (route, outcome, at), asked about, at, active)
type ActiveCase<'a> = (Route, &'a [(Route, Outcome, i64)], Route, i64, bool);

fn plan(chosen: Route) -> RoutePlan {
    let mut plan = RoutePlan::new();
    plan.choose(chosen);
    plan
}

fn failed(reason: &str) -> Outcome {
    Outcome::Failed(reason.into())
}

#[test]
fn active_routes() {
    use Route::*;
    let cases: &[ActiveCase<'_>] = &[
        (Direct, &[], Direct, NOW, true),
        (Direct, &[], Proxy, NOW, false),
        (Proxy, &[], Proxy, NOW, true),
        (Proxy, &[], Direct, NOW, false),
        (Proxy, &[(Proxy, failed("x"), NOW)], Proxy, NOW, false),
        (
            Proxy,
            &[(Proxy, failed("x"), NOW)],
            Proxy,
            NOW + SKIP_S - 1,
            false,
        ),
        (
            Proxy,
            &[(Proxy, failed("x"), NOW)],
            Proxy,
            NOW + SKIP_S,
            true,
        ),
        (
            Proxy,
            &[(Proxy, failed("x"), NOW), (Proxy, Outcome::Used, NOW)],
            Proxy,
            NOW,
            true,
        ),
    ];
    for (chosen, results, route, at, want) in cases {
        let mut plan = plan(*chosen);
        for (route, outcome, at) in *results {
            plan.on_result(*route, outcome.clone(), *at);
        }
        assert_eq!(
            plan.active(*route, *at),
            *want,
            "{chosen:?} {results:?} {route:?} at {at}"
        );
    }
}

#[test]
fn status_lists_live_skips_and_the_last_use() {
    let mut plan = plan(Route::Proxy);
    plan.on_result(Route::Proxy, failed("502"), NOW);
    plan.on_result(Route::Direct, Outcome::Used, NOW + 20);
    let status = plan.status(NOW + 30);
    assert_eq!(status.chosen, Route::Proxy);
    assert_eq!(
        status.last_use,
        Some(LastRouteUse {
            route: Route::Direct,
            at: NOW + 20
        })
    );
    let skips: Vec<_> = status
        .skipped
        .iter()
        .map(|skip| (skip.route, skip.until, skip.reason.as_str()))
        .collect();
    assert_eq!(skips, [(Route::Proxy, NOW + SKIP_S, "502")]);
    assert_eq!(status.retry_in_secs, Some(SKIP_S - 30));
    assert!(plan.status(NOW + SKIP_S).skipped.is_empty());
}

#[test]
fn choose_and_forget_clear_skips() {
    let mut plan = plan(Route::Proxy);
    plan.on_result(Route::Proxy, failed("x"), NOW);
    plan.on_result(Route::Proxy, Outcome::Used, NOW);
    plan.on_result(Route::Proxy, failed("x"), NOW);
    plan.choose(Route::Proxy);
    assert!(plan.active(Route::Proxy, NOW));
    assert_eq!(
        plan.status(NOW).last_use.map(|last| last.route),
        Some(Route::Proxy)
    );
    plan.forget();
    assert_eq!(plan, RoutePlan::new());
}

#[test]
fn route_json_roundtrips() {
    for (route, wire) in [(Route::Direct, "\"direct\""), (Route::Proxy, "\"proxy\"")] {
        assert_eq!(serde_json::to_string(&route).unwrap(), wire);
        let parsed: Route = serde_json::from_str(wire).unwrap();
        assert_eq!(parsed, route);
    }
}

#[test]
fn retry_in_secs_stays_bounded_at_extreme_timestamps() {
    let mut plan = plan(Route::Proxy);
    plan.on_result(Route::Proxy, failed("502"), i64::MAX);
    let status = plan.status(i64::MAX);
    assert_eq!(status.retry_in_secs, Some(SKIP_S));
    assert!(
        (1..=SKIP_S).contains(&status.retry_in_secs.unwrap()),
        "retry_in_secs at i64::MAX must stay in 1..=SKIP_S"
    );

    let mut plan = RoutePlan::new();
    plan.choose(Route::Proxy);
    plan.on_result(Route::Proxy, failed("502"), i64::MAX - 10);
    let near_max = plan.status(i64::MAX);
    assert_eq!(near_max.retry_in_secs, Some(SKIP_S - 10));

    let mut plan = RoutePlan::new();
    plan.choose(Route::Proxy);
    plan.on_result(Route::Proxy, failed("502"), i64::MIN);
    assert_eq!(plan.status(i64::MIN).retry_in_secs, Some(SKIP_S));
    assert_eq!(plan.status(i64::MIN + SKIP_S - 1).retry_in_secs, Some(1));
    assert_eq!(plan.status(i64::MIN + SKIP_S).retry_in_secs, None);
    assert_eq!(plan.status(i64::MAX).retry_in_secs, None);
}

#[test]
fn a_stale_result_does_not_clear_or_replace_a_newer_one() {
    let mut plan = plan(Route::Proxy);
    plan.on_result(Route::Proxy, failed("new"), NOW + 100);
    // An older success reporting late must not clear the newer skip.
    plan.on_result(Route::Proxy, Outcome::Used, NOW);
    assert!(!plan.active(Route::Proxy, NOW + 100));
    assert_eq!(plan.status(NOW + 100).skipped[0].reason, "new");
    // An older failure must not replace the newer one or shorten the skip.
    plan.on_result(Route::Proxy, failed("old"), NOW);
    assert_eq!(plan.status(NOW + 100).skipped[0].reason, "new");
    assert_eq!(plan.status(NOW + 100).retry_in_secs, Some(SKIP_S));
    // `last` never moves backwards either.
    plan.on_result(Route::Direct, Outcome::Used, NOW + 200);
    plan.on_result(Route::Proxy, Outcome::Used, NOW + 150);
    assert_eq!(
        plan.status(NOW + 200).last_use,
        Some(LastRouteUse {
            route: Route::Direct,
            at: NOW + 200
        })
    );
}

#[test]
fn a_backwards_clock_jump_lets_the_next_failure_skip_again() {
    let mut plan = plan(Route::Proxy);
    plan.on_result(Route::Proxy, failed("502"), NOW);
    // The wall clock jumps back past the failure: the skip is over, and
    // observing that must retire the entry — otherwise its future
    // timestamp refuses the next failure as stale and the route is
    // never skipped again.
    let jumped = NOW - 600;
    assert!(plan.status(jumped).skipped.is_empty());
    assert!(plan.active(Route::Proxy, jumped));
    plan.on_result(Route::Proxy, failed("connect"), jumped);
    assert!(!plan.active(Route::Proxy, jumped));
    assert_eq!(plan.status(jumped).skipped[0].reason, "connect");
    assert_eq!(plan.status(jumped).retry_in_secs, Some(SKIP_S));
}

#[test]
fn a_failure_after_a_backwards_clock_jump_still_skips_the_route() {
    // Regression (proptest seed): Used(Direct), ClockJump(-1), Failed(Direct).
    // The caller stamps results at report time, so the failure is the newest
    // report even though its wall time precedes the last success; it must
    // skip the route instead of being refused as superseded.
    let mut plan = RoutePlan::new();
    plan.on_result(Route::Direct, Outcome::Used, NOW);
    plan.on_result(Route::Direct, failed("502"), NOW - 1);
    assert!(!plan.active(Route::Direct, NOW - 1));
    assert_eq!(plan.status(NOW - 1).retry_in_secs, Some(SKIP_S));
    // And the skip still ends: no backwards-clock lockup in either direction.
    assert!(plan.active(Route::Direct, NOW - 1 + SKIP_S));
}
