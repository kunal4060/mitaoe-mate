//! Extraction helpers for the MOCK fixture format only.
//!
//! Fixtures tag each data row as e.g.
//! `<tr data-mock-row="attendance" data-code="MOCK101" data-held="40">`.
//! These helpers pull those rows/attributes out with plain string scanning
//! (no HTML parser dependency at mock stage). They are deleted and replaced
//! by real-layout extraction after ERP recon; nothing outside `parsers/`
//! may depend on them.

use crate::error::{ErpError, ErpResult};

/// One mock row: its `data-*` attributes (without the `data-` prefix).
pub(crate) struct MockRow {
    attrs: Vec<(String, String)>,
}

impl MockRow {
    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    }

    pub(crate) fn require(&self, page: &str, key: &str) -> ErpResult<&str> {
        self.get(key)
            .ok_or_else(|| ErpError::layout(page, format!("mock row missing data-{key}")))
    }

    pub(crate) fn u32_field(&self, page: &str, key: &str) -> ErpResult<u32> {
        let raw = self.require(page, key)?;
        raw.trim()
            .parse::<u32>()
            .map_err(|_| ErpError::layout(page, format!("data-{key} is not a count: {raw:?}")))
    }

    pub(crate) fn opt_f32(&self, page: &str, key: &str) -> ErpResult<Option<f32>> {
        match self.get(key) {
            None => Ok(None),
            Some(raw) => raw
                .trim()
                .parse::<f32>()
                .map(Some)
                .map_err(|_| ErpError::layout(page, format!("data-{key} is not a number: {raw:?}"))),
        }
    }

    pub(crate) fn opt_i64(&self, page: &str, key: &str) -> ErpResult<Option<i64>> {
        match self.get(key) {
            None => Ok(None),
            Some(raw) => raw
                .trim()
                .parse::<i64>()
                .map(Some)
                .map_err(|_| ErpError::layout(page, format!("data-{key} is not an integer: {raw:?}"))),
        }
    }

    pub(crate) fn opt_string(&self, key: &str) -> Option<String> {
        self.get(key).map(str::to_string)
    }
}

/// All rows tagged `data-mock-row="<kind>"`. Errors when the page carries no
/// mock marker at all, which is how an unrecognised (real) layout fails.
pub(crate) fn mock_rows(page: &str, html: &str, kind: &str) -> ErpResult<Vec<MockRow>> {
    if !html.contains("MOCK FIXTURE") {
        return Err(ErpError::layout(
            page,
            "no recognised layout (mock marker absent; ERP recon pending)",
        ));
    }
    let needle = format!("data-mock-row=\"{kind}\"");
    let mut rows = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find(&needle) {
        let after = rest.get(pos..).unwrap_or_default();
        // The row's tag ends at the next '>'; attributes live inside it.
        let tag_end = after.find('>').unwrap_or(after.len());
        let tag = after.get(..tag_end).unwrap_or_default();
        rows.push(MockRow {
            attrs: parse_attrs(tag),
        });
        rest = after.get(tag_end..).unwrap_or_default();
    }
    Ok(rows)
}

/// A page-level mock attribute, e.g. `<body data-mock-semester="Sem 5">`.
pub(crate) fn mock_page_attr(html: &str, key: &str) -> Option<String> {
    let needle = format!("data-mock-{key}=\"");
    let start = html.find(&needle)? + needle.len();
    let tail = html.get(start..)?;
    let end = tail.find('"')?;
    let value = tail.get(..end)?;
    if value.is_empty() {
        None
    } else {
        Some(decode_entities(value))
    }
}

/// `data-key="value"` pairs from one tag, keys without the `data-` prefix.
fn parse_attrs(tag: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut rest = tag;
    while let Some(pos) = rest.find("data-") {
        let after = rest.get(pos + "data-".len()..).unwrap_or_default();
        let Some(eq) = after.find("=\"") else { break };
        let key = after.get(..eq).unwrap_or_default();
        let value_start = eq + 2;
        let Some(tail) = after.get(value_start..) else {
            break;
        };
        let Some(end) = tail.find('"') else { break };
        let value = tail.get(..end).unwrap_or_default();
        if !key.is_empty() && !key.contains(char::is_whitespace) {
            attrs.push((key.to_string(), decode_entities(value)));
        }
        rest = tail.get(end..).unwrap_or_default();
    }
    attrs
}

fn decode_entities(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// `HH:MM` (24h) to minutes since midnight; `None` when malformed.
pub(crate) fn parse_hhmm(raw: &str) -> Option<u16> {
    let (h, m) = raw.trim().split_once(':')?;
    let hours: u16 = h.parse().ok()?;
    let mins: u16 = m.parse().ok()?;
    if hours > 23 || mins > 59 {
        return None;
    }
    Some(hours * 60 + mins)
}
