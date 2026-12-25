#!/usr/bin/env bash
#MISE description="Run Rust test suite"
set -euo pipefail

export RUST_LOG="${RUST_LOG:-info}" RUST_BACKTRACE="${RUST_BACKTRACE:-1}"
status=0
cargo test --no-fail-fast --release --no-default-features -p html-to-markdown-rs || status=$?
cargo test --no-fail-fast --release --workspace --exclude html-to-markdown-py --exclude html-to-markdown-php || status=$?
exit "$status"
