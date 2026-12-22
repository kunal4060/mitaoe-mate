# Grievance write — design + real capture checklist

Kunal order, 22 Dec 2026: submit-wale kaam app se asli submit hon.
Payment kabhi nahi. Test me dost ke account se asli submit BILKUL
nahi — form tak bana ke dikhao, mock tests only.

## Kya real hai, kya nahi

- **Real (verified):** menu path `Administration > Grievance
  Redressal > Transaction` exists
  (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md).
- **NOT captured:** the form itself — field names, categories,
  sub-categories, required marks, attachment rules, success/error
  wording. Isliye code me koi field name, category ya option
  hardcoded nahi hai.

## Design (rust/erp-client/src/grievance.rs)

Form-discovery pattern (login jaisa): served page se form padho,
guess kabhi nahi.

1. **Discovery** `discover_grievance_form(html, page_url, origin)`
   - Har form scan: action (origin-pinned), method (POST hi chalega,
     GET = loud drift), enctype, hidden fields verbatim, har control
     label/required/options ke saath.
   - Roles label/name/id/placeholder se: Category, SubCategory,
     Subject, Description, Attachment; baaki sab generic `Other`
     fields jo UI label+kind+options se render karega.
   - Dropdown options **verbatim** (value + label + disabled),
     order bhi served wala.
   - **Unknown required = loud error**: required field bina label
     aur bina role, required choice bina enabled option, duplicate
     role/name, file field bina multipart, payment-looking action
     ya "Pay Now" button — sab `UnrecognisedLayout` drift, file
     nahi hota. Do equally grievance-like forms = refuse, guess nahi.
   - Password form (login) candidate kabhi nahi.
2. **Validation** `prepare(form, draft)` → immutable
   `PreparedGrievance`
   - Required sab bhare hon; choice value served options me se hi
     (disabled option bhi refuse); served `maxlength` jeetega,
     warna app caps (subject 200, description 5000 chars).
   - Jo field form me hai hi nahi uske liye draft value = loud
     error (student ke words silently drop nahi honge).
   - **Attachment caps (app-side, ERP limit uncaptured):** max
     5 MiB; served `accept` verbatim honour; `accept` na ho to sirf
     PDF/PNG/JPG; executable types hamesha refuse; PDF/PNG/JPG
     magic bytes check (renamed exe photo banke nahi ghusega);
     filename sanitised (path/quotes strip).
3. **Ek confirmation = ek POST** `GrievanceSubmission`
   - Confirmation screen `ConfirmationSummary` verbatim dikhata hai
     (served labels, chosen option labels, attachment name+size,
     payload digest). Edit = naya draft, nayi confirmation.
   - `confirm()` exactly ek send arm karta hai; `submit()` use
     consume karta hai. Double-tap / double-submit / re-entrant
     call: dusri baar `AlreadyFinished` refusal, wire pe POST
     hamesha 1. Request `retry: false`.
   - **Unknown outcome auto-retry kabhi nahi:** sent-unknown,
     oversized response, 5xx, login bounce →
     `OutcomeUnknown` terminal. Agla step sirf grievance history
     check, dobara bhejna nahi. Sirf provably never-sent
     (`NotSent`) fresh explicit confirmation se dobara arm hota hai.
   - Outcome classification conservative: success wording mile to
     `Accepted` (+ printed reference id agar labelled ho); error
     wording/4xx → `Rejected` (ERP ki wording, capped); redirect /
     blank form / anjaan wording → `SubmittedUnverified` (file ho
     gaya hoga — history check, resend nahi).
4. **UI seam** `GrievanceFormSchema` + `GrievanceUiModel`
   - UI sirf discovered schema se render kare: labels, kinds,
     required, verbatim options, accept, attachment cap. Hidden
     fields / action URL / prefilled values schema me nahi jaate.
   - **Demo submit disabled** dono jagah: UI model
     `submit_enabled = !demo && valid && confirmed` + reason text,
     aur submission gate demo me transport call se pehle refuse.
5. **Payment:** koi path hi nahi; payment-looking form discovery pe
   refuse.

Debug output me action URL (session-encrypted path), hidden token,
subject/description, attachment bytes kabhi nahi aate.

## Mock tests (rust/erp-client/tests/grievance_write.rs) — 12

Scripted transport only, network zero, asli submit zero:
discovery verbatim options/required; GET/off-pin/payment/no-form/
non-multipart refusals; unknown-required loud; validation
(required, invented/disabled option, maxlength, declaration,
role-via-extra); attachment size/type/magic/filename; summary
verbatim + Debug redaction + digest-on-edit; multipart body served
fields; one-confirmation-one-POST (+ double-submit refusal);
unknown-outcome terminal (sent-unknown/5xx/login-bounce);
never-sent re-confirm; rejected vs unverified; demo disabled,
0 requests.

## Real capture checklist (ek read-only session, dost ka account)

**Safety:** sirf form GET. Submit button kabhi nahi dabana, test
grievance kabhi file nahi karni. Session-encrypted hrefs, tokens,
personal data capture file me nahi — redact karke sirf structure.

Transaction page khol ke ye confirm/record karo:

- [ ] Form page pe hi hai ya New/Add button ke peeche? Button ka
      exact label; click pe naya page, modal, ya same-page form?
- [ ] History table aur form ek hi page pe hain ya alag?
- [ ] Har field: exact label text, control type (select/text/
      textarea/file/radio/checkbox/date), required mark (`*` /
      required attr / kuch nahi), `maxlength`, prefilled value
      hai to kya (student name/branch jaisa readonly?).
- [ ] Category options **verbatim** poori list (value alag hai to
      value bhi), placeholder option ka text, koi disabled option?
- [ ] Sub-category hai? Category badalne pe sub-category options
      AJAX se badalte hain ya static hain? (Agar AJAX cascade hai
      to discovery ko dusra step chahiye — capture me note karo,
      guess mat karo.)
- [ ] Subject field hai ya sirf category+description? Description
      ka exact label (Description/Remarks/Details?).
- [ ] Attachment: hai ya nahi, required ya optional, `accept`
      attribute, paas me size/type hint text verbatim
      (e.g. "Max 2 MB, PDF only"), multiple files allowed?
- [ ] Declaration/checkbox ya koi aur required field jo upar ke
      roles me nahi aata — exact label.
- [ ] Form method/enctype (POST + multipart expected), action
      same-origin hai (path redact), hidden fields kitne (naam
      chalega, value kabhi nahi).
- [ ] Submit button exact label; click pe confirmation dialog
      aata hai kya (bina submit kiye sirf agar dost khud apni asli
      grievance file kare tabhi dekho — test submit nahi).
- [ ] Success wording + reference/grievance id format — sirf dost
      ki apni asli filing se, ya history page ke columns se
      andaza nahi, exact shabdon me jab mile tab.
- [ ] Error wording (khaali required field pe) — ye bhi sirf
      asli filing ke dauraan; jaan-boojh ke galat submit test
      ke liye nahi.
- [ ] File hone ke baad history me row kaise dikhta hai (status
      wording) — `SubmittedUnverified`/`OutcomeUnknown` ke baad
      history-check step isi pe tikega.

Capture ke baad: fixture ko redacted real-shape HTML se update
karo, success/error phrases `classify_submit_response` me exact
karo, attachment cap ERP limit se match karo (chhota ho to ghatao),
aur tabhi UI screen wire karo.
