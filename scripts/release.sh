#!/usr/bin/env bash
# Cut a release: bump the calver version, move the changelog's Unreleased
# section under it, commit, tag and push. The tag starts the Release workflow
# (docs/operations/release.md).
#
#   scripts/release.sh          prompts before it pushes
#   scripts/release.sh -y       pushes without asking
#
# Versions are YYYY.M.D without zero padding, the tag is v<version>. One
# release per day: a second one needs a manual version such as 2026.12.10.
# Uses the BSD `sed -i ''` form: releases are cut on a Mac.
set -euo pipefail

assume_yes=false
[ "${1:-}" = "-y" ] && assume_yes=true

cd "$(dirname "$0")/.."

[ "$(git rev-parse --abbrev-ref HEAD)" = "main" ] || { echo "Check out main first." >&2; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "The working directory is not clean." >&2; exit 1; }

git fetch origin main --tags
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || {
  echo "main is not at origin/main. Pull or push first." >&2
  exit 1
}

version="$(date +%Y.%-m.%-d)"
tag="v$version"
git rev-parse -q --verify "refs/tags/$tag" >/dev/null && { echo "Tag $tag exists." >&2; exit 1; }

grep -q '^## \[Unreleased\]' CHANGELOG.md || { echo "CHANGELOG.md has no Unreleased section." >&2; exit 1; }
# The section needs content before it can become a release.
awk '/^## \[Unreleased\]/{f=1;next} /^## \[/{f=0} f&&NF{found=1} END{exit !found}' CHANGELOG.md || {
  echo "The Unreleased section of CHANGELOG.md is empty." >&2
  exit 1
}

echo "Releasing $tag"

# The workspace version in [workspace.package] is the only line of the root
# Cargo.toml that starts with `version =`.
sed -i '' "s/^version = \".*\"/version = \"$version\"/" Cargo.toml
grep -q "^version = \"$version\"" Cargo.toml
cargo update --workspace --offline

# Unreleased stays on top and empty. Its content moves under the new version.
sed -i '' "s/^## \[Unreleased\]/## [Unreleased]\n\n## [$version] - $(date +%Y-%m-%d)/" CHANGELOG.md
sed -i '' "s|^\[Unreleased\]: \(.*\)/compare/.*|[Unreleased]: \1/compare/$tag...HEAD\n[$version]: \1/releases/tag/$tag|" CHANGELOG.md

git add Cargo.toml Cargo.lock CHANGELOG.md
git commit -m "🔖 release $tag"
git tag "$tag"

if ! $assume_yes; then
  read -r -p "Push main and $tag to origin? (y/n) " -n 1 reply
  echo
  [[ $reply =~ ^[Yy]$ ]] || { echo "Not pushed. Push with: git push origin main $tag"; exit 0; }
fi

git push origin main "$tag"
echo "Pushed $tag. Watch the Release workflow in GitHub Actions."
