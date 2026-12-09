#!/bin/bash
# Max EFI — dev rejim (hot reload)
cd "$(dirname "$0")"
[ -d node_modules ] || npm install
[ -f src-tauri/icons/icon.icns ] || npx tauri icon src-tauri/icons/icon.png >/dev/null
npx tauri dev
