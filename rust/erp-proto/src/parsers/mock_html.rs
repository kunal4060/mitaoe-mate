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

/// Largest body a parser will scan. A hostile/broken ERP response must
/// not force unbounded allocation in string scanning or row vectors.
/// Deliberately the transport page cap itself, not a smaller number:
/// the post-login dashboard exceeds the old 4 MiB cap, so a parser cap
/// below [`crate::http::MAX_RESPONSE_BODY_BYTES`] would accept the
/// body (and its session cookies) at transport, then reject the very
/// page login just fetched. Tying the two constants together keeps
/// them from drifting apart again; the row/attr/field budgets below
/// still bound what a cap-sized body can materialise.
pub(crate) const MAX_BODY_BYTES: usize = crate::http::MAX_RESPONSE_BODY_BYTES;
/// Most rows a parser will materialise across one page parse, all row
/// kinds combined (see [`PageBudget`]).
pub(crate) const MAX_ROWS: usize = 10_000;
/// Most `data-*` attributes on one row tag (real rows print a handful
/// of columns). Without this, one tag in a 16 MiB body can carry
/// ~1.6M tiny attributes and force hundreds of thousands of pairs of
/// `String` allocations.
pub(crate) const MAX_ATTRS_PER_ROW: usize = 64;
/// Most attributes materialised across one page parse, all rows
/// combined — the per-row cap alone still allows 10k x 64.
pub(crate) const MAX_TOTAL_ATTRS: usize = 100_000;
/// Longest attribute key / value, in bytes. A notice body is the
/// longest legitimate value and is far below this.
pub(crate) const MAX_ATTR_KEY_BYTES: usize = 64;
pub(crate) const MAX_ATTR_VALUE_BYTES: usize = 64 * 1024;
/// Most `Label=Value` fields in one generic row/section.
pub(crate) const MAX_FIELDS: usize = 256;
/// Most generic fields materialised across one page parse, all rows
/// and sections combined (see [`PageBudget`]).
pub(crate) const MAX_TOTAL_FIELDS: usize = 100_000;

/// Shared materialisation budget for ONE page parse: total rows
/// ([`MAX_ROWS`]), total row attributes ([`MAX_TOTAL_ATTRS`]) and total
/// generic fields ([`MAX_TOTAL_FIELDS`]) across every row kind the page
/// parser scans.
///
/// Every `mock_rows` / `mock_record_rows` / `parse_fields` /
/// [`MockRow::fields`] call takes `&mut PageBudget` — there is
/// deliberately no budget-free variant, so a parser that scans several
/// kinds from one body (dashboard: ten kinds) or expands generic
/// fields per row (admit card, detail sections, …) cannot reset the
/// caps per call and retain multiples of them. The page-entry parser
/// creates one budget and threads it through every scan; shared row
/// helpers take it as a parameter. Charges land BEFORE the allocation
/// they bound, and exceeding a cap is the same layout error the
/// per-call caps always produced — never a panic, never silent
/// truncation of retained data.
#[derive(Default)]
pub(crate) struct PageBudget {
    rows: usize,
    attrs: usize,
    fields: usize,
}

impl PageBudget {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    fn charge_row(&mut self, page: &str, kind: &str) -> ErpResult<()> {
        if self.rows >= MAX_ROWS {
            return Err(ErpError::layout(
                page,
                format!(
                    "more than {MAX_ROWS} rows on one page ({kind}) — refusing unbounded parse"
                ),
            ));
        }
        self.rows += 1;
        Ok(())
    }

    fn charge_attr(&mut self, page: &str) -> ErpResult<()> {
        if self.attrs >= MAX_TOTAL_ATTRS {
            return Err(ErpError::layout(
                page,
                format!(
                    "more than {MAX_TOTAL_ATTRS} row attributes on one page — refusing unbounded parse"
                ),
            ));
        }
        self.attrs += 1;
        Ok(())
    }

    fn charge_field(&mut self, page: &str) -> ErpResult<()> {
        if self.fields >= MAX_TOTAL_FIELDS {
            return Err(ErpError::layout(
                page,
                format!(
                    "more than {MAX_TOTAL_FIELDS} generic fields on one page — refusing unbounded parse"
                ),
            ));
        }
        self.fields += 1;
        Ok(())
    }
}

/// True only for a body that *opens* as a fixture: optional doctype,
/// then the `<!-- MOCK FIXTURE … -->` comment. The phrase anywhere
/// else — a notice title, a remark cell, a script string on a real
/// ERP page — is page text, never a licence to serve mock rows as
/// real data.
pub(crate) fn has_mock_marker(html: &str) -> bool {
    let mut rest = html.trim_start_matches('\u{feff}').trim_start();
    if rest
        .get(..9)
        .is_some_and(|head| head.eq_ignore_ascii_case("<!doctype"))
    {
        let Some(end) = rest.find('>') else {
            return false;
        };
        rest = rest.get(end + 1..).unwrap_or_default().trim_start();
    }
    let Some(rest) = rest.strip_prefix("<!--") else {
        return false;
    };
    let rest = rest.trim_start();
    rest.strip_prefix("MOCK FIXTURE")
        .is_some_and(|tail| !tail.starts_with(|c: char| c.is_ascii_alphanumeric()))
}

/// A raw attribute *name* shortened for an error message. Values are
/// never echoed: layout errors are displayed/logged, and a drifted
/// page must not pour a sensitive cell into them.
pub(crate) fn short(raw: &str) -> String {
    const MAX_CHARS: usize = 64;
    // Take MAX+1 chars instead of counting the whole (page-controlled)
    // value just to decide whether to truncate it.
    // Raw controls must not reach logs through an error message.
    let mut head: String = raw
        .chars()
        .take(MAX_CHARS + 1)
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect();
    if head.chars().count() <= MAX_CHARS {
        head
    } else {
        head.pop();
        format!("{head}…")
    }
}

/// One `data-*` attribute of a mock row (key without the `data-`
/// prefix), in both spellings the page can carry: the raw value as
/// printed, and — only when it differs — its entity-decoded form.
/// Text/identity fields read the decoded form (a code printed
/// `MOCK&#51;01` is the same course as `MOCK301`); typed scalar
/// fields (counts, amounts, percents, booleans) validate the raw
/// form, because an entity-encoded count (`&#51;`) is not a plain
/// printed count — decoding it would invent a number the page
/// never printed, and the assignments parser already refuses it
/// on exactly that ground. The two must agree, so the split lives
/// here in the shared helper, not per parser.
struct MockAttr {
    key: String,
    raw: String,
    decoded: Option<String>,
}

impl MockAttr {
    fn text(&self) -> &str {
        self.decoded.as_deref().unwrap_or(&self.raw)
    }
}

/// One mock row: its `data-*` attributes (without the `data-` prefix).
pub(crate) struct MockRow {
    attrs: Vec<MockAttr>,
}

