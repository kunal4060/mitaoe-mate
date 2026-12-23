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
                         |- p0-purge            -> excise copied logic (remote/otp/gmail etc.), clean-write login/settings/core; account page clean-written, not patched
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
| `rust/mmate-core/**`, `core/**`, `features/login/**`, `features/account/**`, `features/settings/**` | p0-purge | RED-TEAM-2 P0-1/P0-2 by excision + clean rewrite (21 Dec clarification): delete copied logic, write MITAOE login/settings/core ourselves; test failures in copied code are deleted with it, never fixed by repairing its connections |
| `features/fees/**`, `features/notices/**`, `features/od/**`, `features/admitcard/**`, `design/**` | new-screens | New feature modules register in `project.yaml` via hub only |
| `rust/mmate-mcp/**`, `rust/public-proto/**` | mcp+public | Payment-never in MCP; no ERP credentials |
| `app/res/**`, `docs/BRANDING.md` | branding/i18n | strings.xml + values-hi/mr; other workstreams request string keys, don't add inline |
| `docs/PLAN.md`, `docs/DESIGN-AUDIT.md`, `docs/DESIGN-REVIEW.md`, `docs/SCREENS.md`, `docs/ARCHITECTURE.md`, `docs/LIFECYCLE.md` | plan+design | Decision changes also get a line in the Decisions log below (hub) |
| `docs/RED-TEAM-2.md`, `docs/PLAN-REVIEW.md` | red-team / reviewers | Findings only; fixes belong to the owning workstream above |
| `rust/Cargo.toml`, `rust/Cargo.lock`, other `rust/mmate-*`, `rust/erp-*` crates | coordinator (hub) | Legacy crates being deleted/renamed in Phase 1–2; no workstream edits without hub assignment |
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
  copy remains approved** (MIT licence, credit in README, LICENSE holder pending verification: Graphite,
  cookie badge, floating pill nav, 6 themes, design primitives/tokens/
  motion). **Logic, data layer and screens are written clean for
  MITAOE** (same data technique as inspiration: authenticated session,
  page specs/parsers, sans-I/O proto, cache-first offline), not patched
  ERP code. Already-copied non-design code is reference/scaffold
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
  labels to hrefs. **Update (shard-85 recheck, 21 Dec 2026): that
  follow-up has since landed** — `HOSTEL_FEES` is disabled/out of the
  registry, there is no fee `gateway` field, and the payment labels are
  excluded-only (evidence in Current state below); the sentence above
  is the historical state at decision time.
- 21 Dec 2026 Kunal clarification: **inspiration, not patched copy.**
  Do not copy Vitap Mate code and patch its connections; take
  inspiration from its code/design and write the code ourselves
  properly. Design/themes copy remains approved (design/, Expressive +
  theme packs, primitives/tokens/motion; MIT licence + credit in README;
  LICENSE holder pending verification). Logic, data layer and screens are written clean for
  MITAOE, not patched VTOP code. Already-copied non-design tree is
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
  **Update (shard-85 recheck, corrected round 3):** that stale list is
  NOT closed — SCREENS.md still carries many "Adapt" rows and
  copy-adapt/copy-first wording survives in several docs (mostly
  historical/superseded, e.g. DESIGN-AUDIT.md:430); PLAN/ARCHITECTURE
  still win on conflict until each owner revises.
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

## Current state (23 Dec 2026 truth; 21 Dec evidence below is history where it conflicts)

README.md Status is the public statement; this section is the same state
with evidence, so the two cannot drift. Where older entries below
(design-review / red-team-2 summaries, Loop 1 snapshot) disagree with
this section, this section wins and the older entry is history.

- **Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is uncalibrated/off; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth. Demo entry remains separate/labelled and must never render
  under a real identity (or vice versa). The 21 Dec demo-only evidence
  that stood here (no credential fields, demo-constant sign-in) is
  superseded history.
- **Phone-only, no server baked in.** `mise.toml:86,120` unset
  `MMATE_SERVER_URL`; `.github/workflows/android-build.yml:96` builds
  local-only. Legacy server code compiles only behind the
  off-by-default `remote-server` feature (`rust/mmate-core/Cargo.toml:14-15`,
  `default = []`), and the legacy ERP account proof is likewise off by
  default in the app FFI crate (`rust/mmate-ffi/Cargo.toml`, `default = []`;
  it was `default = ["proof"]`, so `page-proof` was linked into every app
  build — now it compiles only via explicit `proof`/`remote-server`).
- **No payment anywhere.** erp-proto: payment menu labels are
  excluded-only (`EXCLUDED_MENU_LABELS`, `rust/erp-proto/src/pagespec.rs:124-127`),
  `HOSTEL_FEES` spec disabled/out of registry (pagespec.rs:834-880;
  asserted in `rust/erp-proto/tests/fixtures.rs:575-583`), no gateway field
  (`rust/erp-proto/src/types.rs:819-821`). LIFECYCLE.md no longer
  describes a payment WebView/HDFC path.
- **ERP (erp) feature out of navigation.** Not in any More group and
  not in `tabChoices` (fullScreen); registered only so its route stays
  behind the demo `available()` gate (`shell/src/mitaoemate/Features.kt`).
  Wrapped share card reads "MITAOE ALANDI, PUNE"
  (`features/wrapped/.../SlidesSummary.kt:336`); remaining "Amaravati"
  hits are legacy ERP test fixtures + historical docs, not user-facing.
