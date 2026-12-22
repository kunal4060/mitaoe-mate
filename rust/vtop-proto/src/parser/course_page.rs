//! The course page: the course list, a course's classes and a class's
//! lecture plan. Tables are read by their header text so a reordered
//! column does not shift the data.

use std::rc::Rc;

use super::html::{Tag, Tags, find_first, for_each_element, js_call_args, normalize_header};
use super::word_text;
use crate::types::{
    CourseLecture, CourseMaterial, CoursePageClass, CoursePageClasses, CoursePageCourse,
    CoursePageCourses, CoursePageDetail,
};

pub fn parse_courses(html: &str, semester_id: &str, now_unix: u64) -> CoursePageCourses {
    let mut courses = Vec::new();
    if let Some(select) = find_first(html, |tag, attrs| {
        tag.eq_ignore_ascii_case("select") && attrs.eq_attr("id", "courseCode")
    }) {
        for_each_element(
            select.inner,
            |tag, _| tag.eq_ignore_ascii_case("option"),
            |option| {
                let Some(id_raw) = option.attrs.get("value") else {
                    return;
                };
                let id = id_raw.trim().to_string();
                if id.is_empty() {
                    return;
                }
                // "CSE4007 - Digital Image Processing - ETH"; the title itself
                // may hold " - ", so take the ends.
                let label = word_text(option.inner);
                let parts: Vec<&str> = label.split(" - ").collect();
                let (code, title, course_type) = match parts.as_slice() {
                    [code, middle @ .., kind] if !middle.is_empty() => {
                        ((*code).to_string(), middle.join(" - "), (*kind).to_string())
                    }
                    // No type suffix: still code and title, not one title.
                    [code, title] => ((*code).to_string(), (*title).to_string(), String::new()),
                    _ => (String::new(), label, String::new()),
                };
                // The same option listed twice is one course.
                if courses
                    .iter()
                    .any(|seen: &CoursePageCourse| seen.id == id)
                {
                    return;
                }
                courses.push(CoursePageCourse {
                    id,
                    code,
                    title,
                    course_type,
                });
            },
        );
    }
    CoursePageCourses {
        semester_id: semester_id.to_string(),
        courses,
        update_time: now_unix,
    }
}

pub fn parse_classes(
    html: &str,
    semester_id: &str,
    course_id: &str,
    now_unix: u64,
) -> CoursePageClasses {
    let mut matched_rows = Vec::new();
    for_each_element(
        html,
        |tag, _| tag.eq_ignore_ascii_case("table"),
        |table| {
            if !matched_rows.is_empty() {
                return;
            }
            let rows = header_rows(table.inner);
            // A summary table can carry the same headers; only a table
            // whose rows actually open a class is the class list, or the
            // real list after it would never be reached.
            if rows
                .iter()
                .any(|row| row.has("faculty") && row.has("class id") && row.view_args.is_some())
            {
                matched_rows = rows;
            }
        },
    );

    let classes = matched_rows
        .into_iter()
        .filter_map(|row| {
            // processViewStudentCourseDetail('AP2026272','70435','AP2026272000042')
            let args = row.view_args.clone()?;
            let [_, erp_id, class_id, ..] = args.as_slice() else {
                return None;
            };
            // An empty id opens nothing; it is a placeholder row, not a class.
            if erp_id.trim().is_empty() || class_id.trim().is_empty() {
                return None;
            }
            let (faculty, faculty_school) = split_faculty(&row.cell("faculty"));
            Some(CoursePageClass {
                class_id: class_id.clone(),
                erp_id: erp_id.clone(),
                class_group: row.cell("class group"),
                course_code: row.cell("course code"),
                course_title: row.cell("course title"),
                course_type: row.cell("course type"),
                slot: row.cell("slot"),
                faculty,
                faculty_school,
            })
        })
        .collect::<Vec<_>>();
    // The same class listed twice (a duplicated table) is one class.
    let mut seen_classes: Vec<(String, String)> = Vec::new();
    let classes: Vec<CoursePageClass> = classes
        .into_iter()
        .filter(|class| {
            let key = (class.class_id.clone(), class.erp_id.clone());
            if seen_classes.contains(&key) {
                false
            } else {
                seen_classes.push(key);
                true
            }
        })
        .collect();
    CoursePageClasses {
        semester_id: semester_id.to_string(),
        course_id: course_id.to_string(),
        classes,
        update_time: now_unix,
    }
}