impl MockRow {
    /// A text/identity field: entity-decoded (see [`MockAttr`]).
    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|attr| attr.key == key)
            // Trimmed, like a query argument and a page attribute:
            // a padded course code/name must not disagree with the
            // trimmed form the cache path and popup identity key on.
            // Whitespace-only is absent, not a value: a required
            // field printed blank is drift, an optional one is `None`.
            .map(|attr| attr.text().trim())
            .filter(|v| !v.is_empty())
    }

    /// A typed scalar field's value as printed, never
    /// entity-decoded (see [`MockAttr`]). Blank is absent, exactly
    /// as in [`MockRow::get`]; an entity-encoded blank (`&#32;`)
    /// is not blank — it is a present value the scalar parser
    /// then refuses, never a silently absent field.
    fn get_raw(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|attr| attr.key == key)
            .map(|attr| attr.raw.trim())
            .filter(|v| !v.is_empty())
    }

    fn require_raw(&self, page: &str, key: &str) -> ErpResult<&str> {
        self.get_raw(key)
            .ok_or_else(|| ErpError::layout(page, format!("mock row missing data-{key}")))
    }

    pub(crate) fn require(&self, page: &str, key: &str) -> ErpResult<&str> {
        self.get(key)
            .ok_or_else(|| ErpError::layout(page, format!("mock row missing data-{key}")))
    }

    /// A required identity field (a course code): present, and free of
    /// control characters. The code keys the popup request and the
    /// cache path, and `Query::require_arg` already refuses controls
    /// there — storing one here would file the row under an identity
    /// no later fetch may use, and pour raw controls into logs via
    /// `Debug`. The value itself is never echoed in the error.
    pub(crate) fn require_identity(&self, page: &str, key: &str) -> ErpResult<&str> {
        let value = self.require(page, key)?;
        check_identity(page, &format!("data-{key}"), value)?;
        Ok(value)
    }

    pub(crate) fn u32_field(&self, page: &str, key: &str) -> ErpResult<u32> {
        let raw = self.require_raw(page, key)?;
        parse_count(raw).ok_or_else(|| ErpError::layout(page, format!("data-{key} is not a count")))
    }

    pub(crate) fn i64_field(&self, page: &str, key: &str) -> ErpResult<i64> {
        let raw = self.require_raw(page, key)?;
        parse_integer(raw)
            .ok_or_else(|| ErpError::layout(page, format!("data-{key} is not an integer")))
    }

    pub(crate) fn opt_f32(&self, page: &str, key: &str) -> ErpResult<Option<f32>> {
        match self.get_raw(key) {
            None => Ok(None),
            Some(raw) => parse_non_negative_f32(raw)
                .map(Some)
                .ok_or_else(|| ErpError::layout(page, format!("data-{key} is not a number"))),
        }
    }

    pub(crate) fn opt_i64(&self, page: &str, key: &str) -> ErpResult<Option<i64>> {
        match self.get_raw(key) {
            None => Ok(None),
            Some(raw) => parse_integer(raw)
                .map(Some)
                .ok_or_else(|| ErpError::layout(page, format!("data-{key} is not an integer"))),
        }
    }

    /// Boolean flag attribute: absent/`false`/`no`/`0` = false,
    /// `true`/`yes`/`1` = true, anything else is a layout error.
    pub(crate) fn bool_field(&self, page: &str, key: &str) -> ErpResult<bool> {
        match self.get_raw(key) {
            None => Ok(false),
            Some(raw) => parse_bool(raw)
                .ok_or_else(|| ErpError::layout(page, format!("data-{key} is not a boolean"))),
        }
    }

    pub(crate) fn opt_string(&self, key: &str) -> Option<String> {
        self.get(key).map(str::to_string)
    }

    /// Generic label/value fields from `data-fields="Label=Value;Label2=V2"`.
    /// Used by pages whose columns recon did not verify.
    pub(crate) fn fields(&self, page: &str, budget: &mut PageBudget) -> ErpResult<Vec<LabelValue>> {
        parse_fields(page, self.get("fields"), budget)
    }
}

/// Identity fields (course codes) carry no control characters; see
/// [`MockRow::require_identity`]. `field` names the attribute for the
/// error, never the page-controlled value.
fn check_identity(page: &str, field: &str, value: &str) -> ErpResult<()> {
    if value.chars().any(char::is_whitespace) {
        return Err(ErpError::layout(
            page,
            format!("{field} identity contains whitespace"),
        ));
    }
    if value.chars().any(char::is_control) {
        return Err(ErpError::layout(
            page,
            format!("{field} identity contains control characters"),
        ));
    }
    Ok(())
}

/// A count as the ERP prints it: plain decimal digits only. Rust's
/// parser also accepts a leading `+` (`+40`), which no ERP count
/// column prints — that shape is a drifted column (an id, a signed
/// delta), not a count to store. Overflow still fails the parse.
fn parse_count(raw: &str) -> Option<u32> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// An integer amount (paise) as the ERP prints it: plain decimal
/// digits with an optional leading `-` for the signed columns
/// (balance/total-due credit). A leading `+` is drift, exactly as
/// in [`parse_count`]; overflow still fails the parse.
fn parse_integer(raw: &str) -> Option<i64> {
    let text = raw.trim();
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Percent/credits/marks/SGPA values: finite and non-negative, in the
/// plain decimal shape the ERP prints (`85`, `85.0`, `.5`). Rust's
/// parser happily accepts `NaN`/`inf`/negatives — and scientific
/// notation (`1e2` = 100) and a leading `+`, none of which a page may
/// print for these columns: an exponent shape is a drifted column
/// (an id or a phone number), not a percent to store at face value.
fn parse_non_negative_f32(raw: &str) -> Option<f32> {
    let text = raw.trim();
    if !is_plain_decimal(text) {
        return None;
    }
    text.parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        // `-0` parses to -0.0, which passes `>= 0.0` but would store
        // and render as a negative zero mark/SGPA; normalise it.
        .map(|value| if value == 0.0 { 0.0 } else { value })
}

/// `-?digits[.digits]`, `-?.digits` or `-?digits.` — one optional
/// dot, digits on at least one side, no sign-plus, no exponent.
fn is_plain_decimal(text: &str) -> bool {
    let text = text.strip_prefix('-').unwrap_or(text);
    let (int_part, frac_part) = match text.split_once('.') {
        Some((int_part, frac_part)) => (int_part, Some(frac_part)),
        None => (text, None),
    };
    let digits_only = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    match frac_part {
        None => !int_part.is_empty() && digits_only(int_part),
        Some(frac_part) => {
            digits_only(int_part)
                && digits_only(frac_part)
                && !(int_part.is_empty() && frac_part.is_empty())
        }
    }
}

fn parse_bool(raw: &str) -> Option<bool> {
    let text = raw.trim();
    if ["true", "yes", "1"]
        .iter()
        .any(|v| text.eq_ignore_ascii_case(v))
    {
        Some(true)
    } else if ["false", "no", "0"]
        .iter()
        .any(|v| text.eq_ignore_ascii_case(v))
    {
        Some(false)
    } else {
        None
    }
}

/// `Label=Value;Label2=Value2` (mock encoding for generic rows/sections).
/// A malformed part is layout drift, never silently dropped data: a
/// generic row is the only copy of that tab's columns.
pub(crate) fn parse_fields(
    page: &str,
    raw: Option<&str>,
    budget: &mut PageBudget,
) -> ErpResult<Vec<LabelValue>> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    if raw.len() > MAX_ATTR_VALUE_BYTES {
        return Err(ErpError::layout(
            page,
            format!("generic fields exceed {MAX_ATTR_VALUE_BYTES} byte parser cap"),
        ));
    }
    let mut fields = Vec::new();
    for part in raw.split(';') {
        if part.trim().is_empty() {
            continue;
        }
        if fields.len() >= MAX_FIELDS {
            return Err(ErpError::layout(
                page,
                format!("more than {MAX_FIELDS} generic fields — refusing unbounded parse"),
            ));
        }
        let Some((label, value)) = part.split_once('=') else {
            return Err(ErpError::layout(
                page,
                "generic field has no '='".to_string(),
            ));
        };
        let label = label.trim();
        if label.is_empty() {
            return Err(ErpError::layout(page, "generic field has an empty label"));
        }
        if label.chars().any(char::is_control) || value.chars().any(char::is_control) {
            return Err(ErpError::layout(
                page,
                "generic field contains control characters",
            ));
        }
        // Page-total cap, charged before allocating the pair: per-row
        // MAX_FIELDS alone lets ~15.6k rows x 256 fields materialise
        // ~3.9M LabelValues from one 16 MiB body.
        budget.charge_field(page)?;
        fields.push(LabelValue {
            label: label.to_string(),
            value: value.trim().to_string(),
        });
    }
    Ok(fields)
}

/// Generic record rows of one mock kind, status lifted out.
pub(crate) fn mock_record_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<RecordRow>> {
    // A generic row with no fields is layout drift, not an empty record
    // to render as a blank card. The page-total field cap is enforced
    // inside `fields` via the shared budget, before each allocation.
    let mut records = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        let fields = row.fields(page, budget)?;
        // Labels with every value blank are the same blank card as no
        // fields at all (`Status=;Course=`), not a record: whitespace
        // is absent everywhere else in this module.
        if fields.iter().all(|field| field.value.trim().is_empty()) {
            return Err(ErpError::layout(
                page,
                format!("mock {kind} row has no data-fields"),
            ));
        }
        records.push(RecordRow::new(fields));
    }
    Ok(records)
}

