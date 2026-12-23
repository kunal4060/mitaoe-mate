# MITAOE Mate — Absence audit (PLAN §9 package C)

> **Current truth (23 Dec 2026):** real ERP login is enabled
> (`REAL_ERP_LOGIN_ENABLED = true`) with **manual captcha only**;
> auto-captcha is uncalibrated/off; real-ERP wiring is in progress on the
> `wiring-real-erp` branch (fetch / sweep / term discovery / owner stamp
> wired locally, push pending); demo stays separate and labelled;
> **payment never, fees read-only**. Demo-only / hard-disabled wording
> below is the dated audit state, not current truth.
> **SDK levels (23 Dec 2026):** `app/module.yaml` pins `minSdk: 28`,
> `targetSdk: 37` and `compileSdk` 37.1 (`apiLevel: 37` +
> `minorApiLevel: 1`) explicitly — the "targetSdk unset" findings below
> (§4, verdict table, §7) are the dated 22 Dec audit state, superseded.
> **D1 (23 Dec 2026): settled leave-as-is** (Kunal, 01:25 IST) — every
> "D1 delete-vs-freeze pending" line below is dated history, not a call owed.

Read-only audit, 22 Dec 2026. Scope: PLAN.md §9 package C (`docs/PLAN.md:1020`),
the permissions absence list (`docs/PLAN.md:1083-1095`) and the never-carry-over
list (`docs/PLAN.md:887-897`). **No code was deleted or changed for this audit;
push/CI were not run.** Decisions named below as Kunal's (Play in-app-update
keep-or-remove, D1 delete-vs-freeze, targetSdk value) are reported, not decided.

Method: grep + file reads over the tree excluding `build/` and `rust/target/`.
Line counts are text lines in `.kt`/`.rs` files (tests included) at audit time;
the tree churns under parallel work (1,247 files at first count, 1,248 minutes
later), so re-count before quoting. "Present" below distinguishes three states
that PLAN's shorthand tends to merge: **(a)** in the tree, **(b)** compiled into
the default (local-only, demo) build, **(c)** reachable by a user.

Payment rule, noted wherever relevant: **fees are read-only display only; no
payment in app or MCP** (PLAN §4d). Current code honours it — see §6.

## Verdict summary

| Item (package C) | In tree? | In default build? | Reachable? |
|---|---|---|---|
| Invite gate | **Yes** (legacy Rust) | Types/stub only; real gate feature-gated off | No — shell renders a "no invite codes" empty state |
| Consent / handover / account machinery | **Yes** (legacy Rust + FFI types) | Stub + inert types; real modules feature-gated off | No consent/handover UI in Kotlin; account screen is demo-only |
| Firebase Messaging | **No** | No | No |
| Play in-app-update | **Yes, wired** | Yes | Yes (quiet on sideload/debug) — keep-or-remove is Kunal's open decision |
| Developer module | Yes | **Compiled into release too** | Screens debuggable-gated at runtime; Activity/Sync-history deliberately ungated |
| Permissions | 9 held + 1 `tools:node="remove"` + 1 merged (`WAKE_LOCK`) | — | MVP needs only `INTERNET` per PLAN; 8 held permissions serve post-v1/opt-in features |
| targetSdk | **Unset** | — | Flagged, not decided (§4) |
| Legacy ERP/server/remote/OTP/Gmail | **Yes, large** | Partly (see §5) | Demo-gated in Kotlin; OTP/Gmail compiled unconditionally in Rust |

---

## 1. Invite gate, consent/account machinery, Firebase Messaging

### 1a. Invite gate — present in legacy Rust, inert in the default build

- Kotlin shell explicitly neutralises it: `shell/src/mitaoemate/App.kt:199-205`
  renders "MITAOE Mate doesn't use invite codes…" if the phase ever surfaces.
  There is no invite-code entry UI anywhere in Kotlin.
- But the machinery is still in the tree:
  - `AppPhase.InviteGate` is a live domain type:
    `rust/mmate-domain/src/foundations/session_phase.rs:54` (transitions at
    `:157-164`, tests at `:448-525`). It reaches Kotlin through the generated
    FFI bindings (`shell/src/mitaoemate/App.kt:16` imports `mitaoemate.core.AppPhase`).
  - The real gate is `rust/mmate-core/src/remote/access.rs:1-14` — global
    `invite_only` + per-feature `server_invite_only`, fail-closed on fresh
    installs, live unlock via Convex `access:check`; it also carries a fallback
    Discord invite URL constant (`access.rs:39`, value not reproduced here).
  - Shell state still carries the fields: `inviteMessage = null` and
    `discordUrl = null` in the boot view (`core/src/mitaoemate/data/AppStore.kt:404-405`,
    commented at `:320`); a test fixture sets both
    (`core/test/mitaoemate/data/AppStoreBootFailedTest.kt:158-159`).
