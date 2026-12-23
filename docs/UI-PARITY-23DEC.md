# MITAOE Mate — Vitap Mate UI parity pass (23 Dec 2026)

Kunal's 08:00 IST demo screenshots (attendance/timetable) vs Vitap Mate
reference in DESIGN-AUDIT.md. 12 agents: 7 fix scopes, 5 read-only audits
(nav, tokens, screenshot pixels, bypassed components, build prep).
Design/components copied per Kunal's order; MITAOE branding/data kept,
demo labelled, payment never, fees read-only. Login files untouched
(parallel login fix owns them; single combined push after it lands).

## Screenshot evidence (920×2048, density 2.238 px/dp assumed, ±1dp)

Already exact: bottom nav 62.1dp × 281dp (target 62 × 282), pill inset
~5.8dp (target 5), card inner pad 16dp, card gap 12.5dp (target 12).
Mismatches found: no 62dp cookie badge (% was plain text), course cards
177–203dp tall with 172×63dp Absent/OD tiles, timetable plain text rows
at 56.7dp pitch with ~20dp left margin, Today card margin 20.6dp / inset
11.6dp vs 16/16 elsewhere, avatar 31.7dp.

## Fixes with measurements

- Attendance course card: 62dp ThemeBadge (BadgeRole.Status) cookie,
  ERP % RollingText 19sp W800 (16sp at 4–6 chars, 13sp at 7), title
  titleMedium SemiBold, KindChip + code, 8dp progress line (no 75 tick —
  MITAOE threshold unconfirmed, no invented verdict; accent Cookie9 when
  printed, neutral Circle when not), counts inline
  `18/24 present · Absent 4 · OD –`. Card ≈185→120dp (1-line title),
  ≈210→145dp (2-line). Planner verdict = StatusChip pill when present.
- Overall summary: percent 22→19sp W800, stat cells pad 12×10→8×8dp,
  value 20→19sp, label labelMedium→bodySmall; card 135.8→127.5dp.
  AbsentOdColumns 63.2→30.4dp inline cells (kept API/semantics).
- Timetable: list pad 12→8dp sides, gap 8→12dp; Today = hero
  (accent subtle, extraLarge 24dp, heroCookie 220dp watermark, 20dp pad,
  StatusChip, inset tile 20dp radius 14×12 pad); day heading SectionTitle
  with class count; class rows connected cards (52dp tabular time column,
  outer 22/inner 6dp corners, SegmentedGap, pad 16×12, titleMedium
  SemiBold, code bodySmall muted, Now/Next chips, done rows muted).
  No room/kind invented (ERP prints neither). Rich legacy AgendaView/
  ClassItem/FocusCard (22 files, 3,022 lines) remain unreachable — adapter
  would fabricate ClassSlot kind/room; restyle-in-file chosen instead.
- Demo banner: 21/22 copies + shell Inbox label unified to design Callout
  measurements — radius 12→16dp, padding 12×8→12dp, icon 18dp top+1 tint
  tone.base, text weight(1f) in all. Wrapped overlay badge unchanged
  (share-image badge, not a banner). Texts/testTags byte-identical.
- Marks: card radius 16→28dp, title SemiBold, chevron 16→20dp,
  assessment title 16/500→16/600. Grades: hero 16→24dp, cards 16→28dp,
  figures emphasized 700, titles SemiBold, missing 12dp gap added.
  Exams: banner inset aligned to ListGroup edge (16dp), animateItem added.
  ConnectedChoice/Pips not added — records carry no kind/group data.
- More/Profile: hero radius segmented/16→extraLarge 24dp (2 fixes);
  More tiles (3-col, 54dp badge), Settings header already matched.
- 13 newer screens (dashboard/fees/notices/admitcard/assignments/od/
  placement/mentor/studentdetail/courseregistered/examregistration/
  feedback/grievance): already on design system (0 raw Material);
  hardcoded dp→Space tokens, demo-label insets aligned to 16dp edge,
  leading ThemeBadge icons added to icon-less rows (dashboard 10 rows,
  fees/admitcard/placement/courseregistered/examregistration/feedback/
  grievance/od), hero meta bodyMedium→bodySmall muted, notices hero
  badge 44→54dp unified. testTag sets identical, fees read-only.
- Bottom nav: only deviation was rim alpha 1.0 → outlineVariant
  0.65 light / 0.55 dark (ExpressivePack). Height 62, pad 5, width
  tabs×94 clamp 216–388, icons 21dp, shadow 10/tonal 2 already exact.
  Root header (small TopAppBar, 18sp date, 32dp avatar) kept — Vitap
  TabBar precedent; do not switch to MediumFlexible blind.
- Tokens: Space/corners/type/Graphite palette/tones byte-exact vs audit.
  Deliberate deltas kept: 48dp touch targets, focus rings, contrast
  alphas, Devanagari tracking.

## Verification

- detekt 1.23.8 (CI-pinned jar, sha256 verified) full tree: exit 0,
  zero findings.
- Local Kotlin compile not proven: Maven SSL failures in sandbox
  (attendance/timetable/marks builds failed at dependency resolution).
  CI App Build is the compile proof — pending the combined push.
- Visual parity NOT claimed from screenshots of the new UI yet: Kunal
  retest on the new APK is the proof. Measurements above are code/pixel
  evidence only.
