//! Group E audit regressions: each test pins one fixed finding.
//! All bodies are invented MOCK text in the documented line format.

use public_proto::alumni_jobs::{parse_alumni_jobs, parse_salary_band};
use public_proto::calendar::parse_calendar;
use public_proto::clubs::parse_clubs;
use public_proto::common::{
    is_safe_https_url, parse_flexible_date, parse_rupees_to_paise, parse_time_of_day,
    parse_time_range,
};
use public_proto::contacts::{ContactKind, SupportContact, parse_contacts};
use public_proto::error::PublicError;
use public_proto::exam_timetable::{ExamKind, apply_supersession, parse_exam_timetable};
use public_proto::fees::parse_fee_structure;
use public_proto::mess::parse_mess_menu;
use public_proto::study_links::parse_study_links;

const NOW: u64 = 1_767_225_600;

fn feed(headers: &str, rows: &str) -> String {
    format!("Source: Mock source [MOCK]\n{headers}\n{rows}\n")
}

#[test]
fn https_url_check_rejects_bad_ports_labels_and_backslashes() {
    assert!(is_safe_https_url("https://example.invalid/path"));
    assert!(is_safe_https_url("HTTPS://example.invalid:8443/path"));
    for bad in [
        "https://example.invalid:abc/path",
        "https://example.invalid:/path",
        "https://example.invalid:0/path",
        "https://example.invalid:99999/path",
        // Unescaped characters no well-formed URL carries; a quote
        // or angle bracket must not ride into a rendered href.
        "https://example.invalid/\"><script>",
        "https://example.invalid/a|b",
        "https://example.invalid/a^b",
        "https://example.invalid/a`b",
        "https://example.invalid/{x}",
        "https://999.999.999.999/",
        "https://123.456/",
        "https://example.invalid/%zz",
        "https://example.invalid/%2",
        "https://a..b.invalid/",
        "https://-bad.invalid/",
        "https://bad-.invalid/",
        "https://example.invalid\\@evil.invalid/",
        "https://user:pw@example.invalid/",
        "javascript:alert(1)",
        "//example.invalid/path",
    ] {
        assert!(!is_safe_https_url(bad), "{bad}");
    }
}

#[test]
fn https_url_check_rejects_payment_links() {
    // Payment is permanently out: a feed URL (source stamp, scholarships
    // link-out, study/club/job/contact link) is stored and opened later,
    // so a gateway/pay route must not persist as a "safe" link. Read-only
    // fee information and innocent pay-substring words stay safe.
    for bad in [
        "https://pay.razorpay.com/plink",
        "https://example.invalid/fees/payonline",
        "https://example.invalid/checkout/session",
        "https://example.invalid/login?next=/paynow",
        "https://example.invalid/app#/checkout",
        "https://example.invalid/%2570ayment",
    ] {
        assert!(!is_safe_https_url(bad), "{bad}");
    }
    for good in [
        "https://example.invalid/fees/details",
        "https://example.invalid/company/payroll-info.pdf",
        "https://example.invalid/notices/exam-form.pdf",
    ] {
        assert!(is_safe_https_url(good), "{good}");
    }
}

#[test]
fn source_url_header_is_validated() {
    let body = feed(
        "Source-Url: javascript:alert(1)\nPublished: 2099-07-01",
        "Mock event | holiday | 2099-08-15",
    );
    assert!(parse_calendar(&body, NOW).is_err());
}

#[test]
fn rupee_amounts_reject_broken_grouping_and_inner_spaces() {
    assert_eq!(parse_rupees_to_paise("₹2,12,737"), Some(21_273_700));
    assert_eq!(parse_rupees_to_paise("212,737"), Some(21_273_700));
    assert_eq!(parse_rupees_to_paise("1,,0,0"), None);
    assert_eq!(parse_rupees_to_paise("1 000"), None);
    assert_eq!(parse_rupees_to_paise("+500"), None);
}

#[test]
fn extra_columns_are_drift_not_silently_dropped() {
    let body = feed(
        "Published: 2099-07-01",
        "Mock event | holiday | 2099-08-15 | | | note | surprise-column",
    );
    assert!(parse_calendar(&body, NOW).is_err());
}

#[test]
fn calendar_covers_rejects_garbage_dates() {
    let body = feed(
        "Published: 2099-07-01",
        "Mock window | exam-window:MSE | 2099-09-21 | 2099-09-28",
    );
    let calendar = parse_calendar(&body, NOW).expect("parses");
    assert!(calendar.events[0].covers("2099-09-25"));
    assert!(!calendar.events[0].covers("2099-13-99"));
    assert!(calendar.upcoming("not-a-date").is_empty());
    // An exam window naming no exam is layout drift.
    let body = feed(
        "Published: 2099-07-01",
        "Mock window | exam-window: | 2099-09-21",
    );
    assert!(parse_calendar(&body, NOW).is_err());
}

#[test]
fn supersession_matches_academic_year_across_print_shapes() {
    // `2098-99` and `2098-2099` are the same academic year.
    let calendar_body = feed(
        "Published: 2098-07-01\nAcademic-Year: 2098-99",
        "MSE window | exam-window:MSE | 2098-09-21 | 2098-09-28",
    );
    let mut calendar = parse_calendar(&calendar_body, NOW).expect("calendar");
    let timetable_body = feed(
        "Published: 2098-09-01\nExam: MSE\nAcademic-Year: 2098-2099",
        "2098-10-05 | 10:00-12:00 | MOCK301",
    );
    let timetable = parse_exam_timetable(&timetable_body, NOW).expect("timetable");
    assert_eq!(apply_supersession(&mut calendar, &timetable), 1);
    assert!(calendar.events[0].superseded);
}

#[test]
fn supersession_matches_exam_labels_across_print_shapes() {
    // Calendar prints the long form, timetable the short form (and
    // the reverse, with PDF-extraction whitespace): a verbatim
    // compare left the provisional window standing in both cases.
    for (calendar_exam, timetable_exam) in [
        ("Mid Semester Examination", "MSE"),
        ("MSE", "Mid  Semester   Examination"),
        ("End-Semester Examination", "ESE"),
        ("Re-Exam", "re exam"),
    ] {
        let calendar_body = feed(
            "Published: 2099-07-01\nAcademic-Year: 2099-2100",
            &format!("Window | exam-window:{calendar_exam} | 2099-09-21 | 2099-09-28"),
        );
        let mut calendar = parse_calendar(&calendar_body, NOW).expect("calendar");
        let timetable_body = feed(
            &format!("Published: 2099-09-01\nExam: {timetable_exam}\nAcademic-Year: 2099-2100"),
            "2099-10-05 | 10:00-12:00 | MOCK301",
        );
        let timetable = parse_exam_timetable(&timetable_body, NOW).expect("timetable");
        assert_eq!(
            apply_supersession(&mut calendar, &timetable),
            1,
            "{calendar_exam} vs {timetable_exam}"
        );
        assert!(calendar.events[0].superseded);
    }
    assert_eq!(ExamKind::parse("Mid  Semester Examination"), ExamKind::Mse);
    assert_eq!(
        ExamKind::parse("Unit Test 1"),
        ExamKind::Other("Unit Test 1".to_string()),
        "unrecognised labels stay verbatim"
    );
}

