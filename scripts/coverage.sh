#!/usr/bin/env bash
# Runs the Rust core and UI unit suites with coverage and writes ONE merged
# lcov report at coverage/lcov.info, the file the coverage gate reads.
set -euo pipefail
cd "$(dirname "$0")/.."
rm -rf coverage
mkdir -p coverage
cargo llvm-cov --package quickbar-core --lcov --output-path coverage/rust.info
npx vitest run --coverage
cat coverage/rust.info coverage/ui/lcov.info > coverage/lcov.info
echo "coverage report: coverage/lcov.info"
