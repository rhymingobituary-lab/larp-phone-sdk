#!/usr/bin/env bash
# Builds the Windows DLLs. Development logging (which voice lines people say, what they carry, the
# parts of owned vehicles) is on; "./build-local.sh release" leaves it out, as in published builds.
set -euo pipefail
cd "$(dirname "$0")"
features=(--features career-garage/dev-log,walkin-dealers/dev-log)
[ "${1:-}" = release ] && features=()
nice -n 19 cargo build --offline --release --target x86_64-pc-windows-msvc --workspace "${features[@]}"
