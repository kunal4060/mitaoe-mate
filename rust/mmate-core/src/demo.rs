//! The demo account, for UI tests, demos and store reviews without an ERP account. Signing in
//! with [`USERNAME`] and [`PASSWORD`] asks the ERP (and any server) nothing: it opens the
//! fictional MITAOE sample pages embedded in the app ([`BUNDLE`], `assets/demo.json`), and
//! every read page comes from them ([`Core::demo_page`]). Calls that need a real session
//! (downloads, the web view, forwarding) answer [`unavailable`].
//!
//! This build is demo-only and phone-only: there is no backend to download a bundle from
//! (the old `guides:demo` route and its `backend/guides/demo.json` are not in this repo, and
//! the local-only stub answers every such call offline), so the bundle ships in the binary.
//! It is hand-written fictional data in the shape of the pages the app reads — the legacy
//! read pages plus the ERP-shaped `attendance`/`fees`/`notices`/`timetable`/`exam_schedule`/`holidays`/`internal_marks`/`results`/`profile` pages — never recorded from a real
//! account. `demo_record.json` recording ([`Core::record_demo`]) stays for debuggable builds.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::value::RawValue;
use tracing::{info, warn};

use erp_proto::pagespec::{
    ATTENDANCE, EXAM_SCHEDULE, FEES, HOLIDAYS, INTERNAL_MARKS, NOTICES, PROFILE, Query, RESULTS,
    TIMETABLE,
};
use erp_proto::term::TermKey;
use erp_proto::types::{
    AttendanceData, ExamScheduleData, FeeStatus, HolidaysData, InternalMarksData, NoticesData,
    ResultData, StudentProfile, TimetableData,
};

use crate::erp_bridge::cache_io::CacheNamespace;
use crate::{Account, Core, Slot, dev, obs, traced};
use mmate_domain::account::{SemesterState, SignIn};
use mmate_domain::foundations::session_phase::{AppPhase, SessionEvent, Setup};
use mmate_domain::policy::problem::CoreError;

/// Not a ERP registration number, so no student lands here by mistake.
pub(crate) const USERNAME: &str = "DEMO2026";
pub(crate) const PASSWORD: &str = "mitaoemate-demo";

/// The embedded fictional MITAOE demo bundle: `{schema, pages}` by [`key`]. The only
/// source demo sign-in and demo preview open; nothing is downloaded.
pub(crate) const BUNDLE: &str = include_str!("../assets/demo.json");

/// The opened pages, in the data folder (used by persistent demo sign-in from LoginScreen).
pub(crate) const FILE: &str = "demo.json";
/// Pure-RAM state for temporary demo preview (zero disk writes).
pub(crate) struct DemoPreview {
    bundle: Arc<RawBundle>,
    files: HashMap<String, Vec<u8>>,
}
/// Present (debuggable builds only): every fetched page is added to it.
const RECORD: &str = "demo_record.json";
/// The JSON shape this app reads; the edge bumps it only for a change old apps can't read.
const SCHEMA: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
struct Bundle {
    schema: u32,
    /// Each page's data, as the server route answers it, by [`key`].
    pages: BTreeMap<String, Value>,
}

/// Compact read-only form of [`Bundle`] keeping each page as a raw JSON slice instead of a
/// materialized [`serde_json::Value`] tree, cached in [`crate::store::decoded::Decoded`].
/// Both `schema` and `pages` are required so malformed payloads are rejected identically to [`Bundle`].
#[derive(Deserialize)]
struct RawBundle {
    schema: u32,
    pages: BTreeMap<String, Box<RawValue>>,
}

/// Percent-encodes the key delimiters (and `%` itself) in one component, so
/// a value containing e.g. `&type=TH` cannot collide with a different
/// argument list, and a semester containing `?` cannot forge arguments.
/// Ordinary ids/dates contain none of these, so shipped bundle keys are
/// unchanged.
fn encode_component(component: &str) -> String {
    let mut out = String::with_capacity(component.len());
    for ch in component.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '@' => out.push_str("%40"),
            '?' => out.push_str("%3F"),
            '&' => out.push_str("%26"),
            '=' => out.push_str("%3D"),
            _ => out.push(ch),
        }
    }
    out
}