- **Post-wiring update (23 Dec 2026, local tree — not pushed):** the
11 implemented pages (Dashboard, Exam registration, Registered
courses, Placement, Mentor, Grievance, Feedback, Student detail,
Admit card, Assignments, OD) now have their bridge converters,
cached/fetch accessors and watch rows done, so real-account data and
the labelled demo bundle read through the same watch → envelope →
record path. Demo seeding covers the bundle's **26 keys** (demo
namespace + demo owner stamp only, never a real account's cache).
Demo-vs-real judgement is the **predicate-guarded multi-identity**
rule everywhere it is judged: any real identity in either slice wins,
blank/padded identities judge nothing, and the standing/demo signal
counts only when nobody is named — demo data must never render under
a real identity, or vice versa. The **exam-fee guard** is in:
"Apply for Exam Fees" (and its spelling/route variants) is refused
everywhere Online Payment is — menu, search, recents, navigation,
external open and form submit — while read-only Fees Details / Exam
Feedback stay listed; **payment never, fees read-only** (unchanged).
**Security F1/F2 fixes are in.** Theme packs carry their Material 3
**Fixed** colour roles (identical in light/dark/pure-black, per the
M3 definition) and per-pack **icon** overrides; whether themes /
Wrapped ship in v1 is still Kunal's pending decision, not settled
by this work. Local test snapshot (23 Dec 2026, pre-push tree; counts only, not a green claim): Kotlin 906/848/58 discovered @Test methods; mmate-core demo-filter 24, erp_recent 22; last recorded full mmate-core run 442 pass / 1 fail — failing test, run time and command not recorded, and no re-run is recorded after the 05:48 IST erp_recent.rs/demo.rs edits, so treat the 442/1 figure as stale until re-run. Manual captcha only; auto-captcha uncalibrated. No push, CI-green or APK claimed for this state. Those proofs come only after the branch is pushed and CI runs on that head, and
live ERP proof still needs the student-present manual-captcha
sitting. Pending decisions stay pending (flagged, not decided):
backup/data-extraction scope, D2 name/distribution, D3 MCP
hosting/credential custody, themes/Wrapped in v1 (full register in
docs/COORDINATION.md "Open decisions").
- **CI proof is exactly (current, 23 Dec 2026):** latest evidenced
  runs are **App Build #78 FAILED** and **Rust Check #42 GREEN**
  (01:14 IST check; #68–#78 failure sequence in
  docs/PER-ERROR-REPORT-23DEC.md). Earlier green baseline: App Build
  #60 + Rust Check #27 SUCCESS (22 Dec, debug APK uploaded). The
  21 Dec proof line this replaces (App #22 green once / Rust #15 RED /
  Maintenance #1) is dated history in the Loop 1 snapshot below. No
  per-head green pair is claimed for the current post-wiring tree:
  it is not pushed, and local edits are unverified until CI runs on
  that head (VM has no cargo/Android SDK).

## Open decisions — flagged only, NOT decided (21 Dec 2026 docs/config pass; targetSdk + D1 rows since SETTLED, marked in-table)

Recorded so they are not lost or silently settled by drift. This section
decides none of them; each needs its owner's explicit call, and code/docs
must not pre-empt it. Current state is stated as found on disk.

| Decision | Current state on disk | Options / what the call must settle | Gate |
|---|---|---|---|
| **targetSdk — SETTLED, pinned 37 (current truth, 23 Dec 2026)** | `app/module.yaml` pins all three explicitly: `minSdk: 28`, `targetSdk: 37` (pinned in `app/module.yaml:41`), `compileSdk: {apiLevel: 37, minorApiLevel: 1}` (Android 37.1, needed by Compose 1.13) — no toolchain default is relied on. (Dated history: the 21 Dec 2026 finding was "not stated anywhere", toolchain default unverified.) | Settled at 37; a future bump is a new explicit call, and the behaviour changes that level opts into must be tested before it ships | Settled — re-test behaviour on any future bump, before release/Play submission (PLAN F31) |
| **Backup / data extraction** | `allowBackup="true"`; `backup_rules.xml` + `data_extraction_rules.xml` are include-only `file/settings.json` for cloud backup + Android-to-Android device transfer (targetSdk is pinned 37, so the Android 12+ data-extraction rules apply; no `<cross-platform-transfer>` section, so the opt-in Android-to-iOS mode (which needs that section naming an iOS counterpart) does not include this app at all, and no encryption-capability condition on the cloud copy — the latter is part of this same undecided call, see the XML comments); keys/session/cache excluded in those two modes — **but `settings.json` is not pure preferences**: its on-disk shape `StoredSettings` (`rust/mmate-domain/src/policy/settings_rows.rs:960`) also carries, beyond ordinary preferences, `student` (the student username/ID, :984), `avatar_path` (bare confined avatar filename only, not a path and not the image, :972), `wrapped_seen`/`wrapped_hide_grades` (ID lists) + `wrapped_hide_name` (:985-987), `download_folder` (a chosen Storage Access Framework tree URI when set, :997), sync health stored as `sync_paused`/`sync_otp_misses` (:989-990), the `assistant` consent toggle (:980; its on-state is what AssistantFunctions checks before answering, and it restores onto a phone where it was never switched on), and `developer_enabled`/`inspect_traffic` (:974-975; the hidden Developer unlock and traffic inspection likewise restore) — so as-is, cloud backup and device transfer export that identity/URI/consent/developer data to Google Drive / a new phone alongside the preferences (`ForgetStudent`, :804-832, clears the identity cluster plus assistant/developer/inspect/sync-health, corroborating it is identity/consent data, not preferences; it does not clear `download_folder`). Legacy keys `otp_source`, `outing_contact` (a contact number), `sync_course` and `wrapped_hide_hostel` are no longer fields of `StoredSettings` and are ignored on read and dropped on the next rewrite, but a `settings.json` written by an older build and not yet rewritten since upgrade still contains them verbatim, and backup/transfer copies the file as-is — so those legacy values (incl. the contact number) can still leave the phone until the file is next rewritten | **Undecided — Kunal's call, with the field list above in view:** keep `settings.json` backup as-is knowing it includes the identity/URI/consent/developer fields (and any not-yet-rewritten legacy keys) above vs disable backup entirely vs narrow it (e.g. split identity/consent fields out of the backed-up file, or drop `settings.json` from cloud backup while keeping device transfer, or vice versa) vs widen/narrow the include set once real ERP storage exists; re-audit against actual MITAOE storage either way | Before real ERP login ships; re-audit in Phase 1 |
| **Themes** | 8 registered packs in `shell/src/mitaoemate/Themes.kt` (Expressive + BuiltInExtras from `design/`, plus 6 copied packs in `themes/*`); only the 6 `themes/*` packs are separate `project.yaml` modules — Expressive/BuiltInExtras ride the `design` module — detekt inputs are the module roots `app,shell,core,design,widgets,features,themes` (CI + `mise run detekt`), so all packs are linted and in the build; PLAN says cut from v1, keep until Phase 1 decides | Delete vs exclude-from-build vs ship some/all in v1; Theme Studio scope follows this call | Phase 1 (PLAN §2) |
| **Wrapped** | `features/wrapped` in `project.yaml`, registered route-only in `Features.kt` (no More group) but opened from More's card (`MoreScreen.kt:80` `item("wrapped") { WrappedCard() }`); PLAN/SCREENS say drop for v1, defer | Delete vs keep gated vs revive post-v1 as a clean-written semester story; share-card data source if revived | v1 scope freeze / Phase 1 excision |
| **D1 (server crates) — SETTLED, leave as-is (Kunal, 23 Dec 2026 01:25 IST)** | 8 legacy server crates still workspace members, compiled by CI; remote/proof behind off-by-default features; legacy ERP client not yet gated (README Status) | **Decided: leave as-is** — Kunal said "chhod de" (23 Dec 2026 01:25 IST); do not spend work deleting or freeze-excluding them, and do not re-raise D1 (PLAN §2c) | Settled — no gate |
| **D2 (name/trademark + distribution)** | App is named MITAOE Mate, `applicationId: com.mitaoe.mate` (`app/module.yaml`); unofficial disclaimer in README + login strings; no Play listing/sideload release evidenced in-repo | Rename-ready fallback name + applicationId, Play closed-testing vs sideload-first, response plan if MITAOE/MasterSoft objects (owner: Kunal, PLAN §7/F16/F23) — applicationId is immutable once uploaded, so this must not drift | Before any Play upload or wide release |
| **D3 (MCP hosting / credential custody)** | `rust/mmate-mcp` is local-stdio over the **real app cache** (`CacheCore` reads synced `erp_bridge` envelopes read-only, owner-verified; absent cache = `cache_unavailable`, never mock) plus a labelled `MockCore` behind `--demo` only; no network/credentials/hosting; hosted remote does not exist | User-hosted vs Kunal-hosted vs never-host, and what credential/session custody (if any) is acceptable (owner: Kunal, PLAN §4e); local stdio needs no D3 | Before any remote MCP work |
| **Font** | Upstream proprietary font removed; system fallback in use; no Inter/Roboto Flex file in tree | Inter (OFL) vs Roboto Flex (Apache) vs keep system font, with licence text + metrics pass (PLAN F15) | Phase 1 design swap |
| **Play in-app update** | Present today: `play:app-update` dep (`app/module.yaml`) + `app/src/mitaoemate/PlayUpdate.kt`, despite PLAN never-carry-over wording | Keep vs remove — explicit call, not an absence to assume either way (PLAN §7/F23) | Before distribution decision (D2) |
| **Biometric gate for credential use** | Real ERP login is enabled (manual captcha, 23 Dec); no biometric gate decision recorded | Gate credential use behind biometrics or not, and fallback UX (owner: Kunal, PLAN §7/F26) | Phase 2 |
| **WebView payment navigation** (OD apply decided 22 Dec, see log end) | In-app ERP browser (`features/erp`) is out of navigation/demo-gated and its payment guard refuses payment pages; OD apply is now app-submit via form discovery (Kunal 22 Dec 09:05 IST), not WebView/records-only | Whether manual WebView navigation that could reach payment pages is ever allowed (owner: Kunal, PLAN §4d) — payment-in-app itself is already decided NO; OD apply route is settled | Before real ERP login / v1 scope freeze |
| **Generic ERP portal link** | No pay/portal link in the fees surface; ARCHITECTURE §7.2 leaves only a generic portal link as Kunal's call, separate from the manual-WebView-navigation question above | Allow a generic (non-payment, no deep link to payment pages) portal link or none at all — fees stay read-only either way, payment-in-app is decided NO | Before real ERP login / v1 scope freeze (PLAN §4d) |
| **Local-build machine** | No local Android SDK/cargo on this VM; CI-only iteration, device testing planned around the friend's phone + CI APKs (PLAN §8) | Whose machine (Kunal's laptop / the friend's / neither) provides a local SDK + device, or stay CI-only and keep pricing that honestly (owner: Kunal) | Before Phase 1 effort is re-baselined |
| **Crate naming confirm** | `mmate-*` / `erp-*` naming in use for the new crates (`mmate-mcp`, `erp-proto`, `public-proto`); Decisions log records it as pending Kunal confirm before the Phase 2 rename | Confirm `mmate-*`/`erp-*` or pick another scheme before clean crates multiply under it | Before Phase 2 rename / new clean crates |
| **Signing-key custody + ABI set** | `signing: enabled` with no keystore evidenced; `abiFilters: [arm64-v8a, armeabi-v7a]` (`app/module.yaml`), arm64-only debug CI is a Phase 0.5 mitigation candidate (PLAN §8/F31) | Who holds the release keystore (+ backup/rotation), and release ABI set with size numbers — not settled by D2 alone | With D2, before any signed release |
| **Captcha handling** | **Manual captcha only now (23 Dec 2026); auto-captcha uncalibrated/off** (`AUTO_CAPTCHA_CALIBRATED = false`, no real sample yet) — the 22 Dec 08:20 auto-first order is not the shipped behaviour. No retry/lockout loop. Frequency/lockout/Remember-Me still unmeasured | Remaining: calibration samples + enable bar, ToS/Play reading (F22) before any auto-fill ships, session/lockout measurement | Calibration + F22 before auto-fill ships |
| **Icon colour variants** | 5 variants present today (yellow default/orange/green/blue/white aliases + `icon_colors.xml`, hard-coded again in `AppIcon.kt` + splash styles, docs/BRANDING.md); PLAN F18 targets one variant for v1, variants returning post-v1 as a coupled change | Confirm F18's one-variant v1 cut (and which colourway survives) vs ship all 5 — recolouring any one of the three coupled places alone breaks splash-exit icon detection | Phase 1 / v1 scope freeze |
| **Lifecycle register L1–L10** | docs/LIFECYCLE.md §11 holds its own open register (rollover confirm, CGPA rule, remote-config/telemetry, multi-account, alumni, successor/runbook, …); only D2 overlaps the table above | Each L-item needs its named owner/evidence by its stated gate; this row only flags that the register exists so it is not lost between docs | Per LIFECYCLE §11 gates |

Also flagged, not fixed here: (1) the coordinator push helper excludes
PNG/binary files — README now points at `docs/logo-preview.svg` so it is
not broken, but the helper still needs fixing/verifying before any
binary asset (incl. `docs/logo-preview.png`) is relied on in the pushed
tree, and the pushed tree should be checked for the SVG after the next
push; (2) `scripts/generate_logo.py` does not yet emit
`docs/logo-preview.svg`, so the SVG can drift from the PNG/vectors until
the generator learns it (docs/BRANDING.md); (3) the cookie jar's
embedded public-suffix subset is not the full PSL (docs/ARCHITECTURE.md
§2.3) — PSL dependency vs WebView enforcement vs accept-for-ERP-only is
an open call, lookalike-host behaviour is test-pinned meanwhile.

## Exact remaining blockers (evidence, 21 Dec 2026 — dated history; blocker 1 superseded by Rust Check #42 GREEN and blocker 4 superseded 23 Dec, see Current state / status sync)

1. **Rust Check not green on any current head.** Last evidence #15:
   erp-proto clippy 1 error (`tests/fixtures.rs:494`, E0277) so erp
   tests never ran; workspace tests 474 passed / 4 failed / 2 ignored.
   That line now sits at fixtures.rs:498 and reads `items.contains(&label)`
   against `MENU_SECTIONS: &[(&str, &[&str])]` (pagespec.rs:94), which is type-correct on
   inspection — but that is not a CI result. Blocker closes only with
   a green Rust Check run on the same head as a green App Build.
2. **The 4 failing mmate-core tests are still in the tree** (purge
   code, delete/rewrite — do not fix in place):
   `demo::tests::demo_preview_stays_in_ram_and_preserves_saved_account`
   (`rust/mmate-core/src/demo/tests.rs:238`), two `remote::backend::auth`
   tests (`.../remote/backend/auth/tests.rs:63,105`), and
   `tests::calls_log_ms_and_outcome_without_secrets`
   (`rust/mmate-core/src/tests.rs:40`).
3. **P0-2 purge not done:** `mod gmail; mod otp; mod remote;` still in
   `rust/mmate-core/src/lib.rs:87,94,96`. Only `remote`'s innards are
   feature-gated (`remote-server`, plus `proof` now off by default in
   `mmate-ffi`); `gmail`/`otp`, the unconditional `page-client` dep and
   `page-proto` (transitive via mmate-domain/erp-analytics/page-client)
   (MITAOE host, OTP sender, Gmail `hd=mitaoestudent.ac.in`,
   auto-captcha model) still compile into the default app graph — they are
   unreachable only via the demo-only login, and cannot be feature-gated
   without stubs across session/shell/FFI, so they were flagged, not gated.
   Gate wording is dated 21 Dec history — D1 is settled leave-as-is (23 Dec 2026), so no deletion decision is owed;
   README's P0-purge wording is the accurate statement.
4. ~~**Real ERP login blocked on erp-client**~~ **SUPERSEDED 23 Dec
   2026:** real login enabled (manual captcha), fetch/sweep/term
   discovery/owner stamp wired; branch `wiring-real-erp` push pending.
   Historical 21 Dec text follows. erp-proto is a Rust
   workspace member (`rust/Cargo.toml:5`) and `mmate-core` already
   depends on it for the excluded payment labels
   (`rust/mmate-core/Cargo.toml:28`), but nothing in
   `shell/`, `core/` or `app/` module.yaml depends on an ERP data
   layer, and there is no MasterSoft client with manual captcha /
   no-silent-re-login yet. Until then demo-only (P0-1 gate) stands.
   P0-4/P0-5 are no longer absent types — erp-proto now carries an auth
   failure taxonomy + attempt gate (`rust/erp-proto/src/auth.rs`) and
   `TermKey` (`rust/erp-proto/src/term.rs`) — but neither is wired into
   app login/cache yet, so both still gate that wiring.
5. **Maintenance job-split unproven:** verify/commit token isolation
   (P0-3) is in `.github/workflows/maintenance.yml` and its verify
   step now mirrors all six rust-check feature-isolation checks and
   also clippy/tests erp-proto, public-proto and mmate-mcp in isolation, but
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
    `mitaoemate-debug-apk` 30.2 MB), both ABIs' `libmmate_ffi.so` verified.
    compileSdk 37.1 installed explicitly (`platforms;android-37.1`).
    App Build #23–#29 cancelled by concurrency during a push burst (not
    failures); #30 at `b6ad6bcb` in progress at snapshot:
    https://github.com/kunal4060/mitaoe-mate/actions/runs/50787815447
  - **Rust Check #14 RED**:
    https://github.com/kunal4060/mitaoe-mate/actions/runs/50786850939
    (head `12b2ea17`) — cargo-deny PASS, fmt (workspace + erp) PASS,
    workspace clippy PASS; erp-proto clippy FAIL (7× E0599 `is_empty`
    missing on `PageSpec`, tests/fixtures.rs:54/82/154/161/265/277/356,
    so erp tests never ran); workspace tests FAIL (`mmate-core` 473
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
    error, 4 mmate-core test failures in purge code.

- design-review (21 Dec, 3-loop critic) -> build team: see
  docs/DESIGN-REVIEW.md. P0 before any student sees app: strip
  server-consent/handover + OTP/Gmail/invite code; neutralise erp-proto
  payment remnants in code (gateway field, HOSTEL_FEES routing, menu-label
  href exclusion); fix login Open ERP -> erp.mitaoe.ac.in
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
  - [ ] **P0-1 Login sends MITAOE credentials to MITAOE.** erp-proto is not
    in the app graph; live sign-in builds a PageClient for
    erp.mitaoe.ac.in, captcha auto-solved up to 40 attempts, silent
    re-login on — while the login disclaimer promises the opposite.
    Gate: hard-disable real login (demo-only) in any build that leaves the
    team until erp-client + manual captcha + auth safety land; disclaimer
    copy must not ship ahead of the behaviour it describes.
  - [ ] **P0-2 Server credential custody reachable in release.** remote/
    uploads ERP password + Gmail refresh token/client secret to a Convex
    server (server.rs:784-800), remembered consent sends unasked, arbitrary
    server row in Settings (scheme-prefix validation only), release flow
    defaults INTO server mode (mise bundle, firebase-distribute.sh,
    release.ts), Gmail OAuth locked to mitaoestudent.ac.in with
    gmail.modify scope. Gate: delete (not unlink) remote/otp/gmail/
    backup/convex + server row, or hard-gate out of release; local-only
    becomes the release default.
  - [ ] **P0-3 Maintenance CI write token + untrusted build code.**
    maintenance.yml persists `contents: write` then runs cargo clippy/test
    (build.rs/proc-macros of ~350 crates incl. just-updated ones);
    erp-proto has no committed Cargo.lock and zero cargo-deny coverage;
    verify→`pull --rebase` TOCTOU pushes an unverified product.
    Gate: token isolation, erp-proto lockfile + deny coverage (docs/CI.md).
  - [ ] **P0-4 No auth failure taxonomy.** Captcha/lockout/expired/
    wrong-format collapse into "retry" that replays the same credentials;
    no attempt budget/cooldown. Username format settled 23 Dec 2026,
    18:58 IST: bare numeric ID is rejected by the ERP, email-form
    username is browser-proven working, and the app now normalises a
    bare numeric ID to the college-email form (password unchanged; no
    login-path regression since `9baa8802`, diff-checked) — see
    `docs/ERP-MECHANICS.md` §1.16. Concurrent-session/lockout wording
    is still unverified, so no UI/taxonomy copy may label a rejection
    as either; stop after a rejected attempt, never probe variants
    (unknown lockout budget). Gate: distinct states + copy,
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
  P1: AMARAVATI share card, Built by Aster0, upstream Discord, 236 ERP
  strings, VIT rules (75%/grades/CAT/slots/mess menu json), Outing/
  Biometric/Mess/erp nav, dead mise check/release/iOS/server tooling,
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

## Green baseline record (22 Dec 2026, Phase 0.5 gate)
- App Build #60 (50943263736) SUCCESS at commit e3423642: detekt green,
  full Kotlin compile, dex, APK packaged, Kotlin tests green.
- Rust Check #27 (50933796751) SUCCESS at f18a8feb (fmt/clippy/workspace
  tests/isolated/remote-server/cargo-deny).
