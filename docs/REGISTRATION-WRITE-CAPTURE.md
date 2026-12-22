# Elective + Course Registration — write inventory, safety design, capture checklist

Order (Kunal, 22 Dec 2026): registration submit app se asli ho. Payment kabhi nahi.
Asli submit test me nahi — mock only. Galat registration academic nuksaan hai, isliye
ye app ka sabse strict gate hai.

## Inventory — kya real hai, kya capture nahi

Real, dekha hua (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md, 22 Dec 2026, read-only):

| Path | Real known |
|---|---|
| `Academic > Student Related > Student Elective Registration` | Menu item exists. Form kabhi khola nahi — mechanics **capture NAHI**. |
| `Academic > Student Related > Student Course Registration` | Menu item exists. Form kabhi khola nahi — mechanics **capture NAHI**. |
| `Student Complete Detail > Course Registered` (read-only) | Headers [Course Code \| Course Name \| Course Credit \| Semester \| Section \| Course Status \| Course Type \| Exam Type \| Registration Type], 13 rows, sab Sem III / Registered / Regular, credits 1–3, total 22. "Registration Slip" button (click nahi kiya). Ye post-submit verification ka read-only source hai. |
| `Examination > EXAM REGISTRATION` (read-only, is seam ke bahar) | Headers [All \| Course Code \| Course Name \| Credit \| Course Type \| Exam Type], 13 rows, pehli cell **checked DISABLED checkbox**, sab Regular — already-registered shape ka ekmatra dekha hua example. |
| Payment neighbours | Usi submenu me Online Payment / Payment History / Apply for Exam Fees hain; section click seedha Online Payment pe jata hai. Menu layer payment labels kabhi resolve nahi karta; registration seam form-level pe bhi payment signal refuse karta hai. |

Capture NAHI (assumption bilkul nahi chalega): dono forms ke fields/options, window
kab khulta-band hota hai, selection rules (min/max, credits, prerequisites),
confirmation dialog/wording, success/error wording, already-registered pe form kaisa
dikhta hai, change/withdraw hota hai ya nahi, submit ke baad redirect kahan jata hai.

Out of scope jab tak alag order + capture na ho: Exam Registration write, Improvement
Exam Registration, Scholarship Registration, Apply for Exam Fees (payment — kabhi nahi).

## Safety design (implemented seam)

Rust: `rust/erp-client/src/registration.rs`; UI: `features/coursepage/.../RegistrationWriteSeam.kt`;
mock tests: `rust/erp-client/tests/registration_write.rs` + module tests + `RegistrationWriteSeamTest.kt`.

1. **Served form/options verbatim.** Ek hi POST form, origin-pinned action, hidden
   fields, har option ka verbatim label/value/disabled/checked, ek submit control.
   Kuch bhi hardcode nahi. Zero/several candidate forms, GET form, unnamed/unlabelled
   option, free-text/password/file control, JS `onsubmit`/`onclick`, several submit
   buttons, off-pin action, payment signal (action/submit label/"Pay Now") — sab typed
   refusal, kuch send nahi hota. Header `All` select-all checkbox option nahi banta,
   kabhi submit nahi hota. Disabled options payload me nahi jate (browser semantics).
2. **Already-registered ⇒ submit offer hi nahi.** Saare options disabled + kuch checked
   = `AlreadyRegistered`; saare disabled + none checked = `Closed`. Dono me
   `can_offer_submit() == false`, confirmation prepare refuse karta hai, UI me button
   render hi nahi hota (disabled-but-visible bhi nahi).
3. **Selection summary confirmation screen mandatory.** Selection se POST tak ka ek hi
   rasta: `prepare` (verbatim summary: selected / already-registered-unchangeable /
   dropped pre-selected, alag labelled sections) → student summary dekhe → `confirm`
   displayed summary ke fingerprint ke saath. Mismatch = refusal. Koi direct-submit API nahi.
4. **Ek confirmation = ek POST.** Permit by-value consume hota hai, `Clone` nahi,
   exact payload fingerprint se bound hai; form badla (token rotate) to permit void,
   kuch send nahi, fresh summary + confirmation mandatory. Request `retry: false`.
