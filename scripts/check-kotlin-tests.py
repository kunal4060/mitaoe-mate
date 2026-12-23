#!/usr/bin/env python3
"""Kotlin test discovery guard: fail when tests could silently stop running.

`./kotlin test` (Amper) discovers tests by layout alone: a module listed in
project.yaml, sources under src/src@android/src@ios, tests under
test/test@android/test@ios (the only platforms any module declares). Nothing
fails when that layout breaks -- a module dropped from project.yaml, a test
file moved out of test/, a source set renamed to test@jvm, a test class that
no longer matches its file, or a @Test that is commented out, private,
parameterised or hidden in a private helper class simply runs fewer tests
and CI stays green. There is also no coverage tool in this repo, so this
static guard is the floor: it proves every test file on disk is in a
discoverable place, declares a discoverable class holding discoverable
@Test funs, and that no module quietly loses its last runnable test.

It does NOT prove the tests pass, or that test@ios tests run at all: the
iOS workflow is flag-gated off (docs/CI.md), so those are counted and
reported, but they satisfy neither a module's test presence nor the
runnable floor. Lowering a floor or adding a ZERO_TEST_MODULES entry is a
deliberate decision -- make it in the same change that removes the tests,
with the reason. Every run first re-proves itself on mutation fixtures
(self_test below), so a guard regression cannot silently turn it into a
rubber stamp.
"""
import os
import re
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Modules with no unit tests, by decision. app is the Android application
# module (its pure helpers are Android-bound; whether Amper discovers an
# app/test source set is unverified, so do not add one blind). account is
# single-screen UI with no pure logic of its own. Every other module must
# keep at least one discovered test.
ZERO_TEST_MODULES = {"app", "features/account"}

# Floors on @Test methods: total across all source sets, and runnable
# (test + test@android, except common test/ in an iOS-only module;
# iOS-gated tests run only under the flag-gated iOS workflow, so they
# must not mask a runnable loss). Raise both as tests are added;
# lowering either means tests were deleted on purpose. Recount
# 2026-12-23: 906 total / 848 runnable / 58 iOS-gated across 40
# modules; floors sit 5 below that exact count as a small margin.
MIN_TESTS = 901
MIN_RUNNABLE_TESTS = 843

# The only source sets Amper can discover here: every module declares
# android (+ ios, except app/widgets), so src@windows/test@jvm/... is dead
# code that a permissive src@<anything> pattern used to count as live.
SOURCE_SETS = {"src", "src@android", "src@ios", "test", "test@android", "test@ios"}

TEST_ANNOTATION = re.compile(r"@(?:kotlin\.test\.)?Test\b")
# A discoverable @Test: on a public/internal (or unmodified) member fun
# with no parameters and no declared non-Unit return type, with a body.
# private/protected/suspend/parameterised/extension/generic funs, @Test
# on a val/class, and `@Test fun a(): Int` do not match and are reported.
# An expression body (`= runBlocking { ... }`) is allowed: its return
# type cannot be inferred statically, so `= 42` remains a known gap.
DISCOVERABLE_TEST = re.compile(
    r"@(?:kotlin\.test\.)?Test\b(?:\s*\(\s*\))?"
    r"(?:\s*@[\w.]+(?:\([^)]*\))?)*"
    r"\s*(?:(?:public|internal)\s+)?fun\s+"
    r"(?:`[^`]+`|[A-Za-z_]\w*)\s*\(\s*\)"
    r"(?:\s*:\s*(?:kotlin\.)?Unit\b)?"
    r"(?=\s*(?:\{|=))"
)
CHAR_LITERAL = re.compile(r"'(?:\\.|[^'\\\n])'")
# @Test forms the counter above cannot see: an aliased kotlin.test.Test
# import (`as Check`, then @Check) or another framework's Test, imported
# (plain or aliased) or fully qualified (@org.junit.Test). Beside a real
# @Test they passed silently and their tests were never counted, so the
# floor could not notice their deletion. Reject them loudly instead.
TEST_IMPORT = re.compile(r"(?m)^import\s+([\w.]+)\.Test(?:\s+as\s+(\w+))?\s*$")
FOREIGN_TEST_ANNOTATION = re.compile(
    r"@(?!(?:kotlin\.test\.)?Test\b)[\w]+(?:\.[\w]+)*\.Test\b"
)