- Debug APK: mitaoe-mate-debug-e3423642.apk, 73,474,916 bytes, Drive
  file 1M1GkO1cmXEvPwa9AK7AieJwH0KBv44zO (uploaded 22 Dec 2026).
- Path: builds #40-#60 fixed compile layers (31->13->1->7->10->2->1...)
  then 15+6+1 Kotlin test failures; ColorTables regenerated via manual
  workflow_dispatch regen step (outlineVariant drift only).
- Next per PLAN section 9: B excision+clean skeleton (D1 since settled
  leave-as-is, 23 Dec 2026), C absence audit, F login/session clean, G-I read-all data layer.
  Payment permanently out, fees read-only.

## Kunal decision: captcha manual first (22 Dec 2026, 08:08 IST)
- Login phase order fixed by Kunal: captcha pehle MANUAL — app me captcha
  image dikhegi, user khud type karega, session save hoga. Auto-solve baad
  me try karna hai, pehle nahi.
- Phase F design (docs/PHASE-F-AUTH-DESIGN.md) already assumes manual base
  case; automated solving stays OUT of the first login increment. Any
  later auto-solve attempt is a separate, later step needing its own
  go-ahead — do not build it into the first login flow.
- Payment permanently out, fees read-only (unchanged).

## Kunal activation: auto-captcha laga do (22 Dec 2026, 08:20 IST)
- Kunal reversed the 08:08 sequencing 12 minutes later: *"login me AUTO
  CAPTCHA laga do"* — the earlier "bana ke rakho" prep
  (docs/CAPTCHA-AUTO-SOLVE-PREP.md, docs/AUTO-CAPTCHA-PREP.md) is activated.
  This supersedes "auto-solve baad me" above; manual entry remains the
  permanent fallback, not the only flow.
