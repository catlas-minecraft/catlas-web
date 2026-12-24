#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
profile=${1:-dev}
out="$profile"
if [ "$profile" = dev ]; then out=debug; fi
cargo build --locked -p catlas-app --target wasm32-unknown-unknown --profile "$profile"
wasm-bindgen --target web --out-dir web/pkg "target/wasm32-unknown-unknown/$out/catlas_app.wasm"
