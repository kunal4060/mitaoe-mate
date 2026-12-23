# Phase F — Login/auth clean design (MasterSoft session state machine)

Design prep, 22 Dec 2026; captcha sections updated the same day for
Kunal's 08:20 IST auto-captcha order (below).

**Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is uncalibrated/off; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth. Design sections below that say demo-only / hard-disabled /
auto-first describe the 22 Dec design state; this note wins. **No ERP login attempted
for this doc, no credentials used or recorded.** Green baseline this
design sits on: App Build #60 SUCCESS at commit `e3423642`
(`docs/COORDINATION.md` green-baseline record).

Phase F in the plan is package **F — "Login + auth safety, written clean
(E1): captcha UX, session machine, restore/expiry, backoff/circuit breaker,
WebView fallback", 4–6 focused days, blocked on E (recon remainder)**
(`docs/PLAN.md:1023`). E1 is "Login + session restore, page-spec resolution
over session-encrypted paths, expiry nudge, auth-safety (§5)… WebView-login
fallback kept" (`docs/PLAN.md` E1 — its earlier "No automated captcha
solving, ever" line was superseded 22 Dec 08:20 IST, see constraint
below).

**Fixed constraints (decided, not reopened here):**

- **Payment permanently OUT.** No Online Payment / Online Payment Hostel
  flow, no HDFC, no Pay Now, no payment WebView, in app or MCP; fees are
  read-only display (`docs/PLAN.md:556-589`, §4d; `docs/PLAN.md:543-553`,
  §4c). Auth design must never create a session state whose purpose is
  reaching a payment page.
- **Captcha: auto first, manual fallback (Kunal's order, 22 Dec 2026
  08:20 IST — supersedes the earlier "manual only / no automated solving
  ever" rule and the 08:08 manual-first sequencing).** On a fresh login
  the app tries the on-device solver first, **once per challenge image
  and at most 1 auto attempt per login**; only a confident, calibrated
  answer is pre-filled for the student to review/edit, and submission
  still happens only on the student's tap through `AttemptGate` (one
  permit = one POST). Low confidence, solver decline/failure, or a wrong
  auto answer → manual entry for that login (auto-fill disabled for the
  rest of that login session); **no retry loop, no challenge-farming, no
  lockout loop**. Manual entry is the permanent fallback, never removed.
  Calibration is **pending**: no real ERP captcha sample has been
  captured (real check saw 4-character text), so
  `AUTO_CAPTCHA_CALIBRATED = false` (`rust/erp-proto/src/captcha_solver.rs`),
  the shipped solver has zero templates and declines, and every
  challenge currently falls back to manual. `AUTO_CAPTCHA_ENABLED = true`
  wires the path; flipping calibration needs consented labelled samples
  meeting the enable bar in `docs/AUTO-CAPTCHA-PREP.md`, plus the
  ToS/Play reading (F22) before shipping auto-fill to students. The
  legacy VTOP solver (40-attempt loop, VTOP-trained) stays deleted —
  it is not this solver (§2.4).
- **No silent auto-relogin promise.** Sealed password may prefill;
  submission with captcha is user-initiated. Background sync (E23) is gated
  on measured session lifetime (≥ ~24 h, refreshes without captcha) **and**
  known lockout policy (`docs/PLAN.md:767-772`; E21–E23 gated,
  `docs/PLAN.md:505-507`).
- **Pending decisions are flag-only** (§9 below). This doc decides none of
  D2/D3, backup, biometric gate, etc. (D1 settled leave-as-is and
  targetSdk pinned 37, both 23 Dec 2026 — neither is pending.)
  (`docs/COORDINATION.md:217-255`).

Claim labels follow `docs/ERP-MECHANICS.md:22-31`: **[V]** verified in the
21 Dec 2026 read-only recon or present in repo code, **[I]** inferred/design
consequence, **[O]** open until Phase E capture.

---

## 1. What recon verified, and what is still unmeasured

Verified [V] (`docs/ERP-MECHANICS.md:33-48`, §1; `docs/PLAN.md:716-755`, §5):

- Login form = username + password + **text captcha** + **Remember Me**
  (ERP-MECHANICS §1.1).
- Post-login URLs carry **session-encrypted path segments**; a path from one
  session is meaningless in the next; navigation is by visible menu label →
  per-session href discovery, never guessed/persisted hrefs (§1.3;
  `docs/PLAN.md:378-387`, §3a; `rust/erp-proto/src/pagespec.rs:10-29`).
- Menu = Academic / Examination / Administration; items include Student
  Complete Detail, Student Information, Course Registration, Feedback, OD
  Apply, Examination items, Grievance; **no library/mess/transport module**
  (`docs/PLAN.md:724-731`; vocabulary in
  `rust/erp-proto/src/pagespec.rs:94` `MENU_SECTIONS`). The two payment
  items are known-but-excluded (`pagespec.rs:124-126`
  `EXCLUDED_MENU_LABELS`, fail-closed matcher `pagespec.rs:132`).
- Host is `https://mitaoe.mastersofterp.in`
  (`rust/erp-proto/src/lib.rs:57-63` `ERP_HOST`/`ERP_ORIGIN`;
  `core/src/mitaoemate/data/Docs.kt:42`).

Unmeasured [O] — Phase E must supply these before the dependent code ships
(`docs/PLAN.md:733-755`; ERP-MECHANICS §1.4–1.8, §8). **The state machine in
§3 is designed so none of these is assumed:**

1. Identifier type (PRN vs roll no. vs email), hidden form tokens, field
   names, POST shape, redirect chain (§1.4; F4 gate — no term picked in
   code/strings until answered).
2. Captcha frequency: every login / first login / re-login after expiry
   (§1.5); image format, length/charset, refresh behaviour, failure wording
   (ERP-MECHANICS §5).
3. Remember Me effect: cookie lifetime, captcha skip, survival across
   password change (§1.6).
4. Session lifetime, idle-vs-absolute expiry, concurrent-session behaviour
   (app login must never kick the student out of the portal during
   admit-card/portal use), expiry signal (login-page bounce vs 401/403 vs
   error text) (§1.7).
5. Lockout policy: attempts/duration/unlock — sourced by asking, **never by
   probing with failed logins** (§1.8; `docs/PLAN.md:736-737`).