/// `name`, `name@semester`, then `?key=value&…` for the arguments, in the caller's order.
fn key(name: &str, semester: Option<&str>, args: &[(&str, &str)]) -> String {
    let mut key = encode_component(name);
    if let Some(semester) = semester {
        key.push('@');
        key.push_str(&encode_component(semester));
    }
    for (i, (arg, value)) in args.iter().enumerate() {
        key.push(if i == 0 { '?' } else { '&' });
        key.push_str(&encode_component(arg));
        key.push('=');
        key.push_str(&encode_component(value));
    }
    key
}

/// The bundle's semester list, which must exist and be non-empty: without it the demo
/// signs in onto an empty semester picker and no page can be read. An empty or
/// semesters-less bundle is a broken bundle, refused before any account is installed.
fn demo_semesters(bundle: &RawBundle) -> Result<page_client::types::SemesterData, CoreError> {
    let list = bundle
        .pages
        .get(page_client::spec::SEMESTERS.name)
        .and_then(|raw| serde_json::from_str::<page_client::types::SemesterData>(raw.get()).ok())
        .filter(|list| {
            // Every id must be one plain folder name, once: an empty,
            // duplicated or path-like id (`../x`) picks a semester no
            // page path can resolve, signing in onto a dead picker.
            let mut seen = std::collections::HashSet::new();
            !list.semesters.is_empty()
                && list.semesters.iter().all(|semester| {
                    let id = semester.id.as_str();
                    !id.is_empty()
                        && id != "."
                        && id != ".."
                        && !id.chars().any(|ch| matches!(ch, '/' | '\\' | '\0'))
                        && seen.insert(id)
                })
        })
        .ok_or_else(|| {
            warn!("demo bundle has no semesters page");
            CoreError::Other {
                reason: "Couldn't load the demo account data. Try again in a moment.".into(),
            }
        })?;
    Ok(list)
}

/// The bundle schemas this build reads are `1..=SCHEMA` (as `demo_page`'s
/// on-disk filter already required): a schema-0 bundle was accepted here,
/// written to disk by `open_demo`, then rejected there and silently replaced
/// by the embedded bundle, while the RAM preview served it as-is.
fn schema_error(schema: u32) -> Option<CoreError> {
    match schema {
        0 => Some(CoreError::Other {
            reason: "Couldn't load the demo account data. Try again in a moment.".into(),
        }),
        s if s > SCHEMA => Some(CoreError::Other {
            reason: "Update MITAOE Mate to use the demo account.".into(),
        }),
        _ => None,
    }
}

/// Demo identity is case-insensitive, matching the Kotlin boot/shell gates
/// (`DemoGate.kt`, `App.kt` compare with `ignoreCase`): sign-in normalises to
/// upper case, but a restored saved account is not normalised, so an exact
/// match here let a restored `demo2026` pass those gates yet be treated as a
/// real account (standing Good, no demo pages, real fetch/re-login path).
pub(crate) fn is_username(username: &str) -> bool {
    username.eq_ignore_ascii_case(USERNAME)
}

pub(crate) fn is(account: &Account) -> bool {
    is_username(&account.username)
}

pub(crate) fn unavailable() -> CoreError {
    CoreError::Other {
        reason: "This feature isn't available in the demo account.".into(),
    }
}

/// Err for the demo account: it has no ERP session to call with.
pub(crate) fn refuse(account: &Account) -> Result<(), CoreError> {
    if is(account) {
        Err(unavailable())
    } else {
        Ok(())
    }
}

impl Core {
    /// Signed in as the demo account (Kotlin hears it as [`mmate_domain::account::Standing::Demo`]).
    pub(crate) fn is_demo(&self) -> bool {
        self.student()
            .is_some_and(|username| is_username(&username))
    }

