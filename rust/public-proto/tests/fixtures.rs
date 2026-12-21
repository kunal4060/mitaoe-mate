//! Fixture parse tests. Fixtures are MOCK (invented values, labelled in
//! each file) encoding the verified public-web surfaces (PLAN.md
//! §3b/§4b); these tests pin the typed-output contract and the guards
//! (source stamps, supersession, stale menu, credit note, read-only
//! fee estimate) that real-layout adapters must keep.

use public_proto::alumni_jobs::{parse_alumni_jobs, parse_salary_band};
use public_proto::calendar::{CalendarEventKind, parse_calendar};
use public_proto::clubs::{ClubStatus, EXPECTED_CLUB_CARDS, parse_clubs};
use public_proto::common::{Weekday, format_inr};
use public_proto::contacts::{ContactKind, parse_contacts};
use public_proto::error::PublicError;
use public_proto::exam_timetable::{ExamKind, apply_supersession, parse_exam_timetable};
use public_proto::fees::{
    ESTIMATE_DISCLAIMER, REFERENCE_FY_2026_27_TOTAL_PAISE, parse_fee_structure,
};
use public_proto::mess::{KNOWN_STALE_MENU_YEAR, MenuCurrency, parse_mess_menu};
use public_proto::study_links::{PYQ_PAPER_COUNT_VERIFIED, StudyLinkKind, parse_study_links};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock

// --- Calendar (P4) ---------------------------------------------------------

#[test]
fn calendar_fixture_parses_events_and_provisional_windows() {
    let calendar = parse_calendar(include_str!("../fixtures/calendar.txt"), NOW)
        .expect("mock calendar parses");
    assert_eq!(calendar.academic_year.as_deref(), Some("2099-2100"));
    assert_eq!(calendar.events.len(), 6);
    assert_eq!(calendar.source.published_on.as_deref(), Some("2099-07-01"));
    let mse = &calendar.events[1];
    assert_eq!(
        mse.kind,
        CalendarEventKind::ExamWindow {
            exam: "MSE".to_string()
        }
    );
    assert!(mse.provisional, "exam windows are provisional by nature");
    assert!(!calendar.events[0].provisional);
    // Day-first numeric dates in the fixture normalise to ISO.
    assert_eq!(calendar.events[3].start, "2099-12-01");
    assert_eq!(calendar.pending_exam_windows().len(), 2);
    assert_eq!(calendar.events_on("2099-10-21").len(), 1);
    assert_eq!(calendar.upcoming("2099-11-01").len(), 3);
}

#[test]
fn calendar_refuses_missing_source_and_bad_ranges() {
    let no_source = "Mock Event | holiday | 2099-01-01\n";
    assert!(matches!(
        parse_calendar(no_source, NOW),
        Err(PublicError::MissingSourceStamp { .. })
    ));
    let backwards = "Source: Mock\nMock Event | holiday | 2099-01-10 | 2099-01-01\n";
    assert!(matches!(
        parse_calendar(backwards, NOW),
        Err(PublicError::Validation { .. })
    ));
    let empty = "Source: Mock\nPublished: 2099-01-01\n";
    assert!(matches!(
        parse_calendar(empty, NOW),
        Err(PublicError::UnrecognisedLayout { .. })
    ));
}

// --- Exam timetable (P5) ---------------------------------------------------

#[test]
fn mse_timetable_fixture_parses_printed_dates_only() {
    let timetable = parse_exam_timetable(include_str!("../fixtures/exam_timetable_mse.txt"), NOW)
        .expect("mock MSE timetable parses");
    assert_eq!(timetable.exam, ExamKind::Mse);
    assert_eq!(timetable.slots.len(), 4);
    assert_eq!(timetable.date_range(), Some(("2099-10-05", "2099-10-08")));
    assert_eq!(timetable.slots[0].start_min, Some(600));
    assert_eq!(timetable.slots[1].date, "2099-10-06");
    assert_eq!(timetable.slots[2].start_min, Some(840));
    assert_eq!(timetable.slots[3].course_name, None);
    assert_eq!(timetable.slots_for_course("mock301").len(), 1);
    let stamp = timetable.display_stamp();
    assert!(stamp.contains("MSE timetable"), "{stamp}");
    assert!(stamp.contains("2099-10-05 to 2099-10-08"), "{stamp}");
    assert!(stamp.contains("Published 2099-09-25"), "{stamp}");
}

