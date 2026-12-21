#!/usr/bin/env bash
# Runs the checks for the parts of the repo the working copy changes (`mise run check-changed`).
# Files come from `jj diff --name-only`, else `git diff --name-status HEAD` plus untracked files.
# -n prints the checks without running them. Every check runs; the exit is non-zero if any failed.
# Fails closed (exit 2) when the changed-file list cannot be determined:
# an exported tree with no .git/.jj must not report "no checks" as success.
set -uo pipefail
cd "$(dirname "$0")/.." || { echo "check-changed: cannot cd to repo root" >&2; exit 2; }

dry=false
case "${1:-}" in
  "") ;;
  -n | --dry-run) dry=true ;;
  *) echo "usage: $0 [-n]" >&2; exit 2 ;;
esac
[ $# -le 1 ] || { echo "usage: $0 [-n]" >&2; exit 2; }

tmp=$(mktemp) || { echo "check-changed: mktemp failed" >&2; exit 2; }
tmp2=""
trap 'rm -f "$tmp" "$tmp2"' EXIT
tmp2=$(mktemp) || { echo "check-changed: mktemp failed" >&2; exit 2; }
files=()
# True when a changed path no longer exists (deleted, or the old side of a
# rename): a doc linking to it breaks without the doc itself changing, so
# every doc's links get checked, not just changed docs'.
deleted_any=false
if [ -d .jj ] && command -v jj >/dev/null; then
  jj --no-pager diff --name-only >"$tmp" ||
    { echo "check-changed: jj diff failed; changed files unknown" >&2; exit 2; }
  while IFS= read -r f || [ -n "$f" ]; do
    [ -n "$f" ] && files+=("$f")
  done <"$tmp"
elif git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  # -z: paths with spaces/non-ASCII are otherwise C-quoted and never match
  # the case patterns below. --name-status (not --name-only) so a rename
  # reports its old path too: --name-only shows only the destination, and
  # whatever linked to the old path breaks unseen. A repo with no HEAD yet
  # (first commit pending) diffs against the index instead of failing.
  if git rev-parse --verify -q HEAD >/dev/null; then
    git diff -z --name-status HEAD >"$tmp" ||
      { echo "check-changed: git diff failed; changed files unknown" >&2; exit 2; }
  else
    { git diff -z --name-status --cached && git diff -z --name-status; } >"$tmp" ||
      { echo "check-changed: git diff failed; changed files unknown" >&2; exit 2; }
  fi
  # -z name-status records: STATUS\0path\0, rename/copy STATUS\0old\0new\0.
  while IFS= read -r -d '' status; do
    case "$status" in
      R* | C*)
        IFS= read -r -d '' old || break
        IFS= read -r -d '' new || break
        files+=("$old" "$new")
        ;;
      *)
        IFS= read -r -d '' f || break
        files+=("$f")
        ;;
    esac
  done <"$tmp"
  git ls-files -z --others --exclude-standard >"$tmp2" ||
    { echo "check-changed: git ls-files failed; changed files unknown" >&2; exit 2; }
  while IFS= read -r -d '' f; do
    files+=("$f")
  done <"$tmp2"
else
  echo "check-changed: not a git/jj working copy; changed files unknown" >&2
  exit 2
fi

for f in ${files[@]+"${files[@]}"}; do
  [ -e "$f" ] || [ -L "$f" ] || deleted_any=true
done

