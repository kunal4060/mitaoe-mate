# MITAOE Mate — Red-Team 2 (fresh eyes, 4 loops)

> **⚠️ Superseded in part — snapshot of 21 Dec 2026 (~16:40 IST), banner
> added 21 Dec 2026.** This report describes the tree as it was during the
> review; fixes landed the same day, so individual claims below may no
> longer match the current tree. Known-superseded examples: the workspace
> is now **17 members**, not 14 (`erp-proto`, `public-proto` and
> `mmate-mcp` have joined `rust/Cargo.toml`); the one backed-up file is
> now **`files/settings.json`** (settings-only, per
> `app/res/xml/data_extraction_rules.xml`/`backup_rules.xml`), not
> `settings.xml` legacy prefs; and `scripts/check-changed.sh` no longer
> breaks on `erp-proto` (now a workspace member, covered by its checks).
> Likewise, `mmate-core`'s convex-client/backup-proto/page-proof
> dependencies are now optional and off by default. Treat every finding
> below as historical until re-verified against the current tree and
> `docs/PLAN.md`; do not act on a claim here without that check. Findings
> not listed above are not thereby declared fixed.
>
> **Current truth (23 Dec 2026):** real ERP login is enabled
> (`REAL_ERP_LOGIN_ENABLED = true`) with **manual captcha only**;
> auto-captcha is uncalibrated/off; real-ERP wiring is in progress on the
> `wiring-real-erp` branch (fetch / sweep / term discovery / owner stamp
> wired locally, push pending); demo stays separate and labelled;
> **payment never, fees read-only**. Demo-only / hard-disabled wording
> below is the dated audit state, not current truth.
>
> **Attribution correction (23 Dec 2026):** upstream is **Vitap Mate** by
> itsAster0 (`itsAster0/vitap-mate`); "Built by Aster0" / Aster0-infra
> strings below are rename-corrupted evidence from the 21 Dec tree,
> preserved as dated history — not current credit. D1/targetSdk pending
> wording below is superseded: D1 settled leave-as-is, targetSdk pinned 37.

21 Dec 2026. Kunal's order: like the design review caught mistakes, hunt what
else could be wrong that nobody has checked yet, in 3–4 loops. Previous
checks (plan review 31 findings, design review P0×4/P1×12, ERP recon, web
pass 1+2) are not repeated except where quantified or where a fix created a
new contradiction.

Method: 4 parallel loop agents over the tree (1,147 files, 12 MB, no local
`.git` — history not auditable here; Kotlin 69,196 LOC/475 files, Rust
153,408 LOC/386 files). **The tree was changing live during the review**
(build team fixing design-review P0s), so counts are a 21 Dec ~16:40 IST
snapshot; e.g. login "Open ERP" was already fixed to
`mitaoe.mastersofterp.in` mid-review. Docs only; no app code edited, no ERP
login.

## Headline

The docs describe a defensible app; **the binary is still MITAOE Mate in
MITAOE clothing**, and the rebranded copy now asserts the new behaviour.
That gap — not any single bug — is the top risk. Counts: `erp` 4,790 lines/
394 files, `mitaoe` 309/83, `mitaoe.ac.in` 127/37, `backup` 1,030/60, `mmate`
1,117/200, `outing` 1,870/149, `otp` 1,957, `server` 2,469, `gmail` 942,
`mess/hostel/outing/biometric` 4,506 lines, `AP2026…` semester ids ×329,
`CAT1/CAT2/FAT` 307 lines/44 files. Host tally: `erp.mitaoe.ac.in` ×41,
`mobileapp.mitaoe.ac.in` ×12, `mitaoe.mastersofterp.in` ×4. The only new
MITAOE code, `rust/erp-proto` (3,660 LOC), is **not wired into the app**.

