#!/usr/bin/env bash
# Builds rust/apple/VmateFfi.xcframework (static libvmate_ffi.a, vmate-ffi.h, module VmateFfi)
# for the Apple-silicon simulator.
#   --device         also build the iPhone slice (aarch64-apple-ios)
#   --device-only    build only the iPhone slice (aarch64-apple-ios)
#   --skip-bindings  keep rust/target/boltffi as it is (only when the FFI surface hasn't changed)
set -euo pipefail

sim=true
device=false
bindings=true
mode=""
for arg in "$@"; do
  case "$arg" in
    --device|--device-only)
      # --device-only --device used to build both slices, the opposite of
      # what the first flag asked for; the pair is a usage error.
      [ -z "$mode" ] || [ "$mode" = "$arg" ] || { echo "usage: $0 [--device | --device-only] [--skip-bindings]" >&2; exit 2; }
      mode="$arg"
      if [ "$arg" = --device-only ]; then sim=false; fi
      device=true ;;
    --skip-bindings) bindings=false ;;
    *) echo "usage: $0 [--device | --device-only] [--skip-bindings]" >&2; exit 2 ;;
  esac
done

# Fail fast, before boltffi rewrites the generated bindings: this script
# only works on a Mac with Xcode, and on Linux/CI-ubuntu it used to die
# cryptically at rustup/xcodebuild after mutating the tree.
[ "$(uname -s)" = "Darwin" ] || { echo "build-rust-ios.sh needs macOS (Xcode); iOS is flag-gated off by default — see .github/workflows/ios-build.yml" >&2; exit 1; }
# Presence is not enough: /usr/bin/xcodebuild exists with only the Command
# Line Tools selected and fails later, after boltffi has rewritten bindings.
xcodebuild -version >/dev/null 2>&1 || { echo "xcodebuild not usable: install Xcode and select it with xcode-select" >&2; exit 1; }
command -v cargo >/dev/null 2>&1 && command -v rustup >/dev/null 2>&1 \
  || { echo "cargo/rustup not found: install Rust via rustup" >&2; exit 1; }
if $bindings; then
  # Presence is not enough (CI checks the version the same way): a stale
  # boltffi on PATH generates bindings gen-kmp-ffi.py may misread.
  boltffi --version 2>/dev/null | grep -Eq '(^|[^0-9.])0\.32\.1([^0-9.]|$)' \
    || { echo "boltffi 0.32.1 not found: cargo install boltffi_cli --version 0.32.1 --locked (or pass --skip-bindings)" >&2; exit 1; }
fi

