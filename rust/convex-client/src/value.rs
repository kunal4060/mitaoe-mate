//! Convex values as plain JSON. The app sends and reads float64, strings, arrays, objects, null
//! and bytes (`vtop:fetch` answers a packed page as an `ArrayBuffer`), which Convex's JSON
//! format writes as themselves and `{"$bytes": base64}`; its other tagged forms
//! (`{"$integer": ..}`) are refused rather than passed on as objects.

use std::collections::BTreeMap;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;

use super::wire::WireError;

/// A Convex value in Convex's JSON format.
#[derive(Clone, PartialEq, Eq)]
pub struct ConvexValue(pub Value);

/// Never the value: results can carry a regno, a sealed body or a token, so
/// a `ServerMessage`/`FunctionResult` in a log line or panic must not carry
/// them with it (as `SerializedArgs` in `wire`).
impl std::fmt::Debug for ConvexValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConvexValue(<redacted>)")
    }
}

impl ConvexValue {
    pub fn array(items: Vec<ConvexValue>) -> Self {
        Self(Value::Array(items.into_iter().map(|item| item.0).collect()))
    }

    pub fn object(fields: BTreeMap<String, ConvexValue>) -> Self {
        Self(Value::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key, value.0))
                .collect(),
        ))
    }
}

/// Maximum container nesting depth accepted in a [`ConvexValue`].
const MAX_VALUE_DEPTH: usize = 64;

impl TryFrom<Value> for ConvexValue {
    type Error = WireError;

    fn try_from(mut value: Value) -> Result<Self, WireError> {
        check(&value, 0)?;
        whole_numbers(&mut value, 0);
        Ok(Self(value))
    }
}

/// Convex numbers are float64 and arrive as `1.0`, which serde won't read into an integer field:
/// a whole float that an f64 holds exactly becomes an integer.
fn whole_numbers(value: &mut Value, depth: usize) {
    const EXACT: f64 = 9_007_199_254_740_992.0; // 2^53
    debug_assert!(depth <= MAX_VALUE_DEPTH);
    if depth > MAX_VALUE_DEPTH {
        return;
    }
    match value {
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| whole_numbers(item, depth + 1)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|item| whole_numbers(item, depth + 1)),
        Value::Number(number) if !number.is_i64() && !number.is_u64() => {
            if let Some(float) = number.as_f64()
                && float.fract() == 0.0
                && float.abs() <= EXACT
                // Convex float64 keeps -0.0 distinct from 0; don't collapse it.
                && !(float == 0.0 && float.is_sign_negative())
            {
                #[expect(clippy::cast_possible_truncation, reason = "whole and within 2^53")]
                let whole = float as i64;
                *value = Value::from(whole);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

impl From<ConvexValue> for Value {
    fn from(value: ConvexValue) -> Self {
        value.0
    }
}

fn check(value: &Value, depth: usize) -> Result<(), WireError> {
    if depth > MAX_VALUE_DEPTH {
        return Err(WireError::from(format!(
            "Convex value exceeds maximum nesting depth of {MAX_VALUE_DEPTH}"
        )));
    }
    match value {
        Value::Array(items) => items.iter().try_for_each(|item| check(item, depth + 1)),
        Value::Object(fields) => {
            // `$`-prefixed keys are Convex's tagged forms, never plain fields: the only
            // one passed on is a lone `$bytes` holding base64. Anything else (a lone
            // `$integer`, `$bytes` beside other fields, `$bytes` of a non-string or of
            // invalid base64) is refused here instead of reaching the server as a
            // malformed argument or the app as a plain object it can't read as bytes.
            if let Some(key) = fields.keys().find(|key| key.starts_with('$')) {
                let valid_bytes = fields.len() == 1
                    && key == "$bytes"
                    && fields
                        .get("$bytes")
                        .and_then(Value::as_str)
                        .is_some_and(|text| STANDARD.decode(text).is_ok());
                if !valid_bytes {
                    let _ = key;
                    return Err(WireError::from(
                        "unsupported Convex tagged value".to_string(),
                    ));
                }
                return Ok(());
            }
            fields.values().try_for_each(|item| check(item, depth + 1))
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => Ok(()),
    }
}

/// The bytes of a `{"$bytes": base64}` value; None for any other value.
pub fn bytes(value: &Value) -> Option<Vec<u8>> {
    let Value::Object(fields) = value else {
        return None;
    };
    let text = fields
        .get("$bytes")
        .filter(|_| fields.len() == 1)?
        .as_str()?;
    STANDARD.decode(text).ok()
}

/// A function's `ConvexError`: a generic message and the thrown data.
#[derive(Clone, PartialEq, Eq)]
pub struct ConvexError {
    pub message: String,
    pub data: ConvexValue,
}

/// Never the message or data: both are server text that can quote student
/// data, so a `FunctionResult`/`QueryResults` in a log line or panic must
/// not carry them (as `CallError` and `ErrorPayload`).
impl std::fmt::Debug for ConvexError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConvexError(<redacted>)")
    }
}