- Wired same morning: `AUTO_CAPTCHA_ENABLED = true`;
  `rust/erp-proto/src/login_flow.rs` runs the solver first, once per
  challenge image, pre-fills only a confident calibrated answer for the
  student to review/edit, otherwise manual entry; max 1 auto attempt per
  login, wrong auto answer disables auto-fill for that login session, no
  retry loop/challenge-farming, submission only on the student's tap
  through `AttemptGate` (one permit = one POST). Template-classifier
  pipeline (otsu/binarize/segments/normalize/nearest-template, confidence =
  min over cells) + train/evaluate harness built and tested on a synthetic
  captcha generator only. Kotlin captcha field + auto status wired in
  `features/login` behind `REAL_ERP_LOGIN_ENABLED = false`.
- Honest blocker, unchanged by the activation: **no real ERP captcha sample
  has been captured** (format/length/charset/noise unknown), so accuracy is
  unmeasured, `AUTO_CAPTCHA_CALIBRATED = false`, the shipped solver has zero
  templates and declines, and every challenge falls back to manual. Real
  ERP login also stays hard-disabled/demo-only until the erp-client login
  dance exists. Calibration = consented labelled samples (≥200) meeting the
  enable bar (≥95% exact-match, ≥99% submitted accuracy), then flip the
  calibration constant + open the Kotlin gate — a data step, not a redesign.
  ToS/Play reading (F22) still owed before shipping auto-fill to students.