cd "$(dirname "$0")/../rust"
# One build at a time: two runs share the boltffi bindings, the cargo
# target dir and the xcframework swap below, and interleaved swaps could
# delete the framework the other run just installed. mkdir is the lock;
# a killed (-9) run leaves it behind, hence the message naming it.
lock=apple/.build-rust-ios.lock
[ -d apple ] || { echo "no rust/apple directory: incomplete checkout" >&2; exit 1; }
mkdir "$lock" 2>/dev/null || { echo "another build-rust-ios.sh is running (or a killed run left $lock: remove it if no build is running)" >&2; exit 1; }
headers="" tmp_out="" backup="" out=apple/VmateFfi.xcframework
cleanup() {
  # Interrupted between moving the old framework aside and installing
  # the new one: put the old one back instead of leaving none (the
  # backup is kept, and named, only if even that move fails).
  if [ -n "$backup" ] && [ -e "$backup" ] && [ ! -e "$out" ]; then
    if mv "$backup" "$out" 2>/dev/null; then backup=""; else
      echo "previous $out is at $backup (restore it by hand)" >&2
    fi
  fi
  [ -z "$headers" ] || rm -rf "$headers"
  [ -z "$tmp_out" ] || rm -rf "$tmp_out"
  if [ -n "$backup" ] && [ -e "$out" ]; then rm -rf "$backup"; fi
  rmdir "$lock" 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
# Local-only, as the mise rust-ios tasks promise and rust-android enforces
# with `env -u`: a VMATE_SERVER_URL exported in the caller's shell must not
# be baked into the xcframework (option_env! in vmate-core).
unset VMATE_SERVER_URL
# Generic rustflags outrank the per-target ones set below, so a caller's
# RUSTFLAGS/CARGO_ENCODED_RUSTFLAGS would silently drop -Zfmt-debug=shallow
# (derived Debug fields back in the logs). Panic stays unwind, as the
# release profile promises, whatever the caller's environment says.
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
export CARGO_PROFILE_RELEASE_PANIC=unwind
targets=()
if $sim; then targets+=(aarch64-apple-ios-sim); fi
if $device; then targets+=(aarch64-apple-ios); fi

if $bindings; then boltffi generate kotlin --deny-skipped; fi
header=target/boltffi/kotlin/jni/vmate-ffi.h
[ -f "$header" ] || { echo "no rust/$header: run without --skip-bindings" >&2; exit 1; }

# As on Android: derived Debug fields stay out of the logs. Append rather
# than replace, so caller-provided target-specific rustflags survive (as the
# LTO handling below already preserves a caller's CARGO_PROFILE_RELEASE_LTO).
# -C panic=unwind goes last too: a caller's target rustflags carrying
# -C panic=abort outrank CARGO_PROFILE_RELEASE_PANIC above, so without it
# the "panic stays unwind" promise was false for exactly that caller.
export CARGO_TARGET_AARCH64_APPLE_IOS_SIM_RUSTFLAGS="${CARGO_TARGET_AARCH64_APPLE_IOS_SIM_RUSTFLAGS:+$CARGO_TARGET_AARCH64_APPLE_IOS_SIM_RUSTFLAGS }-Zfmt-debug=shallow -C panic=unwind"
export CARGO_TARGET_AARCH64_APPLE_IOS_RUSTFLAGS="${CARGO_TARGET_AARCH64_APPLE_IOS_RUSTFLAGS:+$CARGO_TARGET_AARCH64_APPLE_IOS_RUSTFLAGS }-Zfmt-debug=shallow -C panic=unwind"
# The oldest iOS in apple/Package.swift, for Rust and ring's C alike.
export IPHONEOS_DEPLOYMENT_TARGET=14.0

rustup target add "${targets[@]}"
headers="$(mktemp -d)"
cp "$header" apple/include/module.modulemap "$headers/"

args=()
for target in "${targets[@]}"; do
  # Simulator builds only back dev runs and unit tests: skip full LTO there unless the caller
  # already configured CARGO_PROFILE_RELEASE_LTO, keeping the device slice fully size-optimized.
  if [ "$target" = "aarch64-apple-ios-sim" ] && [ -z "${CARGO_PROFILE_RELEASE_LTO+x}" ]; then
    CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
      cargo build --locked -p vmate-ffi --release --target "$target"
  else
    cargo build --locked -p vmate-ffi --release --target "$target"
  fi
  args+=(-library "target/$target/release/libvmate_ffi.a" -headers "$headers")
done

# Build beside the old framework and swap only on success: deleting first
# meant a failed xcodebuild left no xcframework at all, breaking the next
# Kotlin build with a missing-binary-target error far from the cause.
tmp_out="apple/.VmateFfi.xcframework.tmp.$$"
rm -rf "$tmp_out"
xcodebuild -create-xcframework "${args[@]}" -output "$tmp_out"
# Every requested slice must actually be inside: a simulator-only framework
# where --device was asked for would only fail later, at device link time.
for target in "${targets[@]}"; do
  case "$target" in
    aarch64-apple-ios-sim) slice="ios-arm64-simulator" ;;
    aarch64-apple-ios) slice="ios-arm64" ;;
    *) slice="" ;;
  esac
  [ -f "$tmp_out/$slice/libvmate_ffi.a" ] || { echo "$tmp_out is missing the $slice slice for $target" >&2; exit 1; }
  # The library alone is not usable: cinterop needs the header + modulemap.
  [ -n "$(find "$tmp_out/$slice" -name vmate-ffi.h -print -quit)" ] \
    && [ -n "$(find "$tmp_out/$slice" -name module.modulemap -print -quit)" ] \
    || { echo "$tmp_out/$slice is missing vmate-ffi.h/module.modulemap" >&2; exit 1; }
done
# Move the old framework aside first and restore it if the swap fails:
# rm-then-mv left no framework at all when mv failed.
backup="apple/.VmateFfi.xcframework.old.$$"
rm -rf "$backup"
if [ -e "$out" ]; then mv "$out" "$backup"; fi
if ! mv "$tmp_out" "$out"; then
  if [ -e "$backup" ] && mv "$backup" "$out"; then
    backup=""
    echo "could not install $out; previous framework restored" >&2
  elif [ -e "$backup" ]; then
    echo "could not install $out or restore it; previous framework is at $backup" >&2
  else
    echo "could not install $out" >&2
  fi
  exit 1
fi
rm -rf "$backup"
backup=""

# The Kotlin toolchain doesn't detect changes inside the local SwiftPM xcframework,
# so drop cached SwiftPM/cinterop build outputs.
rm -rf \
  ../build/tasks/_core_swiftPMImport* \
  ../build/tasks/_core_cinteropIos* \
  ../build/incremental.state/_core_cinteropIos* \
  ../build/incremental.state/*swiftPMImport*
