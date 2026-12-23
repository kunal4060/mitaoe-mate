# PLAN-REVIEW — red-team critique of docs/PLAN.md

> **⚠️ Snapshot review — superseded in part (banner added 21 Dec 2026,
> shard-85 recheck).** This review grades PLAN.md as it stood before the
> same-day revisions and the ERP recon: its header ("ERP recon still
> pending"), Loop-2 counts (719-line PLAN, 14+1 crates, 2 workflows,
> 35–60 d) and "Remaining blockers" (README promises, residual URLs,
> no green CI) describe that earlier tree, not the current one. Current
> state of record: README.md Status + docs/COORDINATION.md "Current
> state" / "Open decisions"; PLAN.md now prices v1 at 40–67 d with
> gates D1/D2/D3. Treat every finding below as historical until
> re-verified against the current tree; do not act on a blocker here
> without that check. Findings not listed as superseded are not thereby
> declared fixed.
>
> **Attribution correction (23 Dec 2026):** upstream is **Vitap Mate** by
> itsAster0 (`itsAster0/vitap-mate`); every `itsAster0/mitaoe-mate`,
> "MITAOE Mate by itsAster0" and `mitaoemate.aster0.dev` string below is
> rename-corrupted evidence quoted from the tree at review time, preserved
> as dated history — not a current credit. Owner Kunal is a **VIT-AP**
> student, not MITAOE. D1 and targetSdk, pending below, are since settled
> (leave-as-is / pinned 37, 23 Dec 2026).

Reviewer role: critic only. Evidence checked against the tree at
`~/workspace/mitaoe-mate/` on 21 Dec 2026 (1,138 files on disk; no local git
repo, no Android SDK/cargo on this VM, ERP recon still pending, no login
attempted). Severity: **blocker** = plan fails or harms someone if not fixed
before the phase that depends on it; **major** = materially wrong assumption,
cost, or risk; **minor** = stale fact / cheap fix that will bite later.

Headline verdict: the copy-first instinct is defensible, but PLAN.md is
written as if the two hardest unknowns — MasterSoft's actual login/data
shape and whether this 225k-LOC renamed tree compiles at all — were already
retired. They are not. Several "verified" facts in §0/§8 are already false
against the tree, the effort maths does not add up internally, and the plan
quietly assumes away captcha, lockout, Play policy, and who maintains this
when the ERP changes mid-semester.

---

## 1. ERP data shape unverified

### F1 — blocker — The plan locks types, screens and effort to an ERP shape nobody has seen
- **Assumption:** PLAN §4a/§5 treat 10 ERP pages (attendance, timetable,
  marks, results, fees, notices, exam schedule, admit card, profile,
  calendar) as existing, per-student, and parseable; `rust/erp-proto`
  already encodes them as typed structs with mock fixtures.
- **Evidence:** PLAN §5 itself: "Exact URLs, form fields, session lifetime…
  are recon outputs, not assumptions" — yet §4 assigns phases/effort and
  ERP-DATA-LAYER.md already fixes cache files, TTLs and field lists.
  MasterSoft-family portals frequently do **not** expose a per-student
  timetable (division/batch PDF or notice instead), may show fees only as a
  challan/payment redirect, and notices may live on the college website,
  not in the ERP. None of that is knowable pre-recon.
- **Fix/decision:** PLAN must carry an explicit "if page X doesn't exist /
  is PDF-only / is division-level" branch per E-row, with the feature cut
  or degraded, *before* mock screens are built against the invented type.
  Recon is on the critical path for scope, not just for parsers.

### F2 — blocker — IA 30 + MSE 20 + ESE 50, 75% rule, grade scale are asserted, not sourced
- **Assumption:** PLAN §2 ("75% rule is MITAOE's too"), §4 E2/E4/E5 bake in
  IA 30/MSE 20/ESE 50, a 75% detention line, SGPA/CGPA planner maths.
- **Evidence:** No source is cited anywhere in PLAN.md for any of these.
  SCREENS.md lists all three as open recon questions ("*Marks: IA 30
  sub-split…", "*Results: grade scale/points, SGPA/CGPA formula",
  detention/condonation rules). ERP-DATA-LAYER.md is more honest
  (threshold is "a parameter (75 assumed)"), but PLAN presents them as
  facts and the copied analytics hard-codes VIT's line
  (`rust/erp-analytics/src/records.rs:15` "Minimum attendance VIT
  requires… the one owner of the 75% line").
- **Fix/decision:** Cite the MITAOE academic rulebook/curriculum doc for
  each number or mark it UNVERIFIED in PLAN with the screen behaviour if
  wrong (lab/project schemes, scaled vs raw IA, condonation, backlog/ATKT
  display, grade-point table per regulation year). A wrong 75% calculator
  is worse than no calculator — see F24.

### F3 — major — Attendance grain decides whether half of E2 exists; plan budgets as if it does
- **Assumption:** E2 (3–5 d) includes class history/calendar and
  skip-day planner; §5 Q5 admits grain is unknown.
- **Evidence:** If MasterSoft posts subject totals only (common), then
  `ClassCalendar` (214 LOC), `ClassHistory`, skip-planner and
  per-lecture inbox diffs have no data; if it posts per-lecture rows,
  theory/practical/lab splits and OD/leave/condonation statuses multiply
  parser and calculator cases. Either way E2's effort and the
  "adapt whole module" claim are unpriced branches.
- **Fix/decision:** Split E2 into totals-only (MVP) vs per-lecture
  (post-recon upgrade) with separate effort; do not build calendar UI
  against mock history that may never exist.

### F4 — major — PRN vs roll vs email identity is unresolved but threaded everywhere
- **Assumption:** PLAN §6 "PRN instead of reg-no" as a string swap.
- **Evidence:** SCREENS.md: "*Identifier: PRN, roll number, or both?"
  Login identifier, profile key, admit-card field, cache keying,
  multi-semester identity and support ("which ID do I type?") all depend
  on it. Upstream identity is deeply reg-no-shaped (account, proof,
  handover, consent machinery still in tree).
- **Fix/decision:** Recon must answer identifier(s) first; PLAN should
  forbid renaming reg-no→PRN in code/strings until then, and specify
  validation/format help on the login screen.

### F5 — major — API-vs-HTML is treated as a parser detail; it changes the whole risk profile
- **Assumption:** ERP-DATA-LAYER's decision tree: JSON XHR or HTML, same
  PageSpec either way.
- **Evidence:** Undocumented JSON endpoints behind a portal often need
  per-request tokens/signing, change without notice, and using them is a
  different ToS/automated-access posture than fetching the pages a browser
  fetches (F22). HTML print/PDF views (PLAN §5 Q4) add a PDF-parsing
  dependency the Rust core does not currently have.
- **Fix/decision:** PLAN needs a stated preference order with rationale
  (rendered HTML > print view > XHR JSON > PDF), and a budget line if PDF
  parsing enters `erp-proto`.

## 2. Captcha, session, lockout

### F6 — blocker — Captcha is planned as a footnote; a text captcha is already visible on the login page
- **Assumption:** PLAN §5 Q1 default: no OTP machinery, captcha an open
  question; E1 login 2–4 d "depends on CAPTCHA/OTP presence"; §1
  principles assume silent re-login, background sync, widgets, change
  notifications.
- **Evidence:** A MasterSoft text captcha has been seen on the MITAOE ERP
  login page (hub brief). ERP-DATA-LAYER.md's own default is
  "show captcha to student", automated solving "not planned", and
  upstream's solver (`rust/page-proto/src/captcha.rs`, 767 LOC +
  `assets/captcha_model.bin` + 40 sample JPEGs) is trained on ERP's
  captcha and will not transfer. If every login needs a human-solved
  captcha, then: sealed-password auto-relogin is dead, background sync
  (E12) and widget freshness degrade to "whenever the student last
  opened the app and solved a captcha", and the change inbox goes stale
  exactly when marks/fees post.
