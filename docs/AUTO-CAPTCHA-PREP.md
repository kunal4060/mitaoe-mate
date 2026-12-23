# Auto-captcha preparation package — MITAOE Mate

> **Current truth (23 Dec 2026) — read this banner first; the 22 Dec
> preparation-only framing below is dated history where it conflicts.**
> A solver **was** subsequently wired (22 Dec activation), but it is
> **uncalibrated and effectively off**: `AUTO_CAPTCHA_CALIBRATED = false`,
> zero templates, it declines and every login falls back to **manual
> captcha only** (`REAL_ERP_LOGIN_ENABLED = true`). Nothing auto-fills
> or auto-submits a captcha. No captcha harvesting: calibration samples
> may come only from normal manual use with the student's permission,
> and enabling still needs the calibration bar + ToS/Play reading (F22)
> + Kunal's explicit word. **Payment never, fees read-only.**
> Upstream precedent is **Vitap Mate** solving **VTOP's** captcha —
> it does not transfer to MasterSoft.

Preparation only, 22 Dec 2026, on Kunal's order (08:08 IST): *"auto captcha
ke liye jo lagega bana ke rakho, jab woh bole tabhi app me add karna. Manual
captcha pehle chalega."*

**What this document is:** the tayyari package — what is known, what is
unknown, which OCR approaches exist, where a solver would plug into the
Phase F session machine, what the risks are, and the checklist for the day
Kunal says go.

**What this document is not:**

- **Nothing is added to the app.** No code, no dependency, no model, no
  feature flag in the tree, no login-flow change. This file is the only
  artefact. Push/build is the coordinator's job, as always.
- **No ERP login was attempted, no credentials were used or recorded, no
  captcha image was fetched.** Everything about the captcha below comes
  from the 21 Dec recon notes already in this repo.
- **Payment stays permanently out** (fees read-only), unchanged.
- **This is not the go-ahead.** Earlier decisions ruled automated solving
  OUT (`docs/PLAN.md:756-766`, F6; `docs/ERP-MECHANICS.md` §5 option B;
  `docs/COORDINATION.md` captcha row + 22 Dec manual-first decision).
  Kunal's 22 Dec order sequences it — manual first, auto-solve as a later
  separate step — it does not enable it. Implementation still needs
  Kunal's explicit word at that time, with the ToS reading (§5.2) in hand.

Claim labels follow `docs/ERP-MECHANICS.md:22-31`: **[V]** verified in the
21 Dec 2026 read-only recon or present in repo code, **[I]**
inferred/design consequence, **[O]** open until Phase E capture. Web
research claims are marked with their source and date; sizes from
secondary sources are approximate and must be re-measured on a release
build before any decision relies on them.

---

## 1. The captcha: known, unknown, and what Phase E must measure

### 1.1 Known [V]

Exactly three facts, and no more:

1. **A text captcha exists on the ERP login page**, alongside username,
   password and a Remember Me option (ERP-MECHANICS §1.1 [V];
   `docs/PHASE-F-AUTH-DESIGN.md` §1). "Text captcha" is the recon's own
   wording: the student reads characters in an image and types them. It
   is not documented as interactive (reCAPTCHA-style), arithmetic, or
   image-selection — and it is also not documented as *not* being any of
   those beyond the word "text". Treat the shape as: image in, typed
   string out [I, from the manual-flow design that already assumes it].
2. **Host**: `https://mitaoe.mastersofterp.in`
   (`rust/erp-proto/src/lib.rs:57-63`). MasterSoft is a multi-tenant
   platform (`*.mastersofterp.in`); the cookie jar is already host-pinned
   for exactly this reason (PHASE-F §2.3).
3. **Our side already has a size cap**: a captcha image may be at most
   **512 KiB** buffered (`MAX_CAPTCHA_IMAGE_BYTES`,
   `rust/erp-proto/src/http.rs:129-144`), enforced while streaming. This
   is *our* defensive cap, not a measured property of the ERP's image —
   a real captcha is presumably far smaller, but nobody has measured it.

Also relevant [V, repo]: the upstream Vitap Mate solver (767–881 LOC +
model + 40–50 sample JPEGs; counts differ between ERP-MECHANICS §5 and
PLAN §5) is trained on **VTOP's** captcha and **does not transfer** to
MasterSoft. It is reference evidence that on-device solving is feasible
in principle for *a* text captcha, and nothing more. Its assets are
deleted with `page-proto` (PLAN F17); nothing from it is reused here.

