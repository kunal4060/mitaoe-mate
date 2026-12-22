# Write Actions — Bonafide / Scholarship / Branch Change / Document Upload (22 Dec 2026)

Kunal ka order: submit app se asli ho. Payment kabhi nahi.
Forms capture NAHI hue hain — isliye koi field/option/required
assume nahi kiya gaya. Har action served form ko verbatim
discover karta hai (login form-discovery pattern), student
bharta hai, confirmation summary exact payload dikhata hai,
ek confirmation = ek POST, double-submit type-level impossible
(confirmation consume hota hai, Clone nahi), unknown outcome
kabhi retry nahi, demo me sab disabled. Asli submit test me
kabhi nahi — sirf mock tests.

Code: `rust/erp-client/src/write/` — shared seam `mod.rs` +
har action ka apna module/typed request/confirmation:
`bonafide.rs`, `document_upload.rs`, `scholarship.rs`
(Apply + Registration, do alag type), `branch_change.rs`.
Registry/UI seam list: `WRITE_ACTION_SEAMS` (5 entries).

## Inventory (real menu, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md)

Sab `Academic > Student Related` ke andar, menu order me:

| # | Menu label (verbatim) | Module | UI route (proposed) | Demo |
|---|---|---|---|---|
| 1 | Apply for Bonafide Certificate | `write/bonafide.rs` | `write/bonafide` | disabled |
| 2 | Document Upload | `write/document_upload.rs` | `write/document-upload` | disabled |
| 3 | Apply for Scholarship | `write/scholarship.rs` (`ScholarshipApply`) | `write/scholarship-apply` | disabled |
| 4 | Scholarship Registration | `write/scholarship.rs` (`ScholarshipRegistration`) | `write/scholarship-registration` | disabled |
| 5 | Apply for Branch Change | `write/branch_change.rs` | `write/branch-change` | disabled |

### ⚠ EXCLUDED / FLAG: Apply for Exam Fees

Menu me bonafide ke baad aata hai, lekin ye **payment-adjacent
hai — EXCLUDED rakha hai**. Koi descriptor ban hi nahi sakta
(compile-time assert + `is_excluded_menu_label` fail-closed
matcher), registry me nahi hai, navigate/discover/submit kabhi
nahi. `Online Payment` / `Payment History` bhi isi tarah
excluded (`EXCLUDED_WRITE_LABELS`). Payment app/MCP me kabhi
nahi — fees sirf read-only display.

## Shared seam behaviour (sab 5 actions)

- **Discovery verbatim:** form action (origin-pinned), method
  POST hona chahiye (GET form = loud error), enctype
  (urlencoded/multipart; aur kuch = loud), hidden fields
  verbatim (draft override impossible), visible fields served
  label/options (value+label+selected+disabled, optgroup
  samet)/required/read-only/disabled/constraints
  (`maxlength`, `minlength`, `pattern`, `accept`, min/max/step)
  ke saath. Radio/checkbox group by name; select options
  served order me.
- **Unknown required = loud error, silent drop kabhi nahi:**
  unmodelled control (color/range/image), bina label required
  field, required select/radio bina selectable option,
  duplicate field name, password field (login bounce ya
  uncaptured step), multiple candidate POST forms (capture ko
  asli form ka marker identify karna hoga), off-pin action.
- **Prepare validation loud:** draft me unknown/hidden/disabled
  field, served options me na ho aisi choice, disabled option
  choice, missing required, maxlength/minlength, number/date/
  email format, `pattern` present ho to prepare refuse
  (evaluate nahi kar sakte — capture model karega), multiple
  named submit buttons ho to draft ko choose karna hoga.
  Defaults served state se (prefilled/selected/checked),
  required choice kabhi silently auto-pick nahi.
- **Confirmation:** summary = action label + har field ka exact
  display value (option label verbatim, file name+size) +
  hidden-field count + submit button. Request bytes prepare pe
  freeze; confirmation 600s se purana ho to stale error, kuch
  send nahi (app policy). `submit()` confirmation consume
  karta hai — doosra submit compile hi nahi hota.