- **Fix/decision:** PLAN must be rewritten around captcha-present as the
  base case: session longevity becomes *the* product question (F7),
  UX for captcha entry + expiry nudges is a Phase-2 deliverable, and
  E11/E12 promises are downgraded until session lifetime is measured.
  Explicitly rule automated solving in or out with reasoning (ToS,
  Play policy, ethics) — currently only ERP-DATA-LAYER says "not
  planned"; PLAN is silent.

### F7 — major — Session expiry/refresh and single-session invalidation are unmodelled
- **Assumption:** "keeps the session cookie jar", "serialised re-login"
  (PLAN §1.5) as upstream.
- **Evidence:** Unknown: cookie lifetime (minutes? days?), idle vs
  absolute expiry, IP/device binding, whether the student's own browser
  login invalidates the app session or vice-versa (single-session
  portals are common in this ERP family — the app could log the student
  out of the portal during fee payment/admit-card download, or be
  kicked daily). PLAN §5 Q2 asks, but Phases 2–4 spend effort as if the
  answer were "long-lived, multi-session".
- **Fix/decision:** Recon checklist must measure: lifetime, idle timeout,
  concurrent-session behaviour, expiry signal shape. PLAN needs the
  degraded-mode design for "session dies in 30 min + captcha" before
  Phase 2, not after.

### F8 — blocker — Automated re-login with a sealed password + unknown lockout policy can lock students out of their ERP
- **Assumption:** PLAN §1.4/§3a: password sealed on-device, app re-logins
  as needed; "gentle on the ERP" = cache-first.
- **Evidence:** No lockout/backoff spec exists in PLAN. ERP-DATA-LAYER
  says re-login once, retry once — but that is per sync; WorkManager
  periodic sync + pull-to-refresh + widget refresh across days, against
  a changed/expired password or a captcha the app can't solve, becomes
  repeated failed logins on the student's real account. MasterSoft
  lockout thresholds (attempts, duration, admin-unlock-only?) are
  unknown, and a lockout during exams/fees is a student-harming failure
  attributable to this app.
