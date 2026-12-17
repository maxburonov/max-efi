#!/bin/bash
# Max EFI — Mac'da yig'ish. Ikki marta bosing yoki: ./Build.command
cd "$(dirname "$0")"
set -e
command -v cargo >/dev/null || { echo "Rust yo'q: https://rustup.rs"; exit 1; }
command -v npm >/dev/null || { echo "Node yo'q: brew install node"; exit 1; }
[ -d node_modules ] || npm install
[ -f src-tauri/icons/icon.icns ] || npx tauri icon src-tauri/icons/icon.png >/dev/null
npx tauri build --bundles app 2>&1 | tail -5
APP="target/release/bundle/macos/Max EFI.app"
if [ -d "$APP" ]; then
  rm -rf "/Applications/Max EFI.app"; cp -R "$APP" /Applications/
  echo; echo "✓ /Applications/Max EFI.app"; open "/Applications/Max EFI.app"
else
  echo "✗ build xato — yuqoridagi log'ga qarang"
fi
