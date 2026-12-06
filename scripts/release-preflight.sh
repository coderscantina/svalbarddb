#!/usr/bin/env bash
# Fail a tag build before anything builds when a signing or publishing secret
# is missing. The Release workflow runs it in its first job with the secrets
# in the environment.
set -euo pipefail

required=(
  APPLE_CERTIFICATE_P12 APPLE_CERTIFICATE_PASSWORD APPLE_SIGN_IDENTITY
  APPLE_ID APPLE_TEAM_ID APPLE_APP_PASSWORD CLOUD_DISPATCH_TOKEN
)

missing=()
for name in "${required[@]}"; do
  [ -n "${!name:-}" ] || missing+=("$name")
done

if [ "${#missing[@]}" -gt 0 ]; then
  message="A release needs every signing and publishing secret. Missing: ${missing[*]}. See docs/operations/release.md."
  if [ -n "${GITHUB_ACTIONS:-}" ]; then
    echo "::error::$message"
  else
    echo "$message" >&2
  fi
  exit 1
fi
echo "All release secrets are set."
