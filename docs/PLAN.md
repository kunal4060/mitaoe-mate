# MITAOE Mate — Plan (revised, red-team loop 1 + ERP recon loop 2 + MCP loop 3 + web second pass loop 4)

Unofficial student companion for MIT Academy of Engineering (MITAOE), Alandi, Pune.
Inspired by Vitap Mate (MIT licensed, github.com/itsAster0/vitap-mate): same design
language and same data technique, own name/branding/icon, MITAOE MasterSoft ERP data
layer built after recon. **Not a patched copy** — see the 21 Dec 2026 clarification
immediately below, which supersedes every earlier "copy-first / copy, adapt /
strip-and-patch" line in this plan. Companion docs: [DESIGN-AUDIT.md](DESIGN-AUDIT.md) (design
claims verified against clone code), [PLAN-REVIEW.md](PLAN-REVIEW.md) (critic's 31
findings F1–F31; §12 maps every finding to the change made here), SCREENS.md,
RUST-CORE.md, CI.md, ERP-DATA-LAYER.md, BRANDING.md, COORDINATION.md,
[LIFECYCLE.md](LIFECYCLE.md) (continuity design: semester/session rollover
+ archiving, backlog/revaluation history, parser drift, app updates,
cache migration, account switch, graduation/alumni, maintainer succession;
proposed hooks and open decisions L1–L10 there — it does not decide D2).

> **INSPIRATION, NOT PATCHED COPY (Kunal clarification, 21 Dec 2026).**
> Do **not** copy Vitap Mate code and patch its connections to MITAOE.
> Take **inspiration** from Vitap Mate's code and design, and **write
> the code ourselves, properly**. The one copy approval that remains is
> **design/themes**: `design/`, the Expressive theme and theme packs,
> design primitives/tokens/motion may be copied (MIT licence + credit
> retained, §7). **Logic, data layer and screens are written clean for
> MITAOE** — MasterSoft page shapes, MITAOE names and rules — not
> patched ERP code. The already-copied non-design tree is reference /
> scaffold evidence only: read it to learn how upstream solved a
> problem, then write our version; do not repair its dangling
> connections (dead server/OTP/Gmail/VTOP wiring, rename residue, tests
> failing in code we do not want) to make it compile. **Where copied
> code causes dangling churn, delete it and rewrite fresh** — a green
> build achieved by reviving unwanted upstream logic does not count.
> Build/CI configuration may be reused as scaffold only where it does
> not drag app logic with it; config referencing dead modules is
> rewritten clean, not patched task by task. Effort is re-priced for
> rewrite-vs-strip in §9: **v1 40–67 focused days** (was 37–61 under
> copy-adapt-strip), because clean screens/core cost more to write
> than adapting copied ones, partly offset by deleting wholesale
> instead of pruning/patching. This is only affordable because the
> clean core is deliberately **narrower** than upstream — MITAOE
> read-all needs only, no attempt to replicate ~225k LOC or
> `mmate-core`'s breadth; replicating upstream breadth clean would
> invalidate the §9 estimate entirely.
>
> **ERP RECON DONE (21 Dec 2026, loop 2).** Real MasterSoft ERP mapped
> (`mitaoe.mastersofterp.in`, session-encrypted paths, page-spec navigation):
> Academic (Online Payment + Online Payment Hostel — payment pages,
> OUT OF SCOPE per the no-payment decision below — Student Complete Detail,
> Student Information, Course Registration, Feedback, OD Apply), Examination
> (Revaluation, Backlog Reg, Re-Medial Reg, EXAM REGISTRATION, Admit Card),
> Administration (Grievance). **No library, mess or transport ERP module
> exists — dropped permanently as ERP features** (public surfaces: loop 4). §4 is now the recon-verified feature map (E1–E24);
> rows still marked UNVERIFIED are listed there explicitly. Kunal's scope
> call: **all ERP data into the app — jitna le sakte hain utna sab** — v1 is
> read-all; writes (OD apply, grievance, feedback, registrations) are
> read-first, write-later with two-step confirm (write sequencing superseded 22 Dec, §4d); **no payment in app**
> (Kunal, 21 Dec 2026, like Vitap Mate) — fees read-only only (§4d). No credentials, login or real
> student data are recorded in this doc.
>
> **MCP SERVER: YES (21 Dec 2026, loop 3).** Kunal asked whether an MCP
> server like Vitap Mate's will also be made — it will (§4e). Same Rust
> core, read-only tools first, writes later and off by default, no
> payment in app or via MCP. It is phased **after** the core app data layer works
> (parsers verified against the real ERP) and priced separately in §9 —
> it does not enter the v1 read-all total (40–67 focused days) and does
> not block v1. The v1 app itself stays phone-only with no backend; MCP
> is an opt-in surface beside it, local-stdio first (§4e, gate D3).

> **NO PAYMENT IN APP (21 Dec 2026, Kunal).** Do not copy/build the
> payment part — exactly like Vitap Mate, which does not do payments. No
> Online Payment / Online Payment Hostel flows, no HDFC gateway, no
> Pay Now / pay button, no payment WebView — in the app or via MCP.
> Fees **read-only display stays** (total/paid/balance/due/instalments/
> fine as printed). The ERP payment pages exist (recon fact) but are
> **OUT OF SCOPE — not parsed, not navigated to**. This supersedes every
> earlier WebView/HDFC payment-handoff line in this plan (§4d).
>
> **WEB SECOND PASS (21 Dec 2026, loop 4).** Public-web findings are now
> folded into §3b/§4b/§9 (package Q, post-v1, not in the v1 total):
> calendar events, MSE timetable parser, fee calculator, contacts hub,
> alumni jobs, currency-checked mess menu, clubs and PYQ/notes links are
> ready to build from verified public feeds. This corrects loop 2's
> shorthand: library/mess/transport have **no ERP module** (still true),
> but mess/transport have public-web surfaces (§4b) and the library OPAC
> must **not** be embedded (IP-only HTTP). PYQs are no longer "cut /
> unsourced": the GitHub org `mitaoe` pyqs repo (5,795 papers) is the
> source, deep-link only with permission/credit. Exam dates are never
> hard-coded (calendar-vs-timetable MSE conflict, §3b).

> **22 DEC 2026 UPDATE (supersedes stale lines below where they conflict;
> full log in `docs/COORDINATION.md`).** Real-structure analysis landed
> (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`): menu **20+5** (+3 singles,
> 3 payment labels excluded), Student Complete Detail **11 tabs**,
> registry **22 active pages** (`marks_details`/`disciplinary`/
> `revaluation_details` disabled — no real page; delete-vs-keep is
> Kunal's pending call). Assumption order (08:53): no parser work on
> guesses — audit stands at 19/158 confirmed, 45 contradicted, 94
> unverified. Captcha (08:20): **auto first** (max 1 auto attempt per
> login, confident+calibrated pre-fill, student reviews/submits),
> manual permanent fallback, no retry/lockout loop; calibration
> pending (`AUTO_CAPTCHA_CALIBRATED = false`). Writes pulled forward:
> OD apply app-submit clear (09:05) and write seams built on
> form-discovery for the other actions — **asli submit sirf Kunal ke
> order pe**, payment never. Profile-photo pattern seam added (08:59;
> fetch gated on real-structure checklist). Data layer: cache I/O,
> sync sweep, fees/notices FFI and MCP cache-backed reader done;
> exact remaining gaps in `docs/DATA-LAYER-BRIDGE.md`. Real login
> still hard-disabled/demo-only. Phase status at a glance: §9 table
> preamble. Nothing below marked done is done unless that table (or
> COORDINATION evidence) says so.

> **22 DEC 2026 STATUS SYNC (push `26aeb11b`; supersedes stale status
> lines below where they conflict; full log in `docs/COORDINATION.md`).**
> Latest push **`26aeb11b`** is in; **App Build #65 and Rust Check #32
> are RUNNING on it — not green, not red, no result claimed** until
> they finish (per-head green still required; last evidenced green
> baseline remains App #60 / Rust #27, §0/§9A). **Parser real-structure
> work is done**: parsers are now written/fixed against the real ERP
> structure record (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md` — menu
> 20+5, Complete Detail 11 tabs, registry 22 active pages,
> `marks_details`/`disciplinary`/`revaluation_details` disabled as
> no-real-page), not against guessed shapes. That closes the
> parser-fix work; it does **not** by itself tick the assumption
> audit (`docs/REAL-STRUCTURE-ASSUMPTIONS.md`) or verify a live
> session — ticks still need real-structure evidence, and real login
> stays hard-disabled/demo-only. **Write seams are done**: OD apply
> plus the other write actions (grievance, feedback, course/elective
> + exam/improvement registration, bonafide, scholarship, branch
> change, document upload, hostel leave, assignment upload) are
> built on form-discovery — served form verbatim, confirmation
> summary, one confirmation = one POST, unknown outcome never
> retried, read-back, demo submit disabled, mock-tested.
> **Asli submit sirf Kunal ke order pe**; payment never, fees
> read-only (unchanged). **Remaining capture list (read-only capture
> only, submit nothing):** each write form's real capture checklist
> (`docs/OD-APPLY-CAPTURE-CHECKLIST.md`,
> `docs/FEEDBACK-WRITE-CAPTURE.md`, `docs/GRIEVANCE-WRITE-CAPTURE.md`,
> `docs/REGISTRATION-WRITE-CAPTURE.md`,
> `docs/ASSIGNMENT-UPLOAD-CAPTURE.md`, `docs/HOSTEL-LEAVE-WRITE.md`,
> `docs/WRITE-ACTIONS-CAPTURE-22DEC.md` — bonafide/scholarship/
> branch-change/document-upload), profile-photo checklist
> (REAL-STRUCTURE-ASSUMPTIONS §26; fetch stays gated), captcha
> calibration samples (≥200 labelled, enable bar ≥95% exact /
> ≥99% submitted; `AUTO_CAPTCHA_CALIBRATED = false` until then),
> session-lifetime/lockout/identifier measurement, a verified
> non-payment hostel-fees read source (E8), assignment detail beyond
> the dashboard count (E17), and Result/Marks shapes once the ERP
> posts them (E6). **Pending decisions — flagged only, NOT decided
> here (owner: Kunal; full table in COORDINATION "Open decisions"):**
> D2 name/distribution, D3 MCP
> hosting/credential custody, delete-vs-keep for the 3 disabled
> no-real-page specs, backup/data-extraction scope,
> themes in v1, Wrapped, font, Play in-app update, biometric gate,
> generic ERP portal link / WebView payment navigation,
> local-build machine, crate-naming confirm, signing-key custody +
> ABI set, icon colour variants, and the LIFECYCLE L1–L10 register.
> Nobody settles any of these by drift.

> **23 DEC 2026 CURRENT TRUTH (supersedes every demo-only /
> hard-disabled status line below, incl. the 22 Dec blocks above and
> §0/§9 status rows as originally written).** **Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is uncalibrated/off; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth.
> **D1 (legacy server crates) is settled — leave as-is** (Kunal,
> 23 Dec 2026 01:25 IST, "chhod de"): not pending delete-vs-freeze;
> do not spend work removing them or re-raise it. Dated D1-pending
> entries below are history. **targetSdk is likewise settled — pinned
> 37** (`app/module.yaml:41`, minSdk 28, compileSdk 37.1); dated
> "targetSdk unset/undecided" lines below are history, not a pending call.
>
> Live-session sitting verification (manual captcha, student-present)
> is still the proof step — wiring done is not a live-session claim.
>
> **Post-wiring update (23 Dec 2026, local tree — not pushed):** the
> 11 implemented pages (Dashboard, Exam registration, Registered
> courses, Placement, Mentor, Grievance, Feedback, Student detail,
> Admit card, Assignments, OD) now have their bridge converters,
> cached/fetch accessors and watch rows done, so real-account data and
> the labelled demo bundle read through the same watch → envelope →
> record path. Demo seeding covers the bundle's **26 keys** (demo
> namespace + demo owner stamp only, never a real account's cache).
> Demo-vs-real judgement is the **predicate-guarded multi-identity**
> rule everywhere it is judged: any real identity in either slice wins,
> blank/padded identities judge nothing, and the standing/demo signal
> counts only when nobody is named — demo data must never render under
> a real identity, or vice versa. The **exam-fee guard** is in:
> "Apply for Exam Fees" (and its spelling/route variants) is refused
> everywhere Online Payment is — menu, search, recents, navigation,
> external open and form submit — while read-only Fees Details / Exam
> Feedback stay listed; **payment never, fees read-only** (unchanged).
> **Security F1/F2 fixes are in.** Theme packs carry their Material 3
> **Fixed** colour roles (identical in light/dark/pure-black, per the
> M3 definition) and per-pack **icon** overrides; whether themes /
> Wrapped ship in v1 is still Kunal's pending decision, not settled
> by this work. Local test snapshot (23 Dec 2026, pre-push tree; counts only, not a green claim): Kotlin 906/848/58 discovered @Test methods; mmate-core demo-filter 24, erp_recent 22; last recorded full mmate-core run 442 pass / 1 fail — failing test, run time and command not recorded, and no re-run is recorded after the 05:48 IST erp_recent.rs/demo.rs edits, so treat the 442/1 figure as stale until re-run. Manual captcha only; auto-captcha uncalibrated. No push, CI-green or APK claimed for this state. Those proofs
> come only after the branch is pushed and CI runs on that head, and
> live ERP proof still needs the student-present manual-captcha
> sitting. Pending decisions stay pending (flagged, not decided):
> backup/data-extraction scope, D2 name/distribution, D3 MCP
> hosting/credential custody, themes/Wrapped in v1 (full register in
> docs/COORDINATION.md "Open decisions").

