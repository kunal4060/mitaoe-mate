//! Cache file I/O for ERP pages: the caller-owned half of the
//! [`super::ingest`] seam, landed. Envelopes are read and atomically
//! written (temp + rename, synced, owner-only — the existing
//! [`FileSystem::write_atomic`] port, so production is [`RealFs`] and
//! tests are the deterministic in-memory mock with crash/`ENOSPC`
//! fault injection; no device needed) under a root of their own:
//!
//! ```text
//! <data_dir>/erp-pages/real/<session>/<semester>/<cache_file>   term-scoped
//! <data_dir>/erp-pages/real/<cache_file>                        global
//! <data_dir>/erp-pages/real/<session>/<semester>/<stem>/<arg>.json  popups
//! <data_dir>/erp-pages/demo/…                                   demo mirror
//! ```
//!
//! The spec's `cache_path` (`pages/…`) supplies everything below the
//! namespace root; the `pages/` prefix is deliberately not reused as
//! the on-disk root, because that tree is the legacy ERP cache
//! (`pages/<semester-id>/<page>.json`): sharing it would make ERP
//! teardown indistinguishable from legacy teardown, let a legacy
//! semester folder collide with an ERP session folder, and route ERP
//! files through the legacy demo-preview RAM overlay. A separate root
//! keeps sign-out teardown exact (delete `erp-pages/`, verify it is
//! gone, legacy untouched) and demo/real separation structural: the
//! two namespaces are different directories, so a demo write cannot
//! overwrite a real envelope even if a caller mixes up pages.
//!
//! Rules enforced here, on top of [`super::decode_cache`]'s envelope
//! checks:
//!
//! - **Corrupt cache = absent.** Garbage bytes, truncation, non-UTF-8,
//!   an oversize file, or an envelope for another page/schema/term all
//!   read as `None` — nothing renderable to protect, refetch instead.
//!   A genuine I/O failure (permission, …) is an error, never absence:
//!   treating it as absent could let a suspect-empty first fetch
//!   overwrite a good cache that merely could not be read.
//! - **Generation monotonicity.** A write stamped with an older
//!   [`SyncGeneration`] than the envelope already stored is refused
//!   ([`CacheIoError::StaleGeneration`]) and changes nothing: a slow
//!   sweep finishing late must not roll the cache back over a newer
//!   sweep. Equal generation overwrites (same-sweep retry), newer
//!   overwrites, corrupt/absent never blocks.
//! - **Term-scoped paths only from the spec.** Paths are derived from
//!   `spec` + `query` here, never accepted as caller strings, so a
//!   term-scoped page without a term (or a popup without its arg) is
//!   refused before any file is touched, and no path can escape the
//!   namespace root.
//! - **Generation counter persists here.** The sweep's reserved/
//!   observed generation lives in `sweep-generation.json` inside
//!   each namespace root ([`ErpCache::generation_floor`] /
//!   [`ErpCache::reserve_generation`] /
//!   [`ErpCache::observe_generation`]), so a generation burned by a
//!   sweep that stored nothing, or stored under another term, is
//!   never reused; teardown deletes it with the cache it describes.
//! - **Teardown verifies itself.** [`ErpCache::teardown`] /
//!   [`ErpCache::teardown_all`] delete and then check the
//!   postcondition (the directory is gone); a directory that survives
//!   its delete is an error, not a silent leftover of the previous
//!   student's data.
//!
//! [`Core`] wrappers add identity enforcement: the real namespace is
//! only reachable signed in as a real student, the demo namespace
//! only as the persistent demo account, and neither during the
//! RAM-only demo preview (whose promise is zero disk writes; seeding
//! ERP demo envelopes into that RAM store is the FFI increment's job).
//! Sign-out / student-switch teardown is wired into
//! `Core::forget_held`, beside the legacy `pages/` removal. Crash
//! leftovers (`.tmp` orphans) under this root are already covered by
//! `Core::sweep_temporary`, which walks the whole data folder.
//!
//! Nothing here fetches or logs in: bodies arrive already fetched
//! (transport is Phase F), so the layer is fixture-testable end to
//! end. Fees stay read-only display; no payment field exists to store.
//!
//! Page accessors (22 Dec 2026): every bridge record now has the
//! fees/notices pair — `cached_*` reads this identity's envelope
//! (demo namespace only on the explicit demo account, real namespace
//! only for a real student, neither signed out or in RAM-only demo
//! preview) and `fetch_*` answers the demo account from its seeded
//! envelope while a real account refuses honestly
//! (`erp transport not wired yet: <page>`) until the session
//! transport lands. Mock/legacy-shaped data is never served to a
//! real account, and demo data never leaves the demo namespace.
//! Term-scoped pages take the caller's [`TermKey`] explicitly —
//! there is no stored current term yet (session discovery owns it),
//! and guessing one could serve another term's envelope; without a
//! term they read as absent. Global pages ignore the term.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tracing::warn;

use erp_proto::cache_guard::{PageStamp, SyncGeneration};
use erp_proto::pagespec::{
    ATTENDANCE, COURSE_REGISTERED, EXAM_SCHEDULE, FEES, HOLIDAYS, INTERNAL_MARKS, NOTICES,
    PLACEMENT, PROFILE, PageSpec, Query, RESULTS, TIMETABLE,
};
use erp_proto::term::TermKey;

