# MITAOE Mate — Per-Error Report (23 Dec 2026)

Har error ke liye teen cheezein: **kya tha**, **kya ho sakta tha** (agar ye
slip ho jata / fix na hota), aur **kya fix hua**. Saath me evidence ka level
bhi likha hai, taaki verified fact aur sequence-based jaankari mix na ho.

## Evidence rule — pehle ye padho

- **Docs-verified:** jo `docs/CI.md`, `docs/COORDINATION.md` aur audits
  (`ABSENCE-AUDIT.md`, `SCREENS-DATA-AUDIT.md`, `RED-TEAM-2.md`,
  `ERP-REAL-CHECK-2026-12-22.md`) me likha hai. Latest CI snapshot:
  **App Build #78 FAILED**; **Rust Check #42 GREEN, lekin older head
  par**. Dono ek hi current/wiring head par green nahi hain —
  **per-head green abhi pending hai**, isliye current head ke liye
  green build ya APK ka koi claim is report me nahi hai.
- **Current status (23 Dec):** wiring locally done hai, **push pending**
  hai. Live login abhi **unproven** hai — Kunal ke saath sitting
  pending hai. Effect me **manual captcha only** hai; auto-captcha
  uncalibrated hai, isliye auto-fill/auto-submit nahi hota.
- **Scope:** ye report 23 Dec tak ke jaane hue errors ki hai.
  Parser/wiring ke **post-23 Dec errors is report ke scope se bahar**
  hain — unke liye alag update lagega, is report ko unpar lagu mat
  samjho.
- **Sequence-based:** App Builds #68–#78 ki failure sequence aur uske
  baad ke items (Rust clippy, remote-server tests, menu-overwrite,
  isolation HIGH-1/2, MED-3) parent agent ki di hui known sequence se
  hain. Ye docs me nahi hain, isliye inke fix ko "sequence ke hisaab se
  fix laga, tabhi agli layer dikhi" kaha gaya hai — final green build ka
  proof is report me claim nahi kiya gaya.
- **937 wala number: UNVERIFIED.** Docs me "937" ka koi source, method ya
  count nahi mila. Isliye ye report 937 ko total errors, tests, files ya
  kisi bhi cheez ka verified count **nahi** maanti. Jahan number pakka
  hai (x2, 14 refs, x5 screens, 8 tests) wahi likha hai.

---

## A. App Builds #68–#78 — Kotlin / detekt failure sequence

Ye ek ke baad ek layer khulne wala pattern tha: ek error fix hua, build
aage badha, agli layer ka error saamne aaya. Isi liye har fix ke baad bhi
build red raha — fix galat nahi tha, peeche aur errors chhupe the.

### A1. detekt `UnusedParameter` ×2

- **Kya tha:** Do jagah function parameters declare the lekin body me use
  nahi ho rahe the. detekt gate ne build rok diya.
- **Kya ho sakta tha:** Agar detekt bypass/suppress kar diya jata, to dead
  parameters API me reh jate — caller ko lagta ki value matter karti hai,
  jabki screen usey ignore karti. Baad me wiring ke time yehi silent
  "data pass ho raha hai par dikh nahi raha" bug banta.
- **Kya fix hua:** Dono unused parameters hataye/underscore-convention se
  saaf kiye gaye (sequence-based), detekt layer clear hua aur build agli
  layer tak gaya.

### A2. `PageId` PascalCase — 14 refs

- **Kya tha:** `PageId` variants ke naam/casing Kotlin side aur generated/
  expected naam se match nahi kar rahe the; kul **14 references** affected
  the. Screens `rememberPage<T>(PageId.…)` se data maangte hain
  (`docs/SCREENS-DATA-AUDIT.md` §1), isliye ek naam mismatch poori binding
  tod deta hai.
- **Kya ho sakta tha:** Agar sirf kuch refs fix hote aur baaki reh jate, to
  kuch screens compile hi nahi hoti; aur agar naam runtime string se match
  hota, to screen hamesha empty/loading rehti bina kisi error ke — sabse
  kharab failure mode, kyunki user ko "data nahi hai" dikhta, wajah nahi.