- **Fix/decision:** Hard rules in PLAN, implemented before any real
  login: never retry after `InvalidCredentials`/captcha failure without
  user action; exponential backoff + circuit breaker on auth failure;
  detect password-change and stop; recon must establish lockout policy
  (ask the student/college, don't probe it by failing logins).

## 3. Build risks

### F9 — blocker — Nothing has compiled yet, and PLAN §8 describes a build that doesn't exist
- **Assumption:** §8: one workflow, `libmmate_ffi.so`, "cargo test/clippy
  on the 6 kept crates", CI green as Phase-1 exit.
- **Evidence:** Tree reality: **two** workflows
  (`.github/workflows/android-build.yml`, `rust-check.yml`); the library
  is still `libmmate_ffi.so` (mise.toml, boltffi.toml, CI.md); the Rust
  workspace still has **14 members** including all server crates
  (`rust/Cargo.toml` members list); `erp-proto` is a 15th standalone
  crate. CI.md itself ranks first-run failure risks (compileSdk 37.1
  platform absent on runner, `signing: enabled` with no keystore,
  FFI rename fallout, cold-cache timeout) — i.e. the scaffold may not
  build at all today, and PLAN's Phase 1 (4–7 d strip+rename+green CI)
  starts by piling changes onto an unproven base.
- **Fix/decision:** Insert Phase 0.5: one green CI run of the tree
  *as-is*, recorded, before any strip/rename (RUST-CORE.md §5 Phase 0
  already says this; PLAN omits it). Correct §8 to match the actual
  workflows/crate count/library name.

### F10 — major — Bleeding-edge toolchain stack with no Gradle fallback and no local compile loop
- **Assumption:** Kotlin Toolchain 0.13.0 (no Gradle), Java 26, Compose
  1.13.0-rc01, compileSdk 37.1 (`app/module.yaml`: "Compose 1.13 needs
  Android 37.1"), Rust nightly-2026-11-01 + `-Zbuild-std`, BoltFFI
  0.32.1 — carried over because upstream uses them.
- **Evidence:** Every layer is pre-1.0/RC/nightly/future-dated. Upstream
  presumably has the maintainer bandwidth to ride it; here the developer
  has **no local Android SDK or cargo** (PLAN §0) — every typo is a CI
  round-trip, no debugger, no emulator, no layout preview. PLAN §9
  claims ranges "assume CI turnaround" but then prices screen work at
  upstream-fluent speed. Kotlin Toolchain also means: thin IDE support,
  few answers online, dependency/plugin gaps (no standard Gradle plugin
  ecosystem), and a forced upgrade treadmill when 0.13 ages out.
- **Fix/decision:** PLAN must state the toolchain bet explicitly with an
  exit cost (Gradle migration estimate) and a local-build story
  (whose machine? the friend's? a borrowed laptop?) — or accept and
  re-price all phases for CI-only iteration. Pin/float policy for
  `ubuntu-latest`, action tags, detekt jar (no checksum, per CI.md
  at review time — superseded: CI now SHA-256-verifies the jar against
  a self-recorded pin, docs/CI.md) belongs in PLAN §8.

### F11 — major — BoltFFI rename is a 380-type regeneration event, not a rename
- **Assumption:** PLAN §2: `mmate-ffi` → `mmate-ffi`, "copy shape",
  exports 174 → ~60–80.
- **Evidence:** RUST-CORE.md §3/§6: 41 export attributes, **380
  `boltffi::data` types**, generated `MmateFfi*.kt` gitignored and
  post-processed by `scripts/gen-kmp-ffi.py` with exact-string
  expectations, detekt excludes `**/MmateFfi*.kt`, mise/CI/scripts grep
  `libmmate_ffi.so` by name. Any mismatch breaks at codegen or Kotlin
  compile — the least locally-verifiable step (CI.md risk 3), on a VM
  that cannot run it.
- **Fix/decision:** Keep `mmate_ffi` name until the shell can absorb
  regenerated bindings in one push (RUST-CORE Phase 5); PLAN §1's
  diagram should not show `mmate-ffi` as current state. Budget the
  rename as its own phase with a bindings-diff check, not inside
  Phase 1's 4–7 d.

### F12 — major — Package rename fallout is understated by ~4× and already corrupted the credit links
- **Assumption:** PLAN §0: "14 `.kt` files still mention
  `mitaoemate`/`MITAOE Mate`/`ERP`"; rename done.
- **Evidence:** Counted today: **54 `.kt` files** mention
  mitaoe/erp (case-insensitive), **398 files** tree-wide. Worse, the
  find/replace already damaged attribution: `README.md:24,43` credit
  "[MITAOE Mate](https://github.com/itsAster0/mitaoe-mate)" — a
  non-existent repo — and claim "the way MITAOE Mate brings ERP data
  in"; `design/.../ContactLinks.kt:39` and
  `shell/.../UpdatesScreen.kt:49,292,297` point users at
  `itsAster0/mitaoe-mate`. `mise.toml` still carries upstream tasks
  referencing deleted `backend/`, `mail/`, `proxy/`, `deploy/`,
  `extension/`, iOS builds, Firebase distribution to
  `mitaoemate.aster0.dev`, and `MMATE_SERVER_URL` bundle gating.
  `project.yaml`'s header cites an `AGENTS.md` that doesn't exist here.
- **Fix/decision:** PLAN needs a rename-audit task with a grep-based
  definition of done (user-visible strings, URLs, log tags, deep links,
  shortcuts, widget labels — e.g. the mess widget receiver still in
  `AndroidManifest.xml`), and README/credit links fixed immediately
  (see F17). "505 `.kt` files renamed" is not evidence the rename is
  correct.

### F13 — minor — detekt is configured against dead code and has never run on this tree
- **Evidence:** CI lints `core/src@ios`/`design/src@ios` (iOS dropped);
  `mise run detekt` still inputs deleted `iosApp/src` (COORDINATION.md
  request; CI.md risk 6). PLAN §8 lists detekt as a lint job without
  noting it has never passed here.
- **Fix/decision:** Fix the mise task, drop `@ios` inputs or justify
  them, and treat first detekt run as a Phase-0.5 gate.

### F14 — minor — Cold-cache CI time/cost is unbudgeted
- **Evidence:** CI.md risk 4: `boltffi_cli` compiled from source
  (uncached — rust-cache runs after it), two full-LTO `-Zbuild-std`
  ABI builds, 28-module Compose build; 90-min job cap. PLAN §8/§9
  never mention CI minutes, cache invalidation on every Rust change,
  or that "small frequent pushes" (§10.7) × ~hour-long cold builds is
  the actual iteration loop.
- **Fix/decision:** Measure run #1 duration; consider arm64-only debug
  CI (drop armeabi-v7a until release), caching boltffi_cli, and state
  the expected push→APK latency in PLAN so phase estimates are honest.

## 4. Font, branding, licence

### F15 — major — System-font fallback is a design-fidelity hit PLAN waves away
- **Assumption:** PLAN §7: "Until the swap lands, system font fallback
  is fine."
- **Evidence:** The design's typography (DESIGN-AUDIT §2.3: Inter-style
  tracking curve, weights 400–800, tabular numbers, tight line heights)
  was tuned against Google Sans Flex. `rememberFont(0)` →
  `FontFamily.Default` (`ThemeAndroid.kt:50`, `appFontRes` defaults 0
  in `shell/.../HostAppActions.kt:46`) means Roboto on Pixels and
  OEM fonts (Samsung/Xiaomi defaults) elsewhere — different metrics,
  synthetic/absent 800 weight, non-tabular digits in attendance % and
  fee amounts, label truncation in the floating pill nav and 62dp
  cookie badge. Screenshot-diff vs upstream (§6) will fail everywhere
  for font reasons alone, masking real regressions. The stale comment
  in `ThemeAndroid.kt:42-46` still describes Google Sans Flex as the
  loaded font.
- **Fix/decision:** Land the Inter (OFL) or Roboto Flex (Apache-2.0)
  swap in Phase 1, not "later": font file + licence text in repo +
  in-app credit + metrics pass at large font scale on a real device.
  Until then, do not claim "same design" in README/PLAN.

### F16 — major — "MITAOE" name + unofficial disclaimer does not settle trademark/Play impersonation risk
- **Assumption:** PLAN §7/§10.6: name + disclaimer everywhere, own icon,
  no crest — sufficient.
- **Evidence:** The app name, `applicationId: com.mitaoe.mate`, and
  (planned) Play listing all present the college's name as the product
  identity, and the app asks for the college ERP password — the exact
  silhouette of a phishing/impersonation app to a Play reviewer, to
  Play Protect, and to the college. BRANDING.md admits the icon is a
  placeholder, store assets don't exist, and renaming after users
  install is painful (applicationId lock-in). PLAN has no fallback if
  MITAOE/MasterSoft objects or Play rejects: no alternate name, no
  sideload/closed-track distribution plan, no decision date before
  wide release.
- **Fix/decision:** Decide name + distribution channel before Phase 5
  work, with a rename-ready alternative; get the disclaimer into the
  login screen itself (not just About/README); plan for Play review
  questions about credential collection (F23).

### F17 — major — MIT credit obligations are currently breached in the shipped text, and the APK strips licence files
- **Assumption:** PLAN §7: dual-copyright LICENSE + in-app/README credit
  = compliant.
- **Evidence:** LICENSE itself is fine. But README's credit links point
  to a non-existent `itsAster0/mitaoe-mate` and misname the upstream
  project (F12) — the attribution a reader actually sees is wrong.
  In-app About credit is asserted, not verified. `app/module.yaml`
  resourcePackaging **excludes `META-INF/**/LICENSE.txt`, `AL2.0`,
  `LGPL2.1`** from the APK, so bundled dependency licence texts are
  stripped from the distributed binary; Lucide (ISC) attribution,
  font licence (once swapped), and other OSS notices need an in-app
  licences screen that PLAN mentions once and never schedules. Copied
  non-code assets also carry obligations/questions: ERP captcha
  samples/model, Sectigo CA pem, mess-menu JSON in `mmate-domain`
  (RUST-CORE §2) — all still in tree.
- **Fix/decision:** Fix README credit now; add a licences-screen task
  with an inventory (code, icons, fonts, assets); delete upstream
  data assets with their features; verify About-screen credit in the
  built APK, not in prose.

### F18 — minor — Branding placeholder debt is coupled and easy to break silently
- **Evidence:** BRANDING.md: 5 icon colour variants hard-coded in three
  places (`icon_colors.xml`, `AppIcon.kt`, splash styles) with
  splash-exit colour matching; `SplashExit.kt` constants still model
  the old mascot head; "Outing" shortcut + mess widget still shipped
  in manifest/res. PLAN §7 budgets none of this.
- **Fix/decision:** Either cut icon variants to one for v1 or schedule
  the coupled change + on-device test; remove outing/mess surfaces
  with their features in Phase 1.

## 5. Scope: replication vs MVP

### F19 — major — This is a 225k-LOC replication wearing an MVP plan; the cut list is too timid
- **Assumption:** PLAN §2 keeps design (9,415) + 6 theme packs (14,906)
  + settings/Theme Studio (3,048) + developer module (2,282) + widgets
  + inbox + 12 adapted features, defers wrapped/coursepage, drops
  account/erp/outing/biometric.
- **Evidence:** Tree today: **225,345 LOC** of `.kt`+`.rs` alone,
  28 modules in `project.yaml` — including account, outing, biometric,
  erp, wrapped, all still compiling into every CI build. Themes +
  Theme Studio + developer tools ≈ 20k LOC of pure surface area that
  must survive every rename, detekt run, and upstream-divergence
  decision, for an app whose core value is "attendance % + timetable
  + fees, offline". PLAN never asks what v1 looks like with 1 theme,
  no Theme Studio, no developer module, no widgets, no inbox.
- **Fix/decision:** Define a true MVP cut (suggestion: timetable,
  attendance, marks/results, fees, profile, 1–2 themes, no widgets/
  inbox/developer/Theme Studio) and move the rest to explicit
  post-v1 with re-entry criteria. Every kept module needs a named
  reason tied to a MITAOE student need, not "upstream has it".

### F20 — major — PLAN and RUST-CORE/COORDINATION disagree on the server crates; PLAN presents a decision that wasn't made
- **Assumption:** PLAN §2: drop all 8 server/backend crates
  (convex-client, mmate-shared, backup-proto, mmate-server,
  erp-engine, erp-mcp, page-proof, erp-verifier), 25,233 LOC.
- **Evidence:** RUST-CORE.md §4: keep convex-client + mmate-shared
  deferred, drop 6; COORDINATION.md decisions log: "server crates
  frozen until Phase 1 deletion decision with Kunal". Meanwhile all
  14 crates are workspace members, so CI compiles/tests server code
  (tokio/reqwest/axum surface, `cargo deny` advisories) on every push,
  and `mmate-core` still depends on convex-client/backup-proto/
  page-proof (default `proof` feature) — the phone build graph
  includes backend code PLAN says is dropped.
- **Fix/decision:** One decision, recorded in COORDINATION + PLAN,
  before Phase 1: phone-only forever (delete, leaf-inward per
  RUST-CORE Phase 1) or backend-later (freeze + exclude from CI).
  "Frozen but compiled and depended-on" is the worst of both.

### F21 — major — Maintenance bus-factor is one non-MITAOE student plus one friend; plan has no owner model
- **Assumption:** PLAN §9: "One developer, part-time" ships and,
  implicitly, maintains.
- **Evidence (corrected 23 Dec 2026):** The developer (Kunal) is at VIT-AP, not MITAOE; the MITAOE user/tester is a
  friend. ERP drift (MasterSoft updates, semester rollover, fee-head
  changes) will break parsers at the worst times (results/fees weeks)
  and needs someone with a live MITAOE login + device to capture new
  fixtures — that dependency is never named. Upstream MITAOE Mate will
  keep moving; copy-first means every upstream fix is a manual port
  across a renamed, pruned tree (no merge path). Support load
  (login failures, "app shows wrong attendance") has no owner, channel,
  or SLA in PLAN.
- **Fix/decision:** PLAN needs an ownership section: who captures
  fixtures, who triages, upstream-sync policy (cherry-pick? freeze?
  re-copy?), and a kill/pause criterion if the friend graduates or
  loses interest. Invite-only growth (F23) vs public support load
  must be chosen deliberately.

## 6. Security / privacy

### F22 — major — ERP ToS / automated-access posture is asserted ("gentle, own data") but never examined
- **Assumption:** PLAN §10.2: own login, own data, on-device, no
  write-back "is the defence".
- **Evidence:** No one has read MasterSoft/MITAOE terms for automated
  access, credential sharing with third-party software, or scraping;
  recon (PLAN §5) doesn't include reading them. Background sync with a
  stored password is materially different from a human using the
  portal, whatever the request rate. If the college objects, the
  defence is a README paragraph.
- **Fix/decision:** Add ToS/college-policy review to recon outputs;
  write the posture down (read-only, human-rate, user-initiated first
  login, captcha solved by student) and the response plan if asked
  to stop. Do not market around the college.

### F23 — major — Credential collection + invite/consent machinery: Play policy and user-trust gap
- **Assumption:** PLAN §4c/§9 Phase 5: signed release, closed testing,
  Play listing prep (inside Phase 4's 6–10 d).
- **Evidence:** An unofficial app that collects another service's
  password faces Play impersonation/deceptive-behaviour review,
  Data Safety declarations, and user suspicion — none budgeted.
  New personal developer accounts also face closed-testing
  requirements (tester count + duration) before production access.
  Meanwhile the tree still ships upstream's invite gate
  (`features/login/.../InviteGateScreen.kt`, 308 LOC) and consent/
  handover machinery (`core/.../Consent.kt`, account feature) whose
  purpose was server sharing — PLAN drops the server but never says
  what happens to the gate: first MITAOE users may hit an invite wall
  for a backend that doesn't exist, or consent copy describing data
  flows that no longer happen (a privacy-policy lie by inertia).
  Broad permissions also remain (`AndroidManifest.xml`: calendar
  read/write, DND access, foreground service, promoted
  notifications, boot receiver) plus Firebase Messaging + Play
  in-app-update dependencies (`app/module.yaml`) that PLAN §2 says
  to drop — each is a Play declaration and a data-safety line.
- **Fix/decision:** Phase-1 task: strip invite/consent/account/
  Firebase/Play-update and unused permissions, or justify each in
  PLAN. Add a Play-policy workstream (listing, Data Safety, privacy
  policy URL, closed-test timeline, credential-collection rationale)
  with its own effort, plus a sideload fallback (F16).

### F24 — major — Wrong-number risk: parse drift can show false attendance/fees/marks with no safety UX
- **Assumption:** PLAN §1.2/§3: cache-first + diff inbox; correctness
  follows from fixture tests.
- **Evidence:** The empty-parse guard and layout-drift warning exist
  in ERP-DATA-LAYER.md but not in PLAN; PLAN has no "verify in
  portal" affordance, no staleness prominence requirement, no
  disclaimer that ERP is source of truth, and no plan for the
  semester-rollover/semester-selector edge (showing last sem's
  attendance as current). Fixtures prove parsers match *captured*
  pages; MasterSoft can change layout, rounding (ERP-printed % vs
  computed), or fee heads at any time.
- **Fix/decision:** Promote drift guard + freshness stamp +
  "open ERP" escape hatch to PLAN principles; prefer ERP-printed
  values (ERP-DATA-LAYER already says this — PLAN doesn't); define
  behaviour on semester change and on `is_empty` after non-empty.

### F25 — blocker — Fixture capture/scrubbing can leak a real student's data into a public repo, permanently
- **Assumption:** PLAN §5 Q3: saved HTML fixtures, "personal data
  scrubbed before commit".
- **Evidence:** Real ERP pages embed name, PRN, photo URL, marks,
  fee receipts, hidden form tokens, possibly class/mentor lists with
  *other* students' names/IDs. Manual scrubbing of HTML is
  error-prone; git history is forever and the repo is public
  (kunal4060/mitaoe-mate). PLAN names no scrubbing checklist, no
  reviewer, no synthetic-rebuild preference, and no rule for
  other-students' data (notices targeted at a division, mentor
  pages). RUST-CORE §7 warns ("a fixture is forever") — PLAN §5
  does not carry the warning into a procedure.
- **Fix/decision:** Written fixture protocol in PLAN: capture →
  structural rebuild with invented values (preferred) or scripted
  redaction + second-person grep for name/PRN/photo/token patterns
  before commit; never commit another student's data; if a leak
  happens, history-rewrite + credential-rotation playbook.

### F26 — major — Credential sealing is described; its limits and the developer-inspector surface are not
- **Assumption:** PLAN §1.4: Keystore-sealed password, never leaves
  phone = safe.
- **Evidence:** Sealing protects at rest; the app must still decrypt
  and replay the password for auto-login (F8), so an unlocked/rooted
  device or a compromised build exposes the ERP credential — users
  should be told, and biometric gating for credential use is
  mentioned in ERP-DATA-LAYER, not PLAN. Backup rules
  (`app/res/xml/data_extraction_rules.xml`) still comment about "the
  ERP session… Gmail tokens… forwarding address" — were the rules
  re-audited for what MITAOE Mate actually stores (cookie jar, cache
  JSON with marks/fees)? The kept developer module (7-tap gate,
  inspector/flow/sync history, PLAN §2) plus JSON-lines logs
  (`mise run logs-pull`) are a data-exfiltration surface on a shared/
  borrowed phone; PLAN keeps them for bring-up without a removal
  date. Demo mode in the shipped app (§3c) risks fake-data confusion
  and Play-review misreading.
- **Fix/decision:** Threat-model paragraph in PLAN (rooted/unlocked,
  backup/transfer, logs, developer module removal before release,
  demo mode labelling); re-audit backup/network-security XML against
  actual storage; decide biometric gate for re-login.

## 7. Effort realism

### F27 — major — Effort maths is internally inconsistent and optimistic at every seam
- **Evidence:** PLAN §9 total "19–32 focused part-time days" (Phases
  1–4), but its own phase ranges sum to **22–38 d** (4–7 + 6–11 +
  6–10 + 6–10). §4's per-feature rows sum to **E: 19–35 d, P: 9–16 d**
  (28–51 d) before Phase 1 strip/rename, CI bring-up, font swap,
  branding, Play prep — with no reconciliation between the two
  tables. Phase 1 (drop 5 features + 8 crates, prune 57,809-LOC
  `mmate-core`, rename crates, strings/branding/icon, font, green CI)
  at 4–7 d for a developer who cannot compile locally is the single
  most optimistic line in the document; PLAN §10.3 admits prune size
  is "the long pole" and then prices it inside that range anyway.
  Recon itself (scheduling the friend, secure-card session, capture,
  scrub, goldens for 8–10 pages) has no effort line at all, nor do
  fixture scrubbing (F25), device testing, or closed-test duration
  (F23).
- **Fix/decision:** Rebuild estimates bottom-up from §4 rows + Phase 1
  + recon + release, show the sum, and state calendar time at a
  realistic part-time rate. If the total is 6–10 weeks part-time,
  say so; the current 19–32 d invites a commitment the plan can't
  keep.

### F28 — major — Public-web features and the PYQ index rest on unverified sources; "~5,795 papers" is unsourced
- **Assumption:** PLAN §4b P1–P7: exam PDFs, academic calendar, fee
  tables, curriculum, support directory, clubs, and a ~5,795-paper
  PYQ archive exist publicly, are linkable, and stay put.
- **Evidence:** The 5,795 figure appears only in PLAN (3×), with no
  source, URL, or licence; ERP-DATA-LAYER confirms no PYQ type/page
  exists and "ERP likely does not host PYQs". Index hosting is
  hand-waved ("versioned JSON fetched cache-first" — hosted where,
  updated by whom each semester, what if links rot or the archive
  objects to indexing?). P1–P6 sources are likewise unvisited;
  college websites reorganise PDFs routinely, and stale fee/exam
  data is a correctness hazard (F24). P7 at 3–5 d prices none of
  provenance, hosting, or update ownership.
- **Fix/decision:** Verify each public source (URL, stability, terms)
  before it enters the feature table; give PYQ a provenance + hosting
  + update-owner decision or cut it from v1. Remove or source the
  5,795 number.

### F29 — major — Mock-first can manufacture rework: screens/inbox/widgets built on invented types
- **Assumption:** PLAN §3c/§9 Phase 2: build everything on `MockErp`,
  swap parsers in per fixture.
- **Evidence:** The mock types already encode the unverified shape
  (F1/F2); screens, diff kinds, widget queries and calculator maths
  built against them will need rework proportional to how wrong the
  shape is (totals-only attendance, PDF-only admit card, no notices
  page…). SCREENS.md sequencing even builds fees/notices/pyqs
  mock-first. Mock data that "must satisfy the 75% and IA+MSE+ESE
  maths exactly" (SCREENS.md) tests the mock, not the ERP.
- **Fix/decision:** Cap mock-first work at shell/design proof
  (nav, themes, one screen) until recon; sequence real screens
  after their fixture lands. State the rework allowance explicitly
  if mock-first proceeds anyway.

## 8. Plan vs repo reality (stale/wrong facts)

### F30 — minor — §0/§8 fact table is already stale in at least six places
- **Evidence:** "one workflow" → two (F9). "14 `.kt` files mention
  mitaoe/ERP" → 54 (F12). "1,099 files" → 1,138 on disk (docs +
  erp-proto landed; PLAN doesn't date-stamp its count against them).
  `app` is 59 files in §0 but "61 / 3,186" in §2. §8's
  `libmmate_ffi.so` / "6 kept crates" describe the future as present
  (F9/F11). §6 "7 presets… + BuiltInExtras" vs COORDINATION's
  "6 themes" vs SCREENS' "8 registered theme packs" — three docs,
  three counts (Expressive + 6 packs + BuiltInExtras = 8 registered;
  PLAN should say which number it means). README still claims
  "attendance rings" and "today-first home", which PLAN §0 itself
  corrects — the public-facing doc contradicts the plan.
- **Fix/decision:** Date-stamp and regenerate §0 counts mechanically;
  fix README's corrected claims; align theme-count language across
  docs.

### F31 — minor — Release engineering gaps: targetSdk, versionCode, signing custody, update channel
- **Evidence:** `app/module.yaml` sets compileSdk 37.1/minSdk 28 but
  no targetSdk is stated anywhere in PLAN (Play enforces a recent
  target API; Kotlin Toolchain default is unstated). versionCode 1
  with no bump discipline; release signing secrets/custody and
  keystore backup unaddressed; if distribution is sideload/closed
  track (F16/F23), the in-app update path (Play update dep slated
  for removal) needs a replacement or users strand on broken
  parsers. armeabi-v7a support doubles native build cost (F14) for
  an unquantified user share.
- **Fix/decision:** Add a release checklist to PLAN §9 Phase 5:
  targetSdk, versioning, keystore custody/backup, update channel,
  ABI decision with numbers.

---

## Top 5 mistakes, ranked

1. **Planning around a captcha-free, long-session ERP that likely
   doesn't exist** (F6+F7+F8). A visible text captcha + unknown
   session lifetime + sealed-password auto-relogin is the product's
   central risk — including locking students out — and PLAN treats
   it as a recon footnote while promising background sync, widgets
   and change notifications.
2. **Locking scope, types and effort to unverified ERP shape and
   unsourced academic rules** (F1+F2+F3). Ten pages, IA/MSE/ESE,
   75%, grade scale — asserted in tables, admitted unknown in prose.
   Mock-first then builds screens on the guesses (F29).
3. **Starting Phase 1 on an uncompiled tree and misdescribing the
   build** (F9+F11+F12). No green CI baseline, §8 describes
   `mmate-ffi`/6 crates/one workflow that don't exist, rename
   fallout is 4× the stated count and already corrupted the MIT
   credit links (F17).
4. **Replicating 225k LOC instead of cutting an MVP, with no owner
   model** (F19+F20+F21). Themes/Theme Studio/developer/widgets/
   inbox + frozen-but-compiled server crates, maintained part-time
   by a student at another college, dependent on one friend's login
   and device for every ERP change.
5. **Effort and distribution fantasy** (F27+F16+F23). Internal sums
   disagree (19–32 vs 22–38 vs 28–51 d), recon/scrubbing/device
   testing/Play closed-testing are unpriced, and an unofficial app
   collecting ERP passwords under the college's name has no
   Play-policy or rename fallback plan.

## Checklist the plan agent must address in revision

- [ ] Phase 0.5: green CI on the tree as-is, recorded, before strip/rename (F9)
- [ ] Correct §0/§8 facts mechanically: workflows, file/LOC counts, 54-file rename residue, `libmmate_ffi.so`, 14+1 crates, theme count; fix README rings/home/credit links (F12, F17, F30)
- [ ] Captcha-present base case: login UX, session-lifetime measurement in recon, downgraded E11/E12 promises, automated-solving ruled in/out with reasoning (F6, F7)
- [ ] Auth safety rules: no retry on invalid-credentials/captcha without user, backoff/circuit breaker, password-change detection, lockout policy established without probing (F8)
- [ ] Per-E-row "page doesn't exist / PDF-only / division-level" branches; totals-only vs per-lecture attendance split (F1, F3)
- [ ] Source or UNVERIFIED-mark IA/MSE/ESE, 75% + condonation, grade scale/SGPA formula, backlog display; identifier (PRN/roll/email) decision gate (F2, F4)
- [ ] API-vs-HTML preference order + PDF-parsing budget if needed (F5)
- [ ] Server-crate decision made once (delete vs freeze-and-exclude-from-CI), PLAN/RUST-CORE/COORDINATION aligned (F20)
- [ ] True MVP cut list with post-v1 re-entry criteria; every kept module justified (F19)
- [ ] Toolchain bet stated with Gradle exit cost + local-build/device-testing story; CI latency measured, arm64-only debug considered (F10, F14)
- [ ] BoltFFI rename as its own phase with bindings-diff gate; `mmate_ffi` kept until then (F11)
- [ ] Font swap landed in Phase 1 (file + licence + in-app credit + metrics pass) or "same design" claim withdrawn (F15)
- [ ] Name/distribution decision + rename fallback + sideload plan before Phase 5; disclaimer on login screen (F16)
- [ ] Licences screen + asset inventory; delete captcha samples/CA/mess JSON with their features; verify About credit in built APK (F17)
- [ ] Strip or justify invite gate, consent/account, Firebase, Play-update, broad permissions; Play-policy workstream with effort (F23)
- [ ] Drift guard, freshness stamp, ERP-printed-value preference, semester-rollover behaviour promoted into PLAN principles (F24)
- [ ] Fixture capture/scrub protocol incl. other-students' data and leak playbook (F25)
- [ ] Threat model: rooted/unlocked device, backup rules re-audit, logs/developer-module removal date, demo-mode labelling (F26)
- [ ] ToS/college-policy review added to recon outputs + stop-request response plan (F22)
- [ ] Bottom-up re-estimate reconciling §4 and §9, incl. recon, scrubbing, device testing, closed-test duration; calendar time stated (F27)
- [ ] Public-web/PYQ sources verified (URL, terms, hosting, update owner) or cut; 5,795 sourced or removed (F28)
- [ ] Mock-first capped until recon, or rework allowance stated (F29)
- [ ] Ownership/maintenance model: fixture capture, triage, upstream-sync policy, pause/kill criterion (F21)
- [ ] Release checklist: targetSdk, versionCode discipline, keystore custody, update channel, ABI decision (F31)
- [ ] detekt mise task fixed, `@ios` inputs dropped/justified, first detekt run gated (F13)
- [ ] Icon-variant coupling + SplashExit constants + outing/mess surface removal scheduled (F18)

---

# Loop 2 re-review (21 Dec 2026, revised PLAN.md, 719 lines)

Scope note: verdicts below grade the **plan text**, not execution. "Fixed"
means PLAN.md now contains the gate/rule/price the finding demanded; the
underlying risk (captcha, lockout, uncompiled tree) is retired only when
the gated work actually happens. Claim "31/31 addressed" is true only in
that weaker sense — see partials.

**Coherence check (merge artefact):** clean. Exactly one `## 0`–`## 12`
sequence (13 headings), no duplicate §§8–12, no duplicated long lines,
§12 log present once. Effort arithmetic verified: A–L minima sum to 35,
maxima to 60; "35–60 focused days" is internally consistent, and the old
19–32/22–38/28–51 figures survive only as history in §9's preamble.
Repo facts spot-verified exact: 1,139 files, 55 `.kt` / 405 tree-wide
mitaoe/erp hits, 2 workflows, 14 workspace crates + standalone
`erp-proto`, `app/` 59 files, 28 modules, 225,345 `.kt`+`.rs` LOC,
README credit links now `itsAster0/mitaoe-mate`, "~5,795" only as withdrawn.

**Verdict counts: 23 fixed, 7 partially, 1 risk-accepted-ok, 0 not fixed.**
Checklist (26 items): 19 done, 6 partial, 1 risk-accepted.

## Per-finding verdicts

| ID | Verdict | Basis |
|---|---|---|
| F1 | fixed | §3a provisional types; per-E-row failure branches §4a; recon gates scope |
| F2 | fixed | §4 UNVERIFIED, config-owned, calculator/planner hidden until sourced (but see N1: companion docs still assert) |
| F3 | fixed | Totals-only MVP, per-lecture separately priced post-MVP |
| F4 | fixed | Identifier gate; no reg-no→PRN rename pre-recon |
| F5 | fixed | HTML > print > XHR > PDF with rationale; PDF allowance priced (outside total — N4) |
| F6 | fixed | Captcha-present base case; solving ruled out with reasoning; E11/E12 gated |
| F7 | fixed | Session/idle/concurrent measurement + degraded mode designed now |
| F8 | fixed | Hard auth rules; lockout established without probing |
| F9 | fixed (plan) | Phase 0.5 gate + facts corrected; **execution blocker remains: no green run exists** |
| F10 | risk-accepted-ok | Bet + 5–10 d Gradle exit stated, CI-only repriced; local-build machine still an undated open decision (N3) |
| F11 | fixed | Own phase, bindings-diff gate, `mmate_ffi` kept; priced post-v1 |
| F12 | partially | Counts/audit correct, but "credit links fixed… Done" (§0) is overbroad — residual corrupted URLs in code (N2) |
| F13 | fixed (plan) | detekt fix + first run inside Phase 0.5 gate |
| F14 | fixed (plan) | Latency measured, arm64-only/caching evaluated at Phase 0.5; no latency budget/cap stated |
| F15 | fixed (plan) | Phase 1 swap + metrics; font choice (Inter vs Roboto Flex) still open; README still claims "same design" (N1) |
| F16 | partially | D2 gate + sideload fallback, but fallback name/applicationId do not exist yet and D2 has no date/default (N3) |
| F17 | partially | README credit fixed; licences screen scheduled; APK licence-stripping fix hedged "where feasible"; About credit unverified; residual URLs (N2) |
| F18 | fixed | One icon variant v1; outing/mess removal Phase 1 |
| F19 | fixed | True MVP cut + re-entry criteria + kept-module justification; delete-vs-exclude for themes still open (N4) |
| F20 | partially | Honestly gated as D1, but checklist asked for the decision made once — it is not made; Phase 1 is blocked on it |
| F21 | fixed | §11 roles, drift loop, freeze policy, pause/kill criteria |
| F22 | fixed (plan) | ToS reading in recon; posture + stop-request plan written |
| F23 | fixed (plan) | Strip list + permissions audit + Play workstream priced incl. closed testing |
| F24 | fixed | Drift guard, freshness, ERP-printed preference, rollover, open-ERP hatch as principles |
| F25 | fixed (plan) | Structural-rebuild protocol, second-person grep, other-students ban, leak playbook |
| F26 | fixed (plan) | Threat model, backup re-audit, debug-only developer module, demo labelling |
| F27 | partially | Single table, sums shown, calendar stated — but total is scope-maximal and still optimistic (N4) |
| F28 | partially | PYQ cut, 5,795 withdrawn; P1/P2 sources still unverified and inside package I's scope |
| F29 | fixed (plan) | Mock cap §3c; but SCREENS.md still sequences mock-first (N1) |
| F30 | partially | §0 counts exact; README drift understated (worse than rings/home — N1); §0 cross-ref "targetSdk (F31, §10)" points at wrong section (it's §9) |
| F31 | fixed (plan) | Release checklist present; ABI "with numbers" is criteria only, no numbers yet; sideload update security unspecified (N6) |

## New findings introduced / exposed by the revision

### N1 — major — PLAN was revised; its companion docs and README were not, and no precedence rule exists
PLAN's header lists SCREENS/RUST-CORE/ERP-DATA-LAYER/BRANDING/COORDINATION
as companions with no "PLAN wins, others stale" clause. They still assert
what PLAN now forbids: SCREENS.md "Fixed IA 30 + MSE 20 + ESE 50",
skip-planner mock data that "must satisfy the 75% and IA+MSE+ESE maths
exactly", mock-first fees/notices sequencing; ERP-DATA-LAYER.md typed
`max_marks()` 30/20/50; RUST-CORE.md `libmmate_ffi.so` as build output.
README (public face) still promises a 75% calculator, widgets, background
sync + inbox, "same design… today-first home, attendance rings", and
contains the nonsense line "the same way MITAOE Mate brings ERP data in"
(README:27) — §0 understates this as rings/home only, scheduled Phase 1.
An implementer following SCREENS.md rebuilds exactly the F2/F29 failure.
Fix: precedence clause + stale-doc quarantine list in PLAN §0, README
corrected before any push, not in Phase 1.

### N2 — major — Coordinator's credit fix mislabels links and left the update path pointing at a non-existent repo
README credit is genuinely fixed. But `ContactLinks.kt:37-39` and
`UpdatesScreen.kt:48-50` now set INSTAGRAM_URL and WEBSITE_URL to
`github.com/kunal4060/mitaoe-mate` — tiles labelled Instagram/Website open
the GitHub repo. Worse, two corrupted URLs survive untouched:
`features/account/.../ConnectedAppsScreen.kt:68`
(`itsAster0/mitaoe-mate/releases/tag/extension-latest`) and
`rust/mmate-domain/src/client_config.rs:20,1055`
(`itsAster0/mitaoe-mate/releases/latest` as `DEFAULT_SIDELOAD_URL`).
The sideload/update default pointing at a repo that does not exist — under
another user's namespace, who could create it — is a supply-chain footgun
if any build ships before Phase 1 strip, and it falsifies §0's "Done".
Fix: correct/remove all six URLs now; §0 claim narrowed to README.

### N3 — minor — Gate proliferation with no dates or defaults; phase nomenclature now incoherent
D1 (server crates), D2 (name/distribution), local-build machine, font
choice, biometric gate: owners named, but no decision dates and no
"default if silent" (e.g. D1 default = plan's recommendation, delete).
D1 blocks package B, so an undecided D1 silently stalls Phase 1.
Separately, §9 renamed work to packages A–L while the body still says
"Phase 1/2/5" (Phase 2 and Phase 5 are nowhere defined; F6's log entry
says "captcha UX Phase 2" for package F). Map phases↔packages or rename
consistently.

### N4 — major — 35–60 d is a scope-maximal total wearing an MVP label; seams remain optimistic
Arithmetic is right; composition is not neutral. The total assumes H
(marks+results) and I (fees/notices/exams + P1/P2) both survive recon at
full scope, while excluding PDF parsing (+3–5), BoltFFI rename (+2–4) and
mock rework (+20% F–I) as "allowances" — if recon forces any of them,
MVP exceeds 60. Package A (2–4 d) is "green CI as-is" yet includes fixing
compileSdk/signing/detekt, i.e. changing the tree it baselines; if the
37.1 platform or signing model fights back, A has no contingency.
B (6–9 d: strip 5 features + themes, prune 57,809-LOC `mmate-core`,
rename audit to grep-zero across 405 files, mise cleanup) overlaps C
(account/consent strip counted in both) and remains the optimistic pole
for a CI-only developer. Themes "delete-vs-exclude-from-build" undecided:
excluded-but-present code still trips detekt/grep audit; deleted code
makes re-entry a re-copy. State 35–60 as "all-scope-survives" and add a
re-baseline point after recon (E) and after Phase 0.5 (A).

### N5 — major — WebView-login fallback and the ≥24 h session gate are asserted, not examined
E1's fallback ("student logs in in ERP webview, app adopts session
cookies") hides real work: WebView cookie extraction vs the Rust client's
jar, domain/path/cookie-attribute fidelity, IP/device binding, and the
phishing-UX of typing ERP credentials into an in-app WebView — none
priced separately from package F's 3–5 d. The E12 gate "session survives
≥ ~24 h" is an invented threshold with no measurement protocol (proving
24 h survival takes ≥24 h of observation, calendar time package E does
not state). Price the fallback or cut it; specify how session lifetime
will actually be measured and over how many days.

### N6 — minor — Sideload update channel and debug-only developer module lack a mechanism
§9K/L replace Play-update with "in-app update check" but never specify
signature/hash verification of downloaded APKs or release-trust — the
exact surface N2 shows already pointing at the wrong repo. Likewise
"developer module: debug/internal builds only" assumes build-variant
support in Kotlin Toolchain 0.13 that nobody has verified; if variants
don't exist, removal-from-release means code deletion, repricing B/C.
Verify both mechanisms at Phase 0.5.

## Remaining blockers

**Before any push to the public repo:**
1. README false promises (75% calculator, widgets, background sync,
   "same design", rings, ERP line) — correct or clearly mark planned/
   unverified (N1). PLAN §7 itself forbids the "same design" claim.
2. Residual/mislabelled URLs: `itsAster0/mitaoe-mate` in
   ConnectedAppsScreen + `client_config.rs` sideload default;
   Instagram/Website tiles pointing at GitHub (N2).
3. Companion docs pushed as-is contradict PLAN (fixed IA/MSE/ESE,
   mock-first) — add precedence/quarantine note at minimum (N1).
4. Tree still contains ERP captcha model/samples, Sectigo CA pem,
   mess-menu JSON slated for deletion — pushing redistributes them
   publicly again; delete first or explicitly accept.
5. No claim, anywhere pushed, that the tree builds: no green CI run exists.

**Before Phase 0.5:** nothing in the plan blocks starting it — that is
its purpose. Signing/compileSdk fixes inside A must be recorded as
baseline changes, not "as-is" (N4).

**Before Phase 1 (package B):** D1 decided (F20); Phase 0.5 green run
recorded with latency (F9/F14); font choice made (F15).

**Before any real ERP login:** auth-safety rules implemented (F8),
fixture protocol in force (F25), recon via secure-card only. Plan text
is ready; none of this is executed yet.

**Bottom line:** the revision is real, not cosmetic — captcha base case,
MVP cut, Phase 0.5, UNVERIFIED rules and honest arithmetic retire the
loop-1 headline mistakes *as plan defects*. What remains is execution
risk the plan now correctly names, plus N1/N2: the documents and links
around PLAN still say the old, wrong things in public. Fix those before
push; decide D1 before Phase 1; do not quote 35–60 d without the
scope-maximal caveat.