- No ERP login attempted, no credentials used, payment permanently out.

## Kunal decisions: real structure + write actions (22 Dec 2026, integrator sync)

- **Assumption order + real structure analysis (08:53 IST):** no work on
  assumptions — parsers must match real ERP structure.
  `docs/REAL-STRUCTURE-ANALYSIS-22DEC.md` is the seen-structure record
  (read-only check, nothing submitted/changed/paid, no personal details
  recorded); `docs/REAL-STRUCTURE-ASSUMPTIONS.md` is the audit against
  it: 158 checkboxes, **19 confirmed / 45 contradicted (parser-fix
  pending) / 94 unverified, 0/26 parsers fully real-verified**. Tick
  only on real-structure evidence; dual-shape pages (attendance /
  internal marks / fees — earlier check vs 22 Dec tab) keep both
  records until the page each shape belongs to is verified.
- **Menu 20+5:** `Academic > Student Related` = 20 items,
  `Examination > Student Related` = 5, plus 3 singles
  (`Academic > FeedBack > Feedback Submission`,
  `Academic > Attendance Management > OD Apply by Student`,
  `Administration > Grievance Redressal > Transaction`) = 28 real
  items; 3 payment items (`Online Payment`, `Payment History`,
  `Apply for Exam Fees`) excluded-only, never resolved/navigated, so
  25 navigable labels (`REAL_MENU_STRUCTURE` vs `MENU_SECTIONS` in
  `pagespec.rs`). Section headings are never stored as hrefs (a
  section click jumps to its first child — `Student Related` →
  `Online Payment`). Student Complete Detail = **11 tabs**, notices
  have no menu (dashboard Notice/News widget/modal only), no
  library/mess/transport module.
