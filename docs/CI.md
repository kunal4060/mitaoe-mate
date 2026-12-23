# CI — what it proves, what it does not, current state

GitHub Actions is the compiler for this repo: the dev VM has no Android SDK,
cargo, or Java build proof, so nothing below was verified by a local build.
This file started as a static cross-check of the workflow files against the
tree as of 21 Dec 2026 (scaffold copy of Vitap Mate, renamed); it now also
records the first real runs. Counts in "Static verification" are
scaffold-time and go stale as the tree grows (30 `module.yaml` files at
last count; biometric/outing modules removed) — run results below are the proof, counts are not.

## Post-wiring snapshot (23 Dec 2026 — local tree, not pushed)

The post-wiring tree (11 pages' converters/accessors/watch rows, demo
seeding over 26 bundle keys, predicate-guarded multi-identity demo
judgement, exam-fee guard, security F1/F2 fixes, theme Fixed roles +
per-pack icons) has **not been pushed, and no CI-green run or APK is
claimed for it**. Local test snapshot (23 Dec 2026, pre-push tree; counts only, not a green claim): Kotlin 906/848/58 discovered @Test methods; mmate-core demo-filter 24, erp_recent 22; last recorded full mmate-core run 442 pass / 1 fail — failing test, run time and command not recorded, and no re-run is recorded after the 05:48 IST erp_recent.rs/demo.rs edits, so treat the 442/1 figure as stale until re-run. Manual captcha only; auto-captcha uncalibrated. No push, CI-green or APK claimed for this state. Proof
for this state comes only from a push + App Build / Rust Check runs
on that head (and, for live ERP behaviour, the student-present
manual-captcha sitting; auto-captcha stays uncalibrated/off, payment
never). The 21 Dec table below is dated history.

## Dated CI snapshot (21 Dec 2026, ~16:45 IST — history, NOT current state)

> **Current CI proof (23 Dec 2026):** latest evidenced runs are
> **App Build #78 FAILED** and **Rust Check #42 GREEN** (01:14 IST
> check; #68–#78 failure sequence in docs/PER-ERROR-REPORT-23DEC.md).
> Earlier green baseline: App Build #60 + Rust Check #27 SUCCESS
> (22 Dec, debug APK uploaded). The post-wiring tree above is not
> pushed, so no CI-green/APK is claimed for it. The 21 Dec table
> below is preserved as dated history only.

| Workflow | Latest evidence | Result |
|---|---|---|
| App Build #22 | [run 50783384858](https://github.com/kunal4060/mitaoe-mate/actions/runs/50783384858), manual dispatch at `4b79a2d3`, 18m38s | **GREEN once** — detekt + Build APK (incl. `./kotlin test`) both passed; debug APK 31.7 MB on the runner, uploaded artifact `mitaoemate-debug-apk` 30.2 MB, both ABIs' `libmmate_ffi.so` verified inside |
| App Build #30 | [run 50787815447](https://github.com/kunal4060/mitaoe-mate/actions/runs/50787815447) at `b6ad6bcb` | In progress at snapshot; #23–#29 were cancelled by concurrency (`cancel-in-progress`) during a burst of pushes, not failures |
| Rust Check #14 | [run 50786850939](https://github.com/kunal4060/mitaoe-mate/actions/runs/50786850939) at `12b2ea17` | **RED** — deny green, workspace + erp fmt green, workspace clippy green; erp-proto clippy red, workspace tests red (causes below) |
| Rust Check #15 | [run 50787815496](https://github.com/kunal4060/mitaoe-mate/actions/runs/50787815496) at `b6ad6bcb` | **RED** — same shape: deny + fmt green, erp-proto clippy red, workspace tests red (causes below) |
| Maintenance #1 | [run 50782787047](https://github.com/kunal4060/mitaoe-mate/actions/runs/50782787047), manual dispatch | **GREEN** — fmt/lock refresh verified in-job and committed by the bot |

So, at that 21 Dec snapshot: the Android pipeline was proven end to end
once; Rust was not green yet. (Superseded since: #60/#27 green baseline
22 Dec, then App Build #78 FAILED / Rust Check #42 GREEN — see current
proof note above. Per-head green pair is still the bar for any new head.)

### Why Rust Check is red (#14 → #15)

