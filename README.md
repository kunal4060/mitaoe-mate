<p align="center">
  <img src="docs/logo-preview.svg" alt="MITAOE Mate logo — geometric M in a scalloped cookie badge, graphite and indigo" width="160" />
</p>

# MITAOE Mate

Unofficial student companion app for **MIT Academy of Engineering (MITAOE), Alandi, Pune** — attendance, timetable, marks, fees and more, in one fast offline-first app.

> Not affiliated with MITAOE or MasterSoft.

## Status

🚧 **Demo-only build: ERP login is hard-disabled.** The app opens a demo account with
sample data only; it never asks for a MITAOE ERP username or password, creates no ERP
session, and shows none of a student's real timetable, attendance or marks. Real ERP
sign-in lands only with the clean MasterSoft data layer (manual captcha, no silent
re-login) — see [docs/PLAN.md](docs/PLAN.md) and [docs/RED-TEAM-2.md](docs/RED-TEAM-2.md)
(P0-1). CI builds a debug APK on pushes to main and on pull requests
(pushes/PRs touching only Markdown, `docs/**`, `LICENSE` or the
rust-check/maintenance/ios-build workflow files are skipped, burst pushes cancel
intermediate runs, and the workflow can also be dispatched manually).
That is a build proof, not a release: no signed/release APK is published
by this workflow.

Note on the tree: legacy copied crates (`mmate-core`, ERP/remote code)
still exist on disk as scaffold/reference pending the D1 delete-vs-freeze
decision; nothing is deleted yet. No server URL is baked in, and the remote
modules plus the legacy ERP account proof compile only behind the
off-by-default `remote-server`/`proof` features. **Not yet gated:** the
legacy ERP client itself (MITAOE host, OTP, Gmail locked to
`@mitaoestudent.ac.in`, auto-captcha) is still compiled into `mmate-core` —
it is unreachable only because login is demo-only, and gating/excising it
is tracked as P0 purge work in [docs/COORDINATION.md](docs/COORDINATION.md).

## Planned features

_Planned for real ERP data, not shipped with it. Demo screens for these areas, plus widgets/background-sync surfaces, exist in the demo build over sample data only; ERP data shape for real sync is not yet wired into the app, and real-data sync/widgets are gated on measured ERP session lifetime — see [docs/PLAN.md](docs/PLAN.md) and [docs/PLAN-REVIEW.md](docs/PLAN-REVIEW.md)._

- **Attendance** — subject-wise % and counts; calculator/planner only once MITAOE's attendance rule is sourced (see docs/PLAN.md)
- **Timetable** — today view, live class countdown, weekly grid
- **Marks & results** — internal marks, results, SGPA/CGPA tracking
- **Fees** — read-only fee status and receipts overview. **No payment in the app**: no pay button, pay link, payment WebView or gateway, ever
- **Notices** — college notices and notifications
- **Exam schedule** — dates, venues, seat details
- **Offline-first** — everything cached on-device, opens instantly without network
- **Widgets** — timetable and attendance on the home screen

## Approach

**Inspiration, not a patched copy** of [MITAOE Mate](https://github.com/itsAster0/mitaoe-mate)
(MIT licensed): the design language and themes are reused with credit, while the MITAOE
data layer (`erp-proto`, `public-proto`, `mmate-mcp`) is written clean for
MITAOE; copied legacy core/screen code remains as scaffold until the
P0 purge replaces it — login is demo-gated, but the legacy ERP client
itself is not yet gated (see Status). Same data technique as inspiration:

- **Rust is the app, Kotlin is the shell** — core logic in Rust, UI in Kotlin + Compose
- **Authenticated session + page parsing** to bring ERP data into the app, once ERP login is enabled — no official API needed
- **Cache-first, offline-first** — parsed data stored on-device, app opens instantly without network
- **Phone-only v1 app, no server** — no backend stores student credentials or ERP data; there is no server to configure (a post-v1 local MCP skeleton, `rust/mmate-mcp`, exists in-tree as mock-data-only stdio with no network/credentials; hosted remote is undecided gate D3, docs/PLAN.md §4e)
- **Same design language** — timetable-first home, cookie-shape attendance badge, connected blocks, floating pill nav, themes (own name and branding; not identical typography — the upstream proprietary font was removed, system fallback is used, and the Inter/Roboto Flex swap is still an open decision, docs/PLAN.md F15)

MITAOE runs a MasterSoft/IITMS ERP (`mitaoe.mastersofterp.in`). The parsers will be built against what that ERP actually returns, verified first — no assumptions.

## Privacy

- This build never asks for your ERP username or password — don't enter it anywhere in the app
- No server stores student credentials or data; the app is phone-only
- Android backup rules name one file only, `settings.json`, for cloud
  backup + Android-to-Android device transfer (the Android 12+ rules
  apply only if the unstated targetSdk is 31+). That file is not pure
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
- Fees are read-only display; payment happens outside the app and is never linked or navigated to from it

## Credits

- Design and architecture inspired by [MITAOE Mate](https://github.com/itsAster0/mitaoe-mate) by itsAster0 and contributors (MIT licensed; copyright notice retained in LICENSE)

## Contributors

- [Anuj-Kadlag](https://github.com/Anuj-Kadlag)