def _template_end(text, i):
    """Index just past the } closing the ${ at i, skipping nested literals.

    A template expression can hold strings, chars and comments containing
    braces or quotes; scanning a string naively to its next quote let
    "${"@Test fun a() {}"}" leak a fake @Test into the stripped code.
    """
    depth, j, n = 1, i + 2, len(text)
    while j < n and depth:
        if text.startswith("//", j):
            j = text.find("\n", j)
            j = n if j < 0 else j
        elif text.startswith("/*", j):
            nest, j = 1, j + 2
            while j < n and nest:
                if text.startswith("/*", j):
                    nest += 1
                    j += 2
                elif text.startswith("*/", j):
                    nest -= 1
                    j += 2
                else:
                    j += 1
        elif text.startswith('"""', j):
            j = _raw_string_end(text, j)
        elif text[j] == '"':
            j = _string_end(text, j)
        elif text[j] == "'" and CHAR_LITERAL.match(text, j):
            j = CHAR_LITERAL.match(text, j).end()
        elif text[j] == "{":
            depth += 1
            j += 1
        elif text[j] == "}":
            depth -= 1
            j += 1
        else:
            j += 1
    return j


def _string_end(text, i):
    """Index just past the regular string literal starting at i."""
    j, n = i + 1, len(text)
    while j < n:
        if text[j] == "\\":
            j += 2
        elif text[j] == '"':
            return j + 1
        elif text[j] == "\n":
            return j  # unterminated; the compiler rejects it loudly
        elif text.startswith("${", j):
            j = _template_end(text, j)
        else:
            j += 1
    return n


def _raw_string_end(text, i):
    """Index just past the raw string literal starting at i.

    Templates are skipped whole: a raw string whose template holds
    another raw string must not end at the inner triple quote and
    leak a fake @Test from inside it.
    """
    j, n = i + 3, len(text)
    while j < n:
        if text.startswith('"""', j):
            return j + 3
        if text.startswith("${", j):
            j = _template_end(text, j)
        else:
            j += 1
    return n


def strip_code(text):
    """Blank comments and string/char literals, preserving length/newlines.

    Counting @Test in raw text let a commented-out test (or "@Test" in a
    string) keep the floor green after the real test was deleted, and let
    a comment mentioning @Ignore fail a healthy file. Kotlin block
    comments nest; raw strings end at the next triple quote. A string
    template is blanked whole: no annotation or class declaration can
    live inside one.
    """
    out = list(text)
    i, n = 0, len(text)

    def blank(a, b):
        b = min(b, n)
        out[a:b] = ["\n" if c == "\n" else " " for c in text[a:b]]

    token = re.compile(r"//|/\*|\"\"\"|\"|'")
    while i < n:
        m = token.search(text, i)
        if not m:
            break
        i = m.start()
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            blank(i, j)
            i = j
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth += 1
                    j += 2
                elif text.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            blank(i, j)
            i = j
        elif text.startswith('"""', i):
            j = _raw_string_end(text, i)
            blank(i, j)
            i = j
        elif text[i] == '"':
            j = _string_end(text, i)
            blank(i, j)
            i = j
        elif text[i] == "'" and CHAR_LITERAL.match(text, i):
            j = CHAR_LITERAL.match(text, i).end()
            blank(i, j)
            i = j
        else:
            i += 1
    return "".join(out)


def modules(root):
    """Module paths from project.yaml's modules: list (only that list)."""
    mods, in_modules = [], False
    with open(os.path.join(root, "project.yaml"), encoding="utf-8") as f:
        for line in f:
            if re.match(r"modules\s*:\s*(?:#.*)?$", line):
                in_modules = True
                continue
            if in_modules and re.match(r"\S", line):
                in_modules = False
            if in_modules:
                m = re.match(r"""\s+-\s+["']?([\w./-]+)["']?\s*(?:#.*)?$""", line)
                if m:
                    mods.append(m.group(1))
    return mods


