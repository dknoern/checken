#!/bin/bash
# Sets the version Checken is built with, for the GitHub build (it changes
# Cargo.toml and Cargo.lock in the build's own checkout; nothing is committed).
#
#   Version tag v1.2.3      → 1.2.3
#   Any other build         → <major>.<minor> from Cargo.toml + the build number,
#                             e.g. 0.1.57 for GitHub's 57th run of the workflow
#
# Everything that names the version reads Cargo.toml (the app itself, the Mac
# app's Info.plist, the .dmg/.exe/.deb/.tar.gz names, the Windows uninstall
# entry, the website's downloads.json), so they all agree.
#
#   ./scripts/set-version.sh            (uses GITHUB_REF and GITHUB_RUN_NUMBER)
#   ./scripts/set-version.sh 57         (a build number by hand)
set -euo pipefail
cd "$(dirname "$0")/.."

base="$(grep -m1 '^version' Cargo.toml | sed -E 's/version *= *"([^"]+)"/\1/')"
if [[ "${GITHUB_REF:-}" == refs/tags/v* ]]; then
  version="${GITHUB_REF#refs/tags/v}"
else
  number="${1:-${GITHUB_RUN_NUMBER:-0}}"
  version="$(echo "$base" | cut -d. -f1,2).$number"
fi
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]]; then
  echo "Not a version Cargo accepts: $version" >&2
  exit 1
fi

# The first version line in Cargo.toml is the package's; in Cargo.lock, the
# entry right after name = "checken".
perl -0pi -e 's/^version\s*=\s*"[^"]*"/version = "'"$version"'"/m' Cargo.toml
perl -0pi -e 's/(name = "checken"\nversion = )"[^"]*"/${1}"'"$version"'"/' Cargo.lock

echo "Checken version $version (was $base)"
if [ -n "${GITHUB_ENV:-}" ]; then
  echo "CHECKEN_VERSION=$version" >> "$GITHUB_ENV"
fi
