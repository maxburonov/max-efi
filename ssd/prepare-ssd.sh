#!/bin/bash
# Max Boot — Mac'da SSD'ni tayyorlash.
#   ./ssd/prepare-ssd.sh /dev/disk4 ~/Downloads/maxboot-live [macOS o'rnatgichlar soni, default 2]
# Bo'limlar: EFI (avto, grub + OpenCore) · MAXBOOT 4 GB FAT32 · Install macOS N × 20 GB JHFS+ (default 0) · MAXDATA exFAT (qolgan)
set -euo pipefail
DISK="${1:?disk kerak, masalan /dev/disk4}"; LIVE="${2:?maxboot-live papkasi (CI artefakti)}"; NMAC="${3:-0}"
SQ=""; for f in "$LIVE"/live/out/maxboot.squashfs "$LIVE"/out/maxboot.squashfs "$LIVE"/maxboot.squashfs; do [ -f "$f" ] && { SQ=$f; break; }; done
[ -n "$SQ" ] || { echo "✗ maxboot.squashfs topilmadi: $LIVE"; exit 1; }
OUT=$(dirname "$SQ")
GRUB=""; for f in "$LIVE"/live/efi/BOOTX64.EFI "$LIVE"/live/out/BOOTX64.EFI "$LIVE"/out/BOOTX64.EFI "$LIVE"/BOOTX64.EFI; do [ -f "$f" ] && { GRUB=$f; break; }; done
[ -n "$GRUB" ] || { echo "✗ BOOTX64.EFI topilmadi (GRUB yuklovchi)"; exit 1; }
CFG=""; for f in "$LIVE"/live/efi/grub.cfg "$LIVE"/out/grub.cfg "$LIVE"/grub.cfg; do [ -f "$f" ] && { CFG=$f; break; }; done
[ -n "$CFG" ] || { echo "✗ grub.cfg topilmadi"; exit 1; }
[ "$(stat -f%z "$SQ")" -lt 4294967295 ] || { echo "✗ squashfs 4 GiB dan katta — FAT32 ga sig'maydi"; exit 1; }
echo "⚠ $DISK dagi HAMMA maʼlumot oʻchadi:"; diskutil info "$DISK" | grep -E "Device / Media Name|Disk Size" ; read -p "Davom etish? (yes) " a; [ "$a" = "yes" ] || exit 1

PARTS=(GPT "MS-DOS FAT32" MAXBOOT 4G)
for i in $(seq 1 "$NMAC"); do PARTS+=("Journaled HFS+" "Install macOS $i" 20G); done
PARTS+=(ExFAT MAXDATA R)
diskutil partitionDisk "$DISK" "${PARTS[@]}"

# Live files
MB=$(diskutil info MAXBOOT | awk -F': *' '/Mount Point/{print $2}')
mkdir -p "$MB/live" && cp "$OUT/maxboot.squashfs" "$MB/live/filesystem.squashfs" && cp "$OUT/vmlinuz" "$OUT/initrd.img" "$MB/live/"
# EFI: grub (menu) — OpenCore is written here by Max Boot per PC
diskutil mount "${DISK}s1" >/dev/null; EFI=$(diskutil info "${DISK}s1" | awk -F': *' '/Mount Point/{print $2}')
mkdir -p "$EFI/EFI/BOOT" && cp "$CFG" "$EFI/EFI/BOOT/grub.cfg" && cp "$GRUB" "$EFI/EFI/BOOT/BOOTX64.EFI"
# DATA layout
DATA=$(diskutil info MAXDATA | awk -F': *' '/Mount Point/{print $2}')
mkdir -p "$DATA/ISO" "$DATA/Drivers" "$DATA/MaxBoot/cache" "$DATA/Images"
# Kext/OpenCore keshi — Live rejimda internetsiz EFI yig'ish uchun
if [ -x "$LIVE/maxefi-mac" ] || command -v maxefi >/dev/null; then
  BIN=$([ -x "$LIVE/maxefi-mac" ] && echo "$LIVE/maxefi-mac" || command -v maxefi)
  echo "Kext keshi yuklanmoqda → $DATA/MaxBoot/cache …"
  MAXEFI_RULES="$(dirname "$0")/../rules" MAXEFI_CACHE="$DATA/MaxBoot/cache" "$BIN" prefetch || echo "! prefetch xato — Live rejimda internet kerak bo'ladi"
else
  echo "! maxefi (Mac) topilmadi — kesh to'ldirilmadi. Yig'ish: cargo build --release -p maxefi-core; keyin: MAXEFI_CACHE=$DATA/MaxBoot/cache target/release/maxefi prefetch"
fi
echo
echo "✓ SSD tayyor."
echo "  Windows ISO'larni → $DATA/ISO"
echo "  Driverlar (inf papkalar) → $DATA/Drivers"
echo "  macOS oʻrnatgich: sudo /Applications/Install\\ macOS\\ Ventura.app/Contents/Resources/createinstallmedia --volume \"/Volumes/Install macOS 1\""
