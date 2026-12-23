# Branding audit — Phase D prep (read-only)

> **Status update (23 Dec 2026) — read this first.** The audit body below is
> a **22 Dec 2026 snapshot**; where it conflicts with this banner, the banner
> wins and the body is preserved as dated evidence, not current state.
>
> - **In-app credit: fixed in source.** `shell/src/mitaoemate/UpdatesScreen.kt`
>   now credits Vitap Mate by itsAster0 and contributors (MIT licensed),
>   with footer "based on" wording ("Architecture and design based on
>   Vitap Mate by itsAster0 and contributors (MIT licensed).") —
>   superseding the rename-corrupted credit quoted in §1/§6. Verification
>   in the built APK is still owed (checklist a5).
> - **Licences screen: exists in source.** `UpdatesScreen.kt` carries an
>   expandable open-source licences list in Credits, including a
>   "Vitap Mate — MIT License" entry — superseding
>   "Licences screen: absent" in the verdict table and §6.
> - **`LICENSE.txt` packaging exclusions: removed in source.**
>   `app/module.yaml` `resourcePackaging.excludes` no longer strips
>   `META-INF/**/LICENSE.txt`, `META-INF/AL2.0` or `META-INF/LGPL2.1`
>   (a comment there records they are deliberately not excluded).
>   Verification in the built APK — green build + APK inspection that
>   the licence texts are present (checklist a4/a5) — is still pending.
> - **Upstream licence holder: verified, `LICENSE` restored.** The root
>   `LICENSE` again carries the verified upstream copyright line
>   alongside the MITAOE Mate lines — superseding the rename-suspect
>   holder line and pending-verification warning in §6.

Audited 22 Dec 2026 against `docs/PLAN.md` package **D** (`docs/PLAN.md:1021`):
"Font swap + branding + licences (§7): Inter/Roboto Flex + licence + metrics
pass, one icon variant, splash/shortcuts/strings, licences screen +
`LICENSE.txt` exclusion fix", 2–3 focused days, blocked on A (green APK —
given as App Build #60 / `e3423642` by the coordinator; this working tree has
no `.git`, so the SHA itself was not re-verified here).

**Scope/method:** read-only. `rust/` was not entered or audited (another agent
is editing `rust/erp-proto` in parallel), and `build/` was excluded. Counts
below are over the remaining **637 files** (519 `.kt`, 48 `.xml`, 16 `.md`,
33 `.yaml`, rest misc). No code was changed, nothing was built or pushed.
Payment stays permanently out (fees read-only) — nothing in Phase D touches
it; the one payment string found is the guard that blocks it
(`features/erp/src/mitaoemate/features/erp/ErpPaymentGuard.kt:22`).

## Verdict vs Phase D, in one table

| Phase D item | State today | Evidence |
|---|---|---|
| Own name in user-visible strings | ✅ Done | §1 below; 0 Mitaoe/ERP/VIT in `app/res` strings |
| Own icon (adaptive + monochrome + notification) | ✅ Done, 5 variants still ship | §2; PLAN wants **one** variant for v1 — decision |
| Splash (badge, light/dark, per-variant) | ✅ Done in resources; device check owed | §4 |
| Shortcuts/strings rebranded | ✅ Done | §1, §4 |
| Font swap (Inter/Roboto Flex + licence + metrics) | ❌ Not started — system font fallback | §3; font choice is Kunal's |
| Licences screen | ❌ Absent (About credits line only) | §6 |
| `LICENSE.txt` packaging-exclusion fix | ❌ Exclusions still present | `app/module.yaml` resourcePackaging, §6 |
| Theme default | Graphite, coherent with icon palette | §5 |

So Phase D is roughly **half done already** (name/icon/splash/strings landed
21 Dec, see `docs/BRANDING.md`); what remains is the font decision + swap +
metrics, the one-variant icon cut, and the licences work.

## 1. App name strings — MITAOE Mate vs legacy leftovers