use super::{
    BridgeError, ErpAttendance, ErpCacheEnvelope, ErpCourseRegistered, ErpExamSchedule, ErpFees,
    ErpHolidays, ErpInternalMarks, ErpNotices, ErpPlacements, ErpProfile, ErpResults, ErpTimetable,
    IngestOutcome, decode_cache, encode_cache, fees_record, ingest, notices_record,
};
use crate::store::fs::FileSystem;
use crate::{Core, traced, traced_sync};
use mmate_domain::policy::problem::CoreError;

/// ERP cache root under the data folder, sibling of the legacy
/// `pages/` tree (see module docs for why they never merge).
pub(crate) const ERP_CACHE_ROOT: &str = "erp-pages";

/// Read cap for one envelope, matching `Core::read`'s store cap: a
/// restored/tampered file far past this is corrupt (= absent), not an
/// unbounded allocation.
const MAX_ENVELOPE_BYTES: usize = 32 << 20;

/// The persisted sync-generation counter, one per namespace, inside
/// the namespace root so teardown deletes it with the cache it
/// describes (a reset counter can then never collide with a surviving
/// envelope) and demo/real stay structurally separate. The name is
/// reserved: `path_for` refuses a spec whose global `cache_file`
/// would land on it, so no page envelope can overwrite the counter
/// (or be overwritten by it).
pub(crate) const GENERATION_COUNTER_FILE: &str = "sweep-generation.json";

/// Read cap for the counter file: the whole document is ~40 bytes,
/// so anything past this is corrupt (= no counter), not a document
/// to allocate for.
const MAX_COUNTER_BYTES: usize = 1024;

/// The counter document: `{"version":1,"generation":<u64>}`. A
/// version this build does not know reads as no counter — the
/// snapshot-stamp floor still protects stored pages, and the next
/// reserve rewrites the file in this version.
#[derive(Serialize, Deserialize)]
struct GenerationCounter {
    version: u32,
    generation: u64,
}

/// Which student's cache a file belongs to. Structural separation:
/// distinct directories, so demo data can never overwrite real data
/// (or the reverse) whatever page/term a caller passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CacheNamespace {
    Real,
    Demo,
}

impl CacheNamespace {
    fn segment(self) -> &'static str {
        match self {
            CacheNamespace::Real => "real",
            CacheNamespace::Demo => "demo",
        }
    }
}

/// Why a cache I/O operation did not happen. Distinct from
/// [`BridgeError`] (envelope contents) and `ErpError` (fetch/parse):
/// these are filesystem, ordering and identity refusals.
#[derive(Debug)]
pub(crate) enum CacheIoError {
    /// The spec refused the query (term-scoped page without a term,
    /// missing popup arg, …) before any file was touched.
    Bridge(BridgeError),
    /// A filesystem operation failed. `page` is `None` for teardown
    /// and for the generation counter.
    Io {
        page: Option<&'static str>,
        error: io::Error,
    },
    /// The stored envelope is from a newer sync sweep than the write
    /// offered; the write was refused and the cache is untouched.
    StaleGeneration {
        page: &'static str,
        existing: SyncGeneration,
        offered: SyncGeneration,
    },
    /// The requested namespace does not match who is signed in
    /// (real cache as demo/signed-out, demo cache as a real student).
    WrongNamespace { requested: CacheNamespace },
    /// Demo preview is RAM-only: no ERP cache file is read or written
    /// on disk while it is active, so the real student's files stay
    /// exactly as they were.
    DemoPreviewRamOnly,
    /// Teardown deleted, but the directory is still there: the
    /// previous student's cache survived sign-out. Loud, never
    /// reported as success.
    TeardownIncomplete { path: PathBuf },
}

impl fmt::Display for CacheIoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CacheIoError::Bridge(error) => write!(f, "{error}"),
            CacheIoError::Io { page, error } => match page {
                Some(page) => write!(f, "erp cache {page}: {error}"),
                None => write!(f, "erp cache: {error}"),
            },
            CacheIoError::StaleGeneration {
                page,
                existing,
                offered,
            } => write!(
                f,
                "erp cache {page}: generation {} already stored, refusing older {}",
                existing.0, offered.0
            ),
            CacheIoError::WrongNamespace { requested } => {
                write!(f, "erp cache namespace {requested:?} is not signed in")
            }
            CacheIoError::DemoPreviewRamOnly => {
                write!(f, "erp cache is not touched on disk during demo preview")
            }
            CacheIoError::TeardownIncomplete { path } => {
                write!(
                    f,
                    "erp cache still present after teardown: {}",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for CacheIoError {}

impl From<BridgeError> for CacheIoError {
    fn from(error: BridgeError) -> Self {
        CacheIoError::Bridge(error)
    }
}

/// What a teardown removed. `files_removed` is `None` when the
/// pre-delete walk could not count (the delete and its postcondition
/// check still ran — counting must never block forgetting a student).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TeardownReport {
    pub(crate) files_removed: Option<usize>,
}

/// The ERP cache over one data folder, through the filesystem port.
/// Cheap to construct per call; serialisation of read-modify-write is
/// the caller's lock (`Core` uses `store::Locks::erp_cache`).
pub(crate) struct ErpCache<'a> {
    fs: &'a dyn FileSystem,
    data_dir: PathBuf,
}

