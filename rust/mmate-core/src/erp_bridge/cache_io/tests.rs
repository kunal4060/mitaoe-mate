//! Cache I/O tests over the in-memory filesystem mock: atomic write,
//! corrupt = absent, generation guard, demo/real separation and
//! sign-out teardown, with crash/`ENOSPC` fault injection and no
//! device, session or network anywhere.

use std::path::PathBuf;
use std::sync::Arc;

use erp_proto::pagespec::{ATTENDANCE, ATTENDANCE_HISTORY, FEES, NOTICES};
use erp_proto::term::TermKey;

use super::*;
use crate::erp_bridge::{IngestOutcome, encode_cache};
use crate::store::fs::InMemoryFs;

const ATTENDANCE_HTML: &str = include_str!("../../../../erp-proto/fixtures/attendance.html");
const FEES_HTML: &str = include_str!("../../../../erp-proto/fixtures/fees.html");
const FETCHED_AT: u64 = 1_800_000_000;
const DATA_DIR: &str = "/data";

fn term() -> TermKey {
    TermKey::new("2026-27", "Sem 5").unwrap()
}

fn cache(fs: &InMemoryFs) -> ErpCache<'_> {
    ErpCache::new(fs, PathBuf::from(DATA_DIR))
}

fn attendance_payload() -> erp_proto::types::AttendanceData {
    (ATTENDANCE.parse)(ATTENDANCE_HTML, FETCHED_AT).unwrap()
}

#[test]
fn store_then_read_round_trips_at_term_scoped_path_with_stamp() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();
    let query = Query::for_term(&term);
    let payload = attendance_payload();

    // Absent reads as absent, not as an error.
    assert_eq!(
        cache
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap(),
        None
    );

    let stamp = cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(7),
            FETCHED_AT,
            &payload,
        )
        .unwrap();
    assert_eq!(stamp.term, Some(term.clone()));
    assert_eq!(stamp.generation, SyncGeneration(7));
    assert_eq!(stamp.fetched_at_unix, FETCHED_AT);
    assert_eq!(stamp.schema_version, ATTENDANCE.schema_version);

    // Exact on-disk location: ERP root, real namespace, term folders.
    let path = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE, &query)
        .unwrap();
    assert_eq!(
        path,
        PathBuf::from("/data/erp-pages/real/2026-27/Sem%205/attendance.json")
    );
    assert!(fs.read_raw(&path).is_some());
    // Nothing landed in the legacy pages/ tree.
    assert!(
        fs.read_raw("/data/pages/2026-27/Sem%205/attendance.json")
            .is_none()
    );

    let envelope = cache
        .read(CacheNamespace::Real, &ATTENDANCE, &query)
        .unwrap()
        .unwrap();
    assert_eq!(envelope.payload, payload);
    assert_eq!(envelope.stamp, stamp);
    assert_eq!(envelope.page, "attendance");
}

#[test]
fn global_and_popup_pages_get_their_own_paths() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();

    // Global page: no term folders, straight under the namespace.
    let fees = (FEES.parse)(FEES_HTML, FETCHED_AT).unwrap();
    cache
        .store(
            CacheNamespace::Real,
            &FEES,
            &Query::NONE,
            SyncGeneration(1),
            FETCHED_AT,
            &fees,
        )
        .unwrap();
    assert!(fs.read_raw("/data/erp-pages/real/fees.json").is_some());
    let read_back = cache
        .read(CacheNamespace::Real, &FEES, &Query::NONE)
        .unwrap()
        .unwrap();
    assert_eq!(read_back.payload, fees);
    assert_eq!(read_back.stamp.term, None);

    // Popup page: one file per course arg, never overwriting siblings.
    let args301 = [("course_code", "MOCK301")];
    let args302 = [("course_code", "MOCK302")];
    let query301 = Query {
        term: Some(&term),
        args: &args301,
        discovered_href: None,
    };
    let query302 = Query {
        term: Some(&term),
        args: &args302,
        discovered_href: None,
    };
    let mock301 = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE_HISTORY, &query301)
        .unwrap();
    let mock302 = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE_HISTORY, &query302)
        .unwrap();
    assert_eq!(
        mock301,
        PathBuf::from("/data/erp-pages/real/2026-27/Sem%205/attendance_history/MOCK301.json")
    );
    assert_ne!(mock301, mock302);
}

#[test]
fn term_scoped_page_without_term_files_under_termless_bucket() {
    // The semester never gates real data: no discovered term files
    // under the reserved `~current` bucket, stamp term `None`.
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let payload = attendance_payload();

    let stamp = cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &Query::NONE,
            SyncGeneration(1),
            FETCHED_AT,
            &payload,
        )
        .unwrap();
    assert_eq!(stamp.term, None);
    let path = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE, &Query::NONE)
        .unwrap();
    assert_eq!(
        path,
        PathBuf::from("/data/erp-pages/real/~current/attendance.json")
    );
    assert!(fs.read_raw(&path).is_some());
    let envelope = cache
        .read(CacheNamespace::Real, &ATTENDANCE, &Query::NONE)
        .unwrap()
        .unwrap();
    assert_eq!(envelope.payload, payload);
    assert_eq!(envelope.stamp.term, None);

    // Popups keep the arg segment under the bucket, and a missing
    // arg still refuses before any file is touched.
    let args = [("course_code", "MOCK301")];
    let popup = Query {
        term: None,
        args: &args,
        discovered_href: None,
    };
    assert_eq!(
        cache
            .path_for(CacheNamespace::Real, &ATTENDANCE_HISTORY, &popup)
            .unwrap(),
        PathBuf::from("/data/erp-pages/real/~current/attendance_history/MOCK301.json")
    );
    assert!(matches!(
        cache.path_for(CacheNamespace::Real, &ATTENDANCE_HISTORY, &Query::NONE),
        Err(CacheIoError::Bridge(BridgeError::Query(_)))
    ));
}

#[test]
fn corrupt_cache_reads_as_absent_and_a_fresh_store_replaces_it() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();
    let query = Query::for_term(&term);
    let payload = attendance_payload();
    let path = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE, &query)
        .unwrap();

    let good = encode_cache(
        &ATTENDANCE,
        Some(&term),
        SyncGeneration(3),
        FETCHED_AT,
        &payload,
    )
    .unwrap();
    let wrong_term = TermKey::new("2026-27", "Sem 6").unwrap();
    let cases: Vec<Vec<u8>> = vec![
        b"not json at all".to_vec(),
        good.as_bytes()[..good.len() / 2].to_vec(), // truncated
        vec![0xff, 0xfe, 0x00, 0x01],               // non-UTF-8
        // Another page's envelope parked at this page's path.
        encode_cache(
            &NOTICES,
            None,
            SyncGeneration(3),
            FETCHED_AT,
            &(NOTICES.parse)(
                include_str!("../../../../erp-proto/fixtures/notices.html"),
                FETCHED_AT,
            )
            .unwrap(),
        )
        .unwrap()
        .into_bytes(),
        // Stale parser schema.
        good.replace(
            &format!("\"schema_version\":{}", ATTENDANCE.schema_version),
            "\"schema_version\":999",
        )
        .into_bytes(),
        // Another term's envelope at this term's path.
        encode_cache(
            &ATTENDANCE,
            Some(&wrong_term),
            SyncGeneration(3),
            FETCHED_AT,
            &payload,
        )
        .unwrap()
        .into_bytes(),
    ];
    for (index, bytes) in cases.iter().enumerate() {
        fs.corrupt_file(&path, bytes);
        assert_eq!(
            cache
                .read(CacheNamespace::Real, &ATTENDANCE, &query)
                .unwrap(),
            None,
            "case {index}: corrupt cache must read as absent"
        );
    }

    // Corrupt (even stamped generation 3) never blocks a fresh store,
    // not even an older-generation one: nothing renderable to protect.
    fs.corrupt_file(&path, b"garbage");
    cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(1),
            FETCHED_AT,
            &payload,
        )
        .unwrap();
    assert_eq!(
        cache
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap()
            .unwrap()
            .payload,
        payload
    );
}

#[test]
fn older_generation_never_overwrites_newer_cache() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();
    let query = Query::for_term(&term);
    let payload = attendance_payload();
    let path = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE, &query)
        .unwrap();

    cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(5),
            FETCHED_AT,
            &payload,
        )
        .unwrap();
    let newer_bytes = fs.read_raw(&path).unwrap();

    // A slow older sweep finishing late is refused, bytes untouched.
    let stale = cache.store(
        CacheNamespace::Real,
        &ATTENDANCE,
        &query,
        SyncGeneration(4),
        FETCHED_AT + 999,
        &payload,
    );
    assert!(matches!(
        stale,
        Err(CacheIoError::StaleGeneration {
            page: "attendance",
            existing: SyncGeneration(5),
            offered: SyncGeneration(4),
        })
    ));
    assert_eq!(fs.read_raw(&path).unwrap(), newer_bytes);

    // Same generation (same-sweep retry) and newer both store.
    cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(5),
            FETCHED_AT + 10,
            &payload,
        )
        .unwrap();
    cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(6),
            FETCHED_AT + 20,
            &payload,
        )
        .unwrap();
    let envelope = cache
        .read(CacheNamespace::Real, &ATTENDANCE, &query)
        .unwrap()
        .unwrap();
    assert_eq!(envelope.stamp.generation, SyncGeneration(6));
    assert_eq!(envelope.stamp.fetched_at_unix, FETCHED_AT + 20);
}