6. MasterSoft/MITAOE automated-access terms (F22; `docs/PLAN.md:746`).

Until E lands, every `erp-proto` request builder returns
`ErpError::ReconPending` (`rust/erp-proto/src/pagespec.rs:31-39`;
`rust/erp-proto/src/error.rs:82-88`) — Phase F builds the machine around
that seam, not around invented mechanics.

---

## 2. Current code state (evidence)

### 2.1 Kotlin login UI — real login enabled, manual captcha (23 Dec; 22 Dec state below is history)

- `features/login/.../LoginScreen.kt:56-61`: "real ERP login is
  hard-disabled in this build… there is deliberately no username/password
  field, no credential-manager pick or save, and no retry that replays typed
  credentials… Restore a real form only once the MasterSoft erp-client
  (with manual captcha and no silent re-login) is wired in place of the
  legacy ERP client." (RED-TEAM-2 P0-1, `docs/RED-TEAM-2.md:56`.)
  Update 22 Dec: a Kotlin captcha form now exists
  (`features/login/.../CaptchaChallenge.kt`, auto status + manual field)
  and is now reachable: `REAL_ERP_LOGIN_ENABLED = true` (23 Dec),
  manual captcha only; demo stays separate/labelled. The demo-only
  statement above is 22 Dec history, not the shipped build.
- The only sign-in call is `openDemo()` → `core().signIn(id, DEMO_USERNAME,
  DEMO_PASSWORD)` with compile-time demo constants
  (`LoginScreen.kt:144-156`, constants at `:364-365`); a `NeedsOtp` result
  is treated as a broken demo bundle (`:163-166`).
- Screen phase is a 3-state sealed type `Idle / Failed(Problem) /
  OpeningDemo` (`LoginScreen.kt:63-69`) — the seed of the §3 machine, but
  it has no captcha, cooldown, lockout or expiry states yet.
- Remote-config pause scope is still the legacy name `"erp_login"`
  (`LoginScreen.kt:81`, `:172`) — rename residue Phase F must retire with
  the clean FFI (PLAN §2d grep-done, `docs/PLAN.md:356-366`).
- Disclaimer strings already state the demo-only truth in EN/HI/MR
  (`design/src/mitaoemate/ui/Strings.kt:297-299` EN). Phase F rewrites
  these to describe the real flow exactly (unofficial app, credentials go
  only to the ERP, on-device custody) — copy must match behaviour, the
  P0-1 lesson.
- "Open ERP website" escape exists (`LoginScreen.kt:113-119`, `:360`) —
  keep as the E24 non-payment escape hatch entry, subject to the flagged
  generic-portal-link decision (§9).

### 2.2 Rust clean layer — `erp-proto` auth taxonomy + attempt gate already exist

`rust/erp-proto` is sans-I/O (serde + thiserror only,
`rust/erp-proto/Cargo.toml`). Registry after the 22 Dec real-structure
check: **22 active pages** in `pagespec::each()`; `marks_details`,
`disciplinary` and `revaluation_details` are disabled (no such real
tab/menu — delete-vs-keep is Kunal's pending call, see
`docs/COORDINATION.md`), `HOSTEL_FEES` disabled/out-of-scope, `FEES`
read-only. Already built for Phase F, ahead of any login:

- **Failure taxonomy** (`rust/erp-proto/src/auth.rs:44-68`): 10
  `FailureKind`s — `CaptchaRequired`, `CaptchaWrong`, `LockedOut`,
  `SessionExpired`, `InvalidCredentials`, `PasswordExpired`, `Drift`,
  `Network`, `Server`, `Other`. Every kind maps to exactly one `NextStep`
  (`auth.rs:73-89`, `:123-149`); **no next step replays credentials**.
  `classify()` is total over all 13 `ErpError` variants (`auth.rs:153-172`;
  variants in `rust/erp-proto/src/error.rs:19-92`, payloads must never
  carry password/cookie/token, `error.rs:5-6`).
- **Budget rule** (`auth.rs:92-100`): wrong captcha, lockout, invalid
  credentials and expired password consume the credential budget (wrong
  captcha counts because whether the ERP counts it toward lockout is
  unverified [O] — assume it can). Captcha-required, session-expired,
  drift, network do not.
- **Single-attempt gate** (`auth.rs:249-289`, `AttemptGate::begin`
  `:327-377`): a login POST needs an `AttemptPermit`, consumed by value,
  not `Clone`/`Copy`, one in flight ever; `begin` refuses
  non-user-initiated attempts (`GateRefusal::UserActionRequired`, checked
  first so it cannot mutate state or learn lock timing, `:334-339`),
  attempts in flight, during cooldown, and while locked out. Gate is
  serialisable so process death does not reset budget/cooldown
  (`:264-272`); `recover_after_restart` (`:456-466`) treats an in-flight
  attempt at process death as possibly-counted and applies a base cooldown.
  `abandon` (`:380-388`) does the same for user back-out.
- **Backoff** (`auth.rs:181-216`): auth cooldown 30 s doubling, capped
  30 min; network read-retry 5 s → 5 min. Value type only; host owns
  timers.
- **Lockout** (`auth.rs:218-228`, `:404-454`): known wait → `Until`;
  no/absurd printed wait (>31 days) → `UnknownDuration`, whose only exit
  is `clear_lockout_after_user_confirms` — which itself starts a fresh
  cooldown so confirmation cannot become an instant replay.
- **`AUTOMATIC_CREDENTIAL_REPLAY: bool = false`** (`auth.rs:32-37`) — a
  constant, not a setting, pinned by tests (12 tests in `auth.rs`,
  `:522-783`, incl. `no_failure_kind_replays_credentials` `:561`).
- **Identifier pre-flight** (`auth.rs:468-502`): warn-only (empty /
  looks-like-email / whitespace), never rejects on a guessed format, never
  transforms; only normalisation is trim — case preserved, unlike the
  copied ERP upper-casing (see §2.4).
