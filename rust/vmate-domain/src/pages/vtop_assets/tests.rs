use super::*;

#[test]
fn versioned_files_wait_a_day_scripts_check_first() {
    let plan = |path: &str, checked| vtop_asset_plan(path.into(), checked, DAY_MS);
    assert_eq!(plan("/vtop/content", Some(0)), VtopAssetPlan::Pass);
    assert_eq!(plan("/vtop/assets/../x.css", None), VtopAssetPlan::Pass);
    assert_eq!(plan("/vtop/assets/a.css", None), VtopAssetPlan::Fetch);
    assert_eq!(
        plan("/vtop/assets/a.JS", Some(DAY_MS)),
        VtopAssetPlan::CheckFirst
    );
    assert_eq!(
        plan("/vtop/webjars/j.js", Some(1)),
        VtopAssetPlan::Serve { recheck: false }
    );
    assert_eq!(
        plan("/vtop/webjars/j.js", Some(0)),
        VtopAssetPlan::Serve { recheck: true }
    );
    assert_eq!(
        plan("/vtop/assets/a.png", Some(DAY_MS - 1)),
        VtopAssetPlan::Serve { recheck: false }
    );
    // A version query does not turn a script into a plain asset, and encoded
    // traversal is traversal.
    assert_eq!(
        plan("/vtop/assets/a.js?v=2", Some(DAY_MS)),
        VtopAssetPlan::CheckFirst
    );
    assert_eq!(
        plan("/vtop/assets/a.mjs", Some(DAY_MS)),
        VtopAssetPlan::CheckFirst
    );
    assert_eq!(
        plan("/vtop/assets/%2e%2e/secret.css", None),
        VtopAssetPlan::Pass
    );
    assert_eq!(plan("/vtop/assets/a%2fb.css", None), VtopAssetPlan::Pass);
    assert_eq!(plan(r"/vtop/assets/a\b.css", None), VtopAssetPlan::Pass);
    // A future check stamp rechecks instead of serving stale forever.
    assert_eq!(
        plan("/vtop/webjars/j.js", Some(DAY_MS + 1)),
        VtopAssetPlan::Serve { recheck: true }
    );
}

#[test]
fn script_suffixes_and_encoded_controls_never_serve_unchecked() {
    let plan = |path: &str, checked| vtop_asset_plan(path.into(), checked, DAY_MS);
    // Path parameters and a trailing slash do not turn a script into a
    // plain asset that may be served from the saved copy unchecked.
    assert_eq!(
        plan("/vtop/assets/a.js;jsessionid=1", Some(DAY_MS)),
        VtopAssetPlan::CheckFirst
    );
    assert_eq!(
        plan("/vtop/assets/a.mjs/", Some(DAY_MS)),
        VtopAssetPlan::CheckFirst
    );
    // An encoded NUL/control can rename the file once decoded.
    assert_eq!(plan("/vtop/assets/a.js%00.png", None), VtopAssetPlan::Pass);
    assert_eq!(plan("/vtop/assets/a%1fb.css", None), VtopAssetPlan::Pass);
    assert_eq!(plan("/vtop/assets/a%7fb.css", None), VtopAssetPlan::Pass);
}