    /// True while temporarily previewing the demo account from `InviteGate` (100% in RAM;
    /// real credentials and files on disk are untouched).
    pub(crate) fn is_demo_preview(&self) -> bool {
        self.shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Reads `file` from the in-memory preview store. Returns `None` when not in demo preview,
    /// `Some(None)` when in preview and the file hasn't been written yet, `Some(Some(bytes))`
    /// when present in RAM.
    pub(crate) fn demo_preview_read(&self, file: &str) -> Option<Option<Vec<u8>>> {
        let guard = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .as_ref()
            .map(|preview| preview.files.get(file).cloned())
    }

    /// The RAM files directly under `dir` in demo preview, sorted; `None`
    /// when not in preview. Listing must come from RAM there: the folder on
    /// disk is the real student's, and enumerating it both leaks their file
    /// names into the preview and misses the demo files written to RAM.
    pub(crate) fn demo_preview_files(&self, dir: &str) -> Option<Vec<String>> {
        let guard = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.as_ref().map(|preview| {
            let mut files: Vec<String> = preview
                .files
                .keys()
                .filter(|file| {
                    file.strip_prefix(dir).is_some_and(|rest| {
                        rest.starts_with('/') && !rest.get(1..).unwrap_or_default().contains('/')
                    })
                })
                .cloned()
                .collect();
            files.sort();
            files
        })
    }

    /// Writes `file` into RAM when demo preview is active; returns `true` if handled in RAM.
    pub(crate) fn demo_preview_write(&self, file: &str, bytes: &[u8]) -> bool {
        let mut guard = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(preview) = guard.as_mut() else {
            return false;
        };
        preview.files.insert(file.to_owned(), bytes.to_vec());
        true
    }

    /// Removes `file` from RAM when demo preview is active; returns `true` if handled in RAM.
    pub(crate) fn demo_preview_remove(&self, file: &str) -> bool {
        let mut guard = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(preview) = guard.as_mut() else {
            return false;
        };
        preview.files.remove(file);
        true
    }

    /// Enters the demo account temporarily in RAM without writing anything to disk. Reopening
    /// the app (or signing out of the preview) restores the student's saved account cleanly.
    /// On `Shared::session_turn` like every other session transition: installing the
    /// preview session must not interleave with a sign-out's uninstall/clear or a
    /// sign-in's activation/install. The preview deliberately does not activate or
    /// clear the shared cookies — they stay the real student's, untouched, and exit
    /// restores that session over them — so the turn is what keeps that overlay
    /// atomic against the transitions that do touch the store.
    pub async fn enter_demo_preview(&self, flow: String) -> Result<(), CoreError> {
        let _turn = self.shared.session_turn.lock().await;
        traced("enter_demo_preview", &flow, async {
            self.open_demo_preview(&flow, BUNDLE.as_bytes().to_vec())
                .await
        })
        .await
    }

    /// [`Self::enter_demo_preview`]'s work, with `Shared::session_turn` already held
    /// (tests call it directly, single-threaded).
    pub(crate) async fn open_demo_preview(
        &self,
        _flow: &str,
        bytes: Vec<u8>,
    ) -> Result<(), CoreError> {
        let raw_bundle: RawBundle = serde_json::from_slice(&bytes).map_err(|error| {
            warn!(%error, "unreadable demo bundle");
            CoreError::Other {
                reason: "Couldn't load the demo account data. Try again in a moment.".into(),
            }
        })?;
        if let Some(error) = schema_error(raw_bundle.schema) {
            return Err(error);
        }
        // Validate before creating a session, as `open_demo` does: a broken
        // bundle must leave the installed account exactly as it was.
        let list = demo_semesters(&raw_bundle)?;
        let account = Account {
            username: USERNAME.into(),
            password: mmate_domain::foundations::secret::SecretString::from(PASSWORD.to_owned()),
            registration_number: Some(USERNAME.into()),
        };
        let session = crate::Session::new(account, &self.shared)?;

        // Pre-populate semesters & the initial pick in RAM BEFORE `install(session)` triggers
        // `account_changed()` -> `follow_account`, so `on_account` always sees a picked semester
        // and lands directly in `AppPhase::Ready` instead of racing onto `ChooseSemester`.
        let mut files = HashMap::new();
        if let Some(first) = list.semesters.first()
            && let (Ok(semesters_bytes), Ok(selected_bytes)) =
                (serde_json::to_vec(&list), serde_json::to_vec(&first.id))
        {
            files.insert(crate::SEMESTERS.to_owned(), semesters_bytes);
            files.insert(crate::SELECTED.to_owned(), selected_bytes);
        }

        let pages = raw_bundle.pages.len();
        // The real student's in-flight fetches/watches end here, as they
        // do on exit: one completing inside the preview would write its
        // real page into the RAM overlay, showing real data as the
        // demo's. (The change inbox needs no reset: it lives in the
        // ERP cache namespace, which the preview never reads, so
        // the count below is the preview's own 0.)
        self.stop_live_watches();
        self.schedule.cancel_all();
        *self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(DemoPreview {
            bundle: Arc::new(raw_bundle),
            files,
        });
        self.push_unseen();
        obs::set_regno(Some(USERNAME.into()));
        // Never call `save` or activate shared cookies: disk credentials & real ERP cookies stay untouched.
        // `install` notifies `account_changed()`, which wakes `follow_account` with semesters already in RAM.
        self.install(session);
        // Drive the phase here as well as via `follow_account`: whichever of
        // the two runs first lands in Ready (the other then sees the same
        // user already Ready and does nothing), so the preview never sits
        // on PickingSemester waiting for the follow task to be scheduled.
        let phase = self.step_phase(SessionEvent::Account {
            user: Some(USERNAME.into()),
        });
        if matches!(phase, AppPhase::LoadingAccount { .. }) {
            let semesters = self.semester_read_cache(obs::mint_flow_id("semesters.check"));
            let picked = matches!(&semesters, SemesterState::Ready { semesters, .. } if semesters.selected.is_some());
            self.step_phase(SessionEvent::AccountRead {
                picked,
                setup: Setup::Done,
            });
        }
        info!(pages, "demo preview started (in-memory)");
        Ok(())
    }

    /// Exits temporary demo preview if active, dropping all RAM-only demo state and restoring
    /// the real student's saved account from disk. Returns `true` if a preview was active.
    /// Synchronous, and only ever called with `Shared::session_turn` held
    /// ([`Core::sign_out`], its one caller): restoring activates the real session's
    /// cookies before installing it, which is safe under the turn, and while the
    /// preview is installed [`Core::current`] returns the demo session rather than
    /// restoring, so no epoch-conditional activation can be pending against it. The
    /// epoch bump on install below invalidates any captured before the preview.
    pub(crate) fn exit_demo_preview(&self) -> bool {
        let was_preview = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .is_some();
        if !was_preview {
            return false;
        }
        self.stop_live_watches();
        self.schedule.cancel_all();
        self.push_unseen();
        let restored = self.restore_saved().unwrap_or(crate::Signed::Out);
        {
            let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            *slot = restored;
            self.shared.session_epoch.fetch_add(1, Ordering::Release);
            self.shared.account_epoch.fetch_add(1, Ordering::Release);
        }
        obs::set_regno(self.saved_regno());
        // Drive the phase here as `open_demo_preview` does on entry: leaving
        // it to the follow task alone kept the shell in `Ready { DEMO }`
        // after sign-out had already restored the real account, until that
        // task happened to be scheduled. The queued status then re-admits
        // the restored student from `LoadingAccount` (or stays signed out).
        self.step_phase(SessionEvent::Account {
            user: self.student(),
        });
        self.account_changed();
        info!("demo preview ended; restored saved account");
        true
    }

    /// Signs in as the demo account on the embedded bundle, then the account saved
    /// like any other (another student's cached pages go). No network, no ERP session:
    /// a fresh install opens the demo offline.
    pub(crate) async fn sign_in_demo(
        &self,
        _flow: &str,
        account: Account,
    ) -> Result<SignIn, CoreError> {
        self.open_demo(account, BUNDLE.as_bytes().to_vec()).await
    }

    /// Signs in as the demo account on `bytes`, the sample pages.
    async fn open_demo(&self, account: Account, bytes: Vec<u8>) -> Result<SignIn, CoreError> {
        // Fail closed inside a preview: installing the persistent demo
        // over it would leave the preview overlay (RAM pages, demo
        // bundle) live under a saved account, and the eventual preview
        // exit would "restore" over the sign-in. Exit the preview first.
        if self.is_demo_preview() {
            return Err(unavailable());
        }
        let bundle: RawBundle = serde_json::from_slice(&bytes).map_err(|error| {
            warn!(%error, "unreadable demo bundle");
            CoreError::Other {
                reason: "Couldn't load the demo account data. Try again in a moment.".into(),
            }
        })?;
        if let Some(error) = schema_error(bundle.schema) {
            return Err(error);
        }
        // Refuse an empty/semesters-less bundle before installing anything: it would
        // sign in onto an empty picker with no readable page (the old empty bundle).
        let semesters = demo_semesters(&bundle)?;
        let session = crate::Session::new(account, &self.shared)?;
        // Unlike the RAM preview, this sign-in replaces the saved account, so the
        // previous student's shared cookies go with it: `save` activates the demo
        // session's empty jar (clearing the store and marking the old session
        // `Gone`) once the demo account is the saved one, as a real sign-in's
        // save does. The caller ([`Core::sign_in`]) holds
        // `Shared::session_turn`.
        // As on preview entry: the previous account's in-flight fetches
        // must not land their real pages under the demo's cache.
        self.stop_live_watches();
        self.schedule.cancel_all();
        let slot = self.install(session);
        self.save(&slot, &*slot.read().await);
        // After the save, which drops the last account's files (these among them): the
        // bundle, plus the semester list with the first semester picked, so a fresh
        // demo lands in Ready like the preview instead of on the semester picker.
        if let Err(error) = self.write_bytes(FILE, &bytes) {
            tracing::warn!(file = FILE, %error, "not saved");
        }
        self.write(crate::SEMESTERS, &semesters);
        if let Some(first) = semesters.semesters.first() {
            self.write(crate::SELECTED, &first.id);
        }
        // Seed the demo namespace's ERP envelopes from the bundle's
        // fictional fees/notices/timetable/exams/holidays/marks/results/profile payloads, so the demo account reads
        // those pages through the same bridge-cache path a real
        // account will (watch row → envelope → record). Explicit
        // demo mode only: the identity gate inside the cache store
        // refuses any other namespace, and a seeding failure only
        // logs — the bundle pages still serve the legacy screens.
        self.seed_demo_erp_pages(&bundle);
        // `install` already woke the follow task, which may have admitted
        // the demo before these writes landed and read no pick, leaving the
        // phase on the semester picker with the pick now saved underneath
        // it. Reading the cache back lets the phase follow the pick that
        // is actually there (a no-op while still `LoadingAccount`, where
        // admission reads it itself).
        self.semester_read_cache(obs::mint_flow_id("semesters.check"));
        obs::set_regno(Some(USERNAME.into()));
        info!(pages = bundle.pages.len(), "demo signed in");
        Ok(SignIn::Done)
    }

    /// Stores the bundle's fictional attendance/fees/notices/timetable/exams/holidays/marks/results/profile payloads
    /// as demo ERP cache envelopes (one reserved generation for all).
    /// The timetable and exam schedule are term-scoped: their
    /// envelopes file under the timetable payload's own
    /// session/semester labels, which also become the demo
    /// namespace's stored current term — the watch rows read
    /// exactly that term, never a legacy semester id parsed apart.
    /// The exams payload carries no session label of its own, so it
    /// seeds only when its semester label matches that term.
    /// Best-effort: any failure logs and leaves the page unseeded —
    /// sign-in must not fail over sample data, and the watch then
    /// honestly reads nothing for that page.
    fn seed_demo_erp_pages(&self, bundle: &RawBundle) {
        let fees = bundle
            .pages
            .get(FEES.name)
            .and_then(|raw| serde_json::from_str::<FeeStatus>(raw.get()).ok());
        let notices = bundle
            .pages
            .get(NOTICES.name)
            .and_then(|raw| serde_json::from_str::<NoticesData>(raw.get()).ok());
        let timetable = bundle
            .pages
            .get(TIMETABLE.name)
            .and_then(|raw| serde_json::from_str::<TimetableData>(raw.get()).ok());
        let exams = bundle
            .pages
            .get(EXAM_SCHEDULE.name)
            .and_then(|raw| serde_json::from_str::<ExamScheduleData>(raw.get()).ok());
        let marks = bundle
            .pages
            .get(INTERNAL_MARKS.name)
            .and_then(|raw| serde_json::from_str::<InternalMarksData>(raw.get()).ok());
        let attendance = bundle
            .pages
            .get(ATTENDANCE.name)
            .and_then(|raw| serde_json::from_str::<AttendanceData>(raw.get()).ok());
        let results = bundle
            .pages
            .get(RESULTS.name)
            .and_then(|raw| serde_json::from_str::<ResultData>(raw.get()).ok());
        let profile = bundle
            .pages
            .get(PROFILE.name)
            .and_then(|raw| serde_json::from_str::<StudentProfile>(raw.get()).ok());
        let holidays = bundle
            .pages
            .get(HOLIDAYS.name)
            .and_then(|raw| serde_json::from_str::<HolidaysData>(raw.get()).ok());
        if fees.is_none()
            && notices.is_none()
            && timetable.is_none()
            && exams.is_none()
            && marks.is_none()
            && attendance.is_none()
            && results.is_none()
            && profile.is_none()
            && holidays.is_none()
        {
            return;
        }
        let generation = match self.erp_cache_reserve_generation(CacheNamespace::Demo) {
            Ok(generation) => generation,
            Err(error) => {
                warn!(%error, "demo erp pages not seeded");
                return;
            }
        };
        if let Some(fees) = &fees
            && let Err(error) = self.erp_cache_store(
                CacheNamespace::Demo,
                &FEES,
                &Query::NONE,
                generation,
                fees.fetched_at_unix,
                fees,
            )
        {
            warn!(%error, "demo fees envelope not seeded");
        }
        if let Some(notices) = &notices
            && let Err(error) = self.erp_cache_store(
                CacheNamespace::Demo,
                &NOTICES,
                &Query::NONE,
                generation,
                notices.fetched_at_unix,
                notices,
            )
        {
            warn!(%error, "demo notices envelope not seeded");
        }
        if let Some(profile) = &profile
            && let Err(error) = self.erp_cache_store(
                CacheNamespace::Demo,
                &PROFILE,
                &Query::NONE,
                generation,
                profile.fetched_at_unix,
                profile,
            )
        {
            warn!(%error, "demo profile envelope not seeded");
        }
        // Global page, like fees/notices/profile: with the seeded
        // exam schedule it feeds the demo calendar's light clean
        // model — holidays and sittings only, no semester dates.
        if let Some(holidays) = &holidays
            && let Err(error) = self.erp_cache_store(
                CacheNamespace::Demo,
                &HOLIDAYS,
                &Query::NONE,
                generation,
                holidays.fetched_at_unix,
                holidays,
            )
        {
            warn!(%error, "demo holidays envelope not seeded");
        }
        // Both labels must be present to file a term-scoped
        // envelope: a term-less timetable payload seeds neither
        // term-scoped page rather than inventing a term for them.
        let term = timetable.as_ref().and_then(|timetable| {
            timetable
                .session
                .as_deref()
                .zip(timetable.semester.as_deref())
                .and_then(|(session, semester)| TermKey::new(session, semester).ok())
        });
        if let Some(timetable) = &timetable {
            match &term {
                Some(term) => {
                    if let Err(error) = self.erp_cache_store(
                        CacheNamespace::Demo,
                        &TIMETABLE,
                        &Query::for_term(term),
                        generation,
                        timetable.fetched_at_unix,
                        timetable,
                    ) {
                        warn!(%error, "demo timetable envelope not seeded");
                    } else if let Err(error) =
                        self.erp_store_current_term(CacheNamespace::Demo, term)
                    {
                        warn!(%error, "demo current term not stored");
                    }
                }
                None => warn!("demo timetable payload has no session/semester term"),
            }
        }
        if let Some(exams) = &exams {
            match &term {
                Some(term) if exams.semester.as_deref() == Some(term.semester()) => {
                    if let Err(error) = self.erp_cache_store(
                        CacheNamespace::Demo,
                        &EXAM_SCHEDULE,
                        &Query::for_term(term),
                        generation,
                        exams.fetched_at_unix,
                        exams,
                    ) {
                        warn!(%error, "demo exams envelope not seeded");
                    }
                }
                _ => warn!("demo exams payload has no matching session/semester term"),
            }
        }
        if let Some(marks) = &marks {
            match &term {
                Some(term)
                    if marks.session.as_deref() == Some(term.session())
                        && marks.semester.as_deref() == Some(term.semester()) =>
                {
                    if let Err(error) = self.erp_cache_store(
                        CacheNamespace::Demo,
                        &INTERNAL_MARKS,
                        &Query::for_term(term),
                        generation,
                        marks.fetched_at_unix,
                        marks,
                    ) {
                        warn!(%error, "demo marks envelope not seeded");
                    }
                }
                _ => warn!("demo marks payload has no matching session/semester term"),
            }
        }
        if let Some(attendance) = &attendance {
            match &term {
                Some(term)
                    if attendance.session.as_deref() == Some(term.session())
                        && attendance.semester.as_deref() == Some(term.semester()) =>
                {
                    if let Err(error) = self.erp_cache_store(
                        CacheNamespace::Demo,
                        &ATTENDANCE,
                        &Query::for_term(term),
                        generation,
                        attendance.fetched_at_unix,
                        attendance,
                    ) {
                        warn!(%error, "demo attendance envelope not seeded");
                    }
                }
                _ => warn!("demo attendance payload has no matching session/semester term"),
            }
        }
        if let Some(results) = &results {
            match &term {
                Some(term)
                    if results.session.as_deref() == Some(term.session())
                        && results.semester.as_deref() == Some(term.semester()) =>
                {
                    if let Err(error) = self.erp_cache_store(
                        CacheNamespace::Demo,
                        &RESULTS,
                        &Query::for_term(term),
                        generation,
                        results.fetched_at_unix,
                        results,
                    ) {
                        warn!(%error, "demo results envelope not seeded");
                    }
                }
                _ => warn!("demo results payload has no matching session/semester term"),
            }
        }
        // The demo inbox, seeded from the same bundle payloads
        // (notices as new, the printed summary percent), into the
        // demo namespace only; the badge hears the seeded count.
        self.seed_demo_inbox(notices.as_ref(), attendance.as_ref());
        self.push_unseen();
    }

    /// For the demo account, the page from the sample pages; None for any
    /// other account. A page recorded for another day stands in for this
    /// one, but identity arguments (`course_id`, `class_id`,
    /// …) never fall back: the one recorded course's history served under
    /// another course's name is wrong data, not a sample.
    pub(crate) async fn demo_page<T: DeserializeOwned>(
        &self,
        name: &str,
        semester: Option<&str>,
        args: &[(&str, &str)],
    ) -> Option<Result<T, CoreError>> {
        let slot: Arc<Slot> = self.current().ok()?;
        if !is(&slot.read().await.account) {
            return None;
        }
        let preview_bundle = self
            .shared
            .demo_preview
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|preview| preview.bundle.clone());
        let bundle = preview_bundle
            .or_else(|| {
                self.shared
                    .decoded
                    .read_arc(&*self.shared.fs, &self.at(FILE), |bytes| {
                        serde_json::from_slice::<RawBundle>(bytes)
                            .ok()
                            .filter(|bundle| (1..=SCHEMA).contains(&bundle.schema))
                    })
            })
            .or_else(|| {
                // Persistent demo whose `demo.json` was deleted, corrupted,
                // or written by a newer app (schema this build cannot read):
                // serve the embedded bundle instead of leaving every page
                // unavailable until sign-out. Parsed per call only in this
                // broken state; deliberately not written back here, as a
                // read racing sign-out must not resurrect the file after
                // teardown removed it.
                warn!("demo bundle on disk unusable; serving the embedded bundle");
                serde_json::from_slice::<RawBundle>(BUNDLE.as_bytes())
                    .ok()
                    .map(Arc::new)
            });
        // The slot read above is the only await, and the session can end
        // under it (preview exited, demo signed out, a real student
        // signed in): the old slot still says demo, and serving the page
        // then lets the caller cache fictional data under the restored
        // student's pages. A replaced slot answers signed-out instead.
        if !self.is_current(&slot) {
            return Some(Err(CoreError::NotSignedIn));
        }
        let wanted = key(name, semester, args);
        let base = key(name, semester, &[]);
        // Only a date may differ from the recorded page (see above).
        let date_only = !args.is_empty() && args.iter().all(|(arg, _)| *arg == "date");
        let found = bundle.as_ref().and_then(|bundle| {
            bundle.pages.get(&wanted).or_else(|| {
                if !date_only {
                    return None;
                }
                let prefix = format!("{base}?");
                bundle
                    .pages
                    .iter()
                    .find(|(key, _)| {
                        // Only a date may differ on the recorded side
                        // too: a page recorded with an identity argument
                        // (`?course_id=C1&date=…`) is that course's page,
                        // never a stand-in for a date-only ask.
                        **key == base
                            || key.strip_prefix(&prefix).is_some_and(|args| {
                                !args.is_empty()
                                    && args.split('&').all(|arg| arg.starts_with("date="))
                            })
                    })
                    .map(|(_, page)| page)
            })
        });
        info!(page = wanted.as_str(), found = found.is_some(), "demo page");
        Some(
            found
                .ok_or_else(unavailable)
                .and_then(|raw| serde_json::from_str(raw.get()).map_err(|_| unavailable())),
        )
    }

