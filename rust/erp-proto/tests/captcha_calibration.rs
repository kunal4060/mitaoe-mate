//! Calibration tooling tests: sample-collection format, provenance
//! gate, and train/held-out separation.
//!
//! Everything here is **synthetic**. No ERP login was made, no real
//! captcha was captured, and no sample comes from a real account.
//! The gate's eligible branch is exercised with counts only
//! (`CalibrationGateInput`), never by mislabelling synthetic pixels
//! as consented samples — a perfect synthetic run must stay blocked
//! by provenance, and `AUTO_CAPTCHA_CALIBRATED` must stay `false`.

use erp_proto::captcha_solver::{
    AUTO_CAPTCHA_CALIBRATED, CalibrationGateInput, CalibrationSample, CaptchaDecision, EvalReport,
    GateBlocker, GrayImage, MAX_TEMPLATES_PER_CELL, MIN_CALIBRATION_SAMPLES, MIN_EXACT_MATCH_MILLI,
    MIN_SUBMITTED_ACCURACY_MILLI, SampleCollection, SampleConsent, SampleFormatError, SampleSource,
    SampleSplit, SolveOutcome, SolverConfig, calibrate_from_collection, calibration_gate, decide,
    deterministic_split, evaluate_collection_gate,
};

// ---------------------------------------------------------------------
// Synthetic generator (test-only, same shape as captcha_solver_prep):
// 5x7 glyphs at 2x scale. Distinct answers render distinct images,
// which the duplicate-image rule requires.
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

fn render(answer: &str) -> GrayImage {
    let scale = 2u32;
    let pad = 4u32;
    let chars: Vec<char> = answer.chars().collect();
    let glyph_w = 5 * scale;
    let glyph_h = 7 * scale;
    let spacing = 3u32;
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
    GrayImage::new(pixels, width, height).expect("synthetic image shape")
}

fn sample(id: &str, split: SampleSplit, answer: &str) -> CalibrationSample {
    CalibrationSample {
        id: id.to_string(),
        split,
        image: render(answer),
        label: answer.to_string(),
    }
}

fn synthetic_collection(samples: Vec<CalibrationSample>) -> SampleCollection {
    SampleCollection::new(
        SampleSource::Synthetic,
        SampleConsent::NotApplicable,
        samples,
    )
    .expect("valid synthetic collection")
}

/// Deterministic distinct 4-char answers from the synthetic charset.
fn distinct_answers(count: usize, seed: u64, exclude: &[String]) -> Vec<String> {
    let charset: Vec<char> = CHARSET.chars().collect();
    let mut state = seed;
    let mut answers: Vec<String> = Vec::new();
    let mut guard = 0;
    while answers.len() < count {
        guard += 1;
        assert!(guard < count * 1000 + 1000, "distinct answers exhausted");
        let mut answer = String::new();
        for _ in 0..4 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            answer.push(charset[(state >> 33) as usize % charset.len()]);
        }
        if !answers.contains(&answer) && !exclude.contains(&answer) {
            answers.push(answer);
        }
    }
    answers
}

// ---------------------------------------------------------------------
// Format: round-trip, profile, redaction.
// ---------------------------------------------------------------------

#[test]
fn format_round_trips_and_profile_is_aggregate_only() {
    let collection = synthetic_collection(vec![
        sample("syn-0001", SampleSplit::Train, "AB12"),
        sample("syn-0002", SampleSplit::HeldOut, "XYZ9"),
        sample("syn-0003", SampleSplit::HeldOut, "KM01"),
    ]);
    let text = collection.to_format_string();
    assert!(text.starts_with("MITAOE-CAPTCHA-SAMPLES 1\nsource=synthetic\n"));
    assert!(text.contains("consent=not-applicable\n"));
    assert!(text.contains("end count=3 checksum="));
    // No credential/session/account field can even be expressed:
    for forbidden in ["password", "cookie", "session", "username", "token"] {
        assert!(!text.contains(forbidden), "format leaked {forbidden}");
    }
    let parsed = SampleCollection::parse(&text).expect("round-trip parses");
    assert_eq!(parsed, collection);

    let profile = collection.profile();
    assert_eq!(profile.total, 3);
    assert_eq!(profile.train, 1);
    assert_eq!(profile.held_out, 2);
    assert_eq!(profile.label_lengths, vec![(4, 3)]);
    assert_eq!(profile.dimensions.len(), 1);
    for c in "AB12XYZ9KM01".chars() {
        assert!(profile.charset.contains(c), "charset missing {c}");
    }
    // Debug never carries a label:
    let debug = format!("{collection:?} {:?}", collection.samples()[0]);
    for label in ["AB12", "XYZ9", "KM01"] {
        assert!(!debug.contains(label), "debug leaked label {label}");
    }
}