- Why it is inert today: `remote/access.rs` compiles only behind the
  off-by-default `remote-server` Cargo feature
  (`rust/mmate-core/src/remote.rs:13-38` gates every real remote module;
  `rust/mmate-core/Cargo.toml:14-15` `default = []`). Without the feature, the
  stub in `rust/mmate-core/src/remote/stub.rs:1-11` answers instead — no server
  URL read, nothing sent. `MMATE_SERVER_URL` is read only inside the gated
  module (`rust/mmate-core/src/remote/edge.rs:16`) and is explicitly unset in
  builds (`mise.toml:86`, `mise.toml:120`,
  `.github/workflows/android-build.yml:96`).
- **Verdict:** not absent — frozen + stubbed. Absence is only achieved when
  Phase B excision removes `remote/access.rs`, the `InviteGate` phase and the
  `inviteMessage`/`discordUrl` shell fields (or D1 freezes them out of tree).

### 1b. Consent / handover / account machinery — same shape, plus inert types in the default build

- Real modules, all `remote-server`-gated (`rust/mmate-core/src/remote.rs:13-38`):
  `remote/consent.rs`, `remote/handover.rs`, `remote/keys.rs`,
  `remote/backend.rs`, `remote/forwarding.rs`, `remote/server.rs`,
  `remote/backup.rs`, `remote/account_proof.rs`, `remote/regno.rs`,
  `remote/route.rs`, `remote/config.rs`, `remote/edge.rs`, `remote/plugins.rs`
  (35 files / 23,631 `.rs` lines under `rust/mmate-core/src/remote/`, stub
  included; stub alone is 1,699 lines, `remote/stub.rs`).
- The stub is fail-closed: "consent to send anything to a server is always
  denied" (`rust/mmate-core/src/remote/stub.rs:1-11`).
- FFI credential-custody exports (cookie/regno consent, session handover,
  connected-app keys, server account/vault/password) are likewise gated:
  `rust/mmate-ffi/src/remote.rs:1-7` and the `#[cfg(feature = "remote-server")]`
  imports/exports at `remote.rs:13-29,50-61,183-396`;
  `rust/mmate-ffi/Cargo.toml:17,23` (`default = []`).