#[test]
fn exam_shared_meridiem_ranges_read_the_unmarked_end_correctly() {
    // `1:00-3:00 PM` is 13:00-15:00, never 01:00-15:00;
    // `11:00 AM-1:00` crosses noon and must not be refused as
    // ending before it starts; `10:00-12:00 PM` starts in the
    // morning. A 24-hour end inherits nothing.
    let body = feed(
        "Published: 2099-09-01\nExam: MSE",
        "2099-10-05 | 1:00-3:00 PM | MOCK301\n\
         2099-10-06 | 11:00 AM-1:00 | MOCK302\n\
         2099-10-07 | 10:00-12:00 PM | MOCK303\n\
         2099-10-08 | 10:00 AM TO 1:00 PM | MOCK304\n\
         2099-10-09 | 10:00 AM-13:00 | MOCK305",
    );
    let timetable = parse_exam_timetable(&body, NOW).expect("timetable parses");
    let minutes: Vec<(Option<u16>, Option<u16>)> = timetable
        .slots
        .iter()
        .map(|slot| (slot.start_min, slot.end_min))
        .collect();
    assert_eq!(
        minutes,
        vec![
            (Some(780), Some(900)),
            (Some(660), Some(780)),
            (Some(600), Some(720)),
            (Some(600), Some(780)),
            (Some(600), Some(780)),
        ]
    );
}

#[test]
fn exam_timetable_refuses_duplicate_slots_and_garbage_academic_year() {
    let headers = "Published: 2099-09-01\nExam: MSE\nAcademic-Year: 2099-2100";
    // The same paper printed twice (case and time-shape noise
    // included) is extraction drift, not two papers.
    let body = feed(
        headers,
        "2099-10-05 | 10:00-12:00 | MOCK301 | Mock DS | Sem 5 | Block A\n\
         2099-10-05 | 10:00 AM-12:00 PM | mock301 | Mock DS | Sem 5 | Block A",
    );
    assert!(matches!(
        parse_exam_timetable(&body, NOW),
        Err(PublicError::Validation { .. })
    ));
    // The same course/time in a different venue is a split batch.
    let body = feed(
        headers,
        "2099-10-05 | 10:00-12:00 | MOCK301 | Mock DS | Sem 5 | Block A\n\
         2099-10-05 | 10:00-12:00 | MOCK301 | Mock DS | Sem 5 | Block B",
    );
    assert_eq!(
        parse_exam_timetable(&body, NOW)
            .expect("split batch")
            .slots
            .len(),
        2
    );
    // A year label with no start year can never pass the
    // supersession year guard honestly.
    for year in ["2099-99", "banana"] {
        let body = feed(
            &format!("Published: 2099-09-01\nExam: MSE\nAcademic-Year: {year}"),
            "2099-10-05 | 10:00-12:00 | MOCK301",
        );
        assert!(parse_exam_timetable(&body, NOW).is_err(), "{year}");
    }
}

#[test]
fn fee_structure_validates_scholarships_url_and_duplicate_components() {
    let headers = "Published: 2099-07-01\nTotal: ₹1,000\nScholarships-Url: javascript:alert(1)";
    let body = feed(
        headers,
        "component | Tuition | ₹1,000\ncategory | Mock | ₹500",
    );
    assert!(parse_fee_structure(&body, NOW).is_err());
    let headers = "Published: 2099-07-01\nTotal: ₹1,000";
    let body = feed(
        headers,
        "component | Tuition | ₹500\ncomponent | tuition | ₹500\ncategory | Mock | ₹500",
    );
    assert!(
        parse_fee_structure(&body, NOW).is_err(),
        "duplicate component"
    );
}

#[test]
fn fee_component_sum_overflow_is_validation_error_not_saturated_match() {
    // Bug #41-3: i64::MAX paise is ₹92233720368547758.07. Two
    // components of that amount truly sum to 2 * i64::MAX, but a
    // saturating sum clamps to i64::MAX and falsely "matched" a
    // printed total of i64::MAX, bypassing sum-vs-total validation.
    let max_amount = "₹92233720368547758.07";
    let body = feed(
        &format!("Published: 2099-07-01\nTotal: {max_amount}"),
        &format!(
            "component | Mock A | {max_amount}\n\
             component | Mock B | {max_amount}\n\
             category | Mock | {max_amount}"
        ),
    );
    assert!(
        matches!(
            parse_fee_structure(&body, NOW),
            Err(PublicError::Validation { ref detail, .. }) if detail.contains("overflow")
        ),
        "overflowing component sum must fail validation"
    );
}

#[test]
fn contacts_refuse_smuggled_schemes_and_bad_phones() {
    for url in [
        "java\tscript:alert(1)",
        "ftp://example.invalid/x",
        "mailto:a@b",
    ] {
        let body = feed(
            "Published: 2099-07-01",
            &format!("Mock Office | office | | | {url}"),
        );
        assert!(parse_contacts(&body, NOW).is_err(), "{url:?}");
    }
    let body = feed(
        "Published: 2099-07-01",
        "Mock Office | office | | not-a-phone |",
    );
    assert!(parse_contacts(&body, NOW).is_err());
    let body = feed(
        "Published: 2099-07-01",
        "Mock Office | office | mock@example.invalid | +91 00000 00000 | https://example.invalid",
    );
    assert!(parse_contacts(&body, NOW).is_ok());
}

#[test]
fn clubs_refuse_unsafe_urls_and_garbage_dormant_years() {
    let body = feed(
        "Published: 2099-07-01",
        "Mock Club | tech | active | javascript:alert(1)",
    );
    assert!(parse_clubs(&body, NOW).is_err());
    let body = feed(
        "Published: 2099-07-01",
        "Mock Club | tech | dormant-since:banana |",
    );
    assert!(parse_clubs(&body, NOW).is_err());
}

