#!/bin/bash
# Apply the Typhon 1.0.0 look to this machine. Undo: sudo bash undo-root.sh
set -euo pipefail
W=/home/phuc/typhon-100
B=/var/backups/typhon-apply
mkdir -p "$B"
echo "== 1/5 gói giao diện Typhon"
[ -f "$B/dpkg-before.txt" ] || dpkg-query -W -f='${Package}\n' > "$B/dpkg-before.txt"
DEBIAN_FRONTEND=noninteractive apt-get install -y "$W/typhon-desktop_1.0.1+resolute1_amd64.deb" </dev/null
echo "== 2/5 hình ảnh và ứng dụng Typhon"
[ -f "$B/files.txt" ] || (cd "$W/stage" && find . ! -type d -printf '/%P\n') > "$B/files.txt"
tar -C "$W/stage" -cf - . | tar -C / -xf - --no-overwrite-dir --no-same-owner --no-same-permissions
echo "== 3/5 tên hệ điều hành và màn hình đăng nhập"
mkdir -p /etc/default/grub.d
echo "GRUB_DISTRIBUTOR=Ubuntu" > /etc/default/grub.d/99-typhon-efi.cfg   # keeps the EFI folder name
[ -e "$B/os-release" ] || cp /usr/lib/os-release "$B/os-release"
sed -e 's/^PRETTY_NAME=.*/PRETTY_NAME="Typhon 1.0.0"/' -e 's/^NAME=.*/NAME="Typhon"/' -e '/^LOGO=/d' /usr/lib/os-release > /etc/os-release.typhon
echo 'LOGO=typhon-logo' >> /etc/os-release.typhon
chmod 644 /etc/os-release.typhon
mv -f /etc/os-release.typhon /etc/os-release   # ID stays "ubuntu" so apt and drivers keep working
G=/etc/gdm3/greeter.dconf-defaults
[ -e "$B/greeter.dconf-defaults" ] || cp "$G" "$B/greeter.dconf-defaults"
grep -q typhon-gdm-logo "$G" || sed -i "0,/^\[org\/gnome\/login-screen\]/s||&\nlogo='/usr/share/pixmaps/typhon-gdm-logo.png'|" "$G"
echo "== 4/5 màn hình khởi động"
T=/usr/share/plymouth/themes/typhon-boot/typhon-boot.plymouth
[ -e "$B/initrd.img" ] || cp "/boot/initrd.img-$(uname -r)" "$B/initrd.img"
update-alternatives --install /usr/share/plymouth/themes/default.plymouth default.plymouth "$T" 200
update-alternatives --set default.plymouth "$T"
update-initramfs -u -k "$(uname -r)" </dev/null
echo "== 5/5 xong"