- **HTTP shapes** (`rust/erp-proto/src/http.rs:1-16`): transports never
  follow redirects; each 3xx + `Set-Cookie` surfaces to the session
  machine; cookie jar lives in transport/host, sealed at rest. `Request`
  `Debug` shows scheme+host only (`http.rs:89-127`); form POSTs are
  non-retryable by default — "login attempts count" (`http.rs:57-69`).
  Caps: page 16 MiB (raised from 4 MiB 23 Dec — the post-login
  dashboard exceeds 4 MiB and rejecting it discarded the session
  cookies; 16 MiB matches the Android host buffer; the parser body
  cap `parsers::mock_html::MAX_BODY_BYTES` is the same constant, so
  a dashboard the transport accepts is not then refused by the
  parser), download 16 MiB,
  **captcha image 512 KiB**
  (`http.rs:129-144`), enforced while streaming.

Update 22 Dec: an `erp-client` crate now exists (`rust/erp-client/`,
login/menu/transport + write-action seams) and `erp-proto` carries
`login_flow.rs` + `captcha_solver.rs` implementing the auto-first /
manual-fallback rule above; the Kotlin captcha form exists behind
`REAL_ERP_LOGIN_ENABLED = true` (23 Dec), manual captcha only, real
ERP fetch/sweep/term discovery/owner stamp wired. What still does
**not** exist: auto-captcha calibration (off) and live-session
sitting verification of the login dance end-to-end;
request builders for uncaptured mechanics still return
`ReconPending` page by page.

### 2.3 Cookie custody — already MasterSoft-pinned on Android

`core/src@android/mitaoemate/data/ErpCookies.kt` (1,022 lines, name is
legacy; behaviour is not):

- Jar persisted in private app storage, **sealed with Android Keystore
  AES-GCM** (alias `"cookies"`), no plaintext fallback — if sealing fails,
  nothing is written; legacy plaintext migrated or deleted
  (`ErpCookies.kt:40-45`). `CookieOpen.Unavailable` (Keystore can't answer
  now — keep sealed jar, retry later) is kept apart from `WrongKey`
  (drop) (`:16-27`) — a transient Keystore failure must never delete the
  only copy of the session.
- **Host pinning for the multi-tenant platform**: only cookies set by
  `mitaoe.mastersofterp.in` are stored and cookies are served back only
  to the ERP host; sibling-tenant, child and foreign domains are
  rejected in every jar. The parent domain is where the layers
  currently differ: this Android jar rejects `Domain=mastersofterp.in`
  outright (accepted `Domain=<erp-host>` stored host-only;
  `:47-60`, enforcement `:296-353`), while the Rust jar
  (`rust/erp-client/src/cookies.rs`,
  `parent_domain_cookies_are_stored_host_only`) accepts a `Domain`
  naming the host or its immediate parent and stores it host-only —
  ASP.NET commonly scopes the post-login cookie to the parent, and
  dropping it loses the session, while host-only storage means it
  still never rides to the parent or a sibling tenant. Aligning the
  Android jar to accept-and-pin (instead of reject) is still open;
  until then a parent-scoped session cookie survives only on the
  Rust path. This is the single most important MasterSoft-specific
  custody rule: without the pin the MITAOE session would ride to
  every other college on `*.mastersofterp.in`.
- Session cookies (no server expiry) bounded to `SESSION_TTL_MS` = 7 days
  from set (`:74-75`) so nothing persists indefinitely. [I] Phase F
  revisits this bound against measured lifetime/Remember-Me (§1 [O] 3–4);
  7 days is a custody cap, not a freshness promise.
- WebView mirror is lazy (Chromium not loaded for Rust hops) and keeps the
  same pin in both directions; parent-domain cookies Chromium holds are
  probed, never absorbed into the Android jar (the divergence above),
  and Chromium's store is emptied/reseeded
  host-only (`:35-38`, `:54-60`, `syncToWebView` `:909`,
  `syncFromWebView` `:956`, `clear` `:868`). Values never logged; entry
  `toString` redacted (`:105-107`).
- 20 tests (`core/test@android/mitaoemate/data/ErpCookiesTest.kt`).

### 2.4 Legacy ERP session code — reference only, never adapted

PLAN §2c is explicit: `page-proto` reference-only then delete incl. captcha
model/samples (`docs/PLAN.md:344`); `page-client` → `erp-client` written
clean (`:346`); `mmate-core`/`mmate-domain`/`mmate-ffi` → narrow clean
`mmate-*` (`:347-349`). The legacy behaviours Phase F must **not** inherit:

- **Legacy automated captcha solving with retry loop**: `Solver` fn
  type and `MAX_CAPTCHA_ATTEMPTS = 40` (`rust/page-proto/src/login.rs`,
  loop in the same file), solver wired in
  `rust/page-client/src/client/auth.rs`. This 40-attempt VTOP-trained
  loop is **not** inherited: the new solver (§2.2) is clean-written,
  on-device, max 1 auto attempt per login, manual fallback, no loop.
- **Silent re-login with saved password**: `relogin` /
  `sign_in_again` / `ensure_fresh_session`
  (`rust/mmate-core/src/session.rs:289-345`, `:422-470`) replay the saved
  password unprompted on expiry — forbidden until §1 measurements pass the
  E23 gate, and even then capped at one attempt through `AttemptGate`
  (`auth.rs:32-37`).
- **OTP machinery**: `SignIn::NeedsOtp` (`rust/mmate-domain/src/account.rs:52-60`),
  `submit_otp`/`resend_otp`/`cancel_otp` (`session.rs:159-288`), Gmail OTP
  harvesting (`rust/page-client/src/client/email_otp.rs`,
  `rust/mmate-core/src/gmail.rs`). Dropped unless recon proves an OTP step
  (`docs/PLAN.md:301`); if one appears, it is typed by the student, never
  harvested (ERP-MECHANICS §5).
- **Invite/server/forwarding sign-out steps**: `sign_out` also signs out of
  a server + Backup + forwarding addresses (`session.rs:345-379`) — none
  exists in v1 (phone-only, no backend, `docs/PLAN.md:324-325`).
- **Identifier upper-casing**: `username.trim().to_uppercase()`
  (`session.rs:93-96`) — breaks case-sensitive IDs; replaced by
  `normalise_identifier` trim-only (`auth.rs:497-502`).