#[test]
fn ese_timetable_fixture_parses() {
    let timetable = parse_exam_timetable(include_str!("../fixtures/exam_timetable_ese.txt"), NOW)
        .expect("mock ESE timetable parses");
    assert_eq!(timetable.exam, ExamKind::Ese);
    assert_eq!(timetable.slots.len(), 3);
    assert_eq!(timetable.slots[0].end_min, Some(780));
}

#[test]
fn published_timetable_supersedes_calendar_window() {
    let mut calendar = parse_calendar(include_str!("../fixtures/calendar.txt"), NOW)
        .expect("mock calendar parses");
    let timetable = parse_exam_timetable(include_str!("../fixtures/exam_timetable_mse.txt"), NOW)
        .expect("mock MSE timetable parses");
    // Calendar window (21-28 Sep mock) and timetable (5-8 Oct mock)
    // disagree, exactly like the verified real conflict: timetable wins.
    assert_eq!(apply_supersession(&mut calendar, &timetable), 1);
    assert!(calendar.events[1].superseded);
    assert_eq!(
        calendar.pending_exam_windows().len(),
        1,
        "ESE window remains"
    );
    assert!(
        calendar.events_on("2099-09-25").is_empty(),
        "superseded window no longer renders"
    );
    // Idempotent: a second application replaces nothing.
    assert_eq!(apply_supersession(&mut calendar, &timetable), 0);
}

#[test]
fn exam_timetable_refuses_undated_or_impossible_rows() {
    let undated = "Source: Mock\nExam: MSE\n2099-10-05 | 10:00-12:00 | MOCK301\n";
    assert!(matches!(
        parse_exam_timetable(undated, NOW),
        Err(PublicError::MissingSourceStamp { .. })
    ));
    let impossible =
        "Source: Mock\nPublished: 2099-09-25\nExam: MSE\n31/02/2099 | 10:00-12:00 | MOCK301\n";
    assert!(matches!(
        parse_exam_timetable(impossible, NOW),
        Err(PublicError::UnrecognisedLayout { .. })
    ));
    let backwards =
        "Source: Mock\nPublished: 2099-09-25\nExam: MSE\n2099-10-05 | 12:00-10:00 | MOCK301\n";
    assert!(matches!(
        parse_exam_timetable(backwards, NOW),
        Err(PublicError::Validation { .. })
    ));
}

// --- Fees (P6) -------------------------------------------------------------

#[test]
fn fee_fixture_calculates_category_estimates_read_only() {
    let structure = parse_fee_structure(include_str!("../fixtures/fees.txt"), NOW)
        .expect("mock fee structure parses");
    assert_eq!(structure.total_paise, REFERENCE_FY_2026_27_TOTAL_PAISE);
    assert_eq!(format_inr(structure.total_paise), "₹2,12,737");
    assert_eq!(structure.academic_year.as_deref(), Some("2026-27"));
    assert_eq!(structure.components.len(), 5);
    assert_eq!(structure.components_sum_matches_total(), Some(true));
    assert!(structure.scholarships_url.is_some());

    let open = structure.estimate("Mock Open").expect("listed category");
    assert_eq!(open.amount_paise, 21_273_700);
    assert_eq!(open.amount_label, "₹2,12,737");
    assert_eq!(open.disclaimer, ESTIMATE_DISCLAIMER);

    let half = structure
        .estimate("mock half concession")
        .expect("case-insensitive category");
    assert_eq!(half.amount_paise, 10_636_850);
    assert_eq!(half.amount_label, "₹1,06,368.50");

    let fixed = structure.estimate("Mock Fixed Payable").expect("listed");
    assert_eq!(fixed.amount_paise, 10_000_000);
}

