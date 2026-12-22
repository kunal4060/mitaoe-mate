//! Finished runs kept after the log files roll over, one JSON object per line in
//! `<cache>/activity.jsonl`, oldest first, so "Show older" in Activity reaches back further than
//! the logs. [`activity_save`] adds the finished runs the logs hold that aren't saved yet (at
//! start and after a background sync); [`activity_trim`] drops the oldest lines.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use super::{LogView, locked};
use crate::store::write_atomic;
use mmate_domain::policy::inspector_runs::{
    PageHit, Run, RunKind, RunStep, RunTrigger, StepState, settle_otp,
};

const FILE: &str = "activity.jsonl";
/// Upper bound on log lines scanned when archiving finished runs (app.jsonl + .1 hold ~2 MiB).
const MAX_SAVE_LOG_LINES: usize = 20_000;

/// Serialises the file's read-modify-writes.
static LOCK: Mutex<()> = Mutex::new(());

/// A saved run, in the format Kotlin's `ActivityHistory` wrote.
#[derive(Serialize, Deserialize)]
struct StoredRun {
    id: String,
    flows: Vec<String>,
    title: String,
    trigger: RunTrigger,
    t: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fallback: Option<String>,
    steps: Vec<StoredStep>,
}

#[derive(Serialize, Deserialize)]
struct StoredStep {
    label: String,
    state: StepState,
    t: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    pages: Vec<StoredHit>,
    #[serde(default = "one")]
    count: u32,
}

fn one() -> u32 {
    1
}

#[derive(Serialize, Deserialize)]
struct StoredHit {
    name: String,
    status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ms: Option<i64>,
}

impl From<&Run> for StoredRun {
    fn from(run: &Run) -> Self {
        Self {
            id: run.id.clone(),
            flows: run.flows.clone(),
            title: run.title.clone(),
            trigger: run.trigger,
            t: run.start_t,
            route: run.route.clone(),
            fallback: run.fallback.clone(),
            steps: run
                .steps
                .iter()
                .map(|step| StoredStep {
                    label: step.label.clone(),
                    state: step.state,
                    t: step.start_t,
                    end: step.end_t,
                    reason: step.reason.clone(),
                    pages: step
                        .pages
                        .iter()
                        .map(|hit| StoredHit {
                            name: hit.name.clone(),
                            status: hit.status.clone(),
                            ms: hit.ms,
                        })
                        .collect(),
                    count: step.count,
                })
                .collect(),
        }
    }
}

impl From<StoredRun> for Run {
    fn from(stored: StoredRun) -> Self {
        Self {
            id: stored.id,
            flows: stored.flows,
            title: stored.title,
            trigger: stored.trigger,
            start_t: stored.t,
            steps: stored
                .steps
                .into_iter()
                .map(|step| RunStep {
                    label: step.label,
                    state: step.state,
                    start_t: step.t,
                    end_t: step.end,
                    reason: step.reason,
                    pages: step
                        .pages
                        .into_iter()
                        .map(|hit| PageHit {
                            name: hit.name,
                            ok: PageHit::is_ok_status(&hit.status),
                            status: hit.status,
                            ms: hit.ms,
                        })
                        .collect(),
                    count: step.count,
                })
                .collect(),
            route: stored.route,
            route_kind: None,
            source: None,
            fallback: stored.fallback,
            live: false,
            running: false,
            waiting: false,
            failed: false,
            end_t: None,
            quiet: false,
            is_background_sync: false,
            kind: RunKind::User,
        }
        .derive()
    }
}

pub(super) fn encode(run: &Run) -> Option<String> {
    serde_json::to_string(&StoredRun::from(run)).ok()
}

pub(super) fn decode(line: &str) -> Option<Run> {
    serde_json::from_str::<StoredRun>(line).ok().map(Run::from)
}

fn path(cache: &Path) -> PathBuf {
    cache.join(FILE)
}

/// Past this, only the tail is read: the store cap trims the file to a
/// share of 10 MiB, so a far larger one is tampered/restored garbage and
/// must not be read whole on every Activity open.
const MAX_LOAD_BYTES: u64 = 16 * 1024 * 1024;

fn read_tail(path: &Path, max: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|mut file| {
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(max)))?;
        file.read_to_end(&mut bytes).map(drop)
    });
    if read.is_err() {
        return Vec::new();
    }
    bytes
}