**Revision stance (21 Dec 2026).** The first draft planned around two unknowns as if
retired: MasterSoft's actual login/data shape, and whether this renamed tree compiles
at all. Neither is retired. This revision therefore (a) treats a **captcha-present,
possibly short-session ERP as the base case**, not a footnote; (b) labels every
unsourced academic rule **UNVERIFIED** and gates scope/types/effort on recon; (c)
inserts a **green-CI baseline (Phase 0.5) before any excision/rewrite** (redefined by the inspiration clarification above: toolchain proof on the design copy + a minimal clean skeleton, never green-at-any-cost on the copied logic tree); (d) cuts a true
MVP instead of replicating ~225k LOC; and (e) re-prices effort bottom-up, including
work the first draft left unpriced (excision/rewrite, recon, fixture scrubbing, device testing,
Play closed testing). Where a decision is not the plan author's to make, it is named
as a decision gate with an owner — not silently assumed.

## 0. Verified starting point (21 Dec 2026; code-truth recount round 4, shard 84 — counts churn hourly, re-count before quoting)

> **Build truth at 21 Dec recount (history; superseded by 23 Dec current
> truth above): demo-only.** Real ERP login was hard-disabled
> (`features/login/.../LoginScreen.kt`, `core/.../DemoGate.kt`, shell fail-closed
> gate): no username/password field, no ERP session, only the labelled demo
> account. (21 Dec snapshot; 22 Dec: registry 22 active pages, bridge/cache/sweep/MCP-reader landed — §9 status table.) `erp-proto` parsers over **mock** fixtures,
> `public-proto` (line-format parsers over mock fixtures) and `mmate-mcp`
> (stdio, real-cache `CacheCore` + labelled `--demo` mock, §4e) exist, but none is wired to a real ERP
> session; `mmate-core` depends on `erp-proto` only for its excluded-payment
> labels. Fees/Notices/OD/Admit-card screens exist on demo data;
> placement/holidays/assignments/mentor/grievance/feedback/hostel-fees and
> the six public-feed screens do **not** exist as modules yet. Widgets (3),
> all 8 theme packs + Theme Studio, Wrapped, the developer module
> (debuggable-gated, compiled in) and Play in-app update are all still in
> the tree/build — the cuts below are targets, not current state. The ERP
> WebView (`erp`, route-only, unavailable in this build) already actively
> blocks payment pages/actions (`ErpPaymentGuard.kt`). Counts below are a
> snapshot; parallel work lands daily, so re-count before quoting.

