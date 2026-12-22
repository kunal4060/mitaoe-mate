//! The app's own log read back for the Inspector, Activity and the state dump: the lines of
//! `<cache>/logs/app.jsonl` and its roll-over `.1` (written by [`crate::obs`]), grouped into
//! flows, filtered, and turned into the student's runs (`vmate_domain::policy::inspector_runs`); finished runs outlive the
//! logs in `<cache>/activity.jsonl` ([`history`]).

pub(crate) mod history;
#[cfg(test)]
mod tests;

use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use vmate_domain::policy::inspector_runs::{
    FlowDetail, FlowFilter, FlowList, LineSource, LogLevel, LogLine, Run, StepState, flow_detail,
    group_flows, list_flows, runs_of, settle_otp,
};

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The last `max` lines of the log files, read again only from where the last
/// [`LogView::poll`] stopped. A torn last line waits for the next poll; corrupt lines are
/// skipped.
pub struct LogView {
    cache: PathBuf,
    max: usize,
    tail: Mutex<Tail>,
}

#[derive(Default)]
struct Tail {
    lines: VecDeque<LogLine>,
    /// How far into `app.jsonl` was read; None before the first poll.
    offset: Option<u64>,
    /// `app.jsonl.1`'s length and change time: a new one means the log rolled over.
    rolled: (u64, Option<SystemTime>),
}

impl LogView {
    pub(crate) fn open(cache: &Path, max: usize) -> Self {
        Self {
            cache: cache.to_path_buf(),
            max,
            tail: Mutex::default(),
        }
    }

    fn current(&self) -> PathBuf {
        self.cache.join("logs").join("app.jsonl")
    }

    fn lines(&self) -> Vec<LogLine> {
        locked(&self.tail).lines.iter().cloned().collect()
    }

    /// Runs in the lines, newest first ([`runs::runs_of`]).
    pub(crate) fn finished_runs(&self, since: i64) -> Vec<Run> {
        runs_of(&group_flows(&self.lines()), since)
    }

    /// The lines from `offset` to the last whole line; moves `offset` past them.
    fn read_new(&self, offset: &mut u64) -> Vec<LogLine> {
        // The log rolls at 1 MiB, so a far larger span is a tampered or
        // restored file: read only its tail (the partial first line simply
        // fails to parse) instead of the whole thing into memory.
        const MAX_READ: u64 = 4 * 1024 * 1024;
        let before = *offset;
        let mut bytes = Vec::new();
        let read = File::open(self.current()).and_then(|mut file| {
            let len = file.metadata()?.len();
            if len <= *offset {
                return Ok(());
            }
            let start = (*offset).max(len.saturating_sub(MAX_READ));
            *offset = start;
            file.seek(SeekFrom::Start(start))?;
            file.read_to_end(&mut bytes).map(drop)
        });
        if read.is_err() {
            // The closure may already have moved `offset` to the capped
            // start: a failed seek/read must not skip those bytes for good.
            *offset = before;
            return Vec::new();
        }
        let end = bytes
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(0, |at| at + 1);
        if end == 0 && *offset > before {
            // The capped tail is one line longer than MAX_READ with no
            // newline in it: it can never parse whole, and leaving the
            // offset at its start re-read the same 4 MiB on every poll
            // for as long as the file sits there. Skip to its end; when
            // the newline lands, the fragment fails to parse and the
            // lines after it read normally.
            *offset = offset.saturating_add(bytes.len() as u64);
            return Vec::new();
        }
        bytes.truncate(end);
        *offset = offset.saturating_add(end as u64);
        last_lines(&bytes, self.max)
    }
}

/// The last few MiB of `path` (the rolled log is ~1 MiB by construction;
/// a tampered one must not be read whole).
fn read_tail(path: &Path) -> Vec<u8> {
    const MAX_READ: u64 = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|mut file| {
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(MAX_READ)))?;
        file.read_to_end(&mut bytes).map(drop)
    });
    if read.is_err() {
        return Vec::new();
    }
    bytes
}

/// The last `n` parsed lines of `bytes`, split on `\n` bytes so UTF-8 stays whole.
fn last_lines(bytes: &[u8], n: usize) -> Vec<LogLine> {
    let mut out: Vec<LogLine> = bytes
        .split(|&byte| byte == b'\n')
        .rev()
        .filter(|line| !line.is_empty())
        .filter_map(|line| LogLine::parse(&String::from_utf8_lossy(line)))
        .take(n)
        .collect();
    out.reverse();
    out
}

impl LogView {
    /// The last `max` lines of `<cache_dir>/logs`; nothing is read before [`LogView::poll`].
    pub fn new(cache_dir: String, max: u32) -> Arc<Self> {
        Arc::new(Self::open(Path::new(&cache_dir), max as usize))
    }

