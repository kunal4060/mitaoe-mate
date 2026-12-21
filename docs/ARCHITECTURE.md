# MITAOE Mate — Architecture (final, post-recon)

Unofficial student companion for MIT Academy of Engineering (MITAOE), Alandi,
Pune. Inspired by Vitap Mate (MIT licensed,
github.com/itsAster0/vitap-mate): same design language, same data technique
(authenticated session + page parsing, Rust core + Kotlin/Compose shell,
cache-first offline), own name/branding/icon, MITAOE MasterSoft ERP data
layer. **Inspiration, not patched copy (Kunal clarification, 21 Dec
2026):** do not copy Vitap Mate code and patch its connections to
MITAOE; take inspiration from its code/design and write the code
ourselves properly. **Design/themes copy remains approved** (`design/`,
Expressive + theme packs, primitives/tokens/motion, MIT licence +
credit retained). **Logic, data layer and screens are written clean
for MITAOE**, not patched VTOP code. The already-copied non-design
tree is reference/scaffold evidence only — read it, learn, write our
version; where copied code causes dangling churn (dead
server/OTP/Gmail/VTOP wiring, rename residue, tests failing in code we
do not want), delete and rewrite fresh instead of repairing
connections. A green build achieved by reviving unwanted upstream
logic does not count. This supersedes every earlier "copy-first /
copy, adapt / prune" line in this document and in PLAN.md. This document is the architecture of record after ERP recon; where it
conflicts with the pre-recon assumptions in PLAN.md / ERP-DATA-LAYER.md /
SCREENS.md / RUST-CORE.md, **this document wins** and the older doc is stale
on that point. PLAN.md still owns scope cuts, effort, decision gates D1/D2,
and the red-team findings (F1–F31) this architecture must satisfy.
[LIFECYCLE.md](LIFECYCLE.md) owns continuity over time — semester/session
rollover and archiving, backlog/revaluation history, parser-drift
escalation, app updates, cache/archive migration, account switch,
graduation/alumni mode and maintainer succession — with its proposed
hooks into §2/§4/§6 named there (§10); it does not override this document
and does not decide gate D2.

No credentials were used to write this document and none are recorded in it.

**MCP server: YES (21 Dec 2026).** Kunal asked whether an MCP server
like Vitap Mate's will also be made — it will (§12): `mmate-mcp`/
`mmate-engine` over this same Rust core, 12 read-only tools first, 2
write tools later and off by default, no payment in app or via MCP
(Kunal, 21 Dec 2026, like Vitap Mate; §7.2), phased
after the core data layer's parsers are verified against the real ERP.
The v1 app stays phone-only; MCP is an opt-in surface beside it, local
stdio first. PLAN.md §4e/§9N–P owns scope, gate D3 and effort.

## 0. Recon facts this architecture is built on (21 Dec 2026)

Verified against the live MasterSoft ERP at `mitaoe.mastersofterp.in` during
recon (student-present, secure-card login; see PLAN §5 fixture protocol):

