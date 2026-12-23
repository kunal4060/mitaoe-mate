# MITAOE Mate — Design/UI/UX Review (3-loop critic pass, 21 Dec 2026)

> **Snapshot review — several findings have since been fixed** (payment
> surface removed, Hindi/Marathi string table
> in `app/res/values{,-hi,-mr}` + design `Strings.kt`, 3 widgets declared).
> Current state of record: docs/COORDINATION.md "Current state"; where this
> review's counts/copy disagree with it, this review is history.
>
> **Current truth (23 Dec 2026):** real ERP login is enabled
> (`REAL_ERP_LOGIN_ENABLED = true`) with **manual captcha only**;
> auto-captcha is uncalibrated/off; real-ERP wiring is in progress on the
> `wiring-real-erp` branch (fetch / sweep / term discovery / owner stamp
> wired locally, push pending); demo stays separate and labelled;
> **payment never, fees read-only**. Demo-only / hard-disabled wording
> below is the dated audit state, not current truth.

Kunal asked: are we forgetting anything about design/UI/UX? Three loops:
Loop 1 completeness audit vs Vitap Mate design, Loop 2 self-attack
(MITAOE realities + accessibility/edge cases), Loop 3 this prioritised fix
list. Docs only — build team owns code. Severity: **P0** blocks users or
misleads about credentials/money · **P1** shipped-default failure ·
**P2** selectable-option/edge failure · **P3** polish.

## Headline

Design copy is complete and faithful: Graphite palette, 62dp cookie badge,
connected blocks, floating pill nav, 8 packs / 7 presets, 5 motion schemes,
7 haptic kinds, spacing/radius tokens, 5 tone triples, 4 widgets, icon
system, empty/error/loading/offline states, change inbox, Theme Studio —
all verified in code (design 108 kt/9,385 LOC, themes 28 kt/14,825,
shell 21/3,610, features 261/33,667, widgets 6/915; zero TODO/FIXME;
rename clean). Docs (SCREENS/PLAN §4d/ERP-DATA-LAYER/LIFECYCLE) already
encode most MITAOE realities correctly.

What is forgotten is **adaptation and guardrails**, not design elements:
copied ERP surfaces still ship, MITAOE screens exist only as specs,
customisation has no accessibility floors, and localisation is absent.

## Loop 1 — completeness verdict

Present: everything above. Flags: font is system-default (`app/res/font/`
empty, `appFontRes = 0`) — layout-safe but unbranded, weights may collapse
on OEM fonts, "App Sans" label now misleading, Inter/Roboto Flex swap not
done. No-ripple is not universal (54 raw `.clickable(` sites get stock
ripple). Mess widget + outing shortcut still registered. Inbox kinds still
ERP's (Grades/Outing/Files; no Notices/Fees/OD). Registry still upstream;
10 new ERP screens spec-only. Theme Studio preview mock shows room/slot
data MITAOE ERP doesn't print.

## Loop 2 — self-attack findings (what Loop 1 missed)

MITAOE UX: no `fees`/`notices`/`od` modules in code; "Debarred" copy ships
though detention wording is unverified; timetable renders blank "Room "
(FocusCard/ClassSheet/WeeklyGrid/PDF) and has no join-miss title fallback;
marks UI is VIT weightage model, ERP gives obtained/max; admit card and
notices attachment flow undesigned in code; OD apply missing (outing module
still present); semester rollover designed excellently in LIFECYCLE, absent
in code; login still OTP/Gmail/invite stack (~2,300 LOC), zero captcha UI,
first-sync UX undesigned; consent UI describes the dead server story.

Accessibility: curated palettes pass WCAG (muted 9.32/10.02, badge ink
~11.6), uncurated combinations fail. Custom seed white-on-primary down to
1.64:1. Liquid Glass card over dark content: muted 1.73:1. Touch targets
systematically 44dp, density-fitting shrinks to ~38.5 physical dp on
360dp phones. Cookie badge % clips at fontScale 1.5–2.0; nav label
ellipsises. TalkBack: 207/279 icons null description, IconButton double
announcement, SlideToConfirm gesture-only, sliders inaccessible in 3/7
renderers, widgets zero descriptions, zero a11y tests. No localisation:
~4,454 hardcoded English literals, 9 strings in strings.xml, no hi/mr,
Devanagari never tested (negative letter-spacing risk). Liquid Glass
records whole screen per draw — no low-end gate. Widgets show cache with
no age label. System remove-animations does not switch motion scheme.
No adaptive layout ≥600dp; WeeklyGrid needs 680dp.

## Loop 3 — prioritised fixes

### P0 — before any MITAOE student sees the app

1. **Strip server-consent/handover + OTP/Gmail/invite code.**
   `CookieConsentDialog.kt`, `SessionHandover.kt`, `features/login/`
   OTP/Forwarding/Gmail/InviteGate (~2,300 LOC), onboarding OTP/Backup
   toggles. It currently lies about credential handling (server story)
   vs README "no server stores credentials".
2. **Neutralise payment remnants in code** (Kunal: no payment, fees
   read-only). `rust/erp-proto/src/types.rs:476-484` gateway field +
   hand-off sentence; `pagespec.rs:432` HOSTEL_FEES routed via
   "Online Payment Hostel"; `pagespec.rs:73-74` menu labels must never
   resolve to hrefs — enforce in code, not docs. Decide WebView
   manual-navigation blocking (open question for Kunal).