crates=() standalone=() whole=false deny=false kotlin=false
docs=() yamls=() shell_scripts=() py_scripts=() fuzz_dirs=()
gen_selftest=false smoke_annotate=false regen=false
# Workspace members are read from rust/Cargo.toml, never hardcoded here:
# a hardcoded list desynced once already (erp-proto/public-proto/mmate-mcp
# became members but were still checked as standalone crates, so their
# Cargo.toml changes skipped cargo deny and erp-proto changes skipped the
# vmate-core feature-isolation check that depends on it).
# TOML allows members=[...], leading space, and single-quoted strings;
# a single-quoted member the grep missed was silently checked as a
# standalone crate (the deny/isolation desync above), not an error.
# Only the [workspace] table's members count (a [package.metadata]
# members key, or a comment's "]" ending the array early / quoted word
# joining it, desynced the list the same silent way), so track the
# section and strip comments first; member names contain no '#'.
members=$(awk '
  { line = $0; sub(/#.*/, "", line) }
  f { print line; if (line ~ /\]/) exit; next }
  line ~ /^[[:space:]]*\[[[:space:]]*workspace[[:space:]]*\][[:space:]]*$/ { in_ws = 1; seen = 1; next }
  line ~ /^[[:space:]]*\[/ { in_ws = 0; seen = 1; next }
  (in_ws && line ~ /^[[:space:]]*members[[:space:]]*=[[:space:]]*\[/) ||
  (!seen && line ~ /^[[:space:]]*workspace[[:space:]]*\.[[:space:]]*members[[:space:]]*=[[:space:]]*\[/) {
    f = 1; print line; if (line ~ /\]/) exit
  }' rust/Cargo.toml 2>/dev/null |
  grep -Eo "\"[^\"]*\"|'[^']*'" | tr -d "\"'" | tr '\n' ' ')
if [ -z "${members// /}" ]; then
  echo "check-changed: no workspace members parsed from rust/Cargo.toml" >&2
  exit 2
fi
is_member() { [[ " $members " == *" $1 "* ]]; }
add_crate() {
  local c=$1
  [[ " ${crates[*]-} " == *" $c "* ]] || crates+=("$c")
}
# Crates with their own [workspace] (not members of rust/Cargo.toml; none
# today): `cargo -p` in rust/ cannot see them, so they are checked in
# their own directory. Members always go through add_crate, even the ones
# Rust Check also runs isolated jobs for (erp-proto/public-proto/mmate-mcp):
# here one workspace run covers them, with deny/isolation triggers intact.
add_standalone() {
  local c=$1
  [[ " ${standalone[*]-} " == *" $c "* ]] || standalone+=("$c")
}
add_fuzz() {
  local c=$1
  [[ " ${fuzz_dirs[*]-} " == *" $c "* ]] || fuzz_dirs+=("$c")
}
for f in ${files[@]+"${files[@]}"}; do
  # Any changed YAML gets parsed (module.yaml, detekt.yml, workflows, ...),
  # on top of whatever else its path triggers below. Same for Markdown
  # link-checking and shell/Python syntax: a README under vectors/ or
  # rust/apple/ matched those cases before *.md and skipped the link
  # check, and a .sh/.py outside scripts/ (.github/scripts/, a fuzz
  # seed.sh) got no syntax check at all.
  case "$f" in *.yml | *.yaml) yamls+=("$f") ;; esac
  case "$f" in *.md) docs+=("$f") ;; esac
  case "$f" in *.sh) shell_scripts+=("$f") ;; esac
  case "$f" in *.py) py_scripts+=("$f") ;; esac
  case "$f" in
    rust/vmate-shared/vectors/*)
      add_crate vmate-shared
      add_crate vtop-proto
      add_crate vmate-domain
      ;;
    # Before rust/*/* below, which would swallow it (apple/ has no Cargo.toml).
    rust/apple/*) kotlin=true ;;
    # Docs: relative links/images must resolve (check_docs, pre-added
    # above). Before the rust crate case so a crate README does not
    # trigger a crate rebuild.
    *.md) ;;
    # Workflows: YAML/structure via check_yaml, plus what the workflow runs.
    # An unknown workflow gets both sides rather than zero checks.
    .github/workflows/android-build.yml | .github/workflows/android-build.yaml | .github/workflows/ios-build.yml | .github/workflows/ios-build.yaml) kotlin=true ;;
    .github/workflows/rust-check.yml | .github/workflows/rust-check.yaml | .github/workflows/maintenance.yml | .github/workflows/maintenance.yaml)
      whole=true deny=true
      ;;
    .github/workflows/*.yml | .github/workflows/*.yaml) whole=true kotlin=true deny=true ;;
    # A composite action is workflow code by another name: both sides.
    .github/actions/*) whole=true kotlin=true deny=true ;;
    # Dependabot/issue templates/etc: the YAML/Markdown checks above are
    # the whole check; they cannot break a build.
    .github/*) ;;
    scripts/ci-annotate.sh) smoke_annotate=true ;;
    # mise.toml defines the Rust tasks too, and this script decides every
    # check: either changing means run both sides, not Kotlin only. Both
    # also wire up gen-kmp-ffi.py, so its self-test runs too.
    mise.toml) whole=true kotlin=true gen_selftest=true ;;
    # smoke_annotate too: the smoke test lives in this file, so editing
    # it (or check_docs/check_yaml beside it) must at least run it; it
    # previously ran only when ci-annotate.sh itself changed.
    scripts/check-changed.sh)
      whole=true kotlin=true gen_selftest=true smoke_annotate=true
      ;;
    # The generator's own unit tests, plus regenerated bindings compiled
    # by the Kotlin side: a generator change checked only against stale
    # generated Kotlin proves nothing.
    scripts/gen-kmp-ffi.py)
      gen_selftest=true kotlin=true regen=true
      ;;
    # The discovery guard itself: compile-only checking let a broken (or
    # deleted) guard pass, and every later Kotlin run would trust it.
    # kotlin=true makes the Kotlin block below actually run it.
    scripts/check-kotlin-tests.py) kotlin=true ;;
    scripts/build-rust-ios.sh) kotlin=true ;;
    # Syntax was pre-added above; these keep scripts/ files out of the
    # unknown-path fail-safe below.
    scripts/*.sh | scripts/*.py) ;;
    # The Kotlin wrapper itself: a version bump here changes every build.
    kotlin | kotlin.bat) kotlin=true ;;
    rust/Cargo.toml | rust/Cargo.lock) whole=true deny=true kotlin=true regen=true ;;
    rust/deny.toml) whole=true deny=true ;;
    rust/.cargo/* | rust/clippy.toml | rust/rust-toolchain.toml) whole=true ;;
    # BoltFFI config shapes the generated Kotlin bindings and the Android pack.
    rust/boltffi.toml | rust/boltffi.dev.toml) kotlin=true regen=true ;;
    # Fuzz crates are excluded from the workspace (own [workspace], nightly
    # cargo-fuzz), so `cargo -p <parent>` never even formats them. Format
    # them here; compiling them stays `mise run fuzz` (libfuzzer/clang).
    rust/*/fuzz/*)
      crate=${f#rust/}
      crate=${crate%%/*}
      add_fuzz "rust/$crate/fuzz"
      is_member "$crate" && add_crate "$crate"
      ;;
    # The FFI surface: signature/type changes here invalidate the generated
    # Kotlin bindings, so regenerate and compile Kotlin, not Rust only.
    rust/vmate-ffi/* | rust/vmate-domain/* | rust/vtop-analytics/*)
      crate=${f#rust/}
      crate=${crate%%/*}
      add_crate "$crate"
      kotlin=true regen=true
      [ "$f" = "rust/$crate/Cargo.toml" ] && deny=true
      ;;
    rust/*/*)
      crate=${f#rust/}
      crate=${crate%%/*}
      # Workspace members' package names are their directory names.
      if is_member "$crate"; then
        add_crate "$crate"
        [ "$f" = "rust/$crate/Cargo.toml" ] && deny=true
      elif [ -f "rust/$crate/Cargo.toml" ]; then
        add_standalone "$crate"
        [ "$f" = "rust/$crate/Cargo.toml" ] && deny=true
      else
        # Neither member nor standalone crate (a new rust/ subdir, or a
        # standalone crate deleted whole incl. its Cargo.toml): fail
        # safe like an unknown path, not "no checks" as success.
        whole=true kotlin=true deny=true
      fi
      ;;
    # After rust/*/* above: case * crosses /, so rust/*.toml would otherwise
    # swallow rust/<crate>/Cargo.toml. Top-level rust files have no second /.
    rust/*.toml | rust/Dockerfile.*) whole=true ;;
    core/* | design/* | themes/* | widgets/* | features/* | app/* | shell/* | project.yaml | *.module-template.yaml | detekt.yml) kotlin=true ;;
    # A Kotlin/Swift source or module manifest outside the known module
    # dirs (a new module) is still Kotlin-side work, not zero checks.
    *.kt | *.kts | *.swift | */module.yaml | */module.yml) kotlin=true ;;
    # Known-inert only outside the build dirs above (docs/root images,
    # licence, VCS metadata, bytecode): this case used to sit before the
    # rust/Kotlin cases, so a changed captcha test-fixture .jpg or app
    # icon matched it first and got zero checks. Inside a crate/module
    # dir those files now match their own case above. A deleted image
    # still gets every doc link-checked via deleted_any below.
    .gitignore | */.gitignore | .gitattributes | .dockerignore | */.dockerignore | \
    LICENSE | LICENSE.* | *.png | *.jpg | *.jpeg | *.gif | *.svg | *.ico | \
    *.webp | *.pyc) ;;
    # Anything else unrecognised (a Makefile, gradle.properties, a new
    # top-level config/tool dir) fails safe like an unknown workflow:
    # both sides, rather than "no checks" reported as success.
    *) whole=true kotlin=true deny=true ;;
  esac
