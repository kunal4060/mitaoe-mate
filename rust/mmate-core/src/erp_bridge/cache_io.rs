//! Cache file I/O for ERP pages: the caller-owned half of the
//! [`super::ingest`] seam, landed. Envelopes are read and atomically
//! written (temp + rename, synced, owner-only — the existing
//! [`FileSystem::write_atomic`] port, so production is [`RealFs`] and
//! tests are the deterministic in-memory mock with crash/`ENOSPC`
//! fault injection; no device needed) under a root of their own:
//!
//! ```text
//! <data_dir>/erp-pages/real/<session>/<semester>/<cache_file>   term-scoped
//! <data_dir>/erp-pages/real/~current/<cache_file>               termless
//! <data_dir>/erp-pages/real/<cache_file>                        global
//! <data_dir>/erp-pages/real/<session>/<semester>/<stem>/<arg>.json  popups
//! <data_dir>/erp-pages/real/~current/<stem>/<arg>.json          termless popup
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
//!   popup without its arg is refused before any file is touched,
//!   and no path can escape the namespace root. A term-scoped page
//!   without a term is not refused: the term is a cache-filing label
//!   only (never sent to the ERP), so it files under the reserved
//!   `~current` bucket (`erp_proto::pagespec::TERMLESS_CACHE_BUCKET`,
//!   stamp term `None`) until discovery proves a label.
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
//! (the session client fetches), so the layer is fixture-testable end to
//! end. Fees stay read-only display; no payment field exists to store.
//!
//! Page accessors: every bridge record has the fees/notices pair —
//! `cached_*` reads this identity's envelope (demo namespace only
//! on the explicit demo account, real namespace only for a real
//! student, neither signed out or in RAM-only demo preview) and
//! `fetch_*` answers the demo account from its seeded envelope
//! while a real account fetches through the signed-in session's
//! `erp-client` (`Session.erp.fetch_page`, manual-captcha login
//! only, never a credential replay), ingests the parsed payload
//! through the cache guard, and files it owner-stamped in the real
//! namespace. Mock/legacy-shaped data is never served to a real
//! account, and demo data never leaves the demo namespace.
//! Term-scoped pages take the caller's [`TermKey`] when one is
//! known; the semester never gates real data. Without one, a real
//! fetch uses the stored current term if there is one and otherwise
//! fetches termless (`Query::NONE`), filing under `~current` with a
//! `None` stamp — auth/network/parse failures still surface as
//! themselves. A cached read with a term falls back to the termless
//! envelope when that term has none (the term envelope wins when
//! present); a read without a term reads the termless bucket. Term
//! discovery from the ERP's own labels
//! ([`Core::discover_current_term_outcome`]) remains for the sweep
//! and semester surfaces, but no page fetch or read waits on it,
//! and a term is still never guessed. Global pages ignore the term.
//!
//! One exception: the attendance-history popup
//! (`cached_attendance_detail` / `fetch_attendance_detail`) reads
//! its term+course envelope through the converter below, but its
//! fetch still refuses honestly for a real account — the popup's
//! postback mechanics are unverified, so no live fetch is claimed
//! or attempted here. The demo bundle seeds no history envelope
//! today, so the demo account reads absent and its fetch is
//! unavailable: honest empty, never invented rows.
//!
//! Owner stamps (isolation audit, 23 Dec 2026): every envelope,
//! the stored current term, the persisted partial term evidence
//! and the change inbox carry a hash of the username they were
//! fetched for. A read by a different
//! student — or of an unstamped orphan a failed teardown left —
//! is absent, so the next account on this phone can never inherit
//! the previous student's real cache.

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
    ADMIT_CARD, ASSIGNMENTS, ATTENDANCE, ATTENDANCE_HISTORY, COURSE_REGISTERED, DASHBOARD,
    EXAM_REGISTRATION, EXAM_SCHEDULE, FEEDBACK, FEES, GRIEVANCE_HISTORY, HOLIDAYS, INTERNAL_MARKS,
    MENTOR, NOTICES, OD_RECORDS, PLACEMENT, PROFILE, PageSpec, Query, RESULTS, STUDENT_DETAIL,
    TIMETABLE,
};
use erp_proto::term::TermKey;
use erp_proto::types::{AttendanceHistoryData, AttendanceStatus};

use super::sweep::{diff_inbox, page_diffs_into_inbox};
use super::{
    BridgeError, ErpAcademicCalendar, ErpAdmitCard, ErpAssignments, ErpAttendance,
    ErpCacheEnvelope, ErpCourseRegistered, ErpDashboard, ErpExamRegistration, ErpExamSchedule,
    ErpFeedback, ErpFees, ErpGrievanceHistory, ErpHolidays, ErpInternalMarks, ErpMentor,
    ErpNotices, ErpOdRecords, ErpPlacements, ErpProfile, ErpResults, ErpStudentDetail,
    ErpTimetable, IngestOutcome, admit_card_record, assignments_record, attendance_record,
    course_registered_record, dashboard_record, decode_cache_owned, encode_cache_owned,
    exam_registration_record, exam_schedule_record, feedback_record, fees_record,
    fill_timetable_course_names, grievance_history_record, holidays_record, ingest_parsed,
    internal_marks_record, mentor_record, notices_record, od_records_record, placements_record,
    profile_record, results_record, student_detail_record, timetable_record,
};
use crate::store::fs::FileSystem;
use crate::{Core, traced, traced_sync};
use mmate_domain::erp_pages::{ErpAttendanceDetail, ErpAttendanceDetailEntry, ErpAttendanceStatus};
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

/// The stored current term, one per namespace, beside the generation
/// counter: which *(session, semester)* the term-scoped pages the
/// watch reads belong to. Written by whoever discovers the term
/// (today only demo seeding, from the bundle payload's own labels;
/// session discovery for a real account) — never derived by
/// parsing a legacy semester id, which could serve another term's
/// envelope. Reserved name, like the counter: no page envelope may
/// land on it. Teardown deletes it with the namespace root.
pub(crate) const CURRENT_TERM_FILE: &str = "current-term.json";

/// Persisted partial current-term evidence, one per namespace,
/// beside the current term: the one label (session xor semester)
/// discovery has proven so far, with the page slug that printed
/// it, so an interrupted/incomplete discovery resumes from that
/// label instead of re-proving it — and a later page printing the
/// other label completes the term. Only ever partial: a complete
/// pair is stored as the current term and this file cleared, and
/// a complete pair found here (hand-edited/corrupt) is not
/// trusted. Reserved name, like the counter. Teardown deletes it
/// with the namespace root.
pub(crate) const TERM_EVIDENCE_FILE: &str = "term-evidence.json";

/// The clean change inbox, one per namespace, beside the counter
/// and current term: the sweep's `InboxChange`s persisted by
/// [`super::inbox`]. Reserved name, like the counter: no page
/// envelope may land on it. Teardown deletes it with the namespace
/// root, so demo entries never reach a real student (or back).
pub(crate) const INBOX_FILE: &str = "change-inbox.json";

/// Read cap for the inbox file, matching `Core::read`'s store cap:
/// the inbox is trimmed under the app's history cap, so a file far
/// past this is corrupt (= empty), not an unbounded allocation.
const MAX_INBOX_BYTES: usize = 32 << 20;

/// Read cap for the current-term file: two short labels, ~80 bytes.
const MAX_CURRENT_TERM_BYTES: usize = 2048;

/// The current-term document:
/// `{"version":1,"session":…,"semester":…,"owner":…}`. Labels go
/// through [`TermKey::new`] on read, so a corrupt or hand-edited
/// file reads as no stored term, never a smuggled path; an owner
/// stamp for another student (or none) reads the same way.
#[derive(Serialize, Deserialize)]
struct CurrentTerm {
    version: u32,
    session: String,
    semester: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
}

/// The partial-evidence document:
/// `{"version":1,"session":{"label":…,"page":…},"owner":…}` with
/// exactly one of `session`/`semester` present. Labels validate
/// through [`TermKey::new`] on read and the owner stamp must
/// match the reader, so a corrupt or another student's file
/// reads as no evidence.
#[derive(Serialize, Deserialize)]
struct StoredTermEvidence {
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    session: Option<StoredEvidenceLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    semester: Option<StoredEvidenceLabel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct StoredEvidenceLabel {
    label: String,
    page: String,
}

/// Read cap for the partial-evidence file: two short labels.
const MAX_TERM_EVIDENCE_BYTES: usize = 2048;

/// The owner stamp for `username`: a domain-separated SHA-256 of
/// the normalised username. It identifies whose cache an envelope
/// is without storing the username in every file, and it is not a
/// credential — knowing it grants nothing.
pub(crate) fn owner_stamp(username: &str) -> String {
    mmate_shared::tokens::hash(&format!(
        "mmate-erp-owner-v1:{}",
        username.trim().to_ascii_uppercase()
    ))
}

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
    /// The spec refused the query (missing popup arg, …) before any
    /// file was touched. A term-scoped page without a term is not
    /// refused: it paths under the reserved `~current` bucket.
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
    /// Whose envelopes this handle reads/writes, as an
    /// [`owner_stamp`]. `None` is the owner-less store (tests and
    /// teardown): writes go unstamped and reads skip the check.
    /// Every `Core` path sets it from the signed-in student, so a
    /// production envelope is always stamped and a production read
    /// always verifies.
    owner: Option<String>,
}

impl<'a> ErpCache<'a> {
    pub(crate) fn new(fs: &'a dyn FileSystem, data_dir: PathBuf) -> Self {
        Self {
            fs,
            data_dir,
            owner: None,
        }
    }

    pub(crate) fn with_owner(mut self, owner: Option<String>) -> Self {
        self.owner = owner;
        self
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
                && *below != CURRENT_TERM_FILE
                && *below != TERM_EVIDENCE_FILE
                && *below != INBOX_FILE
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
        Ok(decode_cache_owned(spec, query.term, self.owner.as_deref(), &json).ok())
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
        let json = encode_cache_owned(
            spec,
            query.term,
            generation,
            fetched_at_unix,
            self.owner.as_deref(),
            payload,
        )?;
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
        self.ingest_outcome_and_store(
            namespace,
            spec,
            query,
            generation,
            fetched_at_unix,
            (spec.parse)(body, fetched_at_unix),
        )
    }

