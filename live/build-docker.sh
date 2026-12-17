#!/bin/bash
# Max Boot Live — Mac'da Docker orqali yig'ish (GitHub Actions o'rniga).
# Kerak: Docker Desktop. Natija: live/out/ (squashfs, vmlinuz, initrd, BOOTX64.EFI) + target/release/maxefi + .deb
set -euo pipefail
cd "$(dirname "$0")/.."
docker run --rm --privileged --platform linux/amd64 -v "$PWD":/src -w /src debian:bookworm bash -c '
set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq && apt-get install -y -qq curl build-essential pkg-config libssl-dev git live-build debootstrap squashfs-tools grub-efi-amd64-bin grub-common \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf file >/dev/null
curl -fsSL https://sh.rustup.rs | sh -s -- -y -q; . $HOME/.cargo/env
curl -fsSL https://deb.nodesource.com/setup_22.x | bash - >/dev/null && apt-get install -y -qq nodejs >/dev/null
cargo build --release -p maxefi-core
npm ci --silent && npx tauri icon src-tauri/icons/icon.png >/dev/null && npx tauri build --bundles deb
printf "search --no-floppy --file /EFI/BOOT/grub.cfg --set=root\nconfigfile /EFI/BOOT/grub.cfg\n" > /tmp/embed.cfg
grub-mkstandalone -O x86_64-efi -o live/efi/BOOTX64.EFI --modules="part_gpt fat ext2 hfsplus exfat chain search search_label search_fs_file normal configfile linux gfxterm gfxmenu png font loadenv echo test halt reboot efifwsetup all_video" "boot/grub/grub.cfg=/tmp/embed.cfg"
live/build.sh "$(ls target/release/bundle/deb/*.deb | head -1)"
cp live/efi/BOOTX64.EFI live/efi/grub.cfg live/out/
'
echo; echo "✓ live/out:"; ls -la live/out
echo "Endi: ./ssd/prepare-ssd.sh /dev/diskN \"$PWD\" 2"