#[test]
fn ingest_and_store_writes_only_when_the_guard_says_store() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();
    let query = Query::for_term(&term);
    let path = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE, &query)
        .unwrap();

    // Drift with no cache: rejected, and no file appears.
    let rejected = cache
        .ingest_and_store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(1),
            FETCHED_AT,
            "<html><body>login page bounce</body></html>",
        )
        .unwrap();
    assert!(matches!(rejected, IngestOutcome::Reject { .. }));
    assert!(fs.read_raw(&path).is_none());

    // Good fixture: stored atomically, readable back.
    let stored = cache
        .ingest_and_store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(1),
            FETCHED_AT,
            ATTENDANCE_HTML,
        )
        .unwrap();
    assert!(matches!(
        stored,
        IngestOutcome::Store {
            suspect_empty: false,
            ..
        }
    ));
    let good_bytes = fs.read_raw(&path).unwrap();
    assert_eq!(
        cache
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap()
            .unwrap()
            .payload,
        attendance_payload()
    );

    // Drift over the good cache: kept, byte for byte.
    let kept = cache
        .ingest_and_store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(2),
            FETCHED_AT + 60,
            "<html><body>login page bounce</body></html>",
        )
        .unwrap();
    assert!(matches!(kept, IngestOutcome::KeepExisting { .. }));
    assert_eq!(fs.read_raw(&path).unwrap(), good_bytes);

    // A stale-generation ingest is refused before parse/write.
    let stale = cache.ingest_and_store(
        CacheNamespace::Real,
        &ATTENDANCE,
        &query,
        SyncGeneration(0),
        FETCHED_AT + 120,
        ATTENDANCE_HTML,
    );
    assert!(matches!(stale, Err(CacheIoError::StaleGeneration { .. })));
    assert_eq!(fs.read_raw(&path).unwrap(), good_bytes);
}

#[test]
fn crash_and_enospc_mid_write_leave_the_previous_envelope_whole() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();
    let query = Query::for_term(&term);
    let payload = attendance_payload();
    let path = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE, &query)
        .unwrap();

    cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(1),
            FETCHED_AT,
            &payload,
        )
        .unwrap();
    let good_bytes = fs.read_raw(&path).unwrap();

    // Power loss before rename: error surfaces, old envelope intact,
    // an orphan .tmp is left for the startup sweep.
    fs.crash_next_write();
    let crashed = cache.store(
        CacheNamespace::Real,
        &ATTENDANCE,
        &query,
        SyncGeneration(2),
        FETCHED_AT + 60,
        &payload,
    );
    assert!(matches!(crashed, Err(CacheIoError::Io { .. })));
    assert_eq!(fs.read_raw(&path).unwrap(), good_bytes);
    assert_eq!(fs.temp_files_in("/data/erp-pages").len(), 1);
    // The orphan is not mistaken for the envelope on read.
    assert_eq!(
        cache
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap()
            .unwrap()
            .stamp
            .generation,
        SyncGeneration(1)
    );

    // ENOSPC: same guarantee.
    fs.fail_writes_enospc(true);
    let full = cache.store(
        CacheNamespace::Real,
        &ATTENDANCE,
        &query,
        SyncGeneration(2),
        FETCHED_AT + 60,
        &payload,
    );
    assert!(matches!(full, Err(CacheIoError::Io { .. })));
    assert_eq!(fs.read_raw(&path).unwrap(), good_bytes);
    fs.fail_writes_enospc(false);
}

#[test]
fn demo_cache_never_overwrites_real_cache() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();
    let query = Query::for_term(&term);
    let payload = attendance_payload();

    cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(9),
            FETCHED_AT,
            &payload,
        )
        .unwrap();
    let real_path = cache
        .path_for(CacheNamespace::Real, &ATTENDANCE, &query)
        .unwrap();
    let real_bytes = fs.read_raw(&real_path).unwrap();

    // Same page, same term, even a newer generation: demo lands in
    // its own tree and the real envelope is byte-identical after.
    cache
        .store(
            CacheNamespace::Demo,
            &ATTENDANCE,
            &query,
            SyncGeneration(99),
            FETCHED_AT + 999,
            &payload,
        )
        .unwrap();
    assert_eq!(fs.read_raw(&real_path).unwrap(), real_bytes);
    assert!(
        fs.read_raw("/data/erp-pages/demo/2026-27/Sem%205/attendance.json")
            .is_some()
    );
    assert_eq!(
        cache
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap()
            .unwrap()
            .stamp
            .generation,
        SyncGeneration(9)
    );
    assert_eq!(
        cache
            .read(CacheNamespace::Demo, &ATTENDANCE, &query)
            .unwrap()
            .unwrap()
            .stamp
            .generation,
        SyncGeneration(99)
    );
}

#[test]
fn teardown_one_namespace_deletes_everything_in_it_and_nothing_else() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();
    let other_term = TermKey::new("2025-26", "Sem 4").unwrap();
    let payload = attendance_payload();
    let fees = (FEES.parse)(FEES_HTML, FETCHED_AT).unwrap();

    // Real: two terms + a global page. Demo: one page. Legacy tree
    // and a sibling student file beside the ERP root.
    for query_term in [&term, &other_term] {
        cache
            .store(
                CacheNamespace::Real,
                &ATTENDANCE,
                &Query::for_term(query_term),
                SyncGeneration(1),
                FETCHED_AT,
                &payload,
            )
            .unwrap();
    }
    cache
        .store(
            CacheNamespace::Real,
            &FEES,
            &Query::NONE,
            SyncGeneration(1),
            FETCHED_AT,
            &fees,
        )
        .unwrap();
    cache
        .store(
            CacheNamespace::Demo,
            &ATTENDANCE,
            &Query::for_term(&term),
            SyncGeneration(1),
            FETCHED_AT,
            &payload,
        )
        .unwrap();
    fs.write_raw("/data/pages/SEM1/attendance.json", b"legacy");
    fs.write_raw("/data/account.json", b"account");

    let report = cache.teardown(CacheNamespace::Real).unwrap();
    assert_eq!(report.files_removed, Some(3));

    // Postcondition: real namespace gone, everything else intact.
    assert!(
        cache
            .read(CacheNamespace::Real, &ATTENDANCE, &Query::for_term(&term))
            .unwrap()
            .is_none()
    );
    assert!(
        cache
            .read(CacheNamespace::Demo, &ATTENDANCE, &Query::for_term(&term))
            .unwrap()
            .is_some()
    );
    assert_eq!(
        fs.read_raw("/data/pages/SEM1/attendance.json").unwrap(),
        b"legacy"
    );
    assert_eq!(fs.read_raw("/data/account.json").unwrap(), b"account");

    // Teardown of an already-absent namespace is a clean no-op.
    assert_eq!(
        cache.teardown(CacheNamespace::Real).unwrap(),
        TeardownReport {
            files_removed: Some(0)
        }
    );
}

