# Rust core — architecture map and MITAOE rename/replace/drop plan

> **Superseded on copy scope (21 Dec 2026 clarification): inspiration, not patched
> copy.** Design/themes reuse is approved (MIT, credit in README; LICENSE holder pending verification); logic, data layer
> and screens are written clean for MITAOE. Any "copy / adapt / prune the copied
> tree" wording below is historical — [PLAN.md](PLAN.md) and
> [ARCHITECTURE.md](ARCHITECTURE.md) win where they conflict. **Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is uncalibrated/off; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth.
> The app is phone-only with no server; audit/inventory rows below are
> the dated state at writing.
>

Status: inventory + plan only (21 Dec 2026). No crate or directory was renamed
in this pass, and nothing was compiled: this VM has no `cargo`/`rustc`, so
GitHub Actions CI is the first compiler that will see any of this. LOC below
is `.rs` lines (tests included, `fuzz/` and `target/` excluded), counted
mechanically from the copied tree.

Context that drives every decision here: MITAOE Mate is phone-only for the
MVP — the student's own MasterSoft ERP login (`mitaoe.mastersofterp.in`),
cache-first, no server storing credentials (see README). ERP login is
enabled with manual captcha only (23 Dec 2026, see banner), and
`rust/erp-proto/` is a workspace member (mock fixtures only). This plan
aligns with that: `page-proto` is *not* renamed in place; it stays frozen as
the reference implementation until `erp-proto` is wired in, then it is
deleted.

## 1. Inventory: 14 legacy workspace crates, 149,519 LOC (plus 3 new members, not inventoried here)

Workspace: `rust/Cargo.toml`, resolver 2, pinned `nightly-2026-11-01`
(`rust/rust-toolchain.toml`, needed for `-Zbuild-std` Android builds).
`page-proto/fuzz` and `page-proof/fuzz` are excluded sub-workspaces.
`rust/erp-proto/`, `rust/public-proto/` and `rust/mmate-mcp/` (new
MITAOE crates) **are** workspace members now (17 members in all) and are
not counted in the legacy inventory below.

| Crate | .rs files | LOC | Ships to | Internal deps (path) |
|---|---:|---:|---|---|
| `mmate-core` | 141 | 57,750 | phone | convex-client, backup-proto, mmate-domain, erp-analytics, page-client, mmate-shared, page-proof (opt.) |
| `mmate-domain` | 53 | 22,607 | phone | erp-analytics, page-proto |
| `erp-analytics` | 35 | 19,644 | phone (+ MCP) | page-proto |
| `page-proto` | 31 | 17,037 | phone (+ proof) | — |
| `page-client` | 17 | 6,345 | phone + server | mmate-shared, page-proto |
| `erp-mcp` | 8 | 6,298 | server only | erp-analytics, page-client, mmate-server |
| `convex-client` | 11 | 5,219 | phone | — |
| `page-proof` | 12 | 3,477 | phone prover + server verifier | page-proto |
| `erp-engine` | 11 | 2,905 | server only (bin) | page-client, mmate-server, mmate-shared, erp-mcp |
| `backup-proto` | 5 | 2,616 | phone | page-proto (+ erp-analytics dev) |
| `mmate-ffi` | 7 | 2,106 | phone (staticlib) | mmate-core, mmate-domain, erp-analytics |
| `erp-verifier` | 7 | 2,035 | server only (bin) | page-client, mmate-server, mmate-shared, page-proof |
| `mmate-shared` | 7 | 1,196 | phone + server (+ wasm) | — |
| `mmate-server` | 2 | 284 | server only | — |

Phone graph (137,997 LOC incl. the proof prover): `mmate-ffi` →
`mmate-core` → {`mmate-domain`, `erp-analytics`, `page-client`,
`backup-proto`, `convex-client`, `mmate-shared`, `page-proof`?} →
`page-proto`. The workspace `Cargo.toml` comment names the same phone set
(convex-client, mmate-shared, page-proto, backup-proto, erp-analytics,
page-client, mmate-domain, mmate-core, mmate-ffi) as the crates carrying the
strict `deny(unwrap/expect/panic…)` headers.