#[test]
fn deterministic_split_is_stable_and_roughly_70_30() {
    let mut held_out = 0;
    for i in 0..1000 {
        let id = format!("syn-{i:04}");
        let first = deterministic_split(&id);
        assert_eq!(first, deterministic_split(&id), "split must be stable");
        if first == SampleSplit::HeldOut {
            held_out += 1;
        }
    }
    assert!(
        (200..=400).contains(&held_out),
        "held-out share {held_out}/1000 should be roughly 30%"
    );
}

// ---------------------------------------------------------------------
// Format: strict rejection.
// ---------------------------------------------------------------------

fn valid_text() -> String {
    synthetic_collection(vec![
        sample("syn-0001", SampleSplit::Train, "AB12"),
        sample("syn-0002", SampleSplit::HeldOut, "XYZ9"),
    ])
    .to_format_string()
}

#[test]
fn parser_rejects_tampering_and_unknown_or_forbidden_fields() {
    let text = valid_text();
    // Flip one label character: checksum must catch it.
    let tampered = text.replacen("label=AB12", "label=AB13", 1);
    assert!(matches!(
        SampleCollection::parse(&tampered),
        Err(SampleFormatError::ChecksumMismatch { .. })
    ));
    // Wrong declared count (checksum is over preceding lines, so this
    // reaches the count check):
    let wrong_count = text.replacen("end count=2", "end count=3", 1);
    assert!(matches!(
        SampleCollection::parse(&wrong_count),
        Err(SampleFormatError::CountMismatch { .. })
    ));
    // Truncated file (no end line):
    let truncated: String = text.lines().take(4).collect::<Vec<_>>().join("\n");
    assert!(SampleCollection::parse(&truncated).is_err());
    // Wrong magic / version:
    assert!(matches!(
        SampleCollection::parse(&text.replacen("MITAOE-CAPTCHA-SAMPLES", "OTHER", 1)),
        Err(SampleFormatError::BadMagic { .. })
    ));
    assert!(matches!(
        SampleCollection::parse(&text.replacen("SAMPLES 1", "SAMPLES 2", 1)),
        Err(SampleFormatError::UnsupportedVersion { version: 2, .. })
    ));
    // A credential field smuggled into a sample line is refused by
    // name, and the error never echoes its value. (Checksum fires
    // first on an edited file, so build the line then fix nothing:
    // either rejection proves refusal; assert specifically below via
    // a correctly-checksummed construction is impossible without the
    // private checksum, so accept checksum-or-forbidden here and pin
    // the forbidden path through the header, which is checked before
    // the checksum.)
    let smuggled = text.replacen("source=synthetic", "password=hunter2", 1);
    match SampleCollection::parse(&smuggled) {
        Err(SampleFormatError::ForbiddenField { field, .. }) => {
            assert_eq!(field, "password");
        }
        other => panic!("expected ForbiddenField, got {other:?}"),
    }
    let unknown = text.replacen("source=synthetic", "source=synthetic extra=1", 1);
    assert!(SampleCollection::parse(&unknown).is_err());
    // Blank line inside the file:
    let blank = text.replacen("consent=", "\nconsent=", 1);
    assert!(SampleCollection::parse(&blank).is_err());
    // Empty input:
    assert!(SampleCollection::parse("").is_err());
}