#[test]
fn fee_calculator_refuses_unlisted_category_and_bad_sums() {
    let structure = parse_fee_structure(include_str!("../fixtures/fees.txt"), NOW)
        .expect("mock fee structure parses");
    assert!(matches!(
        structure.estimate("Unlisted Category"),
        Err(PublicError::InvalidArgument(_))
    ));
    let bad_sum = "Source: Mock\nPublished: 2026-04-01\nTotal: ₹1,000\n\
                   component | Mock A | ₹600\ncomponent | Mock B | ₹300\n";
    assert!(matches!(
        parse_fee_structure(bad_sum, NOW),
        Err(PublicError::Validation { .. })
    ));
    let no_total = "Source: Mock\nPublished: 2026-04-01\ncomponent | Mock A | ₹600\n";
    assert!(matches!(
        parse_fee_structure(no_total, NOW),
        Err(PublicError::MissingSourceStamp { .. })
    ));
}

// --- Contacts (P7) ---------------------------------------------------------

#[test]
fn contacts_fixture_parses_published_directory() {
    let hub =
        parse_contacts(include_str!("../fixtures/contacts.txt"), NOW).expect("mock contacts parse");
    assert_eq!(hub.contacts.len(), 5);
    assert_eq!(hub.by_kind(&ContactKind::StudentSupport).len(), 1);
    assert_eq!(hub.by_kind(&ContactKind::LearningPlatform).len(), 1);
    assert_eq!(hub.search("scholarship").len(), 1);
    assert!(hub.warnings().is_empty(), "mock hub has no guard warnings");
}

#[test]
fn contacts_flag_guessed_yourdost_and_insecure_http() {
    let text = "Source: Mock\n\
                Mock Counselling | student-support |  |  | https://example.invalid/yourdost\n\
                Mock Library | other |  |  | http://example.invalid/opac\n";
    let hub = parse_contacts(text, NOW).expect("rows parse, guards warn");
    let warnings = hub.warnings();
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].contains("YourDost"), "{warnings:?}");
    assert!(warnings[1].contains("insecure"), "{warnings:?}");

    let unreachable = "Source: Mock\nMock Nobody | office |  |  |  |\n";
    assert!(matches!(
        parse_contacts(unreachable, NOW),
        Err(PublicError::Validation { .. })
    ));
}

/// Kind aliases/labels and search edges the fixture rows do not reach:
/// every documented alias, unknown kinds kept verbatim, blank and
/// over-long queries, and note/kind-label search (not just names).
#[test]
fn contacts_kind_aliases_labels_and_search_edges() {
    for (raw, kind, label) in [
        (
            "college-office",
            ContactKind::CollegeOffice,
            "College office",
        ),
        (" Office ", ContactKind::CollegeOffice, "College office"),
        ("department", ContactKind::Department, "Department"),
        (
            "student support",
            ContactKind::StudentSupport,
            "Student support",
        ),
        ("support", ContactKind::StudentSupport, "Student support"),
        ("scholarship", ContactKind::Scholarships, "Scholarships"),
        ("moodle", ContactKind::LearningPlatform, "Learning platform"),
        (
            "learning platform",
            ContactKind::LearningPlatform,
            "Learning platform",
        ),
    ] {
        assert_eq!(ContactKind::parse(raw), kind, "{raw:?}");
        assert_eq!(kind.label(), label, "{raw:?}");
    }
    let other = ContactKind::parse("  Alumni Cell ");
    assert_eq!(other, ContactKind::Other("Alumni Cell".to_string()));
    assert_eq!(other.label(), "Alumni Cell");

    let text = "Source: Mock\n\
                Mock Desk | office | desk@example.invalid |  |  | Fee receipts\n\
                Mock Mentors | student-support | mentors@example.invalid\n";
    let hub = parse_contacts(text, NOW).expect("rows parse");
    assert_eq!(hub.search("").len(), 2, "blank query lists everyone");
    assert_eq!(hub.search("   ").len(), 2);
    assert_eq!(hub.search("FEE").len(), 1, "note search, case-insensitive");
    assert_eq!(hub.search("college office").len(), 1, "kind-label search");
    assert_eq!(hub.search("mock").len(), 2, "name search");
    assert!(hub.search("no such desk").is_empty());
    assert!(
        hub.search(&"x".repeat(257)).is_empty(),
        "over-long query matches nothing instead of scanning"
    );
    assert_eq!(hub.by_kind(&ContactKind::Department).len(), 0);
}

// --- Alumni jobs (P8) ------------------------------------------------------