Clean, verified: no secrets/keystores/.env/API keys in tree; friend's ERP id
and Kunal's reg no. 0 hits; fixtures mock/scrubbed; **no payment code**
(fees read-only, payment specs excluded `rust/erp-proto/src/pagespec.rs:
105-109` — Kunal's decision is clean in code); backup rules include-only;
Keystore AES-GCM sealing real; no analytics/crash SDK; background sync
hard-off; CI APK local-only.

---

## P0 — stop-ship / credential harm / lockout

### P0-1. Login sends MITAOE credentials to MITAOE's ERP; disclaimer says the opposite (Loops 1+3)
- No crate in the app graph depends on `erp-proto`; `rust/Cargo.toml`
  workspace = 14 legacy members. Live sign-in: `rust/mmate-core/src/lib.rs:
  121,230` builds `PageClient`; `rust/page-proto/src/lib.rs:76-85` hardcodes
  `ERP_HOST="erp.mitaoe.ac.in"`, OTP sender, VITAP CA PEM;
  `rust/backup-proto/src/lib.rs:29` `mobileapp.mitaoe.ac.in`.
- A tester believing the rebranded login screen POSTs a real MITAOE ERP
  password to a different university's portal — credential disclosure +
  credential-stuffing-shaped traffic against MITAOE.
- Captcha auto-solved by embedded model (`rust/page-proto/assets/
  captcha_model.bin` 67 KB, `page-client/src/client/auth.rs:98`) up to
  `MAX_CAPTCHA_ATTEMPTS = 40` (`page-proto/src/login.rs:13,177`), no
  backoff; silent re-login live (`mmate-core/src/session.rs:326-340`,
  background sync `sync/watch.rs:1000`).
- `features/login/.../LoginScreen.kt:336-343` promises "never sent to any
  server of ours… never solves it for you… won't silently sign you back
  in." All three false in the current binary — a false credential-handling
  claim at the password prompt.
- **Gate: hard-disable real login (demo-only) in any build that leaves the
  team until erp-client + manual captcha + auth safety land. Disclaimer
  copy must not ship ahead of the behaviour it describes.**

### P0-2. Server credential custody reachable in release path (Loops 1+3)
- `rust/mmate-core/src/remote/` = 19,375 LOC. `remote/server.rs:784-800`
  uploads ERP `"password"` + Gmail `"refreshToken"/"clientId"/
  "clientSecret"` to a Convex server; remembered-yes consent sends unasked
  (`:746-765`), including after password change. Cookie handover
  `remote/edge.rs:52-82`; OTP 2,414 LOC + Gmail reader 1,047 LOC.
- Any non-demo user can set an arbitrary server: Settings → Advanced Server
  row (`mmate-domain/src/policy/settings_rows/rows.rs:579`,
  `SettingsScreen.kt:316-370`); validation is scheme-prefix only
  (`mmate-core/src/dev.rs:304-340`; `http://127.0.0.1` prefix also matches
  `127.0.0.1.evil.example`). One answering server turns on all capabilities
  together; `server_features` defaults true (`mmate-domain/src/shell.rs:
  40-64`). Social-engineering surface: "paste this URL to unlock…".
- Release defaults INTO server mode: `mise.toml:255-260` bundle requires
  `MMATE_SERVER_URL` unless `MMATE_LOCAL_ONLY=1`;
  `scripts/firebase-distribute.sh:51`, `scripts/release.ts:423` default to
  hosted Convex. "No server by default" is true of CI, false of the
  documented release flow.
- Gmail identity locked to MITAOE: OAuth `hd=mitaoestudent.ac.in`
  (`mmate-core/src/gmail.rs:509`), rejects other domains (`:951-952`);
  scope is `gmail.modify` (`gmail.rs:36`) for OTP reading — Play restricted
  scope + Google verification landmine, zero MITAOE function (MasterSoft
  has no email OTP).
- **Gate: delete (not unlink) remote/otp/gmail/backup/convex + server row,
  or hard-gate out of release; local-only becomes the release default.**

### P0-3. Maintenance CI: write token + untrusted build code; and it can't commit anyway (Loop 2)
- `.github/workflows/maintenance.yml:15-16,35` persists `contents: write`
  token in `.git/config`, then `:51-59` runs cargo clippy/test — executing
  build.rs/proc-macros of ~350 crates, including a just-`cargo update`d
  version (`:50`). Compromised crate → direct push to main.
- `rust/erp-proto/` has no committed `Cargo.lock`; verify generates one
  untracked, scoped guard (`:67`) rejects `?? rust/erp-proto/Cargo.lock`,
  `git add -u` (`:73`) never adds it. erp-proto deps float every run with
  zero cargo-deny coverage (deny job workspace-only).
- TOCTOU: verifies, commits, then `git pull --rebase` (`:75`) pushes an
  unverified rebase product; toml changes whitelisted but never added.

### P0-4. Auth failure taxonomy doesn't exist — captcha/lockout/expired collapse into "retry" (Loop 4)
- Login disclaimer promises captcha shown to student; `LoginPhase` has only
  Form/Rejected/Failed/SigningIn — no captcha image/field/refresh/expired
  state. `ProblemKind` (`mmate-domain/src/policy/problem.rs`) has no
  captcha/lockout/password-expired kind; still carries ERP kinds
  (OtpNeeded, InviteRequired, ErpDown). No `ErpError → Problem` mapping.
- Unlimited credential retry: no attempt budget/cooldown/lockout warning;
  Retry replays same credentials. Misclassified captcha/lockout/expired =
  credential-replay button = fastest route to real ERP lockout.
- Wrong-username-format (email vs numeric ID — the actual recon failure)
  unprevented: field labelled only "Username", no example/hint/`@`
  detection, autofill can prefill college email, copied Rust upper-cases
  username (breaks case-sensitive IDs). Identifier name (PRN/roll/email)
  unsettled in docs while `erp-proto/src/types.rs` hard-codes `prn`.

### P0-5. Choose-semester dead-end + semester identity without session (Loop 4)
- `features/login/.../ChooseSemester.kt`: empty list + problem = banner +
  disabled Continue, no sign-out/back/Open ERP escape; empty list + no
  problem = **infinite spinner** (`loading || problem == null`). Hits FY
  unprovisioned, between-session, graduated students — authenticated, then
  trapped.
- Cache keyed `pages/<semester>/…`, `pagespec.rs` Query has semester but no
  session. If MasterSoft reuses semester labels across sessions (repeat
  year, backlog), new data overwrites the archive in place. Rollover
  detection assumes `items.firstOrNull()` is newest (`shell/.../TabBar.kt`)
  — inverted warning if ERP lists oldest-first. `Semester::new`
  (`erp-analytics/src/records.rs`) parses only VIT-shaped names; MITAOE
  labels group under "Other", duplicate rows, IDs hidden.
- **Implement opaque TermKey {session, semester} before first real sync.**

### P0-6. Drift/session-expiry-mid-sync misclassified as "try again"; OD maths self-contradictory (Loop 4)
- Parsers understand only invented fixture format; no drift/partial-sync/
  maintenance/rate-limit problem kind; `PageSpec` has no parser/schema
  version or term scope; `is_empty` can't distinguish legit-empty vs
  drift vs login-page-200 vs not-provisioned. Layout change → `Unexpected`
  + retry copy → retry storms; empty parse can overwrite good cache.
- OD: `erp-proto/src/types.rs` `computed_percent = present/total`,
  skippable/classes-needed ignore OD; copied calculator assumes OD-pending
  turns absents present. If ERP % counts OD as attended: display 95% vs
  planner 70% (or reverse → skip into detention). Threshold global `75.0`,
  no cohort/pattern-keyed rule, no pattern field on profile. ABSENT→OD
  approval jumps % unexplained (no diff wording).
- **Measure ERP OD rule before shipping any planner; unknown cohort =
  ERP-printed values only.**

---

## P1 — serious

### Code / branding (Loop 1)
- User-visible VIT residue: Wrapped share card prints **"MITAOE AMARAVATI"**
  (wrong city; `features/wrapped/.../SlidesSummary.kt:314`); Credits
  "Built by Aster0." (`shell/.../UpdatesScreen.kt:284`), no in-app MIT
  credit/licences; default Discord invite is upstream's
  (`remote/access.rs:39`); 15 `"Backup…"` literals; 236 `"…ERP…"` Rust
  string literals outside tests (settings disclaimers, OTP sheet, session
  copy); Instagram/Website/Extension tiles all open the GitHub repo;
  Play link to unpublished listing.
- VIT academic rules hardcoded: attendance `THRESHOLD = 75` "Minimum
  attendance VIT requires" (`erp-analytics/src/records.rs:15-16`) + guide
  claims ERP rounding; grades S=10…F/N=0 (`grades_plan.rs:234-245`) will
  miscompute SPPU/MITAOE; CAT/FAT, ETH/ELA/EPJ (461 lines), FFCS, slots
  A1/L37, lab=2×50min; `erp-mcp/src/tools.rs:1014-1058` instructs an LLM
  with VIT rules. Rooms CB-/AB- ×22, MH- ×17, Vijayawada ×24, bundled VIT
  mess menu `mmate-domain/src/pages/mess_menu/nov_2026.json` (29 KB) +
  test xlsx 53 KB — another college's menu in a public repo.
- Dead campus features live in nav: Outing 1,606 LOC, Biometric 309, Mess,
  ERP(erp) 3,287 (`shell/.../Features.kt:32-33`), launcher shortcut, Mess
  widget, 11 permissions (calendar, DND, biometric, boot, FGS…). They can
  only error/empty for MITAOE.
- Dead tooling: `mise run check` depends on 5 missing dirs
  (packages/edge-kit, backend, mail/proxy, deploy, extension);
  `scripts/release.ts` needs absent CHANGELOG/fastlane/iosApp
  (`build-ios-ipa.sh` expects `MitaoeMate.app`); server crates 15,093 LOC +
  convex-client 5,219 still workspace members; `rust/ARCHITECTURE.md` +
  `rust/BACKUP_API_COMPLETE.md` (935 lines) document Aster0's infra incl.
  Backup AES key/IV sample — scrub before public push. iOS remnants: 40 kt
  files/4,516 LOC `*@ios*`, every module.yaml declares iOS targets.
- Developer mode in release (7 taps, `MoreScreen.kt:223-238`): copy live
  session cookies as JSON (`dev.rs:276-292`), set credentials unchecked,
  share logs, trust user CAs via proxy (`AndroidHttp.kt:59-78`, persisted),
  arbitrary server override. No debuggable gate. `<profileable
  android:shell="true"/>` in release manifest (`AndroidManifest.xml:43`).

### Build / CI (Loop 2)
- Baseline: 3 workflows/6 jobs/21 `uses:` (4 SHA-pinned, 17 tag), 0
  secrets, 28 modules, Rust lock 364 pkgs (233 are 0.x, 15 duplicated
  crates), mise 32 tasks/6 tools, no mise.lock.
- No `--locked` anywhere (except boltffi install): CI re-resolves deps
  in-runner; Kotlin transitive deps float (no lockfile/verification).
- `mise run distribute` always fails: `firebase-distribute.sh:111` expects
  `android:label="MITAOE Mate"` once; manifest has `@string/app_name`.
  Bare `https://` MMATE_SERVER_URL passes bundle guard; `release` ships
  without firebase.xml/server check.
- `check-changed.sh` breaks on erp-proto (`-p erp-proto` not a workspace
  member), runs zero checks for gen-kmp-ffi.py/mise.toml/workflow changes;
  gen-kmp-ffi `--self-test` invoked nowhere.
- Release path unverified: proguard-rules.pro = 3 keeps, no CI release/R8
  build, no mapping archive; licence texts stripped from APK
  (`app/module.yaml:28-39` incl. LGPL2.1). **targetSdk stated nowhere**
  (minSdk 28, compileSdk 37.1 via minorApiLevel); CI never dumps badging,
  only greps zip for 2 .so files.
- Toolchain stack: JDK 26 (non-LTS, window ended ~Sep 2026) + Compose
  1.13.0-rc01 + Kotlin Toolchain 0.13.0 + Rust nightly-2026-11-01 (pinned
  4 places); bun/firebase/kotlin = "latest", dead ruby pin.
- Cache key misses `*.module-template.yaml`; dual Material3 (CMP rc01 +
  androidx 1.5.0); 8/14 Rust crates legacy yet CI-built, proof/backup/
  convex ship in .so by default; ci-annotate streams raw `::` workflow
  commands from PR/dep output; 225 runner-min caps/push; no Android Lint,
  no scheduled canary; debug APK fixed-name/no-SHA/30-day from fork PRs,
  per-runner debug key (no upgrade-install); signing single-password, no
  fingerprint assertion, SKIP_RUST stale-.so risk; no x86_64 ABI (no
  emulator). Size estimate: debug 25–45 MB, release single-ABI 8–14 MB, no
  size budget in CI.
- Already right: read-only PR permissions, persist-credentials:false, no
  pull_request_target/secrets, timeouts all jobs, cargo-deny allowlist,
  wrapper/boltffi checksums, 16 KB page-size flags.

### Data / privacy (Loop 3)
- Cookie jar plaintext base64 on disk (`core/src@android/.../
  ErpCookies.kt:19,229`), session cookies persisted indefinitely,
  Secure/HttpOnly downgraded on WebView merge (`:143-165`), all jar cookies
  seeded into Chromium (`:290-305`). ARCHITECTURE §5 claims sealed — false.
- Scraping politeness: fetch lanes AIMD 2→**40** (`mmate-domain/src/policy/
  queue.rs:269-271`), `try_join_all` fan-out vs docs' "serialised fetches";
  spoofed UAs (desktop Firefox 157 `page-client/.../http.rs:28-29`, Chrome
  135 Mobile `AndroidHttp.kt:48-49`), no honest app UA; no Retry-After/429
  handling; background-sync gate enforced in UI only — `BackgroundSync.
  apply()`/worker check persisted flag, not `available()`, so restored
  settings can schedule sync despite gate. TTLs sane; foreground
  pull-to-refresh/FetchAll bypass them.
- WebView locked to erp host, JS bridge `addJavascriptInterface(...,
  "mitaoemate")` callable by any JS in loaded page (`ErpBrowser.kt:120`),
  no explicit allowFileAccess/mixedContent pinning; downloads attach
  cookies + Referer, land in shared storage, survive sign-out.
- Sign-out retention: logs ("Logs stay" `session.rs:284-296`), docs/
  downloads, device-calendar events, settings.json, client_config, widget
  content, notifications with marks/fee bodies (no lockscreen redaction),
  Credential Manager copy all survive. Account-switch cookie/cache ordering
  untested — other-student data mixing is the classic failure.
- Password always saved (no opt-in toggle despite ARCHITECTURE §5), plus
  offered to Google Password Manager every fresh login
  (`LoginScreen.kt:120`, `SavedPasswords.kt:23-32`) — may sync off-device,
  contradicts "never sent to any server".
- TLS: bundled Sectigo intermediate trusted for **all** hosts
  (`AndroidHttp.kt:91,186-195`), bypasses network_security_config; no
  explicit cleartext-off; Keystore key not auth-bound/no StrongBox; no
  FLAG_SECURE (password/fees screenshot + recents visible).

### Product (Loop 4)
- First run offline/ERP-down = bare login form; demo only in remote-pause
  branch; error copy still ERP; onboarding announces semester "ready" +
  offers Insights/Class Mode/Background Sync before any sync proof; no
  first-sync per-page progress/partial-success model.
- Password-change flow loops into same gate; username switch to another
  student possible with no identity check/cache-wipe prompt.
- Staleness invisible at decision moment: age in footer at list bottom,
  failed refresh = toast, `updatedAt==0` renders empty; widgets zero age
  labelling (3-day-old "next class" presented live).
- Partial sync = mixed-generation cache as one "now": no cross-page
  generation model; dashboard duplicates 6 pages with one fetched_at and
  no precedence rule; popup cache single-file per kind
  (`attendance_history.json`) — course B overwrites course A offline.
- Clock: IST core right, device-local day leaks (TabBar header, attendance
  calendar, inbox grouping); negative age coerced to 0 = wrong clock shows
  "just now"; no server-time sanity check.
- Countdown/timetable VIT day shapes: same-day only, no after-midnight/
  tomorrow, `24:00` rendering, slot parser 24h HH:MM + ASCII hyphen only
  (no AM/PM/en-dash/named slots → countdown silently dead), week assumes
  multiple-of-7 Monday-start (Mon–Sat adapter misaligns), "VIT leaves 10
  minutes between classes" hard-coded, no date normaliser (DD/MM vs MM/DD,
  Devanagari months break sort), fee date validation passes `2026-99-99`.