| Area | Verified fact | Architectural consequence |
|---|---|---|
| URL shape | **Session-encrypted URL paths.** Page URLs are opaque per session; there are no stable, hard-codable page URLs | Navigation is by **menu-label page specs**: discover hrefs from menu/dashboard HTML every session (§4). Any design with a URL table is wrong |
| Login | **Text captcha on the login page** | Captcha-present is the base case; the student solves it, the app never does (§5) |
| Menu | Top-level sections **Academic / Examination / Administration** (per PLAN update) | PageSpec identity = (section, menu label); discovery walks these sections |
| Dashboard | Widgets for: attendance %, today's timetable (slot + course code), class timetable, exam timetable, placement, holidays, notices **with attachments**, assignments count, announcements/notifications | Dashboard is itself a parseable page and the cheapest sync: one fetch refreshes the landing surface (§6) |
| Profile | **Complete Detail page with 13 tabs** | Profile is a tabbed aggregate, not one flat record; parse tabs lazily (§6) |
| Attendance | **Date-wise rows with PRESENT / ABSENT / OD status** | Per-lecture grain exists (retires PLAN F3's totals-only branch): history calendar, skip planner and OD-aware maths are real, not mock |
| OD | OD application flow + OD records exist | A genuine MITAOE write action (§7); upstream outing code is still dropped — this is built fresh from the real form |
| Marks | Internal marks with a **component popup** (per-component breakdown behind a popup/detail view) | Parser must follow the popup/detail request for the component split; render components generically, never hard-code names/counts |
| Fees | Fee status fields printed (total/paid/balance/due/instalments/fine); Online Payment + Online Payment Hostel pages exist in the ERP | Fees **read-only display only**; payment pages are **OUT OF SCOPE — not parsed, not navigated to**; no gateway/pay button/payment WebView anywhere (§7.2) |
| Courses | Course-registered list exists | Subjects hub joins registered courses × attendance × marks × timetable |
| Exams | Exam registration + admit card with **seat** information | Exams screen + admit-card detail are recon-verified, not speculative |
| Other modules | Feedback, grievance, mentor-mentee, disciplinary pages exist | Feedback/grievance are write actions (§7); mentor-mentee and disciplinary are read surfaces, post-MVP |
| Absent | **No library, no mess, no transport** modules | Those features/widgets/shortcuts are deleted, not adapted; no placeholder tiles |
| Results | **Result/SGPA schema unverified — the result pages are empty** for the recon account | Results types stay provisional; SGPA/CGPA planner hidden until a populated result page is captured and the grade scale sourced (PLAN F2) |
| Session | **Session lifetime and lockout policy unmeasured** | Background sync, widgets and change-inbox notifications stay gated (§5, §6); auth-safety hard rules apply from the first real login |

Still UNVERIFIED and therefore config-owned, never hard-coded (PLAN F2):
the 75% detention line and condonation rules, IA/MSE/ESE maxima and lab/
project schemes (render the ERP's printed maxima; internal-marks components
come from the popup), grade scale/points and SGPA/CGPA formula, backlog/ATKT
display. The identifier the ERP uses (PRN vs roll vs email) is whatever recon
recorded for login/profile/admit-card — code and strings use that one term;
no reg-no→PRN rename by find-replace (PLAN F4).

## 1. System shape

```
┌─ Kotlin / Compose shell (Android only; upstream iOS dropped) ─────────────┐
│ app/      MainActivity, splash, widgets host (post-MVP), tiles, sync host │
│ shell/    nav (floating pill), More hub, onboarding, inbox (gated, §6)    │
│ design/   design system + theme-pack plugin contract (Expressive = MVP)   │
│ themes/   6 copied packs (copy approved) — cut from MVP, restored post-v1 │
│ features/ written clean, one module per screen; never depend on each other│
│ core/     written clean: Kotlin data/platform layer, host ports           │
└──────────────────────────────┬────────────────────────────────────────────┘
                    BoltFFI 0.32.1 (JNI, zero JNA), generated Kotlin bindings
                    (clean-written MITAOE-only FFI: mmate-ffi, libmmate_ffi.so)
┌──────────────────────────────┴────────────────────────────────────────────┐
│ rust/  target: 6 crates (today: 14 workspace members + standalone         │
│        erp-proto; §8 maps current → target)                               │
│   erp-proto      sans-I/O MasterSoft parsers + nav discovery (§2)         │
│   erp-analytics  pure maths: 75% buffers, marks, outlook, diffs (§2)      │
│   erp-client     session machine, captcha-to-student, cookie jar (§2, §5) │
│   mmate-domain   pure state machines / view models / policy               │
│   mmate-core     store, sync engine, session orchestration, write intents │
│   mmate-ffi      BoltFFI exports + host traits (Net/Cookie/Secret/…)      │
└───────────────────────────────────────────────────────────────────────────┘
        │  HTTPS, student's own session, human rate, cache-first
        ▼
mitaoe.mastersofterp.in  (MasterSoft ERP — session-encrypted paths, §4)
+ public college web (exam-timetable PDFs, academic calendar, PYQ index, §7.3)

Post-v1, opt-in, never in the phone build graph (§12):
  MCP client ──stdio (local, first)──► mmate-mcp ──► mmate-engine
             └─HTTPS+OAuth 2.1 (hosted, gate D3)──►  (same erp-proto /
                                                       erp-client /
                                                       erp-analytics /
                                                       mmate-core)
```

Principles (PLAN §1, unchanged by recon except where noted):

1. **Authenticated session + page parsing, no official API.** The app logs
   in with the student's own credentials, keeps the session cookie jar,
   fetches the same pages the portal serves, parses them in Rust.
2. **Cache-first, offline-first, honest about staleness.** Screens render
   from on-device JSON cache instantly, always with a freshness stamp
   ("Updated 2 h ago — open ERP to verify"). The ERP is the source of truth.
3. **Drift guard.** A page that previously parsed non-empty and now parses
   empty or fails layout checks keeps the last good cache, marks it stale,
   and surfaces "layout may have changed — verify in portal". Never
   overwrite good data with an empty parse; never show a computed 0% for a
   parse failure. Prefer **ERP-printed values** (printed %, printed totals,
   printed maxima) over recomputed ones; recomputation is labelled as the
   app's maths.
4. **Credentials never leave the phone and are never replayed silently**
   (§5). No backend in v1; no server ever stores student credentials.
5. **Gentle on the ERP and incapable of locking a student out** (§5 hard
   rules). Serialised fetches, one session, cache-first reads.
6. **Pure core, testable without a phone.** Proto/analytics/domain ban I/O,
   async and wall-clock reads; parsers are fixture-tested (§9).
7. **Writes are explicit, confirmed, and rare** (§7). Reads are the product;
   OD/grievance/feedback submission is a deliberate two-step act, and
   payment does not happen at all — no payment in app (Kunal, 21 Dec
   2026, like Vitap Mate; §7.2).
8. **MCP reuses the core; it never bypasses it** (§12). Same parsers,
   PageSpec navigation, cache/freshness/drift rules and auth-safety
   hard rules as the phone. The raw ERP session is never handed to an
   MCP client, no ERP password is stored server-side by default, and
   there is no payment in app or via MCP (§7.2).

## 2. Rust core

### 2.1 `erp-proto` — sans-I/O parsers and page specs

Pure `&str -> Result<T, ErpError>` functions; no network, no clock, no
logging of page content. Owns:

- **Typed page data** (serde JSON = the cache format). Money is integer
  paise; times are minutes since midnight IST; dates ISO strings as parsed;
  `Option` means "ERP didn't show it (yet)", never zero. ERP-printed values
  are stored next to computed ones and preferred for display.
- **PageSpec registry** (§4): one spec per page — identity by menu path,
  discovery rule, parser, cache file, TTL, `is_empty`, argument/form shape.
  The pre-recon 10-page table in ERP-DATA-LAYER.md is superseded by the
  recon-verified page set in §6.
- **Navigation discovery parser**: menu/dashboard HTML → label→href map
  (§4). This is a parser like any other: fixture-tested, drift-guarded.
- **Form-shape extraction** for write pages (OD apply, grievance, feedback):
  field names, hidden tokens, option lists are read from the served form at
  submit time, never hard-coded from recon captures — encrypted paths imply
  per-session form actions too.
- **Error vocabulary**: `InvalidCredentials`, `CaptchaRequired`,
  `SessionExpired`, `AuthenticationFailed`, `UnrecognisedLayout`,
  `NavTargetMissing` (menu label not found — layout/menu drift),
  `ReconPending` (stub builders for unverified pages, e.g. results).
  Errors never carry cookies, tokens, or page HTML.

`erp-proto` is standalone today (own empty `[workspace]`); it joins the
workspace when wired to analytics/client (RUST-CORE Phase 3), at which point
its separate CI job is deleted.

### 2.2 `erp-analytics` — pure maths over `erp-proto` types

**Written clean**, inspired by `vtop-analytics` concepts; upstream rules do not carry over:

- **Attendance**: buffers/outlook/skip planner over date-wise
  PRESENT/ABSENT/OD rows. The threshold is **config** (75 assumed until
  sourced, PLAN F2), owned in one place — upstream's hard-coded VIT line
  (`records.rs:15`) does not survive. OD rows count exactly as the ERP's
  printed % counts them; if printed and computed disagree, printed wins and
  the calculator says so. Calculator hides entirely if the threshold is
  ever shown to be wrong for MITAOE.
- **Marks**: internal-marks totals and component splits from the popup data;
  weight bars render actual printed maxima. "Needed in ESE" maths only
  once the scheme is sourced; until then it is absent, not estimated.
- **Results/GPA**: dormant until the result schema is verified (§0). No
  planner, no invented grade points.
- **Timetable**: now/next class, countdown, week outlook from class-TT
  slots (dashboard widget + full class timetable page).
- **Change diffs**: old-vs-new cache payload → typed change entries
  (attendance, marks, fees, notices, exams, timetable). The diff engine is
  built with sync; whether it drives notifications/widgets is gated (§6).

### 2.3 `erp-client` — session, captcha, cookie jar

**Written clean**, inspired by `vtop-client`'s shape (injectable transport +
clock; the app supplies transport via host ports; transports never follow
redirects — each 3xx and `Set-Cookie` surfaces to the session machine so the
login dance is explicit and testable):

- **Login machine**: fetch login page → extract form fields/hidden tokens →
  surface the **text captcha image to the student** → one user-initiated
  POST with the student's typed answer. Automated solving is ruled out
  (PLAN F6: circumvents a deliberate control, ToS/Play risk, upstream's
  VTOP-trained solver does not transfer and is deleted with `vtop-proto`).
- **Cookie jar**: owned by the client, sealed at rest with the same
  Keystore mechanism as the password (§5), never logged, never in `Debug`.
- **Session restore/expiry**: a fetch landing back on the login page (or
  the expiry signal recon identifies) maps to `SessionExpired`. Re-login is
  **user-initiated with a fresh captcha** unless/until measured session
  behaviour proves a captcha-free refresh exists (§5).
- **Nav session state**: the discovered label→href map (§4) lives here,
  in memory, scoped to the session. Encrypted URLs are never persisted,
  never logged, never put in cache files or fixtures.
- **Write submission**: executes a confirmed write intent (§7) — fetch the
  form fresh, extract fields/tokens, POST once, parse the confirmation/
  record page as the receipt. No blind retries on writes.

### 2.4 `mmate-domain` / `mmate-core` / `mmate-ffi`

- **`mmate-domain`** (written clean, narrow; `vmate-domain` read for
  inspiration only): pure state machines, view models, policy —
  settings rows, page-state, sync-health, shell state, secret types,
  session phase, write-intent state (§7). VTOP modules (mess menu,
  forwarding/Gmail, vitian, biometric job) are never carried over.
