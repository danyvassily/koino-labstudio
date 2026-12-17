#!/bin/zsh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "=== 1/3 Rust unit tests ==="
(cd "$ROOT/daemon" && cargo test)

echo "=== 2/3 Swift 6 unit tests ==="
mkdir -p "$ROOT/dist/staging"
TEST_BIN="$ROOT/dist/staging/AppUnitTests"
SWIFT_SRCS=()
while IFS= read -r line; do
  if [[ "$(basename "$line")" != "App.swift" ]]; then
    SWIFT_SRCS+=("$line")
  fi
done < <(find "$ROOT/app/Sources" -maxdepth 1 -name '*.swift' | LC_ALL=C sort)

swiftc -O -parse-as-library -swift-version 6 \
  -framework SwiftUI -framework AppKit -framework Foundation -framework UniformTypeIdentifiers \
  -framework Security \
  "${SWIFT_SRCS[@]}" \
  "$ROOT/app/Tests/AppUnitTests.swift" \
  -o "$TEST_BIN"

"$TEST_BIN"

echo "=== 3/3 Open-source hygiene audit (secrets & personal paths) ==="
if grep -rnE "Hermes-Qwen-Colab-prive|hermes-qwen|/Users/[A-Za-z0-9_.-]+|ghp_[A-Za-z0-9]{15,}|gho_[A-Za-z0-9]{15,}|hf_[A-Za-z0-9]{15,}|sk-[A-Za-z0-9]{20,}|AIza[0-9A-Za-z_-]{20,}" \
    app/ daemon/src/ scripts/build.sh scripts/package_dmg.sh scripts/make_icns.swift README.md README.fr.md 2>/dev/null | grep -v "hf_dummy_unit_test"; then
  echo "HYGIENE_AUDIT_FAILED" >&2
  exit 1
fi
echo "HYGIENE_AUDIT_OK"
echo "ALL_TESTS_OK"
