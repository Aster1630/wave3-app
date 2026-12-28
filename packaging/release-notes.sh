#!/usr/bin/env bash
# Prints the changelog of one version, for its release on GitHub.
# Usage: packaging/release-notes.sh v0.0.1
# Fails if the tag, Cargo.toml and CHANGELOG.md don't agree.
set -euo pipefail
cd "$(dirname "$0")/.."

version=${1#v}
stop() { echo "release-notes: $1" >&2; exit 1; }

grep -qxF "version = \"$version\"" Cargo.toml || stop "Cargo.toml isn't at version $version"
notes=$(awk -v version="$version" '/^## /{here = ($2 == version); next} here' CHANGELOG.md)
[ -n "$notes" ] || stop "CHANGELOG.md has nothing about $version"
if grep -qi 'not released yet' <<< "$notes"; then
    stop "CHANGELOG.md still says $version isn't released yet"
fi
sed '/./,$!d' <<< "$notes"
