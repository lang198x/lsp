#!/usr/bin/env bash
# Run from the repository root on Linux with an X display.
set -eu
: "${CODE:?absolute path to VS Code executable}"
: "${AMOS_EXTENSION:?path to the AMOS editors/vscode directory}"
export LANG198X_LSP="$PWD/target/debug/lang198x-lsp"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export LANG198X_SMOKE_DIR="$tmp"
mkdir -p "$tmp/data/User" "$tmp/extensions"
cp -R "$AMOS_EXTENSION" "$tmp/extensions/lang198x.lang198x-amos-0.3.1"
echo '{"lang198x.associations":{".ca65":"ca65:6502",".ab3":"amiblitz-3.15.0",".asm":"pasmonext-0.1.3"}}' > "$tmp/data/User/settings.json"
timeout 120 "$CODE" --disable-gpu --no-sandbox --disable-updates --skip-welcome \
  --user-data-dir="$tmp/data" --extensions-dir="$tmp/extensions" \
  --extensionDevelopmentPath="$PWD/clients" --extensionTestsPath="$PWD/clients/smoke.js"
test -s "$tmp/passed"
echo "VS Code $(cat "$tmp/passed") passed AMOS, Blitz, Z80 and ca65"
