//! Auto-captcha tests after Kunal's activation (22 Dec 2026, 08:20
//! IST): enabled-but-uncalibrated policy pins, the template-classifier
//! pipeline end-to-end on a **synthetic** captcha generator, and the
//! calibration evaluation harness. No ERP captcha image is used
//! anywhere in this file — synthetic accuracy proves the pipeline
//! mechanics only, never ERP accuracy.

use erp_proto::captcha_solver::{
    AUTO_CAPTCHA_CALIBRATED, AUTO_CAPTCHA_ENABLED, CaptchaDecision, CaptchaImage, CaptchaSolver,
    CellClassifier, ColumnSegment, DisabledSolver, EvalReport, GrayImage,
    MAX_AUTO_ATTEMPTS_PER_LOGIN, MAX_TEMPLATES_PER_CELL, MIN_CALIBRATION_SAMPLES,
    MIN_CONFIDENCE_MILLI, MIN_EXACT_MATCH_MILLI, MIN_SUBMITTED_ACCURACY_MILLI, SolveOutcome,
    SolverConfig, Template, TemplateCaptchaSolver, TemplateClassifier, binarize, column_segments,
    decide, decide_with_policy, denoise_binary, evaluate_solver, extract_cells,
    extract_cells_expected, meets_enable_bar, otsu_threshold, preprocess,
};

// ---------------------------------------------------------------------
// Synthetic captcha generator (test-only). 5x7 bitmap glyphs rendered
// at 2x scale with padding/spacing, dark ink on light background.
// This mimics the *shape* of a text captcha so segmentation +
// template matching can be exercised; it is not the ERP's captcha,
// whose format/length/charset are still uncaptured.
// ---------------------------------------------------------------------

fn glyph(c: char) -> [&'static str; 7] {
    match c {
        'A' => [
            "01110", "10001", "10001", "11111", "10001", "10001", "10001",
        ],
        'B' => [
            "11110", "10001", "10001", "11110", "10001", "10001", "11110",
        ],
        'K' => [
            "10001", "10010", "10100", "11000", "10100", "10010", "10001",
        ],
        'M' => [
            "10001", "11011", "10101", "10101", "10001", "10001", "10001",
        ],
        'X' => [
            "10001", "01010", "00100", "00100", "00100", "01010", "10001",
        ],
        'Y' => [
            "10001", "10001", "01010", "00100", "00100", "00100", "00100",
        ],
        'Z' => [
            "11111", "00001", "00010", "00100", "01000", "10000", "11111",
        ],
        '0' => [
            "01110", "10001", "10011", "10101", "11001", "10001", "01110",
        ],
        '1' => [
            "00100", "01100", "00100", "00100", "00100", "00100", "01110",
        ],
        '2' => [
            "01110", "10001", "00001", "00010", "00100", "01000", "11111",
        ],
        '9' => [
            "01110", "10001", "10001", "01111", "00001", "00001", "01110",
        ],
        _ => panic!("synthetic charset has no glyph for {c}"),
    }
}

const CHARSET: &str = "ABKMXYZ0129";

/// Render `answer` as a synthetic captcha. `spacing` blank columns
/// between glyphs (0 = touching glyphs). `ink_holes` deterministically
/// punches that many ink pixels to background (noise that must not
/// sever a glyph column at 2x scale).
fn render(answer: &str, spacing: u32, ink_holes: usize, seed: u64) -> GrayImage {
    let scale = 2u32;
    let pad = 4u32;
    let chars: Vec<char> = answer.chars().collect();
    let glyph_w = 5 * scale;
    let glyph_h = 7 * scale;
    let width =
        pad * 2 + glyph_w * chars.len() as u32 + spacing * (chars.len() as u32).saturating_sub(1);
    let height = pad * 2 + glyph_h;
    let mut pixels = vec![240u8; (width * height) as usize];
    for (i, c) in chars.iter().enumerate() {
        let x_base = pad + i as u32 * (glyph_w + spacing);
        for (row, line) in glyph(*c).iter().enumerate() {
            for (col, bit) in line.chars().enumerate() {
                if bit == '1' {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let x = x_base + col as u32 * scale + dx;
                            let y = pad + row as u32 * scale + dy;
                            pixels[(y * width + x) as usize] = 30;
                        }
                    }
                }
            }
        }
    }
    // Deterministic LCG noise: punch holes in ink only.
    let mut state = seed.wrapping_add(1);
    let mut punched = 0;
    let mut guard = 0;
    while punched < ink_holes && guard < ink_holes * 100 + 100 {
        guard += 1;
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let idx = (state >> 33) as usize % pixels.len();
        if pixels[idx] == 30 {
            pixels[idx] = 240;
            punched += 1;
        }
    }
    assert_eq!(punched, ink_holes, "not enough ink pixels to punch");
    GrayImage::new(pixels, width, height).expect("synthetic image shape")
}

