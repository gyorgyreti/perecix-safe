#!/usr/bin/env bash
# Build only the drive fixture and native host. Never install an app or export a package.
set -euo pipefail
[[ $(uname -s) == Darwin ]]
if [[ -n ${PERECIX_BUILD:-} ]]; then
  T=$PERECIX_BUILD
  export CARGO_HOME="$T/cargo" RUSTUP_HOME="$T/rustup" npm_config_cache="$T/npm"
  export PATH="$CARGO_HOME/bin:$PATH"
  for node in "$HOME"/.nvm/versions/node/v*/bin; do
    if [[ -x "$node/node" ]]; then PATH="$node:$PATH"; fi
  done
  cache="$T/perecix-safe/chrome-drive"
  mkdir -p "$cache"
  ln -s "$cache" target
fi
export CARGO_PROFILE_DEV_DEBUG=0 CI=true
(cd app && npm ci --prefer-offline --no-audit --no-fund && npm run build)
node app/scripts/build-bridge.mjs
cargo build --locked -p george-safe --features drive,tauri/custom-protocol
python3 -B app/test/chrome.py target/debug
