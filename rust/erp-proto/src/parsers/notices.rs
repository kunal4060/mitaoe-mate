//! Notices page parser. Mock-fixture stage: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::mock_rows;
use crate::types::{Notice, NoticesData};

pub const PAGE: &str = "notices";

pub fn parse_notices(html: &str, fetched_at_unix: u64) -> ErpResult<NoticesData> {
    let mut notices = Vec::new();
    for row in mock_rows(PAGE, html, "notice")? {
        notices.push(Notice {
            id: row.opt_string("id"),
            title: row.require(PAGE, "title")?.to_string(),
            date: row.opt_string("date"),
            category: row.opt_string("category"),
            body: row.opt_string("body"),
            link: row.opt_string("link"),
            source: row.opt_string("source"),
            expires_on: row.opt_string("expires"),
        });
    }
    Ok(NoticesData {
        notices,
        fetched_at_unix,
    })
}
