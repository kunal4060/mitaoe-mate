//! Auto-captcha solver — PREP ONLY, NOT ENABLED, NOT WIRED.
//!
//! Kunal's decision (22 Dec 2026): manual captcha first (student reads
//! the image in-app and types the answer); auto-solve may be added later
//! only when he explicitly says so. This module exists so that day is a
//! small wiring job, not a from-scratch design. Nothing in the app calls
//! anything here: there is no caller in `erp-proto`, `vmate-core`, the
//! Kotlin shell, or MCP, and [`AUTO_CAPTCHA_ENABLED`] is a constant
//! `false` pinned by tests. Full design + enable checklist:
//! `docs/CAPTCHA-AUTO-SOLVE-PREP.md`.
//!
//! What is here (all pure, no I/O, no model, no network):
//! - the [`CaptchaSolver`] trait a future on-device OCR implementation
//!   will implement, plus [`DisabledSolver`], the only implementation
//!   that exists today — it always declines;
//! - the confidence/attempt policy ([`decide`]) that keeps a wrong
//!   auto-answer from ever becoming a lockout risk: at most
//!   [`MAX_AUTO_ATTEMPTS_PER_LOGIN`] auto submission per user-initiated
//!   login, only above [`MIN_CONFIDENCE_MILLI`], otherwise the student
//!   is asked to type it (manual is always the fallback);
//! - image-preprocessing helpers a future OCR pipeline will need
//!   ([`otsu_threshold`], [`binarize`], [`column_segments`]) operating
//!   on caller-supplied grayscale pixels. They are generic image
//!   utilities, tested on synthetic pixels only — no ERP captcha image
//!   has been captured, scraped, or used for training.
//!
//! What is deliberately NOT here: any OCR model, template set, training
//! data, image fetching, or login submission. The captcha's image
//! format, length and charset are still uncaptured
//! (`docs/ERP-MECHANICS.md` §1.5, §5), so no solver can be built or
//! accuracy-measured until Phase 2 capture supplies labelled samples
//! with the student's consent and Kunal approves enabling.

/// Master switch. Constant `false`, not a setting: flipping this is
/// part of the enable checklist in `docs/CAPTCHA-AUTO-SOLVE-PREP.md`
/// and happens only on Kunal's explicit word.
pub const AUTO_CAPTCHA_ENABLED: bool = false;

/// Hard cap on auto-submitted captcha answers per user-initiated login.
/// One wrong auto-answer costs at most one credential-budget unit in
/// [`crate::auth`] (wrong captcha consumes budget there); after that
/// the student types it manually. Never a retry loop.
pub const MAX_AUTO_ATTEMPTS_PER_LOGIN: u32 = 1;

/// Minimum solver confidence (per-mille, 0..=1000) before an
/// auto-answer may even be offered for submission. Below this the
/// student is asked to type the captcha. The value is a starting gate,
/// to be re-set from measured accuracy on a labelled sample set before
/// enabling (see the prep doc's measurement protocol).
pub const MIN_CONFIDENCE_MILLI: u32 = 900;

/// A captcha image handed to a solver. Bytes stay with the caller; the
/// solver only ever sees pixels the login flow already fetched for
/// display. `width`/`height` are 0 when the format is not yet decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptchaImage<'a> {
    /// Encoded image bytes as fetched (format uncaptured: PNG/JPEG/GIF
    /// all possible until Phase 2 capture).
    pub encoded: &'a [u8],
    /// Decoded width in pixels, 0 if unknown.
    pub width: u32,
    /// Decoded height in pixels, 0 if unknown.
    pub height: u32,
}

/// What a solver concluded. `Solved` is a *proposal*: [`decide`] still
/// gates whether it may be submitted, and the student can always
/// override by typing manually.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolveOutcome {
    /// Solver produced an answer with a confidence in per-mille.
    Solved {
        /// Proposed answer text. Never logged.
        answer: String,
        /// Confidence 0..=1000.
        confidence_milli: u32,
    },
    /// Solver ran but is not confident enough; ask the student.
    LowConfidence,
    /// Image shape/format the solver does not handle; ask the student.
    Unsupported,
    /// Auto-solve is disabled (the only outcome possible today).
    Disabled,
}

/// The plug point for a future on-device OCR implementation.
/// Implementations must be pure and offline: no network, no sending
/// the image anywhere (third-party solver services are ruled out,
/// `docs/ERP-MECHANICS.md` §5 option D).
pub trait CaptchaSolver {
    /// Attempt to read `image`. Must never panic on malformed input;
    /// return [`SolveOutcome::Unsupported`] instead.
    fn solve(&self, image: &CaptchaImage<'_>) -> SolveOutcome;
}

/// The only solver that exists today: always declines, so the manual
/// flow is the only flow. Replacing this with a real implementation
/// is an enable-checklist step, not a config change.
#[derive(Debug, Clone, Copy, Default)]
pub struct DisabledSolver;

impl CaptchaSolver for DisabledSolver {
    fn solve(&self, _image: &CaptchaImage<'_>) -> SolveOutcome {
        SolveOutcome::Disabled
    }
}

/// What the login flow should do with a solver outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptchaDecision {
    /// Auto-answer may be submitted (still through
    /// [`crate::auth::AttemptGate`], still user-initiated).
    SubmitAuto,
    /// Show the image and let the student type the answer.
    AskManual,
}

