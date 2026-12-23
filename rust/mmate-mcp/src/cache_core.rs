//! The real, cache-backed [`CoreData`]: read-only over the
//! `erp_bridge` envelope files the app already synced.
//!
//! On-disk contract (owned by `mmate-core`'s `erp_bridge::cache_io`,
//! mirrored here as a reader only — this crate never writes, creates,
//! renames or deletes a cache file, and `clippy.toml` bans the write
//! spellings):
//!
//! ```text
//! <data_dir>/erp-pages/real/<session>/<semester>/<cache_file>   term-scoped
//! <data_dir>/erp-pages/real/~current/<cache_file>               term-scoped, termless
//! <data_dir>/erp-pages/real/<cache_file>                        global
//! <data_dir>/erp-pages/real/<session>/<semester>/<stem>/<arg>.json  popups
//! <data_dir>/erp-pages/real/~current/<stem>/<arg>.json          popups, termless
//! <data_dir>/erp-pages/demo/…                                   demo mirror
//! ```
//!
//! Each file is one stamped JSON envelope
//! `{ page, stamp: { term, generation, fetched_at_unix,
//! schema_version }, owner, payload }`, where `payload` is the
//! page's typed `erp-proto` shape and `owner` is the fetching
//! student's owner stamp (a SHA-256 hash of the username, never
//! the username itself). Beside the envelopes, the namespace root
//! holds the app's current-term record `current-term.json`
//! (`{"version":1,"session":…,"semester":…,"owner":…}`), written
//! by the core with the same stamp: it is this reader's owner
//! manifest, the app's declaration of whose cache this tree is.
//! Page names, cache paths, schema versions and
//! freshness TTLs all come from the `erp-proto` page registry
//! ([`PageSpec`]), never from literals here, so this read path cannot
//! drift from the app's cache format: a schema bump in `erp-proto`
//! makes old envelopes refuse here exactly as they refuse in the app.
//! The envelope decode itself is this module's own (the bridge's
//! `decode_cache` lives in `mmate-core`, whose graph — transport,
//! credential custody — must never enter this crate).
//!
//! Honesty rules, same as the mock core's contract but with real data:
//!
//! - **Owner-stamped, term never a gate.** This server knows no
//!   username and holds no credential. When the owner manifest
//!   (`current-term.json`) is present, every envelope is bound to
//!   it: a differing `owner` stamp is `cache_unavailable`, exactly
//!   as the app refuses another student's envelope, and a corrupt,
//!   unstamped or wrong-version manifest verifies nobody. When
//!   the manifest is simply absent — discovery has not labelled
//!   the term yet — the term must not gate the cache: global pages
//!   and termless `~current` term-scoped pages stay readable,
//!   bound to the envelope's own owner stamp, which must be
//!   present and well-formed (an unstamped pre-stamping orphan
//!   still refuses). The stamp itself is never emitted in any
//!   answer or error.
//! - **Absent cache is unavailable, never mock.** A page with no
//!   envelope (not synced yet, corrupt, wrong page/schema, a
//!   different known term, or unreadable) is a
//!   structured `cache_unavailable` error. It is never replaced by
//!   invented data, an empty list or zeroed numbers: "we do not know"
//!   and "the ERP printed nothing" are different answers, and only a
//!   present envelope may claim the second.
//! - **Freshness from the stamp.** Every snapshot carries
//!   `source: cache`, the envelope's `fetched_at_unix`, its age at
//!   call time, and `stale` once past the page's registry TTL. A tool
//!   that merges several envelopes (exam schedule + registration,
//!   fees ledgers, attendance-history popups, marks detail popups)
//!   stamps the oldest fetch and is stale if any part is: the merged
//!   answer is only as fresh as its stalest input. Stale data is
//!   returned flagged, never hidden and never presented as current.
//! - **Whitelist output.** Payloads are decoded into their typed
//!   `erp-proto` shapes and re-emitted field by field in the mock
//!   core's documented shapes (minus `demo`), so nothing unlisted can
//!   ride through: `profile` stays the redacted
//!   name/branch/semester subset (PRN/email/phone/division/batch/
//!   `extra` are decoded only to be dropped), a notice attachment's
//!   URL is always withheld (`url: null`, downloads stay in the app —
//!   a session href or payment link in a tampered cache therefore
//!   cannot leave through MCP), admit-card `extra` columns are
//!   dropped, and exam-registration `extra` entries whose label
//!   looks credential/payment-shaped are dropped. The payload's own
//!   `fetched_at_unix` is stripped: the freshness envelope owns fetch
//!   time. There is no payment, write or credential surface here, as
//!   anywhere in this crate (PLAN.md section 4d/4e); fees are printed
//!   balances only, and the hostel ledger is never read or served
//!   while its page stays disabled in the registry: until a
//!   non-payment read source is verified and the registry enables
//!   it, a present `hostel_fees` envelope proves nothing about its
//!   provenance (it could only have come from the excluded payment
//!   page or a planted file), so `hostel` is always null with an
//!   honest note and the envelope is not even opened.
//! - **Demo namespace is demo.** Pointing this core at the `demo`
//!   namespace (the app's fictional-data mirror) makes
//!   [`CoreData::is_mock`] true, stamps `source: mock` and injects
//!   `demo: true`, so demo envelopes can exercise the real read path
//!   without ever passing as a real student's data. The `real`
//!   namespace is the default and the only one the binary serves
//!   without an explicit `--demo-namespace` flag.
//!
//! No network, no login, no credentials: a tool call reads files the
//! app synced earlier, on the student's own machine, over local
//! stdio. Any hosted/remote variant is decision gate D3, undecided
//! and not built here.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use erp_proto::cache_guard::PageStamp;
use erp_proto::pagespec::{
    ADMIT_CARD, ATTENDANCE, ATTENDANCE_HISTORY, COURSE_REGISTERED, DASHBOARD, EXAM_REGISTRATION,
    EXAM_SCHEDULE, FEES, HOLIDAYS, INTERNAL_MARKS, INTERNAL_MARKS_DETAIL, NOTICES, PLACEMENT,
    PROFILE, PageSpec, Query, RESULTS, TIMETABLE,
};
use erp_proto::term::TermKey;
use erp_proto::types::{
    AttendanceEntry, AttendanceStatus, CourseType, ExamRegistrationKind, FeeKind, FeeStatus,
    LabelValue, Weekday,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::core::{AttendanceHistoryArgs, CoreData, DataSource, Freshness, NoticesArgs, Snapshot};
use crate::error::CoreError;

/// Cache root under the app data folder, sibling of the legacy ERP
/// `pages/` tree. Mirrors `erp_bridge::cache_io::ERP_CACHE_ROOT`; the
/// two must never drift (a rename there is a cache-format change, and
/// this reader would then honestly report every page unavailable
/// rather than read the wrong tree).
const ERP_CACHE_ROOT: &str = "erp-pages";

/// The app's current-term record inside each namespace root,
/// mirroring `erp_bridge::cache_io::CURRENT_TERM_FILE`. The core
/// writes it owner-stamped (`{"version":1,"session":…,
/// "semester":…,"owner":…}`); here it doubles as the owner
/// manifest every envelope is verified against (see module docs).
/// The name is reserved in the bridge — no page envelope may land
/// on it — so reading it can never be reading a page.
const CURRENT_TERM_FILE: &str = "current-term.json";

/// Read cap for the current-term record, matching the bridge's:
/// two short labels plus a 64-hex owner stamp, ~200 bytes. Past
/// this it is corrupt and verifies nobody.
const MAX_CURRENT_TERM_BYTES: u64 = 2048;

/// Read cap for one envelope, matching the bridge cache I/O cap: a
/// restored/tampered file far past this is corrupt (= unavailable),
/// not an unbounded allocation.
const MAX_ENVELOPE_BYTES: u64 = 32 << 20;

/// Cap on popup files aggregated by one `attendance_history` call
/// (one file per course). Past this the cache is not a plausible
/// course set; refusing beats silently truncating history.
const MAX_POPUP_FILES: usize = 512;

/// Aggregate byte budget across every popup envelope one call
/// aggregates (attendance-history popups, internal-marks detail
/// popups). The per-file cap alone allowed 512 popups x 32 MiB =
/// 16 GiB of reads/decodes in one tool call from a restored or
/// tampered cache; the aggregate is the budget that actually
/// bounds memory. Two maximal envelopes' worth is far past any
/// real course set's popups.
const MAX_POPUP_AGGREGATE_BYTES: u64 = 64 << 20;

/// Cap on history entries one `attendance_history` call aggregates
/// before sorting/`limit`: byte budget alone still lets millions
/// of tiny entries expand into the response `Value` tree.
const MAX_HISTORY_ENTRIES: usize = 100_000;

/// IST offset from UTC in seconds (no DST). The ERP, its timetable
/// weekdays and "today" are IST concepts; the student's machine clock
/// timezone is not consulted.
const IST_OFFSET_SECONDS: u64 = 5 * 3_600 + 1_800;

/// Which student's cache a file belongs to, mirroring the bridge's
/// structural namespaces: distinct directories, so demo data can
/// never be read as real data (or the reverse) whatever page/term a
/// caller passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CacheNamespace {
    /// The signed-in student's real synced cache. The default.
    #[default]
    Real,
    /// The app's fictional demo mirror. Serving it is demo mode:
    /// disclosed at `initialize`, `demo: true` in every payload,
    /// `source: mock` in every freshness stamp.
    Demo,
}

impl CacheNamespace {
    fn segment(self) -> &'static str {
        match self {
            CacheNamespace::Real => "real",
            CacheNamespace::Demo => "demo",
        }
    }

    fn is_demo(self) -> bool {
        matches!(self, CacheNamespace::Demo)
    }
}

/// One stored envelope, decoded. The wire shape is the bridge's
/// `ErpCacheEnvelope<T>`; unknown fields are ignored on decode and
/// never re-emitted (output is whitelist-built per tool).
#[derive(Deserialize)]
struct Envelope<T> {
    page: String,
    stamp: PageStamp,
    /// Hash of the username this envelope was fetched for (the
    /// bridge's `owner_stamp`), never the username itself and
    /// never a credential. `None` only in envelopes written
    /// before owner stamping; those verify against nobody and
    /// are refused like another student's (see module docs).
    #[serde(default)]
    owner: Option<String>,
    payload: T,
}

/// The current-term record, decoded: the bridge's `CurrentTerm`
/// wire shape. Labels go through [`TermKey::new`] on read, so a
/// corrupt or hand-edited file verifies nobody, never a smuggled
/// path; the owner stamp is the manifest half this reader binds
/// envelopes to.
#[derive(Deserialize)]
struct CurrentTerm {
    version: u32,
    session: String,
    semester: String,
    #[serde(default)]
    owner: Option<String>,
}