pub fn parse_detail(
    html: &str,
    semester_id: &str,
    erp_id: &str,
    now_unix: u64,
) -> CoursePageDetail {
    let mut tables: Vec<Vec<HeaderRow<'_>>> = Vec::new();
    for_each_element(
        html,
        |tag, _| tag.eq_ignore_ascii_case("table"),
        |table| tables.push(header_rows(table.inner)),
    );

    let mut class_id = String::new();
    let mut course_id = String::new();
    let mut got_class_id = false;
    let mut got_course_id = false;
    for tok in Tags::new(html) {
        if let Tag::Start { name, attrs, .. } = tok
            && name.eq_ignore_ascii_case("input")
            && let Some(id) = attrs.get("id")
        {
            if !got_class_id && id == "classId" {
                if let Some(val) = attrs.get("value").filter(|v| !v.trim().is_empty()) {
                    got_class_id = true;
                    class_id = val.trim().to_string();
                }
            } else if !got_course_id
                && id == "courseId"
                && let Some(val) = attrs.get("value").filter(|v| !v.trim().is_empty())
            {
                got_course_id = true;
                course_id = val.trim().to_string();
            }
            if got_class_id && got_course_id {
                break;
            }
        }
    }

    let info = tables
        .iter()
        .flatten()
        .find(|row| row.has("class id") && row.has("faculty"));
    let (faculty, faculty_school) = split_faculty(&info.map_or_default(|r| r.cell("faculty")));
    let class = CoursePageClass {
        class_id,
        erp_id: erp_id.to_string(),
        class_group: info.map_or_default(|r| r.cell("class group")),
        course_code: info.map_or_default(|r| r.cell("course code")),
        course_title: info.map_or_default(|r| r.cell("course title")),
        course_type: info.map_or_default(|r| r.cell("course type")),
        slot: info.map_or_default(|r| r.cell("slot")),
        faculty,
        faculty_school,
    };

    let lectures = tables
        .iter()
        .flatten()
        .filter(|row| row.has("lecture topic"))
        .filter_map(|row| {
            let serial = row.cell("sl.no");
            serial.trim_end_matches('.').parse::<u32>().ok()?;
            let date_cell = row.raw("lecture date")?;
            Some(CourseLecture {
                serial,
                date: lecture_date(date_cell),
                day: row.cell("lecture day"),
                topic: row.cell("lecture topic"),
                materials: row.raw("reference material").map_or_default(materials),
            })
        })
        .collect::<Vec<CourseLecture>>();
    // A duplicated lecture-plan table must not double every lecture.
    let mut unique_lectures: Vec<CourseLecture> = Vec::with_capacity(lectures.len());
    for lecture in lectures {
        let duplicate = unique_lectures.iter().any(|seen| {
            seen.serial == lecture.serial
                && seen.date == lecture.date
                && seen.day == lecture.day
                && seen.topic == lecture.topic
                && seen.materials.len() == lecture.materials.len()
                && seen
                    .materials
                    .iter()
                    .zip(&lecture.materials)
                    .all(|(a, b)| a.label == b.label && a.path == b.path)
        });
        if !duplicate {
            unique_lectures.push(lecture);
        }
    }
    let lectures = unique_lectures;

    let mut all_materials_path = String::new();
    let mut general_materials_path = String::new();
    let mut syllabus_path = String::new();
    let mut has_course_plan = false;

    for_each_element(
        html,
        |tag, _| tag.eq_ignore_ascii_case("a"),
        |link| {
            let text = word_text(link.inner);
            if !has_course_plan && text.eq_ignore_ascii_case("Download Course Plan") {
                has_course_plan = true;
            }
            if let Some(path) = link.attrs.get_raw("href").and_then(download_path) {
                if all_materials_path.is_empty()
                    && text.eq_ignore_ascii_case("Download ALL Materials")
                {
                    all_materials_path = path.clone();
                }
                if general_materials_path.is_empty()
                    && text.eq_ignore_ascii_case("Download General Materials")
                {
                    general_materials_path = path.clone();
                }
                if syllabus_path.is_empty() && path.starts_with("courseSyllabusDownload/") {
                    syllabus_path = path;
                }
            }
        },
    );

    CoursePageDetail {
        semester_id: semester_id.to_string(),
        class,
        course_id,
        all_materials_path,
        general_materials_path,
        syllabus_path,
        has_course_plan,
        lectures,
        update_time: now_unix,
    }
}

