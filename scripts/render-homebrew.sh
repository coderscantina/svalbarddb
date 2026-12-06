#!/usr/bin/env bash
# Fill the Homebrew formula template with a release's version and checksums.
#
#   scripts/render-homebrew.sh <version> <dist>
#
# <dist> holds the flat release assets svalbard-macos-arm64,
# svalbard-linux-x64 and svalbard-linux-arm64. Writes
# <dist>/homebrew/svalbard.rb, which goes into Formula/ of
# coderscantina/homebrew-tap.
set -euo pipefail

usage="usage: render-homebrew.sh <version> <dist>"
version="${1:?$usage}"
dist="${2:?$usage}"
template="$(dirname "$0")/../packaging/homebrew/svalbard.rb"

sha256() {
  if command -v sha256sum >/dev/null; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

for platform in macos-arm64 linux-x64 linux-arm64; do
  [ -f "$dist/svalbard-$platform" ] || { echo "$dist/svalbard-$platform is missing." >&2; exit 1; }
done

mkdir -p "$dist/homebrew"
sed -e "s/@VERSION@/$version/" \
  -e "s/@SHA256_MACOS_ARM64@/$(sha256 "$dist/svalbard-macos-arm64")/" \
  -e "s/@SHA256_LINUX_X64@/$(sha256 "$dist/svalbard-linux-x64")/" \
  -e "s/@SHA256_LINUX_ARM64@/$(sha256 "$dist/svalbard-linux-arm64")/" \
  "$template" >"$dist/homebrew/svalbard.rb"
if grep -q '@[A-Z0-9_]*@' "$dist/homebrew/svalbard.rb"; then
  echo "The template has a placeholder this script does not fill." >&2
  exit 1
fi
echo "Wrote $dist/homebrew/svalbard.rb"
