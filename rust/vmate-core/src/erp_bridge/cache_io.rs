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
//! the on-disk root, because that tree is the legacy VTOP cache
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

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::warn;

use erp_proto::cache_guard::{PageStamp, SyncGeneration};
use erp_proto::pagespec::{PageSpec, Query};

use super::{BridgeError, ErpCacheEnvelope, IngestOutcome, decode_cache, encode_cache, ingest};
use crate::Core;
use crate::store::fs::FileSystem;

/// ERP cache root under the data folder, sibling of the legacy
/// `pages/` tree (see module docs for why they never merge).
pub(crate) const ERP_CACHE_ROOT: &str = "erp-pages";

/// Read cap for one envelope, matching `Core::read`'s store cap: a
/// restored/tampered file far past this is corrupt (= absent), not an
/// unbounded allocation.
const MAX_ENVELOPE_BYTES: usize = 32 << 20;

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
    /// A filesystem operation failed. `page` is `None` for teardown.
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
                None => write!(f, "erp cache teardown: {error}"),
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
            !below.is_empty()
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
    fn write_json(&self, page: &'static str, path: &Path, json: &str) -> Result<(), CacheIoError> {
        let io_err = |error: io::Error| CacheIoError::Io {
            page: Some(page),
            error,
        };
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
        self.write_json(spec.name, &path, &json)?;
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
            self.write_json(spec.name, &path, json)?;
        }
        Ok(outcome)
    }

    /// Counts files under `dir` recursively; `None` when the walk
    /// fails for a reason other than absence.
    fn count_files(&self, dir: &Path) -> Option<usize> {
        let entries = match self.fs.list_dir(dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(0),
            Err(_) => return None,
        };
        let mut total = 0_usize;
        for entry in entries {
            if entry.is_dir {
                total += self.count_files(&dir.join(&entry.name))?;
            } else {
                total += 1;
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
                return Err(CacheIoError::Io { page: None, error });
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
pub(crate) fn stamp_age_secs(stamp: &PageStamp, now_unix: u64) -> u64 {
    now_unix.saturating_sub(stamp.fetched_at_unix)
}

/// Whether `stamp` is still inside `spec`'s freshness TTL at
/// `now_unix`. A hint for the sync sweep, not a correctness bound:
/// stale cache still renders, it just also refetches.
pub(crate) fn is_fresh<T>(spec: &PageSpec<T>, stamp: &PageStamp, now_unix: u64) -> bool {
    stamp_age_secs(stamp, now_unix) < spec.freshness_ttl_secs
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

    /// Reads `spec`'s cached envelope (absent/corrupt = `None`),
    /// identity-gated and serialised with writes/teardown.
    pub(crate) fn erp_cache_read<T: DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
    ) -> Result<Option<ErpCacheEnvelope<T>>, CacheIoError> {
        self.erp_namespace_allowed(namespace)?;
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.erp_cache().read(namespace, spec, query)
    }

    /// Ingests one fetched `body` for `spec` and stores it when the
    /// cache guard allows, identity-gated and serialised. The fetch
    /// itself is the caller's (Phase F transport); no network here.
    pub(crate) fn erp_cache_ingest<T: Serialize + DeserializeOwned>(
        &self,
        namespace: CacheNamespace,
        spec: &PageSpec<T>,
        query: &Query<'_>,
        generation: SyncGeneration,
        fetched_at_unix: u64,
        body: &str,
    ) -> Result<IngestOutcome<T>, CacheIoError> {
        self.erp_namespace_allowed(namespace)?;
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.erp_cache()
            .ingest_and_store(namespace, spec, query, generation, fetched_at_unix, body)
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
        if let Err(error) = self.erp_cache().teardown_all() {
            warn!(%error, "erp cache not removed on sign-out");
        }
    }
}

#[cfg(test)]
mod tests;
