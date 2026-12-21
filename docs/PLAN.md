# MITAOE Mate — Plan (revised, red-team loop 1)

Unofficial student companion for MIT Academy of Engineering (MITAOE), Alandi, Pune.
Copy-first from Vitap Mate (MIT licensed, github.com/itsAster0/vitap-mate), same design
language and same data technique, own name/branding/icon, MITAOE MasterSoft ERP data
layer built after recon. Companion docs: [DESIGN-AUDIT.md](DESIGN-AUDIT.md) (design
claims verified against clone code), [PLAN-REVIEW.md](PLAN-REVIEW.md) (critic's 31
findings F1–F31; §12 maps every finding to the change made here), SCREENS.md,
RUST-CORE.md, CI.md, ERP-DATA-LAYER.md, BRANDING.md, COORDINATION.md.

**Revision stance (21 Dec 2026).** The first draft planned around two unknowns as if
retired: MasterSoft's actual login/data shape, and whether this renamed tree compiles
at all. Neither is retired. This revision therefore (a) treats a **captcha-present,
possibly short-session ERP as the base case**, not a footnote; (b) labels every
unsourced academic rule **UNVERIFIED** and gates scope/types/effort on recon; (c)
inserts a **green-CI baseline (Phase 0.5) before any strip/rename**; (d) cuts a true
MVP instead of replicating ~225k LOC; and (e) re-prices effort bottom-up, including
work the first draft left unpriced (strip, recon, fixture scrubbing, device testing,
Play closed testing). Where a decision is not the plan author's to make, it is named
as a decision gate with an owner — not silently assumed.

## 0. Verified starting point (21 Dec 2026, mechanically recounted)

