# Auto-captcha solve — prep, then ACTIVATED (22 Dec 2026, 08:20 IST)

Written 22 Dec 2026 on Kunal's order: *"auto captcha ke liye jo bhi
lagega bana ke rakh, bolu toh add kar dena"* + *"ek agent ko kaam pe
lagade iske liye"*. His decision the same morning: **manual captcha
first, auto try later**. So this file + `rust/erp-proto/src/captcha_solver.rs`
are everything that can be prepared now, kept **unwired and disabled**.
Nothing here is called by the app, the login flow, or MCP. Enabling is
a separate, explicit decision by Kunal (checklist in §7).

> **Activation update (22 Dec 2026, 08:20 IST):** Kunal gave that
> decision — *"login me AUTO CAPTCHA laga do"*. The solver is now wired
> into `rust/erp-proto/src/login_flow.rs` (auto first once per challenge,
> manual fallback, max 1 auto attempt/login, one permit = one POST) with a
> template-classifier pipeline + train/evaluate harness tested on synthetic
> captchas, and the Kotlin captcha field wired behind the demo-only gate.
> `AUTO_CAPTCHA_ENABLED = true`; `AUTO_CAPTCHA_CALIBRATED = false` because
> §1's unknowns still hold — no labelled sample exists, accuracy is
> unmeasured, the shipped solver has zero templates and declines to manual.
> §5's measurement protocol + enable bar are now the calibration step that
> flips the second constant. Recorded in `docs/COORDINATION.md`.

Payment is permanently out of scope as everywhere else; this doc does
not touch it.

## 1. What is known / unknown about the captcha

From `docs/ERP-MECHANICS.md` §1, §5 and `docs/PHASE-F-AUTH-DESIGN.md`:

| Fact | Status |
|---|---|
| Login form = username + password + **text captcha** + Remember Me | Verified in 21 Dec recon |
| Captcha image format (PNG/JPEG/GIF), size, length, charset (digits? letters? case?) | **Uncaptured** |
| Noise style (lines, rotation, touching characters, background) | **Uncaptured** |
| Frequency: every login / first only / re-login after expiry | **Unmeasured** |
| Refresh behaviour, failure wording | **Uncaptured** |
| Lockout policy (does a wrong captcha count? how many attempts?) | **Unknown — never probe with failed logins** |
| Image size cap already in transport design | 512 KiB (`http.rs`) |
| Wrong captcha consumes credential budget in `auth.rs` | Yes, by design (assume ERP counts it) |

Consequence: **no solver can be built or accuracy-measured today.**
Anyone claiming otherwise is guessing the captcha's shape. What can be
prepared is the interface, the safety policy, the preprocessing
pipeline, and the measurement protocol — all below.

Vitap Mate auto-solves VTOP's captcha with an on-device model trained
on VTOP samples. That model does not transfer: different generator,
different charset/noise. Only the *technique* (on-device, offline,
student confirms) carries over.

## 2. Approach options (decide after capture, in this order)

1. **Template matching after segmentation** — if capture shows a clean
   fixed-font captcha (same glyphs, little noise): binarize → segment
   columns → match each cell against a small template set built from
   labelled samples. No ML, tiny, deterministic, easy to unit-test.
   Fails if characters touch/rotate or font varies per challenge.
2. **Small on-device CNN (per-character classifier)** — if glyphs vary:
   same preprocessing, each segmented cell classified by a tiny model
   (tens of KB–low MB) shipped in the APK, inference in Rust or via
   the Kotlin shell. Needs a labelled training set (see §5) and
   retraining if the ERP changes its captcha.
3. **Platform OCR (e.g. ML Kit text recognition)** — zero training,
   but generic OCR is usually poor on distorted captcha text and adds
   a large dependency. Only worth a one-afternoon spike against the
   labelled set; adopt only if it measurably beats 1/2.

Ruled out permanently: third-party solving services (image leaves the
phone; `ERP-MECHANICS.md` §5 option D), and any server-side solving.

## 3. Pipeline shape (whatever the classifier)

```
login page fetch (existing flow)
  → captcha image bytes (already fetched for display; cap 512 KiB)
  → decode to grayscale            [Kotlin shell or Rust image decode]
  → otsu_threshold + binarize      [captcha_solver.rs, done]
  → column_segments                [captcha_solver.rs, done]
  → per-cell classify (template / CNN / OCR spike)   [NOT built]
  → answer + confidence (per-mille, min over cells)
  → decide() policy gate           [captcha_solver.rs, done]
  → SubmitAuto (through auth::AttemptGate) OR AskManual (show image)
```

Confidence = minimum per-character confidence, not the average: one
unsure character makes the whole answer unsure.

Known segmentation limitation, already documented in code: touching
characters merge into one column run. If capture shows touching
glyphs, segmentation needs the expected character count (split wide
runs evenly) or a sequence model instead of per-cell classification.
That choice is impossible before capture — another reason nothing
classifier-shaped is built yet.