- **Launcher label is a single string, correct in all 3 locales:**
  `app/res/values/strings.xml:4`, `app/res/values-hi/strings.xml:4`,
  `app/res/values-mr/strings.xml:4` — all `MITAOE Mate`. 112 `<string>`
  entries per locale (en/hi/mr), counted.
- **Manifest uses `@string/app_name` everywhere:** application label
  `app/src/AndroidManifest.xml:41` plus all 5 icon aliases at `:97,110,123,
  136,149`. No hard-coded label remains.
- **Zero legacy branding in Android resources:** `grep -ri 'mitaoe|erp|mascot'`
  over `app/res/` returns **0 hits**; over `app/src/AndroidManifest.xml`
  exactly 1, a code comment naming the legacy `ErpBrowser` class
  (`app/src/AndroidManifest.xml:6`). This matches `docs/BRANDING.md`'s
  verification claim — rechecked, still true.
- **Disclaimer present where PLAN §7 wants it (login screen copy):**
  `app/res/values/strings.xml:92` and `:115` (`login_disclaimer[_demo]`:
  "Unofficial app: MITAOE Mate is not affiliated with MITAOE or MasterSoft…"),
  mirrored in hi/mr at the same lines and in Compose strings
  `design/src/mitaoemate/ui/Strings.kt:275,298` (en), `:378,401` (hi),
  `:481,504` (mr). README carries it too (`README.md:9`).
- **Hard-coded "MITAOE Mate" in Kotlin quoted strings: 51 lines** across
  app/core/design/features/shell (e.g. login heading
  `features/login/src/mitaoemate/features/login/LoginScreen.kt:212`, calendar
  name `app/src/mitaoemate/CalendarSync.kt:80`, share label
  `features/settings/src/mitaoemate/features/settings/ThemeStudioScreen.kt:419`).
  Fine while the name stands; every one is a rename touch-point if D2 changes
  the name (see checklist b). Total "MITAOE Mate" hits excl. `rust/`: **139**
  (docs 34, features 41, app 33, design 8, shell 6, core 5, widgets 3,
  scripts 6, README 2, LICENSE 1).