def module_platforms(root, mod):
    """(android, ios, other) a module can compile for, from module.yaml.

    `other` is a non-iOS, non-Android target (jvm, macos, ...) whose
    common test/ source set ./kotlin test runs without the iOS flag.
    Without it, an iOS-only module's common tests were counted runnable
    even though only the flag-gated iOS workflow would ever run them.
    """
    try:
        with open(os.path.join(root, mod, "module.yaml"), encoding="utf-8") as f:
            text = "\n".join(re.sub(r"#.*$", "", ln) for ln in f)
    except OSError:
        return True, True, False  # missing module.yaml is reported separately
    m = re.search(r"platforms\s*:\s*\[([^\]]*)\]", text)
    if m:
        tokens = [t.strip().strip("\"'") for t in m.group(1).split(",") if t.strip()]
        return (
            "android" in tokens,
            any(t.startswith("ios") for t in tokens),
            any(t != "android" and not t.startswith("ios") for t in tokens),
        )
    # No platforms list: app is product android/app (no iOS source set is
    # ever compiled); anything else keeps the benefit of the doubt.
    return True, not re.search(r"product\s*:\s*android/", text), False


def discoverable_classes(code):
    """[(name, start, end)] of top-level classes a runner can instantiate.

    Rejects modifiers a runner cannot instantiate (abstract, sealed,
    data, value, enum, annotation, expect/actual, private, protected),
    type parameters, a primary constructor with parameters (or a
    private one), and a class whose only constructors are secondary
    ones with parameters (or private): all compile, none has the
    public no-arg constructor a runner needs. A file may hold a second
    public test class beside the file-named one; what matters is that
    every @Test is a direct member of one of these.
    """
    classes = []
    for m in re.finditer(r"(?m)^((?:[A-Za-z]+\s+)*?)class\s+([A-Za-z_]\w*)\b", code):
        if not set(m.group(1).split()) <= {"public", "internal", "open", "final"}:
            continue
        rest = code[m.end():]
        offset = m.end()
        ctor = re.match(
            r"\s*(?:@[\w.]+(?:\([^)]*\))?\s*)*"
            r"(?:(?:public|internal)\s+)?(?:constructor\s*)?\(([^)]*)\)",
            rest,
        )
        if ctor:
            if ctor.group(1).strip():
                continue
            rest, offset = rest[ctor.end():], offset + ctor.end()
        elif re.match(r"\s*(?:<|private\b|protected\b)", rest):
            continue
        # Body opens at the first { outside any supertype constructor call.
        depth = 0
        for i, ch in enumerate(rest):
            if ch == "(":
                depth += 1
            elif ch == ")":
                depth -= 1
            elif ch == "{" and depth == 0:
                body = i
                break
        else:
            continue
        depth = 0
        for i in range(body, len(rest)):
            if rest[i] == "{":
                depth += 1
            elif rest[i] == "}":
                depth -= 1
                if depth == 0:
                    break
        else:
            continue
        if not ctor:
            # No primary constructor: secondary constructors at body
            # depth 1 are the only way in, so one must be a public or
            # internal no-arg constructor (or there must be none, which
            # leaves the implicit public no-arg constructor).
            secondaries = []
            for sm in re.finditer(
                r"(private\s+|protected\s+|internal\s+|public\s+)?"
                r"constructor\s*\(([^)]*)\)",
                rest[body:i + 1],
            ):
                at = body + sm.start()
                if rest.count("{", body, at) - rest.count("}", body, at) == 1:
                    secondaries.append(sm)
            if secondaries and not any(
                not sm.group(2).strip()
                and not (sm.group(1) or "").strip() in ("private", "protected")
                for sm in secondaries
            ):
                continue
        classes.append((m.group(2), m.start(), offset + i + 1))
    return classes