/// A body row of a table, keyed by its header row's [`header_key`]s.
struct HeaderRow<'a> {
    headers: Rc<Vec<String>>,
    cells: Vec<&'a str>,
    /// The arguments of the row's View button or link, if it has one.
    view_args: Option<Vec<String>>,
}

impl<'a> HeaderRow<'a> {
    fn has(&self, header: &str) -> bool {
        self.headers.iter().any(|h| h == header)
    }

    fn raw(&self, header: &str) -> Option<&'a str> {
        let index = self.headers.iter().position(|h| h == header)?;
        self.cells.get(index).copied()
    }

    fn cell(&self, header: &str) -> String {
        self.raw(header).map_or_default(word_text)
    }
}

/// The normalized header text, with VTOP's other names for a column folded
/// into the one this parser looks up.
fn header_key(cell_html: &str) -> String {
    let header = normalize_header(cell_html);
    match header.as_str() {
        "class nbr" => "class id".to_string(),
        "s.no" | "sno" | "sr.no" | "sr. no" | "sr no" => "sl.no".to_string(),
        _ => header,
    }
}

fn header_rows(table_html: &str) -> Vec<HeaderRow<'_>> {
    // Header names this parser looks up; a row naming at least two of them
    // is the header, wherever it sits. Banner/title rows above it and
    // repeats of it in the body are not data.
    const KNOWN: [&str; 12] = [
        "class id",
        "faculty",
        "lecture topic",
        "lecture date",
        "lecture day",
        "reference material",
        "sl.no",
        "course code",
        "course title",
        "course type",
        "class group",
        "slot",
    ];
    let mut raw_rows: Vec<(Vec<&str>, &str)> = Vec::new();
    for_each_element(
        table_html,
        |tag, _| tag.eq_ignore_ascii_case("tr"),
        |row| {
            let mut cells = Vec::new();
            for_each_element(
                row.inner,
                |tag, _| tag.eq_ignore_ascii_case("td") || tag.eq_ignore_ascii_case("th"),
                |cell| cells.push(cell.inner),
            );
            if !cells.is_empty() {
                raw_rows.push((cells, row.inner));
            }
        },
    );
    let header_at = raw_rows
        .iter()
        .position(|(cells, _)| {
            cells
                .iter()
                .filter(|cell| KNOWN.contains(&header_key(cell).as_str()))
                .count()
                >= 2
        })
        .unwrap_or(0);
    let Some((header_cells, _)) = raw_rows.get(header_at) else {
        return Vec::new();
    };
    let headers = Rc::new(
        header_cells
            .iter()
            .map(|cell| header_key(cell))
            .collect::<Vec<_>>(),
    );
    raw_rows
        .into_iter()
        .skip(header_at + 1)
        .filter(|(cells, _)| {
            // A repeated header row is not a class or a lecture.
            cells.len() != headers.len()
                || cells
                    .iter()
                    .zip(headers.iter())
                    .any(|(cell, header)| header_key(cell) != *header)
        })
        .map(|(cells, row_inner)| {
            // A row missing trailing cells still counts; lookups of the
            // missing columns read as empty.
            let mut view_args = None;
            for tok in Tags::new(row_inner) {
                if let Tag::Start { name, attrs, .. } = tok
                    && (name.eq_ignore_ascii_case("button") || name.eq_ignore_ascii_case("a"))
                    && let Some(args) = ["onclick", "href"].into_iter().find_map(|attr| {
                        js_call_args(attrs.get_raw(attr)?, "processViewStudentCourseDetail(")
                    })
                {
                    view_args = Some(args);
                    break;
                }
            }
            HeaderRow {
                headers: headers.clone(),
                cells,
                view_args,
            }
        })
        .collect()
}

/// "70435 - Sucharitha M - SENSE" → ("Sucharitha M", "SENSE").
fn split_faculty(value: &str) -> (String, String) {
    let parts: Vec<&str> = value.split(" - ").map(str::trim).collect();
    // Only a numeric first segment is the ERP id. Without it the value
    // is kept verbatim: "Sucharitha M - SENSE" must not read the school
    // as the faculty name.
    let has_id = parts
        .first()
        .is_some_and(|first| !first.is_empty() && first.bytes().all(|b| b.is_ascii_digit()));
    if !has_id {
        return (value.to_string(), String::new());
    }
    match parts.as_slice() {
        [_, middle @ .., school] if !middle.is_empty() => {
            (middle.join(" - "), (*school).to_string())
        }
        [_, name] => ((*name).to_string(), String::new()),
        _ => (value.to_string(), String::new()),
    }
}

