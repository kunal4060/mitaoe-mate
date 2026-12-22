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
//! Kunal's follow-up the same day (09:51 IST): the app ships on
//! manual captcha and auto-captcha work continues in the background
//! without blocking it. The §10 robustness work is that background
//! work; it changes no constant and no decision — manual entry is
//! still the only flow that can submit.
//!
//! What is here (all pure, no I/O, no network):
//! - the [`CaptchaSolver`] trait + [`decide`]/[`decide_with_policy`]
//!   policy gate;
//! - the classifier pipeline that trains/calibrates the moment samples
//!   exist: grayscale → [`preprocess`] (Otsu + polarity normalization)
//!   → [`denoise_binary`] (speckle removal, pinhole fill) →
//!   [`column_segments`] (+ over-segmentation merge when the answer
//!   length is known) → [`normalize_cell`] (area-average, partial
//!   aspect normalization) → [`TemplateClassifier`]
//!   (nearest-template per cell with ±1 px shift tolerance,
//!   confidence = minimum over cells of similarity + half the
//!   runner-up margin), trained with deterministic augmentation from
//!   labelled whole-captcha samples via
//!   [`TemplateClassifier::train_from_labelled`]. Robustness of this
//!   pipeline on held-out synthetic noise/rotation/scale families is
//!   measured in prep doc §10 — synthetic only, never ERP accuracy;
//! - the evaluation harness ([`evaluate_solver`], [`meets_enable_bar`])
//!   implementing the prep doc's measurement protocol;
//! - calibration tooling ([`SampleCollection`], [`calibration_gate`],
//!   [`calibrate_from_collection`]): the versioned sample-collection
//!   format and the provenance-aware gate (≥200 held-out samples,
//!   ≥95% exact-match, ≥99% submitted accuracy) that synthetic data
//!   can never pass. Tooling only — it collects nothing, logs into
//!   nothing, and never flips [`AUTO_CAPTCHA_CALIBRATED`] by itself.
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

/// Most column segments [`extract_cells_expected`] will process.
/// A captcha answer is at most [`MAX_LABEL_LEN`] characters; even
/// heavily over-segmented glyphs stay far below this. Beyond it the
/// image is noise/hostile geometry (e.g. a 1 MP alternating-column
/// strip yields ~500k segments): merging those down to an expected
/// count is quadratic and normalizing/classifying each is unbounded
/// work, so extraction declines (empty) and the student types it.
pub const MAX_CAPTCHA_SEGMENTS: usize = 256;

/// If the best template for a different label is within this many
/// per-mille of the winning label, the cell is ambiguous and its
/// confidence is capped below [`MIN_CONFIDENCE_MILLI`] — the student
/// types it instead of the app guessing between two glyphs.
pub const AMBIGUITY_MARGIN_MILLI: u32 = 20;

/// Most templates one labelled character cell contributes in
/// [`TemplateClassifier::train_from_labelled`]: the cell itself plus
/// its deterministic augmentations (shifts, dilate/erode, rotations,
/// rescalings), before per-cell deduplication.
pub const MAX_TEMPLATES_PER_CELL: usize = 17;

/// A captcha image handed to a solver. Bytes stay with the caller; the
/// solver only ever sees pixels the login flow already fetched for
/// display. `gray` is the caller-decoded grayscale (row-major,
/// `width * height`, 0 = black); `None` until the shell decodes the
/// (still uncaptured) encoded format.
#[derive(Clone, Copy, PartialEq, Eq)]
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

impl core::fmt::Debug for CaptchaImage<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Lengths/dimensions only: the bytes/pixels are a readable
        // captcha answer and must never reach a log via `{:?}`.
        f.debug_struct("CaptchaImage")
            .field("encoded_len", &self.encoded.len())
            .field("gray_len", &self.gray.map(|gray| gray.len()))
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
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
            // Per-mille is 0..=1000 by contract; an out-of-range
            // value is a broken solver, not extra confidence.
            && *confidence_milli <= 1000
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
#[derive(Clone, PartialEq, Eq)]
pub struct GrayImage {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
}

impl core::fmt::Debug for GrayImage {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Dimensions only: the pixels are a readable captcha answer.
        f.debug_struct("GrayImage")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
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
///
/// Polarity is normalized: a captcha's background is the majority
/// class, so if the dark side of the Otsu split covers more than half
/// the image the render must be light ink on a dark background and
/// the binarization is inverted. Without this an inverted captcha
/// binarizes to one solid ink blob with no segmentable characters.
/// (A hypothetical captcha whose glyphs genuinely cover >50% of the
/// strip would be misread as inverted; glyph coverage that high
/// leaves no background to segment against anyway, and the
/// expected-length/charset checks decline it to manual.)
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
    let dark = gray.iter().filter(|&&p| p <= threshold).count();
    if dark * 2 > gray.len() {
        // Light ink on dark background: ink is the bright minority.
        Some(
            gray.iter()
                .map(|&p| if p > threshold { 0 } else { 255 })
                .collect(),
        )
    } else {
        Some(binarize(gray, threshold))
    }
}

/// Remove speckle noise from a binarized image (ink = 0) and fill
/// pinholes, so salt noise cannot invent character segments and
/// pepper noise cannot sever glyph strokes:
///
/// - an ink connected component (8-connectivity) is dropped when it
///   is tiny in absolute terms (≤3 px), or when it is much shorter
///   than the tallest component (<¼ of its height) *and* much
///   smaller than the largest (<⅛ of its area) — the shape of a
///   speckle cluster next to real glyphs. A separated glyph fragment
///   (e.g. a punched-off crossbar) keeps most of a glyph's area and
///   survives; a detached dot (the dot of an `i`) is dropped, which
///   the remaining stem still classifies from.
/// - a background pixel with ≥7 ink neighbours (of 8) becomes ink,
///   closing single-pixel holes punched inside strokes.
///
/// Shape mismatch returns the input unchanged. Pure and
/// deterministic; applied by [`extract_cells`] so training and
/// solving always see the same cleaned image. It deliberately does
/// not try to remove noise *lines* through the text — a line is a
/// large component, and guessing which large components are not
/// glyphs is how real strokes get deleted; touching/merged glyphs
/// still decline to manual via the expected-length check.
pub fn denoise_binary(binary: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || binary.len() != w.saturating_mul(h) {
        return binary.to_vec();
    }
    if binary.len() > MAX_DECODED_PIXELS {
        // Over the decoded cap (the pipeline's `preprocess` already
        // refuses these; a direct caller must not bypass it into an
        // 8-bytes-per-pixel component map). Empty declines upstream.
        return Vec::new();
    }
    let ink = |x: usize, y: usize| binary.get(y * w + x) == Some(&0);
    // Connected components of ink, 8-connectivity.
    let mut component_of = vec![usize::MAX; w * h];
    let mut components: Vec<Vec<usize>> = Vec::new();
    for start in 0..w * h {
        if binary.get(start) != Some(&0) || component_of.get(start) != Some(&usize::MAX) {
            continue;
        }
        let id = components.len();
        let mut stack = vec![start];
        if let Some(slot) = component_of.get_mut(start) {
            *slot = id;
        }
        let mut members = Vec::new();
        while let Some(idx) = stack.pop() {
            members.push(idx);
            let (x, y) = (idx % w, idx / w);
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let nidx = ny as usize * w + nx as usize;
                    if binary.get(nidx) == Some(&0) && component_of.get(nidx) == Some(&usize::MAX) {
                        if let Some(slot) = component_of.get_mut(nidx) {
                            *slot = id;
                        }
                        stack.push(nidx);
                    }
                }
            }
        }
        components.push(members);
    }
    if components.is_empty() {
        return binary.to_vec();
    }
    let stats: Vec<(usize, usize)> = components
        .iter()
        .map(|members| {
            let min_y = members.iter().map(|i| i / w).min().unwrap_or(0);
            let max_y = members.iter().map(|i| i / w).max().unwrap_or(0);
            (members.len(), max_y - min_y + 1)
        })
        .collect();
    let max_area = stats.iter().map(|s| s.0).max().unwrap_or(0);
    let max_height = stats.iter().map(|s| s.1).max().unwrap_or(0);
    let mut out = binary.to_vec();
    for (members, &(area, comp_height)) in components.iter().zip(&stats) {
        let speckle = area <= 3 || (comp_height * 4 < max_height && area * 8 < max_area);
        if speckle {
            for &idx in members {
                if let Some(slot) = out.get_mut(idx) {
                    *slot = 255;
                }
            }
        }
    }
    // Pinhole fill, judged on the speckle-cleaned snapshot.
    let snapshot = out.clone();
    let snap_ink = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && x < w as i32
            && y < h as i32
            && snapshot.get(y as usize * w + x as usize) == Some(&0)
    };
    for y in 0..h {
        for x in 0..w {
            if ink(x, y) || out.get(y * w + x) == Some(&0) {
                continue;
            }
            let neighbours = (-1i32..=1)
                .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
                .filter(|&(dx, dy)| (dx, dy) != (0, 0) && snap_ink(x as i32 + dx, y as i32 + dy))
                .count();
            if neighbours >= 7
                && let Some(slot) = out.get_mut(y * w + x)
            {
                *slot = 0;
            }
        }
    }
    out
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
    if w == 0 || h == 0 || binary.len() != w.saturating_mul(h) || binary.len() > MAX_DECODED_PIXELS
    {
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
#[derive(Clone, PartialEq, Eq)]
pub struct BinaryCell {
    pixels: Vec<u8>,
}

impl core::fmt::Debug for BinaryCell {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Ink count only: the pixels are a readable glyph.
        f.debug_struct("BinaryCell")
            .field("pixel_count", &self.pixels.len())
            .field(
                "ink_count",
                &self.pixels.iter().filter(|&&p| p == 0).count(),
            )
            .finish()
    }
}

