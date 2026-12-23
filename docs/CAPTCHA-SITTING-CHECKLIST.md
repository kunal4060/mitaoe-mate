# Captcha Sitting Checklist (23 Dec 2026)

Manual captcha only. Auto-captcha is enabled but uncalibrated
(`AUTO_CAPTCHA_ENABLED=true`, `AUTO_CAPTCHA_CALIBRATED=false`), so it never
auto-fills or auto-submits. Credentials secure-card
only, never chat/log/file. Payment never; fees read-only.

## Gate flip = DONE (23 Dec 2026; sitting se pehle sirf verify, todo nahi)
Real ERP wiring done hai (fetch/sweep/term discovery/owner stamp); demo
alag labelled hai. `wiring-real-erp` aur `main` dono head `463437b3`
par hain: App Build #79 attempt 2 (`wiring-real-erp`) + #80 (`main`)
green, Rust Check #43 (`wiring-real-erp`) + #44 (`main`) green.
Us head ka APK 12,444,757 bytes hai, Drive par known hai:
https://drive.google.com/file/d/1Q4XtO1QRmqh70AYynpHxLkOs-Qg91orx/view?usp=drivesdk
**Lekin ye APK login fix se pehle ka hai** (neeche) — is par login
sitting / captcha attempt mat jalao. **Update 23 Dec 2026 10:04 IST:**
login-fix build par captcha **live dikha**, lekin submit
**`OutcomeUnknown` (transport-level)** par ruka — response
classification tak pahuncha hi nahi, isliye ye na success hai na
captcha/credential rejection, aur **login abhi bhi proven nahi hai**
(neeche "10:04 update"). Agla step browser sitting hai jahan Kunal
khud captcha padhkar bharega aur dashboard ka size/redirect/
`Set-Cookie` capture hoga — tab tak login-works claim mat karo.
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
- **Cooldown "2s" sirf arithmetic hai, ERP ka wait nahi:** unknown/
  abandoned attempt par app-side gate 30s base cooldown lagata hai
  (`until = abandon_time + 30s`) aur UI remainder `until − now`
  dikhata hai — "2s" matlab 30s me se ~28s beet chuke. Ye na 2s ki
  ERP/policy cooldown hai, na lockout ka saboot.

