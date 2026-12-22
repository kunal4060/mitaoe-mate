//! Academic calendar: the semester's month list and each month's grid.

use super::html::{Tag, Tags, for_each_descendant, for_each_element, js_call_args};
use super::word_text;
use crate::types::CalendarEntry;

/// The `calDate` of every month button on the semester's calendar page
/// (`getDateForSemesterPreview`), e.g. `01-JUL-2026`, in page order.
pub fn parse_calendar_months(html: &str) -> Vec<String> {
    let mut months = Vec::new();
    // Dedup by (year, month), not the raw string: `1-oct-2026` and
    // `01-OCT-2026` are the same month and must not be fetched twice.
    let mut seen: Vec<(u32, u32)> = Vec::new();
    for tok in Tags::new(html) {
        if let Tag::Start { name, attrs, .. } = tok
            && (name.eq_ignore_ascii_case("a") || name.eq_ignore_ascii_case("button"))
            && let Some(onclick) = attrs.get_raw("onclick")
            && onclick.contains("processViewCalendar(")
            && let Some(args) = js_call_args(onclick, "processViewCalendar")
            && let Some(date) = args.into_iter().next()
            && let Some(ym) = month_of(&date)
            && !seen.contains(&ym)
        {
            seen.push(ym);
            months.push(date);
        }
    }
    months
}

/// If `text` is a single outer parenthesized note such as `"(Exam Days)"`,
/// returns the trimmed text inside the parentheses.
fn parenthesized_note(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 1usize;
    for ch in inner.chars() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return None;
                }
            }
            _ => {}
        }
    }
    (depth == 1).then_some(inner.trim())
}

/// The entries of one month page (`processViewCalendar`). [`cal_date`] is
/// the `01-OCT-2026` the page was requested with; the cells only hold the
/// day of the month.
pub fn parse_calendar_month(html: &str, cal_date: &str) -> Vec<CalendarEntry> {
    let Some((year, month)) = month_of(cal_date) else {
        return Vec::new();
    };
    let mut entries: Vec<CalendarEntry> = Vec::new();
    let mut spans: Vec<String> = Vec::new();

    for_each_element(
        html,
        |tag, _| tag.eq_ignore_ascii_case("td"),
        |cell| {
            spans.clear();
            for_each_descendant(
                cell.inner,
                |tag, _| tag.eq_ignore_ascii_case("span"),
                |span| {
                    // A wrapping span's text repeats its children's; only
                    // leaf spans are the day / event / note lines.
                    if Tags::new(span.inner).any(|tok| {
                        matches!(tok, Tag::Start { name, .. } if name.eq_ignore_ascii_case("span"))
                    }) {
                        return;
                    }
                    let text = word_text(span.inner);
                    if !text.is_empty() {
                        spans.push(text);
                    }
                },
            );
            // Digits only: `+5` parses as a number but is no day cell.
            let Some(day) = spans.first().and_then(|day| {
                (!day.is_empty() && day.bytes().all(|b| b.is_ascii_digit()))
                    .then(|| day.parse::<u32>().ok())
                    .flatten()
            }) else {
                return;
            };
            let days = crate::dates::days_in_month(i64::from(year), i64::from(month)).unwrap_or(31);
            if day == 0 || i64::from(day) > days {
                return;
            }
            let date = format!("{year:04}-{month:02}-{day:02}");
            let cell_start = entries.len();
            // After the day: "Kind - Group" events optionally followed by "(Note)".
            for span in spans.get(1..).unwrap_or_default() {
                if let Some(note) = parenthesized_note(span) {
                    if entries.len() > cell_start
                        && let Some(prev) = entries.last_mut()
                        && !note.is_empty()
                    {
                        // A second note line adds to the first, not replaces
                        // or vanishes.
                        if prev.note.is_empty() {
                            prev.note = note.to_string();
                        } else if prev.note != note {
                            prev.note.push(' ');
                            prev.note.push_str(note);
                        }
                    }
                    continue;
                }
                let (kind, group) = span.rsplit_once(" - ").unwrap_or((span.as_str(), ""));
                entries.push(CalendarEntry {
                    date: date.clone(),
                    kind: kind.trim().to_string(),
                    group: group.trim().to_string(),
                    note: String::new(),
                });
            }
        },
    );
    // A duplicated grid (responsive copies of the same month) must not
    // double every event.
    let mut unique: Vec<CalendarEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        let duplicate = unique.iter().any(|seen| {
            seen.date == entry.date
                && seen.kind == entry.kind
                && seen.group == entry.group
                && seen.note == entry.note
        });
        if !duplicate {
            unique.push(entry);
        }
    }
    unique
}