impl BinaryCell {
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// Crop one segment out of a binarized image, trim blank rows, and
/// resize to template size. `None` when the segment holds no ink or
/// the shape is wrong.
///
/// The resize uses exact area-average sampling — a template pixel
/// becomes ink when ≥30% of its source box is ink — with partial
/// aspect normalization: height always fills the template, width
/// follows the square root of the aspect-ratio change (centred,
/// background padding). The earlier nearest-neighbour stretch
/// aliased badly off the training scale: a correctly-read glyph at
/// 1.2× or 3.4× scored below the confidence gate on sampling
/// artefacts alone. Full aspect preservation was measured too and
/// lost: a rotated glyph's bounding box grows, so fit-inside
/// shrinks the glyph itself away from its template. The square-root
/// compromise keeps some width discrimination (a narrow `1` stays
/// narrower than an `M`) without letting bounding-box growth shrink
/// rotated glyphs. Training and solving share this function, so
/// templates and challenge cells always live in the same normalized
/// space. (Measured comparison: prep doc §10.)
pub fn normalize_cell(
    binary: &[u8],
    width: u32,
    height: u32,
    segment: ColumnSegment,
) -> Option<BinaryCell> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || binary.len() != w.saturating_mul(h) || binary.len() > MAX_DECODED_PIXELS
    {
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
    let (src_w, src_h) = ((x1 - x0 + 1) as f64, (y1 - y0 + 1) as f64);
    let (dst_w, dst_h) = (TEMPLATE_WIDTH as usize, TEMPLATE_HEIGHT as usize);
    let aspect_ratio = (src_w / src_h) / (dst_w as f64 / dst_h as f64);
    let out_w = ((dst_w as f64 * aspect_ratio.sqrt()).round() as usize).clamp(1, dst_w);
    let out_h = dst_h;
    let (off_x, off_y) = ((dst_w - out_w) / 2, (dst_h - out_h) / 2);
    let mut pixels = vec![255u8; dst_w * dst_h];
    for dy in 0..out_h {
        // Source box this template row covers, in image coordinates.
        let box_y0 = y0 as f64 + dy as f64 * src_h / out_h as f64;
        let box_y1 = y0 as f64 + (dy + 1) as f64 * src_h / out_h as f64;
        for dx in 0..out_w {
            let box_x0 = x0 as f64 + dx as f64 * src_w / out_w as f64;
            let box_x1 = x0 as f64 + (dx + 1) as f64 * src_w / out_w as f64;
            // Exact ink coverage of the box (overlap-area weighted).
            let mut ink_area = 0.0f64;
            let mut sy = box_y0.floor() as usize;
            while (sy as f64) < box_y1 {
                let overlap_y = (box_y1.min(sy as f64 + 1.0) - box_y0.max(sy as f64)).max(0.0);
                let mut sx = box_x0.floor() as usize;
                while (sx as f64) < box_x1 {
                    let overlap_x = (box_x1.min(sx as f64 + 1.0) - box_x0.max(sx as f64)).max(0.0);
                    if ink_at(sx, sy) {
                        ink_area += overlap_x * overlap_y;
                    }
                    sx += 1;
                }
                sy += 1;
            }
            let coverage = ink_area / ((box_x1 - box_x0) * (box_y1 - box_y0));
            if coverage >= 0.30
                && let Some(slot) = pixels.get_mut((off_y + dy) * dst_w + off_x + dx)
            {
                *slot = 0;
            }
        }
    }
    Some(BinaryCell { pixels })
}

/// Denoise ([`denoise_binary`]), then segment + normalize every
/// character cell in a binarized image, left to right. Empty when
/// nothing segmentable is present.
pub fn extract_cells(binary: &[u8], width: u32, height: u32) -> Vec<BinaryCell> {
    extract_cells_expected(binary, width, height, None)
}

/// [`extract_cells`] with the expected character count, when known
/// (solver config, or a training label's length). Over-segmentation
/// — a glyph severed by pepper noise or a thin rotated stroke into
/// two column runs, or a surviving noise fragment — is repaired by
/// repeatedly merging the adjacent pair with the smallest blank gap
/// until the count matches: fragments of one glyph sit closer to
/// each other than to the next glyph. Under-segmentation (touching
/// glyphs merged into one run) is deliberately NOT repaired by
/// splitting: where one glyph ends inside a merged blob is a guess,
/// and the solver declines those to manual instead.
pub fn extract_cells_expected(
    binary: &[u8],
    width: u32,
    height: u32,
    expected: Option<usize>,
) -> Vec<BinaryCell> {
    if expected == Some(0) {
        // Zero expected characters means zero cells; merging down
        // to one segment (the loop below stops at one) would
        // invent a character the caller said does not exist.
        return Vec::new();
    }
    let cleaned = denoise_binary(binary, width, height);
    let mut segments = column_segments(&cleaned, width, height);
    if segments.len() > MAX_CAPTCHA_SEGMENTS {
        // Noise/hostile geometry, not a captcha (see the cap's docs):
        // decline instead of quadratic merging / unbounded cells.
        return Vec::new();
    }
    if let Some(expected) = expected {
        while segments.len() > expected && segments.len() >= 2 {
            // Adjacent pair with the smallest blank gap between runs.
            let mut merge_at = 0usize;
            let mut smallest_gap = u32::MAX;
            for (i, pair) in segments.windows(2).enumerate() {
                let (Some(left), Some(right)) = (pair.first(), pair.get(1)) else {
                    continue;
                };
                let gap = right.x_start.saturating_sub(left.x_end).saturating_sub(1);
                if gap < smallest_gap {
                    smallest_gap = gap;
                    merge_at = i;
                }
            }
            let (Some(left), Some(right)) = (segments.get(merge_at), segments.get(merge_at + 1))
            else {
                break;
            };
            let merged = ColumnSegment {
                x_start: left.x_start,
                x_end: right.x_end,
            };
            segments.splice(merge_at..=merge_at + 1, [merged]);
        }
    }
    segments
        .into_iter()
        .filter_map(|segment| normalize_cell(&cleaned, width, height, segment))
        .collect()
}

/// One labelled template exemplar: a normalized cell and its character.
#[derive(Clone, PartialEq, Eq)]
pub struct Template {
    pub label: char,
    pub cell: BinaryCell,
}

impl core::fmt::Debug for Template {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Label and glyph are answer material; neither is logged.
        f.debug_struct("Template")
            .field("cell", &self.cell)
            .finish_non_exhaustive()
    }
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
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ClassifiedCell {
    pub label: char,
    /// Per-mille confidence: winning similarity plus half the margin
    /// over the best different label, capped below
    /// [`MIN_CONFIDENCE_MILLI`] when that margin is within
    /// [`AMBIGUITY_MARGIN_MILLI`] (ambiguous glyph).
    pub confidence_milli: u32,
    /// Best similarity among templates of a different label, if any.
    pub runner_up_milli: Option<u32>,
}

impl core::fmt::Debug for ClassifiedCell {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Scores only: logging every cell's label would log the answer.
        f.debug_struct("ClassifiedCell")
            .field("confidence_milli", &self.confidence_milli)
            .field("runner_up_milli", &self.runner_up_milli)
            .finish_non_exhaustive()
    }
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
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TemplateClassifier {
    templates: Vec<Template>,
    /// Packed ink bitmasks per template (see [`pack_cell`]), one
    /// packing per vertical shift (−1, 0, +1), parallel to
    /// `templates`. Cached at construction so the shift-tolerant
    /// similarity in `classify` is 72 popcounts instead of per-pixel
    /// compares — with augmented templates a calibrated classifier
    /// holds thousands of exemplars and must still classify in
    /// milliseconds.
    template_rows: Vec<[PackedCell; 3]>,
}

impl core::fmt::Debug for TemplateClassifier {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Count only: templates are labelled glyphs (answer material).
        f.debug_struct("TemplateClassifier")
            .field("template_count", &self.templates.len())
            .finish_non_exhaustive()
    }
}

impl TemplateClassifier {
    pub fn new(templates: Vec<Template>) -> Self {
        let template_rows = templates
            .iter()
            .map(|t| {
                [
                    pack_cell(&t.cell, -1),
                    pack_cell(&t.cell, 0),
                    pack_cell(&t.cell, 1),
                ]
            })
            .collect();
        Self {
            templates,
            template_rows,
        }
    }