/// True when the needle at `index` is the attribute it names. The
/// attribute NAME matches ASCII-case-insensitively (HTML attribute
/// names are case-insensitive, so `DATA-MOCK-ROW="x"` is the row
/// marker, exactly as `raw_text_element` already treats tag names);
/// the `="value"` remainder matches exactly, because the value (row
/// kind) is case-sensitive data. Whether `index` is an
/// attribute-name position at all is the caller's phase check — a
/// preceding-whitespace test must NOT be added here: an attribute
/// may start immediately after a quoted value
/// (`data-x="v"data-mock-row="x"`, a parse error a browser still
/// reads as two attributes) or after a stray solidus
/// (`<tr/data-mock-row="x">`), and requiring whitespace silently
/// dropped those rows/page attributes as if absent.
fn needle_at(bytes: &[u8], index: usize, needle_name: &str, needle_rest: &str) -> bool {
    bytes
        .get(index..index + needle_name.len())
        .is_some_and(|name| name.eq_ignore_ascii_case(needle_name.as_bytes()))
        && bytes
            .get(index + needle_name.len()..)
            .is_some_and(|tail| tail.starts_with(needle_rest.as_bytes()))
}

/// HTML whitespace (tab, LF, FF, CR, space). Vertical tab is not
/// HTML whitespace: a browser reads `<tr\x0bdata-mock-row=…>` as one
/// tag name, so the needle after it is not an attribute, and
/// `parse_attrs` must not split attributes on it either.
fn is_html_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0c | b'\r')
}

/// Tag/quote context while scanning for an attribute needle. A
/// whitespace boundary alone is not enough: the needle inside a
/// single-quoted value (`data-body=' data-mock-row="x" …'`), inside
/// a comment, or in plain page text is text, not an attribute, and
/// must neither invent a row nor supply/veto a page attribute. Only
/// a needle at an attribute-name position inside an opening tag is
/// an attribute: the same needle as an unquoted value
/// (`data-x= data-mock-row="x"` is the value of `data-x`) or inside
/// a raw-text element (`<script>…'<li data-mock-row="x">'…</script>`,
/// likewise style/textarea/title) is text too.
#[derive(Clone, Copy, Default)]
struct TagScan {
    in_tag: bool,
    /// Offset of the `<` opening the tag being scanned, so a row's
    /// attributes *before* its `data-mock-row` marker are read too.
    tag_start: usize,
    /// Raw-text element whose content is being scanned (`in_tag`
    /// false), or whose opening tag is being scanned (`in_tag`
    /// true, content starts when the tag closes).
    raw_text: Option<&'static str>,
}

/// Attribute-phase inside an opening tag, so a needle is only an
/// attribute where an attribute name can start.
#[derive(Clone, Copy, PartialEq)]
enum TagPhase {
    TagName,
    BeforeAttr,
    AttrName,
    AfterAttrName,
    BeforeValue,
    Quoted(u8),
    AfterQuoted,
    Unquoted,
    SelfClosing,
}

/// The raw-text element opened at `index` (`<script`, `<textarea`,
/// …), if any. The name must end at a tag delimiter, so a custom
/// element like `<script-foo>` does not swallow its content.
fn raw_text_element(bytes: &[u8], index: usize) -> Option<&'static str> {
    const RAW_TEXT: &[&str] = &[
        "script",
        "style",
        "textarea",
        "title",
        "xmp",
        "iframe",
        "noembed",
        "noframes",
        "plaintext",
    ];
    let start = index + 1;
    let mut end = start;
    while bytes
        .get(end)
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
    {
        end += 1;
    }
    if !bytes
        .get(end)
        .is_none_or(|byte| is_html_ws(*byte) || matches!(*byte, b'/' | b'>'))
    {
        return None;
    }
    let name = bytes.get(start..end)?;
    RAW_TEXT
        .iter()
        .find(|candidate| name.eq_ignore_ascii_case(candidate.as_bytes()))
        .copied()
}

/// True when `index` starts the raw-text element's closing tag
/// (`</script` at a tag delimiter, so `</scriptx>` stays text).
fn is_raw_text_end(bytes: &[u8], index: usize, raw: &str) -> bool {
    let Some(tail) = bytes.get(index..) else {
        return false;
    };
    tail.starts_with(b"</")
        && tail
            .get(2..2 + raw.len())
            .is_some_and(|name| name.eq_ignore_ascii_case(raw.as_bytes()))
        && tail
            .get(2 + raw.len())
            .is_none_or(|byte| is_html_ws(*byte) || matches!(*byte, b'/' | b'>'))
}

/// Index just past the `>` closing the tag at `from`, skipping `>`
/// inside quoted values; `None` when it never closes. Used to skip
/// closing tags, whose attributes a browser ignores: markup inside
/// their quoted junk must not open a tag for the needle scan.
fn skip_tag_tail(bytes: &[u8], from: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in bytes.get(from..)?.iter().enumerate() {
        match quote {
            Some(open) if *byte == open => quote = None,
            Some(_) => {}
            None if matches!(*byte, b'"' | b'\'') => quote = Some(*byte),
            None if *byte == b'>' => return Some(from + offset + 1),
            None => {}
        }
    }
    None
}

