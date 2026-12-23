# Branding — MITAOE Mate

Status: refined cookie-M icon in place (21 Dec 2026), generated from one
geometry by `scripts/generate_logo.py` (preview PNG + SVG + Android
vectors). On-device check still needed before any public release (see
below). Based on Vitap Mate (architecture/design reused under MIT
licence, credit to Vitap Mate by itsAster0 recorded in README Credits
and in-app — footer "based on" wording plus a Vitap Mate MIT entry in
the open-source licences list, both fixed in source, see "Name and
trademark cautions"; upstream holder verified and the upstream
copyright line restored in `LICENSE`; `LICENSE.txt`/`AL2.0`/`LGPL2.1`
packaging exclusions removed in source — verification in the built
APK is still pending; logic/screens written clean for MITAOE), and
its name, icon and branding are its own — nothing below reuses the
Vitap Mate mascot.

## Identity

- **Name:** MITAOE Mate (launcher label via `@string/app_name` in
  `app/res/values/strings.xml`, referenced from `AndroidManifest.xml`).
- **applicationId:** `com.mitaoe.mate`, version 0.1.0.
- **Palette:** Graphite `#3F3F46`, indigo accent `#4F46E5` (plus white for
  legibility on coloured backgrounds).
- **Mark:** a scalloped "cookie" badge (9 lobes,
  `r = R(1 + 0.04·cos 9(θ+π/2))/1.04`, matching the design language's
  cookie badge; the phase centres a lobe at the top so the badge is
  mirror-symmetric left/right) with a geometric **M** (twin pillars,
  deep vertex — open book / campus gate), an indigo diamond set into
  the M's vertex (edges parallel to the diagonals, tips flush with the
  vertices), a thin unbroken inner scallop ring echoing the badge
  edge, and a white-ringed indigo chip on the north-east diagonal,
  clear of the inner ring. The mark is upright (the earlier −5° tilt
  and the chip cutting the ring were removed 21 Dec 2026 as visual
  imperfections; `SplashExit.kt` now models the upright badge — no tilt).
  Badge + chip stay inside the adaptive safe zone (chip outer edge
  30 units from centre in the 108 viewport; safe radius 33). Original
  artwork — no MITAOE/MasterSoft logo, crest or wordmark is copied or
  imitated.
- **Preview:** the README shows `docs/logo-preview.svg` (text SVG, same
  light colourway — white badge, graphite M — on an indigo→graphite
  field), **not** `docs/logo-preview.png`: the coordinator's push helper
  excludes PNG/binary files, so a README `<img>` pointing at the PNG
  renders broken on GitHub even though the PNG exists on disk. The
  1024×1024 PNG is kept for store/listing use. Either preview is a brand
  presentation, not the default launcher icon: the installed default is
  still the dark badge on the yellow background of the 5-variant system
  below. Do not point the README back at the PNG until the push helper
  is verified to include binary files and the pushed tree is checked.
- **Regenerating:** `python3 scripts/generate_logo.py` (Pillow) rewrites
  the PNG preview, the SVG preview (`docs/logo-preview.svg`) and the six
  badge vectors from the same geometry, so they cannot drift apart. Edit
  the geometry/palette there, not in the XML or the SVG.

## Audit (47 files under `app/res/`, plus the manifest; recount 21 Dec 2026)

What still carried Vitap Mate branding before this change:

