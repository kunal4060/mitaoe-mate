# Hostel Leave Apply — write path + capture checklist

Kunal's order (22 Dec 2026, 09:05 IST): hostel leave submit must work
from the app for real. **Payment never; the hostel-fees / payment
page never. A real submit is never exercised in tests — mock only.**

## What is known vs not known

Known (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md, read-only login):
the menu item exists — `Academic > Student Related > Hostel Leave
Apply` (last of the 20 Student Related items). It is a leave form,
not a ledger; it stays navigable under the payment-label exclusion
(`is_excluded_menu_label` keeps it resolvable, pinned in erp-proto).

**Not captured:** the form itself. No field name, label, option,
date format, required marker, submit label, success/error wording
or status/read-back page is known. Nothing in the code assumes any
of them.

## Design: form discovery, fail-closed

Implementation: `rust/erp-client/src/hostel_leave.rs`
(tests: `rust/erp-client/tests/hostel_leave.rs`, mock transport only).

- **Verbatim discovery.** The served form is read as a browser
  would submit it: field names/ids, labels (`<label for>`, wrapping
  label, `aria-label`, placeholder, preceding printed text kept
  separately), kinds, required markers (`required`,
  `aria-required`, printed `*`), disabled/readonly, prefilled
  values, select/radio/checkbox options with served values +
  labels, hidden fields passed through untouched, the one submit
  control.
- **Date format from the printed page.** `type="date"` is ISO by
  spec. A text date field's format is read from the printed
  pattern (placeholder/label/title/preceding text, e.g.
  `dd/mm/yyyy`, `dd-Mon-yyyy`), or inferred from a prefilled value
  only when unambiguous (a component > 12). A date-like field with
  no readable printed format refuses loudly — `dd/mm` vs `mm/dd`
  is never guessed into a real application. The UI collects ISO;
  the POST carries the printed format; the confirmation summary
  shows both.
- **Unknown = loud refusal, nothing sent.** No form / several
  candidate POST forms / GET form / multipart / off-pin action /
  several submit controls (draft vs apply) / no submit control /
  unnamed field / duplicate editable name / empty options /
  unknown field type (file, captcha, OTP, password, …) /
  payment-shaped form (action, field or submit naming payment,
  amount, card, CVV, hostel fees, …) / login bounce. Each is a
  named `HostelLeaveError`; field names/labels are named, values
  and hidden tokens never appear in errors or `Debug`.
- **One confirmation = one POST.** Edit → `prepare()` (validate
  against the served form + confirmation summary) → move-only
  `ConfirmationPermit` → `submit()`. The permit is consumed by
  value, any edit invalidates it, and the flow state machine
  refuses a second confirm. Double-submit is impossible by type
  and by state.
- **Unknown outcome is terminal, never retried.** Timeout /
  dropped connection / 5xx / off-pin redirect / session death
  around the submit / unrecognised answer wording ⇒
  `OutcomeUnknown`: no retry from that flow; the student checks
  the leave status on the ERP. Only a provably-never-sent POST
  (DNS/connect/TLS) returns to the confirmation step.
- **Success is claimed only from recognised wording** on the
  answer page (generic portal phrases until capture verifies the
  real text); rejection wording ⇒ `RejectedByErp`; both or
  neither ⇒ `OutcomeUnknown`, never "probably submitted".
- **Demo cannot submit.** `HostelLeaveMode::Demo` renders and
  validates an invented fixture form; `submit()` refuses before
  any request. Demo never fetches the real page.
- **Payment never.** Navigation is by menu label through
  `MenuMap` (payment labels never enter it; the section heading,
  whose click jumps to Online Payment, is never resolved), and
  the form-level payment guard refuses a payment-shaped form even
  if one is ever served under the leave label. The menu on the
  leave page itself prints "Online Payment" — page text is
  therefore never the payment signal; only the form is checked.

## UI seam

`HostelLeaveFlow` is the screen-facing seam: render
`form.ui_fields()` in served order (hidden never renders, disabled
renders read-only), write edits via `set_value` (ISO dates, served
option values verbatim), show `prepare()`'s `ConfirmationSummary`
(hidden fields as a count only), and on the student's confirm tap
hand `confirmation_permit()` to `submit()`. Session ownership
stays with the signed-in client: `fetch_form`/`submit` take the
transport, origin pin and cookie jar the caller owns. Wiring owed
by the hub (outside this task's files): two delegating methods on
`ErpClient` (resolve `Academic > Student Related > Hostel Leave
Apply` in the session `MenuMap`, then `fetch_form`/`submit` with
the client's transport/jar), the FFI/Kotlin screen, and demo-mode
fixture wiring with submit visibly disabled.

## Capture checklist (read-only; submit only on Kunal's explicit order)

A future consented capture session must record, verbatim and with
no personal values:

- [ ] Page title/heading as printed; whether a record/status table
      prints on the same page (headers verbatim) or status lives
      elsewhere — this is the read-back for `OutcomeUnknown`.
- [ ] Form count on the page; the leave form's method, enctype,
      and whether the action is same-page or a distinct path
      (path itself never recorded — session-encrypted).
- [ ] Every field: name, id, type, printed label, required marker
      style (`required` attr vs printed `*` vs JS-only), disabled/
      readonly prefilled facts (labels only, not values).
- [ ] Every select/radio/checkbox group: option values + labels
      verbatim, default selected/checked, placeholder option shape.
- [ ] Date/time fields: control type and the printed format
      exactly as shown (placeholder/label), any min/max or
      date-picker widget, whether from/to ordering is validated
      client-side (JS) — if JS-only validation exists, note the
      rule so `prepare()` can mirror it instead of relying on ERP
      rejection.
- [ ] Any field this code currently refuses: file upload, captcha,
      OTP, `pattern`/`data-val-*` rules, multi-step/wizard shape,
      dependent dropdowns (options loaded by a second request).
- [ ] Submit controls: count and labels (is there a Save Draft?);
      any confirmation dialog the portal itself shows.
- [ ] Success wording verbatim and where it prints; validation
      error wording verbatim and where it prints; already-applied/
      duplicate wording. Replace the generic marker lists in
      `classify_submit_response` with these.
- [ ] Post-submit redirect behaviour (status code class only) and
      whether the answer page re-renders the form, a status table,
      or a message page.
- [ ] Whether an applied leave can be edited/cancelled from the
      ERP (menu items/labels only) — a cancel write would be its
      own task, never bundled silently.
- [ ] Confirm no payment step exists anywhere in the leave flow.
      If one appears, stop: payment stays out of the app
      permanently (Kunal's decision), and the flow is re-scoped
      with him before any code changes.

Until this capture lands, every unknown above fails closed in
code, and the first real submit happens only from the app on the
student's own confirmation — never from a test.
