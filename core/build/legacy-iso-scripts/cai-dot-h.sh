#!/bin/bash
# Typhon batch H: remove Calendar, Transmission, ImageMagick and spare Ubuntu packages; boot finale; Chrome ad blocking.
# Undo: sudo bash /home/phuc/typhon-100/go-dot-h.sh
set -uo pipefail
export DEBIAN_FRONTEND=noninteractive
W=/home/phuc/typhon-100; B=/var/backups/typhon-apply/dot-h; mkdir -p $B
step() { echo; echo "=== $* ==="; }
fail() { echo "LỖI: $*" | tee -a $B/problems.log; }
KEEP='^(Remv|Purg) (gnome-shell |gdm3 |gnome-control-center|typhon-desktop|ubuntu-session|gnome-shell-ubuntu-extensions|network-manager |apt |grub|shim|linux-image|linux-generic|sudo |pipewire |yelp |gnome-user-docs|ubuntu-docs|ibus|wine|clam|gnome-software|flatpak|xwayland |systemd |polkitd )'
: > $B/problems.log
[ -f $B/packages.txt ] || dpkg-query -W -f='${db:Status-Abbrev} ${Package}\n' | awk '$1=="ii"{print $2}' > $B/packages.txt

step "Gỡ Calendar, Transmission, ImageMagick và gói Ubuntu thừa"
SET=""
for p in gnome-calendar transmission-gtk transmission-common imagemagick imagemagick-7-common imagemagick-7.q16 \
         libmagickwand-7.q16-10 libmagickcore-7.q16-10-extra libmagickcore-7.q16-10 \
         ubuntu-virt ubuntu-helper-virt-hwe ubuntu-kernel-accessories ubuntu-standard fonts-ubuntu-classic; do
  dpkg -l "$p" 2>/dev/null | grep -q '^ii' || continue
  echo "  kiểm tra $p..."
  if apt-get -s purge $SET $p 2>/dev/null | grep -qE "$KEEP"; then fail "giữ $p: gỡ nó sẽ kéo theo thứ quan trọng"; else SET="$SET $p"; fi
done
[ -n "$SET" ] && { apt-get purge -y $SET </dev/null || fail "purge"; }

step "Hiệu ứng khởi động chạy trọn trước màn hình đăng nhập"
T=/usr/share/plymouth/themes/typhon-boot
[ -f $B/typhon-boot.script ] || cp -a $T/typhon-boot.script $B/typhon-boot.script
[ -f $B/initrd.img ] || cp -a /boot/initrd.img-$(uname -r) $B/initrd.img
install -m644 $W/dot-h/typhon-boot.script $T/typhon-boot.script
update-initramfs -u -k $(uname -r) </dev/null || { fail "initramfs, trả lại bản cũ"; cp -a $B/initrd.img /boot/initrd.img-$(uname -r); }
install -m644 $W/dot-h/typhon-boot-finale.service /etc/systemd/system/
systemctl daemon-reload && systemctl enable typhon-boot-finale.service || fail "bật hiệu ứng cuối"

step "Chrome: chặn quảng cáo"
install -Dm644 $W/dot-h/typhon-adblock.json /etc/opt/chrome/policies/managed/typhon-adblock.json || fail "chính sách Chrome"

if [ -s $B/problems.log ]; then echo "Việc chưa làm được:"; cat $B/problems.log; else echo "Không có lỗi."; fi
echo XONG