- Empty states don't say why: legit-empty/not-provisioned/wrong-term/drift/
  failed identical; no last-checked or recovery action; planned ERP
  screens' empties undesigned; type distinctions (0 vs missing, empty fees
  ≠ all paid, CGPA-only) easy to flatten.
- Fees headline sums all years + total rows double-count + refund offsets
  due in `is_cleared`; `next_due_date` = earliest instalment ever incl.
  paid → permanent "overdue" after payment. Wrong "you owe ₹X" with no pay
  button sends students to office with wrong number.
- Notices: attachment URLs persisted against pagespec rule (session hrefs
  expire/leak); identity hash(title+date) collides → new notice pre-read.
- Internal marks totals can double-count subcomponents+total row;
  absent-vs-0 must survive to UI; computed vs ERP-printed unlabelled.

---

## P2 — cohort / legal / hygiene

- **Single-sample bias**: everything calibrated on one friend's account —
  fixtures Sem 5/4, session 2026-27, Theory/Lab only, PRESENT/ABSENT/OD
  only, ISO dates; pagespec menu labels exact strings from one session.
  Other branches/years may see renamed/missing items → per-cohort breakage
  that looks like "works for me". Electronics & Computer (2026, FY-only) =
  exactly the empty-state cohort. Course-code collisions (backlog+regular,
  theory/lab, pattern-change) need type+term+flag joins. **Second recon
  account, different branch/year, before type freeze.**
