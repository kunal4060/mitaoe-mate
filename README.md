# MITAOE Mate

Unofficial student companion app for **MIT Academy of Engineering (MITAOE), Alandi, Pune** — attendance, timetable, marks, fees and more, in one fast offline-first app.

> Not affiliated with MITAOE or MasterSoft. This app only shows a student their own data from the college ERP, using their own login, on their own device.

## Status

🚧 Scaffold landed: design system, 6 theme packs, shell, feature screens and Rust core copied from Vitap Mate (MIT, credit below), package renamed to `mitaoemate`, own name/branding. ERP data layer is the next phase — see [docs/PLAN.md](docs/PLAN.md). CI builds a debug APK on every push to main.

## Planned features

_Planned, not shipped. ERP data shape is unverified until recon; background sync/widgets are gated on measured ERP session lifetime — see [docs/PLAN.md](docs/PLAN.md) and [docs/PLAN-REVIEW.md](docs/PLAN-REVIEW.md)._

- **Attendance** — subject-wise % and counts; calculator/planner only once MITAOE's attendance rule is sourced (see docs/PLAN.md)
- **Timetable** — today view, live class countdown, weekly grid
- **Marks & results** — internal marks, results, SGPA/CGPA tracking
- **Fees** — fee status and receipts overview
- **Notices** — college notices and notifications
- **Exam schedule** — dates, venues, seat details
- **Offline-first** — everything cached on-device, opens instantly without network
- **Widgets** — timetable and attendance on the home screen

## Approach

Same technique and design language as [Vitap Mate](https://github.com/itsAster0/vitap-mate) (MIT licensed):

- **Rust is the app, Kotlin is the shell** — core logic in Rust, UI in Kotlin + Compose
- **Authenticated session + page parsing** to bring ERP data into the app, the same way Vitap Mate brings VTOP data in — no official API needed
- **Cache-first, offline-first** — parsed data stored on-device, app opens instantly without network
- **Background sync + "what changed" inbox** — attendance/marks/timetable changes surfaced as diffs
- **Same design** — timetable-first home, cookie-shape attendance badge, connected blocks, floating pill nav, themes (own name and branding)
- Credentials sealed with the Android Keystore, never leave the student's phone

MITAOE runs a MasterSoft/IITMS ERP (`mitaoe.mastersofterp.in`). The parsers will be built against what that ERP actually returns, verified first — no assumptions.

## Privacy

- Your ERP password stays on your phone, sealed with the Android Keystore
- No server stores student credentials
- The app talks to the college ERP the same way the official portal does, gently and cache-first

## Credits

- Architecture and design based on [Vitap Mate](https://github.com/itsAster0/vitap-mate) by itsAster0 and contributors (MIT licensed; copyright notice retained in LICENSE)