done
if $deleted_any; then
  # Every doc, not just changed ones: the deleted/renamed-away path may be
  # a link or image target in an untouched doc.
  while IFS= read -r -d '' f; do
    docs+=("$f")
  done < <(find . -name '*.md' -not -path './rust/target/*' \
    -not -path './build/*' -not -path './.git/*' -not -path './.jj/*' \
    -print0)
fi

failed=()
# run <dir> <command...>: runs it in <dir> and notes a failure.
run() {
  local dir=$1
  shift
  echo "==> ($dir) $*"
  $dry && return
  (cd "$dir" && "$@") || failed+=("($dir) $*")
}

# Relative Markdown/HTML links/images in the changed docs must resolve to
# a real path inside the repo (anchors and external URLs are not checked).
# Code spans/blocks are stripped first so example links in them do not
# false-positive.
check_docs() {
  python3 - "$@" <<'PY'
import html, os, re, sys
from urllib.parse import unquote
root = os.path.realpath(os.getcwd())
bad = 0

def exact_case(rel):
    # A case-insensitive filesystem (macOS) happily opens README.MD for
    # README.md; GitHub/Linux do not. Compare each component exactly.
    cur = root
    for part in rel.split(os.sep):
        if part in ("", "."):
            continue
        try:
            if part not in os.listdir(cur):
                return False
        except OSError:
            return False
        cur = os.path.join(cur, part)
    return True

for path in dict.fromkeys(os.path.normpath(p) for p in sys.argv[1:]):
    if not os.path.isfile(path):
        continue  # deleted doc: nothing to check
    text = open(path, encoding="utf-8", errors="replace").read()
    # Fenced code blocks, line by line: a regex strip ends a ```` fence
    # at the first inner ``` and leaves the rest of the example checked,
    # and an unclosed fence (code to EOF in CommonMark) was not stripped
    # at all. A closing fence needs the same char, at least the opening
    # length, and no info string.
    # Indented code blocks (4 spaces/tab after a blank line): example
    # links in them are not links. Indented list continuations follow a
    # non-blank line and stay checked.
    kept, prev_blank, in_indented = [], True, False
    fence = None  # (char, length) of the open fenced code block
    for line in text.splitlines():
        fm = re.match(r" {0,3}(?:>\s?)?(`{3,}|~{3,})(.*)$", line)
        if fence is not None:
            if fm and fm.group(1)[0] == fence[0] \
                    and len(fm.group(1)) >= fence[1] \
                    and not fm.group(2).strip():
                fence = None
                kept.append("")
                prev_blank = True
            continue
        if fm and not (fm.group(1)[0] == "`" and "`" in fm.group(2)):
            fence = (fm.group(1)[0], len(fm.group(1)))
            in_indented = False
            kept.append("")
            prev_blank = True
            continue
        indented = line.startswith(("    ", "\t")) and line.strip()
        if indented and (prev_blank or in_indented):
            in_indented, prev_blank = True, False
            continue
        in_indented = False
        prev_blank = not line.strip()
        kept.append(line)
    text = "\n".join(kept)
    text = re.sub(r"``[^`]*``|`[^`\n]*`", "", text, flags=re.S)
    targets = []
    # Inline links: scan with balanced parens so file(1).md is one target,
    # not "file(1". Whitespace at depth 1 starts the optional title,
    # except inside an angle-bracket destination (<my file.md>), where
    # spaces are part of the path. Link/alt text may nest one bracket
    # level ([see [inner]](url) was missed entirely); the link pattern
    # refuses a nested [..](..) so it cannot swallow a badge's inner
    # image, whose outer target the third pattern catches.
    for m in list(re.finditer(r"!\[(?:[^\[\]]|\[[^\]]*\])*\]\(", text)) + \
            list(re.finditer(r"\[(?:[^\[\]]|\[(?![^\]]*\]\()[^\]]*\])*\]\(", text)) + \
            list(re.finditer(r"\[!\[[^\]]*\]\([^)]*\)\]\(", text)):
        i, depth, buf, angle = m.end(), 1, [], False
        while i < len(text) and depth:
            c = text[i]
            if c == "\\" and i + 1 < len(text):
                buf.append(text[i + 1]); i += 2; continue
            if angle:
                buf.append(c); i += 1
                if c == ">":
                    angle = False
                continue
            if c == "<" and not buf:
                angle = True
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
                if not depth:
                    break
            elif c.isspace() and depth == 1:
                break
            buf.append(c); i += 1
        targets.append("".join(buf))
    # Reference definitions: the angle form may contain spaces, like the
    # inline form (<my file.md> captured as "<my" false-reported broken).
    targets += re.findall(r"(?m)^\s*\[(?!\^)[^\]]+\]:\s*(<[^>\n]*>|\S+)", text)
    # Raw HTML is common in READMEs (the logo <img> is one). The
    # lookbehind keeps data-href/data-src (not links) out; srcset
    # candidates are targets too (a broken srcset image passed before).
    for attr, *groups in re.findall(
            r"<(?:a|img|link|script|source|video|audio)\b[^>]*?"
            r"(?<![-\w])(href|src|srcset)\s*=\s*(?:\"([^\"]*)\"|'([^']*)'|([^\s>]+))",
            text, flags=re.I):
        # href="" leaves every group empty: default instead of
        # StopIteration crashing the whole doc check.
        value = next((g for g in groups if g), "")
        if attr.lower() != "srcset":
            targets.append(value)
            continue
        # srcset: comma-separated "url descriptor" candidates; a url
        # runs to whitespace (commas inside it, e.g. a data: URI, are
        # part of it) unless it ends with the separating comma.
        i = 0
        while i < len(value):
            while i < len(value) and value[i] in " \t\n,":
                i += 1
            start = i
            while i < len(value) and not value[i].isspace():
                i += 1
            token = value[start:i]
            url = token.rstrip(",")
            if url:
                targets.append(url)
            if not token.endswith(","):
                while i < len(value) and value[i] != ",":
                    i += 1
    # The patterns above overlap (an image also matches as a link, a
    # badge three ways): report each distinct target once per doc.
    targets = list(dict.fromkeys(targets))
    for raw in targets:
        t = raw.strip()
        # No split() here: the inline scan already stopped at the title,
        # so any space left is part of the path (escaped or angle form).
        t = t[1:t.index(">")] if t.startswith("<") and ">" in t else t
        # Entities are decoded by the renderer (&amp; -> &), in Markdown
        # destinations and raw HTML attributes alike.
        t = html.unescape(t)
        if not t or t.startswith(("#", "//")) or re.match(r"[a-zA-Z][a-zA-Z0-9+.-]*:", t):
            continue
        t = unquote(t.split("#")[0].split("?")[0])
        if not t:
            continue
        if "\x00" in t:
            # a%00b: realpath raises ValueError on a NUL, crashing the
            # whole check (later docs/targets unchecked) with a traceback
            # instead of reporting this one broken link.
            print(f"{path}: broken relative link: {raw.strip()}", file=sys.stderr)
            bad = 1
            continue
        dest = os.path.join(root, t.lstrip("/")) if t.startswith("/") \
            else os.path.join(os.path.dirname(os.path.abspath(path)), t)
        dest = os.path.normpath(dest)
        # A target escaping the repo (../../etc/passwd, a symlink out)
        # exists locally but is broken on GitHub: it must not pass.
        real = os.path.realpath(dest)
        inside = real == root or real.startswith(root + os.sep)
        rel = os.path.relpath(dest, root)
        if not inside or rel.startswith(".." + os.sep) or rel == ".." \
                or not os.path.exists(dest) or not exact_case(rel):
            print(f"{path}: broken relative link: {raw.strip()}", file=sys.stderr)
            bad = 1
sys.exit(bad)
PY
}

