//! The mentor (proctor) pages: `proctor/viewProctorDetails`, a table of
//! label/value rows, and `proctor/viewMessagesSendByProctor`, the messages
//! of the last week.

use super::html::{for_each_element, for_each_row_all_cells};
use super::profile::groups;
use super::word_text;
use crate::types::{MentorData, MentorMessage, ProfileField};

pub fn parse_mentor(details_html: &str, messages_html: &str, now_unix: u64) -> MentorData {
    MentorData {
        details: groups(details_html)
            .into_iter()
            .flat_map(|group| group.fields)
            .filter(|field| !is_secret_label(&field.label))
            .collect(),
        messages: parse_messages(messages_html),
        update_time: now_unix,
    }
}

/// A field naming a credential or government id. Its value is never
/// stored or shown, whatever page it turned up on.
fn is_secret_label(label: &str) -> bool {
    // Whole words only: "Secretary" and "Panel" are not secrets.
    label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            [
                "password", "passwd", "aadhaar", "aadhar", "pan", "otp", "secret", "cvv",
            ]
            .iter()
            .any(|secret| word.eq_ignore_ascii_case(secret))
        })
}

/// Each table's first non-empty row names the columns; every later row is a
/// message, kept as heading/cell pairs since ERP's columns are not fixed.
/// With no messages the page has no table.
pub fn parse_messages(html: &str) -> Vec<MentorMessage> {
    let mut messages = Vec::new();
    for_each_element(
        html,
        |tag, _| tag.eq_ignore_ascii_case("table"),
        |table| {
            let mut rows: Vec<Vec<String>> = Vec::new();
            for_each_row_all_cells(table.inner, |_, cells, _| {
                let values: Vec<String> = cells.iter().map(|cell| word_text(cell)).collect();
                if !values.iter().all(String::is_empty) {
                    rows.push(values);
                }
            });
            // A one-cell title row above a wider header row is not the
            // header; taking it as one would turn the real header into a
            // message and label every field with the title.
            if rows.len() > 1
                && rows.first().is_some_and(|r| r.len() == 1)
                && rows.get(1).is_some_and(|r| r.len() > 1)
            {
                rows.remove(0);
            }
            let mut rows = rows.into_iter();
            let Some(heading_row) = rows.next() else {
                return;
            };
            for values in rows {
                if values == heading_row {
                    // The header repeated in the body is not a message.
                    continue;
                }
                let width = heading_row.len().max(values.len());
                let mut values = values.into_iter();
                let fields = (0..width)
                    .map(|index| ProfileField {
                        label: heading_row.get(index).cloned().unwrap_or_default(),
                        value: values.next().unwrap_or_default(),
                    })
                    .filter(|field| !is_secret_label(&field.label))
                    .collect();
                messages.push(MentorMessage { fields });
            }
        },
    );
    messages
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_details_and_messages() {
        let details = r#"<table><tr><td> Faculty ID</td><td>10001</td><td rowspan="9"><img src="a.png"></td></tr>
            <tr><td>Faculty Email</td><td>a@mitaoe.ac.in</td></tr></table>"#;
        let messages = r#"<table><tr><th>Sl.No</th><th>Message</th><th>Sent On</th></tr>
            <tr><td>1</td><td>Meet me  at noon</td><td>27-Oct-2026</td></tr></table>"#;
        let data = parse_mentor(details, messages, 0);
        assert_eq!(data.details.len(), 2);
        assert_eq!(data.details[0].label, "Faculty ID");
        assert_eq!(data.details[1].value, "a@mitaoe.ac.in");
        assert_eq!(data.messages.len(), 1);
        assert_eq!(data.messages[0].fields[1].label, "Message");
        assert_eq!(data.messages[0].fields[1].value, "Meet me at noon");
    }

    #[test]
    fn secret_fields_are_never_kept() {
        let details = r#"<table>
            <tr><td>Faculty ID</td><td>10001</td></tr>
            <tr><td>Password</td><td>xxxx</td></tr>
            <tr><td>Aadhaar Number</td><td>xxxx</td></tr>
            <tr><td>PAN Card</td><td>xxxx</td></tr>
            <tr><td>Secretary</td><td>Ms. Rao</td></tr></table>"#;
        let messages = r#"<table><tr><th>Message</th><th>OTP</th></tr>
            <tr><td>Hello</td><td>xxxx</td></tr></table>"#;
        let data = parse_mentor(details, messages, 0);
        let labels: Vec<&str> = data.details.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(labels, ["Faculty ID", "Secretary"]);
        assert_eq!(data.messages[0].fields.len(), 1);
        assert_eq!(data.messages[0].fields[0].value, "Hello");
    }

    #[test]
    fn no_messages_is_empty() {
        let html = "<h3>No Messages Sent by Mentee/Faculty Adviser</h3>";
        assert!(parse_messages(html).is_empty());
    }

    fn pairs(html: &str) -> Vec<Vec<(String, String)>> {
        parse_messages(html)
            .into_iter()
            .map(|message| {
                message
                    .fields
                    .into_iter()
                    .map(|field| (field.label, field.value))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn mixed_th_and_td_cells_keep_document_order() {
        let html = "<table><tr><td>Sl.No</td><th>Message</th><td>Sent On</td></tr>\
            <tr><td>1</td><td>Hello</td><th>27-Oct-2026</th></tr></table>";
        let expected = [
            ("Sl.No", "1"),
            ("Message", "Hello"),
            ("Sent On", "27-Oct-2026"),
        ]
        .map(|(label, value)| (label.to_string(), value.to_string()));
        assert_eq!(pairs(html), [expected]);
    }

    #[test]
    fn a_title_row_and_a_repeated_header_are_not_messages() {
        let html = "<table><tr><td>Messages</td></tr>\
            <tr><th>Message</th><th>Sent On</th></tr>\
            <tr><td>Hello</td><td>27-Oct-2026</td></tr>\
            <tr><th>Message</th><th>Sent On</th></tr>\
            <tr><td>Again</td><td>28-Oct-2026</td></tr></table>";
        let expected = [
            [("Message", "Hello"), ("Sent On", "27-Oct-2026")],
            [("Message", "Again"), ("Sent On", "28-Oct-2026")],
        ]
        .map(|row| row.map(|(label, value)| (label.to_string(), value.to_string())));
        assert_eq!(pairs(html), expected);
    }

    #[test]
    fn empty_rows_before_the_header_are_skipped() {
        let html = "<table><tr></tr><tr><td> </td><td>&nbsp;</td></tr>\
            <tr><th>Message</th><th>Sent On</th></tr><tr><td></td><td></td></tr>\
            <tr><td>Hello</td><td>27-Oct-2026</td></tr></table>";
        let expected = [("Message", "Hello"), ("Sent On", "27-Oct-2026")]
            .map(|(label, value)| (label.to_string(), value.to_string()));
        assert_eq!(pairs(html), [expected]);
    }
}