- **Kya fix hua:** Saare 14 refs ek hi PascalCase convention par align
  kiye gaye (sequence-based). Ek-ek karke nahi, poora set — taaki aadha
  fix agli build me phir na phate.

### A3. Wrapped arity mismatch

- **Kya tha:** Wrapped feature ke composable/function ko jitne arguments
  chahiye the, call site utne de nahi raha tha (ya extra de raha tha) —
  arity mismatch, compile fail.
- **Kya ho sakta tha:** Wrapped v1 me ship hoga ya defer, ye Kunal ka
  pending decision hai (`docs/COORDINATION.md`, open decisions). Agar
  arity ko dummy/default values se "fix" kar diya jata, to Wrapped galat
  ya khaali data ke saath render hota aur share-card par jhoothi jaankari
  ja sakti thi.
- **Kya fix hua:** Call site aur signature ko asal data ke hisaab se match
  kiya gaya (sequence-based); Wrapped ka ship/defer decision is fix se
  nahi liya gaya — wo ab bhi Kunal ka call hai.

### A4. Calendar internal record — ×5 screens

- **Kya tha:** Calendar ka record type `internal` visibility me tha, lekin
  **5 screens** (doosre modules se) usey use kar rahi thi. Kotlin module
  boundary par `internal` type dikhta hi nahi, isliye paancho jagah compile
  error.
- **Kya ho sakta tha:** Agar har screen apna local copy-type bana leti, to
  5 alag-alag Calendar shapes ban jate — ek jagah field badla, baaki chaar
  purane reh jate, aur calendar data screens ke beech inconsistent dikhta.
- **Kya fix hua:** Record ko sahi shared jagah/visibility par rakha gaya
  taaki paancho screens ek hi type use karein (sequence-based). Ye usi
  direction me hai jo `docs/DATA-LAYER-BRIDGE.md` me likha hai —
  `ErpHolidays` ko `mmate-domain` me move karke light
  `ErpAcademicCalendar` se merge karna.

### A5. Inbox `shapeOf` Composable

- **Kya tha:** Inbox me `shapeOf` ko Composable context ke bahar / galat
  jagah call kiya gaya tha. Compose ke rules ke hisaab se `@Composable`
  function sirf Composable scope se call ho sakta hai, isliye compile fail.
- **Kya ho sakta tha:** Agar shape ko hardcode karke bypass kar diya jata,
  to Inbox ke change-cards theme/shape system se kat jate — theme badalne
  par Inbox purana dikhta, aur design consistency (jo is app ki pehchan
  hai) toot ti.
- **Kya fix hua:** `shapeOf` call ko sahi Composable scope me rakha gaya
  (sequence-based), shape ab bhi design system se hi aata hai.

### A6. WebSocket `drainPendingWs`

- **Kya tha:** WebSocket ke pending messages drain karne wala
  `drainPendingWs` path build ko rok raha tha — #68–#78 sequence ki aakhri
  jaani hui layer.
- **Kya ho sakta tha:** Agar drain logic ko delete/stub kar diya jata, to
  pending messages ya to kho jate (change-inbox updates gayab) ya
  reconnect par duplicate purane updates phir se aa jate. Dono hi
  "ERP me kya badla" wale bharose ko todte hain.
- **Kya fix hua:** **Is report ke evidence me fix verified nahi hai.**
  App Build #78 **FAILED** raha aur iske baad ka green App Build
  recorded nahi hai (Rust Check #42 GREEN older head par tha, per-head
  green pending hai). Status: **open / unverified** — agli green build
  hi iska proof hogi, is report ka daava nahi; current head ka APK bhi
  claim nahi kiya gaya hai.

---

## B. Rust side

### B1. Clippy `large_enum_variant`

- **Kya tha:** Ek enum ka ek variant baaki variants se bahut bada tha;
  clippy `-D warnings` gate ne isey error bana diya. Bada variant matlab
  enum ki har value utni hi jagah leti hai, chaahe chhota variant hi kyun
  na ho.
- **Kya ho sakta tha:** Agar `#[allow]` laga kar chhod diya jata, to har
  message/page value bina wajah memory me phula rehta — low-end phone par
  sync ke time yehi cheez jank/OOM ki taraf le jaati hai. Aur ek allow
  doosre allows ka darwaza kholta hai.