/// (year, month 1-12) of a `01-OCT-2026` calendar date.
pub fn month_of(cal_date: &str) -> Option<(u32, u32)> {
    let mut parts = cal_date.split('-');
    // Digits only: `+1-OCT-+202` parses as numbers but is no VTOP date,
    // and its year would silently become 202.
    let digits = |text: &str| {
        (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse::<u32>().ok())
            .flatten()
    };
    let day = digits(parts.next()?)?;
    let month = crate::dates::parse_month_ascii_ci(parts.next()?)?;
    let year_text = parts.next()?;
    if parts.next().is_some() || year_text.len() != 4 {
        return None;
    }
    let year = digits(year_text)?;
    let days = crate::dates::days_in_month(i64::from(year), i64::from(month))?;
    (day >= 1 && i64::from(day) <= days).then_some((year, month))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_of_reads_vtop_dates() {
        assert_eq!(month_of("01-OCT-2026"), Some((2026, 10)));
        assert_eq!(month_of("01-oct-2026"), Some((2026, 10)));
        assert_eq!(month_of("01-XYZ-2026"), None);
        assert_eq!(month_of(""), None);
        assert_eq!(month_of("99-OCT-2026"), None);
        assert_eq!(month_of("31-FEB-2026"), None);
        assert_eq!(month_of("29-FEB-2028"), Some((2028, 2)));
        assert_eq!(month_of("01-OCT-2026-extra"), None);
        assert_eq!(month_of("xx-OCT-2026"), None);
        assert_eq!(month_of("+1-OCT-+202"), None);
    }

    #[test]
    fn parse_calendar_months_supports_links_buttons_and_quote_styles() {
        let html = r#"
            <a onclick="javascript:processViewCalendar(&#39;01-JUL-2026&#39;);">JUL</a>
            <button type="button" onclick='processViewCalendar("01-AUG-2026")'>AUG</button>
            <button onclick="processViewCalendar(&quot;01-SEP-2026&quot;)">SEP</button>
            <button onclick="processViewCalendar('not-a-date')">BAD</button>
            <div onclick="processViewCalendar('01-OCT-2026')">DIV</div>
            <button onclick="processViewCalendar('1-jul-2026')">JUL again</button>
            <button onclick="processViewCalendar('15-AUG-2026')">AUG again</button>
        "#;
        assert_eq!(
            parse_calendar_months(html),
            vec!["01-JUL-2026", "01-AUG-2026", "01-SEP-2026"]
        );
    }

    #[test]
    fn a_cell_with_two_events_gives_two_entries() {
        let html = "<table><tr><td><span>5</span>\
            <span>Holiday - General (Semester)</span><span>(Holiday)</span>\
            <span>CAT - I - Freshers</span><span>(Exam Days)</span><span>(Bring ID)</span></td>\
            <td><span>5</span><span>Holiday - General (Semester)</span><span>(Holiday)</span>\
            <span>CAT - I - Freshers</span><span>(Exam Days)</span><span>(Bring ID)</span></td></tr></table>";
        let entries = parse_calendar_month(html, "01-AUG-2026");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].date, "2026-08-05");
        assert_eq!(entries[1].kind, "CAT - I");
        assert_eq!(entries[1].group, "Freshers");
        assert_eq!(entries[1].note, "Exam Days Bring ID");
    }

    #[test]
    fn a_signed_day_cell_is_not_a_day() {
        let html = "<table><tr><td><span>+5</span><span>Holiday - General</span></td></tr></table>";
        assert!(parse_calendar_month(html, "01-AUG-2026").is_empty());
    }

    #[test]
    fn handles_stray_empty_spans_and_missing_notes() {
        let html = "<table><tr>\
            <td><span>4</span><span>Instructional Day - General (Semester)</span></td>\
            <td><span class=\"dot\"></span><span>5</span><span>   </span>\
                <span>(Orphan Note)</span>\
                <span>Holiday - General (Semester)</span>\
                <span></span>\
                <span>CAT - I - Freshers</span><span> </span><span>(Exam Days)</span></td>\
        </tr></table>";
        let entries = parse_calendar_month(html, "01-AUG-2026");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].date, "2026-08-04");
        assert_eq!(entries[0].note, "");

        assert_eq!(entries[1].date, "2026-08-05");
        assert_eq!(entries[1].kind, "Holiday");
        assert_eq!(entries[1].group, "General (Semester)");
        assert_eq!(entries[1].note, "");

        assert_eq!(entries[2].date, "2026-08-05");
        assert_eq!(entries[2].kind, "CAT - I");
        assert_eq!(entries[2].group, "Freshers");
        assert_eq!(entries[2].note, "Exam Days");
    }
}
