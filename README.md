# Max EFI

OpenCore EFI builder for Hackintosh — scans the PC, picks kexts/SSDTs/quirks from a
rules database, downloads the latest releases, generates and validates `config.plist`,
and writes a ready `EFI/` folder with an HTML report and BIOS checklist.

Targets Intel Sandy Bridge → Comet Lake (and AMD Ryzen), macOS 10.15 Catalina → 26 Tahoe
(root patches noted where Apple dropped the hardware).

## Parts

| Folder | What |
|---|---|
| `rules/` | The brain: `cpu.json`, `gpu.json`, `audio.json`, `net.json`, `ssdt.json`, `kexts.json` |
| `core/` | Rust library + `maxefi` CLI (scan / plan / build / prefetch). Runs on Linux (Live USB) and macOS |
| `src-tauri/` + `src/` | Tauri 2 desktop app (macOS / Linux) |

## Build the app (Mac)

```
./Build.command        # → /Applications/Max EFI.app
./Dev.command          # hot-reload dev mode
```

Requires Rust (rustup.rs) and Node (brew install node).

## CLI

```
cargo build --release -p maxefi-core
./target/release/maxefi scan -o MaxEFI-profile.json      # on the target PC (Linux live)
./target/release/maxefi plan -p MaxEFI-profile.json --macos 26
./target/release/maxefi build -p MaxEFI-profile.json --macos 26 -o ./out
./target/release/maxefi prefetch                          # fill the cache for offline use
```

Rules location: `MAXEFI_RULES=/path/to/rules`; cache: `MAXEFI_CACHE=…` (default `~/Library/Caches/MaxEFI`).

## Status

- [x] Hardware scan (Linux sysfs, macOS ioreg), portable profile JSON
- [x] Rules engine: CPU gen, iGPU/dGPU, audio layout, Ethernet/Wi-Fi/BT, storage, macOS options, compat %
- [x] EFI build: OpenCore + OcBinaryData + kexts + SSDTs, config.plist from Sample.plist, macserial, ocvalidate, report
- [ ] Live USB image (Alpine + maxefi + cache)
- [ ] USB installer (macrecovery / createinstallmedia)
- [ ] Post-install: root patches (OCLP), EFI → disk, update guard
- [ ] Boot log analyzer, QEMU boot test
