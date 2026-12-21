//! `ErrorPayload::get_data` had no caller and no test. Pin both arms so
//! a refactor cannot start reporting a plain message as carrying data
//! (or drop the structured data a Convex error sent).

use convex_client::wire::ErrorPayload;

#[test]
fn get_data_only_for_error_data_payloads() {
    let plain: ErrorPayload<i32> = ErrorPayload::Message("boom".to_string());
    assert_eq!(plain.get_data(), None);
    assert_eq!(plain.get_message(), "boom");

    let structured = ErrorPayload::ErrorData {
        message: "boom".to_string(),
        data: 42,
    };
    assert_eq!(structured.get_data(), Some(&42));
    assert_eq!(structured.get_message(), "boom");
}
