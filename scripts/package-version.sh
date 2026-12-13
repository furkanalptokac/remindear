#!/bin/sh
set -eu

# Only pass a version to packaging tools, never an arbitrary Git ref.
tag=${RELEASE_TAG:-}
version=${tag#v}
if printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z][0-9A-Za-z.-]*)?$'; then
    printf '%s\n' "$version"
else
    awk -F '"' '/^version = / { print $2; exit }' Cargo.toml
fi