fn labelled(answers: &[&str]) -> Vec<(GrayImage, String)> {
    answers
        .iter()
        .map(|a| (render(a, 3, 0, 7), a.to_string()))
        .collect()
}

/// Train templates from synthetic samples covering the whole charset.
fn trained_solver() -> TemplateCaptchaSolver {
    let samples = labelled(&["ABKM", "XYZ0", "129A", "BKXM", "YZ01", "29AB"]);
    let (classifier, report) = TemplateClassifier::train_from_labelled(&samples);
    assert_eq!(report.used_samples, samples.len());
    assert_eq!(report.skipped_samples, 0);
    // 24 character cells, each contributing its augmentations
    // (deduplicated per cell, so at most the per-cell maximum).
    assert!(report.templates > 24);
    assert!(report.templates <= 24 * MAX_TEMPLATES_PER_CELL);
    TemplateCaptchaSolver::new(
        classifier,
        SolverConfig {
            expected_len: Some(4),
            charset: Some(CHARSET.to_string()),
        },
    )
}

// ---------------------------------------------------------------------
// Policy pins: enabled by Kunal, uncalibrated until samples exist.
// ---------------------------------------------------------------------

#[test]
fn auto_captcha_enabled_but_not_calibrated() {
    const { assert!(AUTO_CAPTCHA_ENABLED) };
    const { assert!(!AUTO_CAPTCHA_CALIBRATED) };
    assert_eq!(MAX_AUTO_ATTEMPTS_PER_LOGIN, 1);
    const { assert!(MIN_CONFIDENCE_MILLI >= 900) };
    assert_eq!(MIN_CALIBRATION_SAMPLES, 200);
    assert_eq!(MIN_EXACT_MATCH_MILLI, 950);
    assert_eq!(MIN_SUBMITTED_ACCURACY_MILLI, 990);
}

#[test]
fn decide_asks_manual_until_calibrated_even_at_perfect_confidence() {
    let perfect = SolveOutcome::Solved {
        answer: "AB12".to_string(),
        confidence_milli: 1000,
    };
    // Shipped constants: enabled, uncalibrated -> manual. This is the
    // honest state until labelled samples meet the enable bar.
    assert_eq!(decide(&perfect, 0), CaptchaDecision::AskManual);
    // The full truth table, so calibration day is a constant flip:
    assert_eq!(
        decide_with_policy(true, true, &perfect, 0),
        CaptchaDecision::SubmitAuto
    );
    assert_eq!(
        decide_with_policy(false, true, &perfect, 0),
        CaptchaDecision::AskManual
    );
    assert_eq!(
        decide_with_policy(true, false, &perfect, 0),
        CaptchaDecision::AskManual
    );
    // One auto attempt per login, hard cap:
    assert_eq!(
        decide_with_policy(true, true, &perfect, 1),
        CaptchaDecision::AskManual
    );
    // Confidence threshold is exact:
    let at = SolveOutcome::Solved {
        answer: "AB12".to_string(),
        confidence_milli: MIN_CONFIDENCE_MILLI,
    };
    let below = SolveOutcome::Solved {
        answer: "AB12".to_string(),
        confidence_milli: MIN_CONFIDENCE_MILLI - 1,
    };
    assert_eq!(
        decide_with_policy(true, true, &at, 0),
        CaptchaDecision::SubmitAuto
    );
    assert_eq!(
        decide_with_policy(true, true, &below, 0),
        CaptchaDecision::AskManual
    );
    for outcome in [
        SolveOutcome::LowConfidence,
        SolveOutcome::Unsupported,
        SolveOutcome::Disabled,
    ] {
        assert_eq!(
            decide_with_policy(true, true, &outcome, 0),
            CaptchaDecision::AskManual
        );
    }
}

