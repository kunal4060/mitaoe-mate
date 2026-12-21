# Agent coordination — MITAOE Mate build

Hub: coordinator agent (depth 1). Workers: depth-2 subagents, one workstream each.
Cross-agent communication routes through the hub (subagent.send) and shared files
in this repo (docs/*.md). Workers must not block silently: if you need another
workstream's output, note it under "Requests" below and in your final report;
the hub routes it and can send follow-ups back and forth.

## Graph

```
Kunal -> main agent -> coordinator (hub)
                         |- plan+design         -> docs/PLAN.md, DESIGN-AUDIT/REVIEW.md, SCREENS.md
                         |- erp-data-layer      -> rust/erp-proto/, docs/ERP-DATA-LAYER.md, ERP-MECHANICS.md
                         |- p0-purge            -> excise copied logic (remote/otp/gmail etc.), clean-write login/settings/core; account deleted, not patched
                         |- new-screens         -> features/fees|notices|od|admitcard/, design/
                         |- mcp+public          -> rust/mmate-mcp/, rust/public-proto/
                         |- rust-core           -> docs/RUST-CORE.md, rust/ARCHITECTURE.md
                         |- ci+docs             -> .github/workflows/, scripts/ci-annotate.sh, docs/CI.md, docs/COORDINATION.md
                         |- branding/i18n       -> app/res/ (incl. values-hi/, values-mr/), docs/BRANDING.md
                         |- red-team            -> docs/RED-TEAM-2.md (findings only, no code)
                         `- coordinator         -> scaffold, integration, push, CI dispatch/verify
```

Nesting limit: depth-2 workers cannot spawn further in this runtime, so the
graph is hub-and-spoke with back-and-forth via the hub + these shared files.
Workstream names above are roles, not agent identities: the hub assigns one
owner per row at a time and reassigns explicitly; a worker who finds its
files being edited by someone else stops and reports to the hub instead of
merging blind (the tree has been edited live by several workers at once).

## File ownership (avoid conflicts)

One writer per path. Cross-cutting files are hub-only: request the change
under "Requests" or in your final report, don't edit them from a workstream.

| Path | Owner | Notes |
|---|---|---|
| `docs/COORDINATION.md`, `project.yaml`, `mise.toml` | coordinator (hub) | Shared state / module list / tasks; workers propose, hub applies |
| `.github/workflows/**`, `scripts/ci-annotate.sh`, `docs/CI.md` | ci+docs | ci-annotate is CI-load-bearing (docs/CI.md); interface changes need all 3 workflows updated together |
| `rust/erp-proto/**`, `docs/ERP-DATA-LAYER.md`, `docs/ERP-MECHANICS.md` | erp-data-layer | Mock fixtures only, no credentials, no payment parsing/navigation |
| `rust/vmate-core/**`, `core/**`, `features/login/**`, `features/account/**`, `features/settings/**` | p0-purge | RED-TEAM-2 P0-1/P0-2 by excision + clean rewrite (21 Dec clarification): delete copied logic, write MITAOE login/settings/core ourselves; test failures in copied code are deleted with it, never fixed by repairing its connections |
| `features/fees/**`, `features/notices/**`, `features/od/**`, `features/admitcard/**`, `design/**` | new-screens | New feature modules register in `project.yaml` via hub only |
| `rust/mmate-mcp/**`, `rust/public-proto/**` | mcp+public | Payment-never in MCP; no ERP credentials |
| `app/res/**`, `docs/BRANDING.md` | branding/i18n | strings.xml + values-hi/mr; other workstreams request string keys, don't add inline |
| `docs/PLAN.md`, `docs/DESIGN-AUDIT.md`, `docs/DESIGN-REVIEW.md`, `docs/SCREENS.md`, `docs/ARCHITECTURE.md`, `docs/LIFECYCLE.md` | plan+design | Decision changes also get a line in the Decisions log below (hub) |
| `docs/RED-TEAM-2.md`, `docs/PLAN-REVIEW.md` | red-team / reviewers | Findings only; fixes belong to the owning workstream above |
| `rust/Cargo.toml`, `rust/Cargo.lock`, other `rust/vmate-*`, `rust/vtop-*` crates | coordinator (hub) | Legacy crates being deleted/renamed in Phase 1–2; no workstream edits without hub assignment |
| `app/module.yaml`, `shell/**`, `widgets/**`, `themes/**`, remaining `features/**` | coordinator assigns per task | Hot shared surface (nav, app config); claim via hub before editing |

Rules: (1) edit only your row; (2) if your fix needs another row's file,
note it under Requests and finish everything else first; (3) docs-only
tasks touch only the docs named in the task; (4) nobody pushes except the
coordinator (and the manual maintenance bot for verified fmt/lock commits).

## Shared facts (all workers)

- **Inspiration, not patched copy (Kunal clarification, 21 Dec 2026 —
  supersedes the earlier copy-first line).** Do NOT copy Vitap Mate code
  and patch its connections to MITAOE. Take inspiration from its
  code/design and write the code ourselves properly. **Design/themes
  copy remains approved** (MIT licence, credit retained: Graphite,
  cookie badge, floating pill nav, 6 themes, design primitives/tokens/
  motion). **Logic, data layer and screens are written clean for
  MITAOE** (same data technique as inspiration: authenticated session,
  page specs/parsers, sans-I/O proto, cache-first offline), not patched
  VTOP code. Already-copied non-design code is reference/scaffold
  evidence only: read it, learn, write our version. **Where copied
  code causes dangling churn (dead server/OTP/Gmail/VTOP wiring, rename
  residue, tests failing in unwanted code), delete and rewrite fresh —
  do not repair its connections to get green; a green build achieved by
  reviving unwanted upstream logic does not count.** Build/CI config
  may be reused as scaffold only where it drags no app logic; config
  referencing dead modules is rewritten clean. Own name/branding/icon:
  MITAOE Mate, com.mitaoe.mate. Effort re-priced in PLAN §9: v1 40–67
  focused days (was 37–61 copy-adapt-strip).
- Scaffold: 1,099 files copied from clean HEAD, package vitapmate->mitaoemate.
- MITAOE ERP (MasterSoft, mitaoe.mastersofterp.in) login recon DONE
  21 Dec 2026 (read-only, secure-card login by Kunal; see
  docs/ERP-MECHANICS.md). Workers: NO credentials anywhere, NO login
  attempts; mock fixtures only.
- VM: no Android SDK/cargo. GitHub Actions CI is the compiler. Be honest
  about verified vs not.
- Pushes to kunal4060/mitaoe-mate main are authorised (coordinator, plus
  the manual maintenance workflow bot for verified fmt/lock commits).
  scripts/ci-annotate.sh is CI-load-bearing (failure tails as annotations).
  No PRs/comments/issues anywhere else. Never touch upstream vitap-mate.

## Requests (workers append here if blocked on another workstream)

- (resolved) `mise run detekt` no longer lists deleted `iosApp/src`; its
  input list matches CI and it warns when local detekt != CI pin 1.23.8.

- shell+screens -> erp-data-layer: when proto types land, need field lists for
  fees (heads/instalments/receipts), notices (category/attachment/read-state),
  PYQs (source + paper metadata), admit card, marks IA sub-split, attendance
  history grain — SCREENS.md mock table is written against these; flag any
  field the ERP cannot supply so screens degrade instead of showing dead UI.
- shell+screens -> plan+design-audit: confirm design-primitive names/usage in
  SCREENS.md (heroCookie/ThemeBadge/ListGroup/ConnectedChoice/FloatingNavBar)
  match DESIGN-AUDIT.md, and Graphite naming vs the 8 registered theme packs.

## Decisions log

- 21 Dec 2026: copy-first approved (**superseded later the same day by Kunal's inspiration clarification below — design/themes copy only**); Google Sans Flex removed (licence),
  system font fallback; default server URL removed (local-only build);
  version reset to 0.1.0 / versionCode 1; iosApp excluded from scaffold.
- 21 Dec 2026 (coordinator, from rust-core requests): phone-only for now
  (no backend; convex/shared fate deferred, server crates frozen until
  Phase 1 deletion decision with Kunal). Crate naming: mmate-* for core
  crates, erp-* for data layer, pending Kunal confirm before Phase 2 rename.
- 21 Dec 2026 Kunal: no payment in app (like Vitap Mate); fees
  read-only only. Do not copy/build the payment part: no Online
  Payment / Online Payment Hostel flows, no HDFC gateway, no Pay Now /
  pay button, no payment WebView — in app or MCP (MCP payment-never
  extends to the whole app). Fees read-only display stays
  (total/paid/balance/due/instalments/fine + due-date reminders). ERP
  payment pages exist but are OUT OF SCOPE — not parsed, not navigated
  to; E7 reads the Fees Details tab, E8 hostel display partial until a
  non-payment read source is verified. No "pay on ERP portal" link;
  generic-portal-link + WebView manual-navigation blocking are open
  questions for Kunal (PLAN §4d). Effort delta: 0 priced days (payment
  was bundled in PLAN §9I/§9J, both cleaned; v1 stayed 37–61 at that point — later re-priced 40–67 by the inspiration clarification below). Docs
  updated: PLAN, ARCHITECTURE, SCREENS, ERP-DATA-LAYER, ERP-MECHANICS.
  Code follow-up owed (not done in the docs change): retire/re-route
  the `hostel_fees` spec routed via Online Payment Hostel, drop the
  fee `gateway` field, and never resolve the Online Payment menu
  labels to hrefs.
- 21 Dec 2026 Kunal clarification: **inspiration, not patched copy.**
  Do not copy Vitap Mate code and patch its connections; take
  inspiration from its code/design and write the code ourselves
  properly. Design/themes copy remains approved (design/, Expressive +
  theme packs, primitives/tokens/motion; MIT licence + credit
  retained). Logic, data layer and screens are written clean for
  MITAOE, not patched VTOP. Already-copied non-design tree is
  reference/scaffold evidence only; where copied code causes dangling
  churn, delete and rewrite fresh — green-by-reviving-unwanted-logic
  does not count, and Phase 0.5 is redefined as toolchain proof on
  design copy + minimal clean skeleton (PLAN §8), Phase 1 as excision
  + clean skeleton (not strip/prune/rename), F11 FFI-rename phase
  deleted (clean MITAOE-only `mmate-ffi` from the start), D1 narrowed
  to delete-vs-reference (no adapting frozen crates, MCP included —
  `mmate-mcp`/`mmate-engine` written clean, upstream read for pattern).
  Effort honestly re-priced (PLAN §9): B 6–9→4–7, C 1–2→0–1 (delete
  wholesale beats pruning/patching), F 3–5→4–6, G 5–8→7–11, H 3–5→4–7,
  I 6–10→8–13, N 6–10→7–11; **v1 37–61 → 40–67 focused days,
  v1+v1.1 44–74, MCP local 7–11 / with remote+writes 18–30**. Price
  holds only for the deliberately narrow MITAOE-only core; replicating
  upstream breadth clean invalidates it. Docs updated in this change:
  PLAN, ARCHITECTURE, COORDINATION. **Stale on this point until their
  owners revise:** SCREENS.md, RUST-CORE.md, ERP-DATA-LAYER.md,
  ERP-MECHANICS.md, DESIGN-AUDIT/REVIEW.md still carry copy-adapt
  wording in places — PLAN/ARCHITECTURE win where they conflict.
  Code follow-up owed (not done in this docs change): workers stop
  patching copied-logic connections; hub to re-scope in-flight
  purge/adapt tasks as excise + clean-write.
- 21 Dec 2026 (Kunal's standing testing order): after build, 5-loop
  verification before release (PLAN §9 "Testing phase"): 1 compile/CI all
  workflows green, 2 unit+parser fixture tests, 3 line-by-line code review
  per module, 4 security audit (credential sealing, session handling, no
  secrets in repo, consent, network scope, dependency audit), 5 repeat full
  loop until clean — minimum 5 documented loops, each with numbers here.
  Loop 1 started Phase 0.5 (evidence below): App Build green once at
  `4b79a2d3`; Rust deny + fmt green, erp clippy + workspace tests still red,
  so Loop 1 is not complete.

## Current state (synced with README, 21 Dec 2026 review-fix pass)

README.md Status is the public statement; this section is the same state
with evidence, so the two cannot drift. Where older entries below
(design-review / red-team-2 summaries, Loop 1 snapshot) disagree with
this section, this section wins and the older entry is history.

- **Demo-only build; ERP login hard-disabled** (README Status).
  `features/login/.../LoginScreen.kt` has no username/password field;
  its only sign-in call passes the demo constants (`DEMO_USERNAME`,
  LoginScreen.kt:101,267) and it shows `loginSubtitleDemo` /
  `loginDisclaimerDemo` (LoginScreen.kt:149,214). The non-demo login
  strings in `design/.../Strings.kt` + `app/res/values{,-hi,-mr}` now
  carry the same demo-truthful copy, so no string in the tree promises
  sign-in/sealing/captcha behaviour that is not built.
- **Phone-only, no server baked in.** `mise.toml:52,76` unset
  `VMATE_SERVER_URL`; `.github/workflows/android-build.yml:69` builds
  local-only. Legacy server code compiles only behind the
  off-by-default `remote-server` feature (`rust/vmate-core/Cargo.toml:15`,
  `default = []`).
- **No payment anywhere.** erp-proto: payment menu labels are
  excluded-only (`EXCLUDED_MENU_LABELS`, `rust/erp-proto/src/pagespec.rs:124-127`),
  `HOSTEL_FEES` spec disabled/out of registry (pagespec.rs:636-646;
  asserted in `rust/erp-proto/tests/fixtures.rs:581`), no gateway field
  (`rust/erp-proto/src/types.rs:615,663`). LIFECYCLE.md no longer
  describes a payment WebView/HDFC path.
- **ERP (vtop) feature out of navigation.** Not in any More group and
  not in `tabChoices` (fullScreen); registered only so its route stays
  behind the demo `available()` gate (`shell/src/mitaoemate/Features.kt`).
  Wrapped share card reads "MITAOE ALANDI, PUNE"
  (`features/wrapped/.../SlidesSummary.kt:314`); remaining "Amaravati"
  hits are legacy VTOP test fixtures + historical docs, not user-facing.
- **CI proof is exactly:** App Build green once (#22, `4b79a2d3`);
  Rust Check last evidenced RED (#15, `b6ad6bcb`); Maintenance green
  once (#1, pre job-split shape). No newer run is evidenced in-repo;
  local edits since are unverified until CI runs on them (VM has no
  cargo/Android SDK). Loop 1 is therefore still incomplete.

## Exact remaining blockers (evidence, 21 Dec 2026)

1. **Rust Check not green on any current head.** Last evidence #15:
   erp-proto clippy 1 error (`tests/fixtures.rs:494`, E0277) so erp
   tests never ran; workspace tests 474 passed / 4 failed / 2 ignored.
   The fixtures.rs:494 line now reads `items.contains(&label)` with
   `items: &[&str]` (pagespec.rs:94), which is type-correct on
   inspection — but that is not a CI result. Blocker closes only with
   a green Rust Check run on the same head as a green App Build.
2. **The 4 failing vmate-core tests are still in the tree** (purge
   code, delete/rewrite — do not fix in place):
   `demo::tests::demo_preview_stays_in_ram_and_preserves_saved_account`
   (`rust/vmate-core/src/demo/tests.rs:215`), two `remote::backend::auth`
   tests (`.../remote/backend/auth/tests.rs:63,105`), and
   `tests::calls_log_ms_and_outcome_without_secrets`
   (`rust/vmate-core/src/tests.rs:40`).
3. **P0-2 purge not done:** `mod gmail; mod otp; mod remote;` still in
   `rust/vmate-core/src/lib.rs:73,80,82` (gated, not deleted). Gate
   stays open until deletion or Kunal's D1 delete-vs-freeze decision;
   README's "removal tracked as P0 purge" is the accurate wording.
4. **Real ERP login blocked on erp-client:** erp-proto is a Rust
   workspace member (`rust/Cargo.toml:5`) but nothing in
   `shell/`, `core/` or `app/` module.yaml depends on an ERP data
   layer, and there is no MasterSoft client with manual captcha /
   no-silent-re-login yet. Until then demo-only (P0-1 gate) stands;
   P0-4 (auth failure taxonomy) and P0-5 (TermKey) gate that wiring.
5. **Maintenance job-split unproven:** verify/commit token isolation
   (P0-3) is in `.github/workflows/maintenance.yml` and its verify
   step now mirrors all six rust-check feature-isolation checks, but
   no dispatch of the split shape is evidenced; first green manual
   dispatch is the proof. `rust/erp-proto/Cargo.lock` still does not
   exist as a standalone file (workspace lock covers it as a member;
   isolated-job `--locked` relies on that).
6. **P0-6 / planner:** ERP OD/attendance rule unmeasured, so no
   attendance planner ships; ERP-printed values only. Open questions
   for Kunal unchanged: WebView manual-navigation to payment pages,
   v1 OD apply via WebView vs records-only (PLAN §4d).

The P0 checkboxes in the red-team-2 summary below are gates, not a
status board: P0-1 is mitigated by demo-only, P0-3 implemented-but-
unproven (blocker 5), P0-2/4/5/6 open as above.

## Verification loops (numbers, appended per loop)

- Loop 1 / Phase 0.5 (in progress; snapshot 21 Dec 2026 ~16:45 IST).
  Job logs are unreadable from the VM (API wrapper truncates non-JSON), so
  all causes below come from ci-annotate annotations on the check runs —
  that mechanism works and is now load-bearing (docs/CI.md).
  - **App Build #22 GREEN once**:
    https://github.com/kunal4060/mitaoe-mate/actions/runs/50783384858
    (manual dispatch, head `4b79a2d3`, 18m38s) — detekt PASS, Build APK
    PASS incl. `./kotlin test`; debug APK 31.7 MB (artifact
    `mitaoemate-debug-apk` 30.2 MB), both ABIs' `libvmate_ffi.so` verified.
    compileSdk 37.1 installed explicitly (`platforms;android-37.1`).
    App Build #23–#29 cancelled by concurrency during a push burst (not
    failures); #30 at `b6ad6bcb` in progress at snapshot:
    https://github.com/kunal4060/mitaoe-mate/actions/runs/50787815447
  - **Rust Check #14 RED**:
    https://github.com/kunal4060/mitaoe-mate/actions/runs/50786850939
    (head `12b2ea17`) — cargo-deny PASS, fmt (workspace + erp) PASS,
    workspace clippy PASS; erp-proto clippy FAIL (7× E0599 `is_empty`
    missing on `PageSpec`, tests/fixtures.rs:54/82/154/161/265/277/356,
    so erp tests never ran); workspace tests FAIL (`vmate-core` 473
    passed / 5 failed / 2 ignored: demo preview, otp gmail-refusing,
    remote-auth ×2, calls-log).
  - **Rust Check #15 RED**:
    https://github.com/kunal4060/mitaoe-mate/actions/runs/50787815496
    (head `b6ad6bcb`) — deny + fmt + workspace clippy PASS again;
    erp-proto clippy FAIL down to 1 error (E0277 `str` vs `&str`,
    tests/fixtures.rs:494); workspace tests FAIL 474/4/2 (otp test fixed;
    demo preview, remote-auth ×2, calls-log remain — all in P0-purge code).
  - **Maintenance #1 GREEN**:
    https://github.com/kunal4060/mitaoe-mate/actions/runs/50782787047 —
    fmt/lock refresh verified in-job, bot-committed. That is what turned
    fmt + deny green (Rust Check #8 at `e413ab10` was red on fmt workspace,
    fmt erp-proto, cargo-deny; App Build #17 detekt had passed).
  - Loop 1 exit criterion not met: needs Rust Check fully green and App
    Build green on the same head. Remaining blockers: erp fixtures compile
    error, 4 vmate-core test failures in purge code.

- design-review (21 Dec, 3-loop critic) -> build team: see
  docs/DESIGN-REVIEW.md. P0 before any student sees app: strip
  server-consent/handover + OTP/Gmail/invite code; neutralise erp-proto
  payment remnants in code (gateway field, HOSTEL_FEES routing, menu-label
  href exclusion); fix login Open ERP -> vtop.vitap.ac.in
  (LoginScreen.kt:395); login disclaimer + sealing explanation + captcha
  UX. P1: remove Debarred copy, timetable blank-room, marks obtained/max
  rework, build fees/notices/admit/OD screens, contrast floors (custom
  seed/glass), 48dp targets + density-fit, font decision (Inter/Roboto
  Flex), widget age + stale banner, system reduced-motion, badge/nav at
  fontScale>=1.3, Liquid Glass low-end gate, string-table extraction for
  Hindi/Marathi. Open for Kunal: WebView manual-navigation to payment
  pages; v1 OD apply via WebView vs records-only.

- red-team-2 (21 Dec, 4-loop fresh-eyes) -> build team: see
  docs/RED-TEAM-2.md for evidence/file:line. **P0 list — gates before any
  build leaves the team / first real ERP wiring; none may be waived by a
  workstream, only closed with evidence or by Kunal:**
  - [ ] **P0-1 Login sends MITAOE credentials to VIT-AP.** erp-proto is not
    in the app graph; live sign-in builds a VtopClient for
    vtop.vitap.ac.in, captcha auto-solved up to 40 attempts, silent
    re-login on — while the login disclaimer promises the opposite.
    Gate: hard-disable real login (demo-only) in any build that leaves the
    team until erp-client + manual captcha + auth safety land; disclaimer
    copy must not ship ahead of the behaviour it describes.
  - [ ] **P0-2 Server credential custody reachable in release.** remote/
    uploads ERP password + Gmail refresh token/client secret to a Convex
    server (server.rs:784-800), remembered consent sends unasked, arbitrary
    server row in Settings (scheme-prefix validation only), release flow
    defaults INTO server mode (mise bundle, firebase-distribute.sh,
    release.ts), Gmail OAuth locked to vitapstudent.ac.in with
    gmail.modify scope. Gate: delete (not unlink) remote/otp/gmail/
    vitian/convex + server row, or hard-gate out of release; local-only
    becomes the release default.
  - [ ] **P0-3 Maintenance CI write token + untrusted build code.**
    maintenance.yml persists `contents: write` then runs cargo clippy/test
    (build.rs/proc-macros of ~350 crates incl. just-updated ones);
    erp-proto has no committed Cargo.lock and zero cargo-deny coverage;
    verify→`pull --rebase` TOCTOU pushes an unverified product.
    Gate: token isolation, erp-proto lockfile + deny coverage (docs/CI.md).
  - [ ] **P0-4 No auth failure taxonomy.** Captcha/lockout/expired/
    wrong-format collapse into "retry" that replays the same credentials;
    no attempt budget/cooldown; username format (email vs numeric ID)
    unguarded, Rust upper-cases it. Gate: distinct states + copy,
    non-replay exits, attempt budget before any real login.
  - [ ] **P0-5 Choose-semester dead-end + semester identity.** Empty list
    = infinite spinner or banner + disabled Continue with no escape;
    cache keyed by semester without session, so label reuse across
    sessions overwrites the archive. Gate: opaque TermKey {session,
    semester} before first real sync; every selector state has an exit.
  - [ ] **P0-6 Drift misclassified + OD maths contradictory.** No
    drift/partial-sync problem kind; empty parse can overwrite good
    cache; erp-proto computed %/planner ignore OD while copied calculator
    assumes OD turns absents present. Gate: drift kind + empty-parse
    guard; measure the ERP OD rule before shipping any planner
    (unknown cohort = ERP-printed values only).
  P1: AMARAVATI share card, Built by Aster0, upstream Discord, 236 VTOP
  strings, VIT rules (75%/grades/CAT/slots/mess menu json), Outing/
  Biometric/Mess/vtop nav, dead mise check/release/iOS/server tooling,
  scrub rust/*.md infra, Developer-mode release gate, cookie jar plaintext
  base64, 40 fetch lanes + spoofed UA, sync gate in apply()/worker,
  sign-out retention, password always-saved + Credential Manager sync,
  CI --locked/SHA-pin/R8/targetSdk/licence texts, staleness/widgets age,
  partial-sync generation, clock IST leaks, slot/date normaliser,
  empty-state taxonomy, fees headline/overdue maths, notice URL persistence.
  P2: second recon account before type freeze, graduation archive,
  Hindi/Marathi string extraction now-or-never, theme-pack cut + Liquid
  Glass low-end gate, About/licences/privacy/Data Safety.

## Looping graph (Kunal's order, 21 Dec 2026)

Every workstream loops **build -> critic verify -> fix -> re-verify** until
clean; no workstream closes on its own say-so. This file is the single
source of truth for decisions; contradictions between docs/code/decisions
(payment removal, no-server/phone-only, login hard-disabled until
erp-client, semester lifecycle/TermKey, 5-loop testing) are flagged here
by whichever agent finds them, and the hub resolves before push.
Disjoint file ownership per worker; critic is never the author.
Loop record: round 1 critic (CI/maintenance) 2 blocker/8 major/9 minor ->
fixed same round; design 3-loop -> P0s fixed/gated; red-team-2 4-loop ->
6 P0s, fixes in flight; P0 critic verification: payment fully landed,
consent/OTP gated-not-stripped (2 blocker/6 major/7 minor) -> re-loop.