/// Whether `stamp` has the owner stamp's exact shape: the bridge
/// hashes with SHA-256 and hex-encodes, so a stamp is 64
/// lowercase hex characters. Anything else (empty, truncated,
/// a username typed in by hand) is not a stamp the app wrote,
/// and two such non-stamps must never "match" each other into
/// serving a cache.
fn is_owner_stamp(stamp: &str) -> bool {
    stamp.len() == 64
        && stamp
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The owner a current-term record vouches for, or `None` when it
/// vouches for nobody: corrupt JSON, a version this build does
/// not know, labels [`TermKey`] refuses, or a missing/malformed
/// owner stamp. Pure: no filesystem, unit-tested. Mirrors the
/// bridge's `current_term` filters, with the reader's own student
/// replaced by "a stamp must be present and well-formed".
fn manifest_owner(bytes: &[u8]) -> Option<String> {
    let stored: CurrentTerm = serde_json::from_slice(bytes).ok()?;
    if stored.version != 1 {
        return None;
    }
    TermKey::new(stored.session, stored.semester).ok()?;
    stored.owner.filter(|owner| is_owner_stamp(owner))
}

fn unavailable(what: &str, detail: impl Into<String>) -> CoreError {
    CoreError::CacheUnavailable {
        what: what.to_string(),
        detail: detail.into(),
    }
}

fn system_now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// The cache-backed core. Construct with the app's data directory
/// (the folder containing `erp-pages/`) and, when known, the
/// current term for term-scoped pages; global pages (fees,
/// notices, profile, placements, holidays) read without one, and
/// term-scoped pages read termless from the `~current` bucket
/// when no term is configured — the label never gates the cache.
/// The term is explicit, never guessed from the cache tree:
/// archived terms sit beside the current one, and picking
/// whichever envelope is newest would silently serve an archived
/// term as current whenever the current term has not synced yet.
/// The owner is never a constructor
/// argument either: it is read from the app's own manifest in
/// the cache tree on every envelope read (module docs), so this
/// core cannot be pointed at one student's tree while claiming
/// another's identity.
#[derive(Clone)]
pub struct CacheCore {
    data_dir: PathBuf,
    namespace: CacheNamespace,
    term: Option<TermKey>,
    clock: fn() -> u64,
}

/// Redacted: `data_dir` can carry the student's username and the
/// term labels their session; a stray `{:?}` in a log must show
/// neither (the binary's launch log prints mode/counts only).
impl std::fmt::Debug for CacheCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CacheCore")
            .field("data_dir", &"<redacted>")
            .field("namespace", &self.namespace)
            .field("term_configured", &self.term.is_some())
            .finish()
    }
}

impl CacheCore {
    /// Real-namespace core over `data_dir`, wall clock for ages.
    pub fn new(data_dir: impl Into<PathBuf>, term: Option<TermKey>) -> Self {
        Self {
            data_dir: data_dir.into(),
            namespace: CacheNamespace::Real,
            term,
            clock: system_now_unix,
        }
    }

    /// Serve the demo namespace instead (demo mode; see module docs).
    pub fn with_namespace(mut self, namespace: CacheNamespace) -> Self {
        self.namespace = namespace;
        self
    }

    /// Inject the clock (unix seconds). Tests pin it so age/stale/
    /// today answers are deterministic; production keeps the wall
    /// clock from [`CacheCore::new`].
    pub fn with_clock(mut self, clock: fn() -> u64) -> Self {
        self.clock = clock;
        self
    }

    pub fn namespace(&self) -> CacheNamespace {
        self.namespace
    }

    pub fn term(&self) -> Option<&TermKey> {
        self.term.as_ref()
    }

    fn namespace_root(&self) -> PathBuf {
        self.data_dir
            .join(ERP_CACHE_ROOT)
            .join(self.namespace.segment())
    }