- **Registry 22 active pages:** `pagespec::each()` visits 22 pages.
  `marks_details` / `disciplinary` / `revaluation_details` are
  **disabled because no such real tab/menu exists** (not "pending
  capture"), as is `hostel_fees` (no verified non-payment source).
  Disabled = unvisited, never fetched. **Decision flag, Kunal's call:
  delete-vs-keep** the three no-real-page specs+parsers — not decided
  here, nobody deletes or revives them on drift.
- **OD apply: app-se submit clear (09:05 IST).** OD application submits
  for real from the app — not WebView-only, not records-only. Built on
  form discovery (`rust/erp-client/src/od_apply.rs`,
  `docs/OD-APPLY-CAPTURE-CHECKLIST.md`): served form discovered
  verbatim (no hardcoded field/option/date-format/success wording),
  unknown required field blocks loudly, one confirmation = one POST,
  unknown outcome never retried, demo submit disabled. Form fields
  were not captured in recon — capture checklist still owed, and
  **no test/capture ever submits a real application**.
- **Write actions generally:** same pattern for every write seam
  (bonafide, document upload, scholarship apply+registration, branch
  change, feedback, grievance, hostel leave, exam/improvement/course
  registration, assignment upload — per-action capture docs in
  `docs/*-WRITE*.md` / `docs/WRITE-ACTIONS-CAPTURE-22DEC.md`):
  form-discovery verbatim → student fills → confirmation summary shows
  exact payload → one confirmation = one POST (double-submit
  type-impossible) → honest outcome (unverified wording is never
  claimed success; unknown outcome = check ERP, never auto-retry) →
  read-back. **Asli submit sirf Kunal ke order pe** — agents build and
  mock-test the seam; a real submission against the ERP happens only
  on Kunal's explicit order for that action. Payment-adjacent labels
  (`Apply for Exam Fees` included) are excluded compile-time/
  fail-closed; payment never, fees read-only (unchanged).
- **Profile photo pattern seam (08:59 IST):** app shows the student's
  own ERP photo after login. No photo element was captured, so this is
  a seam, not a fetch: `erp-proto` records only `PhotoPattern`
  shape-class metadata for the one unambiguous candidate (photo label
  signal; zero/several candidates → `None`, placeholder — never a logo
  shown as the student), never the src/photo/personal value; the live
  fetch seam (`erp-client::fetch_profile_photo`) stays gated until
  the §26 photo checklist in `docs/REAL-STRUCTURE-ASSUMPTIONS.md` is
  ticked against real structure (which page/tab, label token, src
  pattern class, size class).
- Data-layer state synced in `docs/DATA-LAYER-BRIDGE.md`: FFI
  fees/notices done, cache I/O done, sync sweep done (driving/
  transport/inbox-persistence left), MCP cache-backed done, attendance
  `erp_percent`/`computed_percent` split done; results summaries and
  fees receipt/cancelled are proto-done but not yet in bridge records
  — exact remaining gaps are that doc's gap list, not this log.

## Status sync — push `26aeb11b`, App #65 / Rust #32 running (22 Dec 2026)

Docs-only sync; no code/push/build/login/payment in this change.
Where older entries above disagree with this section on current
status, this section wins and the older entry is history.

- **Push / CI:** latest push **`26aeb11b`**. **App Build #65 and
  Rust Check #32 are RUNNING** on it at sync time — result unknown,
  neither green nor red is claimed here. Last evidenced green
  baseline is unchanged: App Build #60 SUCCESS (`e3423642`), Rust
  Check #27 SUCCESS (`f18a8feb`), debug APK uploaded (green-baseline
  record above). Per-head green is still required before quoting
  `26aeb11b` as green; update this section with the actual #65/#32
  outcomes when they land, numbers first.
