#!/usr/bin/env bash
# Build svalbard for one platform and copy the bare binary to
# $DIST_DIR/<platform>/svalbard (svalbard.exe on Windows), dist/ by default.
#
#   scripts/release-build.sh <platform> [--test-key]
#
# Platforms: macos-arm64, windows-x64, linux-x64, linux-arm64. Each builds on
# its own runner. Linux links musl statically, so the drive's binary runs on
# old distros. Windows links the C runtime statically, so a bare Windows
# machine needs no VC++ runtime.
#
# --test-key also trusts the fixture test key (cargo feature test-key), for
# the test release of a manual workflow run. A tag build refuses it.
#
# macOS signing, as gh0st's packaging/sign-notarize.sh does:
#   SIGN_IDENTITY     "Developer ID Application: Name (TEAMID)"
#   NOTARY_PROFILE    a keychain profile from `xcrun notarytool store-credentials`,
#                     or APPLE_ID, APPLE_TEAM_ID and APPLE_APP_PASSWORD
# Without SIGN_IDENTITY the binary is signed ad hoc with a warning. It then
# runs only on the Mac that built it. REQUIRE_SIGNING=1, as tag builds set,
# fails instead.
set -euo pipefail

usage="usage: release-build.sh <macos-arm64|windows-x64|linux-x64|linux-arm64> [--test-key]"
platform="${1:-}"
test_key=false
case "${2:-}" in
  "") ;;
  --test-key) test_key=true ;;
  *) echo "$usage" >&2; exit 1 ;;
esac

exe=svalbard
case "$platform" in
  macos-arm64) target=aarch64-apple-darwin ;;
  windows-x64)
    target=x86_64-pc-windows-msvc
    exe=svalbard.exe
    export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static"
    ;;
  linux-x64) target=x86_64-unknown-linux-musl ;;
  linux-arm64) target=aarch64-unknown-linux-musl ;;
  *) echo "$usage" >&2; exit 1 ;;
esac

if $test_key && [ "${GITHUB_REF_TYPE:-}" = tag ]; then
  echo "--test-key is refused on a tag build: a published release never trusts the test key." >&2
  exit 1
fi
if [ "$platform" = macos-arm64 ] && [ -z "${SIGN_IDENTITY:-}" ] && [ "${REQUIRE_SIGNING:-}" = 1 ]; then
  echo "SIGN_IDENTITY is not set, and REQUIRE_SIGNING=1 forbids an ad hoc build." >&2
  exit 1
fi

cd "$(dirname "$0")/.."

features=()
$test_key && features=(--features test-key)
# The ${a[@]+...} form keeps an empty array working under set -u in bash 3.2.
cargo build --release --locked -p svalbard-cli --target "$target" ${features[@]+"${features[@]}"}

out="${DIST_DIR:-dist}/$platform"
mkdir -p "$out"
cp "${CARGO_TARGET_DIR:-target}/$target/release/$exe" "$out/$exe"
bin="$out/$exe"

notarize() {
  if [ -n "${NOTARY_PROFILE:-}" ]; then
    xcrun notarytool submit "$1" --keychain-profile "$NOTARY_PROFILE" --wait
  elif [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
    xcrun notarytool submit "$1" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" \
      --password "$APPLE_APP_PASSWORD" --wait
  else
    echo "Set NOTARY_PROFILE, or APPLE_ID, APPLE_TEAM_ID and APPLE_APP_PASSWORD." >&2
    exit 1
  fi
}

if [ "$platform" = macos-arm64 ]; then
  if [ -z "${SIGN_IDENTITY:-}" ]; then
    echo "WARNING: SIGN_IDENTITY is not set. Signing ad hoc, no notarization." >&2
    echo "WARNING: Gatekeeper will block this build on any other Mac." >&2
    codesign --force --sign - "$bin"
  else
    codesign --force --timestamp --options runtime --sign "$SIGN_IDENTITY" "$bin"
    codesign --verify --strict --verbose=2 "$bin"
    # Notarization takes a zip. A bare executable cannot carry a stapled
    # ticket, so Gatekeeper looks the ticket up online the first time a
    # downloaded copy runs.
    zip="$(mktemp -d)/svalbard.zip"
    ditto -c -k --keepParent "$bin" "$zip"
    notarize "$zip"
    rm -rf "$(dirname "$zip")"
  fi
fi

echo "Built $bin"