    /// Adds `data` to the recording when one was started (see the module's docs).
    pub(crate) fn record_demo(
        &self,
        name: &str,
        semester: Option<&str>,
        args: &[(&str, &str)],
        data: &impl Serialize,
    ) {
        if !dev::debuggable(&self.shared) || !self.shared.fs.exists(&self.at(RECORD)) {
            return;
        }
        let _lock = self
            .shared
            .locks
            .demo
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // An existing recording that no longer parses (or grew absurdly) is
        // the developer's only copy: never silently replace it with a
        // one-page bundle, and never read it unbounded on every fetch.
        const MAX_RECORD_BYTES: u64 = 16 << 20;
        if self
            .shared
            .fs
            .stat(&self.at(RECORD))
            .is_ok_and(|stamp| stamp.len > MAX_RECORD_BYTES)
        {
            warn!("demo recording too large; not recording");
            return;
        }
        let mut bundle = match self.read::<Bundle>(RECORD) {
            Some(bundle) => bundle,
            // An empty file is how a recording is started (`touch`).
            None if self
                .shared
                .fs
                .read_bytes(&self.at(RECORD))
                .is_ok_and(|bytes| bytes.iter().all(u8::is_ascii_whitespace)) =>
            {
                Bundle::default()
            }
            None => {
                warn!("demo recording unreadable; leaving it untouched");
                return;
            }
        };
        // A recording written by a newer app: stamping it back to this
        // build's schema would silently reinterpret (and then rewrite) a
        // format this build does not understand. Leave it untouched, as
        // with an unreadable one. Schema 0 is the just-started default.
        if bundle.schema > SCHEMA {
            warn!("demo recording has a newer schema; leaving it untouched");
            return;
        }
        bundle.schema = SCHEMA;
        match serde_json::to_value(data) {
            Ok(value) => {
                bundle.pages.insert(key(name, semester, args), value);
                self.write_plain(RECORD, &bundle);
            }
            Err(error) => warn!(%error, "demo page not recorded"),
        }
    }
}

#[cfg(test)]
mod tests;
