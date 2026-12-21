//! Notice/News parser (dashboard widget; Announcement and Notifications
//! widgets reuse the row shape via [`parse_notice_rows`]). Recon-verified:
//! entries can carry a "View Attachment" affordance. Mock extraction: see
//! `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{MockRow, mock_rows};
use crate::types::{Notice, NoticeAttachment, NoticesData};

pub const PAGE: &str = "notices";

pub fn parse_notices(html: &str, fetched_at_unix: u64) -> ErpResult<NoticesData> {
    Ok(NoticesData {
        notices: parse_notice_rows(PAGE, html, "notice")?,
        fetched_at_unix,
    })
}

/// Notice rows of one mock kind (`notice`, `announcement`, `notification`).
pub(crate) fn parse_notice_rows(page: &str, html: &str, kind: &str) -> ErpResult<Vec<Notice>> {
    let mut notices = Vec::new();
    for row in mock_rows(page, html, kind)? {
        notices.push(parse_notice_row(page, &row)?);
    }
    Ok(notices)
}

fn parse_notice_row(page: &str, row: &MockRow) -> ErpResult<Notice> {
    let attachment = match (
        row.opt_string("attachment-label"),
        row.opt_string("attachment-url"),
    ) {
        (None, None) => None,
        (label, url) => Some(NoticeAttachment { label, url }),
    };
    Ok(Notice {
        id: row.opt_string("id"),
        title: row.require(page, "title")?.to_string(),
        date: row.opt_string("date"),
        category: row.opt_string("category"),
        body: row.opt_string("body"),
        attachment,
        source: row.opt_string("source"),
        expires_on: row.opt_string("expires"),
    })
}
