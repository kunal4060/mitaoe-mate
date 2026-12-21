# CI — what it proves, what it does not, first-run risks

GitHub Actions is the compiler for this repo: the dev VM has no Android SDK,
cargo, or Java build proof, so nothing below was verified by a local build.
Every claim here is a static cross-check of the workflow files against the
tree as of 21 Dec 2026 (scaffold copy of Vitap Mate, renamed). First green run
is the real proof; until then treat the workflows as plausible, not proven.

## Workflows

### `.github/workflows/android-build.yml` — "App Build"

Triggers: push to `main`, pull requests (both ignoring `**/*.md` and
`docs/**`), manual dispatch. Two jobs:

- **detekt** (15 min cap): installs Java 26 via mise (`install_args: java`,
  matching `[tools] java = "26"` in `mise.toml`), downloads detekt-cli
  1.23.8, lints 11 input paths — `app/src`, `shell/src`, `core/src`,
  `core/src@android`, `core/src@ios`, `design/src`, `design/src@android`,
  `design/src@ios`, `widgets/src`, `features`, `themes` — with `detekt.yml`
  on top of the defaults, excluding generated `**/VmateFfi*.kt`. All 11
  paths exist on disk (511 files under them). Note this is the CI list, not
  the `mise run detekt` task, which still names the removed `iosApp/src`
  (see Risks).
- **build-apk** (90 min cap): mise installs `java` + `kotlin-toolchain`
  (0.13.0, both present in `mise.toml` `[tools]`); pinned Rust
  `nightly-2026-11-01` with `rust-src` and the `aarch64-linux-android` /
  `armv7-linux-androideabi` targets (identical to `rust/rust-toolchain.toml`);
  `boltffi_cli` 0.32.1 from crates.io; NDK r28c; then
  `mise run rust-android` (task exists in `mise.toml`) builds
  `libvmate_ffi.so` for both ABIs into `app/jniLibs` and generates the
  BoltFFI Kotlin bindings, with **no `VMATE_SERVER_URL`** — local-only, no
  default backend baked in. Then `./kotlin build`, a check that the APK at
  `build/tasks/_app_buildAndroidDebug/gradle-project-debug.apk` contains
  `lib/arm64-v8a/libvmate_ffi.so` and `lib/armeabi-v7a/libvmate_ffi.so`,
  upload of that debug APK as the `mitaoemate-debug-apk` artifact (30-day
  retention), and finally `./kotlin test` — upload before test, so a test
  failure still leaves an installable APK.

No signing secrets, no Firebase config, no iOS job: `app/keystore.properties`
and `app/res/values/firebase.xml` are gitignored and absent in CI, and
`iosApp/` was excluded from the scaffold.

### `.github/workflows/rust-check.yml` — "Rust Check"

Triggers: push to `main` / PRs touching `rust/**` (or the workflow itself),
manual dispatch. Three jobs, mirroring `mise run check-rust`:

