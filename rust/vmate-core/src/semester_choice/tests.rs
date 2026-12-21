use super::*;
use vtop_analytics::records::Semester;

fn offline() -> Problem {
    Problem::of(&CoreError::Offline, "f1", false)
}

fn list() -> Semesters {
    Semesters {
        items: vec![Semester::new("AP1".into(), "Fall 2026".into())],
        selected: Some("AP1".into()),
        updated_at: 10,
    }
}

fn newer() -> Semesters {
    Semesters {
        updated_at: 20,
        ..list()
    }
}

fn ready(semesters: Semesters, activity: PageActivity) -> SemesterState {
    SemesterState::Ready {
        semesters,
        activity,
    }
}

fn after(state: SemesterState, events: Vec<SemesterEvent>) -> SemesterState {
    events.into_iter().fold(state, next)
}

use SemesterEvent as E;
use SemesterState as S;
use vmate_domain::account::SemesterState;

#[test]
fn first_fetch_loads_then_settles() {
    assert_eq!(S::Loading, next(S::None, E::RefreshStarted));
    let mut inner = Inner::default();
    let seq = inner.started();
    inner.finished(seq, RefreshOutcome::Succeeded(list()));
    assert_eq!(ready(list(), PageActivity::Idle), inner.state);
    assert_eq!(
        S::Failed { problem: offline() },
        after(
            S::None,
            vec![E::RefreshStarted, E::RefreshFailed(offline())]
        )
    );
    assert_eq!(
        S::None,
        after(S::None, vec![E::RefreshStarted, E::RefreshCancelled])
    );
}

#[test]
fn a_cached_list_stays_through_a_failed_refresh() {
    let ready_now = next(S::None, E::CacheRead(Some(list())));
    assert_eq!(ready(list(), PageActivity::Idle), ready_now);
    assert_eq!(
        ready(list(), REFRESHING),
        next(ready_now.clone(), E::RefreshStarted)
    );
    let stale = after(
        ready_now,
        vec![E::RefreshStarted, E::RefreshFailed(offline())],
    );
    assert_eq!(
        ready(list(), PageActivity::Stale { problem: offline() }),
        stale
    );
    assert_eq!(
        ready(newer(), PageActivity::Stale { problem: offline() }),
        next(stale.clone(), E::CacheRead(Some(newer())))
    );
    let mut inner = Inner {
        state: stale,
        ..Inner::default()
    };
    let seq = inner.started();
    inner.finished(seq, RefreshOutcome::Succeeded(newer()));
    assert_eq!(ready(newer(), PageActivity::Idle), inner.state);
}

#[test]
fn an_older_cache_read_cannot_clobber_a_newer_list() {
    // A cache read started before the refresh that produced `newer()` lands
    // after it with the older list: the newer list (and its activity) stays.
    assert_eq!(
        ready(newer(), PageActivity::Idle),
        next(
            ready(newer(), PageActivity::Idle),
            E::CacheRead(Some(list()))
        )
    );
    // The same list re-read (a pick) still applies, selection and all.
    let picked = Semesters {
        selected: None,
        ..newer()
    };
    assert_eq!(
        ready(picked.clone(), PageActivity::Idle),
        next(
            ready(newer(), PageActivity::Idle),
            E::CacheRead(Some(picked))
        )
    );
}

#[test]
fn a_cache_read_mid_refresh_keeps_its_activity() {
    assert_eq!(
        ready(list(), REFRESHING),
        next(S::Loading, E::CacheRead(Some(list())))
    );
    assert_eq!(
        ready(list(), PageActivity::Stale { problem: offline() }),
        next(S::Failed { problem: offline() }, E::CacheRead(Some(list())))
    );
}

#[test]
fn the_list_going_resets() {
    assert_eq!(
        S::None,
        next(ready(list(), PageActivity::Idle), E::CacheRead(None))
    );
    assert_eq!(
        S::Loading,
        next(ready(list(), REFRESHING), E::CacheRead(None))
    );
    // A failure about the list/account that just went does not carry over.
    assert_eq!(
        S::None,
        next(S::Failed { problem: offline() }, E::CacheRead(None))
    );
    // Loading stays: that refresh may still bring a list.
    assert_eq!(S::Loading, next(S::Loading, E::CacheRead(None)));
}

#[test]
fn an_older_refresh_finishing_late_cannot_clobber_a_newer_one() {
    let mut inner = Inner::default();
    let older = inner.started();
    let newer = inner.started();
    // The newer refresh lands first.
    inner.finished(newer, RefreshOutcome::Succeeded(newer()));
    assert_eq!(ready(newer(), REFRESHING), inner.state);
    // The older one then fails: no stale banner over the fresh list, and the
    // spinner settles because nothing is still out.
    inner.finished(older, RefreshOutcome::Failed(offline()));
    assert_eq!(ready(newer(), PageActivity::Idle), inner.state);
}

#[test]
fn an_older_list_and_a_dropped_refresh_do_not_settle_a_newer_one() {
    let mut inner = Inner::default();
    let first = inner.started();
    inner.finished(first, RefreshOutcome::Succeeded(newer()));
    let stale = inner.started();
    let dropped = inner.started();
    // Dropped while another refresh is still out: still loading, list kept.
    inner.finished(dropped, RefreshOutcome::Cancelled);
    assert_eq!(ready(newer(), REFRESHING), inner.state);
    // The remaining refresh returns an older list than the one shown.
    inner.finished(stale, RefreshOutcome::Succeeded(list()));
    assert_eq!(ready(newer(), PageActivity::Idle), inner.state);
}

#[test]
fn the_newest_refresh_failure_still_surfaces() {
    let mut inner = Inner::default();
    let first = inner.started();
    inner.finished(first, RefreshOutcome::Succeeded(list()));
    let retry = inner.started();
    inner.finished(retry, RefreshOutcome::Failed(offline()));
    assert_eq!(
        ready(
            list(),
            PageActivity::Stale {
                problem: offline()
            }
        ),
        inner.state
    );
    // And with no list at all, the last failure out is the state.
    let mut inner = Inner::default();
    let a = inner.started();
    let b = inner.started();
    inner.finished(a, RefreshOutcome::Failed(offline()));
    assert_eq!(S::Loading, inner.state);
    inner.finished(b, RefreshOutcome::Failed(offline()));
    assert_eq!(S::Failed { problem: offline() }, inner.state);
}
