use super::*;
use mmate_domain::pages::mess_menu::{MessTable, default_meal_windows};

/// 2026-10-01, a Thursday.
const OCT_1: i32 = 20_727;

#[test]
fn mess_day_resolves_the_dish_for_the_date_and_skips_days_off_the_menu() {
    let rows: Vec<Vec<String>> = [
        vec!["MESS MENU FOR THE MONTH OF OCTOBER", "", "", "", ""],
        vec!["Day", "Breakfast", "Lunch", "Snacks", "Dinner"],
        vec![
            "Thu 1, 15, 29",
            "Idli",
            "Aloo Curry (1), Chana (15, 29)",
            "Tea",
            "Dal",
        ],
    ]
    .into_iter()
    .map(|row| row.into_iter().map(String::from).collect())
    .collect();
    let tables = vec![MessTable {
        name: "Veg".into(),
        rows,
    }];
    let menu = read_mess_menu(tables, "Menu".into(), 2026, 9).unwrap();
    let windows = default_meal_windows();
    let day = mess_day(&menu, Some("Gone"), &windows, OCT_1);
    assert_eq!(day["date"], "2026-10-01");
    assert_eq!(day["sheet"], "Veg");
    assert_eq!(day["meals"][1]["meal"], "Lunch");
    assert_eq!(day["meals"][1]["start"], "12:30");
    assert_eq!(day["meals"][1]["dishes"][0]["name"], "Aloo Curry");
    assert_eq!(mess_day(&menu, None, &windows, OCT_1 + 1), Value::Null);
    // Last year's October menu does not cover next October.
    assert_eq!(mess_day(&menu, None, &windows, OCT_1 + 365), Value::Null);
    // A legacy two-window timings file still answers all four meals,
    // Snacks/Dinner on their default windows, not dropped by a zip.
    let short = mess_day(&menu, None, &windows[..2], OCT_1);
    assert_eq!(short["meals"].as_array().map(Vec::len), Some(4));
    assert_eq!(short["meals"][3]["meal"], "Dinner");
    assert_eq!(short["meals"][3]["start"], "19:15");
    assert_eq!(short["meals"][3]["dishes"][0]["name"], "Dal");
}

#[test]
fn attendance_percent_never_relays_the_computed_placeholder() {
    // Total all not-posted, ERP printed no percent: the producer's
    // computed 0.0 is a placeholder, not 0% attendance.
    assert_eq!(attendance_percent(4, 0, 0.0, None, true), None);
    // A reported figure relays as ERP showed it, counted or not.
    assert_eq!(attendance_percent(4, 0, 75.0, Some(75.0), true), Some(75.0));
    assert_eq!(
        attendance_percent(4, 0, 75.0, Some(75.0), false),
        Some(75.0)
    );
    // Computed fills in only under insights, once a class is counted.
    assert_eq!(attendance_percent(4, 4, 50.0, None, true), Some(50.0));
    assert_eq!(attendance_percent(4, 4, 50.0, None, false), None);
    // Nothing held, and non-finite drift, are no figure.
    assert_eq!(attendance_percent(0, 0, 0.0, Some(0.0), true), None);
    assert_eq!(attendance_percent(4, 4, f64::NAN, None, true), None);
    // A non-finite reported figure is drift: it must not block the
    // computed fallback under insights.
    assert_eq!(
        attendance_percent(4, 4, 50.0, Some(f64::NAN), true),
        Some(50.0)
    );
    assert_eq!(
        attendance_percent(4, 4, 50.0, Some(f64::INFINITY), false),
        None
    );
    assert_eq!(attendance_percent(4, 4, 140.0, None, true), Some(100.0));
}

#[test]
fn mess_day_without_a_pick_finds_the_sheet_covering_the_day() {
    // A workbook carrying September's sheet first: answering from the
    // first sheet alone returned null for a covered October day. Each
    // sheet's day row names its own month's weekday for the 1st (Tue
    // 1 Sep, Thu 1 Oct 2026): the parser drops dates that fall on
    // another weekday, so a September sheet saying "Thu 1" parses to
    // no days and is dropped whole — the pick then looks gone and the
    // covering sheet answers, which is not what this pins.
    let sheet = |month: &str, first: &str, dish: &str| MessTable {
        name: month.into(),
        rows: [
            vec![
                format!("MESS MENU FOR THE MONTH OF {month}"),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
            vec![
                "Day".into(),
                "Breakfast".into(),
                "Lunch".into(),
                "Snacks".into(),
                "Dinner".into(),
            ],
            vec![
                first.into(),
                dish.into(),
                dish.into(),
                dish.into(),
                dish.into(),
            ],
        ]
        .into_iter()
        .collect(),
    };
    let menu = read_mess_menu(
        vec![
            sheet("SEPTEMBER", "Tue 1", "SepDish"),
            sheet("OCTOBER", "Thu 1", "OctDish"),
        ],
        "Menu".into(),
        2026,
        9,
    )
    .unwrap();
    let windows = default_meal_windows();
    for picked in [None, Some("Gone")] {
        let day = mess_day(&menu, picked, &windows, OCT_1);
        assert_eq!(day["sheet"], "OCTOBER", "picked {picked:?}");
        assert_eq!(day["meals"][0]["dishes"][0]["name"], "OctDish");
    }
    // A pick that is still there is not swapped for a covering sheet.
    assert_eq!(
        mess_day(&menu, Some("SEPTEMBER"), &windows, OCT_1),
        Value::Null
    );
}

#[test]
fn marks_totals_and_max_are_null_until_assessed() {
    assert_eq!(assessed_totals(true, 0.0, 0.0), (None, None));
    assert_eq!(assessed_totals(false, 5.0, 10.0), (None, None));
    assert_eq!(assessed_totals(true, 5.0, 10.0), (Some(5.0), Some(10.0)));
    assert_eq!(assessed_totals(true, f64::NAN, 10.0), (None, None));
    assert_eq!(assessment_max(0.0), None);
    assert_eq!(assessment_max(-5.0), None);
    assert_eq!(assessment_max(20.0), Some(20.0));
    // Negative/non-finite figures are drift, never a relayed score.
    assert_eq!(assessed_totals(true, -5.0, 10.0), (None, None));
    assert_eq!(sane_figure(Some(-1.0)), None);
    assert_eq!(sane_figure(Some(f64::NAN)), None);
    assert_eq!(sane_figure(Some(0.0)), Some(0.0));
}