# Parse changed YAML, rejecting duplicate mapping keys (PyYAML otherwise
# silently keeps the last, which in a workflow drops a whole job/step key).
# Workflow files must also have a trigger and a non-empty jobs mapping.
check_yaml() {
  if python3 -c 'import yaml' 2>/dev/null; then
    python3 - "$@" <<'PY'
import os, sys
import yaml

class Loader(yaml.SafeLoader):
    pass

def no_dupes(loader, node, deep=False):
    seen = set()
    for key_node, _ in node.value:
        # Merge keys (<<: *anchor) are not explicit keys: constructing one
        # here raises "could not determine a constructor", and an explicit
        # key overriding a merged one is legal YAML, not a duplicate.
        if key_node.tag == "tag:yaml.org,2002:merge":
            continue
        key = loader.construct_object(key_node, deep=deep)
        # Identity includes the type: YAML 1 and true are distinct keys
        # even though Python hashes them equal (1 == True).
        try:
            ident = (type(key).__name__, key)
            hash(ident)
        except TypeError:
            continue  # unhashable complex key: not a workflow shape
        if ident in seen:
            raise ValueError(f"duplicate key: {key!r}")
        seen.add(ident)
    return yaml.SafeLoader.construct_mapping(loader, node, deep=deep)

Loader.add_constructor(yaml.resolver.BaseResolver.DEFAULT_MAPPING_TAG, no_dupes)
bad = 0
for path in dict.fromkeys(sys.argv[1:]):
    if not os.path.isfile(path):
        continue
    try:
        doc = yaml.load(open(path, encoding="utf-8"), Loader=Loader)
    except Exception as e:
        print(f"{path}: {e}", file=sys.stderr)
        bad = 1
        continue
    if path.startswith(".github/workflows/"):
        # YAML 1.1 parses the `on:` key as boolean True. The trigger must
        # be non-empty (on: / on: [] / on: [""] trigger nothing) and
        # every job either normal (non-empty runs-on + steps) or a
        # reusable-workflow call (non-empty uses, no runs-on/steps);
        # mere key presence let `runs-on:` (null) and `steps: []` pass.
        def text(v):
            return isinstance(v, str) and bool(v.strip())
        def runs_on_ok(v):
            return text(v) or (isinstance(v, list) and bool(v)
                               and all(text(x) for x in v)) \
                or (isinstance(v, dict) and bool(v))
        def job_ok(job):
            if not isinstance(job, dict):
                return False
            if "uses" in job:
                return text(job["uses"]) and "runs-on" not in job \
                    and "steps" not in job
            steps = job.get("steps")
            return runs_on_ok(job.get("runs-on")) \
                and isinstance(steps, list) and bool(steps) \
                and all(isinstance(s, dict) for s in steps)
        trigger = doc.get("on", doc.get(True)) if isinstance(doc, dict) else None
        jobs = doc.get("jobs") if isinstance(doc, dict) else None
        trigger_ok = text(trigger) \
            or (isinstance(trigger, list) and bool(trigger)
                and all(text(t) for t in trigger)) \
            or (isinstance(trigger, dict) and bool(trigger)
                and all(text(k) for k in trigger))
        jobs_ok = isinstance(jobs, dict) and bool(jobs) and all(
            job_ok(job) for job in jobs.values())
        if not trigger_ok or not jobs_ok:
            print(f"{path}: workflow needs a non-empty trigger and jobs "
                  "each with runs-on+steps or uses", file=sys.stderr)
            bad = 1
sys.exit(bad)
PY
  elif command -v ruby >/dev/null; then
    # Parse-only fallback (no duplicate-key/structure check): say so, so
    # a green run is not mistaken for the full check. Install PyYAML for it.
    echo "check_yaml: PyYAML missing; ruby fallback parses only (no duplicate-key/workflow-structure check)" >&2
    ruby -ryaml -e 'ARGV.each { |f| YAML.load_file(f) if File.file?(f) }' -- "$@"
  else
    echo "check_yaml: need python3+PyYAML or ruby to parse YAML" >&2
    return 2
  fi
}

