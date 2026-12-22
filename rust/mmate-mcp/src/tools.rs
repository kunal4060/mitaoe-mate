//! The 14 read-only tool definitions and their dispatch onto
//! [`CoreData`]. This list is the whole surface: no write tool, and no
//! payment tool ever (PLAN.md section 4d) — a test pins both facts.

use serde_json::{Map, Value, json};

use crate::consent::{bounded_display_label, is_unsafe_display_char};
use crate::core::{AttendanceHistoryArgs, CoreData, NoticesArgs, Snapshot};
use crate::error::CoreError;

/// Tool names, in listing order.
pub const TOOL_NAMES: [&str; 14] = [
    "attendance",
    "attendance_history",
    "timetable",
    "today_classes",
    "internal_marks",
    "results",
    "fees_readonly",
    "notices",
    "exam_schedule",
    "admit_card_status",
    "courses",
    "profile",
    "placements",
    "holidays",
];

fn no_args_schema() -> Value {
    json!({"type": "object", "properties": {}, "additionalProperties": false})
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
        "annotations": {
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false
        }
    })
}

/// `tools/list` payload. Every description states the section 4e honesty
/// limits so an AI client cannot over-claim from the result.
pub fn tool_definitions() -> Value {
    json!([
        tool(
            "attendance",
            "Overall and subject-wise attendance percent as printed by the ERP. \
             Per course, component, faculty_name and classes_od are null when \
             the printed table has no such column (null is not zero; a printed \
             0 stays 0). No skip/buffer verdict: the 75% line is app-side \
             config until the rule is sourced. Response carries a freshness \
             stamp.",
            no_args_schema(),
        ),
        tool(
            "attendance_history",
            "Date-wise attendance entries (status Present/Absent/Od, with \
             the ERP's printed label PRESENT/ABSENT/OD), optionally for one \
             course_code, newest first, optionally limited.",
            json!({
                "type": "object",
                "properties": {
                    "course_code": {"type": "string", "minLength": 1, "maxLength": 128, "pattern": "\\S"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 500}
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "timetable",
            "Week class timetable: slot and course code, course name joined \
             from Course Registered. The ERP prints no faculty or room; \
             none is invented.",
            no_args_schema(),
        ),
        tool(
            "today_classes",
            "Today's classes: slot and course code (name joined). No faculty \
             or room — the ERP does not print them.",
            no_args_schema(),
        ),
        tool(
            "internal_marks",
            "Internal marks per subject with the component breakdown as \
             printed. Components are generic; no IA/MSE/ESE scheme is assumed.",
            no_args_schema(),
        ),
        tool(
            "results",
            "Published results as printed: per-semester summaries \
             (registered/failed courses, registered/earned credits, \
             SGPA/CGPA, result date), with top-level sgpa/cgpa mirroring \
             the last summary row. Empty summaries and published=false \
             until the ERP posts them; SGPA/CGPA are ERP-printed, never \
             recomputed.",
            no_args_schema(),
        ),
        tool(
            "fees_readonly",
            "Fee rows as printed per ledger (year/semester/category; \
             applied/paid/excess/outstanding amount in paise; \
             receipt_date, receipt_no and cancelled when printed, null \
             when not — a row with cancelled YES is void and must not \
             be counted in any total, and receipt_no is printed text \
             only, never a link; installments with label, due date, \
             fine and payable amount in paise if printed, null when \
             not). Read-only display only: there is no payment \
             tool, payment link or pay action, in the app or via MCP.",
            no_args_schema(),
        ),
        tool(
            "notices",
            "Notices, announcements and notifications, newest first, \
             optionally limited, with attachment metadata. Attachment \
             downloads stay in the app.",
            json!({
                "type": "object",
                "properties": {
                    "limit": {"type": "integer", "minimum": 1, "maximum": 200}
                },
                "additionalProperties": false
            }),
        ),
        tool(
            "exam_schedule",
            "Exam timetable and exam-registration status as printed. Exam \
             dates come from the ERP, never hard-coded.",
            no_args_schema(),
        ),
        tool(
            "admit_card_status",
            "Whether the admit card download is available, and the \
             admit-card rows with seat_no as printed.",
            no_args_schema(),
        ),
        tool(
            "courses",
            "Registered courses: code, name, credits and flags as printed, \
             plus section, course_status, exam_type and registration_type \
             verbatim when the ERP prints them (null when it does not).",
            no_args_schema(),
        ),
        tool(
            "profile",
            "Redacted student profile summary (name/branch/semester level). \
             Address, qualification and disciplinary details are not \
             exposed via MCP.",
            no_args_schema(),
        ),
        tool(
            "placements",
            "Scheduled placement drives as printed (company, date, salary, \
             eligibility). No inferred eligibility verdict.",
            no_args_schema(),
        ),
        tool(
            "holidays",
            "Holiday list as printed by the ERP.",
            no_args_schema(),
        ),
    ])
}

fn invalid(detail: impl Into<String>) -> CoreError {
    CoreError::InvalidArgument {
        detail: detail.into(),
    }
}

/// Reject unknown keys and wrong types instead of silently ignoring
/// them: an AI client passing `pay: true` or a stray credential field
/// must get a loud refusal, not a quietly different call.
fn check_keys(args: &Map<String, Value>, allowed: &[&str]) -> Result<(), CoreError> {
    for key in args.keys() {
        if !allowed.contains(&key.as_str()) {
            // Echo only a bounded, display-safe label: argument
            // names are client-controlled and errors are logged/shown.
            return Err(invalid(format!(
                "unknown argument '{}'",
                bounded_display_label(key)
            )));
        }
    }
    Ok(())
}

fn opt_string(args: &Map<String, Value>, key: &str) -> Result<Option<String>, CoreError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            // Bounded, trimmed, control-free: an unbounded string
            // argument is a memory/log vector into the core, and a
            // whitespace-only filter silently matching nothing reads
            // as "no history" instead of a bad argument.
            let trimmed = s.trim();
            if trimmed.is_empty()
                || trimmed.chars().count() > 128
                || trimmed.chars().any(is_unsafe_display_char)
            {
                Err(invalid(format!(
                    "argument '{key}' must be a non-empty string of at most 128 characters"
                )))
            } else {
                Ok(Some(trimmed.to_string()))
            }
        }
        Some(_) => Err(invalid(format!("argument '{key}' must be a string"))),
    }
}

