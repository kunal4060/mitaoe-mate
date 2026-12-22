//! Consent gate (PLAN.md section 4e).
//!
//! No client reads anything until the student grants that client a scope.
//! Consent is per-client and revocable (one student per server process:
//! the client name from `initialize` is a self-asserted label for the
//! student's own local client, not authentication — which is why the
//! server binds it at first initialize and refuses re-initialize); read
//! and (future)
//! write scopes are separate. The gate is an in-memory allowlist: the
//! student grants read consent by naming clients on the binary's
//! command line (`--allow-client`, the launch act on their own
//! machine is the grant), revocation is restarting without the name
//! (or [`ConsentGate::revoke`] for embedders), and any hosted variant
//! is gate D3. There is deliberately no write scope variant yet:
//! write tools do not exist, and a payment scope will never exist
//! (section 4d).

use std::collections::HashSet;

use crate::error::CoreError;

/// Characters that must never reach an audit entry, error message or log
/// line: C0/C1 controls (log forging), line/paragraph separators
/// (U+2028/U+2029 are not `char::is_control`, yet they break log lines
/// exactly like `\n`), and invisible format characters — bidi marks,
/// zero-width joiners/spaces, word joiner and invisible operators,
/// soft hyphen, Arabic letter mark, Hangul/Khmer fillers, braille
/// blank, Mongolian free-variation selectors, deprecated format
/// characters (U+206A..=U+206F), and the whole tag/variation-selector
/// plane (U+E0000..=U+E0FFF) — any of which lets
/// two distinct client/tool names render identically (visual spoofing
/// of the audit log) or one name render as another.
pub(crate) fn is_unsafe_display_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            // Non-ASCII spaces render like an ordinary space (or
            // nothing) yet canonicalised to a distinct id, so
            // `test\u{00a0}client` and `test client` were two
            // audit-identical clients.
            '\u{00a0}'
                | '\u{1680}'
                | '\u{2000}'..='\u{200a}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{00ad}'
                | '\u{034f}'
                | '\u{061c}'
                | '\u{115f}'..='\u{1160}'
                | '\u{17b4}'..='\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{2029}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff0}'..='\u{fffb}'
                | '\u{13430}'..='\u{1343f}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d182}'
                | '\u{e0000}'..='\u{e0fff}'
        )
}

/// Combining diacritical marks (the decomposed half of an accented
/// letter). Stripped during canonicalisation, with the precomposed
/// letter folded to its base below, so `cafe\u{301}` and `café`
/// are one id instead of two audit-identical ones. Only the
/// Latin/Greek/Cyrillic diacritic ranges: vowel signs of other
/// scripts are letters, not decoration, and stay.
fn is_combining_diacritic(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036f}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
    )
}

/// Lowercase confusable/accented letters folded to the ASCII letter
/// they render as (Cyrillic/Greek homoglyphs, accented Latin).
/// Uppercase forms fold through their lowercase (see
/// [`push_folded`]), so only lowercase spellings are listed.
fn fold_lower(c: char) -> Option<&'static str> {
    Some(match c {
        // Cyrillic homoglyphs: `clаude` with a Cyrillic а rendered
        // identically to `claude` in the audit log yet bound a
        // distinct id the student's grant did not cover (and the
        // reverse: a grant typed with the homoglyph covered nobody).
        'а' | 'α' | 'à'..='å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'в' | 'β' => "b",
        'с' | 'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ԁ' | 'ð' | 'ď' | 'đ' => "d",
        'е' | 'ε' | 'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ƒ' => "f",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'һ' | 'η' | 'ĥ' | 'ħ' => "h",
        'і' | 'ι' | 'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĳ' => "ij",
        'ј' | 'ĵ' => "j",
        'к' | 'κ' | 'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'м' | 'μ' => "m",
        'н' | 'ν' | 'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => "n",
        'о' | 'ο' | 'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' => "o",
        'œ' => "oe",
        'р' | 'ρ' => "p",
        'ѕ' | 'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'т' | 'τ' | 'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'у' | 'υ' | 'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' => "u",
        'х' | 'χ' => "x",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ζ' | 'ź' | 'ż' | 'ž' => "z",
        'ω' => "w",
        // Long s and Latin ligatures render as the letters they join.
        'ſ' => "s",
        'ﬀ' => "ff",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        _ => return None,
    })
}

