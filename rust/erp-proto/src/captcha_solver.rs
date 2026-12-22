//! Auto-captcha solver — ACTIVATED by Kunal (22 Dec 2026, 08:20 IST),
//! wired into the login flow, but NOT YET CALIBRATED.
//!
//! Kunal's order that morning reversed the earlier sequencing: *"login
//! me AUTO CAPTCHA laga do"* — the "bana ke rakho" prep
//! (`docs/CAPTCHA-AUTO-SOLVE-PREP.md`, `docs/AUTO-CAPTCHA-PREP.md`) is
//! now live code. What that means, exactly:
//!
//! - [`AUTO_CAPTCHA_ENABLED`] is `true`: when a captcha challenge
//!   arrives, the login flow ([`crate::login_flow`]) runs the solver
//!   first, once per challenge image, before asking the student.
//! - [`AUTO_CAPTCHA_CALIBRATED`] is still `false`, and that is the
//!   honest blocker: **no real ERP captcha sample has ever been
//!   captured** — image format, answer length, charset and noise style
//!   are all unknown (`docs/ERP-MECHANICS.md` §1.5, §5), so no
//!   classifier accuracy can be measured today and the shipped
//!   [`TemplateCaptchaSolver::uncalibrated`] has zero templates and
//!   always declines. Until labelled samples are captured with the
//!   student's consent and [`evaluate_solver`] meets the enable bar
//!   ([`meets_enable_bar`]: ≥200 samples, ≥95% exact-match, ≥99%
//!   accuracy among answers the confidence gate would submit), every
//!   challenge falls back to manual entry. Flipping the calibration
//!   constant is that measured step, not a guess.
//! - The safety policy is unchanged and test-pinned: at most
//!   [`MAX_AUTO_ATTEMPTS_PER_LOGIN`] auto-filled answer may be
//!   submitted per user-initiated login, only at or above
//!   [`MIN_CONFIDENCE_MILLI`], always through
//!   [`crate::auth::AttemptGate`] (one permit = one POST), student
//!   reviews/edits the pre-filled answer and taps sign-in themselves.
//!   No retry loop, no challenge-farming, no silent submission.
//!
//! What is here (all pure, no I/O, no network):
//! - the [`CaptchaSolver`] trait + [`decide`]/[`decide_with_policy`]
//!   policy gate;
//! - the classifier pipeline that trains/calibrates the moment samples
//!   exist: grayscale → [`otsu_threshold`] → [`binarize`] →
//!   [`column_segments`] → [`normalize_cell`] → [`TemplateClassifier`]
//!   (nearest-template per cell, confidence = minimum over cells),
//!   trained from labelled whole-captcha samples via
//!   [`TemplateClassifier::train_from_labelled`];
//! - the evaluation harness ([`evaluate_solver`], [`meets_enable_bar`])
//!   implementing the prep doc's measurement protocol.
//!
//! What is deliberately NOT here: any trained template set, training
//! data, image fetching, or login submission. The pipeline is tested
//! on synthetic captchas only — no ERP captcha image has been
//! captured, scraped, or used for training. Third-party solving
//! services stay ruled out (`docs/ERP-MECHANICS.md` §5 option D): the
//! image never leaves the phone. Payment is permanently out of scope
//! and untouched by this module.

use crate::http::MAX_CAPTCHA_IMAGE_BYTES;

/// Master switch, flipped ON by Kunal's activation order
/// (22 Dec 2026, 08:20 IST). The login flow now tries the solver
/// first on every captcha challenge. This alone never submits an
/// auto-answer: [`AUTO_CAPTCHA_CALIBRATED`] and the confidence/
/// attempt policy in [`decide_with_policy`] still gate submission.
pub const AUTO_CAPTCHA_ENABLED: bool = true;

/// Calibration gate. `false` until labelled real samples exist and
/// [`evaluate_solver`] meets [`meets_enable_bar`] on a held-out set.
/// While `false`, [`decide`] always asks for manual entry no matter
/// what the solver proposes — an unmeasured classifier must not spend
/// the student's credential budget (wrong captcha consumes budget in
/// [`crate::auth`]; the ERP lockout policy is unknown and must never
/// be probed).
pub const AUTO_CAPTCHA_CALIBRATED: bool = false;