/// Next attribute-needle position at or after `from`, updating
/// `scan` to the context at that position (inside a tag, at an
/// attribute name). The caller resumes after the attribute it
/// consumed, resetting `scan` to the context at its resume point.
fn find_attr_needle(html: &str, needle: &str, from: usize, scan: &mut TagScan) -> Option<usize> {
    let bytes = html.as_bytes();
    // Split at the first '=': the name half matches
    // case-insensitively, the `="value"` half exactly (see
    // `needle_at`). Both callers pass that shape.
    let (needle_name, needle_rest) = match needle.find('=') {
        Some(eq) => needle.split_at(eq),
        None => (needle, ""),
    };
    let mut index = from;
    // Resuming inside a tag only happens just after a quoted page
    // attribute value; every other entry starts outside a tag.
    let mut phase = if scan.in_tag {
        TagPhase::AfterQuoted
    } else {
        TagPhase::BeforeAttr
    };
    while index < bytes.len() {
        let Some(&byte) = bytes.get(index) else {
            break;
        };
        if !scan.in_tag {
            if let Some(raw) = scan.raw_text {
                // Raw-text content is text until its closing tag;
                // `<plaintext>` has none and swallows the body.
                if raw == "plaintext" {
                    return None;
                }
                if byte == b'<' && is_raw_text_end(bytes, index, raw) {
                    index = skip_tag_tail(bytes, index)?;
                    scan.raw_text = None;
                } else {
                    index += 1;
                }
                continue;
            }
            // Comments and declarations are not tags: a needle in
            // one is text. An unterminated comment swallows the
            // rest of the body, exactly as in HTML. The abrupt
            // closings `<!-->` / `<!--->` and the incorrectly-closed
            // `--!>` end a comment in HTML too: searching only for
            // `-->` swallowed every row after one of those (or
            // failed the scan outright when no `-->` followed).
            if bytes
                .get(index..)
                .is_some_and(|tail| tail.starts_with(b"<!--"))
            {
                let tail = bytes.get(index + 4..).unwrap_or_default();
                if tail.starts_with(b">") {
                    index += 5;
                    continue;
                }
                if tail.starts_with(b"->") {
                    index += 6;
                    continue;
                }
                let plain = tail
                    .windows(3)
                    .position(|window| window == b"-->")
                    .map(|pos| pos + 3);
                let bang = tail
                    .windows(4)
                    .position(|window| window == b"--!>")
                    .map(|pos| pos + 4);
                let end = match (plain, bang) {
                    (Some(a), Some(b)) => a.min(b),
                    (Some(a), None) => a,
                    (None, Some(b)) => b,
                    (None, None) => return None,
                };
                index += 4 + end;
                continue;
            }
            if bytes
                .get(index..)
                .is_some_and(|tail| tail.starts_with(b"<!") || tail.starts_with(b"<?"))
            {
                let end = bytes.get(index..)?.iter().position(|byte| *byte == b'>')?;
                index += end + 1;
                continue;
            }
            // A closing tag carries no attributes; skip it whole so
            // markup in its quoted junk cannot invent a row either.
            // But `</` not followed by a tag name is a bogus comment
            // in HTML, ending at the first '>' with quotes carrying
            // no meaning: skipping it quote-aware let one stray
            // quote swallow the real rows after it.
            if bytes
                .get(index..)
                .is_some_and(|tail| tail.starts_with(b"</"))
            {
                if bytes
                    .get(index + 2)
                    .is_some_and(|next| next.is_ascii_alphabetic())
                {
                    index = skip_tag_tail(bytes, index)?;
                } else {
                    let end = bytes.get(index..)?.iter().position(|byte| *byte == b'>')?;
                    index += end + 1;
                }
                continue;
            }
            // Only `<name` opens a tag; a stray `<` in text does not.
            if byte == b'<'
                && bytes
                    .get(index + 1)
                    .is_some_and(|next| next.is_ascii_alphabetic())
            {
                scan.in_tag = true;
                scan.tag_start = index;
                scan.raw_text = raw_text_element(bytes, index);
                phase = TagPhase::TagName;
            }
            index += 1;
            continue;
        }
        // The phase alone decides whether `index` is an
        // attribute-name position: BeforeAttr/AfterAttrName are
        // only reached past whitespace (or by reconsuming the
        // missing-whitespace/solidus cases below, where the needle
        // starts a real attribute), AfterQuoted is the byte right
        // after a closing quote, and SelfClosing the byte right
        // after '/'. The needle inside a longer name
        // (`xdata-mock-row=`) sits in AttrName phase, inside a
        // quoted value in Quoted, and as an unquoted value in
        // BeforeValue/Unquoted — none of which match here.
        if matches!(
            phase,
            TagPhase::BeforeAttr
                | TagPhase::AfterAttrName
                | TagPhase::AfterQuoted
                | TagPhase::SelfClosing
        ) && needle_at(bytes, index, needle_name, needle_rest)
        {
            return Some(index);
        }
        match phase {
            TagPhase::TagName => match byte {
                byte if is_html_ws(byte) => phase = TagPhase::BeforeAttr,
                b'/' => phase = TagPhase::SelfClosing,
                b'>' => {
                    scan.in_tag = false;
                    phase = TagPhase::BeforeAttr;
                }
                _ => {}
            },
            TagPhase::BeforeAttr => match byte {
                byte if is_html_ws(byte) => {}
                b'/' => phase = TagPhase::SelfClosing,
                b'>' => {
                    scan.in_tag = false;
                    phase = TagPhase::BeforeAttr;
                }
                _ => phase = TagPhase::AttrName,
            },
            TagPhase::AttrName => match byte {
                byte if is_html_ws(byte) => phase = TagPhase::AfterAttrName,
                b'/' => phase = TagPhase::SelfClosing,
                b'=' => phase = TagPhase::BeforeValue,
                b'>' => {
                    scan.in_tag = false;
                    phase = TagPhase::BeforeAttr;
                }
                _ => {}
            },
            TagPhase::AfterAttrName => match byte {
                byte if is_html_ws(byte) => {}
                b'/' => phase = TagPhase::SelfClosing,
                b'=' => phase = TagPhase::BeforeValue,
                b'>' => {
                    scan.in_tag = false;
                    phase = TagPhase::BeforeAttr;
                }
                _ => phase = TagPhase::AttrName,
            },
            TagPhase::BeforeValue => match byte {
                byte if is_html_ws(byte) => {}
                b'"' | b'\'' => phase = TagPhase::Quoted(byte),
                b'>' => {
                    scan.in_tag = false;
                    phase = TagPhase::BeforeAttr;
                }
                // The needle here is this attribute's unquoted
                // value, never an attribute of its own.
                _ => phase = TagPhase::Unquoted,
            },
            TagPhase::Quoted(open) => {
                if byte == open {
                    phase = TagPhase::AfterQuoted;
                }
            }
            TagPhase::AfterQuoted => match byte {
                byte if is_html_ws(byte) => phase = TagPhase::BeforeAttr,
                b'/' => phase = TagPhase::SelfClosing,
                b'>' => {
                    scan.in_tag = false;
                    phase = TagPhase::BeforeAttr;
                }
                // Missing whitespace: reconsume as a new attribute.
                _ => {
                    phase = TagPhase::BeforeAttr;
                    continue;
                }
            },
            TagPhase::Unquoted => match byte {
                byte if is_html_ws(byte) => phase = TagPhase::BeforeAttr,
                b'>' => {
                    scan.in_tag = false;
                    phase = TagPhase::BeforeAttr;
                }
                _ => {}
            },
            TagPhase::SelfClosing => match byte {
                b'>' => {
                    scan.in_tag = false;
                    phase = TagPhase::BeforeAttr;
                }
                _ => {
                    phase = TagPhase::BeforeAttr;
                    continue;
                }
            },
        }
        index += 1;
    }
    None
}

/// All rows tagged `data-mock-row="<kind>"`. Errors when the page carries no
/// mock marker at all, which is how an unrecognised (real) layout fails.
pub(crate) fn mock_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<MockRow>> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            page,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if !has_mock_marker(html) {
        return Err(ErpError::layout(
            page,
            "no recognised layout (mock marker absent; real-layout extraction pending)",
        ));
    }
    let needle = format!("data-mock-row=\"{kind}\"");
    let mut rows = Vec::new();
    let mut scan = TagScan::default();
    let mut from = 0;
    while let Some(pos) = find_attr_needle(html, &needle, from, &mut scan) {
        let after = html.get(pos..).unwrap_or_default();
        // The row's tag ends at the next '>' OUTSIDE a quoted value: a
        // notice body like "marks > 40" must not truncate the tag and
        // silently drop every attribute after it. No closing '>' (or
        // an unterminated quote swallowing it) is a truncated body —
        // layout drift, never a partial row accepted as truth.
        let Some(tag_end) = tag_end(after) else {
            return Err(ErpError::layout(
                page,
                format!("mock {kind} row tag is unterminated"),
            ));
        };
        // The whole tag, from its `<`: attributes printed before the
        // marker (`<tr data-code="M1" data-mock-row="x">`) are the
        // row's too, and a duplicate split across the marker is
        // still a duplicate — neither may be silently dropped.
        let tag = html.get(scan.tag_start..pos + tag_end).unwrap_or_default();
        // Page-total row cap (all kinds combined), charged before this
        // row's attributes are materialised.
        budget.charge_row(page, kind)?;
        let attrs = parse_attrs(page, tag, budget)?;
        rows.push(MockRow { attrs });
        // Resume after the row tag's closing '>': outside any tag,
        // but a raw-text row element's content is still raw text.
        from = pos + tag_end + 1;
        scan = TagScan {
            in_tag: false,
            tag_start: 0,
            raw_text: scan.raw_text,
        };
    }
    Ok(rows)
}

/// Every raw value of a page-level mock attribute
/// (`data-mock-<key>="…"`), in document order, exactly as printed —
/// never entity-decoded. `None` when the body or any one value is
/// over its cap, or a value is unterminated: the attribute then
/// reads as absent/unknown whole, never as the partial occurrences
/// that happened to scan cleanly (the assignments parser reads its
/// mock count the same way, so the two payloads cannot disagree).
fn mock_page_attr_raw_values<'a>(html: &'a str, key: &str) -> Option<Vec<&'a str>> {
    // Same body cap as mock_rows: several parsers read page attributes
    // before (or without) scanning rows, and an uncapped body must not
    // be searched/copied here either. Over-cap reads as "absent", and
    // the row scan / required-attribute check then fails the page.
    if html.len() > MAX_BODY_BYTES {
        return None;
    }
    let needle = format!("data-mock-{key}=\"");
    // Scan every occurrence: conflicting duplicates are ambiguous
    // (which semester/course does this page belong to?) and read as
    // absent, so a required-attribute check fails loudly instead of
    // silently filing the page under the first value. Agreeing
    // duplicates are fine. The body cap above bounds the scan.
    let mut values = Vec::new();
    let mut scan = TagScan::default();
    let mut from = 0;
    while let Some(pos) = find_attr_needle(html, &needle, from, &mut scan) {
        let tail = html.get(pos + needle.len()..)?;
        let end = tail.find('"')?;
        let value = tail.get(..end)?;
        if value.len() > MAX_ATTR_VALUE_BYTES {
            return None;
        }
        values.push(value);
        // Resume after the value's closing quote: still inside the
        // tag, outside any quoted value.
        from = pos + needle.len() + end + 1;
        scan.in_tag = true;
    }
    Some(values)
}

/// A page-level mock attribute, e.g. `<body data-mock-semester="Sem 5">`.
/// Text/identity read: entity-decoded, like [`MockRow::get`].
pub(crate) fn mock_page_attr(html: &str, key: &str) -> Option<String> {
    let mut found: Option<String> = None;
    for value in mock_page_attr_raw_values(html, key)? {
        if !value.trim().is_empty() {
            // Trimmed, like a query argument: agreeing duplicates
            // that differ only in padding are the same semester /
            // course, not a conflict, and the popup identity must
            // match the trimmed form the cache path keys on.
            let decoded = decode_entities(value).trim().to_string();
            match &found {
                None => found = Some(decoded),
                Some(existing) if *existing == decoded => {}
                Some(_) => return None,
            }
        }
    }
    found
}