3. **Login "Open ERP" opens MITAOE.** `features/login/.../LoginScreen.kt:395`
   `ERP_URL = https://erp.mitaoe.ac.in`; also `features/erp/`
   ErpScripts/ErpLoading/PushService/HandoverSheet ERP copy.
4. **Login-screen disclaimer + sealing explanation + captcha UX.**
   Unofficial disclaimer and on-device credential explanation at password
   entry (today only in About, `UpdatesScreen.kt:97`); human-solved
   captcha entry; first-sync progress UX (what syncs first, how long).

### P1 — shipped-default failures

5. **Remove "Debarred" copy + VIT guide facts** (`Standing.kt:22`,
   `CourseCard.kt:115`, `AttendanceGuide.kt:61,86`) until detention/
   condonation wording is rulebook-sourced; add detention-risk state
   distinct from Below-75%; verify OD-counts-as-present before calculator
   advice ships.
6. **Timetable blank-room surfaces** — FocusCard.kt:96-97,147;
   ClassSheet.kt:76,88; WeeklyGrid.kt:286-297; TimetablePdf.kt ROOM/
   FACULTY columns; add join-miss fallback (show CCode as title).
7. **Marks rework**: weightage model (AssessmentRow/WeightBar/MarksCard)
   → obtained/max component rows; absent ≠ 0 (Score.kt already right).
8. **Build spec-ready screens**: fees read-only, notices + attachment
   download flow end-to-end, admit card, OD records (apply v1.1 with
   two-step confirm; decide if v1 WebView apply is acceptable), placement,
   holidays, mentor, grievance, feedback. Remove mess widget, outing
   shortcut/tab, Wrapped/Connected-apps from More; inbox kinds →
   Attendance/Marks/Timetable/Exams/Results/Fees/Notices/OD.
9. **Contrast floors**: custom seed (SeedColor.kt — pick onPrimary by
   luminance, clamp lightness per hue); minimum Liquid Glass tint when
   text sits on it; BuiltInExtras amber 2.03:1 / rose 3.39:1 swatches.
10. **48dp minimums in primitives** (Button Md/Sm, IconAction all 7
    renderers, ChoiceChip) and stop density-fitting below 1.0 or
    compensate targets by fit factor. `minimumInteractiveComponentSize()`
    used in only 2 places today.
11. **Font decision**: ship Inter (OFL) or Roboto Flex (Apache 2.0)
    behind `rememberFont` seam; fix "App Sans" label; remove dead
    Google Sans Flex loader/comment. Test Devanagari: disable negative
    letter-spacing for complex scripts, check matra clipping in chips.
12. **Widget age label + stale banner**: widgets show cache with zero
    age references; in-app age is a list footer (UpdatedFooter ×29).
    Add "Updated …" on widgets and persistent stale/offline banner;
    inline age on decision surfaces (skip advice, seat, countdown).
13. **System reduced-motion → StyleMotion.Reduced**, live-observed;
    gate skeleton/ClassItem infinite transitions. Today only atmospheres
    honour it.
14. **Cookie badge + nav label at fontScale ≥1.3**: scale badge or fit
    % text; nav label shrink/wrap/icon-only-selected. Test 1.3/1.5/2.0.
15. **Low-end gate for Liquid Glass**: low-RAM/API/battery-saver →
    existing static-overlay path (<API 31). No device-tier check exists.
16. **Localisation decision now**: extract ~4,454 literals to a string
    table (English first) before more accumulate; Hindi/Marathi later.
    Layout has no slack (maxLines=1 ×238) — budget 20–40% expansion.

### P2 — edge/option failures

17. TalkBack mechanics: IconButton double label; SlideToConfirm semantic
    action; slider progressBarRangeInfo in Cyberpunk/LiquidGlass/
    RetroPixel; consistent ChoiceChip role across packs; expanded state
    on Marks/Grades/Course cards; widget content descriptions; a11y tests
    (zero today).
18. Boundary contrast: outlineVariant 1.36–1.59:1 in every pack;
    borderScale can go to 0. Alpha-muted text floor (ProblemView 3.98:1,
    OtpField 3.16:1). Primary-as-text <4.5:1 in Liquid/Cyber light.
19. Adaptive layout ≥600dp (max content width ~600dp centred first);
    landscape height audit; WeeklyGrid 680dp minimum; RTL manifest flag.
20. Dark-mode seams: packs detect dark by surface luminance (mix-and-match
    can misclassify); Nothing dark pure black default (halation); no
    high-contrast option / system contrast ignored; atmosphere overlays
    reduce effective contrast.
21. Semester rollover UI per LIFECYCLE §1.2 (confirm sheet, archive,
    manual picker) before first real semester boundary; PDF retention
    decision at rollover.
22. Doc drift fixes: login width 420 not 480; inbox filters
    All/Urgent/per-kind; widget drawables 9 not 11; AtmosphereHost
    reduced-motion claim; exams widget "venue" copy; README receipts/
    venues overpromise.

### P3 — polish

23. Disabled-control alpha 0.42–0.45 discoverability; small type floor
    (nav 10.5sp, labelSmall 11sp); skeleton loading announcement;
    `tappable()` default label/role; list item keys (~13/19) +
    animateItem cost on low-end.

## Numbers

Design copied: ~59,600 LOC verified (design+themes+shell+features+
widgets). P0 items: 4. P1: 12. P2: 6 groups. P3: 1 group. Hardcoded
strings ~4,454; touch-target primitives below 48dp: 4 kinds across
7 renderers; contrast failures measured down to 1.49:1 (glass muted,
dark over white) and 1.64:1 (custom seed); a11y tests: 0.