- **Problem taxonomy**: `ProblemKind` has `ErpDown`, `OtpNeeded`,
  `OtpRejected`, `InviteRequired`, `ConsentDenied`
  (`rust/mmate-domain/src/policy/problem.rs:194-205`) — ERP/server-shaped;
  Phase F maps `FailureKind` → a narrow MITAOE problem type instead (§5).
- **Password sealing shape** (pattern reusable, code not): sealed outside
  locks, `SavedPassword::{Open,Gone,Locked}` distinguishes
  Keystore-unavailable from gone (`rust/mmate-core/src/store/account.rs:79-113`,
  `:222-268`; `session.rs:528-553`). Whether a password is saved at all is
  the §9 decision flag; the *shape* is the reference if it is.

### 2.5 Demo mode — separation that must survive Phase F

- Demo account is fictional, bundle embedded in the binary, opened offline,
  never ERP/server (`rust/mmate-core/src/demo.rs:1-13`, constants
  `:29-33`); calls needing a real session answer `unavailable`
  (`demo.rs:148`). Demo username is reserved: a wrong password for it is
  refused locally, never tried as a real sign-in
  (`session.rs:103-111`) — keep this guard in the clean core.
- **Fail-closed boot gate**: `enforceDemoOnlyAtBoot`
  (`core/src/mitaoemate/data/DemoGate.kt:27-51`) runs on a freshly
  constructed core before publishing; if a non-demo account is restored it
  signs out and *checks the postcondition*, throwing (boot fails, core
  never published) rather than running with that account restored.
- Every-screen labelling: `DemoDataLabel` copies per feature (features
  cannot depend on each other), shown only for the demo account, text
  "Demo data — not your ERP data…" (e.g.
  `features/attendance/.../DemoDataLabel.kt:24-42`); PLAN §3c requires
  the label on every screen (`docs/PLAN.md:443-447`). Account screen
  states demo-only plainly (`features/account/.../AccountScreen.kt:41-65`,
  sign-out `:132-182`).
- Phase F inversion: today demo is the *only* mode and real accounts are
  signed out at boot. When real login lands, the gate flips to its
  permanent form (§6): demo and real are mutually exclusive identities,
  entering one tears down the other, and no code path may let demo data
  render under a real identity or vice versa.

---

## 3. Session state machine design [I]

One machine, owned by the clean core (`mmate-core` session orchestration +
`erp-client` transport), driven by `AttemptGate` for every credential
submission. Kotlin renders state; it never decides transitions. All
transitions below are total: every (state, event) pair either transitions
or is refused with a typed reason the UI can explain — no catch-all retry
(the `auth.rs:1-10` principle).

### 3.1 States

| State | Meaning | Persisted? |
|---|---|---|
| `SignedOut` | No identity, no jar, no caches for any student. Demo may be entered from here. | Yes (absence) |
| `Demo` | Fictional bundle identity; no jar, no network identity. | Demo marker only |
| `Restoring` | Boot: sealed jar + gate + identity present; session validity unknown until first fetch. Renders cache immediately with freshness stamps. | — |
| `Active` | Session authenticated this process (login or fetch succeeded); label→href map live in memory. | Jar sealed; map never |
| `Expired` | Session known dead (`SessionExpired` signalled); caches kept, stale-labelled; nudge shown. | Identity + caches; jar may be kept for Remember-Me [O] or dropped — §9 flag |
| `Authenticating` | One `AttemptPermit` in flight; form locked; exactly one POST will be sent. | Gate (in-flight) |
| `CaptchaChallenge` | Login page + captcha image fetched; solver tried once (08:20 rule) — confident calibrated answer pre-filled for review, else blank for manual entry. No credential submitted yet. | Challenge in memory only |
| `Cooldown { until }` | Credential-failure backoff running (gate-owned). Form visible, submit disabled with countdown. | Gate |
| `LockedOut { until? }` | ERP lockout signalled; unknown duration needs student confirmation exit. | Gate |
| `PasswordExpired` | ERP demands password change; login blocked until changed on ERP. | Gate flag |
| `Drift` | Login/session response unrecognised (ERP changed/maintenance). Cache kept, drift warning, no retry storm. | Warning only |

`Cooldown`/`LockedOut`/`PasswordExpired` are gate overlays on
`SignedOut`/`Expired`, not separate identities: the student may still
browse cache (if `Expired`) or demo is *not* offered as an escape from a
lockout on the same identity without full sign-out (§6).

### 3.2 Transitions (credential path)

1. `SignedOut|Expired` + student taps Sign in → pre-flight identifier check
   (warn-only, `auth.rs:484-496`) → fetch login page (GET, redirects
   unfollowed, cookies into jar) → `CaptchaChallenge` with image bytes
   (≤512 KiB cap, `http.rs:139`) + form fields as captured in Phase E.
   Fetching the challenge is **not** a credential attempt and does not
   consume budget; refreshing the captcha image is allowed but rate-shaped
   (one in flight, §4) because each refresh may rotate server-side
   challenge state [O]. The solver runs on the fetched image first —
   once for that image, max 1 auto attempt per login; low confidence /
   decline / uncalibrated (`AUTO_CAPTCHA_CALIBRATED = false` today)
   leaves the field blank for manual entry. A refresh does not reset
   the per-login auto budget into a farming loop.
2. `CaptchaChallenge` + student submits → `AttemptGate::begin(
   user_initiated = true, now)`; refusal (`AttemptInFlight` /
   `CoolingDown` / `LockedOut`) renders the typed reason, sends nothing.
   Permit granted → `Authenticating`, **one** form POST (`retry: false`,
   `http.rs:57-69`), password plaintext exists only in the request body
   buffer for the duration of the send.