Server-only graph (11,522 LOC): `erp-engine` (bin, MCP/Connected-Apps/
vault) and `erp-verifier` (bin, account-proof) over `erp-mcp` +
`mmate-server`, reusing `page-client` (with its `reqwest` feature) and
`mmate-shared`. Dockerfiles: `rust/Dockerfile.engine`,
`rust/Dockerfile.verifier`. Nothing on the phone depends on any of these
four — they are leaves, which is what makes them cheap to delete first.

## 2. Where the ERP-specific code lives vs what is reusable

Keyword spread across the tree (files containing / occurrences): `erp`
268/4,138 · `otp` 121/2,006 · `outing` 78/1,802 · `mess` 128/1,711 ·
`gmail` 54/1,120 · `backup` 31/873 · `consent` 46/703 · `convex` 56/576 ·
`biometric` 49/475 · `captcha` 16/92. Renaming crates is the small part;
these identifiers are the real migration surface, and most of them should
disappear with the features, not be renamed.

**ERP-specific — replace or delete, do not port:**

- `page-proto`: all of it. HTML parsers (`parser/{attendance,timetable,
  marks,grades,grade_history,exam_schedule,calendar,profile,mentor,hostel,
  biometric,course_page}.rs`, 9,151 LOC of parser incl. the 1,946-line
  generic `html.rs`), page machines/spec (`machine.rs`, `spec.rs`,
  `pages.rs`, `inputs.rs`), login + OTP shapes (`login.rs` 439,
  `otp.rs` 537, `gmail.rs` 809), outing forms (`outing.rs` 1,057),
  constants `ERP_HOST`/`ERP_ORIGIN`/`ERP_OTP_SENDER`
  (`erp.mitaoe.ac.in`, `noreply.sdc@mitaoe.ac.in`) and the bundled Sectigo
  intermediate CA (`assets/sectigo_dv_r36.pem`, re-exported through
  `page-client` into `mmate-core::transport` and the FFI
  `erp_intermediate_ca()` tool).
- **Captcha model**: `page-proto/src/captcha.rs` (767 LOC) +
  `assets/captcha_model.bin` (67 KB, `include_bytes!`) + 40 sample JPEGs in
  `tests/captchas/` + `page-client/examples/captcha_samples.rs`. It solves
  ERP's login captcha; it has no MITAOE use unless MasterSoft recon shows
  an equivalent captcha, and even then the model would need retraining.
  Delete with `page-proto`; do not carry the binary into the MITAOE repo
  history beyond the copy.
- `page-client`: session/auth/OTP client (`client/{auth,email_otp,otp,
  hostel,course_page,http,transport}.rs`, `session.rs`, `sync.rs`). The
  *shape* (injectable transport + clock, `reqwest` feature only for
  servers, app passes its own transport) is exactly right for MITAOE; the
  endpoints, form fields and OTP flow are ERP's. Replace content, keep
  the architecture.
- `backup-proto` (2,616 LOC): MITAOE's official app API (AES-CBC wire
  crypto, mappers into `page-proto` types). No MITAOE equivalent is known.
  Delete; `mmate-core/src/remote/backup.rs` and `mmate-domain/src/backup.rs`
  go with it.
- `page-proof` (3,477 LOC): burn-after-proving TLS 1.2 proof that a phone
  owns a ERP registration number, bound to `page_proto` cookie shapes and
  the MITAOE CA. Only meaningful with the backend that consumes the proof.
  Delete unless/until MITAOE grows an account system that needs it — it can
  be resurrected from upstream history, it should not be maintained
  speculatively. Note it is *not* a default feature any more:
  `mmate-core`/`mmate-ffi` both have `default = []`, and `proof` (or
  `remote-server`) must be enabled explicitly to compile it — removal
  still touches both Cargo.tomls and
  `mmate-core/src/remote/{account_proof,plugins}.rs`.