#[test]
fn alumni_jobs_fixture_parses_salary_bands_as_printed() {
    let feed = parse_alumni_jobs(include_str!("../fixtures/alumni_jobs.txt"), NOW)
        .expect("mock alumni jobs parse");
    assert_eq!(feed.jobs.len(), 5);
    let first = &feed.jobs[0];
    assert_eq!(first.salary.verbatim, "₹6-9 LPA");
    assert_eq!(first.salary.min_paise_per_annum, Some(60_000_000));
    assert_eq!(first.salary.max_paise_per_annum, Some(90_000_000));
    assert_eq!(feed.jobs[1].salary.min_paise_per_annum, Some(65_000_000));
    assert_eq!(feed.jobs[2].salary.max_paise_per_annum, Some(90_000_000));
    // Monthly band annualises; undisclosed stays unknown, never zero.
    assert_eq!(feed.jobs[3].salary.min_paise_per_annum, Some(60_000_000));
    assert!(feed.jobs[4].salary.is_undisclosed());
    assert_eq!(feed.jobs_reaching(90_000_000).len(), 2);
    assert_eq!(feed.newest_first()[0].title, "Mock Intern");
    assert_eq!(parse_salary_band("competitive").min_paise_per_annum, None);
}

// --- Clubs (P2) ------------------------------------------------------------

#[test]
fn clubs_fixture_has_22_active_plus_fest_and_dormant() {
    let feed = parse_clubs(include_str!("../fixtures/clubs.txt"), NOW).expect("mock clubs parse");
    assert_eq!(feed.active().len(), EXPECTED_CLUB_CARDS);
    assert_eq!(feed.count_warning(), None);
    let fests = feed.fests();
    assert_eq!(fests.len(), 1);
    assert_eq!(fests[0].name, "Equilibrium");
    let dormant = feed.dormant();
    assert_eq!(dormant.len(), 1);
    assert_eq!(dormant[0].name, "TEDx");
    assert_eq!(
        dormant[0].status,
        ClubStatus::Dormant {
            since_year: Some(2023)
        }
    );
    assert!(!dormant[0].status.is_active(), "dormant is never active");
}

#[test]
fn clubs_count_drift_and_duplicates_are_surfaced() {
    let short = "Source: Mock\nMock Only Club | Technical | active |  |\n";
    let feed = parse_clubs(short, NOW).expect("short feed still parses");
    assert!(feed.count_warning().is_some());
    let duplicate = "Source: Mock\n\
                     Mock Club | Technical | active |  |\n\
                     mock club | Cultural | active |  |\n";
    assert!(matches!(
        parse_clubs(duplicate, NOW),
        Err(PublicError::Validation { .. })
    ));
}

// --- Study links (P3) ------------------------------------------------------

#[test]
fn study_links_fixture_is_deep_link_only_with_credit() {
    let links = parse_study_links(include_str!("../fixtures/study_links.txt"), NOW)
        .expect("mock study links parse");
    assert_eq!(links.links.len(), 3);
    let pyq = &links.by_kind(&StudyLinkKind::Pyq)[0];
    assert_eq!(pyq.item_count, Some(PYQ_PAPER_COUNT_VERIFIED));
    assert!(pyq.deep_link_only);
    assert!(!pyq.credit_note.is_empty());
    assert_eq!(links.pyq_count_warning(), None);
    assert_eq!(links.by_kind(&StudyLinkKind::CpReminders).len(), 1);
}

#[test]
fn study_links_refuse_missing_credit_and_insecure_urls() {
    let no_credit = "Source: Mock\nMock PYQs | pyq | https://example.invalid/pyqs | 10 |\n";
    assert!(matches!(
        parse_study_links(no_credit, NOW),
        Err(PublicError::Validation { .. })
    ));
    let insecure =
        "Source: Mock\nMock PYQs | pyq | http://example.invalid/pyqs | 10 | Credit note\n";
    assert!(matches!(
        parse_study_links(insecure, NOW),
        Err(PublicError::Validation { .. })
    ));
    let drifted =
        "Source: Mock\nMock PYQs | pyq | https://example.invalid/pyqs | 6000 | Credit note\n";
    let links = parse_study_links(drifted, NOW).expect("drifted count parses");
    assert!(links.pyq_count_warning().is_some());
}