#[test]
fn alumni_jobs_refuse_unsafe_urls_and_reversed_bands_stay_unparsed() {
    let body = feed(
        "Published: 2099-07-01",
        "Mock Role | Mock Co | | 6-9 LPA | | javascript:alert(1)",
    );
    assert!(parse_alumni_jobs(&body, NOW).is_err());
    let reversed = parse_salary_band("9-6 LPA");
    assert_eq!(reversed.min_paise_per_annum, None);
    assert_eq!(reversed.max_paise_per_annum, None);
    let words = parse_salary_band("6 to 9 LPA");
    assert_eq!(words.min_paise_per_annum, Some(60_000_000));
    assert_eq!(words.max_paise_per_annum, Some(90_000_000));
}

#[test]
fn salary_decimal_comma_is_a_fraction_not_grouping() {
    // `6,5 LPA` is 6.5 LPA (₹6,50,000/yr), never 65 LPA: a lone comma
    // with a 1–2 digit tail cannot be Indian/western grouping.
    let band = parse_salary_band("6,5 LPA");
    assert_eq!(band.verbatim, "6,5 LPA");
    assert_eq!(band.min_paise_per_annum, Some(65_000_000));
    assert_eq!(band.max_paise_per_annum, Some(65_000_000));
    let range = parse_salary_band("₹6,5-9,75 LPA");
    assert_eq!(range.min_paise_per_annum, Some(65_000_000));
    assert_eq!(range.max_paise_per_annum, Some(97_500_000));
    // Monthly lakh figures annualise the same way: 0,5 × 12 = 6 LPA.
    let monthly = parse_salary_band("0,5 lakh per month");
    assert_eq!(monthly.min_paise_per_annum, Some(60_000_000));
    // Real grouping is untouched, in LPA and plain-rupee bands alike.
    assert_eq!(
        parse_salary_band("₹6,50,000 per annum").min_paise_per_annum,
        Some(65_000_000)
    );
    assert_eq!(
        parse_salary_band("₹50,000 per month").min_paise_per_annum,
        Some(60_000_000)
    );
    // Malformed comma shapes stay verbatim with no guessed bound.
    for bad in [
        "6,5,0 LPA",
        "6,5000 LPA",
        "6,5.5 LPA",
        "6.5,5 LPA",
        ",5 LPA",
        "6, LPA",
    ] {
        let band = parse_salary_band(bad);
        assert_eq!(band.verbatim, bad);
        assert_eq!(band.min_paise_per_annum, None, "{bad}");
        assert_eq!(band.max_paise_per_annum, None, "{bad}");
    }
    // Plain rupee amounts keep commas as grouping only: a fractional
    // comma is rejected, including one hiding after a decimal point.
    assert_eq!(parse_rupees_to_paise("6,5"), None);
    assert_eq!(parse_rupees_to_paise("100.5,5"), None);
    assert_eq!(parse_rupees_to_paise("₹6,50,000"), Some(65_000_000));
    assert_eq!(parse_rupees_to_paise("1,000.50"), Some(100_050));
}

#[test]
fn salary_currency_marker_is_prefix_only_and_lpa_is_not_monthly() {
    // Stripping "rs"/"₹" wherever they appear joined the digits
    // around them: "6rs5 LPA" parsed as 65 LPA. The marker is a
    // prefix only (as in `parse_rupees_to_paise`), so a marker
    // between digits, repeated, or trailing stays unparsed.
    for bad in [
        "6rs5 LPA",
        "6₹5 LPA",
        "6rs.5 LPA",
        "6 rs 5 LPA",
        "rs6rs5 LPA",
        "₹6₹5 LPA",
        "6-9rs LPA",
    ] {
        let band = parse_salary_band(bad);
        assert_eq!(band.verbatim, bad);
        assert_eq!(band.min_paise_per_annum, None, "{bad}");
        assert_eq!(band.max_paise_per_annum, None, "{bad}");
    }
    // A single leading marker still parses, on either range end.
    for (printed, min, max) in [
        ("₹6.5 LPA", 65_000_000, 65_000_000),
        ("Rs. 6.5 LPA", 65_000_000, 65_000_000),
        ("Rs6-9 LPA", 60_000_000, 90_000_000),
        ("₹6-₹9 LPA", 60_000_000, 90_000_000),
        ("Rs 6 - Rs 9 LPA", 60_000_000, 90_000_000),
    ] {
        let band = parse_salary_band(printed);
        assert_eq!(band.min_paise_per_annum, Some(min), "{printed}");
        assert_eq!(band.max_paise_per_annum, Some(max), "{printed}");
    }
    // LPA already means lakhs per annum: a monthly marker alongside
    // it is contradictory and stays unparsed, never annualised ×12.
    for bad in [
        "6 LPA per month",
        "6-9 LPA monthly",
        "6 LPA/month",
        "6 LPA pm",
        "6 LPA p.m.",
    ] {
        let band = parse_salary_band(bad);
        assert_eq!(band.verbatim, bad);
        assert_eq!(band.min_paise_per_annum, None, "{bad}");
        assert_eq!(band.max_paise_per_annum, None, "{bad}");
    }
    // The consistent neighbours are untouched: a plain lakh figure
    // per month annualises, and "per annum" after LPA is redundant
    // but not contradictory.
    assert_eq!(
        parse_salary_band("0.5 lakh per month").min_paise_per_annum,
        Some(60_000_000)
    );
    assert_eq!(
        parse_salary_band("6 LPA per annum").min_paise_per_annum,
        Some(60_000_000)
    );
}

