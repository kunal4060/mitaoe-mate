use super::*;

#[test]
fn versioned_files_wait_a_day_scripts_check_first() {
    let plan = |path: &str, checked| erp_asset_plan(path.into(), checked, DAY_MS);
    assert_eq!(plan("/erp/content", Some(0)), ErpAssetPlan::Pass);
    assert_eq!(plan("/erp/assets/../x.css", None), ErpAssetPlan::Pass);
    assert_eq!(plan("/erp/assets/a.css", None), ErpAssetPlan::Fetch);
    assert_eq!(
        plan("/erp/assets/a.JS", Some(DAY_MS)),
        ErpAssetPlan::CheckFirst
    );
    assert_eq!(
        plan("/erp/webjars/j.js", Some(1)),
        ErpAssetPlan::Serve { recheck: false }
    );
    assert_eq!(
        plan("/erp/webjars/j.js", Some(0)),
        ErpAssetPlan::Serve { recheck: true }
    );
    assert_eq!(
        plan("/erp/assets/a.png", Some(DAY_MS - 1)),
        ErpAssetPlan::Serve { recheck: false }
    );
    // A version query does not turn a script into a plain asset, and encoded
    // traversal is traversal.
    assert_eq!(
        plan("/erp/assets/a.js?v=2", Some(DAY_MS)),
        ErpAssetPlan::CheckFirst
    );
    assert_eq!(
        plan("/erp/assets/a.mjs", Some(DAY_MS)),
        ErpAssetPlan::CheckFirst
    );
    assert_eq!(
        plan("/erp/assets/%2e%2e/secret.css", None),
        ErpAssetPlan::Pass
    );
    assert_eq!(plan("/erp/assets/a%2fb.css", None), ErpAssetPlan::Pass);
    assert_eq!(plan(r"/erp/assets/a\b.css", None), ErpAssetPlan::Pass);
    // A future check stamp rechecks instead of serving stale forever.
    assert_eq!(
        plan("/erp/webjars/j.js", Some(DAY_MS + 1)),
        ErpAssetPlan::Serve { recheck: true }
    );
}

#[test]
fn script_suffixes_and_encoded_controls_never_serve_unchecked() {
    let plan = |path: &str, checked| erp_asset_plan(path.into(), checked, DAY_MS);
    // Path parameters and a trailing slash do not turn a script into a
    // plain asset that may be served from the saved copy unchecked.
    assert_eq!(
        plan("/erp/assets/a.js;jsessionid=1", Some(DAY_MS)),
        ErpAssetPlan::CheckFirst
    );
    assert_eq!(
        plan("/erp/assets/a.mjs/", Some(DAY_MS)),
        ErpAssetPlan::CheckFirst
    );
    // An encoded NUL/control can rename the file once decoded.
    assert_eq!(plan("/erp/assets/a.js%00.png", None), ErpAssetPlan::Pass);
    assert_eq!(plan("/erp/assets/a%1fb.css", None), ErpAssetPlan::Pass);
    assert_eq!(plan("/erp/assets/a%7fb.css", None), ErpAssetPlan::Pass);
}