impl<'a> ErpCache<'a> {
    pub(crate) fn new(fs: &'a dyn FileSystem, data_dir: PathBuf) -> Self {
        Self { fs, data_dir }
    }

    fn namespace_root(&self, namespace: CacheNamespace) -> PathBuf {
        self.data_dir.join(ERP_CACHE_ROOT).join(namespace.segment())
    }

    /// The exact file for `spec` under `query` in `namespace`,
    /// derived from the spec — never from a caller-supplied string.
    pub(crate) fn path_for<T>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
    ) -> Result<PathBuf, CacheIoError> {
        let spec_path = spec.cache_path(query).map_err(BridgeError::Query)?;
        // The spec's path is `pages/…`; everything below `pages/` is
        // the term/arg/file layout, re-rooted under the namespace.
        // Segments are re-validated even though the spec escapes them:
        // this is the last point before a path reaches the disk, and
        // a future spec change must not be able to aim a write (or a
        // teardown-adjacent read) outside the namespace root.
        let below = spec_path.strip_prefix("pages/").filter(|below| {
            // The generation counter shares the namespace root with
            // global pages; a spec landing exactly on its reserved
            // name would let an envelope and the counter overwrite
            // each other, so it fails closed here.
            *below != GENERATION_COUNTER_FILE
                && !below.is_empty()
                && below.split('/').all(|segment| {
                    !segment.is_empty()
                        && segment != "."
                        && segment != ".."
                        && !segment.chars().any(|ch| ch.is_control() || ch == '\\')
                })
        });
        let Some(below) = below else {
            return Err(CacheIoError::Io {
                page: Some(spec.name),
                error: io::Error::new(
                    io::ErrorKind::InvalidData,
                    "spec cache path is not a plain pages/ path",
                ),
            });
        };
        let mut path = self.namespace_root(namespace);
        for segment in below.split('/') {
            path.push(segment);
        }
        Ok(path)
    }

    /// Raw stored JSON at `path`: `None` when absent or unreadable as
    /// an envelope candidate (oversize, non-UTF-8 — corrupt = absent),
    /// `Err` only for a genuine I/O failure.
    fn read_raw(&self, page: &'static str, path: &Path) -> Result<Option<String>, CacheIoError> {
        match self.fs.read_capped_with_stamp(path, MAX_ENVELOPE_BYTES) {
            Ok((bytes, _stamp)) => Ok(String::from_utf8(bytes).ok()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            // The port's oversize refusal: corrupt, therefore absent.
            Err(error) if error.kind() == io::ErrorKind::InvalidData => Ok(None),
            Err(error) => Err(CacheIoError::Io {
                page: Some(page),
                error,
            }),
        }
    }

    /// The stored envelope for `spec`, or `None` when absent/corrupt
    /// (see module docs). The stamp rides along so the sync sweep can
    /// judge freshness and generation coherence without re-reading.
    pub(crate) fn read<T: DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
    ) -> Result<Option<ErpCacheEnvelope<T>>, CacheIoError> {
        let path = self.path_for(namespace, spec, query)?;
        let Some(json) = self.read_raw(spec.name, &path)? else {
            return Ok(None);
        };
        Ok(decode_cache(spec, query.term, &json).ok())
    }

    /// Refuses a write whose generation is older than the stored
    /// envelope's. A corrupt/absent existing envelope never blocks:
    /// it holds nothing worth protecting from a fresh write.
    fn refuse_stale<T: DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        offered: SyncGeneration,
    ) -> Result<(), CacheIoError> {
        if let Some(existing) = self.read(namespace, spec, query)?
            && existing.stamp.generation > offered
        {
            return Err(CacheIoError::StaleGeneration {
                page: spec.name,
                existing: existing.stamp.generation,
                offered,
            });
        }
        Ok(())
    }

    /// Atomically writes `json` at `path`, creating parent folders.
    /// Temp + rename + sync is the port's `write_atomic`: a crash or
    /// `ENOSPC` mid-write leaves the previous envelope whole.
    fn write_json(
        &self,
        page: Option<&'static str>,
        path: &Path,
        json: &str,
    ) -> Result<(), CacheIoError> {
        let io_err = |error: io::Error| CacheIoError::Io { page, error };
        if let Some(parent) = path.parent() {
            self.fs.create_dir_all(parent).map_err(io_err)?;
        }
        self.fs.write_atomic(path, json.as_bytes()).map_err(io_err)
    }

    /// Stores `payload` as `spec`'s stamped envelope, generation
    /// guard applied. Returns the stamp written.
    pub(crate) fn store<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        generation: SyncGeneration,
        fetched_at_unix: u64,
        payload: &T,
    ) -> Result<PageStamp, CacheIoError> {
        let path = self.path_for(namespace, spec, query)?;
        self.refuse_stale(namespace, spec, query, generation)?;
        let json = encode_cache(spec, query.term, generation, fetched_at_unix, payload)?;
        self.write_json(Some(spec.name), &path, &json)?;
        Ok(PageStamp {
            term: query.term.cloned(),
            generation,
            fetched_at_unix,
            schema_version: spec.schema_version,
        })
    }

    /// The full seam for one fetched `body`: read the existing
    /// envelope, run [`ingest`]'s parse + cache guard, and atomically
    /// write only when the guard says store. `KeepExisting`/`Reject`
    /// touch no file. The generation guard runs first, so a stale
    /// sweep is refused before it can even parse over newer data.
    pub(crate) fn ingest_and_store<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        generation: SyncGeneration,
        fetched_at_unix: u64,
        body: &str,
    ) -> Result<IngestOutcome<T>, CacheIoError> {
        let path = self.path_for(namespace, spec, query)?;
        self.refuse_stale(namespace, spec, query, generation)?;
        let existing = self.read_raw(spec.name, &path)?;
        let outcome = ingest(
            spec,
            query,
            generation,
            fetched_at_unix,
            existing.as_deref(),
            body,
        )?;
        if let IngestOutcome::Store { json, .. } = &outcome {
            // Written at the path derived here, never at the outcome's
            // `cache_path` string: that string is the spec's logical
            // `pages/…` path, and trusting a string as a disk path is
            // how writes escape their root.
            self.write_json(Some(spec.name), &path, json)?;
        }
        Ok(outcome)
    }

    fn counter_path(&self, namespace: CacheNamespace) -> PathBuf {
        self.namespace_root(namespace).join(GENERATION_COUNTER_FILE)
    }

    /// Last reserved/observed generation in `namespace`; `None` when
    /// no counter file exists yet. Corrupt/oversize/non-UTF-8/
    /// wrong-version reads as `None` (the snapshot-stamp floor still
    /// protects stored pages, and the next reserve rewrites the
    /// file); a genuine I/O failure is `Err`, never `None` — flattening
    /// it would re-derive a possibly already-used generation from
    /// stamps alone.
    pub(crate) fn generation_floor(
        &self,
        namespace: CacheNamespace,
    ) -> Result<Option<SyncGeneration>, CacheIoError> {
        let path = self.counter_path(namespace);
        let bytes = match self.fs.read_capped_with_stamp(&path, MAX_COUNTER_BYTES) {
            Ok((bytes, _stamp)) => bytes,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) =>
            {
                return Ok(None);
            }
            Err(error) => return Err(CacheIoError::Io { page: None, error }),
        };
        let counter: Option<GenerationCounter> = serde_json::from_slice(&bytes).ok();
        Ok(counter
            .filter(|counter| counter.version == 1)
            .map(|counter| SyncGeneration(counter.generation)))
    }

    fn write_counter(
        &self,
        namespace: CacheNamespace,
        generation: SyncGeneration,
    ) -> Result<(), CacheIoError> {
        let counter = GenerationCounter {
            version: 1,
            generation: generation.0,
        };
        let json = serde_json::to_string(&counter).map_err(|error| CacheIoError::Io {
            page: None,
            error: io::Error::new(io::ErrorKind::InvalidData, error),
        })?;
        self.write_json(None, &self.counter_path(namespace), &json)
    }

    /// Atomically persists and returns `max(counter, floor) + 1`
    /// (never 0, and never a reused `u64::MAX`: at the ceiling the
    /// reserve fails closed instead of saturating back onto the
    /// generation already stored). The caller holds the `erp_cache`
    /// lock across the read-modify-write, as for every cache op, and
    /// reserves before fetching anything: a crash after reserving
    /// wastes a number, which is harmless — gaps are fine, reuse is
    /// not. A write failure is `Err` and reserves nothing, so the
    /// caller fails closed instead of fetching under a generation
    /// that may already have been used.
    pub(crate) fn reserve_generation(
        &self,
        namespace: CacheNamespace,
        floor: SyncGeneration,
    ) -> Result<SyncGeneration, CacheIoError> {
        let current = self
            .generation_floor(namespace)?
            .map_or(0, |generation| generation.0);
        let Some(next) = current.max(floor.0).checked_add(1) else {
            return Err(CacheIoError::Io {
                page: None,
                error: io::Error::new(
                    io::ErrorKind::InvalidData,
                    "erp cache generation counter exhausted",
                ),
            });
        };
        let next = SyncGeneration(next.max(1));
        self.write_counter(namespace, next)?;
        Ok(next)
    }

    /// Persists `max(counter, generation)` for a caller-supplied
    /// generation; never lowers the counter, so later derived
    /// generations stay ahead of it. Caller holds the `erp_cache`
    /// lock, as for [`Self::reserve_generation`].
    pub(crate) fn observe_generation(
        &self,
        namespace: CacheNamespace,
        generation: SyncGeneration,
    ) -> Result<(), CacheIoError> {
        let current = self.generation_floor(namespace)?;
        if current.is_some_and(|counter| counter >= generation) {
            return Ok(());
        }
        self.write_counter(namespace, generation)
    }

    /// Counts files under `dir` recursively; `None` when the walk
    /// fails for a reason other than absence. Iterative: a tampered
    /// tree nested thousands deep must not overflow the stack on
    /// sign-out teardown, of all paths.
    fn count_files(&self, dir: &Path) -> Option<usize> {
        let mut total = 0_usize;
        let mut stack = vec![dir.to_path_buf()];
        while let Some(folder) = stack.pop() {
            let entries = match self.fs.list_dir(&folder) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(_) => return None,
            };
            for entry in entries {
                if entry.is_dir {
                    stack.push(folder.join(&entry.name));
                } else {
                    total += 1;
                }
            }
        }
        Some(total)
    }

    /// Deletes `dir` (absent is fine) and verifies the postcondition:
    /// it must not exist afterwards.
    fn delete_verified(&self, dir: &Path) -> Result<TeardownReport, CacheIoError> {
        let files_removed = self.count_files(dir);
        match self.fs.remove_dir_all(dir) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                // The root itself may have been replaced by a plain
                // file or a symlink (tampered/restored data folder):
                // remove_dir_all refuses those, and reporting the
                // error alone would leave the previous student's
                // cache root in place at every sign-out. Removing
                // the file/link itself is the same teardown; the
                // postcondition check below still decides success.
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "the exists postcondition below reports any survivor"
                )]
                let _ = self.fs.remove_file(dir);
                if self.fs.exists(dir) {
                    return Err(CacheIoError::Io { page: None, error });
                }
                return Ok(TeardownReport { files_removed });
            }
        }
        if self.fs.exists(dir) {
            return Err(CacheIoError::TeardownIncomplete {
                path: dir.to_path_buf(),
            });
        }
        Ok(TeardownReport { files_removed })
    }

    /// Sign-out teardown for one namespace: every ERP cache file in
    /// it (all terms, global pages, popups, temp leftovers) deleted,
    /// postcondition verified. The other namespace and the legacy
    /// `pages/` tree are untouched.
    #[allow(
        dead_code,
        reason = "sweep-facing; driven when Phase F transport lands, tests cover it"
    )]
    pub(crate) fn teardown(
        &self,
        namespace: CacheNamespace,
    ) -> Result<TeardownReport, CacheIoError> {
        self.delete_verified(&self.namespace_root(namespace))
    }

    /// Sign-out teardown for the whole ERP cache, both namespaces:
    /// the `erp-pages/` root itself is deleted and verified gone.
    /// Demo envelopes are fictional, but they leave with the student
    /// too — nothing ERP-shaped outlives a sign-out.
    pub(crate) fn teardown_all(&self) -> Result<TeardownReport, CacheIoError> {
        self.delete_verified(&self.data_dir.join(ERP_CACHE_ROOT))
    }
}