#[test]
fn teardown_all_removes_both_namespaces_and_the_root() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let term = term();
    let payload = attendance_payload();
    for namespace in [CacheNamespace::Real, CacheNamespace::Demo] {
        cache
            .store(
                namespace,
                &ATTENDANCE,
                &Query::for_term(&term),
                SyncGeneration(1),
                FETCHED_AT,
                &payload,
            )
            .unwrap();
    }
    // A crash orphan inside the tree goes too.
    fs.write_raw(
        "/data/erp-pages/real/2026-27/Sem%205/attendance.json.4321.0.tmp",
        b"partial",
    );
    fs.write_raw("/data/pages/SEM1/attendance.json", b"legacy");

    let report = cache.teardown_all().unwrap();
    assert_eq!(report.files_removed, Some(3));
    assert!(fs.read_raw("/data/pages/SEM1/attendance.json").is_some());

    // Root verified gone: a second teardown counts zero, and reads
    // in both namespaces are absent.
    assert_eq!(
        cache.teardown_all().unwrap(),
        TeardownReport {
            files_removed: Some(0)
        }
    );
    for namespace in [CacheNamespace::Real, CacheNamespace::Demo] {
        assert!(
            cache
                .read(namespace, &ATTENDANCE, &Query::for_term(&term))
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn stamp_freshness_uses_the_spec_ttl_and_saturates() {
    let term = term();
    let stamp = PageStamp {
        term: Some(term),
        generation: SyncGeneration(1),
        fetched_at_unix: FETCHED_AT,
        schema_version: ATTENDANCE.schema_version,
    };
    assert_eq!(stamp_age_secs(&stamp, FETCHED_AT + 90), 90);
    // Clock moved backwards: age 0, never a wrapped huge age.
    assert_eq!(stamp_age_secs(&stamp, FETCHED_AT - 90), 0);
    assert!(is_fresh(&ATTENDANCE, &stamp, FETCHED_AT));
    assert!(is_fresh(
        &ATTENDANCE,
        &stamp,
        FETCHED_AT + ATTENDANCE.freshness_ttl_secs - 1
    ));
    assert!(!is_fresh(
        &ATTENDANCE,
        &stamp,
        FETCHED_AT + ATTENDANCE.freshness_ttl_secs
    ));
    // A future stamp is never fresh, however large the TTL: age
    // saturates to 0, so this is the only thing stopping a
    // backwards clock from freezing the page as fresh.
    assert!(!is_fresh(&ATTENDANCE, &stamp, FETCHED_AT - 1));
}

#[test]
fn core_refuses_erp_cache_when_signed_out() {
    let fs = Arc::new(InMemoryFs::new());
    let dir = PathBuf::from("/sim/erp-cache-signed-out");
    let core = Core::open_simulated(
        &dir,
        fs.clone(),
        Arc::new(crate::runtime::ManualClock::default()),
    )
    .unwrap();
    let term = term();
    let query = Query::for_term(&term);

    // Neither namespace is reachable signed out: no read, no write,
    // and nothing appears on disk.
    for namespace in [CacheNamespace::Real, CacheNamespace::Demo] {
        assert!(matches!(
            core.erp_cache_read(namespace, &ATTENDANCE, &query),
            Err(CacheIoError::WrongNamespace { .. })
        ));
        assert!(matches!(
            core.erp_cache_ingest(
                namespace,
                &ATTENDANCE,
                &query,
                SyncGeneration(1),
                FETCHED_AT,
                ATTENDANCE_HTML,
            ),
            Err(CacheIoError::WrongNamespace { .. })
        ));
    }
    assert!(
        fs.read_raw("/sim/erp-cache-signed-out/erp-pages/real/2026-27/Sem%205/attendance.json")
            .is_none()
    );
}

#[test]
fn core_forget_tears_down_the_erp_cache_with_the_student() {
    let fs = Arc::new(InMemoryFs::new());
    let dir = PathBuf::from("/sim/erp-cache-forget");
    let core = Core::open_simulated(
        &dir,
        fs.clone(),
        Arc::new(crate::runtime::ManualClock::default()),
    )
    .unwrap();
    let term = term();
    let payload = attendance_payload();

    // Seed both namespaces plus legacy pages, as a signed-in student
    // and a demo session would have left them.
    let cache = ErpCache::new(&*fs, dir.clone());
    for namespace in [CacheNamespace::Real, CacheNamespace::Demo] {
        cache
            .store(
                namespace,
                &ATTENDANCE,
                &Query::for_term(&term),
                SyncGeneration(1),
                FETCHED_AT,
                &payload,
            )
            .unwrap();
    }
    fs.write_raw(
        "/sim/erp-cache-forget/pages/SEM1/attendance.json",
        b"legacy",
    );

    // The sign-out / student-switch path (`forget_held` under it).
    core.forget(&[]);

    assert!(
        fs.read_raw("/sim/erp-cache-forget/erp-pages/real/2026-27/Sem%205/attendance.json")
            .is_none()
    );
    assert!(
        fs.read_raw("/sim/erp-cache-forget/erp-pages/demo/2026-27/Sem%205/attendance.json")
            .is_none()
    );
    assert!(
        fs.read_raw("/sim/erp-cache-forget/pages/SEM1/attendance.json")
            .is_none()
    );
}

#[test]
fn generation_counter_reserves_observes_and_never_reuses() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);

    // No counter yet; first reserve is floor + 1, persisted in the
    // namespace root.
    assert_eq!(cache.generation_floor(CacheNamespace::Real).unwrap(), None);
    assert_eq!(
        cache
            .reserve_generation(CacheNamespace::Real, SyncGeneration(0))
            .unwrap(),
        SyncGeneration(1)
    );
    assert!(
        fs.read_raw("/data/erp-pages/real/sweep-generation.json")
            .is_some()
    );
    assert_eq!(
        cache.generation_floor(CacheNamespace::Real).unwrap(),
        Some(SyncGeneration(1))
    );

    // A burned number is never reused, even with a lower floor.
    assert_eq!(
        cache
            .reserve_generation(CacheNamespace::Real, SyncGeneration(0))
            .unwrap(),
        SyncGeneration(2)
    );
    // A floor ahead of the counter (stamps from before the counter
    // existed) wins.
    assert_eq!(
        cache
            .reserve_generation(CacheNamespace::Real, SyncGeneration(9))
            .unwrap(),
        SyncGeneration(10)
    );

    // Observe records a supplied generation, never lowers.
    cache
        .observe_generation(CacheNamespace::Real, SyncGeneration(40))
        .unwrap();
    cache
        .observe_generation(CacheNamespace::Real, SyncGeneration(3))
        .unwrap();
    assert_eq!(
        cache.generation_floor(CacheNamespace::Real).unwrap(),
        Some(SyncGeneration(40))
    );

    // Demo has its own counter; real's does not leak into it.
    assert_eq!(cache.generation_floor(CacheNamespace::Demo).unwrap(), None);
    assert_eq!(
        cache
            .reserve_generation(CacheNamespace::Demo, SyncGeneration(0))
            .unwrap(),
        SyncGeneration(1)
    );
    assert_eq!(
        cache.generation_floor(CacheNamespace::Real).unwrap(),
        Some(SyncGeneration(40))
    );

    // Teardown deletes the counter with the cache it describes.
    cache.teardown(CacheNamespace::Real).unwrap();
    assert_eq!(cache.generation_floor(CacheNamespace::Real).unwrap(), None);
    assert_eq!(
        cache.generation_floor(CacheNamespace::Demo).unwrap(),
        Some(SyncGeneration(1))
    );
}

#[test]
fn corrupt_generation_counter_reads_as_none_and_reserve_rewrites_it() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let path = "/data/erp-pages/real/sweep-generation.json";
    for bytes in [
        b"not json".as_slice(),
        br#"{"version":2,"generation":99}"#.as_slice(),
        br#"{"version":1,"generation":"x"}"#.as_slice(),
        &[0xff, 0xfe][..],
    ] {
        fs.write_raw(path, bytes);
        assert_eq!(
            cache.generation_floor(CacheNamespace::Real).unwrap(),
            None,
            "corrupt counter is no counter, not an error"
        );
    }
    // Oversize is corrupt too, not an unbounded read.
    fs.write_raw(path, &vec![b'x'; MAX_COUNTER_BYTES + 1]);
    assert_eq!(cache.generation_floor(CacheNamespace::Real).unwrap(), None);

    // The next reserve rewrites it from the caller's floor.
    assert_eq!(
        cache
            .reserve_generation(CacheNamespace::Real, SyncGeneration(7))
            .unwrap(),
        SyncGeneration(8)
    );
    assert_eq!(
        cache.generation_floor(CacheNamespace::Real).unwrap(),
        Some(SyncGeneration(8))
    );
}

#[test]
fn teardown_removes_a_root_replaced_by_a_plain_file() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    // Tampered/restored data folder: the ERP root is a file, not a
    // directory. Teardown must still leave nothing behind.
    fs.write_raw("/data/erp-pages", b"not a directory");
    cache.teardown_all().unwrap();
    assert!(fs.read_raw("/data/erp-pages").is_none());
    assert_eq!(
        cache.teardown_all().unwrap(),
        TeardownReport {
            files_removed: Some(0)
        }
    );
}

#[test]
fn identity_epoch_movement_fails_the_gate_recheck_closed() {
    // The mechanism behind the read/ingest/sweep race fix: an epoch
    // captured before waiting for the cache lock no longer verifies
    // after any identity transition bumps it (sign-out, student
    // switch, demo-preview entry all bump `account_epoch`).
    let fs = Arc::new(InMemoryFs::new());
    let dir = PathBuf::from("/sim/erp-cache-epoch");
    let core =
        Core::open_simulated(&dir, fs, Arc::new(crate::runtime::ManualClock::default())).unwrap();
    let epoch = core.shared.account_epoch.load(Ordering::Acquire);
    assert!(core.erp_epoch_still(CacheNamespace::Real, epoch).is_ok());
    core.shared.account_epoch.fetch_add(1, Ordering::Release);
    assert!(matches!(
        core.erp_epoch_still(CacheNamespace::Real, epoch),
        Err(CacheIoError::WrongNamespace { .. })
    ));
}

#[test]
fn reserve_generation_at_the_ceiling_fails_instead_of_reusing() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    fs.write_raw(
        "/data/erp-pages/real/sweep-generation.json",
        format!(r#"{{"version":1,"generation":{}}}"#, u64::MAX).as_bytes(),
    );
    // Saturating here would hand back u64::MAX again — a generation
    // already stored — so the reserve must fail closed and leave
    // the counter untouched.
    assert!(matches!(
        cache.reserve_generation(CacheNamespace::Real, SyncGeneration(0)),
        Err(CacheIoError::Io { .. })
    ));
    assert_eq!(
        cache.generation_floor(CacheNamespace::Real).unwrap(),
        Some(SyncGeneration(u64::MAX))
    );
    // Same when the ceiling arrives via the caller's floor.
    assert!(matches!(
        cache.reserve_generation(CacheNamespace::Demo, SyncGeneration(u64::MAX)),
        Err(CacheIoError::Io { .. })
    ));
    assert_eq!(cache.generation_floor(CacheNamespace::Demo).unwrap(), None);
}