- **Parser real-structure: done.** Parsers are written/fixed
  against the real ERP structure record
  (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`): menu 20+5 (+3 singles,
  3 payment labels excluded-only), Student Complete Detail 11 tabs,
  registry 22 active pages; `marks_details` / `disciplinary` /
  `revaluation_details` disabled (no real page — delete-vs-keep is
  Kunal's pending call below), `hostel_fees` disabled (no verified
  non-payment source). No parser work on guessed shapes (08:53
  assumption order). Done here means the parser-fix work against
  real structure; it does **not** tick
  `docs/REAL-STRUCTURE-ASSUMPTIONS.md` boxes by itself (19 confirmed
  / 45 contradicted / 94 unverified at last audit sync — re-audit
  before quoting new counts), does not enable real login
  (hard-disabled/demo-only stands), and is not live-session proof.
- **Write seams: done.** OD apply (app-submit clear 09:05) and the
  other write actions — grievance, feedback, course/elective +
  exam/improvement registration, bonafide, scholarship apply +
  registration, branch change, document upload, hostel leave,
  assignment upload — are built on the shared form-discovery seam:
  served form discovered verbatim (no hardcoded field/option/
  success wording), unknown required field blocks loudly, student
  fills, confirmation summary shows exact payload, one
  confirmation = one POST (double-submit type-impossible), unknown
  outcome never auto-retried, honest outcome wording, read-back,
  demo submit disabled, mock-tested. **Asli submit sirf Kunal ke
  order pe** — no real ERP submission has been done or is claimed.
  Payment never (incl. `Apply for Exam Fees`, excluded
  fail-closed); fees read-only. Unchanged.
- **Remaining capture list (read-only capture only — submit
  nothing, no payment pages):**
  1. OD apply form — `docs/OD-APPLY-CAPTURE-CHECKLIST.md`.
  2. Feedback form fields — `docs/FEEDBACK-WRITE-CAPTURE.md`.
  3. Grievance form/history shape — `docs/GRIEVANCE-WRITE-CAPTURE.md`.
  4. Course/elective + exam/improvement registration forms
     (window dates, options verbatim, rules, wording) —
     `docs/REGISTRATION-WRITE-CAPTURE.md`.
  5. Assignment upload (allowed types/notes, overwrite behaviour) —
     `docs/ASSIGNMENT-UPLOAD-CAPTURE.md`.
  6. Hostel leave form — `docs/HOSTEL-LEAVE-WRITE.md`.
  7. Bonafide / scholarship / branch change / document upload —
     `docs/WRITE-ACTIONS-CAPTURE-22DEC.md` (shared checklist).
  8. Profile photo — REAL-STRUCTURE-ASSUMPTIONS §26 checklist
     (page/tab, label token, src pattern class, size class);
     `fetch_profile_photo` stays gated until ticked.
  9. Captcha calibration — ≥200 consented labelled samples, enable
     bar ≥95% exact-match / ≥99% submitted accuracy;
     `AUTO_CAPTCHA_CALIBRATED = false`, manual fallback permanent;
     ToS/Play reading (F22) before auto-fill ships.
  10. Session lifetime / lockout (incl. concurrent-session and lockout
      wording — still unverified after the 23 Dec 2026, 18:58 IST
      identifier finding, ERP-MECHANICS §1.16; identifier itself is
      settled: email-form, bare ID rejected/normalised)
      measurement; assignment detail beyond dashboard count (E17);
      verified non-payment hostel-fees read source (E8);
      Result/Marks shapes once the ERP posts them (E6).
  Each capture ticks only on real-structure evidence; dual-shape
  pages keep both records until the page each shape belongs to is
  verified.
- **Pending decisions — flag list only, NOT decided here** (full
  table: "Open decisions" above; owner Kunal unless noted; nobody
  settles these by drift or by code/doc default):
  D2 name/trademark + distribution · D3 MCP hosting / credential
  custody · delete-vs-keep the 3 disabled no-real-page specs
  (`marks_details`/`disciplinary`/`revaluation_details`) ·
  backup/data-extraction scope (`settings.json`
  identity fields) · themes in v1 (delete / exclude / ship) ·
  Wrapped (delete / gated / post-v1) · font (Inter / Roboto Flex /
  system) · Play in-app update keep-vs-remove · biometric gate for
  credential use · generic ERP portal link · WebView manual
  navigation that could reach payment pages (payment-in-app itself
  already decided NO) · local-build machine · crate-naming confirm
  (`mmate-*`/`erp-*`) · signing-key custody + release ABI set ·
  icon colour variants (one-variant v1 cut) · LIFECYCLE L1–L10
  register. Captcha is manual-only now (23 Dec); auto-captcha
  calibration/F22/measurement items above remain before any auto-fill.
  targetSdk is settled (pinned 37, minSdk 28, compileSdk 37.1) and no
  longer on this pending list — see the Open decisions table above.

## 23 Dec 2026 status sync — real ERP wiring done, push pending

**Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is uncalibrated/off; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth. This supersedes every demo-only / hard-disabled / not-wired
status line above (Current state, blockers, open-decisions captcha and
biometric rows updated in place; dated log entries remain history).
Live-session sitting verification (student-present, manual captcha,
`docs/CAPTCHA-SITTING-CHECKLIST.md`) is still owed — wiring done is not
a live-session proof. No push was made in the docs-truth pass.
**D1 (legacy server crates) is settled — leave as-is** (Kunal,
23 Dec 2026 01:25 IST, "chhod de"): not pending, not Kunal's-call
delete-vs-freeze any more; do not spend work removing them or re-raise
it. Dated D1-pending entries above are history.

## 23 Dec 2026 post-wiring status sync — converters/accessors/watch done, push pending

**Post-wiring update (23 Dec 2026, local tree — not pushed):** the
11 implemented pages (Dashboard, Exam registration, Registered
courses, Placement, Mentor, Grievance, Feedback, Student detail,
Admit card, Assignments, OD) now have their bridge converters,
cached/fetch accessors and watch rows done, so real-account data and
the labelled demo bundle read through the same watch → envelope →
record path. Demo seeding covers the bundle's **26 keys** (demo
namespace + demo owner stamp only, never a real account's cache).
Demo-vs-real judgement is the **predicate-guarded multi-identity**
rule everywhere it is judged: any real identity in either slice wins,
blank/padded identities judge nothing, and the standing/demo signal
counts only when nobody is named — demo data must never render under
a real identity, or vice versa. The **exam-fee guard** is in:
"Apply for Exam Fees" (and its spelling/route variants) is refused
everywhere Online Payment is — menu, search, recents, navigation,
external open and form submit — while read-only Fees Details / Exam
Feedback stay listed; **payment never, fees read-only** (unchanged).
**Security F1/F2 fixes are in.** Theme packs carry their Material 3
**Fixed** colour roles (identical in light/dark/pure-black, per the
M3 definition) and per-pack **icon** overrides; whether themes /
Wrapped ship in v1 is still Kunal's pending decision, not settled
by this work. Local test snapshot (23 Dec 2026, pre-push tree; counts only, not a green claim): Kotlin 906/848/58 discovered @Test methods; mmate-core demo-filter 24, erp_recent 22; last recorded full mmate-core run 442 pass / 1 fail — failing test, run time and command not recorded, and no re-run is recorded after the 05:48 IST erp_recent.rs/demo.rs edits, so treat the 442/1 figure as stale until re-run. Manual captcha only; auto-captcha uncalibrated. No push, CI-green or APK claimed for this state. Those proofs come only after the branch is pushed and CI runs on that head, and
live ERP proof still needs the student-present manual-captcha
sitting. Pending decisions stay pending (flagged, not decided):
backup/data-extraction scope, D2 name/distribution, D3 MCP
hosting/credential custody, themes/Wrapped in v1 (full register in
docs/COORDINATION.md "Open decisions").

Dated entries above (21–22 Dec demo-only / hard-disabled / not-wired
lines, the 22 Dec status sync, per-error history) are preserved as
history where they conflict with this section; this section and
"Current state" above are the current truth. No push was made in
this docs-truth pass, and no CI-green/APK result is claimed for the
post-wiring tree.