## Login failure — exact cause + fix captured/implemented (23 Dec 2026)
Gate flip done hone ka matlab login live-proven nahi hai. Pehle live
exercise me Continue step captcha dikhne se pehle hi `LayoutChanged` par
fail hua. Capture se exact cause, aur usi capture par fix source me
implemented hai — aur 10:04 IST par captcha live bhi dikha, lekin
submit transport-level `OutcomeUnknown` par ruka (neeche "10:04
update"), isliye **login abhi bhi proven nahi hai**:
- Served login form ke field names: `txt_username`, `txt_password`,
  `txtcaptcha`; submit `btnLogin` postback hai.
- Captcha image `imgCaptcha` inline **data-URI**
  (`data:image/png;base64,…`) hai — alag se fetch hone wala
  same-origin image URL nahi. Purani form discovery captcha src ko
  ERP origin par resolve karti thi
  (`rust/erp-client/src/login.rs`, "captcha image is off the ERP
  origin"), data-URI off-origin reject ho jata tha, aur discovery
  wahi ruk jati thi. Yahi pre-captcha failure ki wajah thi — captcha
  galat bharna ya credentials reject hona nahi. **Fix implemented:**
  discovery exact `imgCaptcha` ko pehchanti hai (forgot-password
  modal ka alag `imgForgotCaptcha` / `CaptchaImage.axd` login ke
  liye kabhi nahi), inline data-URI ko decode + validate karke
  (sirf png/jpeg/gif/webp, magic signature check, size cap) bina
  fetch kiye dikhati hai; URL captcha par origin pin waisa hi hai.
- Password **bheja hi nahi gaya**: failure submit se pehle, discovery
  par hua; koi login POST nahi gaya.
- `encryptData` RSA mechanics **captured + implemented** hain:
  page ke `window.RSA_MOD_B64` / `RSA_EXP_B64` / `RSA_NONCE`
  globals se RSA-2048 key (modulus 344-char standard base64 / 256
  bytes, exponent `AQAB` = 65537) aur per-page-load 32-uppercase-hex
  nonce aata hai. Dono credentials ke liye PKCS#1 v1.5 se
  `nonce|value` encrypt hokar standard-base64 ciphertext hidden
  fields `hdnusername` / `hdnpassword` me jata hai
  (`rust/erp-client/src/login_crypto.rs` + client send path;
  key/nonce/value/ciphertext kabhi log/error me nahi, shape drift
  par fail-closed). Kuch bhi hardcode nahi — sab served page se.
- Captcha **refresh bhi captured + implemented** hai: refresh
  `default.aspx/GetLoginCaptcha` PageMethod hai jo JSON `.d` me
  fresh data-URI deta hai (koi credential nahi jata, credential
  budget nahi khata). Refresh server-side captcha rotate karta
  hai, isliye purana challenge sirf tab restore hota hai jab
  refresh provably bheja hi nahi gaya; bheja gaya / outcome
  unknown ho to purana captcha answer mat karo — naya image lo
  ya ruk jao.
- Ye fix `463437b3` APK ke **baad** source me aaya hai; purane APK
  par sitting ka login step (neeche 4–5) pre-captcha hi fail hoga —
  captcha attempt jalane ki koshish mat karo. Login-fix build par
  captcha live dikh chuka hai (10:04 update), lekin us build ki
  head/CI/APK/Drive identity yahan abhi record nahi hai — agli
  sitting se pehle record karo, aur live login tab tak unproven
  hai jab tak classified success par real data website se match
  na kare.

### 10:04 update — captcha live, submit `OutcomeUnknown` (23 Dec 2026)
- **Captcha ab live dikhta hai** (10:04 IST): Continue pre-captcha
  `LayoutChanged` se aage gaya aur captcha screen par aaya. Ye
  sirf captcha-display ka proof hai, login success ka nahi.
- **Submit = `OutcomeUnknown`, transport-level:** response login
  classification tak pahuncha hi nahi, isliye isse captcha-wrong /
  credentials-rejected / locked-out / success — kuch bhi conclude
  mat karo. ERP ne attempt count kiya ya nahi, ye bhi unknown hai;
  possibly-counted maano, blind retry bilkul nahi.
- **Cooldown 2s = arithmetic:** abandoned/unknown attempt par
  app-side 30s base cooldown (`until = abandon_time + 30s`), UI
  remainder `until − now` dikhata hai; "2s" matlab ~28s beet
  chuke. ERP ka 2s wait ya lockout nahi hai.
- **Unauthenticated capture (proven):** root **`302`** deta hai
  session-encrypted path segment par (~1.6s observed; segment
  value kabhi record nahi), login page **63,127 B** observed
  (per-load observation, hamesha itna hi hoga ye claim nahi), aur
  pre-login cookie **`ASP.NET_SessionId`** — host-only (`Domain`
  attribute nahi), `Path=/`, `Secure`, `HttpOnly` (value kabhi
  record nahi). Ye sirf pre-login cookie hai; post-login cookie
  isse prove nahi hota.
- **Abhi uncaptured:** post-login **dashboard ka size, redirect
  chain aur `Set-Cookie`**. Ye browser sitting me capture hoga
  jahan **Kunal khud captcha padhkar bharega**. Tab tak — aur
  classified success + website-match tak — **login works claim
  mat karo**.

## Sitting steps
1. Build identity check pehle: installed app version/build, branch/commit
   (jo build me dikhe) aur install time note karo. Known purana build:
   `wiring-real-erp`/`main` `463437b3`, App #79 attempt 2 / #80 +
   Rust #43 / #44 green, APK 12,444,757 bytes — **ye login-fix build
   nahi hai**, is par login sitting mat karo. 10:04 IST par captcha
   live dikhane wale login-fix build ki head/CI/APK/Drive identity
   yahan abhi record nahi hai — sitting se pehle wo record karo;
   recorded identity se match na kare to captcha attempt mat jalao —
   sahi build install karke sitting restart karo. In-app
   version/build string abhi `TODO-VERIFY` hai (sitting par note karo).
2. Fresh live-ERP baseline pehle (timestamp, semester, attendance overall +
   per-course, timetable, marks, fees read-only, results, profile). Purana
   89.23% snapshot truth nahi hai.
3. Login screen: real fields, demo disclaimer nahi, Continue dono fields par.
4. Ek Continue: readable captcha, answer field EMPTY (auto-fill = stop),
   password UI se clear. Manual captcha hi bharo — auto-filled captcha
   dikhe to turant stop, submit mat karo. Captcha unreadable ho to
   refresh ek baar: naya image aaye, answer field phir EMPTY ho, aur
   sirf naye captcha ka answer bharo (refresh purana rotate kar deta
   hai); refresh fail/unknown ho to purana answer submit mat karo.
5. Ek Sign-in tap, exact case captcha, double-tap/retry nahi. Success par
   Ready/Onboarding, blocked screen nahi. `OutcomeUnknown` aaye to
   ruk jao — ye transport-level hai, classification hua hi nahi
   (10:04 par yahi hua tha); captcha-wrong assume karke dobara
   submit mat karo, pehle browser sitting me dashboard size/
   redirect/`Set-Cookie` capture karo (Kunal khud captcha padhega).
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
- Captcha image nahi / refresh ke baad bhi nahi: submit mat karo,
  time/message note, rollback decision. Refresh outcome unknown ho
  to purana captcha bhi submit mat karo (rotate ho chuka ho sakta hai).
- Generic failure: captcha-wrong assume mat karo (cooldown/lockout/unknown/
  expired/layout ho sakta hai); owner live ERP check kare, cooldown wait.
- `OutcomeUnknown`: transport-level failure hai, response classify
  hua hi nahi — success/failure dono ka saboot nahi. Blind retry
  nahi; cooldown ka "2s" jaisa figure sirf `until − now` remainder
  hai (30s base), ERP wait/lockout nahi. Dashboard size/redirect/
  `Set-Cookie` browser sitting (Kunal-read captcha) se capture karo.
- Success ke baad blocked screen / restart sign-out: build incomplete.
- Fees me pay action: turant stop, ship blocker.

## Rollback
Sign out -> gate false -> blockedNonDemo + DemoGate restore -> tests restore
-> rollback build install -> demo khule, real restore na ho verify. Attempt
cooldown rollback se reset nahi hota — budget mat jalao.