#[test]
fn nine_bridge_pages_read_their_envelopes_and_refuse_fetch_for_a_real_account() {
    // Fees/notices pattern for the remaining 9 records: a stored
    // envelope (as the sweep will write it) is what `cached_*`
    // serves, stamp and all; `fetch_*` refuses honestly for a real
    // account until the session transport lands — never mock data,
    // never a legacy-shaped stand-in. Fixtures are the invented
    // MOCK pages; the account here is a real (non-demo) student.
    use erp_proto::pagespec::{
        COURSE_REGISTERED, EXAM_SCHEDULE, HOLIDAYS, INTERNAL_MARKS, PLACEMENT, PROFILE, RESULTS,
        TIMETABLE,
    };
    use futures_lite::future::block_on;
    use mmate_domain::policy::problem::CoreError;

    macro_rules! fixture {
        ($name:literal) => {
            include_str!(concat!("../../../../erp-proto/fixtures/", $name, ".html"))
        };
    }

    let clock = crate::runtime::ManualClock::default();
    let (core, _erp) = crate::test_erp::signed_in("erp-nine-pages", &clock);
    let term = term();
    let wrong_term = TermKey::new("2026-27", "Sem 6").unwrap();
    // Envelope stamp deliberately differs from the payload's own
    // fetched_at: the stamp is the provenance a screen shows.
    let stamp = FETCHED_AT + 60;
    let generation = core
        .erp_cache_reserve_generation(CacheNamespace::Real)
        .unwrap();

    macro_rules! seed {
        ($spec:expr, $html:expr, $term:expr) => {{
            let payload = ($spec.parse)($html, FETCHED_AT).unwrap();
            let query = match $term {
                Some(term) => Query::for_term(term),
                None => Query::NONE,
            };
            core.erp_cache_store(
                CacheNamespace::Real,
                &$spec,
                &query,
                generation,
                stamp,
                &payload,
            )
            .unwrap();
        }};
    }

    // Nothing stored yet: every page reads absent, term or not.
    assert!(
        core.cached_erp_attendance("f".into(), Some(&term))
            .is_none()
    );
    assert!(core.cached_erp_holidays("f".into(), None).is_none());
    assert!(core.cached_erp_profile("f".into(), None).is_none());

    seed!(ATTENDANCE, ATTENDANCE_HTML, Some(&term));
    seed!(TIMETABLE, fixture!("timetable"), Some(&term));
    seed!(INTERNAL_MARKS, fixture!("internal_marks"), Some(&term));
    seed!(RESULTS, fixture!("results"), Some(&term));
    seed!(EXAM_SCHEDULE, fixture!("exam_schedule"), Some(&term));
    seed!(HOLIDAYS, fixture!("holidays"), None);
    seed!(PLACEMENT, fixture!("placement"), None);
    seed!(PROFILE, fixture!("profile"), None);

    let attendance = core.cached_erp_attendance("f".into(), Some(&term)).unwrap();
    assert_eq!(attendance.courses.len(), 3);
    assert_eq!(attendance.fetched_at_unix, stamp);
    // Another term's envelope is never served as that term's, and
    // no term at all reads the (empty) termless bucket rather than
    // guessing the current one — no termless envelope is seeded
    // here, so both read absent.
    assert!(
        core.cached_erp_attendance("f".into(), Some(&wrong_term))
            .is_none()
    );
    assert!(core.cached_erp_attendance("f".into(), None).is_none());

    // Timetable names join from course-registered at read time:
    // absent registered envelope first, then seeded.
    let before = core.cached_erp_timetable("f".into(), Some(&term)).unwrap();
    assert_eq!(before.fetched_at_unix, stamp);
    seed!(
        COURSE_REGISTERED,
        fixture!("course_registered"),
        Some(&term)
    );
    let registered = core
        .cached_erp_course_registered("f".into(), Some(&term))
        .unwrap();
    assert!(!registered.courses.is_empty());
    assert_eq!(registered.fetched_at_unix, stamp);
    let after = core.cached_erp_timetable("f".into(), Some(&term)).unwrap();
    assert_eq!(after.slots.len(), before.slots.len());
    assert!(
        after
            .slots
            .iter()
            .filter(|slot| slot.course_name.is_some())
            .count()
            >= before
                .slots
                .iter()
                .filter(|slot| slot.course_name.is_some())
                .count()
    );
    assert!(after.slots.iter().any(|slot| slot.course_name.is_some()));

    let marks = core
        .cached_erp_internal_marks("f".into(), Some(&term))
        .unwrap();
    assert!(!marks.courses.is_empty());
    assert_eq!(marks.fetched_at_unix, stamp);
    let results = core.cached_erp_results("f".into(), Some(&term)).unwrap();
    assert_eq!(results.fetched_at_unix, stamp);
    let exams = core
        .cached_erp_exam_schedule("f".into(), Some(&term))
        .unwrap();
    assert!(!exams.exams.is_empty());
    assert_eq!(exams.fetched_at_unix, stamp);
    // Global pages ignore a supplied term.
    let holidays = core.cached_erp_holidays("f".into(), Some(&term)).unwrap();
    assert!(!holidays.holidays.is_empty());
    assert_eq!(holidays.fetched_at_unix, stamp);
    let placements = core.cached_erp_placements("f".into(), None).unwrap();
    assert!(!placements.drives.is_empty());
    assert_eq!(placements.fetched_at_unix, stamp);
    let profile = core.cached_erp_profile("f".into(), None).unwrap();
    assert!(!profile.name.is_empty());
    assert_eq!(profile.fetched_at_unix, stamp);

    // Fetch refuses for the dead ERP session (no live client in
    // this core) for every page, and the refusal
    // must not have cleared any envelope.
    macro_rules! fetch_refuses {
        ($fetch:ident, $term:expr, $page:literal) => {
            assert_eq!(
                block_on(core.$fetch("f".into(), $term)).unwrap_err(),
                CoreError::Other {
                    reason: "Your ERP sign-in expired. Sign in again to continue.".into(),
                }
            );
        };
    }
    fetch_refuses!(fetch_erp_attendance, Some(&term), "attendance");
    // Termless fetch is not refused for a missing semester either:
    // the dead session's auth failure is what surfaces.
    fetch_refuses!(fetch_erp_attendance, None, "attendance");
    fetch_refuses!(fetch_erp_timetable, Some(&term), "timetable");
    fetch_refuses!(fetch_erp_internal_marks, Some(&term), "internal_marks");
    fetch_refuses!(fetch_erp_results, Some(&term), "results");
    fetch_refuses!(fetch_erp_exam_schedule, Some(&term), "exam_schedule");
    fetch_refuses!(fetch_erp_holidays, None, "holidays");
    fetch_refuses!(fetch_erp_placements, None, "placement");
    fetch_refuses!(
        fetch_erp_course_registered,
        Some(&term),
        "course_registered"
    );
    fetch_refuses!(fetch_erp_profile, None, "profile");
    assert!(
        core.cached_erp_attendance("f".into(), Some(&term))
            .is_some()
    );
}

#[test]
fn demo_envelopes_are_never_served_to_a_real_account() {
    // A leftover demo-namespace envelope (planted directly, as a
    // previous demo session would have left it) is invisible to a
    // real student: cached reads the real namespace only, and the
    // fetch refusal is the transport one, not demo data.
    use erp_proto::pagespec::{HOLIDAYS, PROFILE};
    use futures_lite::future::block_on;
    use mmate_domain::policy::problem::CoreError;

    let clock = crate::runtime::ManualClock::default();
    let (core, _erp) = crate::test_erp::signed_in("erp-demo-isolation", &clock);
    let holidays = (HOLIDAYS.parse)(
        include_str!("../../../../erp-proto/fixtures/holidays.html"),
        FETCHED_AT,
    )
    .unwrap();
    let profile = (PROFILE.parse)(
        include_str!("../../../../erp-proto/fixtures/profile.html"),
        FETCHED_AT,
    )
    .unwrap();
    core.erp_cache()
        .store(
            CacheNamespace::Demo,
            &HOLIDAYS,
            &Query::NONE,
            SyncGeneration(1),
            FETCHED_AT,
            &holidays,
        )
        .unwrap();
    core.erp_cache()
        .store(
            CacheNamespace::Demo,
            &PROFILE,
            &Query::NONE,
            SyncGeneration(1),
            FETCHED_AT,
            &profile,
        )
        .unwrap();

    assert!(core.cached_erp_holidays("f".into(), None).is_none());
    assert!(core.cached_erp_profile("f".into(), None).is_none());
    assert_eq!(
        block_on(core.fetch_erp_holidays("f".into(), None)).unwrap_err(),
        CoreError::Other {
            reason: "Your ERP sign-in expired. Sign in again to continue.".into(),
        }
    );
}

#[test]
fn owner_stamp_isolates_envelopes_and_current_term_between_students() {
    // HIGH-2: a teardown that failed (or an orphan cache with no
    // saved account) must never let the next student inherit the
    // previous student's real envelopes or current term.
    let fs = InMemoryFs::new();
    let term = term();
    let query = Query::for_term(&term);
    let payload = attendance_payload();
    let first = cache(&fs).with_owner(Some(owner_stamp("STUDENT1")));
    first
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(3),
            FETCHED_AT,
            &payload,
        )
        .unwrap();
    first
        .write_current_term(CacheNamespace::Real, &term)
        .unwrap();

    // The same student reads both back; the stamp is a hash, never
    // the username itself.
    assert!(
        first
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap()
            .is_some()
    );
    assert_eq!(
        first.current_term(CacheNamespace::Real).unwrap(),
        Some(term.clone())
    );
    let raw = fs
        .read_raw(
            first
                .path_for(CacheNamespace::Real, &ATTENDANCE, &query)
                .unwrap(),
        )
        .unwrap();
    let raw = String::from_utf8(raw).unwrap();
    assert!(raw.contains(&owner_stamp("STUDENT1")), "{raw}");
    assert!(!raw.contains("STUDENT1"), "username never stored: {raw}");

    // Another student: envelope and term both read absent.
    let second = cache(&fs).with_owner(Some(owner_stamp("STUDENT2")));
    assert_eq!(
        second
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap(),
        None
    );
    assert_eq!(second.current_term(CacheNamespace::Real).unwrap(), None);

    // The second student's fresh fetch overwrites the orphan
    // (existing counts absent for the guard, generation included).
    second
        .ingest_parsed_and_store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(1),
            FETCHED_AT + 60,
            payload.clone(),
        )
        .unwrap();
    assert!(
        second
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap()
            .is_some()
    );
    assert_eq!(
        first
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap(),
        None
    );
}