| Asset | Was | Now |
|---|---|---|
| `drawable/ic_launcher_foreground.xml` | mascot head (dark, winking) | graphite badge, white M, indigo-400 diamond/ring, white-ringed indigo chip |
| `drawable/ic_launcher_foreground_light.xml` | mascot head (white) | white badge, graphite M, indigo diamond/ring/chip |
| `drawable/ic_launcher_monochrome.xml` | mascot, face cut out | badge, M cut out (`evenOdd`) |
| `drawable/ic_notification.xml` | mascot head cut out | badge, M cut out, 24dp |
| `drawable/splash_mascot{,_light}.xml` | mascot, blinking eye | renamed `splash_badge{,_light}.xml`, same badge artwork, chip pulses |
| `drawable/splash_icon{,_light}.xml` | animated mascot (`eye` target) | animated badge (`chip` target, same `splash_blink` animator) |
| `mipmap-anydpi/launcher_icon{,_orange,_green,_blue,_white}.xml` | mascot foreground/monochrome | same wiring, new badge drawables; comments updated |
| `values/icon_colors.xml` | 5 background colours | **values unchanged** (see below), comment warns why |
| `values-v31/themes.xml`, `values-night-v31/themes.xml` | splash = mascot | splash = badge (same styles/colours), comments updated |
| `values/strings.xml` (+ hi/mr) | no Mitaoe/ERP wording | `app_name` plus the full UI string table (112 entries per locale: 99 mirrored with design `Strings.kt` + 13 Android-only app/shortcut/widget/tile labels; recount 21 Dec 2026) |
| `xml/shortcuts.xml` + `drawable/shortcut_*.xml` | generic Lucide icons, Timetable/Attendance/Exams labels, `com.mitaoe.mate` target | unchanged — no branding to replace |
| `drawable/widget_*.xml`, `tile_class.xml` | generic Lucide/cookie/row shapes, tinted in code | unchanged — no mascot, no Mitaoe wording |
| `AndroidManifest.xml` | label `MITAOE Mate` hard-coded, 5 `Icon*` aliases with shortcuts | label now `@string/app_name`; aliases/shortcuts unchanged |

Resource **names** `ic_launcher_foreground{,_light}`, `ic_launcher_monochrome`
and `ic_notification` were deliberately kept: Kotlin references them
(`AndroidHostAppActions.kt`, `SplashExit.kt`, notification builders,
`getIdentifier("ic_notification", …)`), and renaming them is outside the
branding workstream's file scope. Only the artwork inside changed.
`splash_mascot*` had no Kotlin references, so it was renamed outright.

### Leftovers found, not fixed here (other workstreams)

- `app/res/xml/data_extraction_rules.xml` / `backup_rules.xml` /
  `network_security_config.xml` — comments fixed (settings-only backup,
  phone-only; system CAs only, no bundled intermediate shipped), and the
  backup include now names the real settings file (`file/settings.json`,
  not the legacy `sharedpref/settings.xml`). Rules should still be
  re-checked against what the MITAOE data layer stores once real login
  lands.
- `SplashExit.kt` no longer models the old head (fixed since this audit
  was first written): it opens a circular window inside the upright
  badge (`BADGE_RADIUS = 21.2` in the 108 viewport, just inside the
  scallop valleys at 21.23 from centre; no tilt). On-device confirmation
  is still owed (see "Still needs real artwork" item 3).
