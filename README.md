<p align="center">
  <img src="docs/logo-preview.png" alt="MITAOE Mate logo — geometric M in a scalloped cookie badge, graphite and indigo" width="160" />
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
(P0-1). CI builds a debug APK on pushes to main that touch code
(docs-only pushes are skipped, and burst pushes cancel intermediate runs).

Note on the tree: legacy copied crates (`vmate-core`, VTOP/remote code)
still exist on disk as scaffold/reference behind feature gates; they are
not reachable from the demo-only build (no server URL is baked in, the
remote modules compile only behind the off-by-default `remote-server`
feature), and their removal is tracked as P0 purge work in
[docs/COORDINATION.md](docs/COORDINATION.md).

## Planned features

_Planned for real ERP data, not shipped with it. ERP data shape is unverified until recon; widgets/background-sync surfaces exist in the demo build over sample data, but real-data sync/widgets are gated on measured ERP session lifetime — see [docs/PLAN.md](docs/PLAN.md) and [docs/PLAN-REVIEW.md](docs/PLAN-REVIEW.md)._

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
MITAOE; copied legacy core/screen code remains as gated scaffold until the
P0 purge replaces it (see Status). Same data technique as inspiration:

- **Rust is the app, Kotlin is the shell** — core logic in Rust, UI in Kotlin + Compose
- **Authenticated session + page parsing** to bring ERP data into the app, once ERP login is enabled — no official API needed
- **Cache-first, offline-first** — parsed data stored on-device, app opens instantly without network
- **Phone-only, no server** — no backend stores student credentials or ERP data; there is no server to configure
- **Same design language** — timetable-first home, cookie-shape attendance badge, connected blocks, floating pill nav, themes (own name and branding)

MITAOE runs a MasterSoft/IITMS ERP (`mitaoe.mastersofterp.in`). The parsers will be built against what that ERP actually returns, verified first — no assumptions.

## Privacy

- This build never asks for your ERP username or password — don't enter it anywhere in the app
- No server stores student credentials or data; the app is phone-only
- Fees are read-only display; payment happens outside the app and is never linked or navigated to from it

## Credits

- Design and architecture inspired by [Vitap Mate](https://github.com/itsAster0/vitap-mate) by itsAster0 and contributors (MIT licensed; copyright notice retained in LICENSE)
