# Source this to use the repo-local Rust toolchain (installed via brew rustup).
# Usage:  . ./env.sh
if [ -n "${BASH_SOURCE[0]:-}" ]; then
  HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
elif [ -n "${ZSH_VERSION:-}" ] && [ -n "${funcstack[2]:-}" ]; then
  HERE=$(cd "$(dirname "${funcstack[2]}")" && pwd)
elif [ -n "${ZSH_VERSION:-}" ]; then
  HERE=$(cd "$(dirname "${(%):-%x}")" && pwd)
else
  HERE=$(cd "$(dirname "$0")" && pwd)
fi
export RUSTUP_HOME="$HERE/.rustup"
export CARGO_HOME="$HERE/.cargo"
export PATH="/opt/homebrew/opt/rustup/bin:$HERE/.cargo/bin:$PATH"