// --- Mess menu (P9) --------------------------------------------------------

#[test]
fn mess_fixture_2024_25_is_stale_against_a_later_year() {
    let menu = parse_mess_menu(include_str!("../fixtures/mess_menu.txt"), NOW)
        .expect("mock mess menu parses");
    assert_eq!(menu.academic_year, KNOWN_STALE_MENU_YEAR);
    assert_eq!(menu.days.len(), 7);
    assert_eq!(
        menu.day(&Weekday::Mon).and_then(|d| d.breakfast.as_deref()),
        Some("Mock Poha")
    );
    assert_eq!(
        menu.day(&Weekday::Tue).and_then(|d| d.snacks.as_deref()),
        None,
        "blank meal cells stay missing"
    );
    // Current for its own year, stale for a later one, never "today's".
    assert!(menu.is_current_for("2024-25"));
    assert_eq!(menu.stale_warning("2024-25"), None);
    assert!(!menu.is_current_for("2026-27"));
    assert!(matches!(
        menu.currency("2026-27"),
        MenuCurrency::Stale { .. }
    ));
    let warning = menu.stale_warning("2026-27").expect("stale warning");
    assert!(warning.contains("2024-25"), "{warning}");
    assert!(menu.display_label("2026-27").contains("not current"));
    assert!(matches!(
        menu.currency("2023-24"),
        MenuCurrency::Future { .. }
    ));
    assert_eq!(menu.currency("unknown"), MenuCurrency::Unknown);
}

#[test]
fn mess_menu_refuses_undated_or_duplicate_days() {
    let undated = "Source: Mock\nPublished: 2024-07-15\nMonday | Mock Poha\n";
    assert!(matches!(
        parse_mess_menu(undated, NOW),
        Err(PublicError::MissingSourceStamp { .. })
    ));
    let duplicate = "Source: Mock\nPublished: 2024-07-15\nAcademic-Year: 2024-25\n\
                     Monday | Mock Poha\nMonday | Mock Upma\n";
    assert!(matches!(
        parse_mess_menu(duplicate, NOW),
        Err(PublicError::Validation { .. })
    ));
}

// --- Cross-cutting ---------------------------------------------------------

#[test]
fn every_feed_round_trips_through_json_for_the_cache() {
    let calendar = parse_calendar(include_str!("../fixtures/calendar.txt"), NOW)
        .expect("mock calendar parses");
    let json = serde_json::to_string(&calendar).expect("serialises");
    let back: public_proto::calendar::AcademicCalendar =
        serde_json::from_str(&json).expect("deserialises");
    assert_eq!(back, calendar);

    let menu = parse_mess_menu(include_str!("../fixtures/mess_menu.txt"), NOW)
        .expect("mock mess menu parses");
    let json = serde_json::to_string(&menu).expect("serialises");
    let back: public_proto::mess::MessMenu = serde_json::from_str(&json).expect("deserialises");
    assert_eq!(back, menu);

    let timetable = parse_exam_timetable(include_str!("../fixtures/exam_timetable_mse.txt"), NOW)
        .expect("mock MSE timetable parses");
    let json = serde_json::to_string(&timetable).expect("serialises");
    let back: public_proto::exam_timetable::ExamTimetable =
        serde_json::from_str(&json).expect("deserialises");
    assert_eq!(back, timetable);
}

#[test]
fn garbage_bodies_fail_loudly_never_empty() {
    for body in ["", "hello world", "<html><body>real page</body></html>"] {
        assert!(parse_calendar(body, NOW).is_err(), "{body:?}");
        assert!(parse_exam_timetable(body, NOW).is_err(), "{body:?}");
        assert!(parse_fee_structure(body, NOW).is_err(), "{body:?}");
        assert!(parse_contacts(body, NOW).is_err(), "{body:?}");
        assert!(parse_alumni_jobs(body, NOW).is_err(), "{body:?}");
        assert!(parse_clubs(body, NOW).is_err(), "{body:?}");
        assert!(parse_study_links(body, NOW).is_err(), "{body:?}");
        assert!(parse_mess_menu(body, NOW).is_err(), "{body:?}");
    }
}