    /// The exact file for `spec` under `query`, derived from the
    /// registry spec — never from a caller-supplied string — and
    /// re-rooted under the namespace, segment by segment, exactly as
    /// the bridge cache I/O derives it. Segments are re-validated
    /// even though the spec escapes them: this is the last point
    /// before a path reaches the disk, and a future spec change must
    /// not be able to aim a read outside the namespace root.
    #[allow(
        clippy::disallowed_methods,
        reason = "symlink_metadata only refuses symlinked components below the \
                  data dir; it reads no file content and opens nothing"
    )]
    fn path_for<T>(&self, spec: &PageSpec<T>, query: &Query<'_>) -> Result<PathBuf, CoreError> {
        // No term gate: a term-scoped spec with no configured term
        // addresses the registry's `~current` bucket, exactly where
        // the app files it before discovery labels the term.
        let spec_path = spec.cache_path(query).map_err(|_| {
            // The registry refused the query (an argument too long for
            // a cache path segment, …). The argument value is never
            // echoed: it is client-controlled.
            CoreError::InvalidArgument {
                detail: format!("arguments cannot address the cached {} page", spec.name),
            }
        })?;
        let below = spec_path.strip_prefix("pages/").filter(|below| {
            !below.is_empty()
                && below.split('/').all(|segment| {
                    !segment.is_empty()
                        && segment != "."
                        && segment != ".."
                        && !segment.chars().any(|ch| ch.is_control() || ch == '\\')
                })
        });
        let Some(below) = below else {
            return Err(unavailable(
                spec.name,
                "the page registry produced an unusable cache path",
            ));
        };
        let mut path = self.namespace_root();
        for segment in below.split('/') {
            path.push(segment);
        }
        // No symlink components below the data directory the
        // student pointed at (the data dir itself may legitimately
        // be a symlink): `erp-pages/real` linked at the demo tree
        // would serve demo envelopes as real, and a linked term or
        // popup directory would read outside the namespace root
        // this path was just validated under. The final file is
        // checked the same way in `read_at`. (A local attacker who
        // can swap components mid-call is out of scope; this stops
        // a restored/tampered cache tree from redirecting reads.)
        let mut component = self.data_dir.clone();
        let mut components = vec![ERP_CACHE_ROOT, self.namespace.segment()];
        components.extend(below.split('/'));
        for (index, segment) in components.iter().enumerate() {
            component.push(segment);
            let is_final = index + 1 == components.len();
            if !is_final
                && std::fs::symlink_metadata(&component)
                    .is_ok_and(|meta| meta.file_type().is_symlink())
            {
                return Err(unavailable(
                    spec.name,
                    "the cached envelope path crosses a symbolic link and \
                     cannot be trusted; sync again in MITAOE Mate",
                ));
            }
        }
        Ok(path)
    }

    fn query(&self) -> Query<'_> {
        Query {
            term: self.term.as_ref(),
            args: &[],
            discovered_href: None,
        }
    }

    /// The owner stamp this namespace's manifest vouches for:
    /// `current-term.json` in the namespace root, read with the
    /// same discipline as an envelope (no symlink components
    /// below the data dir, regular file only, capped read).
    /// `Ok(None)` only when the manifest is absent — discovery
    /// has not labelled the term yet, so the envelope's own
    /// stamp binds it instead (module docs). A present but
    /// symlinked, oversize, corrupt, wrong-version or unstamped
    /// manifest is `cache_unavailable` for `page`: it verifies
    /// nobody, and falling back past it would serve a cache the
    /// app itself refuses. The stamp is returned for comparison
    /// only; it is never put in an error, a log or an answer.
    #[allow(
        clippy::disallowed_methods,
        reason = "symlink_metadata only refuses a symlinked manifest path \
                  before the capped File::open; it reads no file content"
    )]
    fn expected_owner(&self, page: &'static str) -> Result<Option<String>, CoreError> {
        let unverified = || {
            unavailable(
                page,
                "the cache owner record is missing or unusable, so this \
                 cache cannot be verified as the current student's; open \
                 MITAOE Mate and sync, then retry",
            )
        };
        // No symlink components below the data directory, exactly
        // as `path_for` refuses them for envelopes: a manifest
        // linked in from another tree would vouch for that tree's
        // student over this one's envelopes (or the reverse).
        let mut component = self.data_dir.clone();
        for segment in [ERP_CACHE_ROOT, self.namespace.segment(), CURRENT_TERM_FILE] {
            component.push(segment);
            match std::fs::symlink_metadata(&component) {
                Ok(meta) if !meta.file_type().is_symlink() => {}
                // Absent manifest (or absent tree above it): the
                // termless case, bound by the envelope's own stamp.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Ok(None);
                }
                _ => return Err(unverified()),
            }
        }
        // The final component must be a regular file: a FIFO or
        // device at the manifest path would block the open/read.
        match std::fs::symlink_metadata(&component) {
            Ok(meta) if meta.file_type().is_file() => {}
            _ => return Err(unverified()),
        }
        let file = match File::open(&component) {
            Ok(file) => file,
            // Raced deletion between the metadata check and the
            // open is the absent case, not a corrupt manifest.
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(_) => return Err(unverified()),
        };
        let mut bytes = Vec::new();
        // Capped read: one byte past the cap proves oversize
        // without allocating the whole tampered file.
        if file
            .take(MAX_CURRENT_TERM_BYTES + 1)
            .read_to_end(&mut bytes)
            .is_err()
            || bytes.len() as u64 > MAX_CURRENT_TERM_BYTES
        {
            return Err(unverified());
        }
        manifest_owner(&bytes).map(Some).ok_or_else(unverified)
    }

    /// Decodes one envelope's JSON for `spec`, refusing corrupt
    /// bytes, a different page, a stale parser schema, a
    /// different known term's payload, or another student's owner
    /// stamp — the bridge `decode_cache_owned` rules, re-owned
    /// here (see module docs). `expected_owner` is the manifest's
    /// stamp when a manifest exists; `None` (manifest absent)
    /// binds the envelope to its own stamp, which must then be
    /// present and well-formed. An unstamped envelope refuses
    /// either way. Pure: no filesystem, unit-tested.
    fn decode<T: DeserializeOwned>(
        &self,
        spec: &PageSpec<T>,
        json_text: &str,
        expected_owner: Option<&str>,
    ) -> Result<Envelope<T>, CoreError> {
        let envelope: Envelope<T> = serde_json::from_str(json_text).map_err(|_| {
            unavailable(
                spec.name,
                "the cached envelope is corrupt or not in the expected shape; \
                 sync again in MITAOE Mate",
            )
        })?;
        if envelope.page != spec.name {
            return Err(unavailable(
                spec.name,
                "the cached envelope belongs to a different page; sync again \
                 in MITAOE Mate",
            ));
        }
        if envelope.stamp.schema_mismatch(spec.schema_version) {
            return Err(unavailable(
                spec.name,
                format!(
                    "the cached envelope uses schema {} but this server expects {}; \
                     sync again in MITAOE Mate",
                    envelope.stamp.schema_version, spec.schema_version
                ),
            ));
        }
        // Only two known, different labels refuse: a `~current`
        // envelope (stamp term `None`) read with a configured
        // term, and a labelled envelope read termless, are both
        // the current data with the label present or pending —
        // the label never gates.
        if spec.term_scoped
            && let (Some(stamped), Some(configured)) =
                (envelope.stamp.term.as_ref(), self.term.as_ref())
            && stamped != configured
        {
            return Err(unavailable(
                spec.name,
                "the cached envelope belongs to another term; sync the current \
                 term in MITAOE Mate",
            ));
        }
        // Owner last, mirroring the bridge: page/schema/term say
        // what this envelope claims to be, the stamp says whose
        // it is. With a manifest, the stamp must match it; without
        // one, the envelope's own stamp must be well-formed.
        // Neither stamp value is echoed in the refusal.
        let owner_ok = match expected_owner {
            Some(expected) => envelope.owner.as_deref() == Some(expected),
            None => envelope.owner.as_deref().is_some_and(is_owner_stamp),
        };
        if !owner_ok {
            return Err(unavailable(
                spec.name,
                "the cached envelope belongs to a different student account; \
                 open MITAOE Mate, sign in and sync, then retry",
            ));
        }
        Ok(envelope)
    }

    /// Reads and decodes the envelope at `path` for `spec`:
    /// `Ok(None)` only when the file is absent. A present but
    /// unreadable/oversize/non-UTF-8/corrupt file is an error, never
    /// absence — presenting "not synced yet" for a cache that exists
    /// but cannot be trusted would misdirect the student, and
    /// presenting its numbers would be worse.
    fn read_at<T: DeserializeOwned>(
        &self,
        spec: &PageSpec<T>,
        path: &Path,
    ) -> Result<Option<Envelope<T>>, CoreError> {
        Ok(self
            .read_at_capped(spec, path, MAX_ENVELOPE_BYTES)?
            .map(|(envelope, _bytes)| envelope))
    }

    /// [`CacheCore::read_at`] with a caller byte cap (the aggregate
    /// popup budget), returning the bytes consumed. Only a regular
    /// file is read: a symlink could aim the read at the demo tree
    /// or another student's backup, and a FIFO/device would block
    /// `File::open`/read forever, hanging the session on one
    /// tampered cache entry.
    #[allow(
        clippy::disallowed_methods,
        reason = "symlink_metadata only refuses symlink/FIFO/device envelopes \
                  before the capped File::open; it reads no file content"
    )]
    fn read_at_capped<T: DeserializeOwned>(
        &self,
        spec: &PageSpec<T>,
        path: &Path,
        cap: u64,
    ) -> Result<Option<(Envelope<T>, u64)>, CoreError> {
        match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_file() => {}
            Ok(_) => {
                return Err(unavailable(
                    spec.name,
                    "the cached envelope is not a regular file and cannot be \
                     trusted; sync again in MITAOE Mate",
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => {
                return Err(unavailable(
                    spec.name,
                    "the cached envelope could not be read; check the cache \
                     directory this server was started with",
                ));
            }
        }
        // A present envelope is served only under a verified
        // owner: the manifest is re-read for every envelope, so
        // a student switch landing mid-merge (popups, joined
        // pages) mismatches the next envelope instead of mixing
        // two students into one answer; an absent manifest binds
        // each envelope to its own well-formed stamp instead.
        // Absence above stays
        // `Ok(None)` — no envelope, nothing to verify, and the
        // optional-page absence semantics are unchanged.
        let expected_owner = self.expected_owner(spec.name)?;
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => {
                return Err(unavailable(
                    spec.name,
                    "the cached envelope could not be read; check the cache \
                     directory this server was started with",
                ));
            }
        };
        let cap = cap.min(MAX_ENVELOPE_BYTES);
        let mut bytes = Vec::new();
        // Capped read: one byte past the cap proves oversize without
        // ever allocating the whole tampered file.
        let read_result = file.take(cap + 1).read_to_end(&mut bytes);
        if read_result.is_err() {
            return Err(unavailable(
                spec.name,
                "the cached envelope could not be read; check the cache \
                 directory this server was started with",
            ));
        }
        if bytes.len() as u64 > cap {
            return Err(unavailable(
                spec.name,
                if cap < MAX_ENVELOPE_BYTES {
                    "the cached popups together exceed the aggregate size \
                     budget and cannot be trusted; sync again in MITAOE Mate"
                } else {
                    "the cached envelope is oversize and cannot be trusted; sync \
                     again in MITAOE Mate"
                },
            ));
        }
        let consumed = bytes.len() as u64;
        let json_text = String::from_utf8(bytes).map_err(|_| {
            unavailable(
                spec.name,
                "the cached envelope is corrupt (not UTF-8); sync again in \
                 MITAOE Mate",
            )
        })?;
        self.decode(spec, &json_text, expected_owner.as_deref())
            .map(|envelope| Some((envelope, consumed)))
    }

    /// The envelope for `spec` under `query`, or `Ok(None)` when
    /// absent. See [`CacheCore::read_at`] for the error rules.
    fn read<T: DeserializeOwned>(
        &self,
        spec: &PageSpec<T>,
        query: &Query<'_>,
    ) -> Result<Option<Envelope<T>>, CoreError> {
        let path = self.path_for(spec, query)?;
        self.read_at(spec, &path)
    }

    /// Like [`CacheCore::read`], but absence is `cache_unavailable`:
    /// the page has not synced, so the honest answer is "unknown",
    /// never an empty/zeroed payload.
    fn read_required<T: DeserializeOwned>(
        &self,
        spec: &PageSpec<T>,
        query: &Query<'_>,
    ) -> Result<Envelope<T>, CoreError> {
        self.read(spec, query)?.ok_or_else(|| {
            unavailable(
                spec.name,
                "no cached data for this page yet; open MITAOE Mate and sync, \
                 then retry",
            )
        })
    }

    /// Optional secondary read (course-name join, dashboard for
    /// today): absent, corrupt or unaddressable all degrade to
    /// `None`, because the primary answer stays honest without it
    /// (a null course name, a weekly-timetable derivation). Primary
    /// data never goes through here.
    fn read_optional<T: DeserializeOwned>(
        &self,
        spec: &PageSpec<T>,
        query: &Query<'_>,
    ) -> Option<Envelope<T>> {
        self.read(spec, query).ok().flatten()
    }

    /// Freshness for a snapshot merged from `parts` (stamp + the
    /// page's registry TTL): oldest fetch wins, stale if any part is
    /// past its TTL at call time. Demo-namespace data stamps
    /// `source: mock` so the server's demo warning fires.
    fn freshness(&self, parts: &[(&PageStamp, u64)]) -> Freshness {
        let now = (self.clock)();
        let source = if self.namespace.is_demo() {
            DataSource::Mock
        } else {
            DataSource::Cache
        };
        if parts.is_empty() {
            // No input envelope: freshness is unknown, never a
            // fabricated "fetched now, age zero" stamp.
            return Freshness {
                source,
                fetched_at_unix: None,
                age_seconds: None,
                stale: true,
            };
        }
        let fetched_at = parts
            .iter()
            .map(|(stamp, _)| stamp.fetched_at_unix)
            .min()
            .unwrap_or(now);
        // Mixed sync generations are a partial sync (erp-proto
        // `mixed_generation`): the merged answer is not one
        // coherent "now", so it flags stale even inside every TTL
        // instead of presenting two sweeps as one. A fetch stamp
        // in the future (past the server's 300 s clock-skew
        // tolerance) likewise cannot read as fresh until that
        // future arrives.
        let mixed_generation = parts
            .iter()
            .any(|(stamp, _)| stamp.generation != parts[0].0.generation);
        let stale = mixed_generation
            || parts.iter().any(|(stamp, ttl)| {
                stamp.fetched_at_unix > now.saturating_add(300)
                    || now.saturating_sub(stamp.fetched_at_unix) >= *ttl
            });
        Freshness {
            source,
            fetched_at_unix: Some(i64::try_from(fetched_at).unwrap_or(i64::MAX)),
            age_seconds: Some(now.saturating_sub(fetched_at)),
            stale,
        }
    }

    /// Wraps whitelist-built `data` with its freshness stamp,
    /// injecting the in-band demo flag for the demo namespace so a
    /// transcript can never pass fictional data off as real.
    fn snapshot(&self, mut data: Value, parts: &[(&PageStamp, u64)]) -> Snapshot {
        if self.namespace.is_demo()
            && let Value::Object(map) = &mut data
        {
            map.insert("demo".to_string(), Value::Bool(true));
        }
        Snapshot::new(data, self.freshness(parts))
    }

    /// Course code → name from Course Registered, for the timetable
    /// joins, with that envelope's stamp. Empty when that page has
    /// not synced (names stay null, never invented). Callers that
    /// actually join a name must fold the stamp into the snapshot
    /// freshness: a merged answer is only as fresh as its stalest
    /// input, and a name joined from a week-old Course Registered
    /// envelope must not ride under the timetable's fresh stamp.
    fn course_names(&self) -> (HashMap<String, String>, Option<PageStamp>) {
        let mut names = HashMap::new();
        let mut stamp = None;
        if let Some(envelope) = self.read_optional(&COURSE_REGISTERED, &self.query()) {
            stamp = Some(envelope.stamp.clone());
            for course in envelope.payload.courses {
                names.insert(course.course_code, course.course_name);
            }
        }
        (names, stamp)
    }
}

/// An `erp-proto` `f32` figure as JSON, rounded to 4 decimal places:
/// the ERP prints 79.2, and emitting the f32's exact f64 expansion
/// (79.19999694824219) would quote false precision the portal never
/// claimed. Non-finite values (corrupt cache) become null, never a
/// number. Absent stays absent — `None` is not zero.
fn f32_json(value: Option<f32>) -> Value {
    match value {
        Some(value) if value.is_finite() => {
            json!((f64::from(value) * 10_000.0).round() / 10_000.0)
        }
        _ => Value::Null,
    }
}

fn weekday_label(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Mon => "Mon",
        Weekday::Tue => "Tue",
        Weekday::Wed => "Wed",
        Weekday::Thu => "Thu",
        Weekday::Fri => "Fri",
        Weekday::Sat => "Sat",
        Weekday::Sun => "Sun",
    }
}

fn weekday_index(weekday: Weekday) -> u64 {
    match weekday {
        Weekday::Mon => 0,
        Weekday::Tue => 1,
        Weekday::Wed => 2,
        Weekday::Thu => 3,
        Weekday::Fri => 4,
        Weekday::Sat => 5,
        Weekday::Sun => 6,
    }
}