/// Hard cap on auto-submitted captcha answers per user-initiated login.
/// One wrong auto-answer costs at most one credential-budget unit;
/// after that the student types it manually. Never a retry loop.
pub const MAX_AUTO_ATTEMPTS_PER_LOGIN: u32 = 1;

/// Minimum solver confidence (per-mille, 0..=1000) before an
/// auto-answer may be pre-filled for submission. Below this the
/// student is asked to type the captcha. To be re-set from measured
/// accuracy on the labelled sample set at calibration time; the
/// enable bar ([`MIN_SUBMITTED_ACCURACY_MILLI`]) is what this
/// threshold must achieve, not the threshold value itself.
pub const MIN_CONFIDENCE_MILLI: u32 = 900;

/// Enable bar (prep doc §5.3): minimum labelled held-out samples
/// before calibration may be declared.
pub const MIN_CALIBRATION_SAMPLES: usize = 200;
/// Enable bar: whole-answer exact-match accuracy, per-mille.
pub const MIN_EXACT_MATCH_MILLI: u32 = 950;
/// Enable bar: accuracy among answers at/above
/// [`MIN_CONFIDENCE_MILLI`] (the ones that would actually be
/// submitted), per-mille.
pub const MIN_SUBMITTED_ACCURACY_MILLI: u32 = 990;

/// Normalized template cell size. Every segmented character cell is
/// resized (nearest-neighbour) to this before template matching, so
/// templates and challenge cells live in the same space regardless of
/// the ERP's render size.
pub const TEMPLATE_WIDTH: u32 = 16;
/// See [`TEMPLATE_WIDTH`].
pub const TEMPLATE_HEIGHT: u32 = 24;

/// Largest decoded grayscale image the pipeline will process, in
/// pixels. The encoded cap is [`MAX_CAPTCHA_IMAGE_BYTES`] (512 KiB);
/// this bounds the decoded allocation a hostile/broken image could
/// force (a captcha is a small rendered strip, ~1 MP is generous).
pub const MAX_DECODED_PIXELS: usize = 1_048_576;

/// If the best template for a different label is within this many
/// per-mille of the winning label, the cell is ambiguous and its
/// confidence is capped below [`MIN_CONFIDENCE_MILLI`] — the student
/// types it instead of the app guessing between two glyphs.
pub const AMBIGUITY_MARGIN_MILLI: u32 = 20;

/// A captcha image handed to a solver. Bytes stay with the caller; the
/// solver only ever sees pixels the login flow already fetched for
/// display. `gray` is the caller-decoded grayscale (row-major,
/// `width * height`, 0 = black); `None` until the shell decodes the
/// (still uncaptured) encoded format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptchaImage<'a> {
    /// Encoded image bytes as fetched (format uncaptured: PNG/JPEG/GIF
    /// all possible until capture).
    pub encoded: &'a [u8],
    /// Decoded grayscale pixels, row-major; `None` if not decoded.
    pub gray: Option<&'a [u8]>,
    /// Decoded width in pixels, 0 if unknown.
    pub width: u32,
    /// Decoded height in pixels, 0 if unknown.
    pub height: u32,
}

/// What a solver concluded. `Solved` is a *proposal*: [`decide`] still
/// gates whether it may be pre-filled, and the student can always
/// override by typing manually. The answer is never logged — `Debug`
/// redacts it to its length.
#[derive(Clone, PartialEq, Eq)]
pub enum SolveOutcome {
    /// Solver produced an answer with a confidence in per-mille.
    Solved {
        /// Proposed answer text. Never logged.
        answer: String,
        /// Confidence 0..=1000 (minimum over character cells).
        confidence_milli: u32,
    },
    /// Solver ran but is not confident enough; ask the student.
    LowConfidence,
    /// Image shape/format the solver does not handle (including: no
    /// templates trained yet); ask the student.
    Unsupported,
    /// Auto-solve is disabled.
    Disabled,
}

impl core::fmt::Debug for SolveOutcome {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SolveOutcome::Solved {
                answer,
                confidence_milli,
            } => f
                .debug_struct("Solved")
                .field("answer_len", &answer.chars().count())
                .field("confidence_milli", confidence_milli)
                .finish(),
            SolveOutcome::LowConfidence => f.write_str("LowConfidence"),
            SolveOutcome::Unsupported => f.write_str("Unsupported"),
            SolveOutcome::Disabled => f.write_str("Disabled"),
        }
    }
}

