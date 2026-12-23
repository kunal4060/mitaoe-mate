use super::*;

#[tokio::test]
async fn demo_assistant_answers_are_labelled_refusals_never_fictional_data() {
    // Signed in as the demo account, the bundle's fictional timetable,
    // attendance, marks and grades are in the cache the assistant reads.
    // Every ask must get the labelled refusal, never those figures bare:
    // the assistant relays them as the student's own.
    let dir =
        std::env::temp_dir().join(format!("mmate-core-assistant-demo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let core = Core::open(
        "assistant-demo".into(),
        dir.to_string_lossy().to_string(),
        crate::tests::shared_cache(),
        crate::Shared::default(),
    )
    .unwrap();
    assert!(
        core.sign_in(
            "assistant-demo-sign-in".into(),
            crate::demo::USERNAME.into(),
            crate::demo::PASSWORD.into(),
        )
        .await
        .is_ok()
    );
    assert!(core.is_demo());
    for ask in [
        AssistantAsk::NextClass,
        AssistantAsk::Classes { days_from_today: 0 },
        AssistantAsk::Attendance,
        AssistantAsk::AttendancePlan,
        AssistantAsk::Exams { include_past: true },
        AssistantAsk::Marks,
        AssistantAsk::Grades,
        AssistantAsk::Calendar {
            from_days_from_today: 0,
            days: 30,
        },
    ] {
        let answer = core.assistant("assistant-demo-ask".into(), ask);
        let parsed: Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(parsed["demo"], json!(true), "{answer}");
        assert_eq!(parsed["data"], Value::Null, "{answer}");
        // No fictional bundle figure rides along in the refusal.
        assert!(!answer.contains("Data Structures"), "{answer}");
        assert!(!answer.contains("23CS301"), "{answer}");
    }
}

#[test]
fn signed_out_assistant_is_empty_not_demo_labelled() {
    // The refusal is demo-only: with nobody signed in the answers keep
    // their nothing-saved shapes, not the demo payload.
    let dir = std::env::temp_dir().join(format!("mmate-core-assistant-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let core = Core::for_test(&dir);
    assert_eq!(
        core.assistant("assistant-out".into(), AssistantAsk::Attendance),
        "[]"
    );
    assert_eq!(
        core.assistant("assistant-out".into(), AssistantAsk::NextClass),
        "null"
    );
}

#[test]
fn marks_figures_are_null_until_declared() {
    // Negative/non-finite figures are drift, never a relayed score;
    // an undeclared component relays null, never 0.
    assert_eq!(sane_figure(None), None);
    assert_eq!(sane_figure(Some(-1.0)), None);
    assert_eq!(sane_figure(Some(f64::NAN)), None);
    assert_eq!(sane_figure(Some(0.0)), Some(0.0));
}