/// Age of a stamp at `now_unix`, saturating: a stamp from the future
/// (clock moved backwards) is age 0, never a huge wrapped age that
/// would mark fresh data ancient.
#[allow(
    dead_code,
    reason = "sweep-facing; driven when Phase F transport lands, tests cover it"
)]
pub(crate) fn stamp_age_secs(stamp: &PageStamp, now_unix: u64) -> u64 {
    now_unix.saturating_sub(stamp.fetched_at_unix)
}

/// Whether `stamp` is still inside `spec`'s freshness TTL at
/// `now_unix`. A hint for the sync sweep, not a correctness bound:
/// stale cache still renders, it just also refetches. A stamp from
/// the future is never fresh: `stamp_age_secs` saturates its age to
/// 0, so without this check a clock moved backwards would keep the
/// page "fresh" until real time caught up with the stamp — the
/// sweep's own future-dated rule, applied here too.
#[allow(
    dead_code,
    reason = "sweep-facing; driven when Phase F transport lands, tests cover it"
)]
pub(crate) fn is_fresh<T>(spec: &PageSpec<T>, stamp: &PageStamp, now_unix: u64) -> bool {
    stamp.fetched_at_unix <= now_unix && stamp_age_secs(stamp, now_unix) < spec.freshness_ttl_secs
}