## 4. Safety policy (already in code, `captcha_solver.rs`)

- `AUTO_CAPTCHA_ENABLED = false` — constant, not a setting, pinned by
  test. Manual is the only flow today.
- `MAX_AUTO_ATTEMPTS_PER_LOGIN = 1` — at most one auto-submitted
  answer per user-initiated login. If it is wrong, the student types
  the next captcha manually. No retry loop can be written against
  `decide()` + `auth::AttemptGate` (single in-flight permit,
  credential budget, exponential backoff already exist in `auth.rs`).
- `MIN_CONFIDENCE_MILLI = 900` — below 90% confidence the answer is
  never submitted; the image is shown for manual entry instead.
  Re-set this from measured accuracy before enabling (§5).
- Submission, when enabled, still goes through `AttemptGate` and is
  still user-initiated (student taps sign-in; auto-fill only replaces
  typing). No silent/background login is introduced by this feature.
- The proposed answer is never logged; solver input is only the image
  the login flow already fetched for display. Nothing leaves the phone.

Worst case after enabling: one wrong captcha per login the student
started themselves — the same cost as one manual typo — then manual
fallback. That is the lockout-risk bound, and it holds regardless of
the ERP's unknown lockout policy.

## 5. Accuracy measurement protocol (before enabling, mandatory)

1. **Capture with consent (Phase 2):** during the already-planned
   login-mechanics capture with the student's own account, save
   captcha images the student solved manually, with their typed
   answers as labels. Target ≥200 labelled samples; split 70/30
   train/test (template/CNN) or use all as test (OCR spike).
   No scraping, no bulk harvesting, no other students' captchas.
2. **Offline eval:** run the candidate solver over the held-out set;
   report exact-match accuracy (whole answer correct), per-character
   accuracy, and accuracy-vs-confidence curve.
3. **Enable bar:** exact-match ≥95% on held-out samples AND, at the
   chosen confidence threshold, submitted-answer accuracy ≥99%
   (i.e. the gate only lets through answers that are almost always
   right; the rest go manual). If the bar is not met, auto-solve
   stays off and manual remains the flow — no partial enabling.
4. **Drift watch:** if the ERP changes its captcha, confidence will
   drop and `decide()` naturally falls back to manual; a sudden
   manual-fallback spike in testing is the signal to re-capture and
   retrain/re-template.

## 6. What exists now (this prep)

| Piece | Where | State |
|---|---|---|
| Solver trait + `DisabledSolver` | `rust/erp-proto/src/captcha_solver.rs` | Done, no caller |
| Confidence/attempt policy `decide()` | same | Done, pinned disabled by tests |
| Otsu threshold, binarize, column segmentation | same | Done, synthetic-pixel tests |
| Tests (6) | `rust/erp-proto/tests/captcha_solver_prep.rs` | Done |
| Classifier (template/CNN/OCR) | — | **Not built** (needs capture) |
| Training/sample data | — | **None** (needs consent capture) |
| Login-flow wiring, UI auto-fill | — | **Not wired** (Kunal's word first) |
| Master switch | `AUTO_CAPTCHA_ENABLED` | `false` |

## 7. Enable checklist (when Kunal says "add kar de")

1. Phase 2 capture done: captcha format/length/charset known, ≥200
   labelled samples with consent (§5.1). *(Blocked on capture, not code.)*
2. Pick approach by spike results (§2): template vs CNN vs OCR.
3. Build classifier behind `CaptchaSolver`; offline eval meets §5.3 bar.
4. Wire login flow: fetch image → `solve()` → `decide()` → auto-fill
   or manual; student can always override/edit before submitting.
5. Flip `AUTO_CAPTCHA_ENABLED` to `true`; update the pinned tests.
6. Re-read MasterSoft/MITAOE terms + Play policy on automated captcha
   solving and put the reading in front of Kunal before shipping
   (flagged in `ERP-MECHANICS.md` §5 option B — his call, with eyes open).
7. Ship in a test APK to the friend first; watch manual-fallback rate.

**Time estimate once capture exists:** spike + classifier 1–2 days,
wiring + UI 0.5–1 day, eval + threshold tuning 0.5 day. Total roughly
**2–3 focused days** from "add kar de" to a test APK — assuming the
captcha is a conventional text captcha. If capture shows something
exotic (math question, slider, reCAPTCHA), this prep does not apply
and the estimate is void; manual stays.

## 8. Explicit non-goals

- No ERP login attempt was made for this prep; no credentials used.
- No captcha images were scraped or collected.
- No payment surface is involved, ever.
- This does not reopen silent auto-relogin or background sync; those
  stay gated on measured session lifetime (`ERP-MECHANICS.md` §6).