    pub fn template_count(&self) -> usize {
        self.templates.len()
    }

    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    /// Train from labelled whole-captcha samples `(image, answer)` —
    /// the calibration path once consented capture exists. A sample
    /// contributes templates only when its segment count equals the
    /// answer length; otherwise it is skipped and counted in the
    /// report.
    ///
    /// Each character cell contributes up to
    /// [`MAX_TEMPLATES_PER_CELL`] templates: itself plus deterministic
    /// augmentations (±1 px shifts, one/two-pixel dilate/erode for
    /// stroke weight and pepper/salt damage, ±6°/±12°/±18°
    /// rotations, 0.88×/1.12×
    /// rescalings), deduplicated per cell. Real labelled samples will
    /// already vary, but a calibration set is small and the next
    /// challenge's rotation/scale/noise draw is not in it; measured
    /// on held-out synthetic families (prep doc §10) augmentation is
    /// what moves rotated/noisy/bold glyphs from "read correctly but
    /// below the confidence gate" to submittable, without touching
    /// the gate. `TrainReport::templates` counts augmented templates.
    pub fn train_from_labelled(samples: &[(GrayImage, String)]) -> (Self, TrainReport) {
        let mut templates = Vec::new();
        let mut used = 0usize;
        let mut skipped = 0usize;
        for (image, answer) in samples {
            let labels: Vec<char> = answer.chars().collect();
            let cells = preprocess(image.pixels(), image.width(), image.height())
                .map(|binary| {
                    extract_cells_expected(
                        &binary,
                        image.width(),
                        image.height(),
                        Some(labels.len()),
                    )
                })
                .unwrap_or_default();
            if labels.is_empty() || cells.len() != labels.len() {
                skipped += 1;
                continue;
            }
            used += 1;
            for (label, cell) in labels.into_iter().zip(cells) {
                for variant in augmented_cells(&cell) {
                    templates.push(Template {
                        label,
                        cell: variant,
                    });
                }
            }
        }
        let report = TrainReport {
            used_samples: used,
            skipped_samples: skipped,
            templates: templates.len(),
        };
        (Self::new(templates), report)
    }
}

/// Pixel-agreement similarity (per-mille) between two normalized
/// cells, maximized over ±1 px shifts of `b` with a small penalty
/// per shift step. A glyph rendered a pixel off the training grid —
/// different scale, slight rotation, baseline jitter — is the same
/// glyph, but exact-position agreement scores it as if strokes had
/// moved to different places; the shift search prices a 1 px
/// registration error at a few per-mille instead of a whole stroke
/// width. The penalty keeps an exact registration strictly better
/// than a shifted one, so confidence still distinguishes them, and
/// the ambiguity margin in `classify` is judged on the same
/// shift-tolerant scores for winner and runner-up alike.
/// Deterministic augmentations of one normalized cell for training
/// (see [`TemplateClassifier::train_from_labelled`]). Variants that
/// come out empty, solid, or identical to one already produced for
/// this cell are dropped — an eroded thin glyph that vanishes must
/// not become a blank template that matches every faint cell.
fn augmented_cells(cell: &BinaryCell) -> Vec<BinaryCell> {
    let (w, h) = (TEMPLATE_WIDTH as i32, TEMPLATE_HEIGHT as i32);
    let ink = |pixels: &[u8], x: i32, y: i32| {
        x >= 0 && y >= 0 && x < w && y < h && pixels.get((y * w + x) as usize) == Some(&0)
    };
    let build = |f: &dyn Fn(i32, i32) -> bool| {
        let mut pixels = vec![255u8; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                if f(x, y)
                    && let Some(slot) = pixels.get_mut((y * w + x) as usize)
                {
                    *slot = 0;
                }
            }
        }
        BinaryCell { pixels }
    };
    let src = cell.pixels();
    let (cx, cy) = ((w - 1) as f64 / 2.0, (h - 1) as f64 / 2.0);
    let mut variants = vec![cell.clone()];
    // ±1 px shifts (registration).
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        variants.push(build(&|x, y| ink(src, x - dx, y - dy)));
    }
    // Dilate / erode by one and two pixels, 4-neighbourhood (stroke
    // weight, salt-thickened and pepper-thinned glyphs). Two-pixel
    // variants matter: a bold render's normalized stroke is roughly
    // twice the training stroke, which one dilation does not reach.
    let dilate = |pixels: &[u8]| {
        build(&|x, y| {
            ink(pixels, x, y)
                || ink(pixels, x - 1, y)
                || ink(pixels, x + 1, y)
                || ink(pixels, x, y - 1)
                || ink(pixels, x, y + 1)
        })
    };
    let erode = |pixels: &[u8]| {
        build(&|x, y| {
            ink(pixels, x, y)
                && ink(pixels, x - 1, y)
                && ink(pixels, x + 1, y)
                && ink(pixels, x, y - 1)
                && ink(pixels, x, y + 1)
        })
    };
    let dilated = dilate(src);
    let eroded = erode(src);
    variants.push(dilate(dilated.pixels()));
    variants.push(dilated);
    variants.push(erode(eroded.pixels()));
    variants.push(eroded);
    // Rotations about the centre, nearest-neighbour inverse map.
    for degrees in [6.0f64, -6.0, 12.0, -12.0, 18.0, -18.0] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        variants.push(build(&|x, y| {
            let (dx, dy) = (f64::from(x) - cx, f64::from(y) - cy);
            let sx = (dx * cos + dy * sin + cx).round() as i32;
            let sy = (-dx * sin + dy * cos + cy).round() as i32;
            ink(src, sx, sy)
        }));
    }
    // Rescalings about the centre.
    for factor in [0.88f64, 1.12] {
        variants.push(build(&|x, y| {
            let sx = ((f64::from(x) - cx) / factor + cx).round() as i32;
            let sy = ((f64::from(y) - cy) / factor + cy).round() as i32;
            ink(src, sx, sy)
        }));
    }
    let mut kept: Vec<BinaryCell> = Vec::new();
    for variant in variants {
        let ink_count = variant.pixels().iter().filter(|&&p| p == 0).count();
        if ink_count == 0 || ink_count == variant.pixels().len() {
            continue;
        }
        if !kept.contains(&variant) {
            kept.push(variant);
        }
    }
    kept
}

/// A normalized cell packed for popcount similarity: 24 rows in
/// eight `u64`s, three rows per word in 20-bit fields (16 ink bits +
/// 4 guard bits, so a ±1 column shift never bleeds into the next
/// row once masked with [`PACKED_FIELD_MASK`]).
type PackedCell = [u64; 8];

const PACKED_FIELD_MASK: u64 = 0xFFFF | (0xFFFF << 20) | (0xFFFF << 40);

/// Pack `cell` shifted vertically by `dy` (packed row y = cell row
/// y − dy, background outside). Cells are always
/// [`TEMPLATE_WIDTH`] × [`TEMPLATE_HEIGHT`] by construction; a
/// malformed cell packs as blank and therefore matches nothing
/// well, which declines to manual.
fn pack_cell(cell: &BinaryCell, dy: i32) -> PackedCell {
    let mut packed = [0u64; 8];
    for y in 0..TEMPLATE_HEIGHT as i32 {
        let src_y = y - dy;
        if src_y < 0 || src_y >= TEMPLATE_HEIGHT as i32 {
            continue;
        }
        let mut row = 0u64;
        for x in 0..TEMPLATE_WIDTH as usize {
            if cell
                .pixels()
                .get(src_y as usize * TEMPLATE_WIDTH as usize + x)
                == Some(&0)
            {
                row |= 1u64 << x;
            }
        }
        let word = y as usize / 3;
        let field = (y as usize % 3) * 20;
        if let Some(slot) = packed.get_mut(word) {
            *slot |= row << field;
        }
    }
    packed
}

fn similarity_milli(a: &PackedCell, b_by_dy: &[PackedCell; 3]) -> u32 {
    let total = (TEMPLATE_WIDTH * TEMPLATE_HEIGHT) as usize;
    let mut best = 0u32;
    for (dy_index, b) in b_by_dy.iter().enumerate() {
        let dy = dy_index as i32 - 1;
        for dx in -1i32..=1 {
            let mut disagreements = 0usize;
            for (a_word, b_word) in a.iter().zip(b.iter()) {
                // Template pixel at (x - dx, y - dy): shifting the
                // template by +dx moves its ink to higher columns.
                let shifted = match dx {
                    1 => (b_word << 1) & PACKED_FIELD_MASK,
                    -1 => (b_word >> 1) & PACKED_FIELD_MASK,
                    _ => *b_word,
                };
                disagreements += (a_word ^ shifted).count_ones() as usize;
            }
            let agreement =
                u32::try_from((total - disagreements).saturating_mul(1000) / total).unwrap_or(1000);
            let penalty = 4 * (dx.unsigned_abs() + dy.unsigned_abs());
            best = best.max(agreement.saturating_sub(penalty));
        }
    }
    best
}