#[test]
fn constructor_rejects_provenance_duplicates_and_bad_shapes() {
    let one = || vec![sample("syn-0001", SampleSplit::Train, "AB12")];
    // Provenance/consent pairing is strict both ways. (Synthetic
    // pixels in both calls: this tests the pairing rule, and claims
    // no real sample exists.)
    assert_eq!(
        SampleCollection::new(SampleSource::Synthetic, SampleConsent::Explicit, one()),
        Err(SampleFormatError::ProvenanceConsentMismatch)
    );
    assert_eq!(
        SampleCollection::new(
            SampleSource::ConsentedManual,
            SampleConsent::NotApplicable,
            one()
        ),
        Err(SampleFormatError::ProvenanceConsentMismatch)
    );
    // Empty collection:
    assert!(matches!(
        SampleCollection::new(
            SampleSource::Synthetic,
            SampleConsent::NotApplicable,
            vec![]
        ),
        Err(SampleFormatError::SampleCountOutOfRange { count: 0 })
    ));
    // Duplicate id:
    assert!(matches!(
        SampleCollection::new(
            SampleSource::Synthetic,
            SampleConsent::NotApplicable,
            vec![
                sample("syn-0001", SampleSplit::Train, "AB12"),
                sample("syn-0001", SampleSplit::HeldOut, "XYZ9"),
            ]
        ),
        Err(SampleFormatError::DuplicateSampleId { .. })
    ));
    // Same image in train and held-out (leakage), even relabelled:
    assert!(matches!(
        SampleCollection::new(
            SampleSource::Synthetic,
            SampleConsent::NotApplicable,
            vec![
                sample("syn-0001", SampleSplit::Train, "AB12"),
                sample("syn-0002", SampleSplit::HeldOut, "AB12"),
            ]
        ),
        Err(SampleFormatError::DuplicateImage { .. })
    ));
    let mut relabelled = sample("syn-0002", SampleSplit::HeldOut, "AB12");
    relabelled.label = "ZZZZ".to_string();
    assert!(matches!(
        SampleCollection::new(
            SampleSource::Synthetic,
            SampleConsent::NotApplicable,
            vec![sample("syn-0001", SampleSplit::Train, "AB12"), relabelled]
        ),
        Err(SampleFormatError::DuplicateImage { .. })
    ));
    // Bad id (account-shaped / whitespace) and bad labels:
    for bad_id in ["", "has space", "user@example", "a/b"] {
        let mut s = sample("syn-0001", SampleSplit::Train, "AB12");
        s.id = bad_id.to_string();
        assert!(
            matches!(
                SampleCollection::new(
                    SampleSource::Synthetic,
                    SampleConsent::NotApplicable,
                    vec![s]
                ),
                Err(SampleFormatError::InvalidSampleId { .. })
            ),
            "id {bad_id:?} must be rejected"
        );
    }
    for bad_label in ["", "AB 12", "AB=12", "AB#12"] {
        let mut s = sample("syn-0001", SampleSplit::Train, "AB12");
        s.label = bad_label.to_string();
        assert!(
            matches!(
                SampleCollection::new(
                    SampleSource::Synthetic,
                    SampleConsent::NotApplicable,
                    vec![s]
                ),
                Err(SampleFormatError::InvalidLabel { .. })
            ),
            "label {bad_label:?} must be rejected"
        );
    }
}

// ---------------------------------------------------------------------
// Gate: numbers-only boundaries (no sample provenance is claimed).
// ---------------------------------------------------------------------

fn gate_input(
    source: SampleSource,
    consent: SampleConsent,
    held_out: EvalReport,
) -> CalibrationGateInput {
    CalibrationGateInput {
        source,
        consent,
        held_out,
        train_held_out_overlap: 0,
    }
}

/// Exactly at the bar: 200 held-out, 190 exact (95%), 99/100 submitted.
fn at_bar() -> EvalReport {
    EvalReport {
        total: 200,
        exact_match: 190,
        per_char_correct: 760,
        per_char_total: 800,
        submitted: 100,
        submitted_exact: 99,
    }
}