- Outing/biometric/mess/Gmail-OTP features threaded through
  `erp-analytics` (`outing.rs`, `biometric.rs`), `mmate-domain`
  (`biometric_job.rs`, `pages/mess_menu/` incl. a Nov-2026 menu JSON,
  `forwarding.rs` 1,404, `gmail.rs`, `policy/otp_autofill.rs`) and
  `mmate-core` (`pages/{outing,biometric,biometric_job,gmail}.rs`,
  `otp/`, `gmail.rs` 1,047, `mess_menu.rs`, `remote/forwarding/`). These
  are MITAOE hostel/leave/mess concepts. MITAOE may have analogues
  (leave/hostel), but that is a product decision after ERP recon — default
  is delete, not rename. The Gmail-OTP forwarding stack in particular
  exists only because ERP mails OTPs; if MasterSoft doesn't, the whole
  stack (domain + core + FFI `OtpEntry` + shared `otp_mail` vector) goes.

**Reusable — keep, rename, adapt rules:**

- `mmate-domain` (22,607): pure state machines/view models/policy,
  zero I/O/async/clock, incl. the pure `ConsentMachine`
  (`policy/consent.rs`), page-state, sync-health, settings rows, shell,
  foundations (secret types, session phase). This is the design language
  in code form. ERP-flavoured modules inside it (above) get pruned;
  the crate itself is the keeper.
- `mmate-core` (57,750): OS-neutral runtime — cache/store with corruption
  and upgrade tests, sync engine (`sync/{flight,freshness,watch,sweep}`),
  session orchestration, shell/page watch hubs, obs, deterministic
  simulation tester (`vopr_tests.rs`). Cache/sync/consent machinery is
  ERP-agnostic; `pages/*`, `otp/`, `remote/*` (backend/edge/forwarding/
  backup/account-proof) are where the ERP/backend coupling sits.
- `erp-analytics` (19,644): pure calculators — attendance 75% buffers,
  timetable/next-class, GPA/grade planner, marks weights, exams, calendar,
  changes diff, wrapped. Concepts transfer directly to MITAOE's planned
  features; the *rules* (75% threshold, grade points, marks split) must be
  re-verified for MITAOE, and it currently types everything over
  `page-proto` page types, so it re-points at `erp-proto` types when wired.
- `convex-client` (5,219) and `mmate-shared` (1,196): generic Convex
  WebSocket sync client and app↔engine wire formats/crypto (device_sig,
  mail_seal, tokens) with golden vectors. Only needed if MITAOE gets a
  backend. Keep in tree, out of the phone build path, until that decision;
  they cost nothing while unreferenced but must not silently re-enter the
  app graph.
- `page-proto`'s *patterns*, not code: sans-I/O parsers, `PageSpec`
  registry, frozen cache types, fixture+expected-JSON parser tests,
  `spec_contract.txt` snapshot. `erp-proto` already mirrors these.

## 3. FFI surface (BoltFFI 0.32.1)

`mmate-ffi` is a thin `staticlib` (`lib name = "mmate_ffi"`) split as
`lib.rs` (Core/SettingsStore/ShellWatch/PageWatch/LiveWatch/LogView/
OtpEntry), `host.rs` (10 foreign traits: NetPort, CookiePort, SecretPort,
SystemPort, AppEvents, ShellListener, PageListener, LiveListener,
OtpEntryListener, BiometricProgress), `pages.rs`, `remote.rs`,
`account.rs`, `tools.rs`, `android_log.rs`. Counted mechanically:
41 `#[boltffi::export]` attributes (13 free functions incl.
`erp_intermediate_ca`, `otp_*`, `attendance_threshold`,
`biometric_backoff_secs`; 11 exported impl blocks; 10 host traits) and
380 `boltffi::data` types (212 in `mmate-domain`, 158 in `erp-analytics`,
10 in `mmate-ffi`, behind the optional `ffi` features so pure tests compile
without BoltFFI) + 6 `boltffi::error` types in `mmate-domain`.
(`rust/ARCHITECTURE.md` says "174 exports" — that counts individual
methods; the attribute count above is the regeneration-relevant number.)