3. Outcome recording is mandatory and by-value (`record_success` /
   `record_failure` / `abandon`, `auth.rs:380-441`):
   - Success (dashboard/menu recognised) → `Active`; build label→href map
     in memory (`pagespec.rs:18-27`); seal jar; reset gate budget.
   - `CaptchaWrong` → fresh challenge fetch, back to `CaptchaChallenge`
     with error copy; budget consumed, cooldown applies before next
     submit. If the wrong answer was the auto-filled one, auto-fill is
     disabled for the rest of this login session — the next entry is
     manual. Credentials are **not** resubmitted; password field is
     cleared or kept per §9 flag (default: kept in the form only, never
     persisted by this path).
   - `InvalidCredentials` → `SignedOut|Expired` + `Cooldown`; form returns
     for editing (`NextStep::FixCredentials`); unchanged credentials
     cannot be resubmitted by any automatic path, and manual resubmit
     waits out the cooldown.
   - `LockedOut` → `LockedOut` state; copy shows ERP-printed wait if any,
     else directs to ERP/office; exit only via elapsed wait or student
     confirmation (`auth.rs:443-454`).
   - `PasswordExpired` → `PasswordExpired`; only exit is change on ERP
     (Open ERP escape), then student-initiated sign-in.
   - `Network`/`Server` → back to `CaptchaChallenge` (fresh image; the old
     challenge may be dead server-side [O]) with `RetryLater` copy; no
     budget consumed — but the attempt *was* sent, so if the outcome is
     truly unknown (timeout after POST), treat as `abandon` semantics:
     base cooldown, because the ERP may have counted it (`auth.rs:374-388`
     reasoning). Distinguish "never sent" (DNS/connect failure before
     bytes left) from "sent, outcome unknown" in the transport result;
     only the former is budget-free.
   - `Drift` (unrecognised login response) → `Drift`; keep cache; suggest
     Open ERP; never guess-parse a success.
   - Student backs out mid-flight → `abandon` (base cooldown).
4. `Active` + any fetch signals expiry → `Expired`: discard label→href
   map, keep all caches, mark stale, nudge "session expired — tap to log
   in again" (`docs/PLAN.md:760-761`; ERP-MECHANICS §6). No automatic
   re-login, no credential replay, sync stops (circuit breaker across
   pull-to-refresh/periodic work, `docs/PLAN.md:776-782`).
5. Boot with identity+jar → `Restoring` → first user-visible fetch (or
   TTL-expired page fetch) resolves to `Active` or `Expired`. Boot itself
   sends nothing: no background session probe until the E23 gate passes.
   Gate restored + `recover_after_restart` before any sign-in UI enables
   submit.
6. Sign out from any state → §7 teardown → `SignedOut`. Sign-out is
   always available, including from `Cooldown`/`LockedOut`/`Drift`
   (every failure state has a non-replay exit, `auth.rs:119-121`), and
   signing out does **not** clear a lockout/cooldown gate for the same
   identity if they sign back in — gate state is per-identity persisted
   and survives sign-out, else sign-out becomes a budget-reset button.
   [I] Gate file is keyed by a hash of the identifier, never the raw
   identifier in a filename/log.

### 3.3 What the machine never does

- Never submits credentials without a permit; never holds two permits;
  never retries a login POST at transport level.
- Never sends the captcha anywhere: solving, when it happens, is the
  on-device solver only (08:20 rule, max 1 auto attempt per login,
  confident+calibrated pre-fill for student review, manual fallback);
  the image goes ERP → memory → screen, the answer (auto-filled and
  reviewed, or typed) → POST body only on the student's tap. Captcha
  image and answer are never persisted, logged, uploaded, or included
  in fixtures with real values. No retry/challenge-farming loop.
- Never persists discovered hrefs, session-encrypted paths, or form
  action URLs (`pagespec.rs:24-27`); they live in the in-memory map only.
- Never navigates to, resolves, or deep-links the excluded payment labels
  (`pagespec.rs:124-132` fail-closed matcher runs during menu discovery;
  a payment label appearing in a new section is still excluded).
- Never treats `Drift`/empty parse as success or as expiry — three
  distinct signals, three distinct states (`cache_guard` decides cache
  replacement separately, `rust/erp-proto/src/cache_guard.rs:100-157`).

---

## 4. Captcha flow UX — manual only now; auto uncalibrated/off [I]

Shipped behaviour (23 Dec 2026) is manual captcha only. The 22 Dec
08:20 auto-first design below (solver tries first once, §3) is future
work gated on calibration + enable bar + F22; the
student reviews/edits any pre-fill, and manual entry is always there.
Until calibration lands (`AUTO_CAPTCHA_CALIBRATED = false`) every
challenge is manual in practice — the UX must say so honestly, never
imply an auto answer is coming.

- **One screen**: identifier, password (show/hide toggle, no autofill
  save prompt until §9 decision), captcha image at readable size with
  refresh button, captcha answer field (autocapitalise/autocorrect off,
  appropriate keyboard once charset is measured [O]), Remember Me
  checkbox **only if** Phase E measures what it does — an unmeasured
  checkbox that silently extends custody is not shipped; until then the
  field is either omitted or sent exactly as the portal defaults [O,
  §9 flag].
- **Submit is one deliberate tap**; button disables and shows progress
  through `Authenticating`; double-tap cannot fan out (gate
  `AttemptInFlight` + UI lock, the `LoginScreen.kt:144-150` lesson).