/// The honest fetch refusal until the Phase F session transport
/// lands: named by page, never mock data, never a silent re-login.
fn transport_pending(page: &'static str) -> CoreError {
    CoreError::Other {
        reason: format!("erp transport not wired yet: {page}"),
    }
}

impl Core {
    /// This core's ERP cache over its data folder and filesystem port.
    pub(crate) fn erp_cache(&self) -> ErpCache<'_> {
        ErpCache::new(&*self.shared.fs, self.dir.clone())
    }

    /// Identity gate for the ERP namespaces: real only signed in as a
    /// real student, demo only as the persistent demo account, and
    /// neither during the RAM-only demo preview. Checked before the
    /// cache lock is taken (the slot/preview locks are dropped first).
    pub(crate) fn erp_namespace_allowed(
        &self,
        namespace: CacheNamespace,
    ) -> Result<(), CacheIoError> {
        if self.is_demo_preview() {
            return Err(CacheIoError::DemoPreviewRamOnly);
        }
        let allowed = match namespace {
            CacheNamespace::Real => self.student().is_some() && !self.is_demo(),
            CacheNamespace::Demo => self.is_demo(),
        };
        if allowed {
            Ok(())
        } else {
            Err(CacheIoError::WrongNamespace {
                requested: namespace,
            })
        }
    }

    /// The identity gate plus the account epoch captured *before*
    /// it: the caller verifies the epoch again under the
    /// `erp_cache` lock ([`Self::erp_epoch_still`]), so an identity
    /// transition that lands while the caller waits for the lock
    /// (sign-out teardown deleting the cache, a student switch, demo
    /// preview entry) cannot be followed by this operation reading
    /// or resurrecting the previous student's cache under the new
    /// identity — the namespace class alone cannot tell two real
    /// students apart. Capturing before the gate means a transition
    /// between capture and gate also fails closed.
    pub(crate) fn erp_gate_epoch(&self, namespace: CacheNamespace) -> Result<u64, CacheIoError> {
        let epoch = self.shared.account_epoch.load(Ordering::Acquire);
        self.erp_namespace_allowed(namespace)?;
        Ok(epoch)
    }

    /// Fails closed when the account epoch moved since
    /// [`Self::erp_gate_epoch`] captured it. A same-student
    /// Locked→In restore also bumps the epoch, so a racing
    /// operation can be refused spuriously; the caller retries,
    /// which is the safe side. No slot/preview lock is taken here,
    /// so this is safe under the `erp_cache` lock.
    pub(crate) fn erp_epoch_still(
        &self,
        namespace: CacheNamespace,
        epoch: u64,
    ) -> Result<(), CacheIoError> {
        if self.shared.account_epoch.load(Ordering::Acquire) == epoch {
            Ok(())
        } else {
            Err(CacheIoError::WrongNamespace {
                requested: namespace,
            })
        }
    }

    /// Reads `spec`'s cached envelope (absent/corrupt = `None`),
    /// identity-gated and serialised with writes/teardown.
    pub(crate) fn erp_cache_read<T: DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
    ) -> Result<Option<ErpCacheEnvelope<T>>, CacheIoError> {
        let epoch = self.erp_gate_epoch(namespace)?;
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.erp_epoch_still(namespace, epoch)?;
        self.erp_cache().read(namespace, spec, query)
    }

    /// Ingests one fetched `body` for `spec` and stores it when the
    /// cache guard allows, identity-gated and serialised. The fetch
    /// itself is the caller's (Phase F transport); no network here.
    #[allow(
        dead_code,
        reason = "sweep-facing; driven when Phase F transport lands, tests cover it"
    )]
    pub(crate) fn erp_cache_ingest<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        generation: SyncGeneration,
        fetched_at_unix: u64,
        body: &str,
    ) -> Result<IngestOutcome<T>, CacheIoError> {
        let epoch = self.erp_gate_epoch(namespace)?;
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.erp_epoch_still(namespace, epoch)?;
        self.erp_cache()
            .ingest_and_store(namespace, spec, query, generation, fetched_at_unix, body)
    }

    /// Stores an already-parsed `payload` as `spec`'s envelope,
    /// identity-gated and serialised like [`Self::erp_cache_ingest`].
    /// The demo sign-in seeds its fictional fees/notices through here
    /// so the demo exercises the same envelope read path as a real
    /// account; a fetched body still goes through ingest, never this.
    pub(crate) fn erp_cache_store<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        generation: SyncGeneration,
        fetched_at_unix: u64,
        payload: &T,
    ) -> Result<PageStamp, CacheIoError> {
        let epoch = self.erp_gate_epoch(namespace)?;
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.erp_epoch_still(namespace, epoch)?;
        self.erp_cache()
            .store(namespace, spec, query, generation, fetched_at_unix, payload)
    }

    /// Reserves the next sync generation in `namespace`,
    /// identity-gated and serialised like the other cache ops.
    pub(crate) fn erp_cache_reserve_generation(
        &self,
        namespace: CacheNamespace,
    ) -> Result<SyncGeneration, CacheIoError> {
        let epoch = self.erp_gate_epoch(namespace)?;
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.erp_epoch_still(namespace, epoch)?;
        self.erp_cache()
            .reserve_generation(namespace, SyncGeneration(0))
    }

    /// The ERP cache namespace this identity may read, if any: the
    /// persistent demo account reads the demo mirror, a real student
    /// the real cache, and the RAM-only demo preview (zero disk
    /// writes) and a signed-out core read neither.
    fn erp_namespace(&self) -> Option<CacheNamespace> {
        if self.is_demo_preview() {
            None
        } else if self.is_demo() {
            Some(CacheNamespace::Demo)
        } else if self.student().is_some() {
            Some(CacheNamespace::Real)
        } else {
            None
        }
    }

    /// One bridge record from this identity's cache envelope, if one
    /// is stored: namespace from who is signed in (demo mirror only
    /// on the explicit demo account, real cache only for a real
    /// student, neither signed out or in RAM-only demo preview),
    /// envelope stamp as the record's provenance. A term-scoped spec
    /// without a term reads as absent — never another term's
    /// envelope, never a guessed term; a global spec ignores `term`.
    fn read_erp_record<T, R>(
        &self,
        spec: &PageSpec<T>,
        term: Option<&TermKey>,
        convert: impl Fn(&T) -> R,
        set_stamp: impl Fn(&mut R, u64),
    ) -> Option<R>
    where
        T: DeserializeOwned,
    {
        let namespace = self.erp_namespace()?;
        let query = if spec.term_scoped {
            Query::for_term(term?)
        } else {
            Query::NONE
        };
        let envelope = self
            .erp_cache_read(namespace, spec, &query)
            .ok()
            .flatten()?;
        let mut record = convert(&envelope.payload);
        // The envelope stamp is the provenance; the payload's own
        // fetched_at is whatever the parser was handed.
        set_stamp(&mut record, envelope.stamp.fetched_at_unix);
        Some(record)
    }

    /// Fetch for one bridge page. There is no ERP session transport
    /// yet (real login is hard-disabled until Phase F verifies the
    /// MasterSoft dance), so a real account's fetch refuses honestly
    /// instead of serving mock or legacy-shaped data; the cached
    /// envelope still renders. The demo account has no ERP to fetch
    /// from: its seeded demo-namespace envelope is the fetch, and
    /// unseeded it is unavailable — demo data is never invented
    /// here and never crosses into the real namespace.
    async fn fetch_erp_record<R>(
        &self,
        flow: String,
        trace: &'static str,
        page: &'static str,
        cached: impl FnOnce(String) -> Option<R>,
    ) -> Result<R, CoreError> {
        traced(trace, &flow, async {
            if self.is_demo() {
                return cached(flow.clone()).ok_or_else(crate::demo::unavailable);
            }
            Err(transport_pending(page))
        })
        .await
    }
}