- Backlog/promotion/graduation/alumni: no product surface; graduate with
  disabled ERP login hits rejection loop with years of cache behind login
  gate. Cached data must never require fresh login; graduation = read-only
  archive + export.
- Legal/store: name/appId trademark silhouette known (D2) but not
  rename-ready beyond string; About lacks not-affiliated + MIT credit;
  licence texts stripped from APK; no privacy policy/Data Safety draft;
  targetSdk unset; 11 permissions need Play declarations, several for
  features MITAOE lacks; MainActivity exported SEND/VIEW spreadsheets/PDFs
  into Docs/MessImport (verify path handling + FileProvider re-share);
  unsourced 75% debar claim already in widget description/strings/
  AssistantFunctions; CAT/FAT vocabulary presented as MITAOE's; MasterSoft
  ToS text not captured; binary currently contradicts posture docs on every
  axis — do not show this build to college/reviewer as representative.
- Licence completeness: root LICENSE + README correct; per-file headers
  3/960 source files (all Convex Apache adaptations), 0 SPDX; Lucide ISC
  uncredited in-app; captcha model + 50 JPGs provenance unstated; font dir
  empty (good). Rename internal naming unchanged: mmate-*/erp-* crates,
  libmmate_ffi.so, `erp_cookies.v1`, kill-switch scopes `erp_login/…` —
  compat trap once a server/config must speak them.