| Fact | Value |
|---|---|
| Upstream clone audited | `~/workspace/vitap-mate-analysis/repo`, git HEAD `935395e`, v3.2.9 (versionCode 3002900), 1,413 tracked files, ~233,683 text LOC |
| This repo (`~/workspace/mitaoe-mate/`) | **1,139 files on disk** at revision time (1,099-file scaffold copy + docs + `rust/erp-proto` landed since; counts in older docs are scaffold-time, not current). Package renamed `vitapmate` → `mitaoemate`, `applicationId: com.mitaoe.mate`, versionName `0.1.0`, versionCode 1, minSdk 28, compileSdk 37.1, **no targetSdk stated** (F31, §10), iOS app dropped, `app/res/font/google_sans_flex.ttf` dropped (§7), LICENSE carries both copyright lines |
| Workflows | **Two**, not one: `.github/workflows/android-build.yml` (App Build) and `.github/workflows/rust-check.yml` (Rust Check) |
| Rust workspace | **14 workspace crates** (`rust/Cargo.toml` members: convex-client, vmate-shared, vtop-proto, vtop-analytics, vtop-client, vmate-server, vtop-engine, vtop-mcp, vtop-proof, vtop-verifier, vitian-proto, vmate-domain, vmate-core, vmate-ffi) **plus `rust/erp-proto` as a 15th, standalone crate** not yet a workspace member. Nothing has been renamed in `rust/` yet |
| FFI library name | **`libvmate_ffi.so`** today (mise.toml, boltffi.toml, CI.md all grep this name; generated bindings are `VmateFfi*.kt`). `libmmate_ffi.so` / `mmate-ffi` are future names, gated to their own phase (§8, F11) — this plan no longer describes them as current |
| Rename residue | **54 `.kt` files** mentioned vitap/vtop (case-insensitive) at review time, **55 on recount** at revision; **~398–405 files tree-wide**. The first draft's "14 `.kt` files" was wrong by ~4× (F12). "505 `.kt` files renamed" is not evidence the rename is correct; §2 defines a grep-based audit |
| Credit links | The rename had corrupted attribution (`itsAster0/mitaoe-mate`, a non-existent repo) in README, `design/.../ContactLinks.kt`, `shell/.../UpdatesScreen.kt`. **Coordinator has already fixed these** — verified at revision: README now credits [Vitap Mate](https://github.com/itsAster0/vitap-mate). Done; §7 keeps the verification step for the built APK (F12/F17) |
| Themes | **8 registered theme packs** = Expressive (default) + 6 copied packs (cyberpunk, holiday, liquidglass, notebook, nothing, retropixel) + BuiltInExtras. "6 themes" / "7 presets" elsewhere mean subsets of this; this plan says "8 registered" when it means all of them (F30) |
| `app/` size | 59 files (the §2 table's earlier "61 / 3,186" mixed counts; LOC figures in §2 are upstream HEAD text LOC, file counts are this tree — do not add them together) |
| ERP recon | **Pending. No MITAOE credentials are held or to be used from chat.** Login is via secure-card only, by the student, on their own account. A **MasterSoft text captcha has been seen on the MITAOE ERP login page** (hub brief) — captcha-present is the base case (§5). Until recon lands, scope itself is provisional (§4) |
| Local build | This VM has no Android SDK and no cargo. Nothing compiles locally. GitHub Actions is the compiler (§8) — and **no green CI run of this tree exists yet** (F9) |
| README drift | README still claims "today-first home, attendance rings", which the audit corrects (below). Fixing README's corrected claims is a Phase 1 task (F30); this plan does not touch README |

Corrections to the README's shorthand, verified in code (full detail in DESIGN-AUDIT.md):

- **There is no Home screen.** Timetable is the landing tab (`shell/.../Nav.kt`:
  `defaultNavTabs = listOf("timetable", "attendance", "more")`, initial route =
  `navTabs.first()`). "Today-first home" in the README means the timetable agenda.
- **There is no big attendance ring.** Attendance % sits in a **62dp cookie badge**
  (`features/attendance/.../CourseCard.kt`, `Modifier.size(62.dp)`), shape morphing
  by standing: Cookie9Sided = Safe, Sunny = Edge, Burst = Below, Circle = NoClasses.
  (Standing labels themselves depend on the UNVERIFIED threshold, §4/F2.)

## 1. Architecture — Rust is the app, Kotlin is the shell

Same split as upstream, which is the reason copy-first works: the ERP-specific surface
is a small, well-isolated fraction of the tree. **Names below are today's names**;
renames (`erp-*`, `mmate-*`) happen only in their gated phases (§2/§8).

```
┌─ Kotlin / Compose shell (Android only; upstream iOS dropped) ─────────────┐
│ app/      MainActivity, splash, widgets host, background sync, tiles      │
│ shell/    nav, floating pill bar, More, inbox (post-v1), onboarding       │
│ design/   design system + theme-pack plugin contract (109 files)          │
│ themes/   6 copied packs + Expressive + BuiltInExtras = 8 registered      │
│ features/ one module per screen; features never depend on each other      │
│ core/     Kotlin data/platform layer: AppStore, PageState, host ports     │
└──────────────────────────────┬────────────────────────────────────────────┘
                    BoltFFI 0.32.1 (JNI, zero JNA), generated Kotlin bindings
                    (VmateFfi*.kt, libvmate_ffi.so — until the F11 rename phase)
┌──────────────────────────────┴────────────────────────────────────────────┐
│ rust/  Cargo workspace, 14 members today + standalone erp-proto (15 dirs) │
│   erp-proto      NEW standalone: sans-I/O MasterSoft parsers (provisional) │
│   vtop-proto / vtop-analytics / vtop-client   upstream; replaced, not      │
│                    renamed in place (RUST-CORE §4), deleted last           │
│   vmate-domain / vmate-core / vmate-ffi       upstream; pruned in Phase 1  │
│   8 server/backend crates                     fate = decision gate D1 (§2)│
└───────────────────────────────────────────────────────────────────────────┘
```

Target shape after strip + recon (not current state): `erp-proto`, `erp-analytics`,
`erp-client`, `mmate-domain`, `mmate-core`, `mmate-ffi` — 6 crates. Getting there is
Phases 1–2 + the F11 rename phase, priced in §9.

Principles:

1. **Authenticated session + page parsing, no official API.** The app logs in to
   `mitaoe.mastersofterp.in` with the student's own credentials, keeps the session
   cookie jar, fetches the same pages the portal serves, and parses them in Rust
   (sans-I/O: pure `&str -> Result<T>`, fixture-tested). Upstream proof this shape
   works: `rust/vtop-proto` + `rust/vtop-client` against VTOP. **But the login is
   captcha-gated in the base case (§5): the student solves the captcha; the app
   never solves it automatically** (ruled out, §5/F6).
2. **Cache-first, offline-first — with honesty about staleness.** Parsed pages are
   stored on-device as JSON; screens render from cache instantly. Every screen
   shows a **freshness stamp** ("Updated 2 h ago — open ERP to verify"), and the
   ERP is always the source of truth (F24). Cache-first must never present stale
   or drifted numbers as current.
3. **Drift guard.** If a page that previously parsed non-empty now parses empty or
   fails layout checks, keep the last good cache, mark it stale, and surface a
   "layout may have changed — verify in portal" state. Never overwrite good data
   with an empty parse, never show a computed 0% for a parse failure (F24).
   Prefer **ERP-printed values** (printed %, printed totals) over recomputed ones
   wherever the ERP prints them; recomputation is labelled as the app's maths.
4. **Credentials never leave the phone — and are never replayed silently.** Password
   sealed with Android Keystore; no server stores student credentials; v1 has **no
   backend at all**. Sealing protects at rest only: the app must decrypt to log in,
   so an unlocked/rooted device or a compromised build exposes the ERP credential —
   users are told this on the login screen (§7/F26). **No silent auto-relogin
   promise**: re-login is user-initiated and captcha-solved by the student unless
   recon proves a long-lived session that refreshes without a captcha (§5/F6–F8).
5. **Gentle on the ERP, and incapable of locking a student out.** Cache-first reads,
   one session, serialised fetches, plus the hard auth-safety rules in §5 (no retry
   on invalid-credentials/captcha failure without user action, backoff + circuit
   breaker, password-change detection). "Gentle" without lockout rules is how an
   app harms its own users during exams/fees week (F8).
6. **Pure core, testable without a phone.** Domain/analytics/proto crates ban I/O,
   async and wall-clock reads; parsers are tested against saved HTML fixtures with
   expected-JSON goldens — captured and scrubbed under the §5 fixture protocol (F25).
7. **"What changed" inbox is post-v1, not a v1 promise.** The diff machinery
   (upstream `changes_diff.rs`, `shell/.../Inbox.kt`) is good code, but its value
   depends on sync freshness, which depends on unmeasured session lifetime. It
   re-enters only when §5's session measurements justify it (§4 MVP cut, F19).

## 2. Module layout — keep / rename / drop, and the MVP cut

Upstream sizes are text LOC at HEAD `935395e`. Tree today: ~225,345 LOC of
`.kt`+`.rs`, 28 modules in `project.yaml`, all still compiling into every CI build —
including modules this plan drops. **Every kept module needs a named MITAOE-student
reason, not "upstream has it" (F19).**

### 2a. True MVP (v1) vs post-v1

**MVP v1 = login (captcha) + timetable + attendance (totals) + marks/results (only
if recon-verified) + fees read-only (only if the ERP exposes them) + profile +
minimal settings + About/licences, on Expressive theme only.** That is the core
student value: "attendance %, timetable, fees — offline, with a freshness stamp."

| Cut from v1 | Why | Re-entry criterion |
|---|---|---|
| 6 copied theme packs + Theme Studio (738 LOC) | ~15k LOC of surface through every rename/detekt/divergence decision; Expressive alone carries the design language | MVP shipped + a maintainer hour budget; restore packs one at a time, each screenshot-checked |
| Widgets (Glance, 930 LOC) | Freshness depends on unmeasured session lifetime; stale widgets mislead | Session lifetime measured (§5) and widget shows staleness honestly |
| Change inbox + background sync + notifications | Same freshness dependency; background sync gated in §5 | Measured session ≥ ~24 h without captcha re-login, lockout policy known |
| Developer module (2,282 LOC) in release builds | Inspector/logs are a data-exfiltration surface on a shared phone (F26) | Debug/internal builds only, always; removal from release is a Phase 1 task with a date, not "later" |
| Wrapped, coursepage, outing, biometric, account, vtop-as-feature | No MITAOE equivalent proven; server features with no server | Recon evidence the ERP offers the flow + own approval |
| PYQs | Source/licence/hosting unverified (F28) | Provenance + hosting + update owner decided (§4b) |
| Curriculum/clubs/support directory (public-web long tail) | Unverified sources, stale-data hazard | Each source verified (URL, stability, terms) individually |

Kept-module justification, briefly: `design` (the design language itself),
`shell` (nav/More/onboarding), `core` (store/host ports), `app` (host),
`features/timetable|attendance|marks|grades|fees|profile|login|settings`
(the MVP screens; settings shrunk to appearance + essentials, no Theme Studio),
`features/docs` only as PDF viewer for admit card/exam PDFs if those exist,
`features/calendar` only if a verified academic-calendar source lands,
`features/exams` only if ERP/public exam schedule is verified.

### 2b. Kotlin modules

| Module | Files / LOC | Decision |
|---|---|---|
| `design` | 109 / 9,415 | **Copy as-is**, font resource swapped in Phase 1 (§7/F15) |
| `themes/*` (6 packs) | 34 / 14,906 | **Cut from v1** (above). Keep in tree only until Phase 1 strip decides delete-vs-exclude-from-build; do not ship |
| `shell` | 22 / 3,650 | Copy, adapt: nav/More/onboarding stay; inbox post-v1; feature list + strings change |
| `core` | 71 / 9,058 | Copy, adapt: drop Gmail/OTP-forwarding/mess-menu/consent/handover paths (F23), rename VTOP cookie handling to ERP |
| `app` | 59 files | Copy, adapt: own icon (one variant for v1, §7/F18)/splash/shortcuts/strings; **strip Firebase push + Play in-app-update** (F23) |
| `widgets` | 7 / 930 | **Post-v1** (above); mess widget receiver removed from manifest in Phase 1 regardless (F12/F18) |
| `features/timetable` | 26 / 2,548 | Adapt — **if** ERP exposes per-student timetable; else division-level/PDF branch (§4) |
| `features/attendance` | 19 / 2,399 | Adapt totals-only MVP; calendar/history/skip-planner only if per-lecture data exists (F3) |
| `features/marks` | 8 / 619 | Adapt only after IA/MSE/ESE scheme is sourced (F2); weight bars render actual maxima, never assumed 30/20/50 |
| `features/grades` | 24 / 1,655 | Adapt only after grade scale/formula sourced (F2); planner hidden until then |
| `features/exams` | 8 / 587 | Only if exam schedule/admit card verified in ERP or public PDFs |
| `features/profile` | 8 / 584 | Adapt (ERP profile fields; identifier per F4 gate) |
| `features/settings` | 17 / 3,048 | Shrink: Appearance + essentials; Theme Studio + Tabs editor post-v1 |
| `features/login` | 24 / 3,532 | Adapt hard: LoginScreen shape + **captcha entry UX** (§5); drop OTP sheet/Gmail forwarding/**invite gate** (F23) unless recon proves an OTP step |
| `features/docs` | 19 / 2,666 | PDF viewer/list only, for verified documents; PYQ browser post-v1 |
| `features/calendar` | 10 / 732 | Only with verified calendar source |
| `features/coursepage` | 14 / 954 | Defer (post-v1) |
| `features/account` | 20 / 3,318 | **Drop** (backup/connected apps/handover — server features; consent copy describing dead data flows must not ship, F23) |
| `features/vtop` | 17 / 3,305 | Shrink to an "Open ERP" WebView escape hatch (also the F24 verify-in-portal path and F6 WebView-login fallback); never ship VTOP branding |
| `features/outing` | 24 / 1,620 | **Drop** (shortcut + surfaces removed Phase 1, F18) unless recon proves an equivalent flow |
| `features/biometric` | 4 / 323 | **Drop** unless ERP exposes biometric attendance |
| `features/wrapped` | 20 / 3,749 | Post-v1 |
| `features/developer` | 16 / 2,282 | Debug builds only; **removed from release** (F26) |
| `iosApp` | — | **Dropped already.** Android-only v1 |

### 2c. Rust crates — and decision gate D1 (server crates, F20)

PLAN, RUST-CORE and COORDINATION previously disagreed (drop 8 / keep 2 deferred /
frozen pending Kunal). That disagreement is now explicit instead of papered over:

> **Decision gate D1 — owner: Kunal — before Phase 1 strip begins.** Phone-only
> forever (delete the 8 server/backend crates leaf-inward per RUST-CORE Phase 1;
> plan's recommendation) **or** backend-later (freeze + exclude from CI). Until D1
> is decided, the interim state is named honestly: all 14 crates are workspace
> members, CI compiles/tests server code (tokio/reqwest/axum surface) on every
> push, and `vmate-core` still depends on convex-client/vitian-proto/vtop-proof —
> so the phone build graph includes backend code. "Frozen but compiled and
> depended-on" is the worst of both and must not survive Phase 1. Whichever way
> D1 lands, PLAN + RUST-CORE + COORDINATION are updated in the same change.

| Upstream crate | LOC | Target | Decision |
|---|---|---|---|
| `vtop-proto` | 18,481 | — (superseded by standalone `erp-proto`) | Frozen reference until `erp-proto` is wired in; then delete **including captcha model/samples + Sectigo CA pem** (F17). Do not rename to `erp-proto` — name taken |
| `vtop-analytics` | 19,694 | `erp-analytics` | Adapt after rules sourced (F2): buffers/outlook/diff carry over; marks/GPA rewritten to verified scheme; **75% line becomes config, not a hard-coded VIT rule** (`records.rs:15` today) |
| `vtop-client` | 6,382 | `erp-client` | Replace content: transport/session shape stays; auth rewritten to captcha-present MasterSoft flow (§5); rename only once content is replaced |
| `vmate-domain` | 22,659 | `mmate-domain` | Copy, prune: settings/policy/page-state stay; forwarding/gmail/vitian/server policy + **mess-menu JSON** dropped (F17) |
| `vmate-core` | 57,809 | `mmate-core` | Copy, prune hard: store/sync/session stay; remote/backend/convex/otp/gmail/forwarding dropped. Biggest prune — priced as such in §9, not inside a 4–7 d Phase 1 |
| `vmate-ffi` | 2,139 | `mmate-ffi` | **Rename is its own phase** (F11): 41 export attributes, **380 `boltffi::data` types**, generated `VmateFfi*.kt` post-processed by `scripts/gen-kmp-ffi.py` with exact-string expectations. Keep `vmate_ffi`/`libvmate_ffi.so` until the shell can absorb regenerated bindings in one push with a bindings-diff check |
| 8 server crates (convex-client, vmate-shared, vitian-proto, vmate-server, vtop-engine, vtop-mcp, vtop-proof, vtop-verifier) | 25,233 | — | **D1 gate above.** No backend/MCP/proof/server-vault in v1 either way |

### 2d. Rename audit + stale-task cleanup (Phase 1, definition of done)

- **Grep-based done**: zero user-visible `vitap`/`vtop`/`VITian` strings, URLs, log
  tags, deep links, shortcuts, widget labels (mess widget + Outing shortcut in
  manifest/res removed); remaining hits only in LICENSE/credit/history contexts,
  listed explicitly. Baseline: 55 `.kt` / ~405 files tree-wide (§0).
- **`mise.toml` stale tasks removed or fixed**: tasks referencing deleted
  `backend/`, `mail/`, `proxy/`, `deploy/`, `extension/`, iOS builds
  (`rust/apple/VmateFfi.xcframework`), Firebase distribution to
  `mitaoemate.aster0.dev`, `VMATE_SERVER_URL` bundle gating, and the detekt task's
  deleted `iosApp/src` input (F12/F13). A task that cannot run is deleted, not
  left as a trap.
- `project.yaml` header citing a non-existent `AGENTS.md` fixed.
- README "today-first home / attendance rings" corrected (F30).

## 3. Data layer — two sources, one cache, provisional types

### 3a. Authenticated ERP (`mitaoe.mastersofterp.in`, MasterSoft/IITMS)

Per-student, login-required, **captcha-gated in the base case**. One `PageSpec` per
page in `erp-proto`; `erp-client` owns login + session restore + fetch; core caches,
diffs (post-v1 inbox), and pushes snapshots to Kotlin. Exact URLs, form fields,
session lifetime, and page existence are **recon outputs, not assumptions** (§5).
`rust/erp-proto`'s current typed structs/cache files/TTLs are **provisional
scaffolding**: they encode a guessed shape and must not lock screens, effort, or
types until their fixture lands (F1/F29).

**Source preference order (F5)**, with rationale: rendered HTML pages the student's
browser fetches **>** print views **>** undocumented XHR/JSON **>** PDF parsing.
HTML is the most ToS-defensible ("the pages a browser fetches"), the most stable,
and needs no new dependency. XHR/JSON endpoints often need per-request tokens, change
without notice, and are a different automated-access posture (§7/F22) — use only if
HTML genuinely lacks the data, and record the decision. PDF parsing is **not in the
Rust core today**: if a needed page is PDF-only, that is a budgeted dependency +
parser decision (allowance in §9), not a detail.

### 3b. Public web (no login)

College-website PDFs/pages, cache-first with long TTLs, readable offline — **only
for sources verified first** (URL, stability, terms; F28). Unverified public-web
features do not enter the feature table as commitments; §4b marks each one's status.
Stale fee/exam data is a correctness hazard (F24): public-web content carries its
source URL + fetch date on screen.

### 3c. Mock source — capped (F29)

Mock-first is capped at **shell/design proof** (nav, Expressive theme, one screen,
font metrics) until recon. Screens, diff kinds, widget queries and calculator maths
built against invented types manufacture rework proportional to how wrong the shape
is — and the shape is currently guessed (F1/F2). Real screens are sequenced **after
their fixture lands**. If mock work proceeds beyond the cap anyway, §9's rework
allowance applies and is stated, not hidden. A demo mode may ship only clearly
labelled "Demo data — not your ERP data" on every screen (F26); it doubles as the
Play-review/screenshot path, and must never be confusable with real data.

## 4. Feature list — every row gated on recon, with its failure branch

**UNVERIFIED academic rules (F2).** IA 30 + MSE 20 + ESE 50, the 75% detention line,
condonation rules, grade scale/points, SGPA/CGPA formula, backlog/ATKT display, and
lab/project schemes are **asserted nowhere in this plan as facts**. No source has
been cited for any of them; SCREENS.md lists them as open recon questions. Until
each is sourced from the MITAOE academic rulebook/curriculum document or the ERP's
own printed values: the number lives in **config, not code**; screens render actual
maxima/printed values generically; and any calculator/planner depending on an
unsourced rule is **hidden or labelled unverified** — a wrong 75% calculator is
worse than no calculator (F24). Decision owner for accepting any rule as sourced:
Kunal, on evidence from the friend/rulebook, recorded in COORDINATION.

**Identifier gate (F4).** PRN vs roll number vs email is unresolved and threaded
through login, profile, admit card, cache keying and support. **Do not rename
reg-no → PRN in code/strings until recon answers which identifier(s) the ERP uses**;
the login screen then gets format help/validation for the real identifier.

### 4a. From the ERP (authenticated, per-student)

Effort is in §9's bottom-up table (single source; per-row efforts here previously
summed to a different total than §9 — F27 — so rows no longer carry their own).

| # | Feature | If the page doesn't exist / is PDF-only / division-level |
|---|---|---|
| E1 | Login + session restore, **captcha entry UX**, expiry nudge, auth-safety rules (§5) | WebView-login fallback (student logs in in ERP webview, app adopts session cookies) if captcha is interactive/unmodelable. No automated solving, ever (§5) |
| E2 | Attendance subject-wise %, present/absent, calculator (can-skip / must-attend) | **Totals-only is the MVP** (F3): calculator on totals, ERP-printed % preferred. Per-lecture history/calendar/skip-day planner only if recon proves per-lecture rows — post-MVP upgrade, separately priced. If attendance is PDF-only: PDF branch (§3a) or cut to "open ERP" link. Calculator hidden until threshold sourced (F2) |
| E3 | Timetable: today agenda, live/next class, week strip, grid | MasterSoft portals often have **no per-student timetable** (division/batch PDF or notice). Division-level → division timetable with manual division pick, labelled as such. PDF-only → Docs viewer + manual entry is out of scope; cut to link. No fake personal timetable |
| E4 | Marks per subject, weight bars, what-if needed-in-ESE | Only after scheme sourced (F2). IA sub-split rendered generically (empty → total only); lab/project schemes via printed maxima. If marks appear only in results: merge into E5, cut E4 |
| E5 | Results: semester result, SGPA/CGPA, grade history, planner | Only after grade scale/formula sourced; planner hidden until then. Backlog/ATKT shown as printed until its shape is known |
| E6 | Fees: due/paid, instalments, receipts overview (read-only; **no payment in-app**) | If fees are challan/payment-redirect only: show what's printed + "pay in portal" link, or cut. Never embed a payment flow |
| E7 | Notices (ERP-side, if any) | Notices may live on the college website, not the ERP → becomes a §4b public-web row or is cut. No empty notices screen |
| E8 | Exam schedule + admit card | PDF-only admit card → session-authenticated download into Docs viewer (host download, not parsed). No schedule in ERP → public exam-timetable PDFs (P1) |
| E9 | Profile: name, identifier (F4), branch, division, photo if served | Whatever fields exist; missing fields omitted, never placeholder-faked |
| E10 | Change inbox | **Post-v1** (§2a); re-entry on measured session freshness |
| E11 | Widgets | **Post-v1**; stale-data labelling required |
| E12 | Background sync + notifications | **Post-v1 and gated** (§5): only if measured session lifetime + lockout policy make it safe. Until then sync is user-initiated/foreground, and no doc or listing promises otherwise |

### 4b. From the public web (no login) — verify before committing (F28)

| # | Feature | Status / gate |
|---|---|---|
| P1 | Exam timetable PDFs | Source URL/stability/terms unverified → verify in recon window; link-don't-mirror default |
| P2 | Academic calendar | Same gate |
| P3 | Curriculum/credits | Post-v1; also the likely source for grade-scale/credit rules (F2) — fetch for sourcing even if the screen waits |
| P4 | Published fee tables | Post-v1; stale-fee hazard (F24) — source + date on screen |
| P5 | Support directory | Post-v1; verify contacts against college site |
| P6 | Clubs/fest | Post-v1 |
| P7 | PYQs | **Cut from v1.** The "~5,795 papers" figure in the first draft was **unsourced — withdrawn, do not use it** in README, listing, or pitches. ERP likely does not host PYQs (ERP-DATA-LAYER); no PYQ type exists. Re-entry needs: legitimate source + terms, index hosting decision (hosted where, updated by whom each semester, link-rot handling), and an update owner. Do not scrape third-party sites |

### 4c. Explicitly not in v1

Payments, outing/leave application, biometric, course-file uploads, any write-back
to the ERP, any server/backend, iOS, Wrapped, Theme Studio, widgets, inbox,
background sync, PYQs, connected apps/MCP, Gmail OTP forwarding, automated captcha
solving. Each needs its own approval + recon evidence the ERP even offers it.

## 5. ERP recon — the critical path for scope, and the auth-safety rules

**Status: pending. No credentials are held, none are to be pasted in chat, and no
login is attempted by any agent.** Recon happens with the student (the MITAOE friend,
§11) signing in themselves via the secure-card flow, or handing over saved page
HTML handled under the fixture protocol below. **Recon gates scope, types and rules
— not just parsers (F1).** Mock work beyond §3c's cap waits for it.

Recon must answer, in order:

1. **Login shape**: URL, form fields, identifier (F4), hidden tokens/CSRF, captcha
   type (text captcha already seen — confirm), OTP presence. Default: captcha
   present, no OTP machinery.
2. **Session behaviour, measured** (F7): cookie names/lifetime, idle vs absolute
   expiry, IP/device binding, **concurrent-session behaviour** (does the student's
   browser login kill the app session or vice-versa? Single-session portals are
   common in this ERP family — the app must never log the student out of the portal
   during fee payment/admit-card download), expiry signal shape. This measurement
   decides E10/E11/E12 and all freshness promises.
3. **Lockout policy** (F8): attempts/duration/admin-unlock — established by asking
   the student/college or reading published policy, **never by probing with failed
   logins**.
4. **Page existence + grain** per §4a row: exists? per-student or division-level?
   HTML/print/PDF? Attendance totals-only or per-lecture (F3)? Marks granularity,
   IA sub-split, MSE/ESE posting order? Fees heads/instalments/receipts or
   challan-only? Notices location? Exam/admit-card shape?
5. **Academic rules, sourced** (F2): threshold + condonation, IA/MSE/ESE scheme
   incl. lab/project variants, grade scale/points per regulation year, SGPA/CGPA
   formula, backlog/ATKT display — from rulebook/curriculum/ERP-printed values,
   cited in COORDINATION.
6. **Terms** (F22): MasterSoft/MITAOE terms on automated access, credential use in
   third-party software, scraping. Read them; record the posture (§7).
7. **Page quirks**: pagination, semester/term selectors (**semester-rollover
   behaviour**: never show last semester's attendance as current — F24),
   division/batch parameters, rate limits, downtime windows, TLS chain (check
   MasterSoft's chain before assuming the system store suffices; upstream needed a
   bundled intermediate CA for VTOP — that pem is deleted, not reused, F17).
8. **Public-web sources** for P1/P2 (+ P3 for rule sourcing): URL, stability, terms.

### Captcha + session: base case and hard rules (F6/F7/F8)

- **Base case: every fresh login needs a human-solved captcha.** UX for captcha
  entry, session-expiry nudges ("session expired — tap to log in again"), and
  honest staleness is a Phase 2 deliverable, not polish.
- **Automated captcha solving is ruled OUT** — by reasoning, not omission: it
  circumvents a control the college/ERP deliberately placed (ToS and Play
  deceptive-behaviour risk, F22/F23), upstream's solver (767 LOC + model + 40
  sample JPEGs) is trained on VTOP's captcha and does not transfer, and the
  student's own login solved by the student is the defensible posture. The VTOP
  captcha assets are deleted with `vtop-proto` (F17). Reopening this needs Kunal's
  explicit decision with the ToS reading in hand.
- **No silent auto-relogin promise.** Sealed password may prefill; submission with
  captcha is user-initiated. Background sync (E12) is gated on **measured** session
  lifetime (guide: survives ≥ ~24 h and refreshes without captcha) **and** a known
  lockout policy. Widgets/inbox inherit the same gate.
- **Auth-safety hard rules, implemented before any real login:**
  - Never retry after `InvalidCredentials` or captcha failure without explicit
    user action. One user-initiated attempt = one login POST.
  - Exponential backoff + circuit breaker on auth failure across sync, pull-to-
    refresh and any periodic work; auth failures disable automatic attempts until
    the user intervenes.
  - Detect password-change/expired-password signals and stop, prompting the user —
    never keep replaying a dead password.
  - Single-session caution: if recon shows concurrent-session invalidation, the
    app warns before login and never re-logins unprompted.
- **Degraded mode is designed now, not after Phase 2**: "session dies in 30 min +
  captcha" means foreground, user-initiated sync; cache + freshness stamps carry
  the product; E10–E12 stay cut. That is a shippable app. Pretending otherwise is
  how students get locked out.

### Fixture capture/scrubbing protocol (F25)

A fixture is forever: git history is permanent and the repo is public. Real ERP
pages embed name, identifier, photo URL, marks, fee receipts, hidden tokens, and
possibly **other students'** names/IDs (division notices, mentor/class lists).

1. **Preferred: structural rebuild** — capture the page, then rebuild the fixture
   with invented values preserving structure/classes/form fields. The original
   capture never enters the repo, even briefly.
2. If a scrubbed original is unavoidable: scripted redaction (name, identifier,
   photo URL, tokens, amounts, other students' data) **plus second-person grep**
   for name/identifier/photo/token patterns before commit. Scrubber ≠ reviewer.
3. **Never commit another student's data** in any form.
4. Goldens are generated from the scrubbed/rebuilt fixture only.
5. **Leak playbook**: if personal data lands in history — stop, history-rewrite,
   rotate any exposed credential/token, notify the affected student, record the
   incident in COORDINATION. Assume anything pushed was seen.

Recon effort (scheduling the friend, secure-card session, capture, scrub/rebuild,
goldens for the surviving pages, rule/ToS sourcing) is priced in §9 — it was
previously unpriced (F27).

## 6. Design replication approach

Full audit in [DESIGN-AUDIT.md](DESIGN-AUDIT.md).

- **Copy, don't recreate.** `design/` + `shell/` nav/More + MVP feature screens come
  over as code: Graphite palette, 62dp cookie badge, connected segmented blocks,
  floating pill nav (62dp bar, 5dp pad), hero cards with cookie watermark,
  Expressive default theme. Theme packs/Theme Studio are post-v1 (§2a) — the design
  language does not depend on them.
- **Rename, don't redesign** — with the §2d audit as the definition of done.
  Feature ids stay stable so settings keys/routes carry over; identifier strings
  wait for the F4 gate.
- **Adapt at the data seam only**, and only to recon-verified shapes (§3c cap).
  Where MITAOE has no equivalent, the screen is dropped or degraded per §4 —
  never faked.
- **Font swap is Phase 1, and "same design" is not claimed until it lands** (F15,
  §7): system-font fallback (Roboto/OEM fonts, synthetic 800 weight, non-tabular
  digits) breaks metrics in the pill nav, cookie badge, attendance % and fee
  amounts, and would make screenshot-diff vs upstream fail everywhere for font
  reasons alone, masking real regressions.
- **Verify by screenshot diff against upstream** once CI produces an APK and the
  font has landed: same screens, labelled demo data, side-by-side, plus a metrics
  pass at large font scale on a real device (§9 device testing).

## 7. Licensing, credit, branding, distribution identity

- **MIT licence retained.** Upstream `LICENSE`: "Copyright (c) 2026 vitapmate
  contributors"; this repo adds "Copyright (c) 2026 Kunal Ugale (MITAOE Mate)".
  Keep both lines in every distribution.
- **Credit in-app and in README**: "Architecture and design based on Vitap Mate by
  itsAster0 and contributors (MIT)". Corrupted credit links are **already fixed by
  the coordinator** (§0). Remaining step: **verify About-screen credit in the built
  APK**, not in prose (F17).
- **Licences screen + asset inventory (Phase 1 task, F17).** `app/module.yaml`
  resourcePackaging currently **excludes `META-INF/**/LICENSE.txt`, `AL2.0`,
  `LGPL2.1`** from the APK — bundled dependency licence texts are stripped from the
  distributed binary. Fix by removing the exclusions where feasible **and**
  shipping an in-app licences screen covering: MIT (upstream + this project),
  Lucide icons (ISC), the swapped font's licence, and every bundled dependency.
  Inventory also covers copied non-code assets: VTOP captcha samples/model, Sectigo
  CA pem, mess-menu JSON — **deleted with their features**, not shipped.
  College logo/photos/PYQ PDFs: link, don't bundle, unless permission is confirmed.
- **Font (F15).** Google Sans Flex is Google's proprietary brand font; its presence
  in an MIT repo does not make it MIT-licensed. TTF already removed. **Swap lands
  in Phase 1**: Inter (SIL OFL 1.1 — `Type.kt`'s tracking curve is already Inter's
  dynamic metrics) or Roboto Flex (Apache 2.0); font file + licence text in repo +
  in-app credit + metrics pass (label truncation in ConnectedChoice/nav/badge,
  tabular digits, large font scale, real device). The stale Google-Sans comment in
  `ThemeAndroid.kt` is updated with the swap. Until then README/PLAN must not claim
  "same design" unqualified.
- **Name/trademark + distribution (F16/F23) — decision gate D2, owner: Kunal,
  before any Play upload or wide release** (applicationId is immutable once
  uploaded; renaming after users install is painful). "MITAOE Mate" +
  `com.mitaoe.mate` + an ERP-password prompt is the exact silhouette of an
  impersonation/phishing app to a Play reviewer, Play Protect, and the college; an
  unofficial disclaimer alone does not settle it. Required before Phase 5:
  - a **rename-ready fallback name** (e.g. a campus-neutral name with "unofficial
    companion for MITAOE students" as descriptor — exact name is D2's output) and
    matching applicationId decision;
  - disclaimer **on the login screen itself**, not just About/README, plus the
    credential-handling explanation (on-device only, captcha solved by student,
    rooted/unlocked-device limit, F26);
  - **distribution plan**: Play closed testing → production if policy allows
    (below), with a **sideload fallback** (signed APK via repo releases + in-app
    update check, §9) if Play rejects or the college objects;
  - response plan if MITAOE/MasterSoft asks for changes or cessation (§7/F22).
  Own icon, no college crest, no upstream branding as our own, regardless of name.
- **Icon/branding debt (F18).** 5 colour variants are hard-coded in three places
  (`icon_colors.xml`, `AppIcon.kt`, splash styles) with splash-exit colour
  matching; `SplashExit.kt` constants still model the old mascot. **v1 ships one
  icon variant**; variants return post-v1 as a coupled change + on-device test.
  Outing shortcut + mess widget surfaces removed in Phase 1 (§2d).

- **Strip-or-justify list (Phase 1, F23).** Strip: invite gate, consent/handover/
  account machinery, Firebase Messaging, Play in-app-update, Gmail/OTP forwarding,
  `VMATE_SERVER_URL` gating, stale mise tasks (§2d). Justify-or-strip permissions:
  calendar read/write, DND, foreground service, promoted notifications, boot
  receiver — each kept permission needs a Play declaration + data-safety line.
  Play-policy workstream (listing, Data Safety, privacy-policy URL, credential-
  collection rationale, closed-testing requirements — verify current policy) is
  priced in Phase 5 (§9), with the sideload fallback above.
- **ToS posture + stop-request plan (F22).** Read-only, human-rate, user-initiated
  login, captcha solved by the student, own data on own device, no credential
  server, no write-back, no marketing around the college. Terms review is a recon
  output (§5). If MITAOE/MasterSoft objects: pause distribution, remove listing,
  tell users plainly. Owner: Kunal.
- **Threat model (F26).** Keystore sealing protects at rest; replay means an
  unlocked/rooted device or compromised build exposes the ERP credential — stated
  on the login screen; biometric gate for credential use is a Phase 2 decision
  (owner: Kunal). Re-audit `data_extraction_rules.xml`/`backup_rules.xml`/
  `network_security_config.xml` against actual storage (cookie jar, marks/fees
  cache) — upstream comments still reference VTOP/Gmail. Logs/developer inspector
  debug-only (§2a); demo mode labelled on every screen (§3c).

## 8. CI build — GitHub Actions is the compiler; green baseline first

This VM has **no Android SDK and no cargo**; nothing is compiled or tested locally.
Current reality (corrected, F9): **two workflows** — `android-build.yml` (detekt +
app build + Kotlin tests, APK artifact) and `rust-check.yml` (cargo test/clippy on
the **14 workspace crates**, server crates included until D1) — building
**`libvmate_ffi.so`** for arm64-v8a + armeabi-v7a. The 6-crate / `libmmate_ffi.so`
shape is the target after strip + F11 rename phase, not the present.

### Phase 0.5 — green CI on the tree as-is (gate, F9/F13/F14)

**Before any strip/rename**: one green run of both workflows on the current tree,
recorded in COORDINATION (run links, duration, APK size). RUST-CORE §5 already
required this; the first draft omitted it and priced Phase 1 as if the base were
proven. Known first-run risks (CI.md): compileSdk 37.1 platform absent on runner,
`signing: enabled` with no keystore, FFI/codegen mismatch, cold-cache timeout
(90-min job cap), detekt never having run on this tree. Fixing these is Phase 0.5
work, priced in §9. If the tree cannot go green as-is, that fact reprices
everything downstream and is reported before Phase 1 starts.

- **detekt**: fix `mise run detekt` (deleted `iosApp/src` input), drop or justify
  `core/src@ios`/`design/src@ios` inputs (iOS dropped; nothing compiles them),
  first detekt pass is part of the Phase 0.5 gate (F13).
- **CI latency measured, not assumed** (F14): record cold vs warm run duration;
  `boltffi_cli` compiled from source uncached + two full-LTO `-Zbuild-std` ABI
  builds + 28-module Compose build is the loop every typo pays. Mitigations to
  evaluate at Phase 0.5: cache `boltffi_cli`, **arm64-only debug CI** (armeabi-v7a
  only for release; ABI decision §9/F31), path-filtered jobs. State expected
  push→APK latency in COORDINATION so estimates stay honest. "Small, frequent
  pushes" only helps if a push returns in minutes, not an hour.
- **Pin/float policy** (F10): pin action versions, verify detekt jar checksum,
  treat `ubuntu-latest` drift as a known breakage source; no server URL baked in
  (local-only build — keep `VMATE_SERVER_URL` gating deleted, §2d).

### Toolchain bet, stated (F10)

Kotlin Toolchain 0.13.0 (no Gradle), Java 26, Compose 1.13.0-rc01, compileSdk 37.1,
Rust nightly-2026-11-01 + `-Zbuild-std`, BoltFFI 0.32.1 — every layer
pre-1.0/RC/nightly. This is inherited because upstream rides it and copy-first is
cheaper than rewriting; it is still a bet: thin IDE support, few answers online, no
Gradle plugin ecosystem, forced upgrade treadmill. **Exit cost**: a Gradle migration
is estimated at **5–10 focused days** plus re-verification, and is a post-v1
decision (owner: Kunal) triggered by toolchain abandonment/blocking bugs, not
fashion. **Local-build story**: currently none — CI-only iteration, no debugger/
emulator/layout preview, and §9 prices that honestly instead of at upstream-fluent
speed. Whose machine could provide a local Android SDK + device (Kunal's laptop?
the friend's?) is an open decision (owner: Kunal); until answered, device testing
(§9) is planned around the friend's phone + CI APKs, which is slower and is priced
as such. Honesty rule unchanged: a green CI run is the first moment anything is
"verified building".

## 9. Phases and bottom-up effort (single table; sums shown)

One developer (Kunal, at VIT-AP — §11), part-time. "Focused day" = a day of actual
build work, not a calendar day. This table replaces both previous tables, which
disagreed with each other (19–32 vs 22–38 vs 28–51 d, F27). Every previously
unpriced item — strip, recon, fixture scrubbing, device testing, Play closed
testing — now has a line.

| # | Work package | Focused days | Blocked on |
|---|---|---|---|
| A | **Phase 0.5 green-CI baseline** (§8): fix compileSdk/signing/detekt inputs, measure latency, record run | 2–4 | Nothing — start now |
| B | **Phase 1 strip + rename audit** (§2): drop account/outing/biometric/wrapped/coursepage/themes/Theme Studio from build, prune `vmate-core` remote/otp/gmail, delete captcha/CA/mess assets, rename-audit to grep-done, `mise.toml` stale-task cleanup, README corrections | 6–9 | A; D1 decision for server crates |
| C | **Strip list** (F23): invite gate, consent/account machinery, Firebase Messaging, Play in-app-update, developer module from release; permissions audit (below) | 1–2 | B (same pass) |
| D | **Font swap + branding + licences** (§7): Inter/Roboto Flex + licence + metrics pass, one icon variant, splash/shortcuts/strings, licences screen + `LICENSE.txt` exclusion fix | 2–3 | A (metrics need an APK) |
| E | **Recon** (§5): scheduling, secure-card session, page capture, fixture rebuild/scrub + goldens, rules sourcing, ToS reading, session/lockout measurement, public-source verification | 3–5 | Friend's availability (calendar time, §11) |
| F | **Login + auth safety** (E1): captcha UX, session restore/expiry, backoff/circuit breaker, WebView fallback | 3–5 | E |
| G | **Timetable + attendance (totals) + profile** (E3/E2/E9): parsers from fixtures + screen adaptation + drift guard/freshness | 4–7 | E (per-page branches §4a may cut scope) |
| H | **Marks + results** (E4/E5), only if scheme/scale sourced | 4–7 | E; cut/hidden if unsourced |
| I | **Fees + notices/exams** (E6/E7/E8) as recon allows + P1/P2 public PDFs/calendar if verified | 3–6 | E |
| J | **Device testing**: real-device pass (friend's phone), font scale/OEM fonts, captcha + session-expiry flows, offline/stale states, screenshot-diff vs upstream | 3–5 | F–I; friend's device (§11) |
| K | **Distribution** (§7/F16/F23): D2 name decision, Play listing, Data Safety + privacy-policy URL, credential-collection rationale, closed-testing setup, sideload fallback + update check | 3–5 focused **+ closed-test calendar duration** (tester count/duration requirements verified at submission time; budget weeks of calendar, not days) | D2; Play account state |
| L | **Release engineering** (F31): targetSdk set to Play-current requirement, versionCode bump discipline, keystore custody + backup, update channel, ABI decision | 1–2 | K |
| | **MVP total (A–L)** | **35–60 focused days** | |

Sum check: min 2+6+1+2+3+3+4+4+3+3+3+1 = 35; max 4+9+2+3+5+5+7+7+6+5+5+2 = 60.
**Calendar time**: at ~3 focused days/week that is **~12–20 weeks**; at 5/week,
~7–12 weeks — plus recon scheduling and Play closed-test duration, which are
calendar-bound, not effort-bound. If that total is unacceptable, the honest lever
is cutting H/I scope or theme/design fidelity, not compressing the estimates.
Post-v1 allowances (not in total): per-lecture attendance +2–3 d, inbox/widgets/
background sync +3–5 d (gated §5), PYQ +5–8 d (incl. provenance/hosting), theme
packs/Theme Studio restore +3–6 d, BoltFFI rename phase +2–4 d, PDF-parsing branch
if forced +3–5 d, mock-rework allowance if §3c cap is exceeded +20% on F–I.

**Permissions strip list (F23)** — each justified in writing or removed in package C:
calendar read/write, DND access, foreground service, promoted notifications, boot
receiver (all inherited; none needed by the MVP as cut). Firebase Messaging and
Play in-app-update dependencies removed with them; the sideload update check (K)
replaces Play-update if distribution is sideload/closed-track, so users never
strand on broken parsers (F31).

**Release checklist (F31)**: targetSdk explicit (Play enforces recent target API;
Kotlin Toolchain default unstated — set it, don't inherit it); versionCode
monotonic bump per release with versionName scheme; release keystore custody +
offline backup (losing it ends Play updates for that applicationId); update channel
per distribution path; **ABI decision with numbers**: armeabi-v7a doubles native
build cost — keep for release only if the MITAOE user base plausibly includes
32-bit devices, else arm64-only and say so in the listing.

## 10. Risks, posture, threat model

1. **Captcha/session/lockout** (§5) — the product's central risk. Mitigated by
   base-case design, hard auth rules, gated sync. Residual: if sessions are very
   short and single-session, the app is a cached viewer with manual refresh —
   still useful, but marketed as exactly that.
2. **ERP shape + unsourced rules** (§4) — mitigated by recon gating, per-row
   branches, UNVERIFIED labelling, config-owned numbers, ERP-printed values.
3. **Terms/college policy (F22).** Posture, written down: unofficial, student's own
   login, captcha solved by the student, read-only, human-rate cache-first
   fetching, on-device only, no write-back, no credential server, no automated
   solving, no marketing around the college. Recon includes reading
   MasterSoft/MITAOE terms. **If asked to stop**: comply first, then discuss —
   distribution (Play/sideload) can be paused by Kunal within a day; the response
   plan and who speaks for the project (Kunal) are decided before release, not
   during an incident.
4. **Play policy (F23).** Credential collection for another service + college name
   = impersonation/deceptive-behaviour review risk, Data Safety declarations,
   closed-testing requirements for new personal developer accounts. Priced in §9K;
   sideload fallback exists so a rejection is a channel change, not project death.
5. **Wrong numbers (F24).** Drift guard, freshness stamps, ERP-printed preference,
   semester-rollover handling, "open ERP" escape hatch on every data screen.
   Support answer for "app shows wrong attendance" is always "portal wins; here's
   the stamp" (§11).
6. **Threat model (F26).** Sealed password protects at rest; unlocked/rooted
   device or compromised build exposes the ERP credential — stated on the login
   screen. Biometric gate for credential use: decide in package F (owner: Kunal;
   default on if platform support is clean). Backup/transfer rules
   (`data_extraction_rules.xml`, still commenting about VTOP/Gmail tokens) are
   re-audited in Phase 1 against what the app actually stores (cookie jar, cache
   JSON with marks/fees) — credentials/session excluded from backup. Logs:
   JSON-lines logs + `logs-pull` must never contain credentials, cookies, or page
   HTML; developer module absent from release (§2a). Demo mode labelled (§3c).
7. **Prune/toolchain/CI** (§8) — Phase 0.5 gate, measured latency, Gradle exit
   costed. No local compile remains a real constraint, priced in §9.
8. **Fixture leak** (§5 protocol + playbook, F25).

## 11. Ownership and maintenance model (F21)

The maintainer is a student at **another college** (Kunal, VIT-AP); the MITAOE
user/tester is **one friend** with the live login and device. That dependency is
now named instead of assumed away:

- **Roles**: Kunal — maintainer, release/distribution owner, D1/D2 decision owner,
  support triage. Friend — recon participant, fixture capture (secure-card, own
  account), device testing, first reporter when the ERP changes. No one else holds
  credentials; no credential is ever shared with Kunal or any agent.
- **ERP drift**: MasterSoft updates/semester rollover/fee-head changes will break
  parsers at the worst times (results/fees weeks). Fix loop: friend reports →
  friend captures new page under §5 protocol → parser fix + golden → CI → release.
  Expected turnaround is days, and the app must degrade (drift guard, staleness,
  open-ERP link) rather than mislead in the meantime. There is no SLA; the listing
  and About screen say so plainly.
- **Upstream sync policy**: copy-first means no merge path. Policy: **freeze** —
  upstream fixes are cherry-picked manually only for security/correctness issues
  that affect kept modules; no routine re-copy. Divergence is accepted and
  recorded when a port is skipped.
- **Support load**: channel + owner named before release (Kunal; repo issues or
  a stated contact). Invite-only/closed growth vs public release is D2's call —
  public means public support load, chosen deliberately.
- **Pause/kill criteria**: if the friend graduates/loses interest and no MITAOE
  tester replaces them, or the college/Play requires cessation, or maintenance
  exceeds Kunal's available hours for a full semester — pause distribution, leave
  the repo + last APK with honest status, and tell users. An unmaintained app
  showing stale fees is worse than no app.

## 12. Revision log — finding → change (red-team loop 1)

All 31 findings addressed: fixed in plan, or gated as a named decision with owner.

| ID | Sev | Change made |
|---|---|---|
| F1 | blocker | §3a/§4: types/scope provisional, per-E-row failure branches, recon gates scope not just parsers |
| F2 | blocker | §4: IA/MSE/ESE, 75%, condonation, grade scale/formula, backlog labelled UNVERIFIED, config-owned, calculator/planner hidden until sourced |
| F3 | major | §4a E2: totals-only MVP, per-lecture as separately priced post-MVP upgrade |
| F4 | major | §4 identifier gate: no reg-no→PRN rename until recon; login format help |
| F5 | major | §3a preference order HTML > print > XHR/JSON > PDF, with rationale + PDF budget line |
| F6 | blocker | §5: captcha-present base case, captcha UX Phase 2, E11/E12 downgraded/gated, automated solving ruled out with reasoning |
| F7 | major | §5: session lifetime/idle/concurrent-session measurement in recon; degraded mode designed now |
| F8 | blocker | §1.5/§5 hard auth rules: no retry without user, backoff + circuit breaker, password-change detection, lockout established without probing |
| F9 | blocker | §8 Phase 0.5 green-CI-as-is gate before strip/rename; §0/§8 facts corrected (2 workflows, `libvmate_ffi.so`, 14+1 crates) |
| F10 | major | §8 toolchain bet stated, Gradle exit 5–10 d, local-build story as open decision, CI-only iteration repriced |
| F11 | major | §2c: BoltFFI rename own phase + bindings-diff gate; `vmate_ffi` kept until then; diagram shows current names |
| F12 | major | §0/§2d: residue corrected (54→55 `.kt`, ~405 files), grep-based rename audit, `mise.toml` stale tasks listed; credit links already fixed by coordinator, noted done |
| F13 | minor | §8: detekt mise task fix + `@ios` inputs dropped/justified, first detekt run in Phase 0.5 gate |
| F14 | minor | §8: CI latency measured at Phase 0.5, arm64-only debug + boltffi caching evaluated |
| F15 | major | §6/§7: font swap in Phase 1 (file + licence + credit + metrics pass); "same design" unclaimed until landed |
| F16 | major | §7 gate D2: name/distribution decision + fallback name + sideload plan before Play upload; disclaimer on login screen |
| F17 | major | §7: licences screen + asset inventory, `META-INF/**/LICENSE.txt`/`AL2.0`/`LGPL2.1` APK stripping fixed, captcha/CA/mess assets deleted, About credit verified in APK; README credit fix already done by coordinator |
| F18 | minor | §7: one icon variant for v1, coupled-change scheduling, outing/mess surfaces removed Phase 1 |
| F19 | major | §2a true MVP cut list + post-v1 re-entry criteria; every kept module justified |
| F20 | major | §2c gate D1 (owner Kunal, before Phase 1): delete vs freeze-and-exclude; interim state named; docs aligned in same change |
| F21 | major | §11 ownership model: maintainer at another college, friend dependency, fixture/triage roles, upstream freeze policy, pause/kill criteria |
| F22 | major | §5 recon includes ToS/college-policy reading; §10 posture + stop-request response plan |
| F23 | major | §2/§9C/K: invite/consent/Firebase/Play-update/permissions strip list; Play-policy workstream priced incl. closed testing |
| F24 | major | §1 principles: drift guard, freshness stamp, ERP-printed preference, semester-rollover, open-ERP escape hatch |
| F25 | blocker | §5 fixture protocol: structural rebuild preferred, scripted redaction + second-person grep, other-students' data ban, leak playbook |
| F26 | major | §10 threat model: rooted/unlocked limits on login screen, backup-rules re-audit, logs/developer-module removal, demo labelling, biometric-gate decision |
| F27 | major | §9 single bottom-up table, sum shown (35–60 focused days), calendar time stated, recon/scrubbing/device/closed-test priced |
| F28 | major | §4b: public sources verify-before-commit; PYQ cut from v1; "~5,795 papers" withdrawn as unsourced |
| F29 | major | §3c mock-first capped at shell/design proof; screens after fixtures; rework allowance stated |
| F30 | minor | §0 mechanically recounted + date-stamped (1,139 files, 2 workflows, 55 `.kt`, 8 registered themes, app 59); README correction scheduled Phase 1 |
| F31 | minor | §9 release checklist: targetSdk, versionCode discipline, keystore custody/backup, update channel, ABI decision |

Checklist coverage: all 26 items of PLAN-REVIEW's revision checklist map to the
rows above (Phase 0.5=F9; facts/README=F12/F17/F30; captcha=F6/F7; auth=F8;
branches=F1/F3; rules/identifier=F2/F4; API order=F5; server crates=F20; MVP=F19;
toolchain/CI=F10/F14; BoltFFI=F11; font=F15; name/distribution=F16; licences=F17;
strip/Play=F23; drift=F24; fixtures=F25; threat model=F26; ToS=F22; estimate=F27;
PYQ=F28; mock cap=F29; ownership=F21; release=F31; detekt=F13; icon=F18).

**Explicitly accepted risks** (not fixed, owned): CI-only development with no local
compile (owner Kunal, repriced §9); upstream freeze/divergence (§11); degraded
manual-refresh product if sessions prove short (§5); Play rejection possible
despite preparation, sideload fallback (§7). No finding was dismissed without a
gate, a price, or a named owner.