impl CellClassifier for TemplateClassifier {
    fn classify(&self, cell: &BinaryCell) -> Option<ClassifiedCell> {
        // A blank/solid/malformed cell is not a glyph. Pixel
        // agreement is background-dominated, so a blank cell (thin
        // stroke normalized under the ink-coverage floor) would
        // otherwise match a sparse template (e.g. `1`) at >900
        // per-mille and spend credential budget on a guess.
        let ink = cell.pixels().iter().filter(|&&px| px == 0).count();
        if cell.pixels().len() != (TEMPLATE_WIDTH * TEMPLATE_HEIGHT) as usize
            || ink == 0
            || ink == cell.pixels().len()
        {
            return None;
        }
        let cell_rows = pack_cell(cell, 0);
        // Single pass: best score per label, from which both the
        // winner and the best different-label runner-up fall out.
        let mut per_label: Vec<(char, u32)> = Vec::new();
        for (template, rows) in self.templates.iter().zip(&self.template_rows) {
            let score = similarity_milli(&cell_rows, rows);
            match per_label
                .iter_mut()
                .find(|(label, _)| *label == template.label)
            {
                Some((_, best)) => *best = (*best).max(score),
                None => per_label.push((template.label, score)),
            }
        }
        // First label wins ties (deterministic; the ambiguity cap
        // below keeps a tied winner from ever being submitted).
        let mut winner: Option<(char, u32)> = None;
        for &(label, score) in &per_label {
            if winner.is_none_or(|(_, best)| score > best) {
                winner = Some((label, score));
            }
        }
        let (label, score) = winner?;
        let runner_up = per_label
            .iter()
            .filter(|(l, _)| *l != label)
            .map(|&(_, s)| s)
            .max();
        let margin = score.saturating_sub(runner_up.unwrap_or(score));
        let ambiguous = runner_up.is_some() && margin < AMBIGUITY_MARGIN_MILLI;
        // Confidence combines absolute agreement with the margin
        // over the best different label. Raw agreement alone
        // under-rates a distorted-but-unmistakable glyph: on held-out
        // synthetic families (prep doc §10) correct cells routinely
        // score 800–899 with margins ≥60, while wrong cells score
        // below ~850 with small margins. `score + margin/2` lets the
        // former cross the unchanged 900 gate and keeps the latter
        // below it; the ambiguity cap still forces manual entry
        // whenever two labels are genuinely close, however high the
        // score. This mapping is synthetic-calibrated only and must
        // be re-measured on real samples at calibration time — the
        // gate it feeds stays shut until then.
        let confidence_milli = if ambiguous {
            score.min(MIN_CONFIDENCE_MILLI - 1)
        } else {
            (score + margin / 2).min(1000)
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
#[derive(Clone, PartialEq, Eq)]
pub struct TemplateCaptchaSolver<C: CellClassifier = TemplateClassifier> {
    classifier: C,
    config: SolverConfig,
}

impl<C: CellClassifier> core::fmt::Debug for TemplateCaptchaSolver<C> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Config only: a derived Debug would dump every template.
        f.debug_struct("TemplateCaptchaSolver")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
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
        let cells = extract_cells_expected(&binary, width, height, self.config.expected_len);
        if cells.is_empty() {
            return SolveOutcome::Unsupported;
        }
        if let Some(expected) = self.config.expected_len
            && cells.len() != expected
        {
            // Touching glyphs merged into fewer runs than the answer
            // length (over-segmentation is already repaired by
            // merging): guessing a split would spend credential
            // budget.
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
            // Over-long answers count their extra characters in the
            // denominator: "AX" for expected "A" is not 1/1 per-char.
            report.per_char_total += expected_chars.len().max(answer_chars.len());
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
///
/// Numbers only: a perfect synthetic run satisfies this function, by
/// design (it proves the harness mechanics). It is therefore NOT the
/// calibration decision — [`calibration_gate`] is, because it also
/// requires consented-manual provenance and zero train/held-out
/// overlap. Nothing may flip [`AUTO_CAPTCHA_CALIBRATED`] on this
/// function alone.
pub fn meets_enable_bar(report: &EvalReport) -> bool {
    // Internally contradictory counts (e.g. more submitted-exact
    // than exact) are not a measurement, however good they look.
    let consistent = report.exact_match <= report.total
        && report.submitted <= report.total
        && report.submitted_exact <= report.submitted
        && report.submitted_exact <= report.exact_match
        && report.per_char_correct <= report.per_char_total;
    // u128, not saturating usize: saturating both sides of a
    // fabricated huge report would let a 50% exact-match "meet"
    // the 95% bar once both products pin at usize::MAX.
    consistent
        && report.total >= MIN_CALIBRATION_SAMPLES
        && meets_milli(report.exact_match, report.total, MIN_EXACT_MATCH_MILLI)
        && report.submitted > 0
        && meets_milli(
            report.submitted_exact,
            report.submitted,
            MIN_SUBMITTED_ACCURACY_MILLI,
        )
}

// ---------------------------------------------------------------------
// Calibration tooling: sample-collection format + provenance gate.
//
// This section exists so calibration day is mechanical, not improvised:
// a future consented capture (student solves captchas manually during
// their own normal login; typed answer = label) lands in one strict
// format, trains on the train split only, is measured on the held-out
// split only, and is judged by `calibration_gate`. Until then it runs
// on synthetic collections in tests, and the gate's provenance check
// makes a synthetic collection structurally unable to pass — perfect
// synthetic accuracy is a harness proof, never ERP accuracy.
//
// Nothing here performs I/O, a login, or a capture. Serializing and
// parsing are pure string transforms; where a collection file may live
// is the caller's decision (a real one must never be committed to the
// public repo — see docs/CAPTCHA-AUTO-SOLVE-PREP.md §9).
// ---------------------------------------------------------------------

/// Magic first token of the sample-collection format, line 1:
/// `MITAOE-CAPTCHA-SAMPLES 1`.
pub const SAMPLE_FORMAT_MAGIC: &str = "MITAOE-CAPTCHA-SAMPLES";
/// Only format version this code reads or writes. A future shape
/// change bumps this and the parser keeps rejecting unknown versions
/// rather than guessing.
pub const SAMPLE_FORMAT_VERSION: u32 = 1;
/// Hard cap on samples per collection (parser and constructor).
pub const MAX_CALIBRATION_SAMPLES: usize = 10_000;
/// Hard cap on total decoded pixels across a collection, so a
/// hostile/corrupt file cannot force unbounded allocation. A real
/// captcha strip is a few thousand pixels; 200+ of them fit easily.
pub const MAX_COLLECTION_PIXELS: usize = 33_554_432;
/// Hard cap on the serialized collection size accepted by the parser
/// (hex doubles the pixel bytes, plus per-line overhead).
pub const MAX_SAMPLE_COLLECTION_BYTES: usize = 96 * 1024 * 1024;
/// Sample ids are opaque collector-assigned tokens, never a username,
/// registration number, or anything account-derived.
pub const MAX_SAMPLE_ID_LEN: usize = 64;
/// Labels longer than this are not a captcha answer; rejecting them
/// catches a collector bug (e.g. a whole form field) early.
pub const MAX_LABEL_LEN: usize = 16;

/// Where a collection's samples came from. Provenance is part of the
/// format, not a comment, because the gate treats the two differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleSource {
    /// Generated locally (tests, pipeline proof). Can NEVER satisfy
    /// the calibration gate, however accurate the solver is on it.
    Synthetic,
    /// Captured from the student's own normal manual logins, with
    /// their explicit consent, typed answer as label. The only source
    /// that can satisfy the gate. No such sample exists yet; this
    /// variant is format/gate support, not a claim of collection.
    ConsentedManual,
}

impl SampleSource {
    fn as_str(self) -> &'static str {
        match self {
            SampleSource::Synthetic => "synthetic",
            SampleSource::ConsentedManual => "consented-manual",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "synthetic" => Some(SampleSource::Synthetic),
            "consented-manual" => Some(SampleSource::ConsentedManual),
            _ => None,
        }
    }
}

/// Consent state recorded with a collection. Paired strictly with
/// [`SampleSource`]: synthetic ⇔ [`SampleConsent::NotApplicable`],
/// consented-manual ⇔ [`SampleConsent::Explicit`]. Any other pairing
/// is rejected, so a file cannot claim consent it does not need or
/// omit consent it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleConsent {
    NotApplicable,
    Explicit,
}

impl SampleConsent {
    fn as_str(self) -> &'static str {
        match self {
            SampleConsent::NotApplicable => "not-applicable",
            SampleConsent::Explicit => "explicit",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "not-applicable" => Some(SampleConsent::NotApplicable),
            "explicit" => Some(SampleConsent::Explicit),
            _ => None,
        }
    }
}

/// Which side of the train/held-out split a sample belongs to. Stored
/// explicitly per sample and assigned at collection time (see
/// [`deterministic_split`]) — never reassigned after seeing solver
/// results, which would leak held-out data into training decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleSplit {
    Train,
    HeldOut,
}

impl SampleSplit {
    fn as_str(self) -> &'static str {
        match self {
            SampleSplit::Train => "train",
            SampleSplit::HeldOut => "held-out",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "train" => Some(SampleSplit::Train),
            "held-out" => Some(SampleSplit::HeldOut),
            _ => None,
        }
    }
}

/// One labelled sample: decoded grayscale pixels + the answer the
/// student typed (or the synthetic generator chose). `Debug` redacts
/// the label to its length and the pixels to their dimensions, like
/// [`SolveOutcome`]: answers are never logged.
#[derive(Clone, PartialEq, Eq)]
pub struct CalibrationSample {
    pub id: String,
    pub split: SampleSplit,
    pub image: GrayImage,
    pub label: String,
}

impl core::fmt::Debug for CalibrationSample {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CalibrationSample")
            .field("id", &self.id)
            .field("split", &self.split)
            .field("width", &self.image.width())
            .field("height", &self.image.height())
            .field("label_len", &self.label.chars().count())
            .finish()
    }
}