/// The first span holds `14-07-2026`; returned as `2026-07-14`.
fn lecture_date(cell_html: &str) -> String {
    let raw = find_first(cell_html, |tag, _| tag.eq_ignore_ascii_case("span"))
        .map_or_else(|| word_text(cell_html), |span| word_text(span.inner));
    let parts: Vec<&str> = raw.split('-').collect();
    match parts.as_slice() {
        [day, month, year] if year.trim().len() == 4 => {
            let parsed = (
                day.trim().parse::<u32>(),
                month.trim().parse::<u32>(),
                year.trim().parse::<u32>(),
            );
            match parsed {
                (Ok(day), Ok(month), Ok(year))
                    if crate::dates::days_in_month(i64::from(year), i64::from(month))
                        .is_some_and(|days| day >= 1 && i64::from(day) <= days) =>
                {
                    format!("{year:04}-{month:02}-{day:02}")
                }
                _ => raw,
            }
        }
        _ => raw,
    }
}

fn materials(cell_html: &str) -> Vec<CourseMaterial> {
    let mut items: Vec<CourseMaterial> = Vec::new();
    for_each_element(
        cell_html,
        |tag, _| tag.eq_ignore_ascii_case("a"),
        |link| {
            if let Some(path) = link.attrs.get_raw("href").and_then(download_path) {
                let label = word_text(link.inner);
                // An icon link and a text link to the same file are one
                // material; keep the label that says something.
                if let Some(seen) = items.iter_mut().find(|item| item.path == path) {
                    if seen.label.is_empty() {
                        seen.label = label;
                    }
                    return;
                }
                items.push(CourseMaterial { label, path });
            }
        },
    );
    items
}

/// `javascript:vtopDownload('downloadPdf/…')` → `downloadPdf/…`.
fn download_path(raw_href: &str) -> Option<String> {
    // Trimmed: a whitespace-only path is no path, and a padded one must
    // still match the `courseSyllabusDownload/` prefix check.
    let path = js_call_args(raw_href, "vtopDownload(")?
        .into_iter()
        .next()?;
    let path = path.trim();
    // The path is fetched with the student's session, so it must stay a
    // relative VTOP path: no scheme, no protocol-relative or absolute
    // URL, no backslashes and no `..` climb out of the download tree.
    // The checks run on the percent-decoded form too: `%2e%2e%2f`,
    // `..%2f` and `%5c` climb just as well once the server decodes them,
    // and `..;` is a path-parameter climb on some servers.
    let decoded = percent_decoded(path);
    let climbs = |candidate: &str| {
        candidate
            .split(['/', '?', '#'])
            .any(|segment| segment == ".." || segment.starts_with("..;"))
    };
    let safe = !path.is_empty()
        && !path.starts_with(['/', '\\'])
        && !decoded.starts_with(['/', '\\'])
        && !path.contains("://")
        && !decoded.contains("://")
        && !path.contains('\\')
        && !decoded.contains('\\')
        && !path.chars().any(char::is_control)
        && !decoded.chars().any(char::is_control)
        && !decoded
            .split('/')
            .next()
            .is_some_and(|first| first.contains(':'))
        && !climbs(path)
        && !climbs(&decoded);
    safe.then(|| path.to_string())
}