- **`mmate-core`** (written clean, narrow — PLAN §9 prices the writing
  across B/F–I): cache/store with corruption+upgrade tests, sync engine
  (flight/freshness/sweep), session orchestration, diff→inbox, public-web
  cache (§7.3), deterministic simulation tests. Remote/backend/convex/
  OTP/Gmail/forwarding code is never carried over (gate D1, §8, now
  decides delete-vs-reference for the copied crates, not adaptation).
  The clean core is deliberately smaller than upstream's 57,809-LOC
  `vmate-core`: MITAOE read-all needs only. Replicating upstream
  breadth clean would invalidate PLAN §9's estimate.
- **`mmate-ffi`** (written clean, MITAOE types only): BoltFFI exports +
  host traits (NetPort, CookiePort, SecretPort, SystemPort, AppEvents,
  page/shell listeners), named `mmate-ffi`/`libmmate_ffi.so` from the
  start. The copied FFI surface (41 export attributes, 380
  `boltffi::data` types, `VmateFfi*.kt` post-processed by
  `scripts/gen-kmp-ffi.py`) is exactly the dangling-connection churn
  the clarification forbids patching, so the old F11 rename phase is
  deleted rather than executed. Bindings-diff checks still apply to
  our own generated bindings.

### 2.5 `mmate-mcp` / `mmate-engine` — MCP server (post-v1, §12)

**Written clean** in the MCP phase, **after** the core data layer
works, with the frozen upstream `vtop-mcp`/`vtop-engine` (§8.1) read
for pattern only — never adapted. Thin by
design: tool definitions + transport/auth/consent/audit in
`mmate-mcp`, session/cache orchestration in `mmate-engine`, and every
actual ERP read/write delegated to `erp-proto`/`erp-client`/
`erp-analytics`/`mmate-core`. No MCP-only parser, cache or login path
exists to drift from the app's. `vtop-verifier` becomes a
`mmate-verifier` only if the session-proof pattern (§12) proves
feasible against MasterSoft; otherwise it is deleted with the other
non-MCP server crates. Neither crate is a dependency of the phone
build graph, ever.

## 3. Kotlin/Compose shell — copied design, clean-written screens, MITAOE data

Copy the design, write the screens (DESIGN-AUDIT.md is the verified
inventory of what the design copy contains):

- **Design system copied as-is** (the approved exception): Graphite palette (neutral surfaces, indigo
  accent), tonal elevation (no card shadows), connected segmented blocks
  (`ListGroup`/`GroupItem`, `ConnectedChoice`), hero cards with cookie
  watermark, floating pill nav (62dp bar, 5dp pad), Lucide icons, motion
  schemes and haptics. Screens call primitives; theme packs render them.
- **Landing = Timetable** (no Home screen upstream; `defaultNavTabs =
  ["timetable", "attendance", "more"]`). Recon's dashboard widgets map onto
  this: today's TT slot+code and attendance % feed the timetable agenda and
  attendance tab; notices/assignments/announcements surface in More and
  their own screens. No new dashboard screen is invented.
- **Attendance badge is the 62dp cookie**, shape by standing
  (Cookie9Sided = Safe, Sunny = Edge, Burst = Below, Circle = NoClasses),
  % label tabular, thin progress line with threshold tick. There is no big
  ring; docs saying otherwise are wrong.
- **MVP theme = Expressive only.** The 6 copied packs + Theme Studio are
  cut from the v1 build (PLAN §2a re-entry: after MVP ships, restored one
  at a time, screenshot-checked). 8 packs are registered upstream
  (Expressive + 6 + BuiltInExtras); "same design" is carried by Expressive.