/// Pure policy gate between a solver proposal and any submission.
///
/// Auto-submission is allowed only when ALL hold: the master switch is
/// on, the outcome is `Solved` at or above [`MIN_CONFIDENCE_MILLI`],
/// and fewer than [`MAX_AUTO_ATTEMPTS_PER_LOGIN`] auto attempts have
/// been used in this login. Everything else falls back to manual —
/// including every outcome while [`AUTO_CAPTCHA_ENABLED`] is `false`.
pub fn decide(outcome: &SolveOutcome, auto_attempts_used: u32) -> CaptchaDecision {
    if !AUTO_CAPTCHA_ENABLED {
        return CaptchaDecision::AskManual;
    }
    match outcome {
        SolveOutcome::Solved {
            confidence_milli, ..
        } if *confidence_milli >= MIN_CONFIDENCE_MILLI
            && auto_attempts_used < MAX_AUTO_ATTEMPTS_PER_LOGIN =>
        {
            CaptchaDecision::SubmitAuto
        }
        _ => CaptchaDecision::AskManual,
    }
}

/// Otsu threshold for a grayscale image (0 = black, 255 = white).
/// Returns the threshold that best separates foreground ink from
/// background; `None` for an empty image. Generic preprocessing for a
/// future OCR pipeline; tested on synthetic pixels only.
pub fn otsu_threshold(gray: &[u8]) -> Option<u8> {
    if gray.is_empty() {
        return None;
    }
    let mut hist = [0u64; 256];
    for &p in gray {
        if let Some(slot) = hist.get_mut(usize::from(p)) {
            *slot += 1;
        }
    }
    let total = gray.len() as f64;
    let sum_all: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, &c)| i as f64 * c as f64)
        .sum();
    let mut best_t = 0u8;
    let mut best_var = -1.0f64;
    let mut weight_bg = 0.0f64;
    let mut sum_bg = 0.0f64;
    for (i, &count) in hist.iter().enumerate() {
        weight_bg += count as f64;
        if weight_bg == 0.0 {
            continue;
        }
        let weight_fg = total - weight_bg;
        if weight_fg == 0.0 {
            break;
        }
        sum_bg += i as f64 * count as f64;
        let mean_bg = sum_bg / weight_bg;
        let mean_fg = (sum_all - sum_bg) / weight_fg;
        let between = weight_bg * weight_fg * (mean_bg - mean_fg).powi(2);
        if between > best_var {
            best_var = between;
            best_t = u8::try_from(i).unwrap_or(u8::MAX);
        }
    }
    Some(best_t)
}

/// Binarize grayscale pixels at `threshold`: ink (<= threshold) becomes
/// 0, background becomes 255. Length is preserved.
pub fn binarize(gray: &[u8], threshold: u8) -> Vec<u8> {
    gray.iter()
        .map(|&p| if p <= threshold { 0 } else { 255 })
        .collect()
}

/// One vertical slice of a binarized image: a run of columns that
/// contain ink, i.e. a candidate character cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnSegment {
    /// First ink column (inclusive).
    pub x_start: u32,
    /// Last ink column (inclusive).
    pub x_end: u32,
}

/// Segment a binarized image (row-major, `width` x `height`, ink = 0)
/// into column runs containing ink, left to right. Runs separated by
/// at least one fully blank column are separate segments; touching
/// characters merge into one segment (a known limitation a future
/// pipeline must handle, e.g. by expected character count).
/// Returns empty on shape mismatch.
pub fn column_segments(binary: &[u8], width: u32, height: u32) -> Vec<ColumnSegment> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || binary.len() != w.saturating_mul(h) {
        return Vec::new();
    }
    let mut segments = Vec::new();
    let mut run_start: Option<u32> = None;
    for x in 0..w {
        let has_ink = (0..h).any(|y| binary.get(y * w + x) == Some(&0));
        match (has_ink, run_start) {
            (true, None) => run_start = u32::try_from(x).ok(),
            (false, Some(start)) => {
                if let Ok(end) = u32::try_from(x - 1) {
                    segments.push(ColumnSegment {
                        x_start: start,
                        x_end: end,
                    });
                }
                run_start = None;
            }
            _ => {}
        }
    }
    if let (Some(start), Ok(end)) = (run_start, u32::try_from(w - 1)) {
        segments.push(ColumnSegment {
            x_start: start,
            x_end: end,
        });
    }
    segments
}
