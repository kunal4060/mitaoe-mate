# Improvement Exam Registration — write action

Kunal's order (22 Dec 2026, 09:05 IST): the submit happens in the
app for real. **Payment never does.** If exam fees are demanded,
the app stops there, flags it, and sends the student to the ERP
portal — a payment page is never opened, followed or rendered in
the app. A real submit is never exercised in tests; mock only.

## What is real, what is not

- **Real (verified):** the menu item exists —
  `Examination > Student Related > Improvement Exam Registration`
  (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md). Navigation is by that
  label through the session menu map; hrefs are session-encrypted
  and never stored.
- **Not captured:** the form itself. No field name, subject
  option, submit label, action or response wording is assumed
  anywhere in the implementation. Everything is discovered from
  the served page verbatim, and anything unreadable or ambiguous
  is drift (`UnrecognisedLayout`), never a guess.

## Implementation

- `rust/erp-client/src/improvement_exam.rs` — discovery,
  payment-shaped detection, selection validation, confirmation
  summary, response classification.
- `rust/erp-client/src/client.rs` —
  `fetch_improvement_exam` / `prepare_improvement_exam` /
  `submit_improvement_exam` on the authenticated session.
- `features/exams/.../ImprovementExamSeam.kt` — UI seam
  (gateway interface, gate logic, entry card, confirmation
  dialog). **Demo is disabled unconditionally**; no FFI gateway
  is wired yet, so the entry currently renders disabled for real
  accounts too ("ERP sync isn't wired yet") rather than
  pretending. Wiring the gateway is the FFI layer's step.
- Tests: `rust/erp-client/tests/improvement_exam.rs` (scripted
  mock transport, invented pages), one unit test for the payment
  tokenizer, `ImprovementExamGateTest.kt` for the UI gate.

### Discovery (verbatim or drift)

- Candidate form = the single POST form with named fillable
  fields. Zero candidates → already-registered wording check,
  else drift. Two candidates → drift (which one registers is
  never guessed). Multipart, password/file/image inputs,
  unnamed or duplicate fields, zero or multiple submit controls
  → drift.
- Fields keep served names, labels (label-for / wrapping /
  following-text / aria / placeholder / preceding text, in that
  order), required/disabled/readonly, maxlength. Subject options
  keep served values and printed labels verbatim (whitespace
  collapsed only). Hidden fields are carried verbatim into the
  POST and never reach the UI; readonly fields submit as served
  and appear in the summary.
- Selections validate against the served options only: unserved
  values, disabled options, duplicates, missing fields (defaults
  are never silently submitted), empty required fields and an
  all-empty choice selection all refuse before any POST.

### Payment refusal (fail-closed)

Scanned for a payment shape (whole-token matching, camelCase
split — "feedback" never trips "fee", "payload" never trips
"pay"; printed currency amounts count):

- the form `action`, field names/ids/labels/placeholders
  (hidden field **names** included, values never),
- option labels and values,
- submit/button/anchor labels inside the form,
- visible text **inside the form** (scoped: the portal menu's
  own "Online Payment" anchor is on every page and must not
  false-flag every registration),
- every redirect `Location` on fetch and after submit, and the
  landed page path.

Any hit ⇒ refuse + `PaymentFlag` (signal kind, matched token,
served label verbatim when there is one, and the guidance to
complete it on the ERP portal). Zero POSTs, nothing submittable
stored, the payment page is never fetched. A fee demanded in
the post-submit response or redirect flags the same way with
`post_sent: true`.

### Confirmation, one POST, unknown outcome

- `prepare` validates and returns the mandatory summary (served
  field labels, chosen option labels verbatim) plus a
  single-use, non-`Clone` confirmation token bound to the exact
  prepared POST pairs. There is no submit path that skips it.
- `submit` consumes the token **before** sending. Double-tap,
  stale token (re-prepare / re-fetch), or a second submit
  refuses with zero requests. The POST is `retry: false`; the
  transport never resends.
- Outcomes are terminal: `Registered` (explicit success wording
  only), `AlreadyRegistered`, `PaymentRequired`, `Rejected`,
  `NotSent` (no bytes left; confirmation still consumed —
  re-fetch and re-confirm), `OutcomeUnknown` (sent but
  unclassifiable: timeout, 5xx, session bounce, 307/308 which
  would re-POST, off-origin redirect, unrecognised wording).
  Unknown is **never retried**; the student checks the ERP.
  Same-origin redirects after the POST are followed as GET only,
  each `Location` payment-checked first.

## Capture checklist (before first real submit)

Capture from a real session, redacted (no cookies, no encrypted
hrefs, no personal values, no hidden token values — names only):

- [ ] The served form HTML (redacted): field names/types/order,
      labels and how they associate, required markers, subject
      option values + labels verbatim, pre-checked/pre-selected
      defaults, disabled options.
- [ ] Submit control(s): count, served label(s), name/value;
      any Save-Draft/second submit, reset/button controls, JS
      validation or confirm dialogs, captcha presence.
- [ ] Form `action` shape (host + whether the path is
      session-encrypted), method, enctype.
- [ ] **Fee behaviour:** does the form print any fee/amount/
      charges text, a fee field, or a pay button? Does submit
      lead to a fee/payment step (redirect or wording)? Exact
      wording, redacted. (Expected: the payment flag trips and
      the student finishes on the ERP — confirm that is the
      real flow, and that no fee-free path is being blocked by a
      false-positive token; check encrypted href segments never
      tokenise to a payment word.)
- [ ] Response wording verbatim for: success, already
      registered, validation rejection, registration
      closed/not eligible, no subjects available. Replace the
      generic markers in `classify_response` /
      `already_registered_wording` with the captured wording.
- [ ] Redirect chain after submit (status codes only): 302/303
      to a confirmation page vs 200 in place; any 307/308.
- [ ] Reopening the page after registering: form again, status
      table, or already-registered wording? Can a registration
      be edited/cancelled from the same form (second submit
      semantics)?
- [ ] Session expiry mid-flow behaviour (bounce to login on
      fetch vs on submit) and whether the menu is present on the
      form page.
- [ ] Whether subjects are checkboxes, radios, a select, or
      per-row buttons/links (row-action shape is not currently
      supported and would be drift by design until captured).
- [ ] Deadline/window text printed on the page, if any, for the
      UI to show verbatim.

Until this capture lands, the action is safe to ship disabled:
discovery fails closed as drift or payment-flag on anything it
does not recognise, and the UI entry is disabled in demo and
unwired for real accounts.
