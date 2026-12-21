#!/usr/bin/env bash
# Run a command, streaming output; on failure re-emit head+tail as GitHub
# annotations so the exact error is readable via the check-runs API
# (job logs are not readable from the dev VM: no cargo/Android SDK there,
# and the API wrapper truncates non-JSON log bodies).
# Usage: ci-annotate.sh <label> <command...>
set -u
if [ $# -lt 2 ]; then
  echo "usage: $0 <label> <command...>" >&2
  exit 2
fi
label="$1"; shift
if ! [[ $label =~ ^[A-Za-z0-9_-]+$ ]]; then
  echo "bad label: $label" >&2
  exit 2
fi
log="$(mktemp)"
trap 'rm -f "$log" "$log.sel"' EXIT

emit_annotations() {
  local code="$1"
  if [ ! -s "$log" ]; then
    echo "::error title=${label} (exit ${code})::(no output)"
    return
  fi
  # Head 80 + tail 160 lines, each line capped at 500 chars, chunks <=3.5KB.
  { head -n 80 "$log"; echo "...[truncated]..."; tail -n 160 "$log"; } \
    | cut -c1-500 > "$log.sel"
  local chunk="" line
  while IFS= read -r line || [ -n "$line" ]; do
    if [ $(( ${#chunk} + ${#line} + 4 )) -gt 3500 ] && [ -n "$chunk" ]; then
      echo "::error title=${label} (exit ${code})::${chunk}"
      chunk=""
    fi
    line="${line//%/%25}"
    line="${line//$'\r'/%0D}"
    chunk="${chunk}${line}%0A"
  done < "$log.sel"
  [ -n "$chunk" ] && echo "::error title=${label} (exit ${code})::${chunk}"
}

# On timeout/TERM, emit what we have before dying.
trap 'emit_annotations 124; exit 124' TERM

set -o pipefail
"$@" </dev/null 2>&1 | tee "$log"
code=${PIPESTATUS[0]}
trap - TERM
[ "$code" -ne 0 ] && emit_annotations "$code"
exit "$code"
