<p align="center">
  <img src="docs/logo-preview.svg" alt="MITAOE Mate logo — geometric M in a scalloped cookie badge, graphite and indigo" width="160" />
</p>

# MITAOE Mate

Unofficial student companion app for **MIT Academy of Engineering (MITAOE), Alandi, Pune** — attendance, timetable, marks, fees and more, in one fast offline-first app.

> Not affiliated with MITAOE or MasterSoft.

## Status

🚧 **Pre-release. Real ERP login is enabled with a manual captcha; a labelled
demo preview is also available.** Sign-in asks for your MITAOE ERP username and
password, then shows the ERP's captcha image for you to type yourself. The
auto-captcha solver is enabled (`AUTO_CAPTCHA_ENABLED` is `true`) but
uncalibrated (`AUTO_CAPTCHA_CALIBRATED` is still `false`; no real captcha
sample has been captured), so it never auto-fills or auto-submits anything —
typing the captcha yourself is the only way in. Submission happens only
on your tap, with no automatic retry and no silent re-login: when the ERP
session expires, you sign in again through the same manual-captcha step. The
demo preview uses fictional sample data only, is labelled as demo, and never
mixes with a real account; real data after sign-in is the logged-in
student's own ERP data. The first live verification of this flow is a student's own
consented sign-in, so treat real-data screens as not yet proven against the
live ERP until that test passes — see [docs/PLAN.md](docs/PLAN.md).

**Post-wiring update (23 Dec 2026, local tree — not pushed):** the
11 implemented pages (Dashboard, Exam registration, Registered
courses, Placement, Mentor, Grievance, Feedback, Student detail,
Admit card, Assignments, OD) now have their bridge converters,
cached/fetch accessors and watch rows done, so real-account data and
the labelled demo bundle read through the same watch → envelope →
record path. Demo seeding covers the bundle's **26 keys** (demo
namespace + demo owner stamp only, never a real account's cache).
Demo-vs-real judgement is the **predicate-guarded multi-identity**
rule everywhere it is judged: any real identity in either slice wins,
blank/padded identities judge nothing, and the standing/demo signal
counts only when nobody is named — demo data must never render under
a real identity, or vice versa. The **exam-fee guard** is in:
"Apply for Exam Fees" (and its spelling/route variants) is refused
everywhere Online Payment is — menu, search, recents, navigation,
external open and form submit — while read-only Fees Details / Exam
Feedback stay listed; **payment never, fees read-only** (unchanged).
**Security F1/F2 fixes are in.** Theme packs carry their Material 3
**Fixed** colour roles (identical in light/dark/pure-black, per the
M3 definition) and per-pack **icon** overrides; whether themes /
Wrapped ship in v1 is still Kunal's pending decision, not settled
by this work. Local test snapshot (23 Dec 2026, pre-push tree; counts only, not a green claim): Kotlin 906/848/58 discovered @Test methods; mmate-core demo-filter 24, erp_recent 22; last recorded full mmate-core run 442 pass / 1 fail — failing test, run time and command not recorded, and no re-run is recorded after the 05:48 IST erp_recent.rs/demo.rs edits, so treat the 442/1 figure as stale until re-run. Manual captcha only; auto-captcha uncalibrated. No push, CI-green or APK claimed for this state. Those proofs come only after the branch is pushed and CI runs on that head, and
live ERP proof still needs the student-present manual-captcha
sitting. Pending decisions stay pending (flagged, not decided):
backup/data-extraction scope, D2 name/distribution, D3 MCP
hosting/credential custody, themes/Wrapped in v1 (full register in
[docs/COORDINATION.md](docs/COORDINATION.md) "Open decisions").

CI ("App Build") runs on pushes to `main` and `wiring-real-erp` and on pull
requests (pushes/PRs touching only Markdown, `docs/**`, `LICENSE` or the
rust-check/maintenance/ios-build workflow files are skipped, burst pushes
cancel intermediate runs, and the workflow can also be dispatched manually).
On push/PR runs it uploads two test artifacts: a debug APK
(`mitaoemate-debug-apk`, both arm64-v8a and armeabi-v7a) and a minified
arm64-only APK (`mitaoemate-minified-arm64-apk`) signed with a throwaway
debug key. A third artifact, `colortables-regen` (the regenerated
`ColorTables.kt`), is uploaded only on manual `workflow_dispatch` runs,
never on push/PR. Those APKs are build proofs for testing, not releases:
**no signed/release APK is published yet**, and there is no Play Store /
F-Droid listing.

