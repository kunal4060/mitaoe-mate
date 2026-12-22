use std::fs;

use super::*;

fn dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("vmate-core-device-{name}-{}", std::process::id()));
    // A leftover from an earlier run, if any.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn device_json_keeps_its_format() {
    let file = r#"{"seed":"c2VlZA","seal_secret":"c2Vj","seal_key":"a2V5","refresh":{"server":"https://","token":"tok","regno":"22BCE0001"},"push_token":"fcm","clock_offset":-3}"#;
    let stored: StoredDevice = serde_json::from_str(file).unwrap();
    let device = Device::from(stored);
    assert_eq!(
        serde_json::to_string(&StoredDevice::from(&device)).unwrap(),
        file
    );
    // From before the refresh token, the FCM token and the clock offset.
    let old: StoredDevice =
        serde_json::from_str(r#"{"seed":"s","seal_secret":"x","seal_key":"k"}"#).unwrap();
    let old = Device::from(old);
    assert_eq!(
        serde_json::to_string(&StoredDevice::from(&old)).unwrap(),
        r#"{"seed":"s","seal_secret":"x","seal_key":"k","refresh":null,"push_token":null,"clock_offset":0}"#
    );
}

#[test]
fn the_device_is_read_once_and_kept_per_core() {
    let dir = dir("kept");
    let core = Core::for_test(&dir);
    let seed = core.device().seed;
    core.set_clock_offset(42);
    // Every signed call asks for the clock: it comes from memory, not the file.
    fs::write(dir.join(FILE), "not json").unwrap();
    assert_eq!(core.server_now() - core.shared.unix_now(), 42);
    assert_eq!(core.device().seed, seed);
    core.set_clock_offset(7);

    // Another core reads what this one wrote.
    let other = Core::for_test(&dir);
    let device = other.device();
    assert!(device.seed == seed && device.clock_offset == 7);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_created_device_survives_its_first_write_failing() {
    use std::sync::Arc;

    use crate::runtime::ManualClock;
    use crate::store::fs::InMemoryFs;

    let fs = Arc::new(InMemoryFs::new());
    let core = Core::open_simulated(
        std::path::Path::new("/sim/device-enospc"),
        fs.clone(),
        Arc::new(ManualClock::default()),
    )
    .unwrap();
    fs.fail_writes_enospc(true);
    core.keep_refresh_and_jwt(
        Some(Refresh {
            server: "https://server.example.com".into(),
            token: SecretString::from("tok".to_owned()),
            regno: "22BCE0001".into(),
        }),
        None,
    );
    // The identity and the token handed in are the ones kept, not a
    // regenerated device with no refresh on the next call.
    let device = core.device();
    assert_eq!(
        device.refresh.as_ref().map(|r| r.token.expose()),
        Some("tok")
    );
    assert_eq!(core.device().seed, device.seed);
}