- **Outcome honest:** success wording uncaptured hai, isliye
  2xx/3xx = `AnsweredUnverified` (success claim kabhi nahi,
  UI read-back kare), 4xx = `RejectedUnverified`, 5xx /
  sent-unknown / too-large = `OutcomeUnknown` (**retry kabhi
  nahi**, ERP me check karo), login bounce/401/403 =
  `SessionExpiredOutcomeUnknown`, never-sent = `NotSent`
  (fresh form + fresh confirmation se dobara, auto-retry nahi).
- **Demo disabled:** `WriteMode::Demo` prepare pe hi refuse;
  registry ke har seam me `demo_enabled: false`. Fake submit
  kabhi nahi.
- **Privacy:** typed values/hidden tokens/form action `Debug`
  ya error me kabhi nahi; sirf student ke apne confirmation
  summary me.

## Document upload file caps (app policy, ERP fact nahi)

Capture inhe tight kar sakta hai; served `accept` list hamesha
enforce hoti hai (extension/mime verbatim match, mismatch =
loud). Per file 8 MiB, total 16 MiB, per field max 5 files,
poora body 20 MiB, empty file refuse, filename basename-only
sanitise (summary wahi naam dikhata hai jo send hoga),
multipart boundary payload me na ho aisa deterministic pick.
Form me file field hi na ho, ya file choose hi na ki ho =
loud drift, empty upload kabhi submit nahi.

## UI seam list (app shell ko ye wire karna hai)

1. Menu entry per `WRITE_ACTION_SEAMS` row (route upar table
   me); demo build me entry disabled + reason, tap pe kuch nahi.
2. Screen open = menu label se navigate (session href), page
   HTML `discover_write_form::<Action>()` ko; discovery error
   = loud screen (error text verbatim), submit button hi nahi.
3. Form render discovered fields se verbatim: text/textarea →
   input (served type se keyboard), select/radio/checkbox →
   served options served order me, file → picker (`accept`
   filter), required marker served required se. Hidden fields
   render nahi.
4. Submit tap → `prepare(draft, Real, now)` → confirmation
   sheet summary verbatim → confirm tap pe confirmation ko UI
   state se **take** karke `submit(session, now)` ek baar;
   button turant disable (double-tap guard, type guard ke upar).
5. `WriteSession` adapter client me wire karna hai (abhi seam
   + mock hai): origin pin, session cookies, exactly-once send
   (`retry:false` already), POST ke baad sirf same-host GET
   redirect follow, response cap
   `MAX_RESPONSE_BODY_BYTES`, body kabhi log nahi.
6. Outcome handling: `AnsweredUnverified`/`RejectedUnverified`
   → read-back (wahi menu page dobara khol ke served status
   verbatim dikhao); `OutcomeUnknown`/
   `SessionExpiredOutcomeUnknown` → bada warning "submit hua
   ya nahi confirm nahi — ERP me check karo, dobara submit mat
   karo" + read-back; `NotSent` → "network gaya hi nahi, fresh
   form se dobara confirm karo". Auto-retry kisi case me nahi.
7. MCP: write actions MCP me expose nahi (sirf app, student ke
   confirmation se) — payment ki tarah hi boundary.

## Capture checklist — shared (har action pe)

Asli login session me, **kuch submit kiye bina**, har action
page ke liye record karo (personal values record nahi):

- [ ] Page pe kitne POST forms hain; asli form ka marker
      (id/name/action pattern) — multiple ho to seam ko
      selector chahiye hoga, abhi loud `AmbiguousForms` aayega
- [ ] Form method/enctype/action shape (session-encrypted hai
      ya stable), hidden fields ke naam (values nahi)
- [ ] Har field: name, type, label exact text, required hai ya
      nahi (attr se ya sirf `*` label se), prefilled/read-only/
      disabled, constraints (`maxlength`/`pattern`/`accept`/
      min/max/step)
- [ ] Select/radio/checkbox options verbatim (value+label+
      order+selected/disabled), optgroup hai to wo bhi
- [ ] Submit button(s): naam, label, ek se zyada hai to har ek
      ka matlab (Save draft vs Submit?)