#[test]
fn uncalibrated_shipped_solver_always_declines_to_manual() {
    let solver = TemplateCaptchaSolver::uncalibrated();
    let image = render("AB12", 3, 0, 1);
    // Even a perfectly clean synthetic captcha: zero templates, so
    // Unsupported, so manual. No fake accuracy.
    assert_eq!(
        solver.solve(&image.as_captcha_image()),
        SolveOutcome::Unsupported
    );
    assert_eq!(
        DisabledSolver.solve(&image.as_captcha_image()),
        SolveOutcome::Disabled
    );
}

#[test]
fn solve_outcome_debug_never_contains_the_answer() {
    let outcome = SolveOutcome::Solved {
        answer: "SECRET9".to_string(),
        confidence_milli: 950,
    };
    let debug = format!("{outcome:?}");
    assert!(!debug.contains("SECRET9"), "debug leaked answer: {debug}");
    assert!(debug.contains("answer_len"));
}

// ---------------------------------------------------------------------
// Pipeline on synthetic captchas.
// ---------------------------------------------------------------------

#[test]
fn synthetic_pipeline_solves_clean_and_noisy_captchas() {
    let solver = trained_solver();
    for answer in ["AB12", "XYZ9", "KM01", "ZZZZ", "1111", "M2K9"] {
        let image = render(answer, 3, 0, 3);
        match solver.solve(&image.as_captcha_image()) {
            SolveOutcome::Solved {
                answer: got,
                confidence_milli,
            } => {
                assert_eq!(got, answer);
                assert!(
                    confidence_milli >= MIN_CONFIDENCE_MILLI,
                    "{answer} confidence {confidence_milli}"
                );
            }
            other => panic!("clean synthetic {answer} not solved: {other:?}"),
        }
    }
    // Ink-hole noise: still solved above threshold (holes are few
    // pixels of a 16x24 normalized cell).
    let noisy = render("AB12", 3, 12, 42);
    match solver.solve(&noisy.as_captcha_image()) {
        SolveOutcome::Solved {
            answer,
            confidence_milli,
        } => {
            assert_eq!(answer, "AB12");
            assert!(confidence_milli >= MIN_CONFIDENCE_MILLI);
        }
        other => panic!("noisy synthetic not solved: {other:?}"),
    }
}

#[test]
fn touching_glyphs_decline_instead_of_guessing_a_split() {
    let solver = trained_solver();
    // Spacing 0: adjacent glyphs merge into fewer segments than the
    // expected length -> LowConfidence -> manual, never a guess.
    let touching = render("ABAB", 0, 0, 5);
    assert_eq!(
        solver.solve(&touching.as_captcha_image()),
        SolveOutcome::LowConfidence
    );
    // Training likewise skips (and counts) unsegmentable samples.
    let samples = vec![
        (render("ABAB", 0, 0, 5), "ABAB".to_string()),
        (render("AB12", 3, 0, 5), "AB12".to_string()),
    ];
    let (_classifier, report) = TemplateClassifier::train_from_labelled(&samples);
    assert_eq!(report.used_samples, 1);
    assert_eq!(report.skipped_samples, 1);
}

#[test]
fn malformed_images_decline_without_panicking() {
    let solver = trained_solver();
    // No decoded pixels (encoded format uncaptured today):
    let undecoded = CaptchaImage {
        encoded: &[0u8; 4],
        gray: None,
        width: 0,
        height: 0,
    };
    assert_eq!(solver.solve(&undecoded), SolveOutcome::Unsupported);
    // Oversized encoded image (>512 KiB cap):
    let big = vec![0u8; 512 * 1024 + 1];
    let image = render("AB12", 3, 0, 1);
    let oversized = CaptchaImage {
        encoded: &big,
        gray: Some(image.pixels()),
        width: image.width(),
        height: image.height(),
    };
    assert_eq!(solver.solve(&oversized), SolveOutcome::Unsupported);
    // Uniform (blank) image and shape mismatch:
    assert_eq!(
        solver.solve_gray(&[240u8; 100], 10, 10),
        SolveOutcome::Unsupported
    );
    assert_eq!(
        solver.solve_gray(&[0u8; 5], 10, 10),
        SolveOutcome::Unsupported
    );
    assert_eq!(solver.solve_gray(&[], 0, 0), SolveOutcome::Unsupported);
    assert!(GrayImage::new(vec![0u8; 5], 10, 10).is_none());
    assert!(GrayImage::new(vec![], 0, 0).is_none());
}