- **Kya fix hua:** Bade variant ko box karke enum ka size barabar kiya gaya
  (sequence-based) — clippy saaf, bina allow ke.

### B2. Dead code

- **Kya tha:** Legacy/copy se aaya hua code jo ab kahin se call nahi hota
  tha, clippy/compiler warnings me phasa. Ye wahi purani bimari hai jo
  audits me baar-baar dikhi: `docs/ABSENCE-AUDIT.md` ke hisaab se legacy
  ERP/server/remote/OTP/Gmail code tree me bada hissa hai, kuch default
  build me compiled bhi hota hai.
- **Kya ho sakta tha:** Dead code sirf size nahi badhata — wo padhne wale
  ko jhootha map deta hai. Agla agent usi dead path ko "existing feature"
  samajh kar uspar kaam kar deta, ya usme chhupa purana VIT-AP logic
  galti se wapas wire ho jata.
- **Kya fix hua:** Jo dead code is layer me saamne aaya wo hataya gaya
  (sequence-based). **Poori legacy excision isse claim nahi hoti** — D1
  (legacy/server crates delete-vs-freeze) ab pending nahi hai: Kunal ne
  23 Dec 2026, 01:25 IST par settle kiya ki legacy code as-is chhodna
  hai (leave-as-is; na delete, na freeze) — `docs/COORDINATION.md`.

### B3. `remote-server` ke 8 stale tests

- **Kya tha:** Off-by-default `remote-server` feature ke **8 tests** purane
  behaviour par likhe the aur ab ke code se match nahi karte the. Ye
  feature default build me compile hi nahi hota (`docs/CI.md`: dedicated
  `remote-server` job isiliye hai, warna is code ka zero CI signal tha).
- **Kya ho sakta tha:** Stale tests do tarah se nuksaan karte hain — ya to
  har run red karke asal naye failures ko shor me chhupa dete hain, ya
  koi unhe delete karke feature ko bina kisi test ke chhod deta hai.
  Server/credential wala code bina test ke rehna RED-TEAM-2 P0-2 wali
  chinta ko aur bada karta.
- **Kya fix hua:** 8 stale tests ko maujooda behaviour ke hisaab se update
  kiya gaya (sequence-based), taaki `remote-server` job ka signal phir se
  matlab rakhe. Feature/legacy ka delete-vs-freeze faisla is fix se nahi
  hua — wo Kunal ne settle kiya hai: legacy as-is chhodna hai
  (23 Dec 2026, 01:25 IST), delete/freeze pending nahi hai.

---

## C. Data / logic bugs (build se aage ke)

### C1. Menu-overwrite bug

- **Kya tha:** ERP menu discovery ke time naya/partial menu map purane
  achhe map ko overwrite kar sakta tha. ERP ke page URL session-encrypted
  hote hain, navigation menu-label → href discovery se hota hai
  (`docs/ARCHITECTURE.md` §4, `docs/ERP-MECHANICS.md`), isliye menu map hi
  poori navigation ki neev hai.
- **Kya ho sakta tha:** Ek partial/failed discovery ke baad saare pages
  "not found" ho jate, jabki pichhla achha map maujood tha. Aur sabse
  khatarnaak: section heading ko href samajh lena — docs me recorded hai
  ki `Student Related` section click uske pehle child
  (`Online Payment`) par le jata hai. Menu map galat hua to payment-label
  exclusion wali fail-closed suraksha par bhi dabav padta. Payment kabhi
  app/MCP me nahi aana chahiye, fees sirf read-only — ye rule is bug ke
  sabse bade blast radius ko dikhata hai.
- **Kya fix hua:** Overwrite roka gaya — naya map tabhi purane ko badalta
  hai jab wo poora/valid ho, warna last-good map rehta hai
  (sequence-based). Ye wahi siddhant hai jo cache ke liye docs me pehle
  se likha hai: khaali/partial parse achhe data ko kabhi overwrite na kare
  (`docs/ERP-DATA-LAYER.md`, `docs/ERP-MECHANICS.md`).

### C2. Isolation HIGH-1, HIGH-2, MED-3