/// Why a collection was rejected. Carries line numbers and field
/// names only — never a label, pixel data, or a rejected value, so an
/// error is always safe to log or show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SampleFormatError {
    /// Serialized input over [`MAX_SAMPLE_COLLECTION_BYTES`].
    TooLarge,
    /// Line 1 is not `MITAOE-CAPTCHA-SAMPLES <version>`.
    BadMagic { line: usize },
    /// Version other than [`SAMPLE_FORMAT_VERSION`].
    UnsupportedVersion { line: usize, version: u32 },
    /// A required line/field is absent or a line is malformed.
    Malformed { line: usize },
    /// A field this format does not define. Unknown fields are
    /// rejected, never ignored, so nothing extra rides along.
    UnknownField { line: usize, field: String },
    /// A credential/session/account field (`password`, `cookie`, …).
    /// The format has no place for these by design; seeing one means
    /// the collector is broken or hostile, and the file is refused.
    ForbiddenField { line: usize, field: String },
    /// Source/consent pairing is not synthetic⇔not-applicable or
    /// consented-manual⇔explicit.
    ProvenanceConsentMismatch,
    /// Zero samples, or more than [`MAX_CALIBRATION_SAMPLES`].
    SampleCountOutOfRange { count: usize },
    /// Total decoded pixels over [`MAX_COLLECTION_PIXELS`].
    TooManyPixels,
    /// Id empty, too long, or outside `[A-Za-z0-9._-]`.
    InvalidSampleId { line: usize },
    /// Two samples share an id.
    DuplicateSampleId { line: usize },
    /// Two samples are the exact same image (same dimensions and
    /// pixels), whatever their labels/splits: padding the count,
    /// train/held-out leakage, and conflicting labels all start here.
    DuplicateImage { line: usize },
    /// Label empty, too long, or containing whitespace/`=`/`#`/control
    /// or non-ASCII characters.
    InvalidLabel { line: usize },
    /// Width/height/pixel-count disagreement, zero or over-cap
    /// dimensions, or `gray_hex` that is not exactly `width*height`
    /// lowercase-hex bytes.
    InvalidImage { line: usize },
    /// `end count=` disagrees with the number of sample lines.
    CountMismatch { line: usize },
    /// `end checksum=` disagrees with the FNV-1a checksum of every
    /// preceding line (truncation/corruption detector, not a
    /// signature — it proves integrity against accidents, not origin).
    ChecksumMismatch { line: usize },
}

impl core::fmt::Display for SampleFormatError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SampleFormatError::TooLarge => write!(f, "sample collection too large"),
            SampleFormatError::BadMagic { line } => {
                write!(f, "line {line}: bad sample-format magic")
            }
            SampleFormatError::UnsupportedVersion { line, version } => {
                write!(
                    f,
                    "line {line}: unsupported sample-format version {version}"
                )
            }
            SampleFormatError::Malformed { line } => {
                write!(f, "line {line}: malformed sample collection")
            }
            SampleFormatError::UnknownField { line, field } => {
                write!(f, "line {line}: unknown field {field}")
            }
            SampleFormatError::ForbiddenField { line, field } => {
                write!(f, "line {line}: forbidden field {field}")
            }
            SampleFormatError::ProvenanceConsentMismatch => {
                write!(f, "source/consent pairing is not allowed")
            }
            SampleFormatError::SampleCountOutOfRange { count } => {
                write!(f, "sample count {count} out of range")
            }
            SampleFormatError::TooManyPixels => write!(f, "collection has too many pixels"),
            SampleFormatError::InvalidSampleId { line } => {
                write!(f, "line {line}: invalid sample id")
            }
            SampleFormatError::DuplicateSampleId { line } => {
                write!(f, "line {line}: duplicate sample id")
            }
            SampleFormatError::DuplicateImage { line } => {
                write!(f, "line {line}: duplicate sample image")
            }
            SampleFormatError::InvalidLabel { line } => {
                write!(f, "line {line}: invalid sample label")
            }
            SampleFormatError::InvalidImage { line } => {
                write!(f, "line {line}: invalid sample image")
            }
            SampleFormatError::CountMismatch { line } => {
                write!(f, "line {line}: end count does not match sample lines")
            }
            SampleFormatError::ChecksumMismatch { line } => {
                write!(f, "line {line}: checksum mismatch")
            }
        }
    }
}

impl std::error::Error for SampleFormatError {}

/// FNV-1a 64-bit. Used for the format checksum, duplicate-image
/// bucketing, and deterministic split assignment — all
/// accident-detection/bucketing jobs, none of them security.
fn fnv1a64(bytes: &[u8]) -> u64 {
    fnv1a64_update(0xcbf2_9ce4_8422_2325, bytes)
}

fn fnv1a64_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Deterministic ~70/30 train/held-out assignment from the sample id,
/// for the collector to apply at capture time and then store in the
/// file. Deterministic so re-running a collector cannot quietly move
/// a hard sample out of held-out; the stored split is what the gate
/// trusts, this is only the assignment helper.
pub fn deterministic_split(sample_id: &str) -> SampleSplit {
    if fnv1a64(sample_id.as_bytes()) % 10 < 7 {
        SampleSplit::Train
    } else {
        SampleSplit::HeldOut
    }
}

fn valid_sample_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_SAMPLE_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn valid_label(label: &str) -> bool {
    let len = label.chars().count();
    (1..=MAX_LABEL_LEN).contains(&len)
        && label
            .bytes()
            .all(|b| (33..=126).contains(&b) && b != b'=' && b != b'#')
}

const FORBIDDEN_FIELDS: &[&str] = &[
    "password",
    "passwd",
    "username",
    "user",
    "cookie",
    "cookies",
    "session",
    "token",
    "authorization",
    "url",
    "href",
    "registration",
    "reg_no",
    "account",
    "email",
];

/// Aggregate shape of a collection: what calibration learns first
/// (dimensions, answer lengths, charset, split sizes) without
/// exposing any individual answer. Safe to log or share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionProfile {
    pub source: SampleSource,
    pub consent: SampleConsent,
    pub total: usize,
    pub train: usize,
    pub held_out: usize,
    /// Distinct `(width, height)` pairs, sorted.
    pub dimensions: Vec<(u32, u32)>,
    /// Label length → sample count, ascending by length.
    pub label_lengths: Vec<(usize, usize)>,
    /// Sorted distinct characters appearing in labels.
    pub charset: String,
}

/// A validated set of labelled samples with one provenance. Built
/// only through [`SampleCollection::new`] or
/// [`SampleCollection::parse`], both of which enforce every invariant
/// (provenance/consent pairing, unique ids, no duplicate images,
/// caps, label/id shape) — so downstream gate code never re-checks
/// them. `Debug` shows the profile only, never a label.
#[derive(Clone, PartialEq, Eq)]
pub struct SampleCollection {
    source: SampleSource,
    consent: SampleConsent,
    samples: Vec<CalibrationSample>,
}

impl core::fmt::Debug for SampleCollection {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SampleCollection")
            .field("profile", &self.profile())
            .finish()
    }
}

impl SampleCollection {
    /// Validate and wrap samples. `line` in errors is the 1-based
    /// sample index here (there is no file yet); [`Self::parse`]
    /// reports true file lines.
    pub fn new(
        source: SampleSource,
        consent: SampleConsent,
        samples: Vec<CalibrationSample>,
    ) -> Result<Self, SampleFormatError> {
        Self::validate(source, consent, samples, 0)
    }

    fn validate(
        source: SampleSource,
        consent: SampleConsent,
        samples: Vec<CalibrationSample>,
        line_offset: usize,
    ) -> Result<Self, SampleFormatError> {
        let pairing_ok = matches!(
            (source, consent),
            (SampleSource::Synthetic, SampleConsent::NotApplicable)
                | (SampleSource::ConsentedManual, SampleConsent::Explicit)
        );
        if !pairing_ok {
            return Err(SampleFormatError::ProvenanceConsentMismatch);
        }
        if samples.is_empty() || samples.len() > MAX_CALIBRATION_SAMPLES {
            return Err(SampleFormatError::SampleCountOutOfRange {
                count: samples.len(),
            });
        }
        let mut total_pixels: usize = 0;
        let mut seen_ids: Vec<&str> = Vec::new();
        // Fingerprint -> indices with that fingerprint; exact pixel
        // comparison decides duplication, so a fingerprint collision
        // between different images is not a false rejection.
        let mut by_fingerprint: Vec<(u64, usize)> = Vec::new();
        for (index, sample) in samples.iter().enumerate() {
            let line = line_offset + index + 1;
            if !valid_sample_id(&sample.id) {
                return Err(SampleFormatError::InvalidSampleId { line });
            }
            if seen_ids.contains(&sample.id.as_str()) {
                return Err(SampleFormatError::DuplicateSampleId { line });
            }
            seen_ids.push(sample.id.as_str());
            if !valid_label(&sample.label) {
                return Err(SampleFormatError::InvalidLabel { line });
            }
            total_pixels = total_pixels
                .checked_add(sample.image.pixels().len())
                .ok_or(SampleFormatError::TooManyPixels)?;
            if total_pixels > MAX_COLLECTION_PIXELS {
                return Err(SampleFormatError::TooManyPixels);
            }
            // Incremental: no per-sample copy of the pixels.
            let fingerprint = fnv1a64_update(
                fnv1a64_update(
                    fnv1a64(&sample.image.width().to_le_bytes()),
                    &sample.image.height().to_le_bytes(),
                ),
                sample.image.pixels(),
            );
            for &(seen_fingerprint, seen_index) in &by_fingerprint {
                if seen_fingerprint == fingerprint
                    && let Some(seen) = samples.get(seen_index)
                    && seen.image == sample.image
                {
                    return Err(SampleFormatError::DuplicateImage { line });
                }
            }
            by_fingerprint.push((fingerprint, index));
        }
        Ok(Self {
            source,
            consent,
            samples,
        })
    }

    pub fn source(&self) -> SampleSource {
        self.source
    }

    pub fn consent(&self) -> SampleConsent {
        self.consent
    }

    pub fn samples(&self) -> &[CalibrationSample] {
        &self.samples
    }