5. **Unknown outcome ⇒ retry nahi, loud warning.** Sent-but-unanswered, redirect
   (follow nahi — target payment page ho sakta hai), login bounce/401/403, ya
   uncaptured wording wala response: sab terminal, `UNKNOWN_OUTCOME_WARNING`
   ("STOP — do not submit again… Course Registered check karo") blocking state me,
   paas me retry affordance hi nahi. API me retry method exist hi nahi karta.
   Sirf provably-never-sent non-terminal hai, aur wahan bhi permit mar jata hai —
   re-confirmation mandatory.
6. **Success kabhi hope se claim nahi.** `SuccessMarkers` capture tak khaali hai;
   har answered POST `UnverifiedResponse` + loud warning hai. Markers sirf real
   result page pe dekhi wording se bharenge.
7. **Demo disabled.** `REGISTRATION_WRITE_ENABLED = false`; demo account kabhi submit
   nahi kar sakta, row reason ke saath inert render hota hai. Flag sirf captured real
   form ke saath flip hoga, akela kabhi nahi.
8. **Payment kabhi nahi.** Menu layer + form layer dono refuse karte hain; redirect
   follow nahi hota; fees read-only display hi rahegi.

Verification hamesha read-only: submit ke baad `Course Registered` dobara padho aur
summary se compare karo. Match na ho to loud warning state hi final hai — dobara
submit kabhi nahi, department se confirm karo.

## Capture checklist (real form, read-only, window khulne par)

Capture ka matlab hai **dekhna**, submit karna nahi. Asli account pe test-submit
kabhi nahi; pehla asli submit student ka apna confirmed tap hoga, capture ke baad.

Har path (Elective, Course) ke liye alag-alag record karo:

- [ ] **Kab open hota hai:** window ki dates/semester, band hone par page kya dikhata
      hai (verbatim wording), deadline ke baad form disabled hota hai ya gayab.
- [ ] **Options verbatim:** har option ka label, value, field name, control type
      (checkbox/radio/select), table headers exact, header `All` checkbox hai ya nahi
      aur portal me wo karta kya hai (click karke dekho sirf agar selection badalna
      safe ho — submit bilkul nahi; doubt ho to mat chhuo).
- [ ] **Selection rules:** min/max options, credit limits, prerequisite wording,
      radio-group (slot/section) choices — page pe likha hai to verbatim, nahi likha
      to "not printed" record karo, rule invent mat karo.
- [ ] **Pre-selected state:** kuch options pehle se checked aate hain kya; disabled +
      checked (already registered) aur enabled dono ek saath hote hain kya.
- [ ] **Already-registered appearance:** poora form disabled hota hai, wording kya
      hai (verbatim), submit button dikhta hai ya nahi.
- [ ] **Confirmation wording:** submit dabane se pehle portal apna confirm dialog
      dikhata hai kya — exact wording. (Ye capture asli submit ke bina sirf tab hoga
      jab dialog cancel-safe ho; cancel ka matlab pakka pata na ho to mat dabao —
      wording student ke pehle asli submit par record hogi.)
- [ ] **Form mechanics:** method, action shape (session-encrypted hai ya nahi —
      href record mat karo, sirf shape), hidden field **names** (values kabhi nahi),
      submit button label/name, JS handlers hain kya, free-text/remarks field hai kya.
      Seam inme se kuch refuse karta hai — capture ke baad seam ko deliberately
      widen karo, chupke se nahi.
- [ ] **Success/error wording:** asli result page ki exact wording (student ke pehle
      asli submit par, ya department/notice se). Tabhi `SuccessMarkers` bharo.
      Error wording (already registered, window closed, prerequisite fail) verbatim.
- [ ] **Submit ke baad:** redirect hota hai kya, kahan (shape only), Registration
      Slip kab milta hai, Course Registered tab kitni der me update hota hai.
- [ ] **Change/withdraw:** registration badalna/hatana portal me hota hai kya,
      deadline kya hai — app me tab tak koi change/withdraw affordance nahi.
- [ ] **Payment touchpoint:** form kahin fees/payment ki taraf le jata hai kya.
      Jata hai to seam wahi rukega — payment app me kabhi nahi, student portal pe
      khud karega, app sirf wahi bataegi.

Capture complete hone par: fixtures ko mock tests me daalo (invented values ke saath),
`SuccessMarkers` bharo, phir hi `REGISTRATION_WRITE_ENABLED` flip karne ka order lo.