Config: `rust/boltffi.toml` — package `mmate_ffi`, crate `mmate-ffi`,
Android arm64+armv7, Kotlin package already `mitaoemate.core`, output
`target/boltffi/kotlin`, pack into `../app/jniLibs`, `library_name =
"mmate_ffi"`. Generated Kotlin (`MmateFfiCommon.kt` etc.) is gitignored and
produced by `mise run bindings` / `boltffi generate kotlin --deny-skipped`;
`scripts/gen-kmp-ffi.py` post-processes it, and `mise.toml`/`scripts/
build-rust-ios.sh` reference `libmmate_ffi.so`, `mmate-ffi.h`,
`MmateFfi.xcframework` by name. **Any FFI rename is therefore a
cross-workstream change** (Kotlin shell + CI), not a Rust-only one.

## 4. Crate-by-crate verdict

Counts: **keep+rename 5 · replace-content 1 (+1 new) · keep-as-is/deferred 2
· drop 6** = 14 existing crates. Drop set = 17,615 LOC; replace set =
6,345 LOC of client whose content is rewritten; keep set = 103,303 LOC (108,522 with deferred convex-client)
before internal pruning of ERP features.

| Crate | Verdict | New name | Notes |
|---|---|---|---|
| `mmate-domain` | keep + rename | `mmate-domain` | prune backup/mess/forwarding/gmail/biometric modules inside |
| `mmate-core` | keep + rename | `mmate-core` | prune `pages/*` ERP set, `otp/`, `remote/{backup,forwarding,account_proof,edge,backend}` per backend decision |
| `mmate-ffi` | keep + rename | `mmate-ffi` (`mmate_ffi`) | last rename; regenerates all bindings (see §6) |
| `erp-analytics` | keep + rename + re-point | `erp-analytics` | depends on `erp-proto` types instead of `page-proto`; re-verify MITAOE rules; drop outing/biometric modules |
| `mmate-shared` | keep + rename, deferred | `mmate-shared` | only if backend happens; else drop in the same phase as convex |
| `page-client` | replace content | `erp-client` | keep transport/clock/session shape; new MasterSoft session/auth after recon. Rename only once content is replaced, so the name never lies |
| `page-proto` | drop (superseded) | — | frozen reference until `erp-proto` (new, already a workspace member) is wired into analytics + client; then delete incl. captcha model/fixtures/CA. Do **not** rename to `erp-proto` — that name is taken by the new crate |
| `convex-client` | keep as-is, deferred | `convex-client` | generic name already; wire in only with a backend decision |
| `backup-proto` | drop | — | no MITAOE equivalent |
| `page-proof` | drop | — | backend account proof; resurrect from upstream if ever needed |
| `erp-engine` | drop | — | server binary; phone-only MVP |
| `erp-mcp` | drop | — | MCP tools served by engine; revisit only with a backend + consent design |
| `erp-verifier` | drop | — | proof verifier binary |
| `mmate-server` | drop | — | only used by the three server crates above |

Naming note: `mmate-*` mirrors upstream `vmate-*` (Vitap Mate → MITAOE Mate) and
keeps `erp-*` for the ERP-facing layer (`erp-proto`, `erp-client`,
`erp-analytics`), matching the erp-data-layer workstream's choice. If the
hub prefers `mitaoe-*` over `mmate-*`, decide before Phase 2 — it is a
one-line decision now and a tree-wide rename later.

## 5. Phased order that keeps CI green

Rule for every phase: one crate (or one deletion) per PR/commit, rename
never mixed with behaviour change, and the gate is the existing
`mise run check-rust` set — `cargo fmt --check`, the standalone
feature-isolation checks, `cargo clippy --workspace --all-targets -- -D
warnings`, `cargo test --workspace`, `cargo deny check` — plus the Android
build once FFI is touched. None of this was run for this document (no
cargo on the VM); CI is the verifier.

- **Phase 0 — baseline (before touching anything).** Get one green CI run
  of the copied tree as-is and record it. Every later phase diffs against
  that. Also confirm the backend question (phone-only vs Convex/engine)
  with Kunal, because Phases 1 and 4 branch on it.
