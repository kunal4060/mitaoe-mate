//! Auto-captcha prep tests: the disabled-by-default guarantees and the
//! generic preprocessing helpers, on synthetic pixels only. No ERP
//! captcha image is used anywhere in this file.

use erp_proto::captcha_solver::{
    AUTO_CAPTCHA_ENABLED, CaptchaDecision, CaptchaImage, CaptchaSolver, ColumnSegment,
    DisabledSolver, MAX_AUTO_ATTEMPTS_PER_LOGIN, MIN_CONFIDENCE_MILLI, SolveOutcome, binarize,
    column_segments, decide, otsu_threshold,
};

#[test]
fn auto_captcha_is_disabled_by_default() {
    const { assert!(!AUTO_CAPTCHA_ENABLED) };
    let image = CaptchaImage {
        encoded: &[0u8; 4],
        width: 0,
        height: 0,
    };
    assert_eq!(DisabledSolver.solve(&image), SolveOutcome::Disabled);
}

#[test]
fn decide_always_asks_manual_while_disabled() {
    // Even a perfect-confidence proposal must not auto-submit today.
    let perfect = SolveOutcome::Solved {
        answer: "AB12".to_string(),
        confidence_milli: 1000,
    };
    assert_eq!(decide(&perfect, 0), CaptchaDecision::AskManual);
    assert_eq!(
        decide(&SolveOutcome::LowConfidence, 0),
        CaptchaDecision::AskManual
    );
    assert_eq!(
        decide(&SolveOutcome::Unsupported, 0),
        CaptchaDecision::AskManual
    );
    assert_eq!(
        decide(&SolveOutcome::Disabled, 0),
        CaptchaDecision::AskManual
    );
}

#[test]
fn policy_constants_are_conservative() {
    assert_eq!(MAX_AUTO_ATTEMPTS_PER_LOGIN, 1);
    const { assert!(MIN_CONFIDENCE_MILLI >= 900) };
}

#[test]
fn otsu_separates_dark_ink_from_light_background() {
    // Synthetic: half near-black ink, half near-white background.
    let mut gray = vec![20u8; 50];
    gray.extend(vec![240u8; 50]);
    let t = otsu_threshold(&gray).expect("non-empty image");
    assert!((20..240).contains(&t), "threshold {t} should split 20/240");
    assert_eq!(otsu_threshold(&[]), None);
}

#[test]
fn binarize_maps_ink_to_zero_and_background_to_255() {
    assert_eq!(binarize(&[0, 100, 200, 255], 128), vec![0, 0, 255, 255]);
}

#[test]
fn column_segments_finds_character_runs() {
    // Synthetic 6x2 image: ink columns at x=0..1 and x=4, blank between.
    // Row 0: ink ink bg bg ink bg ; Row 1: bg ink bg bg bg bg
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
    // Blank image and shape mismatch yield no segments.
    assert!(column_segments(&[255; 12], 6, 2).is_empty());
    assert!(column_segments(&[0; 5], 6, 2).is_empty());
    assert!(column_segments(&[], 0, 0).is_empty());
}