#[test]
fn unstamped_orphan_envelope_reads_absent_for_a_real_student() {
    // Envelopes written before owner stamping (or planted by a
    // failed teardown) are another student's until proven stamped.
    let fs = InMemoryFs::new();
    let term = term();
    let query = Query::for_term(&term);
    cache(&fs)
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &query,
            SyncGeneration(3),
            FETCHED_AT,
            &attendance_payload(),
        )
        .unwrap();
    let student = cache(&fs).with_owner(Some(owner_stamp("STUDENT1")));
    assert_eq!(
        student
            .read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap(),
        None
    );
}

#[test]
fn attendance_detail_converter_keeps_labels_order_and_derives_counts() {
    // Parser payload (invented MOCK fixture) → bridge record:
    // identity/labels verbatim, ERP order kept, counts derived.
    let payload = (ATTENDANCE_HISTORY.parse)(
        include_str!("../../../../erp-proto/fixtures/attendance_history.html"),
        FETCHED_AT,
    )
    .unwrap();
    let record = attendance_detail_record(&payload);
    assert_eq!(record.course_code, "MOCK301");
    assert_eq!(record.course_name.as_deref(), Some("Mock Data Structures"));
    assert_eq!(record.fetched_at_unix, FETCHED_AT);
    assert_eq!(
        (
            record.present_count,
            record.absent_count,
            record.od_count,
            record.other_count
        ),
        (1, 1, 1, 0)
    );
    let seen: Vec<(&str, ErpAttendanceStatus, Option<&str>)> = record
        .entries
        .iter()
        .map(|e| (e.date.as_str(), e.status, e.label.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            ("2026-12-01", ErpAttendanceStatus::Present, Some("PRESENT")),
            ("2026-12-02", ErpAttendanceStatus::Absent, Some("ABSENT")),
            ("2026-12-03", ErpAttendanceStatus::Od, Some("OD")),
        ]
    );
    assert_eq!(record.entries[0].slot.as_deref(), Some("09:00-10:00"));
    assert_eq!(record.entries[0].session_type.as_deref(), Some("Theory"));

    // An unrecognised printed status stays Other with its label
    // verbatim — never guessed — and blank optionals (a corrupt
    // cache shape) read absent, not as empty strings.
    let odd = AttendanceHistoryData {
        course_code: "MOCK302".into(),
        course_name: Some("  ".into()),
        entries: vec![erp_proto::types::AttendanceEntry {
            date: "2026-12-04".into(),
            slot: Some("".into()),
            session_type: None,
            status: AttendanceStatus::Other,
            label: Some("Leave".into()),
        }],
        fetched_at_unix: FETCHED_AT,
    };
    let record = attendance_detail_record(&odd);
    assert_eq!(record.course_name, None);
    assert_eq!(record.other_count, 1);
    assert_eq!(record.entries[0].status, ErpAttendanceStatus::Other);
    assert_eq!(record.entries[0].label.as_deref(), Some("Leave"));
    assert_eq!(record.entries[0].slot, None);
    assert_eq!(record.entries[0].session_type, None);

    // Watch-item normalisation: bare code and legacy keys name
    // the same course; blank/control items name none.
    assert_eq!(
        attendance_detail_course_code("MOCK301").as_deref(),
        Some("MOCK301")
    );
    assert_eq!(
        attendance_detail_course_code("MOCK301.theory").as_deref(),
        Some("MOCK301")
    );
    assert_eq!(
        attendance_detail_course_code("MOCK301.LAB").as_deref(),
        Some("MOCK301")
    );
    assert_eq!(attendance_detail_course_code("  "), None);
    assert_eq!(attendance_detail_course_code(".lab"), None);
    assert_eq!(attendance_detail_course_code("MOCK\u{7}301"), None);
}