#[test]
fn salary_mixed_unit_ranges_read_each_ends_own_markers() {
    // Unit and period used to be read off the whole band and applied
    // to both ends: `6 LPA - 900000` got a 900000-lakh maximum, and
    // the annual end of `50000 per month - 900000 per annum` was
    // annualised x12 a second time. Each end now keeps its own
    // markers; an unmarked second end is plain rupees per annum.
    for (printed, min, max) in [
        ("6 LPA - 900000", 60_000_000, 90_000_000),
        ("6 LPA - 900000 per annum", 60_000_000, 90_000_000),
        ("50000 per month - 900000 per annum", 60_000_000, 90_000_000),
        ("50000 per month - 900000", 60_000_000, 90_000_000),
        ("50000 pm - 900000 pa", 60_000_000, 90_000_000),
        ("50000 p.m. - 900000 p.a.", 60_000_000, 90_000_000),
        ("50000 monthly - 900000 per annum", 60_000_000, 90_000_000),
        // LPA on one end and monthly on the other is no contradiction
        // once markers are per end (the whole-band read refused it).
        ("50000 per month - 9 LPA", 60_000_000, 90_000_000),
        ("6 LPA - 75000 per month", 60_000_000, 90_000_000),
        (
            "0.5 lakh per month - 900000 per annum",
            60_000_000,
            90_000_000,
        ),
        ("6 lakh - 75000 per month", 60_000_000, 90_000_000),
        // A period-marked first end is plain rupees in that period:
        // the trailing LPA must not reach back over it.
        ("600000 per annum - 9 LPA", 60_000_000, 90_000_000),
        // A trailing marker still scopes a bare first end, and a
        // trailing period scopes a lakh first end when the second
        // end is lakh too.
        ("6-9 LPA", 60_000_000, 90_000_000),
        ("50000-75000 per month", 60_000_000, 90_000_000),
        ("6-9 lakh per month", 720_000_000, 1_080_000_000),
        ("6 lakh - 9 lakh per month", 720_000_000, 1_080_000_000),
    ] {
        let band = parse_salary_band(printed);
        assert_eq!(band.verbatim, printed);
        assert_eq!(band.min_paise_per_annum, Some(min), "{printed}");
        assert_eq!(band.max_paise_per_annum, Some(max), "{printed}");
    }
    // Conflicting markers within one end, and ranges that only read
    // reversed once each end keeps its own markers, stay verbatim
    // with no guessed bound. A leading marker never scopes forward,
    // so `6 LPA - 9` is 6 LPA to 9 rupees: reversed, unparsed.
    for bad in [
        "6 LPA per month - 900000 per annum",
        "50000 per month per annum - 900000",
        "50000 per month - 900000 per annum per month",
        "900000 per annum - 50000 per month",
        "9 LPA - 50000 per month",
        "6 LPA - 9",
        "50000 per month - 75000",
    ] {
        let band = parse_salary_band(bad);
        assert_eq!(band.verbatim, bad);
        assert_eq!(band.min_paise_per_annum, None, "{bad}");
        assert_eq!(band.max_paise_per_annum, None, "{bad}");
    }
}

#[test]
fn mess_menu_refuses_unknown_weekdays_and_empty_days() {
    let headers = "Published: 2099-07-01\nAcademic-Year: 2099-2100";
    let body = feed(headers, "Funday | Mock breakfast | Mock lunch");
    assert!(parse_mess_menu(&body, NOW).is_err());
    let body = feed(headers, "Monday | | | |");
    assert!(parse_mess_menu(&body, NOW).is_err());
}

#[test]
fn study_links_refuse_duplicates_and_signed_counts() {
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ | pyq | https://example.invalid/pyq | +5 | Mock credit",
    );
    assert!(parse_study_links(&body, NOW).is_err());
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ | pyq | https://example.invalid/pyq | 5 | Mock credit\n\
         Mock PYQ | pyq | https://example.invalid/pyq2 | 5 | Mock credit",
    );
    assert!(parse_study_links(&body, NOW).is_err());
}

#[test]
fn printed_times_keep_their_printed_shape() {
    // A bare integer parse accepted all of these as real times.
    for bad in ["+10:00", "010:00", "10:005", "10:5", "10:+5"] {
        assert_eq!(parse_time_of_day(bad), None, "{bad}");
    }
    assert_eq!(parse_time_of_day("1:00 PM"), Some(780));
    assert_eq!(parse_time_of_day("10:00"), Some(600));
    // `TO` in any case, and both ends or neither.
    assert_eq!(
        parse_time_range("10:00 AM TO 12:00 PM"),
        (Some(600), Some(720))
    );
    assert_eq!(parse_time_range("10:00-banana"), (None, None));
    assert_eq!(parse_time_range("banana-12:00"), (None, None));
}

#[test]
fn bom_does_not_unstamp_a_feed_and_bidi_source_is_refused() {
    let body = format!(
        "\u{feff}{}",
        feed("Published: 2099-07-01", "Mock | holiday | 2099-08-15")
    );
    assert!(parse_calendar(&body, NOW).is_ok());
    // Bidi-override in the provenance stamp can visually reorder it.
    let body = "Source: Mock \u{202e}ecruos\nPublished: 2099-07-01\n\
                Mock | holiday | 2099-08-15\n";
    assert!(parse_calendar(body, NOW).is_err());
}

#[test]
fn calendar_refuses_garbage_academic_year_and_corrupt_upcoming() {
    for year in ["banana", "2099-99"] {
        let body = feed(
            &format!("Published: 2099-07-01\nAcademic-Year: {year}"),
            "Mock | holiday | 2099-08-15",
        );
        assert!(parse_calendar(&body, NOW).is_err(), "{year}");
    }
    let body = feed("Published: 2099-07-01", "Mock | holiday | 2099-08-15");
    let mut calendar = parse_calendar(&body, NOW).expect("parses");
    // A corrupt cached date must not sort as perpetually upcoming.
    calendar.events[0].start = "9999-99-99".to_string();
    calendar.events[0].end = None;
    assert!(calendar.upcoming("2099-01-01").is_empty());
}

#[test]
fn exam_duplicate_scan_sees_interleaved_unparseable_labels() {
    // `Slot 1` / `Slot 2` / `slot 1`, all else equal: the exact
    // repeat was never adjacent to its twin under the old sort key,
    // so the duplicate scan missed it.
    let body = feed(
        "Published: 2099-09-01\nExam: MSE",
        "2099-10-05 | Slot 1 | MOCK301 | Mock DS | Sem 5 | Block A\n\
         2099-10-05 | Slot 2 | MOCK301 | Mock DS | Sem 5 | Block A\n\
         2099-10-05 | slot 1 | mock301 | Mock DS | Sem 5 | Block A",
    );
    assert!(matches!(
        parse_exam_timetable(&body, NOW),
        Err(PublicError::Validation { .. })
    ));
    // An empty exam label names no exam and matches nothing.
    assert!(!ExamKind::Other(String::new()).matches_calendar_exam(""));
    assert!(!ExamKind::Other("  ".to_string()).matches_calendar_exam("  "));
}

#[test]
fn study_link_counts_require_real_grouping() {
    for count in ["1,2,3", "12,34"] {
        let body = feed(
            "Published: 2099-07-01",
            &format!("Mock PYQ | pyq | https://example.invalid/pyq | {count} | Mock credit"),
        );
        assert!(parse_study_links(&body, NOW).is_err(), "{count}");
    }
    // Indian grouping is a real printed count.
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ | pyq | https://example.invalid/pyq | 5,79,500 | Mock credit",
    );
    let links = parse_study_links(&body, NOW).expect("parses");
    assert_eq!(links.links[0].item_count, Some(579_500));
}

