#!/bin/bash
# Run from any directory on macOS with Xcode, ShellCheck and zizmor installed.
set -euo pipefail
cd "$(dirname "$0")/.."

for script in scripts/*.sh tests/*.sh .githooks/pre-commit; do
    bash -n "$script"
    shellcheck "$script"
done

if command -v actionlint >/dev/null; then
    actionlint
fi

tests/zizmor.sh
bash scripts/test-verify-code-signing.sh
tests/signing.sh
echo "Signing checks passed"
