//! Saves real VTOP login CAPTCHAs with today's solver answers, for testing a
//! new decoder: `cargo run -p vtop-client --example captcha_samples -- [count]`.
//!
//! Each sample opens a fresh session (GET /vtop/open/page, then the prelogin
//! POST) and never signs in. Writes `rust/vtop-proto/tests/captchas/<n>.jpg`
//! and `answers.json`.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command-line tool: each sample's answer or error is the output"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use vtop_client::parser::page;

const BASE: &str = vtop_client::VTOP_ORIGIN;
const CA_PEM: &str = vtop_client::client::VITAP_INTERMEDIATE_CA_PEM;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let count: usize = std::env::args()
        .nth(1)
        .map(|n| n.parse())
        .transpose()?
        .unwrap_or(50);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vtop-proto/tests/captchas");
    std::fs::create_dir_all(&dir)?;
    if count == 0 {
        return Ok(());
    }
    // Merge with the answers already on disk: a shorter (or wholly
    // failing) run must not orphan the samples it did not overwrite by
    // replacing their answers with only this run's, or with none.
    let answers_path = dir.join("answers.json");
    let mut answers: BTreeMap<String, String> = match std::fs::read_to_string(&answers_path) {
        Ok(text) => serde_json::from_str(&text)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
        Err(error) => return Err(error.into()),
    };
    let mut n = 0;
    let mut failures = 0;
    while n < count {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        match sample().await {
            Ok((bytes, answer)) => {
                failures = 0;
                n += 1;
                let name = format!("{n}.jpg");
                let image_path = dir.join(&name);
                // An existing image that cannot be read must not be
                // treated as absent: the restore below would delete it.
                let previous = match std::fs::read(&image_path) {
                    Ok(old) => Some(old),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => return Err(error.into()),
                };
                answers.insert(name.clone(), answer.clone());
                // Serialise before touching the image, so a failure here
                // cannot leave a new image labelled with the old answer.
                let answers_text = serde_json::to_string_pretty(&answers)? + "\n";
                // Save now, not only at the end, and atomically: a crash
                // mid-write must not truncate the image or answers.json
                // and leave the pair disagreeing (or the answers gone).
                write_atomic(&image_path, &bytes)?;
                if let Err(error) = write_atomic(&answers_path, answers_text.as_bytes()) {
                    // Put the old image back (or remove the new one) so
                    // the pair never disagrees.
                    match previous {
                        Some(old) => {
                            let _ = write_atomic(&image_path, &old);
                        }
                        None => {
                            let _ = std::fs::remove_file(&image_path);
                        }
                    }
                    return Err(error.into());
                }
                println!("{name}: {answer}");
            }
            Err(error) => {
                eprintln!("sample failed: {error}");
                failures += 1;
                if failures >= 10 {
                    // A down VTOP must not spin forever, and the samples
                    // already saved keep their answers.
                    break;
                }
            }
        }
    }
    if n < count {
        // An incomplete run is not a success a caller may build on.
        return Err(format!("only {n} of {count} CAPTCHA samples saved").into());
    }
    Ok(())
}

/// Writes `bytes` to `path` via a sibling temp file and rename, so a
/// crash mid-write leaves the old file intact instead of a truncated one.
fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    // Per-process temp name: two runs at once sharing one temp file
    // would rename each other's half-written samples into place.
    let temp = path.with_extension(format!("tmp{}", std::process::id()));
    let write = || -> std::io::Result<()> {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    };
    if let Err(error) = write() {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

/// One fresh session: the raw CAPTCHA image and the solver's answer.
async fn sample() -> Result<(Vec<u8>, String), Box<dyn std::error::Error>> {
    let http = vtop_client::client::https_client(&[CA_PEM])
        .cookie_store(true)
        .user_agent("Mozilla/5.0 (X11; Linux x86_64; rv:157.0) Gecko/20100101 Firefox/157.0")
        .timeout(Duration::from_secs(20))
        .build()?;
    let landing = http
        .get(format!("{BASE}/vtop/open/page"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let csrf = page::extract_csrf_token(&landing).ok_or("landing page had no CSRF token")?;
    let prelogin = http
        .post(format!("{BASE}/vtop/prelogin/setup"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(format!(
            "_csrf={}&flag=VTOP",
            vtop_client::http::url_encode(&csrf)
        ))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let data_url = page::extract_captcha_data(&prelogin).ok_or("prelogin page had no CAPTCHA")?;
    let answer = vtop_client::solve_captcha(&data_url)?;
    let (_, encoded) = data_url.split_once(',').ok_or("bad data URL")?;
    // The solver tolerates line-wrapped base64; the decoder does not.
    let encoded: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    Ok((STANDARD.decode(encoded)?, answer))
}
