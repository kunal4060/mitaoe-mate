use super::*;

fn tabs(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_string()).collect()
}

#[test]
fn add_goes_before_more_and_stops_at_five() {
    let five = nav_tabs_add(
        nav_tabs_add(tabs(&["timetable", "attendance", "more"]), "marks".into()),
        "exams".into(),
    );
    assert_eq!(
        five,
        tabs(&["timetable", "attendance", "marks", "exams", "more"])
    );
    assert_eq!(nav_tabs_add(five.clone(), "grades".into()), five);
    assert_eq!(
        nav_tabs_add(tabs(&["more", "a"]), "b".into()),
        tabs(&["more", "a", "b"])
    );
}

#[test]
fn remove_keeps_more_and_move_clamps() {
    let default = tabs(&["timetable", "attendance", "more"]);
    assert_eq!(nav_tabs_remove(default.clone(), "more".into()), default);
    assert_eq!(
        nav_tabs_remove(default.clone(), "timetable".into()),
        tabs(&["attendance", "more"])
    );
    assert_eq!(
        nav_tabs_move(default.clone(), "timetable".into(), 99),
        tabs(&["attendance", "more", "timetable"])
    );
    assert_eq!(
        nav_tabs_move(default.clone(), "more".into(), -3),
        tabs(&["more", "timetable", "attendance"])
    );
    assert_eq!(nav_tabs_move(default.clone(), "nope".into(), 0), default);
}

#[test]
fn edits_normalise_an_unclean_list() {
    // Duplicates, blanks, padding and a missing "more" never survive an edit.
    let messy = tabs(&[" timetable ", "timetable", "", "attendance"]);
    assert_eq!(
        nav_tabs_add(messy.clone(), " marks ".into()),
        tabs(&["timetable", "attendance", "marks", "more"])
    );
    assert_eq!(
        nav_tabs_remove(messy.clone(), " timetable ".into()),
        tabs(&["attendance", "more"])
    );
    assert_eq!(
        nav_tabs_remove(messy.clone(), "more".into()),
        tabs(&["timetable", "attendance", "more"])
    );
    assert_eq!(
        nav_tabs_move(messy, " attendance ".into(), 0),
        tabs(&["attendance", "timetable", "more"])
    );
    assert_eq!(
        nav_tabs_add(tabs(&["a", "more"]), "  ".into()),
        tabs(&["a", "more"])
    );
}
