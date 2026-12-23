# erp-client

> **Status (23 Dec 2026) — read first; supersedes stale framing
> below:**
>
> - **Captcha: manual only.** The student reads and types every
>   captcha and taps sign-in themselves. The auto-solver is
>   enabled in the flow but uncalibrated, so it declines on every
>   challenge and never autofills the field — "pre-fill wiring"
>   below means the hook exists, not that any answer is filled in.
> - **Transport: wired locally, push pending, live sitting
>   unproven.** The phone transport (`HttpURLConnection` by
>   default; opt-in `HttpEngine`/Cronet on API 34+) is wired in
>   the local tree, but that wiring is not pushed yet and has
>   not been proven in a live sitting against the real ERP with
>   a real login. Do not claim
>   live login works until that sitting passes.
> - **Payment: never.** No payment page is ever navigated, no
>   Pay Now, fees read-only — in the app and MCP alike.

MITAOE MasterSoft ERP transport client: the session dance
`erp-proto` describes, performed over a transport seam. Written
clean for MasterSoft (PLAN §2c); design in
`docs/PHASE-F-AUTH-DESIGN.md`, mechanics record in
`docs/ERP-MECHANICS.md`.

- Login page + captcha image fetch; the form is discovered from
  the served page (field names/hidden tokens/action are not
  captured mechanics, so none is hardcoded — an unreadable form
  is drift, never a guess).
- Captcha manual-first: the auto-solver pre-fill wiring
  (`erp_proto::login_flow`) runs on each challenge and declines
  until calibrated; the student always reviews and taps sign-in.
- One `AttemptPermit` = one login POST, user-initiated only,
  outcome recorded exactly once (never-sent vs
  sent-outcome-unknown distinguished). No silent re-login, no
  credential replay.
- Host-pinned cookie jar (only cookies set by
  `mitaoe.mastersofterp.in`, served back only to that host; a
  `Domain` naming the host or its immediate parent
  `mastersofterp.in` is accepted but stored host-only,
  sibling-tenant/child/foreign domains rejected), exported for
  the host to seal at rest.
- Menu-label navigation over session-encrypted hrefs (in-memory
  map, never persisted/logged); excluded payment labels never
  resolve — no payment page is ever navigated, fees read-only.
- `PageSpec` page fetch + expiry detection
  (login-form bounce / 401 / 403 → `SessionExpired`).

Transports: reqwest (feature `reqwest`, rustls+ring+webpki
roots, redirects never followed, streaming body caps) for
desktop/MCP/tests; the phone brings `HttpURLConnection` (default) /
opt-in `HttpEngine`/Cronet (API 34+) through FFI;
`mock::ScriptedTransport` (feature `test-util`) drives tests.
Default features pull no HTTP stack.

Tests never contact the real ERP: scripted fixtures plus a
loopback mock server, invented credentials throughout.

```sh
cargo test -p erp-client
cargo clippy -p erp-client --all-targets --all-features -- -D warnings
```
