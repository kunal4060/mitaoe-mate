use super::*;
use erp_analytics::records::Semester;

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
use mmate_domain::account::SemesterState;

#[test]
fn first_fetch_loads_then_settles() {
    assert_eq!(S::Loading, next(S::None, E::RefreshStarted));
    let mut inner = Inner::default();
    let (seq, seq_gen) = inner.started();
    inner.finished(seq, seq_gen, RefreshOutcome::Succeeded(list()));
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
    let (seq, seq_gen) = inner.started();
    inner.finished(seq, seq_gen, RefreshOutcome::Succeeded(newer()));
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
    let (older, older_gen) = inner.started();
    let (newer_seq, newer_seq_gen) = inner.started();
    // The newer refresh lands first.
    inner.finished(newer_seq, newer_seq_gen, RefreshOutcome::Succeeded(newer()));
    assert_eq!(ready(newer(), REFRESHING), inner.state);
    // The older one then fails: no stale banner over the fresh list, and the
    // spinner settles because nothing is still out.
    inner.finished(older, older_gen, RefreshOutcome::Failed(offline()));
    assert_eq!(ready(newer(), PageActivity::Idle), inner.state);
}

#[test]
fn an_older_list_and_a_dropped_refresh_do_not_settle_a_newer_one() {
    let mut inner = Inner::default();
    let (first, first_gen) = inner.started();
    inner.finished(first, first_gen, RefreshOutcome::Succeeded(newer()));
    let (stale, stale_gen) = inner.started();
    let (dropped, dropped_gen) = inner.started();
    // Dropped while another refresh is still out: still loading, list kept.
    inner.finished(dropped, dropped_gen, RefreshOutcome::Cancelled);
    assert_eq!(ready(newer(), REFRESHING), inner.state);
    // The remaining refresh returns an older list than the one shown.
    inner.finished(stale, stale_gen, RefreshOutcome::Succeeded(list()));
    assert_eq!(ready(newer(), PageActivity::Idle), inner.state);
}

#[test]
fn the_newest_refresh_failure_still_surfaces() {
    let mut inner = Inner::default();
    let (first, first_gen) = inner.started();
    inner.finished(first, first_gen, RefreshOutcome::Succeeded(list()));
    let (retry, retry_gen) = inner.started();
    inner.finished(retry, retry_gen, RefreshOutcome::Failed(offline()));
    assert_eq!(
        ready(list(), PageActivity::Stale { problem: offline() }),
        inner.state
    );
    // And with no list at all, the last failure out is the state.
    let mut inner = Inner::default();
    let (a, a_gen) = inner.started();
    let (b, b_gen) = inner.started();
    inner.finished(a, a_gen, RefreshOutcome::Failed(offline()));
    assert_eq!(S::Loading, inner.state);
    inner.finished(b, b_gen, RefreshOutcome::Failed(offline()));
    assert_eq!(S::Failed { problem: offline() }, inner.state);
}

#[test]
fn work_from_before_a_clear_cannot_resurrect_the_list() {
    // A list is shown and a refresh is out when the list goes (sign-out):
    // a cache read that read the old list before the clear, and the refresh
    // still fetching it, both land afterwards and must not put the previous
    // student's list back.
    let mut inner = Inner::default();
    let (seq, seq_gen) = inner.started();
    inner.finished(seq, seq_gen, RefreshOutcome::Succeeded(list()));
    assert_eq!(ready(list(), PageActivity::Idle), inner.state);
    let stale_read_gen = inner.generation;
    let (refresh, refresh_gen) = inner.started();
    inner.cache_read(inner.generation, None);
    assert_eq!(S::Loading, inner.state);
    inner.cache_read(stale_read_gen, Some(list()));
    assert_eq!(S::Loading, inner.state, "stale cache read resurrected it");
    inner.finished(refresh, refresh_gen, RefreshOutcome::Succeeded(newer()));
    assert_eq!(S::None, inner.state, "stale refresh resurrected it");
    // A read that begins after the clear still applies.
    inner.cache_read(inner.generation, Some(list()));
    assert_eq!(ready(list(), PageActivity::Idle), inner.state);
}

#[test]
fn log_triggers_are_sanitized_slugs() {
    // Internal literals pass through; anything crossing the FFI that is
    // not already a short slug logs as `other`, never verbatim.
    assert_eq!(trigger_slug("choose"), "choose");
    assert_eq!(trigger_slug(" Retry "), "retry");
    assert_eq!(trigger_slug("settings"), "settings");
    assert_eq!(trigger_slug(""), "other");
    assert_eq!(trigger_slug("https://x/?cookie=secret"), "other");
    assert_eq!(trigger_slug("a trigger with spaces"), "other");
    assert_eq!(trigger_slug(&"x".repeat(64)), "other");
}

#[test]
fn an_empty_cache_during_a_first_refresh_does_not_invalidate_it() {
    // No list shown yet: the picker reads an empty cache while the first
    // refresh is out. That clears nothing, so the refresh still lands.
    let mut inner = Inner::default();
    let (seq, seq_gen) = inner.started();
    inner.cache_read(inner.generation, None);
    assert_eq!(S::Loading, inner.state);
    inner.finished(seq, seq_gen, RefreshOutcome::Succeeded(list()));
    assert_eq!(ready(list(), PageActivity::Idle), inner.state);
}