#[test]
fn contact_link_warnings_apply_the_parser_allowlist() {
    // Hand-built/deserialised contacts never passed the parser, so
    // warnings must not bless what the parser would refuse.
    let contact = |url: &str| SupportContact {
        name: "Mock Office".to_string(),
        kind: ContactKind::CollegeOffice,
        email: None,
        phone: None,
        url: Some(url.to_string()),
        note: None,
    };
    for url in [
        "http://user:pw@example.invalid/",
        "mailto:mock@example.invalid?subject=hi",
        "javascript:alert(1)",
    ] {
        let warnings = contact(url).link_warnings();
        assert!(
            warnings.iter().any(|w| w.contains("do not open")),
            "{url}: {warnings:?}"
        );
    }
    // The documented insecure-OPAC shape keeps its milder warning,
    // and a plain mailto stays warning-free.
    let warnings = contact("http://example.invalid/opac").link_warnings();
    assert!(warnings.iter().any(|w| w.contains("never embed")));
    assert!(
        contact("mailto:mock@example.invalid")
            .link_warnings()
            .is_empty()
    );
}

#[test]
fn oversized_feed_is_refused() {
    let mut body = feed("Published: 2099-07-01", "Mock | holiday | 2099-08-15");
    body.push_str(&"x".repeat(5 * 1024 * 1024));
    assert!(parse_calendar(&body, NOW).is_err());
}

#[test]
fn exam_half_parsed_range_is_both_ends_or_neither() {
    // The exam parser returned the readable half of `10:00-banana`
    // as a real start time; `parse_time_range` already refuses that
    // shape. U+2212 minus and NBSP around `to` are extraction
    // shapes of the same separators and do parse.
    let body = feed(
        "Published: 2099-09-01\nExam: MSE",
        "2099-10-05 | 10:00-banana | MOCK301\n\
         2099-10-06 | banana-12:00 | MOCK302\n\
         2099-10-07 | 10:00\u{2212}12:00 | MOCK303\n\
         2099-10-08 | 10:00\u{a0}to\u{a0}12:00 | MOCK304",
    );
    let timetable = parse_exam_timetable(&body, NOW).expect("timetable parses");
    let minutes: Vec<(Option<u16>, Option<u16>)> = timetable
        .slots
        .iter()
        .map(|slot| (slot.start_min, slot.end_min))
        .collect();
    assert_eq!(
        minutes,
        vec![
            (None, None),
            (None, None),
            (Some(600), Some(720)),
            (Some(600), Some(720)),
        ]
    );
    assert_eq!(
        parse_time_range("10:00\u{2212}12:00"),
        (Some(600), Some(720))
    );
    assert_eq!(parse_time_range("10:00\tto\t12:00"), (Some(600), Some(720)));
}

#[test]
fn supersession_skips_backwards_window_and_reads_long_form_kind() {
    // A bare long-form calendar kind is the MSE window, not an
    // `Other` event no timetable can supersede.
    let calendar_body = feed(
        "Published: 2099-07-01\nAcademic-Year: 2099-2100",
        "MSE Window | Mid Semester Examination | 2099-09-21 | 2099-09-28",
    );
    let mut calendar = parse_calendar(&calendar_body, NOW).expect("calendar");
    assert_eq!(calendar.pending_exam_windows().len(), 1);
    let timetable_body = feed(
        "Published: 2099-09-01\nExam: MSE\nAcademic-Year: 2099-2100",
        "2099-10-05 | 10:00-12:00 | MOCK301",
    );
    let timetable = parse_exam_timetable(&timetable_body, NOW).expect("timetable");
    assert_eq!(apply_supersession(&mut calendar, &timetable), 1);
    assert!(calendar.events[0].superseded);

    // A corrupt cached window whose end precedes its start has no
    // real range: gap arithmetic alone still found it within reach
    // of the timetable and hid it.
    let mut calendar = parse_calendar(&calendar_body, NOW).expect("calendar");
    calendar.events[0].end = Some("2099-09-01".to_string());
    assert_eq!(apply_supersession(&mut calendar, &timetable), 0);
    assert!(!calendar.events[0].superseded);
}

#[test]
fn trailing_decimal_point_and_bidi_url_are_refused() {
    // `500.` / `5. LPA` passed as clean amounts while `50.` was
    // already refused as a malformed percent.
    assert_eq!(parse_rupees_to_paise("500."), None);
    assert_eq!(parse_rupees_to_paise("500.0"), Some(50_000));
    assert_eq!(parse_salary_band("5. LPA").min_paise_per_annum, None);
    assert_eq!(
        parse_salary_band("5.0 LPA").min_paise_per_annum,
        Some(50_000_000)
    );
    // Bidi/format characters in a URL path can visually reorder the
    // displayed destination; in the source stamp the isolate
    // characters were missing from the refused set.
    assert!(!is_safe_https_url(
        "https://example.invalid/\u{202e}gpj.exe"
    ));
    assert!(!is_safe_https_url(
        "https://example.invalid/\u{2066}path\u{2069}"
    ));
    let body = "Source: Mock \u{2066}source\u{2069}\nPublished: 2099-07-01\n\
                Mock | holiday | 2099-08-15\n";
    assert!(parse_calendar(body, NOW).is_err());
}

#[test]
fn exact_duplicate_rows_are_refused_in_calendar_contacts_and_jobs() {
    // Calendar/contacts/alumni were the three parsers with no
    // duplicate check: an extraction repeat rendered twice (and a
    // duplicated exam window stayed pending after supersession).
    let body = feed(
        "Published: 2099-07-01",
        "Mock Holiday | holiday | 2099-08-15\n\
         mock holiday | holiday | 2099-08-15",
    );
    assert!(parse_calendar(&body, NOW).is_err(), "duplicate event");
    let body = feed(
        "Published: 2099-07-01",
        "Mock Holiday | holiday | 2099-08-15\n\
         Mock Holiday | holiday | 2099-08-16",
    );
    assert!(parse_calendar(&body, NOW).is_ok(), "different dates stay");

    let body = feed(
        "Published: 2099-07-01",
        "Mock Office | office | office@example.invalid\n\
         Mock Office | office | office@example.invalid",
    );
    assert!(parse_contacts(&body, NOW).is_err(), "duplicate contact");

    let body = feed(
        "Published: 2099-07-01",
        "Mock Role | Mock Co | Pune | 6-9 LPA | 2099-08-28 |\n\
         Mock Role | Mock Co | Pune | 6-9 LPA | 2099-08-28 |",
    );
    assert!(parse_alumni_jobs(&body, NOW).is_err(), "duplicate job");
    let body = feed(
        "Published: 2099-07-01",
        "Mock Role | Mock Co | Pune | 6-9 LPA | 2099-08-28 |\n\
         Mock Role | Mock Co | Remote | 6-9 LPA | 2099-08-28 |",
    );
    assert!(
        parse_alumni_jobs(&body, NOW).is_ok(),
        "different location stays"
    );
}