/// Weekday (Mon = 0) of a unix timestamp in IST. 1970-01-01 was a
/// Thursday, hence the +3 shift.
fn ist_weekday_index(unix_seconds: u64) -> u64 {
    let ist_days = unix_seconds.saturating_add(IST_OFFSET_SECONDS) / 86_400;
    (ist_days + 3) % 7
}

/// IST calendar-day number of a unix timestamp, for "was this fetched
/// today (IST)?" comparisons without a date library.
fn ist_day_number(unix_seconds: u64) -> u64 {
    unix_seconds.saturating_add(IST_OFFSET_SECONDS) / 86_400
}

fn status_label(status: AttendanceStatus) -> &'static str {
    match status {
        AttendanceStatus::Present => "Present",
        AttendanceStatus::Absent => "Absent",
        AttendanceStatus::Od => "Od",
        AttendanceStatus::Other => "Other",
    }
}

fn course_type_label(course_type: &CourseType) -> &str {
    // `Other` serialises as an object in erp-proto; the MCP shape is
    // always the printed label string, as the mock emits.
    course_type.label()
}

fn registration_kind_label(kind: &ExamRegistrationKind) -> &str {
    match kind {
        ExamRegistrationKind::Regular => "Regular",
        ExamRegistrationKind::Backlog => "Backlog",
        ExamRegistrationKind::Other(label) => label,
    }
}

fn fee_kind_label(kind: FeeKind) -> &'static str {
    match kind {
        FeeKind::Academic => "Academic",
        FeeKind::Hostel => "Hostel",
    }
}

/// One attendance-history entry in the tool shape (the ERP popup is
/// per-course; the tool aggregates, so each entry carries its code).
fn history_entry_json(course_code: &str, entry: &AttendanceEntry) -> Value {
    json!({
        "date": entry.date,
        "course_code": course_code,
        "slot": entry.slot,
        "session_type": entry.session_type,
        "status": status_label(entry.status),
        "label": entry.label,
    })
}

/// Start minute of a slot label (`9:00-10:00`, `09:00 AM-…`), for
/// ordering within a day. Lexicographic slot order put `9:00` after
/// `10:00`, so `limit` kept the earlier class as the "newest".
/// `None` when the label carries no readable start time.
fn slot_start_minutes(slot: Option<&str>) -> Option<u32> {
    let slot = slot?.trim();
    let head = slot.split('-').next().unwrap_or(slot);
    let (hour_text, rest) = head.split_once(':')?;
    let hour: u32 = hour_text.trim().parse().ok()?;
    let minute_text: String = rest
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let minute: u32 = minute_text.parse().ok()?;
    if minute >= 60 {
        return None;
    }
    let upper = head.to_uppercase();
    let hour = if upper.contains("PM") && hour < 12 {
        hour + 12
    } else if upper.contains("AM") && hour == 12 {
        0
    } else {
        hour
    };
    if hour >= 24 {
        return None;
    }
    Some(hour * 60 + minute)
}

/// Effective start minute of a timetable slot: the parser's
/// `start_min` when printed, else the slot label's own start time.
/// Ordering by label alone put a `9:00` slot after `10:00` whenever
/// `start_min` was absent — the same lexicographic trap
/// `slot_start_minutes` exists for in history.
fn slot_effective_start(slot: &erp_proto::types::TimetableSlot) -> u32 {
    slot.start_min
        .map(u32::from)
        .or_else(|| slot_start_minutes(Some(&slot.slot_label)))
        .unwrap_or(u32::MAX)
}

/// Newest-first history order. ISO dates order lexicographically
/// and by slot start within a day; a raw non-ISO ERP date (the
/// parser keeps unparseable dates verbatim) has no known position,
/// so it keeps its ERP order after the dated entries — the same
/// rule `notices` uses — instead of sorting as a fake year and
/// jumping ahead of (or behind) real dates under `limit`.
fn history_entry_order(a: &Value, b: &Value) -> std::cmp::Ordering {
    let a_date = a["date"].as_str().filter(|date| is_iso_date_shape(date));
    let b_date = b["date"].as_str().filter(|date| is_iso_date_shape(date));
    match (a_date, b_date) {
        (Some(a_date), Some(b_date)) => b_date
            .cmp(a_date)
            .then_with(|| {
                slot_start_minutes(b["slot"].as_str()).cmp(&slot_start_minutes(a["slot"].as_str()))
            })
            .then_with(|| b["slot"].as_str().cmp(&a["slot"].as_str())),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// True for a real `YYYY-MM-DD` calendar date (sorting only).
/// Shape alone let `2026-99-99` sort as the newest notice/history
/// entry; month/day ranges (including leap years) are checked so
/// an impossible date is treated as raw/undated, never as newest.
fn is_iso_date_shape(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return false;
    }
    // All-ASCII digits and dashes, so these slices are char-safe.
    let (Ok(year), Ok(month), Ok(day)) = (
        text[0..4].parse::<u32>(),
        text[5..7].parse::<u32>(),
        text[8..10].parse::<u32>(),
    ) else {
        return false;
    };
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days_in_month).contains(&day)
}

/// Exam-registration `extra` columns ride through verbatim except
/// entries whose label looks credential/payment-shaped: those must
/// never leave through MCP, whatever a tampered cache claims the ERP
/// printed. (Admit-card and profile `extra` are dropped wholesale.)
fn extra_json(extra: &[LabelValue]) -> Value {
    // Matched against the label with every non-alphanumeric removed,
    // so spacing/punctuation variants cannot slip past: `Pay URL`,
    // `pay-url` and `pay_url` all normalise to `payurl`. The old
    // raw-substring list let `Pay URL`, `Pay Link`, `OTP`,
    // `Session ID` and `API Key` through, and any URL-shaped value
    // under an innocent label (`Status: https://…/pay`) rode out
    // verbatim — a payment link leaving through MCP.
    const BANNED_LABEL_PARTS: [&str; 36] = [
        "password",
        "passwd",
        "token",
        "cookie",
        "secret",
        "credential",
        "upi",
        "gateway",
        "payment",
        "payurl",
        "paylink",
        "paynow",
        "checkout",
        "apikey",
        "privatekey",
        "bearer",
        "href",
        // Compound spellings the whole-word list below cannot see:
        // `Authorization` is not the word `auth`, and camel-case
        // `SessionID`/`OTPCode`/`PINCode` split into one word.
        "authorization",
        "accesskey",
        "sessionid",
        "otpcode",
        "pincode",
        "cvvcode",
        "authcode",
        // Compound spellings of the short words below, and the
        // other names a credential column goes by.
        "authkey",
        "sessionkey",
        "otpvalue",
        "otpnumber",
        "pinnumber",
        "cvvnumber",
        "passcode",
        "passphrase",
        "private",
        // Personal identifiers are withheld everywhere else in
        // this crate (profile redaction); an extra column must
        // not reintroduce them.
        "email",
        "phone",
        "prn",
    ];
    // Short words matched whole-word only, so `Shipping`/`Author`
    // are not dropped for containing `pin`/`auth`.
    const BANNED_LABEL_WORDS: [&str; 8] =
        ["otp", "pin", "cvv", "auth", "session", "url", "pay", "key"];
    Value::Array(
        extra
            .iter()
            .filter(|field| {
                let label = field.label.to_lowercase();
                let normalised: String = label.chars().filter(|c| c.is_alphanumeric()).collect();
                let words: Vec<&str> = label
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|word| !word.is_empty())
                    .collect();
                let value = field.value.trim().to_lowercase();
                // Scheme-less links (`pay.example.invalid/now`) and
                // bearer credentials under an innocent label rode
                // out verbatim: only `://`/`www.` values were
                // treated as URL-shaped, and the value itself was
                // never checked for credential shape.
                let url_shaped = value.contains("://")
                    || value.starts_with("www.")
                    || (!value.chars().any(char::is_whitespace)
                        && value.contains('.')
                        && value.contains('/'));
                let credential_shaped = value == "bearer" || value.starts_with("bearer ");
                // An email address, a JWT, or a bare host name
                // under an innocent label is personal/credential/
                // payment-shaped whatever the label claims. (A
                // dotted non-host value like `B.Tech` stays: its
                // last label is not a known TLD.)
                let email_shaped = value.contains('@')
                    && value
                        .rsplit('@')
                        .next()
                        .is_some_and(|host| host.contains('.'));
                let jwt_shaped = value.starts_with("eyj") && value.matches('.').count() >= 2;
                let host_shaped = !value.chars().any(char::is_whitespace)
                    && value.rsplit('.').next().is_some_and(|tld| {
                        matches!(
                            tld,
                            "com"
                                | "in"
                                | "org"
                                | "net"
                                | "io"
                                | "co"
                                | "app"
                                | "site"
                                | "online"
                                | "invalid"
                        )
                    })
                    && value.contains('.');
                // A non-ASCII label can homoglyph-spoof a banned
                // English label (`Pаyment` with a Cyrillic а
                // normalised past every substring above); ERP
                // extra-column labels are English, so a non-ASCII
                // alphabetic label drops the entry.
                let label_spoof_shaped = field
                    .label
                    .chars()
                    .any(|c| c.is_alphabetic() && !c.is_ascii());
                !url_shaped
                    && !credential_shaped
                    && !email_shaped
                    && !jwt_shaped
                    && !host_shaped
                    && !label_spoof_shaped
                    && !BANNED_LABEL_PARTS
                        .iter()
                        .any(|part| normalised.contains(part))
                    && !BANNED_LABEL_WORDS.iter().any(|word| words.contains(word))
                    && !normalised.contains("link")
            })
            .map(|field| json!({"label": field.label, "value": field.value}))
            .collect(),
    )
}

/// One fee ledger in the tool shape. Printed rows/installments only:
/// no pay action, link or gateway field exists to emit.
fn fee_ledger_json(ledger: &FeeStatus) -> Value {
    json!({
        "kind": fee_kind_label(ledger.kind),
        "rows": ledger.rows.iter().map(|row| json!({
            "year": row.year,
            "semester": row.semester,
            "category": row.category,
            "applied_paise": row.applied_paise,
            "paid_paise": row.paid_paise,
            "excess_paise": row.excess_paise,
            "outstanding_paise": row.outstanding_paise,
            "receipt_date": row.receipt_date,
            "receipt_no": row.receipt_no,
            "cancelled": row.cancelled,
        })).collect::<Vec<_>>(),
        "installments": ledger.installments.iter().map(|installment| json!({
            "label": installment.label,
            "due_date": installment.due_date,
            "fine_paise": installment.fine_paise,
            "payable_paise": installment.payable_paise,
        })).collect::<Vec<_>>(),
    })
}

impl CoreData for CacheCore {
    fn is_mock(&self) -> bool {
        self.namespace.is_demo()
    }

