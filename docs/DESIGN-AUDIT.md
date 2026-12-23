# MITAOE Mate — Design Audit (verified against Vitap Mate clone code)

> **Superseded on copy scope (21 Dec 2026 clarification): inspiration, not patched
> copy.** Design/themes reuse is approved (MIT, credit in README; LICENSE holder pending verification); logic, data layer
> and screens are written clean for MITAOE. Any "copy / adapt / prune the copied
> tree" wording below is historical — [PLAN.md](PLAN.md) and
> [ARCHITECTURE.md](ARCHITECTURE.md) win where they conflict. **Current truth (23 Dec 2026):** `REAL_ERP_LOGIN_ENABLED = true` with **manual captcha only**; real ERP wiring is done (fetch / sweep / term discovery / owner stamp); demo stays separate and labelled; **payment never, fees read-only**; auto-captcha is uncalibrated/off; branch `wiring-real-erp` push is pending. Earlier demo-only / hard-disabled status lines below are dated history, not current truth.
> The app is phone-only with no server; audit/inventory rows below are
> the dated state at writing.
> **Post-wiring themes note (23 Dec 2026, not pushed):** theme packs
> now carry Material 3 Fixed colour roles (identical in light, dark
> and pure-black, per the M3 definition) and per-pack icon overrides.
> That is implementation state only — whether themes/Wrapped ship in
> v1 remains Kunal's pending decision (docs/COORDINATION.md), and no
> push/CI-green/APK is claimed for this state.
>

Source of truth: `~/workspace/mitaoe-mate-analysis/repo` at git HEAD `935395e`
(v3.2.9, versionCode 3002900). Working tree had 10 modified + 2 untracked files
(attendance OD work); those files were read via `git show HEAD:<path>`. All LOC
below are HEAD text LOC (`.kt/.rs/.toml/.yaml/.md/.xml/.json`), counted per file.
Paths are clone-relative; in this repo the same files live under the renamed
package `mitaoemate` instead of `vitapmate`.

**Decision key:** **Copy** = take as-is (rename only) · **Adapt** = same layout/code,
MITAOE data/strings · **Drop** = do not ship · **Defer** = v2.

## 0. Corrections — read first

1. **No Home screen.** Landing tab is Timetable. `shell/src/mitaoemate/Nav.kt` (28 LOC):
   `defaultNavTabs = listOf("timetable", "attendance", "more")`; initial route is
   `navTabs.first()`. Tabs are user-configurable (`Settings.current.navTabs`, filtered
   against `tabChoices`), but the default first tab — and therefore the landing
   screen — is the timetable agenda. There is no dashboard/home composable anywhere
   in `shell/` or `features/`.
2. **No big attendance ring.** The attendance % is a **62dp cookie badge**
   (`features/attendance/src/mitaoemate/features/attendance/CourseCard.kt`, 276 LOC,
   `Modifier.size(62.dp)` at lines 187/211/241), with a thin progress line under it
   (`AttendanceLine.kt`) carrying a 75% threshold tick. Shape encodes standing
   (§4.1). Any "attendance rings" wording in older docs is wrong.
3. **7 presets, not 6 themes.** Expressive (default, in `design/`) + 6 packs in
   `themes/` + **BuiltInExtras**, which is *not* a preset — it contributes 1 extra
   surface, 2 atmospheres, 3 palettes and no preset/nav/controls (§1).
4. **Cards have no drop shadow.** Elevation is tonal (§2.5). The only real shadow
   in the default design is the floating nav bar (10dp × shadowScale, tonal 2dp).

## 1. Theme system — Expressive default + 6 packs + BuiltInExtras

### 1.1 Plugin contract (`design/src/mitaoemate/ui/system/`, 7 files, 2,440 LOC)

| File | LOC | Holds |
|---|---|---|
| `ThemePack.kt` | 330 | `ThemePack` interface + `ThemeRegistry`; renderer interfaces: `SurfaceRenderer`, `ControlRenderer`, `NavBarRenderer`, `AtmosphereRenderer`; `SurfaceRole` (10: Card, Panel, Tile, TilePrimary, Chip, Dialog, Sheet, Toast, TopBar, Input), `BadgeRole` (5: Hero, Status, Icon, Avatar, Watermark), `ButtonKind` (5), `ThemeParam` (declarative Theme-Studio sliders), `DesignPreset`, `ThemePalette` |
| `DesignConfig.kt` | 331 | Persisted mix-and-match config (versioned JSON in Rust Settings): preset/surface/controls/navBar/atmosphere/palette ids, custom seed colour, fontId, motionId, cornerScale 0–1.5, borderScale 0–2, shadowScale 0–2, densityScale 0.85–1.15, atmosphereIntensity 0–1, per-pack params, ≤12 saved mixes |
| `ExpressivePack.kt` | 874 | Expressive pack + BuiltInExtras + default badge/progress/segmented renderers + Aurora/Starfield atmospheres |
| `ResolvedDesign.kt` | 233 | `StyleShapes` (corner scale), `StyleMotion` (5 motion schemes), `resolveDesign`, `AtmosphereHost` (pauses off-resume, hides under reduced motion) |
| `SeedColor.kt` | 187 | Custom-seed → colour scheme generation |
| `ThemeEffects.kt` | 395 | Tap-triggered theme effects overlay (top-bar tap easter egg) |
| `Backdrop.kt` | 90 | Backdrop capture for glass-style packs (`needsBackdrop`) |