- **check** (60 min cap): `cargo fmt --check`, the six feature-isolation
  `cargo check` invocations from `mise run check-rust`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` — 14 workspace members, 352 `.rs` files in the workspace (358 under `rust/` including erp-proto).
- **erp-proto** (30 min cap): `rust/erp-proto/` is a standalone crate (own
  empty `[workspace]` table, deliberately not a workspace member), so the
  `--workspace` commands above never see it. It gets its own
  fmt/clippy/test job; when it is wired into the engine and becomes a
  member, delete this job.
- **deny** (30 min cap): `cargo deny check` against `rust/deny.toml`
  (advisories, licence allow-list). Separate job because a newly published
  RUSTSEC advisory can turn it red with zero code change; that must not mask
  the fmt/clippy/test signal.

## Static verification done (21 Dec 2026)

- Both workflow files parse as YAML; `project.yaml` and all 28
  `module.yaml` files parse too.
- `project.yaml` lists 28 modules; all 28 exist on disk with a
  `module.yaml`. `iosApp` is not listed and does not exist.
- All 28 module namespaces are renamed (`mitaoemate`, `mitaoemate.core`,
  `mitaoemate.ui`, `mitaoemate.shell`, `mitaoemate.widgets`,
  `mitaoemate.features.*` ×17, `mitaoemate.themes.*` ×6); no
  `vitapmate`/`vmate` namespace or applicationId remains in any
  `module.yaml`.
- `app/module.yaml`: `applicationId: com.mitaoe.mate`, `versionCode: 1`,
  `versionName: "0.1.0"`, `minSdk: 28`, `abiFilters: [arm64-v8a,
  armeabi-v7a]` — consistent with `rust/boltffi.toml` (`min_sdk = 28`,
  architectures arm64+armv7, pack output `../app/jniLibs`, Kotlin package
  `mitaoemate.core`).
- `mise.toml` parses as TOML (32 tasks, 6 tools); `rust-android`,
  `java`, and `kotlin-toolchain` references in the workflow all resolve.
  The `./kotlin` wrapper pins Kotlin Toolchain 0.13.0, same as mise.
- APK output path is corroborated inside the repo, not just upstream:
  `mise run release` reads
  `build/tasks/_app_buildAndroidRelease/gradle-project-release.apk`,
  `mise run bundle` reads `build/tasks/_app_bundleAndroid/…aab`, and
  `rust-android` deletes `build/tasks/_app_buildAndroidDebug` after
  rebuilding the `.so`. The debug path follows the same pattern.
- Action versions are all real, current-major pins: `actions/checkout@v4`,
  `actions/cache@v4`, `actions/upload-artifact@v4`, `jdx/mise-action@v2`,
  `dtolnay/rust-toolchain@v1`, `Swatinem/rust-cache@v2`,
  `nttld/setup-ndk@v1.6.0`, `taiki-e/install-action@v2`.
- Firebase absence is handled in code: `PushService.kt` guards
  `FirebaseApp` initialisation and the manifest removes
  `FirebaseInitProvider`, so building without `firebase.xml` should link
  and run (push simply stays off). No code or manifest entry references
  the `google_app_id`-style resources that `mise run firebase` would write.

## What CI proves (once green)

- The Kotlin/Compose tree lints clean under the project's detekt config.
- The Rust workspace formats, clippy-clean at `-D warnings`, and its unit
  tests pass on x86_64 Linux; erp-proto likewise, standalone.
- The full native pipeline works end to end on a clean machine: BoltFFI
  codegen → both Android ABIs compile (build-std, full LTO) → Kotlin
  bindings generate → the 28-module app compiles and links → a debug APK
  containing both ABIs' `libvmate_ffi.so` exists → Kotlin tests pass
  (29 test files under `core/design/features/widgets` test dirs).
- Dependency advisories/licences satisfy `rust/deny.toml` at run time.

## What CI does not prove

- **Runtime behaviour.** No emulator or device run: login, ERP scraping,
  cache-first offline, widgets, notifications, biometric — none exercised.
  The APK is debug-signed and local-only (no server URL, no Firebase).
- **Release readiness.** No signed/minified release or AAB build, no
  R8/ProGuard verification, no Play upload, no versionCode discipline
  beyond the current `1`.
- **iOS.** `core/src@ios`, `design/src@ios`, and `test@ios` dirs are only
  detekt-linted; nothing compiles them (no macOS runner, no `iosApp`).
- **ERP correctness.** erp-proto is mock-fixture stage; CI proves its
  parsers pass their own fixtures, not that they match the real
  MasterSoft ERP (recon pending, no credentials anywhere).
- **Reproducibility of pins.** Several inputs float: `ubuntu-latest`,
  mise `cache: true`, detekt jar downloaded without a checksum, action
  major-version tags. A green run proves that day's combination.
- **That the rename is complete outside `module.yaml`.** CI would catch
  compile-breaking leftovers, but strings, deep links, or log tags still
  saying the old name would pass silently.

## Expected first-run failure risks, ranked

1. **Android SDK platform for compileSdk 37.1.** There is no
   `setup-android` step; the build relies on the runner image's
   preinstalled SDK (`ANDROID_HOME`) or the Kotlin toolchain provisioning
   its own. `app/module.yaml` compiles against Android 37.1
   (`minorApiLevel: 1`, for Compose 1.13.0-rc01) — a very new platform the
   runner image may not carry yet. The workflow now prints
   `ANDROID_HOME` and its `platforms/` listing before `./kotlin build` so
   this failure is diagnosable from the log. Fix if it bites: add
   `android-actions/setup-android` + `sdkmanager` for the exact platform
   package, once its name is confirmed from the error.
2. **Signing.** `app/module.yaml` has `signing: enabled` but CI has no
   `app/keystore.properties` (gitignored, by design). Upstream built its
   debug APK the same way, so the toolchain presumably falls back to a
   debug keystore for the debug variant — but if it instead demands the
   properties file, `./kotlin build` fails here first. Fix would be a
   CI-only throwaway keystore step, never a real secret.
3. **Rename fallout in generated/FFI code.** The BoltFFI bindings are
   generated fresh in CI (`VmateFfiCommon.kt` etc. are gitignored and
   absent locally), and `scripts/gen-kmp-ffi.py` rewrites them with exact
   string expectations. If the scaffold rename touched anything the
   script or `core/module.yaml`'s cinterop config expects, this breaks
   at `mise run rust-android` or at Kotlin compile of `core`. This is
   the least locally-verifiable step in the whole pipeline.
4. **First-run duration / cache misses.** Cold caches mean: compiling
   `boltffi_cli` from source, two full-LTO `-Zbuild-std` Android builds,
   then a 28-module Compose build. The 90-minute job cap should hold,
   but a timeout on run #1 is plausible and is not a code failure —
   re-run before debugging. (`Swatinem/rust-cache` runs after the
   `boltffi_cli` install, so that compile is never cached.)
5. **`mise run` with `MISE_AUTO_INSTALL=false`.** Only `java` and
   `kotlin-toolchain` are installed; `mise.toml` also declares bun,
   firebase, kotlin, ruby. If mise refuses to run a task while declared
   tools are missing (rather than warning), `mise run rust-android`
   fails immediately. Upstream ran the same combination, so this is
   expected to be fine — listed because it is cheap to recognise.
6. **Detekt on renamed/moved code.** CI's input list is correct (all 11
   paths exist, `iosApp/src` already dropped), but detekt has never run
   on this tree: any finding the rename introduced (e.g. package-path
   mismatches) turns the job red. Separately, `mise run detekt` locally
   still points at the deleted `iosApp/src` and will fail until that
   task is fixed (outside CI's files; flagged to the coordinator).
7. **Kotlin tests on Linux.** `./kotlin test` runs after the APK upload.
   `test@ios` source sets exist in 6 modules; on a Linux runner they
   should be skipped, but if the toolchain tries to build them, or a
   test assumed upstream fixtures/server behaviour, this is where it
   shows. The APK artifact survives this failure by design.
8. **cargo deny going red on its own.** A new RUSTSEC advisory against
   any of the workspace's dependencies fails the deny job with no code
   change. That is the job working as intended — triage via
   `rust/deny.toml`'s ignore-with-reason convention, don't delete the job.
9. **erp-proto drift.** Its job assumes `rust/erp-proto/Cargo.toml` with
   the empty `[workspace]` table. If the crate is later added to the
   parent workspace without removing this job, CI double-checks it
   (harmless); if it moves, the job fails on a missing directory
   (visible, easy fix).