| Fact | Value |
|---|---|
| Upstream clone audited | `~/workspace/mitaoe-mate-analysis/repo`, git HEAD `935395e`, v3.2.9 (versionCode 3002900), 1,413 tracked files, ~233,683 text LOC |
| This repo (`~/workspace/mitaoe-mate/`) | **~1.24k files on disk** excl. `build/`+`rust/target/`+`.git` at round-4 recount (~515 `.kt` / ~95k LOC, 417 `.rs` / ~198k LOC; parallel shards land hourly, so treat every count here as a dated snapshot and re-count before quoting). Package renamed `vitapmate` → `mitaoemate`, `applicationId: com.mitaoe.mate`, versionName `0.1.0`, versionCode 1, minSdk 28, compileSdk 37.1, **targetSdk pinned 37** (`app/module.yaml:41`, settled; F31), iOS app dropped, `app/res/font/google_sans_flex.ttf` dropped (§7), LICENSE holder line verified/restored (see §7) |
| Workflows | **Four**: `.github/workflows/android-build.yml` (App Build), `.github/workflows/rust-check.yml` (Rust Check), `.github/workflows/maintenance.yml` (manual fmt/lock refresh), `.github/workflows/ios-build.yml` (flag-gated iOS compile proof, OFF by default — `IOS_ENABLED` repo variable / manual dispatch; no iosApp target, v1 stays Android-only) |
| Rust workspace | **17 workspace crates** (`rust/Cargo.toml` members: the 14 legacy crates convex-client, mmate-shared, page-proto, erp-analytics, page-client, mmate-server, erp-engine, erp-mcp, page-proof, erp-verifier, backup-proto, mmate-domain, mmate-core, mmate-ffi, **plus the 3 new MITAOE crates `erp-proto`, `public-proto`, `mmate-mcp`**). Nothing legacy has been renamed in `rust/` yet |
| FFI library name | **`libmmate_ffi.so`** today (mise.toml, boltffi.toml, CI.md all grep this name; generated bindings are `MmateFfi*.kt`). `libmmate_ffi.so` / `mmate-ffi` are future names, gated to their own phase (§8, F11) — this plan no longer describes them as current |
| Rename residue | **56 `.kt` files** mention mitaoe/erp (case-insensitive) at round-4 recount; **423 files tree-wide** (427 incl. `backup`). Earlier 54/55 `.kt` / ~405 figures were the revision-time count. The first draft's "14 `.kt` files" was wrong by ~4× (F12). "505 `.kt` files renamed" is not evidence the rename is correct; §2 defines a grep-based audit |
| Credit links | The rename had corrupted attribution (`itsAster0/mitaoe-mate`, a non-existent repo) in README and `shell/.../UpdatesScreen.kt` (`ContactLinks.kt` no longer exists). README is fixed: it now credits [Vitap Mate](https://github.com/itsAster0/vitap-mate) (README Credits). The in-app licences screen now exists with a Vitap Mate MIT entry; built-APK verification of the About/licences credit is pending CI (§7, F12/F17) |
| Themes | **8 registered theme packs** = Expressive (default) + 6 copied packs (cyberpunk, holiday, liquidglass, notebook, nothing, retropixel) + BuiltInExtras. "6 themes" / "7 presets" elsewhere mean subsets of this; this plan says "8 registered" when it means all of them (F30) |
| `app/` size | 62 files at round-4 recount (the §2 table's earlier "61 / 3,186" mixed counts; LOC figures in §2 are upstream HEAD text LOC, file counts are this tree — do not add them together) |
| ERP recon | **DONE (loop 2).** Menu/dashboard/Complete-Detail tabs mapped (§4); session-encrypted paths + page-spec navigation confirmed. Still UNVERIFIED: captcha/session-lifetime/lockout mechanics, identifier name (PRN vs roll), SGPA/grade scale (Result/Marks pages exist but were empty), IA/MSE/ESE scheme, assignment detail beyond dashboard count. **No credentials held or used from chat; no real data in docs/fixtures** (§5) |
| Local build | GitHub Actions is the compiler (§8, docs/CI.md). Update 22 Dec: green baseline evidenced — App Build #60 SUCCESS (`e3423642`), Rust Check #27 SUCCESS (`f18a8feb`), debug APK uploaded (COORDINATION green-baseline record). That is Phase 0.5 toolchain proof, not v1; later heads need their own green runs, recheck before quoting. Latest push `26aeb11b`: App Build #65 + Rust Check #32 RUNNING at status sync, result not yet evidenced |
| Public web (second pass, 21 Dec 2026) | Only 2 subdomains found (**verified**): `moodle`, `alumni` (alumni has a public jobs feed with salary bands). No public results/exam-form/fee/placement/transport portals, faculty directory or class timetable (**verified** absence in search) — ERP is the route (**inferred**). Detail + guards in §3b/§4b |
| README drift | Fixed: README now states the demo-only status and timetable-first design language; it no longer claims a today-first home or attendance rings (F30) |

Corrections to the README's shorthand, verified in code (full detail in DESIGN-AUDIT.md):

- **There is no Home screen.** Timetable is the landing tab (`shell/.../Nav.kt`:
  `defaultNavTabs = listOf("timetable", "attendance", "more")`, initial route =
  `navTabs.first()`). "Today-first home" in the README means the timetable agenda.
- **There is no big attendance ring.** Attendance % sits in a **62dp cookie badge**
  (`features/attendance/.../CourseCard.kt`, `Modifier.size(62.dp)`), shape morphing
  by standing: Cookie9Sided = Safe, Sunny = Edge, Burst = Below, Circle = NoClasses.
  (Standing labels themselves depend on the UNVERIFIED threshold, §4/F2.)

## 1. Architecture — Rust is the app, Kotlin is the shell

Same split as upstream, taken as inspiration: the ERP-specific surface
is a small, well-isolated fraction, so a clean MITAOE-only core stays narrow (§9). **Names below are today's names**;
renames (`erp-*`, `mmate-*`) happen only in their gated phases (§2/§8).

```
┌─ Kotlin / Compose shell (Android only; upstream iOS dropped) ─────────────┐
│ app/      MainActivity, splash, widgets host, background sync, tiles      │
│ shell/    nav, floating pill bar, More, inbox (post-v1), onboarding       │
│ design/   design system + theme-pack plugin contract (108 .kt, 109 files) │
│ themes/   6 copied packs + Expressive + BuiltInExtras = 8 registered      │
│ features/ one module per screen; features never depend on each other      │
│ core/     Kotlin data/platform layer: AppStore, PageState, host ports     │
└──────────────────────────────┬────────────────────────────────────────────┘
                    BoltFFI 0.32.1 (JNI, zero JNA), generated Kotlin bindings
                    (MmateFfi*.kt, libmmate_ffi.so — until the F11 rename phase)
┌──────────────────────────────┴────────────────────────────────────────────┐
│ rust/  Cargo workspace, 17 members today (14 legacy + 3 new MITAOE)      │
│   erp-proto      NEW member: sans-I/O MasterSoft parsers (provisional)     │
│   page-proto / erp-analytics / page-client   upstream; replaced, not      │
│                    renamed in place (RUST-CORE §4), deleted last           │
│   mmate-domain / mmate-core / mmate-ffi       copied reference only;       │
│                    replaced by clean-written mmate-* (Phase 1–2)         │
│   8 server/backend crates                    D1 settled: leave as-is (§2c)│
└───────────────────────────────────────────────────────────────────────────┘
```

Target shape after excision/rewrite + recon (not current state): `erp-proto`, `erp-analytics`,
`erp-client`, `mmate-domain`, `mmate-core`, `mmate-ffi` — 6 **app** crates, plus
post-v1 `mmate-mcp`/`mmate-engine` (§4e; a verifier only if its proof pattern
is feasible), which the phone never depends on. Getting there is Phases 1–2
(the old F11 rename phase is deleted, §2c), priced in §9.

Principles:

1. **Authenticated session + page parsing, no official API.** The app logs in to
   `mitaoe.mastersofterp.in` with the student's own credentials, keeps the session
   cookie jar, fetches the same pages the portal serves, and parses them in Rust
   (sans-I/O: pure `&str -> Result<T>`, fixture-tested). Upstream proof this shape
   works: `rust/page-proto` + `rust/page-client` against ERP. **But the login is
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
7. **MCP is a second consumer of the same core, not a second data layer.**
   `mmate-mcp`/`mmate-engine` (§4e) reuse `erp-proto`/`erp-client`/
   `erp-analytics`/`mmate-core` exactly as the phone does — same parsers,
   same cache/freshness/drift rules, same auth-safety hard rules. No
   MCP-only scraping path, no raw session ever handed to a client, and
   no ERP password server-side by default. Local stdio on the student's
   own machine ships first; any hosted remote is opt-in and gated (D3).
8. **"What changed" inbox is post-v1, not a v1 promise.** The diff machinery
   (upstream `changes_diff.rs`, `shell/.../Inbox.kt`) is good code, but its value
   depends on sync freshness, which depends on unmeasured session lifetime. It
   re-enters only when §5's session measurements justify it (§4 MVP cut, F19).

## 2. Module layout — copy (design/themes only) / write clean / drop, and the MVP cut

Upstream sizes are text LOC at HEAD `935395e`. Tree today: ~293k LOC of
`.kt`+`.rs`, 30 modules in `project.yaml`, all still compiling into every CI build —
including modules this plan drops. **Every kept module needs a named MITAOE-student
reason, not "upstream has it" (F19).**

### 2a. MVP re-scoped on real data (loop 2): read-all v1; writes pulled forward 22 Dec

Kunal's call — all ERP data into the app — plus recon showing the data
actually exists, re-scopes the old "true MVP" cut. **v1 = read-all**:
login/session + dashboard widgets + timetable (code-only) + attendance
(subject table, date-wise PRESENT/ABSENT/OD popup, app-side 75% line) +
internal marks (component popup) + Result/Marks (empty-state until ERP
posts) + academic fees + hostel fees (both read-only display, §4d) + notices/news + exam TT/registration
status/admit card + Complete Detail (11 tabs; no revaluation/disciplinary/marks-details page exists)
profile tabs + Course Registered + OD records + placement + holidays +
assignments count + mentor-mentee + grievance history + feedback status +
Open-ERP WebView. That is E1–E20 + E24 in §4a, read-only.
**Writes (pulled forward 22 Dec, §4d update)**: OD apply + other write
seams on form-discovery — confirmation summary, one confirmation = one
POST, read-back; asli submit sirf Kunal ke order pe. **No payment in app**
(Kunal, 21 Dec 2026, like Vitap Mate): fees are read-only display only;
the ERP's Online Payment pages are OUT OF SCOPE — not parsed, not
navigated to (§4d).

| Cut / deferred | Why | Re-entry criterion |
|---|---|---|
| Library, mess, transport **as ERP features** | **No such ERP module (recon-verified)** | Permanent drop as ERP features. Public-web surfaces are separate (§4b, loop 4): mess menu (currency-checked), PMPML transport info; library OPAC **not embedded** (IP-only HTTP) |
| Outing pass, biometric punches | No MITAOE equivalent in ERP menu | Permanent drop (OD Apply is the real flow, E14) |
| 6 copied theme packs + Theme Studio | Surface through every rename; Expressive carries design | v1 shipped + maintainer budget |
| Widgets, change inbox, background sync (E21–E23) | Session lifetime still unmeasured | Measured session ≥ ~24 h, lockout policy known |
| Payment (Online Payment / Online Payment Hostel flows, HDFC gateway, pay button, payment WebView) | **Kunal's decision, 21 Dec 2026: no payment in app, like Vitap Mate (§4d)**; fees read-only display stays | Only an explicit reversal by Kunal |
| Developer module in release | Data-exfiltration surface (F26) | Debug/internal only, always |
| Wrapped, coursepage-as-LMS, account/server features | No ERP LMS/server equivalent; Subjects hub replaces coursepage | Recon evidence + own approval |
| PYQs / notes | No ERP source; public source found loop 4: GitHub org `mitaoe` (pyqs 5,795 papers, cp-reminders active, notes site) (**verified**) | Deep-link only, with permission/credit; no bundling/scraping (§4b P3) |
| SGPA planner / grade maths | Result/Marks empty in recon; scale UNVERIFIED | ERP posts results + scale sourced |
| Curriculum/clubs/contacts + other public feeds | Sources verified loop 4 (§4b): 22 club cards, Equilibrium fest, contacts/alumni/calendar/fee feeds | Package Q post-v1 (§9); stale-source guards in §3b |
| MCP server (§4e) | Decided YES, but it is only as good as the parsers under it | Core data layer verified vs real ERP (G–I done); local stdio first, hosted remote only via gate D3 |

Kept-module justification: `design`, `shell`, `core`, `app`,
`features/timetable|attendance|marks|grades|exams|profile|login|settings|docs`
(docs = notice attachments/admit-card/slip viewer), `features/calendar`
(holidays + exam TT), plus new feature modules per SCREENS.md — of which
only **fees, notices, od and admitcard exist today** (demo data);
hostel-fees, placement, holidays, assignments, mentor, grievance and
feedback are not yet modules. Public-feed screens (SCREENS.md #28–33) are post-v1
package Q modules, not v1 kept modules.

### 2b. Kotlin modules

File/LOC figures in this table are **upstream HEAD sizes**, not this tree
(e.g. today: `account` is 1 `.kt` demo-only screen, `login` 3 `.kt`,
`app` ~62 files, `widgets` 11 files/10 `.kt`, `shell` 19 src `.kt`;
`features/` has 19 modules). Decisions are targets; §0 is current state.

| Module | Files / LOC | Decision |
|---|---|---|
| `design` | 106 / 9,415 | **Copy approved** (design/themes exception), font resource swapped in Phase 1 (§7/F15); any seam where design code drags app logic/data is severed and that seam written clean |
| `themes/*` (6 packs) | 34 / 14,906 | **Copy approved, cut from v1** (above). Keep in tree only until Phase 1 decides delete-vs-exclude-from-build; do not ship |
| `shell` | 22 / 3,650 | **Write clean**, inspired by upstream nav/More/onboarding; inbox post-v1; MITAOE feature list + strings from the start |
| `core` | 71 / 9,058 | **Write clean**: only the MITAOE data/platform layer (store, page state, host ports); Gmail/OTP-forwarding/mess-menu/consent/handover paths are never carried over, so there is nothing to strip (F23) |
| `app` | 59 files upstream (~62 today) | **Write clean**: own icon (one variant for v1, §7/F18)/splash/shortcuts/strings; Firebase push absent; Play in-app-update present today — keep-or-remove decision (§7) |
| `widgets` | 7 / 930 | **Post-v1 target, but 3 widgets (timetable/attendance/exams) are in the build today** on demo data; no mess widget receiver is declared (F12/F18) |
| `features/timetable` | 26 / 2,548 | **Write clean** to recon shape: Today's TT (Slot, CCode) + Class TT Mon–Sat, **code-only, no faculty/room**; course name joined from Course Registered (E13) |
| `features/attendance` | 19 / 2,399 | **Write clean**: subject table + overall % + date-wise popup (PRESENT/ABSENT/**OD**); calculator on app-side 75% config (no ERP threshold) |
| `features/marks` | 8 / 619 | **Write clean** to Internal Marks: component popup (Type, Obtained, Max) rendered generically; IA/MSE/ESE scheme still UNVERIFIED, never assumed 30/20/50 |
| `features/grades` | 24 / 1,655 | **Write clean** to Result/Marks tabs — **empty in recon**; honest empty state, SGPA/planner hidden until ERP posts + scale sourced |
| `features/exams` | 8 / 587 | **Write clean**: Exam TT (Date, Slot, CCode, Course, Sem, Reg/Backlog), EXAM REGISTRATION, Admit Card Hall Ticket (no seat-no/status column in real ERP) |
| `features/profile` | 8 / 584 | **Write clean**: Student Complete Detail tabs (Student Info, Personal, Address, Qualification, Disciplinary) + Student Information; identifier name still UNVERIFIED |
| `features/settings` | 17 / 3,048 | **Write clean, small**: Appearance + essentials; Theme Studio + Tabs editor post-v1 |
| `features/login` | 24 / 3,532 | **Write clean**: login screen inspired by upstream shape + **captcha entry UX** (§5); drop OTP sheet/Gmail forwarding/**invite gate** (F23) unless recon proves an OTP step |
| `features/docs` | 19 / 2,666 | **Write clean**: PDF viewer/list for notice attachments, admit card, registration slip |
| `features/calendar` | 10 / 732 | **Write clean**: Holiday List + Exam TT dates from ERP (E16/E10), plus public calendar events + MSE timetable parser post-v1 (P4/P5) — **never hard-code exam dates**; show source + date (§3b) |
| `features/coursepage` | 14 / 954 | **Write clean** → Subjects / Course Registered hub (credits/flags/slip, E13); no LMS files assumed |
| `features/account` | 20 / 3,318 | **Drop — never carried over** (backup/connected apps/handover are server features; no consent copy describing dead data flows is ever written, F23) |
| `features/erp` | 17 / 3,305 | **Write clean, small**: an "Open ERP" WebView escape hatch (also the F24 verify-in-portal path and F6 WebView-login fallback); never ship ERP branding |
| `features/outing` | 24 / 1,620 | **Drop permanently — never carried over**; real flow is OD Apply (E14), written clean, not resurrected outing code |
| `features/biometric` | 4 / 323 | **Drop permanently — never carried over**; no punch feed in ERP menu |
| `features/wrapped` | 20 / 3,749 | Post-v1; if revived, written clean |
| `features/developer` | 16 / 2,282 | Present today, **compiled in but debuggable-gated** (`DeveloperGate`; not literally absent from the release binary) (F26) |
| `iosApp` | — | **Dropped already.** Android-only v1 |

### 2c. Rust crates — and D1 settled: leave as-is (server crates, F20)

PLAN, RUST-CORE and COORDINATION previously disagreed (drop 8 / keep 2 deferred /
frozen pending Kunal). That disagreement is now explicit instead of papered over:

> **D1 — SETTLED, leave as-is (Kunal, 23 Dec 2026 01:25 IST,
> "chhod de").** The 8 legacy server crates stay in the tree as they
> are; do not spend work deleting or freeze-excluding them, and do
> not re-raise D1. (Historical gate wording below is superseded
> where it says D1 is still to be decided; the MCP narrowing from
> loop 3, §4e, still stands.) "Phone-only forever" is
> superseded: an MCP server **will** be made, and `erp-mcp`/`erp-engine`/
> `erp-verifier` stay in-tree as-is under settled D1, as **reference
> only** for the clean-written `mmate-mcp`/`mmate-engine` (and a
> verifier only if the session-proof pattern proves feasible, §4e) —
> not an adaptation base: per the inspiration clarification, MCP logic
> is written ourselves, with upstream read for its pattern. The v1 app
> remains phone-only with no backend either way; MCP is a post-v1
> opt-in beside it, never a v1 dependency. D1 no longer decides
> anything: all 8 server crates (convex-client, mmate-shared,
> backup-proto, mmate-server, page-proof, and the 3 MCP crates) are
> left as-is per Kunal's 23 Dec call above.
> The inspiration clarification removes "adapt the frozen crates" as an
> option either way.
> The state is named honestly: all 17 crates
> are workspace members and CI still compiles/tests server code
> (tokio/reqwest/axum surface) on every push, including an explicit
> `remote-server` feature job — but `mmate-core`'s
> convex-client/backup-proto/page-proof dependencies are now optional and
> off by default (behind the `remote-server`/`proof` features,
> `default = []`; `mmate-ffi` likewise), so the default phone build graph
> no longer includes that backend code. The legacy crates remaining
> in-tree and CI-checked stay that way under settled D1 (leave as-is);
> nobody patches these crates' connections to get CI green.
> MCP hosting/credential-custody is the separate gate **D3** (§4e),
> decided before any remote MCP work, not before Phase 1.

| Upstream crate | LOC | Target | Decision |
|---|---|---|---|
| `page-proto` | 18,481 | — (superseded by `erp-proto`) | Reference only until `erp-proto` is wired in; then delete **including captcha model/samples + Sectigo CA pem** (F17). Never patched into service; do not rename to `erp-proto` — name taken |
| `erp-analytics` | 19,694 | `erp-analytics` | **Write clean** after rules sourced (F2), inspired by upstream buffers/outlook/diff concepts; marks/GPA to the verified MITAOE scheme; **75% line is config, not a hard-coded VIT rule** (`records.rs:20` `THRESHOLD` today) |
| `page-client` | 6,382 | `erp-client` | **Write clean**: transport/session shape inspired by upstream; auth written for the captcha-present MasterSoft flow (§5) from the start |
| `mmate-domain` | 22,659 | `mmate-domain` | **Write clean, narrow**: only MITAOE settings/policy/page-state; forwarding/gmail/backup/server policy + **mess-menu JSON** never carried over (F17) |
| `mmate-core` | 57,809 | `mmate-core` | **Write clean, narrow**: only MITAOE store/sync/session orchestration; remote/backend/convex/otp/gmail/forwarding never carried over. This replaces the old "biggest prune": deleting wholesale is cheaper than pruning 57,809 LOC, and writing the narrow core is priced across §9 B/F–I, not hidden in Phase 1 |
| `mmate-ffi` | 2,139 | `mmate-ffi` | **Write clean, MITAOE types only** — the copied FFI surface (41 export attributes, **380 `boltffi::data` types**, generated `MmateFfi*.kt` post-processed by `scripts/gen-kmp-ffi.py`) is exactly the dangling-connection churn the clarification forbids patching. The clean FFI exposes only what MITAOE screens need, named `mmate-ffi`/`libmmate_ffi.so` from the start, so the old F11 rename phase disappears; bindings-diff check still applies to our own generated bindings |
| 3 MCP crates (`erp-mcp`, `erp-engine`, `erp-verifier`) | (in 25,233 below) | `mmate-mcp` / `mmate-engine` (+ verifier only if §4e proof pattern is feasible) | **D1 settled: leave as-is** (Kunal, 23 Dec 2026 01:25 IST); write `mmate-mcp`/`mmate-engine` clean in the MCP phase (§4e/§9N–P). Reference for the upstream pattern only — never adapted, never shipped |
| 5 other server crates (convex-client, mmate-shared, backup-proto, mmate-server, page-proof) | 25,233 total for all 8 | — | **D1 settled: leave as-is** (Kunal, 23 Dec 2026 01:25 IST). No backend/proof/server-vault in v1 either way; MCP (§4e) is post-v1 and opt-in |

### 2d. Excision audit + stale-task cleanup (Phase 1, definition of done)

- **Grep-based done**: zero user-visible `mitaoe`/`erp`/`Backup` strings, URLs, log
  tags, deep links, shortcuts, widget labels; remaining hits only in
  LICENSE/credit/history contexts and in the approved design/themes copy,
  listed explicitly. Baseline: 56 `.kt` / 423 files tree-wide (§0, round-4 recount). Under
  write-clean this is mostly achieved by **deleting** copied non-design
  modules wholesale, not by renaming strings inside them — a module that
  needs extensive rename/string surgery to survive is a module that
  should have been rewritten.
- **`mise.toml` stale tasks removed or fixed**: the `backend/`/`mail/`/
  `proxy/`/`deploy/`/`extension/`, Firebase-distribution and detekt
  `iosApp/src` references are already gone, and `project.yaml`'s header
  no longer cites a non-existent `AGENTS.md`. Still present today: iOS
  build tasks (`rust-ios`, `rust/apple/MmateFfi.xcframework`) despite the
  Android-only v1, `env -u MMATE_SERVER_URL` in the rust-android tasks,
  and detekt inputs for the uncompiled `core/src@ios`/`design/src@ios`
  trees (F12/F13). A task that cannot run is deleted, not left as a trap.
- README "today-first home / attendance rings" corrected (F30).

## 3. Data layer — two sources, one cache, provisional types

### 3a. Authenticated ERP (`mitaoe.mastersofterp.in`, MasterSoft) — recon-verified shape

Per-student, login-required. **Session-encrypted paths + page-spec
navigation (recon-confirmed):** URLs are not stable/guessable — each page is
reached by resolving its menu/page spec inside the live session, and
encrypted path tokens are per-session secrets: never persisted, logged,
shared or put in fixtures. One `PageSpec` per page in `erp-proto` (menu
path: Academic/Examination/Administration → item → tab/popup); `erp-client`
owns login + session restore + spec resolution + fetch; core caches and
pushes snapshots to Kotlin. Popups are first-class specs (attendance
date-wise, internal-marks components). `rust/erp-proto` guessed types are
superseded by §4's verified shapes; a type locks only when its scrubbed
fixture lands (§5).

**Source preference order (F5):** rendered HTML pages the student's browser
fetches **>** print views **>** undocumented XHR/JSON **>** PDF parsing.
Notice attachments, admit card and course-registration slip may be
documents: session-authenticated download into the Docs viewer, not parsed,
unless a field (e.g. admit-card seat no.) is printed in HTML. PDF parsing
stays a budgeted decision, not an assumption.

**Dashboard is a data source, not just a menu:** Institute Details,
attendance overall %, assignments count, Announcement, Notifications,
Today's TT, Class TT, attendance/subject, Exam TT, Placement Scheduled,
Holiday List, Notice/News + attachment all render as widgets — several
features (E2/E15/E16/E17) parse from dashboard specs, with their detail
pages (Complete Detail tabs / menu items) as the deeper source where one
exists. Prefer the detail page's printed values; dashboard = summary.

### 3b. Public web (no login)

College-website PDFs/pages, cache-first with long TTLs, readable offline — **only
for sources verified first** (URL, stability, terms; F28). §4b marks each feed's
status; every finding below is from the **second-pass public web check,
21 Dec 2026**, labelled **verified** (directly observed) or **inferred**
(conclusion drawn from what was/wasn't found). Stale fee/exam/menu data is a
correctness hazard (F24): public-web content carries its source + fetch/
publication date on screen, and ERP-printed values always win over public ones.

- **Surface area is small (verified in search):** 2 subdomains found —
  `moodle` and `alumni`; alumni carries a public jobs feed with salary bands.
  Search cannot prove no other subdomain exists, so re-check before relying
  on absence. No public
  results, exam-form, fee, placement or transport portals, and no public
  faculty directory or class timetable (**verified** absence in search) —
  so results/forms/fees/placement transactions stay ERP-only (**inferred**),
  timetable stays ERP-only, and a contacts hub lists only published contacts.
- **Exam dates are never hard-coded (verified conflict):** the academic
  calendar said MSE 21–28 Sep, the actual MSE timetable ran 5–9 Oct.
  Rule (**inferred** policy): parse published timetables (P5), show
  source + publication date, and let a newer timetable supersede calendar
  windows; calendar events (P4) are labelled provisional where they are
  windows, not timetables.
- **Stale-source guards (verified dates, inferred policy):** the mess-menu
  PDF exists but is dated **2024-25** — check currency before shipping and
  never present a non-current menu as today's (P9). Placement numbers
  conflict by year — always cite **year + source** next to any public
  placement figure (P12). FY 2026-27 fee is **₹2,12,737** (verified) — the
  fee calculator's reference figure (P6), never a substitute for the
  student's ERP-printed balance (E7).
- **Do-not-embed / do-not-guess (verified):** library OPAC is IP-only HTTP —
  do **not** embed it until it has proper HTTPS; link-out at most with a
  warning, or omit (P11). No MITAOE YourDost URL was found — do not link a
  guessed URL (omit until a published URL exists). Ranangan has no official
  page — do not build for it; TEDx is dormant since 2023 — label dormant
  or omit from active fest lists (P2).
- **Reference facts (verified):** new branch Electronics & Computer, 2026
  intake 120 (branch lists/pickers must include it; no fee/curriculum
  assumptions for it until published); hostel 4 blocks / 386 seats;
  transport is PMPML only, routes 119/200/327/344/360/361/B2; scholarships
  via MahaDBT 2.0; 22 club cards; Equilibrium is the tech fest; GitHub org
  `mitaoe` hosts pyqs (5,795 papers), cp-reminders (active) and a notes
  site — deep-link only with permission/credit (P3).

### 3c. Mock source — capped (F29)

Mock-first is capped at **shell/design proof** (nav, Expressive theme, one screen,
font metrics) until recon. Screens, diff kinds, widget queries and calculator maths
built against invented types manufacture rework proportional to how wrong the shape
is — and the shape is currently guessed (F1/F2). Real screens are sequenced **after
their fixture lands**. If mock work proceeds beyond the cap anyway, §9's rework
allowance applies and is stated, not hidden. A demo mode may ship only clearly
labelled "Demo data — not your ERP data" on every screen (F26); it doubles as the
Play-review/screenshot path, and must never be confusable with real data.

## 4. Feature map — recon-verified vs unverified (loop 2)

**Scope call (Kunal): all ERP data into the app — except payment.**
Every menu item, dashboard widget and Complete-Detail tab below maps to a
feature; nothing readable is left behind. The one exception is payment
(21 Dec 2026, like Vitap Mate): the Online Payment / Online Payment
Hostel pages exist in the ERP but are OUT OF SCOPE — not parsed, not
navigated to. Writes follow §4d as updated 22 Dec (form-discovery seams,
asli submit sirf Kunal ke order pe); fees read-only (§4d).

**Still UNVERIFIED (do not assert):** IA/MSE/ESE scheme and lab/project
variants; SGPA/CGPA formula + grade scale (Result/Marks tabs exist but were
**empty** in recon); identifier name (PRN vs roll no. — F4 gate stays);
captcha/session-lifetime/lockout mechanics; assignment detail beyond the
dashboard count; feedback form fields; condonation rules. **75% is an
app-side config line** — the ERP prints no threshold — labelled as the app's
line, never as an ERP rule, until sourced from the rulebook.

### 4a. From the ERP (authenticated, per-student) — E1–E24, plus E25 (MCP)

| # | Feature (ERP source) | Status | Notes / failure branch |
|---|---|---|---|
| E1 | Login + session restore, page-spec resolution over session-encrypted paths, expiry nudge, auth-safety (§5) | **Partial** | Host + encrypted-path/page-spec navigation verified; captcha/session/lockout UNVERIFIED — measure before promising sync. WebView-login fallback kept. Manual captcha only now (23 Dec); auto-captcha uncalibrated/off, calibration pending (§5) |
| E2 | Dashboard: Institute Details, Announcement, Notifications + widget summaries | **Verified** | Summary surface; detail pages win on conflict. Announcements/notifications also feed E9 |
| E3 | Attendance: overall %, subject table, date-wise popup PRESENT/ABSENT/OD, 75% calculator (can-skip/must-attend) | **Verified** | OD is a real status. No ERP threshold → 75% config, labelled app-side. ERP-printed % preferred |
| E4 | Timetable: Today's TT (Slot, CCode), Class TT Mon–Sat | **Verified** | **Code-only: no faculty, no room** — never invent them. Course name joined from E13 by CCode |
| E5 | Internal Marks: per-subject, component popup (Type, Obtained, Max) | **Verified** | Render components generically from popup; no assumed IA 30/MSE 20/ESE 50 split |
| E6 | Result Details tab (Complete Detail) | **Verified shape 22 Dec** | Per-semester summary rows (registered/failed, credits, SGPA/CGPA) parse into `ResultData.summaries`; bridge record does not carry summaries yet (DATA-LAYER-BRIDGE gap 3). No Marks Details tab exists — `marks_details` disabled |
| E7 | Academic fees (Fees Details tab, read-only): total/paid/balance/due as printed; instalments/fine shown if the tab prints them (source to confirm, §5 item 9) | **Verified** (tab fields) | Display + due-date reminders only; **no pay button, no payment flow** (§4d). The Academic → Online Payment page exists in the ERP but is **OUT OF SCOPE — not parsed, not navigated to**. Public FY 2026-27 fee ₹2,12,737 (verified, second pass) feeds only the P6 calculator — ERP balance wins |
| E8 | Hostel fees (read-only display; separate balance from E7, never merged) | **Partial — read source to re-verify** | The only verified hostel route was Academic → Online Payment Hostel, now **OUT OF SCOPE — not parsed, not navigated to** (§4d). Hostel display ships only if a non-payment read page (e.g. the Fees Details tab) prints hostel total/paid/balance/due; until that is verified the screen is an honest empty state, never fed by navigating to the payment page. No pay button. (No mess ERP module; public mess menu is P9.) Hostel reference: 4 blocks / 386 seats (verified, second pass) |
| E9 | Notice/News + attachment, Announcement, Notifications | **Verified** | Attachment → Docs viewer. Local read state |
| E10 | Exams: Exam TT (Date, Slot, CCode, Course, Sem, Reg/Backlog), EXAM REGISTRATION, Admit Card (Hall Ticket download) | **Verified shape 22 Dec** | Real check: exam-registration table has **no Status column**, admit card has **no Seat No column** — never invent either. Registration submit = write seam (§4d update). Public MSE dates come only from the P5 timetable parser with source+date — **never hard-coded** |
| E11 | Revaluation, Backlog Reg, Re-Medial Reg | **No real page found 22 Dec** | No revaluation tab/menu in the real ERP — `revaluation_details` disabled (delete-vs-keep: Kunal). Improvement Exam Registration exists as a menu item with a write seam; backlog/re-medial surfaces unverified, do not invent |
| E12 | Profile: Student Complete Detail (11 tabs, 22 Dec) | **Verified tabs** | Personal/Parents/Fees/Course Registered/Attendance/Address/Result/Previous Education/Educational Gap/Internal Marks/Mentor-Mentee. **No Disciplinary tab** — `disciplinary` disabled. Missing fields omitted, never faked; profile photo = pattern seam only until checklist ticks |
| E13 | Course Registered (credits/flags/slip) + Course Registration | **Verified** | Credits/flags read, slip → Docs; registration submit = write seam (§4d). Also the CCode→course-name join for E4/E10 |
| E14 | OD Apply + OD records | **App-submit decided 22 Dec 09:05** | Apply submits for real from the app via form-discovery seam (one confirmation = one POST, unknown outcome never retried, demo disabled); form capture checklist still owed, asli submit sirf Kunal ke order pe. Records read feeds E3 OD column |
| E15 | Placement Scheduled (Company, Date, Salary, Eligibility, Degree & Branch) | **Verified** | Dashboard widget source; eligibility shown as printed, no inferred eligibility verdict. Any public placement statistic beside it cites year + source — public numbers conflict by year (verified, second pass; P12) |
| E16 | Holiday List | **Verified** | Dashboard widget; feeds Calendar |
| E17 | Assignments | **Partial** | Dashboard **count** verified; detail list UNVERIFIED — v1 shows count + Open-ERP; detail screen only if a page is found |
| E18 | Mentor-Mentee (Complete Detail tab) | **Verified** | Read as printed; no messaging assumed |
| E19 | Grievance + history (Administration) | **Verified** | History read; submit = write seam (§4d), asli submit sirf Kunal ke order pe |
| E20 | Feedback (Academic) | **Partial** | `Academic > FeedBack > Feedback Submission` verified; form fields UNVERIFIED — write seam discovers the served form verbatim, asli submit sirf Kunal ke order pe |
| E21 | Change inbox | **Gated** | Post-v1; re-entry on measured session freshness |
| E22 | Widgets | **Gated** | Post-v1; staleness labelling required |
| E23 | Background sync + notifications | **Gated** | Post-v1; only if session/lockout measurements make it safe |
| E24 | Open ERP WebView escape hatch (non-payment only) | **Verified** | Every data screen may link here for verify-in-portal / unparsed non-payment flows, session-shared. **Not a payment surface**: no deep link to Online Payment pages, no pay button routes here (§4d) |
| E25 | MCP server over the same Rust core (§4e): read tools first, write tools later | **Cache-backed reader built 22 Dec** | `mmate-mcp` `CacheCore` reads app cache envelopes read-only (absent cache = unavailable, never mock; fees read-only; no payment/write/credential surface). Not in the 40–67 d v1 total; hosted remote via gate D3, write tools off-by-default future (§9P) |

Count (22 Dec): **25 E-rows; E11 has no real page, E6/E10/E12 shapes
verified against real structure, E14/E20/E25 pulled forward as seams/
cache reader, E21–E23 still gated.** v1 read-all = E1–E20 + E24 (read
parts); writes = §4d seams; MCP = §4e, priced separately in §9N–P.

### 4b. Public web / not in ERP

All rows: **second-pass public web check, 21 Dec 2026**; post-v1 package Q
(§9), none inside the v1 read-all total. "Ready to build" = source verified;
guards in §3b apply to every row (source + date on screen, ERP wins).

| # | Feature | Status |
|---|---|---|
| P1 | Curriculum/credits, academic rulebook | Verify-first; also the sourcing route for 75%/grade rules. Branch lists include Electronics & Computer (2026 intake 120, **verified**) |
| P2 | Clubs & fest | **Ready.** 22 club cards (**verified**); Equilibrium = tech fest (**verified**). Ranangan: no official page (**verified**) — do not build for it (**inferred**). TEDx dormant since 2023 (**verified**) — label dormant/omit, never list as active |
| P3 | PYQ / notes / cp-reminders links | **Ready, deep-link only.** GitHub org `mitaoe`: pyqs 5,795 papers, cp-reminders active, notes site (**verified**). Permission/credit required; no bundling, mirroring or scraping. Corrects loop 1/2 "cut / unsourced" |
| P4 | Calendar events (public academic calendar) | **Ready.** Events/windows labelled provisional; superseded by P5 timetables on conflict (§3b MSE example) |
| P5 | MSE timetable parser (published timetable PDFs/pages) | **Ready.** Parsed, never hard-coded; source + publication date shown; newer timetable wins over P4 |
| P6 | Fee calculator + scholarships link | **Ready.** FY 2026-27 fee ₹2,12,737 (**verified**) as reference; MahaDBT 2.0 for scholarships (**verified**) link-out. Calculator output labelled estimate; E7 ERP balance is truth; no public fee portal exists (**verified**) |
| P7 | Contacts hub | **Ready.** Only published contacts; no public faculty directory (**verified**) — no invented directory. Moodle link-out (one of 2 subdomains found in search, **verified**). YourDost: no MITAOE URL found (**verified**) — **do not link a guessed URL** |
| P8 | Alumni jobs | **Ready.** `alumni` subdomain public jobs feed with salary bands (**verified**), shown as printed with source + date |
| P9 | Mess menu | **Ready only currency-checked.** Menu PDF exists but dated 2024-25 (**verified**): check currency before shipping; stale-menu guard — non-current menu is labelled with its year or hidden, never shown as today's (**inferred** policy) |
| P10 | Transport info | **Ready, static info only.** PMPML only, routes 119/200/327/344/360/361/B2 (**verified**); no college transport portal (**verified**) — no live timings promised |
| P11 | Library OPAC | **Do not embed.** IP-only HTTP (**verified**): link-out at most with an insecure-connection warning, or omit, until proper HTTPS exists |
| P12 | Public placement statistics | **Cite or omit.** Numbers conflict by year (**verified**): every figure carries year + source; no merged "placement %" headline. Drives themselves are E15 (ERP) |
| P13 | Hostel info | **Ready (reference).** 4 blocks / 386 seats (**verified**); hostel fees stay E8 read-only display (source to re-verify, §4d), allotment ERP — no public hostel portal claimed |
| — | Results / exam forms / placement drives as public features | **Do not build.** No public portals (**verified**); ERP is the route (**inferred**) — E6/E10/E15 + E24. Fee payment is not a feature anywhere: out of scope in app, MCP and public surfaces alike (§4d); E7/E8 are read-only display |
| — | Library/mess/transport **as ERP features** | **Dropped permanently — no ERP module (recon-verified).** Public surfaces above (P9/P10/P11) are not ERP features and carry their own guards |

### 4c. Explicitly not in v1

Payment in any form (ever, unless Kunal explicitly reverses — §4d):
no Online Payment / Online Payment Hostel flows, no HDFC gateway, no
Pay Now / pay button, no payment WebView; fees read-only display only.
Write submits (v1.1, §4d),
outing/biometric and library/mess/transport as ERP features (no ERP
equivalent; public-feed versions are post-v1 package Q, §4b), server/backend
in the v1 app (MCP E25/§4e is post-v1, opt-in, and never a v1 dependency),
iOS, Wrapped, Theme Studio, widgets/inbox/background sync (E21–E23 gated),
PYQ bundling/scraping (deep-link only, P3), Gmail OTP forwarding,
automated captcha solving, embedded library OPAC (P11), guessed
YourDost/Ranangan surfaces (§3b).

### 4d. Writes policy + no-payment rule (form-discovery seams, 22 Dec; fees read-only)

1. **Read first, writes by form-discovery (updated 22 Dec 2026).** The
   original "submit only in v1.1 after form recon" sequencing is
   superseded: Kunal ordered app-submit (OD clear 09:05; write seams
   for the other actions the same day). A write seam discovers the
   served form verbatim at runtime — no hardcoded field/option/
   success wording — and unknown required fields block loudly, so an
   uncaptured form is a loud drift error, never a guessed submit.
   **Asli submit sirf Kunal ke order pe**: seams are mock-tested;
   a real ERP submission happens only on his explicit order for that
   action. Read surfaces still ship with every write feature.
2. **Two-step confirm.** Step 1: form filled in-app, validated locally.
   Step 2: explicit review sheet — exactly what will be submitted, to which
   ERP page, irreversible-or-not as the ERP states — with a deliberate
   confirm action. No submit on a single tap, no auto-submit on sync, no
   queued/background submits.
3. **Read-back verification.** After submit, re-fetch the records page and
   show the ERP's own status (e.g. OD record present, REGISTERED). If
   read-back doesn't confirm, say "submitted — not yet visible in ERP,
   verify in portal", never claim success. One user confirm = one POST;
   no silent retries (auth-safety §5 applies).
4. **No payment in app (decision: Kunal, 21 Dec 2026 — like Vitap Mate,
   which does not do payments).** Do not copy/build the payment part: no
   Online Payment / Online Payment Hostel flows, no HDFC gateway, no
   Pay Now / pay button, no payment WebView, no card/UPI/netbanking input
   anywhere — in the app or via MCP (§4e). Fees **read-only display
   stays**: total/paid/balance/due/instalments/fine as printed on
   read-only fee pages (E7 Fees Details tab; E8 hostel only once a
   non-payment read source is verified), plus due-date reminders. The
   ERP payment pages exist (recon fact) but are **OUT OF SCOPE — not
   parsed, not navigated to**, and the Open ERP WebView (E24) is not a
   payment surface: no deep link to them from any screen. No
   "pay on ERP portal" link is added either. **As built today:** the fees
   screen carries no pay/portal link, and the WebView **actively blocks**
   manual navigation to payment pages/actions (`ErpPaymentGuard.kt` +
   in-page script guard) — so that former open question is answered in
   code; only a generic portal link on the fees screen remains Kunal's
   call, default no.
5. **Audit trail on-device:** local log of write attempts (feature, time,
   read-back outcome — no form contents beyond what the records page shows).

### 4e. MCP server — YES, read-only first, after the core data layer (E25)

**Decision (Kunal, 21 Dec 2026): an MCP server like Vitap Mate's will
also be made.** It is a second consumer of the same Rust core, not a
second data layer and not a v1 feature.

**Upstream pattern being followed** (Vitap Mate, in the copied tree as
`erp-mcp`/`erp-engine`/`erp-verifier`): 29 tools upstream — 24 read,
5 write — behind OAuth 2.1 + access keys, writes off by default with a
two-step confirm, the VTOP session never shared raw with a client, and a
consent gate before a client can read a student's data. MITAOE Mate
keeps that shape and narrows it: fewer tools, read-only first, local
first (below).

**Phase placement — after the core app data layer works.** MCP work
starts only once the `erp-proto` parsers are verified against the real
ERP and proven by the app's read-all screens (§9 G–I done; fixture
goldens + live comparison). Building tools over unverified parsers
would export wrong numbers to an AI client with more confidence than
the app itself shows them. MCP does not block v1, is not in the v1
total, and reuses `erp-proto`/`erp-client`/`erp-analytics`/`mmate-core`
— same PageSpec navigation, cache TTLs, freshness stamps, drift guard
and auth-safety hard rules (§5). The frozen `erp-mcp`/`erp-engine`/`erp-verifier` crates are
reference for the pattern only; `mmate-mcp`/`mmate-engine` are
**written clean** in that phase (§2c) — upstream VTOP-specific tool
code is never adapted or renamed into place.

**Read-only tools first — 12 planned; cache-backed reader already in tree.**
`rust/mmate-mcp` is a local-stdio server over the **real app cache**
(`CacheCore` reads synced envelopes read-only, owner-verified; absent
cache = `cache_unavailable`, never mock; deny-by-default consent;
`--demo` alone serves labelled invented data; no network/credentials/hosting)
with **14** read-only tools under different names — `attendance`,
`attendance_history`, `timetable`, `today_classes`, `internal_marks`,
`results`, `fees_readonly`, `notices`, `exam_schedule`,
`admit_card_status`, `courses`, `profile`, `placements`, `holidays`
(no `get_od_records`/`get_assignments` yet). The 12-tool table below is
the target surface; reconcile names/count rather than treating either
list as final.

| Tool | Returns (source) | Notes |
|---|---|---|
| `get_attendance` | Overall + subject-wise %, date-wise PRESENT/ABSENT/OD rows (E3) | ERP-printed % preferred; analytics-enriched buffer/skip planner **only once the 75% rule is sourced** — until then no skip verdict via MCP (stricter than the app, whose calculator runs on the labelled app-side 75% config, §4) |
| `get_timetable` | Today's TT + week class TT, slot + CCode, course name joined from E13 (E4) | Code-only: no faculty/room invented |
| `get_marks` | Internal marks per subject with component breakdown (E5) | Components rendered generically; no assumed IA/MSE/ESE scheme |
| `get_fees` | Academic fees (+ hostel fees once E8's read-only source is verified), balances/instalments/fine as printed (E7/E8) | Read-only. **No payment in app or via MCP** (§4d) — no pay tool, no payment link handling |
| `get_notices` | Notice/News + announcements/notifications, attachment metadata (E9/E2) | Attachment download stays in-app/Docs; MCP returns metadata, not other students' data |
| `get_exams` | Exam TT, EXAM REGISTRATION, admit-card Hall Ticket (E10; no seat-no/status column) | Registration submit is not an MCP write (below) |
| `get_placement` | Placement Scheduled as printed (E15) | No inferred eligibility verdict |
| `get_holidays` | Holiday List (E16) | As printed |
| `get_courses` | Course Registered: credits/flags (E13) | The CCode→course-name join source |
| `get_profile` | Student profile summary (E12) | **Redacted by default**: name/branch/semester-level fields only; address, qualification, disciplinary and other Complete-Detail tabs are not exposed via MCP unless a later, explicit scope decision says so |
| `get_od_records` | OD records/status (E14) | Read side of the later `apply_od` |
| `get_assignments` | Assignments count (E17) | Count only until a detail page is verified — same limit as the app |

Every tool response carries the same honesty as the app: freshness
stamp (cache age / last ERP fetch), ERP-printed values preferred over
recomputed ones, drift/stale state surfaced instead of an empty or
zeroed answer, and a session-expired result that asks the student to
re-login (captcha solved by the student) instead of replaying anything.

**Write tools later — 2, off by default:** `apply_od` and
`submit_grievance`, only after the same writes are proven in the app
(v1.1, §4d) and their forms are recon-verified. Same rules as §4d,
tightened for an AI client: writes are **disabled by default** per
student and per client; enabling them is a separate consent scope;
each call is a **two-step confirm** (tool call stages the exact
submission → student confirms out-of-band/in-app → one POST → read-back
verification against the records page); no silent retry, unknown
outcome labelled unknown. Registration/feedback submits are not MCP
writes unless separately decided. **No payment in app or via MCP**
(§4d) — no exception, no future phase.

**Hosting + credential custody — gate D3 (owner: Kunal, before any
remote MCP work).** This reconciles MCP with D1: the v1 app is
phone-only, and MCP must not quietly become a credential server.

1. **Local stdio first (default, ships first).** `mmate-mcp` runs on
   the student's own machine as a local stdio MCP server; credentials,
   cookie jar and cache stay on that machine, the student solves the
   captcha, and no server — Kunal's or anyone's — ever sees the ERP
   password or session. This is the only MCP mode that needs no D3
   hosting decision.
2. **Hosted remote is opt-in, and only via D3:** user-hosted (student
   runs `mmate-engine` themselves) **or** Kunal-hosted (Kunal operates
   it, with the support/abuse/cessation load that implies, §11). Either
   way: **the student's ERP password is never stored server-side by
   default**, and the raw session is never shared with MCP clients.
   Preferred pattern, if feasible against MasterSoft's session model:
   a session-proof flow like upstream's Burn-After-Proving (prove
   control of a live session once, burn the proof, server keeps no
   reusable credential) — feasibility is a named spike in §9O, not an
   assumption. If neither that nor an equivalent no-custody design
   proves feasible, hosted remote does not launch and local stdio
   remains the MCP product. A design that needs students to hand their
   ERP password to a server is rejected by default; reopening it needs
   Kunal's explicit decision with the threat model in hand.
3. **Consent gate:** no client reads anything until the student grants
   that client a scope (read tools; write tools separately). Consent
   is per-student, per-client, revocable, and shown in plain language
   (what the client can see, including that `get_profile` is redacted).

**Security (all modes; remote adds the server-side items):**

- **Access keys + OAuth 2.1** (remote): per-client access keys, hashed
  at rest, scoped (read vs write), expiring, individually revocable;
  OAuth 2.1 for clients that support it. Local stdio relies on OS
  account boundaries + the consent gate, with an optional local key.
- **Rate limits gentle to the ERP:** MCP reads go through the same
  cache/TTL path as the app (a tool call is not a fresh ERP fetch by
  default), fetches serialised per student, global concurrency capped
  on a hosted engine, and §5's auth-safety rules apply unchanged — no
  retry on invalid credentials/captcha failure, backoff + circuit
  breaker. An AI client looping tools must not become a load or
  lockout hazard for the student or MasterSoft.
- **Audit log:** every tool call logged (student, client, tool, time,
  outcome — never payloads, credentials, cookies or encrypted URLs),
  visible to the student; hosted mode keeps it server-side with a
  stated retention, local mode on the student's machine.
- **Revoke:** one action revokes a client's key/OAuth grant + consent
  scope; revoking all access also drops any server-held session state.
  Sign-out/consent withdrawal in the app is honoured by MCP.
- **Redaction + minimisation:** `get_profile` redacted (above); no
  other student's data in any tool result; logs/developer surfaces
  follow §10's rules.

## 5. ERP recon — DONE (loop 2); remaining measurements + auth safety

**Status: menu/dashboard/tab recon complete (§4). No credentials are held,
none are to be pasted in chat, and no login is attempted by any agent.**
Recon was read-only mapping; no real student data is recorded in this repo.
What recon settled: full menu (Academic/Examination/Administration),
dashboard widgets, Complete-Detail tabs, attendance + OD popup, code-only
timetable, internal-marks component popup, fee fields (the Online
Payment pages exist but are OUT OF SCOPE, §4d),
exam/admit-card shape, placement/holidays/assignments-count/mentor/
grievance/feedback existence, and the **absence** of library/mess/transport.

Still to measure/source before the dependent code ships:

1. **Login/session mechanics**: captcha presence/type, cookie lifetime,
   idle vs absolute expiry, concurrent-session behaviour (app login must
   never kick the student out of the portal during admit-card/portal use),
   expiry signal. Decides E21–E23 and all freshness promises.
2. **Lockout policy**: attempts/duration/unlock — from student/college/
   published policy, **never by probing with failed logins**.
3. **Identifier** (F4): PRN vs roll no. vs email, as printed in Student
   Info — no rename in code/strings until answered.
4. **Academic rules**: 75% threshold + condonation, IA/MSE/ESE scheme,
   grade scale/SGPA formula — rulebook or ERP-printed values; until then
   config + generic rendering (§4).
5. **Form recon for writes** (§4d): OD/grievance/feedback/registration
   fields, validations, deadlines, edit/cancel — per feature, before v1.1.
6. **Assignments detail** beyond dashboard count; **Result/Marks** shape
   once ERP posts data (re-recon at results time).
7. **Terms** (F22): MasterSoft/MITAOE automated-access posture (§7).
8. **Page quirks**: semester selectors/rollover (never show last semester
   as current, F24), pagination, rate limits, TLS chain.
9. **Fee read sources** (E7/E8): does the Fees Details tab itself print
   instalments/fine and hostel total/paid/balance/due, or were those
   only on the Online Payment pages? Verify read-only; both payment
   pages are OUT OF SCOPE and are not captured, parsed or navigated to
   (§4d) — fee capture comes from the Fees Details tab only, and if
   instalments/hostel figures live only on the payment pages the
   display degrades to the tab's fields rather than fetching them.

### Captcha + session: base case and hard rules (F6/F7/F8)

- **Captcha: manual only now (23 Dec 2026); auto-captcha
  uncalibrated/off.** The 22 Dec 08:20 auto-first order is not shipped
  behaviour. If auto-fill ever ships it stays bounded: solver once per
  challenge image, **max 1 auto attempt
  per login**; only a confident, calibrated answer pre-fills for the
  student to review/edit; submission only on the student's tap through
  the attempt gate. Low confidence/failure/wrong auto answer → manual
  entry for that login; **no retry loop, no challenge-farming, no
  lockout loop**. Manual entry is the permanent fallback. Calibration
  pending: no real sample captured yet (4-character text seen),
  `AUTO_CAPTCHA_CALIBRATED = false`, solver declines, every challenge
  is manual in practice today. Enable bar + ToS/Play reading (F22)
  gate shipping auto-fill. The legacy VTOP solver/assets are still
  deleted with `page-proto` (F17) — the new solver is clean code under
  these bounds, not a carry-over. Session-expiry nudges and honest
  staleness remain deliverables, not polish.
- **No silent auto-relogin promise.** Sealed password may prefill; submission with
  captcha is user-initiated. Background sync (E23) is gated on **measured** session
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
  the product; E21–E23 stay cut. That is a shippable app. Pretending otherwise is
  how students get locked out. (E21–E23 stay cut in that branch.)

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

- **Copy the design, write the screens.** `design/` + themes come over as
  code (the approved exception): Graphite palette, 62dp cookie badge,
  connected segmented blocks, floating pill nav (62dp bar, 5dp pad), hero
  cards with cookie watermark, Expressive default theme. Theme
  packs/Theme Studio are post-v1 (§2a) — the design language does not
  depend on them.
- **Screens/logic written clean in that design language**, inspired by
  how upstream composed its screens but built for MITAOE data shapes
  from the first line — not copied screens with their ERP connections
  patched. The §2d audit is the definition of done; identifier strings
  wait for the F4 gate.
- **Build only to recon-verified shapes** (§3c cap). Where MITAOE has no
  equivalent, the screen does not exist or degrades per §4 — never faked,
  and never a copied upstream screen kept alive with placeholder wiring.
- **Font swap is Phase 1, and "same design" is not claimed until it lands** (F15,
  §7): system-font fallback (Roboto/OEM fonts, synthetic 800 weight, non-tabular
  digits) breaks metrics in the pill nav, cookie badge, attendance % and fee
  amounts, and would make screenshot-diff vs upstream fail everywhere for font
  reasons alone, masking real regressions.
- **Verify by screenshot diff against upstream** once CI produces an APK and the
  font has landed: same screens, labelled demo data, side-by-side, plus a metrics
  pass at large font scale on a real device (§9 device testing).

## 7. Licensing, credit, branding, distribution identity

- **MIT licence; upstream holder line verified/restored.** Keep the verified
  upstream line + Kunal's line in every distribution.
- **Credit in-app and in README**: "Architecture and design based on Vitap Mate by
  itsAster0 and contributors (MIT)". README credit link is fixed (§0); the in-app
  licences screen exists with a Vitap Mate MIT entry. Remaining step: **verify
  About/licences credit in the built APK** — pending CI, not prose (F17).
- **Licences screen + asset inventory (Phase 1 task, F17) — status:** the in-app
  licences screen exists with a Vitap Mate MIT entry, and the `app/module.yaml`
  resourcePackaging exclusions for `META-INF/**/LICENSE.txt`, `AL2.0` and
  `LGPL2.1` are removed in source; built-APK verification is pending CI.
  The screen/inventory must cover: MIT (upstream + this project),
  Lucide icons (ISC), the swapped font's licence, and every bundled dependency.
  Inventory also covers copied non-code assets: VTOP captcha samples/model, Sectigo
  CA pem, mess-menu JSON — **deleted with their features**, not shipped.
  College logo/photos/PYQ PDFs/notes: link, don't bundle, unless permission
  is confirmed — GitHub org `mitaoe` pyqs/notes/cp-reminders deep-links carry
  permission + credit (P3, second pass 21 Dec 2026).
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
  unofficial disclaimer alone does not settle it. Required before distribution / any Play upload (package K; not ARCHITECTURE Phase 5, which is v1.1 writes):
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
  (`icon_colors.xml`, `features/settings/.../AppIcon.kt`, splash styles) with
  splash-exit colour matching, and all 5 launcher aliases are in the manifest
  today. **v1 target: one icon variant**; variants return post-v1 as a coupled change + on-device test.
  Outing shortcut + mess widget surfaces removed in Phase 1 (§2d).

- **Never-carry-over list (Phase 1 absence audit, F23).** Never added:
  invite gate, consent/handover/account machinery, Firebase Messaging
  (absent today), Gmail/OTP forwarding, `MMATE_SERVER_URL` gating.
  **Play in-app update is present today** (`app/module.yaml`
  `play:app-update` + `app/.../PlayUpdate.kt`, checked/resumed from
  `MainActivity`) despite earlier "never added" wording — keep-or-remove
  is an explicit decision, not an absence. Also never added:
  stale mise tasks (§2d). Justify-or-never-declare permissions:
  calendar read/write, DND, promoted notifications, boot
  receiver (foreground service is already stripped via `tools:node="remove"`,
  §9) — each kept permission needs a Play declaration + data-safety line.
  Play-policy workstream (listing, Data Safety, privacy-policy URL, credential-
  collection rationale, closed-testing requirements — verify current policy) is
  priced in package K (§9), with the sideload fallback above.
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
  cache) — only `files/settings.json` is included and ERP
  session/password/cached pages are excluded, **but `settings.json` is
  not pure preferences**: per the XML warnings it also carries student
  id, last outing contact, avatar file name, Wrapped id lists, sync
  course, download-folder SAF URI and legacy sync/OTP state, all of
  plus developer/background-sync/live-updates/class-mode/calendar-sync/
  assistant toggles (the Assistant on-state is the consent
  AssistantFunctions checks, carried to a phone where it was never
  switched on), all of which ride to cloud backup/device transfer today.
  Cross-platform transfer is the opposite gap: it is **opt-in**, and with
  no `<cross-platform-transfer>` section this app does not participate,
  so no app data moves Android-to-iOS through that API (Android 16
  QPR2+) — if it is ever enabled, that section needs its own
  include/exclude rules, or params alone leave it on the fully-enabled
  default. Neither file conditions the Drive copy on encryption
  capability; the extraction rules also only bite at targetSdk >= 31,
  which is still unstated (F31). So "only settings.json leaves the
  phone" holds for cloud backup/device transfer, not as a blanket
  statement about every mode. Whether that
  is acceptable or backup must narrow/disable is **UNDECIDED (Kunal)** —
  flagged, not decided here; keep the XML in sync with actual storage. Logs/developer inspector
  debug-only (§2a); demo mode labelled on every screen (§3c).

## 8. CI build — GitHub Actions is the compiler; green baseline first

This VM has **no Android SDK and no cargo**; nothing is compiled or tested locally.
Current reality (corrected, F9): **four workflows** — `android-build.yml` (detekt +
app build + Kotlin tests, APK artifact), `rust-check.yml` (cargo test/clippy on
the **17 workspace crates**, server crates included — D1 settled
leave-as-is, 23 Dec 2026) and the manual
`maintenance.yml` (fmt/lock refresh, verified in-job) and the flag-gated,
off-by-default `ios-build.yml` (macOS compile/test proof only when
`IOS_ENABLED=true` or dispatched with `ios_enabled=true`; no iosApp
target — docs/CI.md) — building
**`libmmate_ffi.so`** for arm64-v8a + armeabi-v7a. The 6-crate / `libmmate_ffi.so`
shape is the target after excision/rewrite, not the present. (The old F11
FFI-rename phase is gone: the clean FFI is named `mmate-ffi` from the start, §2c.)

### Phase 0.5 — green CI on the toolchain + design copy + clean skeleton (gate, F9/F13/F14)

**Redefined by the inspiration clarification.** The gate is no longer
"green on the copied tree as-is" — that would reward patching dangling
upstream connections, which Kunal has ruled out. The gate is: one green
run of both workflows on the **approved design/themes copy plus a
minimal clean-written skeleton** (app entry, shell nav, one screen, the
clean FFI boundary), recorded in COORDINATION (run links, duration, APK
size). That proves the toolchain, which is what Phase 0.5 was always
for. Copied non-design modules that block green are **deleted**, not
repaired; their test failures are not Phase 0.5 work. RUST-CORE §5
required a proven base before building; the first draft omitted it and
priced Phase 1 as if the base were proven. First-run risks since retired: detekt has run and App Build has gone green
once (#22, both ABIs), so compileSdk/signing/FFI-codegen are proven on that
commit. Remaining Phase 0.5 risks (CI.md): Rust Check reds (erp-proto clippy,
workspace tests), the not-yet-run `remote-server` job, and cold-cache latency
(90-min job cap). Fixing/measuring these is Phase 0.5 work, priced in §9. If the tree cannot go green as-is, that fact reprices
everything downstream and is reported before Phase 1 starts. If green
seems to require reviving copied logic, that is the dangling-churn
signal: excise first, then re-run.

- **detekt**: `mise run detekt` input list is fixed (no deleted `iosApp/src`; it matches CI and warns on version drift); still drop or justify
  `core/src@ios`/`design/src@ios` inputs (iOS dropped; nothing compiles them),
  first detekt pass is part of the Phase 0.5 gate (F13).
- **CI latency measured, not assumed** (F14): record cold vs warm run duration;
  `boltffi_cli` compiled from source uncached + two full-LTO `-Zbuild-std` ABI
  builds + 30-module Compose build is the loop every typo pays. Mitigations to
  evaluate at Phase 0.5: cache `boltffi_cli`, **arm64-only debug CI** (armeabi-v7a
  only for release; ABI decision §9/F31), path-filtered jobs. State expected
  push→APK latency in COORDINATION so estimates stay honest. "Small, frequent
  pushes" only helps if a push returns in minutes, not an hour.
- **Pin/float policy** (F10): pin action versions, verify detekt jar checksum,
  treat `ubuntu-latest` drift as a known breakage source; no server URL baked in
  (local-only build — keep `MMATE_SERVER_URL` gating deleted, §2d).

### Toolchain bet, stated (F10)

Kotlin Toolchain 0.13.0 (no Gradle), Java 26, Compose 1.13.0-rc01, compileSdk 37.1,
Rust nightly-2026-11-01 + `-Zbuild-std`, BoltFFI 0.32.1 — every layer
pre-1.0/RC/nightly. This stack is kept as a conscious choice inspired by
upstream (design copy + scaffold config ride it), not because copied
logic forces it — writing clean means the toolchain could be revisited,
and keeping it is still a bet: thin IDE support, few answers online, no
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
unpriced item — excision/rewrite, recon, fixture scrubbing, device testing,
Play closed testing — now has a line. **Re-priced 21 Dec 2026 for the
inspiration clarification (rewrite vs strip):** deleting copied modules
wholesale is cheaper than pruning/patching them (B/C shrink), but
writing screens, login/session and the narrow core clean costs more
than adapting copied ones (F–I grow). Net **+3 to +6 focused days**:
v1 **40–67** (was 37–61). The estimate holds only for the deliberately
narrow MITAOE-only core — no replication of upstream breadth.

**Phase status at a glance (22 Dec 2026 — evidence in COORDINATION /
DATA-LAYER-BRIDGE; "partial" is not done):**

| # | Status | Sach (one line) |
|---|---|---|
| A | **Done (baseline)** | App Build #60 + Rust Check #27 green, debug APK uploaded; per-head green still required |
| B | **Not done** | Legacy crates/modules still in tree (`gmail`/`otp`/`remote`, 8 server crates); D1 settled leave-as-is (Kunal, 23 Dec 2026 01:25 IST) |
| C | Partial | Absence work in progress; invite/OTP/Gmail code not yet excised (see B) |
| D | Partial | Logo/branding assets exist; font swap + one-icon-variant not evidenced done; licences screen exists (Vitap Mate MIT entry, packaging exclusions removed in source), built-APK verification pending CI |
| E | Partial | Real-structure analysis landed (menu 20+5, 11 tabs, 22 active pages) and parser real-structure work done (push `26aeb11b`, App #65/Rust #32 running); assumption-audit ticks, session/lockout/identifier measurement + ToS still owed |
| F | Partial | Auth taxonomy/gate, `erp-client` + login/captcha seams, Kotlin captcha form — `REAL_ERP_LOGIN_ENABLED = true`, manual captcha only (23 Dec); auto-captcha calibration pending/off, live-session sitting verification still owed |
| G–I | Partial | Parsers real-structure done + bridge records, cache I/O, real ERP fetch/sweep/term discovery/owner stamp wired (23 Dec), fees/notices FFI done; demo separate/labelled, remaining bridge gaps per DATA-LAYER-BRIDGE gap list; live-session verification still owed |
| J | Not started | No device pass evidenced |
| K–L | Not started | D2/distribution/signing undecided (targetSdk settled, pinned 37) |
| M | **Seams done, capture owed** | Write seams done (OD + all other actions, form-discovery, mock-tested; push `26aeb11b`); real form captures still owed (capture list in status sync above); asli submit sirf Kunal ke order pe — no real submit done or claimed |
| N | Partial (ahead of plan) | MCP cache-backed read-only reader built; consent/audit/client-docs completeness not claimed |
| O–P | Not started | D3-gated hosting; MCP writes off-by-default future |
| Q | Not started | Post-v1 public feeds |

| # | Work package | Focused days | Blocked on |
|---|---|---|---|
| A | **Phase 0.5 green-CI baseline** (§8): toolchain proof on design copy + minimal clean skeleton; fix compileSdk/signing/detekt inputs, measure latency, record run. **Not** green-at-any-cost on copied logic — blockers are deleted, not patched | 2–4 | Nothing — start now |
| B | **Phase 1 excision + clean skeleton** (§2): delete copied non-design modules/crates wholesale (account/outing/biometric/wrapped, remote/otp/gmail, captcha/CA/mess assets; the 8 legacy server crates stay as-is per settled D1) instead of pruning them; write clean app/shell/core skeleton + MITAOE-only FFI surface; excision audit to grep-done (§2d), `mise.toml` rewritten to only real tasks, README corrections. Cheaper than the old strip+prune (6–9) because nothing is repaired — the writing cost lands in F–I | 4–7 | A (D1 settled leave-as-is — not a blocker) |
| C | **Absence audit** (F23): verify invite gate, consent/account machinery and Firebase Messaging are absent, decide Play in-app-update (present today), and confirm the developer module stays debuggable-gated; permissions audit (below). Mostly moot under write-clean — an audit, not a strip | 0–1 | B (same pass) |
| D | **Font swap + branding + licences** (§7): Inter/Roboto Flex + licence + metrics pass, one icon variant, splash/shortcuts/strings, licences screen + `LICENSE.txt` exclusion fix | 2–3 | A (metrics need an APK) |
| E | **Recon remainder** (§5): menu recon DONE; fixture rebuild/scrub + goldens for E1–E20 specs, session/lockout/identifier measurement, rules + ToS sourcing | 1–2 | Friend's availability (calendar time, §11) |
| F | **Login + auth safety, written clean** (E1): captcha UX, session machine, restore/expiry, backoff/circuit breaker, WebView fallback. +1 vs adapting copied login, whose OTP/invite/server connections would have been dangling churn | 4–6 | E |
| G | **Core read-all I, written clean** (E2 dashboard, E3 attendance+OD popup, E4 code-only timetable, E12 profile tabs, E13 course registered): parsers + screens in the copied design language + narrow core store/sync + drift guard/freshness | 7–11 | E |
| H | **Core read-all II, written clean** (E5 internal marks + component popup, E6 result/marks empty-state, E18 mentor, E17 assignments count) | 4–7 | E; SGPA maths stays hidden until sourced |
| I | **Read-all III, written clean** (E7 fees read-only, E8 hostel fees read-only if source verified, E9 notices, E10 exams/admit, E11 reval/backlog status, E14 OD records, E15 placement, E16 holidays, E19 grievance history, E20 feedback status, E24 WebView non-payment escape hatch) | 8–13 | E |
| J | **Device testing**: real-device pass (friend's phone), font scale/OEM fonts, session-expiry + WebView escape-hatch flows, offline/stale states, screenshot-diff vs upstream | 4–6 | F–I; friend's device (§11) |
| K | **Distribution** (§7/F16/F23): D2 name decision, Play listing, Data Safety + privacy-policy URL, credential-collection rationale, closed-testing setup, sideload fallback + update check | 3–5 focused **+ closed-test calendar duration** (tester count/duration requirements verified at submission time; budget weeks of calendar, not days) | D2; Play account state |
| L | **Release engineering** (F31): targetSdk already pinned 37 (verify behaviour at that level + Play-current requirement at submission), versionCode bump discipline, keystore custody + backup, update channel, ABI decision | 1–2 | K |
| M | **Writes** (§4d, pulled forward 22 Dec): OD apply + grievance/feedback/registration/bonafide/scholarship/branch-change/document-upload/hostel-leave/assignment seams — form-discovery + confirmation + read-back. Seams mock-tested; asli submit sirf Kunal ke order pe | 4–7 (part spent) | Kunal's order per real submit; form capture checklists |
| | **v1 read-all total (A–L)** | **40–67 focused days** | |
| | **v1 + v1.1 writes (A–M)** | **44–74 focused days** | |
| N | **MCP read-only, local stdio** (§4e/E25): cache-backed reader built 22 Dec over bridge envelopes (freshness/stale, whitelist, fees read-only); consent/audit/client-docs to complete | 7–11 (part spent) | G–I parser verification for full trust (D1 settled leave-as-is) |
| O | **MCP hosted remote** (§4e, only if D3 chooses it): session-proof (Burn-After-Proving-style) feasibility spike first — no-custody design or no launch — then OAuth 2.1 + scoped access keys, rate limits, server audit log + retention, revoke, hosting/abuse/cessation runbook. Excludes ongoing hosting/support cost | 8–14 | N; **gate D3** (user-hosted vs Kunal-hosted, credential custody) |
| P | **MCP write tools** (§4e): `apply_od` + `submit_grievance`, off by default, separate consent scope, two-step confirm + read-back, failure-path tests. No payment in app or via MCP (§4d) | 3–5 | M (same writes proven in-app); N (O only if writes are offered remotely) |
| | **MCP total, local read-only (N)** | **7–11 focused days, separate from v1** | |
| | **MCP total incl. hosted remote (N+O)** | **15–25 focused days, separate from v1** | |
| | **MCP total incl. write tools (N+O+P)** | **18–30 focused days, separate from v1** | |
| Q | **Public feeds** (§4b P2–P10/P12/P13, SCREENS.md #28–33 + calendar/fees expansions): calendar events, MSE timetable parser, fee calculator + MahaDBT link, contacts hub, alumni jobs, mess menu with stale-menu guard, clubs (22) + Equilibrium, PYQ/notes/cp-reminders deep-links (permission/credit), PMPML transport info, placement stats with year+source. Excludes OPAC embedding (P11), Ranangan/YourDost (no source) | 5–8 | v1 shipped (or parallel only if it cannot delay F–I); per-feed currency/permission check at build time |
| | **Public feeds total (Q)** | **5–8 focused days, separate from v1** | |

Sum check (loop 2, copy-adapt-strip pricing, superseded): v1 min
2+6+1+2+1+3+5+3+6+4+3+1 = 37; max 4+9+2+3+2+5+8+5+10+6+5+2 = 61.
**Sum check (current, rewrite pricing): v1 min
2+4+0+2+1+4+7+4+8+4+3+1 = 40; max 4+7+1+3+2+6+11+7+13+6+5+2 = 67.**
Writes M adds 4–7 → 44–74. Delta vs strip pricing, honestly: B −2/−2
and C −1/−1 (delete wholesale, nothing to prune/patch), F +1/+1,
G +2/+3, H +1/+2, I +2/+3 (clean screens/core/session written, not
adapted); A/D/E/J/K/L unchanged (J: fewer dangling-connection bugs,
more new-code bugs — offsetting). Net +3/+6. What the extra days buy:
no dead server/OTP/Gmail/VTOP wiring in the shipped tree, no rename
residue inside kept logic, and a core sized to MITAOE instead of
upstream. What they do **not** buy: upstream breadth — Wrapped,
widgets/inbox depth, Theme Studio and server features stay out, and
re-adding any of them is new writing at new prices.
**No-payment delta (21 Dec 2026, §4d):** payment was never separately
priced — it was bundled as the WebView/payment handoff inside I and the
payment-return flow inside J. Both are removed above; what remains in I
is the read-only fees/hostel display + non-payment escape hatch, and J
still covers the full device/session/offline matrix. The saving is
sub-day at this granularity, so the no-payment decision itself moved
no package (delta: 0 priced days at loop-5 time; I/J were later
re-priced by the rewrite clarification, above).
Sum check (MCP, current): N 7–11 (clean-written, +1 vs adapting frozen crates); N+O = 7+8 to 11+14 = 15–25; N+O+P = 18–30. **None of N–P is inside the v1 40–67 or v1+v1.1 44–74 totals** — MCP is priced on top, after the core data layer, and N alone (local stdio, read-only) is a complete, shippable MCP product if D3 never approves hosting.
**Calendar time**: v1 at ~3 focused days/week is **~13–22 weeks**; at 5/week, ~8–13 weeks (v1.1 writes add ~1–2 weeks) — plus recon scheduling and Play closed-test duration, which are
calendar-bound, not effort-bound. If that total is unacceptable, the honest lever
is cutting H/I scope or theme/design fidelity, not compressing the estimates.
Post-v1 allowances (not in total): MCP §9N–P above (7–11 d local
read-only; 18–30 d with hosted remote + write tools), inbox/widgets/
background sync +3–5 d written clean (gated §5), public feeds package Q +5–8 d (§4b;
PYQ is deep-link only inside Q, superseding the old +5–8 d hosting allowance), theme
packs/Theme Studio restore +3–6 d (design/themes copy, so this one is
still a restore, not a rewrite), PDF-parsing branch
if forced +3–5 d, mock-rework allowance if §3c cap is exceeded +20% on F–I.
**Lifecycle work (LIFECYCLE.md §10.4)** rides inside these packages, not
as a new total: toggle-label capture + `TermKey`/envelope/parser-version
hooks in E–G, rollover/archive/history + drift ladder in G–I, update
check + versionCode discipline in K/L (with D2), backlog/re-medial/
revaluation submits in M, alumni mode + jobs feed with Q. If any of it
proves larger than the host package, re-price explicitly rather than
absorbing silently.

**Permissions absence list (F23)** — each justified in writing or never declared, audited in package C:
calendar read/write, DND access, promoted notifications, boot
receiver, `POST_NOTIFICATIONS`, `ACCESS_NETWORK_STATE`,
`WRITE_EXTERNAL_STORAGE` (maxSdk 28; dropped 23 Dec 2026 — API 28's
default folder is the app's own external Downloads, no storage
permission declared) and the WorkManager-merged `WAKE_LOCK` — the rest
inherited, none needed by the MVP as cut (`INTERNET` is the one
permission the MVP does need, for the ERP/public fetches). `FOREGROUND_SERVICE` appears in
the manifest only as a `tools:node="remove"` entry stripping WorkManager's
merged declaration, so the permission is not held; do not actually add
one without the same justification. Firebase Messaging is absent; Play in-app-update
is **present today and keep-or-remove is still Kunal's open decision**
(§7) — this list does not pre-decide it. The sideload update check (K)
replaces Play-update if distribution is sideload/closed-track, so users never
strand on broken parsers (F31).

**Release checklist (F31)**: targetSdk explicit (Play enforces recent target API;
Kotlin Toolchain default unstated — set it, don't inherit it); versionCode
monotonic bump per release with versionName scheme; release keystore custody +
offline backup (losing it ends Play updates for that applicationId); update channel
per distribution path; **ABI decision with numbers**: armeabi-v7a doubles native
build cost — keep for release only if the MITAOE user base plausibly includes
32-bit devices, else arm64-only and say so in the listing.

### Testing phase — 5-loop verification (Kunal's standing order, 21 Dec 2026)

After the app is built, it is tested thoroughly before any release: code read
line by line, all tests run, the full loop repeated **at least 5 times**,
including security testing — everything possible. No time pressure; quality
and completeness first. Each loop is documented with numbers (run links,
test counts, findings opened/closed) in COORDINATION.md; a loop with an
unexplained red item does not count as clean.

1. **Stage 1 — compile/CI:** both workflows (App Build, Rust Check) green on
   the same commit: detekt, Rust fmt/clippy/test, cargo-deny, both-ABI
   native build, Kotlin build + tests, APK artifact verified. This loop
   starts at Phase 0.5 and re-runs on every push thereafter.
2. **Stage 2 — unit + parser fixture tests:** every Rust/Kotlin test suite
   green; every ERP page spec has scrubbed fixtures + goldens; parser drift
   guards proven to fail loudly on mutated fixtures.
3. **Stage 3 — line-by-line code review:** every module read end to end
   (design, themes, shell, features, core, Rust crates), findings logged
   and fixed or explicitly accepted with reason; rename leftovers
   (mitaoemate/mmate strings, deep links, log tags) grepped to zero or
   justified.
4. **Stage 4 — security audit:** credential sealing (Keystore), session
   handling/expiry, no secrets or real student data in repo/history,
   consent gate, network scope (ERP + public sources only, no telemetry
   by default), dependency audit (cargo-deny + Kotlin deps), permissions
   audit, WebView escape-hatch review incl. verifying no payment
   surface, pay button or payment-page deep link exists anywhere (§4d).
5. **Stage 4.5 — device pass (part of every loop):** APK installed on
   emulator + 1 physical device: cold start, mock-login flow, offline
   relaunch with cache, widget render. A crash-on-launch build must not pass.
6. **Repeat:** stages 1–4.5 again in full on the fixed tree, per the
   counting rule below (the repeat is the next loop, not a sixth stage).

   **Counting, defined:** 1 loop = one full pass of stages 1–4.5
   on one commit. Minimum **5 loops** before release, the **final 2
   consecutive clean**. Push-triggered CI during development is stage-1
   evidence, not a loop. Clean = 0 blocker, 0 major; minors fixed or
   accepted in writing with owner + expiry. Owner: Kunal (sign-off);
   stage-3 reviewer must not be the code's author where possible.
   Numeric exit criteria: stage 2 — test counts recorded and >= previous
   loop baseline, >=25 fixture/golden pairs (one per **active** ERP page spec;
   the disabled `HOSTEL_FEES` spec is excluded until a non-payment read
   source is verified, §4d), drift-guard mutations killed >= 25 (one per
   active spec); stage 3 — module
   inventory with LOC checked off 100%; stage 4 — secret scan (gitleaks)
   over full history clean, cargo-deny green, Kotlin dependency audit
   recorded. Release gate: sign-off line in COORDINATION.md naming exact
   SHA + both workflow run URLs.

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
   (`data_extraction_rules.xml`/`backup_rules.xml` — only
   `files/settings.json` included in cloud-backup/device-transfer, ERP
   session/password and cached pages excluded there; cross-platform
   Android-to-iOS transfer is opt-in and, with no
   `<cross-platform-transfer>` section, this app does not participate
   (enabling it later needs its own rules); and that file also carries
   student id/contact/URI/legacy OTP state and toggles incl. the
   Assistant consent on-state per its own XML warning;
   narrow-vs-keep is UNDECIDED, Kunal, §7) are
   re-audited in Phase 1 against what the app actually stores (cookie jar, cache
   JSON with marks/fees) — credentials/session excluded from backup. Logs:
   JSON-lines logs + `logs-pull` must never contain credentials, cookies, or page
   HTML; developer module debuggable-gated, not absent from the binary (§2a). Demo mode labelled (§3c).
7. **Excision/rewrite/toolchain/CI** (§8) — Phase 0.5 gate, measured latency, Gradle exit
   costed. No local compile remains a real constraint, priced in §9.
8. **Fixture leak** (§5 protocol + playbook, F25).
9. **MCP surface (loop 3, §4e).** An MCP client is an AI acting with the
   student's data: mitigated by read-only-first, local-stdio-first,
   consent scopes, redacted profile, writes off by default with two-step
   confirm, no payment in app or via MCP (§4d), cache-first rate limits gentle to
   the ERP, audit log + revoke. The hosted-remote variant is the real
   risk multiplier (credential custody, abuse, cessation load) — hence
   gate D3 and the no-password-server-side-by-default rule; if the
   session-proof pattern is infeasible, hosted remote simply does not
   launch. Residual: a student who grants a client read scope has
   shared their academic data with that client — consent copy must say
   exactly that.
10. **Stale/conflicting public data (loop 4, §3b/§4b).** Calendar windows
    contradicted the real MSE timetable (21–28 Sep vs 5–9 Oct), the mess
    PDF is 2024-25, placement numbers conflict by year, and the OPAC is
    IP-only HTTP. Mitigated by source+date on every public surface,
    timetable-parser-over-calendar precedence, stale-menu guard,
    year+source citation, no OPAC embedding and no guessed URLs
    (YourDost/Ranangan). Residual: a public source can go stale between
    checks — §11 termly currency check is the control.
11. **Writes (loop 2, §4d) + payment scope.** A wrong OD/grievance/
   registration submit is a real-world action on the student's record:
   mitigated by read-first shipping, two-step confirm, one-POST-no-retry,
   read-back verification. Payment risk is removed by scope, not by
   handling: no payment in app or MCP (Kunal, 21 Dec 2026, like Vitap
   Mate) — no gateway, pay button or payment WebView; the ERP payment
   pages are not parsed or navigated to, and fees are read-only display.

## 11. Ownership and maintenance model (F21)

The maintainer is a student at **another college** (Kunal, VIT-AP); the MITAOE
user/tester is **one friend** with the live login and device. That dependency is
now named instead of assumed away:

- **Roles**: Kunal — maintainer, release/distribution owner, D2/D3 decision owner (D1 settled leave-as-is, 23 Dec 2026),
  support triage. Friend — recon participant, fixture capture (secure-card, own
  account), device testing, first reporter when the ERP changes. No one else holds
  credentials; no credential is ever shared with Kunal or any agent.
- **ERP drift**: MasterSoft updates/semester rollover/fee-head changes will break
  parsers at the worst times (results/fees weeks). Fix loop: friend reports →
  friend captures new page under §5 protocol → parser fix + golden → CI → release.
  Expected turnaround is days, and the app must degrade (drift guard, staleness,
  open-ERP link) rather than mislead in the meantime. There is no SLA; the listing
  and About screen say so plainly.
- **Upstream sync policy**: inspiration-only means no merge path and no cherry-picked logic. Policy: **freeze** — read upstream fixes, implement our own version; only design/themes fixes may be copied over (with credit), since that copy remains approved. Divergence is accepted and recorded when a port is skipped.
- **Public-feed currency (loop 4)**: each term, re-check P4/P5 calendar+
  timetable, P6 fee figure, P9 mess-menu year and P8 alumni feed; a feed
  that cannot be re-verified is labelled stale or hidden, not left as-is.
- **Support load**: channel + owner named before release (Kunal; repo issues or
  a stated contact). Invite-only/closed growth vs public release is D2's call —
  public means public support load, chosen deliberately.
- **MCP ownership**: local stdio (N) adds docs/support load only. A
  Kunal-hosted remote (O, gate D3) makes Kunal an operator — uptime,
  abuse, key revocation, audit-log retention, and pausing the service
  within a day if MITAOE/MasterSoft objects (§10) — chosen deliberately
  at D3, never drifted into. User-hosted keeps that load with the
  student running it.
- **Continuity (LIFECYCLE.md §9)**: bus factor is 1 maintainer + 1 tester
  today; runbook in repo at first release, successor tester/maintainer
  recruited before final years, semester-start maintainer checklist each
  term, honest end-of-life (final release banner + export) if no successor.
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
| F9 | blocker | §8 Phase 0.5 green-CI-as-is gate before strip/rename; §0/§8 facts corrected (2 workflows, `libmmate_ffi.so`, 14+1 crates) |
| F10 | major | §8 toolchain bet stated, Gradle exit 5–10 d, local-build story as open decision, CI-only iteration repriced |
| F11 | major | §2c: BoltFFI rename own phase + bindings-diff gate; `mmate_ffi` kept until then; diagram shows current names |
| F12 | major | §0/§2d: residue corrected (54→55 `.kt`, ~405 files), grep-based rename audit, `mise.toml` stale tasks listed; credit links already fixed by coordinator, noted done |
| F13 | minor | §8: detekt mise task fix + `@ios` inputs dropped/justified, first detekt run in Phase 0.5 gate |
| F14 | minor | §8: CI latency measured at Phase 0.5, arm64-only debug + boltffi caching evaluated |
| F15 | major | §6/§7: font swap in Phase 1 (file + licence + credit + metrics pass); "same design" unclaimed until landed |
| F16 | major | §7 gate D2: name/distribution decision + fallback name + sideload plan before Play upload; disclaimer on login screen |
| F17 | major | §7: licences screen + asset inventory, `META-INF/**/LICENSE.txt`/`AL2.0`/`LGPL2.1` APK stripping fixed, VTOP captcha/CA/mess assets deleted, About credit to be verified in APK; README credit fixed, licences screen exists with Vitap Mate MIT entry, LICENSE holder verified/restored, packaging exclusions removed in source, built-APK verification pending CI |
| F18 | minor | §7: one icon variant for v1, coupled-change scheduling, outing/mess surfaces removed Phase 1 |
| F19 | major | §2a true MVP cut list + post-v1 re-entry criteria; every kept module justified |
| F20 | major | §2c D1 — **settled leave-as-is (Kunal, 23 Dec 2026 01:25 IST)**, not a pending gate; interim state named |
| F21 | major | §11 ownership model: maintainer at another college, friend dependency, fixture/triage roles, upstream freeze policy, pause/kill criteria |
| F22 | major | §5 recon includes ToS/college-policy reading; §10 posture + stop-request response plan |
| F23 | major | §2/§9C/K: invite/consent/Firebase/Play-update/permissions strip list; Play-policy workstream priced incl. closed testing |
| F24 | major | §1 principles: drift guard, freshness stamp, ERP-printed preference, semester-rollover, open-ERP escape hatch |
| F25 | blocker | §5 fixture protocol: structural rebuild preferred, scripted redaction + second-person grep, other-students' data ban, leak playbook |
| F26 | major | §10 threat model: rooted/unlocked limits on login screen, backup-rules re-audit, logs/developer-module removal, demo labelling, biometric-gate decision |
| F27 | major | §9 single bottom-up table, sum shown (35–60 focused days), calendar time stated, recon/scrubbing/device/closed-test priced |
| F28 | major | §4b: public sources verify-before-commit; PYQ cut from v1; "~5,795 papers" withdrawn as unsourced — **superseded loop 4**: figure verified (GitHub org `mitaoe` pyqs, 5,795), deep-link only with permission/credit (P3) |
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

### Loop 2 — ERP recon revision (21 Dec 2026)

Menu/dashboard/Complete-Detail recon landed; §0/§2a/§3a/§4/§5/§9 revised to
the real ERP. Feature map is now E1–E24 (17 verified, 1 verified-empty,
3 partial, 3 gated); OD, placement, holidays, assignments, mentor,
grievance, feedback, hostel fees and Course Registered added; library/mess/
transport dropped permanently (no ERP module); timetable is code-only (no
faculty/room); attendance carries the OD status + date-wise popup with an
app-side 75% line; internal marks render the component popup generically;
Result/Marks empty → SGPA unverified. MVP re-scoped to read-all v1
(E1–E20+E24) + write-later v1.1 (historical; writes pulled forward 22 Dec, §4d; the payment
handoff recorded here was superseded the same day by loop 5 — no
payment in app). Effort re-priced: v1 37–61 focused days, +4–7 for
writes. SCREENS.md revised in the same change.

### Loop 3 — MCP decision (21 Dec 2026)

Kunal asked whether an MCP server like Vitap Mate's will also be made —
**answer: yes** (§4e, E25). Added: MCP scope + 12 read-only tools first
(`get_attendance` subject+date-wise, `get_timetable` today/week,
`get_marks` internal components, `get_fees` incl. hostel, `get_notices`,
`get_exams` incl. admit-card seat, `get_placement`, `get_holidays`,
`get_courses`, `get_profile` redacted, `get_od_records`,
`get_assignments` count; 75% buffer/skip enrichment only once the rule
is sourced) + 2 write tools later (`apply_od`, `submit_grievance`, off
by default, two-step confirm; no payment in app or via MCP, loop 5), following the
upstream pattern (29 tools, 24 read/5 write, OAuth 2.1 + access keys,
session never shared raw, consent gate). Phase placement: after the
core app data layer works (parsers verified vs real ERP), reusing
`erp-proto`/`erp-client`/`erp-analytics`/`mmate-core`;
`erp-mcp`/`erp-engine`/`erp-verifier` frozen-and-excluded at Phase 1
become `mmate-mcp`/`mmate-engine` adapted or rewritten. D1 narrowed
accordingly (§2c: "phone-only forever" superseded for MCP, v1 app still
phone-only); hosting/credential custody is new gate D3 — local stdio on
the student's machine first, hosted remote (user- or Kunal-hosted) only
with no ERP password server-side by default and a feasible
session-proof (Burn-After-Proving-style) design, else no remote launch.
Security: scoped/revocable access keys + OAuth 2.1, ERP-gentle rate
limits through the app cache path, audit log, revoke. Effort priced
separately in §9N–P (N 6–10 d local read-only; N+O 14–24 d with hosted
remote; N+O+P 17–29 d with write tools) — **not** inside v1's 37–61 d.
ARCHITECTURE.md §12 + §8/§11 updated in the same change.

### Loop 4 — web second pass (21 Dec 2026)

Second-pass public web check folded into §0/§2a/§3b/§4a (E7/E8/E10/E15)/
§4b/§4c/§7/§9/§10/§11; SCREENS.md revised in the same change. Verified:
only 2 subdomains (`moodle`, `alumni` with public jobs feed + salary
bands); mess-menu PDF dated 2024-25; library OPAC IP-only HTTP; no public
results/exam-form/fee/placement/transport portals, faculty directory or
class timetable; FY 2026-27 fee ₹2,12,737; calendar MSE 21–28 Sep vs
actual timetable 5–9 Oct; Electronics & Computer branch, 2026 intake 120;
MahaDBT 2.0 scholarships; 22 club cards, Equilibrium tech fest, Ranangan
no official page, TEDx dormant since 2023; GitHub org `mitaoe` pyqs
5,795 papers + cp-reminders active + notes site; hostel 4 blocks/386
seats; PMPML-only transport routes 119/200/327/344/360/361/B2; placement
numbers conflict by year; no MITAOE YourDost URL found. Inferred policy:
ERP is the route where no portal exists; never hard-code exam dates
(parse timetables, source+date); stale-menu guard; do not embed OPAC,
build for Ranangan, or link a guessed YourDost URL; PYQ/notes deep-link
only with permission/credit. Conflicts corrected: "library/mess/transport
dropped permanently, no tiles" now scopes to ERP features only (P9/P10
public, P11 link-out-at-most); PYQ "cut/unsourced" replaced by P3;
clubs/fest "unverified long tail" replaced by 22 clubs + Equilibrium
(Ranangan/TEDx handled above); fee figure added (none was stated);
public feeds priced as package Q 5–8 d post-v1, outside the v1 37–61 d
total, superseding the old PYQ +5–8 d hosting allowance.

### Loop 5 — no-payment decision (21 Dec 2026, Kunal)

**Decision: no payment in app (like Vitap Mate); fees read-only only.**
Do not copy/build the payment part: no Online Payment / Online Payment
Hostel flows, no HDFC gateway, no Pay Now / pay button, no payment
WebView — in the app or via MCP (the MCP payment-never rule now extends
to the whole app). Fees read-only display stays
(total/paid/balance/due/instalments/fine + due-date reminders). The ERP
payment pages exist (recon fact) but are OUT OF SCOPE — not parsed, not
navigated to; E7 reads the Fees Details tab, E8 hostel display is
partial until a non-payment read source is verified (§5 item 9), and
E24's WebView is a non-payment escape hatch only. No "pay on ERP
portal" link added; generic-portal-link-on-fees-screen and WebView
manual-navigation blocking are open questions for Kunal (§4d). Effort:
payment was never separately priced (bundled in §9I handoff + §9J
return-flow test, both removed) — **delta 0 priced days, v1 stays
37–61**. ARCHITECTURE.md, SCREENS.md, ERP-DATA-LAYER.md,
ERP-MECHANICS.md and COORDINATION.md updated in the same change. Code
follow-up (not done here, docs-only change): remove/retire any
`hostel_fees` page spec routed via Online Payment Hostel and any
gateway field in fee types before those parsers are built on.

### Loop 6 — inspiration, not patched copy (21 Dec 2026, Kunal clarification)

**Clarification: do not copy Vitap Mate code and patch its connections;
take inspiration from its code/design and write the code ourselves
properly. Design/themes copy remains approved; logic, data layer and
screens are written clean for MITAOE, not patched VTOP code. Where copied
code causes dangling churn, rewrite fresh.** This supersedes the
copy-first framing of loops 1–5 wherever they conflict: §2 module
decisions are now copy (design/themes only) / write clean / drop;
§6 is "copy the design, write the screens"; Phase 0.5 is toolchain
proof on design copy + clean skeleton, not green-at-any-cost on the
copied tree; Phase 1 is excision + clean skeleton, not strip/prune/
rename; the F11 FFI-rename phase is deleted (clean FFI named
`mmate-ffi` from the start, MITAOE types only); D1 loses "adapt the
frozen crates" as an option (reference or delete); MCP crates are
written clean with upstream read for pattern only. Effort re-priced
honestly in §9: B 6–9→4–7 and C 1–2→0–1 (delete wholesale beats
pruning/patching), F 3–5→4–6, G 5–8→7–11, H 3–5→4–7, I 6–10→8–13
(clean writing costs more than adapting), N 6–10→7–11; **v1 37–61 →
40–67 focused days, v1+v1.1 41–68 → 44–74, MCP local 7–11 /
with remote+writes 18–30**. The price holds only because the clean
core is deliberately narrower than upstream (MITAOE read-all only);
replicating upstream breadth clean would invalidate it. Historical
loop 2–5 figures above are left as recorded and are superseded by
this loop. ARCHITECTURE.md and COORDINATION.md updated in the same
change; SCREENS.md / RUST-CORE.md / ERP docs still carry copy-adapt
wording in places and are stale on this point until their owners
revise them (flagged in COORDINATION). No code was changed by this
docs revision.
