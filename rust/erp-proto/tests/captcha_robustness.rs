//! Held-out synthetic robustness measurement for the auto-captcha
//! classifier (background work ordered by Kunal 22 Dec 2026, 09:51
//! IST: the app ships on manual captcha, auto-captcha work continues
//! in the background and must not block it).
//!
//! Protocol: templates are trained ONCE on a small clean canonical
//! synthetic set (the same 6 answers / 24 character cells the prep
//! tests use). Every family below is then measured on 200 held-out
//! synthetic captchas whose answers were never trained on, rendered
//! with one distortion family applied (scale, per-glyph rotation,
//! salt-and-pepper noise, contrast, inversion, stroke weight,
//! baseline jitter, and a combined family). Counts are exact and
//! deterministic (fixed LCG seeds), printed with `--nocapture` and
//! pinned with floors a little under the measured values so a
//! regression fails loudly instead of drifting.
//!
//! This is synthetic robustness only. It says nothing about ERP
//! accuracy: no real captcha sample exists, `AUTO_CAPTCHA_CALIBRATED`
//! stays `false`, and `decide()` still asks for manual entry.

use erp_proto::captcha_solver::{
    AUTO_CAPTCHA_CALIBRATED, CaptchaDecision, CellClassifier, EvalReport, GrayImage, SolveOutcome,
    SolverConfig, TemplateCaptchaSolver, TemplateClassifier, decide, evaluate_solver,
    extract_cells, preprocess,
};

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
const HELD_OUT_PER_FAMILY: usize = 200;

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// Uniform in `[lo, hi)` (10_000 quanta; `hi` itself never drawn).
    fn range_f64(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * (self.next() % 10_000) as f64 / 10_000.0
    }
}

/// One distortion family. Defaults are the clean canonical render the
/// templates are trained on (scale 2, dark ink on light background).
#[derive(Clone, Copy)]
struct Variant {
    scale_lo: f64,
    scale_hi: f64,
    rotation_deg: f64,
    salt: usize,
    pepper: usize,
    ink: u8,
    bg: u8,
    gray_jitter: u8,
    /// +1 dilates strokes by one pixel in image space (a bolder
    /// render of the same glyphs), applied before noise.
    stroke: i32,
    baseline_jitter: i32,
    spacing: f64,
}

impl Default for Variant {
    fn default() -> Self {
        Self {
            scale_lo: 2.0,
            scale_hi: 2.0,
            rotation_deg: 0.0,
            salt: 0,
            pepper: 0,
            ink: 30,
            bg: 240,
            gray_jitter: 0,
            stroke: 0,
            baseline_jitter: 0,
            spacing: 3.0,
        }
    }
}

fn glyph_ink(c: char, gx: i32, gy: i32) -> bool {
    (0..5).contains(&gx)
        && (0..7).contains(&gy)
        && glyph(c)[gy as usize].as_bytes()[gx as usize] == b'1'
}

