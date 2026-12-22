# Assignment Upload — Capture Checklist (22 Dec 2026)

Kunal ka order: submit-wale kaam app se asli submit hon. Payment kabhi
nahi. **Asli submit test me bilkul nahi — mock only.**

Real known (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): menu me
`Academic > Student Related > Assignment Upload` aur `> Assignment Marks`
hain. Form/file rules capture **nahi** hain — isliye write path
(`rust/erp-client/src/assignment_upload.rs`) form-discovery pe hai: served
form se subject/assignment/file fields + printed constraints padhta hai,
koi file type/size limit invent nahi karta.

## Jo ban gaya (mock-verified)

- Discovery: file input wala ek form; action origin-pinned, method POST,
  enctype multipart/form-data zaroori. Selects (subject/assignment) printed
  options ke saath, text/radio/checkbox fields, hidden fields as-served,
  file field + `accept` attribute, named submit button.
- Printed constraints page ke text se: size ("max 5 MB", "should not
  exceed 2 MB" — sabse chhota printed limit jeet-ta hai) aur types
  ("Allowed formats: PDF, DOCX only"). Page kuch print na kare to rule
  invent nahi hota — `printed_constraints_found = false`, UI sach bolega.
- Dono cap: printed rule **aur** app hard safety cap (25 MiB; executable/
  installer extensions kabhi nahi — zip/jar allowed reh sakte hain agar
  form allow kare). Chhota cap jeet-ta hai.
- Ek confirmation = ek POST multipart, `retry = false`, redirect follow
  nahi. Double-confirm (double-tap/replay) request se pehle refuse.
- Unknown outcome (timeout, 5xx, redirect, session-expiry bounce,
  unrecognised 200) = terminal `Unconfirmed` — retry API hai hi nahi;
  student Assignment Marks check karega. Sirf provably never-sent ya ERP
  ka plain refusal fresh preparation allow karta hai, wo bhi nayi
  user confirmation ke saath.
- Demo account pe preparation hi refuse (`ASSIGNMENT_UPLOAD_DEMO_ENABLED
  = false` UI seam me bhi). Payment-shaped field wala form drift-refuse.
- UI seam: `features/assignments/.../AssignmentUploadSeam.kt` — picker
  seam, confirmation state machine, demo disabled. Screen/shell wiring
  abhi nahi (core + seam pehle, wiring capture ke baad).

## Capture checklist (asli form, read-only pehle — submit sirf Kunal ke
## explicit order pe, asli assignment ke saath)

1. [ ] Assignment Upload page ka served HTML (session tokens/hrefs redact
       karke): form action shape, method, enctype verbatim.
2. [ ] Har field: name, printed label, type, required hai ya nahi,
       maxlength, pre-filled/pre-selected value.
3. [ ] Subject → Assignment cascade hai kya? Assignment options page load
       pe served hain, ya subject chunne ke baad postback/AJAX se aate
       hain? (Abhi: select bina usable options ke served ho to discovery
       drift-refuse karta hai — cascade capture hue bina submit nahi.)
4. [ ] File field: name, label, `accept` attribute verbatim, multiple
       attribute hai kya (abhi: ek se zyada file field = refuse).
5. [ ] Printed constraints verbatim: size limit (exact wording + unit),
       allowed types (exact list), koi aur note (deadline, file naming
       convention, "one file only" type ki baat).
6. [ ] Deadline/due-date display form pe hai kya; band assignment ke
       options disabled dikhte hain kya.
7. [ ] Pehle se submitted assignment pe form kaisa dikhta hai — re-upload/
       overwrite allowed hai kya, purani file ka naam/date print hota hai
       kya. (Submit kiye bina sirf dekhna.)
8. [ ] Submit ke baad ka behaviour — **sirf asli, Kunal-ordered submit
       pe**: status code, redirect hai to kahan, success wording verbatim,
       Assignment Marks me entry kab/kaisi dikhti hai.
9. [ ] Rejection wording verbatim jab naturally mile (galat type/size pe
       ERP kya print karta hai) — jaan-boojh ke galat submit karke probe
       nahi karna.
10. [ ] "Already submitted" wording verbatim, agar kabhi naturally dikhe.
11. [ ] Multipart part order/field-name expectations me koi quirk
        (capture 8 ke baad hi pata chalega; abhi browser order: hidden,
        fields, submit, file last).
12. [ ] Session expiry submit ke aas-paas kaisa dikhta hai (login bounce
        wording) — outcome classification confirm karne ke liye.

## Capture ke baad jo badlega

- Success/rejection/already-submitted marker phrases captured wording se
  confirm honge (`classify_outcome`).
- Cascade nikla to discovery me dusra fetch (subject postback) judega —
  tab tak refuse hi sahi hai.
- Redirect-after-submit confirm hua to bhi POST dobara kabhi nahi;
  sirf classification `Unconfirmed` se behtar ho sakti hai agar landing
  page success print kare aur GET-follow safe sabit ho.
- Screen + shell wiring, FFI bridge, MCP exposure (payment MCP me bhi
  kabhi nahi; assignment submit MCP me sirf Kunal ke alag order pe).