    /// [`Self::ingest_and_store`] for a payload the session client
    /// already parsed (`ErpClient::fetch_page` discards the HTML):
    /// the same guard, the same owner stamp, no re-parse.
    pub(crate) fn ingest_parsed_and_store<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        generation: SyncGeneration,
        fetched_at_unix: u64,
        payload: T,
    ) -> Result<IngestOutcome<T>, CacheIoError> {
        self.ingest_outcome_and_store(
            namespace,
            spec,
            query,
            generation,
            fetched_at_unix,
            Ok(payload),
        )
    }

    fn ingest_outcome_and_store<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        generation: SyncGeneration,
        fetched_at_unix: u64,
        outcome: Result<T, erp_proto::error::ErpError>,
    ) -> Result<IngestOutcome<T>, CacheIoError> {
        let path = self.path_for(namespace, spec, query)?;
        self.refuse_stale(namespace, spec, query, generation)?;
        let existing = self.read_raw(spec.name, &path)?;
        let outcome = ingest_parsed(
            spec,
            query,
            generation,
            fetched_at_unix,
            self.owner.as_deref(),
            existing.as_deref(),
            outcome,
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

    fn current_term_path(&self, namespace: CacheNamespace) -> PathBuf {
        self.namespace_root(namespace).join(CURRENT_TERM_FILE)
    }

    /// The stored current term in `namespace`; `None` when none was
    /// written or the file is corrupt/oversize/wrong-version (the
    /// watch then reads term-scoped pages termless under
    /// `~current` — honest, never a guessed term). A genuine I/O
    /// failure is `Err`.
    pub(crate) fn current_term(
        &self,
        namespace: CacheNamespace,
    ) -> Result<Option<TermKey>, CacheIoError> {
        let path = self.current_term_path(namespace);
        let bytes = match self
            .fs
            .read_capped_with_stamp(&path, MAX_CURRENT_TERM_BYTES)
        {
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
        let stored: Option<CurrentTerm> = serde_json::from_slice(&bytes).ok();
        Ok(stored
            .filter(|term| term.version == 1)
            // Another student's term (or an unstamped orphan) is no
            // term at all for this reader: term-scoped pages then
            // read termless until discovery proves this student's.
            .filter(|term| {
                self.owner
                    .as_deref()
                    .is_none_or(|owner| term.owner.as_deref() == Some(owner))
            })
            .and_then(|term| TermKey::new(term.session, term.semester).ok()))
    }

    /// Stores `term` as `namespace`'s current term (atomic write).
    /// Caller holds the `erp_cache` lock, as for the counter.
    pub(crate) fn write_current_term(
        &self,
        namespace: CacheNamespace,
        term: &TermKey,
    ) -> Result<(), CacheIoError> {
        let stored = CurrentTerm {
            version: 1,
            session: term.session().to_owned(),
            semester: term.semester().to_owned(),
            owner: self.owner.clone(),
        };
        let json = serde_json::to_string(&stored).map_err(|error| CacheIoError::Io {
            page: None,
            error: io::Error::new(io::ErrorKind::InvalidData, error),
        })?;
        self.write_json(None, &self.current_term_path(namespace), &json)
    }

    fn term_evidence_path(&self, namespace: CacheNamespace) -> PathBuf {
        self.namespace_root(namespace).join(TERM_EVIDENCE_FILE)
    }

    /// The persisted partial term evidence in `namespace`; `None`
    /// when none was written, the file is corrupt/oversize/
    /// wrong-version, it carries both labels or neither (only a
    /// partial pair is ever trusted from disk — completion needs
    /// a fresh page print), a label is unusable, or the owner
    /// stamp is another student's (or missing for a stamped
    /// reader). A genuine I/O failure is `Err`.
    fn term_evidence(
        &self,
        namespace: CacheNamespace,
    ) -> Result<Option<TermEvidence>, CacheIoError> {
        let path = self.term_evidence_path(namespace);
        let bytes = match self
            .fs
            .read_capped_with_stamp(&path, MAX_TERM_EVIDENCE_BYTES)
        {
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
        let stored: Option<StoredTermEvidence> = serde_json::from_slice(&bytes).ok();
        let Some(stored) = stored.filter(|evidence| evidence.version == 1) else {
            return Ok(None);
        };
        if self
            .owner
            .as_deref()
            .is_some_and(|owner| stored.owner.as_deref() != Some(owner))
        {
            return Ok(None);
        }
        // Exactly one label: both is a complete term that was
        // never stored as one (not trusted), neither is nothing.
        let label = |stored: Option<StoredEvidenceLabel>| {
            stored.and_then(|stored| {
                let label = stored.label.trim().to_string();
                TermKey::new(label.clone(), "semester").ok()?;
                Some(EvidenceLabel {
                    label,
                    page: evidence_page_slug(&stored.page),
                    persisted: true,
                })
            })
        };
        let evidence = TermEvidence {
            session: label(stored.session),
            semester: label(stored.semester),
        };
        Ok(evidence.is_partial().then_some(evidence))
    }

    /// Persists `evidence` when it is partial (exactly one label),
    /// owner-stamped; a complete or empty evidence clears the
    /// file instead — completion is the current term's to store.
    /// Caller holds the `erp_cache` lock, as for the counter.
    fn write_term_evidence(
        &self,
        namespace: CacheNamespace,
        evidence: &TermEvidence,
    ) -> Result<(), CacheIoError> {
        if !evidence.is_partial() {
            return self.clear_term_evidence(namespace);
        }
        let stored_label = |slot: &Option<EvidenceLabel>| {
            slot.as_ref().map(|slot| StoredEvidenceLabel {
                label: slot.label.clone(),
                page: slot.page.to_string(),
            })
        };
        let stored = StoredTermEvidence {
            version: 1,
            session: stored_label(&evidence.session),
            semester: stored_label(&evidence.semester),
            owner: self.owner.clone(),
        };
        let json = serde_json::to_string(&stored).map_err(|error| CacheIoError::Io {
            page: None,
            error: io::Error::new(io::ErrorKind::InvalidData, error),
        })?;
        self.write_json(None, &self.term_evidence_path(namespace), &json)
    }

    /// Removes the persisted partial evidence (absent is success).
    /// Caller holds the `erp_cache` lock.
    fn clear_term_evidence(&self, namespace: CacheNamespace) -> Result<(), CacheIoError> {
        match self.fs.remove_file(&self.term_evidence_path(namespace)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(CacheIoError::Io { page: None, error }),
        }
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

    fn inbox_path(&self, namespace: CacheNamespace) -> PathBuf {
        self.namespace_root(namespace).join(INBOX_FILE)
    }

    /// The inbox document's raw bytes in `namespace`: `None` when
    /// absent or corrupt-sized (corrupt = empty inbox, the next
    /// record rewrites it); a genuine I/O failure is `Err`, never
    /// flattened into absence that a rewrite would then cement.
    pub(crate) fn read_inbox(
        &self,
        namespace: CacheNamespace,
    ) -> Result<Option<Vec<u8>>, CacheIoError> {
        match self
            .fs
            .read_capped_with_stamp(&self.inbox_path(namespace), MAX_INBOX_BYTES)
        {
            Ok((bytes, _stamp)) => Ok(Some(bytes)),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) =>
            {
                Ok(None)
            }
            Err(error) => Err(CacheIoError::Io { page: None, error }),
        }
    }

    /// Atomically writes the inbox document in `namespace`. Caller
    /// holds the `erp_cache` lock, as for the counter.
    pub(crate) fn write_inbox(
        &self,
        namespace: CacheNamespace,
        json: &str,
    ) -> Result<(), CacheIoError> {
        self.write_json(None, &self.inbox_path(namespace), json)
    }

    /// The inbox file's size in `namespace`, for the app's storage
    /// cap; 0 when absent.
    pub(crate) fn inbox_bytes(&self, namespace: CacheNamespace) -> u64 {
        self.fs
            .stat(&self.inbox_path(namespace))
            .map_or(0, |meta| meta.len)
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

    /// Whether anything is stored in `namespace` at all. The
    /// account-switch path uses it when no saved username survives
    /// to compare against: an orphaned cache with no saved account
    /// is still another student's data and must be torn down, not
    /// inherited by whoever signs in next.
    pub(crate) fn namespace_exists(&self, namespace: CacheNamespace) -> bool {
        self.fs.exists(&self.namespace_root(namespace))
    }

    /// Sign-out teardown for one namespace: every ERP cache file in
    /// it (all terms, global pages, popups, temp leftovers) deleted,
    /// postcondition verified. The other namespace and the legacy
    /// `pages/` tree are untouched.
    #[allow(
        dead_code,
        reason = "sweep-facing helper; tests cover it, production paths inline it"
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
    reason = "sweep-facing helper; tests cover it, production paths inline it"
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
    reason = "sweep-facing helper; tests cover it, production paths inline it"
)]
pub(crate) fn is_fresh<T>(spec: &PageSpec<T>, stamp: &PageStamp, now_unix: u64) -> bool {
    stamp.fetched_at_unix <= now_unix && stamp_age_secs(stamp, now_unix) < spec.freshness_ttl_secs
}

/// The honest refusal for a page whose real route is not verified
/// yet (the attendance-history popup): named by page, never mock
/// data, never a silent re-login.
fn transport_pending(page: &'static str) -> CoreError {
    CoreError::Other {
        reason: format!("erp page not verified yet: {page}"),
    }
}

impl Core {
    /// This core's ERP cache over its data folder and filesystem
    /// port, owner-stamped for whoever is signed in (demo username
    /// on the demo account). Signed out there is no owner; the
    /// identity gate refuses reads/writes then anyway, and teardown
    /// does not consult the stamp.
    pub(crate) fn erp_cache(&self) -> ErpCache<'_> {
        ErpCache::new(&*self.shared.fs, self.dir.clone()).with_owner(self.erp_owner_stamp())
    }

    /// The signed-in student's owner stamp, if anyone is signed in.
    pub(crate) fn erp_owner_stamp(&self) -> Option<String> {
        self.student().map(|username| owner_stamp(&username))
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
    /// itself is the caller's (session client); no network here.
    #[allow(
        dead_code,
        reason = "sweep-facing helper; tests cover it, production paths inline it"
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
        self.erp_ingest_and_record_inbox(namespace, epoch, spec, query, |cache| {
            cache.ingest_and_store(namespace, spec, query, generation, fetched_at_unix, body)
        })
    }

    /// Ingests a payload the session client already parsed, bound
    /// to the account `epoch` captured before the fetch started:
    /// if the identity moved while ERP answered (sign-out, student
    /// switch, demo preview), the payload is dropped instead of
    /// being filed — owner-stamped — under the next student. This
    /// is the per-page fetch and term-discovery store: a stored
    /// attendance/notices payload is diffed against the envelope it
    /// replaced and its changes recorded in the inbox, exactly as
    /// a sweep store is (first fetch primes silently).
    #[expect(
        clippy::too_many_arguments,
        reason = "epoch-bound ingest needs namespace, epoch, spec, query, generation, stamp, payload"
    )]
    pub(crate) fn erp_cache_ingest_parsed_epoch<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        epoch: u64,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        generation: SyncGeneration,
        fetched_at_unix: u64,
        payload: T,
    ) -> Result<IngestOutcome<T>, CacheIoError> {
        self.erp_ingest_and_record_inbox(namespace, epoch, spec, query, |cache| {
            cache.ingest_parsed_and_store(
                namespace,
                spec,
                query,
                generation,
                fetched_at_unix,
                payload,
            )
        })
    }

    /// One ingest under the identity gate, the `erp_cache` lock and
    /// the epoch re-check, with the change-inbox diff the sweep
    /// does: for a page [`page_diffs_into_inbox`] names, the
    /// previous payload is read (owner-checked, so another
    /// student's or an unstamped orphan envelope reads absent and
    /// primes) *before* `store` replaces it, and only a `Store`
    /// outcome is diffed and recorded — kept/rejected payloads
    /// manufacture no inbox noise, and a first fetch primes
    /// silently. Recording happens inside the same lock as the
    /// envelope write, so teardown or a student switch cannot
    /// interleave between the two or inherit the changes; the
    /// unseen count is pushed to the shell after the lock drops.
    /// The sweep does not come through here (it stores through the
    /// cache dispatch and records its report), so nothing is
    /// recorded twice.
    fn erp_ingest_and_record_inbox<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        epoch: u64,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        store: impl FnOnce(&ErpCache<'_>) -> Result<IngestOutcome<T>, CacheIoError>,
    ) -> Result<IngestOutcome<T>, CacheIoError> {
        self.erp_namespace_allowed(namespace)?;
        let (outcome, unseen) = {
            let _lock = self
                .shared
                .locks
                .erp_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            self.erp_epoch_still(namespace, epoch)?;
            let cache = self.erp_cache();
            // A genuine read failure fails the ingest before
            // anything is stored over a cache that could not be
            // read, as the sweep's previous-payload read does.
            let previous = if page_diffs_into_inbox(spec.name) {
                cache
                    .read(namespace, spec, query)?
                    .and_then(|envelope| serde_json::to_value(envelope.payload).ok())
            } else {
                None
            };
            let outcome = store(&cache)?;
            let unseen = match &outcome {
                IngestOutcome::Store { payload, .. } if page_diffs_into_inbox(spec.name) => {
                    let changes = serde_json::to_value(payload)
                        .map(|new| diff_inbox(spec.name, previous.as_ref(), &new))
                        .unwrap_or_default();
                    if changes.is_empty() {
                        None
                    } else {
                        Some(self.record_inbox_changes_locked(namespace, changes).1)
                    }
                }
                _ => None,
            };
            (outcome, unseen)
        };
        if let Some(unseen) = unseen {
            self.push_inbox_unseen(unseen);
        }
        Ok(outcome)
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

    /// Stores `term` as `namespace`'s current term, identity-gated
    /// and serialised like the other cache ops. Demo seeding writes
    /// the bundle payload's own labels here; a real account's term
    /// is session discovery's to write — nothing derives
    /// it from a legacy semester id.
    pub(crate) fn erp_store_current_term(
        &self,
        namespace: CacheNamespace,
        term: &TermKey,
    ) -> Result<(), CacheIoError> {
        let epoch = self.erp_gate_epoch(namespace)?;
        self.erp_store_current_term_epoch(namespace, epoch, term)
    }

    /// [`Self::erp_store_current_term`] bound to an epoch captured
    /// before the discovery fetch, like
    /// [`Self::erp_cache_ingest_parsed_epoch`].
    pub(crate) fn erp_store_current_term_epoch(
        &self,
        namespace: CacheNamespace,
        epoch: u64,
        term: &TermKey,
    ) -> Result<(), CacheIoError> {
        self.erp_namespace_allowed(namespace)?;
        {
            let _lock = self
                .shared
                .locks
                .erp_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            self.erp_epoch_still(namespace, epoch)?;
            self.erp_cache().write_current_term(namespace, term)?;
        }
        // A real term just stored — by discovery behind a page
        // fetch or the sweep, not only by `fetch_semesters` —
        // reconciles the semester list, pick and shell state with
        // it, so no surface keeps a missing/stale list beside a
        // stored term. The demo namespace's seeded term never
        // touches the real list. Reconcile runs after the cache
        // lock drops (it takes the choice/phase locks) and only
        // while the identity epoch still holds.
        if namespace == CacheNamespace::Real && self.erp_epoch_still(namespace, epoch).is_ok() {
            let now = u64::try_from(self.shared.unix_now()).unwrap_or(0);
            self.reconcile_discovered_term(term, now);
        }
        Ok(())
    }

    /// The persisted partial term evidence for this identity,
    /// epoch-bound like the other cache ops; absence/corruption/
    /// another student's evidence is empty evidence, never an
    /// error discovery must surface.
    fn load_term_evidence(&self, epoch: u64) -> TermEvidence {
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.erp_epoch_still(CacheNamespace::Real, epoch).is_err() {
            return TermEvidence::default();
        }
        self.erp_cache()
            .term_evidence(CacheNamespace::Real)
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// Persists partial `evidence` (or clears it when complete/
    /// empty) owner-stamped, epoch-bound. Best-effort: a write
    /// failure logs by slug and discovery continues on the
    /// in-memory evidence — persistence must never fail a term
    /// the pages just proved.
    fn persist_term_evidence(&self, epoch: u64, evidence: &TermEvidence) {
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.erp_epoch_still(CacheNamespace::Real, epoch).is_err() {
            return;
        }
        if let Err(error) = self
            .erp_cache()
            .write_term_evidence(CacheNamespace::Real, evidence)
        {
            warn!(error = %error, "partial term evidence not persisted");
        }
    }

    /// This identity's stored current term, if one was written for
    /// its namespace (demo mirror only on the explicit demo
    /// account, real cache only for a real student, neither signed
    /// out or in RAM-only demo preview). `None` is honest absence
    /// of a label only: term-scoped rows then read/fetch termless
    /// under `~current`, never a guessed term.
    pub(crate) fn erp_current_term(&self) -> Option<TermKey> {
        let namespace = self.erp_namespace()?;
        let epoch = self.erp_gate_epoch(namespace).ok()?;
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.erp_epoch_still(namespace, epoch).ok()?;
        self.erp_cache().current_term(namespace).ok().flatten()
    }

    /// The ERP cache namespace this identity may read, if any: the
    /// persistent demo account reads the demo mirror, a real student
    /// the real cache, and the RAM-only demo preview (zero disk
    /// writes) and a signed-out core read neither.
    pub(crate) fn erp_namespace(&self) -> Option<CacheNamespace> {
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
    /// envelope stamp as the record's provenance. The term never
    /// gates the read: a term-scoped spec without a term reads the
    /// termless `~current` bucket, and with a term it falls back to
    /// that bucket when the term has no envelope (the term envelope
    /// wins when present); a global spec ignores `term`.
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
        let query = Query {
            term: if spec.term_scoped { term } else { None },
            args: &[],
            discovered_href: None,
        };
        self.read_erp_record_query(spec, &query, convert, set_stamp)
    }

    /// [`Self::read_erp_record`] with the caller's full query: the
    /// popup pages carry a declared arg (the course code) beside
    /// the term, and the envelope path keys on both. Same termless
    /// fallback: a term query whose envelope is absent retries the
    /// `~current` bucket with the same args; a genuine I/O failure
    /// is not absence and does not fall back.
    fn read_erp_record_query<T, R>(
        &self,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        convert: impl Fn(&T) -> R,
        set_stamp: impl Fn(&mut R, u64),
    ) -> Option<R>
    where
        T: DeserializeOwned,
    {
        let namespace = self.erp_namespace()?;
        let envelope = match self.erp_cache_read(namespace, spec, query) {
            Ok(Some(envelope)) => envelope,
            Ok(None) if spec.term_scoped && query.term.is_some() => {
                let termless = Query {
                    term: None,
                    args: query.args,
                    discovered_href: None,
                };
                self.erp_cache_read(namespace, spec, &termless)
                    .ok()
                    .flatten()?
            }
            _ => return None,
        };
        let mut record = convert(&envelope.payload);
        // The envelope stamp is the provenance; the payload's own
        // fetched_at is whatever the parser was handed.
        set_stamp(&mut record, envelope.stamp.fetched_at_unix);
        Some(record)
    }

    /// Fetch for one bridge page. The demo account has no ERP to
    /// fetch from: its seeded demo-namespace envelope is the fetch,
    /// and unseeded it is unavailable — demo data is never invented
    /// here and never crosses into the real namespace. A real
    /// account fetches through the signed-in session's ERP client
    /// (the manual-captcha login's client; an expired session
    /// answers that a manual sign-in is needed, never a replay),
    /// ingests the parsed payload through the cache guard under a
    /// freshly reserved generation, and returns the record the
    /// guard stored — or, when the guard keeps the existing cache
    /// (drift / empty over good), that cached record. Whoever
    /// logged in is whose data this is: the session slot, the
    /// account epoch and the envelope owner stamp all bind the
    /// fetch to that student, and an identity change mid-fetch
    /// drops the payload instead of filing it under the next one.
    /// A stored attendance/notices payload is diffed against the
    /// envelope it replaced into the change inbox (see
    /// [`Self::erp_cache_ingest_parsed_epoch`]), so a change found
    /// by opening the page is recorded just as a sweep-found one
    /// is; the first fetch primes silently.
    #[expect(
        clippy::too_many_arguments,
        reason = "one bridge fetch needs flow, trace, spec, term and the record conversion trio"
    )]
    async fn fetch_erp_record<T, R>(
        &self,
        flow: String,
        trace: &'static str,
        spec: &'static PageSpec<T>,
        term: Option<&TermKey>,
        cached: impl FnOnce(String) -> Option<R>,
        convert: impl Fn(&T) -> R,
        set_stamp: impl Fn(&mut R, u64),
    ) -> Result<R, CoreError>
    where
        T: Serialize + DeserializeOwned,
    {
        let trace_flow = flow.clone();
        traced(trace, &trace_flow, async {
            if self.is_demo() {
                return cached(flow.clone()).ok_or_else(crate::demo::unavailable);
            }
            if self.is_demo_preview() || self.student().is_none() {
                return Err(CoreError::NotSignedIn);
            }
            let epoch = self
                .erp_gate_epoch(CacheNamespace::Real)
                .map_err(|_| CoreError::NotSignedIn)?;
            let slot = self.current()?;
            let mut session = slot.write().await;
            if crate::demo::is(&session.account) {
                return Err(CoreError::NotSignedIn);
            }
            let now = u64::try_from(self.shared.unix_now()).unwrap_or(0);
            // A restarted session has cookies but no menu map.
            self.ensure_erp_menu(&mut session, now).await?;
            // The semester never gates the fetch: the term is a
            // cache-filing label only, never sent to the ERP. Use
            // the caller's term, else the stored current term, else
            // fetch termless and file under `~current` (stamp term
            // `None`). No discovery runs here and nothing refuses
            // for a missing label; auth/network/parse failures
            // below surface as themselves.
            let stored;
            let term = if spec.term_scoped && term.is_none() {
                stored = self.erp_current_term();
                stored.as_ref()
            } else {
                term
            };
            let query = match (spec.term_scoped, term) {
                (true, Some(term)) => Query::for_term(term),
                _ => Query::NONE,
            };
            // Reserve before fetching: a generation burned by a
            // fetch that then fails is harmless, reuse is not; a
            // counter failure fails closed before any request.
            let generation = self
                .erp_cache_reserve_generation(CacheNamespace::Real)
                .map_err(|error| CoreError::Other {
                    reason: error.to_string(),
                })?;
            let Some(erp) = session.erp.as_mut() else {
                return Err(crate::session::manual_sign_in_needed());
            };
            if erp.state() == erp_client::SessionState::SignedOut {
                return Err(crate::session::manual_sign_in_needed());
            }
            let payload =
                crate::transport::with_flow(flow.clone(), erp.fetch_page(spec, &query, now))
                    .await
                    .map_err(|error| self.erp_client_error(error))?;
            // The identity may have moved while ERP answered; the
            // epoch check inside the ingest drops the payload then.
            if !self.is_current(&slot) {
                return Err(CoreError::NotSignedIn);
            }
            let outcome = self
                .erp_cache_ingest_parsed_epoch(
                    CacheNamespace::Real,
                    epoch,
                    spec,
                    &query,
                    generation,
                    now,
                    payload,
                )
                .map_err(|error| CoreError::Other {
                    reason: error.to_string(),
                })?;
            match outcome {
                IngestOutcome::Store { payload, .. } => {
                    let mut record = convert(&payload);
                    set_stamp(&mut record, now);
                    Ok(record)
                }
                // Drift / empty over good: the guard kept the
                // existing envelope; that is the record to show.
                IngestOutcome::KeepExisting { .. } => cached(flow)
                    .or_else(|| self.read_erp_record(spec, term, &convert, &set_stamp))
                    .ok_or_else(|| CoreError::Other {
                        reason: format!(
                            "ERP's {} page did not match the known layout; \
                             the saved copy was kept.",
                            spec.name
                        ),
                    }),
                IngestOutcome::Reject { error } => Err(CoreError::Other {
                    reason: error.to_string(),
                }),
            }
        })
        .await
    }

    /// The session's ERP menu, rebuilt when it has none: a restart
    /// restores cookies (adopted into the client, state `Unknown`)
    /// but no menu map, and every menu/tab fetch then fails
    /// label-not-found over a live jar. Re-reading the landing
    /// page validates the adopted cookies at the same time; a
    /// dead jar answers manual-sign-in, never a replay.
    pub(crate) async fn ensure_erp_menu(
        &self,
        session: &mut crate::Session,
        now: u64,
    ) -> Result<(), CoreError> {
        let Some(erp) = session.erp.as_mut() else {
            return Err(crate::session::manual_sign_in_needed());
        };
        if erp.state() == erp_client::SessionState::SignedOut {
            return Err(crate::session::manual_sign_in_needed());
        }
        if erp.menu().is_empty() {
            erp.refresh_menu(now)
                .await
                .map_err(|error| self.erp_client_error(error))?;
        }
        Ok(())
    }

    /// Discovers the current term from the ERP's own
    /// session/semester labels through the signed-in session,
    /// composing partial labels across pages. There is no global
    /// term picker (23 Dec 2026 browser check: Current Semester
    /// `III` fixed, Session `DECEMBER 2026` printed, Results
    /// radios only for past semesters `I`/`II`), and no single
    /// page is guaranteed to print both labels: Course Registered
    /// prints the session in its heading parenthetical and
    /// semester `III` on every row, Attendance Details displays
    /// `III` in its Semester/Year combobox (live 18:13 IST,
    /// 23 Dec 2026: one Student Complete Detail page, `#tab_5`/
    /// `#tab_6`/`#tab_13` in-page panes, persistent summary
    /// Semester plain text and Session combobox displaying the
    /// current session with only past options — displayed/
    /// summary labels are read, options never enumerated),
    /// Internal Marks prints
    /// session `DECEMBER 2026` (heading + every row) and no
    /// semester. So each page contributes whichever label(s) it
    /// prints — a label on a parser-anchored page is term
    /// evidence whether or not the page has rows yet — and
    /// discovery stops as soon as both labels are known and
    /// agreeing. Pages fetched in the order the real checks
    /// verified those labels on screen: Course Registered,
    /// Attendance Details, Internal Marks, then the non-tab
    /// corroborating sources — Dashboard (Exam Time Table
    /// widget: Regular rows unanimously print the semester, no
    /// session) and Admit Card (session+semester rows, past and
    /// current side by side, so it only corroborates against a
    /// label already known and never picks a row as current).
    /// Class Time Table is not a source: its real grid prints no
    /// session/semester label, so fetching it could only ever
    /// contribute nothing. Partial evidence persists
    /// owner-stamped after every page and seeds the next
    /// discovery (a fresh print supersedes a persisted label);
    /// completing the term clears it.
    ///
    /// Two pages printing different values for the same label is
    /// an honest error naming the field and both page slugs —
    /// never first-wins, never a guessed term, and nothing is
    /// filed or stored. The payload that completes the
    /// composition is filed under the composed term (a guard
    /// refusal — drift/empty over good — does not undo the
    /// discovery; earlier partial pages are refetched by the
    /// caller/sweep under the stored term) and the term is
    /// stored owner-stamped, so the next fetch needs no
    /// discovery. Labels incomplete everywhere with no page
    /// failure is [`TermDiscovery::Unnamed`] — the caller refuses
    /// honestly; label pages failing page-class is
    /// [`TermDiscovery::Failed`], fetch vs parse told apart, so
    /// the caller surfaces that failure instead of "unnamed"; an
    /// auth-class failure propagates at once (every later page
    /// would fail the same way). Page-class failures are logged
    /// by page slug + failure slug and the next label source is
    /// tried.
    pub(crate) async fn discover_current_term_outcome(
        &self,
        session: &mut crate::Session,
        epoch: u64,
        now: u64,
    ) -> Result<TermDiscovery, CoreError> {
        self.ensure_erp_menu(session, now).await?;
        // Resume from persisted partial evidence: one label a
        // previous discovery proved, owner-checked. Completion
        // still needs a fresh page print for the other label.
        let mut evidence = self.load_term_evidence(epoch);
        // (page slug, failure slug) for every page that failed
        // page-class, for the incomplete-discovery log line.
        let mut failed: Vec<(&'static str, &'static str)> = Vec::new();
        macro_rules! try_page {
            ($spec:expr, $labels:expr) => {{
                let Some(erp) = session.erp.as_mut() else {
                    return Err(crate::session::manual_sign_in_needed());
                };
                if erp.state() == erp_client::SessionState::SignedOut {
                    return Err(crate::session::manual_sign_in_needed());
                }
                match erp.fetch_page(&$spec, &Query::NONE, now).await {
                    Ok(payload) => {
                        let labels: (Option<String>, Option<String>) =
                            $labels(&payload, &evidence);
                        if let Err(error) =
                            evidence.add($spec.name, labels.0, labels.1)
                        {
                            // Whatever partial evidence preceded
                            // the conflict persists for the next
                            // try; the conflict itself stores no
                            // term and files nothing.
                            self.persist_term_evidence(epoch, &evidence);
                            warn!(
                                page = $spec.name,
                                field = error.field(),
                                first_page = error.first_page(),
                                slug = error.slug(),
                                "current-term discovery labels conflict; \
                                 refusing to guess the term"
                            );
                            return Err(error.into_core_error());
                        }
                        if let Some(term) = evidence.term() {
                            // File the completing payload under the
                            // composed term; a guard refusal (drift
                            // over good) does not undo the
                            // discovery. A stored attendance
                            // payload diffs into the change inbox
                            // like any other store (first fetch
                            // primes).
                            if let Ok(generation) =
                                self.erp_cache_reserve_generation(CacheNamespace::Real)
                            {
                                #[expect(
                                    clippy::let_underscore_must_use,
                                    reason = "discovery stands even if this envelope is kept/refused"
                                )]
                                let _ = self.erp_cache_ingest_parsed_epoch(
                                    CacheNamespace::Real,
                                    epoch,
                                    &$spec,
                                    &Query::for_term(&term),
                                    generation,
                                    now,
                                    payload,
                                );
                            }
                            self.erp_store_current_term_epoch(
                                CacheNamespace::Real,
                                epoch,
                                &term,
                            )
                            .map_err(|_| CoreError::NotSignedIn)?;
                            // The term is stored; the partial
                            // evidence that led here is spent.
                            self.persist_term_evidence(epoch, &evidence);
                            return Ok(TermDiscovery::Found(term));
                        }
                        // Still partial: persist the label(s) so
                        // far, so an interruption or a later
                        // page failure resumes from here.
                        self.persist_term_evidence(epoch, &evidence);
                    }
                    Err(error) => {
                        let failure = discovery_failure_slug(&error);
                        // Auth-class: every later page fails the
                        // same way against a dead/locked session.
                        let auth_class = matches!(
                            error,
                            erp_client::ClientError::Erp(
                                erp_proto::error::ErpError::SessionExpired
                                    | erp_proto::error::ErpError::InvalidCredentials
                                    | erp_proto::error::ErpError::CaptchaRequired
                                    | erp_proto::error::ErpError::CaptchaWrong
                                    | erp_proto::error::ErpError::LockedOut { .. }
                                    | erp_proto::error::ErpError::PasswordExpired
                            )
                        );
                        warn!(
                            page = $spec.name,
                            failure,
                            "current-term discovery page failed"
                        );
                        if auth_class {
                            return Err(self.erp_client_error(error));
                        }
                        // Page-class failure (drift, recon-pending,
                        // network): the next label source may work.
                        failed.push(($spec.name, failure));
                    }
                }
            }};
        }
        try_page!(
            COURSE_REGISTERED,
            |payload: &erp_proto::types::CourseRegisteredData, _evidence: &TermEvidence| {
                (payload.session.clone(), payload.semester.clone())
            }
        );
        try_page!(
            ATTENDANCE,
            |payload: &erp_proto::types::AttendanceData, _evidence: &TermEvidence| {
                (payload.session.clone(), payload.semester.clone())
            }
        );
        try_page!(
            INTERNAL_MARKS,
            |payload: &erp_proto::types::InternalMarksData, _evidence: &TermEvidence| {
                (payload.session.clone(), payload.semester.clone())
            }
        );
        // Non-tab corroborating sources, only reached while a
        // label is still missing: dashboard supplies/corroborates
        // the semester (Regular exam rows), admit card then
        // matches its session+semester rows against whichever
        // label is known. Neither can invent a semester: mixed
        // Regular semesters and unmatched admit rows contribute
        // nothing.
        try_page!(
            DASHBOARD,
            |payload: &erp_proto::types::DashboardData, _evidence: &TermEvidence| {
                (None, dashboard_semester(payload))
            }
        );
        try_page!(
            ADMIT_CARD,
            |payload: &erp_proto::types::AdmitCardData, evidence: &TermEvidence| {
                admit_card_labels(payload, evidence)
            }
        );
        let failure = term_discovery_failure(&failed);
        warn!(
            missing = evidence.missing(),
            failed = ?failed,
            slug = failure.as_ref().map_or("semester_unnamed", CoreError::log_slug),
            "current-term discovery incomplete; no term guessed"
        );
        Ok(match failure {
            Some(error) => TermDiscovery::Failed(error),
            None => TermDiscovery::Unnamed,
        })
    }

    /// [`Core::discover_current_term_outcome`] for the sweep,
    /// which sweeps global pages even when the term stays
    /// undiscovered: unnamed and label-page failures both read
    /// as no term there (discovery already logged why, by slug).
    /// Page fetches/reads never wait on this: they go termless.
    #[allow(
        dead_code,
        reason = "sweep-facing helper; page fetch/read no longer gates on discovery"
    )]
    pub(crate) async fn discover_current_term(
        &self,
        session: &mut crate::Session,
        epoch: u64,
        now: u64,
    ) -> Result<Option<TermKey>, CoreError> {
        Ok(
            match self
                .discover_current_term_outcome(session, epoch, now)
                .await?
            {
                TermDiscovery::Found(term) => Some(term),
                TermDiscovery::Unnamed | TermDiscovery::Failed(_) => None,
            },
        )
    }
}