/// The plug point for an on-device OCR implementation. Implementations
/// must be pure and offline: no network, no sending the image
/// anywhere (third-party solver services are ruled out,
/// `docs/ERP-MECHANICS.md` §5 option D), and they never see the
/// username, password, cookies or session state — image in,
/// answer-or-decline out.
pub trait CaptchaSolver {
    /// Attempt to read `image`. Must never panic on malformed input;
    /// return [`SolveOutcome::Unsupported`] instead.
    fn solve(&self, image: &CaptchaImage<'_>) -> SolveOutcome;
}

/// A solver that always declines. Kept as the explicit manual-only
/// implementation (e.g. if calibration is ever revoked); the shipped
/// solver is [`TemplateCaptchaSolver::uncalibrated`], which declines
/// for the concrete reason that it has no templates yet.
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
    /// Auto-answer may be pre-filled for the student to review and
    /// submit (still through [`crate::auth::AttemptGate`], still
    /// user-initiated — the solver itself never submits).
    SubmitAuto,
    /// Show the image and let the student type the answer.
    AskManual,
}

/// Pure policy gate between a solver proposal and any submission,
/// with the switches explicit so the full truth table is testable
/// before calibration flips the constants.
///
/// Auto-submission is allowed only when ALL hold: enabled, calibrated
/// (measured accuracy met the enable bar), outcome `Solved` at or
/// above [`MIN_CONFIDENCE_MILLI`], and fewer than
/// [`MAX_AUTO_ATTEMPTS_PER_LOGIN`] auto attempts used in this login.
/// Everything else falls back to manual.
pub fn decide_with_policy(
    enabled: bool,
    calibrated: bool,
    outcome: &SolveOutcome,
    auto_attempts_used: u32,
) -> CaptchaDecision {
    if !enabled || !calibrated {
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

/// [`decide_with_policy`] with the shipped constants: enabled by
/// Kunal's 22 Dec 2026 activation, not yet calibrated, so this
/// currently always asks for manual entry.
pub fn decide(outcome: &SolveOutcome, auto_attempts_used: u32) -> CaptchaDecision {
    decide_with_policy(
        AUTO_CAPTCHA_ENABLED,
        AUTO_CAPTCHA_CALIBRATED,
        outcome,
        auto_attempts_used,
    )
}

/// An owned grayscale image (row-major, 0 = black, 255 = white):
/// one labelled calibration sample's pixels, or a synthetic test
/// captcha. Construction validates shape and the decoded-size cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayImage {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
}

impl GrayImage {
    /// `None` on zero dimensions, length mismatch, or over
    /// [`MAX_DECODED_PIXELS`].
    pub fn new(pixels: Vec<u8>, width: u32, height: u32) -> Option<Self> {
        let expected = (width as usize).checked_mul(height as usize)?;
        if width == 0 || height == 0 || pixels.len() != expected || expected > MAX_DECODED_PIXELS {
            return None;
        }
        Some(Self {
            pixels,
            width,
            height,
        })
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Borrow as a [`CaptchaImage`] with no encoded form (samples and
    /// synthetic images have pixels, not ERP bytes).
    pub fn as_captcha_image(&self) -> CaptchaImage<'_> {
        CaptchaImage {
            encoded: &[],
            gray: Some(&self.pixels),
            width: self.width,
            height: self.height,
        }
    }
}

/// Otsu threshold for a grayscale image (0 = black, 255 = white).
/// Returns the threshold that best separates foreground ink from
/// background; `None` for an empty image.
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

/// Grayscale → binarized (ink = 0), or `None` when the shape is wrong,
/// over the decoded cap, or the image is uniform (no ink/background
/// separation exists — a blank or solid image is not a captcha).
pub fn preprocess(gray: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let expected = (width as usize).checked_mul(height as usize)?;
    if width == 0 || height == 0 || gray.len() != expected || expected > MAX_DECODED_PIXELS {
        return None;
    }
    let min = gray.iter().min().copied()?;
    let max = gray.iter().max().copied()?;
    if min == max {
        return None;
    }
    let threshold = otsu_threshold(gray)?;
    Some(binarize(gray, threshold))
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
/// characters merge into one segment (a known limitation: if capture
/// shows touching glyphs, the expected-length check in
/// [`TemplateCaptchaSolver`] declines to manual rather than guessing,
/// and segmentation then needs the expected count or a sequence
/// model). Returns empty on shape mismatch.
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

/// One character cell normalized to [`TEMPLATE_WIDTH`] x
/// [`TEMPLATE_HEIGHT`] binary pixels (ink = 0, background = 255).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryCell {
    pixels: Vec<u8>,
}

impl BinaryCell {
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// Crop one segment out of a binarized image, trim blank rows, and
/// resize nearest-neighbour to template size. `None` when the segment
/// holds no ink or the shape is wrong.
pub fn normalize_cell(
    binary: &[u8],
    width: u32,
    height: u32,
    segment: ColumnSegment,
) -> Option<BinaryCell> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || binary.len() != w.saturating_mul(h) {
        return None;
    }
    let x0 = segment.x_start as usize;
    let x1 = segment.x_end as usize;
    if x0 > x1 || x1 >= w {
        return None;
    }
    let ink_at = |x: usize, y: usize| binary.get(y * w + x) == Some(&0);
    let mut y0: Option<usize> = None;
    let mut y1 = 0usize;
    for y in 0..h {
        if (x0..=x1).any(|x| ink_at(x, y)) {
            if y0.is_none() {
                y0 = Some(y);
            }
            y1 = y;
        }
    }
    let y0 = y0?;
    let (src_w, src_h) = (x1 - x0 + 1, y1 - y0 + 1);
    let (dst_w, dst_h) = (TEMPLATE_WIDTH as usize, TEMPLATE_HEIGHT as usize);
    let mut pixels = vec![255u8; dst_w * dst_h];
    for dy in 0..dst_h {
        let sy = y0 + dy * src_h / dst_h;
        for dx in 0..dst_w {
            let sx = x0 + dx * src_w / dst_w;
            if ink_at(sx, sy)
                && let Some(slot) = pixels.get_mut(dy * dst_w + dx)
            {
                *slot = 0;
            }
        }
    }
    Some(BinaryCell { pixels })
}

/// Segment + normalize every character cell in a binarized image,
/// left to right. Empty when nothing segmentable is present.
pub fn extract_cells(binary: &[u8], width: u32, height: u32) -> Vec<BinaryCell> {
    column_segments(binary, width, height)
        .into_iter()
        .filter_map(|segment| normalize_cell(binary, width, height, segment))
        .collect()
}

/// One labelled template exemplar: a normalized cell and its character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub label: char,
    pub cell: BinaryCell,
}

/// Outcome of training from labelled samples. Skipped samples are the
/// ones whose segment count did not match the answer length (touching
/// glyphs, noise bridges) — counted, never silently forced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrainReport {
    pub used_samples: usize,
    pub skipped_samples: usize,
    pub templates: usize,
}

