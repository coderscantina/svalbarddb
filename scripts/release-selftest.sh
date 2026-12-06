#!/usr/bin/env bash
# Prove that a release build updates itself from the previous build on this
# platform, against local servers only.
#
#   scripts/release-build.sh <platform> --test-key
#   scripts/release-selftest.sh <platform>
#
# The "previous" build is the same commit at version 2000.1.1, also with the
# test key. It plans and syncs a tiny free kit from the fixture catalog, then
# runs `svalbard update` against a release of dist/<platform>/ signed with the
# fixture test key. The kit's build and the host copy of the previous build
# must then answer the new version, with svalbard.previous kept next to them.
#
# Needs python3 (or python) and curl. Uses ports 8765 and 8766.
set -euo pipefail

usage="usage: release-selftest.sh <macos-arm64|windows-x64|linux-x64|linux-arm64>"
platform="${1:-}"
case "$platform" in
  macos-arm64 | linux-x64 | linux-arm64) exe=svalbard; previous_name=svalbard.previous; ext= ;;
  windows-x64) exe=svalbard.exe; previous_name=svalbard.previous.exe; ext=.exe ;;
  *) echo "$usage" >&2; exit 1 ;;
esac

cd "$(dirname "$0")/.."
root="$PWD"
new="dist/$platform/$exe"
[ -f "$new" ] || { echo "$new is missing. Run scripts/release-build.sh $platform --test-key first." >&2; exit 1; }
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
old_version=2000.1.1
target_dir="${CARGO_TARGET_DIR:-$root/target}"

if python3 -c '' 2>/dev/null; then python=python3; else python=python; fi

scratch="$(mktemp -d)"
pids=()

restore_version() {
  if [ -f "$scratch/Cargo.toml" ]; then
    cp "$scratch/Cargo.toml" Cargo.toml
    cp "$scratch/Cargo.lock" Cargo.lock
    rm "$scratch/Cargo.toml" "$scratch/Cargo.lock"
  fi
}

cleanup() {
  for pid in ${pids[@]+"${pids[@]}"}; do kill "$pid" 2>/dev/null || true; done
  restore_version
  rm -rf "$scratch"
}
trap cleanup EXIT

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

# Serves a directory on 127.0.0.1 and waits until it answers.
serve() {
  local dir="$1" port="$2"
  "$python" -m http.server "$port" --bind 127.0.0.1 --directory "$dir" >"$scratch/server-$port.log" 2>&1 &
  pids+=("$!")
  local pid="$!"
  for _ in $(seq 100); do
    kill -0 "$pid" 2>/dev/null || fail "the server on port $port did not start: $(cat "$scratch/server-$port.log")"
    curl -fs -o /dev/null "http://127.0.0.1:$port/" && return 0
    sleep 0.1
  done
  fail "the server on port $port did not answer"
}

# Asserts that the executable at $1 answers --version with svalbard $2.
answers() {
  local got
  got="$("$1" --version)" || fail "$1 --version failed"
  [ "$got" = "svalbard $2" ] || fail "$1 answers '$got', expected 'svalbard $2'"
  echo "ok: $1 answers $got"
}

echo "== Building svalbard-release"
cargo build --locked -p svalbard-release
release_tool="$target_dir/debug/svalbard-release$ext"

echo "== Building the previous build at $old_version"
cp Cargo.toml Cargo.lock "$scratch/"
sed "s/^version = \".*\"/version = \"$old_version\"/" "$scratch/Cargo.toml" >Cargo.toml
cargo update --workspace --offline
SIGN_IDENTITY='' REQUIRE_SIGNING='' DIST_DIR="$scratch/previous" scripts/release-build.sh "$platform" --test-key
restore_version

host_dir="$scratch/host"
host_bin="$host_dir/$exe"
mkdir -p "$host_dir"
cp "$scratch/previous/$platform/$exe" "$host_bin"
answers "$host_bin" "$old_version"

echo "== Filling a kit with the previous build"
export SVALBARD_CONFIG_DIR="$scratch/config"
catalog_url=http://127.0.0.1:8765/catalog/dist/catalog-free.json
serve fixtures 8765
kit="$scratch/kit"
mkdir -p "$kit"
"$host_bin" plan whisper-small --catalog fixtures/catalog/dist/catalog-free.json \
  --template m-series-24 --extra-platform "$platform" --capacity 1GB --lang en --json >"$scratch/plan.json"
"$host_bin" sync --kit "$kit" --plan "$scratch/plan.json" --catalog-url "$catalog_url"
answers "$kit/bin/$platform/$exe" "$old_version"

echo "== Signing release $version with the test key"
signed="$scratch/signed"
mkdir -p "$signed/$platform"
cp "$new" "$signed/$platform/$exe"
RELEASE_SIGNING_KEY="$(cat fixtures/keys/test-signing.key)" \
  "$release_tool" sign --dir "$signed" --version "$version" --base-url http://127.0.0.1:8766
served="$scratch/served"
mkdir -p "$served/$version/$platform"
cp "$new" "$served/$version/$platform/$exe"
cp "$signed/release.json" "$signed/release.json.sig" "$served/"
serve "$served" 8766

echo "== Updating with the previous build"
"$host_bin" update --kit "$kit" --catalog-url "$catalog_url" --release-url http://127.0.0.1:8766/release.json

answers "$kit/bin/$platform/$exe" "$version"
answers "$host_bin" "$version"
answers "$kit/bin/$platform/$previous_name" "$old_version"
answers "$host_dir/$previous_name" "$old_version"
echo "PASS: svalbard $old_version updated itself to $version on $platform"
