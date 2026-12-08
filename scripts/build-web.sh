#!/bin/sh
# Build the browser demo and emit site/ for github.io.
set -e
cd "$(dirname "$0")/.."
. ./env.sh
cargo build -p bff-web --release --target wasm32-unknown-unknown
wasm-bindgen target/wasm32-unknown-unknown/release/bff-web.wasm \
  --target web --out-dir site
echo "site/ ready — serve with: python3 -m http.server -d site 8080"