#[test]
fn gate_eligible_only_at_or_above_every_bar_with_consent() {
    assert_eq!(MIN_CALIBRATION_SAMPLES, 200);
    assert_eq!(MIN_EXACT_MATCH_MILLI, 950);
    assert_eq!(MIN_SUBMITTED_ACCURACY_MILLI, 990);

    let eligible = calibration_gate(&gate_input(
        SampleSource::ConsentedManual,
        SampleConsent::Explicit,
        at_bar(),
    ));
    assert!(eligible.is_eligible_for_flip_review(), "{eligible:?}");
    assert_eq!(eligible.exact_match_milli, Some(950));
    assert_eq!(eligible.submitted_accuracy_milli, Some(990));
    // Eligible means "a human may review flipping the constant".
    // Nothing flipped: the shipped constant and decision stay manual.
    const { assert!(!AUTO_CAPTCHA_CALIBRATED) };
    let perfect = SolveOutcome::Solved {
        answer: "AB12".to_string(),
        confidence_milli: 1000,
    };
    assert_eq!(decide(&perfect, 0), CaptchaDecision::AskManual);

    // One below each numeric bar blocks, with the exact blocker:
    let too_few = calibration_gate(&gate_input(
        SampleSource::ConsentedManual,
        SampleConsent::Explicit,
        EvalReport {
            total: 199,
            exact_match: 199,
            submitted: 199,
            submitted_exact: 199,
            ..at_bar()
        },
    ));
    assert_eq!(
        too_few.blockers,
        vec![GateBlocker::TooFewHeldOutSamples {
            have: 199,
            need: 200
        }]
    );
    let exact_below = calibration_gate(&gate_input(
        SampleSource::ConsentedManual,
        SampleConsent::Explicit,
        EvalReport {
            exact_match: 189,
            ..at_bar()
        },
    ));
    assert_eq!(
        exact_below.blockers,
        vec![GateBlocker::ExactMatchBelowBar {
            have_milli: 945,
            need_milli: 950
        }]
    );
    let submitted_below = calibration_gate(&gate_input(
        SampleSource::ConsentedManual,
        SampleConsent::Explicit,
        EvalReport {
            submitted_exact: 98,
            ..at_bar()
        },
    ));
    assert_eq!(
        submitted_below.blockers,
        vec![GateBlocker::SubmittedAccuracyBelowBar {
            have_milli: 980,
            need_milli: 990
        }]
    );
    let silent = calibration_gate(&gate_input(
        SampleSource::ConsentedManual,
        SampleConsent::Explicit,
        EvalReport {
            submitted: 0,
            submitted_exact: 0,
            ..at_bar()
        },
    ));
    assert_eq!(silent.blockers, vec![GateBlocker::NoSubmittedAnswers]);
    assert_eq!(silent.submitted_accuracy_milli, None);
}

#[test]
fn gate_blocks_synthetic_missing_consent_overlap_and_bad_counts() {
    // Perfect numbers, synthetic provenance: still blocked. This is
    // the load-bearing property of the whole tooling.
    let synthetic = calibration_gate(&gate_input(
        SampleSource::Synthetic,
        SampleConsent::NotApplicable,
        EvalReport {
            total: 500,
            exact_match: 500,
            submitted: 500,
            submitted_exact: 500,
            ..at_bar()
        },
    ));
    assert_eq!(synthetic.blockers, vec![GateBlocker::SyntheticSource]);
    assert!(!synthetic.is_eligible_for_flip_review());

    let no_consent = calibration_gate(&gate_input(
        SampleSource::ConsentedManual,
        SampleConsent::NotApplicable,
        at_bar(),
    ));
    assert_eq!(
        no_consent.blockers,
        vec![GateBlocker::MissingExplicitConsent]
    );

    let mut leaky = gate_input(
        SampleSource::ConsentedManual,
        SampleConsent::Explicit,
        at_bar(),
    );
    leaky.train_held_out_overlap = 1;
    assert_eq!(
        calibration_gate(&leaky).blockers,
        vec![GateBlocker::TrainHeldOutOverlap { overlapping: 1 }]
    );

    let inconsistent = calibration_gate(&gate_input(
        SampleSource::ConsentedManual,
        SampleConsent::Explicit,
        EvalReport {
            exact_match: 201,
            ..at_bar()
        },
    ));
    assert!(
        inconsistent
            .blockers
            .contains(&GateBlocker::InconsistentReport)
    );
    assert_eq!(inconsistent.exact_match_milli, None);

    // Every applicable blocker is reported in one pass:
    let everything_wrong = calibration_gate(&gate_input(
        SampleSource::Synthetic,
        SampleConsent::NotApplicable,
        EvalReport::default(),
    ));
    assert!(
        everything_wrong
            .blockers
            .contains(&GateBlocker::SyntheticSource)
    );
    assert!(
        everything_wrong
            .blockers
            .contains(&GateBlocker::TooFewHeldOutSamples { have: 0, need: 200 })
    );
    assert!(
        everything_wrong
            .blockers
            .contains(&GateBlocker::NoSubmittedAnswers)
    );
}