/// What [`TemplateClassifier::classify`] concluded for one cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassifiedCell {
    pub label: char,
    /// Per-mille similarity to the winning template, capped below
    /// [`MIN_CONFIDENCE_MILLI`] when a different label is within
    /// [`AMBIGUITY_MARGIN_MILLI`] (ambiguous glyph).
    pub confidence_milli: u32,
    /// Best similarity among templates of a different label, if any.
    pub runner_up_milli: Option<u32>,
}

/// Per-character classifier interface: the seam where a future CNN or
/// platform-OCR cell classifier would plug in without touching the
/// login flow. Implementations are pure and offline.
pub trait CellClassifier {
    /// Classify one normalized cell; `None` = cannot classify
    /// (e.g. no templates trained), which declines the whole captcha
    /// to manual entry.
    fn classify(&self, cell: &BinaryCell) -> Option<ClassifiedCell>;
}

/// Nearest-template classifier: each cell is matched against labelled
/// exemplars by pixel agreement. Deterministic, tiny, no ML runtime —
/// the right first classifier if capture shows a clean fixed-font
/// captcha (prep doc §2 option 1). Ships empty
/// ([`TemplateCaptchaSolver::uncalibrated`]) until samples exist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TemplateClassifier {
    templates: Vec<Template>,
}

impl TemplateClassifier {
    pub fn new(templates: Vec<Template>) -> Self {
        Self { templates }
    }

