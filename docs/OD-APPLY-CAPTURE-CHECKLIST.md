# OD Apply — Real Form Capture Checklist

Status: write path built on form discovery (22 Dec 2026, Kunal's order:
submit actions happen for real from the app; payment never does).
The form's fields were **not** captured in recon — only the menu path
is known (`Academic > Attendance Management > OD Apply by Student`,
docs/REAL-STRUCTURE-ANALYSIS-22DEC.md). Nothing in the code hardcodes
a field name, option, date format or success wording; the served
form is discovered at runtime (`rust/erp-client/src/od_apply.rs`).
This checklist is what the next read-only analysis must confirm
against the real form, so discovery assumptions can be verified or
corrected. **No test ever submits a real application, and capture
itself submits nothing.**

## How the write path behaves today

- Fetch: menu-label navigation to the OD Apply page, form discovered
  as served (action, method, enctype, hidden tokens, fields with
  label/kind/required/options/prefilled). Unreadable or ambiguous
  form = drift error, never a guessed form.
- Render: the app form screen renders the discovered schema
  (`features/od/.../OdApplyFormScreen.kt`); demo mode renders it with
  submit disabled and labelled "Demo mode — submit disabled".
- Map: student values map only onto discovered fields. Unknown
  field, duplicate value, choice outside served options, changed
  read-only field, or missing required value = loud error naming the
  field, nothing sent.
- Unknown required field (unsupported kind, no human label,
  dropdown/radio with no options, captcha/payment-looking field)
  blocks submission loudly. The app never submits around a field it
  does not understand.
- One confirmation = one POST (`OdSubmitGate`, the AttemptGate
  pattern): confirmation bound to the fetched form instance, one
  submit in flight, fetched form consumed by the attempt.
  Double-submit is impossible through the client API.
- Outcome: strong success wording = submitted; recognised refusal
  wording = rejected; everything else (uncaptured wording, bare
  form re-render, records list, 5xx, transport unknown, off-origin
  redirect) = **unknown outcome**. Unknown blocks further submits
  until the student confirms they checked the ERP. No auto-retry
  anywhere; only a never-sent attempt may be retried, with a fresh
  confirmation.
- Attachment: capped at 5 MiB and PDF/JPEG/PNG (extension + magic
  bytes + the form's own `accept`), whatever the form allows.
- Payment: never involved. A payment-looking field blocks submit.

## Capture checklist (next analysis, read-only, submit nothing)

Form shape:

- [ ] How many `<form>` elements on the page, and which one is the
      OD form? (Discovery refuses when two substantial candidate
      forms compete; logout/search furniture is ignored.)
- [ ] Form `method` (must be POST — a GET/method-less form is
      refused today) and `enctype` (urlencoded vs multipart).
- [ ] Form `action`: present or empty (posts to itself)? Same host?
- [ ] Submit control: input/button, name/value, label wording.
      Are there other submit buttons (Search/Cancel/Reset)? Which
      one files the application?
- [ ] Hidden fields: names present (tokens/viewstate), do values
      rotate per fetch?
- [ ] Is submission a plain form POST, or does JavaScript add
      fields / post to a different endpoint (AJAX)? If JS-driven,
      capture the actual request shape instead — do not guess.

Fields (for every field, in order):

- [ ] Name, id, type, and the printed label text.
- [ ] How the label is associated: `<label for>`, wrapping label,
      table-cell text before the control, placeholder, or other.
      (Discovery supports the first four; anything else means
      required fields read as unknown and block submit.)
- [ ] Required marking: `required` attribute, `aria-required`,
      `required` class, asterisk in label, or JS-only validation?
      (JS-only required markers are invisible to discovery — the
      server rejection wording then carries the signal.)
- [ ] Prefilled values (student name/roll/semester?): read-only,
      disabled, or editable? Disabled fields are not submitted by
      a browser and discovery drops them — confirm that matches.
- [ ] Date fields: input type (`date` vs text + datepicker) and
      the exact value format the ERP expects (dd-mm-yyyy,
      dd/mm/yyyy, yyyy-mm-dd…). Text date fields are sent verbatim
      today; the app must show the student the right format hint.
- [ ] Dropdowns/radios/checkboxes: every option value + label,
      the placeholder option (empty value?), the preselected
      default, and whether options load via AJAX after another
      field changes (cascading dropdowns would need a second
      discovery round — not built).
- [ ] Textarea limits (`maxlength`), number ranges, any field
      with format validation (phone, roll number…).
- [ ] Any field kind discovery marks Unsupported (color, range,
      search, custom widgets, captcha)? A required one blocks
      submit until understood.
- [ ] Any captcha on the OD form? (Blocks submit today by design.)

Attachment (if a file field exists):

- [ ] Field name/label, required or optional, `accept` attribute.
- [ ] ERP's own size limit and allowed types as printed on the
      page (app cap is 5 MiB, PDF/JPEG/PNG — confirm or adjust).
- [ ] One file or multiple? Separate upload step/button before
      submit, or part of the same POST?

Outcome wording (capture without submitting — from page text,
validation messages already visible, or a consented real
submission by the account owner later; never a test submit):

- [ ] Success: exact banner/message wording, and where the POST
      lands (same page, redirect to records list, application id
      printed?). Today's success phrases are generic portal
      English; unrecognised wording reads as unknown outcome.
- [ ] Validation rejection: exact messages for missing/invalid
      fields, and whether the form re-renders with values kept.
- [ ] Already-applied / duplicate-date wording.
- [ ] Not-allowed wording (exam period, OD quota/limit, past date).
- [ ] Does a records/status table print on the same page after
      applying? (Read side: `od_records` parser.)

After capture: update discovery/classifier only where the real form
differs, add a fixture shaped like the real form (invented values),
and re-run the OD test suites. The `OD_APPLY_ENABLED` UI flag flips
only together with the verified form and the FFI wiring, never alone.
