#!/usr/bin/env bash
# Run a command; on failure, re-emit the tail of its output as GitHub
# annotations so the exact error is readable via the check-runs API
# (job logs are not readable from the dev VM: no cargo/Android SDK there,
# and the API wrapper truncates non-JSON log bodies).
# Usage: ci-annotate.sh <label> <command...>
set -u
label="$1"; shift
log="$(mktemp)"
"$@" >"$log" 2>&1
code=$?
cat "$log"
if [ "$code" -ne 0 ]; then
  # Last 240 lines, in chunks of 40 lines per annotation (message cap).
  tail -n 240 "$log" > "$log.tail"
  split -l 40 "$log.tail" "$log.part."
  for part in "$log".part.*; do
    [ -f "$part" ] || continue
    msg="$(sed -e 's/%/%25/g' -e 's/\r/%0D/g' "$part" | awk '{printf "%s%%0A", $0}')"
    echo "::error title=${label} (exit ${code})::${msg}"
  done
fi
exit "$code"