- [ ] JS-driven steps hain kya (dependent dropdown, OTP,
      captcha, password confirm, multi-page wizard) — ho to
      seam extend hoga, assume nahi
- [ ] Already-applied state page kaisa dikhta hai (status/list
      table headers verbatim) — read-back aur "dobara apply"
      guard isi se banega
- [ ] Success/failure wording — **asli submit kiye bina**
      jo dikhe wahi; wording capture ke liye asli submit sirf
      Kunal ke explicit order pe, usi ke account pe, ek baar
- [ ] Session expiry mid-form behaviour (form kitni der valid)

## Capture checklist — per action

### Bonafide (`Apply for Bonafide Certificate`)
- [ ] Purpose/reason field hai kya, free text ya options
- [ ] Copies/quantity, delivery/collection mode jaisa kuch hai kya
- [ ] Pehle ki applications ki list/status page pe dikhta hai kya
- [ ] Fee/charge ka koi mention — ho to **flag**: payment
      app me nahi hoga, sirf information display decide hoga

### Document Upload
- [ ] Document kind options verbatim; kind ke hisaab se fields
      badalte hain kya (dependent form)
- [ ] File field(s): `accept` exact, multiple hai kya, page pe
      printed size limit (app cap se tight ho to wahi lagega)
- [ ] Already-uploaded documents ki list/status/delete option
- [ ] Ek submit me ek document ya kai; re-upload/replace flow

### Scholarship — Apply (`Apply for Scholarship`)
- [ ] Scheme options verbatim; scheme ke hisaab se fields
- [ ] Income/category/bank jaise sensitive fields hain to
      exact list (summary/privacy review ke liye)
- [ ] Document attachment fields (file caps/accept wahi rule)
- [ ] Deadline/window printed hai kya; already-applied state

### Scholarship — Registration (`Scholarship Registration`)
- [ ] Apply se rishta: registration pehle zaroori hai kya,
      ya alag cheez hai (page wording verbatim)
- [ ] Fields/options verbatim; registration id/status dikhta
      hai kya
- [ ] Ek baar ka hai ya har saal; already-registered state

### Branch Change (`Apply for Branch Change`)
- [ ] Current branch prefilled/read-only dikhta hai kya
- [ ] Preference count exact (kitne selects), options verbatim
      order me, same branch do preferences me allowed hai kya
      (page rule printed ho to verbatim; na ho to assume nahi —
      abhi seam duplicate preference rokta nahi)
- [ ] Eligibility/CGPA printed condition, window/deadline
- [ ] Already-applied state + withdraw/edit option hai kya

## Tests (mock only, asli submit kabhi nahi)

`cargo test -p erp-client --lib write::` — **27 passed**
(22 Dec 2026 run). Per action exact counts:

| Action | Tests | Cover |
|---|---|---|
| Shared seam (`write/mod.rs`) | 4 | registry 5 + demo disabled + exam-fees excluded; ambiguous/GET/password/off-pin/unknown-required/unlabelled loud; draft validation loud; multiple submit buttons |
| Bonafide | 6 | descriptor verbatim; fields/options verbatim; ek confirmation ek POST exact body; unknown never-retry + not-sent distinct; stale confirmation zero send; demo + missing required |
| Document Upload | 5 | descriptor + file-field drift; ek multipart POST exact parts; caps/accept/empty/no-file/path-sanitise loud; unknown never-retry; demo |
| Scholarship Apply | 3* | descriptor; ek POST; unknown never-retry |
| Scholarship Registration | 3* | descriptor; ek POST; session-bounce unknown |
| Branch Change | 5 | descriptor + options order; ek POST + summary verbatim; unserved/missing loud; unknown never-retry; demo |

\* Scholarship module ke 7 tests me 1 shared descriptor test,
1 shared demo/redaction test aur 1 shared unknown-required test
dono actions ko cover karte hain (3+3+1 shared-counted = 7
module tests; kul 4+6+5+7+5 = 27).

Fixtures invented hain (`fld_*` naam, mock options) — real
form capture ke baad fixture real shape se replace honge,
field naam code me tab bhi hardcode nahi honge.