### 1.2 Unknown [O] — not guessed anywhere in this document

From ERP-MECHANICS §1.5 and §5, PHASE-F §1, ERP-DATA-LAYER "Session /
auth" row. Every item below is uncaptured:

1. Image format (PNG/JPEG/GIF/other), pixel dimensions, typical byte size.
2. Answer length (fixed or variable) and charset (digits only?
   alphanumeric? case-sensitive? ambiguous glyphs like 0/O, 1/l excluded?).
3. Distortion style: noise lines/dots, rotation, overlap, background,
   font(s) — i.e. how hard the image is for OCR at all.
4. Refresh behaviour: is there a refresh control, does refreshing rotate
   the expected answer server-side, is the old answer invalidated?
5. Failure wording: what the ERP prints for wrong captcha vs wrong
   password vs locked — the classification Phase F needs anyway.
6. Frequency: every login, first login only, re-login after expiry?
7. Remember Me effect: cookie lifetime, captcha skip, survival across
   password change (ERP-MECHANICS §1.6).
8. Session lifetime, idle-vs-absolute expiry, concurrent-session
   behaviour, expiry signal (§1.7).
9. **Lockout policy**: attempts allowed, lock duration, unlock route —
   and specifically whether a wrong *captcha* counts toward lockout.
   Our gate already assumes it can (`rust/erp-proto/src/auth.rs:90-100`:
   `CaptchaWrong` consumes the credential budget). Sourced by asking,
   **never by probing with failed logins** (§1.8).
10. MasterSoft/MITAOE automated-access terms (PLAN F22) — unread.
11. Whether the captcha image URL/endpoint is stable-shaped or
    session-encrypted like post-login paths (§1.3 is about post-login;
    the login page itself is uncaptured, §1.4).

**Consequence [I]:** no OCR option in §2 can be scored for accuracy
today, and no model can be trained today. Anyone quoting an accuracy
number for *this* captcha before Phase E is inventing it. The prep work
that *can* be done now is exactly this document: interface, gates,
evaluation protocol, checklist.

### 1.3 Phase E measurement list (friend present, his permission, his login)

All measurements happen in the already-planned Phase E capture session:
student-present, student's own login typed by the student, consent for
each item below. No agent login, no credential recording, no failed-login
probing. Items 1–11 mirror the unknowns above; 12–15 are auto-captcha
specific and only happen if Kunal's go-ahead covers sample collection.

1. Login page capture: form field names, hidden tokens, POST shape,
   redirect chain (PHASE-F §1 [O] 1) — needed for manual login anyway.
2. Captcha image: format, dimensions, byte size, across several
   refreshes/logins (does size vary?).
3. Answer length + charset, observed from images the student solves
   himself; case sensitivity only if the portal's own wording states it
   (do not test by submitting wrong-case answers — that spends attempts).
4. Distortion inventory: noise, rotation, overlap, background, fonts —
   described, with the student's consent, from images he has just solved.
5. Refresh behaviour: control present? New image each time? (Observation
   only; no refresh-farming — a handful of refreshes in a capture
   session, not a harvest.)
6. Failure wording for wrong captcha, *if* one happens naturally during
   capture; never induced deliberately to see the message.
7. Captcha frequency across the session: first login, re-login after
   logout, after expiry if observable.
8. Remember Me: cookie names/lifetimes as set (values never recorded),
   whether re-login skips captcha.
9. Session lifetime + expiry signal + concurrent-session behaviour
   (portal vs app), as already planned.
10. Lockout policy: ask the student/college or find published policy.
    Never probe.
11. Terms: MasterSoft/MITAOE automated-access terms located and read
    (F22), plus Play policy check (§5.2), *before* any solver work.
12. **Sample set (only with explicit consent for this purpose):** a
    bounded number of captcha images with the student's own typed
    answers as labels, collected during his normal logins — not by
    scripted fetching. Custody rules in §2.4. If consent is not given,
    the fallback is synthetic generation after items 2–4 are measured
    (§2.3), and the custom-model option is scored on synthetic data
    only, honestly labelled.
