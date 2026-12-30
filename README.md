# Max EFI

OpenCore EFI builder for Hackintosh, Windows-first. Run it on the PC that will become the
Hackintosh: it scans the hardware (WMI/PnP), builds the EFI and writes a bootable USB stick
with macOS Recovery downloaded from Apple (or only the EFI onto a stick that already has a
`createinstallmedia` installer). It scans the PC, picks kexts / SSDTs / quirks / SMBIOS
from a rules database (Dortania conventions), downloads the latest releases, generates and
validates `config.plist`, and writes a ready `EFI/` folder with an HTML report and BIOS checklist.

Targets Intel Sandy Bridge → Comet Lake and AMD Ryzen; macOS 10.15 Catalina → 26 Tahoe
(root-patch needs are flagged per version).

| Folder | What |
|---|---|
| `rules/` | Rules DB: `cpu.json`, `gpu.json`, `audio.json`, `net.json`, `ssdt.json`, `kexts.json` |
| `core/` | Rust lib + `maxefi` CLI: scan / plan / build / usb / recovery |
| `src/`, `src-tauri/` | Tauri 2 desktop app |
| `tests/` | Hardware profiles used by unit tests |

## Build
```
Build-Windows.bat                                 # Windows: installs Rust/Node/C++ tools once, builds the installer to the Desktop
./Build.command                                   # Mac app → /Applications
cargo build --release -p maxefi-core              # CLI
cargo test -p maxefi-core                         # rules regression tests
```

## CLI
```
maxefi scan -o profile.json
maxefi plan  -p profile.json --macos 13
maxefi build -p profile.json --macos 13 -o ./out
maxefi usb                                         # Windows: USB sticks that may be written
maxefi recovery 13 -o E:\                         # download + verify BaseSystem.dmg
```

## USB writing (Windows, runs as administrator)
The .exe asks for administrator rights (diskpart). For `npx tauri dev` use an elevated terminal, otherwise Windows returns error 740.

- Full: `diskpart` clean → GPT → 4 GB FAT32 `MAXEFI` → `EFI/` + `com.apple.recovery.boot/`.
  Recovery is downloaded and SHA-256-verified against Apple's chunklist *before* the stick is erased.
- EFI only: the stick's GPT EFI partition gets a temporary drive letter, `EFI/` is replaced, nothing else is touched.
- Only USB/SD disks that are neither boot nor system disks are listed, and the disk is re-checked right before writing.

## Card images
Own images for the macOS cards: put `1015.jpg`, `11.jpg` … `26.jpg` into
`%APPDATA%\MaxEFI\Backgrounds` (menu: language ▸ own images) and reopen the app.
`MAXEFI_RULES` = rules folder, `MAXEFI_CACHE` = download cache.

## Agar macOS yuklanmasa

- **Nega yuklanmadi?** sahifasi fleşkadagi `opencore-….txt` (OpenCore jurnali) va `panic-….txt` (macOS xatosi) fayllarini topadi, qaysi bosqiçda töxtaganini körsatadi va sababni aytadi. Köp sabablar uçun bir tugma bilan tuzatiş bor (Secure Boot, xotira sozlamalari, boot-args, kextlar) — keyin EFI qayta yiğiladi.
- Jurnal batafsil rejimda yoziladi: bu rejimda OpenCoreʼning DEBUG versiyasi olinadi.
- Max EFIʼning öz jurnali: `%LOCALAPPDATA%\MaxEFI Logs\maxefi.log` — har bir tekşiruv, yiğiş, fleşkaga yoziş va xato. «Yordam» sahifasidan nusxalaş mumkin.
