#!/bin/bash
# Run from any directory on macOS with Xcode and ShellCheck installed.
set -euo pipefail
cd "$(dirname "$0")/.."

for script in scripts/*.sh tests/*.sh; do
    bash -n "$script"
    shellcheck "$script"
done

if command -v actionlint >/dev/null; then
    actionlint
fi

bash scripts/test-verify-code-signing.sh
tests/signing.sh
echo "Signing checks passed"