/// A typed page-level scalar (count/number/boolean), validated on
/// the raw printed value of every occurrence — never
/// entity-decoded (see [`MockAttr`]): `data-mock-assignments-count=
/// "&#51;"` is layout drift here exactly as the assignments parser
/// already treats it, not `Some(3)` on the dashboard alone. Blank
/// occurrences are absent; agreeing duplicates (padding and
/// spelling aside — `03` is `3`) are one value; conflicting
/// duplicates read unknown (`None`), never first-wins; a malformed
/// occurrence is drift even beside a valid one. An over-cap or
/// unterminated occurrence reads unknown whole (see
/// [`mock_page_attr_raw_values`]), before any value is judged.
fn mock_page_typed<T: PartialEq>(
    page: &str,
    html: &str,
    key: &str,
    parse: impl Fn(&str) -> Option<T>,
    detail: String,
) -> ErpResult<Option<T>> {
    let Some(values) = mock_page_attr_raw_values(html, key) else {
        return Ok(None);
    };
    let mut agreed: Option<T> = None;
    let mut conflict = false;
    for raw in values {
        if raw.trim().is_empty() {
            continue;
        }
        let value = parse(raw).ok_or_else(|| ErpError::layout(page, detail.clone()))?;
        match &agreed {
            None => agreed = Some(value),
            Some(previous) if *previous != value => conflict = true,
            Some(_) => {}
        }
    }
    Ok(if conflict { None } else { agreed })
}

/// A page-level attribute that must be present: identity fields (the
/// popup's course code) defaulting to `""` would file one course's
/// payload under no course at all.
pub(crate) fn mock_page_require(page: &str, html: &str, key: &str) -> ErpResult<String> {
    mock_page_attr(html, key)
        .ok_or_else(|| ErpError::layout(page, format!("page missing data-mock-{key}")))
}

/// A required page-level identity (a popup's course code): present,
/// and control-free like a row identity
/// ([`MockRow::require_identity`]).
pub(crate) fn mock_page_require_identity(page: &str, html: &str, key: &str) -> ErpResult<String> {
    let value = mock_page_require(page, html, key)?;
    check_identity(page, &format!("data-mock-{key}"), &value)?;
    Ok(value)
}

/// A required page-level count: summary boxes defaulting to 0 when
/// their layout drifted is exactly the silent-zero failure the drift
/// guard exists to prevent.
pub(crate) fn mock_page_u32_required(page: &str, html: &str, key: &str) -> ErpResult<u32> {
    mock_page_u32(page, html, key)?
        .ok_or_else(|| ErpError::layout(page, format!("page missing data-mock-{key}")))
}

pub(crate) fn mock_page_f32(page: &str, html: &str, key: &str) -> ErpResult<Option<f32>> {
    mock_page_typed(
        page,
        html,
        key,
        parse_non_negative_f32,
        format!("data-mock-{key} is not a number"),
    )
}

pub(crate) fn mock_page_u32(page: &str, html: &str, key: &str) -> ErpResult<Option<u32>> {
    mock_page_typed(
        page,
        html,
        key,
        parse_count,
        format!("data-mock-{key} is not a count"),
    )
}

pub(crate) fn mock_page_bool(page: &str, html: &str, key: &str) -> ErpResult<bool> {
    // Absent and conflicting duplicates both read false, as they
    // did through `mock_page_attr`; a malformed value is drift.
    Ok(mock_page_typed(
        page,
        html,
        key,
        parse_bool,
        format!("data-{key} is not a boolean"),
    )?
    .unwrap_or(false))
}

/// Validates the mock marker for pages whose data rides on page attributes
/// or which are legitimately empty (Result/Marks Details, Admit Card).
pub(crate) fn require_mock_marker(page: &str, html: &str) -> ErpResult<()> {
    // Direct cap + marker check, never a row scan: scanning for a
    // sentinel row kind under a throwaway budget materialised up to
    // MAX_ROWS / MAX_TOTAL_ATTRS transiently, and a body carrying
    // more than the cap of irrelevant sentinel rows (or one with
    // duplicate attributes) failed the page even though its real
    // data was fine. The marker check must not allocate rows at
    // all, and must not consume or bypass the page budget.
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            page,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if !has_mock_marker(html) {
        return Err(ErpError::layout(
            page,
            "no recognised layout (mock marker absent; real-layout extraction pending)",
        ));
    }
    Ok(())
}

/// Offset of the `>` closing the tag that starts at `after` (which
/// begins at the row's `data-mock-row` attribute), skipping `>` inside
/// single- or double-quoted values. `None` when the tag never closes.
fn tag_end(after: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (index, byte) in after.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(index),
            None => {}
        }
    }
    None
}

/// `data-key="value"` pairs from one tag, keys without the `data-` prefix.
/// Caps are enforced as attributes are found, before allocating the
/// pair that would exceed them.
///
/// The tag is tokenised attribute by attribute, never substring-searched:
/// a `data-` inside another attribute's quoted value is text, not an
/// attribute; a valueless attribute (`data-flag`) must not swallow the
/// attribute after it; and `xdata-code=` is not `data-code=`. Attribute
/// names are ASCII-case-insensitive in HTML, so `DATA-CODE=` is the
/// `code` key (and duplicates a lowercase `data-code=`). Values may
/// be double-quoted, single-quoted or unquoted (all plain HTML); an
/// unterminated quoted value is layout drift, not a partial row.
fn parse_attrs(page: &str, tag: &str, budget: &mut PageBudget) -> ErpResult<Vec<MockAttr>> {
    let bytes = tag.as_bytes();
    let byte_at = |index: usize| bytes.get(index).copied();
    let mut attrs: Vec<MockAttr> = Vec::new();
    // Keys of valueless `data-*` attributes: absent as values, but
    // still present as attributes for the duplicate and per-row
    // caps below. Bounded by MAX_ATTRS_PER_ROW like `attrs`.
    let mut valueless_keys: Vec<String> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        while byte_at(index).is_some_and(|byte| is_html_ws(byte) || byte == b'/') {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        if byte_at(index) == Some(b'=') {
            // Stray '=' with no attribute name: skip it, keep scanning.
            index += 1;
            continue;
        }
        let name_start = index;
        while byte_at(index).is_some_and(|byte| !is_html_ws(byte) && byte != b'=' && byte != b'/') {
            index += 1;
        }
        let name = tag.get(name_start..index).unwrap_or_default();
        while byte_at(index).is_some_and(is_html_ws) {
            index += 1;
        }
        let mut value: Option<&str> = None;
        if byte_at(index) == Some(b'=') {
            index += 1;
            while byte_at(index).is_some_and(is_html_ws) {
                index += 1;
            }
            match byte_at(index) {
                Some(quote @ (b'"' | b'\'')) => {
                    let value_start = index + 1;
                    let tail = tag.get(value_start..).unwrap_or_default();
                    let Some(end) = tail.find(quote as char) else {
                        return Err(ErpError::layout(
                            page,
                            "row attribute value is unterminated",
                        ));
                    };
                    value = tail.get(..end);
                    index = value_start + end + 1;
                }
                Some(_) => {
                    let value_start = index;
                    while byte_at(index).is_some_and(|byte| !is_html_ws(byte)) {
                        index += 1;
                    }
                    value = tag.get(value_start..index);
                }
                None => value = Some(""),
            }
        }
        // `data-` prefix, ASCII-case-insensitive like every HTML
        // attribute name. The key stays a slice until every cap
        // below has passed — lowercasing it into an owned String
        // first would copy a page-controlled name of any length
        // before the size cap could refuse it.
        let Some(key) = name
            .get(..5)
            .filter(|prefix| prefix.eq_ignore_ascii_case("data-"))
            .and_then(|_| name.get(5..))
        else {
            continue;
        };
        if key.is_empty()
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        {
            continue;
        }
        // Duplicate keys are ambiguous, never first-wins: a row
        // carrying both data-code="MOCK301" and data-code="MOCK302"
        // must not silently file under whichever came first. A
        // valueless occurrence counts too — `data-code
        // data-code="M1"` is the same duplicate (a browser keeps
        // the first, empty, value), and skipping it silently
        // promoted the second value to truth.
        if attrs
            .iter()
            .any(|existing| existing.key.eq_ignore_ascii_case(key))
            || valueless_keys
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(key))
        {
            return Err(ErpError::layout(
                page,
                format!("duplicate row attribute: data-{}", short(key)),
            ));
        }
        if attrs.len() + valueless_keys.len() >= MAX_ATTRS_PER_ROW {
            return Err(ErpError::layout(
                page,
                format!(
                    "more than {MAX_ATTRS_PER_ROW} attributes on one row — refusing unbounded parse"
                ),
            ));
        }
        if key.len() > MAX_ATTR_KEY_BYTES
            || value.is_some_and(|value| value.len() > MAX_ATTR_VALUE_BYTES)
        {
            return Err(ErpError::layout(
                page,
                "row attribute exceeds parser size cap",
            ));
        }
        // Page-total attr cap, charged before allocating the pair
        // (or the valueless key retained for the checks above).
        budget.charge_attr(page)?;
        // Stored lowercased, so lookups see one spelling however
        // the page capitalised the attribute name.
        let key = key.to_ascii_lowercase();
        match value {
            Some(value) => {
                // Raw kept for typed-scalar validation, decoded
                // (only when it differs) for text/identity reads:
                // see `MockAttr`.
                let decoded = decode_entities(value);
                attrs.push(MockAttr {
                    key,
                    raw: value.to_string(),
                    decoded: (decoded != value).then_some(decoded),
                });
            }
            // Valueless `data-flag`: absent as a value, exactly
            // like a blank one; only its key is retained, above.
            None => valueless_keys.push(key),
        }
    }
    Ok(attrs)
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    // Single left-to-right pass, one allocation. The previous chain of
    // seven `replace` calls allocated a full copy of the value per
    // entity kind. Decoding each entity exactly once also keeps
    // `&amp;lt;` as the literal text `&lt;`, never `<`.
    const ENTITIES: [(&str, char); 8] = [
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&#39;", '\''),
        ("&#x27;", '\''),
        ("&amp;", '&'),
        ("&nbsp;", '\u{a0}'),
    ];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        match ENTITIES.iter().find(|(entity, _)| tail.starts_with(entity)) {
            Some((entity, decoded)) => {
                out.push(*decoded);
                rest = tail.get(entity.len()..).unwrap_or_default();
            }
            None => {
                // Numeric entities (`&#84;`, `&#x54;`) decode too: a
                // code printed that way must key identically to its
                // plain spelling, not as a different course.
                let numeric = tail
                    .strip_prefix("&#")
                    .and_then(|after| {
                        after
                            .find(';')
                            .filter(|end| *end <= 8)
                            .map(|end| (after, end))
                    })
                    .and_then(|(after, end)| {
                        let code = after.get(..end)?;
                        let value = match code.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => code.parse().ok()?,
                        };
                        char::from_u32(value).map(|ch| (ch, end + 3))
                    });
                match numeric {
                    Some((ch, consumed)) => {
                        out.push(ch);
                        rest = tail.get(consumed..).unwrap_or_default();
                    }
                    None => {
                        out.push('&');
                        rest = tail.get(1..).unwrap_or_default();
                    }
                }
            }
        }
    }
    out.push_str(rest);
    out
}

