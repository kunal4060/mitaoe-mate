# MITAOE Mate — Morning Report (23 Dec 2026)

> **Status: DRAFT — CI pending.** Nothing in the build-identity table below
> is verified yet. Every `TODO-VERIFY` must be replaced with a real value
> from a green CI run on the final head before this report is sent as
> "done". Until then: **no green build, no APK, no Drive link is claimed.**
> Live login is also unproven until Kunal's own captcha sitting (below).

## Build identity — all TODO until CI green

| Item | Value |
| --- | --- |
| Branch | `TODO-VERIFY` (expected `wiring-real-erp` — confirm the pushed branch name) |
| Head SHA | `TODO-VERIFY` |
| App Build run | `TODO-VERIFY` (run number + green/red; last known snapshot: #78 FAILED on an older head) |
| Rust Check run | `TODO-VERIFY` (run number + green/red on the *same* head; last known: #42 green on an older head) |
| APK size | `TODO-VERIFY` (bytes, from the actual artifact) |
| APK SHA-256 | `TODO-VERIFY` (of the exact file handed over) |
| Drive link | `TODO-VERIFY` (only after upload of that exact APK; check received size) |
| App version / build shown in-app | `TODO-VERIFY` (must match the installed APK at the sitting) |

Rule: App Build and Rust Check must both be green **on the same head SHA**
above. A green run on an older head does not count.

## What was done overnight

Each item is marked honestly: **done-in-source** = present in the tree as
checked this morning; **CI-pending** = not yet proven by a green build/test
run on the final head. Nothing here is "verified working" until CI is green
and Kunal's sitting passes.

1. **Real ERP wiring, 11 pages — done-in-source, CI-pending.**
   Read pages are wired through the page-spec registry
   (`rust/erp-proto/src/pagespec.rs`): navigation by visible menu label to
   the session-encrypted href (never a guessed/hard-coded URL, never a
   section-heading href, which can be a payment href), parsers per page,
   term-scoped caching, fetch/sweep/term discovery and owner stamping.
   Attendance / internal marks / fees come via the Student Complete Detail
   tabs, notices via the dashboard widget — the routes the 22 Dec real
   check verified. `TODO-VERIFY`: the exact 11-page list against the final
   registry, and per-page proof at the sitting (fresh ERP vs app, exact
   values). Sample-page tests alone never counted as done.
2. **Manual captcha login — done-in-source, CI-pending, live-unproven.**
   `REAL_ERP_LOGIN_ENABLED = true`
   (`features/login/.../CaptchaChallenge.kt`); the student types the
   captcha by hand. Auto-captcha is enabled but **uncalibrated**
   (`AUTO_CAPTCHA_ENABLED = true`, `AUTO_CAPTCHA_CALIBRATED = false`), so
   it never auto-fills or auto-submits — the answer field must arrive
   empty. Structured failure kinds (captcha wrong/required, cooldown,
   lockout, attempt-in-flight, outcome-unknown, password-expired,
   layout-changed) reach the UI; no raw ERP reason is shown. EN/HI/MR
   login strings are wired, with a truthful disclaimer (password goes to
   the ERP and may be saved sealed on the phone — never "never stored").
3. **Demo isolation — done-in-source, CI-pending.**
   Demo (`DEMO2026`) and real identities are separate namespaces, labelled
   as demo, and demo data never appears under a real name. The boot gate
   (`core/.../DemoGate.kt`) fails closed on crossed/malformed restored
   state (saved demo behind a real session or vice versa, two real
   accounts, blank/padded username) before anything can fetch as the
   wrong identity; a legitimately restored real or demo account stays
   signed in.
4. **Dashboard entry — done-in-source, CI-pending.**
   Dashboard leads the Classes group (`shell/.../Features.kt`) with
   today's timetable, attendance and assignments widgets, and its tiles
   are the entry point into the per-screen checks at the sitting.
   `TODO-VERIFY` at the sitting: every tile opens its own screen, back
   returns to the dashboard, no dead/blocked tile, no demo data.
5. **Licences screen + LICENSE fix — done-in-source, CI-pending.**
   Open-source licences screen in `shell/.../UpdatesScreen.kt` (MITAOE
   Mate and Vitap Mate MIT entries, Lucide ISC, Apache-2.0 group, etc.,
   with the Vitap Mate credit footer), and the repo `LICENSE` carries the
   MIT text with vitapmate / mitaoemate / Kunal Ugale copyright lines.
   `TODO-VERIFY` at the sitting: credit visible and readable, scroll and
   back work.
6. **R8 keeps — done-in-source, CI-pending.**
   `app/proguard-rules.pro` keeps the BoltFFI JNI surface
   (`mitaoemate.core.Native`, `*Callbacks`, `BoltFfiErrorBufferException`),
   the WorkManager-instantiated `SyncWorker` name/constructor, and the
   AppFunctions entry points, plus `SourceFile,LineNumberTable` for crash
   deobfuscation. Only a minified release build proves these — that is
   part of the CI-pending App Build above.
7. **TLS fixes — done-in-source, CI-pending.**
   Cleartext traffic is off (`android:usesCleartextTraffic="false"` with
   `app/res/xml/network_security_config.xml`), the ERP WebView never
   allows mixed content, and the Rust client uses rustls + webpki roots
   (`rust/erp-client`). No trust-all manager, no hostname-verifier bypass.
8. **MCP hostel fix — done-in-source, CI-pending.**
   The MCP never serves hostel figures: the hostel-fees page is disabled
   in the registry (its only recon source was a payment page, which
   navigation excludes), so `hostel` stays an honest `null` with an
   explanatory note even if a stale/planted `hostel_fees` cache file
   exists (`rust/mmate-mcp/src/cache_core.rs`, `core.rs`). Re-enabling
   needs a verified non-payment read source and is Kunal's decision.
9. **ERP browser guard fixes — done-in-source, CI-pending.**
   Payment guard (`features/erp/.../ErpPaymentGuard.kt`): payment-like
   navigations are refused in the WebView (silently in subframes, since
   the ERP captcha frame is not a payment), dangerous schemes
   (`javascript:`, `file:`, intent schemes) are never followed, and the
   policy is pure/testable. WebView hardening
   (`features/erp/src@android/.../ErpBrowser.kt`): no popups/multiple
   windows, no file access, no form-data saving, no geolocation, no
   third-party cookies, safe browsing on, file chooser only for the ERP's
   own page, downloads handed the application context.

Also owed and separate: the per-error report
(`docs/PER-ERROR-REPORT-23DEC.md`).

## How Kunal tests (captcha sitting — summary)

Full checklist: `docs/CAPTCHA-SITTING-CHECKLIST.md`. Summary:

1. **Build identity first:** installed version/build, branch/commit and
   install time must match the table above — if not, install the right
   build before burning a captcha attempt.
2. **Fresh live-ERP baseline** (timestamped): semester, attendance
   overall + per-course, timetable, marks, fees (read-only), results,
   profile. Old snapshots are not truth.
3. **Login:** real fields, no demo disclaimer; one Continue → readable
   captcha with the answer field **empty** (auto-filled = stop, do not
   submit), password cleared from the UI. Type the captcha manually,
   exact case, one Sign-in tap — no double-tap, no instant retry, never
   a deliberately wrong attempt (wrong captcha eats the credential
   budget; cooldown escalates 30/60/120s).
4. **Semester pick:** the baseline's current semester; note the label.
   Wrong semester = no per-screen match claim.
5. **Dashboard tiles:** tap each tile, correct screen opens, back returns,
   nothing dead/blocked/demo.
6. **Refresh all once**, wait for completion: values fresh, no duplicate
   rows, no sign-out, no second captcha prompt.
7. **Per-screen exact compare** against fresh ERP: attendance
   %/present/total, timetable, marks obtained/max (missing ≠ 0), fees
   heads/total/paid/outstanding with **no Pay Now anywhere** (seen =
   stop, ship blocker), SGPA/CGPA, profile name/PRN/programme.
8. **Licences screen:** Vitap Mate credit clear, rest readable.
9. **Restart persistence:** force-stop + reopen — still signed in, same
   semester and data, no demo mixing.
10. **Sign-out/demo regression:** back to login, no auto-restore on
    restart, demo opens labelled, demo data never under the real name.

Failure rules: no captcha image → don't submit, note time/message;
generic failure → don't assume captcha-wrong (cooldown/lockout/unknown/
expired/layout are all possible), wait out cooldown; success followed by
a blocked screen or restart sign-out → build incomplete.

## Boundaries (non-negotiable)

- **Payment never.** No Pay Now, no gateway, no payment WebView/browser
  hand-off, in the app or the MCP. Fees are read-only display; the ERP's
  payment menu items are known-but-excluded and never navigated.
- **Manual captcha.** Every user fills the captcha by hand. Auto-captcha
  stays uncalibrated (no auto-fill, no auto-submit) until Kunal decides
  otherwise; no captcha harvesting — calibration samples only from normal
  manual use, with permission.
- **Credentials.** Secure vault/card only — never chat, never logs, never
  files, never this report. The friend's ERP password that was pasted in
  chat must be changed by him; the saved vault copy is the only usable
  one, and read-only analysis use only (nothing submitted/changed/paid
  on his account). Write actions (OD apply etc.) submit only as explicit,
  user-confirmed actions from the app — never background sync.
- **Real-data rule.** Parsers are built from real ERP HTML and tested
  against real data; "done" is claimed only after that, never from
  sample pages or assumptions.

## Known limits

- **Popup postback:** popup pages (attendance history, internal-marks
  detail) work when the row link is a navigable href; an ASP.NET
  `javascript:__doPostBack` / `#` row link stays an honest
  `ReconPending` until its postback mechanics are captured at a sitting.
  No form field is guessed. Menu/tab/dashboard request builders likewise
  fall back to a plain GET of the discovered href until their form
  mechanics are captured.
- **Android subframe POST:** `shouldOverrideUrlLoading` is not called for
  subframe POSTs, so the payment guard cannot intercept those at the
  navigation layer; subframe payment-like GETs are refused silently, and
  the menu-level exclusion remains the primary defence. `TODO-VERIFY`
  wording against the final guard implementation before shipping.
- **PYQ seam:** previous-year questions are deep-links only
  (`features/pyq/.../PyqSeam.kt`) to the community `mitaoe` GitHub org —
  a student/community source, not a college source — with attribution and
  strict URL/text validation. No PYQ content is bundled or scraped;
  whether/how to surface it further is undecided.
- **Backup policy decision:** the manifest currently allows backup
  (`android:allowBackup="true"` with `backup_rules` /
  `data_extraction_rules`). What may leave the phone in a cloud/device
  backup (session, sealed credentials, cached ERP data) needs Kunal's
  explicit decision before release — not silently inherited.
- **Legacy trio still in tree:** the old unused legacy library code
  (page-proto / page-client / public-proto and friends under `rust/`)
  is still present. Per Kunal's 23 Dec instruction ("chhod de, kya hi
  fark padta hai") it is left alone — no overnight removal, not re-raised
  as a blocker. It is dead weight in the tree, not shipped behaviour;
  `TODO-VERIFY` it is excluded from the release artifact.

## Pending decisions (Kunal's call)

1. Backup/cloud-backup policy (above) — what, if anything, may be backed up.
2. Themes / Wrapped scope for this release.
3. `targetSdk` level.
4. App name and distribution route (Play vs direct APK/Drive).
5. MCP hosting (where/how the MCP server runs, if at all, for others).
6. Auto-captcha: calibrate later from normal manual use, or stay manual-only.
7. Hostel fees: re-enable only after a verified non-payment read source.
8. Standalone `ErpLoginFlow` FFI exports (dead weight, separate attempt
   gate): remove or retain before ship.
9. PYQ surfacing beyond the deep-link seam.
10. APK size reduction (deferred earlier) — revisit after the sitting.
11. Collaborator invite to Anuj-Kadlag — acceptance still unconfirmed.

---

*Draft prepared 23 Dec 2026. Fill every `TODO-VERIFY` from the green CI
run on the final head, then Kunal's sitting is the proof — not this file.*
