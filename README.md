# MITAOE Mate

Unofficial student companion app for **MIT Academy of Engineering (MITAOE), Alandi, Pune** — attendance, timetable, marks, fees and more, in one fast offline-first app.

> Not affiliated with MITAOE or MasterSoft.

## Status

🚧 **Demo-only build: ERP login is hard-disabled.** The app opens a demo account with
sample data only; it never asks for a MITAOE ERP username or password, creates no ERP
session, and shows none of a student's real timetable, attendance or marks. Real ERP
sign-in lands only with the clean MasterSoft data layer (manual captcha, no silent
re-login) — see [docs/PLAN.md](docs/PLAN.md) and [docs/RED-TEAM-2.md](docs/RED-TEAM-2.md)
(P0-1). CI builds a debug APK on every push to main.

## Planned features

_Planned, not shipped. ERP data shape is unverified until recon; background sync/widgets are gated on measured ERP session lifetime — see [docs/PLAN.md](docs/PLAN.md) and [docs/PLAN-REVIEW.md](docs/PLAN-REVIEW.md)._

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
(MIT licensed): the design language and themes are reused with credit, while logic,
data layer and screens are written clean for MITAOE. Same data technique as inspiration:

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