Registry order = Appearance/Theme Studio listing order (`shell/src/mitaoemate/Themes.kt`,
30 LOC): Expressive, LiquidGlass, RetroPixel, Holiday, Notebook, Nothing, Cyberpunk,
BuiltInExtras. Adding a pack = one module + one line there. **Copy whole system.**

### 1.2 The packs

| Pack | Module LOC (files) | Preset label / badge | Surface / Controls / Nav / Atmosphere / Palette ids | Params | Decision |
|---|---|---|---|---|---|
| **Expressive** (default) | in `design/` (ExpressivePack.kt 874) | "Material 3" / "Default", tagline "Expressive tonal surfaces & crisp springs", preview #4F46E5 on #F5F3F3 | `expressive` / `expressive` / `expressive` ("Floating Pill") / none / Graphite default | — | **Copy** — this is the baseline look |
| **Liquid Glass** | `themes/liquidglass` 2,963 (6) | "Liquid Glass" / "Lab", "Refracting lenses, spring swell & glossy rims", #0070DC/#EAF1F9/#67D4FF, PreviewKind.Glass | `liquid_glass` ×3 / — / `liquid_crystal` "Crystal Glass" | shader-backed (`LiquidGlassShader.kt`, Android/iOS effect actuals) | **Copy** |
| **Retro Pixel** | `themes/retropixel` 2,721 (5) | "Retro Pixel" / "8-Bit", "Stepped pixel frames, bevels & 16-bit charm", #3B5DC9/#F4F1DE/#E07A5F, Pixel | `retro_pixel` / `retro_pixel` ("Pixel Bevel") / `pixel_dock` / `pixel_grid` / `pixel16` "16-Bit Cartridge" | notch 0.5, shadow 0.6, bevel 0.7 | **Copy** |
| **Holiday** | `themes/holiday` 2,558 (4) | "Holiday" / "Xmas & NY", "Christmas snow, evergreen & New Year gold", #14532D/#F9F7F2/#C81E3A, Festive | `holiday_frost` / `holiday_glow` / `holiday_bar` / `holiday_snow` / `winter_gala` "Winter & Gold" | — | **Copy** (seasonal; keep) |
| **Notebook** | `themes/notebook` 2,177 (8) | "Notebook" / "Paper", "Ruled paper, fountain ink & highlighter", ink-navy/paper-cream/margin-red, Flat | `notebook_paper` "Campus Paper" / `notebook_ink` "Fountain Ink" / `notebook_tabs` / `notebook_grid` / `campus_paper` "Paper & Chalk" | — | **Copy** — most on-brand for a college app |
| **Nothing** | `themes/nothing` 1,846 (5) | "Nothing" / "Dot", "Dot-matrix monochrome with a single red LED", white/black/red, Flat | `nothing_dot` "Dot Matrix" / `nothing_glyph` "Glyph Hardware" / `nothing_dock` "Glyph Capsule" / `nothing_matrix` / `nothing_mono` "Monochrome Red" | dots, red, glyph | **Copy** |
| **Cyberpunk** | `themes/cyberpunk` 2,641 (6) | "Cyberpunk" / "HUD", "Chamfered neon HUD, voltage bars & night-city glow", #00F0FF/#0F1426/#FF2A85, Flat | `cyber_hud` / `cyber_neon` "Neon Circuit" / `cyber_deck` / `cyber_grid` / `neon_night` "Neon Night" | glow, bevel, scan, chroma | **Copy** |
| **BuiltInExtras** | in `design/` (ExpressivePack.kt:139) | *no preset* | surface `hairline_flat` "Editorial Flat" / — / — / atmospheres `aurora_glow`, `starfield` / palettes `emerald` #047857, `rose` #BE123C, `amber` #B45309 | — | **Copy** |

Every pack overrides the same seams: container chrome per `SurfaceRole`, badge
silhouette per `BadgeRole`, buttons/chips/switch/slider/slide-to-confirm, progress
track, segmented chrome+pill, nav bar drawing, icon overrides + themed icon
effects, top-bar decoration, atmosphere overlay. That is why screens need zero
theme code — they call `SectionCard`, `ThemeBadge`, `ConnectedChoice`,
`FloatingNavBar` and the active pack renders them.

### 1.3 Mix-and-match axes (Theme Studio)

`features/settings/.../ThemeStudioScreen.kt` (738 LOC) + `Appearance.kt` (431 LOC):
preset picker, then independent surface/controls/nav/atmosphere/palette pickers,
custom seed colour, font (`sans` App Sans / `mono` / `serif`), motion
(Expressive/Fluid/Snappy/Gentle/Reduced), corner/border/shadow/density sliders,
atmosphere intensity, per-pack `ThemeParam` sliders, saved mixes (≤12), shareable
JSON export/import, reset to Expressive defaults. Appearance adds: theme
(system/light/dark), pure-black OLED toggle, haptics toggle, display size, colours
(Graphite/Indigo/Ocean/Violet/wallpaper), app icon picker, tabs-in-bar editor
(`TabsScreen.kt` 617 LOC + `TabsPreview.kt` 98). **Copy whole; adapt strings only.**