    /// Reads what was appended; true when the lines changed.
    pub fn poll(&self) -> bool {
        // No cache dir (a caller before attach): `logs/app.jsonl` relative
        // to the process cwd is not the app's log — read nothing.
        if self.cache.as_os_str().is_empty() || self.max == 0 {
            return false;
        }
        let current = self.current();
        let rolled_path = current.with_extension("jsonl.1");
        let rolled =
            fs::metadata(&rolled_path).map_or((0, None), |meta| (meta.len(), meta.modified().ok()));
        let size = fs::metadata(&current).map_or(0, |meta| meta.len());
        let mut tail = locked(&self.tail);
        let mut offset = tail.offset.unwrap_or(0);
        if tail.offset.is_none_or(|read| size < read) || rolled != tail.rolled {
            offset = 0;
            let new = self.read_new(&mut offset);
            let mut lines = if new.len() < self.max {
                last_lines(&read_tail(&rolled_path), self.max - new.len())
            } else {
                Vec::new()
            };
            lines.extend(new);
            // True only when the lines changed: the first poll of an
            // empty (or unchanged, re-rolled) log reported a change and
            // redrew Activity for nothing.
            let changed = tail.lines.len() != lines.len()
                || tail.lines.iter().zip(&lines).any(|(old, new)| old != new);
            tail.lines = lines.into();
            tail.rolled = rolled;
            tail.offset = Some(offset);
            return changed;
        }
        if size == offset {
            return false;
        }
        let new = self.read_new(&mut offset);
        tail.offset = Some(offset);
        let changed = !new.is_empty();
        tail.lines.extend(new);
        let over = tail.lines.len().saturating_sub(self.max);
        tail.lines.drain(..over);
        changed
    }

    /// Flows with a line at `min` or above holding `text` (any case), then `filter`, newest
    /// first. `since` is when this process started: older flows without an end were cut off.
    pub fn flows(&self, min: LogLevel, text: String, filter: FlowFilter, since: i64) -> FlowList {
        list_flows(
            &group_flows(&self.lines()),
            min,
            &text.to_lowercase(),
            filter,
            since,
        )
    }

    /// Flow `id` with its lines at `min` or above holding `text` (any case) from `source`; None
    /// when the lines hold none of it.
    pub fn flow(
        &self,
        id: String,
        min: LogLevel,
        text: String,
        source: LineSource,
        since: i64,
    ) -> Option<FlowDetail> {
        let lines: Vec<LogLine> = self
            .lines()
            .into_iter()
            .filter(|line| line.flow.as_deref() == Some(id.as_str()))
            .collect();
        let flow = group_flows(&lines).pop()?;
        Some(flow_detail(flow, min, &text.to_lowercase(), source, since))
    }

    /// The runs, newest first. `since` is when this process started: older flows without an end
    /// were cut off, and only runs from then on show unless `older`, which adds the saved
    /// history too. An OTP step still waits only while `otp_pending` (the prompt is up).
    pub fn runs(&self, since: i64, otp_pending: bool, older: bool) -> Vec<Run> {
        let mut runs = self.finished_runs(since);
        if !older {
            runs.retain(|run| run.start_t >= since);
        }
        if older && !self.cache.as_os_str().is_empty() {
            // Read fresh: `activity_save`/`activity_trim` rewrite the file
            // in this process, so a cached copy would hide new runs and
            // resurrect trimmed ones until restart.
            let saved = history::load(&self.cache);
            let shown: HashSet<&str> = runs.iter().map(|run| run.id.as_str()).collect();
            let older: Vec<Run> = saved
                .into_iter()
                .filter(|run| !shown.contains(run.id.as_str()))
                .map(settle_saved)
                .collect();
            runs.extend(older);
            // Newest first across both sources: a saved run newer than
            // every log run (its log already rolled over) otherwise sat
            // below older log runs in Activity.
            runs.sort_by_key(|run| std::cmp::Reverse(run.start_t));
        }
        // After the merge: a saved (legacy) OTP step the prompt no longer
        // holds settles exactly like a log one, instead of waiting forever.
        settle_otp(&mut runs, otp_pending, since);
        runs
    }
}

/// A saved run is finished by construction (`activity_save` only archives
/// settled runs), so a step still reading Running in the file is legacy
/// history from a process that closed under it: interrupted, not live
/// forever (a spinner, an ever-growing duration, a sheet slot it never
/// leaves). WaitingOtp steps settle in [`LogView::runs`] with the log runs.
fn settle_saved(mut run: Run) -> Run {
    let mut changed = false;
    for step in &mut run.steps {
        if step.state == StepState::Running {
            step.state = StepState::Skipped;
            step.reason = Some("Interrupted".into());
            step.end_t.get_or_insert(step.start_t);
            changed = true;
        }
    }
    if changed {
        run = run.derive();
    }
    run
}
