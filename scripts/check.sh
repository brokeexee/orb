#!/usr/bin/env sh
# Everything CI runs, in the same order. Run from anywhere inside the repository.
set -eu
cd "$(dirname "$0")/.."

echo "== format"
cargo fmt --all -- --check

echo "== lint"
cargo clippy --workspace --all-targets -- -D warnings

echo "== test"
cargo test --workspace

echo "== cross-check"
python3 analysis/crosscheck.py 2>/dev/null || python analysis/crosscheck.py
python3 analysis/audit_check.py 2>/dev/null || python analysis/audit_check.py

echo "== data is current"
cargo run --quiet --package orb-cli -- export | diff --strip-trailing-cr - data/reference-cluster.csv

echo "all checks passed"