## 2. Design tokens

### 2.1 Palettes (`design/src/mitaoemate/ui/Colors.kt` 164 LOC, `ColorTables.kt` 45 LOC)

4 built-in palettes on neutral grey surfaces; roles/tones precomputed once from
materialkolor 5.0.1 into tables (no colour library shipped):

| Palette | primary seed | accent seed |
|---|---|---|
| **Graphite (default)** | #3F3F46 | #4F46E5 (indigo) |
| Indigo | #4F46E5 | #4F46E5 |
| Ocean | #0369A1 | #0369A1 |
| Violet | #7C3AED | #7C3AED |

Plus: wallpaper dynamic colour (Android 12+, `ThemeAndroid.kt`), custom seed,
and per-pack palettes (§1.2). Graphite scheme values (from `ColorTables.kt`):

| Role | Light | Dark | Pure-black dark |
|---|---|---|---|
| background / surface | #FBF9F9 | #121414 | #000000 |
| surfaceContainerLowest (card, light) | #FFFFFF | #0D0E0F | #0D0E0F |
| surfaceContainerLow (card, dark) | #F5F3F3 | #1B1C1C | #1B1C1C |
| surfaceContainer | #EFEDED | #1F2020 | #1F2020 |
| surfaceContainerHigh (secondary/muted) | #E9E8E7 | #292A2A | #292A2A |
| surfaceContainerHighest | #E3E2E2 | #343535 | #343535 |
| onBackground / onSurface | #1B1C1C | #E3E2E2 | #FFFFFF |
| onSurfaceVariant (muted text) | #464747 | #C7C6C6 | #C7C6C6 |
| primary | #000000 | #FFFFFF | #FFFFFF |
| onPrimary | #E3E1EA | #1B1B21 | #1B1B21 |
| primaryContainer | #3B3B42 | #D5D3DC | #D5D3DC |
| secondary | #5E5E5E | #C6C6C6 | #C6C6C6 |
| outline / outlineVariant (border) | #777777 / #C7C6C6 | #919090 / #464747 | #919090 / #464747 |
| error | #BF0715 | #FFB4AB | #FFB4AB |

Note the Graphite trick: surfaces stay neutral grey in all 4 palettes (only
primary/accent change), and Graphite's primary is literally black/white — colour
comes from the indigo accent tone, not from tinted surfaces.

### 2.2 Status tones (`AppPalette`/`Tones` in Colors.kt)

Each tone = `base` (icons/bars/strokes) + `subtle` (badge/highlight fill) +
`onSubtle` (text on that fill). Status hues harmonize ≤15° toward the accent hue
(CAM16, Material `Blend.harmonize`); seeds: success 150.63°, warning 58.01°,
danger 24.61°, lab 186.76°. Graphite resolved values:

| Tone | Light base / subtle / onSubtle | Dark base / subtle / onSubtle | Meaning |
|---|---|---|---|
| accent | #4D44E3 / #F2EFFF / #1D00A5 | #C3C0FF / #3A394D / #E2DFFF | live / selected / now |
| success | #006C4B / #BEFFDC / #003825 | #5FDDA8 / #2A4035 / #7DF9C2 | safe attendance, done |
| warning | #A14002 / #FFEDE6 / #571F00 | #FFB694 / #503529 / #FFDBCC | on-the-line, caution |
| danger | #BD0047 / #FFECED / #670023 | #FFB2BC / #4F3438 / #FFD9DD | below 75% / debarred, errors |
| lab | #00696E / #BFFCFF / #003739 | #69D7DD / #273F41 / #87F3F9 | lab/practical vs theory |

`AppColors` neutral roles derive from the M3 scheme: card = surfaceContainerLowest
(light) / Low (dark), border = outlineVariant, muted = surfaceContainerHigh,
barrier = scrim at 0.20 (light) / 0.48 (dark). **Copy; values unchanged for MITAOE.**

### 2.3 Typography (`design/src/mitaoemate/ui/Type.kt`, 58 LOC)

One family, Inter-style dynamic tracking (`letterSpacing = (-0.0223 + 0.185·e^(−0.1745·size))·size`),
centred line-height trim. M3 scale: display 48/36/30, headline 30/26/22,
title 20/18/16, body 16/14/12, label 14/12/11; weights 600 display/headline,
500 title/label, 400 body; emphasized variants 800/700/600. Line heights
1.15–1.5×. `AppType` shortcuts xs 14 / sm 16 / md 18 / lg 20 / xl 22.
Numbers use tabular figures via `TextNums.kt` (`.nums()`).

