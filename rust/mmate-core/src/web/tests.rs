use super::*;

#[tokio::test]
async fn signed_out_has_no_web_session() {
    // Not `Core::new`: that starts the process-wide log, which another test owns.
    let dir = std::env::temp_dir().join(format!("mmate-core-web-{}", std::process::id()));
    // A leftover signed-in account from a crashed run at the same pid
    // would make this "signed out" core signed in.
    let _ = std::fs::remove_dir_all(&dir);
    let core = Core::for_test(dir);
    assert_eq!(
        core.web_session("f-web".into(), false).await,
        Err(CoreError::NotSignedIn)
    );
    assert_eq!(
        core.web_session("f-web".into(), true).await,
        Err(CoreError::NotSignedIn)
    );
}