    fn attendance(&self) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&ATTENDANCE, &self.query())?;
        let payload = &envelope.payload;
        let data = json!({
            "semester": payload.semester,
            "session": payload.session,
            "summary": {
                "total": payload.summary.total,
                "present": payload.summary.present,
                "absent": payload.summary.absent,
                "od": payload.summary.od,
                "percent": f32_json(payload.summary.percent),
            },
            "courses": payload.courses.iter().map(|course| json!({
                "course_code": course.course_code,
                "course_name": course.course_name,
                "course_type": course_type_label(&course.course_type),
                "component": course.component,
                "faculty_name": course.faculty_name,
                "classes_total": course.classes_total,
                "classes_present": course.classes_present,
                "classes_absent": course.classes_absent,
                "classes_od": course.classes_od,
                "erp_percent": f32_json(course.erp_percent),
                "history": course.history.iter()
                    .map(|entry| json!({
                        "date": entry.date,
                        "slot": entry.slot,
                        "session_type": entry.session_type,
                        "status": status_label(entry.status),
                        "label": entry.label,
                    }))
                    .collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "threshold_note": "75% line is app-side config, not an ERP-printed rule; \
                               no skip verdict until the rule is sourced",
        });
        Ok(self.snapshot(data, &[(&envelope.stamp, ATTENDANCE.freshness_ttl_secs)]))
    }

    fn attendance_history(&self, args: &AttendanceHistoryArgs) -> Result<Snapshot, CoreError> {
        // One popup envelope per course under
        // <term>/attendance_history/<course>.json. A filtered call
        // reads exactly that course's file (absent = unavailable,
        // never an empty history claiming no classes); an unfiltered
        // call aggregates every popup file present.
        let mut envelopes = Vec::new();
        if let Some(code) = &args.course_code {
            let query = Query {
                term: self.term.as_ref(),
                args: &[("course_code", code.as_str())],
                discovered_href: None,
            };
            let envelope = self.read_required(&ATTENDANCE_HISTORY, &query)?;
            if envelope.payload.course_code.trim() != code.trim() {
                return Err(unavailable(
                    ATTENDANCE_HISTORY.name,
                    "the cached popup belongs to a different course; sync again \
                     in MITAOE Mate",
                ));
            }
            envelopes.push(envelope);
        } else {
            // Termless aggregates the `~current` popup directory:
            // the label never gates the history either.
            // The popup directory is the spec path's parent; derive it
            // from a placeholder course so term escaping stays the
            // registry's, then list it. File names are never trusted
            // as course codes — each envelope's payload names its
            // course, and the stamp checks bind it to the term.
            let probe = Query {
                term: self.term.as_ref(),
                args: &[("course_code", "probe")],
                discovered_href: None,
            };
            let probe_path = self.path_for(&ATTENDANCE_HISTORY, &probe)?;
            let Some(dir) = probe_path.parent() else {
                return Err(unavailable(
                    ATTENDANCE_HISTORY.name,
                    "the page registry produced an unusable cache path",
                ));
            };
            let listing = match std::fs::read_dir(dir) {
                Ok(listing) => listing,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(unavailable(
                        ATTENDANCE_HISTORY.name,
                        "no cached attendance history yet; open MITAOE Mate and \
                         sync, then retry",
                    ));
                }
                Err(_) => {
                    return Err(unavailable(
                        ATTENDANCE_HISTORY.name,
                        "the cached attendance history could not be read; check \
                         the cache directory this server was started with",
                    ));
                }
            };
            let mut files: Vec<PathBuf> = Vec::new();
            // Caps are enforced while listing, not after: collecting
            // every name first let a directory with millions of
            // entries force an unbounded allocation before the
            // MAX_POPUP_FILES check ever ran.
            const MAX_POPUP_DIR_ENTRIES: usize = 8_192;
            let mut scanned = 0_usize;
            for entry in listing {
                scanned += 1;
                if scanned > MAX_POPUP_DIR_ENTRIES {
                    return Err(unavailable(
                        ATTENDANCE_HISTORY.name,
                        "the cached attendance history holds implausibly many \
                         files and cannot be trusted; sync again in MITAOE Mate",
                    ));
                }
                let Ok(entry) = entry else {
                    return Err(unavailable(
                        ATTENDANCE_HISTORY.name,
                        "the cached attendance history could not be read; check \
                         the cache directory this server was started with",
                    ));
                };
                let name = entry.file_name();
                let name = name.to_string_lossy();
                // Envelope files only: crash-leftover temp files and
                // anything else in the directory are not popups.
                if name.ends_with(".json") && !name.starts_with('.') {
                    files.push(entry.path());
                    if files.len() > MAX_POPUP_FILES {
                        return Err(unavailable(
                            ATTENDANCE_HISTORY.name,
                            "the cached attendance history holds implausibly \
                             many course files and cannot be trusted; sync \
                             again in MITAOE Mate",
                        ));
                    }
                }
            }
            if files.is_empty() {
                return Err(unavailable(
                    ATTENDANCE_HISTORY.name,
                    "no cached attendance history yet; open MITAOE Mate and \
                     sync, then retry",
                ));
            }
            files.sort();
            // Aggregate budget across popups (see
            // MAX_POPUP_AGGREGATE_BYTES): per-file caps alone let
            // 512 maximal popups force 16 GiB of reads in one call.
            let mut popup_budget = MAX_POPUP_AGGREGATE_BYTES;
            // One popup per course: two files claiming the same
            // course (or a popup claiming no course) is a corrupt
            // cache, and aggregating both would double-count that
            // course's history under `limit` and in full.
            let mut seen_courses: HashSet<String> = HashSet::new();
            for path in &files {
                // A present-but-corrupt popup fails the whole call:
                // silently omitting one course would present partial
                // history as complete.
                if let Some((envelope, consumed)) =
                    self.read_at_capped(&ATTENDANCE_HISTORY, path, popup_budget)?
                {
                    popup_budget = popup_budget.saturating_sub(consumed);
                    let course_code = envelope.payload.course_code.trim().to_string();
                    if course_code.is_empty() || !seen_courses.insert(course_code) {
                        return Err(unavailable(
                            ATTENDANCE_HISTORY.name,
                            "the cached attendance history holds duplicate or \
                             unnamed course popups and cannot be trusted; sync \
                             again in MITAOE Mate",
                        ));
                    }
                    envelopes.push(envelope);
                }
            }
            if envelopes.is_empty() {
                return Err(unavailable(
                    ATTENDANCE_HISTORY.name,
                    "no cached attendance history yet; open MITAOE Mate and \
                     sync, then retry",
                ));
            }
        }
        let total_entries: usize = envelopes
            .iter()
            .map(|envelope| envelope.payload.entries.len())
            .sum();
        if total_entries > MAX_HISTORY_ENTRIES {
            return Err(unavailable(
                ATTENDANCE_HISTORY.name,
                "the cached attendance history holds implausibly many \
                 entries and cannot be trusted; sync again in MITAOE Mate",
            ));
        }
        let mut entries: Vec<Value> = Vec::new();
        for envelope in &envelopes {
            for entry in &envelope.payload.entries {
                entries.push(history_entry_json(&envelope.payload.course_code, entry));
            }
        }
        // Tool contract is newest first; limit then keeps the newest.
        // Stable sort: raw-dated entries keep ERP order (see
        // `history_entry_order`).
        entries.sort_by(history_entry_order);
        if let Some(limit) = args.limit {
            entries.truncate(limit as usize);
        }
        let parts: Vec<(&PageStamp, u64)> = envelopes
            .iter()
            .map(|envelope| (&envelope.stamp, ATTENDANCE_HISTORY.freshness_ttl_secs))
            .collect();
        Ok(self.snapshot(json!({"entries": entries}), &parts))
    }

    fn timetable(&self) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&TIMETABLE, &self.query())?;
        let (names, names_stamp) = self.course_names();
        let mut slots: Vec<&erp_proto::types::TimetableSlot> =
            envelope.payload.slots.iter().collect();
        slots.sort_by(|a, b| {
            weekday_index(a.weekday)
                .cmp(&weekday_index(b.weekday))
                .then_with(|| slot_effective_start(a).cmp(&slot_effective_start(b)))
                .then_with(|| a.slot_label.cmp(&b.slot_label))
        });
        let data = json!({
            "semester": envelope.payload.semester,
            "session": envelope.payload.session,
            "note": "code-only timetable: ERP prints no faculty or room",
            "slots": slots.iter().map(|slot| json!({
                "weekday": weekday_label(slot.weekday),
                "slot_label": slot.slot_label,
                "start_min": slot.start_min,
                "end_min": slot.end_min,
                "course_code": slot.course_code,
                "course_name": slot.course_name.clone()
                    .or_else(|| names.get(&slot.course_code).cloned()),
                // Explicit nulls, as the parser emits: the ERP prints
                // neither, and a tampered cache must not invent them.
                "faculty": Value::Null,
                "room": Value::Null,
            })).collect::<Vec<_>>(),
        });
        // A joined name is merged data: its envelope's stamp folds
        // into freshness (see `course_names`).
        let joined_name = slots
            .iter()
            .any(|slot| slot.course_name.is_none() && names.contains_key(&slot.course_code));
        let mut parts: Vec<(&PageStamp, u64)> =
            vec![(&envelope.stamp, TIMETABLE.freshness_ttl_secs)];
        if joined_name && let Some(names_stamp) = &names_stamp {
            parts.push((names_stamp, COURSE_REGISTERED.freshness_ttl_secs));
        }
        Ok(self.snapshot(data, &parts))
    }

    fn today_classes(&self) -> Result<Snapshot, CoreError> {
        let now = (self.clock)();
        let (names, names_stamp) = self.course_names();
        // The dashboard's Today's Time Table widget is the ERP's own
        // answer for the day it was fetched — including a holiday's
        // honest empty list, which the weekly grid cannot know. It
        // is only "today" when fetched today (IST) and not stamped
        // in the future (past clock-skew tolerance); an older
        // dashboard must not present yesterday's classes as today's,
        // so then the answer derives from the weekly timetable for
        // today's weekday (IST), labelled as derived.
        if let Some(dashboard) = self.read_optional(&DASHBOARD, &self.query())
            && dashboard.stamp.fetched_at_unix <= now.saturating_add(300)
            && ist_day_number(dashboard.stamp.fetched_at_unix) == ist_day_number(now)
        {
            let data = json!({
                "note": "today's classes as printed on the ERP dashboard; \
                         code-only timetable: ERP prints no faculty or room",
                "classes": dashboard.payload.today_timetable.iter().map(|entry| json!({
                    "slot_label": entry.slot_label,
                    "course_code": entry.course_code,
                    "course_name": names.get(&entry.course_code),
                })).collect::<Vec<_>>(),
            });
            let joined_name = dashboard
                .payload
                .today_timetable
                .iter()
                .any(|entry| names.contains_key(&entry.course_code));
            let mut parts: Vec<(&PageStamp, u64)> =
                vec![(&dashboard.stamp, DASHBOARD.freshness_ttl_secs)];
            if joined_name && let Some(names_stamp) = &names_stamp {
                parts.push((names_stamp, COURSE_REGISTERED.freshness_ttl_secs));
            }
            return Ok(self.snapshot(data, &parts));
        }
        let envelope = self.read_required(&TIMETABLE, &self.query())?;
        let today = ist_weekday_index(now);
        let mut slots: Vec<&erp_proto::types::TimetableSlot> = envelope
            .payload
            .slots
            .iter()
            .filter(|slot| weekday_index(slot.weekday) == today)
            .collect();
        slots.sort_by(|a, b| {
            slot_effective_start(a)
                .cmp(&slot_effective_start(b))
                .then_with(|| a.slot_label.cmp(&b.slot_label))
        });
        let data = json!({
            "note": "derived from the weekly timetable for today (IST); a \
                     holiday or schedule change today is not reflected. \
                     Code-only timetable: ERP prints no faculty or room",
            "classes": slots.iter().map(|slot| json!({
                "slot_label": slot.slot_label,
                "course_code": slot.course_code,
                "course_name": slot.course_name.clone()
                    .or_else(|| names.get(&slot.course_code).cloned()),
            })).collect::<Vec<_>>(),
        });
        let joined_name = slots
            .iter()
            .any(|slot| slot.course_name.is_none() && names.contains_key(&slot.course_code));
        let mut parts: Vec<(&PageStamp, u64)> =
            vec![(&envelope.stamp, TIMETABLE.freshness_ttl_secs)];
        if joined_name && let Some(names_stamp) = &names_stamp {
            parts.push((names_stamp, COURSE_REGISTERED.freshness_ttl_secs));
        }
        Ok(self.snapshot(data, &parts))
    }

    fn internal_marks(&self) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&INTERNAL_MARKS, &self.query())?;
        // Component breakdowns live in per-course detail popups.
        // A present popup's components win over the tab's (the popup
        // breaks the same marks down; the two are never added); an
        // absent popup leaves the tab's own components, honestly
        // empty when none were printed. A present-but-corrupt popup
        // fails the call rather than presenting "no components".
        let mut detail_envelopes = Vec::new();
        let mut courses = Vec::new();
        // Same aggregate budget as attendance-history popups, plus
        // a read count: a marks envelope listing implausibly many
        // courses (or one course repeated) must not turn one tool
        // call into unbounded popup reads.
        let mut detail_budget = MAX_POPUP_AGGREGATE_BYTES;
        let mut detail_reads = 0_usize;
        for course in &envelope.payload.courses {
            let query = Query {
                term: self.term.as_ref(),
                args: &[("course_code", course.course_code.as_str())],
                discovered_href: None,
            };
            // An ERP-printed code that cannot address a cache file
            // (absurd length) degrades to the tab row; it must not
            // fail the whole marks answer.
            detail_reads += 1;
            if detail_reads > MAX_POPUP_FILES {
                return Err(unavailable(
                    INTERNAL_MARKS_DETAIL.name,
                    "the cached internal marks hold implausibly many \
                     courses and cannot be trusted; sync again in MITAOE Mate",
                ));
            }
            let detail = match self.path_for(&INTERNAL_MARKS_DETAIL, &query) {
                Ok(path) => {
                    match self.read_at_capped(&INTERNAL_MARKS_DETAIL, &path, detail_budget)? {
                        Some((detail, consumed)) => {
                            detail_budget = detail_budget.saturating_sub(consumed);
                            Some(detail)
                        }
                        None => None,
                    }
                }
                Err(_) => None,
            };
            // `detail_used`: only a popup whose components actually
            // answer folds its stamp into freshness. An empty popup
            // contributed nothing, yet its (possibly ancient) stamp
            // used to flag the whole marks answer stale.
            let (components, detail_used) = match &detail {
                Some(detail) if detail.payload.course_code.trim() != course.course_code.trim() => {
                    return Err(unavailable(
                        INTERNAL_MARKS_DETAIL.name,
                        "the cached marks popup belongs to a different course; \
                         sync again in MITAOE Mate",
                    ));
                }
                Some(detail) if !detail.payload.components.is_empty() => {
                    (&detail.payload.components, true)
                }
                _ => (&course.components, false),
            };
            courses.push(json!({
                "course_code": course.course_code,
                "course_name": course.course_name,
                "obtained": f32_json(course.obtained),
                "components": components.iter().map(|component| json!({
                    "assessment_type": component.assessment_type,
                    "obtained": f32_json(component.obtained),
                    "max": f32_json(component.max),
                })).collect::<Vec<_>>(),
            }));
            if detail_used && let Some(detail) = detail {
                detail_envelopes.push(detail);
            }
        }
        let data = json!({
            "semester": envelope.payload.semester,
            "session": envelope.payload.session,
            "note": "obtained as printed, no maximum on the tab; components rendered generically",
            "courses": courses,
        });
        let mut parts: Vec<(&PageStamp, u64)> =
            vec![(&envelope.stamp, INTERNAL_MARKS.freshness_ttl_secs)];
        parts.extend(
            detail_envelopes
                .iter()
                .map(|detail| (&detail.stamp, INTERNAL_MARKS_DETAIL.freshness_ttl_secs)),
        );
        Ok(self.snapshot(data, &parts))
    }

    fn results(&self) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&RESULTS, &self.query())?;
        let payload = &envelope.payload;
        let published = !payload.summaries.is_empty()
            || !payload.courses.is_empty()
            || payload.sgpa.is_some()
            || payload.cgpa.is_some();
        let data = json!({
            "semester": payload.semester,
            "session": payload.session,
            "published": published,
            "note": if published {
                "per-semester summaries as printed; SGPA/CGPA are \
                 ERP-printed figures, never recomputed"
            } else {
                "ERP has not published results"
            },
            "courses": payload.courses.iter().map(|course| json!({
                "course_code": course.course_code,
                "course_name": course.course_name,
                "credits": f32_json(course.credits),
                "grade": course.grade,
                "grade_points": f32_json(course.grade_points),
                "total_marks": f32_json(course.total_marks),
            })).collect::<Vec<_>>(),
            "summaries": payload.summaries.iter().map(|summary| json!({
                "session": summary.session,
                "section": summary.section,
                "registered_courses": summary.registered_courses,
                "failed_courses": summary.failed_courses,
                "registered_credits": f32_json(summary.registered_credits),
                "earned_credits": f32_json(summary.earned_credits),
                "sgpa": f32_json(summary.sgpa),
                "cgpa": f32_json(summary.cgpa),
                "result_date": summary.result_date,
            })).collect::<Vec<_>>(),
            "sgpa": f32_json(payload.sgpa),
            "cgpa": f32_json(payload.cgpa),
        });
        Ok(self.snapshot(data, &[(&envelope.stamp, RESULTS.freshness_ttl_secs)]))
    }

    fn fees_readonly(&self) -> Result<Snapshot, CoreError> {
        // Read-only display as printed; no payment in app or via MCP.
        // The hostel ledger's page is disabled in the registry (its
        // only known source is an excluded payment page, and no
        // non-payment read source is verified), so the hostel
        // envelope is not read at all — not even to check it. A
        // present, owner-matching `hostel_fees` file proves nothing
        // about provenance while the registry disables the page: it
        // could only have come from the excluded payment page or a
        // planted file, and serving it would launder either into
        // trusted figures. `hostel` therefore stays an honest null
        // plus note until the registry enables a verified
        // non-payment source; only then may this read it. A planted
        // or corrupt hostel file likewise cannot fail this call or
        // drag its freshness stamp into the answer.
        let academic = self.read_required(&FEES, &self.query())?;
        if academic.payload.kind != FeeKind::Academic {
            return Err(unavailable(
                FEES.name,
                "the cached fees envelope is not the academic ledger; sync \
                 again in MITAOE Mate",
            ));
        }
        let data = json!({
            "note": "read-only display as printed; no payment in app or via MCP; \
                     a row with cancelled YES is void and must not be counted \
                     in any total; receipt_no is printed text only, never a link",
            "academic": fee_ledger_json(&academic.payload),
            "hostel": Value::Null,
            "hostel_note": "hostel figures only once a non-payment read source is verified",
        });
        Ok(self.snapshot(data, &[(&academic.stamp, FEES.freshness_ttl_secs)]))
    }

    fn notices(&self, args: &NoticesArgs) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&NOTICES, &self.query())?;
        let mut items: Vec<&erp_proto::types::Notice> = envelope.payload.notices.iter().collect();
        // Newest first, then limit keeps the newest. ISO-dated
        // notices order by date; undated/raw-dated ones keep ERP
        // order after them rather than sorting as year zero or
        // jumping the queue on a raw string.
        // Cached key: the comparator form re-cloned both date
        // strings on every comparison, so a large notices envelope
        // paid millions of allocations to sort. `Reverse` keeps
        // newest first and undated (None) last; the sort is stable,
        // so same-date/undated notices keep ERP order.
        items.sort_by_cached_key(|notice| {
            std::cmp::Reverse(
                notice
                    .date
                    .as_deref()
                    .filter(|date| is_iso_date_shape(date))
                    .map(str::to_string),
            )
        });
        if let Some(limit) = args.limit {
            items.truncate(limit as usize);
        }
        let data = json!({
            "note": "attachment metadata only; downloads stay in the app and \
                     attachment URLs are not exposed via MCP",
            "notices": items.iter().map(|notice| json!({
                "id": notice.id,
                "title": notice.title,
                "date": notice.date,
                "category": notice.category,
                "body": notice.body,
                // Label kept, URL always withheld (module docs).
                "attachment": notice.attachment.as_ref().map(|attachment| json!({
                    "label": attachment.label,
                    "url": Value::Null,
                })),
                "source": notice.source,
                "expires_on": notice.expires_on,
            })).collect::<Vec<_>>(),
        });
        Ok(self.snapshot(data, &[(&envelope.stamp, NOTICES.freshness_ttl_secs)]))
    }

    fn exam_schedule(&self) -> Result<Snapshot, CoreError> {
        // One tool over the two Examination pages. Both envelopes are
        // required: answering with an empty registration list because
        // that page has not synced would claim "not registered".
        let schedule = self.read_required(&EXAM_SCHEDULE, &self.query())?;
        let registration = self.read_required(&EXAM_REGISTRATION, &self.query())?;
        let data = json!({
            "semester": schedule.payload.semester,
            "exams": schedule.payload.exams.iter().map(|exam| json!({
                "date": exam.date,
                "slot_label": exam.slot_label,
                "start_min": exam.start_min,
                "end_min": exam.end_min,
                "course_code": exam.course_code,
                "course_name": exam.course_name,
                "semester": exam.semester,
                "registration_kind": registration_kind_label(&exam.registration_kind),
            })).collect::<Vec<_>>(),
            "registration_rows": registration.payload.rows.iter().map(|row| json!({
                "course_code": row.course_code,
                "course_name": row.course_name,
                "semester": row.semester,
                "status": row.status,
                "extra": extra_json(&row.extra),
            })).collect::<Vec<_>>(),
        });
        Ok(self.snapshot(
            data,
            &[
                (&schedule.stamp, EXAM_SCHEDULE.freshness_ttl_secs),
                (&registration.stamp, EXAM_REGISTRATION.freshness_ttl_secs),
            ],
        ))
    }

    fn admit_card_status(&self) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&ADMIT_CARD, &self.query())?;
        let data = json!({
            "download_available": envelope.payload.download_available,
            // Seat numbers as printed; unverified `extra` columns are
            // withheld, like profile's.
            "rows": envelope.payload.rows.iter().map(|row| json!({
                "course_code": row.course_code,
                "course_name": row.course_name,
                "exam_name": row.exam_name,
                "seat_no": row.seat_no,
            })).collect::<Vec<_>>(),
            "note": "seat_no shown only as printed on the ERP admit card",
        });
        Ok(self.snapshot(data, &[(&envelope.stamp, ADMIT_CARD.freshness_ttl_secs)]))
    }

    fn courses(&self) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&COURSE_REGISTERED, &self.query())?;
        let data = json!({
            "session": envelope.payload.session,
            "semester": envelope.payload.semester,
            "courses": envelope.payload.courses.iter().map(|course| json!({
                "course_code": course.course_code,
                "course_name": course.course_name,
                "credits": f32_json(course.credits),
                "is_audit": course.is_audit,
                "is_honor": course.is_honor,
                "is_backlog": course.is_backlog,
                "course_type": course.course_type.as_ref().map(course_type_label),
                "session": course.session,
                "semester": course.semester,
                // Real-tab columns verbatim; null when the ERP did
                // not print them (never invented), matching the
                // bridge's `ErpRegisteredCourse`.
                "section": course.section,
                "course_status": course.course_status,
                "exam_type": course.exam_type,
                "registration_type": course.registration_type,
            })).collect::<Vec<_>>(),
            "registration_slip_available": envelope.payload.registration_slip_available,
        });
        Ok(self.snapshot(
            data,
            &[(&envelope.stamp, COURSE_REGISTERED.freshness_ttl_secs)],
        ))
    }

    fn profile(&self) -> Result<Snapshot, CoreError> {
        // Redacted subset by design: PRN, programme, division, batch,
        // email, phone and `extra` are decoded only to be dropped,
        // never emitted (address/qualification/disciplinary tabs are
        // separate pages this core never reads).
        let envelope = self.read_required(&PROFILE, &self.query())?;
        let data = json!({
            "redacted": true,
            "name": envelope.payload.name,
            "branch": envelope.payload.branch,
            "semester": envelope.payload.semester,
            "note": "address/qualification/disciplinary tabs are not exposed via MCP",
        });
        Ok(self.snapshot(data, &[(&envelope.stamp, PROFILE.freshness_ttl_secs)]))
    }

    fn placements(&self) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&PLACEMENT, &self.query())?;
        let data = json!({
            "note": "as printed; no inferred eligibility verdict",
            "drives": envelope.payload.drives.iter().map(|drive| json!({
                "company": drive.company,
                "date": drive.date,
                "salary": drive.salary,
                "eligibility": drive.eligibility,
                "degree_branch": drive.degree_branch,
            })).collect::<Vec<_>>(),
        });
        Ok(self.snapshot(data, &[(&envelope.stamp, PLACEMENT.freshness_ttl_secs)]))
    }

    fn holidays(&self) -> Result<Snapshot, CoreError> {
        let envelope = self.read_required(&HOLIDAYS, &self.query())?;
        let data = json!({
            "holidays": envelope.payload.holidays.iter().map(|holiday| json!({
                "title": holiday.title,
                "date": holiday.date,
                "day": holiday.day,
            })).collect::<Vec<_>>(),
        });
        Ok(self.snapshot(data, &[(&envelope.stamp, HOLIDAYS.freshness_ttl_secs)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use erp_proto::cache_guard::SyncGeneration;

    fn term() -> TermKey {
        TermKey::new("2026-27", "Sem 5").expect("term")
    }

    fn core() -> CacheCore {
        CacheCore::new("/nonexistent-data-dir", Some(term()))
    }

    /// A well-formed owner stamp (64 lowercase hex, as the
    /// bridge's SHA-256 hex encoding produces).
    const OWNER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const OTHER_OWNER: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn envelope_json(page: &str, schema: u32, term_json: Value) -> String {
        envelope_json_owned(page, schema, term_json, Some(OWNER))
    }

    fn envelope_json_owned(
        page: &str,
        schema: u32,
        term_json: Value,
        owner: Option<&str>,
    ) -> String {
        json!({
            "page": page,
            "stamp": {
                "term": term_json,
                "generation": 7,
                "fetched_at_unix": 1_767_225_600_u64,
                "schema_version": schema,
            },
            "owner": owner,
            "payload": {
                "semester": "Sem 5",
                "session": "2026-27",
                "summary": {"total": 1, "present": 1, "absent": 0, "od": 0,
                            "percent": 100.0},
                "courses": [],
                "fetched_at_unix": 1_767_225_600_u64,
            },
        })
        .to_string()
    }

    #[test]
    fn decode_accepts_a_well_formed_envelope() {
        let text = envelope_json(
            "attendance",
            ATTENDANCE.schema_version,
            json!({"session": "2026-27", "semester": "Sem 5"}),
        );
        let envelope = core()
            .decode(&ATTENDANCE, &text, Some(OWNER))
            .expect("well-formed envelope decodes");
        assert_eq!(envelope.stamp.generation, SyncGeneration(7));
        assert_eq!(envelope.payload.summary.total, 1);
    }

    #[test]
    fn decode_refuses_corrupt_wrong_page_schema_and_term() {
        let core = core();
        let good_term = json!({"session": "2026-27", "semester": "Sem 5"});
        for text in [
            "not json".to_string(),
            envelope_json("fees", ATTENDANCE.schema_version, good_term.clone()),
            envelope_json(
                "attendance",
                ATTENDANCE.schema_version + 1,
                good_term.clone(),
            ),
            envelope_json(
                "attendance",
                ATTENDANCE.schema_version,
                json!({"session": "2025-26", "semester": "Sem 5"}),
            ),
        ] {
            let Err(error) = core.decode(&ATTENDANCE, &text, Some(OWNER)) else {
                panic!("refused envelope: {text}");
            };
            assert_eq!(error.kind(), "cache_unavailable", "{text}");
        }
    }

    #[test]
    fn decode_refuses_another_students_and_unstamped_envelopes() {
        let core = core();
        let good_term = json!({"session": "2026-27", "semester": "Sem 5"});
        // Another student's stamp, a null stamp, and a truly
        // absent stamp key (pre-stamping orphan shape) all refuse
        // identically — and neither stamp value rides the error.
        let mut unstamped: Value = serde_json::from_str(&envelope_json(
            "attendance",
            ATTENDANCE.schema_version,
            good_term.clone(),
        ))
        .expect("envelope value");
        unstamped
            .as_object_mut()
            .expect("envelope object")
            .remove("owner");
        for text in [
            envelope_json_owned(
                "attendance",
                ATTENDANCE.schema_version,
                good_term.clone(),
                Some(OTHER_OWNER),
            ),
            envelope_json_owned(
                "attendance",
                ATTENDANCE.schema_version,
                good_term.clone(),
                None,
            ),
            unstamped.to_string(),
        ] {
            let Err(error) = core.decode(&ATTENDANCE, &text, Some(OWNER)) else {
                panic!("refused envelope: {text}");
            };
            assert_eq!(error.kind(), "cache_unavailable", "{text}");
            assert!(
                !error.message().contains(OWNER) && !error.message().contains(OTHER_OWNER),
                "stamp never echoed: {error}"
            );
        }
        // The matching stamp is the one that decodes.
        let text = envelope_json_owned(
            "attendance",
            ATTENDANCE.schema_version,
            good_term,
            Some(OTHER_OWNER),
        );
        assert!(core.decode(&ATTENDANCE, &text, Some(OTHER_OWNER)).is_ok());
    }

    #[test]
    fn decode_termless_and_unlabelled_envelopes_never_gate_on_the_label() {
        // A `~current` envelope (stamp term null) decodes with a
        // configured term and termless alike; a labelled envelope
        // decodes termless. Only two known, different labels
        // refuse (covered above).
        let unlabelled = envelope_json("attendance", ATTENDANCE.schema_version, Value::Null);
        assert!(core().decode(&ATTENDANCE, &unlabelled, Some(OWNER)).is_ok());
        let termless = CacheCore::new("/nonexistent-data-dir", None);
        assert!(
            termless
                .decode(&ATTENDANCE, &unlabelled, Some(OWNER))
                .is_ok()
        );
        let labelled = envelope_json(
            "attendance",
            ATTENDANCE.schema_version,
            json!({"session": "2026-27", "semester": "Sem 5"}),
        );
        assert!(termless.decode(&ATTENDANCE, &labelled, Some(OWNER)).is_ok());
        // Termless addressing is the `~current` bucket, popups too.
        let path = termless
            .path_for(&ATTENDANCE, &termless.query())
            .expect("termless path");
        assert!(
            path.ends_with("erp-pages/real/~current/attendance.json"),
            "{path:?}"
        );
        let popup_query = Query {
            term: None,
            args: &[("course_code", "MOCK301")],
            discovered_href: None,
        };
        let popup_path = termless
            .path_for(&ATTENDANCE_HISTORY, &popup_query)
            .expect("termless popup path");
        assert!(
            popup_path.ends_with("erp-pages/real/~current/attendance_history/MOCK301.json"),
            "{popup_path:?}"
        );
    }

    #[test]
    fn decode_without_a_manifest_binds_to_the_envelopes_own_stamp() {
        // No current-term.json: the envelope's own well-formed
        // stamp is the owner binding — any well-formed stamp
        // decodes, unstamped/malformed still refuse, and no stamp
        // value rides an error.
        let termless = CacheCore::new("/nonexistent-data-dir", None);
        for owner in [Some(OWNER), Some(OTHER_OWNER)] {
            let text =
                envelope_json_owned("attendance", ATTENDANCE.schema_version, Value::Null, owner);
            assert!(
                termless.decode(&ATTENDANCE, &text, None).is_ok(),
                "{owner:?}"
            );
        }
        for owner in [None, Some(""), Some("STUDENT1")] {
            let text =
                envelope_json_owned("attendance", ATTENDANCE.schema_version, Value::Null, owner);
            let Err(error) = termless.decode(&ATTENDANCE, &text, None) else {
                panic!("unstamped/malformed envelope decoded: {owner:?}");
            };
            assert_eq!(error.kind(), "cache_unavailable");
            assert!(!error.message().contains(OWNER));
        }
    }

    #[test]
    #[allow(
        clippy::disallowed_methods,
        clippy::let_underscore_must_use,
        reason = "test fixture tree in a temp dir; the reader under test stays read-only"
    )]
    fn global_and_current_pages_read_without_a_manifest() {
        // End to end over a temp tree with no current-term.json:
        // a global page and a termless `~current` term-scoped page
        // both read, bound to their own stamps. A present but
        // corrupt manifest still refuses both.
        let dir =
            std::env::temp_dir().join(format!("mmate-mcp-no-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("erp-pages").join("real");
        std::fs::create_dir_all(root.join("~current")).unwrap();
        let holidays = json!({
            "page": "holidays",
            "stamp": {"term": null, "generation": 7,
                      "fetched_at_unix": 1_767_225_600_u64,
                      "schema_version": HOLIDAYS.schema_version},
            "owner": OWNER,
            "payload": {"holidays": [], "fetched_at_unix": 1_767_225_600_u64},
        });
        std::fs::write(root.join("holidays.json"), holidays.to_string()).unwrap();
        std::fs::write(
            root.join("~current").join("attendance.json"),
            envelope_json("attendance", ATTENDANCE.schema_version, Value::Null),
        )
        .unwrap();

        let core = CacheCore::new(&dir, None);
        assert_eq!(core.expected_owner("holidays").unwrap(), None);
        let global = core
            .read_required(&HOLIDAYS, &core.query())
            .expect("global page readable without a manifest");
        assert!(global.payload.holidays.is_empty());
        let current = core
            .read_required(&ATTENDANCE, &core.query())
            .expect("~current page readable termless, no manifest");
        assert_eq!(current.stamp.term, None);
        assert_eq!(current.payload.summary.total, 1);

        // A manifest that exists but vouches for nobody is not
        // the absent case: no fallback past it.
        std::fs::write(root.join(CURRENT_TERM_FILE), b"{not json").unwrap();
        assert!(core.expected_owner("holidays").is_err());
        assert!(core.read_required(&HOLIDAYS, &core.query()).is_err());
        assert!(core.read_required(&ATTENDANCE, &core.query()).is_err());

        // A valid manifest binds as before: matching stamp reads,
        // and it is the manifest's stamp that is expected.
        std::fs::write(
            root.join(CURRENT_TERM_FILE),
            json!({"version": 1, "session": "2026-27",
                   "semester": "Sem 5", "owner": OWNER})
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            core.expected_owner("holidays").unwrap(),
            Some(OWNER.to_string())
        );
        assert!(core.read_required(&HOLIDAYS, &core.query()).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_owner_vouches_only_for_a_well_formed_stamped_record() {
        let record = |value: Value| manifest_owner(value.to_string().as_bytes());
        assert_eq!(
            record(json!({"version": 1, "session": "2026-27",
                          "semester": "Sem 5", "owner": OWNER})),
            Some(OWNER.to_string())
        );
        // Unstamped (pre-stamping record), null-stamped, a stamp
        // that is not 64 lowercase hex, a version this build does
        // not know, labels TermKey refuses, and corrupt bytes all
        // vouch for nobody.
        for value in [
            json!({"version": 1, "session": "2026-27", "semester": "Sem 5"}),
            json!({"version": 1, "session": "2026-27", "semester": "Sem 5",
                   "owner": null}),
            json!({"version": 1, "session": "2026-27", "semester": "Sem 5",
                   "owner": ""}),
            json!({"version": 1, "session": "2026-27", "semester": "Sem 5",
                   "owner": "STUDENT1"}),
            json!({"version": 1, "session": "2026-27", "semester": "Sem 5",
                   "owner": OWNER.to_uppercase()}),
            json!({"version": 2, "session": "2026-27", "semester": "Sem 5",
                   "owner": OWNER}),
            json!({"version": 1, "session": "", "semester": "Sem 5",
                   "owner": OWNER}),
            json!({"version": 1, "session": "2026-27", "semester": "Sem 5",
                   "owner": 42}),
        ] {
            assert_eq!(record(value.clone()), None, "{value}");
        }
        assert_eq!(manifest_owner(b"{not json"), None);
        assert_eq!(manifest_owner(b""), None);
    }

    #[test]
    fn freshness_uses_oldest_part_and_any_stale_part() {
        // 2026-01-01T00:00:00Z; attendance TTL is 6h.
        const NOW: u64 = 1_767_225_600;
        let core = core().with_clock(|| NOW);
        let stamp = |fetched_at_unix| PageStamp {
            term: Some(term()),
            generation: SyncGeneration(1),
            fetched_at_unix,
            schema_version: 1,
        };
        let fresh = stamp(NOW - 3_600);
        let boundary = stamp(NOW - 6 * 3_600);
        let almost = stamp(NOW - 6 * 3_600 + 1);
        let ttl = ATTENDANCE.freshness_ttl_secs;

        let only_fresh = core.freshness(&[(&fresh, ttl)]);
        assert_eq!(only_fresh.source, DataSource::Cache);
        assert_eq!(only_fresh.fetched_at_unix, Some((NOW - 3_600) as i64));
        assert_eq!(only_fresh.age_seconds, Some(3_600));
        assert!(!only_fresh.stale);

        // Exactly at the TTL the part is stale (the bridge's is_fresh
        // is age < ttl); one second inside it is not.
        assert!(core.freshness(&[(&boundary, ttl)]).stale);
        assert!(!core.freshness(&[(&almost, ttl)]).stale);

        // Merged: oldest fetch stamps the answer, any stale part
        // flags the whole snapshot.
        let merged = core.freshness(&[(&fresh, ttl), (&boundary, ttl)]);
        assert_eq!(merged.fetched_at_unix, Some((NOW - 6 * 3_600) as i64));
        assert_eq!(merged.age_seconds, Some(6 * 3_600));
        assert!(merged.stale);

        // Mixed sync generations (partial sync) flag stale even
        // when every part is inside its TTL: two sweeps are not
        // one coherent "now".
        let mut other_sweep = stamp(NOW - 3_600);
        other_sweep.generation = SyncGeneration(2);
        assert!(core.freshness(&[(&fresh, ttl), (&other_sweep, ttl)]).stale);
        // A future fetch stamp cannot read as fresh, and no parts
        // is unknown freshness, never fabricated age zero.
        assert!(core.freshness(&[(&stamp(NOW + 3_600), ttl)]).stale);
        let unknown = core.freshness(&[]);
        assert_eq!(unknown.fetched_at_unix, None);
        assert_eq!(unknown.age_seconds, None);
        assert!(unknown.stale);
    }

    #[test]
    fn demo_namespace_stamps_mock_and_injects_demo_flag() {
        const NOW: u64 = 1_767_225_600;
        let core = core()
            .with_namespace(CacheNamespace::Demo)
            .with_clock(|| NOW);
        assert!(core.is_mock());
        let stamp = PageStamp {
            term: Some(term()),
            generation: SyncGeneration(1),
            fetched_at_unix: NOW,
            schema_version: 1,
        };
        let snapshot = core.snapshot(json!({"entries": []}), &[(&stamp, 3_600)]);
        assert_eq!(snapshot.data["demo"], true);
        assert_eq!(snapshot.freshness.source, DataSource::Mock);
        // The real namespace never injects the flag.
        let real = core
            .clone()
            .with_namespace(CacheNamespace::Real)
            .snapshot(json!({"entries": []}), &[(&stamp, 3_600)]);
        assert!(real.data.get("demo").is_none());
        assert_eq!(real.freshness.source, DataSource::Cache);
    }

    #[test]
    fn ist_weekday_and_day_boundaries() {
        // 2026-01-01T00:00:00Z is 05:30 IST on Thursday 1 Jan 2026.
        const JAN_1_UTC: u64 = 1_767_225_600;
        assert_eq!(ist_weekday_index(JAN_1_UTC), weekday_index(Weekday::Thu));
        // 18:29 UTC is still Thursday in IST (23:59); 18:30 UTC is
        // Friday 00:00 IST — the day flips on IST, not UTC or local.
        assert_eq!(
            ist_weekday_index(JAN_1_UTC + 18 * 3_600 + 29 * 60),
            weekday_index(Weekday::Thu)
        );
        assert_eq!(
            ist_weekday_index(JAN_1_UTC + 18 * 3_600 + 30 * 60),
            weekday_index(Weekday::Fri)
        );
        assert_eq!(
            ist_day_number(JAN_1_UTC),
            ist_day_number(JAN_1_UTC + 18 * 3_600 + 29 * 60)
        );
        assert_ne!(
            ist_day_number(JAN_1_UTC),
            ist_day_number(JAN_1_UTC + 18 * 3_600 + 30 * 60)
        );
    }

    #[test]
    fn extra_drops_credential_and_payment_shaped_labels() {
        let extra = vec![
            LabelValue {
                label: "Status".to_string(),
                value: "REGISTERED".to_string(),
            },
            LabelValue {
                label: "Payment Token".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "UPI ID".to_string(),
                value: "must-not-leave".to_string(),
            },
            // Spacing variants and short credential words slipped
            // past the old raw-substring list, as did a URL value
            // under an innocent label.
            LabelValue {
                label: "Pay URL".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "Pay Link".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "OTP".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "Session ID".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "API Key".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "Status".to_string(),
                value: "https://pay.example.invalid/now".to_string(),
            },
            // Compound/camel-case credential labels, personal
            // identifiers, a bearer value and a scheme-less payment
            // link under innocent labels.
            LabelValue {
                label: "Authorization".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "SessionID".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "OTPCode".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "Student Email".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "Status".to_string(),
                value: "Bearer must-not-leave".to_string(),
            },
            LabelValue {
                label: "Status".to_string(),
                value: "pay.example.invalid/now".to_string(),
            },
            // Homoglyph label, compound credential labels, and
            // email/JWT/bare-host values under innocent labels.
            LabelValue {
                label: "P\u{430}yment".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "Passcode".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "AuthKey".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "Pay".to_string(),
                value: "must-not-leave".to_string(),
            },
            LabelValue {
                label: "Status".to_string(),
                value: "must-not-leave@example.invalid".to_string(),
            },
            LabelValue {
                label: "Status".to_string(),
                value: "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.signature".to_string(),
            },
            LabelValue {
                label: "Status".to_string(),
                value: "pay.example.com".to_string(),
            },
        ];
        let emitted = extra_json(&extra);
        assert_eq!(emitted, json!([{"label": "Status", "value": "REGISTERED"}]));
    }
}