/// One pass of `%XX` decoding for the safety checks above. Non-ASCII
/// bytes become the replacement character; only ASCII structure matters.
fn percent_decoded(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes.get(i) == Some(&b'%')
            && let (Some(hi), Some(lo)) = (
                bytes.get(i + 1).and_then(|b| (*b as char).to_digit(16)),
                bytes.get(i + 2).and_then(|b| (*b as char).to_digit(16)),
            )
        {
            let byte = (hi * 16 + lo) as u8;
            out.push(if byte.is_ascii() {
                byte as char
            } else {
                '\u{fffd}'
            });
            i += 3;
        } else {
            // Copy the whole char, not one byte of it.
            let rest = path.get(i..).unwrap_or_default();
            let mut chars = rest.chars();
            match chars.next() {
                Some(ch) => {
                    out.push(ch);
                    i += ch.len_utf8();
                }
                None => break,
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_course_list() {
        let html = r##"<select id="courseCode">
            <option value="" selected="selected">--Choose Course --</option>
            <option value="AP2026272000055">CSE4007 - Digital Image Processing - ETH</option>
            <option value="AP1">ABC1001 - Design - Build - Test - ELA</option>
            <option value="AP2">MAT1001 - Calculus</option>
            </select>"##;
        let data = parse_courses(html, "AP2026272", 0);
        assert_eq!(data.courses.len(), 3);
        assert_eq!(data.courses[2].code, "MAT1001");
        assert_eq!(data.courses[2].title, "Calculus");
        assert_eq!(data.courses[2].course_type, "");
        assert_eq!(data.courses[0].id, "AP2026272000055");
        assert_eq!(data.courses[0].code, "CSE4007");
        assert_eq!(data.courses[0].title, "Digital Image Processing");
        assert_eq!(data.courses[0].course_type, "ETH");
        assert_eq!(data.courses[1].title, "Design - Build - Test");
    }

    #[test]
    fn reads_every_class_of_a_course() {
        let html = r##"<table>
            <tr><td><b>Sl.No.</b></td><td><b>Class Group</b></td><td><b>Course Code</b></td>
              <td><b>Course Title</b></td><td><b>Course Type</b></td><td><b>Class Id</b></td>
              <td><b>Slot</b></td><td><b>Faculty</b></td><td><b>Action</b></td></tr>
            <tr><td>1</td><td>General (Semester)</td><td>CSE4007</td>
              <td>Digital Image Processing</td><td>Embedded Theory</td>
              <td>AP2026272000042</td><td>A1/TA1</td><td>70435 - Sucharitha M - SENSE</td>
              <td><button type="button" onclick="javascript: processViewStudentCourseDetail(&#39;AP2026272&#39;,&#39;70435&#39;,&#39;AP2026272000042&#39;);">View</button></td></tr>
            </table>"##;
        let data = parse_classes(html, "AP2026272", "AP2026272000055", 0);
        assert_eq!(data.classes.len(), 1);
        let class = &data.classes[0];
        assert_eq!(class.class_id, "AP2026272000042");
        assert_eq!(class.erp_id, "70435");
        assert_eq!(class.slot, "A1/TA1");
        assert_eq!(class.faculty, "Sucharitha M");
        assert_eq!(class.faculty_school, "SENSE");
        assert_eq!(class.course_type, "Embedded Theory");
    }

    #[test]
    fn reads_a_lecture_plan() {
        let html = r##"
            <a href="javascript:vtopDownload(&#39;academics/common/allCourseMeterialDownload/1/1/AP2026272/AP2026272000046&#39;)">
              <span></span> Download ALL Materials</a>
            <input type="hidden" id="classId" value="AP2026272000046" />
            <input type="hidden" id="courseId" value="AM_CSE4007_00100" />
            <table><tr><td><b>Class Group</b></td><td><b>Course Code</b></td><td><b>Course Title</b></td>
              <td><b>Course Type</b></td><td><b>Class Id</b></td><td><b>Slot</b></td><td><b>Faculty</b></td></tr>
              <tr><td>General (Semester)</td><td>CSE4007</td><td>Digital Image Processing</td>
              <td>Embedded Theory</td><td>AP2026272000046</td><td>A2+TA2</td>
              <td>70435 - Sucharitha M - SENSE</td></tr></table>
            <a href="javascript:vtopDownload(&#39;academics/common/allCourseMeterialDownload/2/1/AP2026272/AP2026272000046&#39;)">
              Download General Materials</a>
            <table><tr><td>Syllabus</td><td><a href="javascript:vtopDownload(&#39;courseSyllabusDownload/AM_CSE4007_00100/ETH&#39;)"><span>Download</span></a></td></tr></table>
            <table><tr><td><b>Sl.No.</b></td><td><b>Lecture Date</b></td><td><b>Lecture Day</b></td>
              <td><b>Lecture Topic</b></td><td><b>Reference Material</b></td></tr>
              <tr><td>3</td><td><span>17-07-2026</span><br/><span>[17-Jul-2026]</span></td>
                <td>FRI</td><td>Light, Brightness
                  adaption</td>
                <td><p><a class="btn btn-link" href="javascript:vtopDownload(&#39;downloadPdf/AP2026272/AP2026272000046/19/17-07-2026&#39;)"><span>Reference Material I</span></a></p>
                    <p><a class="btn btn-link" href="javascript:vtopDownload(&#39;downloadPdf/AP2026272/AP2026272000046/20/17-07-2026&#39;)"><span>Reference Material II</span></a></p></td></tr>
              <tr><td>6</td><td><span>24-07-2026</span></td><td>FRI</td><td>Perspective Projection</td><td></td></tr>
            </table>
            <a onclick="javascript: coursePlanExcelDownload('AP2026272','AP2026272000046');" href="javascript:void(0);">Download Course Plan</a>"##;
        let data = parse_detail(html, "AP2026272", "70435", 0);
        assert_eq!(data.class.class_id, "AP2026272000046");
        assert_eq!(data.class.faculty, "Sucharitha M");
        assert_eq!(data.class.slot, "A2+TA2");
        assert_eq!(data.course_id, "AM_CSE4007_00100");
        assert!(
            data.all_materials_path
                .ends_with("/1/1/AP2026272/AP2026272000046")
        );
        assert!(
            data.general_materials_path
                .ends_with("/2/1/AP2026272/AP2026272000046")
        );
        assert_eq!(
            data.syllabus_path,
            "courseSyllabusDownload/AM_CSE4007_00100/ETH"
        );
        assert!(data.has_course_plan);
        assert_eq!(data.lectures.len(), 2);
        let lecture = &data.lectures[0];
        assert_eq!(lecture.date, "2026-07-17");
        assert_eq!(lecture.day, "FRI");
        assert_eq!(lecture.topic, "Light, Brightness adaption");
        assert_eq!(lecture.materials.len(), 2);
        assert_eq!(lecture.materials[1].label, "Reference Material II");
        assert_eq!(
            lecture.materials[0].path,
            "downloadPdf/AP2026272/AP2026272000046/19/17-07-2026"
        );
        assert!(data.lectures[1].materials.is_empty());
    }

    #[test]
    fn header_rows_accept_th_headers() {
        let html = r##"
            <table>
              <thead><tr><th>Sl.No.</th><th>Lecture Date</th><th>Lecture Day</th>
                <th>Lecture Topic</th><th>Reference Material</th></tr></thead>
              <tbody><tr><td>1</td><td>17-07-2026</td><td>FRI</td><td>Intro</td><td></td></tr></tbody>
            </table>"##;
        let data = parse_detail(html, "AP2026272", "70435", 0);
        assert_eq!(data.lectures.len(), 1);
        assert_eq!(data.lectures[0].topic, "Intro");

        // A banner row above the header, and the header repeated in the
        // body, do not shift or duplicate the lectures.
        let html = r##"
            <table>
              <tr><td colspan="5">Lecture Plan</td></tr>
              <tr><th>Sl.No.</th><th>Lecture Date</th><th>Lecture Day</th>
                <th>Lecture Topic</th><th>Reference Material</th></tr>
              <tr><td>1</td><td>17-07-2026</td><td>FRI</td><td>Intro</td><td></td></tr>
              <tr><th>Sl.No.</th><th>Lecture Date</th><th>Lecture Day</th>
                <th>Lecture Topic</th><th>Reference Material</th></tr>
              <tr><td>2</td><td>24-07-2026</td><td>FRI</td><td>Next</td><td></td></tr>
            </table>"##;
        let data = parse_detail(html, "AP2026272", "70435", 0);
        assert_eq!(data.lectures.len(), 2);
        assert_eq!(data.lectures[1].topic, "Next");
    }

    #[test]
    fn classes_accept_header_aliases_and_view_links() {
        let call = "processViewStudentCourseDetail(&#39;AP2026272&#39;, &#39;70435&#39;, &#39;AP2026272000042&#39;)";
        for view in [
            format!(r##"<button onclick="{call};">View</button>"##),
            format!(r##"<a href="javascript:void(0)" onclick="{call};">View</a>"##),
            format!(r##"<a href="javascript:{call}">View</a>"##),
        ] {
            for class_id in ["Class Id", "Class Nbr", "CLASS  NBR.", "Class Id:"] {
                let html = format!(
                    r##"<table><tr><th>S.No</th><th>{class_id}</th><th>Slot:</th><th>Faculty.</th><th>Action</th></tr>
                    <tr><td>1</td><td>AP2026272000042</td><td>A1</td><td>70435 - Test Person - SENSE</td><td>{view}</td></tr></table>"##
                );
                let data = parse_classes(&html, "AP2026272", "C", 0);
                assert_eq!(data.classes.len(), 1, "{class_id} {view}");
                let class = &data.classes[0];
                assert_eq!(class.class_id, "AP2026272000042");
                assert_eq!(class.erp_id, "70435");
                assert_eq!(class.slot, "A1");
                assert_eq!(class.faculty, "Test Person");
            }
        }
    }

    #[test]
    fn lectures_accept_serial_header_aliases() {
        for serial in ["Sl.No.", "Sl.No", "S.No", "S.No.", "SL.NO:", "Sr.No.", "Sr. No."] {
            let html = format!(
                "<table><tr><td>{serial}</td><td>Lecture Date</td><td>Lecture Topic.</td></tr>\
                 <tr><td>1</td><td>17-07-2026</td><td>Intro</td></tr></table>"
            );
            let data = parse_detail(&html, "AP2026272", "70435", 0);
            assert_eq!(data.lectures.len(), 1, "{serial}");
            assert_eq!(data.lectures[0].topic, "Intro");
        }
    }

    #[test]
    fn a_class_row_with_empty_ids_is_not_a_class() {
        let html = r##"<table>
            <tr><th>Class Id</th><th>Faculty</th><th>Action</th></tr>
            <tr><td></td><td>70435 - Sucharitha M - SENSE</td>
              <td><button onclick="processViewStudentCourseDetail('AP2026272','','')">View</button></td></tr>
            <tr><td>AP2026272000042</td><td>70435 - Sucharitha M - SENSE</td>
              <td><button onclick="processViewStudentCourseDetail('AP2026272','70435','AP2026272000042')">View</button></td></tr>
            </table>"##;
        let data = parse_classes(html, "AP2026272", "C", 0);
        assert_eq!(data.classes.len(), 1);
        assert_eq!(data.classes[0].class_id, "AP2026272000042");
    }

    #[test]
    fn download_paths_keep_brackets_and_commas() {
        assert_eq!(
            download_path("javascript:vtopDownload(&#39;downloadPdf/a (1), b&amp;c&#39;)"),
            Some("downloadPdf/a (1), b&c".to_string())
        );
        assert_eq!(download_path("javascript:vtopDownload('')"), None);
        assert_eq!(download_path("javascript:vtopDownload('   ')"), None);
        assert_eq!(
            download_path("javascript:vtopDownload(' downloadPdf/a ')"),
            Some("downloadPdf/a".to_string())
        );
        assert_eq!(download_path("javascript:void(0)"), None);
        // Traversal, absolute and scheme paths are not download paths.
        for bad in [
            "javascript:vtopDownload('../../hostel/downloadLeavePass/L1')",
            "javascript:vtopDownload('/vtop/downloadPdf/a')",
            "javascript:vtopDownload('//evil.example/a')",
            "javascript:vtopDownload('https://evil.example/a')",
            "javascript:vtopDownload('downloadPdf/%2e%2e/secret')",
            "javascript:vtopDownload('downloadPdf/%2e%2e%2fsecret')",
            "javascript:vtopDownload('downloadPdf/..%2fsecret')",
            "javascript:vtopDownload('downloadPdf%5c..%5csecret')",
            "javascript:vtopDownload('downloadPdf/..;/secret')",
            "javascript:vtopDownload('%2f%2fevil.example/a')",
        ] {
            assert_eq!(download_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn faculty_without_a_numeric_id_is_kept_verbatim() {
        assert_eq!(
            split_faculty("70435 - Sucharitha M - SENSE"),
            ("Sucharitha M".to_string(), "SENSE".to_string())
        );
        assert_eq!(
            split_faculty("Sucharitha M - SENSE"),
            ("Sucharitha M - SENSE".to_string(), String::new())
        );
        assert_eq!(
            split_faculty("Sucharitha M"),
            ("Sucharitha M".to_string(), String::new())
        );
    }

    #[test]
    fn duplicate_course_options_and_material_links_are_one() {
        let html = r##"<select id="courseCode">
            <option value="AP1">CSE4007 - Digital Image Processing - ETH</option>
            <option value="AP1">CSE4007 - Digital Image Processing - ETH</option>
            </select>"##;
        assert_eq!(parse_courses(html, "S", 0).courses.len(), 1);

        let cell = r##"<a href="javascript:vtopDownload('downloadPdf/a')"></a>
            <a href="javascript:vtopDownload('downloadPdf/a')">Reference Material I</a>"##;
        let items = materials(cell);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].label, "Reference Material I");
    }
}
