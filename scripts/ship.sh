#!/bin/sh
# Commit the bff-render extraction + web parity batch, in atomic pieces.
set -e
git add .gitignore
git rm -r --cached .tmp-imp -q 2>/dev/null || true
git commit -q -m "chore: ignore scratch dirs, drop stray .tmp-imp entry" || true

git add Cargo.toml Cargo.lock crates/bff-render crates/bff-dash/Cargo.toml crates/bff-dash/src/main.rs
git commit -q -m "refactor: extract shared egui renderer (bff-render); dash uses it

The native dashboard and the wasm demo had diverged twice (a dropped
bounds check trapped on wasm). Both now draw from one crate."

git add crates/bff-web site
git commit -q -m "feat(web): dashboard parity in wasm

Live+Spatial soups, Experiment settings, close-up + dominant genome
sidebar, four labelled charts with first-life marker, legend, status,
zoom, help window. Replay stays native-only (no filesystem in browser).
Fixes: Instant::now() trap on wasm, grid stride bounds check."

git tag -f v0.2.0 -m "v0.2.0: shared renderer, web parity"
echo "committed + tagged v0.2.0; now: git push && git push --tags"
