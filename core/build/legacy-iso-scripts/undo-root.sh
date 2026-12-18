#!/bin/bash
set -euo pipefail
B=/var/backups/typhon-apply
ln -sfn ../usr/lib/os-release /etc/os-release
rm -f /etc/default/grub.d/99-typhon-efi.cfg
cp "$B/greeter.dconf-defaults" /etc/gdm3/greeter.dconf-defaults
update-alternatives --remove default.plymouth /usr/share/plymouth/themes/typhon-boot/typhon-boot.plymouth || true
apt-get purge -y typhon-desktop </dev/null
while IFS= read -r f; do rm -f -- "$f"; done < "$B/files.txt"
update-initramfs -u -k "$(uname -r)" </dev/null
echo "Đã hoàn tác. Gói cài kèm có thể gỡ bằng: apt-get autoremove"