- Hindi/Marathi: strings.xml = 10 strings, no values-hi/mr, no locale
  config/supportsRtl; 328 `Text("…")` literals, ~2,101 capitalised strings
  hardcoded — localisation later = touch every screen, now-or-never
  decision. 225 `maxLines=1`; 21 letterSpacing sites incl. -4sp display
  (breaks Devanagari conjuncts); fixed line-heights clip ascenders. Marathi
  is home language; English-only error/empty copy compounds FY dead-ends.
- Low-end: all 8 theme packs ship/register (14,825 LOC) despite PLAN
  cutting 6 from v1; Liquid Glass records whole screen per draw + blur/
  AGSL, no RAM/GPU/battery/thermal gate (3 GB API-33 phone gets full
  shader); 45 animateItem + shimmer; avatar full-file decode; PDF cache
  fixed 16 MB regardless of RAM; both ABIs in universal APK; no bundled
  font → Devanagari depends on OEM fonts.
- Themes/Wrapped/Assistant bulk (14,825 + 3,735 LOC) VIT-data-shaped;
  AssistantFunctions exports marks/grades JSON to Gemini when opted in —
  Data Safety must declare; widgets/notifications no redaction option.

## P3 — minor

- Demo creds intentional/renamed, but demo pages come from nonexistent
  server `guides:demo`; debuggable demo-recording references absent
  scrubber — recording a real account risks personal data in a bundle.
  Ensure .gitignore + scrub; erp-proto fixtures clean MOCK today.