#[test]
fn ambiguous_cell_confidence_is_capped_below_threshold() {
    // Two labels with identical templates: the classifier must not
    // confidently pick one.
    let image = render("A", 3, 0, 1);
    let binary = preprocess(image.pixels(), image.width(), image.height()).expect("preprocess");
    let cells = extract_cells(&binary, image.width(), image.height());
    assert_eq!(cells.len(), 1);
    let classifier = TemplateClassifier::new(vec![
        Template {
            label: 'A',
            cell: cells[0].clone(),
        },
        Template {
            label: 'B',
            cell: cells[0].clone(),
        },
    ]);
    let classified = classifier.classify(&cells[0]).expect("classifies");
    assert!(
        classified.confidence_milli < MIN_CONFIDENCE_MILLI,
        "ambiguous glyph confidence {} must stay below threshold",
        classified.confidence_milli
    );
    assert_eq!(classified.runner_up_milli, Some(1000));
    // Empty classifier cannot classify at all.
    assert!(TemplateClassifier::default().classify(&cells[0]).is_none());
}

// ---------------------------------------------------------------------
// Calibration harness: synthetic proof of mechanics + bar boundaries.
// ---------------------------------------------------------------------

#[test]
fn evaluation_harness_measures_synthetic_set_and_bar() {
    let solver = trained_solver();
    // 200 deterministic synthetic samples (the calibration minimum),
    // answers drawn from the synthetic charset by LCG.
    let charset: Vec<char> = CHARSET.chars().collect();
    let mut state = 0x1234_5678u64;
    let mut samples = Vec::new();
    for _ in 0..MIN_CALIBRATION_SAMPLES {
        let mut answer = String::new();
        for _ in 0..4 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            answer.push(charset[(state >> 33) as usize % charset.len()]);
        }
        samples.push((render(&answer, 3, 0, 9), answer));
    }
    let report = evaluate_solver(&solver, &samples);
    assert_eq!(report.total, 200);
    assert_eq!(report.exact_match, 200, "synthetic pipeline mechanics");
    assert_eq!(report.per_char_correct, report.per_char_total);
    assert_eq!(report.submitted, 200);
    assert_eq!(report.submitted_exact, 200);
    assert!(meets_enable_bar(&report));
    // NOTE: this proves the harness + pipeline on synthetic data. It
    // is NOT ERP accuracy and does not flip AUTO_CAPTCHA_CALIBRATED.
}

#[test]
fn enable_bar_boundaries_are_exact() {
    let base = EvalReport {
        total: 200,
        exact_match: 190, // exactly 95%
        per_char_correct: 760,
        per_char_total: 800,
        submitted: 100,
        submitted_exact: 99, // exactly 99%
    };
    assert!(meets_enable_bar(&base));
    // Too few samples:
    assert!(!meets_enable_bar(&EvalReport {
        total: 199,
        exact_match: 199,
        submitted: 199,
        submitted_exact: 199,
        ..base
    }));
    // Exact-match below 95%:
    assert!(!meets_enable_bar(&EvalReport {
        exact_match: 189,
        ..base
    }));
    // Submitted accuracy below 99%:
    assert!(!meets_enable_bar(&EvalReport {
        submitted_exact: 98,
        ..base
    }));
    // Submits nothing: silence has not earned enabling.
    assert!(!meets_enable_bar(&EvalReport {
        submitted: 0,
        submitted_exact: 0,
        ..base
    }));
}

// ---------------------------------------------------------------------
// Preprocessing helpers (carried from the prep, still pinned).
// ---------------------------------------------------------------------

#[test]
fn otsu_separates_dark_ink_from_light_background() {
    let mut gray = vec![20u8; 50];
    gray.extend(vec![240u8; 50]);
    let t = otsu_threshold(&gray).expect("non-empty image");
    assert!((20..240).contains(&t), "threshold {t} should split 20/240");
    assert_eq!(otsu_threshold(&[]), None);
    // Uniform image has no ink/background separation.
    assert!(preprocess(&[240u8; 100], 10, 10).is_none());
}

#[test]
fn binarize_maps_ink_to_zero_and_background_to_255() {
    assert_eq!(binarize(&[0, 100, 200, 255], 128), vec![0, 0, 255, 255]);
}