    pub fn template_count(&self) -> usize {
        self.templates.len()
    }

    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    /// Train from labelled whole-captcha samples `(image, answer)` —
    /// the calibration path once consented capture exists. A sample
    /// contributes one template per character only when its segment
    /// count equals the answer length; otherwise it is skipped and
    /// counted in the report.
    pub fn train_from_labelled(samples: &[(GrayImage, String)]) -> (Self, TrainReport) {
        let mut templates = Vec::new();
        let mut used = 0usize;
        let mut skipped = 0usize;
        for (image, answer) in samples {
            let labels: Vec<char> = answer.chars().collect();
            let cells = preprocess(image.pixels(), image.width(), image.height())
                .map(|binary| extract_cells(&binary, image.width(), image.height()))
                .unwrap_or_default();
            if labels.is_empty() || cells.len() != labels.len() {
                skipped += 1;
                continue;
            }
            used += 1;
            for (label, cell) in labels.into_iter().zip(cells) {
                templates.push(Template { label, cell });
            }
        }
        let report = TrainReport {
            used_samples: used,
            skipped_samples: skipped,
            templates: templates.len(),
        };
        (Self { templates }, report)
    }
}

fn similarity_milli(a: &[u8], b: &[u8]) -> u32 {
    if a.is_empty() || a.len() != b.len() {
        return 0;
    }
    let matches = a.iter().zip(b.iter()).filter(|(x, y)| x == y).count();
    u32::try_from(matches.saturating_mul(1000) / a.len()).unwrap_or(1000)
}

impl CellClassifier for TemplateClassifier {
    fn classify(&self, cell: &BinaryCell) -> Option<ClassifiedCell> {
        let mut best: Option<(char, u32)> = None;
        for template in &self.templates {
            let score = similarity_milli(cell.pixels(), template.cell.pixels());
            if best.is_none_or(|(_, best_score)| score > best_score) {
                best = Some((template.label, score));
            }
        }
        let (label, score) = best?;
        let runner_up = self
            .templates
            .iter()
            .filter(|t| t.label != label)
            .map(|t| similarity_milli(cell.pixels(), t.cell.pixels()))
            .max();
        let ambiguous =
            runner_up.is_some_and(|runner| score.saturating_sub(runner) < AMBIGUITY_MARGIN_MILLI);
        let confidence_milli = if ambiguous {
            score.min(MIN_CONFIDENCE_MILLI - 1)
        } else {
            score
        };
        Some(ClassifiedCell {
            label,
            confidence_milli,
            runner_up_milli: runner_up,
        })
    }
}

/// Answer constraints learned at capture time. Both `None` today —
/// length and charset are uncaptured — and the solver then accepts
/// whatever segment count/labels the classifier produces (still
/// gated by calibration before anything is submitted).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SolverConfig {
    pub expected_len: Option<usize>,
    pub charset: Option<String>,
}

/// The shipped solver: preprocessing + segmentation + a
/// [`CellClassifier`]. Generic over the classifier so a CNN/OCR cell
/// classifier can replace templates behind the same pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateCaptchaSolver<C: CellClassifier = TemplateClassifier> {
    classifier: C,
    config: SolverConfig,
}

impl TemplateCaptchaSolver<TemplateClassifier> {
    /// Today's production solver: enabled by Kunal's activation, but
    /// with zero templates because no labelled ERP sample exists yet.
    /// It therefore always declines ([`SolveOutcome::Unsupported`])
    /// and every challenge falls back to manual entry — until
    /// calibration supplies templates and flips
    /// [`AUTO_CAPTCHA_CALIBRATED`].
    pub fn uncalibrated() -> Self {
        Self {
            classifier: TemplateClassifier::default(),
            config: SolverConfig::default(),
        }
    }
}

impl<C: CellClassifier> TemplateCaptchaSolver<C> {
    pub fn new(classifier: C, config: SolverConfig) -> Self {
        Self { classifier, config }
    }

    pub fn config(&self) -> &SolverConfig {
        &self.config
    }

