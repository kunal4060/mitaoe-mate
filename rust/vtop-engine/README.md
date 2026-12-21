# vtop-engine (the engine)

> **LEGACY / REFERENCE ONLY — not MITAOE Mate.** This crate and this README
> are copied Vitap Mate (VIT-AP/VTOP) scaffold. The routes, hosts, deploy
> names and environment variables below describe the upstream VIT-AP
> server deployment; none of them is a MITAOE Mate endpoint, host or
> instruction. Do not deploy, run, connect to, or send any credential to
> anything named here. MITAOE Mate is phone-only with demo-only login
> (see ../../README.md); this crate's fate is the open D1
> delete-vs-freeze decision (docs/COORDINATION.md), and the P0 purge
> gates any build leaving the team.

The VTOP work behind the Convex backend (`backend/`) for **MCP (`/mcp`) and
Connected Apps / Server vault only**, run on `hawk` in
`deploy/hawk/compose.yaml` (built on `nest` from `rust/Dockerfile.engine` and
pushed to GHCR). Convex reaches it on `hawk`'s NetBird address (`ENGINE_URL`; the
upstream address is deliberately not reproduced here). Phone VTOP fetches never go through the engine
(phones fetch VTOP directly or through the `proxy/` Worker).

It stores nothing: accounts, keys, devices, mailboxes and pending requests live
in Convex. The engine exposes:

- `GET /healthz` — health check (`{ status: "ok", service: "vtop-engine" }`, no auth);
- `POST /engine/session` — checks whose a VTOP session is or validates and seals a cached session;
- `POST /engine/seal` — seals saved credentials (and optional Gmail grant + OTP preference) for an account under `VAULT_KEY`;
- `POST /engine/login` — signs in with saved credentials one step per call: whole with the OTP read from the student's Gmail (`vtop-client`'s `GmailClient`), or stopping at VTOP's OTP and returning the sealed half-done sign-in to resume when Convex sends the forwarded code;
- `POST /engine/mcp/evict` — evicts in-memory MCP session and key-check cache entries by SHA-256 hex key hash (called when keys are revoked or storage settings change);
- `POST /engine/owner-hash` — derives a proved registration number's mailbox owner hash under `VAULT_KEY` (called by Convex on `/internal/proof-done`);
- `/mcp` and `/mcp/<key>` — serves the MCP tools (`vtop-mcp`) behind Convex's `/mcp` proxy, authenticated with the caller's `vtm_…` access key (`Authorization: Bearer` wins over `/mcp/<key>`).

Every `/engine/*` route requires the secret shared with Convex
(`Authorization: Bearer $INTERNAL_TOKEN`). Passwords, cookies, OTPs and keys are
never logged.

## Who can read what

Saved credentials and cached sessions are sealed with AES-256-GCM under
`VAULT_KEY` (see `src/vault.rs`); the associated data names the account
(`accounts/<id>`), so a sealed value copied into another account does not open.
Convex stores only the sealed values, while `VAULT_KEY` lives on `hawk` in
`/opt/vmate/engine.env` (written from `deploy/.env` by `deploy/hawk/up.sh`), so
whoever controls `hawk` can open them. Sealing protects against a leak of stored
data, not against the operator.

Credentials are only sent by the phone when the student turns on server sign-in
and the server can read the OTP: OTP forwarding is set up, or (without
forwarding) Gmail is connected, in which case the phone sends its Gmail refresh
token and the OAuth client it was issued to (the app's own, or the student's own
key with its secret) along with them. They are sealed together, so the engine
needs no Google settings of its own. When the phone's OTP auto-fill is Gmail
(`otp: "gmail"`), the engine reads Gmail even with a forwarding address;
otherwise forwarding comes first and Gmail is only used without one. When Google
refuses the token, only the Gmail access is dropped (`gmail_revoked`); the
password stays. Credentials are dropped when VTOP rejects them, when the
account's `vaultTtlSecs` runs out, or when the student forgets them from the
app.

## Configuration

Every variable is required, with no defaults in code (`src/config.rs`): the
deploy's env files (`deploy/hawk/compose.yaml` and the files `deploy/hawk/up.sh`
writes) hold each value.

| Variable | Notes |
| --- | --- |
| `VAULT_KEY` | base64 of 32 generated random bytes (a patterned test key — repeated, sequential or constant-step — is refused) |
| `CONVEX_URL` | Convex's HTTP actions origin (also used by `vtop-mcp`); https, or http to loopback only, no userinfo |
| `INTERNAL_TOKEN` | shared with Convex (bearer, both ways), 32+ characters |
| `OTP_WAIT_SECS` | wait for the OTP mail (forwarded or Gmail) on sign-in, 1–300, e.g. `45` |
| `PORT` | listens on `[::]`, IPv4 where that fails, e.g. `8080` |

Do not rotate `VAULT_KEY` casually: sealed credentials become unreadable, are
cleared, and the phone is asked again.

## Run and test

```sh
cd rust
cargo test -p vtop-engine
VAULT_KEY="$(openssl rand -base64 32)" CONVEX_URL=http://localhost:3211 \
  INTERNAL_TOKEN="$(openssl rand -hex 32)" OTP_WAIT_SECS=45 PORT=8080 \
  cargo run -p vtop-engine
```

Deployed by `bun run deploy` in `deploy/` (`alchemy.run.ts`), which builds
`rust/Dockerfile.engine` on `nest`, pushes it to GHCR and updates
`deploy/hawk/compose.yaml` on `hawk` via `deploy/hawk/up.sh`.