- **erp-proto clippy** (`cargo clippy --all-targets -- -D warnings`, so test
  code compiles too): #14 failed with 7× `error[E0599]: no method named
  is_empty found for struct PageSpec<T>` in `rust/erp-proto/tests/fixtures.rs`
  (lines 54, 82, 154, 161, 265, 277, 356) — tests called `SPEC.is_empty(&data)`
  before the method existed (it was only a fn-pointer field). That was fixed
  between runs; #15 is down to 1 error: `error[E0277]: can't compare str
  with &str` at `tests/fixtures.rs:494`. The erp **test step never runs**
  while clippy fails to compile the test target, so erp fixture tests have
  no CI result yet either way.
- **Workspace tests** (`cargo test --workspace`, failure is in `mmate-core`
  lib tests): #14 = 473 passed / 5 failed / 2 ignored; #15 = 474 passed /
  4 failed / 2 ignored. Remaining failures at #15, all in code the P0 purge
  (RED-TEAM-2 P0-1/P0-2) is deleting or rewiring, so expect them to move,
  not to be fixed in place:
  - `demo::tests::demo_preview_stays_in_ram_and_preserves_saved_account` —
    got `PickingSemester { user: "DEMO2026", first_time: false }`, expected
    `Ready { user: "DEMO2026" }` (`mmate-core/src/demo/tests.rs:218`).
  - `remote::backend::auth::tests::a_saved_jwt_is_taken_up_after_a_restart_only_while_fresh_and_for_its_student`
    — `matches!(step, Step::Ready(_))` false (`remote/backend/auth/tests.rs:88`).
  - `remote::backend::auth::tests::a_renewal_without_a_refresh_token_saves_its_jwt_and_still_marks_the_student`
    — expected `Effect::SaveRefresh(Some(kept("")))` (`remote/backend/auth/tests.rs:109`).
  - `tests::calls_log_ms_and_outcome_without_secrets` (`mmate-core/src/tests.rs:61`).
  - Fixed between #14 and #15: `otp::entry::tests::gmail_refusing_ends_autofill_and_has_settings_read_again`.
- **Green and staying green so far:** `cargo deny check` (advisories +
  licences) passed in #10, #14 and #15 — the earlier deny red is resolved;
  `cargo fmt --check` passes for both the workspace and erp-proto (the
  maintenance workflow's fmt commit did its job); workspace clippy at
  `-D warnings` passes. Earlier reds (Rust Check #8: fmt + deny) are history,
  recorded in docs/COORDINATION.md.

## Workflows

### `.github/workflows/android-build.yml` — "App Build"

Triggers: push to `main`, pull requests (both `paths-ignore`:
`**/*.md`, `docs/**`, `LICENSE`), manual dispatch. Two jobs:

- **detekt** (15 min cap): installs Java 26 via mise (`install_args: java`,
  matching `[tools] java = "26"` in `mise.toml`), downloads detekt-cli
  1.23.8 and **verifies it before running**: `sha256sum -c` against the
  `DETEKT_SHA256` pin in the workflow (upstream ships no checksum, so the
  pin is self-recorded from the v1.23.8 release jar and must be updated
  together with `DETEKT`). It lints the 7 module roots — `app`, `shell`,
  `core`, `design`, `widgets`, `features`, `themes` — so a new
  `src@*`/`test@*` source set is linted without editing the input list,
  with `detekt.yml` on top of the
  defaults, excluding generated `**/MmateFfi*.kt`. The `mise run detekt`
  task uses the same input list and warns when the local detekt is not
  the CI pin (1.23.8); the local task does not checksum-verify a local
  detekt install.
- **build-apk** (90 min cap): mise installs `java` + `kotlin-toolchain`
  (0.13.0, both present in `mise.toml` `[tools]`); pinned Rust
  pinned nightly read from `rust/rust-toolchain.toml` (the single source
  for the pin; every workflow reads `channel` from it) with `rust-src` and
  the `aarch64-linux-android` / `armv7-linux-androideabi` targets;
  `boltffi_cli` 0.32.1 from crates.io; NDK r28c; then
  `mise run rust-android` (task exists in `mise.toml`) builds
  `libmmate_ffi.so` for both ABIs into `app/jniLibs` and generates the
  BoltFFI Kotlin bindings, with **no `MMATE_SERVER_URL`** — local-only, no
  default backend baked in. Then the Android SDK platform is installed
  **explicitly** (see compileSdk note below), `./kotlin build`, a check that the APK at
  `build/tasks/_app_buildAndroidDebug/gradle-project-debug.apk` contains
  `lib/arm64-v8a/libmmate_ffi.so` and `lib/armeabi-v7a/libmmate_ffi.so`,
  upload of that debug APK as the `mitaoemate-debug-apk` artifact (30-day
  retention), and finally `./kotlin test` — upload before test, so a test
  failure still leaves an installable APK.

No signing secrets, no Firebase config, no iOS job in this workflow:
`app/keystore.properties`
and `app/res/values/firebase.xml` are gitignored and absent in CI, and
`iosApp/` was excluded from the scaffold. The green #22 run proves the
toolchain falls back to a debug keystore for the debug variant despite
`signing: enabled` in `app/module.yaml` — no CI keystore step needed.

**compileSdk 37.1 is installed explicitly, not assumed from the runner
image.** `app/module.yaml` compiles against Android 37.1 (`minorApiLevel: 1`,
for Compose 1.13.0-rc01). The build job runs
`android-actions/setup-android` (SHA-pinned, v4) with `platform-tools`, then
`sdkmanager "platforms;android-37.1" "build-tools;37.0.0"`. Note the package
name: `platforms;android-37.1` exists, `platforms;android-37` does not.
37.1 happened to be preinstalled on `ubuntu-latest` on 21 Dec 2026 (the
job's `::notice` annotation listed `android-37.1` among the image's
platforms), but the explicit install means weekly runner-image drift cannot
silently break the build. The job still prints `ANDROID_HOME` and its
`platforms/` listing (as log + notice annotation) before `./kotlin build`
so any future platform failure is diagnosable from annotations alone.

### `.github/workflows/rust-check.yml` — "Rust Check"

Triggers: push to `main` / PRs touching `rust/**`, the workflow itself,
`scripts/ci-annotate.sh`, or `mise.toml` (it defines `check-rust`, which
this workflow mirrors); manual dispatch. Five jobs, mirroring
`mise run check-rust`:

- **check** (60 min cap): `cargo fmt --check`, the six feature-isolation
  `cargo check` invocations from `mise run check-rust` (seven packages:
  `check-domain` covers `mmate-domain` + `erp-analytics`),
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` — 14 workspace members (incl. erp-proto,
  erp-client, public-proto and mmate-mcp).
- **erp-proto** (30 min cap): isolated fmt/clippy/test job for
  `rust/erp-proto/` (a workspace member, so the workspace job covers it
  too; this job is the fast, isolated signal).
- **isolated** (30 min cap, matrix): same isolated fmt/clippy/test for
  `public-proto` and `mmate-mcp` (also workspace members).
- **remote-server** (60 min cap): clippy `--all-targets -D warnings` + test
  for `mmate-core`/`mmate-domain`/`mmate-ffi` with
  `--features mmate-ffi/remote-server`. The off-by-default feature gates
  22,784 lines across 33 files (218 cfg mentions, incl.
  convex-client/backup-proto) that
  default-feature clippy/test never compile — before this job it had zero
  signal in CI, `mise run check-rust`, `scripts/check-changed.sh` and
  Maintenance verify (all four now run it; check-changed only when a crate
  it spans changes). Added as config only, not yet run: expect its first
  run to be red until the gated code is fixed or deleted (D1), and read
  that red as this job's alone, not the workspace's.
- Cargo check/clippy/test commands run with `--locked` in CI and in
  `mise run check-rust`.
- **deny** (30 min cap): `cargo deny check` against `rust/deny.toml`
  (advisories, licence allow-list). Separate job because a newly published
  RUSTSEC advisory can turn it red with zero code change; that must not mask
  the fmt/clippy/test signal. Coverage is the whole workspace, erp-proto
  included since it became a member.

### `.github/workflows/maintenance.yml` — "Maintenance (manual)"

Manual-dispatch only, `main` only (`if: github.ref == 'refs/heads/main'`),
concurrency group `maintenance` with `cancel-in-progress: false` (never
cancel a half-committed maintenance run). It exists because the dev VM has
no cargo: formatting Rust and refreshing yanked lockfile entries has to
happen somewhere with a toolchain.

Two jobs (RED-TEAM-2 P0-3 token isolation): **verify** (60 min cap,
`contents: read`, `persist-credentials: false`) runs crate code; **commit**
(15 min cap, `contents: write`) runs no crate code. Flow: optional
`update_packages` input (space-separated, each spec validated against
`^[A-Za-z0-9_-]+(@[0-9][A-Za-z0-9.+-]*)?$` before use) → `cargo fmt` on the
workspace (erp-proto/public-proto/mmate-mcp are members, also formatted
per-crate) → `cargo update -p …` for the named packages only (empty input
= fmt only) → **verify before commit**, mirroring Rust Check in-job
(fmt --check ×4, the six feature-isolation `cargo check`s, workspace +
per-crate + `remote-server`-feature clippy/test `--locked`, cargo deny)
→ the verified diff is captured as a patch artifact → commit job applies
exactly that patch and commits only if something changed.

Commit guardrails: both jobs refuse anything outside `rust/**/*.rs`,
`rust/**/*.toml` modifications or `rust/Cargo.lock`; staging is
`git add -u` over those pathspecs, commit as `github-actions[bot]`, then
push **without** `pull --rebase` — if main moved during verification the
push fails non-fast-forward and the workflow is re-run, so the pushed tree
is always exactly the verified tree. This is the only workflow with a
`contents: write` job; App Build and Rust Check are `contents: read` with
`persist-credentials: false`.

Two consequences to know:

- **Bot pushes don't trigger push workflows** (`GITHUB_TOKEN` rule), so a
  maintenance commit gets no automatic App Build / Rust Check run. The
  in-job verification is the check; dispatch Rust Check + App Build manually
  afterwards for the same-commit record.
- **P0-3 token isolation is implemented** (verify/commit job split above);
  it needs its first green manual dispatch to be proven in CI, since the
  workflow shape changed.

### `scripts/ci-annotate.sh` — failure output as annotations

CI-load-bearing: do not rename, move, or change its interface without
updating all four workflows (Rust Check and iOS Build even trigger on changes to it).
Reason it exists: job logs are not readable from the dev VM (the API wrapper
truncates non-JSON log bodies), but check-run **annotations** are — so every
substantive CI command runs through this wrapper and re-emits its failure
output where the coordinator can read it.

Usage: `bash scripts/ci-annotate.sh <label> <command...>` (label must match
`^[A-Za-z0-9_-]+$`; it becomes the annotation title, e.g. `erp-clippy (exit
101)`). Behaviour:

- Streams the command's combined stdout+stderr live (via `tee`), stdin from
  `/dev/null`, `pipefail` on; exits with the command's exit code, so job
  pass/fail semantics are unchanged. On success it emits nothing extra.
- On failure, re-emits head 80 + tail 160 lines as `::error` annotations,
  each line capped at 500 chars, chunked to ≤3.5 KB per annotation, with
  `%` and CR escaped for the workflow-command format. On TERM/timeout it
  emits what it has and exits 124.
- Labels in use: `detekt`, `rust-android`, `kotlin-build`, `kotlin-test`
  (App Build); `fmt`, `check-domain/core/client/erp-client/server/ffi`, `clippy`,
  `test`, `erp-fmt`, `erp-clippy`, `erp-test`, `public-proto-fmt/clippy/test`,
  `mmate-mcp-fmt/clippy/test`, `remote-clippy`, `remote-test`, `deny`
  (Rust Check);
  `maint-*` equivalents (Maintenance); `rust-ios`, `kotlin-test-ios`
  (iOS Build). Reading a red run = fetch the job's
  annotations and read the labelled chunks; that is how the #14/#15 causes
  above were diagnosed.
- Caveats: annotations are truncated by design (middle of a long log is
  lost — head+tail only), ANSI colour codes from cargo ride along in the
  text, and the wrapper does not sanitise `::` workflow commands appearing
  in command output (RED-TEAM-2 P1) — a dependency or PR that prints
  `::error::…`/`::add-mask::…` lines gets them interpreted by the runner.

## Static verification done (21 Dec 2026, scaffold-time)

- Workflow files parse as YAML; `project.yaml` and all 30
  `module.yaml` files parse too.
- `project.yaml` lists 30 modules; all 30 exist on disk with a
  `module.yaml`. `iosApp` is not listed and does not exist.
- All 30 module namespaces are renamed (`mitaoemate`, `mitaoemate.core`,
  `mitaoemate.ui`, `mitaoemate.shell`, `mitaoemate.widgets`,
  `mitaoemate.features.*` ×19, `mitaoemate.themes.*` ×6); no
  `mitaoemate`/`mmate` namespace or applicationId remains in any
  `module.yaml`.
- `app/module.yaml`: `applicationId: com.mitaoe.mate`, `versionCode: 1`,
  `versionName: "0.1.0"`, `minSdk: 28`, `abiFilters: [arm64-v8a,
  armeabi-v7a]` — consistent with `rust/boltffi.toml` (`min_sdk = 28`,
  architectures arm64+armv7, pack output `../app/jniLibs`, Kotlin package
  `mitaoemate.core`).
- `mise.toml` parses as TOML (20 tasks, 3 tools at recount); `rust-android`,
  `java`, and `kotlin-toolchain` references in the workflow all resolve.
  The `./kotlin` wrapper pins Kotlin Toolchain 0.13.0, same as mise.
- APK output path is corroborated inside the repo, not just upstream:
  `mise run release` reads
  `build/tasks/_app_buildAndroidRelease/gradle-project-release.apk`,
  `mise run bundle` reads `build/tasks/_app_bundleAndroid/…aab`, and
  `rust-android` deletes `build/tasks/_app_buildAndroidDebug` after
  rebuilding the `.so`. The debug path follows the same pattern.
- Action versions are all real, current-major pins. Tag-pinned (App Build,
  plus `Swatinem/rust-cache@v2` in Rust Check): `actions/checkout@v4`,
  `actions/cache@v4`, `actions/upload-artifact@v4` (App Build only — the
  only tag-pinned artifact action), `jdx/mise-action@v2`,
  `dtolnay/rust-toolchain@v1`, `Swatinem/rust-cache@v2`,
  `nttld/setup-ndk@v1.6.0`. SHA-pinned: `actions/checkout` +
  `dtolnay/rust-toolchain` (Rust Check, Maintenance),
  `taiki-e/install-action` (v2), `android-actions/setup-android` (v4,
  App Build), and Maintenance's `actions/upload-artifact` (v4.6.2) +
  `actions/download-artifact` (v4.3.0).
- No Firebase in this build: no `PushService`, no `FirebaseInitProvider`
  manifest entry, no `mise run firebase` task, and no code/manifest
  reference to `google_app_id`-style resources. `firebase.xml` stays
  gitignored/absent.

## What CI proves

Proven by the runs above (App Build #22 green once; Rust partially green):

- The Kotlin/Compose tree lints clean under the project's detekt config.
- The full native pipeline works end to end on a clean machine: BoltFFI
  codegen → both Android ABIs compile (build-std, full LTO) → Kotlin
  bindings generate → the app compiles and links → a debug APK (31.7 MB)
  containing both ABIs' `libmmate_ffi.so` exists → Kotlin tests pass.
  One green run at one commit; the burst of cancelled runs after it means
  newer heads have no App Build verdict yet.
- The Rust workspace formats and is clippy-clean at `-D warnings`;
  dependency advisories/licences satisfy `rust/deny.toml` at run time.

Not yet proven (still red): workspace unit tests pass (4 failures in
`mmate-core` at #15); erp-proto compiles under clippy `--all-targets` and
its fixture tests pass (clippy step fails first, test step never runs).

## What CI does not prove

- **`features/pyq` linkage.** The pyq seam is registered in
  `project.yaml` but is not in `shell/module.yaml`'s dependencies (and
  has no route/group in the shell), so a green App Build does not prove
  it is linked into or reachable from the shell.
- **Runtime behaviour.** No emulator or device run: login, ERP scraping,
  cache-first offline, widgets, notifications, biometric — none exercised.
  The APK is debug-signed and local-only (no server URL, no Firebase).
- **Release readiness.** CI does build the minified release variant
  (R8 + resource shrinking) as a debug-signed, arm64-only test APK, so
  minification itself is exercised; but there is no release-signed build
  or AAB, no Play upload, and no versionCode discipline beyond the
  current `1` — the minified APK is not a distribution build.
- **iOS (flag-gated, off by default).** `.github/workflows/ios-build.yml`
  is the enablement flag: with the repository variable `IOS_ENABLED`
  unset/not `true` (the default, Android-only v1) its macOS job is skipped
  and allocates no runner, so the 36 `src@ios`/`test@ios` Kotlin files
  (29 `src@ios`, 7 `test@ios`; 38 of 40 modules declare
  `iosArm64`/`iosSimulatorArm64`, counted 23 Dec 2026) are still only
  detekt-linted and nothing has compiled them. Setting `IOS_ENABLED=true`
  (push/PR) or dispatching with `ios_enabled=true` (one-off) builds the
  Rust xcframework (simulator + device slices via `mise run rust-ios-dev
  -- --device`, slices verified) and runs `./kotlin test` on `macos-15`
  (`macos-14` was retired 2026-11-02),
  which compiles the iOS source sets and runs the simulator tests. Even
  green, that proves library compile/test only: there is still no
  `iosApp` target, entry point (`MainViewController`/SwiftUI), Info.plist,
  entitlements or signing, and the iOS 14.0 deployment target in
  `rust/apple/Package.swift` vs 14.5+ APIs (e.g. `WKDownload`) is
  unverified until the first enabled run.
- **ERP correctness.** erp-proto is mock-fixture stage; even once its
  clippy/test job is green, CI would only prove its parsers pass their own
  fixtures, not that they match the real MasterSoft ERP. (Recon is done —
  docs/ERP-MECHANICS.md — but no credentials anywhere, fixtures mock only.)
- **Reproducibility of pins.** Several inputs float: `ubuntu-latest`,
  mise `cache: true`, action major-version tags. (The detekt jar is
  SHA-256-verified against a self-recorded pin — upstream publishes no
  checksum, so the pin proves the jar did not change since it was
  recorded, not that the first fetch was authentic.) A green run proves
  that day's combination.
- **That the rename is complete outside `module.yaml`.** CI would catch
  compile-breaking leftovers, but strings, deep links, or log tags still
  saying the old name would pass silently.

## Current risks, ranked

1. **Rust Check red blocks Loop 1.** erp-proto clippy fails to compile its
   own test target (#15: one `E0277` at `tests/fixtures.rs:494`), so erp
   fixture tests have never run in CI; workspace tests fail 4 in
   `mmate-core`, all in demo/remote-auth code the P0 purge is removing.
   Until both are green, "CI green" claims must name the workflow.
2. **Maintenance job-split unproven in CI.** Token isolation (P0-3) is
   implemented as verify/commit jobs; first manual dispatch after the
   change is the proof.
3. **Cancelled runs hide verdicts.** Both push workflows use
   `cancel-in-progress: true`; a burst of pushes (as on 21 Dec, App Build
   #23-#29) cancels every intermediate run, so only the last head gets a
   verdict and broken intermediate commits are invisible. Fine for speed,
   but do not read a cancelled run as either pass or fail.
4. **Floating inputs.** `ubuntu-latest`, mise `cache: true`, several
   actions pinned by major tag
   only (App Build's checkout/mise-action/rust-toolchain/setup-ndk/
   rust-cache/cache/upload-artifact and Rust Check's rust-cache;
   checkout/rust-toolchain/taiki-e in Rust Check/Maintenance,
   setup-android in App Build, and Maintenance's upload/download-artifact
   are SHA-pinned), no Kotlin
   dependency lockfile. A green run proves that day's combination.
   Node.js 20 deprecation warnings already appear on every run
   (checkout/cache/upload-artifact/mise-action forced onto Node 24).
5. **cargo deny going red on its own.** A new RUSTSEC advisory against any
   workspace dependency fails the deny job with no code change. That is the
   job working as intended - triage via `rust/deny.toml`'s
   ignore-with-reason convention, don't delete the job. Coverage is the
   whole workspace, erp-proto/public-proto/mmate-mcp included. Cargo
   commands run `--locked` and the detekt jar is SHA-256-verified
   against its self-recorded pin; action SHA pins remain a
   floating-input gap (risk 4).
6. **Isolated per-crate jobs double-check workspace members** (harmless;
   they exist for fast signal). If a crate moves, its job fails on a
   missing directory (visible, easy fix).

### First-run risks that are now resolved (kept for the record)

- **compileSdk 37.1 platform availability** - resolved by the explicit
  `setup-android` + `sdkmanager "platforms;android-37.1"` install; #22's
  notice annotation confirmed the platform present.
- **Signing without `keystore.properties`** - resolved: debug-variant
  fallback keystore works, #22 built and uploaded the APK.
- **Rename fallout in generated/FFI code** - resolved at `4b79a2d3`:
  BoltFFI codegen + `gen-kmp-ffi.py` + Kotlin compile all passed in #22.
- **First-run duration** - #22 totalled 18m38s, well inside the 90-min cap.
- **`MISE_AUTO_INSTALL=false` with uninstalled declared tools** - fine in
  practice, as upstream had it.
- **Detekt on renamed code / Kotlin tests on Linux** - both passed in #22;
  `test@ios` source sets did not break the Linux test run.
- **fmt + deny reds (Rust Check #8)** - resolved via the maintenance
  workflow; fmt and deny green since.