/// The `cached_*`/`fetch_*` pair for one bridge page, on the
/// fees/notices pattern (see [`Core::read_erp_record`] /
/// [`Core::fetch_erp_record`]). `global` pages take no term;
/// `term` pages take the caller's [`TermKey`] explicitly.
macro_rules! erp_accessors {
    ($doc:literal, $cached:ident, $fetch:ident, $record:ty, $spec:expr, $convert:expr, global) => {
        impl Core {
            #[doc = $doc]
            pub fn $cached(&self, flow: String) -> Option<$record> {
                traced_sync(stringify!($cached), &flow, || {
                    Ok(
                        self.read_erp_record(&$spec, None, $convert, |record, stamp| {
                            record.fetched_at_unix = stamp;
                        }),
                    )
                })
                .ok()
                .flatten()
            }

            #[doc = concat!("Fetch for the page watch; see [`Core::", stringify!($cached), "`].")]
            pub async fn $fetch(&self, flow: String) -> Result<$record, CoreError> {
                self.fetch_erp_record(flow, stringify!($fetch), $spec.name, |flow| {
                    self.$cached(flow)
                })
                .await
            }
        }
    };
    // Global page, uniform term-taking signature (term ignored):
    // the watch dispatch passes a term to every bridge page alike.
    ($doc:literal, $cached:ident, $fetch:ident, $record:ty, $spec:expr, $convert:expr, global_term) => {
        impl Core {
            #[doc = $doc]
            pub fn $cached(&self, flow: String, _term: Option<&TermKey>) -> Option<$record> {
                traced_sync(stringify!($cached), &flow, || {
                    Ok(
                        self.read_erp_record(&$spec, None, $convert, |record, stamp| {
                            record.fetched_at_unix = stamp;
                        }),
                    )
                })
                .ok()
                .flatten()
            }

            #[doc = concat!("Fetch for the page watch; see [`Core::", stringify!($cached), "`].")]
            pub async fn $fetch(
                &self,
                flow: String,
                term: Option<&TermKey>,
            ) -> Result<$record, CoreError> {
                self.fetch_erp_record(flow, stringify!($fetch), $spec.name, |flow| {
                    self.$cached(flow, term)
                })
                .await
            }
        }
    };
    ($doc:literal, $cached:ident, $fetch:ident, $record:ty, $spec:expr, $convert:expr, term) => {
        impl Core {
            #[doc = $doc]
            pub fn $cached(&self, flow: String, term: Option<&TermKey>) -> Option<$record> {
                traced_sync(stringify!($cached), &flow, || {
                    Ok(
                        self.read_erp_record(&$spec, term, $convert, |record, stamp| {
                            record.fetched_at_unix = stamp;
                        }),
                    )
                })
                .ok()
                .flatten()
            }

            #[doc = concat!("Fetch for the page watch; see [`Core::", stringify!($cached), "`].")]
            pub async fn $fetch(
                &self,
                flow: String,
                term: Option<&TermKey>,
            ) -> Result<$record, CoreError> {
                self.fetch_erp_record(flow, stringify!($fetch), $spec.name, |flow| {
                    self.$cached(flow, term)
                })
                .await
            }
        }
    };
}