- **The one intentional upstream mention in UI is the MIT credit** — but as
  quoted below it is **rename-corrupted** (upstream is Vitap Mate, not
  MITAOE Mate; code fix owed, out of this audit's scope). Dated quote
  preserved as evidence of the source string at audit time: `shell/src/mitaoemate/UpdatesScreen.kt:342` ("Design inspired by
  MITAOE Mate by itsAster0 and contributors (MIT licensed). MITAOE Mate is
  unofficial…"). PLAN §7 asks to verify this credit **in the built APK**, not
  just in source — still owed (checklist a).

### Legacy ERP/VIT — big count, almost none user-visible

Raw counts excl. `rust/`/`build/`: `erp` (case-insens.) **1,771 hits**,
`mitaoe` **129**, standalone `VIT` **49**, `mmate` **370**, `mascot` **22**.
Almost all of that is docs (mitaoe 118/129, mascot 20/22) or internal naming,
**not** user-visible copy. Breakdown that matters:

- **`/erp/` is the real MasterSoft ERP path** (`mitaoe.mastersofterp.in/erp/…`),
  not VIT branding — e.g. the cookie tests in
  `core/test/mitaoemate/data/DocsCookieTest.kt:16-18` and
  `core/test@android/mitaoemate/data/ErpCookiesTest.kt` (dozens of lines).
  Do **not** grep-and-replace these.
- **`features/erp/` module** (962 of the 1,193 Kotlin `erp` lines) is the
  ERP WebView feature under its legacy module/class name (`ErpScreen`,
  `ErpBrowser`, testTags like `"erp.title"` at
  `features/erp/src/mitaoemate/features/erp/ErpToolbar.kt:51`). Its
  **user-visible copy already says ERP**: title fallback `"ERP"`
  (`ErpScreen.kt:235`), `"Search ERP pages"` (`ErpSearch.kt:88-89`),
  `"ERP signed you out…"` (`ErpScreen.kt:416`). Nav label maps the legacy id
  to the ERP string: `design/src/mitaoemate/ui/Strings.kt:155`
  (`"erp" -> erp`). Renaming the module/id is a coordinated refactor
  (deep links, testTags, settings keys), not a branding string fix — flagged,
  not safe-blind (checklist b).
- **Settings copy is rewritten at the render boundary** because the Rust
  settings rows still carry legacy copy:
  `features/settings/src/mitaoemate/features/settings/SettingsScreen.kt:462-471`
  (`erpCopy()`: VTOP→ERP, VIT-AP→MITAOE, Vitap Mate→MITAOE Mate), plus
  mess/outing/server row rewrites at `:477-530`. Wrapped does the same for
  one regex: `features/wrapped/src/mitaoemate/features/wrapped/Slides.kt:475`.
  These shims can only be deleted once the Rust rows themselves are renamed —
  that is the parallel agent's territory, not Phase D.
- **Remaining Kotlin `mitaoe` hits: 5 lines, none user-visible except the
  credit** — `app/src/mitaoemate/BackgroundSync.kt:68` (comment; `:69` keeps
  the legacy work name `"erp_sync"` so it can be cancelled, never run),
  `core/src@android/mitaoemate/host/AndroidHttp.kt:149` (comment, legacy
  Sectigo CA), `core/test/mitaoemate/data/DocsCookieTest.kt:26` (negative
  test URL `erp.mitaoe.ac.in`), `ErpPaymentGuard.kt:10` (comment), and the
  credit at `UpdatesScreen.kt:342`.
- **Stale "mascot" wording: 2 code comments** —
  `features/settings/src/mitaoemate/features/settings/AppIcon.kt:6`
  ("the mascot on a flat colour") and
  `features/settings/src@android/mitaoemate/features/settings/SettingsAndroid.kt:87`
  ("behind the splash mascot"). Artwork is the badge; comments only.
- Settings keys still named `erpCompact`/`erpDesktop`
  (`core/src/mitaoemate/data/Settings.kt:283-284`) and cookie file
  `erp_cookies.v1` (`core/src@android/mitaoemate/data/ErpCookies.kt:62`) —
  persisted names; renaming needs migration, not branding scope.

## 2. Icon assets

- **Preview:** `docs/logo-preview.png` — 1024×1024 RGB PNG, 138,280 bytes;
  `docs/logo-preview.svg` — 6,414 bytes, text SVG twin. README shows the SVG
  (`README.md:2`) because the push helper excludes binaries
  (`docs/BRANDING.md`, Preview note). The generator
  `scripts/generate_logo.py` emits the PNG + 6 badge vectors
  (`scripts/generate_logo.py:263-312`) but **not** the SVG — the SVG can
  silently drift; already flagged in `docs/COORDINATION.md`.
- **Launcher:** exactly **5 adaptive icons**, all in `app/res/mipmap-anydpi/`
  (`launcher_icon{,_orange,_green,_blue,_white}.xml`, ~530 bytes each), each
  with `<background>`, `<foreground>` and `<monochrome>` (themed icon) —
  e.g. `launcher_icon.xml:3-7`. **No density-bucket mipmaps** (no
  `mipmap-hdpi/` etc., no launcher PNG/WebP anywhere — the only PNG in the
  tree excl. `rust/` is the logo preview). That is consistent with
  `minSdk: 28` (`app/module.yaml:35`): adaptive icons exist since API 26, so
  no legacy raster fallback is needed. No separate `android:roundIcon` —
  adaptive masking covers circle/squircle.
- **Foregrounds/monochrome/notification:** vector drawables, all generated
  badge artwork — `ic_launcher_foreground.xml` (6,373 B, dark badge),
  `ic_launcher_foreground_light.xml` (6,326 B), `ic_launcher_monochrome.xml`
  (3,173 B, M cut out), `ic_notification.xml` (2,994 B). Notification icon is
  wired: `app/src/mitaoemate/BackgroundSync.kt:298`,
  `app/src/mitaoemate/LiveUpdates.kt:351,418`. Resource names were kept
  deliberately (Kotlin references them); only artwork changed
  (`docs/BRANDING.md`).
- **5 variants vs PLAN:** PLAN §7/F18 (`docs/PLAN.md:881`) targets **one icon
  variant for v1**, variants returning post-v1 as a coupled change. Today all
  5 ship: 5 aliases in the manifest (`AndroidManifest.xml:94-158`), 5
  backgrounds in `app/res/values/icon_colors.xml:5-9` (yellow `#FFD60A`
  default, orange `#FF5A1F`, green `#00B869`, blue `#1A73E8`, white
  `#FFFFFF`), the same 5 hard-coded again in
  `features/settings/.../AppIcon.kt:8-14`, and splash styles per variant
  (§4). `docs/COORDINATION.md:241` already flags this as needing Kunal's
  confirmation (which colourway survives). **Do not recolour
  `icon_colors.xml` alone** — `SplashExit.kt` identifies the chosen icon by
  matching the splash disc colour (`docs/BRANDING.md`, 5-variant warning).
- **Missing for any store listing:** 512×512 store icon, feature graphic,
  screenshots — none exist (`docs/BRANDING.md`, Still needs real artwork).
  Only relevant if/when distribution (package K / D2) is decided.
- **Not verified here:** on-device rendering at 48dp, themed/monochrome mode,
  circle/squircle masks. No Android SDK on this VM; needs the APK on a
  device/emulator.

## 3. Font — files, licences, wiring

- **Font files in tree: 0.** No `.ttf`/`.otf`/`.woff*` anywhere excl.
  `rust/`; no `res/font/` directory; no file with "font" in its name.
  Google Sans Flex is gone, as PLAN F15 requires (`docs/PLAN.md:856`).
- **Font licences in tree: 0.** The only licence file excl. `rust/` is the
  root `LICENSE` (MIT, both copyright lines present: `LICENSE:3-4`). No
  `docs/licenses/`, no OFL/Apache font licence text — because no font is
  bundled yet.
- **Current rendering = system font, by an explicit switch:**
  `app/src/mitaoemate/AndroidHostAppActions.kt:47-48`
  (`appFontRes get() = 0 // system font for now…`), passed at
  `app/src/mitaoemate/MainActivity.kt:190` into `AppTheme(fontRes = …)`
  (`design/src/mitaoemate/ui/Theme.kt:111,116`), where `0` →
  `FontFamily.Default` (`design/src@android/mitaoemate/ui/ThemeAndroid.kt:77-78`;
  iOS always `FontFamily.Default`, `design/src@ios/mitaoemate/ui/ThemeIos.kt:11`).
  The variable-font loading code for a future bundled font already exists:
  weights 400–800 via `FontVariation` at `ThemeAndroid.kt:80-86` — so the
  swap is "drop in font resource + return its id", not new plumbing.
- **Stale comments that will lie after the swap (fix with it):**
  `ThemeAndroid.kt:68-71` still documents the removed Google Sans Flex as
  the loaded font; `design/src/mitaoemate/ui/Type.kt:14` notes tracking is
  Inter's curve, "not retuned for Google Sans Flex". PLAN F15 explicitly
  calls for updating the `ThemeAndroid.kt` comment with the swap.
- **Typography is already Inter-metric:** tracking curve in
  `design/src/mitaoemate/ui/Type.kt:26` is Inter's dynamic metrics, with a
  Devanagari guard (zero tracking, +18% leading for hi/mr) at `:22-27` —
  relevant to the metrics pass: a Latin font swap must not break hi/mr
  rendering, which will still fall back to a system Devanagari face.
- **User font choice exists in Theme Studio:** "App Sans" / Monospace /
  Serif (`features/settings/.../ThemeStudioScreen.kt:134-138`), resolved at
  `design/src/mitaoemate/ui/system/ResolvedDesign.kt:194-198`. "App Sans"
  currently means system sans; after the swap it would mean the bundled
  font — label may want the font's real name (decision-adjacent, checklist b).
- **Choice not made:** Inter (SIL OFL 1.1) vs Roboto Flex (Apache 2.0) vs
  keep system font — `docs/COORDINATION.md:232`, PLAN F15. **Kunal's call.**
  Whichever is picked: font file + its licence text in repo + in-app credit
  + metrics pass (label truncation in nav/badge/ConnectedChoice, tabular
  digits, large font scale, real device) per `docs/PLAN.md:856-862` and
  `docs/BRANDING.md` Font section. Download must come from the upstream
  release with its licence read in the copy actually downloaded; do not
  re-add Google Sans Flex.

## 4. Splash + shortcuts

- **Splash icon:** animated badge, chip pulses —
  `app/res/drawable/splash_icon.xml:3-6` / `splash_icon_light.xml:3-6`,
  animator `app/res/animator/splash_blink.xml`, badges
  `splash_badge{,_light}.xml` (generated, §2). No mascot artwork remains.
- **Splash styles:** API 31+ `windowSplashScreen*` in
  `app/res/values-v31/themes.xml:14-17` (yellow disc default) and
  `values-night-v31/themes.xml` (dark background `#FF121414`); per-variant
  `Splash.Orange/Green/Blue/White` at `values-v31/themes.xml:20-32` (White
  reuses the dark badge, so no animated-icon override — correct). Pre-31:
  plain window background only (`values/themes.xml`, `values-night/themes.xml`).
  Exit animation models the upright badge: `app/src/mitaoemate/SplashExit.kt:43`
  (`BADGE_RADIUS = 21.2`), drawable picked by `lightBadge` at `:73`.
- **Shortcuts:** 3 launcher shortcuts (Timetable/Attendance/Exams),
  `app/res/xml/shortcuts.xml:6-44`, all targeting `com.mitaoe.mate` /
  `mitaoemate.MainActivity`, labels via strings, generic icons
  (`shortcut_{timetable,attendance,exams}.xml` + night variants). No outing
  shortcut, no mess widget — PLAN F18's removals are already reflected.
  Disabled-message string names MITAOE Mate (`strings.xml:11`, all locales).
- **Owed:** on-device confirmation of chip pulse + `SplashExit` window on
  API 31+ (`docs/BRANDING.md` item 3). Not verifiable from this VM.

## 5. Theme default

- **Default palette = Graphite**, matching the icon's graphite/indigo:
  `design/src/mitaoemate/ui/Colors.kt:18` (`Graphite`, seed `#3F3F46`,
  accent `#4F46E5`), `Palette.Default = Graphite` at `Colors.kt:25`;
  `AppTheme` defaults `palette = Palette.Default`,
  `designConfig = DesignConfig.Default` (`design/src/mitaoemate/ui/Theme.kt:109,112`),
  dark follows system (`:108`). Window/splash backgrounds match Graphite
  light `#FFFBF9F9` / dark `#FF121414` (`app/res/values/themes.xml:5`,
  `values-night/themes.xml:5`) — no cold-start flash mismatch.
- **Theme packs present:** 6 under `themes/` (cyberpunk, holiday,
  liquidglass, notebook, nothing, retropixel) plus Expressive/BuiltInExtras
  in design (`design/src/mitaoemate/ui/system/ThemePack.kt:412`). Whether
  themes ship in v1 or are cut is a **pending Kunal decision** — flag only,
  nothing here assumes either way. Same for Wrapped
  (`features/wrapped/`, card at `shell/src/mitaoemate/MoreScreen.kt:80`):
  present in tree, ship/cut undecided.
- One inconsistency to note, not fix blindly: launcher default is the
  **yellow** icon variant while the app theme default is graphite/indigo —
  the README/preview present graphite/indigo, the installed icon is dark
  badge on yellow (`docs/BRANDING.md` Preview note). Which colourway is
  "the" icon is part of the one-variant decision (checklist b).

## 6. Licences (Phase D's third leg)

- **Root `LICENSE` — upstream holder PENDING VERIFICATION (corrected
  23 Dec 2026; audit originally called this "correct"):** MIT text with
  `Copyright (c) 2026 mitaoemate contributors` and
  `Copyright (c) 2026 Kunal Ugale (MITAOE Mate)` (`LICENSE:3-4`). The first
  line is rename-suspect — upstream is Vitap Mate by itsAster0 — so it must
  not be quoted as the upstream notice until verified verbatim against
  upstream; do not invent a replacement holder line.
- **Licences screen: absent.** About (`shell/src/mitaoemate/UpdatesScreen.kt:56`,
  credits item `:74`, `Credits()` `:338-353`) has the one-line Vitap Mate credit (rename-corrupted in source, see §1) + unofficial disclaimer + source link, but no licence texts, no
  Lucide ISC credit, no dependency list. PLAN F17 (`docs/PLAN.md:845`)
  requires the screen covering MIT (upstream + this project), Lucide (ISC),
  the swapped font's licence, and every bundled dependency.
- **Packaging still strips licence texts:** `app/module.yaml`
  `resourcePackaging.excludes` includes `META-INF/**/LICENSE.txt`,
  `META-INF/AL2.0`, `META-INF/LGPL2.1` (with the comment "Licence texts and
  build metadata nothing reads at run time"). PLAN F17: remove the exclusions
  where feasible **and** ship the in-app screen. Still to do.
- **Dependency inventory to cover:** 22 distinct external coordinates across
  the `module.yaml` files excl. `rust/` (AndroidX/Compose, Lucide
  `com.composables:icons-lucide-cmp:2.2.1` at `design/module.yaml:15`,
  material-kolor, Play app-update, etc.). Their licences (mostly Apache 2.0,
  Lucide ISC) need collecting from the actual artifacts at execution time —
  not asserted here.
- **Asset inventory:** no bundled college logo/photos, no captcha model, no
  CA pem, no mess JSON found excl. `rust/` (only image assets in tree are
  the two logo previews, §2). `rust/` side of the inventory is the parallel
  agent's/D1's, not audited here.

## Counts summary (excl. `rust/`, `build/`)

| Thing | Count |
|---|---|
| Files audited | 637 (519 `.kt`, 48 `.xml`, 16 `.md`) |
| `app/res` XML files (all parse clean) | 47 |
| Strings per locale (en/hi/mr) | 112 / 112 / 112 |
| Legacy branding in `app/res` strings | **0** |
| "MITAOE Mate" hits (all files) | 139 (51 hard-coded in Kotlin strings) |
| `mitaoe` hits | 129 (118 in docs; 1 user-visible = the MIT credit) |
| `erp` hits | 1,771 (mostly ERP `/erp/` path + `features/erp` naming; 0 user-visible as branding) |
| `mascot` hits | 22 (20 docs, 2 stale code comments) |
| Adaptive launcher icons | 5 (each fg + bg + monochrome) |
| Raster launcher icons / mipmaps | 0 |
| Font files / font licences | 0 / 0 |
| Licence files | 1 (root `LICENSE`) |
| External dependency coordinates | 22 |
| Theme packs under `themes/` | 6 |

## Phase D execution checklist

### (a) Safe to do without a Kunal decision

1. Fix the 2 stale "mascot" comments (`AppIcon.kt:6`, `SettingsAndroid.kt:87`)
   and the stale Google Sans Flex doc comment (`ThemeAndroid.kt:68-71`) —
   wording only, no behaviour change. (If the font swap lands first, fold
   the `ThemeAndroid.kt`/`Type.kt:14` comment updates into that change, as
   PLAN F15 says.)
2. Teach `scripts/generate_logo.py` to also emit `docs/logo-preview.svg`
   from the same geometry, so preview PNG/SVG/vectors cannot drift
   (already flagged in `docs/COORDINATION.md`).
3. Build the licences screen content for what is already decided: MIT
   (upstream holder line only after verification against upstream — pending), Lucide ISC, and the 22 dependency coordinates'
   licences collected from the actual artifacts; wire it from About
   (`UpdatesScreen.kt:74` credits item). Leave a slot for the font licence.
4. Remove the `META-INF/**/LICENSE.txt` / `AL2.0` / `LGPL2.1` exclusions in
   `app/module.yaml` where feasible, and prove it with a green CI build +
   APK inspection (licence texts present, size delta recorded). If removal
   breaks packaging, report — don't force it.
5. Verify the About credit + login disclaimer **in the built APK** (PLAN
   F17), and do the owed device checks when a device/emulator is available:
   icon at 48dp, themed/monochrome, circle/squircle masks, splash chip
   pulse + `SplashExit` on API 31+, icon switching across the 5 variants.
6. Keep system-font fallback until the font decision lands — it is the safe
   default; do not bundle any font in the meantime.
7. Re-run the zero-legacy grep (`mitaoe|erp|mascot` over `app/res` +
   manifest) after any Phase D change and record the count.

### (b) Needs a Kunal decision — flag, do not decide

1. **Font choice:** Inter (OFL 1.1) vs Roboto Flex (Apache 2.0) vs keep
   system font (`docs/COORDINATION.md:232`). Blocks: font file + licence in
   repo, `appFontRes` wiring, in-app credit, metrics pass (nav/badge
   truncation, tabular digits, large font scale, hi/mr fallback), and
   possibly renaming the "App Sans" Theme Studio label
   (`ThemeStudioScreen.kt:135`).
2. **Icon variants:** confirm PLAN F18's one-variant v1 cut and **which
   colourway survives** (yellow default today vs graphite/indigo brand
   presentation), or ship all 5 (`docs/COORDINATION.md:241`). The cut
   touches manifest aliases, `icon_colors.xml`, `AppIcon.kt`, splash
   styles and `SplashExit` colour matching — one coupled change + device
   test, whichever way he decides.
3. **Name/trademark/distribution (D2):** "MITAOE Mate" + `com.mitaoe.mate`
   (`app/module.yaml:31`) vs a rename-ready fallback, before any Play upload
   or wide release (PLAN §7/F16). A rename touches `app_name` (easy), the
   51 hard-coded Kotlin strings, calendar name, share labels, and
   applicationId (painful post-install). Store assets (512 icon, feature
   graphic, screenshots) also wait on this.
4. **Themes ship/cut** (6 packs under `themes/` + Theme Studio) and
   **Wrapped ship/cut** (`features/wrapped/`) — both present, both
   undecided; Phase D must not assume either.
5. **D1 legacy — SETTLED leave-as-is (Kunal, 23 Dec 2026 01:25 IST), not a pending decision** — the `erpCopy()` shims
   (`SettingsScreen.kt:467-471`, `Slides.kt:475`), `features/erp` module
   naming, `erpCompact`/`erpDesktop` keys and `erp_cookies.v1` can only
   be cleaned up when the Rust rows/modules are renamed or deleted under
   settled D1. Not Phase D work; do not rename blind (persisted keys, testTags,
   deep links).
6. **targetSdk — SETTLED, pinned 37** (`app/module.yaml:41`, minSdk 28,
   compileSdk 37.1; audit-time "unstated" finding superseded). **Backup
   scope** (`settings.json` contents riding to cloud backup) remains a
   pending decision adjacent to Phase D; flagged here only.
7. Final icon designer pass (optional per `docs/BRANDING.md`) — only if
   Kunal wants one; current badge is shippable pending device checks.