#[test]
fn attendance_detail_accessors_read_the_envelope_and_fetch_refuses_honestly() {
    // Fees/notices pattern for the popup: a stored term+course
    // envelope is what `cached_*` serves (stamp as provenance);
    // `fetch_*` refuses honestly for a real account — the popup
    // postback is unverified, so no live fetch is claimed — and
    // the refusal clears nothing. The demo bundle seeds no
    // history envelope, so there is no demo row to serve here;
    // signed out reads absent / not-signed-in, honest empty.
    use futures_lite::future::block_on;
    use mmate_domain::policy::problem::CoreError;

    let clock = crate::runtime::ManualClock::default();
    let (core, _erp) = crate::test_erp::signed_in("erp-attendance-detail", &clock);
    let term = term();
    let wrong_term = TermKey::new("2026-27", "Sem 6").unwrap();
    let stamp = FETCHED_AT + 60;
    let payload = (ATTENDANCE_HISTORY.parse)(
        include_str!("../../../../erp-proto/fixtures/attendance_history.html"),
        FETCHED_AT,
    )
    .unwrap();

    // Nothing stored yet: absent, term or not; fetch refuses.
    assert!(
        core.cached_erp_attendance_detail("f".into(), Some(&term), "MOCK301")
            .is_none()
    );
    assert!(
        core.cached_erp_attendance_detail("f".into(), None, "MOCK301")
            .is_none()
    );
    assert_eq!(
        block_on(core.fetch_erp_attendance_detail("f".into(), Some(&term), "MOCK301")).unwrap_err(),
        transport_pending("attendance_history")
    );

    let generation = core
        .erp_cache_reserve_generation(CacheNamespace::Real)
        .unwrap();
    let query = Query {
        term: Some(&term),
        args: &[("course_code", "MOCK301")],
        discovered_href: None,
    };
    core.erp_cache_store(
        CacheNamespace::Real,
        &ATTENDANCE_HISTORY,
        &query,
        generation,
        stamp,
        &payload,
    )
    .unwrap();

    let record = core
        .cached_erp_attendance_detail("f".into(), Some(&term), "MOCK301")
        .unwrap();
    assert_eq!(record.course_code, "MOCK301");
    assert_eq!(record.entries.len(), 3);
    // The envelope stamp is the provenance, not the payload's own.
    assert_eq!(record.fetched_at_unix, stamp);
    // Legacy watch keys name the same course.
    assert_eq!(
        core.cached_erp_attendance_detail("f".into(), Some(&term), "MOCK301.theory")
            .unwrap()
            .course_code,
        "MOCK301"
    );
    // Another course, another term, or no term: absent here (no
    // termless envelope seeded), never a neighbouring envelope.
    assert!(
        core.cached_erp_attendance_detail("f".into(), Some(&term), "MOCK302")
            .is_none()
    );
    assert!(
        core.cached_erp_attendance_detail("f".into(), Some(&wrong_term), "MOCK301")
            .is_none()
    );
    assert!(
        core.cached_erp_attendance_detail("f".into(), None, "MOCK301")
            .is_none()
    );

    // An envelope filed under one course whose payload names
    // another is never served under the asked-for course.
    let mut mismatched = payload.clone();
    mismatched.course_code = "MOCK999".into();
    let query302 = Query {
        term: Some(&term),
        args: &[("course_code", "MOCK302")],
        discovered_href: None,
    };
    core.erp_cache_store(
        CacheNamespace::Real,
        &ATTENDANCE_HISTORY,
        &query302,
        generation,
        stamp,
        &mismatched,
    )
    .unwrap();
    assert!(
        core.cached_erp_attendance_detail("f".into(), Some(&term), "MOCK302")
            .is_none()
    );

    // Fetch still refuses for the real account (popup unverified)
    // and the stored envelope survives the refusal.
    assert_eq!(
        block_on(core.fetch_attendance_detail("f".into(), "MOCK301".into())).unwrap_err(),
        transport_pending("attendance_history")
    );
    assert!(
        core.cached_erp_attendance_detail("f".into(), Some(&term), "MOCK301")
            .is_some()
    );

    // Signed out: honest empty, no namespace is read.
    let dir = std::env::temp_dir().join(format!(
        "mmate-core-detail-signed-out-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let signed_out = Core::for_test(&dir);
    assert!(
        signed_out
            .cached_erp_attendance_detail("f".into(), Some(&term), "MOCK301")
            .is_none()
    );
    assert_eq!(
        block_on(signed_out.fetch_erp_attendance_detail("f".into(), Some(&term), "MOCK301"))
            .unwrap_err(),
        CoreError::NotSignedIn
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn termless_envelope_serves_until_a_term_envelope_wins() {
    // Fix A: the semester never gates. A termless (`~current`,
    // stamp `None`) envelope serves reads with no term, watch
    // reads with no stored term, and reads for a term that has no
    // envelope yet; once that term has one, it wins. A termless
    // fetch surfaces the session's auth failure, never a
    // semester-needed refusal.
    use futures_lite::future::block_on;

    let clock = crate::runtime::ManualClock::default();
    let (core, _erp) = crate::test_erp::signed_in("erp-termless", &clock);
    let term = term();
    let wrong_term = TermKey::new("2026-27", "Sem 6").unwrap();
    let generation = core
        .erp_cache_reserve_generation(CacheNamespace::Real)
        .unwrap();
    let payload = attendance_payload();
    let termless_stamp = FETCHED_AT + 10;
    core.erp_cache_store(
        CacheNamespace::Real,
        &ATTENDANCE,
        &Query::NONE,
        generation,
        termless_stamp,
        &payload,
    )
    .unwrap();

    // No term, no stored term, and a term with no envelope: all
    // serve the termless envelope, stamp as provenance.
    for record in [
        core.cached_erp_attendance("f".into(), None),
        core.cached_attendance("f".into()),
        core.cached_erp_attendance("f".into(), Some(&wrong_term)),
    ] {
        let record = record.expect("termless envelope serves");
        assert_eq!(record.fetched_at_unix, termless_stamp);
        assert_eq!(record.courses.len(), 3);
    }

    // Termless fetch: the dead session's auth failure surfaces,
    // not a semester refusal, and the envelope survives.
    let error = block_on(core.fetch_erp_attendance("f".into(), None)).unwrap_err();
    assert_ne!(error.log_slug(), "semester_unnamed");
    assert!(core.cached_attendance("f".into()).is_some());

    // The term envelope wins for its term once stored; the watch
    // read follows once that term is the stored current term.
    let term_stamp = FETCHED_AT + 20;
    core.erp_cache_store(
        CacheNamespace::Real,
        &ATTENDANCE,
        &Query::for_term(&term),
        generation,
        term_stamp,
        &payload,
    )
    .unwrap();
    assert_eq!(
        core.cached_erp_attendance("f".into(), Some(&term))
            .unwrap()
            .fetched_at_unix,
        term_stamp
    );
    assert_eq!(
        core.cached_attendance("f".into()).unwrap().fetched_at_unix,
        termless_stamp,
        "no stored term yet: watch still reads termless"
    );
    core.erp_store_current_term(CacheNamespace::Real, &term)
        .unwrap();
    assert_eq!(
        core.cached_attendance("f".into()).unwrap().fetched_at_unix,
        term_stamp
    );

    // Popup fallback: a termless history envelope serves a term
    // read with no history envelope, and the watch read.
    let history = (ATTENDANCE_HISTORY.parse)(
        include_str!("../../../../erp-proto/fixtures/attendance_history.html"),
        FETCHED_AT,
    )
    .unwrap();
    let args = [("course_code", "MOCK301")];
    core.erp_cache_store(
        CacheNamespace::Real,
        &ATTENDANCE_HISTORY,
        &Query {
            term: None,
            args: &args,
            discovered_href: None,
        },
        generation,
        termless_stamp,
        &history,
    )
    .unwrap();
    assert_eq!(
        core.cached_erp_attendance_detail("f".into(), Some(&term), "MOCK301")
            .unwrap()
            .fetched_at_unix,
        termless_stamp
    );
    assert!(
        core.cached_attendance_detail("f".into(), "MOCK301".into())
            .is_some()
    );
}

#[test]
fn per_page_attendance_store_diffs_into_inbox_and_first_fetch_primes() {
    // The per-page fetch / term-discovery store
    // (`erp_cache_ingest_parsed_epoch`) must record the same inbox
    // changes a sweep store does: opening the attendance page is
    // how most changes are first seen, and they used to be stored
    // over the previous envelope with no diff at all.
    use mmate_domain::erp_pages::ErpInboxChangeDetail;

    let clock = crate::runtime::ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, _erp) = crate::test_erp::signed_in("erp-inbox-attendance", &clock);
    let term = term();
    let query = Query::for_term(&term);
    let epoch = core.erp_gate_epoch(CacheNamespace::Real).unwrap();

    let mut first = attendance_payload();
    first.summary.percent = Some(80.0);
    first.courses[0].erp_percent = Some(85.0);
    let course_code = first.courses[0].course_code.clone();
    let course_name = first.courses[0].course_name.clone();

    // First fetch primes silently: everything is new, nothing is a
    // change.
    let outcome = core
        .erp_cache_ingest_parsed_epoch(
            CacheNamespace::Real,
            epoch,
            &ATTENDANCE,
            &query,
            SyncGeneration(1),
            FETCHED_AT,
            first.clone(),
        )
        .unwrap();
    assert!(matches!(outcome, IngestOutcome::Store { .. }));
    assert!(core.changes("t".into()).is_empty());
    assert_eq!(core.unseen_changes("t".into()), 0);

    // The next per-page fetch moves the summary and one course:
    // both land in the inbox, newest first, unseen.
    let mut moved = first.clone();
    moved.summary.percent = Some(82.0);
    moved.courses[0].erp_percent = Some(79.0);
    let outcome = core
        .erp_cache_ingest_parsed_epoch(
            CacheNamespace::Real,
            epoch,
            &ATTENDANCE,
            &query,
            SyncGeneration(2),
            FETCHED_AT + 60,
            moved.clone(),
        )
        .unwrap();
    assert!(matches!(outcome, IngestOutcome::Store { .. }));
    let changes = core.changes("t".into());
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert_eq!(core.unseen_changes("t".into()), 2);
    assert_eq!(
        changes[0].detail,
        ErpInboxChangeDetail::AttendanceSummaryPercentChanged {
            old_percent: Some(80.0),
            new_percent: Some(82.0),
        }
    );
    assert_eq!(
        changes[1].detail,
        ErpInboxChangeDetail::AttendancePercentChanged {
            course_code,
            course_name: Some(course_name),
            old_percent: Some(85.0),
            new_percent: Some(79.0),
        }
    );

    // Re-fetching the same payload diffs to nothing.
    core.erp_cache_ingest_parsed_epoch(
        CacheNamespace::Real,
        epoch,
        &ATTENDANCE,
        &query,
        SyncGeneration(3),
        FETCHED_AT + 120,
        moved,
    )
    .unwrap();
    assert_eq!(core.changes("t".into()).len(), 2);

    // An empty parse over the good cache is kept, not stored, and
    // manufactures no inbox noise.
    let mut empty = first;
    empty.courses.clear();
    empty.summary = Default::default();
    let outcome = core
        .erp_cache_ingest_parsed_epoch(
            CacheNamespace::Real,
            epoch,
            &ATTENDANCE,
            &query,
            SyncGeneration(4),
            FETCHED_AT + 180,
            empty,
        )
        .unwrap();
    assert!(matches!(outcome, IngestOutcome::KeepExisting { .. }));
    assert_eq!(core.changes("t".into()).len(), 2);
}

#[test]
fn per_page_notices_store_diffs_into_inbox_and_first_fetch_primes() {
    use erp_proto::types::{Notice, NoticesData};
    use mmate_domain::erp_pages::ErpInboxChangeDetail;

    let clock = crate::runtime::ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, _erp) = crate::test_erp::signed_in("erp-inbox-notices", &clock);
    let epoch = core.erp_gate_epoch(CacheNamespace::Real).unwrap();
    let notice = |id: &str, title: &str| Notice {
        id: Some(id.into()),
        title: title.into(),
        date: Some("2026-12-21".into()),
        category: None,
        body: None,
        attachment: None,
        source: None,
        expires_on: None,
    };
    let first = NoticesData {
        notices: vec![notice("n1", "Old notice")],
        fetched_at_unix: FETCHED_AT,
    };

    // First fetch primes: the notice already on the board is not
    // announced as new.
    core.erp_cache_ingest_parsed_epoch(
        CacheNamespace::Real,
        epoch,
        &NOTICES,
        &Query::NONE,
        SyncGeneration(1),
        FETCHED_AT,
        first.clone(),
    )
    .unwrap();
    assert!(core.changes("t".into()).is_empty());

    // A notice that was not in the previous copy is recorded once,
    // however often the page is re-opened.
    let mut newer = first;
    newer.notices.push(notice("n2", "Fresh notice"));
    for generation in [2, 3] {
        core.erp_cache_ingest_parsed_epoch(
            CacheNamespace::Real,
            epoch,
            &NOTICES,
            &Query::NONE,
            SyncGeneration(generation),
            FETCHED_AT + generation * 60,
            newer.clone(),
        )
        .unwrap();
    }
    let changes = core.changes("t".into());
    assert_eq!(changes.len(), 1, "{changes:?}");
    assert_eq!(
        changes[0].detail,
        ErpInboxChangeDetail::NewNotice {
            notice_id: Some("n2".into()),
            title: "Fresh notice".into(),
            date: Some("2026-12-21".into()),
        }
    );
    assert_eq!(core.unseen_changes("t".into()), 1);
}

#[test]
fn per_page_store_epoch_movement_drops_payload_and_records_nothing() {
    // The epoch gate is unchanged by the diff: an identity
    // transition while ERP answered drops the payload instead of
    // storing it — or its changes — under the next student.
    let clock = crate::runtime::ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, _erp) = crate::test_erp::signed_in("erp-inbox-epoch", &clock);
    let term = term();
    let query = Query::for_term(&term);
    let epoch = core.erp_gate_epoch(CacheNamespace::Real).unwrap();

    let mut first = attendance_payload();
    first.summary.percent = Some(80.0);
    core.erp_cache_ingest_parsed_epoch(
        CacheNamespace::Real,
        epoch,
        &ATTENDANCE,
        &query,
        SyncGeneration(1),
        FETCHED_AT,
        first.clone(),
    )
    .unwrap();

    // The identity moved after the epoch was captured (sign-out,
    // student switch and demo-preview entry all bump it).
    core.shared.account_epoch.fetch_add(1, Ordering::Release);
    let mut moved = first;
    moved.summary.percent = Some(82.0);
    let refused = core.erp_cache_ingest_parsed_epoch(
        CacheNamespace::Real,
        epoch,
        &ATTENDANCE,
        &query,
        SyncGeneration(2),
        FETCHED_AT + 60,
        moved,
    );
    assert!(matches!(refused, Err(CacheIoError::WrongNamespace { .. })));
    // Nothing stored over the prime, nothing in the inbox.
    assert_eq!(
        core.erp_cache_read(CacheNamespace::Real, &ATTENDANCE, &query)
            .unwrap()
            .unwrap()
            .payload
            .summary
            .percent,
        Some(80.0)
    );
    assert!(core.changes("t".into()).is_empty());
}

#[test]
fn per_page_store_primes_over_another_students_envelope() {
    // Owner gate: the previous payload is read owner-checked, so
    // an envelope a failed teardown left behind is absent for the
    // next student — their first fetch primes instead of diffing
    // against (and announcing) the previous student's percents.
    let clock = crate::runtime::ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, _erp) = crate::test_erp::signed_in("erp-inbox-owner", &clock);
    let term = term();
    let query = Query::for_term(&term);
    let epoch = core.erp_gate_epoch(CacheNamespace::Real).unwrap();

    let mut first = attendance_payload();
    first.summary.percent = Some(80.0);
    core.erp_cache_ingest_parsed_epoch(
        CacheNamespace::Real,
        epoch,
        &ATTENDANCE,
        &query,
        SyncGeneration(1),
        FETCHED_AT,
        first.clone(),
    )
    .unwrap();

    // The next student on this phone, teardown having failed.
    let other = crate::Session::new(
        crate::Account {
            username: "22BCE0002".into(),
            password: mmate_domain::foundations::secret::SecretString::from("pw".to_string()),
            registration_number: None,
        },
        &core.shared,
    )
    .unwrap();
    core.install(other);
    let epoch = core.erp_gate_epoch(CacheNamespace::Real).unwrap();

    let mut theirs = first;
    theirs.summary.percent = Some(82.0);
    let outcome = core
        .erp_cache_ingest_parsed_epoch(
            CacheNamespace::Real,
            epoch,
            &ATTENDANCE,
            &query,
            SyncGeneration(2),
            FETCHED_AT + 60,
            theirs,
        )
        .unwrap();
    assert!(matches!(outcome, IngestOutcome::Store { .. }));
    assert!(
        core.changes("t".into()).is_empty(),
        "no diff against the previous student's envelope"
    );
}

