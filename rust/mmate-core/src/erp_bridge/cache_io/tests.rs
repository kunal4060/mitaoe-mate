//! Cache I/O tests over the in-memory filesystem mock: atomic write,
//! corrupt = absent, generation guard, demo/real separation and
//! sign-out teardown, with crash/`ENOSPC` fault injection and no
//! device, session or network anywhere.

use std::path::PathBuf;
use std::sync::Arc;

use erp_proto::pagespec::{ATTENDANCE, ATTENDANCE_HISTORY, FEES, NOTICES};
use erp_proto::term::TermKey;

use super::*;
use crate::erp_bridge::IngestOutcome;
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
fn term_scoped_page_without_term_is_refused_before_any_file() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let payload = attendance_payload();

    let stored = cache.store(
        CacheNamespace::Real,
        &ATTENDANCE,
        &Query::NONE,
        SyncGeneration(1),
        FETCHED_AT,
        &payload,
    );
    assert!(matches!(
        stored,
        Err(CacheIoError::Bridge(BridgeError::Query(_)))
    ));
    let read = cache.read(CacheNamespace::Real, &ATTENDANCE, &Query::NONE);
    assert!(matches!(
        read,
        Err(CacheIoError::Bridge(BridgeError::Query(_)))
    ));
    // Refused before touching disk: no ERP root was created.
    assert_eq!(
        cache.teardown_all().unwrap(),
        TeardownReport {
            files_removed: Some(0)
        }
    );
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
    // Another term's envelope is never served, and no term at all
    // reads absent rather than guessing the current one.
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

    // Fetch refuses by spec name for every page, and the refusal
    // must not have cleared any envelope.
    macro_rules! fetch_refuses {
        ($fetch:ident, $term:expr, $page:literal) => {
            assert_eq!(
                block_on(core.$fetch("f".into(), $term)).unwrap_err(),
                CoreError::Other {
                    reason: format!("erp transport not wired yet: {}", $page),
                }
            );
        };
    }
    fetch_refuses!(fetch_erp_attendance, Some(&term), "attendance");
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
            reason: "erp transport not wired yet: holidays".into(),
        }
    );
}