erp_accessors!(
    "The saved fees record from the bridge cache envelope, if one is stored for this identity. Fees are read-only display: the record carries no pay/gateway/hand-off field, ever.",
    cached_fees,
    fetch_fees,
    ErpFees,
    FEES,
    fees_record,
    global
);
erp_accessors!(
    "The saved notices record from the bridge cache envelope, if one is stored for this identity.",
    cached_notices,
    fetch_notices,
    ErpNotices,
    NOTICES,
    notices_record,
    global
);
erp_accessors!(
    "The saved attendance record for `term` from the bridge cache envelope, if one is stored for this identity. ERP-printed percents stay apart from computed ones (see `ErpAttendanceCourse`).",
    cached_erp_attendance,
    fetch_erp_attendance,
    ErpAttendance,
    ATTENDANCE,
    |payload| ErpAttendance::from(payload),
    term
);
erp_accessors!(
    "The saved internal-marks record for `term` from the bridge cache envelope, if one is stored for this identity.",
    cached_erp_internal_marks,
    fetch_erp_internal_marks,
    ErpInternalMarks,
    INTERNAL_MARKS,
    |payload| ErpInternalMarks::from(payload),
    term
);
erp_accessors!(
    "The saved results record for `term` from the bridge cache envelope, if one is stored for this identity. SGPA/CGPA are the ERP's printed figures, never recomputed.",
    cached_erp_results,
    fetch_erp_results,
    ErpResults,
    RESULTS,
    |payload| ErpResults::from(payload),
    term
);
erp_accessors!(
    "The saved exam-schedule record for `term` from the bridge cache envelope, if one is stored for this identity. No venue/seat is invented (seats live on the Admit Card page).",
    cached_erp_exam_schedule,
    fetch_erp_exam_schedule,
    ErpExamSchedule,
    EXAM_SCHEDULE,
    |payload| ErpExamSchedule::from(payload),
    term
);
erp_accessors!(
    "The saved holidays record from the bridge cache envelope, if one is stored for this identity.",
    cached_erp_holidays,
    fetch_erp_holidays,
    ErpHolidays,
    HOLIDAYS,
    |payload| ErpHolidays::from(payload),
    global_term
);
erp_accessors!(
    "The saved placements record from the bridge cache envelope, if one is stored for this identity. Salary stays verbatim text as printed.",
    cached_erp_placements,
    fetch_erp_placements,
    ErpPlacements,
    PLACEMENT,
    |payload| ErpPlacements::from(payload),
    global_term
);
erp_accessors!(
    "The saved course-registered record for `term` from the bridge cache envelope, if one is stored for this identity.",
    cached_erp_course_registered,
    fetch_erp_course_registered,
    ErpCourseRegistered,
    COURSE_REGISTERED,
    |payload| ErpCourseRegistered::from(payload),
    term
);
erp_accessors!(
    "The saved profile record from the bridge cache envelope, if one is stored for this identity. Redacted subset only: no email, phone, extra fields or credential (see `ErpProfile`).",
    cached_erp_profile,
    fetch_erp_profile,
    ErpProfile,
    PROFILE,
    |payload| ErpProfile::from(payload),
    global_term
);

