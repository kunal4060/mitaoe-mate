# Feedback Submission — write path and real-capture checklist

Order (Kunal, 22 Dec 2026): submit-type work must really submit from the
app; payment never; testing must never really submit from the friend's
account — build up to the form, mock tests only.

## What is known (real)

- Menu: **Academic > FeedBack > Feedback Submission** exists.
- **Academic > Student Related > Student Course Feedback** also exists in
  the menu — a distinct item; which page(s) carry the actual submission
  form is not yet captured.
- Source: `docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`.
- Form fields, questions and rating scale were **not** captured. Nothing
  in the write path invents them.

## What is built

`rust/erp-client/src/feedback_write.rs` (+ `tests/feedback_write.rs`,
mock transport only):

- **Form discovery, as served**: field names, hidden fields, printed
  labels/questions, printed option labels/values verbatim (the rating
  scale is exactly the printed options), checked/selected/prefilled
  defaults, the submit control. Course/faculty/question/remarks role is
  UI grouping from the printed label; submission maps by served name.
- **Loud refusal, never a guess**: no candidate form, several candidate
  POST forms, GET form, off-origin action, login bounce, payment-shaped
  form, file/multipart form, unnamed control, question with no printed
  label, duplicate field names, ambiguous submit controls, unread
  `data-val-*` validation, invented option values, missing
  printed-required answers, and unanswered fields whose required-ness
  the page does not print (`Requiredness::Unknown` is not "optional").
- **Already-submitted / read-only**: the ERP's printed message is shown
  verbatim; no submit is offered. Printed notices beside an enabled
  form (one course done, another pending) ride along verbatim.
- **One confirmation = one POST**: `PreparedFeedback` carries a verbatim
  confirmation summary (printed label → chosen printed option label),
  a spent flag checked-and-set before the single send, `retry: false`.
  Double-submit from one confirmation is impossible; every outcome
  (submitted / rejected / never-sent / unknown) is terminal for that
  confirmation. Unknown outcomes are never auto-retried — read the
  feedback status back first (read side:
  `rust/erp-proto/src/parsers/feedback.rs`, untouched).
- **Outcome honesty**: success/rejection only from printed wording on
  the response, returned verbatim. Redirect, 5xx, login bounce or an
  unreadable page is `Unknown`, never "probably submitted".
- **UI seam**: `FeedbackPageState::ui_model(mode)` renders the
  discovered schema (printed labels/options only, no hidden fields or
  action). Demo mode renders with submit disabled and `prepare`
  refuses; terminal states never enable submit. No Kotlin feedback
  screen exists yet — the screen binds to this seam, it does not
  hardcode questions or a scale.
- **Session wiring**: the caller supplies session headers (cookie/
  referer) from the signed-in client hop; discovery takes the
  menu-resolved page URL and resolves the form action on-origin.

## Real-capture checklist (read-only; submit NOTHING)

On the next authorised read-only session, open Academic > FeedBack >
Feedback Submission and (separately) Academic > Student Related >
Student Course Feedback, and record — without submitting, without
personal details:

1. Which item(s) show a form, a course/faculty list, or a status grid;
   how a course/faculty is chosen (select, row link, popup?) and
   whether choosing one reloads the form (GET/POST, field names).
2. Every printed field in order: label/question verbatim, control type
   (radio/select/checkbox/text/textarea), field name, option labels
   **and** values verbatim (the real rating scale), defaults
   checked/selected/prefilled, disabled controls.
3. Required markers as printed (`*`, `required`, `data-val-*` rules —
   list every `data-val-*` attribute name), optional wording, maxlengths.
4. Form mechanics: method, action shape (same-page or distinct),
   enctype, hidden field names (names only, never values), submit
   control label/name/value, any draft/save button, any `onsubmit`/JS
   validation, captcha presence.
5. Already-submitted state: exact printed wording, whether controls
   render disabled or the form disappears, per-course vs whole-form.
6. Whether the two menu items lead to the same form or different ones,
   and which the app should navigate to.
7. Success/rejection wording and redirect behaviour — **only** from a
   submission the account owner themselves makes in the browser, never
   from an app/test submit. Until then, unrecognised responses stay
   `Unknown` by design.
8. Read-back: how the read-side status (pending/submitted per course)
   prints after submission, so an unknown outcome can be resolved
   without re-submitting.

After capture: add the captured shape as a fixture, confirm discovery
matches it field-for-field, wire the screen + client hop, and only then
enable live submit for the student's own account with the two-step
confirmation.
