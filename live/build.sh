#!/bin/bash
# Max Boot Live — Debian live-build. Run on Debian/Ubuntu (or in CI).
# Output: live/out/maxboot.squashfs + vmlinuz + initrd  (written to the SSD's MAXBOOT partition)
set -euo pipefail
APP_DEB="${1:-}"   # path to max-boot .deb (built inside a bookworm container) — optional for a CLI-only image
[ -n "$APP_DEB" ] && APP_DEB="$(realpath "$APP_DEB")"
SUDO=$([ "$(id -u)" = 0 ] || echo sudo)
cd "$(dirname "$0")"
$SUDO rm -rf work out; mkdir -p work out
cd work
lb config \
  --distribution bookworm --architectures amd64 \
  --binary-images iso --chroot-filesystem squashfs \
  --linux-flavours amd64 --linux-packages linux-image \
  --archive-areas "main contrib non-free non-free-firmware" \
  --apt-recommends false --firmware-chroot true \
  --bootappend-live "boot=live components quiet hostname=maxboot" \
  --debian-installer none --memtest none --win32-loader false
cp -r ../config/* config/
cat > config/package-lists/maxboot.list.chroot <<'L'
systemd-sysv dbus udev kmod
cage seatd foot
libwebkit2gtk-4.1-0 libgtk-3-0 libayatana-appindicator3-1 librsvg2-2
wimtools ntfs-3g gdisk parted dosfstools exfatprogs e2fsprogs hfsprogs
efibootmgr efivar pciutils usbutils dmidecode lshw smartmontools hdparm nvme-cli
network-manager wpasupplicant wireless-tools iw curl ca-certificates
firmware-linux firmware-linux-nonfree firmware-iwlwifi firmware-realtek firmware-atheros firmware-amd-graphics firmware-misc-nonfree intel-microcode amd64-microcode
mesa-vulkan-drivers libgl1-mesa-dri libpam-systemd
fonts-inter fonts-dejavu-core fonts-noto-core
chntpw partclone pv rsync
L
if [ -n "$APP_DEB" ]; then mkdir -p config/packages.chroot && cp "$APP_DEB" config/packages.chroot/; fi
# rules + cli
mkdir -p config/includes.chroot/opt/maxboot
cp -r ../../rules config/includes.chroot/opt/maxboot/
if [ -f ../../target/release/maxefi ]; then cp ../../target/release/maxefi config/includes.chroot/usr/local/bin/maxefi; fi
# Only bootstrap + chroot stages; we squash the rootfs ourselves (no ISO needed)
$SUDO lb bootstrap 2>&1 | tail -5
$SUDO lb chroot 2>&1 | tail -20
$SUDO mksquashfs chroot ../out/maxboot.squashfs -comp xz -b 1M -noappend -wildcards \
  -e 'boot/vmlinuz*' 'boot/initrd*' 'proc/*' 'sys/*' 'dev/*' 'run/*' 'tmp/*' 'var/cache/apt/archives/*.deb'
$SUDO cp chroot/boot/vmlinuz-* ../out/vmlinuz; $SUDO cp chroot/boot/initrd.img-* ../out/initrd.img
$SUDO chown -R "$(id -u):$(id -g)" ../out
SZ=$(stat -c%s ../out/maxboot.squashfs); [ "$SZ" -lt 4294967295 ] || { echo "✗ squashfs > 4 GiB (FAT32 limiti)"; exit 1; }
ls -la ../out