fn opt_limit(args: &Map<String, Value>, max: u64) -> Result<Option<u32>, CoreError> {
    match args.get("limit") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => match value.as_u64() {
            Some(n) if (1..=max).contains(&n) => Ok(Some(n as u32)),
            _ => Err(invalid(format!(
                "argument 'limit' must be an integer between 1 and {max}"
            ))),
        },
    }
}

fn no_args(args: &Map<String, Value>) -> Result<(), CoreError> {
    check_keys(args, &[])
}

/// Dispatch one validated tool call onto the core. `Err` here is a tool
/// execution error (consent/session/drift/…), except an unknown tool
/// name, which the server maps to a JSON-RPC invalid-params error.
pub fn call_tool(
    core: &dyn CoreData,
    name: &str,
    arguments: Option<&Value>,
) -> Result<Snapshot, CoreError> {
    let empty = Map::new();
    let args = match arguments {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(map)) => map,
        Some(_) => return Err(invalid("tool arguments must be an object")),
    };
    match name {
        "attendance" => {
            no_args(args)?;
            core.attendance()
        }
        "attendance_history" => {
            check_keys(args, &["course_code", "limit"])?;
            core.attendance_history(&AttendanceHistoryArgs {
                course_code: opt_string(args, "course_code")?,
                limit: opt_limit(args, 500)?,
            })
        }
        "timetable" => {
            no_args(args)?;
            core.timetable()
        }
        "today_classes" => {
            no_args(args)?;
            core.today_classes()
        }
        "internal_marks" => {
            no_args(args)?;
            core.internal_marks()
        }
        "results" => {
            no_args(args)?;
            core.results()
        }
        "fees_readonly" => {
            no_args(args)?;
            core.fees_readonly()
        }
        "notices" => {
            check_keys(args, &["limit"])?;
            core.notices(&NoticesArgs {
                limit: opt_limit(args, 200)?,
            })
        }
        "exam_schedule" => {
            no_args(args)?;
            core.exam_schedule()
        }
        "admit_card_status" => {
            no_args(args)?;
            core.admit_card_status()
        }
        "courses" => {
            no_args(args)?;
            core.courses()
        }
        "profile" => {
            no_args(args)?;
            core.profile()
        }
        "placements" => {
            no_args(args)?;
            core.placements()
        }
        "holidays" => {
            no_args(args)?;
            core.holidays()
        }
        other => Err(invalid(format!(
            "unknown tool '{}'",
            bounded_display_label(other)
        ))),
    }
}
