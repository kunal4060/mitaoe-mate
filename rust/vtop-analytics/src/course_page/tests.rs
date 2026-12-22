use vtop_proto::types::TimetableSlot;

use super::*;

fn class(id: &str, faculty: &str, slot: &str) -> CoursePageClass {
    CoursePageClass {
        class_id: id.into(),
        erp_id: "70001".into(),
        class_group: "General".into(),
        course_code: "CSE2001".into(),
        course_title: "Data Structures".into(),
        course_type: "Embedded Theory".into(),
        slot: slot.into(),
        faculty: faculty.into(),
        faculty_school: "SCOPE".into(),
    }
}

fn timetable(slots: &[(&str, &str, &str)]) -> TimetableData {
    let slots = slots
        .iter()
        .map(|(code, faculty, slot)| {
            serde_json::from_value::<TimetableSlot>(serde_json::json!({
                "serial": "1", "day": "MON", "slot": slot, "course_code": code,
                "course_type": "ETH", "room_no": "", "block": "", "start_time": "",
                "end_time": "", "name": "", "kind": "Theory", "faculty": faculty,
            }))
            .unwrap()
        })
        .collect();
    serde_json::from_value::<TimetableData>(serde_json::json!({
        "slots": [], "semester_id": "AP1", "update_time": 0,
    }))
    .map(|mut data| {
        data.slots = slots;
        data
    })
    .unwrap()
}

fn course(id: &str, code: &str, kind: &str) -> CoursePageCourse {
    CoursePageCourse {
        id: id.into(),
        code: code.into(),
        title: format!("{code} title"),
        course_type: kind.into(),
    }
}

