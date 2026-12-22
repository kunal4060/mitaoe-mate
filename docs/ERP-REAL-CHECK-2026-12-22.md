# ERP real check — 22 Dec 2026

One read-only login against the real MITAOE MasterSoft ERP. Nothing was
changed, submitted, or paid. No credentials and no personal details are
recorded here — only the academic structure below, which is what the
parsers must match. Fees stay read-only display, permanently: no
payment in the app or MCP, payment pages never navigated.

## Findings

### 1. Dashboard + timetable

- Attendance overall **89.23%**, assignments **0**, notices **2**.
- Today's Time Table and Class Time Table widgets showed **headers
  only, zero rows**.
- There is **no separate Time Table menu**. The dashboard widgets are
  the only timetable source, and an empty grid is a legitimate state:
  `pagespec::TIMETABLE` is `EmptyPolicy::LegitimatelyEmpty` (an empty
  parse still never overwrites a non-empty cache).

### 2. Attendance (Sem III)

- Summary: total **130**, present **116**, absent **14**, OD **0**,
  **89.23%**.
- 7 subjects, codes digits + `T`/`L` type suffix:
  `2301286T`, `2301287T`, `2310212T`, `2310214L`, `2310218L`,
  `2310218T`, `2310261L`.
- The ERP prints **`ENVORONMENTAL SCIENCE`** — that spelling is
  verbatim and must never be "corrected" in parser, cache, or UI.
- The `T`/`L` suffix is part of the identity: `2310218T` and
  `2310218L` are different courses. Joins key on the full code
  (code + type), never on the digits alone.

### 3. Internal Marks (DEC 2026)

- **9 subjects**, obtained marks only (observed range **20–24**).
- **No maximum is printed** on the page. Max stays absent
  (`max: None` on components, no percent computed) — never invented.
- The list includes theory subjects attendance does not:
  `2310211T`, `2310213T`, `2310217T`, `2310261T` (note `2310261T`
  here vs `2310261L` in attendance — again, join on full code).
- Parser shape: `InternalMarksCourse.obtained` carries the tab's
  printed figure (`None` = not posted, distinct from a posted 0);
  component rows remain the detail popup's grain.

### 4. Fees (read-only)

- Amount columns are **Applied / Paid / Excess / Outstanding
  Amount**. There is **no Total/Paid/Balance summary**, and no
  Concession/Refund/Total-Due column.
- Every row showed **Outstanding 0**.
- `FeeRow` / `ErpFeeRow` now carry exactly
  `applied_paise / paid_paise / excess_paise / outstanding_paise`.
  Overpayment prints in Excess, so a negative Outstanding is drift,
  not a credit figure. The record-level outstanding is a derived sum
  of the printed column, labelled as such; the ERP prints no summary.
- No payment field, gateway, or pay action exists anywhere in the
  types, parser, bridge records, or MCP shape.

### 5. Navigation

- Attendance, Internal Marks, and Fees were reached via
  **Student Complete Detail search + tabs**.
- **Academic > Attendance Management is only the OD Apply form** — it
  carries no attendance data and must not be routed as an attendance
  source. `pagespec` nav notes say so on the attendance, fees,
  internal-marks, timetable, and OD specs.

## Code changes from this check

- `erp-proto`: `FeeRow` columns replaced (above); fees parser rejects
  negative amounts in all four columns; `InternalMarksCourse.obtained`
  added (serde-default, old caches still decode); timetable spec
  `LegitimatelyEmpty`; fees + internal-marks schema version bumped
  (+1) so pre-check caches refetch; fixtures/tests updated, including
  real-shape tests for the 7 attendance codes/summary/spelling, the
  theory/lab code twins with obtained-only marks, the headers-only
  timetable, and the populated-counters/empty-widgets dashboard.
- `mmate-core` bridge: `fees_record` maps the new columns;
  `ErpInternalMarksCourse.obtained` added, percent stays `None` while
  no maximum is printed; empty `ErpTimetable.slots` documented as
  legitimate.
- `mmate-domain`: `ErpFeeRow`/`ErpFees` match (single derived
  `outstanding_paise`, no total-due field).
- Demo data + MCP mock shape updated to the same columns; fees remain
  read-only with no payment surface.