- **Kya tha:** Isolation audit me 2 HIGH aur 1 MED severity ke findings
  aaye (HIGH-1, HIGH-2, MED-3) — matlab ek student/feature ka data ya
  session doosre se alag rakhne wali seema me kamzori. In teeno ki exact
  file/line is report ke sources (docs) me nahi hai, isliye yahan unki
  detail invent nahi ki gayi hai.
- **Kya ho sakta tha:** Isolation tootna is app ka sabse gambhir failure
  hai: ek student ko doosre ka attendance/fees dikhna, ya ek session ka
  cache doosre login me reh jana. RED-TEAM-2 ne pehle hi credential
  custody (P0-2) aur auth failure taxonomy (P0-4) ko stop-ship kaha tha —
  isolation findings usi shreni me aate hain.
- **Kya fix hua:** Teeno findings par fix lagaya gaya (sequence-based),
  **lekin docs me inka re-audit/proof recorded nahi hai.** Status:
  fix claimed by sequence, **independent re-verification pending** —
  isolation jaise area me "fix lag gaya" aur "fix verify ho gaya" do
  alag baatein hain, aur ye report doosri baat claim nahi karti.

---

## D. Docs me recorded purani CI history (context, verified)

Ye #68–#78 se pehle ki kahani hai, taaki pattern samajh aaye — ye pehli
baar nahi hua ki ek fix ke peeche doosra error nikla ho. Table ki
aakhri do rows latest CI snapshot hain.

| Run | Kya hua | Nateeja |
|---|---|---|
| Rust Check #8 | fmt + deny red | Maintenance workflow se fix; uske baad fmt/deny green (`docs/CI.md`) |
| App Build #22 | detekt + APK + Kotlin tests | **GREEN once**, debug APK artifact verified (`docs/CI.md`) |
| App Build #23–#29 | Burst pushes par concurrency cancel | Failures **nahi** the — cancelled runs ko red ginna galat hoga |
| Rust Check #14 | erp-proto clippy 7× `E0599 is_empty`; workspace tests 473 pass / 5 fail / 2 ignored | RED; erp test step chala hi nahi, isliye fixture tests ka koi verdict nahi tha |
| Rust Check #15 | Clippy 1 error (`E0277` str vs &str, `fixtures.rs:494`); tests 474 / 4 / 2 | RED, lekin layer patli hoti gayi — wahi pattern jo #68–#78 me dikha |
| App Builds #40–#60 | Compile layers 31→13→1→7→10→2→1…, phir 15+6+1 Kotlin test failures | Ek-ek layer fix hoti gayi (`docs/COORDINATION.md`) |
| App Build #60 + Rust Check #27 | Dono SUCCESS, debug APK Drive par | **Green baseline** (22 Dec) — iske baad ke har daave ko per-head green chahiye |
| App Build #65 + Rust Check #32 | Push `26aeb11b` par running tha | Purana snapshot, ab superseded — neeche wali rows dekho |
| App Build #78 | Latest recorded App Build | **FAILED** — current/wiring head ka green build ya APK proof nahi hai |
| Rust Check #42 | GREEN, lekin older head par | Per-head green (App + Rust ek hi current head par) abhi **pending** |

## E. Audits se jude bade sach (jo in errors ki jad hain)

- **Demo-only sach (22 Dec audit state; 23 Dec tak wiring locally done,
  push pending, live login unproven — Kunal ke saath sitting pending,
  effect me manual captcha only, auto-captcha uncalibrated isliye
  kabhi auto-fill/auto-submit nahi, payment never / fees read-only):**
  `docs/SCREENS-DATA-AUDIT.md` ke **22 Dec audit-time** numbers —
  13 surfaces, **34 gaps**, 4 label fixes hue, us samay **30 gaps
  open the**; fees/notices Kotlin mock par the,
  attendance/timetable/marks/exams legacy shape par. Wiring ke baad
  kuch gaps band hue hain, lekin post-wiring recount is report me
  nahi hai — 34/30 ko aaj ka current count mat padho. Isi liye PageId,
  Calendar record aur Inbox jaise binding errors itne aaye: screens asal
  ERP shape se jud hi rahi thi.