# ci-annotate.sh is CI-load-bearing and has no other local test: exit code
# passthrough, annotation escaping, workflow-command neutralisation, and
# no duplicated head+tail for a short log.
check_ci_annotate() {
  local out code
  out=$(GITHUB_ACTIONS=true bash scripts/ci-annotate.sh smoke-ok bash -c 'echo hello' 2>&1)
  code=$?
  if [ "$code" -ne 0 ] || ! printf '%s\n' "$out" | grep -qx 'hello'; then
    echo "ci-annotate smoke: success case broke (exit $code): $out" >&2
    return 1
  fi
  # Success must still resume workflow commands (a missing resume
  # suppresses every later command in the step) and must not annotate.
  case "$out" in
    *'::stop-commands::'*) ;;
    *) echo "ci-annotate smoke: success output not wrapped: $out" >&2; return 1 ;;
  esac
  printf '%s\n' "$out" | grep -Eq '^::[0-9a-f]{32}::$' ||
    { echo "ci-annotate smoke: success never resumed commands: $out" >&2; return 1; }
  case "$out" in
    *'::error'*) echo "ci-annotate smoke: success annotated as error: $out" >&2; return 1 ;;
  esac
  # Locally there is no runner: no stop/resume wrapping, failure still
  # annotates and passes its exit code through.
  out=$(GITHUB_ACTIONS=false bash scripts/ci-annotate.sh smoke-local \
    bash -c 'echo oops; exit 5' 2>&1)
  code=$?
  if [ "$code" -ne 5 ]; then
    echo "ci-annotate smoke: local exit 5 became $code" >&2
    return 1
  fi
  case "$out" in
    *'::stop-commands::'*) echo "ci-annotate smoke: local output wrapped: $out" >&2; return 1 ;;
    *'::error title=smoke-local (exit 5)::oops%0A'*) ;;
    *) echo "ci-annotate smoke: local annotation missing: $out" >&2; return 1 ;;
  esac
  # A label that could break the annotation title is refused before
  # the command runs, not after.
  out=$(bash scripts/ci-annotate.sh 'bad:label' bash -c 'echo SHOULD-NOT-RUN' 2>&1)
  code=$?
  if [ "$code" -ne 2 ]; then
    echo "ci-annotate smoke: bad label exit 2 became $code" >&2
    return 1
  fi
  case "$out" in
    *SHOULD-NOT-RUN*) echo "ci-annotate smoke: bad label still ran command" >&2; return 1 ;;
  esac
  out=$(GITHUB_ACTIONS=true bash scripts/ci-annotate.sh smoke-fail \
    bash -c 'printf "100%% sure\n::error title=x::injected\n"; exit 3' 2>&1)
  code=$?
  if [ "$code" -ne 3 ]; then
    echo "ci-annotate smoke: exit 3 became $code" >&2
    return 1
  fi
  case "$out" in
    *'::stop-commands::'*) ;;
    *) echo "ci-annotate smoke: output not wrapped in stop-commands" >&2; return 1 ;;
  esac
  printf '%s\n' "$out" | grep -Eq '^::[A-Za-z0-9-]+::$' ||
    { echo "ci-annotate smoke: commands never resumed" >&2; return 1; }
  case "$out" in
    *'::error title=smoke-fail (exit 3)::100%25 sure%0A'*) ;;
    *) echo "ci-annotate smoke: annotation escaping broke: $out" >&2; return 1 ;;
  esac
  case "$out" in
    *'[truncated]'*) echo "ci-annotate smoke: short log duplicated head+tail" >&2; return 1 ;;
  esac
  # Output with no trailing newline must not glue the resume token onto
  # its last line (the runner would never resume commands, and the
  # failure annotation would be suppressed with them).
  out=$(GITHUB_ACTIONS=true bash scripts/ci-annotate.sh smoke-partial \
    bash -c 'printf partial; exit 3' 2>&1)
  code=$?
  if [ "$code" -ne 3 ]; then
    echo "ci-annotate smoke: partial-line exit 3 became $code" >&2
    return 1
  fi
  printf '%s\n' "$out" | grep -Eq '^::[0-9a-f]{32}::$' ||
    { echo "ci-annotate smoke: resume token not on its own line: $out" >&2; return 1; }
  case "$out" in
    *'::error title=smoke-partial (exit 3)::partial%0A'*) ;;
    *) echo "ci-annotate smoke: partial-line annotation missing: $out" >&2; return 1 ;;
  esac
  # Output ending in a NUL byte: command substitution drops NULs, so a
  # last-byte test built on $(tail -c 1) mistook it for a newline and
  # glued the resume token onto the output line. tr makes the NUL
  # visible to grep (a bash variable cannot hold it).
  out=$(GITHUB_ACTIONS=true bash scripts/ci-annotate.sh smoke-nul \
    bash -c 'printf "x\0"; exit 1' 2>&1 | tr '\0' '@')
  code=$?
  if [ "$code" -ne 1 ]; then
    echo "ci-annotate smoke: NUL-line exit 1 became $code" >&2
    return 1
  fi
  printf '%s\n' "$out" | grep -Eq '^::[0-9a-f]{32}::$' ||
    { echo "ci-annotate smoke: NUL glued the resume token: $out" >&2; return 1; }
  # No output at all still annotates; CR is escaped, never raw.
  out=$(GITHUB_ACTIONS=true bash scripts/ci-annotate.sh smoke-empty \
    bash -c 'exit 7' 2>&1)
  code=$?
  if [ "$code" -ne 7 ]; then
    echo "ci-annotate smoke: empty-log exit 7 became $code" >&2
    return 1
  fi
  case "$out" in
    *'::error title=smoke-empty (exit 7)::(no output)'*) ;;
    *) echo "ci-annotate smoke: empty-log annotation missing: $out" >&2; return 1 ;;
  esac
  out=$(GITHUB_ACTIONS=true bash scripts/ci-annotate.sh smoke-cr \
    bash -c 'printf "a\r::error::x\n"; exit 1' 2>&1)
  code=$?
  if [ "$code" -ne 1 ]; then
    echo "ci-annotate smoke: CR exit 1 became $code" >&2
    return 1
  fi
  case "$out" in
    *'a%0D::error::x%0A'*) ;;
    *) echo "ci-annotate smoke: CR not escaped: $out" >&2; return 1 ;;
  esac
  # Long log: head 80 + marker + tail 160 (line 100 dropped, 300 kept),
  # and no annotation line over the chunk cap plus its title prefix.
  out=$(GITHUB_ACTIONS=true bash scripts/ci-annotate.sh smoke-long \
    bash -c 'seq 1 300; exit 1' 2>&1)
  code=$?
  if [ "$code" -ne 1 ]; then
    echo "ci-annotate smoke: long-log exit 1 became $code" >&2
    return 1
  fi
  case "$out" in
    *'[truncated]'*'%0A300%0A'*) ;;
    *) echo "ci-annotate smoke: long log not head+tail truncated" >&2; return 1 ;;
  esac
  case "$out" in
    *'%0A100%0A'*) echo "ci-annotate smoke: dropped middle line annotated" >&2; return 1 ;;
  esac
  if printf '%s\n' "$out" | awk '/^::error/ && length($0) > 3600 { bad = 1 } END { exit bad }'; then
    :
  else
    echo "ci-annotate smoke: annotation chunk over cap" >&2
    return 1
  fi
}