13. Manual baseline: how long the student takes to solve, how often he
    mistypes — the bar auto-fill has to beat to be worth anything.
14. Accessibility check: image legibility at phone size, zoom need —
    feeds the manual UX (PHASE-F §4) regardless of auto-solve.
15. Drift watch: does the captcha style change between sessions/days?
    (One capture cannot answer this; note it as a recurring check.)

---

## 2. OCR approach options compared

Five options. Option 0 is the baseline that ships first; options 1–3 are
the on-device candidates; option 4 is recorded only to close it.
**No download or install was done for this research** — docs/web only.

### 2.0 Baseline: manual entry (ships first, stays forever)

Student reads the image, types the answer, taps Sign in. One
user-initiated POST through `AttemptGate` (PHASE-F §3.2). Zero size,
zero licence, works offline-of-any-model, no ToS/Play question, and it
remains the fallback under every auto option below — **manual fallback
is never removed**. Its cost is friction per fresh login, which is why
session lifetime (unknown #8) decides how much auto-solve is even worth:
if sessions last ~24 h+ with Remember Me, manual is nearly free
(ERP-MECHANICS §5).

### 2.1 ML Kit Text Recognition v2 (Latin), bundled

- **How:** Google's on-device OCR SDK; image in, structured text with
  per-element confidence out. Bundled form statically links the model;
  unbundled form downloads it via Play services on first use.
- **Size:** ~4 MB per script per architecture bundled; ~260 KB
  unbundled stub + Play-services model download (secondary sources
  summarising Google's docs, checked Dec 2026 — re-measure on release
  build). Our APK ships arm64-v8a + armeabi-v7a, so a universal APK
  pays per-arch; AAB splits mitigate. Unbundled breaks the
  offline-first promise on first use and needs Play services — for a
  login screen, bundled is the only serious form [I].
- **Accuracy on this captcha:** unknown [O]. ML Kit is trained for
  scene/document text, not distorted captcha glyphs; noise lines and
  character overlap are exactly what document OCR is trained to reject
  or misread. No charset whitelist control is documented (verify at
  implementation time), so post-filtering to the measured charset
  (§1.3 item 3) would be our code. Confidence exists but is
  engine-local (§3.2).
- **Licence/terms:** proprietary Google SDK under ML Kit terms; model
  is a closed component; Google's data disclosure lists device/app/
  performance metrics collection for ML Kit features, which the terms
  ask developers to disclose to users — a privacy-copy obligation even
  though recognition itself is on-device and offline (bundled).
- **Offline:** yes, bundled. No network at recognition time.
- **Effort:** lowest of the three candidates — first-party Android API,
  no JNI, no training data needed. The spike is: feed measured captcha
  images, score exact-match rate (§2.5).

### 2.2 Tesseract 5 (via Tesseract4Android or own JNI build)

- **How:** classic open-source OCR engine + Leptonica preprocessing;
  page-segmentation mode (single-line, `--psm 7`-style) and character
  whitelist are first-class controls — well matched to a short
  fixed-charset string *if* Phase E shows the charset is narrow.
- **Size:** `eng.traineddata` ~4 MB (tessdata_fast) to ~15 MB
  (tessdata / tessdata_best) plus native libraries per ABI; total must
  be measured on a release build, not assumed. The traineddata ships
  in assets and is copied to app-private storage on first use.
- **Accuracy on this captcha:** unknown [O]. Tesseract's strength is
  clean flat print; captcha distortion hurts it, preprocessing
  (grayscale, binarisation, upscale) decides a lot, and its dictionary
  assumptions actively fight random character strings unless disabled.
  Whitelist + single-line mode + no-dictionary is the configuration to
  spike. Confidence is reported but not comparable across engines.
- **Licence:** Apache-2.0 engine and official traineddata; audit
  transitive native deps (Leptonica etc.) before shipping. Fully
  open — the cleanest licence story of the three.
- **Offline:** yes, fully, once bundled.
- **Effort:** medium — no official modern Android SDK; native build/
  packaging per ABI, model-file lifecycle, preprocessing tuning, native
  crash/security maintenance (crafted-image advisories exist for
  Tesseract; pin a current version and keep it updated). Input here is
  one ERP-served image ≤512 KiB, but it is still server-controlled
  bytes reaching a native parser — the cap and a decode-first step
  (decode to bitmap in managed code, hand pixels to the engine) are
  part of the design [I].

### 2.3 Small custom model (CNN/CRNN trained for this captcha)

- **How:** a small network trained on this captcha's measured style —
  per-character classification if length is fixed and glyphs segment,
  or a CRNN/CTC sequence model if they don't. Runtime: TensorFlow Lite
  (Apache-2.0) or ONNX Runtime Mobile (MIT). This is the Mitaoe-Mate-style
  option (ERP-MECHANICS §5 B), written clean for MasterSoft.
- **Size:** smallest at runtime — a quantised small CNN is typically
  well under 1–2 MB, plus runtime roughly ~0.5–1.2 MB (TFLite
  interpreter) or ~1–5 MB (ONNX Runtime Mobile) per secondary sources;
  all figures re-measured on release build. Model + runtime can
  plausibly beat ML Kit's ~4 MB/arch [I].
- **Accuracy on this captcha:** unknown [O], but the *ceiling* is the
  highest of the three **if** the captcha generator is stable —
  the model learns this exact font/noise/charset instead of general
  text. The floor is also real: if MasterSoft changes the generator,
  accuracy can fall off a cliff until retrained, which is why the
  confidence gate + manual fallback (§3) are load-bearing, not polish.
- **Training data:** the hard part, and an ethics/consent question
  before a technical one. Two sources, in preference order:
  (a) **Synthetic**: after Phase E measures format/length/charset/
  distortion, generate labelled images mimicking the style — no
  student data involved, unlimited volume, but synthetic-to-real gap
  must be measured on a consented held-out set, not assumed away.
  (b) **Consented real samples** (§1.3 item 12): bounded count,
  collected during the friend's own normal logins with explicit
  permission for this purpose, never by scripted challenge-fetching
  (that is load on the ERP and challenge-farming, §5.3), never from
  other students. Custody: images + typed answers only — never
  credentials, never session cookies; stored outside the repo (fixture
  protocol, PLAN F25: structural rebuilds enter the repo, originals
  don't); deleted when the model ships or the effort stops; the
  friend can withdraw consent and the set is deleted.
- **Licence:** own weights, own training code — clean, provided the
  data custody above holds. Runtime licence per above.
- **Offline:** yes, fully.
- **Effort:** highest — data, training pipeline, evaluation, retraining
  on drift, model/version management. Only worth it if options 2.1/2.2
  spike poorly *and* manual friction is measured to be real (short
  sessions, captcha every login).

### 2.4 Server-side solving — ruled out, recorded to close it

Sending the captcha image to any server — third-party solving service,
cloud OCR API, or a server of ours — is **not planned**, for custody
reasons that do not depend on accuracy:

- The app is **phone-only, no backend** (PLAN §2c/§4e; D3 undecided for
  MCP hosting, and even there no-password-server-side is the default).
  A solving server would be the first server custody in the product,
  created for the most credential-adjacent artefact there is.
- A captcha image alone is not a credential, but image + timing + IP +
  account context is login metadata about a named student, sent to a
  party the student never chose. Third-party solver services are worse:
  unknown retention, unknown subprocessors, per-solve cost, and the
  clearest possible ToS/Play circumvention profile.
- It breaks offline login, adds a network dependency to the one screen
  that must work when everything else is expired, and creates an
  abuse surface (anyone with the endpoint can solve captchas at scale).
- ERP-MECHANICS §5 option D already ruled this out; nothing since
  reopens it. If on-device options all fail their spike, the answer is
  manual entry, not a server.

### 2.5 Comparison table + evaluation protocol

| | Manual (0) | ML Kit bundled (1) | Tesseract (2) | Custom model (3) | Server (4) |
|---|---|---|---|---|---|
| Accuracy on this captcha | Student's own | Unknown [O] | Unknown [O] | Unknown [O], highest ceiling if generator stable | Unknown; irrelevant, ruled out |
| Size (approx., re-measure) | 0 | ~4 MB/script/arch | ~4–15 MB data + native libs/ABI | <1–2 MB model + ~0.5–5 MB runtime | 0 in app, server forever |
| Licence | — | Proprietary Google terms + metrics disclosure | Apache-2.0 (+ audit natives) | Own weights; TFLite Apache-2.0 / ORT MIT | Service terms + custody |
| Offline | Yes | Yes (bundled only) | Yes | Yes | **No** |
| Training data needed | No | No | No (tuning only) | Yes — synthetic and/or consented | No |
| Charset whitelist | Student | Not documented; post-filter ours | Built-in | Built into output layer | Varies |
| Maintenance | None | SDK updates | Native + model updates, security pins | Retrain on generator drift | Server ops, cost, abuse |
| Verdict | Ships first, permanent fallback | Spike first (lowest effort) | Spike second (best licence/control) | Only if 1+2 fail and friction is real | **Out** |

**Evaluation protocol (when Kunal says go; not before):** score every
candidate on the same held-out set (consented real samples, or synthetic
labelled as synthetic) with the metric that matters — **whole-string
exact-match rate** (one wrong character = one wasted credential attempt
= budget spent, §5.1), plus per-character accuracy, confidence
calibration (when the engine says 0.9, is it right 90% of the time?),
latency on a low-end phone, and release-build size delta. Proposed
ship bar, for Kunal to set at go-time, not decided here: auto-fill only
above a calibrated confidence threshold where measured exact-match is
high enough that expected wasted attempts stay near zero — because the
cost of a wrong solve is not symmetric with the benefit of a right one
(§5.1). Below threshold: field stays empty, student types. A candidate
that cannot clear the bar does not ship; manual remains.

---

## 3. Plug-point design: where the solver sits in Phase F

Design only. No interface is added to the tree by this document; the
signatures below are drafts for the implementation checklist (§6).

### 3.1 Position in the state machine

The solver plugs into exactly one state: **`CaptchaChallenge`**
(PHASE-F §3.1 — login page + captcha image fetched, awaiting student
entry, no credential submitted yet). The flow with auto-fill enabled:

1. `SignedOut|Expired` + student taps Sign in → fetch login page →
   `CaptchaChallenge` with image bytes (≤512 KiB cap) — unchanged.
2. **Solver runs locally on the image bytes, in memory, once per
   challenge image.** It sees *only* the image and the measured answer
   constraints (expected length/charset, once Phase E supplies them).
   It never sees the username, password, cookies, or any session state.
3. On a confident result, the answer field is **pre-filled** and shown
   to the student next to the image, visibly marked as auto-filled and
   editable. On low confidence or failure, the field stays empty.
4. **The student taps Sign in.** That tap — and only that tap — calls
   `AttemptGate::begin(user_initiated = true, now)` and sends the one
   POST (PHASE-F §3.2 step 2). The solver never submits, never holds a
   permit, never triggers a POST, directly or via a timer.
5. Outcome handling is byte-for-byte the manual flow: success →
   `Active`; `CaptchaWrong` → fresh challenge, budget consumed,
   cooldown; and so on. The gate does not know or care whether the
   typed answer came from fingers or OCR.

**Why pre-fill + human submit, never auto-submit [I]:** it keeps
`user_initiated = true` honest (the gate refuses non-user-initiated
attempts first, before mutating state — `auth.rs:334-339`),
`AUTOMATIC_CREDENTIAL_REPLAY = false` (`auth.rs:32-37`) stays literally
true, the student can eyeball image-vs-text and fix a misread before it
costs an attempt, and a wrong solve degrades to "student corrects the
field" instead of "budget spent". Auto-submit would need its own
decision and would break all four properties; this design does not
offer it.

### 3.2 Interface draft

Owned by the clean core's session orchestration; implementations
(ML Kit / Tesseract / custom) injected behind it; default implementation
is `ManualOnly` (always declines), which is also what ships until
Kunal's go-ahead. Kotlin-side, since all three engines are Android
libraries; the Rust state machine only ever receives the final string
the student submitted, exactly as today.

```kotlin
// Draft only — not in the tree. Names follow PHASE-F vocabulary.
interface CaptchaSolver {
    /** Solve one challenge image. Pure local computation:
     *  no network, no credentials, no persistence, no logging of
     *  image or answer. Called at most once per challenge image. */
    suspend fun solve(request: SolveRequest): SolveResult
}

data class SolveRequest(
    val imageBytes: ByteArray,          // ≤ MAX_CAPTCHA_IMAGE_BYTES (512 KiB)
    val expectedLength: Int?,           // null until Phase E measures it
    val charset: String?,               // null until Phase E measures it
)

sealed interface SolveResult {
    /** Confident enough to pre-fill. Student still reviews + submits. */
    data class Filled(val text: String, val confidence: Float) : SolveResult
    /** Anything else: low confidence, decode failure, engine error,
     *  timeout, solver disabled. Field stays empty; manual entry. */
    data object Declined : SolveResult
}
```

Rules the interface contract must enforce, whichever engine sits behind
it:

- **Image bytes in, text-or-decline out.** No other input exists. There
  is deliberately no parameter through which a credential, cookie or
  identifier could reach the solver.
- **Confidence is engine-local and calibrated per engine** (§2.5);
  thresholds are per-implementation constants set from measured
  calibration, never a shared magic number. Confidence values are
  never compared across engines and never shown to the student as a
  percentage promise.
- **One run per challenge image.** A declined solve does not fetch a
  fresh captcha to try again (challenge-farming, §5.3). The student
  may refresh manually (PHASE-F §3.2 step 1, rate-shaped); the new
  image gets its one run. Solver runs are not credential attempts and
  consume no gate budget — but they are capped anyway, by design.
- **Timeout + cancellation:** solving is bounded (proposed: ~2 s,
  set at implementation); timeout = `Declined`. Backing out of the
  screen cancels the solve; nothing is left running.
- **No persistence, no logging:** image and answer live in memory for
  the challenge's lifetime, same as the manual flow (PHASE-F §3.3).
  Telemetry, if any ever exists, may count filled/declined/wrong
  outcomes in aggregate on-device; it may never record image, answer,
  or per-student solve history. Default: no telemetry.
- **Failure is silent and total:** any exception, OOM, native crash
  guard, or malformed image → `Declined` → manual field. The login
  screen must be fully usable with the solver module absent.

### 3.3 Attempt budget: the invariants that do not move

- **One permit = one POST, ever.** `AttemptGate` semantics are
  untouched: one in flight, consumed by value, cooldown 30 s doubling
  to a 30 min cap, lockout exits as designed (`auth.rs:181-228`,
  PHASE-F §3). Auto-fill changes who typed the captcha answer; it
  changes nothing about submission.
- **A wrong auto-filled answer that the student submits is a normal
  `CaptchaWrong`**: budget consumed, cooldown, fresh challenge. The
  design does not ask for a refund path, because whether the ERP
  counts it toward lockout is unknown [O] and the safe assumption is
  already baked into the gate.
- **No retry loop, in any layer:** solver decline → manual; wrong
  captcha → cooldown + student decides; transport never retries the
  login POST (`retry: false`, `http.rs:57-69`). The legacy
  `MAX_CAPTCHA_ATTEMPTS = 40` loop (PHASE-F §2.4) is the anti-pattern
  this design exists to not repeat.
- **Extra guard proposed for auto-fill specifically [I]:** after a
  submitted auto-filled answer comes back `CaptchaWrong`, auto-fill
  disables itself for the rest of that sign-in session (student types
  the next one) and, if it happens repeatedly across sessions, the
  setting surfaces a "auto-fill isn't working for your captcha — turn
  it off?" prompt. One wrong solve must not become a pattern of wasted
  attempts. (Exact counters set at implementation; principle fixed
  here.)

### 3.4 Feature-flag / gate design: default OFF, Kunal-gated

Three independent gates, all of which must be open; closing any one
returns the app to pure manual:

1. **Build gate (strongest):** until Kunal's go-ahead, the solver
   module, its dependency and any model file are **not in the tree and
   not in the APK** — not "present but flagged off". A dormant solver
   in a shipped binary is a hidden-feature / review-evasion risk
   (§5.2) and dead weight. When built, it lands as its own module so
   excision is one deletion.
2. **Release gate:** even after implementation, auto-fill ships only in
   a build Kunal explicitly approves for it, with store-listing copy
   that describes it honestly (no hidden behaviour). The Phase F
   absence audit (PHASE-F §11 item 8: grep proves no captcha solver)
   is updated *in that same change*, on the record — never quietly.
3. **User gate:** in-app setting, **default OFF**, opt-in per student,
   plain-language explanation on the toggle ("the app will try to read
   the captcha image on this phone and fill the box; you check it and
   tap Sign in; the image never leaves your phone"). Turning it off is
   one tap and takes effect immediately.

Explicitly **not** a gate: remote config. No server-side flag may
enable auto-fill (Play hidden-feature risk, and there is no server in
v1 anyway). A remote *kill* switch that only disables is acceptable if
a config channel ever exists; enabling is build + user only. Kunal's
go-ahead, when it comes, gets a dated line in `docs/COORDINATION.md`
Decisions log like every other decision.

---

## 4. Risks

### 4.1 Lockout: the unknown that prices everything

Lockout policy is unmeasured [O] (#9): attempts allowed, duration,
unlock route, and whether wrong captchas count. Until Phase E sources
it by asking, every wrong solve must be priced as "possibly one step
toward locking the student out of his own ERP" — during admit-card or
exam-registration windows, that is a serious harm from a convenience
feature. Mitigations already in the design: pre-fill + human review
(student catches misreads before submit), confidence threshold from
measured calibration, one solver run per image, self-disable after a
wrong auto-filled submission (§3.3), gate cooldowns unchanged, and no
retry loop anywhere. **If Phase E finds a tight lockout (few attempts,
long lock, office-visit unlock), the honest recommendation may be:
don't ship auto-fill at all.** That call is Kunal's, with the numbers
in hand.

### 4.2 Terms and store policy

- **MasterSoft/MITAOE terms: unread [O]** (PLAN F22). Automated solving
  circumvents a deliberate control; whether the ERP's terms prohibit
  automated access, and what the consequence is (account action,
  college complaint, takedown demand under D2), must be read *before*
  implementation, not after. This prep does not pre-judge that reading.
- **Google Play:** the Device and Network Abuse policy prohibits apps
  that access a service in a manner that violates its Terms of Service
  or circumvent security protections, and the Deceptive Behavior policy
  prohibits hidden/dormant features and review-evading behaviour
  (support.google.com/googleplay/android-developer, checked Dec 2026).
  Hence §3.4: nothing dormant in the binary, no remote enable, honest
  listing copy. Distribution is still D2-undecided (Play vs sideload);
  sideloading does not remove the ERP-terms question.
- **Precedent honesty:** Vitap Mate solving VTOP's captcha is not
  evidence that MasterSoft permits solving theirs. Different vendor,
  different terms, different college.

### 4.3 Behavioural risks: loops and farming

- **Retry loop:** the failure mode of every naive implementation
  (solve → submit → wrong → refresh → solve …). Forbidden at every
  layer (§3.3); the gate makes it structurally impossible without
  rewriting the gate, which is itself a reviewed, on-record change.
- **Challenge-farming:** refreshing the captcha repeatedly to get an
  "easier" image the solver likes. Forbidden: one run per image, no
  solver-triggered refresh; manual refresh stays rate-shaped as
  already designed. Farming is also extra load on the ERP and the
  fastest way to look like a bot to any rate limiter.
- **Bot-profile risk:** even honest auto-fill makes login timing more
  uniform. Pre-fill + human tap keeps a human in the loop and human
  timing; another reason auto-submit is not offered (§3.1).
- **Silent degradation:** generator change → confidence stays high,
  accuracy collapses → wasted attempts. Mitigated by §3.3 self-disable
  and by treating any `CaptchaWrong` on an auto-filled answer as a
  signal, not noise. No silent model updates: a new model ships in a
  new build, on the record.

### 4.4 Privacy and custody

On-device solving keeps the image on the phone — the only acceptable
custody (§2.4). Residual items: ML Kit's metrics disclosure obligation
(§2.1) if that engine is chosen; training-sample custody if the custom
model is chosen (§2.3); and the standing rule that captcha image/answer
are never persisted, logged, or put in fixtures with real values
(PHASE-F §3.3). The solver interface (§3.2) is shaped so credentials
cannot reach it even by accident.

### 4.5 What auto-fill does not fix

Session expiry, concurrent-session kicks, ERP downtime, drift — all
unchanged. If Phase E shows long sessions + Remember Me skipping
captcha, auto-fill's value is near zero and the correct outcome of
this prep is "prepared, measured, not needed". That is a success
state, not a failure.

---

## 5. Implementation checklist — for when Kunal says go

Nothing below starts on this document's authority. Step 0 is the gate;
every later step assumes it passed.

0. **Kunal's explicit go-ahead**, recorded dated in
   `docs/COORDINATION.md` Decisions log, naming the scope (which
   engine spike, sample collection yes/no). Manual login already
   shipped and working first — auto-fill never lands before or with
   the first login increment.
1. Phase E measurements (§1.3) complete: captcha format/length/charset/
   distortion, frequency, Remember Me, session lifetime, failure
   wording. If friction is measured near-zero, stop and report —
   don't build.
2. Lockout policy sourced by asking (never probing); wrong-captcha
   counting answered or still assumed-counts. If lockout is tight,
   surface the §4.1 recommendation before building.
3. Terms read: MasterSoft/MITAOE automated-access terms (F22) + Play
   policy re-check; summary to Kunal; his call recorded. If terms
   prohibit it, stop.
4. Engine spike, in order: ML Kit bundled → Tesseract (whitelist,
   single-line, no dictionary, preprocessing) → custom model only if
   both fail and friction justifies it. Same held-out set, §2.5
   protocol, exact-match + calibration + latency + size numbers
   reported. No candidate clears Kunal's bar → stop, manual stays.
5. If custom model: synthetic generation from measured parameters
   first; consented real samples only under §2.3 custody; training +
   evaluation code outside the app tree; model card (data source,
   exact-match, calibration, known failure modes) committed as docs.
6. Implement behind §3.2 interface in its own module; `ManualOnly`
   remains the default; solver sees image bytes only; one run per
   image; timeout; no persistence/logging; self-disable after wrong
   auto-filled submission (§3.3).
7. Setting UI: default OFF, opt-in, plain-language explanation
   (EN/HI/MR strings via branding owner), auto-filled state visibly
   marked and editable, manual field always present.
8. Tests (fixtures only, invented captcha images — never real ones in
   repo): interface contract (decline paths, timeout, oversized image,
   malformed bytes), state-machine integration (solver cannot submit,
   cannot hold a permit, wrong auto-fill = normal `CaptchaWrong` +
   cooldown + self-disable), absence audits updated on-record
   (PHASE-F §11 item 8), size delta measured on release build,
   licence texts added (ML Kit terms/disclosure or Apache/MIT as
   applicable).
9. Device pass on the friend's phone with consent: his login, his tap,
   auto-fill on and off, wrong-fill path observed if it happens
   naturally (never induced by submitting known-wrong answers).
10. Release only in a Kunal-approved build with honest listing copy;
    5-loop testing phase (PLAN §9) counts recorded; COORDINATION
    updated with engine, numbers, and the exact gate state.
11. Post-release watch: `CaptchaWrong` rate on auto-filled answers
    (on-device aggregate only, §3.2), generator-drift check each
    semester, retrain/re-spike or disable honestly if accuracy drops.

---

## 6. Summary for the coordinator

- Known: text captcha + Remember Me on the login page [V]; our 512 KiB
  image cap [V, repo]. Everything else — format, length, charset,
  distortion, frequency, lockout, terms — is [O] and listed, not
  guessed (§1.2, 11 unknowns; §1.3, 15 Phase E measurements).
- Options compared: 5 (manual baseline, ML Kit bundled, Tesseract,
  custom model, server-side ruled out on custody) with size / accuracy /
  licence / offline trade-offs and an exact-match evaluation protocol
  (§2). No downloads, no installs, research only.
- Plug point: `CaptchaChallenge` state only; image-bytes-in /
  text-or-decline interface draft; pre-fill + student taps Sign in;
  solver never submits, never sees credentials; one run per image;
  manual fallback permanent (§3).
- Invariants untouched: one permit = one POST, `AttemptGate` cooldowns,
  `AUTOMATIC_CREDENTIAL_REPLAY = false`, no retry loop, no
  challenge-farming (§3.3).
- Gates: build gate (not in tree/APK until go-ahead) + release gate
  (Kunal-approved build, honest copy, audit updated on-record) + user
  gate (default OFF opt-in). No remote enable (§3.4).
- Risks priced: unknown lockout (§4.1), unread terms + Play policy
  (§4.2), loops/farming/drift (§4.3), custody (§4.4).
- Checklist: 12 steps (0–11) for go-time, each with a stop condition
  (§5).
- **App code touched: none. Login flow touched: none. ERP contacted:
  no. Credentials: none. Payment: still out.**