#[test]
fn column_segments_finds_character_runs() {
    // Synthetic 6x2 image: ink columns at x=0..1 and x=4, blank between.
    let binary: Vec<u8> = vec![
        0, 0, 255, 255, 0, 255, //
        255, 0, 255, 255, 255, 255,
    ];
    assert_eq!(
        column_segments(&binary, 6, 2),
        vec![
            ColumnSegment {
                x_start: 0,
                x_end: 1
            },
            ColumnSegment {
                x_start: 4,
                x_end: 4
            },
        ]
    );
    assert!(column_segments(&[255; 12], 6, 2).is_empty());
    assert!(column_segments(&[0; 5], 6, 2).is_empty());
    assert!(column_segments(&[], 0, 0).is_empty());
}

// ---------------------------------------------------------------------
// Robustness primitives (22 Dec 2026 background work, prep doc §10):
// polarity, speckle denoise, over-segmentation merge. Family-level
// held-out counts live in tests/captcha_robustness.rs.
// ---------------------------------------------------------------------

#[test]
fn preprocess_normalizes_inverted_polarity() {
    // Light ink (235) on dark background (25): ink must still come
    // out as 0 and background as 255, not one solid ink blob.
    let mut gray = vec![25u8; 100];
    gray[44..46].copy_from_slice(&[235, 235]);
    let binary = preprocess(&gray, 10, 10).expect("preprocess");
    assert_eq!(binary.iter().filter(|&&p| p == 0).count(), 2);
    assert_eq!(binary[44], 0);
    // Normal polarity is unchanged.
    let mut gray = vec![240u8; 100];
    gray[44..46].copy_from_slice(&[30, 30]);
    let binary = preprocess(&gray, 10, 10).expect("preprocess");
    assert_eq!(binary.iter().filter(|&&p| p == 0).count(), 2);
    assert_eq!(binary[44], 0);
}

#[test]
fn denoise_removes_speckles_and_fills_pinholes() {
    // 20x10: a solid 6x8 glyph block at x=2..8 with a 1px hole,
    // plus isolated speckles far away.
    let (w, h) = (20u32, 10u32);
    let mut binary = vec![255u8; (w * h) as usize];
    for y in 1..9 {
        for x in 2..8 {
            binary[(y * w + x) as usize] = 0;
        }
    }
    binary[(5 * w + 5) as usize] = 255; // pinhole inside the block
    binary[19] = 0; // speckle at (19, 0)
    binary[(9 * w + 15) as usize] = 0; // speckle
    binary[(9 * w + 16) as usize] = 0; // speckle pair
    let cleaned = denoise_binary(&binary, w, h);
    assert_eq!(cleaned[(5 * w + 5) as usize], 0, "pinhole filled");
    assert_eq!(cleaned[19], 255, "speckle removed");
    assert_eq!(cleaned[(9 * w + 15) as usize], 255, "speckle removed");
    assert_eq!(cleaned[(9 * w + 16) as usize], 255, "speckle removed");
    // The glyph block itself is untouched.
    assert_eq!(cleaned[(w + 2) as usize], 0);
    assert_eq!(cleaned[(8 * w + 7) as usize], 0);
    // Shape mismatch returns the input unchanged.
    assert_eq!(denoise_binary(&[0u8; 5], 10, 10), vec![0u8; 5]);
}

#[test]
fn extract_cells_expected_merges_severed_glyph_fragments() {
    // Two glyph blocks, the first severed by a blank column into two
    // runs: 3 segments for a 2-character answer. With the expected
    // count, the closest pair (the severed fragments) merges.
    let (w, h) = (30u32, 10u32);
    let mut binary = vec![255u8; (w * h) as usize];
    for y in 1..9 {
        for x in [2, 3, 5, 6, 20, 21, 22, 23] {
            binary[(y * w + x) as usize] = 0;
        }
    }
    assert_eq!(extract_cells(&binary, w, h).len(), 3);
    assert_eq!(extract_cells_expected(&binary, w, h, Some(2)).len(), 2);
    // Without an expected count nothing is merged or guessed.
    assert_eq!(extract_cells_expected(&binary, w, h, None).len(), 3);
    // Under-segmentation is never split: asking for more cells than
    // segments returns the segments there are.
    assert_eq!(extract_cells_expected(&binary, w, h, Some(5)).len(), 3);
}
