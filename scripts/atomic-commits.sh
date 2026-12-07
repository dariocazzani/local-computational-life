#!/bin/sh
# Atomic commits for the computational-life replication.
# Run from anywhere:  sh scripts/atomic-commits.sh
set -e
cd "$(dirname "$0")/.."

C() { # <message> <paths...>
  msg="$1"; shift
  git add -- "$@"
  git commit -q -m "$msg" -- "$@"
  echo "ok: $msg"
}

C "chore: repo scaffolding, repo-local toolchain, env script" \
  env.sh .gitignore PLAN.md

C "feat(core): BFF interpreter, SplitMix64 RNG, tracer tokens, metrics, primordial soup and spatial toroidal soup (faithful cubff port, 13 tests)" \
  crates/bff-core Cargo.toml

C "feat(cli): run / spatial / sweep subcommands with JSONL metrics and snapshots" \
  crates/bff-cli

C "feat(dash): live / spatial / replay dashboard with emergence visuals and settings panel" \
  crates/bff-dash

C "docs: README with paper reference, formulas, results; GitHub Actions CI" \
  README.md .github

git tag -f v0.1.0
echo "ok: tagged v0.1.0"
git log --oneline
