#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
app="$tmp/VaultClip.app"
mkdir -p "$app/Contents/_CodeSignature"
touch "$app/Contents/Info.plist"

# The unsigned fixture has two present paths and no executable.
result=0
bash scripts/verify-code-signing.sh "$app" >"$tmp/report" || result=$?
cat "$tmp/report"
test "$result" -eq 1
grep -q 'Info.plist present' "$tmp/report"
grep -q 'Code signature directory present' "$tmp/report"
grep -q 'Summary' "$tmp/report"
grep -Eq 'Passed:.* 2$' "$tmp/report"
grep -Eq 'Failed:.* 2$' "$tmp/report"