    /// Solve decoded grayscale pixels directly (the shell decodes the
    /// encoded image; samples/synthetic tests call this path).
    pub fn solve_gray(&self, gray: &[u8], width: u32, height: u32) -> SolveOutcome {
        let Some(binary) = preprocess(gray, width, height) else {
            return SolveOutcome::Unsupported;
        };
        let cells = extract_cells(&binary, width, height);
        if cells.is_empty() {
            return SolveOutcome::Unsupported;
        }
        if let Some(expected) = self.config.expected_len
            && cells.len() != expected
        {
            // Touching glyphs merged, or noise split a glyph:
            // guessing a split would spend credential budget.
            return SolveOutcome::LowConfidence;
        }
        let mut answer = String::new();
        let mut confidence_milli = 1000u32;
        for cell in &cells {
            let Some(classified) = self.classifier.classify(cell) else {
                return SolveOutcome::Unsupported;
            };
            if let Some(charset) = &self.config.charset
                && !charset.contains(classified.label)
            {
                return SolveOutcome::LowConfidence;
            }
            answer.push(classified.label);
            // Minimum over cells, not the average: one unsure
            // character makes the whole answer unsure.
            confidence_milli = confidence_milli.min(classified.confidence_milli);
        }
        SolveOutcome::Solved {
            answer,
            confidence_milli,
        }
    }
}

impl<C: CellClassifier> CaptchaSolver for TemplateCaptchaSolver<C> {
    fn solve(&self, image: &CaptchaImage<'_>) -> SolveOutcome {
        if image.encoded.len() > MAX_CAPTCHA_IMAGE_BYTES {
            return SolveOutcome::Unsupported;
        }
        match image.gray {
            Some(gray) => self.solve_gray(gray, image.width, image.height),
            // Encoded format uncaptured and not yet decoded by the
            // shell: nothing honest to solve from.
            None => SolveOutcome::Unsupported,
        }
    }
}

/// Measured accuracy over a labelled set (prep doc §5.2). Counts only
/// — answers themselves are never stored in the report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EvalReport {
    pub total: usize,
    /// Whole answer exactly correct.
    pub exact_match: usize,
    pub per_char_correct: usize,
    pub per_char_total: usize,
    /// Answers the confidence gate would submit
    /// (`decide_with_policy(true, true, …)`), i.e. threshold behaviour
    /// measured independently of the calibration constant.
    pub submitted: usize,
    /// Of those, how many were exactly correct.
    pub submitted_exact: usize,
}

/// Run `solver` over labelled `(image, answer)` samples. This is the
/// offline evaluation that must meet [`meets_enable_bar`] on held-out
/// samples before [`AUTO_CAPTCHA_CALIBRATED`] may flip.
pub fn evaluate_solver<S: CaptchaSolver>(
    solver: &S,
    samples: &[(GrayImage, String)],
) -> EvalReport {
    let mut report = EvalReport::default();
    for (image, expected) in samples {
        report.total += 1;
        let outcome = solver.solve(&image.as_captcha_image());
        if let SolveOutcome::Solved { answer, .. } = &outcome {
            if answer == expected {
                report.exact_match += 1;
            }
            let expected_chars: Vec<char> = expected.chars().collect();
            let answer_chars: Vec<char> = answer.chars().collect();
            report.per_char_total += expected_chars.len();
            report.per_char_correct += expected_chars
                .iter()
                .zip(answer_chars.iter())
                .filter(|(e, a)| e == a)
                .count();
        } else {
            report.per_char_total += expected.chars().count();
        }
        if decide_with_policy(true, true, &outcome, 0) == CaptchaDecision::SubmitAuto {
            report.submitted += 1;
            if let SolveOutcome::Solved { answer, .. } = &outcome
                && answer == expected
            {
                report.submitted_exact += 1;
            }
        }
    }
    report
}

/// The calibration enable bar (prep doc §5.3), integer-exact: at
/// least [`MIN_CALIBRATION_SAMPLES`] held-out samples, exact-match
/// ≥ [`MIN_EXACT_MATCH_MILLI`], and among gate-submitted answers
/// accuracy ≥ [`MIN_SUBMITTED_ACCURACY_MILLI`] with at least one
/// submission (a solver that submits nothing has not earned enabling,
/// however accurate its silence).
pub fn meets_enable_bar(report: &EvalReport) -> bool {
    report.total >= MIN_CALIBRATION_SAMPLES
        && report.exact_match.saturating_mul(1000)
            >= (MIN_EXACT_MATCH_MILLI as usize).saturating_mul(report.total)
        && report.submitted > 0
        && report.submitted_exact.saturating_mul(1000)
            >= (MIN_SUBMITTED_ACCURACY_MILLI as usize).saturating_mul(report.submitted)
}
