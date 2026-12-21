//! Extraction helpers for the MOCK fixture format only.
//!
//! Fixtures tag each data row as e.g.
//! `<tr data-mock-row="attendance" data-code="MOCK101" data-total="40">`.
//! These helpers pull those rows/attributes out with plain string scanning
//! (no HTML parser dependency at mock stage). They are deleted and replaced
//! by real-layout extraction once captured (redacted) ERP pages are in the
//! repo; nothing outside `parsers/` may depend on them. Recon verified the
//! ERP's structure and columns, not its HTML — so fixtures encode the
//! verified columns with invented values, and a body without the mock
//! marker still fails as an unrecognised layout rather than parsing empty.

use crate::error::{ErpError, ErpResult};
use crate::types::{LabelValue, RecordRow};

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

    pub(crate) fn i64_field(&self, page: &str, key: &str) -> ErpResult<i64> {
        let raw = self.require(page, key)?;
        raw.trim()
            .parse::<i64>()
            .map_err(|_| ErpError::layout(page, format!("data-{key} is not an integer: {raw:?}")))
    }

    pub(crate) fn opt_f32(&self, page: &str, key: &str) -> ErpResult<Option<f32>> {
        match self.get(key) {
            None => Ok(None),
            Some(raw) => parse_non_negative_f32(raw)
                .map(Some)
                .ok_or_else(|| {
                    ErpError::layout(page, format!("data-{key} is not a number: {raw:?}"))
                }),
        }
    }

    pub(crate) fn opt_i64(&self, page: &str, key: &str) -> ErpResult<Option<i64>> {
        match self.get(key) {
            None => Ok(None),
            Some(raw) => raw.trim().parse::<i64>().map(Some).map_err(|_| {
                ErpError::layout(page, format!("data-{key} is not an integer: {raw:?}"))
            }),
        }
    }

    /// Boolean flag attribute: absent/`false`/`no`/`0` = false,
    /// `true`/`yes`/`1` = true, anything else is a layout error.
    pub(crate) fn bool_field(&self, page: &str, key: &str) -> ErpResult<bool> {
        match self.get(key) {
            None => Ok(false),
            Some(raw) => parse_bool(page, key, raw),
        }
    }

    pub(crate) fn opt_string(&self, key: &str) -> Option<String> {
        self.get(key).map(str::to_string)
    }

    /// Generic label/value fields from `data-fields="Label=Value;Label2=V2"`.
    /// Used by pages whose columns recon did not verify.
    pub(crate) fn fields(&self) -> Vec<LabelValue> {
        parse_fields(self.get("fields"))
    }
}

/// Percent/credits/marks/SGPA values: finite and non-negative. Rust's
/// parser happily accepts `NaN`/`inf`/negatives, none of which a page
/// may print for these columns.
fn parse_non_negative_f32(raw: &str) -> Option<f32> {
    raw.trim()
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

fn parse_bool(page: &str, key: &str, raw: &str) -> ErpResult<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "1" => Ok(true),
        "false" | "no" | "0" => Ok(false),
        _ => Err(ErpError::layout(
            page,
            format!("data-{key} is not a boolean: {raw:?}"),
        )),
    }
}

/// `Label=Value;Label2=Value2` (mock encoding for generic rows/sections).
pub(crate) fn parse_fields(raw: Option<&str>) -> Vec<LabelValue> {
    let Some(raw) = raw else { return Vec::new() };
    raw.split(';')
        .filter_map(|part| {
            let (label, value) = part.split_once('=')?;
            let label = label.trim();
            if label.is_empty() {
                return None;
            }
            Some(LabelValue {
                label: label.to_string(),
                value: value.trim().to_string(),
            })
        })
        .collect()
}

/// Generic record rows of one mock kind, status lifted out.
pub(crate) fn mock_record_rows(page: &str, html: &str, kind: &str) -> ErpResult<Vec<RecordRow>> {
    // A generic row with no fields is layout drift, not an empty record
    // to render as a blank card.
    mock_rows(page, html, kind)?
        .iter()
        .map(|row| {
            let fields = row.fields();
            if fields.is_empty() {
                Err(ErpError::layout(
                    page,
                    format!("mock {kind} row has no data-fields"),
                ))
            } else {
                Ok(RecordRow::new(fields))
            }
        })
        .collect()
}

/// All rows tagged `data-mock-row="<kind>"`. Errors when the page carries no
/// mock marker at all, which is how an unrecognised (real) layout fails.
pub(crate) fn mock_rows(page: &str, html: &str, kind: &str) -> ErpResult<Vec<MockRow>> {
    if !html.contains("MOCK FIXTURE") {
        return Err(ErpError::layout(
            page,
            "no recognised layout (mock marker absent; real-layout extraction pending)",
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

pub(crate) fn mock_page_f32(page: &str, html: &str, key: &str) -> ErpResult<Option<f32>> {
    match mock_page_attr(html, key) {
        None => Ok(None),
        Some(raw) => parse_non_negative_f32(&raw).map(Some).ok_or_else(|| {
            ErpError::layout(page, format!("data-mock-{key} is not a number: {raw:?}"))
        }),
    }
}

pub(crate) fn mock_page_u32(page: &str, html: &str, key: &str) -> ErpResult<Option<u32>> {
    match mock_page_attr(html, key) {
        None => Ok(None),
        Some(raw) => raw.trim().parse::<u32>().map(Some).map_err(|_| {
            ErpError::layout(page, format!("data-mock-{key} is not a count: {raw:?}"))
        }),
    }
}

pub(crate) fn mock_page_bool(page: &str, html: &str, key: &str) -> ErpResult<bool> {
    match mock_page_attr(html, key) {
        None => Ok(false),
        Some(raw) => parse_bool(page, key, &raw),
    }
}

/// Validates the mock marker for pages whose data rides on page attributes
/// or which are legitimately empty (Result/Marks Details, Admit Card).
pub(crate) fn require_mock_marker(page: &str, html: &str) -> ErpResult<()> {
    let _ = mock_rows(page, html, "__marker_check__")?;
    Ok(())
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
    // `&amp;` last: decoding it first double-decodes `&amp;lt;` to `<`
    // instead of the literal text `&lt;`.
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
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

/// Derives (start, end) minutes from a slot label like `09:00-10:00` or
/// `09:00 - 10:00`. A named slot (`Slot 1`) yields `(None, None)` — the
/// verbatim label is always kept by the caller.
pub(crate) fn parse_slot_range(label: &str) -> (Option<u16>, Option<u16>) {
    let Some((start, end)) = label.split_once('-') else {
        return (None, None);
    };
    (parse_hhmm(start), parse_hhmm(end))
}