#[test]
fn phone_shape_rejects_misplaced_plus_and_unbalanced_parens() {
    for phone in ["91+0000000000", "---1234567---", "(91 0000000000"] {
        let body = feed(
            "Published: 2099-07-01",
            &format!("Mock Office | office | | {phone} |"),
        );
        assert!(parse_contacts(&body, NOW).is_err(), "{phone}");
    }
    let body = feed(
        "Published: 2099-07-01",
        "Mock Office | office | | +91 (000) 000-0000 |",
    );
    assert!(parse_contacts(&body, NOW).is_ok(), "printed shape parses");
}

#[test]
fn study_link_duplicate_url_is_canonicalised_by_scheme_and_host() {
    // Scheme/host case and the default https port do not make a
    // second link; an exact-text set let the same deep-link through
    // twice under different titles.
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ A | pyq | HTTPS://EXAMPLE.invalid:443/pyq | 5 | Mock credit\n\
         Mock PYQ B | pyq | https://example.invalid/pyq | 5 | Mock credit",
    );
    assert!(parse_study_links(&body, NOW).is_err(), "same link twice");
    // The path is case-sensitive: `/PYQ` is a different link.
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ A | pyq | https://example.invalid/PYQ | 5 | Mock credit\n\
         Mock PYQ B | pyq | https://example.invalid/pyq | 5 | Mock credit",
    );
    assert!(parse_study_links(&body, NOW).is_ok(), "path case differs");
}

#[test]
fn exam_duplicate_scan_sees_split_batch_interleaved_repeat() {
    // Round 4 shard 56: the duplicate scan compared adjacent
    // slots after a sort whose key carries the verbatim time
    // label, so a split-batch slot (same paper, other venue)
    // whose label sorted between two print shapes of one paper
    // kept the exact repeat from ever sitting next to its twin.
    // All three labels parse to 10:00-12:00; sorted by label they
    // run `10:00 AM - …` (Block A), `10:00-12:00` (Block B),
    // `10:00AM-…` (Block A again).
    let body = feed(
        "Published: 2099-09-01\nExam: MSE",
        "2099-10-05 | 10:00 AM - 12:00 PM | MOCK301 | Mock DS | Sem 5 | Block A\n\
         2099-10-05 | 10:00-12:00 | MOCK301 | Mock DS | Sem 5 | Block B\n\
         2099-10-05 | 10:00AM-12:00PM | mock301 | Mock DS | Sem 5 | Block A",
    );
    assert!(matches!(
        parse_exam_timetable(&body, NOW),
        Err(PublicError::Validation { .. })
    ));
    // The split batch alone (two venues, no repeat) still parses.
    let body = feed(
        "Published: 2099-09-01\nExam: MSE",
        "2099-10-05 | 10:00 AM - 12:00 PM | MOCK301 | Mock DS | Sem 5 | Block A\n\
         2099-10-05 | 10:00-12:00 | MOCK301 | Mock DS | Sem 5 | Block B",
    );
    assert_eq!(
        parse_exam_timetable(&body, NOW)
            .expect("split batch")
            .slots
            .len(),
        2
    );
}

#[test]
fn https_url_check_rejects_pay_compound_segments() {
    // Round 4 shard 56: Kotlin's payment guard refuses any
    // segment ending in "pay" (`amazonpay`, `autopay`); this
    // crate's mirror missed that rule, so a pay-brand route
    // persisted as a "safe" stored link. Payment stays out.
    for bad in [
        "https://example.invalid/amazonpay",
        "https://example.invalid/fees/autopay",
        "https://jiopay.example.invalid/",
        "https://example.invalid/login?next=/amazonpay",
        "https://example.invalid/app#/autopay",
    ] {
        assert!(!is_safe_https_url(bad), "{bad}");
    }
    for good in [
        "https://example.invalid/company/payroll-info.pdf",
        "https://example.invalid/display/results",
        "https://example.invalid/company/profile",
    ] {
        assert!(is_safe_https_url(good), "{good}");
    }
}

#[test]
fn https_url_check_rejects_loopback_and_whatwg_ip_shapes() {
    // Round 4 shard 56: octal/hex IPv4 spellings and wildcard-DNS
    // embeddings read as ordinary hostname labels but resolve to
    // loopback in a browser; `localhost` likewise. A public
    // feed's stored link must not point at the student's device.
    for bad in [
        "https://127.0.0.1/",
        "https://0177.0.0.1/",
        "https://0x7f.0.0.1/",
        "https://0x7f000001/",
        "https://localhost/",
        "https://foo.localhost/",
        "https://169.254.1.1/",
        "https://0.0.0.0/",
        "https://127.0.0.1.nip.io/",
        "https://127-0-0-1.sslip.io/",
        "https://example.invalid.123/",
        "https://999.999.999.999/",
    ] {
        assert!(!is_safe_https_url(bad), "{bad}");
    }
    for good in [
        "https://example.invalid/notices/2026-10-05",
        "https://example.invalid/path",
    ] {
        assert!(is_safe_https_url(good), "{good}");
    }
}

#[test]
fn printed_dates_keep_their_printed_shape() {
    // Round 4 shard 56: a bare integer parse accepted signed and
    // over-wide fields (`+5 Oct 2026`, `02026-10-05`) as real
    // dates — the same malformed-print class the time and count
    // parsers already refuse.
    for bad in [
        "+5 Oct 2026",
        "5 Oct +2026",
        "005 Oct 2026",
        "5 Oct 02026",
        "02026-10-05",
        "2026-010-05",
        "05-10-02026",
    ] {
        assert_eq!(parse_flexible_date(bad), None, "{bad}");
    }
    assert_eq!(
        parse_flexible_date("5 Oct 2026").as_deref(),
        Some("2026-10-05")
    );
    assert_eq!(
        parse_flexible_date("5/10/2026").as_deref(),
        Some("2026-10-05")
    );
    assert_eq!(
        parse_flexible_date("2026-10-5").as_deref(),
        Some("2026-10-05")
    );
}

