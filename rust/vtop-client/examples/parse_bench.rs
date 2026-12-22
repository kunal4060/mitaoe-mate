//! Times each parser on the test fixtures (or on a directory of raw pages).
//!
//! ```sh
//! cargo run --release -p vtop-client --example parse_bench [dir-with-html]
//! ```

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the timings are the output; an unreadable fixture is reported on stderr"
)]

use std::path::PathBuf;
use std::time::Instant;

use vtop_client::parser::{
    attendance, biometric, exam_schedule, grade_history, grades, marks, timetable,
};

const ITERATIONS: u32 = 3000;

fn main() {
    let dir = std::env::args().nth(1).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vtop-proto/tests/fixtures"),
        PathBuf::from,
    );

    type Parse = fn(&str);
    const NOW: u64 = 1_700_000_000;
    let parsers: [(&str, Parse); 10] = [
        ("attendance", |html| {
            std::hint::black_box(attendance::parse_attendance(html, "S", NOW));
        }),
        ("full_attendance", |html| {
            std::hint::black_box(attendance::parse_full_attendance(html, "S", "C", "T", NOW));
        }),
        ("semesters", |html| {
            std::hint::black_box(timetable::parse_semid_timetable(html, NOW));
        }),
        ("timetable", |html| {
            std::hint::black_box(timetable::parse_timetable(html, "S", NOW));
        }),
        ("marks", |html| {
            std::hint::black_box(marks::parse_marks(html, "S", NOW));
        }),
        ("exam_schedule", |html| {
            std::hint::black_box(exam_schedule::parse_schedule(html, "S", NOW));
        }),
        ("grade_view", |html| {
            std::hint::black_box(grades::parse_grade_view(html, "S", NOW));
        }),
        ("grade_details", |html| {
            std::hint::black_box(grades::parse_grade_view_details(html, "S", "C", NOW));
        }),
        ("grade_history", |html| {
            std::hint::black_box(grade_history::parse_grade_history(html, NOW));
        }),
        ("biometric", |html| {
            std::hint::black_box(biometric::parse_biometric(html, "01/01/2026", NOW));
        }),
    ];

    println!("{:<16} {:>8} {:>12}", "page", "bytes", "us/parse");
    for (name, parse) in parsers {
        let html = match std::fs::read_to_string(dir.join(format!("{name}.html"))) {
            Ok(html) => html,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                println!("{name:<16} {:>8} {:>12}", "-", "missing");
                continue;
            }
            // An unreadable or non-UTF-8 fixture is not a missing one:
            // calling it missing hides a broken fixture set.
            Err(error) => {
                println!("{name:<16} {:>8} {:>12}", "-", "unreadable");
                eprintln!("{name}: {error}");
                continue;
            }
        };
        for _ in 0..10 {
            parse(&html);
        }
        let started = Instant::now();
        for _ in 0..ITERATIONS {
            parse(&html);
        }
        let micros = started.elapsed().as_secs_f64() * 1e6 / f64::from(ITERATIONS);
        println!("{name:<16} {:>8} {micros:>12.1}", html.len());
    }
}
