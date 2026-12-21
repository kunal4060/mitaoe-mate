# Agent coordination — MITAOE Mate build

Hub: coordinator agent (depth 1). Workers: depth-2 subagents, one workstream each.
Cross-agent communication routes through the hub (subagent.send) and shared files
in this repo (docs/*.md). Workers must not block silently: if you need another
workstream's output, note it under "Requests" below and in your final report;
the hub routes it and can send follow-ups back and forth.

## Graph

```
Kunal -> main agent -> coordinator (hub)
                         |- plan+design-audit   -> docs/PLAN.md, docs/DESIGN-AUDIT.md
                         |- erp-data-layer      -> rust/erp-proto/, docs/ERP-DATA-LAYER.md
                         |- shell+screens       -> docs/SCREENS.md
                         |- rust-core           -> docs/RUST-CORE.md
                         |- ci-verify           -> .github/workflows/, docs/CI.md
                         |- branding/icon       -> app/res/, docs/BRANDING.md
                         `- coordinator         -> scaffold copy/rename, push, verify
```

Nesting limit: depth-2 workers cannot spawn further in this runtime, so the
graph is hub-and-spoke with back-and-forth via the hub + these shared files.

## Shared facts (all workers)

- Copy-first from Vitap Mate approved (MIT licence, credit retained), same
  design (Graphite, cookie badge, floating pill nav, 6 themes) + same data
  technique (authenticated session, page specs/parsers, sans-I/O proto,
  cache-first offline). Own name/branding/icon: MITAOE Mate, com.mitaoe.mate.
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

- ci-verify -> coordinator/scaffold: `mise run detekt` task in mise.toml still lists deleted `iosApp/src` as a detekt input (CI workflow already dropped it); local detekt will fail until the task is fixed. Outside ci-verify's file scope (.github/**, docs/CI.md). See docs/CI.md risk 6.

- shell+screens -> erp-data-layer: when proto types land, need field lists for
  fees (heads/instalments/receipts), notices (category/attachment/read-state),
  PYQs (source + paper metadata), admit card, marks IA sub-split, attendance
  history grain — SCREENS.md mock table is written against these; flag any
  field the ERP cannot supply so screens degrade instead of showing dead UI.
- shell+screens -> plan+design-audit: confirm design-primitive names/usage in
  SCREENS.md (heroCookie/ThemeBadge/ListGroup/ConnectedChoice/FloatingNavBar)
  match DESIGN-AUDIT.md, and Graphite naming vs the 8 registered theme packs.

## Decisions log

- 21 Dec 2026: copy-first approved; Google Sans Flex removed (licence),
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
  was bundled in PLAN §9I/§9J, both cleaned; v1 stays 37–61). Docs
  updated: PLAN, ARCHITECTURE, SCREENS, ERP-DATA-LAYER, ERP-MECHANICS.
  Code follow-up owed (not done in the docs change): retire/re-route
  the `hostel_fees` spec routed via Online Payment Hostel, drop the
  fee `gateway` field, and never resolve the Online Payment menu
  labels to hrefs.
- 21 Dec 2026 (Kunal's standing testing order): after build, 5-loop
  verification before release (PLAN §9 "Testing phase"): 1 compile/CI all
  workflows green, 2 unit+parser fixture tests, 3 line-by-line code review
  per module, 4 security audit (credential sealing, session handling, no
  secrets in repo, consent, network scope, dependency audit), 5 repeat full
  loop until clean — minimum 5 documented loops, each with numbers here.
  Loop 1 started Phase 0.5: detekt green 21 Dec; Rust fmt + cargo-deny red,
  App Build APK pending (run links recorded when green).

## Verification loops (numbers, appended per loop)

- Loop 1 / Phase 0.5 (in progress, head e413ab10): App Build #17 detekt
  PASS; Rust Check #8 FAIL (fmt workspace, fmt erp-proto, cargo-deny);
  Build APK job still running at last check. Job logs unreadable from VM
  (API wrapper truncates non-JSON at 2000 chars) — workflows now re-emit
  failure tails as annotations via scripts/ci-annotate.sh.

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