// ---------------------------------------------------------------------
// End-to-end on synthetic data: train split trains, held-out split
// measures, gate still blocks on provenance.
// ---------------------------------------------------------------------

#[test]
fn synthetic_200_held_out_perfect_run_is_still_not_calibration() {
    // Train split covers the whole synthetic charset.
    let train_answers = ["ABKM", "XYZ0", "129A", "BKXM", "YZ01", "29AB"];
    let train_labels: Vec<String> = train_answers.iter().map(|s| s.to_string()).collect();
    let held_out_answers = distinct_answers(MIN_CALIBRATION_SAMPLES, 0x5eed, &train_labels);

    let mut samples: Vec<CalibrationSample> = train_answers
        .iter()
        .enumerate()
        .map(|(i, a)| sample(&format!("syn-train-{i:04}"), SampleSplit::Train, a))
        .collect();
    samples.extend(
        held_out_answers
            .iter()
            .enumerate()
            .map(|(i, a)| sample(&format!("syn-held-{i:04}"), SampleSplit::HeldOut, a)),
    );
    let collection = synthetic_collection(samples);
    assert_eq!(collection.train_count(), train_answers.len());
    assert_eq!(collection.held_out_count(), 200);

    // The collection survives the on-disk format unchanged, and the
    // parsed copy is what gets calibrated — the real day-one path.
    let parsed = SampleCollection::parse(&collection.to_format_string()).expect("parses");
    let (_solver, train_report, eval_report, gate) = calibrate_from_collection(
        &parsed,
        SolverConfig {
            expected_len: Some(4),
            charset: Some(CHARSET.to_string()),
        },
    );
    // Trained on the train split only (6 samples x 4 chars, each
    // cell augmented):
    assert_eq!(train_report.used_samples, train_answers.len());
    assert!(train_report.templates > train_answers.len() * 4);
    assert!(train_report.templates <= train_answers.len() * 4 * MAX_TEMPLATES_PER_CELL);
    // Measured on the held-out split only, perfectly (synthetic):
    assert_eq!(eval_report.total, 200);
    assert_eq!(eval_report.exact_match, 200);
    assert_eq!(eval_report.submitted, 200);
    assert_eq!(eval_report.submitted_exact, 200);
    assert_eq!(gate.exact_match_milli, Some(1000));
    // ...and the gate still refuses: provenance, not accuracy, is
    // what synthetic data lacks. Constant untouched, manual stands.
    assert_eq!(gate.blockers, vec![GateBlocker::SyntheticSource]);
    assert!(!gate.is_eligible_for_flip_review());
    const { assert!(!AUTO_CAPTCHA_CALIBRATED) };
}

#[test]
fn evaluate_collection_gate_measures_held_out_only() {
    // Train answers are also perfect solver fodder; if evaluation
    // leaked into the train split, total would exceed held-out count.
    let collection = synthetic_collection(vec![
        sample("syn-0001", SampleSplit::Train, "ABKM"),
        sample("syn-0002", SampleSplit::Train, "XYZ0"),
        sample("syn-0003", SampleSplit::Train, "129A"),
        sample("syn-0004", SampleSplit::HeldOut, "AB12"),
        sample("syn-0005", SampleSplit::HeldOut, "XYZ9"),
    ]);
    let (solver, _train, _eval, _gate) = calibrate_from_collection(
        &collection,
        SolverConfig {
            expected_len: Some(4),
            charset: Some(CHARSET.to_string()),
        },
    );
    let (report, gate) = evaluate_collection_gate(&solver, &collection);
    assert_eq!(report.total, 2, "held-out split only");
    assert_eq!(gate.held_out_total, 2);
    assert!(
        gate.blockers
            .contains(&GateBlocker::TooFewHeldOutSamples { have: 2, need: 200 })
    );
    assert!(gate.blockers.contains(&GateBlocker::SyntheticSource));
}