- **However, the domain types are compiled unconditionally.**
  `rust/mmate-domain/Cargo.toml:16` defines `remote-server = []` (an empty
  feature — by design, per its comment, "Rust types stay compiled for
  mmate-core's inert stub; only BoltFFI export is gated"), and
  `rust/mmate-domain/src/lib.rs:19-34` unconditionally declares `account`,
  `biometric_job`, `client_config`, `forwarding`, `gmail`, `server`, `backup`
  among its 16 modules. Sizes: `forwarding.rs`+`forwarding/` 2,403 lines,
  `client_config.rs` 2,688, `server.rs` 298, `gmail.rs` 258, `backup.rs` 151,
  `account.rs` 75, `biometric_job.rs` 32. So consent/handover/server *types*
  ship in the default `.so` even though no behaviour does.
- Kotlin side: no consent/handover UI exists. The only Kotlin hits for
  "consent"/"handover" are unrelated: Gmail OAuth comment
  (`core/src@android/mitaoemate/host/AndroidSystemPort.kt:26`), Assistant
  consent in backup-rules XML (`app/res/xml/data_extraction_rules.xml:27`), and
  forced-update consent comments (`shell/src/mitaoemate/App.kt:121,141`).
- Account: `features/account` still exists but is now a demo-only screen —
  2 files, 1 `.kt`, 184 lines (`features/account/src/mitaoemate/features/account/AccountScreen.kt:38-45`,
  "ERP login is hard-disabled"; sign-out only, no backup/connected-apps/handover).
  It is still wired into the build: `project.yaml:7`,
  `shell/module.yaml:18` (`//features/account: exported`). PLAN §2b says
  "Drop — never carried over"; current state is a reduced placeholder, not absence.
- **Verdict:** behaviour absent in default build, machinery present in tree,
  types present in binary. Same excision dependency as 1a.

### 1c. Firebase Messaging — genuinely absent

- Zero `google-services.json`, zero files/dirs named `*firebase*`, zero
  `FirebaseMessaging` references in code/config (grep over
  `app core design shell features themes widgets scripts rust mise.toml project.yaml`,
  excluding `build/`, `rust/target/`, `docs/`).
- The single "firebase" hit in the whole tree outside `docs/` is a stale doc
  line: `rust/ARCHITECTURE.md:153` ("local Firebase/signing configs if secrets
  are…") — documentation residue, no dependency, no service in the manifest.
- No Firebase dependency in any of the 30 `module.yaml` files; the only
  manifest (`app/src/AndroidManifest.xml`) declares no FCM service.
  `POST_NOTIFICATIONS` (manifest `:18`) serves local notifications only (§4).
- **Verdict:** absent. Only cleanup candidate is the `rust/ARCHITECTURE.md:153`
  line, whenever that doc is next touched.

## 2. Play in-app-update — present and wired (decision pending, report only)

- Dependency: `com.google.android.play:app-update:2.1.0`
  (`app/module.yaml:7`) plus direct `play-services-tasks:18.0.2`
  (`app/module.yaml:13`).
- Implementation: `app/src/mitaoemate/PlayUpdate.kt`, 231 lines — flexible +
  immediate flows, priority ladder 0–5 (nothing / pill / flexible dialog /
  immediate / blocked screen) documented at `PlayUpdate.kt:32-38`; non-Play
  installs (debug, sideload) "get an error or 'not available' and stop quietly".
- Wiring: checked once per process from `app/src/mitaoemate/MainActivity.kt:159`,
  resumed at `MainActivity.kt:582`; pill/blocked state surfaced via
  `app/src/mitaoemate/AndroidHostAppActions.kt:52,73,97-157` and
  `app/src/mitaoemate/MitaoemateApp.kt:25`. A developer preview mode exists
  (`PlayUpdate.kt:45`).
- Distinct from Play update, and an excision candidate regardless: the
  **remote forced-update** machinery driven by server client-config
  (`shell/src/mitaoemate/App.kt:148,174-178,227-232`,
  `core/src/mitaoemate/platform/RemoteConfigUrl.kt:86` `isTrustedUpdateUrl`,
  `shell/src/mitaoemate/UpdateRequired.kt`). That is legacy server wiring (§5),
  not Play's library.
- **Verdict:** present today, exactly as PLAN §7/§9 states
  (`docs/PLAN.md:890-893,1092-1095`). Keep-or-remove remains **Kunal's open
  decision** — not decided here. Note for that decision: if distribution is
  sideload/closed-track, PLAN prices a sideload update check in package K to
  replace it; removing the library is a small, contained change
  (1 file + 2 deps + the `AndroidHostAppActions`/`MainActivity` hooks), keeping
  it costs nothing until a Play listing exists but ships dead code on sideload.

## 3. Developer module — debuggable-gated at runtime, but compiled into release

- Gate: `DeveloperGate` in
  `features/developer/src/mitaoemate/features/developer/DeveloperPlatform.kt:46-69`
  renders content only when `isDebugBuild()`, else a "Developer tools are
  debug-only" empty state and clears the persisted unlock + Inspect-traffic
  flags. Android actual reads `ApplicationInfo.FLAG_DEBUGGABLE`
  (`features/developer/src@android/mitaoemate/features/developer/DeveloperAndroid.kt:26-29`).
- Gated screens: Developer (`DeveloperScreen.kt:77`), Inspector
  (`InspectorScreen.kt:51`), Flow (`FlowScreen.kt:65`). Log sharing re-checks
  independently (`ShareLogs.kt:22-28`). Entry points are also gated: the 7-tap
  unlock returns null in release (`shell/src/mitaoemate/MoreScreen.kt:285-295`),
  the Settings link requires debuggable + unlocked
  (`features/settings/src/mitaoemate/features/settings/SettingsScreen.kt:401,410`),
  developer screens are excluded from tabs/external opens
  (`shell/src/mitaoemate/Features.kt:49-67,103-112`).
- Defence in depth in Rust: every `dev_*` entry point calls
  `require_debuggable` (`rust/mmate-core/src/dev.rs:49-54`; 10 call sites at
  `dev.rs:121,161,232,260,279,301,344,407,427,441`), and the debuggable flag
  itself comes from the platform (`core/src@android/mitaoemate/data/AppCore.android.kt:83-90,114`).
  Related debug-only surfaces: `BackgroundSync.registerDebugTrigger`
  (`app/src/mitaoemate/BackgroundSync.kt:163`) and the state dump
  (`core/src@android/mitaoemate/observability/StateDump.kt:29`), both
  `FLAG_DEBUGGABLE`-checked.
- **But it ships in release.** The module is unconditional in the build graph:
  `project.yaml:12`, `shell/module.yaml:19` (`//features/developer: exported`),
  no build-variant exclusion anywhere; the shell routes to it unconditionally
  (`shell/src/mitaoemate/Shell.kt:548-565`). Size: 19 files, 18 `.kt`,
  2,844 `.kt` lines. The code says so itself:
  `DeveloperPlatform.kt:36-38` — "This module cannot simply be dropped from
  release yet: it also houses the user-facing Activity/Sync-history screens
  the shell imports unconditionally."
- Deliberately ungated parts (user-facing, by design): Activity
  (`ActivitySheet.kt:50,77`) and Sync-history, whose header states it is
  "deliberately NOT behind DeveloperGate… shows only background-sync run
  summaries, never raw log lines" (`SyncHistoryScreen.kt:26-32`); its
  Inspector "Details" link hides in release (`RunDetails.kt:89-90`).
- **Verdict:** PLAN §2b's wording is accurate — "compiled in but
  debuggable-gated (not literally absent from the release binary)". Runtime
  gating is thorough (UI + entry points + Rust core); binary absence would
  require splitting Activity/Sync-history out of the module first. That split
  is the Phase B/C follow-up if release-absence is wanted; not done here.

## 4. Permissions audit

One manifest in the tree: `app/src/AndroidManifest.xml`. It declares
**8 held `<uses-permission>` entries + 1 `tools:node="remove"` entry**
(9 + 1 at audit time; `WRITE_EXTERNAL_STORAGE` was dropped 23 Dec 2026 —
see its row below — and the table's manifest line refs predate that
five-line shift).
`WAKE_LOCK` is not declared in source but is merged in by WorkManager
(manifest comment `:26-28`; dependency `androidx.work:work-runtime:2.12.0`,
`app/module.yaml:27`) — so the merged manifest holds **9** permissions.
No merged manifest exists in `build/` to verify against; the merged set should
be confirmed from the first release APK/AAB (`aapt2 dump permissions`) before
any Play declaration. The two `android:permission="…BIND_…"` attributes
(manifest `:179` `BIND_APP_FUNCTION_SERVICE`, `:212` `BIND_QUICK_SETTINGS_TILE`)
are service-protection permissions, not permissions the app holds.

PLAN's MVP line: "`INTERNET` is the one permission the MVP does need"
(`docs/PLAN.md:1088-1089`). Against that:

| Permission | Manifest | What uses it today (evidence) | MVP? | Recommendation |
|---|---|---|---|---|
| `INTERNET` | `:3` | ERP/public fetches — the app's purpose | **Yes** | **Keep.** The one MVP permission. |
| `ACCESS_NETWORK_STATE` | `:8` | `ConnectivityManager.activeNetwork`/`getNetworkCapabilities` (`core/src@android/mitaoemate/host/AndroidSystemPort.kt:47-49`), default-proxy read (`AndroidHttp.kt:109`), Developer HttpEngine (`AndroidHttpEngine.kt:57-64`, developer-only) | No, per PLAN | **Remove with code change, or keep with written justification.** Manifest comment (`:4-7`) warns `connectivity()` throws `SecurityException` unwrapped without it — so this is not a manifest-only deletion: the connectivity check must be dropped or guarded in the clean core, and HttpEngine is developer-only. If the clean core keeps a validated-internet check, keeping this normal (non-dangerous) permission is defensible, but it is then a stated deviation from PLAN's INTERNET-only line. |
| `WRITE_EXTERNAL_STORAGE` (`maxSdkVersion=28`) | `:13` | Public Downloads folder on API 28 only; never requested at runtime; fallback to app-external Downloads (`core/src@android/mitaoemate/data/Downloads.android.kt:227,578`) | No | **Remove.** `minSdk` is 28 (`app/module.yaml:35`), so this covers exactly one API level, is never requested (works only if the student grants Storage manually in Settings), and a fallback already exists. Manifest comment (`:9-12`) itself calls request-vs-drop undecided; audit recommendation is drop. **Done 23 Dec 2026:** declaration and comment removed; API 28 default folder is the app's own external Downloads (internal fallback), `list()` no longer permission-gated, public root dropped from the download/managed roots. |
| `POST_NOTIFICATIONS` | `:18` | Live updates (`app/src/mitaoemate/LiveUpdates.kt:87`), legacy change notifications (`BackgroundSync.kt:231`), runtime request in Settings (`features/settings/src@android/…/SettingsAndroid.kt:43`) | No | **Remove for MVP, re-add with the feature.** Both consumers are post-v1/gated (PLAN E21–E23: inbox/widgets/background sync) and default off (`core/src/mitaoemate/data/AppStore.kt:364-366`); the background worker skips unconditionally (`BackgroundSync.kt:58,382-390`). |
| `POST_PROMOTED_NOTIFICATIONS` | `:20` | Android 16+ promoted ongoing ("live update") notifications (`LiveUpdates.kt:81-87`, `supported()` = SDK ≥ 36) | No | **Remove for MVP.** Sole consumer is the same gated live-updates feature. |
| `RECEIVE_BOOT_COMPLETED` | `:25` | `LiveUpdateReceiver` re-arms live-update/class-mode alarms after reboot (`app/src/AndroidManifest.xml:165-172`) | No | **Remove for MVP — with a caveat.** WorkManager merges this same permission (manifest comment `:21-24`), so deleting the declaration alone changes nothing in the merged manifest until WorkManager goes; then boot re-arming must be re-declared deliberately if live updates return. Verify in merged manifest. |
| `ACCESS_NOTIFICATION_POLICY` | `:27` | Class-mode Do Not Disturb rule (`app/src/mitaoemate/ClassMode.kt:81,249-314`) | No | **Remove for MVP.** Opt-in class-mode is not in the read-all MVP (defaults off, `AppStore.kt:366`); DND access is exactly the kind of declaration PLAN's absence list names. Re-add only with the feature + Play declaration. |
| `READ_CALENDAR` | `:29` | Calendar sync (`app/src/mitaoemate/CalendarSync.kt:81`, `granted()` `:87`) | No | **Remove for MVP.** Dangerous permission, heavy Play declaration; calendar sync is opt-in, defaults off (`AppStore.kt:368`), not MVP. |
| `WRITE_CALENDAR` | `:30` | Same as above (`CalendarSync.kt:81`) | No | **Remove for MVP.** Same justification; the pair returns together only if calendar sync ships. |
| `FOREGROUND_SERVICE` | `:34` `tools:node="remove"` | Not held — strips WorkManager's merged declaration; no worker runs in foreground (manifest `:31-33,173-174`) | n/a | **Keep the remove entry** while WorkManager is a dependency; delete the entry only when WorkManager itself goes. Do not ever declare it for real without PLAN-level justification. |
| `WAKE_LOCK` (merged, not in source) | comment `:33` | WorkManager jobs | No | **Remove by removing WorkManager**, or justify in writing. Its only app job, `SyncWorker`, "skips unconditionally… never touches the network" (`BackgroundSync.kt:382-390`) — it exists to absorb legacy schedules. If WorkManager stays for that absorption, `WAKE_LOCK` (and merged `RECEIVE_BOOT_COMPLETED`) stay with it; that trade should be explicit, with a date to drop the library. |

Net MVP target if recommendations are taken: **`INTERNET` only**
(+ optionally `ACCESS_NETWORK_STATE` if the connectivity check survives the
clean core, as a written deviation). Every removal above is coupled to
removing/gating its consumer feature in Phase B — none was a safe
manifest-only edit except `WRITE_EXTERNAL_STORAGE`, removed 23 Dec 2026
with its API 28 fallback ungated (see its row above).

**targetSdk: unset — flagged, not decided.** `app/module.yaml:31-37` sets
`applicationId`, `minSdk: 28` and `compileSdk` (37.1) but no `targetSdk`;
grep finds no `targetSdk` in any `*.yaml`/`*.toml`/`*.yml` config (only
comments: `app/res/xml/data_extraction_rules.xml:2-3`,
`app/src/AndroidManifest.xml:38`). Consequences already noted in-tree:
data-extraction rules only bite at targetSdk ≥ 31, and Play enforces a recent
target API (PLAN §9 release checklist, `docs/PLAN.md:1098-1103`, package L).
The value is a release-engineering decision for Kunal/package L.

**Current truth (23 Dec 2026), superseding the dated finding above:**
`app/module.yaml` now pins all three levels explicitly — `minSdk: 28`
(:37), `targetSdk: 37` (:41, what APK #78 shipped) and `compileSdk`
37.1 (`apiLevel: 37` + `minorApiLevel: 1`, :44-46) — so no toolchain
default is relied on, and at targetSdk 37 (≥ 31) the Android 12+
data-extraction rules in `app/res/xml/data_extraction_rules.xml` do
apply. The paragraph above stands as the 22 Dec audit record.

## 5. Legacy ERP / server / remote / OTP / Gmail inventory (Phase B excision candidates)

Nothing below was deleted. D1 (delete vs freeze-as-reference for the 8 server
crates) is **Kunal's decision** (PLAN §2c); this section is inventory +
recommendation only. Recommendation, aligning with PLAN: **delete** — upstream
Vitap Mate remains readable in its own repo for inspiration, and every frozen
crate still costs CI time today (`.github/workflows/rust-check.yml:64,66`
clippy/test `--workspace`, plus the dedicated `remote-server` job
`rust-check.yml:146-186`).

### 5a. Rust crates — 17 workspace members (`rust/Cargo.toml:5`)

**8 server crates (D1 gate)** — 68 `.rs` files, 28,457 `.rs` lines total:

| Crate | Files (all / `.rs`) | `.rs` lines | Path deps | In default phone build? |
|---|---|---|---|---|
| `convex-client` | 13 / 12 | 6,841 | — | No — optional, `remote-server` only (`mmate-core/Cargo.toml:15,20`) |
| `erp-mcp` | 10 / 8 | 6,941 | erp-analytics, page-client, mmate-server | No |
| `erp-engine` | 13 / 11 | 3,588 | page-client, mmate-server, mmate-shared, erp-mcp | No |
| `page-proof` | 33 / 16 | 3,788 | page-proto | No — optional behind `proof` (`mmate-core/Cargo.toml:17,30`); dev-dep with `fake-erp` (`:52`) |
| `backup-proto` | 7 / 5 | 2,957 | page-proto, erp-analytics | No — optional, `remote-server` only (`mmate-core/Cargo.toml:21`) |
| `erp-verifier` | 8 / 7 | 2,265 | page-client, mmate-server, mmate-shared, page-proof | No |
| `mmate-shared` | 16 / 7 | 1,482 | — | **Yes — unconditional** (`mmate-core/Cargo.toml:25`; also `page-client` re-exports its `mail_seal`, `rust/page-client/src/lib.rs:36`). Account/device-sig/mail-seal/mailbox/token formats (`rust/mmate-shared/src/lib.rs:15-22`); used by `mmate-core` device/gmail/host code even in local-only builds. Excising it requires touching those callers, not just dropping the crate. |
| `mmate-server` | 3 / 2 | 595 | — | No (but checked in CI: `rust-check.yml:61`) |

**6 legacy app crates (replace-clean per PLAN §2c, not simple deletion)** —
286 `.rs` files, 151,933 `.rs` lines. These *are* the current app core;
Phase B replaces them with narrow `erp-*`/`mmate-*` crates, so they leave
only as their replacements land:

| Crate | Files (all / `.rs`) | `.rs` lines | Path deps | Notes |
|---|---|---|---|---|
| `mmate-core` | 145 / 142 | 71,513 | mmate-domain, erp-analytics, page-client, mmate-shared, erp-proto (+ optional convex-client, backup-proto, page-proof) | Biggest excision surface; sub-inventory in 5b. Only MITAOE dependency is `erp-proto` for excluded-payment labels (`mmate-core/Cargo.toml:26-28`) — payment stays out (§6). |
| `mmate-domain` | 56 / 53 | 26,735 | erp-analytics, page-proto | Types compiled unconditionally incl. server/forwarding/gmail/backup (§1b). `policy/` alone is 24 files / 14,913 lines. |
| `erp-analytics` | 38 / 35 | 23,882 | page-proto | VIT rules (75% threshold etc.) — write-clean `erp-analytics` after rules sourced. |
| `page-proto` | 120 / 32 | 19,343 | — | 88 non-`.rs` files (fixtures/assets incl. captcha model + CA pem per PLAN F17) — delete wholesale once `erp-proto` is wired. |
| `page-client` | 18 / 17 | 7,855 | mmate-shared, page-proto | ERP transport + Gmail API client used by `mmate-core/src/gmail.rs:22-23`. |
| `mmate-ffi` | 8 / 7 | 2,605 | mmate-core, mmate-domain, erp-analytics | `remote.rs` (436 lines) is the gated consent/handover surface (§1b); `account.rs` (103) exports OTP submit/resend/cancel/await unconditionally (`account.rs:54-67`). |

**3 new MITAOE crates (keep)** — 64 `.rs` files, 21,375 `.rs` lines:
`erp-proto` (69 files / 40 `.rs` / 11,683 lines, no path deps),
`public-proto` (26 / 14 / 6,633, no path deps, no dependent yet),
`mmate-mcp` (13 / 10 / 3,059, no path deps). None depends on any legacy crate —
the clean side of the tree is already severable.

Dependency shape that matters for excision order: `mmate-ffi → mmate-core →
{mmate-domain, erp-analytics, page-client, mmate-shared, erp-proto}`;
`mmate-domain → {erp-analytics, page-proto}`; `erp-analytics → page-proto`;
`page-client → {mmate-shared, page-proto}`. The 8 D1 crates hang off this
graph only through optional features — except `mmate-shared` (above) and the
server crates' own deps on `page-client`/`page-proto`/`erp-analytics`,
which die with them.

### 5b. Legacy submodules inside `mmate-core` / `mmate-domain`

| Submodule | Size | Compiled by default? | Excision note |
|---|---|---|---|
| `mmate-core/src/remote/` + `remote.rs` | 36 files, 23,682 lines (incl. 1,699-line stub) | Real modules **no** (`remote.rs:13-38`); stub yes | Invite/consent/handover/keys/backend/forwarding/backup/account-proof (§1). Deletes with D1=delete; stub deletes with it once callers are rewritten. |
| `mmate-core/src/otp/` | 6 files, 2,906 lines | **Yes** — `mod otp;` unconditional (`lib.rs:94`), board constructed in core (`lib.rs:246,278`) | ERP emailed-OTP prompt/autofill. MITAOE login is captcha-based; OTP sheet never carried over (PLAN §2b). FFI exports at `mmate-ffi/src/account.rs:54-67`. |
| `mmate-core/src/gmail.rs` + `gmail/` | 2 files, 1,752 lines | **Yes** — `mod gmail;` unconditional (`lib.rs:87`) | Gmail BYOK OAuth + OTP reading (`gmail.rs:1-7`), sealed under `"gmail"` secret name; delegates to `page_client::gmail`. Never-carry-over (PLAN §7). |
| `mmate-core/src/mess_menu.rs` + `mess_menu/` | 2 files, 615 lines | Yes (`lib.rs:91`) | VIT mess-menu JSON; no MITAOE ERP mess module exists (public menu is post-v1 P9, currency-checked). |
| `mmate-core/src/erp_recent.rs` + `erp_recent/` | 2 files, 945 lines | Yes (`lib.rs:110`) | ERP recents; also carries the payment-page purge (§6) — the *guard behaviour* must be re-homed in clean code before this deletes. |
| `mmate-core/src/session.rs` + `session/`, `sync/` | 1,634 + 9,111 lines | Yes | ERP session/sync orchestration — replaced by clean captcha-session machine (package F), not deleted ahead of it. |
| `mmate-domain` legacy modules | forwarding 2,403; client_config 2,688; server 298; gmail 258; backup 151; account 75; biometric_job 32 | Yes, types only (§1b) | Delete with the clean domain rewrite; `client_config` also drives the remote forced-update (§2). |
| `mmate-ffi/src/remote.rs`, `account.rs` (OTP part) | 436 + part of 103 lines | Gated / unconditional resp. | Clean FFI exposes MITAOE types only (PLAN §2c). |

### 5c. Kotlin modules

30 modules in `project.yaml:3-33`. Excision candidates, by PLAN decision:

| Module | Files / `.kt` / `.kt` lines | PLAN decision | Current state |
|---|---|---|---|
| `features/account` | 2 / 1 / 184 | Drop | Demo-only placeholder, still wired (`project.yaml:7`, `shell/module.yaml:18`) — §1b |
| `features/wrapped` | 24 / 23 / 3,974 | Post-v1, write clean if revived | Still in build (`project.yaml:25`, `shell/module.yaml:36`) |
| `features/developer` | 19 / 18 / 2,844 | Debug/internal only | Compiled into release, runtime-gated — §3 |
| `features/erp` | 19 / 18 / 6,769 | Write clean, small ("Open ERP" WebView) | Still ERP-named/branded WebView incl. payment guard (§6); `project.yaml:24`, `shell/module.yaml:35` |
| `widgets` | 11 / 10 / 2,125 | Post-v1 (E22 gated) | 3 widgets in build today on demo data; manifest receivers `:186-205` |
| `themes/*` (6 packs) | 40 / 34 / 16,499 | Copy approved, cut from v1 | All in build, exported via `shell/module.yaml:12-17` |
| `features/login` | 4 / 3 / 647 | Write clean + captcha UX; drop OTP/invite | Demo-only; `SignIn.NeedsOtp` still handled (`LoginScreen.kt:163`) |
| `core` | 74 / 73 / 16,856 | Write clean, narrow | Carries legacy state: `otp`/`gmail`/`forwarding`/`backup`/`inviteMessage` shell fields (`AppStore.kt:398-405`), Gmail OAuth opener (`AndroidSystemPort.kt:26`), `"gmail"` secret alias (`AndroidSecretPort.kt:33`), OTP-autofill settings residue (`SettingsScreen.kt:179-183,499-503` — already rendered "Not available in MITAOE Mate") |
| `app` | 62 / 11 / 3,562 | Write clean | Carries LiveUpdates/ClassMode/CalendarSync/BackgroundSync (1,875 lines across the 4 files) behind §4's permissions; PlayUpdate (§2) |
| `shell` | 27 / 26 / 5,208 | Write clean | Inbox (post-v1 E21) + remote forced-update (§2) still present |

Already absent, verified: `features/outing` and `features/biometric` do not
exist (19 feature modules on disk, none named outing/biometric) — PLAN's
permanent drops are already effective at module level; only Rust residue
(`biometric_job.rs`, OD-as-outing strings) remains. Kotlin "convex" hits are
2 false positives (iOS net port comment, a shader); there is no Convex client
in Kotlin. Kotlin files mentioning `erp` in `src`: 43 — rename residue for
the §2d grep-done audit, concentrated in `core`, `features/erp`, `shell`.

## 6. Payment / fees read-only — verified in current code

- Fees screen is display-only: "Deliberately no pay button and no pay or
  portal link" (`features/fees/src/mitaoemate/features/fees/FeesScreen.kt:48-49`),
  user-facing copy at `FeesScreen.kt:166-169`; feature header
  `FeesFeature.kt:8-11` ("no pay button, pay link or payment WebView here or
  anywhere in the app; the ERP Online Payment pages… are never navigated to").
- Parser side: `rust/erp-proto/src/parsers/fees.rs:1-6` (read-only, integer
  paise, payment pages never navigated or parsed); notice links are filtered
  for payment-like URLs (`rust/erp-proto/src/parsers/notices.rs:166-186`).
- The legacy WebView actively blocks payment: `features/erp/…/ErpPaymentGuard.kt`
  + capture-phase script refusal (`ErpScripts.kt:123-184`), recents purge in
  Rust (`mmate-core/src/erp_recent.rs`, §5b). **Excision warning:** when
  `features/erp` and `erp_recent` are deleted/rewritten in Phase B, this
  guard behaviour must land in the clean Open-ERP WebView first — deleting
  the legacy module without re-homing the guard would silently open a payment
  surface, violating the no-payment rule.
- No permission, dependency or module in this audit exists to support payment;
  nothing in §4–§5 recommendations should be read as opening one.

## 7. Open decisions (not decided here)

1. **Play in-app-update keep-or-remove** (§2) — Kunal.
2. **D1 delete-vs-freeze** for the 8 server crates (§5a) — Kunal, before
   Phase B excision. Audit recommendation: delete (PLAN's recommendation too).
3. **targetSdk value** (§4) — package L / Kunal. Unset today; flagged only.
4. **`ACCESS_NETWORK_STATE`** (§4) — depends on whether the clean core keeps
   a connectivity check; either remove-with-code or keep-with-justification.
5. **Developer module release-absence** (§3) — requires splitting
   Activity/Sync-history out first; runtime gating is already thorough.
6. **WorkManager retention** (§4) — keeping it keeps merged `WAKE_LOCK` +
   `RECEIVE_BOOT_COMPLETED`; dropping it needs the legacy-schedule absorption
   story (`BackgroundSync.kt:382-390`) retired first.