- **Legacy bojh:** `docs/ABSENCE-AUDIT.md` — invite/consent/server
  machinery tree me hai, kuch default build me compiled hai; developer
  module release me bhi compiled hai (runtime-gated). Dead-code aur
  remote-server stale tests isi bojh ke lakshan hain.
- **Payment suraksha verified:** Absence audit §6 — fees read-only, app/MCP
  me payment nahi. Menu-overwrite bug ka fix isi seema ko bachata hai.
- **Real-structure rule:** `docs/ERP-REAL-CHECK-2026-12-22.md` aur
  COORDINATION ke hisaab se menu 20+5 (+3 singles), 11 Complete-Detail
  tabs, 22 active pages — assumption par parser nahi. Jo error assumption
  se aaya, uska fix bhi real structure se hi mana jayega.

## F. Khula kya reh gaya (is report ke evidence se)

1. `drainPendingWs` (A6) — App Build #78 FAILED; fix/green build
   unverified, current head ka APK claim nahi hai.
2. Isolation HIGH-1/2, MED-3 (C2) — fix sequence-based, re-audit pending.
3. **937 — unverified number**, kahin use nahi kiya gaya.
4. Wrapped ship/defer aur themes — Kunal ke pending decisions; is
   report ne inme se koi faisla nahi liya. (D1 legacy aur targetSdk ab
   pending nahi hain: D1 leave-as-is settle ho gaya — Kunal, 23 Dec
   2026, 01:25 IST; targetSdk pinned 37 hai, `app/module.yaml:41`.)
5. Per-head green (App + Rust ek hi current head par) — pending hai:
   App Build #78 FAILED, Rust Check #42 GREEN sirf older head par tha.
   Wahi is poori sequence ka asal "done" proof hoga.
6. **Wiring not pushed** — wiring locally done hai lekin push pending
   hai; push ke baad hi current head par CI ka per-head verdict milega.
7. **Live login sitting pending** — live login unproven hai; Kunal ke
   saath sitting me manual captcha ke saath asal ERP login test hona
   baki hai (auto-captcha uncalibrated hai, effect me manual only).
   Tab tak real-data match ka claim nahi hai.
8. **Backup decisions pending** — cloud backup par faisla abhi baki
   hai; is report ne uspar koi decision nahi liya.

---

## G. 23 Dec subah ke fixes (tree-verified, push/green/APK claim nahi)

Ye section 23 Dec 2026 subah ke fixes ki hai. Har item tree me padh kar
verify kiya gaya hai (file/line jahan pakka hai wahi diya hai); jahan
fix tree me **nahi** mila, wahan saaf "open / in-progress" likha hai.
Is section ka koi item push, per-head CI green, APK ya live login ka
proof **nahi** hai — wo sab ab bhi pending hain (section F). Live login
ab bhi unproven hai, manual captcha only hai.

### G1. LICENSE me upstream holder missing tha

- **Exact cause:** `LICENSE` me sirf MITAOE Mate side ke holder reh
  gaye the; upstream (jis codebase se ye bana) ka copyright holder
  gayab tha. MIT licence ki shart hai ki copyright notice har copy me
  rahe — holder ka naam hatna matlab attribution tootna, chahe code
  kitna bhi badal gaya ho.
- **Kya ho sakta tha:** Public repo bina upstream attribution ke jata;
  baad me koi bhi ye sawaal utha sakta tha ki upstream ka code bina
  uske notice ke redistribute ho raha hai.
- **Kya fix hua:** Upstream holder restore hua. Ab `LICENSE` ki pehli
  teen lines hain: `Copyright (c) 2026 vitapmate contributors`,
  `Copyright (c) 2026 mitaoemate contributors`, aur
  `Copyright (c) 2026 Kunal Ugale (MITAOE Mate)` — tree me verified.

### G2. Licence packaging exclusions

- **Exact cause:** `app/module.yaml` ke `resourcePackaging.excludes`
  me licence texts (`META-INF/**/LICENSE.txt`, `AL2.0`, `LGPL2.1`)
  exclude ho rahe the — APK chhota karne wali safai ne attribution
  files ko bhi build metadata samajh kar bahar kar diya tha.
