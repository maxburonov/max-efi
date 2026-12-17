# Max Boot

Bootable SSD toolkit, personal use. Boot any PC from the SSD → it scans the hardware
and shows **what can be installed here**: Windows 7/10/11 from your own ISOs (applied
straight to disk, no Setup wizard) and macOS via a per-PC OpenCore EFI (Max EFI module).

| Part | What |
|---|---|
| `rules/` | Rules DB: CPU gens, GPUs, audio codecs, network, SSDTs, kext sources, Windows compat |
| `core/` | Rust lib + `maxefi` CLI — scan, plan, EFI build, Windows install, overview |
| `src/`, `src-tauri/` | Tauri 2 app: Live mode (Linux kiosk) and Mac mode (profile → EFI) |
| `live/` | Debian live-build config, GRUB menu, `build.sh` |
| `ssd/prepare-ssd.sh` | Mac: partition + fill the SSD |
| `.github/workflows/live.yml` | CI: builds CLI, .deb, GRUB loader, live squashfs → artifact `maxboot-live` |

## SSD layout
EFI (grub menu + OpenCore) · MAXBOOT 3 GB FAT32 (Linux live) · Install macOS × N (JHFS+, createinstallmedia) · MAXDATA exFAT (`ISO/`, `Drivers/`, `Images/`, `MaxBoot/cache`)

## Flow
1. GitHub Actions → download `maxboot-live` artifact
2. Mac: `./ssd/prepare-ssd.sh /dev/diskN ~/Downloads/maxboot-live 2`, drop ISOs into `MAXDATA/ISO`, run `createinstallmedia` onto the Install volumes
3. Boot PC from SSD → **Max Boot** → table → Install Windows / Build EFI → reboot → grub menu shows macOS installer via OpenCore

## Windows install pipeline (Linux, root)
GPT (EFI 1G · MSR · NTFS) → `wimlib-imagex apply` → `unattend.xml` + `SetupComplete.cmd` + drivers → ESP stage-2 (ISO `bootx64.efi` + BCD + `boot.wim` with injected `startnet.cmd`) → `efibootmgr` → reboot → WinPE runs `bcdboot`/`dism`, cleans up → Windows OOBE skipped → desktop.

## Dev
```
cargo build --release -p maxefi-core      # CLI
./Build.command                            # Mac app
MAXEFI_RULES=rules ./target/release/maxefi overview -p tests/haswell.json --iso-dir /path/ISO
```