- **Phase 1 — delete server leaves (only if phone-only confirmed).**
  Order is leaf-inward so every step compiles: `erp-engine` →
  `erp-verifier` → `erp-mcp` → `mmate-server`, removing each from
  workspace `members`, plus `Dockerfile.engine`/`Dockerfile.verifier`.
  Then `page-proof`: remove the `proof` default features from
  `mmate-core`/`mmate-ffi`, `remote/account_proof` + proof plugin wiring,
  workspace `exclude` entry for its fuzz crate. Then `backup-proto`:
  remove from `mmate-core` deps, `remote/backup.rs`,
  `mmate-domain/src/backup.rs`, FFI `BackupAction`. Each deletion is its
  own commit; `mmate-domain/tests/arch_tests.rs` name lists are updated in
  the same commit as the crate they name. If a backend *is* wanted, skip
  this phase entirely and rename these later instead — do not half-delete.
- **Phase 2 — rename keepers, bottom-up, one crate per commit.**
  `erp-analytics`→`erp-analytics` is *not* first (it still depends on
  `page-proto`); start with the leaves that have no pending replacement:
  `mmate-shared`→`mmate-shared` (if kept), then `mmate-domain`→
  `mmate-domain`, then `mmate-core`→`mmate-core`. Each rename commit
  touches, atomically: directory, `[package] name`, every path-dep entry
  and `use` path in dependents, workspace `members`, `[profile.release.
  package.*]` if named, `arch_tests.rs`, `mise.toml`/`scripts/
  check-changed.sh` package lists, and `rust/ARCHITECTURE.md`. A rename
  commit must be a pure rename — if `cargo test` output changes, the
  commit is wrong.
- **Phase 3 — wire `erp-proto`, replace client, delete `page-proto`.**
  Gated on ERP recon (real MasterSoft pages; no guessed URLs). Steps:
  (a) done — `erp-proto` is a workspace member with `workspace = true`
  deps; (b) re-point `erp-analytics` (rename
  `erp-analytics` in this same window, since its dep changes anyway) and
  the new `erp-client` at `erp-proto` types; (c) build `erp-client` from
  `page-client`'s shape with MasterSoft session/auth — new crate, old one
  deleted when nothing references it, rather than renaming ERP code into
  an ERP name; (d) delete `page-proto` last, with the captcha model, CA
  pem, fixtures and fuzz crate, and scrub `ERP_*` constants from
  `mmate-core`/`mmate-ffi` (incl. the `erp_intermediate_ca` FFI tool).
  Until (d), `page-proto` stays frozen: bugfixes only if they unblock the
  phone build, no new features.
- **Phase 4 — prune ERP features inside keepers.** Outing, biometric,
  mess menu, Gmail-OTP forwarding, wrapped/course-page as applicable:
  one feature per commit, removing domain module + core page + analytics
  module + FFI actions together so no dead FFI surface survives. Consent,
  cache/sync, settings, shell and diffs stay. If MasterSoft recon shows
  leave/hostel analogues, they come back as new MITAOE features on the
  same machinery, not as renamed ERP ones.
- **Phase 5 — FFI rename last.** `mmate-ffi`→`mmate-ffi`/`mmate_ffi` only
  after the Kotlin shell is ready to absorb regenerated bindings in the
  same change (see §6). Until then the library keeps its old name —
  an ugly name that builds beats a pretty one that breaks the APK.

## 6. FFI binding regeneration (Phase 5 checklist)

1. Rename crate/dir/`[lib] name`; update `rust/boltffi.toml`
   (`name`, `crate`, `library_name`) and `boltffi.dev.toml` if needed.
2. `cargo install boltffi_cli --version 0.32.1 --locked` (pinned; CI does
   this in `android-build.yml`), then `mise run bindings`
   (`boltffi generate kotlin --deny-skipped`) — `--deny-skipped` is the
   guard that no export silently vanishes in the rename.
3. Regenerate, don't hand-edit: `MmateFfi*.kt` → `MmateFfi*.kt` in `core/`,
   `scripts/gen-kmp-ffi.py` output, `app/jniLibs/libmmate_ffi.so` via
   `mise run rust-android-dev` (arm64) and full `rust-android` (arm64 +
   armv7) before release.
4. Update name references outside Rust in the same change: `mise.toml`
   task descriptions/checks (`libmmate_ffi.so` grep in the AAB check,
   detekt excludes `**/MmateFfi*.kt`), `core/module.yaml` product name,
   `.github/workflows/android-build.yml`, `scripts/build-rust-ios.sh`
   (only if iOS is revived — it is excluded from the scaffold).
