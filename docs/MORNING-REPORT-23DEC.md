# MITAOE Mate — Morning Report (23 Dec 2026)

> **Status: CI green on `463437b3` — captcha now shows live, login
> still unproven (submit `OutcomeUnknown`, transport-level).**
> `wiring-real-erp` and `main` are both at head `463437b3`, with App
> Build and Rust Check green on both branches and the APK on Drive
> (table below). That APK **predates the login fix**: the data-URI
> captcha, `encryptData` RSA and captcha-refresh mechanics were
> captured and implemented in source after it. **Update 23 Dec 2026,
> 10:04 IST:** on a login-fix build the captcha **now shows live**,
> but the submit returned **`OutcomeUnknown` at transport level** —
> the response never reached login-response classification, so it
> proves neither success nor captcha/credential rejection, and
> **live login is still not proven** (item 2). Next step is a
> browser sitting where Kunal reads the captcha himself to capture
> the post-login dashboard's size, redirect chain and `Set-Cookie`,
> which are still uncaptured. Remaining `TODO-VERIFY` items are
> genuinely unknown / sitting-only.

## Build identity — `463437b3` (pre-login-fix APK)

| Item | Value |
| --- | --- |
| Branches | `wiring-real-erp` and `main`, both at the same head |
| Head SHA | `463437b3` |
| App Build run | #79 attempt 2 green (`wiring-real-erp`); #80 green (`main`) |
| Rust Check run | #43 green (`wiring-real-erp`); #44 green (`main`) |
| APK size | 12,444,757 bytes |
| APK SHA-256 | `be18c1fcab129893bbff4d01e2c5a10bd0353f39032b34ae2fd12c0cf7e91180` (local copy `mitaoe-mate-wiring-463437b3.apk`, size-exact) |
| Drive link | https://drive.google.com/file/d/1Q4XtO1QRmqh70AYynpHxLkOs-Qg91orx/view?usp=drivesdk (same filename, 12,444,757 bytes) |
| App version / build shown in-app | `TODO-VERIFY` (unknown; note it from the installed APK at the sitting) |
| Login-fix build | Captcha shown live on one at 10:04 IST (item 2), but its head/CI/APK/Drive identity is **not yet recorded here** — record it before the next sitting; the table above is not the login-test build, and that submit ended transport-level `OutcomeUnknown`, so no login success is claimed for any build |

Rule: App Build and Rust Check must both be green **on the same head SHA**
— satisfied for `463437b3` on both branches. A green run on an older
head does not count, and this green does not cover the later login fix.

## What was done overnight

Each item is marked honestly: **done-in-source** = present in the tree as
checked this morning; **CI-green (`463437b3`)** = proven by the green App
Build / Rust Check runs on that head (both branches). The login fix
(item 2) landed in source after `463437b3`; at 10:04 IST the captcha
showed live on a login-fix build but the submit ended transport-level
`OutcomeUnknown`, so login is **still not verified working** — nothing
here is "verified working" live until a classified success returns
real data matching the website at Kunal's sitting.