Note on the tree: legacy copied crates still exist on disk as
scaffold/reference. The old D1 delete-vs-freeze question is settled —
Kunal decided to leave the legacy code as it is, so no deletion/purge of
it is planned and nothing has been deleted. No server URL is baked in, and
the remote modules compile only behind the off-by-default `remote-server`
feature. The MITAOE data layer (`erp-proto`, `erp-client`) is written clean
for the MasterSoft ERP; background on the legacy tree is in
[docs/COORDINATION.md](docs/COORDINATION.md).

## Planned features

_Screens for these areas exist over both the labelled demo data and, after
manual-captcha sign-in, your real ERP data. Until the first consented live
sign-in test passes, real-data coverage per screen is unproven — a screen
that cannot read its ERP page must say so rather than show demo figures as
real. Widgets/background-sync over real data are gated on measured ERP
session lifetime — see [docs/PLAN.md](docs/PLAN.md) and
[docs/PLAN-REVIEW.md](docs/PLAN-REVIEW.md)._

- **Attendance** — subject-wise % and counts; calculator/planner only once MITAOE's attendance rule is sourced (see docs/PLAN.md)
- **Timetable** — today view, live class countdown, weekly grid
- **Marks & results** — internal marks, results, SGPA/CGPA tracking
- **Fees** — read-only fee status and receipts overview. **No payment in the app**: no pay button, pay link, payment WebView or gateway, ever
- **Notices** — college notices and notifications
- **Exam schedule** — dates, venues, seat details
- **Offline-first** — everything cached on-device, opens instantly without network
- **Widgets** — timetable and attendance on the home screen

## Approach