- **Kya ho sakta tha:** APK ship hota bina Apache-2.0 attribution ke;
  repo ka LICENSE sahi hote hue bhi distributed binary licence ki
  shart todta.
- **Kya fix hua:** Licence exclusions hataye gaye. Ab excludes me sirf
  asal build metadata hai (`META-INF/*.version`, `kotlin/**`,
  `DebugProbesKt.bin`, `*.textproto`, `*.proto` waghera), aur wahi
  comment me saaf likha hai ki licence texts deliberately NOT excluded
  hain kyunki Apache-2.0 attribution / PLAN F17 unhe APK me maangta
  hai — tree me verified. APK ke andar asal me aaye ya nahi, ye
  agli release build hi batayegi; is report me APK claim nahi hai.

### G3. Dashboard unreachable tha — entry hi nahi thi

- **Exact cause:** Dashboard ka feature/screen (`dashboardFeature`,
  `DashboardPage`, `ErpDashboard` bridge record) maujood tha, lekin
  `shell/src/mitaoemate/Features.kt` ke `featureGroups` me uski entry
  nahi thi. Registry me na hone ka matlab: na More me tile, na route,
  na pin — screen bani hui thi par wahan pahunchne ka koi raasta nahi
  tha.
- **Kya ho sakta tha:** Wiring "done" dikhti (record, converter, page
  sab hai) lekin student ko dashboard kabhi dikhta hi nahi — wahi
  demo-only wali galti ka doosra roop: code hai, entry nahi.
- **Kya fix hua:** `dashboardFeature` ab "Classes" group ko lead karta
  hai (`Features.kt:52`), import aur registry comment ke saath;
  grouped tile hone se pinnable bhi hai aur demo/real dono accounts ko
  available hai (screen khud demo data label karti hai) — tree me
  verified. Phone par dikha ya nahi, ye live test ka sawaal hai,
  is report ka claim nahi.

### G4. R8 keeps — SyncWorker / AppFunctions, aur mapping gate

- **Exact cause:** Release minified hai (R8 + resource shrinking), aur
  do cheezein naam se bandhi hain: WorkManager worker ka class name
  apne database me persist karta hai aur update ke baad usi naam se
  reflectively instantiate karta hai; AppFunctions ka manifest service
  generated `mitaoemate.MitaoemateFunctions` hai aur assistant
  `AssistantFunctions` ke methods ko dispatch karta hai. R8 inhe
  rename/shrink kar deta to purana scheduled sync job aur assistant
  entry points chup-chaap mar jate — compile error nahi, phone par
  runtime failure.
- **Kya ho sakta tha:** Debug build sab theek, release APK me
  background sync aur app functions gayab — sabse der se pakda jaane
  wala failure.