5. Diff the generated bindings before/after: export count and data-type
   count should be identical for a pure rename (41 export attributes,
   380 data types at time of writing, minus whatever Phase 4 pruned).
   Any delta is a bug in the rename, not a side effect to accept.
6. Kotlin call sites change only where the generated names change;
   coordinate with the shell+screens workstream via the hub before
   starting, and land Rust + Kotlin + CI in one push so `main` never
   points at bindings that don't exist.

## 7. Test strategy

- **Parser fixtures are the contract.** Keep the `page-proto` pattern in
  `erp-proto`: every parser gets a saved page fixture + `.expected.json`,
  and the registry gets a contract snapshot like `spec_contract.txt`.
  Today fixtures are MOCK (invented, labelled); after recon, replace them
  with real captured pages **scrubbed of personal data** (name, PRN,
  marks, photo URLs) before commit — a fixture is forever in git history.
  Never commit a fixture captured from another student's account.
- **Rename safety net:** `cargo test --workspace` before/after each rename
  commit must be identical; `arch_tests.rs` (dependency allowlists,
  no-tokio/reqwest/axum in phone crates, no `target_os` cfg in core) is
  updated in lockstep and is the mechanical guard that the phone/server
  split survives the migration. Extend it during Phase 3 to forbid
  `erp-*`/`backup-*` deps once those crates are gone, so they can't
  creep back.
- **Feature-isolation checks stay:** the `cargo check -p … --no-default-
  features` set in `check-rust` catches feature leakage (e.g. `reqwest`
  entering the phone build, BoltFFI entering pure-crate tests). When
  crates are renamed/deleted, update that list in the same commit —
  `scripts/check-changed.sh` duplicates it.
- **Simulation/corruption tests are keepers:** `mmate-core`'s `vopr`
  deterministic simulation, store corruption matrix and upgrade tests
  protect the cache-first promise; they must keep passing through every
  phase and are the first thing to re-point at `erp-proto` page types.
  Mock-edge/mock-ERP harnesses (`test_edge.rs`, `test_erp.rs`) get
  replaced by a mock-ERP harness in Phase 3, not deleted outright.
- **Fuzzing:** `page-proto/fuzz` (parsers must never panic) is the model;
  add the equivalent target for `erp-proto` parsers when it joins the
  workspace, and delete the ERP/proof fuzzers with their crates.
- **Honesty rule:** no phase is "done" from this VM. A phase is done when
  CI (fmt/clippy/test/deny + Android build where relevant) is green on the
  pushed commit; until then it is "written, unverified".

## 8. Metadata edits made in this pass

Description-only edits in `rust/*/Cargo.toml` (no name/path/dependency
changes, so the workspace graph is untouched) for the 10 crates whose
descriptions presented MITAOE/ERP as the current product. Each now says
it is legacy/to-be-replaced or to-be-adapted, preserving the original
technical description after the prefix:

`page-proto`, `page-client`, `erp-analytics`, `erp-engine`, `erp-mcp`,
`page-proof`, `erp-verifier`, `backup-proto`, `mmate-shared`,
`mmate-server`. (`mmate-core`/`mmate-domain`/`mmate-ffi` already said
mitaoe-mate; `convex-client` and the new `erp-proto` were already accurate.)

## 9. Requests to other workstreams (via hub)

- **Coordinator/Kunal:** confirm phone-only vs backend (Convex/engine/MCP)
  — Phase 1 deletions and the fate of `convex-client`/`mmate-shared`
  branch on it. Also confirm `mmate-*` vs `mitaoe-*` naming before Phase 2.
- **erp-data-layer:** when `erp-proto` is ready to join the workspace, say
  so via the hub; Phase 3 (analytics re-point, `erp-client`, `page-proto`
  deletion) is sequenced behind recon + that wiring, and `erp-analytics`
  needs the final `erp-proto` page-type names.
- **shell+screens / ci-verify:** Phase 5 FFI rename (`mmate_ffi` →
  `mmate_ffi`, `MmateFfi*.kt` → `MmateFfi*.kt`) must land with Kotlin + CI
  in one push; flag when the shell can absorb regenerated bindings.