/// How current-term discovery ended, when it did not hard-fail
/// (auth, conflicting/unusable labels): the term, labels
/// incomplete everywhere with every label page read, or label
/// pages failing page-class so discovery could not complete.
/// Discovery callers (sweep, semester surfaces) surface `Failed`
/// as itself — fetch vs parse, its own log slug — never as
/// "unnamed"; page fetches/reads do not call discovery at all.
#[derive(Debug)]
pub(crate) enum TermDiscovery {
    Found(TermKey),
    Unnamed,
    Failed(CoreError),
}

/// The discovery failure for label pages that failed page-class
/// (`(page slug, failure slug)` pairs), or `None` when none did.
/// All-parse and all-fetch get their own reasons (the prefixes
/// `mmate_domain`'s classifier keys the dedicated slugs on);
/// anything mixed, or neither (recon-pending, gate, …), is the
/// plain could-not-check. Reasons carry no page detail, label
/// value or credential — the per-page slugs are already logged.
fn term_discovery_failure(failed: &[(&'static str, &'static str)]) -> Option<CoreError> {
    if failed.is_empty() {
        return None;
    }
    let parse = |slug: &str| slug == "unrecognised_layout";
    let fetch = |slug: &str| matches!(slug, "network" | "server_error");
    let reason = if failed.iter().all(|(_, slug)| parse(slug)) {
        "Couldn't read the ERP pages that name your current term — their layout may have changed. Try again later; if it keeps happening, update the app."
    } else if failed.iter().all(|(_, slug)| fetch(slug)) {
        "Couldn't fetch the ERP pages that name your current term. Check your connection and try again."
    } else {
        "Couldn't check the ERP pages that name your current term. Try again in a moment."
    };
    Some(CoreError::Other {
        reason: reason.into(),
    })
}