#[test]
fn courses_group_by_code_in_vtop_order() {
    let page = CoursePage::from(CoursePageCourses {
        semester_id: "AP1".into(),
        courses: vec![
            course("1", "CSE2001", "ETH"),
            course("2", "MAT1001", "TH"),
            course("3", "CSE2001", "ELA"),
            course("4", "ENG1001", "SS"),
        ],
        update_time: 9,
    });
    let groups: Vec<_> = page
        .groups
        .iter()
        .map(|g| {
            (
                g.code.as_str(),
                g.parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        groups,
        [
            ("CSE2001", vec!["Theory", "Lab"]),
            ("MAT1001", vec!["Theory"]),
            ("ENG1001", vec!["Soft skills"]),
        ]
    );
    assert!(page.groups[0].parts[1].lab && !page.groups[0].parts[0].lab);
    assert_eq!(page.updated_at, 9);
    // Blank codes do not merge unrelated courses into one group.
    let page = CoursePage::from(CoursePageCourses {
        semester_id: "AP1".into(),
        courses: vec![course("1", "", "ETH"), course("2", " ", "ELA")],
        update_time: 9,
    });
    assert_eq!(page.groups.len(), 2);
    // A blank first title does not leave the group untitled.
    let mut blank = course("1", "CSE2001", "ETH");
    blank.title = "  ".into();
    let page = CoursePage::from(CoursePageCourses {
        semester_id: "AP1".into(),
        courses: vec![blank, course("2", "CSE2001", "ELA")],
        update_time: 9,
    });
    assert_eq!(page.groups[0].title, "CSE2001 title");
}

#[test]
fn my_class_by_faculty_then_slot() {
    let classes = vec![
        class("C1", "Dr. Rao", "A1+TA1"),
        class("C2", "Dr.  Rao", "B1+TB1"),
        class("C3", "Dr. Iyer", "A1+TA1"),
    ];
    // The faculty teaches two sections: the shared slot settles it.
    let tt = timetable(&[("CSE2001", "dr. rao - SCOPE", "B1"), ("MAT1001", "X", "A1")]);
    assert_eq!(
        my_class(&classes, Some(&tt)).map(|c| c.class_id.as_str()),
        Some("C2")
    );
    // One section by that faculty.
    let tt = timetable(&[("CSE2001", "Dr. Iyer - SCOPE", "C1")]);
    assert_eq!(
        my_class(&classes, Some(&tt)).map(|c| c.class_id.as_str()),
        Some("C3")
    );
    // Unknown faculty, a slot two sections share: unsettled.
    let tt = timetable(&[("CSE2001", "Dr. Nobody", "A1")]);
    assert!(my_class(&classes, Some(&tt)).is_none());
    // Not in the timetable.
    let tt = timetable(&[("MAT1001", "Dr. Rao", "B1")]);
    assert!(my_class(&classes, Some(&tt)).is_none());
    assert!(my_class(&classes, None).is_none());
    // A unique slot does not settle it when the faculty differs:
    // that is another teacher's section sharing the slot.
    let tt = timetable(&[("CSE2001", "Dr. Nobody", "B1")]);
    assert!(my_class(&classes, Some(&tt)).is_none());
    // A blank course code matches nothing, however the faculty reads.
    let mut blank = class("C0", "Dr. Rao", "A1");
    blank.course_code = String::new();
    let tt = timetable(&[("", "Dr. Rao", "A1")]);
    assert!(my_class(&[blank], Some(&tt)).is_none());
    // The " - SCHOOL" suffix may sit on either side.
    let classes = vec![class("C9", "Dr. Rao - SCOPE", "A1")];
    let tt = timetable(&[("cse2001", "Dr. Rao", "A1")]);
    assert_eq!(
        my_class(&classes, Some(&tt)).map(|c| c.class_id.as_str()),
        Some("C9")
    );
}

#[test]
fn labels() {
    assert_eq!(material_label("reference  Material II"), "Material II");
    assert_eq!(material_label("Notes"), "Notes");
    assert_eq!(vtop_proto::course_type_label("pjt"), "Project");
    assert!(is_lab("Embedded Lab") && !is_lab("ETH"));
}

#[test]
fn file_link_redacts_url_and_cookie_in_debug() {
    let file_link = FileLink {
        url: "https://vtop.vitap.ac.in/download?csrf=csrf-secret-999".into(),
        cookie: "JSESSIONID=cookie-secret-999".into(),
        name: "syllabus.pdf".into(),
        mime: Some("application/pdf".into()),
    };
    let link_dbg = format!("{file_link:?}");
    assert!(!link_dbg.contains("csrf-secret-999"));
    assert!(!link_dbg.contains("cookie-secret-999"));
}

#[test]
fn a_plan_for_another_class_is_not_attached() {
    let mut view = CourseView {
        updated_at: 100,
        course: CoursePart {
            id: "1".into(),
            code: "CSE2001".into(),
            title: "Data Structures".into(),
            label: "Theory".into(),
            lab: false,
        },
        sections: Vec::new(),
        selected: Some("C1".into()),
        plan: None,
    };
    let detail = |class_id: &str| CoursePageDetail {
        semester_id: "AP1".into(),
        class: class(class_id, "Dr. Rao", "A1"),
        course_id: String::new(),
        all_materials_path: " /all ".into(),
        general_materials_path: " /general ".into(),
        syllabus_path: " /syllabus ".into(),
        has_course_plan: true,
        lectures: Vec::new(),
        update_time: 50,
    };
    view.add_plan(detail("C2"));
    assert!(view.plan.is_none());
    assert_eq!(view.updated_at, 100);
    view.add_plan(detail(" C1 "));
    // Padded ids/paths are trimmed: a padded download path is a
    // broken link and a padded id never matches the selected one.
    let plan = view.plan.as_ref().unwrap();
    assert_eq!(plan.class_id, "C1");
    assert_eq!(plan.syllabus_path, "/syllabus");
    assert_eq!(plan.general_materials_path, "/general");
    assert_eq!(plan.all_materials_path, "/all");
    assert_eq!(view.updated_at, 50);
    // Nothing selected: a named plan belongs to no shown section.
    view.selected = None;
    view.plan = None;
    view.add_plan(detail("C1"));
    assert!(view.plan.is_none());
}