**Inspiration, not a patched copy** of [Vitap Mate](https://github.com/itsAster0/vitap-mate)
(MIT licensed): the design language and themes are reused with credit, while the MITAOE
data layer (`erp-proto`, `public-proto`, `mmate-mcp`) is written clean for
MITAOE; copied legacy core/screen code remains in the tree as
scaffold/reference, left as-is per the maintainer's decision (see Status).
Real ERP login is enabled (`REAL_ERP_LOGIN_ENABLED` is `true`) behind the
manual-captcha step, alongside the labelled demo preview. Same data
technique as inspiration:

- **Rust is the app, Kotlin is the shell** — core logic in Rust, UI in Kotlin + Compose
- **Authenticated session + page parsing** to bring ERP data into the app after manual-captcha sign-in — no official API needed
- **Cache-first, offline-first** — parsed data stored on-device, app opens instantly without network
- **Phone-only v1 app, no server** — no backend stores student credentials or ERP data; there is no server to configure (a local MCP server, `rust/mmate-mcp`, exists in-tree as stdio with no network/credentials: run with `--cache-dir <data-dir>` it serves the app's real synced cache read-only, consent-gated per client; mock data is served only in the labelled `--demo` mode — or the demo namespace beside `--cache-dir` — and with neither flag every tool call is denied. It has no payment tool: fees are read-only there too. Hosted remote is undecided gate D3, docs/PLAN.md §4e)
- **Same design language** — timetable-first home, cookie-shape attendance badge, connected blocks, floating pill nav, themes (own name and branding; not identical typography — the upstream proprietary font was removed, system fallback is used, and the Inter/Roboto Flex swap is still an open decision, docs/PLAN.md F15)

MITAOE runs a MasterSoft/IITMS ERP (`mitaoe.mastersofterp.in`). The parsers are built against what that ERP actually returns, verified first — no assumptions, no sample-page guesses presented as real data.

## Build (Android)

Prerequisites: [mise](https://mise.jdx.dev/), a Rust toolchain via rustup
(the pinned nightly in `rust/rust-toolchain.toml` — currently
`nightly-2026-11-01` — is applied automatically inside `rust/`), and the
Android SDK with platform `platforms;android-37.1`, `build-tools;37.0.0`
and NDK r28c (the versions CI installs; `ANDROID_NDK_HOME` must point at
the NDK). The app targets minSdk 28 and ships arm64-v8a + armeabi-v7a.

```sh
mise install          # Java 26 + kotlin-toolchain 0.13.0, per mise.toml
mise run setup        # boltffi_cli 0.32.1 if missing, arm64-v8a dev .so + Kotlin bindings
mise run rust-android # both ABIs; regenerates the Kotlin bindings (the CI Rust path)
./kotlin build        # debug APK
./kotlin test         # Kotlin tests
```

Plain `mise run setup` builds only the arm64-v8a dev library; for both
ABIs (arm64-v8a + armeabi-v7a, as CI's debug APK carries) run
`mise run setup --both` instead. That `mise run setup` path is for local
development only — it is not the CI path. CI ("App Build") does not run
`mise run setup`; it runs `mise run rust-android` (both ABIs) for the
Rust library, then `./kotlin build` and `./kotlin test`. The debug APK
lands at `build/tasks/_app_buildAndroidDebug/gradle-project-debug.apk`.
`mise run check` is not everything CI runs: it runs the Rust
fmt/clippy/tests and the Kotlin tests, but it does not build any APK, and
its cargo-deny and detekt steps need those tools installed separately
first (`cargo-deny` for `cargo deny check`; detekt 1.23.8, the CI pin, for
`mise run detekt`) — neither is installed by `mise install` or
`mise run setup`. A signed release build (`mise run release`) needs a local
keystore that is not in this repo; CI publishes no signed release (see
Status).

## Login

1. Open the app and enter your MITAOE ERP username and password — the same
   credentials as `mitaoe.mastersofterp.in`. They are sent only to that ERP,
   from your phone; there is no MITAOE Mate server to send them to.
2. Type the captcha shown in the image yourself and tap sign-in. Every
   login needs this step: the auto-captcha solver is enabled but
   uncalibrated, so the app never auto-fills or auto-submits a captcha,
   retries a failed attempt, or silently re-logs in when the session
   expires.
3. "Remember me on this phone" keeps the signed-in account on this device
   only. Signing out forgets it.
4. No ERP account handy? Use the demo preview instead — fictional sample
   data, labelled demo, no credentials asked.

If the ERP rejects the captcha, you get a fresh image; wrong-password,
lockout and cooldown states are reported as the ERP states them. Do not
keep guessing passwords — the ERP may lock the account.

## Payment boundary

**MITAOE Mate never takes payments — in the app, in the MCP, or anywhere
else.** Fees are read-only display, exactly as printed in the ERP.
There is no pay button, pay link, payment WebView, UPI/gateway hand-off or
"open the ERP payment page" path, and external/document links that look
like payment pages are blocked rather than opened. To pay fees, use the
ERP or the college's official channel directly, outside this app.

## Privacy

- Your ERP username/password are asked only on the login screen and sent only to `mitaoe.mastersofterp.in` from your phone; never enter them anywhere else that claims to be this app
- No server stores student credentials or data; the app is phone-only
- Android backup rules name one file only, `settings.json`, for cloud
  backup + Android-to-Android device transfer (targetSdk is pinned to
  37 in `app/module.yaml`, so the Android 12+ data-extraction rules
  apply). That file is not pure
  preferences — it can also carry student identity/contact fields and a
  chosen download-folder URI — and the cloud copy is not conditioned
  on encryption capability. There is no cross-platform-transfer rule
  either: that Android-to-iOS mode is opt-in (it needs a
  `<cross-platform-transfer>` section naming an iOS counterpart), so
  without one the app does not participate in it at all. Whether any of
  that may leave the phone is an open,
  undecided call flagged in docs/COORDINATION.md ("Backup / data
  extraction"); in the cloud/device-transfer modes above, keys, any ERP
  session/password and cached pages are excluded
- Fees are read-only display; payment happens outside the app and is never linked or navigated to from it (see Payment boundary)

## Credits

- Design and architecture inspired by [Vitap Mate](https://github.com/itsAster0/vitap-mate) by itsAster0 and contributors (upstream is MIT licensed; the credit to itsAster0 is recorded here in this README, and [LICENSE](LICENSE) reproduces the verified upstream holder line verbatim — see License below)

## Contributors

- Kunal ([kunal4060](https://github.com/kunal4060)) — owner and maintainer
  (VIT-AP student, not MITAOE; the MITAOE friend is the tester/recon participant)
- [Anuj-Kadlag](https://github.com/Anuj-Kadlag) — invited collaborator
  (write-access invite sent 22 Dec 2026; acceptance pending at last check,
  so GitHub does not list him as a contributor yet)

## License

MIT — see [LICENSE](LICENSE).

Upstream notice verification is done in source: the upstream holder
line was verified verbatim as
`Copyright (c) 2026 vitapmate contributors` and restored in
[LICENSE](LICENSE), alongside this project's own holder lines — legacy
copied crates remain in the tree and the design/themes are reused from
[Vitap Mate](https://github.com/itsAster0/vitap-mate) by itsAster0 (see
Credits). An in-app licences entry has been added and the packaging
licence exclusions have been removed in source, so the notices are no
longer excluded from the app/packaging. Verification of those notices
in a built APK is still pending CI: no built-APK claim is made for
this state until CI builds one and the packaged notices are checked
in it.