/// Partial current-term labels composed across discovery pages
/// (see [`Core::discover_current_term`]): each label remembers
/// the page slug that first printed it, so a conflicting print
/// can name both pages without echoing either label value. A
/// label seeded from the persisted partial evidence is marked
/// `persisted`: it is weaker than a fresh print, so a fresh page
/// printing a different value replaces it (rollover since the
/// partial was stored) instead of conflicting forever, while two
/// fresh prints disagreeing is still an honest conflict.
#[derive(Debug, Default)]
struct TermEvidence {
    session: Option<EvidenceLabel>,
    semester: Option<EvidenceLabel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EvidenceLabel {
    label: String,
    page: &'static str,
    persisted: bool,
}

/// A persisted page slug as a static: only the discovery sources
/// are named; anything else in the file reads as the evidence
/// file itself, never echoed verbatim into errors/logs.
fn evidence_page_slug(page: &str) -> &'static str {
    match page {
        "course_registered" => "course_registered",
        "attendance" => "attendance",
        "internal_marks" => "internal_marks",
        "dashboard" => "dashboard",
        "admit_card" => "admit_card",
        _ => "term_evidence",
    }
}

/// Why a page's labels could not join the composition. Carries
/// only the field and page slugs — label values are term
/// identity and are never echoed into errors or logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TermEvidenceError {
    /// Two pages printed different values for one label.
    Conflict {
        field: &'static str,
        first_page: &'static str,
        page: &'static str,
    },
    /// A page printed a label that can never form a [`TermKey`]
    /// (control characters, over-long): filing under it would
    /// key the cache by an identity no fetch may use.
    Invalid {
        field: &'static str,
        page: &'static str,
    },
}

