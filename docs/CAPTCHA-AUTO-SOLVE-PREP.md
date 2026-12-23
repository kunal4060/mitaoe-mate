# Auto-captcha solve — prep (22 Dec 2026); NOT shipped: manual only, uncalibrated/off (23 Dec 2026)

Written 22 Dec 2026 on Kunal's order: *"auto captcha ke liye jo bhi
lagega bana ke rakh, bolu toh add kar dena"* + *"ek agent ko kaam pe
lagade iske liye"*. His decision the same morning: **manual captcha
first, auto try later**. So this file + `rust/erp-proto/src/captcha_solver.rs`
are everything that can be prepared now, kept **unwired and disabled**.
Nothing here is called by the app, the login flow, or MCP. Enabling is
a separate, explicit decision by Kunal (checklist in §7).

> **Current truth (23 Dec 2026): auto-captcha is uncalibrated/off and
> the shipped login is manual captcha only**
> (`REAL_ERP_LOGIN_ENABLED = true`; `AUTO_CAPTCHA_CALIBRATED = false`).
> The 22 Dec activation note below is history, not shipped behaviour;
> nothing auto-fills a captcha until calibration + enable bar + F22 pass.
>
> **Activation update (22 Dec 2026, 08:20 IST; history):** Kunal gave that
> decision — *"login me AUTO CAPTCHA laga do"*. The solver is now wired
> into `rust/erp-proto/src/login_flow.rs` (auto first once per challenge,
> manual fallback, max 1 auto attempt/login, one permit = one POST) with a
> template-classifier pipeline + train/evaluate harness tested on synthetic
> captchas, and the Kotlin captcha field wired (then behind the demo-only gate; gate open since 23 Dec, manual only).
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
  → preprocess (Otsu + polarity)   [captcha_solver.rs, done]
  → denoise + column_segments      [captcha_solver.rs, done, §10]
  → per-cell classify (template built, zero templates shipped;
    CNN / OCR spike only if capture demands it)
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
That choice is impossible before capture; the template classifier
that exists declines merged glyphs to manual rather than splitting
them (§10.2).

## 4. Safety policy (already in code, `captcha_solver.rs`)