#[test]
fn term_evidence_composes_partial_labels_across_pages() {
    // The 23 Dec 2026 split: Course Registered prints semester
    // III (session heading missed/unprinted), Attendance
    // corroborates III from its combobox, Internal Marks prints
    // session DECEMBER 2026 and no semester. No page alone
    // carries both labels; the composition does.
    let mut evidence = TermEvidence::default();
    assert_eq!(evidence.missing(), "session and semester");
    evidence
        .add("course_registered", None, Some("III".into()))
        .unwrap();
    assert_eq!(evidence.term(), None, "one label is not a term");
    assert_eq!(evidence.missing(), "session");
    evidence
        .add("attendance", None, Some("III".into()))
        .unwrap();
    assert_eq!(evidence.term(), None, "corroboration is not completion");
    evidence
        .add("internal_marks", Some("DECEMBER 2026".into()), None)
        .unwrap();
    let term = evidence.term().expect("partial labels compose");
    assert_eq!(term.session(), "DECEMBER 2026");
    assert_eq!(term.semester(), "III");
    assert_eq!(evidence.missing(), "none");

    // One page printing both labels completes at once, and blank
    // labels are absent, never values.
    let mut evidence = TermEvidence::default();
    evidence
        .add(
            "course_registered",
            Some("DECEMBER 2026".into()),
            Some("  ".into()),
        )
        .unwrap();
    assert_eq!(evidence.missing(), "semester");
    evidence
        .add("attendance", None, Some(" III ".into()))
        .unwrap();
    assert_eq!(
        evidence.term(),
        Some(TermKey::new("DECEMBER 2026", "III").unwrap())
    );
}

#[test]
fn term_evidence_conflict_is_an_honest_error_never_first_wins() {
    // Semester disagreement across pages: error naming the field
    // and both page slugs, label values never echoed.
    let mut evidence = TermEvidence::default();
    evidence
        .add("course_registered", None, Some("III".into()))
        .unwrap();
    let error = evidence
        .add("attendance", None, Some("II".into()))
        .expect_err("conflicting semester must not compose");
    assert_eq!(
        error,
        TermEvidenceError::Conflict {
            field: "semester",
            first_page: "course_registered",
            page: "attendance",
        }
    );
    assert_eq!(error.slug(), "term_conflict");
    let core_error = error.into_core_error();
    assert_eq!(core_error.log_slug(), "term_conflict");
    let CoreError::Other { reason } = core_error else {
        panic!("conflict must surface as an honest refusal");
    };
    assert!(reason.contains("semester"), "{reason}");
    assert!(reason.contains("course_registered"), "{reason}");
    assert!(reason.contains("attendance"), "{reason}");
    assert!(!reason.contains("III"), "label value not echoed: {reason}");

    // Session disagreement likewise, even after the semester
    // already composed.
    let mut evidence = TermEvidence::default();
    evidence
        .add(
            "course_registered",
            Some("DECEMBER 2026".into()),
            Some("III".into()),
        )
        .unwrap();
    let error = evidence
        .add("internal_marks", Some("MAY 2026".into()), None)
        .expect_err("conflicting session must not compose");
    assert_eq!(error.field(), "session");
    assert_eq!(error.first_page(), "course_registered");

    // A label that can never form a TermKey is refused by slug,
    // not filed under an unusable identity.
    let mut evidence = TermEvidence::default();
    let error = evidence
        .add("timetable", Some("DEC\u{7}2026".into()), None)
        .expect_err("control-carrying label must not compose");
    assert_eq!(
        error,
        TermEvidenceError::Invalid {
            field: "session",
            page: "timetable",
        }
    );
    assert_eq!(error.slug(), "term_invalid");
    assert_eq!(error.into_core_error().log_slug(), "term_invalid");
}

#[test]
fn term_discovery_failure_tells_fetch_from_parse() {
    // No label page failed: labels incomplete everywhere is the
    // unnamed outcome, not a failure.
    assert!(term_discovery_failure(&[]).is_none());
    let slug = |failed: &[(&'static str, &'static str)]| {
        term_discovery_failure(failed).map(|error| error.log_slug())
    };
    // All fetch (network / ERP server error) vs all parse
    // (unrecognised layout): dedicated slugs, never "unnamed".
    assert_eq!(
        slug(&[
            ("course_registered", "network"),
            ("attendance", "server_error")
        ]),
        Some("term_discovery_fetch_failed")
    );
    assert_eq!(
        slug(&[
            ("course_registered", "unrecognised_layout"),
            ("internal_marks", "unrecognised_layout")
        ]),
        Some("term_discovery_parse_failed")
    );
    // Mixed, or neither (recon-pending): the plain could-not-check,
    // not a fetch/parse claim the evidence does not support.
    assert_eq!(
        slug(&[
            ("course_registered", "network"),
            ("attendance", "unrecognised_layout")
        ]),
        Some("term_discovery_failed")
    );
    assert_eq!(
        slug(&[("timetable", "recon_pending")]),
        Some("term_discovery_failed")
    );
    // No term_undiscovered refusal remains: a page fetch/read
    // without a discovered term goes termless instead (see
    // `termless_envelope_serves_until_a_term_envelope_wins`).
}

#[test]
fn discovery_failure_slugs_name_the_kind_never_the_detail() {
    use erp_proto::error::ErpError;
    let slug = |error: ErpError| discovery_failure_slug(&erp_client::ClientError::Erp(error));
    assert_eq!(slug(ErpError::NetworkError), "network");
    assert_eq!(slug(ErpError::SessionExpired), "session_expired");
    assert_eq!(
        slug(ErpError::UnrecognisedLayout {
            page: "attendance".into(),
            detail: "subject table is missing the % column".into(),
        }),
        "unrecognised_layout"
    );
    assert_eq!(
        slug(ErpError::ReconPending("timetable".into())),
        "recon_pending"
    );
    assert_eq!(
        discovery_failure_slug(&erp_client::ClientError::OutcomeUnknown),
        "outcome_unknown"
    );
}

#[test]
fn dashboard_exam_widget_semester_is_regular_unanimous_only() {
    use erp_proto::types::{DashboardData, ExamRegistrationKind, ExamSlot};

    let exam = |semester: Option<&str>, kind: ExamRegistrationKind| ExamSlot {
        date: "2027-05-03".into(),
        slot_label: "10:00-13:00".into(),
        start_min: None,
        end_min: None,
        course_code: "INV201T".into(),
        course_name: None,
        semester: semester.map(str::to_string),
        registration_kind: kind,
    };
    let dashboard = |exam_timetable: Vec<ExamSlot>| DashboardData {
        institute: Vec::new(),
        attendance_overall_percent: None,
        assignments_count: None,
        announcements: Vec::new(),
        notifications: Vec::new(),
        today_timetable: Vec::new(),
        class_timetable: Vec::new(),
        attendance_by_subject: Vec::new(),
        exam_timetable,
        placement: Vec::new(),
        holidays: Vec::new(),
        notices: Vec::new(),
        fetched_at_unix: FETCHED_AT,
    };

    // Real-proven shape: Sem III Regular rows corroborate III; a
    // Backlog row for a past semester neither supplies nor
    // conflicts.
    let data = dashboard(vec![
        exam(Some("III"), ExamRegistrationKind::Regular),
        exam(Some("III"), ExamRegistrationKind::Regular),
        exam(Some("I"), ExamRegistrationKind::Backlog),
    ]);
    assert_eq!(dashboard_semester(&data).as_deref(), Some("III"));

    // Mixed Regular semesters are ambiguous: nothing, never the
    // first/highest as a fake current semester.
    let data = dashboard(vec![
        exam(Some("III"), ExamRegistrationKind::Regular),
        exam(Some("IV"), ExamRegistrationKind::Regular),
    ]);
    assert_eq!(dashboard_semester(&data), None);

    // No Regular row (backlog only / blank): no evidence.
    let data = dashboard(vec![
        exam(Some("I"), ExamRegistrationKind::Backlog),
        exam(None, ExamRegistrationKind::Regular),
        exam(Some("  "), ExamRegistrationKind::Regular),
    ]);
    assert_eq!(dashboard_semester(&data), None);
    assert_eq!(dashboard_semester(&dashboard(Vec::new())), None);
}