# Cheap checks first: fast feedback before cargo/Kotlin.
for f in ${shell_scripts[@]+"${shell_scripts[@]}"}; do
  # -- : a changed script named like an option (-x.sh) is a file, not
  # a bash flag; without it a valid script false-failed the syntax check.
  [ -f "$f" ] && run . bash -n -- "$f"
done
for f in ${py_scripts[@]+"${py_scripts[@]}"}; do
  # compile() only: py_compile would leave __pycache__ in the tree, and
  # running generate_logo.py would rewrite the logo assets.
  [ -f "$f" ] && run . python3 -c \
    'import sys; compile(open(sys.argv[1], encoding="utf-8").read(), sys.argv[1], "exec")' "$f"
done
$gen_selftest && run . python3 scripts/gen-kmp-ffi.py --self-test
$smoke_annotate && run . check_ci_annotate
[ ${#docs[@]} -gt 0 ] && run . check_docs "${docs[@]}"
[ ${#yamls[@]} -gt 0 ] && run . check_yaml "${yamls[@]}"
for d in ${fuzz_dirs[@]+"${fuzz_dirs[@]}"}; do
  # Run inside the fuzz crate, not from the repo root with
  # --manifest-path: rustup resolves rust/rust-toolchain.toml from the
  # working directory, so the root form formats with the default
  # toolchain's rustfmt instead of the pinned nightly's.
  [ -f "$d/Cargo.toml" ] && run "$d" cargo fmt --check
done

if $whole; then
  pkgs=(--workspace)
else
  pkgs=()
  for c in ${crates[@]+"${crates[@]}"}; do pkgs+=(-p "$c"); done
fi
# True when the whole workspace is dirty or any listed crate is in crates[].
touches_any() {
  $whole && return 0
  local target c
  for target in "$@"; do
    for c in ${crates[@]+"${crates[@]}"}; do
      [ "$c" = "$target" ] && return 0
    done
  done
  return 1
}

if [ ${#pkgs[@]} -gt 0 ]; then
  fmt=(cargo fmt --check)
  $whole || fmt+=("${pkgs[@]}")
  run rust "${fmt[@]}"
  touches_any vtop-proto vtop-analytics vmate-domain &&
    run rust cargo check --locked -p vmate-domain -p vtop-analytics
  touches_any vtop-proto vtop-analytics vtop-client vtop-proof vmate-shared convex-client vmate-domain vmate-core erp-proto vitian-proto &&
    run rust cargo check --locked -p vmate-core --no-default-features
  touches_any vtop-proto vmate-shared vtop-client &&
    run rust cargo check --locked -p vtop-client --no-default-features
  touches_any vtop-proto vtop-proof &&
    run rust cargo check --locked -p vtop-proof --no-default-features
  touches_any vmate-server &&
    run rust cargo check --locked -p vmate-server --no-default-features
  touches_any vtop-proto vtop-analytics vtop-client vtop-proof vmate-shared convex-client vmate-domain vmate-core vmate-ffi erp-proto vitian-proto &&
    run rust cargo check --locked -p vmate-ffi --no-default-features
  run rust cargo clippy --locked "${pkgs[@]}" --all-targets -- -D warnings
  run rust cargo test --locked "${pkgs[@]}"
  # The off-by-default remote-server feature (~20k gated lines) is invisible
  # to the default-feature clippy/test above; check it whenever a crate it
  # spans changes, as Rust Check's remote-server job does.
  if touches_any convex-client vitian-proto vmate-domain vmate-core vmate-ffi; then
    run rust cargo clippy --locked -p vmate-core -p vmate-domain -p vmate-ffi --all-targets --features vmate-ffi/remote-server -- -D warnings
    run rust cargo test --locked -p vmate-core -p vmate-domain -p vmate-ffi --features vmate-ffi/remote-server
  fi
  if $deny || touches_any vmate-core vmate-domain vtop-analytics vtop-proto erp-proto public-proto mmate-mcp vitian-proto; then
    run rust cargo test --locked -p vmate-domain --test arch_tests
  fi
fi
for c in ${standalone[@]+"${standalone[@]}"}; do
  run "rust/$c" cargo fmt --check
  run "rust/$c" cargo clippy --locked --all-targets -- -D warnings
  run "rust/$c" cargo test --locked
done
$deny && run rust cargo deny check
if $kotlin; then
  # Regenerate when the FFI surface/generator/config changed (stale
  # bindings would compile green against the old signature), or when
  # the generated file is missing entirely.
  if $regen || [ ! -f core/src/mitaoemate/core/VmateFfiCommon.kt ]; then
    run . mise run bindings
  fi
  # Discovery guard first: a layout break makes ./kotlin test run fewer
  # tests and still exit 0, so prove every test file is discoverable.
  run . python3 scripts/check-kotlin-tests.py
  run . ./kotlin test
  run . mise run detekt
fi
if [ ${#pkgs[@]} -eq 0 ] && [ ${#standalone[@]} -eq 0 ] && ! $deny && ! $kotlin &&
  [ ${#docs[@]} -eq 0 ] && [ ${#yamls[@]} -eq 0 ] && [ ${#shell_scripts[@]} -eq 0 ] &&
  [ ${#py_scripts[@]} -eq 0 ] && [ ${#fuzz_dirs[@]} -eq 0 ] &&
  ! $gen_selftest && ! $smoke_annotate; then
  echo "no checks for the changed files"
fi
if [ ${#failed[@]} -gt 0 ]; then
  printf 'failed: %s\n' "${failed[@]}" >&2
  exit 1
fi