- `AUTO_CAPTCHA_ENABLED = true` (Kunal's 22 Dec activation) but
  `AUTO_CAPTCHA_CALIBRATED = false` — constants, not settings, both
  pinned by tests. The solver runs first and declines (zero
  templates), so manual is still the only flow that can submit.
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
   Collection lands in the §9 format; the gate counts **held-out**
   samples, so ≥200 held-out is the bar (train samples are on top).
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
| Tests (16) | `rust/erp-proto/tests/captcha_solver_prep.rs` | Done |
| Classifier (template/CNN/OCR) | `captcha_solver.rs` | Template classifier built, ships with **zero templates** |
| Training/sample data | — | **None** (needs consent capture) |
| Login-flow wiring, UI auto-fill | `login_flow.rs` + Kotlin field | Wired 22 Dec, manual fallback |
| Master switch | `AUTO_CAPTCHA_ENABLED` | `true` |
| Calibration gate | `AUTO_CAPTCHA_CALIBRATED` | **`false`** until §9 gate passes on real samples |
| Sample format + gate tooling | `captcha_solver.rs` (§9) | Done, synthetic-tested only |
| Calibration tests (8) | `rust/erp-proto/tests/captcha_calibration.rs` | Done |
| Robustness tests (1 + 1 ignored diagnostic) | `rust/erp-proto/tests/captcha_robustness.rs` | Done, §10 |

## 7. Enable checklist (when Kunal says "add kar de")

1. Phase 2 capture done: captcha format/length/charset known, ≥200
   labelled samples with consent (§5.1). *(Blocked on capture, not code.)*
2. Pick approach by spike results (§2): template vs CNN vs OCR.
3. Train/evaluate via `calibrate_from_collection` (§9); the
   `calibration_gate` verdict must be eligible-for-flip-review
   (consented provenance, ≥200 held-out, ≥95% exact-match, ≥99%
   submitted accuracy, zero train/held-out overlap).
4. Wire login flow: fetch image → `solve()` → `decide()` → auto-fill
   or manual; student can always override/edit before submitting.
5. Flip `AUTO_CAPTCHA_CALIBRATED` to `true` (separate reviewed
   change on Kunal's word — the gate flips nothing by itself);
   update the pinned tests.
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

## 9. Calibration tooling (built 22 Dec 2026, synthetic only)

Everything calibration day needs except the samples themselves, in
`rust/erp-proto/src/captcha_solver.rs`, tested by
`rust/erp-proto/tests/captcha_calibration.rs` (8 tests). **No ERP
login was made for this, no real captcha was captured, and no sample
comes from a real account.** `AUTO_CAPTCHA_CALIBRATED` stays `false`.

### 9.1 Sample-collection format (version 1)

Plain text, one sample per line, decoded grayscale (the collector
decodes whatever encoded format capture eventually shows; the format
stores pixels, not ERP bytes):

```text
MITAOE-CAPTCHA-SAMPLES 1
source=synthetic
consent=not-applicable
sample id=syn-0001 split=train width=2 height=1 label=A1 gray_hex=1ef0
end count=1 checksum=<16 lowercase hex>
```

- `source` is `synthetic` or `consented-manual`; `consent` is
  `not-applicable` or `explicit`. Pairing is strict:
  synthetic⇔not-applicable, consented-manual⇔explicit. Anything else
  is rejected.
- `id` is an opaque collector token (`[A-Za-z0-9._-]`, ≤64 chars) —
  never a username, registration number, or anything account-derived.
- `split` is `train` or `held-out`, assigned at collection time
  (`deterministic_split`, ~70/30 from the id) and stored. Never
  reassigned after seeing solver results.
- `label` is the answer the student typed (≤16 printable ASCII, no
  space/`=`/`#`). `gray_hex` is exactly `width*height` lowercase-hex
  bytes, row-major, 0 = black.
- `end` carries the sample count and an FNV-1a checksum of every
  preceding line (accident/truncation detector, not a signature).
- The parser is strict and refuses rather than repairs: unknown
  fields, blank lines, duplicate ids, duplicate images (same
  dimensions+pixels under any label/split — that is count-padding,
  leakage, or a conflicting label), bad shapes, count/checksum
  mismatch, and caps (10,000 samples, 32M total pixels, 96 MiB file).
- There is deliberately **no field** for username, password, cookie,
  session, token, URL, or timestamp; a file containing one
  (`password=…` etc.) is rejected by name, and errors never echo the
  rejected value or any label. `Debug` on samples/collections shows
  the aggregate profile only.
- `CollectionProfile` is the shareable summary: split counts,
  distinct dimensions, label-length histogram, observed charset.
  That is what first answers §1's unknowns (size/length/charset).

A real collection file contains labelled captcha images: treat it as
private. **Never commit one to the public repo**; keep it local to
the collector's machine and share only the profile + gate report.

### 9.2 The gate (`calibration_gate`)

`calibrate_from_collection` trains templates on the train split only,
measures on the held-out split only, and judges with
`calibration_gate`, which reports **every** blocker, integer-exact:

| Condition | Bar |
|---|---|
| Provenance | `consented-manual` + `explicit` consent (synthetic always blocks) |
| Held-out samples | ≥200 (`MIN_CALIBRATION_SAMPLES`) |
| Exact-match accuracy (held-out) | ≥95% (`MIN_EXACT_MATCH_MILLI = 950`) |
| Submitted accuracy (at/above confidence threshold) | ≥99% (`MIN_SUBMITTED_ACCURACY_MILLI = 990`), ≥1 submission |
| Train/held-out image overlap | 0 (zero by construction; duplicate images are rejected) |
| Report consistency | counts must not contradict each other |

Two deliberate properties:

1. **Synthetic data cannot pass.** A perfect 200-held-out synthetic
   run is in the tests and its only blocker is `SyntheticSource`.
   (`meets_enable_bar` alone is numbers-only and synthetic-satisfiable
   by design; it must never be the flip decision.)
2. **Eligible ≠ calibrated.** An empty blocker list means
   *eligible for flip review*: a human may then propose flipping
   `AUTO_CAPTCHA_CALIBRATED` in a separate reviewed change on Kunal's
   word (§7). The gate flips nothing by itself.

### 9.3 Future collection protocol (not done, needs Kunal + consent)

1. Only during the student's own normal manual logins, with explicit
   consent recorded first; typed answer = label. No extra logins for
   harvesting, no failed-login probing, no other students' captchas.
2. Assign id + split at capture time; write the §9.1 format locally;
   never commit the file.
3. Until held-out ≥200, report only the profile (dimensions, label
   lengths, charset) — that alone settles §1's format unknowns.
4. At ≥200 held-out: `calibrate_from_collection`, read every
   blocker, and only an eligible verdict goes to Kunal for the §7
   flip decision.

## 10. Background robustness work (22 Dec 2026, 09:51 IST order)

Kunal: *"app manual captcha pe chalega, auto-captcha kaam background
chalu rakho, app mat roko."* This section is that background work.
It touched only `captcha_solver.rs`, the `captcha_*` tests, and this
doc. **Nothing about the shipped behaviour changed:**
`AUTO_CAPTCHA_CALIBRATED` is still `false`, `decide()` still returns
`AskManual` for every outcome, the shipped solver still has zero
templates, and no real sample, login, or credential was involved.
The app neither waits for nor depends on any of this.

### 10.1 Protocol

Templates train once on 6 clean canonical synthetic answers (24
character cells, charset `ABKMXYZ0129`, 5×7 glyphs at 2×). Each
family below is measured on **200 held-out synthetic captchas**
(answers disjoint from training, same answer set per family,
deterministic seeds) rendered with one distortion family: scale,
per-glyph rotation, salt-and-pepper noise, contrast, inversion,
stroke weight, baseline jitter, and a combined family.
`tests/captcha_robustness.rs` prints the exact counts
(`--nocapture`) and pins floors a little under them.
"Submitted" = answers the confidence gate would let through
(`decide_with_policy(true, true, …)` measured independently of the
calibration constant, as in §5).

### 10.2 What changed in the classifier

1. **Polarity normalization** (`preprocess`): if the dark side of
   the Otsu split is the majority, the render is light-on-dark and
   binarization inverts. Before: inverted captchas were one solid
   blob, 0/200.
2. **Speckle denoise + pinhole fill** (`denoise_binary`, inside
   `extract_cells`): ink components that are tiny (≤3 px) or much
   shorter *and* smaller than the largest component are dropped;
   background pixels with ≥7 ink neighbours become ink. Before:
   40 salt speckles invented segments and every answer declined,
   0/200. Noise *lines* are deliberately not removed (a line is a
   large component; deleting large components deletes strokes) —
   merged/touching glyphs still decline to manual.
3. **Over-segmentation merge** (`extract_cells_expected`): when the
   answer length is known (solver config / training label) and
   segmentation produced too many runs (severed glyph, surviving
   fragment), adjacent runs merge smallest-gap-first down to the
   expected count. Under-segmentation is never split — that stays
   a manual decline.
4. **Area-average normalization** (`normalize_cell`): exact
   coverage-weighted resize (ink at ≥30% box coverage) with partial
   aspect normalization (height fills, width follows the square
   root of the aspect change). Nearest-neighbour stretch aliased
   off-scale glyphs below the confidence gate; full aspect
   preservation was measured and lost (rotated bounding boxes grow
   and shrink the glyph away from its template: rotation-15°
   exact-match 66/200 vs 111/200 for stretch, before augmentation).
5. **Shift-tolerant similarity**: pixel agreement maximized over
   ±1 px shifts with a 4-per-mille-per-step penalty, computed as
   packed-bitmask popcounts (72 per template) so thousands of
   augmented templates still classify in milliseconds.
6. **Training augmentation** (`train_from_labelled`): each labelled
   cell contributes up to 17 templates — itself, ±1 px shifts,
   1–2 px dilate/erode, ±6°/±12°/±18° rotations, 0.88×/1.12×
   rescalings — deduplicated per cell. `TrainReport::templates`
   counts augmented templates.
7. **Margin-aware confidence**: confidence = winning similarity +
   half the margin over the best different label (ambiguity cap
   unchanged). Correct distorted cells routinely score 800–899 with
   margins ≥60 while wrong cells score below ~850 with small
   margins; raw agreement alone left correctly-read answers below
   the unchanged 900 gate. This mapping is synthetic-calibrated
   and must be re-measured on real samples at calibration time.

### 10.3 Measured held-out counts (200 per family, 2,600 total)

Baseline = same generator and protocol before this work
(exact / submitted). Final per-char counts are 800/800 unless noted.

| Family | Baseline exact/submitted | Final exact | Final submitted (= submitted-exact) |
|---|---|---|---|
| clean | 200 / 200 | 200 | 200 |
| scale 1.2× | 200 / 0 | 200 | 58 |
| scale 3.4× | 200 / 0 | 200 | 200 |
| scale mixed 1.3–3.2× | 200 / 73 | 200 | 171 |
| rotation ±8°/glyph | 189 / 28 | 200 | 151 |
| rotation ±15°/glyph | 124 / 1 | 184 (783/800 chars) | 21 |
| salt 40 + pepper 40 | 0 / 0 | 189 (770/800) | 70 |
| heavy noise (salt 120, pepper 80, jitter ±25) | 0 / 0 | 194 (782/800) | 150 |
| low contrast + jitter | 200 / 200 | 200 | 200 |
| inverted (light on dark) | 0 / 0 | 200 | 200 |
| bold stroke (+1 px dilation) | — * | 200 | 58 |
| baseline jitter ±3, tight spacing | 200 / 200 | 200 | 200 |
| combined scale+rotation±10°+noise+jitter | 1 / 0 | 190 (790/800) | 23 |

\* The bold family's generator was corrected mid-work (glyph-space
dilation closed glyph counters entirely — not a font weight); its
baseline is not comparable and is not claimed.

In every family, **submitted-exact equals submitted** (100%
submitted accuracy on this synthetic set, above the 99% bar) — the
gate lets through fewer answers than it reads correctly, which is
the safe direction: the rest go to manual entry, costing nothing.

Honest limits, unchanged: this is one synthetic font/charset.
Rotation ±15° and the combined family still mostly fall back to
manual (submitted 21/200 and 23/200) — acceptable while manual is
the shipped flow, and exactly what real labelled samples (which
contain the ERP's actual distortion distribution, trained with the
same augmentation) are needed to judge. None of these numbers is
ERP accuracy, and none of them moves the §9 gate: a synthetic
collection still blocks on provenance alone.