    pub fn train_count(&self) -> usize {
        self.samples
            .iter()
            .filter(|s| s.split == SampleSplit::Train)
            .count()
    }

    pub fn held_out_count(&self) -> usize {
        self.samples
            .iter()
            .filter(|s| s.split == SampleSplit::HeldOut)
            .count()
    }

    /// `(image, label)` pairs for one split, in file order — the
    /// shape [`TemplateClassifier::train_from_labelled`] and
    /// [`evaluate_solver`] already take.
    fn labelled_split(&self, split: SampleSplit) -> Vec<(GrayImage, String)> {
        self.samples
            .iter()
            .filter(|s| s.split == split)
            .map(|s| (s.image.clone(), s.label.clone()))
            .collect()
    }

    pub fn profile(&self) -> CollectionProfile {
        let mut dimensions: Vec<(u32, u32)> = Vec::new();
        let mut label_lengths: Vec<(usize, usize)> = Vec::new();
        let mut charset_chars: Vec<char> = Vec::new();
        for sample in &self.samples {
            let dims = (sample.image.width(), sample.image.height());
            if !dimensions.contains(&dims) {
                dimensions.push(dims);
            }
            let len = sample.label.chars().count();
            match label_lengths.iter_mut().find(|(l, _)| *l == len) {
                Some((_, count)) => *count += 1,
                None => label_lengths.push((len, 1)),
            }
            for c in sample.label.chars() {
                if !charset_chars.contains(&c) {
                    charset_chars.push(c);
                }
            }
        }
        dimensions.sort_unstable();
        label_lengths.sort_unstable();
        charset_chars.sort_unstable();
        CollectionProfile {
            source: self.source,
            consent: self.consent,
            total: self.samples.len(),
            train: self.train_count(),
            held_out: self.held_out_count(),
            dimensions,
            label_lengths,
            charset: charset_chars.into_iter().collect(),
        }
    }

    /// Serialize to the version-1 text format (prep doc §9.1):
    ///
    /// ```text
    /// MITAOE-CAPTCHA-SAMPLES 1
    /// source=synthetic
    /// consent=not-applicable
    /// sample id=syn-0001 split=train width=2 height=1 label=A1 gray_hex=1ef0
    /// end count=1 checksum=<16 lowercase hex>
    /// ```
    ///
    /// The checksum is FNV-1a over every preceding line
    /// including its `\n`. There is deliberately no field for a
    /// username, password, cookie, session, URL, or timestamp.
    pub fn to_format_string(&self) -> String {
        let mut out = String::new();
        out.push_str(SAMPLE_FORMAT_MAGIC);
        out.push(' ');
        out.push_str(&SAMPLE_FORMAT_VERSION.to_string());
        out.push('\n');
        out.push_str("source=");
        out.push_str(self.source.as_str());
        out.push('\n');
        out.push_str("consent=");
        out.push_str(self.consent.as_str());
        out.push('\n');
        for sample in &self.samples {
            out.push_str("sample id=");
            out.push_str(&sample.id);
            out.push_str(" split=");
            out.push_str(sample.split.as_str());
            out.push_str(" width=");
            out.push_str(&sample.image.width().to_string());
            out.push_str(" height=");
            out.push_str(&sample.image.height().to_string());
            out.push_str(" label=");
            out.push_str(&sample.label);
            out.push_str(" gray_hex=");
            for &pixel in sample.image.pixels() {
                out.push_str(&format!("{pixel:02x}"));
            }
            out.push('\n');
        }
        let checksum = fnv1a64(out.as_bytes());
        out.push_str("end count=");
        out.push_str(&self.samples.len().to_string());
        out.push_str(&format!(" checksum={checksum:016x}\n"));
        out
    }

    /// Parse the version-1 text format strictly: exact header lines,
    /// single-space-separated `key=value` fields, no blank lines, no
    /// comments, no unknown/forbidden fields, `end` line last with
    /// matching count and checksum, then full [`Self::new`]
    /// validation. Anything else is refused, never repaired.
    pub fn parse(text: &str) -> Result<Self, SampleFormatError> {
        if text.len() > MAX_SAMPLE_COLLECTION_BYTES {
            return Err(SampleFormatError::TooLarge);
        }
        let mut lines: Vec<&str> = text.split('\n').collect();
        // One trailing newline (as the serializer emits) is allowed.
        if lines.last() == Some(&"") {
            lines.pop();
        }
        if let Some(bad) = lines.iter().position(|l| l.is_empty() || l.contains('\r')) {
            return Err(SampleFormatError::Malformed { line: bad + 1 });
        }
        if lines.len() < 5 {
            return Err(SampleFormatError::Malformed {
                line: lines.len().max(1),
            });
        }
        let header = lines.first().copied().unwrap_or_default();
        let mut header_parts = header.split(' ');
        let magic = header_parts.next().unwrap_or_default();
        let version_text = header_parts.next().unwrap_or_default();
        if magic != SAMPLE_FORMAT_MAGIC || header_parts.next().is_some() {
            return Err(SampleFormatError::BadMagic { line: 1 });
        }
        let version: u32 = parse_canonical_u64(version_text)
            .and_then(|v| u32::try_from(v).ok())
            .ok_or(SampleFormatError::BadMagic { line: 1 })?;
        if version != SAMPLE_FORMAT_VERSION {
            return Err(SampleFormatError::UnsupportedVersion { line: 1, version });
        }
        let source = parse_header_value(lines.get(1).copied(), "source", 2)
            .and_then(|v| SampleSource::parse(v).ok_or(SampleFormatError::Malformed { line: 2 }))?;
        let consent = parse_header_value(lines.get(2).copied(), "consent", 3).and_then(|v| {
            SampleConsent::parse(v).ok_or(SampleFormatError::Malformed { line: 3 })
        })?;

        let end_index = lines.len() - 1;
        let end_line = lines.get(end_index).copied().unwrap_or_default();
        let end_fields = parse_fields(end_line, end_index + 1, "end", &["count", "checksum"])?;
        let declared_count: usize = field_value(&end_fields, "count")
            .and_then(parse_canonical_u64)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or(SampleFormatError::Malformed {
                line: end_index + 1,
            })?;
        let declared_checksum =
            field_value(&end_fields, "checksum").ok_or(SampleFormatError::Malformed {
                line: end_index + 1,
            })?;
        let sample_lines = lines.get(3..end_index).unwrap_or_default();
        if declared_count != sample_lines.len() {
            return Err(SampleFormatError::CountMismatch {
                line: end_index + 1,
            });
        }
        // Incremental checksum: building a second copy of a
        // near-cap (96 MiB) collection just to hash it doubles the
        // parser's peak memory for no reason.
        let mut checksum = fnv1a64(&[]);
        for line in lines.get(..end_index).unwrap_or_default() {
            checksum = fnv1a64_update(checksum, line.as_bytes());
            checksum = fnv1a64_update(checksum, b"\n");
        }
        if declared_checksum != format!("{checksum:016x}") {
            return Err(SampleFormatError::ChecksumMismatch {
                line: end_index + 1,
            });
        }

        let mut samples = Vec::with_capacity(sample_lines.len());
        let mut total_pixels: usize = 0;
        for (index, line) in sample_lines.iter().enumerate() {
            let sample = parse_sample_line(line, index + 4)?;
            // Enforce the collection pixel cap as samples land, not
            // only in `validate` after every sample is allocated: a
            // near-cap file must not force ~48 MiB of pixel buffers
            // before being refused.
            total_pixels = total_pixels
                .checked_add(sample.image.pixels().len())
                .ok_or(SampleFormatError::TooManyPixels)?;
            if total_pixels > MAX_COLLECTION_PIXELS {
                return Err(SampleFormatError::TooManyPixels);
            }
            samples.push(sample);
        }
        // Sample i sits on file line i+4, so validation errors line
        // up with the file (offset 3 + index + 1).
        Self::validate(source, consent, samples, 3)
    }
}

/// Canonical unsigned decimal as the serializer emits it: digits
/// only, no sign, no leading zero unless the value is exactly `0`.
/// The format is strict ("anything else is refused, never
/// repaired"), so `+1` / `01` are malformed, not alternate spellings
/// of a version/count/dimension.
fn parse_canonical_u64(text: &str) -> Option<u64> {
    if text.is_empty()
        || !text.bytes().all(|b| b.is_ascii_digit())
        || (text.len() > 1 && text.starts_with('0'))
    {
        return None;
    }
    text.parse().ok()
}

fn is_forbidden_field(key: &str) -> bool {
    // Case-insensitive: `Password=` is the same forbidden field
    // wearing a capital, and must be reported (and refused) as such.
    FORBIDDEN_FIELDS
        .iter()
        .any(|forbidden| key.eq_ignore_ascii_case(forbidden))
}

fn parse_header_value<'a>(
    line: Option<&'a str>,
    key: &str,
    line_no: usize,
) -> Result<&'a str, SampleFormatError> {
    let line = line.ok_or(SampleFormatError::Malformed { line: line_no })?;
    let (found_key, value) = line
        .split_once('=')
        .ok_or(SampleFormatError::Malformed { line: line_no })?;
    if is_forbidden_field(found_key) {
        return Err(SampleFormatError::ForbiddenField {
            line: line_no,
            field: found_key.to_string(),
        });
    }
    if found_key != key || value.is_empty() || value.contains(' ') {
        return Err(SampleFormatError::Malformed { line: line_no });
    }
    Ok(value)
}