- In-app mascot/branding outside `app/res/` (Compose screens, settings
  copy, `AppIcon.kt`'s "mascot" comment and `lightBadge` naming) was not
  audited here — design/screens workstreams own it.

## The 5 colour variants — kept, with a warning

Yellow (default) / orange / green / blue / white adaptive icons, the
`Icon*` activity-aliases, splash styles (`Splash.Orange` etc.) and
`icon_colors.xml` values are all unchanged. That is deliberate:
`features/settings/.../AppIcon.kt` hard-codes the same five background
colours, and `SplashExit.kt` identifies the chosen icon by matching the
splash disc colour against them. Recolouring `icon_colors.xml` alone
would silently break splash-exit icon detection and the settings picker
preview. If the variants are ever recoloured to a graphite/indigo family,
change `icon_colors.xml`, `AppIcon.kt` and the splash styles together,
in one commit, and re-test icon switching + splash on device.

Foreground choice per variant is unchanged too: dark badge on
yellow/white, light badge on orange/green/blue (`lightBadge` in
`AppIcon.kt` now effectively means "light badge").

## Still needs real artwork

1. **Final app icon** — the cookie-badge M is now the refined mark above,
   drawn as vector paths from `scripts/generate_logo.py` and checked
   legible at 48px in the preview render. Still check on device at 48dp,
   in themed/monochrome mode, and under circle/squircle/rounded-square
   masks before any public release; a designer pass remains optional.
2. **Store/listing assets** if ever published: 512×512 icon, feature
   graphic, screenshots — none exist yet.
3. **Splash** — badge is fine, but confirm the chip pulse + `SplashExit`
   window look right on a real API 31+ device (not verifiable on this VM:
   no Android SDK; CI is the compiler).
4. Any in-app illustration/mascot the screens workstream finds — replace
   with own artwork, do not reuse Vitap Mate's.

## Font

Google Sans Flex was removed (its licence does not permit this use);
the app currently falls back to the **system font**. That is the safe
default and needs no action.

To adopt a freely-licensed variable font later (e.g. **Inter**, SIL Open
Font License 1.1 — verify the licence file in the exact release used):

1. Download the official variable font (`InterVariable.ttf`) and its
   `LICENSE.txt` from the upstream release; keep the licence in the repo
   (e.g. `docs/licenses/` or beside the font) and credit it in-app: the
   expandable "Open-source licences" list in `Credits()`
   (`shell/src/mitaoemate/UpdatesScreen.kt`) already exists — add the
   font's entry there, as the OFL requires the copyright/licence notice
   to travel with the font.
2. Put the font where the design module loads fonts from (check how the
   removed Google Sans Flex was wired — font resource / Compose
   `FontFamily` in the design/theme code; that wiring is outside
   `app/res/` branding scope, route via the design workstream). Do not
   subset/rename in ways the OFL forbids (reserved font name rules apply
   to modified versions).
3. Re-check text metrics: a new font changes line heights and the
   floating pill nav / cookie badge labels first. Screenshot the main
   screens at large font scale before shipping.

Do not re-add Google Sans Flex, and do not bundle any font whose licence
has not been read in the copy actually downloaded.

## Name and trademark cautions

- **MITAOE Mate is an unofficial, student-made app. It is not affiliated
  with, endorsed by, or sponsored by MIT Academy of Engineering (MITAOE)
  or MasterSoft** (the ERP vendor). Say so plainly in the README, the
  app's About screen, and any store listing — the name uses "MITAOE"
  descriptively to say which college's students it is for, which makes
  the disclaimer more important, not less.
- Do not use MITAOE's or MasterSoft's logos, crests, wordmarks or brand
  colours-as-identity in the icon or UI. The current badge (graphite/
  indigo cookie + M) deliberately does not imitate either.
- If the college or MasterSoft ever objects to the name, be ready to
  rename (the label is a single string, `app_name`; the applicationId
  `com.mitaoe.mate` would be the painful part once users have it
  installed — another reason to settle the name before any wide release).
- Vitap Mate credit: upstream is MIT-licensed; the credit to Vitap Mate
  by itsAster0 must stay in README and in-app. The in-app credit is
  fixed in source: the `Credits()` footer in
  `shell/src/mitaoemate/UpdatesScreen.kt` reads "Architecture and design
  based on Vitap Mate by itsAster0 and contributors (MIT licensed).",
  and the expandable "Open-source licences" list in the same `Credits()`
  carries a "Vitap Mate — MIT License" entry. The upstream holder has
  been verified and the upstream copyright line restored in `LICENSE`
  (alongside the MITAOE Mate lines). The `LICENSE.txt`/`AL2.0`/`LGPL2.1`
  packaging exclusions have been removed in source (`app/module.yaml`);
  verification in the built APK is still pending. Do not use Vitap
  Mate's name, icon or mascot in a way that suggests this is their app
  or endorsed by them.
- Screenshots/marketing must not show real student data or imply official
  status; mock fixtures only until the ERP work is authorised and real.

## Verification done

- All 47 XML files under `app/res/` plus `AndroidManifest.xml` parse with
  Python's XML parser (see commit/PR notes for the run).
- `grep -ri 'mascot|mitaoe|erp' app/res app/src/AndroidManifest.xml`
  returns exactly one hit, a code comment naming the legacy
  `ErpBrowser` in the manifest (no mascot/Mitaoe branding; recount
  21 Dec 2026, round-4 shard-85 recheck).
- Not verified: on-device rendering, adaptive-icon masking, splash
  animation/exit, themed icon — no Android SDK on this VM; needs CI build
  + a device/emulator check.
