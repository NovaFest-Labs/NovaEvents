#!/usr/bin/env bash

# Shared helpers for NovaEvents shell scripts.

read_contract_version() {
    local manifest="${1:-Cargo.toml}"
    local version

    if ! command -v python3 >/dev/null 2>&1; then
        printf 'python3 is required to read %s safely\n' "$manifest" >&2
        return 1
    fi

    if ! version="$(python3 - "$manifest" <<'PY'
import sys
import tomllib

with open(sys.argv[1], "rb") as manifest:
    package = tomllib.load(manifest).get("package")

if not package or not isinstance(package.get("version"), str):
    raise SystemExit("Cargo manifest does not contain a package version")
print(package["version"])
PY
    )"; then
        return 1
    fi

    printf '%s' "$version"
}