/// `HH:MM` (24h) to minutes since midnight; `None` when malformed.
pub(crate) fn parse_hhmm(raw: &str) -> Option<u16> {
    let (h, m) = raw.trim().split_once(':')?;
    // Plain digits only: Rust's parser accepts `+9`, which no slot
    // label prints — deriving minutes from it would invent a time
    // the ERP never showed (the verbatim label is kept either way).
    let digits = |part: &str| {
        (!part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| part.parse::<u16>().ok())
            .flatten()
    };
    let hours = digits(h)?;
    let mins = digits(m)?;
    if hours > 23 || mins > 59 {
        return None;
    }
    Some(hours * 60 + mins)
}

/// Derives (start, end) minutes from a slot label like `09:00-10:00` or
/// `09:00 - 10:00`. A named slot (`Slot 1`) yields `(None, None)` — the
/// verbatim label is always kept by the caller.
pub(crate) fn parse_slot_range(label: &str) -> (Option<u16>, Option<u16>) {
    if label.trim().len() > 64 {
        return (None, None);
    }
    let normalised = label.replace(['–', '—'], "-");
    let Some((start, end)) = normalised.split_once('-') else {
        return (None, None);
    };
    match (parse_hhmm(start), parse_hhmm(end)) {
        // A reversed/zero range is not a slot: derive nothing and let
        // the verbatim label speak, rather than sorting/reminding on
        // minutes that end before they start.
        (Some(start), Some(end)) if end > start => (Some(start), Some(end)),
        _ => (None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_attribute_caps_are_enforced() {
        // One row tag stuffed with tiny attributes.
        let mut html = String::from("<!-- MOCK FIXTURE --><tr data-mock-row=\"x\"");
        for i in 0..=MAX_ATTRS_PER_ROW {
            html.push_str(&format!(" data-a{i}=\"v\""));
        }
        html.push('>');
        assert!(mock_rows("test", &html, "x", &mut PageBudget::new()).is_err());

        // A single oversized attribute value.
        let big = "x".repeat(MAX_ATTR_VALUE_BYTES + 1);
        let html = format!("<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-body=\"{big}\">");
        assert!(mock_rows("test", &html, "x", &mut PageBudget::new()).is_err());
    }

    #[test]
    fn page_budget_is_shared_across_kinds_and_field_expansions() {
        // Two kinds, each under MAX_ROWS alone, over it combined: the
        // second scan must fail on the shared budget, not reset it.
        let row = |kind: &str| format!("<tr data-mock-row=\"{kind}\" data-a=\"v\">");
        let mut html = String::from("<!-- MOCK FIXTURE -->");
        html.push_str(&row("x").repeat(MAX_ROWS / 2 + 1));
        html.push_str(&row("y").repeat(MAX_ROWS / 2 + 1));
        let mut budget = PageBudget::new();
        assert!(mock_rows("test", &html, "x", &mut budget).is_ok());
        assert!(mock_rows("test", &html, "y", &mut budget).is_err());

        // Field expansion: repeated max-size field lists share one
        // MAX_TOTAL_FIELDS budget across calls.
        let raw = "a=b;".repeat(MAX_FIELDS);
        let mut budget = PageBudget::new();
        let full_calls = MAX_TOTAL_FIELDS / MAX_FIELDS;
        for _ in 0..full_calls {
            assert!(parse_fields("test", Some(&raw), &mut budget).is_ok());
        }
        // Remainder is < MAX_FIELDS, so one more max-size list overflows.
        assert!(parse_fields("test", Some(&raw), &mut budget).is_err());
    }

    #[test]
    fn generic_field_cap_is_enforced() {
        let raw = "a=b;".repeat(MAX_FIELDS + 1);
        assert!(parse_fields("test", Some(&raw), &mut PageBudget::new()).is_err());
        assert!(parse_fields("test", Some("a=b;c=d"), &mut PageBudget::new()).is_ok());
    }

    #[test]
    fn page_attr_refuses_oversized_bodies_and_values() {
        let huge = format!(
            "<body data-mock-name=\"x\">{}</body>",
            "x".repeat(MAX_BODY_BYTES)
        );
        assert_eq!(mock_page_attr(&huge, "name"), None);
        let big_value = "x".repeat(MAX_ATTR_VALUE_BYTES + 1);
        let html = format!("<body data-mock-name=\"{big_value}\">");
        assert_eq!(mock_page_attr(&html, "name"), None);
        assert_eq!(
            mock_page_attr("<body data-mock-name=\"Sem 5\">", "name").as_deref(),
            Some("Sem 5")
        );
    }

    #[test]
    fn quoted_values_do_not_truncate_or_invent_attributes() {
        // '>' and a literal `data-title=` inside a quoted body are
        // text: the tag must not end early, the real title after the
        // body must survive, a valueless attribute must not swallow
        // the next one, single-quoted values parse, and `xdata-code`
        // is not `data-code`.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" \
                    data-body=\"marks > 40 data-title=&quot;fake&quot;\" \
                    data-title=\"Real\" data-flag data-code='M1' xdata-code=\"FAKE\">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        assert_eq!(rows.len(), 1);
        let row = rows.first().expect("one row");
        assert_eq!(row.get("title"), Some("Real"));
        assert_eq!(row.get("code"), Some("M1"));
        assert_eq!(row.get("flag"), None);
        assert!(row.get("body").is_some_and(|body| body.contains('>')));
    }

    #[test]
    fn unterminated_row_tag_is_drift_not_a_partial_row() {
        for html in [
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-title=\"T\"",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-title=\"T",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-title='T>",
        ] {
            assert!(
                mock_rows("test", html, "x", &mut PageBudget::new()).is_err(),
                "{html} must fail loudly"
            );
        }
    }

    #[test]
    fn generic_row_with_only_blank_values_is_drift() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" \
                    data-fields=\"Status=;Course=  \">";
        assert!(mock_record_rows("test", html, "x", &mut PageBudget::new()).is_err());
        // One real value among blanks is a record; blanks ride along.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" \
                    data-fields=\"Status=;Course=MOCK101\">";
        let rows =
            mock_record_rows("test", html, "x", &mut PageBudget::new()).expect("record parses");
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn duplicate_attributes_are_never_first_wins() {
        // Same key twice on one row: ambiguous identity, layout error.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" \
                    data-code=\"MOCK301\" data-code=\"MOCK302\">";
        assert!(mock_rows("test", html, "x", &mut PageBudget::new()).is_err());
        // Conflicting page attributes read as absent (a required
        // check then fails loudly); agreeing duplicates are fine.
        let conflict = "<body data-mock-semester=\"Sem 5\" data-mock-semester=\"Sem 6\">";
        assert_eq!(mock_page_attr(conflict, "semester"), None);
        let agreeing = "<body data-mock-semester=\"Sem 5\" data-mock-semester=\"Sem 5\">";
        assert_eq!(
            mock_page_attr(agreeing, "semester").as_deref(),
            Some("Sem 5")
        );
        // A blank duplicate does not veto the real value.
        let blank_first = "<body data-mock-semester=\"\" data-mock-semester=\"Sem 5\">";
        assert_eq!(
            mock_page_attr(blank_first, "semester").as_deref(),
            Some("Sem 5")
        );
    }

    #[test]
    fn substring_lookalikes_do_not_invent_rows_or_page_attrs() {
        // `xdata-mock-row=` is a different attribute, and the needle
        // inside another attribute's quoted value is text: neither
        // invents a row, and the real row after them still parses.
        let html = "<!-- MOCK FIXTURE --><tr xdata-mock-row=\"x\" data-code=\"FAKE\">\
                    <tr data-body='data-mock-row=\"x\"'>\
                    <tr data-mock-row=\"x\" data-code=\"M1\">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));

        // Same for page attributes: a lookalike neither supplies the
        // value nor vetoes the real one as a conflicting duplicate.
        assert_eq!(
            mock_page_attr("<body xdata-mock-name=\"Fake\">", "name"),
            None
        );
        assert_eq!(
            mock_page_attr(
                "<body xdata-mock-name=\"Fake\" data-mock-name=\"Real\">",
                "name"
            )
            .as_deref(),
            Some("Real")
        );

        // A whitespace boundary is not enough on its own: the needle
        // inside a single-quoted value, inside a comment, or in
        // plain page text is still text, not an attribute. Each
        // fake below is followed by the real row/attribute.
        for fake in [
            "<tr data-body=' data-mock-row=\"x\" data-code=\"FAKE\">'>",
            "<!-- data-mock-row=\"x\" data-code=\"FAKE\"> -->",
            "<p> data-mock-row=\"x\" data-code=\"FAKE\"></p>",
        ] {
            let html =
                format!("<!-- MOCK FIXTURE -->{fake}<tr data-mock-row=\"x\" data-code=\"M1\">");
            let rows = mock_rows("test", &html, "x", &mut PageBudget::new()).expect("row parses");
            assert_eq!(rows.len(), 1, "{fake}");
            assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        }
        for fake in [
            "<body data-note=' data-mock-name=\"Fake\" ' data-mock-name=\"Real\">",
            "<!-- data-mock-name=\"Fake\" --><body data-mock-name=\"Real\">",
            "<p> data-mock-name=\"Fake\"</p><body data-mock-name=\"Real\">",
        ] {
            assert_eq!(
                mock_page_attr(fake, "name").as_deref(),
                Some("Real"),
                "{fake}"
            );
        }

        // Padded identity values read trimmed, and agreeing page
        // duplicates that differ only in padding do not conflict:
        // the popup/cache identity is the trimmed form.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-code=\" M1 \">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        assert_eq!(
            mock_page_attr(
                "<body data-mock-semester=\" Sem 5 \" data-mock-semester=\"Sem 5\">",
                "semester"
            )
            .as_deref(),
            Some("Sem 5")
        );
    }

    #[test]
    fn raw_text_and_value_needles_do_not_invent_rows_or_page_attrs() {
        // Markup inside a raw-text element is text, not rows: a
        // script/style/textarea/title string carrying a fake row
        // must not invent one, and the real row after it parses.
        for element in ["script", "style", "textarea", "title"] {
            let html = format!(
                "<!-- MOCK FIXTURE --><{element}>'<tr data-mock-row=\"x\" \
                 data-code=\"FAKE\">'</{element}>\
                 <tr data-mock-row=\"x\" data-code=\"M1\">"
            );
            let rows = mock_rows("test", &html, "x", &mut PageBudget::new()).expect("row parses");
            assert_eq!(rows.len(), 1, "{element}");
            assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        }
        assert_eq!(
            mock_page_attr(
                "<script>'<body data-mock-name=\"Fake\">'</script>\
                 <body data-mock-name=\"Real\">",
                "name"
            )
            .as_deref(),
            Some("Real")
        );

        // The needle as an unquoted value (`data-x= data-mock-row=`
        // is the value of `data-x`), after a vertical tab (not HTML
        // whitespace, so part of the tag name), or inside a closing
        // tag's quoted junk is likewise not an attribute.
        for fake in [
            "<div data-x= data-mock-row=\"x\" data-code=\"FAKE\"></div>",
            "<tr\x0bdata-mock-row=\"x\" data-code=\"FAKE\">",
            "</div title=\"<tr data-mock-row=\"x\" data-code=\"FAKE\">\">",
        ] {
            let html =
                format!("<!-- MOCK FIXTURE -->{fake}<tr data-mock-row=\"x\" data-code=\"M1\">");
            let rows = mock_rows("test", &html, "x", &mut PageBudget::new()).expect("row parses");
            assert_eq!(rows.len(), 1, "{fake:?}");
            assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        }
    }

    #[test]
    fn negative_zero_is_normalised() {
        let value = parse_non_negative_f32("-0").expect("-0 parses");
        assert_eq!(value, 0.0);
        assert!(!value.is_sign_negative(), "-0.0 must not be stored");
        assert_eq!(parse_non_negative_f32("8.5"), Some(8.5));
    }

    #[test]
    fn parser_body_cap_matches_transport_page_cap() {
        // Regression pin: the transport cap was raised 4 MiB -> 16 MiB
        // because the post-login dashboard exceeds 4 MiB, but the
        // parser cap stayed at 4 MiB, so login could fetch the
        // dashboard and then fail parsing it. The two caps are one
        // constant; a >4 MiB body is inside the parser cap and only a
        // body past 16 MiB is refused for size.
        assert_eq!(MAX_BODY_BYTES, crate::http::MAX_RESPONSE_BODY_BYTES);
        assert_eq!(MAX_BODY_BYTES, 16 * 1024 * 1024);
        let over_old_cap = format!(
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-code=\"M1\"><!--{}-->",
            "x".repeat(5 * 1024 * 1024)
        );
        assert!(over_old_cap.len() > 4 * 1024 * 1024);
        assert!(over_old_cap.len() < MAX_BODY_BYTES);
        let rows =
            mock_rows("test", &over_old_cap, "x", &mut PageBudget::new()).expect("row parses");
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn marker_check_allocates_no_rows_and_ignores_sentinel_rows() {
        // More sentinel rows than MAX_ROWS, in a body well under the
        // size cap: the marker check itself must still pass — those
        // rows are not this page's data, and materialising them
        // under a throwaway budget was transient allocation plus a
        // false drift failure.
        let mut html = String::from("<!-- MOCK FIXTURE -->");
        html.push_str(&"<tr data-mock-row=\"__marker_check__\">".repeat(MAX_ROWS + 1));
        assert!(html.len() < MAX_BODY_BYTES);
        assert!(require_mock_marker("test", &html).is_ok());
        // Marker absent / body over cap still fail loudly.
        assert!(require_mock_marker("test", "<html>real page</html>").is_err());
        let huge = format!("MOCK FIXTURE{}", "x".repeat(MAX_BODY_BYTES));
        assert!(require_mock_marker("test", &huge).is_err());
    }

    #[test]
    fn attribute_name_position_needs_no_preceding_whitespace() {
        // An attribute starting right after a quoted value or a
        // stray solidus is still an attribute in HTML: each row
        // below was silently missed (empty parse) when the needle
        // also demanded preceding whitespace, and the page
        // attribute read as absent.
        for html in [
            "<!-- MOCK FIXTURE --><tr data-x=\"v\"data-mock-row=\"x\" data-code=\"M1\">",
            "<!-- MOCK FIXTURE --><tr/data-mock-row=\"x\" data-code=\"M1\">",
            "<!-- MOCK FIXTURE --><tr data-x=\"v\"/data-mock-row=\"x\" data-code=\"M1\">",
        ] {
            let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
            assert_eq!(rows.len(), 1, "{html}");
            assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        }
        assert_eq!(
            mock_page_attr("<body data-x=\"v\"data-mock-name=\"Real\">", "name").as_deref(),
            Some("Real")
        );
        // The lookalikes stay text: a longer name, a quoted value,
        // and an unquoted value are not the marker attribute.
        for fake in [
            "<tr xdata-mock-row=\"x\" data-code=\"FAKE\">",
            "<tr data-body='data-mock-row=\"x\"'>",
            "<div data-x= data-mock-row=\"x\" data-code=\"FAKE\"></div>",
        ] {
            let html =
                format!("<!-- MOCK FIXTURE -->{fake}<tr data-mock-row=\"x\" data-code=\"M1\">");
            let rows = mock_rows("test", &html, "x", &mut PageBudget::new()).expect("row parses");
            assert_eq!(rows.len(), 1, "{fake}");
            assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        }
    }

    #[test]
    fn attribute_names_are_case_insensitive_values_are_not() {
        // HTML attribute names fold case: the marker, the row keys
        // and page attributes all read through any capitalisation,
        // while the row kind value stays case-sensitive.
        let html = "<!-- MOCK FIXTURE --><tr DATA-MOCK-ROW=\"x\" Data-Code=\"M1\">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        assert_eq!(
            mock_page_attr("<body DATA-MOCK-NAME=\"Real\">", "name").as_deref(),
            Some("Real")
        );
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"X\" data-code=\"M1\">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        assert!(rows.is_empty(), "kind value is case-sensitive data");
        // A differently-capitalised repeat is still a duplicate.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" \
                    data-code=\"M1\" DATA-CODE=\"M2\">";
        assert!(mock_rows("test", html, "x", &mut PageBudget::new()).is_err());
    }

    #[test]
    fn valueless_duplicate_attribute_is_never_silently_promoted() {
        // `data-code` with no value is still the attribute: a later
        // valued repeat is the same ambiguous duplicate as two
        // valued ones, in either order and any capitalisation.
        for html in [
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-code data-code=\"M1\">",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-code=\"M1\" data-code>",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" DATA-CODE data-code=\"M1\">",
        ] {
            assert!(
                mock_rows("test", html, "x", &mut PageBudget::new()).is_err(),
                "{html} must fail"
            );
        }
        // A lone valueless flag stays absent, and valueless
        // attributes count toward the per-row cap like valued ones.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" data-flag data-code=\"M1\">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        assert_eq!(rows.first().and_then(|row| row.get("flag")), None);
        let mut html = String::from("<!-- MOCK FIXTURE --><tr data-mock-row=\"x\"");
        for i in 0..MAX_ATTRS_PER_ROW {
            html.push_str(&format!(" data-f{i}"));
        }
        html.push('>');
        assert!(mock_rows("test", &html, "x", &mut PageBudget::new()).is_err());
    }

    #[test]
    fn abrupt_comment_and_bogus_end_tag_do_not_swallow_rows() {
        // `<!-->`, `<!--->` and `--!>` all end a comment in HTML;
        // searching only for `-->` swallowed the row after each.
        for comment in ["<!-->", "<!--->", "<!-- note --!>", "<!-- note -->"] {
            let html =
                format!("<!-- MOCK FIXTURE -->{comment}<tr data-mock-row=\"x\" data-code=\"M1\">");
            let rows = mock_rows("test", &html, "x", &mut PageBudget::new()).expect("row parses");
            assert_eq!(rows.len(), 1, "{comment}");
            assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        }
        // `</` with no tag name is a bogus comment ending at the
        // first '>': its stray quote must not pair with the row's
        // quotes and swallow the row.
        let html = "<!-- MOCK FIXTURE --></ \" ><tr data-mock-row=\"x\" data-code=\"M1\">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
        // A real closing tag's quoted junk is still skipped whole.
        let html = "<!-- MOCK FIXTURE --></div title=\"<tr data-mock-row=\"x\" \
                    data-code=\"FAKE\">\"><tr data-mock-row=\"x\" data-code=\"M1\">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows.first().and_then(|row| row.get("code")), Some("M1"));
    }

    #[test]
    fn typed_scalars_validate_the_raw_value_text_fields_decode() {
        // An entity-encoded count is not a plain printed count:
        // the dashboard's assignments widget (this helper) and the
        // assignments parser (raw read) must both refuse it, never
        // disagree as `Some(3)` vs layout drift.
        for raw in [
            "&#51;",
            "&#x33;",
            "3&#48;",
            "&#32;3",
            "&nbsp;3",
            "&quot;3&quot;",
        ] {
            let html = format!("<body data-mock-assignments-count=\"{raw}\">");
            assert!(
                mock_page_u32("dashboard", &html, "assignments-count").is_err(),
                "{raw} must be drift, not a decoded count"
            );
        }
        // Plain counts still parse; duplicates agree by value
        // (padding/leading zeros aside), conflict reads unknown,
        // and a malformed duplicate is drift beside a valid one.
        assert_eq!(
            mock_page_u32(
                "dashboard",
                "<body data-mock-assignments-count=\"03\">\
                 <div data-mock-assignments-count=\" 3 \"></div>",
                "assignments-count",
            )
            .expect("agreeing duplicates parse"),
            Some(3)
        );
        assert_eq!(
            mock_page_u32(
                "dashboard",
                "<body data-mock-assignments-count=\"3\">\
                 <div data-mock-assignments-count=\"5\"></div>",
                "assignments-count",
            )
            .expect("conflicting duplicates read unknown"),
            None
        );
        assert!(
            mock_page_u32(
                "dashboard",
                "<body data-mock-assignments-count=\"3\">\
             <div data-mock-assignments-count=\"&#51;\"></div>",
                "assignments-count",
            )
            .is_err()
        );
        // The other typed page scalars are raw too, while a text
        // page attribute still decodes.
        assert!(mock_page_f32("test", "<body data-mock-percent=\"&#56;5\">", "percent",).is_err());
        assert!(mock_page_bool("test", "<body data-mock-flag=\"&#116;rue\">", "flag",).is_err());
        assert_eq!(
            mock_page_attr("<body data-mock-semester=\"Sem &#53;\">", "semester").as_deref(),
            Some("Sem 5")
        );

        // Row fields likewise: counts/amounts/percents/booleans
        // validate raw, identity/text fields decode.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"x\" \
                    data-code=\"MOCK&#51;01\" data-total=\"&#52;0\" \
                    data-percent=\"&#56;5\" data-paid-paise=\"&#49;00\" \
                    data-audit=\"&#116;rue\">";
        let rows = mock_rows("test", html, "x", &mut PageBudget::new()).expect("row parses");
        let row = rows.first().expect("one row");
        assert_eq!(
            row.require_identity("test", "code")
                .expect("identity decodes"),
            "MOCK301"
        );
        assert!(row.u32_field("test", "total").is_err());
        assert!(row.opt_f32("test", "percent").is_err());
        assert!(row.opt_i64("test", "paid-paise").is_err());
        assert!(row.bool_field("test", "audit").is_err());
    }

    #[test]
    fn entities_decode_exactly_once() {
        assert_eq!(decode_entities("&amp;lt;"), "&lt;");
        assert_eq!(decode_entities("a &lt; b &amp; c"), "a < b & c");
        assert_eq!(decode_entities("plain"), "plain");
        assert_eq!(decode_entities("&unknown; &"), "&unknown; &");
    }
}