/// Render `answer` under `variant`. Each glyph is inverse-mapped
/// (rotation about its own centre, then scale) so non-integer scales
/// and rotations alias the way a real renderer would, instead of
/// staying on the training grid.
fn render(answer: &str, variant: &Variant, rng: &mut Lcg) -> GrayImage {
    let chars: Vec<char> = answer.chars().collect();
    let scale = rng.range_f64(variant.scale_lo, variant.scale_hi);
    let glyph_w = 5.0 * scale;
    let glyph_h = 7.0 * scale;
    let pad = 6.0;
    let width = (pad * 2.0
        + glyph_w * chars.len() as f64
        + variant.spacing * chars.len().saturating_sub(1) as f64)
        .ceil() as u32;
    let height = (pad * 2.0 + glyph_h).ceil() as u32;
    let mut pixels = vec![variant.bg; (width * height) as usize];

    for (i, &c) in chars.iter().enumerate() {
        let angle = rng
            .range_f64(-variant.rotation_deg, variant.rotation_deg)
            .to_radians();
        let (sin, cos) = angle.sin_cos();
        let dy = if variant.baseline_jitter > 0 {
            rng.below((2 * variant.baseline_jitter + 1) as usize) as i32 - variant.baseline_jitter
        } else {
            0
        };
        let cx = pad + i as f64 * (glyph_w + variant.spacing) + glyph_w / 2.0;
        let cy = pad + glyph_h / 2.0 + f64::from(dy);
        // Scan a box big enough for the rotated glyph.
        let reach = ((glyph_w * glyph_w + glyph_h * glyph_h).sqrt() / 2.0).ceil() as i32 + 1;
        for py in (cy as i32 - reach)..=(cy as i32 + reach) {
            for px in (cx as i32 - reach)..=(cx as i32 + reach) {
                if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                    continue;
                }
                let (dx, dyy) = (f64::from(px) + 0.5 - cx, f64::from(py) + 0.5 - cy);
                // Inverse-rotate into glyph space, then unscale.
                let gx = (dx * cos + dyy * sin) / scale + 2.5;
                let gy = (-dx * sin + dyy * cos) / scale + 3.5;
                if glyph_ink(c, gx.floor() as i32, gy.floor() as i32) {
                    pixels[(py as u32 * width + px as u32) as usize] = variant.ink;
                }
            }
        }
    }

    if variant.stroke > 0 {
        // Bold render: dilate ink by one pixel (4-neighbourhood) in
        // image space, the way a heavier font weight would.
        let snapshot = pixels.clone();
        for y in 0..height as i32 {
            for x in 0..width as i32 {
                let near_ink =
                    [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dy)| {
                            let (nx, ny) = (x + dx, y + dy);
                            nx >= 0
                                && ny >= 0
                                && nx < width as i32
                                && ny < height as i32
                                && snapshot[(ny as u32 * width + nx as u32) as usize] == variant.ink
                        });
                if near_ink {
                    pixels[(y as u32 * width + x as u32) as usize] = variant.ink;
                }
            }
        }
    }
    // Noise before gray jitter: jitter first would move ink/bg
    // off their exact values, so salt would count overwrites of
    // ink as speckles and pepper would find almost no exact-ink
    // pixels to punch — the family would measure less noise
    // than its name claims.
    // Salt: background pixels flipped to ink (speckles). Guarded
    // like pepper: more salt than background pixels must terminate.
    let mut placed = 0;
    let mut guard = 0;
    while placed < variant.salt && guard < variant.salt * 100 + 100 {
        guard += 1;
        let idx = rng.below(pixels.len());
        if pixels[idx] == variant.bg {
            pixels[idx] = variant.ink;
            placed += 1;
        }
    }
    // Pepper: ink pixels punched back to background (holes).
    let mut placed = 0;
    let mut guard = 0;
    while placed < variant.pepper && guard < variant.pepper * 100 + 100 {
        guard += 1;
        let idx = rng.below(pixels.len());
        if pixels[idx] == variant.ink {
            pixels[idx] = variant.bg;
            placed += 1;
        }
    }
    if variant.gray_jitter > 0 {
        let span = 2 * usize::from(variant.gray_jitter) + 1;
        for p in &mut pixels {
            let delta = rng.below(span) as i32 - i32::from(variant.gray_jitter);
            *p = (i32::from(*p) + delta).clamp(0, 255) as u8;
        }
    }
    GrayImage::new(pixels, width, height).expect("synthetic image shape")
}

/// 200 deterministic held-out answers, disjoint from the training
/// answers, same answer set for every family (paired comparison).
fn held_out_answers() -> Vec<String> {
    let charset: Vec<char> = CHARSET.chars().collect();
    let train = ["ABKM", "XYZ0", "129A", "BKXM", "YZ01", "29AB"];
    let mut rng = Lcg(0xC0FF_EE11);
    let mut answers: Vec<String> = Vec::new();
    while answers.len() < HELD_OUT_PER_FAMILY {
        let answer: String = (0..4).map(|_| charset[rng.below(charset.len())]).collect();
        if !answers.contains(&answer) && !train.contains(&answer.as_str()) {
            answers.push(answer);
        }
    }
    answers
}

fn trained_classifier() -> TemplateClassifier {
    let mut rng = Lcg(7);
    let train: Vec<(GrayImage, String)> = ["ABKM", "XYZ0", "129A", "BKXM", "YZ01", "29AB"]
        .iter()
        .map(|a| (render(a, &Variant::default(), &mut rng), a.to_string()))
        .collect();
    let (classifier, report) = TemplateClassifier::train_from_labelled(&train);
    assert_eq!(report.used_samples, train.len());
    assert_eq!(report.skipped_samples, 0);
    classifier
}

fn trained_solver() -> TemplateCaptchaSolver {
    TemplateCaptchaSolver::new(
        trained_classifier(),
        SolverConfig {
            expected_len: Some(4),
            charset: Some(CHARSET.to_string()),
        },
    )
}

