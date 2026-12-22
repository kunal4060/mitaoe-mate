#!/bin/sh
# Builds corpus/parsers from the parser tests' fixtures: each file prefixed with the byte
# that picks its parser in fuzz_targets/parsers.rs (PARSERS).
set -eu
# Work relative to this script, wherever it is invoked from: the paths
# below (and the `rm` of stale seeds) must never land in the caller's cwd.
cd "$(dirname "$0")"
fixtures=../tests/fixtures
out=corpus/parsers
mkdir -p "$out"
# Drop stale seeds: a renamed/renumbered selector must not keep feeding
# its old parser from a leftover file.
rm -f "$out"/seed-*
seed() { # seed <selector> <name> <file>...
  sel=$1 name=$2
  shift 2
  { printf "\\$(printf '%03o' "$sel")"; cat "$@"; } > "$out/seed-$name"
}
seed 0 semesters "$fixtures/semesters.html"
seed 1 attendance "$fixtures/attendance.html"
seed 2 full_attendance "$fixtures/full_attendance.html"
seed 3 timetable "$fixtures/timetable.html"
seed 4 marks "$fixtures/marks.html"
seed 5 exam_schedule "$fixtures/exam_schedule.html"
seed 6 grade_view "$fixtures/grade_view.html"
seed 7 calendar_months "$fixtures/calendar_months.html"
seed 8 calendar_month "$fixtures/calendar_month.html"
seed 9 grade_details "$fixtures/grade_details.html"
seed 10 grade_history "$fixtures/grade_history.html"
seed 11 profile "$fixtures/profile.html"
{ printf '\014'; cat "$fixtures/mentor_details.html"; printf '\000'; cat "$fixtures/mentor_messages.html"; } > "$out/seed-mentor"
# 13..=20 and 24..=27 have no fixture of their own; seed them from the
# closest page so their tags/tables/inputs are in the starting corpus.
seed 13 general_outing "$fixtures/profile.html"
seed 14 weekend_outing "$fixtures/profile.html"
seed 15 course_courses "$fixtures/semesters.html"
seed 16 course_classes "$fixtures/timetable.html"
seed 17 course_detail "$fixtures/timetable.html"
seed 18 apply_response "$fixtures/profile.html"
seed 19 cancel_response "$fixtures/profile.html"
seed 20 login_page "$fixtures/semesters.html"
seed 24 vacation_outing "$fixtures/profile.html"
printf '\031Quiz 10\000Quiz 2\000CAT-1' > "$out/seed-marks-order"
{ printf '\032'; cat "$fixtures/calendar_month.html"; printf '\00001-OCT-2026'; } > "$out/seed-calendar-date"
printf '\033\377\377\377\377\377\377\377\177\000\000\000\000\000\000\000\200Home' > "$out/seed-outing-rules"
printf '\025{"internalDate":"1","snippet":"123456","payload":{"headers":[{"name":"From","value":"ERP <noreply.sdc@mitaoe.ac.in>"}],"body":{"data":"PGI-MTIzNDU2PC9iPg"}}}' > "$out/seed-gmail"
{ printf '\026data:image/jpeg;base64,'; base64 < ../tests/captchas/1.jpg | tr -d '\n'; } > "$out/seed-captcha-url"
for jpg in ../tests/captchas/*.jpg; do
  seed 23 "captcha-$(basename "$jpg" .jpg)" "$jpg"
done
echo "seeded $(ls "$out" | grep -c "^seed-") inputs in $out"