impl TermEvidenceError {
    fn field(&self) -> &'static str {
        match self {
            TermEvidenceError::Conflict { field, .. }
            | TermEvidenceError::Invalid { field, .. } => field,
        }
    }

    fn first_page(&self) -> &'static str {
        match self {
            TermEvidenceError::Conflict { first_page, .. } => first_page,
            TermEvidenceError::Invalid { page, .. } => page,
        }
    }

    /// The dedicated log slug (the same one the resulting
    /// [`CoreError`] logs as; pinned in tests).
    fn slug(&self) -> &'static str {
        match self {
            TermEvidenceError::Conflict { .. } => "term_conflict",
            TermEvidenceError::Invalid { .. } => "term_invalid",
        }
    }

    fn into_core_error(self) -> CoreError {
        CoreError::Other {
            reason: match self {
                TermEvidenceError::Conflict {
                    field,
                    first_page,
                    page,
                } => format!(
                    "ERP pages disagree on the current {field} \
                     ({first_page} vs {page}); refusing to guess the \
                     current term. Refresh and try again."
                ),
                TermEvidenceError::Invalid { field, page } => format!(
                    "ERP's {page} page printed an unusable current \
                     {field} label; refusing to guess the current term."
                ),
            },
        }
    }
}

impl TermEvidence {
    /// Adds one page's printed labels. Blank labels are absent;
    /// a label agreeing with the composed value is corroboration
    /// (and upgrades a persisted label to fresh); a different
    /// fresh value is a conflict, never an overwrite — unless the
    /// composed value is only persisted partial evidence, which a
    /// fresh print supersedes.
    fn add(
        &mut self,
        page: &'static str,
        session: Option<String>,
        semester: Option<String>,
    ) -> Result<(), TermEvidenceError> {
        Self::add_label(&mut self.session, "session", page, session)?;
        Self::add_label(&mut self.semester, "semester", page, semester)
    }

    fn add_label(
        slot: &mut Option<EvidenceLabel>,
        field: &'static str,
        page: &'static str,
        label: Option<String>,
    ) -> Result<(), TermEvidenceError> {
        let Some(label) = label
            .map(|label| label.trim().to_string())
            .filter(|label| !label.is_empty())
        else {
            return Ok(());
        };
        // Validate against the same rules the composed key will
        // face, before the label can corroborate or conflict.
        if TermKey::new(label.clone(), "semester").is_err() {
            return Err(TermEvidenceError::Invalid { field, page });
        }
        match slot {
            None => {
                *slot = Some(EvidenceLabel {
                    label,
                    page,
                    persisted: false,
                });
            }
            Some(existing) if existing.label == label => {
                existing.page = page;
                existing.persisted = false;
            }
            Some(existing) if existing.persisted => {
                *existing = EvidenceLabel {
                    label,
                    page,
                    persisted: false,
                };
            }
            Some(existing) => {
                return Err(TermEvidenceError::Conflict {
                    field,
                    first_page: existing.page,
                    page,
                });
            }
        }
        Ok(())
    }

    /// The composed term, once both labels are known.
    fn term(&self) -> Option<TermKey> {
        match (&self.session, &self.semester) {
            (Some(session), Some(semester)) => {
                TermKey::new(session.label.clone(), semester.label.clone()).ok()
            }
            _ => None,
        }
    }

    /// Exactly one label known: the state that persists.
    fn is_partial(&self) -> bool {
        self.session.is_some() != self.semester.is_some()
    }

    fn session_label(&self) -> Option<&str> {
        self.session.as_ref().map(|slot| slot.label.as_str())
    }

    fn semester_label(&self) -> Option<&str> {
        self.semester.as_ref().map(|slot| slot.label.as_str())
    }

    /// Which label(s) discovery still lacks, for the log line.
    fn missing(&self) -> &'static str {
        match (&self.session, &self.semester) {
            (None, None) => "session and semester",
            (None, Some(_)) => "session",
            (Some(_), None) => "semester",
            (Some(_), Some(_)) => "none",
        }
    }
}

/// The dashboard Exam Time Table widget's semester evidence
/// (real-proven 22 Dec 2026: four Sem `III` Regular rows, headers
/// `Exam Date | Slot | CCode | Course | Semester | Regular /
/// Backlog`). Corroborating only: the widget prints no session,
/// so this can supply/corroborate the semester and never a term
/// alone. Only Regular rows count — a Backlog row is a past
/// semester's paper and must neither supply nor conflict with
/// the current semester — and only when every printed Regular
/// semester agrees; mixed Regular semesters are ambiguous and
/// contribute nothing rather than a guessed/first semester.
fn dashboard_semester(payload: &erp_proto::types::DashboardData) -> Option<String> {
    let mut found: Option<String> = None;
    for exam in &payload.exam_timetable {
        if exam.registration_kind != erp_proto::types::ExamRegistrationKind::Regular {
            continue;
        }
        let Some(semester) = exam
            .semester
            .as_deref()
            .map(str::trim)
            .filter(|semester| !semester.is_empty())
        else {
            continue;
        };
        match &found {
            None => found = Some(semester.to_string()),
            Some(existing) if existing == semester => {}
            Some(_) => return None,
        }
    }
    found
}

/// The admit card's term evidence (real-proven 22 Dec 2026:
/// heading `Exam Hall Ticket`, headers `[Session | Registration
/// Type | Semester | Course | Exam Type | Download]`, rows for
/// Sem `I` and Sem `III` — past and current cards side by side).
/// Corroborating only: with rows for more than one term, the
/// page alone cannot say which is current, so it contributes
/// only against a label discovery already knows — rows matching
/// the known session supply the semester when they agree on one,
/// rows matching the known semester supply the session likewise,
/// and with neither label known it contributes nothing (never
/// the last/first/highest row as a fake current semester).
/// Non-Regular registration rows are excluded when the type is
/// printed: a backlog card in the current session is not the
/// current semester.
fn admit_card_labels(
    payload: &erp_proto::types::AdmitCardData,
    evidence: &TermEvidence,
) -> (Option<String>, Option<String>) {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for row in &payload.rows {
        let extra = |label: &str| {
            row.extra
                .iter()
                .find(|field| field.label.trim().eq_ignore_ascii_case(label))
                .map(|field| field.value.trim().to_string())
                .filter(|value| !value.is_empty())
        };
        if let Some(kind) = extra("Registration Type")
            && !kind.eq_ignore_ascii_case("regular")
        {
            continue;
        }
        let (Some(session), Some(semester)) = (extra("Session"), extra("Semester")) else {
            continue;
        };
        if !pairs.contains(&(session.clone(), semester.clone())) {
            pairs.push((session, semester));
        }
    }
    // The one distinct value `pick` extracts from matching rows,
    // or none when matching rows disagree.
    let unanimous = |values: Vec<&String>| -> Option<String> {
        let mut found: Option<&String> = None;
        for value in values {
            match found {
                None => found = Some(value),
                Some(existing) if existing == value => {}
                Some(_) => return None,
            }
        }
        found.cloned()
    };
    if let Some(session) = evidence.session_label() {
        let semester = unanimous(
            pairs
                .iter()
                .filter(|(row_session, _)| row_session == session)
                .map(|(_, semester)| semester)
                .collect(),
        );
        return (Some(session.to_string()), semester);
    }
    if let Some(semester) = evidence.semester_label() {
        let session = unanimous(
            pairs
                .iter()
                .filter(|(_, row_semester)| row_semester == semester)
                .map(|(session, _)| session)
                .collect(),
        );
        return (session, Some(semester.to_string()));
    }
    (None, None)
}

