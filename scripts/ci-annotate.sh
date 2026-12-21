#!/usr/bin/env bash
# Run a command, streaming output; on failure re-emit head+tail as GitHub
# annotations so the exact error is readable via the check-runs API
# (job logs are not readable from the dev VM: no cargo/Android SDK there,
# and the API wrapper truncates non-JSON log bodies).
# Usage: ci-annotate.sh <label> <command...>
set -uo pipefail
if [ $# -lt 2 ]; then
  echo "usage: $0 <label> <command...>" >&2
  exit 2
fi
label="$1"; shift
# Capped: the label rides in every annotation title, so an unbounded one
# could push the annotation itself past the runner's size limit.
if ! [[ $label =~ ^[A-Za-z0-9_-]{1,64}$ ]]; then
  echo "bad label: $label" >&2
  exit 2
fi
log="$(mktemp)" || { echo "ci-annotate: mktemp failed" >&2; exit 2; }
log_sel=""
trap 'rm -f "$log" "$log_sel"' EXIT
# mktemp, not "$log.sel" created by redirection: the selected log can
# carry whatever the command printed (secrets included), and a
# redirection-created file gets umask permissions (644) where mktemp
# gives 600 like $log itself.
log_sel="$(mktemp)" || { echo "ci-annotate: mktemp failed" >&2; exit 2; }

# In GitHub Actions, command output is untrusted (PR/dependency code can
# print ::error::/::add-mask:: lines the runner would obey). Wrap the
# streamed output in stop-commands with an unguessable token and resume
# before emitting our own annotations. Locally there is no runner
# interpreting the stream, so leave the output untouched.
token=""
if [ "${GITHUB_ACTIONS:-}" = "true" ]; then
  token="$(od -An -N16 -tx1 /dev/urandom 2>/dev/null | tr -d ' \n')"
  # Fail closed, never fall back to a guessable token ($$/$RANDOM): the
  # wrapped output is untrusted and must not be able to forge the resume
  # line and re-enable workflow commands mid-stream.
  if ! [[ $token =~ ^[0-9a-f]{32}$ ]]; then
    echo "ci-annotate: cannot mint a stop-commands token; not running command" >&2
    exit 2
  fi
  echo "::stop-commands::$token"
fi
resume_commands() {
  if [ -n "$token" ]; then
    # The runner only recognises the resume token at the start of a line.
    # Command output that ends without a newline would glue the token onto
    # its last line, leaving commands stopped (and our annotations
    # suppressed) for the rest of the step. Compare the last byte as hex:
    # $(tail -c 1) drops a trailing NUL (bash variables cannot hold one),
    # which read as "ends with newline" and glued the token anyway.
    if [ -s "$log" ] &&
      [ "$(tail -c 1 "$log" 2>/dev/null | od -An -tx1 | tr -d ' \n')" != "0a" ]; then
      printf '\n'
    fi
    echo "::$token::"
    token=""
  fi
}

emit_annotations() {
  local code="$1"
  resume_commands
  if [ ! -s "$log" ]; then
    echo "::error title=${label} (exit ${code})::(no output)"
    return
  fi
  # Head 80 + tail 160 lines, each line capped at 500 chars, chunks
  # <=3.5KB (bytes, after escaping). A log that fits in 240 lines is
  # emitted once: head+tail would duplicate it behind a fake
  # "[truncated]" marker. ANSI/control bytes are stripped from the
  # annotation copy (the streamed log keeps them).
  local lines esc sel_status
  lines=$(awk 'END { print NR }' "$log")
  esc=$(printf '\033')
  # iconv -c drops invalid UTF-8 (binary output, or a multi-byte character
  # split by the 500-char cut under a non-UTF-8 locale) that would make
  # the runner reject the annotation outright.
  if [ "$lines" -le 240 ]; then
    cat "$log"
  else
    head -n 80 "$log"
    echo "...[truncated]..."
    tail -n 160 "$log"
  fi | sed -e "s/${esc}\[[0-9;]*[A-Za-z]//g" \
    | tr -d '\000-\010\013\014\016-\037\177' \
    | cut -c1-500 \
    | if command -v iconv >/dev/null; then
        iconv -c -f UTF-8 -t UTF-8 2>/dev/null
      else
        cat
      fi > "$log_sel"
  sel_status=$?
  if [ "$sel_status" -ne 0 ]; then
    echo "::error title=${label} (exit ${code})::(annotation selection failed, exit ${sel_status})"
    return
  fi
  local chunk="" line chunk_bytes=0 line_bytes
  while IFS= read -r line || [ -n "$line" ]; do
    # Escape before measuring: % -> %25 triples those bytes, and
    # ${#line} counts characters, not bytes, under a UTF-8 locale.
    line="${line//%/%25}"
    line="${line//$'\r'/%0D}"
    line_bytes=$(( $(printf '%s' "$line" | wc -c) + 3 )) # + %0A
    if [ $((chunk_bytes + line_bytes)) -gt 3500 ] && [ -n "$chunk" ]; then
      echo "::error title=${label} (exit ${code})::${chunk}"
      chunk="" chunk_bytes=0
    fi
    chunk="${chunk}${line}%0A"
    chunk_bytes=$((chunk_bytes + line_bytes))
  done < "$log_sel"
  if [ -n "$chunk" ]; then
    echo "::error title=${label} (exit ${code})::${chunk}"
  else
    # Non-empty log, but nothing printable survived stripping (control
    # bytes only): still annotate, or the failure is invisible via the API.
    echo "::error title=${label} (exit ${code})::(no printable output)"
  fi
}

# On TERM/INT/HUP (job timeout/cancel), emit what we have before dying.
# Bash defers the trap until the pipeline ends; the runner signals the
# whole process group, so the command dies and the pipeline ends too.
on_signal() {
  trap - TERM INT HUP
  emit_annotations "$1"
  exit "$1"
}
trap 'on_signal 124' TERM
trap 'on_signal 130' INT
trap 'on_signal 129' HUP

"$@" </dev/null 2>&1 | tee "$log"
status=("${PIPESTATUS[@]}")
code=${status[0]}
trap - TERM INT HUP
# A tee failure (disk full, broken pipe) means the log is incomplete and
# the command may have died on SIGPIPE: never report that as success.
if [ "${status[1]:-0}" -ne 0 ]; then
  # Hex last-byte test, as in resume_commands (NUL-safe).
  if [ -s "$log" ] &&
    [ "$(tail -c 1 "$log" 2>/dev/null | od -An -tx1 | tr -d ' \n')" != "0a" ]; then
    printf '\n' >>"$log"
  fi
  echo "ci-annotate: tee failed (exit ${status[1]}); log may be incomplete" >>"$log"
  [ "$code" -eq 0 ] && code=${status[1]}
fi
if [ "$code" -ne 0 ]; then
  emit_annotations "$code"
else
  resume_commands
fi
exit "$code"