#[test]
fn pickable_means_an_actual_choice_not_the_fixed_current_term() {
    let state = |ids: &[&str], selected: Option<&str>| {
        ready(
            Semesters {
                items: ids
                    .iter()
                    .map(|id| Semester::new(id.to_string(), id.to_string()))
                    .collect(),
                selected: selected.map(str::to_owned),
                updated_at: 10,
            },
            PageActivity::Idle,
        )
    };
    // Real MITAOE: discovery pending, failed, or the one fixed term —
    // never pickable, so entry/shell never gates on a picker.
    assert!(!pickable(&S::None));
    assert!(!pickable(&S::Loading));
    assert!(!pickable(&S::Failed { problem: offline() }));
    assert!(!pickable(&state(&[], None)));
    assert!(!pickable(&state(&["SEM3"], None)));
    assert!(!pickable(&state(&["SEM3"], Some("SEM3"))));
    // Blank/duplicate rows are not options.
    assert!(!pickable(&state(&["SEM3", "SEM3", "  "], None)));
    // A multi-option list is a choice in shape…
    assert!(pickable(&state(&["SEM3", "SEM4"], None)));
    // …but only demo/preview may gate on it. A real account with a
    // multi-row legacy/backup list and no pick is never pickable,
    // so it can never land on PickingSemester.
    assert!(!pickable_for(&state(&["SEM3", "SEM4"], None), false));
    assert!(pickable_for(&state(&["SEM3", "SEM4"], None), true));
    assert!(!pickable_for(&state(&["SEM3"], None), true));
    assert!(!pickable_for(&S::None, true));
    assert!(picked(&state(&["SEM3"], Some("SEM3"))));
    assert!(!picked(&state(&["SEM3"], None)));
    assert!(!picked(&S::None));
}

#[test]
fn an_empty_unpicked_refresh_never_wipes_the_shown_list_or_pick() {
    // Discovery naming no term answers Ok(empty, unpicked): with a
    // list already shown that settles over it, list and pick
    // intact, however fresh its timestamp; with nothing shown it
    // lands Ready-empty (degraded shell, nothing pickable).
    let empty = Semesters {
        items: Vec::new(),
        selected: None,
        updated_at: 999,
    };
    let mut inner = Inner::default();
    let (seq, seq_gen) = inner.started();
    inner.finished(seq, seq_gen, RefreshOutcome::Succeeded(list()));
    let (seq, seq_gen) = inner.started();
    assert_eq!(ready(list(), REFRESHING), inner.state);
    inner.finished(seq, seq_gen, RefreshOutcome::Succeeded(empty.clone()));
    assert_eq!(ready(list(), PageActivity::Idle), inner.state);
    assert!(picked(&inner.state));

    let mut inner = Inner::default();
    let (seq, seq_gen) = inner.started();
    inner.finished(seq, seq_gen, RefreshOutcome::Succeeded(empty.clone()));
    assert_eq!(ready(empty, PageActivity::Idle), inner.state);
    assert!(!picked(&inner.state));
    assert!(!pickable_for(&inner.state, false));
    assert!(!pickable_for(&inner.state, true));
}

#[test]
fn reconciled_term_list_shows_ready_and_clears_failure() {
    // Discovery behind a page/sweep stored the term: the state is
    // that list, Ready and picked, whatever failure/stale banner
    // a previous refresh left — and a refresh still in flight
    // keeps its spinner until it settles.
    let mut inner = Inner {
        state: S::Failed { problem: offline() },
        ..Inner::default()
    };
    inner.reconciled(list());
    assert_eq!(ready(list(), PageActivity::Idle), inner.state);
    assert!(picked(&inner.state));

    let mut inner = Inner::default();
    let (seq, seq_gen) = inner.started();
    inner.reconciled(newer());
    assert_eq!(ready(newer(), REFRESHING), inner.state);
    // The in-flight refresh settling as cancelled keeps the
    // reconciled list, settled.
    inner.finished(seq, seq_gen, RefreshOutcome::Cancelled);
    assert_eq!(ready(newer(), PageActivity::Idle), inner.state);
}

#[test]
fn discovery_auth_failures_propagate_and_the_rest_answer_termless() {
    // Auth-class: propagates from fetch_semesters (manual sign-in,
    // never flattened to the empty termless answer).
    for error in [
        CoreError::InvalidCredentials,
        CoreError::NotSignedIn,
        CoreError::PasswordLocked,
        CoreError::Other {
            reason: "Your ERP sign-in expired. Sign in again to continue.".into(),
        },
        CoreError::Other {
            reason: "ERP needs the captcha from its login page. Enter it to sign in.".into(),
        },
        CoreError::Other {
            reason: "Your ERP account is locked. Try again later.".into(),
        },
    ] {
        assert!(discovery_auth_failure(&error), "{error:?}");
    }
    // Non-auth discovery outcomes: Unnamed/Failed answer Ok(empty).
    for error in [
        CoreError::Offline,
        CoreError::ErpUnavailable {
            reason: "ERP can't be reached right now".into(),
        },
        CoreError::Other {
            reason: "Couldn't read the ERP pages that name your current term — \
                     their layout may have changed."
                .into(),
        },
        CoreError::Other {
            reason: "Couldn't fetch the ERP pages that name your current term.".into(),
        },
        CoreError::Other {
            reason: "ERP pages disagree on the current semester.".into(),
        },
    ] {
        assert!(!discovery_auth_failure(&error), "{error:?}");
    }
}
