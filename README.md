# MITAOE Mate

Unofficial student companion app for **MIT Academy of Engineering (MITAOE), Alandi, Pune** — attendance, timetable, marks, fees and more, in one fast offline-first app.

> Not affiliated with MITAOE or MasterSoft. This app only shows a student their own data from the college ERP, using their own login, on their own device.

## Status

🚧 Early planning. ERP recon in progress.

## Planned features

- **Attendance** — subject-wise %, present/absent counts, 75% calculator and skip/attend planner
- **Timetable** — today view, live class countdown, weekly grid
- **Marks & results** — internal marks, results, SGPA/CGPA tracking
- **Fees** — fee status and receipts overview
- **Notices** — college notices and notifications
- **Exam schedule** — dates, venues, seat details
- **Offline-first** — everything cached on-device, opens instantly without network
- **Widgets** — timetable and attendance on the home screen

## Approach

Architecture inspired by [Vitap Mate](https://github.com/itsAster0/vitap-mate) (MIT licensed): a fast native core, cache-first offline data, background sync with a "what changed" inbox, and credentials that never leave the student's phone.

MITAOE runs a MasterSoft/IITMS ERP (`mitaoe.mastersofterp.in`). The data layer will be built against whatever that ERP actually exposes, verified first — no assumptions.

## Privacy

- Your ERP password stays on your phone, sealed with the Android Keystore
- No server stores student credentials
- The app talks to the college ERP the same way the official portal does, gently and cache-first

## Credits

- Architecture inspired by [Vitap Mate](https://github.com/itsAster0/vitap-mate) by itsAster0 and contributors