#[allow(
    clippy::print_stdout,
    reason = "printed exact counts are the measurement record (prep doc §10); test output only"
)]
fn measure(name: &str, variant: Variant, seed: u64) -> EvalReport {
    let solver = trained_solver();
    let mut rng = Lcg(seed);
    let samples: Vec<(GrayImage, String)> = held_out_answers()
        .into_iter()
        .map(|a| (render(&a, &variant, &mut rng), a))
        .collect();
    let report = evaluate_solver(&solver, &samples);
    println!(
        "ROBUSTNESS {name}: total={} exact={} per_char={}/{} submitted={} submitted_exact={}",
        report.total,
        report.exact_match,
        report.per_char_correct,
        report.per_char_total,
        report.submitted,
        report.submitted_exact,
    );
    report
}

#[test]
fn held_out_synthetic_robustness_by_family() {
    // Background work must never flip calibration or the manual
    // decision: synthetic accuracy is not ERP accuracy.
    const { assert!(!AUTO_CAPTCHA_CALIBRATED) };
    let perfect = SolveOutcome::Solved {
        answer: "AB12".to_string(),
        confidence_milli: 1000,
    };
    assert_eq!(decide(&perfect, 0), CaptchaDecision::AskManual);

    let clean = measure("clean", Variant::default(), 101);
    assert_eq!(clean.total, HELD_OUT_PER_FAMILY);
    assert_eq!(clean.exact_match, HELD_OUT_PER_FAMILY);

    // (name, variant, seed, exact-match floor, submitted floor).
    // Floors sit a little under the measured counts in
    // docs/CAPTCHA-AUTO-SOLVE-PREP.md §10 (22 Dec 2026 run), so a
    // real regression fails while harmless jitter does not.
    let families: [(&str, Variant, u64, usize, usize); 12] = [
        (
            "scale_small_1.2",
            Variant {
                scale_lo: 1.2,
                scale_hi: 1.2,
                spacing: 2.0,
                ..Variant::default()
            },
            102,
            195,
            50,
        ),
        (
            "scale_large_3.4",
            Variant {
                scale_lo: 3.4,
                scale_hi: 3.4,
                spacing: 5.0,
                ..Variant::default()
            },
            103,
            195,
            195,
        ),
        (
            "scale_mixed_1.3_3.2",
            Variant {
                scale_lo: 1.3,
                scale_hi: 3.2,
                spacing: 4.0,
                ..Variant::default()
            },
            104,
            195,
            160,
        ),
        (
            "rotation_8deg",
            Variant {
                rotation_deg: 8.0,
                spacing: 5.0,
                ..Variant::default()
            },
            105,
            195,
            140,
        ),
        (
            "rotation_15deg",
            Variant {
                rotation_deg: 15.0,
                spacing: 6.0,
                ..Variant::default()
            },
            106,
            175,
            15,
        ),
        (
            "salt40_pepper40",
            Variant {
                salt: 40,
                pepper: 40,
                ..Variant::default()
            },
            107,
            180,
            60,
        ),
        (
            "heavy_noise_salt120_pepper80_jitter25",
            Variant {
                salt: 120,
                pepper: 80,
                gray_jitter: 25,
                ..Variant::default()
            },
            108,
            // Re-measured 22 Dec 2026 after the noise-before-jitter
            // fix in `render`: this family previously measured far
            // less noise than its name claims (salt counted ink
            // overwrites, pepper found almost no exact-ink pixels),
            // so its old 185/140 floors were fiction. Honest counts:
            // exact 91/200, submitted 0.
            85,
            0,
        ),
        (
            "low_contrast_jitter12",
            Variant {
                ink: 150,
                bg: 215,
                gray_jitter: 12,
                ..Variant::default()
            },
            109,
            195,
            195,
        ),
        (
            "inverted",
            Variant {
                ink: 235,
                bg: 25,
                ..Variant::default()
            },
            110,
            195,
            195,
        ),
        (
            "bold_stroke",
            Variant {
                stroke: 1,
                spacing: 6.0,
                ..Variant::default()
            },
            111,
            195,
            50,
        ),
        (
            "baseline_jitter3_tight",
            Variant {
                baseline_jitter: 3,
                spacing: 2.0,
                ..Variant::default()
            },
            112,
            195,
            195,
        ),
        (
            "combined_scale_rotation_noise",
            Variant {
                scale_lo: 1.5,
                scale_hi: 2.8,
                rotation_deg: 10.0,
                salt: 50,
                pepper: 40,
                gray_jitter: 15,
                baseline_jitter: 2,
                spacing: 5.0,
                ..Variant::default()
            },
            113,
            // Re-measured after the noise-before-jitter fix (see
            // heavy-noise family): honest counts exact 159/200,
            // submitted 4; old 180/15 floors measured less noise
            // than the family name claims.
            150,
            0,
        ),
    ];

    for (name, variant, seed, exact_floor, submitted_floor) in families {
        let report = measure(name, variant, seed);
        assert_eq!(report.total, HELD_OUT_PER_FAMILY, "{name}");
        assert!(
            report.exact_match >= exact_floor,
            "{name}: exact {}/{} below floor {exact_floor}",
            report.exact_match,
            report.total,
        );
        assert!(
            report.submitted >= submitted_floor,
            "{name}: submitted {} below floor {submitted_floor}",
            report.submitted,
        );
        // Whatever the family, answers the confidence gate would
        // submit must be (almost) always right: a wrong submitted
        // answer spends the student's credential budget.
        if report.submitted > 0 {
            assert!(
                report.submitted_exact * 100 >= report.submitted * 99,
                "{name}: submitted {}/{} exact, below the 99% submitted bar",
                report.submitted_exact,
                report.submitted,
            );
        }
    }
}

