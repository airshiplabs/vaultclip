#!/bin/bash
# Run on macOS with Xcode. No certificate or keychain access is needed.
set -euo pipefail
cd "$(dirname "$0")/.."

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
app="$tmp/Signing Fixture.app"
executable="$app/Contents/MacOS/Fixture"

check_result() {
    local status=0
    scripts/verify-code-signing.sh "$app" >"$tmp/report" || status=$?
    if [ "$status" -ne "$1" ] || ! grep -Fq "$2" "$tmp/report"; then
        cat "$tmp/report"
        echo "Expected exit $1 and '$2'" >&2
        exit 1
    fi
}

check_result 2 "VaultClip.app not found"

mkdir -p "$app/Contents/MacOS"
plist="$app/Contents/Info.plist"
plutil -create xml1 "$plist"
plutil -insert CFBundleIdentifier -string com.example.SigningFixture "$plist"
plutil -insert CFBundleExecutable -string Fixture "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
# Compile a disposable app so the test exercises the macOS signing tools.
echo 'print("VaultClip signing fixture")' > "$tmp/Fixture.swift"
xcrun swift-format lint --strict --recursive . "$tmp/Fixture.swift"
xcrun swiftc -strict-concurrency=complete -warnings-as-errors "$tmp/Fixture.swift" -o "$executable"

plutil -create xml1 "$tmp/entitlements.plist"
plutil -insert 'com\.apple\.security\.app-sandbox' -bool false "$tmp/entitlements.plist"
codesign --force --sign - --options runtime --entitlements "$tmp/entitlements.plist" "$app"
check_result 1 "App Sandbox NOT enabled"
grep -Fq "Code signature is valid" "$tmp/report"

plutil -replace 'com\.apple\.security\.app-sandbox' -bool true "$tmp/entitlements.plist"
codesign --force --sign - --options runtime --entitlements "$tmp/entitlements.plist" "$app"
check_result 0 "App Sandbox is enabled"
grep -Fq "Hardened Runtime is enabled" "$tmp/report"

printf 'changed' >> "$executable"
check_result 1 "Code signature verification failed"
