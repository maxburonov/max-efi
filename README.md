# Max EFI

OpenCore EFI builder for Hackintosh. Scans the PC, picks kexts / SSDTs / quirks / SMBIOS
from a rules database (Dortania conventions), downloads the latest releases, generates and
validates `config.plist`, and writes a ready `EFI/` folder with an HTML report and BIOS checklist.

Targets Intel Sandy Bridge → Comet Lake and AMD Ryzen; macOS 10.15 Catalina → 26 Tahoe
(root-patch needs are flagged per version).

| Folder | What |
|---|---|
| `rules/` | Rules DB: `cpu.json`, `gpu.json`, `audio.json`, `net.json`, `ssdt.json`, `kexts.json` |
| `core/` | Rust lib + `maxefi` CLI: scan / plan / build / prefetch |
| `src/`, `src-tauri/` | Tauri 2 desktop app |
| `tests/` | Hardware profiles used by unit tests |

## Build
```
./Build.command                                   # Mac app → /Applications
cargo build --release -p maxefi-core              # CLI
cargo test -p maxefi-core                         # rules regression tests
```

## CLI
```
maxefi scan -o profile.json
maxefi plan  -p profile.json --macos 13
maxefi build -p profile.json --macos 13 -o ./out
```
`MAXEFI_RULES` = rules folder, `MAXEFI_CACHE` = download cache.
