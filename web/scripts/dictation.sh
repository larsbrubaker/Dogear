#!/bin/bash
# Keep the speech engine off the UI thread. Only the worker needs SIMD.
set -euo pipefail
cd "$(dirname "$0")/../.."
RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+simd128" \
  wasm-pack build dogear-dictation --release --target web --out-name agg_gui_whistle_worker \
    --out-dir ../web/public/whistle --no-typescript ${DOGEAR_PACK_FLAGS:-} -- --locked
cp ../agg-gui/agg-gui-whistle/web/{worker,capture-worklet}.js web/public/whistle/