- **Font swap lands in Phase 1** (PLAN F15): Google Sans Flex is
  proprietary and already removed; Inter (SIL OFL 1.1 — `Type.kt`'s
  tracking curve is already Inter's) or Roboto Flex (Apache 2.0), with
  licence text in repo + in-app credit + metrics pass (pill nav, cookie
  badge, tabular digits, large font scale, real device). Until it lands,
  "same design" is not claimed unqualified — system-font fallback breaks
  the metrics the design was tuned against.
- **Screens written clean** in the copied design language, inspired by
  how upstream composed its screens but built for recon-verified
  MITAOE shapes from the first line — not copied screens with VTOP
  connections patched. Where MITAOE has no equivalent
  (library/mess/transport, outing, biometric), the screen does not
  exist. Where the ERP has more than upstream (OD, grievance,
  feedback, Complete Detail's 13 tabs, disciplinary), screens are built
  from the copied primitives in the same visual language.
- **Verify by screenshot diff against upstream** once CI produces an APK
  and the font has landed: same screens, labelled demo data, side by side.
  Demo mode, if shipped, is labelled "Demo data — not your ERP data" on
  every screen and never confusable with real data.

## 4. PageSpec navigation over session-encrypted paths

This is the load-bearing difference from Vitap Mate. VTOP pages have stable
URLs; MasterSoft MITAOE page URLs are **encrypted per session**. Therefore:

**A PageSpec names a page by where it lives in the menu, not by URL.**

```
PageSpec {
  id:            "attendance"                 // stable internal id
  menu_path:     ["Academic", "Attendance"]   // section + label, as served
  discover:      MenuLink | DashboardWidget | InPageLink(parent_spec)
  parser:        parse_attendance             // erp-proto, sans-I/O
  cache_file:    "attendance.json"
  ttl:           6h
  is_empty:      fn(&AttendanceData) -> bool  // drift guard
  args:          none | form fields discovered at fetch time
}
```

Discovery and fetch protocol, per session:

1. **After login (and after any session restore), fetch the dashboard/menu
   HTML first.** `erp-proto`'s nav parser extracts every menu anchor:
   (section, label) → href, plus dashboard-widget links (attendance %,
   today's TT, class TT, exam TT, notices, assignments, …).
2. **Resolve specs against the discovered map.** A spec whose label is
   missing yields `NavTargetMissing` — treated as layout/menu drift: keep
   last good cache, mark stale, surface the drift state. Never guess a URL,
   never fall back to a captured encrypted path from a previous session.
3. **The map is session-scoped and in-memory only** (held by `erp-client`,
   §2.3). Encrypted hrefs are validated before use (same host
   `mitaoe.mastersofterp.in`, path shape as discovered), never persisted to
   disk, never logged, never committed in fixtures (fixture hrefs are
   rewritten to invented placeholders under the §9 protocol).
4. **In-page navigation follows the same rule.** Detail views reached from
   a page — internal-marks component popup, notice attachments, admit-card
   seat detail, Complete Detail tabs, OD records — are `InPageLink` specs:
   the href/form action is extracted from the parent page's HTML at fetch
   time. Popup endpoints, tab endpoints and attachment links are all
   discovered, never constructed.
5. **Label matching is exact-first, then normalised** (trim, case,
   whitespace) within the expected section, so duplicate labels in
   different sections (e.g. under Academic vs Examination) resolve by
   section context. If recon shows labels changing by semester/role, the
   spec carries the alternates explicitly — no fuzzy matching that could
   silently fetch the wrong page.
6. **Semester/term selectors**, where a page has them, are form arguments
   extracted from the served page; cache is keyed by semester so last
   semester's attendance can never render as current (PLAN F24 rollover).
   Term identity, rollover detection and the proposed session+semester
   `TermKey` cache keying are designed in LIFECYCLE.md §1/§10 — the
   toggle's exact labels are still uncaptured, so no label format is
   assumed here.

Source preference per page (PLAN F5): rendered HTML the student's browser
fetches > print views > undocumented XHR/JSON > PDF parsing. HTML is the
most ToS-defensible and stable; XHR endpoints behind encrypted paths are
used only if HTML genuinely lacks the data, with the decision recorded.
PDFs (admit card, receipts, notice attachments, exam-timetable PDFs) are
host downloads into the Docs viewer, not parsed in the Rust core; adding a
PDF parser is a budgeted decision, not a detail.

## 5. Session, credentials, consent

**Base case: every fresh login needs a human-solved text captcha.** The
product is designed for that, not despite it:

- **Login UX**: identifier + password form (upstream LoginScreen shape),
  captcha image shown by the app, answer typed by the student, one POST.
  Disclaimer and credential-handling explanation **on the login screen
  itself** (unofficial app, on-device only, captcha solved by you,
  rooted/unlocked-device limit), not buried in About.
- **Credential sealing**: password sealed with an Android Keystore AES-GCM
  key, ciphertext in app-private storage, plaintext only transiently in
  memory during the login POST. Cookie jar sealed the same way. Neither is
  backed up, logged, or sent anywhere except the ERP login itself. Wiped
  on sign-out together with cache and cookie jar.
- **Consent is explicit and separate**: saving the password is an opt-in
  toggle with plain-language consent copy (what is stored, where, what it
  can and cannot protect against, how to revoke). Default is **not saved**
  — type it each login. Consent copy describing dead server data flows
  (upstream invite/consent/handover machinery) is deleted, not adapted
  (PLAN F23); the invite gate is stripped.
- **No silent auto-relogin.** A sealed password may prefill; submission
  with captcha is always user-initiated. Session-expiry nudges ("session
  expired — tap to log in again") replace any background promise.
- **Auth-safety hard rules, implemented before any real login** (PLAN F8):
  never retry after `InvalidCredentials` or captcha failure without
  explicit user action (one user attempt = one login POST); exponential
  backoff + circuit breaker on auth failure across sync, pull-to-refresh
  and any periodic work; detect password-change/expired-password signals
  and stop; single-session caution — if concurrent-session invalidation is
  ever observed, warn before login and never re-login unprompted.
- **Session lifetime and lockout are unmeasured** (§0). Measuring them is
  a named recon follow-up: lifetime/idle-vs-absolute expiry, concurrent-
  session behaviour, expiry signal shape — observed over days, and lockout
  policy established by asking the student/college or reading published
  policy, **never by probing with failed logins**. Until measured, every
  freshness-dependent feature stays gated (§6) and no listing/doc promises
  background behaviour.
- **WebView fallback**: the "Open ERP" WebView (shrunk `features/vtop`) is
  the escape hatch — verify-in-portal path for non-payment flows (§7.2)
  and the fallback if a login step ever becomes unmodelable. It is not a
  payment surface: the app never navigates it to the Online Payment
  pages. It shares the session
  where the platform allows; it is not the primary login path, and typing
  ERP credentials into a WebView is never presented as the normal flow.
- **Biometric gate** for credential use: Phase 2 decision, owner Kunal,
  default on if platform support is clean (PLAN F26).

## 6. Cache-first offline, sync, and the gated change inbox

- **Render path**: screen opens → read `pages/<semester>/<cache_file>.json`
  → render immediately with freshness stamp. No network on the render
  path; fully usable offline with last-synced data. (LIFECYCLE.md
  §1.3/§6/§10 proposes the evolved keying — term-scoped vs global specs,
  per-course popup paths, and a versioned cache envelope with
  migrate-or-refetch; archived past terms are read-only user data, not
  disposable cache.)
- **Refresh path**: cache older than TTL, or user pull-to-refresh →
  ensure session (captcha if needed, §5) → discover nav (§4) → fetch stale
  pages serially → parse → replace cache atomically (temp + rename) only
  on a good parse. Empty/drifted parses keep the last good cache (§1.3).
- **Dashboard-first sync**: the dashboard fetch that discovery already
  requires also refreshes attendance %, today's TT, exam TT, holidays,
  notices count/attachments, assignments count and announcements — the
  cheapest possible sync, and the reason manual refresh still feels alive
  even if sessions prove short.
- **Recon-verified page set** (specs, §4; TTLs are starting points):

  | Spec | Source | Cache | Notes |
  |---|---|---|---|
  | `dashboard` | post-login landing | `dashboard.json`, 1 h | widgets above; also the nav-discovery document |
  | `attendance` | Academic menu | `attendance.json`, 6 h | date-wise PRESENT/ABSENT/OD + printed %; calculator config-owned |
  | `timetable` | dashboard widget + class TT page | `timetable.json`, 24 h | today's slot+code; week grid from class TT |
  | `internal_marks` | Academic menu + component popup | `marks.json`, 6 h | components via `InPageLink` popup; printed maxima |
  | `course_registered` | Academic menu | `courses.json`, 7 d | Subjects hub spine |
  | `complete_detail` | profile page, 13 tabs | `profile.json` + per-tab files, 7 d | tabs parsed lazily; only tabs screens need |
  | `fees` | Complete Detail → Fees Details tab | `fees.json`, 24 h | read-only display (total/paid/balance/due/instalments/fine); Online Payment pages OUT OF SCOPE — not parsed, not navigated to (§7.2). Hostel figures join only if a non-payment read page prints them (PLAN E8) |
  | `notices` | dashboard + notices page | `notices.json`, 6 h | attachments are host downloads; read state local-only |
  | `assignments` | dashboard count + page | `assignments.json`, 6 h | count from widget; detail as served |
  | `announcements` | dashboard | in `dashboard.json` | announcements/notifications widget |
  | `exam_timetable` | dashboard widget + Examination menu | `exam_schedule.json`, 24 h | joined with public exam PDFs (§7.3) |
  | `admit_card` | Examination menu | `admit_card.json`, 24 h | seat info parsed; PDF host download |
  | `exam_registration` | Examination menu | `exam_reg.json`, 24 h | registered papers/status as printed |
  | `od_records` | OD page | `od.json`, 24 h | records read; apply is a write (§7) |
  | `mentor_mentee` | menu page | `mentor.json`, 7 d | post-MVP read surface |
  | `disciplinary` | menu page | `disciplinary.json`, 7 d | post-MVP; shown as printed, no editorialising |
  | `placement`, `holidays` | dashboard widgets | in `dashboard.json` | holidays also feed calendar |
  | `results` | Examination menu | — | **stub**: schema unverified, pages empty (§0); `ReconPending` until a populated capture exists |

- **Change inbox**: `erp-analytics` diffs old vs new payloads on every
  sync; entries ("Attendance: OS 71% → 73%", "Internal marks posted",
  "Fees: ₹X due", "New notice") are stored locally. **The inbox UI,
  notifications, widgets and background sync are gated on measured
  session lifetime** (PLAN §2a/F7): they re-enter only when a session
  demonstrably survives ~24 h and refreshes without a captcha, lockout
  policy is known, and concurrent-session behaviour is safe. Until then
  sync is foreground and user-initiated, diffs may surface after a manual
  refresh, and nothing promises otherwise. A stale widget or a change
  notification that arrives after the deadline is worse than none.
- **Degraded mode is a designed product**, not a failure: short session +
  captcha = cached viewer with manual refresh, freshness stamps carrying
  the honesty. That ships; pretending otherwise locks students out.

## 7. Write actions, no-payment rule, public-web sources

### 7.1 Writes: OD apply, grievance, feedback — two-step confirm

Recon proves these flows exist; PLAN's v1 "no write-back" is superseded
for exactly these three, under strict rules. Everything else stays
read-only.

1. **Compose from the real form.** Opening a write flow fetches the form
   page fresh (discovered href, §4) and extracts fields, options, hidden
   tokens and constraints. The app renders its own Compose form in the
   design language, but field set and validation mirror the served form —
   if the ERP adds a required field, the app shows it rather than failing
   opaquely.
2. **Step one — review.** The student fills the form and taps through to a
   review screen showing exactly what will be submitted, to which ERP
   module, in plain language. Nothing has been sent yet; backing out is
   free and leaves no trace on the ERP.
3. **Step two — confirm.** A distinct confirm action (slide-to-confirm in
   the design system) creates a **write intent** in `mmate-core`:
   {kind, payload, created-at, state}. `erp-client` executes it exactly
   once: re-fetch form (fresh tokens), POST, parse the confirmation/record
   page.
4. **Receipt or honest failure.** Success shows the ERP's own confirmation
   (OD record entry, grievance reference as printed) and refreshes the
   relevant read cache (`od_records`). Failure — session expired, form
   drift, validation rejection — surfaces the ERP's message, keeps the
   draft locally, and **never auto-retries**: resubmission is a new
   two-step confirm by the student. A write whose outcome is unknown
   (network died mid-POST) is labelled unknown with a "check in ERP"
   action, never silently re-sent — duplicate OD/grievance submissions are
   the student's problem to explain otherwise.
5. **Local audit**: write intents and outcomes are stored on-device only
   (what was submitted, when, ERP response summary), visible in the app,
   wiped on sign-out. No write payload ever leaves the phone except to the
   ERP form it belongs to.

### 7.2 No payment in app — fees read-only only

**Decision (Kunal, 21 Dec 2026): no payment in app (like Vitap Mate,
which does not do payments); fees read-only only.** Do not copy/build
the payment part. There is no Online Payment / Online Payment Hostel
flow, no HDFC gateway, no Pay Now / pay button, no payment WebView, no
payment SDK and no card/UPI/netbanking input anywhere in the app or
MCP. Fees and hostel fees are **read-only display**
(total/paid/balance/due/instalments/fine as printed on read-only fee
pages, plus due-date reminders). The ERP payment pages exist (recon
fact, §0) but are **OUT OF SCOPE — not parsed, not navigated to**: no
page spec resolves or fetches them, and the "Open ERP" WebView is a
non-payment escape hatch with no deep link to them. Academic fees read
from the Fees Details tab (instalments/fine shown only if that tab
prints them — source to confirm); hostel figures are shown only if a
non-payment read page prints them — that source is still to verify
(PLAN E8/§5 item 9), and until then the hostel screen is an honest
empty state rather than a route into the payment page. No
"pay on ERP portal" link is added; whether a generic portal link may
sit on the fees screen and whether the WebView must actively block
manual navigation to the payment pages are open questions for Kunal
(PLAN §4d) — default until answered: no pay link, app never navigates
there. This is a hard architectural boundary, not a v1 scope cut, and
it extends the MCP rule to the whole app: **no payment in app or via
MCP** (§12), no pay tool in any phase, `get_fees` read-only.

### 7.3 Public-web sources (no login)

Separate cache namespace, long TTLs, **no credentials or cookies ever sent**
to public hosts, source URL + fetch date shown on screen (stale fee/exam
data is a correctness hazard):

- **Exam timetable PDFs** (college website): linked and downloaded into
  Docs; joined with the ERP exam timetable/admit card by subject/date
  where they agree, ERP wins on conflict.
- **Academic calendar**: public page/PDF if verified stable, else curated
  bundled JSON clearly dated and updated per semester by a named owner.
  Dashboard holidays widget is the ERP-side cross-check.
- **PYQ linked index**: previous-year papers as a **linked index only** —
  subject, exam kind (MSE/ESE), session/year, link to where the college
  itself publishes the paper. Link, don't mirror; no scraping third-party
  sites; no bundled PDFs without confirmed permission. Re-entry criteria
  from PLAN F28 still apply (provenance, hosting, update owner, link-rot
  handling); the unsourced "~5,795 papers" figure stays withdrawn.
- Curriculum/fee-table/support-directory pages: post-v1, each source
  verified (URL, stability, terms) individually before it becomes a
  feature. Curriculum documents are fetched early anyway as the likely
  source for grade-scale/credit rules (§0).

## 8. Module map — current tree → target

Today: 1,139 files, 28 Kotlin modules, 14 Rust workspace crates + standalone
`erp-proto`, `libvmate_ffi.so`, package `mitaoemate`, `applicationId:
com.mitaoe.mate`, versionName `0.1.0`, minSdk 28, compileSdk 37.1, no
targetSdk stated yet. Nothing below is current state until its phase lands.

### 8.1 Rust crates

| Current | Target | Decision |
|---|---|---|
| `erp-proto` (standalone) | `erp-proto` (workspace) | Keep; real parsers from recon fixtures; joins workspace in Phase 3 |
| `vtop-analytics` | `erp-analytics` | **Write clean** over `erp-proto` types, concepts inspired by upstream; rules re-verified, 75% → config; outing/biometric never carried over |
| `vtop-client` | `erp-client` | **Write clean** (MasterSoft session/captcha/nav), shape inspired by upstream |
| `vmate-domain` | `mmate-domain` | **Write clean, narrow**; mess/forwarding/gmail/vitian/biometric never carried over |
| `vmate-core` | `mmate-core` | **Write clean, narrow** (MITAOE read-all only); remote/backend/convex/otp/gmail/forwarding never carried over. Deleting wholesale replaces the old biggest-prune |
| `vmate-ffi` | `mmate-ffi` | **Write clean, MITAOE types only**, correctly named from the start; F11 rename phase deleted (§2.4) |
| `vtop-proto` | — | Frozen reference until `erp-proto` is wired in; then delete **including captcha model/samples + Sectigo CA pem**. Do not rename to `erp-proto` — name taken |
| `vitian-proto`, `vtop-proof` | — | Drop (no MITAOE equivalent; proof needs a backend) |
| 3 MCP crates (`vtop-mcp`, `vtop-engine`, `vtop-verifier`) | `mmate-mcp` / `mmate-engine` (+ `mmate-verifier` only if §12's session-proof pattern is feasible) | **Freeze + exclude from CI and the phone build graph at Phase 1** (MCP decided YES, PLAN §4e); reference only — `mmate-mcp`/`mmate-engine` written clean in the MCP phase (§11.8–9), after the core data layer is verified. Never a phone dependency, never adapted |
| 3 other server crates (`convex-client`, `vmate-shared`, `vmate-server`; with `vitian-proto`/`vtop-proof` above, 5 non-MCP server crates in all) | — | **Decision gate D1, owner Kunal, before Phase 1 excision**, narrowed by the MCP decision: "phone-only forever" is superseded for MCP, the v1 app stays phone-only, and D1 now decides delete (recommended — upstream stays readable in its own repo) vs keep-as-out-of-build-reference for all 8 server crates; the inspiration clarification removes adapting any of them as an option. Interim truth: all 14 crates are workspace members and CI compiles server code on every push; "frozen but compiled and depended-on" must not survive Phase 1. Hosting/credential custody for a remote MCP is gate **D3** (PLAN §4e), before any remote work |

Target: **6 app crates** — `erp-proto`, `erp-analytics`, `erp-client`,
`mmate-domain`, `mmate-core`, `mmate-ffi` — **plus, post-v1, 2 MCP
crates** (`mmate-mcp`, `mmate-engine`; a third, `mmate-verifier`, only
if §12's proof pattern is feasible) that the phone never depends on.

### 8.2 Kotlin modules

| Module | Decision |
|---|---|
| `design` (109 files) | **Copy approved**; font resource swapped Phase 1 (§3); seams dragging app logic are severed and written clean |
| `themes/*` (6 packs) | **Copy approved**, cut from MVP build; restore post-v1 one at a time |
| `shell` | **Write clean**, inspired by upstream: nav/More/onboarding stay; inbox gated (§6); `mess_or_exams` tab and Wrapped/Connected-apps rows removed |
| `core` | **Write clean**: MITAOE data/platform layer only; Gmail/OTP-forwarding/mess/consent/handover never carried over |
| `app` | **Write clean**: own icon (one variant for v1), splash, shortcuts, strings; Firebase push + Play in-app-update never added |
| `widgets` | Post-MVP, **write clean**, gated on session lifetime (§6); no mess widget receiver ever declared |
| `features/timetable` | **Write clean** — recon-verified (dashboard slot+code, class TT) |
| `features/attendance` | **Write clean** — date-wise PRESENT/ABSENT/OD: cards, calculator, history calendar, skip planner all have real data |
| `features/marks` | **Write clean** — internal marks + component popup; printed maxima only |
| `features/grades` → Results | **Stubbed** until result schema verified (§0); planner hidden |
| `features/exams` | **Write clean** — exam TT, registration, admit card with seat |
| `features/profile` | **Write clean** — Complete Detail 13 tabs, parsed lazily; mentor-mentee joins here post-MVP |
| `features/coursepage` → Subjects | **Write clean** as Subjects — registered courses × attendance × marks × PYQ links; files section only if a material source exists |
| `features/docs` | **Write clean** — PDF viewer/vault for admit cards, receipts, notice attachments, exam PDFs, PYQ downloads; mess sub-feature dropped |
| `features/calendar` | **Write clean** — public academic calendar + dashboard holidays (§7.3) |
| `features/login` | **Write clean** — captcha entry UX (§5); OTP sheet/Gmail forwarding/invite gate never carried over |
| `features/settings` | **Write clean, small** — appearance + essentials; Theme Studio/Tabs editor post-v1 |
| `features/vtop` → ERP | **Write clean, small**: "Open ERP" WebView escape hatch, non-payment only (§5, §7.2); never ship VTOP branding |
| `features/account` | Drop — never carried over (backup/connected-apps/handover are server features); saved-login editing lives in settings |
| `features/outing`, `features/biometric` | Drop — never carried over, no MITAOE equivalent (OD is written clean from the real form, §7.1, not a resurrection of outing) |
| `features/wrapped`, `features/coursepage` extras | Post-v1 / defer |
| `features/developer` | If built, written clean for debug/internal only; **absent from release** (inspector/logs are an exfiltration surface) |
| New: `features/fees`, `features/notices`, `features/pyqs`, OD/grievance/feedback flows | Built from design primitives per SCREENS.md skeletons, recon-verified fields (§6, §7) |
| `iosApp` | Dropped already. Android-only v1 |

Excision-audit definition of done (Phase 1): zero user-visible
`vitap`/`vtop`/`VITian` strings, URLs, log tags, deep links, shortcuts,
widget labels (baseline 55 `.kt` / ~405 files tree-wide); remaining hits
only in LICENSE/credit/history and the approved design/themes copy,
listed explicitly. Achieved mostly by deleting copied non-design
modules wholesale, not by renaming strings inside them. Stale `mise.toml` tasks
(deleted `backend/`/`mail/`/`proxy/`/`deploy/`/`extension/`, iOS builds,
Firebase distribution, `VMATE_SERVER_URL` gating, detekt's deleted
`iosApp/src` input) removed or fixed — a task that cannot run is deleted.

## 9. CI and the Phase 0.5 green baseline

GitHub Actions is the compiler: this VM has no Android SDK and no cargo, so
nothing is verified locally. Two workflows: `android-build.yml` (App Build:
detekt + APK build + Kotlin tests) and `rust-check.yml` (Rust Check:
fmt/clippy/test on the 14 workspace crates, standalone `erp-proto` job,
`cargo deny`). Detail and first-run risk ranking: CI.md.

**Phase 0.5 — one green run of both workflows on the approved
design/themes copy plus a minimal clean-written skeleton, recorded
(run links, duration, APK size), before building features** (PLAN F9).
Redefined by the inspiration clarification: not green-at-any-cost on
the copied logic tree — copied modules blocking green are deleted,
not patched, and their failures are not Phase 0.5 work.
Status as of writing (21 Dec 2026, per coordinator report; not re-verified
live for this document):

| Job | Status at last check |
|---|---|
| detekt | **Green in the first run** — the renamed tree lints clean under the project config |
| Rust Check — fmt | **Red** |
| Rust Check — `cargo deny` | **Red** |
| App Build (APK) | **In progress at last check** — outcome not yet recorded |

So the baseline is **not yet green**: detekt passing retires one first-run
risk (CI.md risk 6), but fmt/deny failures and the unrecorded App Build
outcome mean Phase 0.5's gate is still open. Fixing fmt/deny is Phase 0.5
work; if deny is red from a fresh RUSTSEC advisory rather than this tree's
choices, triage via `rust/deny.toml`'s ignore-with-reason convention —
don't delete the job. Signing/compileSdk fixes made along the way are
recorded as baseline changes, not silently folded into the baseline. CI latency
(cold vs warm) is measured and recorded at Phase 0.5; mitigations to
evaluate: cache `boltffi_cli`, arm64-only debug CI (armeabi-v7a for
release only, pending the ABI decision), path-filtered jobs. Toolchain bet
stated plainly (PLAN F10): Kotlin Toolchain 0.13.0 (no Gradle), Java 26,
Compose 1.13.0-rc01, compileSdk 37.1, Rust nightly-2026-11-01 +
`-Zbuild-std`, BoltFFI 0.32.1 — kept as a conscious choice inspired by
upstream (the design copy and scaffold config ride it), not forced by
copied logic; Gradle exit costed at 5–10 focused days, post-v1 decision.

What CI proves once green: lint, format, clippy `-D warnings`, unit tests,
the full native pipeline (BoltFFI codegen → both ABIs → bindings → 28-module
app → debug APK containing `libvmate_ffi.so` → Kotlin tests), deny policy.
What it never proves: runtime behaviour, ERP correctness against the real
portal, release readiness. A green CI run is the first moment anything is
"verified building"; ERP correctness is proven only by fixture tests plus a
live end-to-end comparison on the student's phone (§10).

## 10. Security and privacy

- **Threat model**: Keystore sealing protects credentials/cookies at rest.
  The app must decrypt to log in, so an unlocked/rooted device or a
  compromised build exposes the ERP credential — stated on the login
  screen (§5). No server to breach: v1 has no backend, no credential
  store, no analytics on ERP data.
- **Data minimisation**: only the student's own pages, only what screens
  need (Complete Detail tabs parsed lazily, not all 13 by default), human
  rate, cache-first. No other student's data is fetched, parsed, or
  stored — division notices/mentor lists that embed other names are
  rendered as served to the student and never extracted into records.
- **Storage**: cache JSON and write-intent audit in app-private storage,
  excluded from backup/transfer (`data_extraction_rules.xml` /
  `backup_rules.xml` re-audited against actual storage in Phase 1 —
  upstream comments still reference VTOP/Gmail). Credentials and cookie
  jar sealed (§5) and backup-excluded. Encrypted session URLs are never
  persisted at all (§4).
- **Logs**: JSON-lines logs must never contain credentials, cookies,
  encrypted URLs, tokens, or page HTML. Developer module absent from
  release builds (§8.2).
- **Permissions**: inherited calendar/DND/foreground-service/promoted-
  notifications/boot-receiver permissions are each justified in writing or
  removed in Phase 1; Firebase Messaging and Play in-app-update stripped.
  Every kept permission needs a Play declaration + data-safety line.
- **Fixtures are forever** (PLAN F25): the repo is public and git history
  is permanent. Preferred: structural rebuild — capture the page, rebuild
  the fixture with invented values (name, identifier, marks, amounts,
  photo URLs, hidden tokens, **encrypted hrefs**) preserving structure.
  Scrubbed originals only with scripted redaction + second-person grep.
  Never commit another student's data. Leak playbook: stop, history-
  rewrite, rotate exposed credentials/tokens, notify the affected student,
  record the incident. Assume anything pushed was seen.
- **Licence/credit**: MIT retained, both copyright lines; in-app + README
  credit to Vitap Mate by itsAster0 and contributors, verified in the built
  APK's About screen. Licences screen ships (MIT, Lucide ISC, font licence,
  bundled dependencies); `app/module.yaml`'s exclusion of
  `META-INF/**/LICENSE.txt`/`AL2.0`/`LGPL2.1` from the APK is fixed.
  VTOP captcha samples/model, Sectigo CA pem, mess-menu JSON deleted with
  their features. College logo/photos/PYQ PDFs: link, don't bundle.
- **Name/distribution (gate D2, owner Kunal, before any Play upload)**:
  "MITAOE Mate" + `com.mitaoe.mate` + an ERP-password prompt resembles an
  impersonation app to reviewers and the college; a rename-ready fallback
  name, login-screen disclaimer, Play closed-testing plan and sideload
  fallback (signed APK via repo releases + verified in-app update check)
  are decided before release work. Own icon, no college crest.
- **MCP** (§12): consent-scoped clients, redacted `get_profile`,
  writes off by default with two-step confirm, no payment in app or
  via MCP (§7.2),
  raw session never shared, no ERP password server-side by default,
  scoped/revocable access keys + OAuth 2.1 (remote), ERP-gentle rate
  limits through the app cache path, audit log, one-action revoke.
  Local stdio first; hosted remote only via gate D3 with a feasible
  no-custody session-proof design, else it does not launch.
- **ToS posture**: unofficial, student's own login, captcha solved by the
  student, read-mostly with confirmed writes (§7.1), human-rate
  cache-first fetching, on-device only, no automated solving, no marketing
  around the college. MasterSoft/MITAOE terms review is a recon output.
  If asked to stop: comply first, then discuss — distribution can be
  paused within a day; Kunal speaks for the project.

## 11. Phased build order — recon-verified MVP

Effort and calendar live in PLAN §9 (v1 read-all **40–67 focused
days**, re-priced 21 Dec 2026 for write-clean vs copy-adapt-strip;
MCP priced separately at §9N–P, 7–11 d local read-only up to 18–30 d
with hosted remote + write tools, never inside the v1 total);
recon retiring the totals-only/PDF-only branches removes contingency.
Deleting copied modules wholesale is cheaper than pruning them, but
writing screens/core/session clean costs more than adapting copied
ones — net +3 to +6 days, holding only for the deliberately narrow
MITAOE-only core (PLAN §9). Order below is dependency order; each phase
exits on green CI (§9) plus its named gate.

1. **Phase 0.5 — green-CI baseline** (§9): fmt/deny fixed, App Build
   outcome recorded, latency measured. Gate for everything else.
   Decisions D1 (server crates, narrowed by the MCP decision — §8.1)
   and font choice made before Phase 1.
2. **Phase 1 — excision + clean skeleton + font + licences** (§8):
   delete copied non-design modules/crates wholesale
   (account/outing/biometric/wrapped, server/remote/otp/gmail,
   captcha/CA/mess assets) instead of pruning/patching them; write the
   clean app/shell/core skeleton and MITAOE-only FFI surface;
   invite/consent/Firebase/Play-update/developer are never carried
   over (absence audit); permissions audit, grep-done excision audit,
   Inter/Roboto Flex swap with metrics pass, one icon variant,
   licences screen.
3. **Phase 2 — ERP data layer for real**: `erp-proto` parsers + nav
   discovery (§4) against recon fixtures (structural rebuilds, §10),
   dashboard/attendance/timetable/internal-marks/course-registered/
   complete-detail specs first; `erp-client` session machine with
   captcha-to-student and auth-safety rules (§5); credential sealing +
   consent UX. Mock-first beyond shell/design proof ends here — screens
   are built against verified types.
4. **Phase 3 — MVP read screens**: login, timetable (landing), attendance
   (date-wise history + calculator), internal marks, subjects, profile,
   notices/announcements/assignments, minimal settings, About/licences —
   Expressive theme, freshness stamps, drift guard, open-ERP escape hatch
   on every data screen. **This is the recon-verified MVP core.**
5. **Phase 4 — fees + exams**: fees read-only display only, no payment
   surface (§7.2; hostel figures only once a non-payment read source
   is verified, PLAN E8),
   exam timetable/registration/admit card with seat, public exam PDFs +
   academic calendar (§7.3), Docs viewer for downloads.
6. **Phase 5 — write actions**: OD apply/records, grievance, feedback
   under the two-step confirm protocol (§7.1), each landing only with its
   form-shape fixture and failure-path tests. Mentor-mentee and
   disciplinary read surfaces ride along if cheap.
7. **Phase 6 — results, when real**: populated result capture + sourced
   grade scale → results screen, SGPA/CGPA, planner. Until then the stub
   and hidden planner stay; an empty-results semester must never render
   invented grades.
8. **Phase 7 — freshness-gated features**: background sync, change-inbox
   notifications, widgets — only if measured session lifetime/lockout/
   concurrent-session behaviour pass the §6 gate. Theme packs/Theme
   Studio restore, PYQ index (provenance/hosting/owner decided), Wrapped
   revival after one real semester of data.
8. **Phase 8 — MCP read-only, local stdio** (§12; PLAN §9N): starts
   only after Phase 2's parsers are verified against the real ERP and
   proven by the Phase 3–4 read screens. `mmate-mcp`/`mmate-engine` **written clean** over the same core
   (upstream MCP read for pattern only);
   12 read tools, consent gate, freshness/drift/session-expired
   semantics, local audit log. Does not block distribution; not in v1.
9. **Phase 9 — MCP hosted remote + write tools** (§12; PLAN §9O–P),
   each independently gated: hosted remote only if gate D3 chooses
   user-hosted or Kunal-hosted **and** the no-custody session-proof
   spike succeeds; `apply_od`/`submit_grievance` only after Phase 5
   proves the same writes in-app, off by default, two-step confirm.
   No payment in app or via MCP, in any phase (§7.2).
10. **Distribution** (parallel from Phase 4, gate D2): name decision, Play
   listing/Data Safety/privacy policy/credential-collection rationale,
   closed testing (calendar-bound), sideload fallback, release checklist
   (targetSdk set explicitly, versionCode discipline, keystore custody +
   offline backup, update channel, ABI decision with numbers).

**Ownership** (PLAN §11): Kunal maintains and owns D1/D2/D3, releases and
support; the MITAOE friend is recon participant, fixture capturer
(secure-card, own account) and device tester — the only live-login
dependency, named rather than assumed away. ERP drift loop: friend reports
→ capture under §10 protocol → parser fix + golden → CI → release, with
the app degrading honestly (drift guard, staleness, open-ERP link) in the
meantime. Upstream policy: freeze; read upstream security/correctness fixes and
implement our own version — no cherry-picked logic; only design/themes
fixes may be copied over, with credit. Pause/kill if no MITAOE tester remains, the
college/Play requires cessation, or maintenance exceeds available hours
for a full semester — an unmaintained app showing stale fees is worse
than no app. Continuity mechanics — drift escalation ladder, update
channel, migration policy, succession and the semester-start maintainer
checklist — are in LIFECYCLE.md §4–§9.

## 12. MCP server — same core, read-only first, local first

**Decision (Kunal, 21 Dec 2026): yes, an MCP server like Vitap Mate's
will also be made** (PLAN §4e/E25). Upstream pattern, from the copied
tree's `vtop-mcp`/`vtop-engine`/`vtop-verifier`: 29 tools (24 read, 5
write), OAuth 2.1 + access keys, writes off by default with a two-step
confirm, the ERP session never shared raw with a client, and a consent
gate before any client reads a student's data. MITAOE Mate keeps that
shape, narrowed: 12 read tools first, 2 write tools later, local
transport first, and no payment in app or via MCP, ever (§7.2).

### 12.1 Placement and reuse

- **After the core app data layer works.** MCP build starts only once
  `erp-proto` parsers are verified against the real ERP (fixture
  goldens + live comparison) and proven by the app's read-all screens
  (§11.8). Tools over unverified parsers would export wrong numbers to
  an AI client with more confidence than the app shows them.
- **One data layer.** `mmate-mcp` (tools/transport/auth/consent/audit)
  and `mmate-engine` (session/cache orchestration) delegate every ERP
  read/write to `erp-proto`/`erp-client`/`erp-analytics`/`mmate-core`
  (§2.5): same PageSpec navigation over session-encrypted paths (§4),
  same cache TTLs and freshness stamps (§6), same drift guard (§1.3),
  same captcha-to-student login and auth-safety hard rules (§5). The
  frozen `vtop-mcp`/`vtop-engine`/`vtop-verifier` crates are
  reference for the pattern only — `mmate-mcp`/`mmate-engine` are
  written clean, and VTOP-specific tool code is never adapted or
  renamed into place.
- **Never in the phone graph.** MCP crates are excluded from CI's app
  build and from the APK; the v1 app has no backend and no MCP
  dependency. This is how MCP reconciles with gate D1 (§8.1): D1's
  "phone-only forever" is superseded for MCP only, and hosting/
  credential custody is the separate gate **D3** (PLAN §4e).

### 12.2 Tools

Read-only first — 12 tools, each a thin projection of an existing
cache/parser surface, returning ERP-printed values preferentially,
with freshness stamp, stale/drift state, and a session-expired result
that asks the student to re-login (captcha solved by the student)
rather than replaying anything:

| Tool | Source | Projection notes |
|---|---|---|
| `get_attendance` | E3 | Overall + subject-wise %, date-wise PRESENT/ABSENT/OD; buffer/skip-planner enrichment from `erp-analytics` **only once the 75% rule is sourced** (§0) — no skip verdict before then |
| `get_timetable` | E4 | Today + week, slot + CCode, course name joined from E13; no faculty/room invented |
| `get_marks` | E5 | Internal marks + component popup breakdown, generically rendered |
| `get_fees` | E7/E8 | Academic fees as printed (+ hostel once E8's read-only source is verified), read-only; **no pay tool — no payment in app or via MCP** (§7.2) |
| `get_notices` | E9/E2 | Notices/announcements metadata; attachments stay in-app/Docs |
| `get_exams` | E10 | Exam TT, registration status, admit-card seat no. |
| `get_placement` | E15 | As printed; no inferred eligibility verdict |
| `get_holidays` | E16 | As printed |
| `get_courses` | E13 | Course Registered credits/flags |
| `get_profile` | E12 | **Redacted**: name/branch/semester-level only; address/qualification/disciplinary tabs not exposed without a later explicit scope decision |
| `get_od_records` | E14 | OD records/status |
| `get_assignments` | E17 | Count only, until a detail page is verified |

Write tools later — 2, `apply_od` and `submit_grievance`, only after
Phase 5 proves the same writes in-app (§7.1) and their forms are
recon-verified. Off by default per student and per client, separate
consent scope, two-step confirm (call stages the exact submission →
student confirms → one POST → read-back verification), no silent
retry, unknown outcome labelled unknown. Registration/feedback
submits are not MCP writes unless separately decided.

### 12.3 Transports, hosting, credential custody (gate D3)

1. **Local stdio first — the default and first ship.** `mmate-mcp`
   runs on the student's own machine; credentials, cookie jar and
   cache stay there, the student solves the captcha, and no server
   ever sees the ERP password or session. Needs no hosting decision.
2. **Hosted remote (HTTPS) is opt-in via D3**: user-hosted (the
   student runs `mmate-engine`) or Kunal-hosted (Kunal operates it,
   with the operator load in PLAN §11). In both: **the student's ERP
   password is never stored server-side by default** and the raw
   session is never shared with MCP clients. Preferred design, if
   feasible against MasterSoft's session model: a session-proof flow
   like upstream's Burn-After-Proving — prove control of a live
   session once, burn the proof, retain no reusable credential
   (`mmate-verifier` exists only for this). Feasibility is a spike
   with a kill criterion (PLAN §9O): if no no-custody design proves
   out, hosted remote does not launch and local stdio remains the MCP
   product. Collecting ERP passwords on a server is rejected by
   default.
3. **Consent gate:** a client reads nothing until the student grants
   that client a scope — read tools and write tools as separate
   scopes — in plain language naming what the client can see
   (including `get_profile` redaction). Consent is per-student,
   per-client, revocable, and honoured across app sign-out.

### 12.4 Security

- **Access keys + OAuth 2.1 (remote):** per-client keys hashed at
  rest, scoped read/write, expiring, individually revocable; OAuth
  2.1 where the client supports it. Local stdio relies on OS account
  boundaries + consent, with an optional local key.
- **Rate limits gentle to the ERP:** tool reads serve from the §6
  cache/TTL path by default (a tool call is not a fresh ERP fetch),
  fetches serialised per student, hosted-engine global concurrency
  capped, §5 auth-safety unchanged (no retry on invalid
  credentials/captcha failure, backoff + circuit breaker). A looping
  AI client must not become a load or lockout hazard.
- **Audit log:** student, client, tool, time, outcome — never
  payloads, credentials, cookies or encrypted URLs; visible to the
  student; stated retention when hosted.
- **Revoke:** one action revokes a client's key/OAuth grant + consent
  scope; revoke-all also drops any server-held session state.
- **Minimisation:** redacted profile, no other student's data in any
  result, §10 log/fixture rules unchanged.