- Exported MainActivity `open` extra unvalidated (navigation only);
  AssistantFunctions exported with bind permission — verify data exposed.
- `kotlin.bat`, macOS paths in mise.toml, `project.yaml` cites absent
  AGENTS.md; docs counts stale vs tree; DESIGN-AUDIT paths `src/mitaoemate/`.
- Test regnos realistic (`22BCE0001` ×323) — confirm none real; Discord
  invite in code; `settings.xml` legacy prefs is the one backed-up file —
  verify contents; iOS cookie port mirrors plaintext.
- Logging discipline otherwise good; keep "never log query strings" —
  MasterSoft session-encrypted hrefs in logs would be session-equivalent.

## Minimum guardrails before first real ERP wiring

1. Login hard-disabled/demo-only until erp-client; disclaimer = behaviour.
2. Delete remote/otp/gmail/backup/convex/server-row/captcha-model; local-
   only release default; maintenance CI token isolation + erp-proto lock.
3. Auth state machine: captcha/lockout/expired/wrong-format/offline/ERP-
   down distinct copy, non-replay exits, attempt budget.
4. Empty-selector + rollover + drift + partial-sync + OD-maths + clock +
   fees + empty-state-matrix tests (Loop 4 list of 10).
5. TermKey, per-page fetched-at/term stamps, popup cache (term, course).
6. Seal cookie jar, serial fetch lanes, honest UA, Retry-After, sync gate
   in apply()/worker.
7. Developer-mode debuggable-gate, sign-out retention wipe, password-save
   opt-in + Credential Manager disclosure.
8. Fix AMARAVATI/Aster0/Discord/ERP strings; cut Outing/Biometric/Mess/
   erp-webview from nav; source MITAOE academic rules or remove verdicts.
9. CI: --locked, SHA-pin actions, release/R8 job, targetSdk pin, badging
   dump, licence texts in APK, size budget.
10. About/licences/privacy/Data Safety before any Play step; second recon
    account before type freeze.