fn load_unlocked(cache: &Path) -> Vec<Run> {
    // Lossy, not read_to_string: one torn append splitting a multi-byte
    // character must cost its own line, not the whole history (and a
    // strict read also wedged `activity_trim` on the same file forever).
    let bytes = read_tail(&path(cache), MAX_LOAD_BYTES);
    let text = String::from_utf8_lossy(&bytes);
    // Newest copy of an id wins: a legacy file can hold duplicates, and
    // two runs sharing an id crash Activity's keyed list outright.
    let mut seen: HashSet<String> = HashSet::new();
    text.lines()
        .rev()
        .filter_map(decode)
        .filter(|run| seen.insert(run.id.clone()))
        .collect()
}

/// Every saved run, newest first; unreadable lines are skipped.
pub(super) fn load(cache: &Path) -> Vec<Run> {
    let _lock = locked(&LOCK);
    load_unlocked(cache)
}

/// Saves the finished runs in `<cache_dir>/logs` that aren't saved yet, oldest first. `since`
/// is when this process started (flows before it without an end were cut off). Blocking.
pub fn activity_save(cache_dir: String, since: i64) {
    // No cache dir (a caller before attach): `activity.jsonl` relative to
    // the process cwd is not the app's history — touch nothing, as
    // `LogView::poll` already refuses the same blank cache.
    if cache_dir.is_empty() {
        return;
    }
    let cache = Path::new(&cache_dir);
    let view = LogView::open(cache, MAX_SAVE_LOG_LINES);
    view.poll();
    let mut candidates = view.finished_runs(since);
    // Settle OTP waits from before this process (pending = true settles
    // only those): unsettled they read as waiting, the filter below drops
    // them, and a run that ended at the OTP prompt is never archived —
    // Activity shows it settled from the log until the log rolls over,
    // then it is gone. A wait from this process may still be answered,
    // so it stays waiting and unarchived until a later save.
    settle_otp(&mut candidates, true, since);
    let _lock = locked(&LOCK);
    // By id, not time: a run stamped while the phone's clock was ahead would hold back every later one.
    let saved: HashSet<String> = load_unlocked(cache).into_iter().map(|run| run.id).collect();
    let text: String = candidates
        .iter()
        .rev()
        .filter(|run| !run.running && !run.waiting && !saved.contains(&run.id))
        .filter_map(encode)
        .map(|line| line + "\n")
        .collect();
    if text.is_empty() {
        return;
    }
    // A crash mid-append leaves a torn last line with no newline: without
    // one first, this batch glues onto it and both lines decode as none.
    let torn_tail = File::open(path(cache))
        .and_then(|mut file| {
            let len = file.metadata()?.len();
            if len == 0 {
                return Ok(false);
            }
            file.seek(SeekFrom::Start(len - 1))?;
            let mut last = [0u8; 1];
            file.read_exact(&mut last)?;
            Ok(last[0] != b'\n')
        })
        .unwrap_or(false);
    let saved_runs = text.lines().count();
    let text = if torn_tail { format!("\n{text}") } else { text };
    let written = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path(cache))
        .and_then(|mut file| file.write_all(text.as_bytes()));
    match written {
        Ok(()) => info!(
            src = "activity",
            runs = saved_runs,
            bytes = activity_bytes(cache_dir),
            "history saved"
        ),
        Err(error) => warn!(src = "activity", %error, "history not saved"),
    }
}

/// How big the saved history is.
pub(crate) fn activity_bytes(cache_dir: String) -> u64 {
    if cache_dir.is_empty() {
        return 0;
    }
    fs::metadata(path(Path::new(&cache_dir))).map_or(0, |meta| meta.len())
}

/// Drops the oldest saved runs until the file is at most `max` bytes. Blocking.
pub(crate) fn activity_trim(cache_dir: String, max: u64) {
    // Blank cache: never trim a cwd-relative `activity.jsonl`.
    if cache_dir.is_empty() {
        return;
    }
    let path = path(Path::new(&cache_dir));
    let _lock = locked(&LOCK);
    // Bytes, not read_to_string: a torn append's invalid UTF-8 must not
    // wedge the cap — trimming is how the file ever shrinks again.
    let Ok(meta) = fs::metadata(&path) else {
        return;
    };
    if meta.len() <= max {
        return;
    }
    // Only the kept tail is read, however large the file grew: trimming is
    // how it shrinks again, and reading it whole first could OOM on the
    // very file the cap exists to bound. The partial first line of the
    // tail is dropped by the newline scan below.
    let bytes = read_tail(&path, max.saturating_add(1024 * 1024));
    let mut size = bytes.len() as u64;
    let mut rest: &[u8] = &bytes;
    while size > max {
        let Some(at) = rest.iter().position(|&byte| byte == b'\n') else {
            rest = &[];
            break;
        };
        size -= at as u64 + 1;
        rest = rest.get(at + 1..).unwrap_or_default();
    }
    if let Err(error) = write_atomic(&path, rest) {
        warn!(src = "activity", %error, "history not trimmed");
    }
}