/// Push `c` onto `out` in its folded form: fullwidth, mathematical
/// and circled alphanumerics become the ASCII they render as,
/// confusable/accented letters fold via [`fold_lower`] (uppercase
/// through lowercase, so `É`/`А` fold to `E`/`A`), everything else
/// is kept verbatim.
fn push_folded(out: &mut String, c: char) {
    if c.is_ascii() {
        out.push(c);
        return;
    }
    let code = c as u32;
    // Fullwidth ASCII variants (Ｃｌａｕｄｅ).
    if (0xff01..=0xff5e).contains(&code) {
        if let Some(ascii) = char::from_u32(code - 0xfee0) {
            out.push(ascii);
            return;
        }
    }
    // Mathematical alphanumeric blocks (𝐜𝐥𝐚𝐮𝐝𝐞 and kin): each
    // block is 26 capitals, 26 smalls or 10 digits in order.
    const MATH_CAPS: [u32; 12] = [
        0x1d400, 0x1d434, 0x1d468, 0x1d49c, 0x1d504, 0x1d538, 0x1d56c, 0x1d5a0, 0x1d5d4,
        0x1d608, 0x1d63c, 0x1d670,
    ];
    const MATH_SMALLS: [u32; 12] = [
        0x1d41a, 0x1d44e, 0x1d482, 0x1d4b6, 0x1d51e, 0x1d552, 0x1d586, 0x1d5ba, 0x1d5ee,
        0x1d622, 0x1d656, 0x1d68a,
    ];
    const MATH_DIGITS: [u32; 5] = [0x1d7ce, 0x1d7d8, 0x1d7e2, 0x1d7ec, 0x1d7f6];
    for (starts, base, span) in [
        (&MATH_CAPS[..], b'A', 26),
        (&MATH_SMALLS[..], b'a', 26),
        (&MATH_DIGITS[..], b'0', 10),
    ] {
        for start in starts {
            if (*start..*start + span).contains(&code) {
                out.push(char::from(base + (code - start) as u8));
                return;
            }
        }
    }
    // Circled letters (Ⓒⓛⓐⓤⓓⓔ).
    if (0x24b6..=0x24cf).contains(&code) {
        out.push(char::from(b'A' + (code - 0x24b6) as u8));
        return;
    }
    if (0x24d0..=0x24e9).contains(&code) {
        out.push(char::from(b'a' + (code - 0x24d0) as u8));
        return;
    }
    // Letterlike symbols that render as plain letters.
    match c {
        '\u{212a}' => {
            out.push('K');
            return;
        }
        '\u{212b}' => {
            out.push('A');
            return;
        }
        '\u{2126}' => {
            out.push('W');
            return;
        }
        _ => {}
    }
    if let Some(folded) = fold_lower(c) {
        out.push_str(folded);
        return;
    }
    if c.is_uppercase() {
        let mut lower = c.to_lowercase();
        if let (Some(first), None) = (lower.next(), lower.next())
            && first != c
            && let Some(folded) = fold_lower(first)
        {
            out.extend(folded.chars().flat_map(char::to_uppercase));
            return;
        }
    }
    out.push(c);
}

/// The one canonical form of a client id, shared by `initialize`
/// binding and grant/revoke/check. These used to normalise differently
/// (the server stripped controls and capped at 128 chars, the gate only
/// trimmed), so consent granted under a long or control-bearing name
/// silently never matched the bound id. Bounded because the id is
/// cloned into every audit entry — but an over-long id is refused
/// (canonicalises to empty, which grants and binds nothing), never
/// truncated: truncation let consent granted to one long name also
/// cover every distinct name sharing its 128-char prefix. Whitespace
/// runs collapse to one space, unsafe/invisible characters are
/// stripped, and confusable/accented spellings fold to the ASCII
/// they render as, so two ids that look identical in the audit log
/// are the same id (the name is a self-asserted label, not
/// authentication — see module docs — so folding variants together
/// widens nothing an exact-name claim could not already do).
pub(crate) fn canonical_client_id(raw: &str) -> String {
    let mut cleaned = String::new();
    for c in raw.trim().chars() {
        if c.is_whitespace() {
            if !cleaned.is_empty() && !cleaned.ends_with(' ') {
                cleaned.push(' ');
            }
        } else if !is_unsafe_display_char(c) && !is_combining_diacritic(c) {
            push_folded(&mut cleaned, c);
        }
    }
    let cleaned = cleaned.trim();
    if cleaned.chars().count() > 128 {
        String::new()
    } else {
        cleaned.to_string()
    }
}