#[test]
fn calendar_duplicate_sees_single_day_end_spellings() {
    // Round 4 shard 56: one single-day event printed with no end
    // and again with `end == start` is the same event; the
    // exact-text duplicate key let both copies render (and a
    // duplicated exam window would stay pending after
    // supersession replaced the other copy).
    let body = feed(
        "Published: 2099-07-01",
        "Mock Holiday | holiday | 2099-08-15\n\
         Mock Holiday | holiday | 2099-08-15 | 2099-08-15",
    );
    assert!(parse_calendar(&body, NOW).is_err(), "same event twice");
    let body = feed(
        "Published: 2099-07-01",
        "Mock Holiday | holiday | 2099-08-15\n\
         Mock Holiday | holiday | 2099-08-15 | 2099-08-16",
    );
    assert!(parse_calendar(&body, NOW).is_ok(), "real range stays");
}

#[test]
fn contact_email_refuses_percent_smuggling_and_overlong_parts() {
    // Round 4 shard 56: `%` in the local part is how a
    // percent-encoded `@`/`?` smuggles a second destination or a
    // mail header past a decoding client; over-long parts are
    // not a reachable channel either.
    for email in [
        "a%40b@example.invalid",
        "a%3fsubject=hi@example.invalid",
        "mock@example.123",
    ] {
        let body = feed(
            "Published: 2099-07-01",
            &format!("Mock Office | office | {email}"),
        );
        assert!(parse_contacts(&body, NOW).is_err(), "{email}");
    }
    let long_local = format!("{}@example.invalid", "a".repeat(65));
    let body = feed(
        "Published: 2099-07-01",
        &format!("Mock Office | office | {long_local}"),
    );
    assert!(parse_contacts(&body, NOW).is_err(), "over-long local part");
    let body = feed(
        "Published: 2099-07-01",
        "Mock Office | office | mock.desk+1@example.invalid",
    );
    assert!(parse_contacts(&body, NOW).is_ok(), "plain address parses");
}

#[test]
fn feed_cells_refuse_bidi_and_control_characters() {
    // Round 4 shard 56: the source label and URLs refused
    // bidi/control characters, but every other rendered field
    // (event/club/job names, credit notes) carried them through
    // to the screen, where an override can visually reorder or
    // hide part of the text.
    let body = feed(
        "Published: 2099-07-01",
        "Mock \u{202e}ecruos | holiday | 2099-08-15",
    );
    assert!(
        parse_calendar(&body, NOW).is_err(),
        "bidi override in title"
    );
    let body = feed(
        "Published: 2099-07-01",
        "Mock \u{2066}title\u{2069} | holiday | 2099-08-15",
    );
    assert!(parse_calendar(&body, NOW).is_err(), "bidi isolate in title");
    let body = feed(
        "Published: 2099-07-01",
        "Mock \u{7}title | holiday | 2099-08-15",
    );
    assert!(parse_calendar(&body, NOW).is_err(), "control in title");
    // The joiners real text needs stay: ZWJ in a title parses.
    let body = feed(
        "Published: 2099-07-01",
        "Mock \u{915}\u{94d}\u{200d}\u{937} | holiday | 2099-08-15",
    );
    assert!(parse_calendar(&body, NOW).is_ok(), "ZWJ text parses");
}

#[test]
fn study_link_duplicate_url_sees_zero_padded_default_port() {
    // Round 4 shard 56: `:0443` is the same default https port
    // as `:443`; an exact-suffix strip let one link through
    // twice under its zero-padded spelling.
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ A | pyq | https://example.invalid:0443/pyq | 5 | Mock credit\n\
         Mock PYQ B | pyq | https://example.invalid/pyq | 5 | Mock credit",
    );
    assert!(parse_study_links(&body, NOW).is_err(), "same link twice");
}

#[test]
fn study_link_duplicate_title_and_url_print_shapes() {
    // Round 2 shard 60: the title key was ASCII-lowercase only, so
    // extraction double-spacing / a non-ASCII case pair listed one
    // link twice; the URL key folded scheme/host/port but not the
    // spellings a browser folds (empty path, dot segments, escaped
    // unreserved characters).
    for rows in [
        "Mock  PYQ | pyq | https://example.invalid/a | 5 | Mock credit\n\
         Mock PYQ | pyq | https://example.invalid/b | 5 | Mock credit",
        "CAFÉ PYQ | pyq | https://example.invalid/a | 5 | Mock credit\n\
         café pyq | pyq | https://example.invalid/b | 5 | Mock credit",
        "Mock A | pyq | https://example.invalid | 5 | Mock credit\n\
         Mock B | pyq | https://example.invalid/ | 5 | Mock credit",
        "Mock A | pyq | https://example.invalid/x/../pyq | 5 | Mock credit\n\
         Mock B | pyq | https://example.invalid/pyq | 5 | Mock credit",
        "Mock A | pyq | https://example.invalid/%70yq | 5 | Mock credit\n\
         Mock B | pyq | https://example.invalid/pyq | 5 | Mock credit",
    ] {
        let body = feed("Published: 2099-07-01", rows);
        assert!(parse_study_links(&body, NOW).is_err(), "{rows}");
    }
    // Kind print shapes still name the known kinds.
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ | Previous Year Questions | https://example.invalid/pyq | 6000 | Mock credit\n\
         Mock CP | cp_reminder | https://example.invalid/cp |  | Mock credit",
    );
    let links = parse_study_links(&body, NOW).expect("parses");
    assert!(links.pyq_count_warning().is_some(), "PYQ kind recognised");
    assert_eq!(
        links
            .by_kind(&public_proto::study_links::StudyLinkKind::CpReminders)
            .len(),
        1
    );
}