/// Parse `marker key=value key=value …` where the bare marker must be
/// `sample` or `end` and every key must be in `allowed`, exactly once.
fn parse_fields<'a>(
    line: &'a str,
    line_no: usize,
    expected_marker: &str,
    allowed: &[&str],
) -> Result<Vec<(&'a str, &'a str)>, SampleFormatError> {
    let mut tokens = line.split(' ');
    let marker = tokens.next().unwrap_or_default();
    if marker != expected_marker {
        return Err(SampleFormatError::Malformed { line: line_no });
    }
    let mut fields: Vec<(&str, &str)> = Vec::new();
    for token in tokens {
        let (key, value) = token
            .split_once('=')
            .ok_or(SampleFormatError::Malformed { line: line_no })?;
        if is_forbidden_field(key) {
            return Err(SampleFormatError::ForbiddenField {
                line: line_no,
                field: key.to_string(),
            });
        }
        if !allowed.contains(&key) {
            // The error is documented log-safe, but an unknown
            // field name is arbitrary file content (it could be a
            // pasted secret with no `=` in it): only echo short
            // token-shaped names, never the raw value.
            let field = if key.len() <= 64
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            {
                key.to_string()
            } else {
                "<invalid-field>".to_string()
            };
            return Err(SampleFormatError::UnknownField {
                line: line_no,
                field,
            });
        }
        if value.is_empty() || fields.iter().any(|(k, _)| *k == key) {
            return Err(SampleFormatError::Malformed { line: line_no });
        }
        fields.push((key, value));
    }
    if fields.len() != allowed.len() {
        return Err(SampleFormatError::Malformed { line: line_no });
    }
    Ok(fields)
}

fn field_value<'a>(fields: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    fields.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn parse_sample_line(line: &str, line_no: usize) -> Result<CalibrationSample, SampleFormatError> {
    let fields = parse_fields(
        line,
        line_no,
        "sample",
        &["id", "split", "width", "height", "label", "gray_hex"],
    )?;
    let malformed = SampleFormatError::Malformed { line: line_no };
    let id = field_value(&fields, "id").ok_or_else(|| malformed.clone())?;
    let split = field_value(&fields, "split")
        .and_then(SampleSplit::parse)
        .ok_or_else(|| malformed.clone())?;
    let width: u32 = field_value(&fields, "width")
        .and_then(parse_canonical_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| malformed.clone())?;
    let height: u32 = field_value(&fields, "height")
        .and_then(parse_canonical_u64)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| malformed.clone())?;
    let label = field_value(&fields, "label").ok_or_else(|| malformed.clone())?;
    let gray_hex = field_value(&fields, "gray_hex").ok_or(malformed)?;
    let expected_pixels = (width as usize)
        .checked_mul(height as usize)
        .filter(|&n| n > 0 && n <= MAX_DECODED_PIXELS)
        .ok_or(SampleFormatError::InvalidImage { line: line_no })?;
    if gray_hex.len() != expected_pixels.saturating_mul(2)
        || !gray_hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(SampleFormatError::InvalidImage { line: line_no });
    }
    let mut pixels = Vec::with_capacity(expected_pixels);
    let hex_bytes = gray_hex.as_bytes();
    for pair in hex_bytes.as_chunks::<2>().0 {
        let hi = pair.first().copied().unwrap_or(b'0');
        let lo = pair.get(1).copied().unwrap_or(b'0');
        let nibble = |b: u8| -> u8 {
            if b.is_ascii_digit() {
                b - b'0'
            } else {
                b - b'a' + 10
            }
        };
        pixels.push(nibble(hi) * 16 + nibble(lo));
    }
    let image = GrayImage::new(pixels, width, height)
        .ok_or(SampleFormatError::InvalidImage { line: line_no })?;
    Ok(CalibrationSample {
        id: id.to_string(),
        split,
        image,
        label: label.to_string(),
    })
}

/// One reason calibration may not proceed. The gate reports every
/// blocker that applies, not just the first, so a calibration run
/// shows the full distance to the bar in one pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateBlocker {
    /// Synthetic data proves pipeline mechanics only. This blocker
    /// alone keeps every test/synthetic run from calibrating.
    SyntheticSource,
    /// Consented-manual source without recorded explicit consent
    /// (unreachable through [`SampleCollection`], which enforces the
    /// pairing; reachable through the numbers-only gate input).
    MissingExplicitConsent,
    /// Fewer than [`MIN_CALIBRATION_SAMPLES`] held-out samples.
    /// Held-out, not total: the bar is measured where the solver was
    /// not trained, and this stricter reading is the one already
    /// encoded in [`meets_enable_bar`].
    TooFewHeldOutSamples { have: usize, need: usize },
    /// Exact-match below [`MIN_EXACT_MATCH_MILLI`] (≥95%).
    ExactMatchBelowBar { have_milli: u32, need_milli: u32 },
    /// The confidence gate would submit nothing, so submitted
    /// accuracy is unmeasured — silence has not earned enabling.
    NoSubmittedAnswers,
    /// Accuracy among gate-submitted answers below
    /// [`MIN_SUBMITTED_ACCURACY_MILLI`] (≥99%).
    SubmittedAccuracyBelowBar { have_milli: u32, need_milli: u32 },
    /// Images present in both train and held-out splits (leakage).
    /// Zero by construction for a [`SampleCollection`]; the field
    /// exists so the numbers-only gate cannot be fed a leaky run.
    TrainHeldOutOverlap { overlapping: usize },
    /// The [`EvalReport`] counts contradict each other (e.g.
    /// exact-match above total): the run itself is not trustworthy.
    InconsistentReport,
}

/// Everything [`calibration_gate`] judges. Split from
/// [`SampleCollection`] so the gate's boundary arithmetic is testable
/// with counts alone — no test ever needs to mislabel synthetic
/// pixels as consented samples to exercise the eligible branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalibrationGateInput {
    pub source: SampleSource,
    pub consent: SampleConsent,
    /// Accuracy measured on the held-out split only.
    pub held_out: EvalReport,
    pub train_held_out_overlap: usize,
}

/// Gate verdict. `is_eligible_for_flip_review` means a human may now
/// consider flipping [`AUTO_CAPTCHA_CALIBRATED`] in a separate,
/// reviewed change — the gate itself flips nothing, and the constant
/// stays `false` until that change is made on Kunal's word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalibrationGateReport {
    pub blockers: Vec<GateBlocker>,
    pub held_out_total: usize,
    /// Floor per-mille, `None` when there is nothing to measure or
    /// the report is inconsistent. The pass/fail comparison itself
    /// is integer-exact, not based on this rounded display value.
    pub exact_match_milli: Option<u32>,
    pub submitted_accuracy_milli: Option<u32>,
}

impl CalibrationGateReport {
    pub fn is_eligible_for_flip_review(&self) -> bool {
        self.blockers.is_empty()
    }
}

fn milli_floor(numerator: usize, denominator: usize) -> Option<u32> {
    if denominator == 0 || numerator > denominator {
        return None;
    }
    u32::try_from((numerator as u128 * 1000) / denominator as u128).ok()
}

fn meets_milli(numerator: usize, denominator: usize, need_milli: u32) -> bool {
    denominator > 0 && numerator as u128 * 1000 >= u128::from(need_milli) * denominator as u128
}

/// The calibration gate (prep doc §5.3 + §9): consented-manual
/// provenance with explicit consent, ≥[`MIN_CALIBRATION_SAMPLES`]
/// held-out samples, exact-match ≥[`MIN_EXACT_MATCH_MILLI`] (95%),
/// submitted accuracy ≥[`MIN_SUBMITTED_ACCURACY_MILLI`] (99%) with at
/// least one submission, and zero train/held-out overlap. All
/// comparisons integer-exact; every failing condition is reported.
pub fn calibration_gate(input: &CalibrationGateInput) -> CalibrationGateReport {
    let report = &input.held_out;
    let mut blockers = Vec::new();
    if input.source == SampleSource::Synthetic {
        blockers.push(GateBlocker::SyntheticSource);
    }
    if input.source == SampleSource::ConsentedManual && input.consent != SampleConsent::Explicit {
        blockers.push(GateBlocker::MissingExplicitConsent);
    }
    if input.train_held_out_overlap > 0 {
        blockers.push(GateBlocker::TrainHeldOutOverlap {
            overlapping: input.train_held_out_overlap,
        });
    }
    let inconsistent = report.exact_match > report.total
        || report.submitted > report.total
        || report.submitted_exact > report.submitted
        || report.submitted_exact > report.exact_match
        || report.per_char_correct > report.per_char_total;
    if inconsistent {
        blockers.push(GateBlocker::InconsistentReport);
    }
    if report.total < MIN_CALIBRATION_SAMPLES {
        blockers.push(GateBlocker::TooFewHeldOutSamples {
            have: report.total,
            need: MIN_CALIBRATION_SAMPLES,
        });
    }
    if report.total > 0 && !meets_milli(report.exact_match, report.total, MIN_EXACT_MATCH_MILLI) {
        blockers.push(GateBlocker::ExactMatchBelowBar {
            have_milli: milli_floor(report.exact_match, report.total).unwrap_or(0),
            need_milli: MIN_EXACT_MATCH_MILLI,
        });
    }
    if report.submitted == 0 {
        blockers.push(GateBlocker::NoSubmittedAnswers);
    } else if !meets_milli(
        report.submitted_exact,
        report.submitted,
        MIN_SUBMITTED_ACCURACY_MILLI,
    ) {
        blockers.push(GateBlocker::SubmittedAccuracyBelowBar {
            have_milli: milli_floor(report.submitted_exact, report.submitted).unwrap_or(0),
            need_milli: MIN_SUBMITTED_ACCURACY_MILLI,
        });
    }
    CalibrationGateReport {
        blockers,
        held_out_total: report.total,
        exact_match_milli: milli_floor(report.exact_match, report.total),
        submitted_accuracy_milli: milli_floor(report.submitted_exact, report.submitted),
    }
}

