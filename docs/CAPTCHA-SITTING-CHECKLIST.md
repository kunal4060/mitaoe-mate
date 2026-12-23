# Captcha Sitting Checklist (23 Dec 2026)

Manual captcha only. Auto-captcha is enabled but uncalibrated
(`AUTO_CAPTCHA_ENABLED=true`, `AUTO_CAPTCHA_CALIBRATED=false`), so it never
auto-fills or auto-submits. Credentials secure-card
only, never chat/log/file. Payment never; fees read-only.

## Gate flip = DONE (23 Dec 2026; sitting se pehle sirf verify, todo nahi)
Real ERP wiring done hai (fetch/sweep/term discovery/owner stamp); demo
alag labelled hai. Branch `wiring-real-erp` push pending hai.
1. [x] `REAL_ERP_LOGIN_ENABLED=true` (features/login CaptchaChallenge.kt:60),
   manual captcha only. Sitting par verify: `login_path="/"`
   (rust/erp-client client.rs) login form serve/redirect kare; form
   discovery username/password/captcha/remember-me as-served dhundhe.
2. [x] Shell/demo gates lift ho chuke (blockedNonDemo gaya; demo aur real
   identity alag, demo data real naam par nahi). Sitting par verify:
   problem-banner Sign-in action, InviteGate copy, Features.kt ERP
   availability (real account par, demo par nahi), gate tests
   (CaptchaLoginControllerTest, DemoGateTest) open-gate truth par hain.
3. [x] Structured failure kinds UI tak wired hain (CaptchaWrong/Required,
   CoolingDown, LockedOut, AttemptInFlight, OutcomeUnknown,
   PasswordExpired, LayoutChanged). Raw reason UI me kabhi nahi — sitting
   par generic/raw reason dikhe to stop.
4. [x] EN/HI/MR real-login strings wired hain (features/login
   LoginStrings.kt). Disclaimer truthful rakho: password ERP ko jata hai,
   phone par sealed save ho sakta hai — "never stored" claim galat hai,
   ship mat karo.

## Known gaps
- Standalone ErpLoginFlow FFI exports dead weight, alag attempt gate — ship se
  pehle remove/retain decision. Sitting me sirf core fetchLoginChallenge ->
  submitLogin path.
- Profile photo UI me wired hai (fail-soft: photo na mile to initials
  placeholder) — initials dikhna apne aap me login failure nahi; photo
  pass criteria hai to alag se mark karo.
- Auto-captcha enabled but uncalibrated hai (`AUTO_CAPTCHA_ENABLED=true`,
  `AUTO_CAPTCHA_CALIBRATED=false`) — ye kabhi auto-fill/auto-submit nahi
  karta, isliye captcha answer field EMPTY aana chahiye; auto-fill dikhe
  to stop (sitting step 4).
- Wrong captcha credential budget khata hai; cooldown 30/60/120s escalate.
  Deliberately wrong test kabhi nahi, failure par turant retry nahi.

## Sitting steps
1. Build identity check pehle: installed app version/build, branch/commit
   (jo build me dikhe) aur install time note karo. Morning test build se
   match na kare to captcha attempt mat jalao — sahi build install karke
   sitting restart karo.
2. Fresh live-ERP baseline pehle (timestamp, semester, attendance overall +
   per-course, timetable, marks, fees read-only, results, profile). Purana
   89.23% snapshot truth nahi hai.
3. Login screen: real fields, demo disclaimer nahi, Continue dono fields par.
4. Ek Continue: readable captcha, answer field EMPTY (auto-fill = stop),
   password UI se clear. Manual captcha hi bharo — auto-filled captcha
   dikhe to turant stop, submit mat karo.
5. Ek Sign-in tap, exact case captcha, double-tap/retry nahi. Success par
   Ready/Onboarding, blocked screen nahi.
6. Semester pick: login/onboarding ke baad baseline wala current semester
   hi pick karo, selected semester label note karo. Galat semester select
   ho ya picker na mile to per-screen compare shuru mat karo, pehle note
   karo — dusre semester ke data se match claim nahi.
7. Dashboard tile check (new entry point): dashboard par har tile ek-ek
   karke tap karo; har tile apni sahi screen khole, back dashboard par
   wapas laye, koi dead/blocked tile ya demo data na dikhe. Tile se khuli
   screen hi per-screen compare ke liye use karo.
8. Refresh all: "Refresh all" ek baar chalao, complete hone tak wait karo;
   spinner/progress band ho, values fresh ERP se match karein ya update ho
   jayein, duplicate rows / sign-out / dobara captcha prompt na aaye. Fail
   ho to screen + message note karo, baar-baar re-login mat karo.
9. Har screen fresh ERP se exact compare: attendance %/present/total,
   timetable, marks obtained/max (missing != 0), fees heads/total/paid/
   outstanding (fees read-only, Pay Now kahin nahi — dikhe to turant
   stop), SGPA/CGPA, profile name/PRN/programme.
10. Licences screen check: licences / open-source licences screen kholo;
    Vitap Mate credit wahan saaf dikhe, baaki credits readable hon, scroll
    + back kaam kare. Credit missing/galat ho to note karo (ship se pehle
    fix).
11. Restart persistence — force-stop + reopen: real account signed-in
    rahe, selected semester + refreshed data waisa hi rahe, demo data mix
    na ho.
12. Sign-out/demo regression — sign-out: login screen wapas, restart par
    auto-restore nahi, demo khule, demo data real naam par nahi.

## Failure -> action
- Captcha image nahi: submit mat karo, time/message note, rollback decision.
- Generic failure: captcha-wrong assume mat karo (cooldown/lockout/unknown/
  expired/layout ho sakta hai); owner live ERP check kare, cooldown wait.
- Success ke baad blocked screen / restart sign-out: build incomplete.
- Fees me pay action: turant stop, ship blocker.

## Rollback
Sign out -> gate false -> blockedNonDemo + DemoGate restore -> tests restore
-> rollback build install -> demo khule, real restore na ho verify. Attempt
cooldown rollback se reset nahi hota — budget mat jalao.