#[test]
fn admit_card_rows_corroborate_only_against_a_known_label() {
    use erp_proto::types::{AdmitCardData, AdmitCardRow, LabelValue};

    let row = |session: &str, kind: &str, semester: &str| AdmitCardRow {
        course_code: None,
        course_name: Some("Invented Course".into()),
        exam_name: Some("Regular".into()),
        seat_no: None,
        extra: vec![
            LabelValue {
                label: "Session".into(),
                value: session.into(),
            },
            LabelValue {
                label: "Registration Type".into(),
                value: kind.into(),
            },
            LabelValue {
                label: "Semester".into(),
                value: semester.into(),
            },
        ],
    };
    // Real-proven shape: Sem I and Sem III cards side by side.
    let data = AdmitCardData {
        rows: vec![
            row("DECEMBER 2025", "Regular", "I"),
            row("DECEMBER 2026", "Regular", "III"),
        ],
        download_available: true,
        fetched_at_unix: FETCHED_AT,
    };

    // Neither label known: the page cannot say which card is
    // current, so it contributes nothing.
    let evidence = TermEvidence::default();
    assert_eq!(admit_card_labels(&data, &evidence), (None, None));

    // Session known (Internal Marks): the matching row supplies
    // the semester.
    let mut evidence = TermEvidence::default();
    evidence
        .add("internal_marks", Some("DECEMBER 2026".into()), None)
        .unwrap();
    assert_eq!(
        admit_card_labels(&data, &evidence),
        (Some("DECEMBER 2026".into()), Some("III".into()))
    );

    // Semester known (dashboard exam widget): the matching row
    // supplies the session.
    let mut evidence = TermEvidence::default();
    evidence.add("dashboard", None, Some("III".into())).unwrap();
    assert_eq!(
        admit_card_labels(&data, &evidence),
        (Some("DECEMBER 2026".into()), Some("III".into()))
    );

    // A backlog card in the known session for a past semester is
    // excluded; without that, same-session rows disagreeing on
    // semester would be ambiguous and supply no semester.
    let data = AdmitCardData {
        rows: vec![
            row("DECEMBER 2026", "Backlog", "I"),
            row("DECEMBER 2026", "Regular", "III"),
        ],
        download_available: true,
        fetched_at_unix: FETCHED_AT,
    };
    let mut evidence = TermEvidence::default();
    evidence
        .add("internal_marks", Some("DECEMBER 2026".into()), None)
        .unwrap();
    assert_eq!(
        admit_card_labels(&data, &evidence).1.as_deref(),
        Some("III")
    );
    let data = AdmitCardData {
        rows: vec![
            row("DECEMBER 2026", "Regular", "I"),
            row("DECEMBER 2026", "Regular", "III"),
        ],
        download_available: true,
        fetched_at_unix: FETCHED_AT,
    };
    assert_eq!(
        admit_card_labels(&data, &evidence),
        (Some("DECEMBER 2026".into()), None),
        "ambiguous same-session semesters supply none"
    );
}

#[test]
fn partial_term_evidence_persists_owner_stamped_and_fresh_supersedes() {
    let fs = InMemoryFs::new();
    let first = cache(&fs).with_owner(Some(owner_stamp("STUDENT1")));
    let mut evidence = TermEvidence::default();
    evidence
        .add("internal_marks", Some("DECEMBER 2026".into()), None)
        .unwrap();
    assert!(evidence.is_partial());
    first
        .write_term_evidence(CacheNamespace::Real, &evidence)
        .unwrap();

    // Same student resumes from the persisted session label; the
    // file carries the stamp, never the username.
    let resumed = first
        .term_evidence(CacheNamespace::Real)
        .unwrap()
        .expect("partial evidence persisted");
    assert_eq!(resumed.session_label(), Some("DECEMBER 2026"));
    assert_eq!(resumed.semester_label(), None);
    assert_eq!(resumed.term(), None, "partial is not a term");
    let raw = fs
        .read_raw("/data/erp-pages/real/term-evidence.json")
        .unwrap();
    let raw = String::from_utf8(raw).unwrap();
    assert!(raw.contains(&owner_stamp("STUDENT1")), "{raw}");
    assert!(!raw.contains("STUDENT1"), "username never stored: {raw}");

    // Another student reads no evidence.
    let second = cache(&fs).with_owner(Some(owner_stamp("STUDENT2")));
    assert!(
        second
            .term_evidence(CacheNamespace::Real)
            .unwrap()
            .is_none()
    );

    // A fresh print supersedes the persisted label (rollover
    // since it was stored) instead of conflicting forever, and
    // the other label then completes the term.
    let mut resumed = resumed;
    resumed
        .add("course_registered", Some("MAY 2027".into()), None)
        .unwrap();
    assert_eq!(resumed.session_label(), Some("MAY 2027"));
    resumed.add("dashboard", None, Some("IV".into())).unwrap();
    assert_eq!(
        resumed.term(),
        Some(TermKey::new("MAY 2027", "IV").unwrap())
    );

    // Complete evidence clears the file: completion is the
    // stored term's, and a complete pair on disk is not trusted.
    first
        .write_term_evidence(CacheNamespace::Real, &resumed)
        .unwrap();
    assert!(first.term_evidence(CacheNamespace::Real).unwrap().is_none());
    assert!(
        fs.read_raw("/data/erp-pages/real/term-evidence.json")
            .is_none()
    );
}

#[test]
fn storing_a_term_reconciles_list_pick_and_owner_stamp() {
    use futures_lite::future::block_on;

    let clock = crate::runtime::ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, erp) = crate::test_erp::signed_in("erp-term-reconcile", &clock);

    // A list stamped for another student reads as no list/pick.
    core.write(
        crate::SEMESTERS,
        &crate::StoredSemesterList {
            semesters: vec![page_client::types::SemesterInfo {
                id: "OTHER1".into(),
                name: "Other".into(),
            }],
            update_time: 7,
            owner: Some(owner_stamp("STUDENT2")),
        },
    );
    assert!(core.cached_semesters("f".into()).is_none());
    assert!(core.selected_semester().is_none());

    // Page/sweep discovery storing the term reconciles the list
    // and pick with it, owner-stamped for this student.
    let term = TermKey::new("DECEMBER 2026", "III").unwrap();
    core.erp_store_current_term(CacheNamespace::Real, &term)
        .unwrap();
    let cached = core.cached_semesters("f".into()).expect("list reconciled");
    assert_eq!(cached.items.len(), 1);
    assert_eq!(cached.items[0].name, "III (DECEMBER 2026)");
    assert_eq!(
        cached.selected.as_deref(),
        Some(cached.items[0].id.as_str())
    );
    assert_eq!(
        core.selected_semester().as_deref(),
        Some(cached.items[0].id.as_str())
    );
    let raw = std::fs::read_to_string(core.at(crate::SEMESTERS)).unwrap();
    assert!(raw.contains(&owner_stamp("22BCE0001")), "{raw}");
    assert!(!raw.contains("22BCE0001"), "username never stored: {raw}");
    // Plain SemesterData readers still parse the stamped file.
    let plain: page_client::types::SemesterData = serde_json::from_str(&raw).unwrap();
    assert_eq!(plain.semesters.len(), 1);

    // fetch_semesters answers from the stored term first: no
    // discovery round-trip (this core's session has no ERP
    // client to discover through, and no legacy page is asked).
    let fetched = block_on(core.fetch_semesters("f".into())).unwrap();
    assert_eq!(fetched.items.len(), 1);
    assert_eq!(
        fetched.selected.as_deref(),
        Some(fetched.items[0].id.as_str())
    );
    assert!(erp.asked().is_empty(), "no page asked: {:?}", erp.asked());

    // A valid existing list/pick (backup/legacy entries) is
    // reconciled around the term, not stomped by it: the term
    // entry joins the list and the pick stands.
    core.write_semester_list(&page_client::types::SemesterData {
        semesters: vec![page_client::types::SemesterInfo {
            id: "AP2".into(),
            name: "Fall".into(),
        }],
        update_time: 9,
    });
    core.write(crate::SELECTED, &"AP2".to_string());
    let next = TermKey::new("MAY 2027", "IV").unwrap();
    core.erp_store_current_term(CacheNamespace::Real, &next)
        .unwrap();
    let cached = core.cached_semesters("f".into()).expect("list reconciled");
    assert_eq!(cached.items.len(), 2, "{cached:?}");
    assert_eq!(cached.items[0].name, "IV (MAY 2027)");
    assert_eq!(cached.selected.as_deref(), Some("AP2"));
}