/// Measure `solver` on a collection's held-out split only and judge
/// it. Overlap is zero by collection construction (duplicate images
/// are rejected), so the gate input says so honestly.
pub fn evaluate_collection_gate<S: CaptchaSolver>(
    solver: &S,
    collection: &SampleCollection,
) -> (EvalReport, CalibrationGateReport) {
    let held_out = collection.labelled_split(SampleSplit::HeldOut);
    let report = evaluate_solver(solver, &held_out);
    let gate = calibration_gate(&CalibrationGateInput {
        source: collection.source(),
        consent: collection.consent(),
        held_out: report,
        train_held_out_overlap: 0,
    });
    (report, gate)
}

/// The full calibration run with leakage structurally excluded:
/// train templates on the train split only, measure on the held-out
/// split only, judge with [`calibration_gate`]. Returns the trained
/// solver for inspection; shipping it (and flipping
/// [`AUTO_CAPTCHA_CALIBRATED`]) remains a separate human decision,
/// and on a synthetic collection the gate blocks regardless.
pub fn calibrate_from_collection(
    collection: &SampleCollection,
    config: SolverConfig,
) -> (
    TemplateCaptchaSolver,
    TrainReport,
    EvalReport,
    CalibrationGateReport,
) {
    let train = collection.labelled_split(SampleSplit::Train);
    let (classifier, train_report) = TemplateClassifier::train_from_labelled(&train);
    let solver = TemplateCaptchaSolver::new(classifier, config);
    let (eval_report, gate) = evaluate_collection_gate(&solver, collection);
    (solver, train_report, eval_report, gate)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedSolver(&'static str);

    impl CaptchaSolver for FixedSolver {
        fn solve(&self, _image: &CaptchaImage<'_>) -> SolveOutcome {
            SolveOutcome::Solved {
                answer: self.0.to_string(),
                confidence_milli: 1000,
            }
        }
    }

    #[test]
    fn zero_expected_cells_and_overlong_answer_accounting() {
        // One ink blob, zero expected characters: no invented cell.
        let binary = vec![0u8, 255, 0, 255];
        assert!(extract_cells_expected(&binary, 4, 1, Some(0)).is_empty());
        // Over-long answer: extra characters count in per-char total.
        let image = GrayImage::new(vec![0, 255], 2, 1).expect("image");
        let report = evaluate_solver(&FixedSolver("AX"), &[(image, "A".to_string())]);
        assert_eq!(report.per_char_correct, 1);
        assert_eq!(report.per_char_total, 2);
        assert_eq!(report.exact_match, 0);
    }

    #[test]
    fn inconsistent_report_never_meets_enable_bar() {
        let report = EvalReport {
            total: 200,
            exact_match: 190,
            per_char_correct: 0,
            per_char_total: 0,
            submitted: 200,
            // More submitted-exact than exact: contradictory counts.
            submitted_exact: 200,
        };
        assert!(!meets_enable_bar(&report));
    }

    #[test]
    fn blank_cell_and_out_of_range_confidence_never_submit() {
        // Sparse template (one ink pixel): a blank cell agrees on
        // 383/384 pixels, which must still decline, not score 997.
        let mut pixels = vec![255u8; (TEMPLATE_WIDTH * TEMPLATE_HEIGHT) as usize];
        if let Some(slot) = pixels.first_mut() {
            *slot = 0;
        }
        let classifier = TemplateClassifier::new(vec![Template {
            label: '1',
            cell: BinaryCell { pixels },
        }]);
        let blank = BinaryCell {
            pixels: vec![255u8; (TEMPLATE_WIDTH * TEMPLATE_HEIGHT) as usize],
        };
        assert!(classifier.classify(&blank).is_none());
        let solid = BinaryCell {
            pixels: vec![0u8; (TEMPLATE_WIDTH * TEMPLATE_HEIGHT) as usize],
        };
        assert!(classifier.classify(&solid).is_none());
        // Confidence is per-mille: 1001 is a broken solver.
        assert_eq!(
            decide_with_policy(
                true,
                true,
                &SolveOutcome::Solved {
                    answer: "A1".to_string(),
                    confidence_milli: 1001,
                },
                0,
            ),
            CaptchaDecision::AskManual
        );
        // GrayImage Debug carries dimensions, never pixels.
        let image = GrayImage::new(vec![0, 255], 2, 1).expect("image");
        assert!(!format!("{image:?}").contains("255"));
    }

    #[test]
    fn huge_fabricated_report_cannot_saturate_past_enable_bar() {
        let total = usize::MAX / 2;
        let report = EvalReport {
            total,
            exact_match: total / 2,
            per_char_correct: 0,
            per_char_total: 0,
            submitted: total / 2,
            submitted_exact: total / 2,
        };
        assert!(!meets_enable_bar(&report), "50% exact is not 95%");
    }

    #[test]
    fn strict_format_rejects_noncanonical_numbers_and_reports_blank_line() {
        // `01` is not the canonical version spelling.
        assert_eq!(
            SampleCollection::parse(
                "MITAOE-CAPTCHA-SAMPLES 01\nsource=synthetic\nconsent=not-applicable\n\
                 sample id=a split=train width=1 height=1 label=A gray_hex=00\n\
                 end count=1 checksum=0000000000000000\n"
            )
            .unwrap_err(),
            SampleFormatError::BadMagic { line: 1 }
        );
        // A blank line is reported at its own line, not the file end.
        assert_eq!(
            SampleCollection::parse(
                "MITAOE-CAPTCHA-SAMPLES 1\n\nsource=synthetic\nconsent=not-applicable\n\
                 end count=0 checksum=0000000000000000\n"
            )
            .unwrap_err(),
            SampleFormatError::Malformed { line: 2 }
        );
        assert_eq!(parse_canonical_u64("0"), Some(0));
        assert_eq!(parse_canonical_u64("+1"), None);
        assert!(is_forbidden_field("Password"));
    }

    #[test]
    fn debug_never_prints_captcha_pixels_or_labels() {
        let image = CaptchaImage {
            encoded: &[0xAB, 0xCD],
            gray: Some(&[0, 255]),
            width: 2,
            height: 1,
        };
        let shown = format!("{image:?}");
        assert!(!shown.contains("171") && !shown.contains("255"), "{shown}");
        let cell = BinaryCell {
            pixels: vec![0u8; (TEMPLATE_WIDTH * TEMPLATE_HEIGHT) as usize],
        };
        let template = Template {
            label: 'Z',
            cell: cell.clone(),
        };
        assert!(!format!("{template:?}").contains('Z'));
        let classifier = TemplateClassifier::new(vec![template]);
        let shown = format!("{classifier:?}");
        assert!(shown.contains("template_count: 1"), "{shown}");
        assert!(!shown.contains('Z'), "{shown}");
        let solver = TemplateCaptchaSolver::new(classifier, SolverConfig::default());
        assert!(!format!("{solver:?}").contains('Z'));
        let classified = ClassifiedCell {
            label: 'Z',
            confidence_milli: 990,
            runner_up_milli: Some(800),
        };
        assert!(!format!("{classified:?}").contains('Z'));
    }

    #[test]
    fn segment_explosion_and_over_cap_images_decline() {
        // 301 full-height ink columns separated by blanks: far past
        // the segment cap, extraction declines instead of merging
        // quadratically / normalizing hundreds of cells.
        let (w, h) = (601u32, 10u32);
        let mut binary = vec![255u8; (w * h) as usize];
        for y in 0..h as usize {
            for x in (0..w as usize).step_by(2) {
                if let Some(slot) = binary.get_mut(y * w as usize + x) {
                    *slot = 0;
                }
            }
        }
        assert!(extract_cells_expected(&binary, w, h, Some(5)).is_empty());
        assert!(extract_cells(&binary, w, h).is_empty());
        // Over the decoded-pixel cap: every pipeline stage declines,
        // even called directly (preprocess is not the only gate).
        let big = vec![255u8; MAX_DECODED_PIXELS + 1];
        let big_w = u32::try_from(MAX_DECODED_PIXELS + 1).expect("fits u32");
        assert!(denoise_binary(&big, big_w, 1).is_empty());
        assert!(column_segments(&big, big_w, 1).is_empty());
        assert!(
            normalize_cell(
                &big,
                big_w,
                1,
                ColumnSegment {
                    x_start: 0,
                    x_end: 0
                }
            )
            .is_none()
        );
    }

    #[test]
    fn collection_format_round_trips_through_incremental_checksum() {
        let collection = SampleCollection::new(
            SampleSource::Synthetic,
            SampleConsent::NotApplicable,
            vec![CalibrationSample {
                id: "syn-0001".to_string(),
                split: SampleSplit::Train,
                image: GrayImage::new(vec![0x1e, 0xf0], 2, 1).expect("image"),
                label: "A1".to_string(),
            }],
        )
        .expect("collection");
        let parsed = SampleCollection::parse(&collection.to_format_string()).expect("round trip");
        assert_eq!(parsed, collection);
    }
}