/// Bounded, display-safe echo of a client-controlled label (method,
/// tool or argument name) for error messages and audit entries.
/// Unsafe characters are replaced with `�`, not stripped: stripping
/// made `pay\u{202e}fees` audit as the distinct name `payfees` (and an
/// all-unsafe name audit as empty, like a missing one), hiding the
/// spoof attempt the log exists to show. Non-ASCII characters are
/// escaped as `\u{…}`: a homoglyph tool name (`аttendance` with a
/// Cyrillic а) otherwise audited identically to the real tool.
/// An ellipsis marks actual truncation, so a cut label cannot pass
/// for an exact 64-char one.
pub(crate) fn bounded_display_label(raw: &str) -> String {
    let mut out = String::new();
    let mut truncated = false;
    for c in raw.chars() {
        let piece = if is_unsafe_display_char(c) {
            "�".to_string()
        } else if c.is_ascii() {
            c.to_string()
        } else {
            format!("\\u{{{:x}}}", c as u32)
        };
        if out.chars().count() + piece.chars().count() > 64 {
            truncated = true;
            break;
        }
        out.push_str(&piece);
    }
    if truncated {
        out.push('…');
    }
    out
}

/// The only scope that exists today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Read,
}

/// In-memory consent allowlist. Deny-by-default: a fresh gate refuses
/// every client until [`ConsentGate::grant`] is called.
#[derive(Default)]
pub struct ConsentGate {
    granted: HashSet<(String, Scope)>,
    /// Demo mode grants read to any client id. Only for the mock core;
    /// never enable alongside a real core.
    demo_allow_all: bool,
}

/// Redacted: the granted client names are the student's own local
/// labels and must not ride into a log line via a stray `{:?}`.
impl std::fmt::Debug for ConsentGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConsentGate")
            .field("grants", &self.granted.len())
            .field("demo_allow_all", &self.demo_allow_all)
            .finish()
    }
}

impl ConsentGate {
    pub fn deny_all() -> Self {
        Self::default()
    }

    /// Mock/demo only: every client may read the invented demo data.
    pub fn demo_allow_all() -> Self {
        Self {
            granted: HashSet::new(),
            demo_allow_all: true,
        }
    }

    pub fn grant(&mut self, client_id: impl Into<String>, scope: Scope) {
        // Grant/revoke/check all canonicalise exactly as `initialize`
        // binds, and an empty canonical id can never be granted (it
        // would match an anonymous client).
        let client_id = canonical_client_id(&client_id.into());
        if !client_id.is_empty() {
            self.granted.insert((client_id, scope));
        }
    }

    /// How many distinct (client, scope) grants the gate holds.
    /// Duplicate, canonicalising-equal and empty-canonical names
    /// are not separate grants, so a launch log counting names
    /// would overstate who was consented (and miss that a
    /// control-only name granted nobody at all).
    pub fn grant_count(&self) -> usize {
        self.granted.len()
    }

    pub fn revoke(&mut self, client_id: &str, scope: Scope) {
        self.granted
            .remove(&(canonical_client_id(client_id), scope));
        // As with `revoke_all`: in demo allow-all mode a per-client
        // revocation that leaves allow-all on is a no-op, so revoking
        // ends demo mode. Demo consent is mock-only either way.
        self.demo_allow_all = false;
    }

    pub fn revoke_all(&mut self, client_id: &str) {
        let client_id = canonical_client_id(client_id);
        self.granted.retain(|(id, _)| id != &client_id);
        // Revoking must also end demo allow-all, or the revocation is a
        // no-op for every client.
        self.demo_allow_all = false;
    }

    /// Ends demo allow-all mode (mock core only).
    pub fn disable_demo_allow_all(&mut self) {
        self.demo_allow_all = false;
    }

    pub fn check(&self, client_id: &str, scope: Scope) -> Result<(), CoreError> {
        let client_id = canonical_client_id(client_id);
        // An empty id matches nothing, not even demo allow-all.
        // Demo allow-all is read-only by construction: it must
        // never satisfy a future write scope just because the
        // scope enum grew one.
        if !client_id.is_empty()
            && ((self.demo_allow_all && scope == Scope::Read)
                || self.granted.contains(&(client_id.clone(), scope)))
        {
            Ok(())
        } else {
            Err(CoreError::ConsentRequired { client_id })
        }
    }
}