- **Errors are specific and non-replaying**: wrong captcha ≠ wrong
  password ≠ locked ≠ expired password, each with its `NextStep` copy
  (§5). Cooldown shows a countdown and *why* ("too many attempts — wait
  0:42; this protects your ERP account from lockout"), never a bare
  spinner or generic "try again".
- **Accessibility**: captcha image has no alt-text shortcut (that would be
  the answer); provide zoom/enlarge and high-contrast rendering of the
  image as served, and the Open ERP
  WebView fallback as the accessible alternative path (E24;
  ERP-MECHANICS §5 option C — fallback only, never the presented normal
  flow). Screen-reader users must not be locked out of their own data:
  cache browsing + Open ERP remain available without solving a captcha.
- **Expiry nudge**: banner on stale screens, not a modal ambush;
  "Session expired — your data below is from <time>. Tap to log in
  again." Dismissible; data keeps rendering (ERP-MECHANICS §6).
- **Concurrent-session warning** [O]: if Phase E shows app login
  invalidates the portal session (or vice versa), sign-in copy warns
  before submit and the app never re-logins unprompted
  (`docs/PLAN.md:781-782`).
- **Disclaimer** on the form: unofficial app, not affiliated with
  MITAOE/MasterSoft, credentials sent only to
  `mitaoe.mastersofterp.in`, stored only on this phone (exact wording
  follows the §9 password-persistence decision; F16,
  `docs/PLAN.md:864-871`).
- **WebView fallback (E24)**: Open ERP in the guarded WebView
  (`features/erp/.../ErpPaymentGuard.kt`, 387 lines, actively blocks
  payment navigation — `docs/PLAN.md:583-589`); if the student logs in
  there, adopting WebView cookies into the jar goes through the existing
  host-pinned `syncFromWebView` (`ErpCookies.kt:956`) and is a
  student-initiated "use this session" action, never silent harvesting.
  Whether manual WebView navigation that could reach payment pages is
  ever allowed is a flagged decision (§9); payment guard stays on either
  way.

---

## 5. Error taxonomy → UI mapping

`FailureKind` (10) is the core taxonomy; Kotlin gets a narrow MITAOE
`ProblemKind` replacement for the legacy one (§2.4). Mapping is 1:1 and
total; `retryable` in UI terms means "student may start a new
user-initiated attempt after the stated condition", never auto-retry.

| FailureKind | NextStep | UI state / copy shape | Budget |
|---|---|---|---|
| `CaptchaRequired` | `ShowCaptcha` | Challenge screen (not an error) | No |
| `CaptchaWrong` | `ReenterCaptcha` | Fresh image, "captcha didn't match", cooldown countdown | **Yes** |
| `InvalidCredentials` | `FixCredentials` | Form + error, cooldown; identifier-format hint if pre-flight warned | **Yes** |
| `LockedOut` | `WaitForUnlock` | Locked screen, wait or office direction, Open ERP exit | **Yes** |
| `PasswordExpired` | `ChangePasswordOnErp` | Blocked screen, Open ERP to change | **Yes** |
| `SessionExpired` | `SignInAgain` | Stale-cache banner + nudge | No |
| `Drift` | `KeepCacheReportDrift` | Drift warning, cache kept, Open ERP | No |
| `Network` | `RetryLater` | Offline copy; distinguish never-sent vs outcome-unknown (§3.2.3) | No / abandon-cooldown if sent-unknown |
| `Server` | `RetryLater` | ERP-side failure copy | No (same unknown-outcome rule) |
| `Other` | `FixRequest` | Unexpected, flow id for support, no retry loop | No |

Source: `auth.rs:44-149`. Classification of raw ERP responses into
`ErpError` variants (which printed wording means lockout vs invalid vs
captcha-wrong) is Phase E capture work; until a wording is captured, an
unrecognised auth rejection classifies as `AuthenticationFailed` →
`InvalidCredentials` for budget purposes — unknown rejections must not
become a free replay channel (`auth.rs:161-164`).

---

## 6. Demo-mode separation, fail-closed [I]

Permanent form of the demo/real separation gate (§2.5; demo-only era over, 23 Dec):

1. **One identity at a time.** Entering demo from `SignedOut` only;
   entering real sign-in from demo first tears demo down (bundle files,
   demo caches) — demo data and real caches never coexist in one store,
   so no screen can render one under the other's identity.
2. **Boot postcondition, generalised.** `enforceDemoOnlyAtBoot` becomes:
   boot verifies exactly one of {signed-out, demo, real-identity} is
   restored, with jar/gate/caches consistent with it; any mixed state
   (real jar + demo marker, two identities' caches) fails closed —
   sign out the inconsistent identity, and if the postcondition cannot
   be established, do not publish the core (the `DemoGate.kt:27-51`
   pattern).
3. **Demo never touches the network identity**: no jar reads/writes, no
   gate consumption, no ERP fetch; demo sign-in constants never leave
   the device and the reserved-username guard (`session.rs:103-111`)
   stays, so typing the demo username into the real form cannot reach
   the ERP.
4. **Labelling**: every screen in demo carries the demo label (PLAN §3c);
   real mode carries freshness stamps instead. Play-review/screenshot
   path uses demo (F26) — screenshots must never show real student data.
5. **Sign-out from demo** removes demo account + offline sample data
   (existing copy, `AccountScreen.kt:132`); it must not delete a real
   identity's gate/cooldown state (§3.2.6).

---

## 7. Logout / teardown [I]

Clean teardown is local-only (no server account, no forwarding — §2.4).
Order matters; each step best-effort, final state always `SignedOut`
(the legacy ordering discipline, `session.rs:340-379`, minus server
steps):

1. Cancel in-flight sync/fetches; invalidate label→href map and any
   in-memory challenge/permit (permit abandoned into gate).
2. Best-effort ERP logout request **only if** Phase E captures a logout
   endpoint and it is a safe GET/form the portal itself uses [O];
   failure/offline never blocks local sign-out. Never guess a logout URL.
3. Clear cookie jar file + WebView cookie store (`ErpCookies.clear`,
   `:868`, incl. the WebView-marker case `:64-67` where Chromium may
   hold cookies from an earlier process).
4. Delete identity file, sealed password (if §9 enables saving), session
   file, per-student caches/pages, downloads/docs for that student,
   avatar/settings identity cluster (cf. backup warning,
   `app/res/xml/data_extraction_rules.xml` — settings identity fields
   must not survive sign-out on-device either).
5. **Keep**: attempt-gate budget/cooldown/lock state for that identity
   (§3.2.6), app preferences with no identity content, demo bundle.
6. Account-switch = full teardown of the previous identity before the
   new sign-in installs its jar (legacy lesson: activating a new jar
   before the account is saved flushes another student's cookies into
   the shared store, `session.rs:131-139`).
7. Verify postcondition (no jar, no identity, no caches) before
   rendering `SignedOut`; log outcome with flow id, never values.

---

## 8. Security invariants

1. **On-device custody only.** Password (if saved, §9), cookie jar,
   gate state, caches: this phone only. No server custody, no backend
   in v1 (`docs/PLAN.md:324-325`); MCP local-stdio first, hosted remote
   only via D3 with no-password-server-side-by-default
   (`docs/PLAN.md:663-688`). Nothing credential-adjacent is sent anywhere
   except the ERP login POST itself.
2. **Sealed at rest, no plaintext fallback.** Jar: Keystore AES-GCM
   (`ErpCookies.kt:40-45`). Password, if the §9 decision allows saving:
   same sealing, opt-in, default not saved, plaintext only transiently
   in memory during the POST (ERP-MECHANICS §1.11), backup-excluded.
   Keystore-unavailable ≠ wrong-key: keep sealed material and retry,
   never delete-or-downgrade (`ErpCookies.kt:16-27`;
   `store/account.rs:222-268` shape).
3. **Host pinning.** Cookies only from/to `mitaoe.mastersofterp.in`:
   a `Domain` naming the host or its immediate parent
   (`mastersofterp.in`) is stored host-only and served only to the
   ERP host, never to the parent or a sibling tenant;
   sibling-tenant/child/foreign domains are rejected. (The Android
   scaffold jar and WebView mirror still reject the parent outright
   — §2.3 divergence, alignment open.) All ERP requests https-only,
   system CAs, cleartext
   refused (`app/res/xml/network_security_config.xml`); no bundled CA
   without explicit sourced addition. Redirects never followed silently;
   a redirect off-host is drift, not a hop to follow.
4. **No secrets in logs/debug/fixtures.** `Request`/`Response` Debug
   redacted (`http.rs:89-127`, `:195-204`); `ErpError` payloads carry no
   password/cookie/token (`error.rs:5-6`); discovered hrefs never
   logged/persisted (`pagespec.rs:24-27`); fixture protocol is structural
   rebuild, originals never enter the repo (`docs/PLAN.md:787-807`, F25).
5. **One attempt = one POST, user-initiated, gated.** §3; backoff +
   circuit breaker across sync/pull-to-refresh/periodic work; auth
   failure disables automatic attempts until the student intervenes
   (`docs/PLAN.md:774-782`).
6. **Backup exclusion.** Jar, sealed password, gate, caches excluded
   from cloud backup/device transfer; current rules are include-only
   `settings.json` (`app/res/xml/backup_rules.xml`,
   `data_extraction_rules.xml`) — Phase F re-audits that `settings.json`
   carries no credential/session material and flags the identity-fields
   question (§9) rather than silently inheriting it.
7. **Payment surface absence is an auth invariant too**: menu discovery
   excludes payment labels fail-closed (`pagespec.rs:132-221`), WebView
   payment guard stays (`ErpPaymentGuard.kt`), no deep link to payment
   pages from any screen incl. fees (`docs/PLAN.md:580-589`), stage-4
   security audit verifies no pay surface exists
   (`docs/PLAN.md:1131-1136`).
8. **Developer surfaces** stay debuggable-gated (F26); no credential,
   cookie, or href display in developer/inspect tooling in release.
9. **Politeness as security**: serial fetches, TTL-bound, dashboard-first,
   no probing (ERP-MECHANICS §7) — lockout avoidance is an auth-safety
   property, not just courtesy.

---

## 9. Open decisions flagged for Kunal (flag-only, none decided here)

From `docs/COORDINATION.md:217-255` plus Phase-F-specific flags. Defaults
below are the *safe interim* the design assumes until decided; they do
not settle the decision.

| # | Decision | Interim safe default in this design | Gate |
|---|---|---|---|
| F-D1 | **Password persistence**: save sealed password for prefill (opt-in) vs never save vs Android Credential Manager | Never save; type each fresh login. Prefill, if ever, is sealed on-device only (§8.2) and submission stays user-initiated with captcha | Before real login ships |
| F-D2 | **Biometric gate** for credential use / app unlock (COORDINATION register) | No gate; no saved credential to gate | Phase F, before real login |
| F-D3 | **Remember Me**: send the portal checkbox, omit it, or mirror as app setting — pending §1 [O] measurement of its effect | Omit / portal default; no unmeasured custody extension | Phase E measurement |
| F-D4 | **Jar retention on expiry**: keep sealed jar in `Expired` (Remember-Me may revive) vs drop on expiry signal | Keep sealed, host-pinned, TTL-capped (§2.3); drop on sign-out/password-expired | Phase E measurement |
| F-D5 | **Password field retention** after `CaptchaWrong` (keep typed vs clear) | Keep in-form only, never persisted; clear on `InvalidCredentials` | Phase F UX |
| F-D6 | **WebView manual navigation** that could reach payment pages; generic portal link on fees (COORDINATION; PLAN §4d) | Payment guard on; no portal/pay link on fees | Before real login / v1 freeze |
| F-D7 | **Backup / data extraction** incl. `settings.json` identity fields (COORDINATION) | Credential/session material excluded regardless; identity-fields question untouched | Before real login; re-audit Phase 1 |
| D1 | **SETTLED leave-as-is (Kunal, 23 Dec 2026 01:25 IST)** — not pending | Legacy auth code reference-only (§2.4) | Settled — no gate |
| D2 | Name/trademark + distribution (PLAN §7) | Disclaimer copy names current app name only | Before Play upload |
| D3 | MCP hosting / credential custody (PLAN §4e) | No server custody; local only | Before remote MCP |
| — | themes, Wrapped, font, Play in-app update, crate naming, signing/ABI, icon variants, lifecycle L1–L10 (targetSdk settled pinned 37) | Untouched by Phase F | Per register |

Also measurement-gated, not preference-gated: background sync / widgets /
inbox (E21–E23) unlock only on measured session ≥ ~24 h + captcha-free
refresh + known lockout + safe concurrent-session behaviour
(`docs/PLAN.md:767-772`); silent re-login, if ever, is a new Kunal
decision with those numbers, capped at one gated attempt.

---

## 10. Reusable vs replace — summary

**Reuse as-is (clean MITAOE code):**

- `erp-proto::auth` taxonomy + `AttemptGate` + backoff + identifier check
  (`auth.rs`, 783 lines, 12 tests) — Phase F wires a consumer, does not
  redesign it.
- `erp-proto::error` / `http` shapes + caps + redacted Debug
  (`error.rs` 97, `http.rs` 289 lines).
- `erp-proto::pagespec` registry, menu vocabulary, payment exclusion,
  disabled `HOSTEL_FEES` (`pagespec.rs`, 1,556 lines, 26 specs).
- Android cookie jar custody + host pinning + WebView mirror
  (`ErpCookies.kt`, 1,022 lines, 20 tests) — rename file/object when the
  clean core lands; behaviour carries.
- Demo bundle + reserved-username guard + fail-closed boot pattern +
  per-screen demo labels (§2.5).
- Design-language login composition (cookie badge, callouts, banners) in
  `LoginScreen.kt` / `design/` — screens written clean in that language
  (PLAN §6, `docs/PLAN.md:809-835`); `features/login` target is
  write-clean with captcha UX, OTP/invite dropped (`docs/PLAN.md:301`).

**Replace / delete (legacy ERP-specific):**

- `page-proto` login machine + legacy captcha solver + OTP — delete
  with crate (F17). The new `erp-proto` solver is separate clean code
  under the 08:20 bounds, not a carry-over.
- `page-client` auth/session/sync (`client/auth.rs` 979, `session.rs`
  1,021 lines) — `erp-client` written clean: transport shape inspired,
  auth written for MasterSoft captcha (auto-first/manual-fallback,
  08:20 rule) (`docs/PLAN.md` §2c).
- `mmate-core` session orchestration: silent relogin, OTP prompts,
  server/Backup/forwarding sign-out, identifier upper-casing (§2.4).
- `mmate-domain` `SignIn::NeedsOtp`, `ProblemKind` ERP/OTP/invite
  variants, invite/session-phase machinery
  (`foundations/session_phase.rs`, 542 lines) — narrow MITAOE types.
- `"erp_login"` pause scope and other rename residue
  (`LoginScreen.kt:81`); `features/erp` name (WebView escape hatch
  itself is kept, written clean small, `docs/PLAN.md:303`).

**Write new in Phase F:**

- `erp-client` login dance (challenge fetch → solver once → student
  review/manual → one POST → outcome classification) over captured
  mechanics; session restore + label→href discovery; expiry detection
  per captured signal. (Crate + seams 22 Dec; enabled real login
  with manual captcha landed 23 Dec; calibration does not exist.)
- Clean-core session orchestration implementing §3 (states, gate
  persistence per identity, teardown §7, demo separation §6).
- Kotlin captcha login form + cooldown/lockout/expiry/drift screens +
  narrowed `ProblemKind` mapping (§5).
- FFI surface for the above in `mmate-ffi` (MITAOE types only,
  `docs/PLAN.md:349`).

---

## 11. Test plan (fixtures only, no real credentials)

All tests run offline against invented fixtures; **no test ever logs into
the real ERP, and no real credential, cookie, captcha answer, or
encrypted href appears in any fixture** (F25 protocol,
`docs/PLAN.md:787-807`). Login-sequence fixtures are structural rebuilds
from Phase E capture: invented identifier, invented captcha text/image,
placeholder hrefs.

1. **Gate/taxonomy (exists, keep green)**: `auth.rs` 12 tests — total
   classification, no-replay, backoff shape, one-permit, cooldown
   escalation, lockout exits, restart recovery, cross-gate permit
   rejection, forged persisted gate-id, identifier warnings
   (`auth.rs:522-783`). Add: gate persistence round-trip per identity;
   sign-out does not reset budget.
2. **Login machine (new, sans-I/O)**: scripted transport feeding fixture
   responses — success, captcha-wrong, invalid, locked (known/unknown
   wait), password-expired, drift (maintenance page), network
   never-sent vs sent-unknown, redirect off-host, oversized captcha
   image (>512 KiB rejected while streaming). Assert: exactly one POST
   per permit, no transport retry, outcome recorded exactly once,
   password absent from every error/log/debug string.
3. **Session restore/expiry**: sealed-jar restore → `Restoring` → fixture
   fetch success (`Active`, map built, payment labels excluded) and
   expiry signal (`Expired`, map discarded, caches untouched,
   `cache_guard` keeps good data). Concurrent-session warning path if
   Phase E finds invalidation.
4. **Cookie custody (exists, extend)**: `ErpCookiesTest` 20 tests —
   host pinning, parent-domain handling (accepted host-only in the
   Rust jar, still rejected in the Android scaffold — §2.3),
   sibling rejection, sealing/no-plaintext,
   unavailable-vs-wrong-key, WebView mirror pin, clear incl. marker.
   Add: jar retention/drop per F-D4 outcome; expiry TTL bound.
5. **Demo separation**: boot with mixed demo+real state fails closed;
   demo entry/exit never reads jar/gate; reserved username never reaches
   transport; every screen shows demo label in demo (screenshot/UI
   test), freshness stamp in real mode.
6. **Teardown**: sign-out from each state (`Active`, `Expired`,
   `Cooldown`, `LockedOut`, `Drift`, mid-`Authenticating`) leaves no
   jar/identity/cache/WebView cookies, keeps gate budget, renders
   `SignedOut`; account switch never mixes jars.
7. **UI**: captcha form states (challenge, submitting, wrong-captcha
   fresh image, cooldown countdown, locked, password-expired, drift),
   double-tap single submission, accessibility (zoom, TalkBack labels,
   Open ERP alternative), disclaimer copy matches behaviour.
8. **Absence/bounds audits** (PLAN §9 stage 4): grep proves no legacy
   ERP captcha solver / 40-attempt loop (the new solver's bounds —
   1 auto attempt per login, calibration gate, manual fallback — are
   test-pinned instead), no OTP/invite/Gmail-forwarding, no payment
   surface/pay link/payment deep link, no `erp` strings outside
   licence/history; secret scan (gitleaks) over history clean.
9. **Device pass** (package J, `docs/PLAN.md:1029`): friend's phone,
   student-present, own login typed by the student — cold start,
   restore, expiry nudge, WebView escape hatch, offline relaunch on
   cache. This is verification with consent, not agent login.

Exit criteria inherit PLAN §9 testing phase: 5 loops, final 2 clean,
stage counts recorded (`docs/PLAN.md:1106-1154`).

---

## 12. Sequencing note

Phase F is blocked on E (recon remainder) for mechanics and on captcha
calibration samples for auto-fill, not for design:
the machine, taxonomy, gate, custody and UX above are buildable and
testable against fixtures now; only the login dance's field names, POST
shape, expiry/lockout wording classification, and Remember-Me handling
wait for capture. Building F before E's measurements land must not
harden any [O] item into an assumption — builders stay `ReconPending`
until their mechanics are verified, one page at a time
(ERP-MECHANICS §8.4).
