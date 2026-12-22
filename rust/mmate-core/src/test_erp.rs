//! A signed-in core whose ERP is the parser snapshots (`page-proto/tests/fixtures`), for tests
//! of what goes through [`Core::page`] and the fetch queue. Nothing leaves the process.

use std::sync::{Arc, Mutex};

use futures::FutureExt;
use serde_json::Value;

use crate::runtime::ManualClock;
use crate::{Account, Core, Session, Shared};
use mmate_domain::policy::problem::CoreError;

/// The semester the snapshots are of.
pub(crate) const SEMESTER: &str = "AP2026271";

/// A spec's snapshot, None for one without.
fn snapshot(name: &str) -> Option<&'static str> {
    macro_rules! fixture {
        ($name:literal) => {
            include_str!(concat!(
                "../../page-proto/tests/fixtures/",
                $name,
                ".expected.json"
            ))
        };
    }
    Some(match name {
        "semesters" => fixture!("semesters"),
        "attendance" => fixture!("attendance"),
        "full_attendance" => fixture!("full_attendance"),
        "timetable" => fixture!("timetable"),
        "marks" => fixture!("marks"),
        "exam_schedule" => fixture!("exam_schedule"),
        "grade_details" => fixture!("grade_details"),
        "grade_history" => fixture!("grade_history"),
        "profile" => fixture!("profile"),
        "mentor" => fixture!("mentor"),
        _ => return None,
    })
}

#[derive(Default)]
struct State {
    /// Each request: the spec's name, then its argument values.
    asked: Vec<String>,
}

/// ERP for [`signed_in`]'s core: it answers every spec with its snapshot (an error without
/// one) and records each request as it comes.
#[derive(Clone)]
pub(crate) struct Erp {
    state: Arc<Mutex<State>>,
}

impl Erp {
    /// The requests so far, each as `name` or `name:arg,arg`.
    pub(crate) fn asked(&self) -> Vec<String> {
        self.state.lock().unwrap().asked.clone()
    }

    fn answer(
        &self,
        name: &'static str,
        args: Vec<String>,
    ) -> futures::future::BoxFuture<'static, Result<Value, CoreError>> {
        let asked = if args.is_empty() {
            name.to_owned()
        } else {
            format!("{name}:{}", args.join(","))
        };
        self.state.lock().unwrap().asked.push(asked);
        async move {
            let text = snapshot(name).ok_or_else(|| CoreError::Other {
                reason: format!("no snapshot of {name}"),
            })?;
            serde_json::from_str(text).map_err(|error| CoreError::Other {
                reason: error.to_string(),
            })
        }
        .boxed()
    }
}

/// A core on `clock`, signed in with [`SEMESTER`] picked, over [`Erp`].
pub(crate) fn signed_in(name: &str, clock: &ManualClock) -> (Arc<Core>, Erp) {
    let dir = std::env::temp_dir().join(format!("mmate-core-erp-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let erp = Erp {
        state: Arc::default(),
    };
    let answers = erp.clone();
    let shared = Shared {
        test_pages: Some(Arc::new(move |name, args| answers.answer(name, args))),
        ..Shared::default()
    };
    let core = Core::for_test_with_clock(&dir, shared, Arc::new(clock.clone())).into_arc();
    std::fs::write(core.at(crate::SEMESTERS), snapshot("semesters").unwrap()).unwrap();
    core.select_semester("f".into(), SEMESTER.into()).unwrap();
    let account = Account {
        username: "22BCE0001".into(),
        password: "pw".into(),
        registration_number: None,
    };
    core.install(Session::new(account, &core.shared).unwrap());
    (core, erp)
}

/// Seeds the real namespace with an attendance envelope under a stored
/// current term, as the sync sweep will write it once the Phase F
/// session transport lands: `cached_attendance` then serves it, while
/// a real account's `fetch_attendance` still refuses honestly (no
/// transport yet). For tests whose subject is what happens around a
/// cached bridge page — a config pause, a student switch, sign-out
/// teardown — not the fetch itself. Remote-server only: its callers
/// are the frozen remote config/vopr tests.
#[cfg(feature = "remote-server")]
pub(crate) fn seed_real_attendance(core: &Core) {
    use erp_proto::pagespec::{ATTENDANCE, Query};
    use erp_proto::term::TermKey;

    use crate::erp_bridge::cache_io::CacheNamespace;

    let term = TermKey::new("2026-27", "Sem 5").unwrap();
    let generation = core
        .erp_cache_reserve_generation(CacheNamespace::Real)
        .unwrap();
    let payload = (ATTENDANCE.parse)(
        include_str!("../../erp-proto/fixtures/attendance.html"),
        1_700_000_000,
    )
    .unwrap();
    core.erp_cache_store(
        CacheNamespace::Real,
        &ATTENDANCE,
        &Query::for_term(&term),
        generation,
        1_700_000_060,
        &payload,
    )
    .unwrap();
    core.erp_store_current_term(CacheNamespace::Real, &term)
        .unwrap();
}