def check(root, min_tests, min_runnable, zero_test_modules):
    errors = []
    mods = modules(root)
    if not mods:
        errors.append("project.yaml: no modules parsed")
    if len(mods) != len(set(mods)):
        errors.append("project.yaml: duplicate module entries")
    for mod in mods:
        if mod.startswith("/") or ".." in mod.split("/") or "\\" in mod:
            errors.append(f"project.yaml: module path {mod!r} escapes the repo root")
    for stale in sorted(zero_test_modules - set(mods)):
        errors.append(f"{stale}: in ZERO_TEST_MODULES but not in project.yaml (stale entry)")

    # A module.yaml on disk that project.yaml does not list is a module
    # Amper never builds: its tests (and sources) silently never run.
    # build/ and rust/ are pruned only at the root: a nested build/ used
    # to hide a whole module (or test file) from every walk below.
    on_disk = set()
    for base, dirs, files in os.walk(root):
        at_root = os.path.relpath(base, root) == "."
        dirs[:] = [
            d for d in dirs
            if d not in (".git", ".jj") and not (at_root and d in ("build", "rust"))
        ]
        if "module.yaml" in files:
            on_disk.add(os.path.relpath(base, root))
    for extra in sorted(on_disk - set(mods)):
        errors.append(f"{extra}: module.yaml exists but module is not in project.yaml (never built/tested)")
    for missing in sorted(set(mods) - on_disk):
        errors.append(f"{missing}: listed in project.yaml but has no module.yaml")

    total_tests = 0
    runnable_tests = 0
    ios_tests = 0
    seen_fqcn = {}
    for mod in mods:
        mod_tests = 0
        mod_runnable = 0
        mod_dir = os.path.join(root, mod)
        if os.path.islink(mod_dir):
            errors.append(f"{mod}: module directory is a symlink (Amper discovery unverified)")
        has_android, has_ios, has_other = module_platforms(root, mod)
        for base, dirs, files in os.walk(mod_dir):
            at_mod_root = os.path.relpath(base, mod_dir) == "."
            for d in dirs:
                if os.path.islink(os.path.join(base, d)):
                    errors.append(
                        f"{mod}/{os.path.relpath(os.path.join(base, d), mod_dir)}: "
                        "symlinked directory is not walked (tests under it would silently vanish)"
                    )
            dirs[:] = [
                d for d in dirs
                if d not in (".git", ".jj")
                and not (at_mod_root and d == "build")
                and not os.path.islink(os.path.join(base, d))
            ]
            for name in files:
                path = os.path.join(base, name)
                rel = os.path.relpath(path, mod_dir)
                if name.lower().endswith((".kt", ".kts")) and not name.endswith(".kt"):
                    errors.append(f"{mod}/{rel}: not a .kt file name -- Amper will not compile or discover it")
                    continue
                if not name.endswith(".kt"):
                    # A Java or extensionless test file in a test source
                    # set is invisible to the @Test counter: its tests
                    # (if Amper runs them at all) are never counted.
                    top = rel.split(os.sep)[0]
                    if top.startswith("test") and (
                        name.endswith(".java")
                        or ("." not in name and name.endswith("Test"))
                    ):
                        errors.append(
                            f"{mod}/{rel}: not a .kt file -- its tests are not counted"
                            " or discovered by this guard; convert it to Kotlin"
                        )
                    continue
                if name.startswith("."):
                    errors.append(f"{mod}/{rel}: hidden Kotlin file -- Amper will not compile or discover it")
                    continue
                if os.path.islink(path):
                    errors.append(f"{mod}/{rel}: symlinked Kotlin file (Amper discovery unverified)")
                    continue
                top = rel.split(os.sep)[0]
                if top not in SOURCE_SETS:
                    errors.append(
                        f"{mod}/{rel}: not under src/src@android/src@ios/test/test@android/test@ios"
                        " -- Amper will not compile or discover it"
                    )
                    continue
                if top.endswith("@ios") and not has_ios:
                    errors.append(f"{mod}/{rel}: {top} in a module with no iOS platform -- never compiled or run")
                    continue
                if top.endswith("@android") and not has_android:
                    errors.append(f"{mod}/{rel}: {top} in a module with no Android platform -- never compiled or run")
                    continue
                with open(path, encoding="utf-8", errors="replace") as f:
                    code = strip_code(f.read())
                annotations = TEST_ANNOTATION.findall(code)
                for imp in TEST_IMPORT.finditer(code):
                    if imp.group(1) != "kotlin.test" or (
                        imp.group(2) and imp.group(2) != "Test"
                    ):
                        errors.append(
                            f"{mod}/{rel}: Test imported as {imp.group(0).split()[-1]}"
                            " from a form the @Test counter cannot see"
                            " (aliased or non-kotlin.test); use plain"
                            " `import kotlin.test.Test`"
                        )
                if FOREIGN_TEST_ANNOTATION.search(code):
                    errors.append(
                        f"{mod}/{rel}: fully qualified non-kotlin.test @Test"
                        " annotation is not counted; use kotlin.test.Test"
                    )
                if top.startswith("src"):
                    if annotations:
                        errors.append(f"{mod}/{rel}: @Test in a src source set never runs as a test")
                    continue
                # Test source set from here.
                if not annotations:
                    errors.append(f"{mod}/{rel}: test file with no @Test (helper belongs in the test class file)")
                    continue
                discoverable = list(DISCOVERABLE_TEST.finditer(code))
                if len(discoverable) != len(annotations):
                    errors.append(
                        f"{mod}/{rel}: {len(annotations) - len(discoverable)} @Test(s) not on a discoverable"
                        " fun (private/protected/suspend/parameterised/extension fun, or not a fun at all)"
                    )
                if not re.search(r"(?m)^import\s+kotlin\.test\.(?:Test|\*)\s*$", code) and "@kotlin.test.Test" not in code:
                    errors.append(f"{mod}/{rel}: @Test without `import kotlin.test.Test`")
                if re.search(r"@(?:[\w.]+\.)?(?:Ignore|Disabled)\b", code):
                    errors.append(f"{mod}/{rel}: @Ignore/@Disabled silently drops tests; delete or fix instead")
                pkg = re.search(r"(?m)^package\s+([\w.]+)", code)
                dir_pkg = ".".join(rel.split(os.sep)[1:-1])
                if not pkg:
                    errors.append(f"{mod}/{rel}: no package declaration")
                elif dir_pkg and pkg.group(1) != dir_pkg:
                    errors.append(f"{mod}/{rel}: package {pkg.group(1)} != directory {dir_pkg}")
                stem = name[:-3]
                classes = discoverable_classes(code)
                if stem not in [c[0] for c in classes]:
                    errors.append(
                        f"{mod}/{rel}: no discoverable top-level class named {stem} matching the file"
                        " (abstract/private/data/... class, type parameters, or a constructor with parameters)"
                    )
                # Every @Test must be a direct member (brace depth 1) of a
                # discoverable top-level class: top-level, object/companion
                # and nested-class tests compile but no runner discovers.
                for m in discoverable:
                    depth = code.count("{", 0, m.start()) - code.count("}", 0, m.start())
                    if depth != 1 or not any(s <= m.start() < e for _, s, e in classes):
                        errors.append(
                            f"{mod}/{rel}: @Test is not a direct member of a discoverable"
                            " top-level class (private/helper/nested/top-level test never runs)"
                        )
                        break
                # test@android and test@ios never co-compile, so the same
                # FQCN there is legitimate; common test co-compiles with
                # each platform set, and same-set duplicates clash.
                for cls_name, s, e in classes:
                    if not any(s <= m.start() < e for m in discoverable):
                        continue
                    fqcn = f"{pkg.group(1) if pkg else '?'}.{cls_name}"
                    for prev_top, prev_path in seen_fqcn.get(fqcn, []):
                        if prev_top == top or "test" in (prev_top, top):
                            errors.append(f"{mod}/{rel}: duplicate test class {fqcn} (also {prev_path})")
                    seen_fqcn.setdefault(fqcn, []).append((top, f"{mod}/{rel}"))
                n_test = len(discoverable)
                mod_tests += n_test
                total_tests += n_test
                # iOS-gated: test@ios, plus common test/ in a module
                # whose only targets are iOS -- neither runs while the
                # iOS workflow flag is off, so neither is runnable.
                if top == "test@ios" or (
                    top == "test" and has_ios and not has_android and not has_other
                ):
                    ios_tests += n_test
                else:
                    mod_runnable += n_test
                    runnable_tests += n_test
        if mod_tests == 0 and mod not in zero_test_modules:
            errors.append(f"{mod}: module has no discovered tests (add one, or record the decision in ZERO_TEST_MODULES)")
        elif mod_runnable == 0 and mod not in zero_test_modules:
            errors.append(
                f"{mod}: module's only tests are iOS-gated (test@ios, or common test/ in an"
                " iOS-only module), which the flag-gated iOS workflow does not run"
                " -- no test of this module runs in CI"
            )
        if mod_tests > 0 and mod in zero_test_modules:
            errors.append(f"{mod}: now has tests; remove it from ZERO_TEST_MODULES in {os.path.basename(__file__)}")

    # A .kt outside every listed module (and outside root rust/build) is
    # dead code Amper never sees, test or otherwise.
    for base, dirs, files in os.walk(root):
        rel_base = os.path.relpath(base, root)
        at_root = rel_base == "."
        dirs[:] = [
            d for d in dirs
            if d not in (".git", ".jj")
            and not (at_root and d in ("build", "rust"))
            and not any(os.path.join(rel_base, d) == m or m.startswith(os.path.join(rel_base, d) + os.sep) for m in mods)
            and rel_base not in mods
        ]
        if rel_base in mods:
            dirs[:] = []
            continue
        for name in files:
            if name.lower().endswith((".kt", ".kts")):
                errors.append(f"{os.path.join(rel_base, name)}: Kotlin file outside every project.yaml module")

    if total_tests < min_tests:
        errors.append(f"only {total_tests} @Test methods found, floor is {min_tests}: tests were lost or undiscovered")
    if runnable_tests < min_runnable:
        errors.append(
            f"only {runnable_tests} runnable @Test methods (test + test@android) found, floor is"
            f" {min_runnable}: tests were lost, undiscovered, or moved to test@ios"
        )
    return errors, len(mods), total_tests, runnable_tests, ios_tests