/// Diagnostic (not a gate): per-cell score/margin distribution for
/// correct vs wrong classifications, to see whether confidence is
/// limited by raw agreement or by the ambiguity cap. Run with
/// `cargo test --test captcha_robustness -- --ignored --nocapture`.
#[test]
#[ignore = "diagnostic printout, not a gate"]
#[allow(
    clippy::print_stdout,
    reason = "diagnostic printout is the entire purpose of this ignored test"
)]
fn diagnostic_confidence_distribution() {
    let classifier = trained_classifier();
    println!("DIAG templates={}", classifier.template_count());
    let families: [(&str, Variant, u64); 6] = [
        (
            "scale_small_1.2",
            Variant {
                scale_lo: 1.2,
                scale_hi: 1.2,
                spacing: 2.0,
                ..Variant::default()
            },
            102,
        ),
        (
            "rotation_15deg",
            Variant {
                rotation_deg: 15.0,
                spacing: 6.0,
                ..Variant::default()
            },
            106,
        ),
        (
            "salt40_pepper40",
            Variant {
                salt: 40,
                pepper: 40,
                ..Variant::default()
            },
            107,
        ),
        (
            "bold_stroke",
            Variant {
                stroke: 1,
                spacing: 6.0,
                ..Variant::default()
            },
            111,
        ),
        (
            "combined",
            Variant {
                scale_lo: 1.5,
                scale_hi: 2.8,
                rotation_deg: 10.0,
                salt: 50,
                pepper: 40,
                gray_jitter: 15,
                baseline_jitter: 2,
                spacing: 5.0,
                ..Variant::default()
            },
            113,
        ),
        (
            "scale_mixed",
            Variant {
                scale_lo: 1.3,
                scale_hi: 3.2,
                spacing: 4.0,
                ..Variant::default()
            },
            104,
        ),
    ];
    for (name, variant, seed) in families {
        let mut rng = Lcg(seed);
        // Buckets: score <800, 800-849, 850-899, 900+ for correct/wrong;
        // margin <20 (ambiguity cap), 20-59, 60+ for correct/wrong.
        let mut correct_score = [0usize; 4];
        let mut wrong_score = [0usize; 4];
        let mut correct_margin = [0usize; 3];
        let mut wrong_margin = [0usize; 3];
        let mut unsegmented = 0usize;
        for answer in held_out_answers() {
            let image = render(&answer, &variant, &mut rng);
            let binary =
                preprocess(image.pixels(), image.width(), image.height()).expect("preprocess");
            let cells = extract_cells(&binary, image.width(), image.height());
            if cells.len() != 4 {
                unsegmented += 1;
                continue;
            }
            for (cell, expected) in cells.iter().zip(answer.chars()) {
                let classified = classifier.classify(cell).expect("classifies");
                let score = classified.confidence_milli;
                let margin = score.saturating_sub(classified.runner_up_milli.unwrap_or(0));
                let s_bucket = match score {
                    0..800 => 0,
                    800..850 => 1,
                    850..900 => 2,
                    _ => 3,
                };
                let m_bucket = match margin {
                    0..20 => 0,
                    20..60 => 1,
                    _ => 2,
                };
                if classified.label == expected {
                    correct_score[s_bucket] += 1;
                    correct_margin[m_bucket] += 1;
                } else {
                    wrong_score[s_bucket] += 1;
                    wrong_margin[m_bucket] += 1;
                }
            }
        }
        println!(
            "DIAG {name}: unsegmented={unsegmented} correct_score[<800,800s,850s,900+]={correct_score:?} wrong_score={wrong_score:?} correct_margin[<20,20-59,60+]={correct_margin:?} wrong_margin={wrong_margin:?}"
        );
    }
}