- **Kya fix hua:** `app/proguard-rules.pro` me keeps lage:
  `mitaoemate.SyncWorker` exact naam + `(Context, WorkerParameters)`
  constructor ke saath, aur `MitaoemateFunctions` /
  `AssistantFunctions` poori class ke saath — tree me verified.
  Saath me CI gate (`.github/workflows/android-build.yml`, "Verify R8
  mapping keeps JNI names"): release build ke baad `mapping.txt`
  dhoondh kar check karta hai ki kept class rename to nahi hui, rename
  mila to job fail, aur mapping/seeds/usage/configuration artifact me
  upload hote hain. **Gate ki seema bhi saaf hai:** `Native` aur
  `*Callbacks` ka mapping me hona aur identity-mapped hona lazmi hai,
  lekin SyncWorker/AppFunctions sirf **tab** check hote hain jab
  mapping me present hon ("identity-mapped when present") — agar wo
  shrink hokar gayab hi ho jayein to gate unhe pakdega nahi; aur
  `mapping.txt` na mile to gate sirf warning dekar skip ho jata hai.
  Gate chala aur pass hua, iska proof agli CI run degi — yahan green
  claim nahi hai.

### G5. TLS silent fallback — ab hard-fail

- **Exact cause:** `rust/page-client/src/client/http.rs` me ring ke
  safe-default TLS versions na milne par code plain
  `Client::builder()` par gir sakta tha. Koi crypto provider installed
  nahi hai, isliye wo builder reqwest ke andar panic karta; aur agar
  kabhi provider install ho jata, to wo **chup-chaap platform cert
  store** se verify karta — bundled webpki roots aur extra
  intermediate CA gir jate, aur server images par system certificates
  hain hi nahi. Matlab ek hi galti do roop me: ya unexplained crash,
  ya bina bataye badla hua trust store.
- **Kya ho sakta tha:** TLS setup ki asal wajah kabhi saamne nahi aati;
  "kabhi chalta hai, kabhi nahi" wala network bug banta, aur
  credential wala traffic kis roots se verify ho raha hai ye koi
  pakke taur par keh nahi sakta tha.
- **Kya fix hua:** Silent fallback khatam — `https_client` ab usi
  jagah cause ke naam ke saath panic karta hai ("refusing to fall
  back to reqwest default TLS without the bundled/extra roots"),
  kyunki is builder-returning API ke paas error channel nahi hai;
  `erp-client` ka transport (`reqwest_transport.rs`) wahi failure
  `TransportError` ("TLS configuration failed") ke roop me return
  karta hai. Dono tree me verified. Ye server/desktop/test
  (`reqwest` feature) code hai; shipped Android build me reqwest
  feature on hi nahi hota — phone par iska asar claim nahi kiya gaya.

### G6. OkHttp stale comments — 10 fixed

- **Exact cause:** 10 jagah comments OkHttp ko transport bata rahe the,
  jabki asal transport Rust side hai (reqwest/rustls jahan feature on
  hai). Comments code ke saath update nahi hue the — purani
  architecture ki kahani naye code par chipki reh gayi thi.
- **Kya ho sakta tha:** Agla agent/maintainer comment padh kar OkHttp
  interceptor, pinning ya timeout dhoondhta jo hai hi nahi, aur asal
  transport ki jagah galat jagah fix lagata — B2 (dead code ka jhootha
  map) wali hi bimari, bas comments me.
- **Kya fix hua:** 10 stale comments theek kiye gaye; is update ke
  time tree ke source/docs me "okhttp" ka koi mention bacha nahi mila
  (grep-verified). Ye comment-only fix hai — behaviour badla, iska
  koi claim nahi.

### G7. MCP hostel envelope — provenance gap

- **Exact cause:** MCP ka `fees_readonly` cached `hostel_fees`
  envelope padh sakta tha, jabki hostel ledger ka page registry me
  disabled hai — uska ekmatra jaana hua source excluded payment page
  hai, koi non-payment read source verified nahi. Aisi haalat me
  present, owner-matching envelope bhi provenance ka proof nahi:
  wo ya to excluded payment page se aaya hoga ya planted file hai.
  Use serve karna matlab dono me se kisi ko bhi trusted figures me
  launder karna.
- **Kya ho sakta tha:** MCP se hostel fees ke aise number bahar jate
  jinka source payment page (jo app/MCP me kabhi aana hi nahi chahiye)
  ya koi rakhi hui file hoti — fees read-only wali seema kagaz par
  rehti, data peeche se aa jata.
- **Kya fix hua:** Tree me verified, fix laga hua hai:
  `rust/mmate-mcp/src/cache_core.rs` ka `fees_readonly` hostel
  envelope ko **kholta hi nahi** — `hostel` hamesha honest `null` +
  `hostel_note` ("hostel figures only once a non-payment read source
  is verified") hai, aur planted ya corrupt hostel file na call ko
  fail kar sakti hai, na apna freshness stamp jawab me ghusa sakti
  hai. Tests bhi tree me hain
  (`fees_are_readonly_hostel_never_served_while_disabled_and_pay_fields_never_ride`,
  planted/corrupt envelope cases ke saath). Tests pass hue, ye
  agli CI run batayegi — yahan green claim nahi. Registry kabhi
  verified non-payment source enable kare, tabhi ye read khulega.

### G8. ERP browser payment-guard gaps — challan / reversed exam-fee band, base-href open

- **Exact cause (challan):** Challan/remittance/net-banking wale
  payment synonyms (`challan`, `echallan`, `remit`, `remittance`,
  NEFT/RTGS/IMPS) pehle sirf native guard me the; injected scripts ki
  copies me nahi. Isliye "Generate Challan" button script layer se
  pass hokar apna payment page render kar sakta tha, aur "Fee Challan"
  link menu/search copies me list/click ho sakta tha.
- **Exact cause (reversed exam-fee):** Exam-fee guard "examfee" wali
  seedhi spelling pakadta tha, lekin shabdon ke alag ya ulte kram
  ("Fees for Exam", route me `fees/exam`) ko nahi — wahi payment/
  submit route doosre naam se khul sakta tha. Saath me ye bhi dhyaan
  rakhna tha ki `examFeedback` aur `feesDetails` galti se block na
  hon, warna read-only fees aur feedback bhi band ho jate.
- **Kya fix hua (dono):** Tree me verified — challan/remit synonyms
  ab native guard (`ErpPaymentGuard.kt`) aur scripts ki teeno copies
  (`ErpScripts.kt`) me hain, tests ke saath
  (`ErpPaymentGuardTest`, "Generate Challan" / "Fee Challan" /
  "e-Challan" cases). Reversed/apart exam-fee ke liye
  `isExamFeeWords` native me aur uska mirror scripts me hai; route
  guard flat (`applyForExamFees`), segmented (`exam/fees`,
  `fees/exam`) aur tail (`?next=/examfee`) teeno pakadta hai, aur
  `examFeedback` ko pehle hata kar judge karta hai taaki wo block na
  ho (`ErpExamFeeGuardTest` tree me hai). Payment never / fees
  read-only wali seema isse aur pakki hui; live ERP par test ab bhi
  sitting me hoga, yahan claim nahi.
- **Base-href gap — ab bhi OPEN / in-progress:** Page agar
  `<base href>` de, to browser relative URLs usi base se resolve
  karta hai, lekin guard scripts relative `data-url`, form `action`/
  `formaction` aur fetch/XHR input ko `new URL(..., location.href)`
  se resolve karte hain — `document.baseURI` tree me kahin use nahi
  hota (grep-verified). Matlab base-href wale page par guard ek URL
  judge karega aur browser doosra kholega; payment route is farq me
  chhup sakta hai. Anchor ka `link.href`/`anchor.href` browser khud
  base se resolve karke deta hai, isliye wo raasta theek hai — gap
  sirf haath se resolve kiye gaye relative routes me hai. **Ye fix
  tree me nahi hai; ise done mat samjho.** Band tab mana jayega jab
  resolution `document.baseURI` se ho aur uska test tree me dikhe.

### G9. Converter / 442 stale wording — 9 replacements

- **Exact cause:** Converter increment ke baad docs me "442 pass /
  1 fail" wala purana test number aise likha tha jaise wo current
  state ho, jabki failing test ka naam, run time aur command recorded
  hi nahi the, aur 05:48 IST ke `erp_recent.rs`/`demo.rs` edits ke
  baad koi re-run recorded nahi tha. Ek stale number nau jagah
  copy-paste hokar "verified green-ish" ka jhootha bharosa de raha
  tha — wahi galti jo is report ke 937 wale hisse me roki gayi thi.
- **Kya ho sakta tha:** Koi bhi doc padh kar 442/1 ko aaj ka verdict
  maan leta, aur asal fail (jo bhi tha) bina naam ke dab jata.
- **Kya fix hua:** 9 jagah wording badli gayi — `README.md` aur docs
  (`ARCHITECTURE.md`, `CI.md`, `COORDINATION.md` ×2,
  `DATA-LAYER-BRIDGE.md`, `PLAN.md`, `SCREENS-DATA-AUDIT.md`,
  `SCREENS.md`) me ab saaf likha hai: ye **last recorded** full
  mmate-core run hai, failing test/time/command not recorded, 05:48
  IST edits ke baad re-run recorded nahi, isliye 442/1 ko **stale**
  samjho jab tak re-run na ho; saath me "counts only, not a green
  claim" aur "No push, CI-green or APK claimed" bhi har jagah hai —
  tree me gin kar verified (9 occurrences). Number hataya nahi gaya,
  uski haisiyat sahi likhi gayi; asal verdict re-run aur per-head CI
  se aayega.