impl Core {
    /// The saved timetable record for `term` from the bridge cache
    /// envelope, if one is stored for this identity. Slot course
    /// names the ERP did not print are filled at read time from the
    /// same identity's course-registered envelope for the same term
    /// (exact code match, ambiguous codes stay unnamed); the cached
    /// timetable itself is untouched, and an absent registered
    /// envelope leaves names absent, never guessed.
    pub fn cached_erp_timetable(
        &self,
        flow: String,
        term: Option<&TermKey>,
    ) -> Option<ErpTimetable> {
        traced_sync("cached_erp_timetable", &flow, || {
            Ok(self
                .read_erp_record(
                    &TIMETABLE,
                    term,
                    |payload| ErpTimetable::from(payload),
                    |record, stamp| record.fetched_at_unix = stamp,
                )
                .map(|mut timetable| {
                    if let Some(registered) = self.read_erp_record(
                        &COURSE_REGISTERED,
                        term,
                        |payload| ErpCourseRegistered::from(payload),
                        |record, stamp| record.fetched_at_unix = stamp,
                    ) {
                        timetable.fill_course_names(&registered);
                    }
                    timetable
                }))
        })
        .ok()
        .flatten()
    }

    /// Fetch for the page watch; see [`Core::cached_erp_timetable`].
    pub async fn fetch_erp_timetable(
        &self,
        flow: String,
        term: Option<&TermKey>,
    ) -> Result<ErpTimetable, CoreError> {
        self.fetch_erp_record(flow, "fetch_erp_timetable", TIMETABLE.name, |flow| {
            self.cached_erp_timetable(flow, term)
        })
        .await
    }

    /// Sign-out / student-switch teardown of the whole ERP cache
    /// (both namespaces), postcondition-verified inside. Best-effort
    /// like the legacy pages removal beside it — sign-out must finish
    /// — but a failure is logged loud, never swallowed as success.
    /// Never during demo preview: its promise is that the real
    /// student's disk files stay untouched.
    pub(crate) fn erp_cache_teardown(&self) {
        if self.is_demo_preview() {
            return;
        }
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Re-checked under the lock: demo preview entered while this
        // teardown waited for the lock must not have the real
        // student's disk files deleted under it. The preview mutex
        // is a leaf (never held across an `erp_cache` acquisition),
        // so taking it here cannot deadlock.
        if self.is_demo_preview() {
            return;
        }
        if let Err(error) = self.erp_cache().teardown_all() {
            warn!(%error, "erp cache not removed on sign-out");
        }
    }
}

#[cfg(test)]
mod tests;
