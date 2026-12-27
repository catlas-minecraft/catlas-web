#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/../../.."
profile="gpui-${1:-dev}"
if [ "$#" -gt 0 ]; then shift; fi
target=wasm32-unknown-unknown
cargo build --locked -p catlas-app --target "$target" --profile "$profile"
wasm-bindgen "$@" --target web --out-dir packages/gpui/web/pkg \
  "${CARGO_TARGET_DIR:-target}/$target/$profile/catlas_app.wasm"

if [ "$profile" = gpui-production ]; then
  node packages/gpui/scripts/optimize-wasm.mjs \
    packages/gpui/web/pkg/catlas_app_bg.wasm \
    "${CARGO_TARGET_DIR:-target}/$target/$profile"
fi