Font file: upstream `app/res/font/google_sans_flex.ttf` (209,976 B, variable,
weights 400/500/600/700/800 pinned in `ThemeAndroid.kt`). **Licence caution — do
not ship Google Sans Flex** (proprietary Google brand font; MIT repo ≠ MIT font).
Scaffold already removed it. Swap to Inter (OFL — tracking curve is already
Inter's) or Roboto Flex (Apache 2.0) behind the same `rememberFont(fontRes)` seam.
**Adapt: tokens copy, font file swaps.**

### 2.4 Spacing and corners (`design/src/mitaoemate/ui/Theme.kt`, 160 LOC)

- `Space`: xs 4 · sm 8 · md 12 · lg 16 · xl 24 · xxl 32 · page 16 (dp).
  Screens pad lists `Space.sm` (8) horizontally, cards `Space.lg` (16) inside,
  list item gap `Space.md` (12) — denser than stock M3.
- `Corners`/`StyleShapes` (× cornerScale, 0 = square): bar 3 · tight 4 ·
  extraSmall 6 · small 8 · chip 10 · medium 12 · tile 14 · large 16 · inset 18 ·
  largeIncreased 20 · panel 22 · extraLarge 24 · card 26 · extraLargeIncreased 28 ·
  dialog 32 · pill = CircleShape. M3 `Shapes` mapped from the same scale
  (6/8/12/16/20/24/28/36).
- Density scale multiplies card padding etc. via `ResolvedDesign.dp()`.

### 2.5 Tonal elevation (no shadows)

- Card fill: white #FFFFFF on #FBF9F9 background (light); #1B1C1C on #121414 (dark).
  Separation is tone step + optional 1dp×borderScale outlineVariant border.
- `AppPalette.shadow`: scrim at 6% alpha in light, **transparent in dark** —
  "borders carry elevation" (Colors.kt comment).
- Floating nav is the exception: `surfaceContainerHigh` at 0.97 (light) / 0.96
  (dark) alpha, 1dp rim (outlineVariant 0.65/0.55), shadowElevation 10dp×shadowScale,
  tonalElevation 2dp (ExpressivePack.kt nav renderer).
- Hairline Flat surface (BuiltInExtras) goes further: fill lerped 35% toward
  background + always-on hairline border 0.5–2.5dp.


### 2.6 Cross-check vs docs/SCREENS.md (shell+screens workstream)

Primitive names used there match clone code and this audit exactly — no mismatch:

| Name in SCREENS.md | Clone definition | LOC |
|---|---|---|
| `Modifier.heroCookie()` | `design/src/mitaoemate/ui/HeroCookie.kt:22` | file 42 |
| `ThemeBadge(BadgeRole.Hero, …)` | `design/src/mitaoemate/ui/HeroCookie.kt:35` | (same file) |
| `ListGroup` (+ `GroupItem`) | `design/src/mitaoemate/ui/ListGroup.kt:30` / `GroupItem.kt` | 85 / 146 |
| `ConnectedChoice` | `design/src/mitaoemate/ui/ConnectedChoice.kt:34` (`fun <T> ConnectedChoice`) | 187 |
| `EmptyView` | `design/src/mitaoemate/ui/EmptyView.kt:24` | 50 |

Naming clarification (both docs agree once stated precisely): **Graphite is a
palette, not a theme pack** (`Palette.Graphite`, Colors.kt — the default of 4
palettes, §2.1). **8 packs are registered** in `shell/.../Themes.kt` (Expressive,
LiquidGlass, RetroPixel, Holiday, Notebook, Nothing, Cyberpunk, BuiltInExtras),
of which **7 contribute a preset** — BuiltInExtras has no preset (§1.2). So
"8 registered packs / 7 presets / Graphite default palette" is the exact phrasing;
"6 themes" alone undercounts by the Expressive default + BuiltInExtras.

## 3. Design-system component inventory (`design/`, 106 files, 9,415 LOC)

`design/src/mitaoemate/ui/` = 89 files / 8,598 LOC; `system/` = 7 / 2,440;
platform actuals (`src@android`, `src@ios`) + tests make up the rest.
Largest: ExpressivePack 874, ClientNotices 594, ThemeEffects 395, DesignConfig 331,
ThemePack 330, Toast 240, ResolvedDesign 233, SettingsList 232, MailForwarding 232
(drop with Gmail), TimeFormat 190, ConnectedChoice 187, SeedColor 187,
ProblemView 185, Tappable 183, PageScaffold 179, Colors 164, Theme 160, GroupItem 146.

| Group | Components (file) | Decision |
|---|---|---|
| Containers | `Surface` (35), `SectionCard` (62), `ListGroup` (85) + `GroupItem` (146), `Tile` , `StatTile`, `SectionHeader`, `SettingsList` (232) | Copy |
| Badges/chips | `ThemeBadge`/`heroCookie` (HeroCookie 42), `ToneBadge`, `StatusChip`, `KindChip` (theory/lab), `Avatar`/`AvatarMenu`/`AvatarPhoto`, `RegnoPill` → adapt to PRN pill, `Dot`, `Pips` (exam progress dots) | Copy / adapt label |
| Controls | `Button` + `ButtonSize`, `IconButton`, `ConnectedChoice` (187), `SlidingPill`, `DayPicker`, `SemesterPicker`/`SemesterSheet` (139), `PasswordField`, `SyncedTextFieldState` | Copy |
| Chrome | `AppTopBar` (63, Medium/LargeFlexible), `FloatingNavBar` (62dp/5dp constants), `BottomDock`, `ShellNav`, `NavBarSpace`, `PageScaffold` (179: pull-refresh, empty/error/loading states, problem banner) | Copy |
| Feedback | `AppDialog`, `AppSheet`, `TextDialog`, `Toast` (240), `Callout`, `ProblemBanner`/`ProblemView` (185)/`ProblemLook`, `EmptyView` (50: 80dp Hero badge variant 2), `EmptyState`, `Skeleton`/`SkeletonList`, `ClientNotices` (594: update/maintenance banners, Status badge variants 0 Cookie9 / 1 Sunny / 2 Burst), `InviteOnlyView` (144 — drop with invite gate) | Copy, drop InviteOnly |
| Motion/feel | `PressScale`, `Tappable` (183), `RollingText`, `FlashOnChange`, `Haptics` (38), `TabReselect` (scroll-to-top), `SyncedPager` (pager↔ConnectedChoice sync), `OnResume` | Copy (§6) |
| Misc | `Copyable`, `ContactLinks` (38dp cookie/sunny/clover icon badges), `DownloadFolder`, `Guide`, `InsightsHint`, `LiveProblem`, `OtpAutofill` (drop unless ERP OTP), `PdfMenu`, `ProgressBar`, `ProofProgress` (drop with proof), `ServerCalls` (drop), `TimeFormat` (190), `TimelineItem`, `UpdatedLine`/`UpdatedFooter`, `WindowTags` | Copy / drop as noted |

Icons: Lucide throughout (`com.composables.icons.lucide.*`), 18–24dp in controls,
21dp in nav, 40dp in tiles. Packs may override per feature id (`iconOverride`)
and restyle rendering (`ThemedIcon`). **Copy; keep Lucide attribution.**

## 4. Signature components

### 4.1 Cookie attendance badge (62dp) — the signature

`features/attendance/.../CourseCard.kt` (276 LOC) + `Standing.kt`:

- Size **62dp**, % label `titleLargeEmphasized`, weight 800, 19sp (16sp if label
  >3 chars, e.g. "100%"), letterSpacing −0.5sp, tabular numbers, `RollingText`.
- Shape by standing (Expressive): **Safe → Cookie9Sided, Edge (canSkip=0) → Sunny,
  Below/Debarred → Burst, NoClasses → Circle**. Non-Expressive packs get
  `ThemeBadge(BadgeRole.Status, variant 0/1/2/3)` and draw their own silhouette.
- Fill = tone.subtle, ink = tone.onSubtle; Debarred is solid tone.base with
  card-coloured ink. Standing→tone: Safe success, Edge warning, Below/Debarred
  danger, NoClasses neutral (outline/surfaceContainerHigh/onSurfaceVariant).
- Morph animation between polygons (`androidx.graphics.shapes.Morph`, slowSpatial
  spring) when standing changes; Cookie9 rotates by one lobe (40°) when only the
  % label changes. Colour animates with slowEffects.
- Card around it: `SectionCard` shape extraLargeIncreased (28dp×cornerScale),
  press scale 0.98, `flashOnChange` outline glow when counts change, title
  titleMedium SemiBold ≤2 lines, KindChip (Theory/Lab) + course code, then
  `AttendanceLine` progress bar with 75% threshold tick (halo 7dp + ink 3dp line,
  `DefaultProgressTrack` in ExpressivePack), attended/held counts, advice pill
  ("Can skip N" / "Attend N" / solid "Debarred"), debar-reason strip on tone.subtle.
- Same badge language elsewhere: EmptyView 80dp Hero, dialog icon Hero, More
  changes banner 44dp Hero + 24dp count, GroupItem 40dp Icon, widget 54dp cookie
  drawable, login 88dp Cookie9 + 44dp Cookie6 + 40dp Cookie4 cluster, onboarding
  88dp Cookie9. BadgeRole→Expressive shape: Hero Sunny/Cookie7/Cookie9 (variant%3),
  Status Cookie9/Sunny/Burst/Circle, Icon Cookie7/Sunny/Clover4/inset (variant%4),
  Avatar Circle, Watermark Cookie9.
- **Adapt**: MITAOE 75% rule is the same threshold; standing maths re-pointed to
  ERP totals (per-lecture history only if recon shows it). No layout change.

### 4.2 Connected segmented blocks

Two mechanisms, one look — blocks separated by a hairline gap, outer corners large,
inner corners small:

- `connected(i, count, outer, inner, vertical)` (`design/.../Connected.kt`, 10 LOC):
  first/last get `outer` radius on the outer edge, `inner` between neighbours.
  Used in attendance Calculator (must-attend/miss cells), Outlook cells,
  CourseDetail stat cells, ClassHistory rows (vertical), Stepper, ClassCalendar
  prev/next buttons, Insights proportion bar.
- M3 `ListItemDefaults.segmentedShapes(i, count)` + `SegmentedGap`: ListGroup rows,
  More feature tiles (3 columns, clipped to extraLarge), inbox change rows,
  dialog option lists, account/coursepage rows. `ListGroup.kt` uses SegmentedGap
  under Expressive, 6dp otherwise.
- `ConnectedChoice` (187 LOC) is the interactive form: connected ToggleButtons
  (leading/middle/trailing shapes) with a sliding pill drawn behind, measured
  label fitting (icons dropped first, then label-on-selected grows 2.6× weight),
  badge counts, pager-position sync, haptic tick, RadioButton semantics.
  Used for Marks All/Theory/Lab, Grades Semester/History/Planner, Exams group
  picker, attendance filters, Theme Studio pickers.
- **Copy as-is.** New MITAOE screens (fees, notices, PYQs) use the same blocks.

### 4.3 Floating pill nav

- Constants: `FloatingNavBarHeight = 62.dp`, `FloatingNavBarPad = 5.dp`
  (`design/.../FloatingNavBar.kt`). Renderer per pack via `NavBarRenderer.Draw`;
  Expressive = "Floating Pill".
- Bar: width = tabs×94dp clamped 216–388dp, 12dp horizontal screen padding, pill
  shape, surfaceContainerHigh @0.97/0.96, 1dp rim, shadow 10dp, tonal 2dp (§2.5).
- Active pill slides with the pager position (fractional), stretches up to
  +15% (position) / +18% (drag velocity) / +6% (lift), height grows 5.5dp on lift,
  fill primaryContainer@0.72 (light) / onSurface@0.13 (dark), glass rim + sheen
  while moving. Icons 21dp, scale 1→1.07 near active, filled↔outline crossfade,
  labelSmall under icon, 2dp gap.
- Behaviour (`shell/NavBar.kt` 245 LOC): drag-to-scrub between tabs, hide-on-scroll
  (`NavBarScrollState` nested-scroll), reselect = scroll-to-top. Default tabs
  timetable/attendance/more; user can re-pin any non-fullscreen feature
  (`TabsScreen` 617 LOC). Content bottom padding clears the bar
  (`LocalContentPadding`).
- **Copy as-is.** MITAOE default tabs stay timetable/attendance/more.

### 4.4 Hero cards

Pattern: accentTone.subtle fill, extraLarge (24dp) clip, `heroCookie()` watermark
— 220dp BadgeRole.Watermark silhouette at accent@0.10, offset +70dp right /
−80dp top, RTL-mirrored (`HeroCookie.kt`). Instances: Profile hero
(`features/profile/.../ProfileTab.kt:93`), Settings profile header
(`features/settings/.../ProfileHeader.kt:50`), More changes banner, Inbox summary
(`shell/Inbox.kt:252`), timetable FocusCard (today = accent subtle, else
surfaceContainerLow), Grades CGPA card, login/onboarding cookie clusters.
**Copy; adapt text/fields.**

### 4.5 Change inbox

`shell/src/mitaoemate/Inbox.kt` (536 LOC): "Changes — What changed on ERP" →
"…on the ERP". Summary hero (heroCookie) + spotlight card, filters
All/Urgent/New (ConnectedChoice), day-grouped (Today/Yesterday/date) connected
rows (segmentedShapes + SegmentedGap), kind badge shapes (Attendance Cookie9,
Exams Cookie7, …), delta pills (+/− values), new rows tinted accent subtle @0.6,
clear-one/clear-all dialogs, unseen count on More banner + badge. Change kinds
upstream: Attendance, Marks, Timetable, Exams, Grades, Outing, Files, Calendar.
**Adapt**: kinds become Attendance, Marks, Timetable, Exams, Results, Fees,
Notices; Outing/Files dropped.

### 4.6 Widgets (Glance, `widgets/` 7 files, 930 LOC)

4 widgets, each ~100–115 LOC + shared `Widgets.kt`: Timetable (now/next, room
chips), Attendance (worst-first, advice + % badge, danger = error colours),
Exams (countdown, seat chip), Mess (now/next meal). Shared chrome: system widget
background radius, short form (solid primary/error block, 54dp cookie badge when
width ≥170dp) vs tall form (height ≥120dp: 22dp-radius hero block + connected
31/33dp rows with 2dp gaps via `widget_row_*.xml` drawables), dynamic/wallpaper
colours with pure-black override (#141414 surface variant), tap opens the feature
(`Widgets.OPEN_EXTRA`), previews published on Android 15+. Data from cache only —
widgets never hit the network. **Adapt**: timetable/attendance/exams copy;
mess widget → notices/fees or drop. Drawables in `app/res/drawable/widget_*.xml`
(11 files) + `app/res/xml/*_widget.xml` (4) copy with rename.

## 5. Every screen layout

Common scaffold: `PageScaffold` (pull-to-refresh, skeleton, empty `EmptyView`,
problem banner, updated footer) + `AppTopBar` (MediumFlexible, background-coloured,
pack top-bar decoration) + floating pill nav overlay + `LocalContentPadding`
bottom clearance. Lists: LazyColumn, 8dp horizontal padding, 12dp item gap,
`animateItem()`. Per-semester screens start with `SemesterPicker`.

| Screen | Files / LOC | Layout (verified) | Decision |
|---|---|---|---|
| **Timetable = landing** | `features/timetable` 26 / 2,548; Screen 254, AgendaView 265, WeeklyGrid 313, ClassItem 240, FocusCard 152, ClassSheet 151, WeekStrip 146, WeekAhead 138 | Agenda (default) or Weekly grid (top-bar toggle, Crossfade). Agenda: week strip day picker (ConnectedChoice-style sliding pill), day heading + summary, FocusCard for now/next class with countdown, class rows (time, code, room tile, theory/lab kind, attendance pill), gap rows, free-day card, week-ahead strip. Tap class → bottom sheet (details + attendance + open course). Skeleton while loading; empty = CalendarX EmptyView | **Adapt** data (ERP slots; division/batch instead of VIT slot codes). Layout copy |
| **Attendance** | `features/attendance` 19 / 2,399; Screen 176, CourseCard 276, Calculator 341, CourseDetail 261, SkipDaySheet 234, ClassCalendar 214, Guide 203, History 125, Insights/Outlook/Standing/Stepper | Semester picker, filter chips, course cards (§4.1), skip-days entry. Detail: stat connected cells, 75% calculator (stepper + must/miss connected cells), outlook to exam/end, class calendar month view, history connected rows, plan calendar, guide page | **Adapt** (75% same; history/calendar only as deep as ERP data goes) |
| **Marks** | `features/marks` 8 / 619; Screen 147, MarksCard 165, AssessmentRow 121, Score 82, WeightBar 46 | Semester picker, All/Theory/Lab ConnectedChoice + HorizontalPager (only if both kinds exist), expandable course cards: assessment rows, weighted score, weight bar segments | **Adapt**: IA 30 / MSE 20 / ESE 50 segments; needed-in-ESE line |
| **Grades** | `features/grades` 24 / 1,655; Screen 157, PlannerView 235, SemesterView 89, HistoryView 111, CgpaCard, GpaTrend 89, GradeMix/Legend/Badge | Semester picker, Semester/History/Planner ConnectedChoice + pager. Semester: CGPA hero card (count-up), grade cards with tone badges, expandable details. History: filter + per-semester cards + GPA trend. Planner: editable target rows | **Adapt**: SGPA/CGPA + MITAOE grade points; planner target maths |
| **Exams** | `features/exams` 8 / 587; Screen 152, ExamCard 181, ExamTimeline 121, DayHeader 52, GapRow 41 | Semester picker, exam-group ConnectedChoice + pager (opens at current group), "N to go · M written" + Pips progress, day-grouped timeline, expandable paper cards (venue/seat), gap rows between papers | **Adapt**: groups = MSE/ESE/practical; admit-card action |
| **Mess** | `features/docs` MessScreen 262, MessMenuView 386, MessImport 299 | Phase card (now/next meal), day menu list, mess switcher, import-from-file flow, timings sheet. Also a pseudo-tab "Mess or exams" (`shell/MessOrExams.kt` 39) that swaps by time of day | **Drop/repurpose**: no MITAOE mess-menu source known; Docs half becomes notices/PYQ/exam-PDF reader. MessOrExams tab dropped |
| **Profile** | `features/profile` 8 / 584; Screen 83, ProfileTab 136, MentorTab 114, Rows 156, Headline 27 | Profile/Mentor tabs, hero card (§4.4: avatar, name, reg-no pill), connected detail rows with count pills | **Adapt**: PRN/branch/division; mentor tab only if ERP exposes it |
| **More** | `shell/MoreScreen.kt` 247 + Inbox 536, UpdatesScreen 344, WrappedCard 81 | Wrapped card, unseen-changes banner (hero), feature groups as 3-column connected tile grids (54dp cookie/sunny/clover icon badge per group, pin badge if in nav bar, labelLarge), "App" ListGroup (Changes, Refresh all with wavy progress, Settings, Connected apps, About) | **Adapt**: groups = Classes / Exams & results / Campus / Tools with MITAOE features; Wrapped/Connected-apps dropped |
| **Settings** | `features/settings` 17 / 3,048; Screen 372, Appearance 431, ThemeStudio 738, Tabs 617 | Profile header hero, account row, grouped ListGroups (Appearance, Theme Studio, Tabs, sync, notifications, download folder, about), sign-out with confirm dialog, developer options behind 7 taps on More→About | **Copy/adapt rows**; drop OTP/Backup/server rows |
| **Login** | `features/login` 24 / 3,532; LoginScreen 399, OtpSheet 351, InviteGate 308, Forwarding* ~1,100 | Centred column ≤480dp: cookie cluster (88dp Cookie9 + 44/40dp satellites), headline, connected username/password segments (68dp min, card fill), error ProblemBanner, full-width pill Sign-in (loading indicator), demo-account + open-portal text buttons | **Adapt hard**: keep form shape; drop OTP/Gmail/invite (~2,300 LOC) unless recon proves an OTP step; demo account kept |
| **Onboarding** | `shell/Onboarding.kt` 88 | Cookie cluster (88dp Cookie9 + circle + rotated square), "Make it yours" displaySmallEmphasized, semester-ready subhead, toggle ListGroups (insights, class mode, live updates, background sync…), pinned Done pill button | **Adapt** toggles to MITAOE set (drop OTP/backup rows) |
| Calendar | `features/calendar` 10 / 732 | Month cards/grid, event marks + legend, month events list, outlook | Adapt: academic calendar (public web) |
| Course page | `features/coursepage` 14 / 954 | Course list, class header, lecture cards, file chips, section rows/sheets | Defer/repurpose for curriculum+PYQ |
| Docs | `features/docs` 19 / 2,666 (incl. mess) | Doc cards, PDF viewer + zoom, download actions | Adapt: exam PDFs/notices/PYQs |
| Outing / Biometric / ERP / Account / Wrapped / Developer | 1,620 / 323 / 3,305 / 3,318 / 3,749 / 2,282 LOC | Hostel pass flow / fingerprint day view / embedded ERP WebView / backup+connected-apps / year-in-review slides / inspector+flows | Drop / Drop / Drop-or-shrink to "Open ERP" / Drop / Defer v2 / Keep hidden |

Shell chrome around screens: `shell/Shell.kt` 482 (route stack, tab state holder,
overlay entries), `App.kt` 231 (phase gate: login → onboarding → shell),
`Page.kt` 179, `TabBar.kt` 170 (activity title, account button, semester button),
`NavBar.kt` 245, `NavIcons.kt` 252 (filled/outline icon pairs), `UpdatePill` 149 /
`UpdateRequired` 174 (adapt or drop with Play updates), `FetchAll` 51.
**Copy; adapt feature registry (`Features.kt` 57) and strings.**

## 6. Motion and haptics

### 6.1 Motion schemes (`ResolvedDesign.kt` StyleMotion + `Theme.kt` AppMotionScheme)

5 user-selectable schemes; default **Expressive**: spatial springs damping
0.86/0.85/0.88, stiffness 1100/2000/650 (default/fast/slow); effects springs
damping 1.0, stiffness 3200/5500/1800. Fluid: 0.72–0.76 damping, 320–980
stiffness (bouncier). Snappy: 0.95–1.0 damping, 1400–4200 + 50–140ms tweens.
Gentle: 0.84–0.88, 260–820. Reduced: 1ms spatial, 50–100ms effects — also
auto-honoured from system reduced-motion (`isReducedMotion()`), which pauses
atmospheres. `Motion` constants: MEDIUM 140ms, SLOW 220ms, DRAW 600ms,
LINGER 900ms, PULSE 1600ms.

Signature motions: cookie badge polygon morph + lobe rotation (§4.1);
`RollingText` per-digit vertical roll (direction by value change);
`flashOnChange` 2dp outline glow in 140ms, out over 900ms EaseOut;
`PressScale`/`tappable` pressed scale 0.98 (cards) with haptic;
nav pill slide/stretch/sheen (§4.3); ConnectedChoice pill slide synced to pager
fraction; list `animateItem()`; skeleton shimmer; CGPA count-up; slide-to-confirm
spring (0.82/750 in, 0.78/620 out); atmosphere overlays (aurora 14s loop,
starfield, snow, grid — intensity-scaled, pointer-passthrough, resume-gated).
**Copy all.**

### 6.2 Haptics (`design/.../Haptics.kt` 38 LOC + platform actuals)

7 kinds via `View.performHapticFeedback` (system touch-feedback setting applies):
`tick` (selection, ConnectedChoice, top-bar decoration tap), `toggle(on/off)`
(switches), `confirm`, `reject`, `threshold` (slider/stepper crossing),
`longPress`, `open` (screen/sheet open via `OpenHaptic`). Gated by
Settings → Haptics. **Copy as-is.**

## 7. Branding assets to replace (own icon, same system)

| Asset | Clone path | Decision |
|---|---|---|
| Launcher icon ×5 colours + foreground/monochrome | `app/res/mipmap-anydpi/launcher_icon*.xml`, `drawable/ic_launcher_*.xml` | **Replace artwork**, keep 5-variant system + Appearance picker |
| Splash icon + mascot (+ light variants), blink animator | `app/res/drawable/splash_*.xml`, `animator/splash_blink.xml` | Replace artwork |
| Notification icon, shortcuts (attendance/outing/timetable), class tile | `drawable/ic_notification.xml`, `shortcut_*.xml`, `tile_class.xml`, `xml/shortcuts.xml` | Replace; outing shortcut → exams/fees |
| Strings, themes, icon colours | `app/res/values/*.xml` | Adapt (Vitap Mate strings/themes, own colours if chosen) |
| Font | `app/res/font/google_sans_flex.ttf` (209,976 B) | **Do not copy** — licence (§2.3); Inter/Roboto Flex swap |
| ERP intermediate CA | `app/res/raw/erp_intermediate_ca.pem` | Drop; add MasterSoft chain only if recon shows need |
| Widget drawables/XML | `drawable/widget_*.xml` (11), `xml/*_widget.xml` (4) | Copy, rename mess→notices/fees |

## 8. Audit totals

| Area | Files | LOC | Verdict |
|---|---|---|---|
| `design/` | 106 | 9,415 | Copy (font resource swaps) |
| `themes/` (6 packs) | 34 | 14,906 | Copy |
| `shell/` | 22 | 3,650 | Copy, adapt registry/strings |
| `widgets/` | 7 | 930 | Adapt (mess → notices/fees or drop) |
| Feature screens kept/adapted (timetable, attendance, marks, grades, exams, profile, settings, login-core, docs-core, calendar, developer) | ~150 | ~15,400 | Adapt data, copy layout |
| Feature screens dropped/deferred (account, erp, outing, biometric, wrapped, mess-import, login OTP/Gmail/invite) | ~110 | ~13,300 | Drop/defer |

Nothing in the design layer is MITAOE-specific except strings, the reg-no pill,
and feature ids — which is exactly why copy-first preserves the design intact
while the ERP data layer is built underneath it.