/// Stable slug for a discovery page failure, for logs: the error
/// kind only, never its detail text (which can carry ERP wording
/// or label values).
fn discovery_failure_slug(error: &erp_client::ClientError) -> &'static str {
    use erp_proto::error::ErpError;
    match error {
        erp_client::ClientError::Gate(_) => "gate_refused",
        erp_client::ClientError::OutcomeUnknown => "outcome_unknown",
        erp_client::ClientError::Erp(error) => match error {
            ErpError::NetworkError => "network",
            ErpError::ErpServerError(_) => "server_error",
            ErpError::AuthenticationFailed(_) => "authentication_failed",
            ErpError::InvalidCredentials => "invalid_credentials",
            ErpError::PasswordExpired => "password_expired",
            ErpError::LockedOut { .. } => "locked_out",
            ErpError::SessionExpired => "session_expired",
            ErpError::CaptchaRequired => "captcha_required",
            ErpError::CaptchaWrong => "captcha_wrong",
            ErpError::UnrecognisedLayout { .. } => "unrecognised_layout",
            ErpError::InvalidArgument(_) => "invalid_argument",
            ErpError::ReconPending(_) => "recon_pending",
            ErpError::ConfigurationError(_) => "configuration_error",
        },
    }
}

/// Optional printed text from a payload or a corrupt cache: blank
/// (or whitespace-only) is absent, never an empty string a screen
/// would render as a value. Present text is trimmed, as the parser
/// already collapsed its cells.
fn present_text(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// The class-history record for a parsed attendance-history popup
/// payload: identity and printed labels verbatim, entry order as
/// the ERP printed it (duplicates included), status counts derived
/// here at read time and never cached. An unrecognised printed
/// status stays `Other` with its label — never guessed into
/// present/absent/OD — and no planner verdict is derived while
/// MITAOE's threshold and OD rule are unmeasured.
pub(crate) fn attendance_detail_record(data: &AttendanceHistoryData) -> ErpAttendanceDetail {
    let entries: Vec<ErpAttendanceDetailEntry> = data
        .entries
        .iter()
        .map(|entry| ErpAttendanceDetailEntry {
            date: entry.date.clone(),
            slot: present_text(entry.slot.as_deref()),
            session_type: present_text(entry.session_type.as_deref()),
            status: match entry.status {
                AttendanceStatus::Present => ErpAttendanceStatus::Present,
                AttendanceStatus::Absent => ErpAttendanceStatus::Absent,
                AttendanceStatus::Od => ErpAttendanceStatus::Od,
                AttendanceStatus::Other => ErpAttendanceStatus::Other,
            },
            label: present_text(entry.label.as_deref()),
        })
        .collect();
    let count = |status: ErpAttendanceStatus| {
        u32::try_from(entries.iter().filter(|e| e.status == status).count()).unwrap_or(u32::MAX)
    };
    ErpAttendanceDetail {
        course_code: data.course_code.clone(),
        course_name: present_text(data.course_name.as_deref()),
        present_count: count(ErpAttendanceStatus::Present),
        absent_count: count(ErpAttendanceStatus::Absent),
        od_count: count(ErpAttendanceStatus::Od),
        other_count: count(ErpAttendanceStatus::Other),
        entries,
        fetched_at_unix: data.fetched_at_unix,
    }
}

/// The popup identity for a watch item: the course code itself, or
/// a legacy `<code>.theory` / `<code>.lab` key normalised to its
/// code. The popup spec keys its envelope on the code alone, so a
/// theory and a lab row sharing one code share one history
/// envelope — the entries' session types tell them apart. Blank
/// or control-bearing items name no course (`None`): the caller
/// reads absent / refuses, and the item is never echoed.
fn attendance_detail_course_code(item: &str) -> Option<String> {
    let item = item.trim();
    let code = [".theory", ".lab"]
        .iter()
        .find_map(|suffix| {
            item.get(..item.len().saturating_sub(suffix.len()))
                .filter(|_| {
                    item.get(item.len().saturating_sub(suffix.len())..)
                        .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
                })
        })
        .unwrap_or(item)
        .trim();
    if code.is_empty() || code.chars().any(char::is_control) {
        None
    } else {
        Some(code.to_string())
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
                self.fetch_erp_record(
                    flow,
                    stringify!($fetch),
                    &$spec,
                    None,
                    |flow| self.$cached(flow),
                    $convert,
                    |record, stamp| record.fetched_at_unix = stamp,
                )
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
                self.fetch_erp_record(
                    flow,
                    stringify!($fetch),
                    &$spec,
                    term,
                    |flow| self.$cached(flow, term),
                    $convert,
                    |record, stamp| record.fetched_at_unix = stamp,
                )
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
                self.fetch_erp_record(
                    flow,
                    stringify!($fetch),
                    &$spec,
                    term,
                    |flow| self.$cached(flow, term),
                    $convert,
                    |record, stamp| record.fetched_at_unix = stamp,
                )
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
    attendance_record,
    term
);
erp_accessors!(
    "The saved internal-marks record for `term` from the bridge cache envelope, if one is stored for this identity.",
    cached_erp_internal_marks,
    fetch_erp_internal_marks,
    ErpInternalMarks,
    INTERNAL_MARKS,
    internal_marks_record,
    term
);
erp_accessors!(
    "The saved results record for `term` from the bridge cache envelope, if one is stored for this identity. SGPA/CGPA are the ERP's printed figures, never recomputed.",
    cached_erp_results,
    fetch_erp_results,
    ErpResults,
    RESULTS,
    results_record,
    term
);
erp_accessors!(
    "The saved exam-schedule record for `term` from the bridge cache envelope, if one is stored for this identity. No venue/seat is invented (seats live on the Admit Card page).",
    cached_erp_exam_schedule,
    fetch_erp_exam_schedule,
    ErpExamSchedule,
    EXAM_SCHEDULE,
    exam_schedule_record,
    term
);

impl Core {
    /// The saved attendance for the page watch: the bridge envelope
    /// under this identity's stored current term (see
    /// [`Core::erp_current_term`]), or the termless `~current`
    /// bucket when no term is stored (a term with no envelope
    /// falls back to it) — never a guessed term, never the legacy
    /// page cache. Planner
    /// verdicts in the record stay withheld while MITAOE's threshold
    /// and OD rule are unmeasured (unknown rule, no verdict).
    pub fn cached_attendance(&self, flow: String) -> Option<ErpAttendance> {
        let term = self.erp_current_term();
        self.cached_erp_attendance(flow, term.as_ref())
    }

    /// Fetch for the attendance page watch; see
    /// [`Core::cached_attendance`]. The demo account answers from
    /// its seeded envelope; a real account fetches through
    /// the signed-in ERP session. A remote-config pause on this
    /// page (or all ERP) refuses first, as the legacy fetch did;
    /// the cached envelope still renders.
    pub async fn fetch_attendance(&self, flow: String) -> Result<ErpAttendance, CoreError> {
        self.require_scope(&mmate_domain::client_config::page_scope(ATTENDANCE.name))?;
        let term = self.erp_current_term();
        self.fetch_erp_attendance(flow, term.as_ref()).await
    }

    /// The saved class history for `course_code` in `term`, from
    /// the bridge cache envelope, if one is stored for this
    /// identity. No term reads the termless `~current` bucket (and
    /// a term with no envelope falls back to it) — never a guessed
    /// term, never the legacy history cache — and an envelope whose
    /// payload names a different course than the one asked for
    /// reads absent too: another course's history is never served
    /// under this course's name.
    pub fn cached_erp_attendance_detail(
        &self,
        flow: String,
        term: Option<&TermKey>,
        course_code: &str,
    ) -> Option<ErpAttendanceDetail> {
        let course_code = attendance_detail_course_code(course_code)?;
        traced_sync("cached_erp_attendance_detail", &flow, || {
            let query = Query {
                term,
                args: &[("course_code", course_code.as_str())],
                discovered_href: None,
            };
            Ok(self
                .read_erp_record_query(
                    &ATTENDANCE_HISTORY,
                    &query,
                    attendance_detail_record,
                    |record, stamp| record.fetched_at_unix = stamp,
                )
                .filter(|record| record.course_code.eq_ignore_ascii_case(&course_code)))
        })
        .ok()
        .flatten()
    }

    /// Fetch for one course's class history; see
    /// [`Core::cached_erp_attendance_detail`]. The demo account
    /// answers from its seeded envelope — the demo bundle seeds
    /// no history today, so unseeded it is unavailable, honest
    /// empty. A real account refuses honestly: the popup's
    /// postback mechanics are unverified, so no live fetch is
    /// claimed or attempted until that capture lands; a stored
    /// envelope still renders through the cached read.
    pub async fn fetch_erp_attendance_detail(
        &self,
        flow: String,
        term: Option<&TermKey>,
        course_code: &str,
    ) -> Result<ErpAttendanceDetail, CoreError> {
        if self.is_demo() {
            return self
                .cached_erp_attendance_detail(flow, term, course_code)
                .ok_or_else(crate::demo::unavailable);
        }
        if self.is_demo_preview() || self.student().is_none() {
            return Err(CoreError::NotSignedIn);
        }
        Err(transport_pending("attendance_history"))
    }

    /// The saved class history for the page watch: the bridge
    /// envelope under this identity's stored current term (see
    /// [`Core::erp_current_term`]), keyed by the course code in
    /// `course_key` (a legacy `<code>.theory`/`.lab` key is
    /// normalised to its code). No stored term reads the termless
    /// bucket; no envelope or an unusable key reads absent — never
    /// the legacy history
    /// cache. The course key is not echoed anywhere.
    pub fn cached_attendance_detail(
        &self,
        flow: String,
        course_key: String,
    ) -> Option<ErpAttendanceDetail> {
        let term = self.erp_current_term();
        self.cached_erp_attendance_detail(flow, term.as_ref(), &course_key)
    }

    /// Fetch for the class-history page; see
    /// [`Core::cached_attendance_detail`]. The demo account
    /// answers from its seeded envelope (none is seeded today, so
    /// honest unavailable); a real account refuses honestly until
    /// the popup postback is verified — no live fetch is claimed.
    pub async fn fetch_attendance_detail(
        &self,
        flow: String,
        course_key: String,
    ) -> Result<ErpAttendanceDetail, CoreError> {
        let term = self.erp_current_term();
        self.fetch_erp_attendance_detail(flow, term.as_ref(), &course_key)
            .await
    }

    /// No summary-vs-history comparison is wired for the popup
    /// yet (its live fetch is unverified), so nothing is queued
    /// for a background refetch on mismatch grounds.
    pub fn mismatched_attendance_details(&self, _flow: String) -> Vec<String> {
        Vec::new()
    }

    /// Same: no staleness sweep runs over saved histories yet.
    pub fn stale_attendance_details(
        &self,
        _flow: String,
        _from_day: i32,
        _count: i32,
    ) -> Vec<String> {
        Vec::new()
    }

    /// The legacy outlook projected skip/attend verdicts from a
    /// hard-coded threshold; MITAOE's threshold and OD rule are
    /// unmeasured, so the outlook is empty rather than guessed.
    /// The clean planner maths lives in
    /// `mmate_domain::attendance_planner` for when the rule is
    /// measured.
    pub fn attendance_outlook(&self, _flow: String) -> Vec<erp_analytics::records::CourseOutlook> {
        Vec::new()
    }
}

impl Core {
    /// The saved exam schedule for the page watch: the bridge
    /// envelope under this identity's stored current term (see
    /// [`Core::erp_current_term`]), or the termless `~current`
    /// bucket when no term is stored (a term with no envelope
    /// falls back to it) — never a guessed term, never the legacy
    /// page cache.
    pub fn cached_exams(&self, flow: String) -> Option<ErpExamSchedule> {
        let term = self.erp_current_term();
        self.cached_erp_exam_schedule(flow, term.as_ref())
    }

    /// Fetch for the exams page watch; see [`Core::cached_exams`].
    /// The demo account answers from its seeded envelope; a real
    /// account refuses honestly until the session is live.
    pub async fn fetch_exams(&self, flow: String) -> Result<ErpExamSchedule, CoreError> {
        let term = self.erp_current_term();
        self.fetch_erp_exam_schedule(flow, term.as_ref()).await
    }

    /// The saved internal marks for the page watch: the bridge
    /// envelope under this identity's stored current term (see
    /// [`Core::erp_current_term`]), or the termless `~current`
    /// bucket when no term is stored (a term with no envelope
    /// falls back to it) — never a guessed term, never the legacy
    /// page cache.
    pub fn cached_marks(&self, flow: String) -> Option<ErpInternalMarks> {
        let term = self.erp_current_term();
        self.cached_erp_internal_marks(flow, term.as_ref())
    }

    /// Fetch for the marks page watch; see [`Core::cached_marks`].
    /// The demo account answers from its seeded envelope; a real
    /// account refuses honestly until the session is live.
    pub async fn fetch_marks(&self, flow: String) -> Result<ErpInternalMarks, CoreError> {
        let term = self.erp_current_term();
        self.fetch_erp_internal_marks(flow, term.as_ref()).await
    }

    /// The saved results for the page watch: the bridge envelope
    /// under this identity's stored current term (see
    /// [`Core::erp_current_term`]), or the termless `~current`
    /// bucket when no term is stored — never a guessed term, never
    /// the legacy grades cache. The
    /// per-semester summaries are the history; SGPA/CGPA are the
    /// ERP's printed figures, display-only (no GPA planner while
    /// MITAOE's grade-point/CGPA rules are unverified).
    pub fn cached_results(&self, flow: String) -> Option<ErpResults> {
        let term = self.erp_current_term();
        self.cached_erp_results(flow, term.as_ref())
    }

    /// Fetch for the grades page watch; see
    /// [`Core::cached_results`]. The demo account answers from its
    /// seeded envelope; a real account fetches through the signed-in ERP session. The
    /// session is live. A remote-config pause on this page
    /// (or all ERP) refuses first, as the legacy fetch did; the
    /// cached envelope still renders.
    pub async fn fetch_results(&self, flow: String) -> Result<ErpResults, CoreError> {
        self.require_scope(&mmate_domain::client_config::page_scope(RESULTS.name))?;
        let term = self.erp_current_term();
        self.fetch_erp_results(flow, term.as_ref()).await
    }
}
erp_accessors!(
    "The saved holidays record from the bridge cache envelope, if one is stored for this identity.",
    cached_erp_holidays,
    fetch_erp_holidays,
    ErpHolidays,
    HOLIDAYS,
    holidays_record,
    global_term
);
impl Core {
    /// The saved academic calendar for the page watch: the light
    /// clean model (`ErpAcademicCalendar`) merged at read from this
    /// identity's holidays envelope and the exam schedule under its
    /// stored current term. Either source alone is a real calendar;
    /// neither saved reads absent — never the legacy page cache,
    /// never invented semester dates around the events.
    pub fn cached_calendar(&self, flow: String) -> Option<ErpAcademicCalendar> {
        let holidays = self.cached_erp_holidays(flow.clone(), None);
        let exams = self.cached_exams(flow);
        ErpAcademicCalendar::from_sources(holidays.as_ref(), exams.as_ref())
    }

    /// Fetch for the calendar page watch; see
    /// [`Core::cached_calendar`]. The demo account answers from its
    /// seeded envelopes; a real account fetches through the signed-in ERP session. The
    /// session is live. A remote-config pause on this page
    /// (or all ERP) refuses first, as the legacy fetch did; the
    /// cached envelopes still render.
    pub async fn fetch_calendar(&self, flow: String) -> Result<ErpAcademicCalendar, CoreError> {
        self.require_scope(&mmate_domain::client_config::page_scope(
            "academic_calendar",
        ))?;
        if self.is_demo() {
            return self
                .cached_calendar(flow)
                .ok_or_else(crate::demo::unavailable);
        }
        // The calendar is a read-time merge, so its fetch is the
        // two source fetches: either source alone is a real
        // calendar, and a failed source falls back to its cached
        // envelope rather than blanking the other.
        let holidays = self.fetch_erp_holidays(flow.clone(), None).await;
        let term = self.erp_current_term();
        let exams = self
            .fetch_erp_exam_schedule(flow.clone(), term.as_ref())
            .await;
        let holidays = match holidays {
            Ok(record) => Some(record),
            Err(_) => self.cached_erp_holidays(flow.clone(), None),
        };
        let exams = match exams {
            Ok(record) => Some(record),
            Err(error) => match self.cached_exams(flow) {
                Some(record) => Some(record),
                None if holidays.is_none() => return Err(error),
                None => None,
            },
        };
        ErpAcademicCalendar::from_sources(holidays.as_ref(), exams.as_ref()).ok_or_else(|| {
            CoreError::Other {
                reason: "ERP calendar pages are not available yet.".into(),
            }
        })
    }
}
erp_accessors!(
    "The saved placements record from the bridge cache envelope, if one is stored for this identity. Salary stays verbatim text as printed.",
    cached_erp_placements,
    fetch_erp_placements,
    ErpPlacements,
    PLACEMENT,
    placements_record,
    global_term
);
erp_accessors!(
    "The saved course-registered record for `term` from the bridge cache envelope, if one is stored for this identity.",
    cached_erp_course_registered,
    fetch_erp_course_registered,
    ErpCourseRegistered,
    COURSE_REGISTERED,
    course_registered_record,
    term
);
erp_accessors!(
    "The saved profile record from the bridge cache envelope, if one is stored for this identity. Redacted subset only: no email, phone, extra fields or credential (see `ErpProfile`).",
    cached_erp_profile,
    fetch_erp_profile,
    ErpProfile,
    PROFILE,
    profile_record,
    global_term
);

impl Core {
    /// The saved profile for the page watch (and Settings/Wrapped
    /// headers): the bridge envelope, redacted subset only — never
    /// the legacy page cache, never demo data on a real account.
    pub fn cached_profile(&self, flow: String) -> Option<ErpProfile> {
        self.cached_erp_profile(flow, None)
    }

    /// Fetch for the profile page watch; see
    /// [`Core::cached_profile`]. The demo account answers from its
    /// seeded envelope; a real account fetches through the signed-in ERP session. The
    /// session is live.
    pub async fn fetch_profile(&self, flow: String) -> Result<ErpProfile, CoreError> {
        self.fetch_erp_profile(flow, None).await
    }
}

// The converter increment's nine new accessors (placements and
// course-registered above complete the eleven): term/global_term
// mirrors each spec's `term_scoped` exactly — student detail,
// placements and mentor are global, the other eight term-scoped.
erp_accessors!(
    "The saved dashboard record for `term` from the bridge cache envelope, if one is stored for this identity. Notice attachment URLs are never stored, on the dashboard either.",
    cached_erp_dashboard,
    fetch_erp_dashboard,
    ErpDashboard,
    DASHBOARD,
    dashboard_record,
    term
);
erp_accessors!(
    "The saved exam-registration record for `term` from the bridge cache envelope, if one is stored for this identity. Status and extra columns stay verbatim.",
    cached_erp_exam_registration,
    fetch_erp_exam_registration,
    ErpExamRegistration,
    EXAM_REGISTRATION,
    exam_registration_record,
    term
);
erp_accessors!(
    "The saved admit-card record for `term` from the bridge cache envelope, if one is stored for this identity. The download affordance is a flag only; no card URL exists.",
    cached_erp_admit_card,
    fetch_erp_admit_card,
    ErpAdmitCard,
    ADMIT_CARD,
    admit_card_record,
    term
);
erp_accessors!(
    "The saved student-detail record from the bridge cache envelope, if one is stored for this identity. Generic sections verbatim; the cache stays on-device.",
    cached_erp_student_detail,
    fetch_erp_student_detail,
    ErpStudentDetail,
    STUDENT_DETAIL,
    student_detail_record,
    global_term
);
erp_accessors!(
    "The saved OD-records record for `term` from the bridge cache envelope, if one is stored for this identity. Status verbatim and unclassified; read side only, no submit field.",
    cached_erp_od_records,
    fetch_erp_od_records,
    ErpOdRecords,
    OD_RECORDS,
    od_records_record,
    term
);
erp_accessors!(
    "The saved assignments record for `term` from the bridge cache envelope, if one is stored for this identity. Count only: an unshown count is `None`, never 0.",
    cached_erp_assignments,
    fetch_erp_assignments,
    ErpAssignments,
    ASSIGNMENTS,
    assignments_record,
    term
);
erp_accessors!(
    "The saved mentor record from the bridge cache envelope, if one is stored for this identity. Generic sections verbatim; the mentor name is never re-lifted from them.",
    cached_erp_mentor,
    fetch_erp_mentor,
    ErpMentor,
    MENTOR,
    mentor_record,
    global_term
);
erp_accessors!(
    "The saved feedback record for `term` from the bridge cache envelope, if one is stored for this identity. Generic rows, status recomputed from their fields; read side only.",
    cached_erp_feedback,
    fetch_erp_feedback,
    ErpFeedback,
    FEEDBACK,
    feedback_record,
    term
);
erp_accessors!(
    "The saved grievance-history record for `term` from the bridge cache envelope, if one is stored for this identity. Generic rows, status recomputed from their fields; read side only.",
    cached_erp_grievance_history,
    fetch_erp_grievance_history,
    ErpGrievanceHistory,
    GRIEVANCE_HISTORY,
    grievance_history_record,
    term
);

/// The page-watch pair for one converter-increment page, on the
/// attendance/marks (term) and profile (global) pattern: the
/// cached read uses this identity's stored current term for a
/// term-scoped page (no stored term reads the termless `~current`
/// bucket, and a term with no envelope falls back to it — never a
/// guessed term), and the fetch
/// refuses first under a remote-config pause on the page (or all
/// ERP), as the attendance/results/timetable fetches do; the
/// cached envelope still renders, and the demo account (exempt
/// from the pause) answers from its seeded envelope.
macro_rules! erp_watch_wrappers {
    ($doc:literal, $cached:ident, $fetch:ident, $record:ty, $spec:expr, $cached_erp:ident, $fetch_erp:ident, term) => {
        impl Core {
            #[doc = $doc]
            pub fn $cached(&self, flow: String) -> Option<$record> {
                let term = self.erp_current_term();
                self.$cached_erp(flow, term.as_ref())
            }

            #[doc = concat!("Fetch for the page watch; see [`Core::", stringify!($cached), "`].")]
            pub async fn $fetch(&self, flow: String) -> Result<$record, CoreError> {
                self.require_scope(&mmate_domain::client_config::page_scope($spec.name))?;
                let term = self.erp_current_term();
                self.$fetch_erp(flow, term.as_ref()).await
            }
        }
    };
    ($doc:literal, $cached:ident, $fetch:ident, $record:ty, $spec:expr, $cached_erp:ident, $fetch_erp:ident, global) => {
        impl Core {
            #[doc = $doc]
            pub fn $cached(&self, flow: String) -> Option<$record> {
                self.$cached_erp(flow, None)
            }

            #[doc = concat!("Fetch for the page watch; see [`Core::", stringify!($cached), "`].")]
            pub async fn $fetch(&self, flow: String) -> Result<$record, CoreError> {
                self.require_scope(&mmate_domain::client_config::page_scope($spec.name))?;
                self.$fetch_erp(flow, None).await
            }
        }
    };
}

erp_watch_wrappers!(
    "The saved dashboard for the page watch: the bridge envelope under this identity's stored current term, or the termless `~current` bucket when none is stored.",
    cached_dashboard,
    fetch_dashboard,
    ErpDashboard,
    DASHBOARD,
    cached_erp_dashboard,
    fetch_erp_dashboard,
    term
);
erp_watch_wrappers!(
    "The saved exam registration for the page watch: the bridge envelope under this identity's stored current term, or the termless `~current` bucket when none is stored.",
    cached_exam_registration,
    fetch_exam_registration,
    ErpExamRegistration,
    EXAM_REGISTRATION,
    cached_erp_exam_registration,
    fetch_erp_exam_registration,
    term
);
erp_watch_wrappers!(
    "The saved admit card for the page watch: the bridge envelope under this identity's stored current term, or the termless `~current` bucket when none is stored; an empty record with no download is the legitimate no-card-yet state.",
    cached_admit_card,
    fetch_admit_card,
    ErpAdmitCard,
    ADMIT_CARD,
    cached_erp_admit_card,
    fetch_erp_admit_card,
    term
);
erp_watch_wrappers!(
    "The saved student detail for the page watch: the global bridge envelope, generic sections verbatim.",
    cached_student_detail,
    fetch_student_detail,
    ErpStudentDetail,
    STUDENT_DETAIL,
    cached_erp_student_detail,
    fetch_erp_student_detail,
    global
);
erp_watch_wrappers!(
    "The saved course-registered page for the page watch: the bridge envelope under this identity's stored current term, or the termless `~current` bucket when none is stored; the Registration Slip is a flag only, never a URL.",
    cached_course_registered,
    fetch_course_registered,
    ErpCourseRegistered,
    COURSE_REGISTERED,
    cached_erp_course_registered,
    fetch_erp_course_registered,
    term
);
erp_watch_wrappers!(
    "The saved OD records for the page watch: the bridge envelope under this identity's stored current term, or the termless `~current` bucket when none is stored; status stays verbatim and unclassified.",
    cached_od_records,
    fetch_od_records,
    ErpOdRecords,
    OD_RECORDS,
    cached_erp_od_records,
    fetch_erp_od_records,
    term
);
erp_watch_wrappers!(
    "The saved placements for the page watch: the global bridge envelope, salary verbatim as printed.",
    cached_placements,
    fetch_placements,
    ErpPlacements,
    PLACEMENT,
    cached_erp_placements,
    fetch_erp_placements,
    global
);
erp_watch_wrappers!(
    "The saved assignments count for the page watch: the bridge envelope under this identity's stored current term, or the termless `~current` bucket when none is stored; an unshown count is `None`, never 0.",
    cached_assignments,
    fetch_assignments,
    ErpAssignments,
    ASSIGNMENTS,
    cached_erp_assignments,
    fetch_erp_assignments,
    term
);
erp_watch_wrappers!(
    "The saved mentor tab for the page watch: the global bridge envelope, generic sections verbatim.",
    cached_mentor,
    fetch_mentor,
    ErpMentor,
    MENTOR,
    cached_erp_mentor,
    fetch_erp_mentor,
    global
);
erp_watch_wrappers!(
    "The saved feedback table for the page watch: the bridge envelope under this identity's stored current term, or the termless `~current` bucket when none is stored; read side only.",
    cached_feedback,
    fetch_feedback,
    ErpFeedback,
    FEEDBACK,
    cached_erp_feedback,
    fetch_erp_feedback,
    term
);
erp_watch_wrappers!(
    "The saved grievance history for the page watch: the bridge envelope under this identity's stored current term, or the termless `~current` bucket when none is stored; read side only.",
    cached_grievance_history,
    fetch_grievance_history,
    ErpGrievanceHistory,
    GRIEVANCE_HISTORY,
    cached_erp_grievance_history,
    fetch_erp_grievance_history,
    term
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
                .read_erp_record(&TIMETABLE, term, timetable_record, |record, stamp| {
                    record.fetched_at_unix = stamp
                })
                .map(|mut timetable| {
                    if let Some(registered) = self.read_erp_record(
                        &COURSE_REGISTERED,
                        term,
                        course_registered_record,
                        |record, stamp| record.fetched_at_unix = stamp,
                    ) {
                        fill_timetable_course_names(&mut timetable, &registered);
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
        self.fetch_erp_record(
            flow,
            "fetch_erp_timetable",
            &TIMETABLE,
            term,
            |flow| self.cached_erp_timetable(flow, term),
            |payload| {
                let mut timetable = timetable_record(payload);
                if let Some(registered) = self.read_erp_record(
                    &COURSE_REGISTERED,
                    term,
                    course_registered_record,
                    |record, stamp| record.fetched_at_unix = stamp,
                ) {
                    fill_timetable_course_names(&mut timetable, &registered);
                }
                timetable
            },
            |record, stamp| record.fetched_at_unix = stamp,
        )
        .await
    }

    /// The saved timetable for the page watch: the bridge envelope
    /// under this identity's stored current term (see
    /// [`Core::erp_current_term`]), or the termless `~current`
    /// bucket when no term is stored (a term with no envelope
    /// falls back to it) — never a guessed term, never the legacy
    /// page cache.
    pub fn cached_timetable(&self, flow: String) -> Option<ErpTimetable> {
        let term = self.erp_current_term();
        self.cached_erp_timetable(flow, term.as_ref())
    }

    /// Fetch for the page watch; see [`Core::cached_timetable`]. The
    /// demo account answers from its seeded envelope; a real
    /// account refuses honestly until the session is live.
    pub async fn fetch_timetable(&self, flow: String) -> Result<ErpTimetable, CoreError> {
        // A remote-config pause on this page (or all ERP) refuses
        // before anything else, as the legacy fetch did; the cached
        // envelope still renders. Demo is exempt inside the check.
        self.require_scope(&mmate_domain::client_config::page_scope(TIMETABLE.name))?;
        let term = self.erp_current_term();
        self.fetch_erp_timetable(flow, term.as_ref()).await
    }

    /// `count` agenda days from epoch day `from_day` (local), built
    /// from the clean timetable's weekly slots alone: every class is
    /// held, with no academic-calendar mark, attendance posting or
    /// exam paper filled in — those joins were the legacy agenda's,
    /// and their pages have not swapped yet. Slots without a parsed
    /// start/end cannot sit on a day and are left out, never timed
    /// by guessing. Empty when no timetable is saved.
    pub fn timetable_days(
        &self,
        flow: String,
        from_day: i32,
        count: i32,
    ) -> Vec<erp_analytics::records::TimetableDay> {
        use erp_analytics::records::{ClassDay, ClassKind, ClassSlot, DayClass, TimetableDay};
        let Some(timetable) = self.cached_timetable(flow) else {
            return Vec::new();
        };
        let weekday = |label: &str| match label {
            "Mon" => Some(0),
            "Tue" => Some(1),
            "Wed" => Some(2),
            "Thu" => Some(3),
            "Fri" => Some(4),
            "Sat" => Some(5),
            "Sun" => Some(6),
            _ => None,
        };
        let slots: Vec<ClassSlot> = timetable
            .slots
            .iter()
            .filter_map(|slot| {
                Some(ClassSlot {
                    day: weekday(&slot.weekday)?,
                    start: i32::from(slot.start_min?),
                    end: i32::from(slot.end_min?),
                    code: slot.course_code.clone(),
                    name: slot
                        .course_name
                        .clone()
                        .unwrap_or_else(|| slot.course_code.clone()),
                    // The clean record carries no theory/lab kind;
                    // the ERP code suffix is the only printed kind
                    // signal (`…L` lab, `…T` theory), anything else
                    // reads theory rather than inventing a lab.
                    kind: if slot.course_code.ends_with('L') {
                        ClassKind::Lab
                    } else {
                        ClassKind::Theory
                    },
                    room: String::new(),
                    block: String::new(),
                    slot: slot.slot_label.clone(),
                    faculty: String::new(),
                    credits: None,
                })
            })
            .collect();
        (0..count.max(0))
            .map(|offset| {
                let day = from_day.saturating_add(offset);
                // Epoch day 0 (1970-01-01) was a Thursday (Mon=0 → 3).
                let day_weekday = (i64::from(day) + 3).rem_euclid(7) as i32;
                let mut classes: Vec<DayClass> = slots
                    .iter()
                    .filter(|slot| slot.day == day_weekday)
                    .map(|slot| DayClass {
                        slot: slot.clone(),
                        state: ClassDay::Held,
                        last_class: false,
                        posted: None,
                    })
                    .collect();
                classes.sort_by_key(|class| (class.slot.start, class.slot.end));
                TimetableDay {
                    day,
                    classes,
                    mark: None,
                    title: None,
                    named: false,
                    is_lab_fat: false,
                    holds_theory: true,
                    last_class_day: false,
                    papers: Vec::new(),
                    class_days_left: 0,
                    upcoming_exam: None,
                }
            })
            .collect()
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