#[test]
fn cached_study_links_and_mess_menu_recheck_parser_guards() {
    // Round 2 shard 60: only `deep_link_only` was re-checked on
    // load, so a cache JSON with a script URL, no credit, a
    // duplicated link, an undated menu or a duplicated/unknown/
    // meal-less day loaded as if the parser had blessed it.
    let link = |title: &str, url: &str, credit: &str| {
        format!(
            r#"{{"title":"{title}","kind":"Pyq","url":"{url}","item_count":5,"credit_note":"{credit}","deep_link_only":true}}"#
        )
    };
    let feed_json = |links: String| {
        format!(
            r#"{{"source":{{"source_label":"Mock","source_url":null,"published_on":"2099-07-01","fetched_at_unix":1}},"links":[{links}],"fetched_at_unix":1}}"#
        )
    };
    for bad in [
        feed_json(link("Mock", "javascript:alert(1)", "Mock credit")),
        feed_json(link("Mock", "https://example.invalid/pyq", "  ")),
        feed_json(format!(
            "{},{}",
            link("Mock A", "https://example.invalid/pyq", "Mock credit"),
            link("Mock B", "https://example.invalid/%70yq", "Mock credit")
        )),
        feed_json(String::new()),
    ] {
        assert!(
            serde_json::from_str::<public_proto::study_links::StudyLinks>(&bad).is_err(),
            "{bad}"
        );
    }
    let good = feed_json(link("Mock", "https://example.invalid/pyq", "Mock credit"));
    assert!(serde_json::from_str::<public_proto::study_links::StudyLinks>(&good).is_ok());

    let day = |weekday: &str, breakfast: &str| {
        format!(
            r#"{{"weekday":{weekday},"breakfast":{breakfast},"lunch":null,"snacks":null,"dinner":null}}"#
        )
    };
    let menu_json = |year: &str, days: String| {
        format!(
            r#"{{"academic_year":"{year}","source":{{"source_label":"Mock","source_url":null,"published_on":"2099-07-01","fetched_at_unix":1}},"days":[{days}],"fetched_at_unix":1}}"#
        )
    };
    for bad in [
        menu_json("banana", day(r#""Mon""#, r#""Mock Poha""#)),
        menu_json(
            "2099-2100",
            format!(
                "{},{}",
                day(r#""Mon""#, r#""Mock Poha""#),
                day(r#""Mon""#, r#""Mock Upma""#)
            ),
        ),
        menu_json("2099-2100", day(r#"{"Other":"Funday"}"#, r#""Mock Poha""#)),
        menu_json("2099-2100", day(r#""Mon""#, r#""  ""#)),
        menu_json("2099-2100", String::new()),
    ] {
        assert!(
            serde_json::from_str::<public_proto::mess::MessMenu>(&bad).is_err(),
            "{bad}"
        );
    }
    let good = menu_json("2099-2100", day(r#""Mon""#, r#""Mock Poha""#));
    let menu: public_proto::mess::MessMenu =
        serde_json::from_str(&good).expect("valid cached menu loads");
    assert!(!menu.is_complete_week(), "one day is a partial week");
}

#[test]
fn study_links_refuse_session_bearing_urls_and_cache_stamp_bypass() {
    // Round 3 shard 60: a deep-link is persisted and opened later,
    // so a URL copied out of a signed-in tab (`?token=…`,
    // `#access_token=…`, `;jsessionid=…`, encoded spellings) must
    // not persist as a public study link; the source stamp's URL
    // is held to the same rule, in the parser and on cache load.
    for url in [
        "https://example.invalid/pyq?token=abc",
        "https://example.invalid/pyq#access_token=abc",
        "https://example.invalid/pyq;jsessionid=abc",
        "https://example.invalid/pyq?api%5fkey=abc",
        "https://example.invalid/pyq?next=/notes&sessionId=abc",
    ] {
        let body = feed(
            "Published: 2099-07-01",
            &format!("Mock PYQ | pyq | {url} | 5 | Mock credit"),
        );
        assert!(parse_study_links(&body, NOW).is_err(), "{url}");
    }
    let body = "Source: Mock\nSource-Url: https://example.invalid/?token=abc\n\
                Published: 2099-07-01\n\
                Mock PYQ | pyq | https://example.invalid/pyq | 5 | Mock credit\n";
    assert!(parse_study_links(body, NOW).is_err(), "session source-url");
    // Ordinary query parameters stay.
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ | pyq | https://example.invalid/pyq?branch=cse&year=2 | 5 | Mock credit",
    );
    assert!(parse_study_links(&body, NOW).is_ok());

    // Cache load: a script/session source URL, a bidi credit note
    // and an over-cap meal/day list must fail like the parser's.
    let link = r#"{"title":"Mock","kind":"Pyq","url":"https://example.invalid/pyq","item_count":5,"credit_note":"Mock credit","deep_link_only":true}"#;
    for source_url in [
        r#""javascript:alert(1)""#,
        r#""https://example.invalid/?token=abc""#,
    ] {
        let json = format!(
            r#"{{"source":{{"source_label":"Mock","source_url":{source_url},"published_on":"2099-07-01","fetched_at_unix":1}},"links":[{link}],"fetched_at_unix":1}}"#
        );
        assert!(
            serde_json::from_str::<public_proto::study_links::StudyLinks>(&json).is_err(),
            "{source_url}"
        );
    }
    let menu = |source: &str, days: &str| {
        format!(
            r#"{{"academic_year":"2099-2100","source":{source},"days":[{days}],"fetched_at_unix":1}}"#
        )
    };
    let day =
        r#"{"weekday":"Mon","breakfast":"Mock Poha","lunch":null,"snacks":null,"dinner":null}"#;
    // Mess stamp without its mandatory published date, or with a
    // session source URL, does not load.
    for source in [
        r#"{"source_label":"Mock","source_url":null,"published_on":null,"fetched_at_unix":1}"#,
        r#"{"source_label":"Mock","source_url":"https://example.invalid/?token=abc","published_on":"2099-07-01","fetched_at_unix":1}"#,
    ] {
        assert!(
            serde_json::from_str::<public_proto::mess::MessMenu>(&menu(source, day)).is_err(),
            "{source}"
        );
    }
    let good_source = r#"{"source_label":"Mock","source_url":null,"published_on":"2099-07-01","fetched_at_unix":1}"#;
    // Eight day rows and a bidi meal cell are corrupt, not a week.
    let eight = vec![day; 8].join(",");
    assert!(
        serde_json::from_str::<public_proto::mess::MessMenu>(&menu(good_source, &eight)).is_err()
    );
    let bidi_day = "{\"weekday\":\"Mon\",\"breakfast\":\"Mock \\u202eahop\",\"lunch\":null,\"snacks\":null,\"dinner\":null}";
    assert!(
        serde_json::from_str::<public_proto::mess::MessMenu>(&menu(good_source, bidi_day)).is_err()
    );
}

#[test]
fn pyq_count_warning_sees_every_pyq_link() {
    // Round 3 shard 60: only the first counted PYQ link was
    // checked, so a verified first link hid a drifted second one.
    let body = feed(
        "Published: 2099-07-01",
        "Mock PYQ A | pyq | https://example.invalid/a | 5,795 | Mock credit\n\
         Mock PYQ B | pyq | https://example.invalid/b | 6000 | Mock credit",
    );
    let links = parse_study_links(&body, NOW).expect("parses");
    assert!(links.pyq_count_warning().is_some());
}