def self_test():
    """Mutation fixtures: each layout break must be caught, good must pass."""
    good = (
        "package mitaoemate\nimport kotlin.test.Test\n"
        "class FooTest {\n    @Test fun a() {}\n}\n"
    )
    cases = {
        "good": ({"test": good}, True),
        "test@jvm never runs": ({"test@jvm": good}, False),
        "src@windows dead code": (
            {"test": good, "src@windows": "package mitaoemate\nclass B\n"}, False),
        "test@ios only, workflow flag off": ({"test@ios": good}, False),
        "commented-out @Test": (
            {"test": good.replace("@Test fun", "// @Test fun")}, False),
        "@Test in a string": (
            {"test": good.replace("@Test fun a() {}", 'val s = "@Test"')}, False),
        "@Test on private fun": (
            {"test": good.replace("@Test fun", "@Test private fun")}, False),
        "@Test suspend fun": (
            {"test": good.replace("@Test fun", "@Test suspend fun")}, False),
        "@Test fun with a parameter": (
            {"test": good.replace("fun a()", "fun a(x: Int)")}, False),
        "empty stem class, test in private class": (
            {"test": good.replace(
                "class FooTest {\n    @Test fun a() {}\n}",
                "class FooTest {}\nprivate class Hidden {\n    @Test fun a() {}\n}")},
            False),
        "class with constructor parameter": (
            {"test": good.replace("class FooTest", "class FooTest(val x: Int)")}, False),
        "abstract test class": (
            {"test": good.replace("class FooTest", "abstract class FooTest")}, False),
        "second public test class in the file": (
            {"test": good + "class BarTest {\n    @Test fun b() {}\n}\n"}, True),
        "test in a nested class": (
            {"test": good.replace(
                "    @Test fun a() {}",
                "    class Inner {\n        @Test fun a() {}\n    }")}, False),
        # Extra-file cases: a good test keeps the floors met, so only the
        # extra undiscoverable file can fail the guard.
        "extra FooTest.KT beside a good test": (
            {"test": good, "test/mitaoemate/BarTest.KT": good.replace("Foo", "Bar")},
            False),
        # A nested build/ is inside the test source set, so Amper's glob
        # discovers it; the old any-depth build/ exclusion undercounted it.
        "test under a nested build/ is counted": (
            {"test": good,
             "test/mitaoemate/build/BarTest.kt": good.replace(
                 "package mitaoemate", "package mitaoemate.build").replace("Foo", "Bar")},
            True),
        "test@ios in an Android-only module": (
            {"test": good,
             "test@ios/mitaoemate/BarTest.kt": good.replace("Foo", "Bar")},
            False, "[android]"),
        "secondary constructor only, no no-arg constructor": (
            {"test": good.replace(
                "    @Test fun a() {}",
                "    constructor(x: Int) {}\n    @Test fun a() {}")}, False),
        "private secondary no-arg constructor only": (
            {"test": good.replace(
                "    @Test fun a() {}",
                "    private constructor() {}\n    @Test fun a() {}")}, False),
        "secondary no-arg constructor": (
            {"test": good.replace(
                "    @Test fun a() {}",
                "    constructor() {}\n    @Test fun a() {}")}, True),
        "public primary constructor with a parameter": (
            {"test": good.replace(
                "class FooTest", "class FooTest public constructor(val x: Int)")},
            False),
        "@Test fun with a non-Unit return type": (
            {"test": good.replace("fun a() {}", "fun a(): Int { return 1 }")},
            False),
        "@Test fun with an explicit Unit return type": (
            {"test": good.replace("fun a() {}", "fun a(): Unit {}")}, True),
        "@Test() with parentheses": (
            {"test": good.replace("@Test fun", "@Test() fun")}, True),
        "wildcard kotlin.test import": (
            {"test": good.replace(
                "import kotlin.test.Test", "import kotlin.test.*")}, True),
        "fake @Test in a nested string template": (
            {"test": good.replace(
                "    @Test fun a() {}",
                '    val s = "${"@Test fun a() {}"}"')}, False),
        "fake @Test in a raw-string template": (
            {"test": good.replace(
                "    @Test fun a() {}",
                '    val s = """${"""@Test fun a() {}"""}"""')}, False),
        "template string holding braces beside a real test": (
            {"test": good.replace(
                "    @Test fun a() {}",
                '    val s = "${"}"}"\n    @Test fun a() {}')}, True),
        "iOS-only module, common test only": (
            {"test": good}, False, "[iosArm64, iosSimulatorArm64]"),
        "jvm-only module, common test": (
            {"test": good}, True, "[jvm]"),
        "aliased kotlin.test.Test import beside a real test": (
            {"test": good.replace(
                "import kotlin.test.Test",
                "import kotlin.test.Test\nimport kotlin.test.Test as Check",
            ).replace("@Test fun a() {}", "@Test fun a() {}\n    @Check fun b() {}")},
            False),
        "fully qualified JUnit @Test beside a real test": (
            {"test": good.replace(
                "@Test fun a() {}",
                "@Test fun a() {}\n    @org.junit.Test fun b() {}")},
            False),
        "aliased JUnit Test import beside a real test": (
            {"test": good.replace(
                "import kotlin.test.Test",
                "import kotlin.test.Test\nimport org.junit.Test as JTest",
            ).replace("@Test fun a() {}", "@Test fun a() {}\n    @JTest fun b() {}")},
            False),
        "extra Java test file beside a good test": (
            {"test": good,
             "test/mitaoemate/BarTest.java":
                 "class BarTest { @org.junit.Test void b() {} }\n"},
            False),
        "extra extensionless test file beside a good test": (
            {"test": good,
             "test/mitaoemate/BarTest": good.replace("Foo", "Bar")},
            False),
    }
    failures = []
    for label, case in cases.items():
        sets, should_pass = case[0], case[1]
        platforms = case[2] if len(case) > 2 else "[android, iosArm64]"
        with tempfile.TemporaryDirectory(prefix="check-kotlin-tests-") as root:
            with open(os.path.join(root, "project.yaml"), "w", encoding="utf-8") as f:
                f.write("modules:\n  - fees\n")
            os.makedirs(os.path.join(root, "fees", "src", "mitaoemate"))
            with open(os.path.join(root, "fees", "module.yaml"), "w", encoding="utf-8") as f:
                f.write(f"product:\n  type: kmp/lib\n  platforms: {platforms}\n")
            with open(os.path.join(root, "fees", "src", "mitaoemate", "A.kt"), "w", encoding="utf-8") as f:
                f.write("package mitaoemate\nclass A\n")
            for source_set, body in sets.items():
                if "/" in source_set:  # explicit path under the module
                    path = os.path.join(root, "fees", source_set)
                else:
                    name = "B.kt" if source_set.startswith("src") else "FooTest.kt"
                    path = os.path.join(root, "fees", source_set, "mitaoemate", name)
                os.makedirs(os.path.dirname(path), exist_ok=True)
                with open(path, "w", encoding="utf-8") as f:
                    f.write(body)
            errors, *_ = check(root, 1, 1, set())
            if bool(errors) == should_pass:
                failures.append(f"self-test {label!r}: expected {'pass' if should_pass else 'failure'}, got {errors or 'pass'}")
    return failures


def main():
    errors = self_test()
    found, n_mods, total, runnable, ios = check(
        ROOT, MIN_TESTS, MIN_RUNNABLE_TESTS, ZERO_TEST_MODULES
    )
    errors += found
    if errors:
        for e in errors:
            print(f"check-kotlin-tests: {e}", file=sys.stderr)
        return 1
    print(
        f"check-kotlin-tests: {n_mods} modules, {total} @Test methods ({runnable} runnable,"
        f" {ios} iOS-gated, run only when the iOS workflow flag is on); discovery layout OK"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