1. **Real ERP wiring, 11 pages — done-in-source, CI-green (`463437b3`).**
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
2. **Manual captcha login — done-in-source; captcha shows live (23 Dec
   10:04 IST), submit `OutcomeUnknown` transport-level, login still
   live-unproven.**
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
   **Live exercise outcome (23 Dec 2026) — exact cause captured, fix
   implemented in source after `463437b3`:** the Continue step failed
   pre-captcha with `LayoutChanged`, before any captcha was shown or
   answered. The served form's fields are `txt_username`,
   `txt_password` and `txtcaptcha`, submitted via the `btnLogin`
   postback. The captcha image `imgCaptcha` is an inline **data-URI**
   (`data:image/png;base64,…`), not a fetchable same-origin image
   URL; the old form discovery resolved the captcha src against the
   ERP origin (`rust/erp-client/src/login.rs`, "captcha image is off
   the ERP origin"), so the data-URI was rejected as off-origin and
   discovery stopped there. That rejection — not a wrong captcha and
   not rejected credentials — was the failure. The password was
   **not sent**: the failure happened during discovery, before
   submit, so no login POST was made. **Fix now captured +
   implemented:** discovery recognises the exact `imgCaptcha`
   (never the forgot-password modal's `imgForgotCaptcha` /
   `CaptchaImage.axd`), decodes and validates the inline data-URI
   (png/jpeg/gif/webp only, magic-signature check, size cap) with no
   fetch, keeping the origin pin for URL captchas. The page's
   `encryptData` RSA mechanics are likewise **captured +
   implemented**: `window.RSA_MOD_B64` / `RSA_EXP_B64` / `RSA_NONCE`
   globals carry an RSA-2048 key (modulus 344-char standard base64 /
   256 bytes, exponent `AQAB` = 65537) and a per-page-load
   32-uppercase-hex nonce; both credentials are PKCS#1 v1.5-encrypted
   as `nonce|value` into standard-base64 ciphertext in the hidden
   `hdnusername` / `hdnpassword` fields
   (`rust/erp-client/src/login_crypto.rs` + client send path;
   key/nonce/value/ciphertext never logged, shape drift fails
   closed, nothing hardcoded). Captcha **refresh is captured +
   implemented** too: `default.aspx/GetLoginCaptcha` PageMethod
   returning a fresh data-URI in JSON `.d`, sending no credentials
   and consuming no credential budget; a refresh rotates the
   server-side captcha, so the previous challenge is restored only
   when the refresh provably never left the phone — a sent/unknown
   refresh means the old answer must not be submitted.
   **Update — 23 Dec 2026, 10:04 IST: captcha live, submit
   `OutcomeUnknown` (transport-level), login still unproven.** On a
   login-fix build (identity not yet recorded in the table above)
   Continue now displays the captcha live, past the pre-captcha
   `LayoutChanged`. The submit returned **`OutcomeUnknown` from the
   transport layer**, before login-response classification ever
   ran — it is therefore **not** a classification verdict: not
   captcha-wrong, not credentials-rejected, not locked-out, and not
   success; whether the ERP counted the attempt is unknown (treat
   as possibly counted, no blind retry). The **2 s cooldown figure
   is app-side arithmetic**: an abandoned/unknown attempt sets a
   30 s base cooldown (`until = abandon_time + 30 s`) and the UI
   shows the remainder `until − now`, so "2 s" means ~28 s had
   elapsed — not an ERP-imposed 2 s wait and not lockout evidence.
   **Unauthenticated facts captured:** root answers **`302` to a
   session-encrypted path segment** (~1.6 s observed; segment value
   never recorded), login page **63,127 B** as observed (per-load
   observation, not an invariant), pre-login cookie
   **`ASP.NET_SessionId` host-only (no `Domain`), `Path=/`,
   `Secure`, `HttpOnly`** (value never recorded; this proves
   nothing about post-login cookies). **Still uncaptured:** the
   post-login **dashboard's size, redirect chain and `Set-Cookie`**
   — pending a **browser sitting where Kunal reads/types the
   captcha himself**. Until that capture and a classified success
   matching the website, **do not claim login works**; the
   `463437b3` APK's login step will keep failing pre-captcha — do
   not burn a captcha attempt on it.
3. **Demo isolation — done-in-source, CI-green (`463437b3`).**
   Demo (`DEMO2026`) and real identities are separate namespaces, labelled
   as demo, and demo data never appears under a real name. The boot gate
   (`core/.../DemoGate.kt`) fails closed on crossed/malformed restored
   state (saved demo behind a real session or vice versa, two real
   accounts, blank/padded username) before anything can fetch as the
   wrong identity; a legitimately restored real or demo account stays
   signed in.
4. **Dashboard entry — done-in-source, CI-green (`463437b3`).**
   Dashboard leads the Classes group (`shell/.../Features.kt`) with
   today's timetable, attendance and assignments widgets, and its tiles
   are the entry point into the per-screen checks at the sitting.
   `TODO-VERIFY` at the sitting: every tile opens its own screen, back
   returns to the dashboard, no dead/blocked tile, no demo data.
5. **Licences screen + LICENSE fix — done-in-source, CI-green (`463437b3`).**
   Open-source licences screen in `shell/.../UpdatesScreen.kt` (MITAOE
   Mate and Vitap Mate MIT entries, Lucide ISC, Apache-2.0 group, etc.,
   with the Vitap Mate credit footer), and the repo `LICENSE` carries the
   MIT text with vitapmate / mitaoemate / Kunal Ugale copyright lines.
   `TODO-VERIFY` at the sitting: credit visible and readable, scroll and
   back work.
6. **R8 keeps — done-in-source, CI-green (`463437b3`).**
   `app/proguard-rules.pro` keeps the BoltFFI JNI surface
   (`mitaoemate.core.Native`, `*Callbacks`, `BoltFfiErrorBufferException`),
   the WorkManager-instantiated `SyncWorker` name/constructor, and the
   AppFunctions entry points, plus `SourceFile,LineNumberTable` for crash
   deobfuscation. The green minified App Builds (#79 attempt 2 / #80)
   prove the minified build itself; runtime behaviour is still
   sitting-verified.
7. **TLS fixes — done-in-source, CI-green (`463437b3`).**
   Cleartext traffic is off (`android:usesCleartextTraffic="false"` with
   `app/res/xml/network_security_config.xml`), the ERP WebView never
   allows mixed content, and the Rust client uses rustls + webpki roots
   (`rust/erp-client`). No trust-all manager, no hostname-verifier bypass.
8. **MCP hostel fix — done-in-source, CI-green (`463437b3`).**
   The MCP never serves hostel figures: the hostel-fees page is disabled
   in the registry (its only recon source was a payment page, which
   navigation excludes), so `hostel` stays an honest `null` with an
   explanatory note even if a stale/planted `hostel_fees` cache file
   exists (`rust/mmate-mcp/src/cache_core.rs`, `core.rs`). Re-enabling
   needs a verified non-payment read source and is Kunal's decision.
9. **ERP browser guard fixes — done-in-source, CI-green (`463437b3`).**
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
   install time must match the **login-fix build's** recorded identity
   (the 10:04 captcha-live build's identity is not yet recorded in the
   table above — record it first) — the `463437b3` APK predates the
   login fix, so do not run the login sitting on it. If the installed
   build does not match, install the right build before burning a
   captcha attempt.
2. **Fresh live-ERP baseline** (timestamped): semester, attendance
   overall + per-course, timetable, marks, fees (read-only), results,
   profile. Old snapshots are not truth.
3. **Login:** real fields, no demo disclaimer. The old blocker
   (item 2 above) — inline data-URI `imgCaptcha` rejected as
   off-origin, Continue failing pre-captcha, password never sent —
   is fixed in source (data-URI captcha + `encryptData` RSA +
   `GetLoginCaptcha` refresh captured and implemented), and at
   10:04 IST the captcha **showed live** on a login-fix build; but
   that submit ended **transport-level `OutcomeUnknown`** before
   classification, so login is still unproven and the next proof
   step is the browser sitting (Kunal-read captcha) capturing the
   dashboard size/redirect/`Set-Cookie`, not repeated app submits.
   Then: one Continue → readable
   captcha with the answer field **empty** (auto-filled = stop, do not
   submit), password cleared from the UI. If the captcha is
   unreadable, refresh once: a new image must arrive with the field
   empty again, and only the new captcha may be answered (refresh
   rotates the old one; a sent/unknown refresh failure means do not
   submit the old answer). Type the captcha manually,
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
expired/layout are all possible), wait out cooldown; `OutcomeUnknown`
→ transport-level, never classified (as at 10:04 IST) — neither
success nor rejection, no blind retry, and a "2 s" cooldown display is
just the `until − now` remainder of the app-side 30 s base, not an ERP
wait; success followed by a blocked screen or restart sign-out →
build incomplete.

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

*Updated 23 Dec 2026: `463437b3` build identity filled from the green
CI runs (App #79 attempt 2 / #80, Rust #43 / #44, both branches) and
the Drive APK; RSA/refresh/data-URI login fix recorded as captured +
implemented in source; 10:04 IST update — captcha shows live, submit
transport-level `OutcomeUnknown` (not classified), 2 s cooldown =
app-side remainder arithmetic, unauthenticated root `302` (~1.6 s) /
63,127 B login page / host-only `ASP.NET_SessionId` (`Path=/`,
`Secure`, `HttpOnly`, no `Domain`) captured, dashboard size/redirect/
`Set-Cookie` still uncaptured pending the browser sitting with a
Kunal-read captcha. Login is not claimed working.
Remaining `TODO-VERIFY` = in-app version/build, exact 11-page list +
per-page sitting proof, dashboard-tile and licences sitting checks,
subframe-guard wording, and legacy-trio exclusion from the release
artifact. Kunal's sitting is the proof — not this file.*
