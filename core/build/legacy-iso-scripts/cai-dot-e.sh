#!/bin/bash
# Typhon batch E: finish removing Ubuntu apps, repair from the boot menu, steady boot animation, new Settings.
# Undo: sudo bash /home/phuc/typhon-100/go-dot-d.sh
set -uo pipefail
export DEBIAN_FRONTEND=noninteractive
W=/home/phuc/typhon-100; B=/var/backups/typhon-apply/dot-d; mkdir -p $B
step() { echo; echo "=== $* ==="; }
fail() { echo "LỖI: $*" | tee -a $B/problems.log; }
KEEP='^(Remv|Purg) (gnome-shell |gdm3 |gnome-control-center|typhon-desktop|ubuntu-session|gnome-shell-ubuntu-extensions|network-manager |apt |grub|shim|linux-image|linux-generic|sudo |pipewire |yelp |gnome-user-docs|ubuntu-docs|ibus|wine|clam|gnome-software|flatpak|xwayland |systemd |polkitd )'
echo "Chạy vài phút. ĐỪNG đóng cửa sổ này cho tới khi thấy chữ XONG."
: > $B/problems.log

step "Cập nhật trang Typhon trong Settings"
apt-get install -y --allow-change-held-packages $W/dot-e/debs/*.deb </dev/null || fail "Settings"
apt-mark hold gnome-control-center gnome-control-center-data gnome-control-center-faces
for lang in C vi; do [ -d /usr/share/help/$lang/gnome-help ] && install -m644 $W/dot-d/help/*.page /usr/share/help/$lang/gnome-help/; done

step "Sửa lỗi một chạm ở menu khởi động"
BT=$W/dot-d/boot
install -Dm755 $BT/boot-repair /usr/libexec/typhon/boot-repair
install -Dm644 $BT/typhon-boot-repair.service /etc/systemd/system/typhon-boot-repair.service
install -m644 $BT/typhon-repair-link.desktop /usr/share/applications/
update-desktop-database -q /usr/share/applications
systemctl daemon-reload && systemctl enable typhon-boot-repair.service || fail "bật dịch vụ sửa lỗi"
[ -f $B/grub.cfg ] || cp -a /boot/grub/grub.cfg $B/grub.cfg
install -m755 $BT/42_typhon /etc/grub.d/42_typhon
install -m644 $BT/99-typhon-menu.cfg /etc/default/grub.d/99-typhon-menu.cfg
# Build the new menu aside and only use it if it is valid and keeps every existing entry.
if grub-mkconfig -o $B/grub.cfg.new </dev/null && grub-script-check $B/grub.cfg.new \
   && grep -q 'typhon-repair' $B/grub.cfg.new \
   && [ "$(grep -cE '^\s*menuentry ' $B/grub.cfg.new)" -gt "$(grep -cE '^\s*menuentry ' /boot/grub/grub.cfg)" ] \
   && { ! grep -q 'Windows' /boot/grub/grub.cfg || grep -q 'Windows' $B/grub.cfg.new; }; then
  install -m600 $B/grub.cfg.new /boot/grub/grub.cfg
else
  rm -f /etc/grub.d/42_typhon /etc/default/grub.d/99-typhon-menu.cfg
  fail "menu khởi động: bản mới không đạt kiểm tra, giữ nguyên bản cũ"
fi

step "Hoạt ảnh khởi động chạy đều"
T=/usr/share/plymouth/themes/typhon-boot
[ -f $B/typhon-boot.script ] || cp -a $T/typhon-boot.script $B/typhon-boot.script
[ -f $B/initrd.img ] || cp -a /boot/initrd.img-$(uname -r) $B/initrd.img
install -m644 $W/dot-e/typhon-boot.script $T/typhon-boot.script
update-initramfs -u -k $(uname -r) </dev/null || { fail "initramfs, trả lại bản cũ"; cp -a $B/initrd.img /boot/initrd.img-$(uname -r); cp -a $B/typhon-boot.script $T/; }

step "Gỡ app và lệnh của Ubuntu"
# Mark what the Ubuntu meta packages pulled in as wanted, so nothing is swept away later.
apt-mark manual $(apt-cache depends --installed ubuntu-desktop ubuntu-desktop-minimal ubuntu-minimal ubuntu-standard 2>/dev/null \
  | awk '/Depends:|Recommends:/{print $2}' | grep -v '^<') >/dev/null 2>&1
SET=""
for p in apport apport-core-dump-handler apport-gtk apport-symptoms whoopsie ubuntu-insights ubuntu-report \
         ubuntu-advantage-desktop-daemon ubuntu-pro-client-l10n ubuntu-pro-client update-notifier update-notifier-common \
         update-manager update-manager-core ubuntu-release-upgrader-gtk ubuntu-release-upgrader-core ubuntu-restricted-addons \
         ubuntu-drivers-common distro-info command-not-found software-properties-gtk plymouth-theme-ubuntu-text fonts-ubuntu snapd; do
  dpkg -l "$p" 2>/dev/null | grep -q '^ii' || continue
  echo "  kiểm tra $p..."
  if apt-get -s purge $SET $p 2>/dev/null | grep -qE "$KEEP"; then fail "giữ $p: gỡ nó sẽ kéo theo thứ quan trọng"; else SET="$SET $p"; fi
done
[ -n "$SET" ] && { apt-get purge -y $SET </dev/null || fail "purge"; }

step "Đổi tên phiên đăng nhập thành Typhon"
S=/usr/share/wayland-sessions/ubuntu.desktop
if [ -f $S ] && ! dpkg-divert --list $S | grep -q .; then
  dpkg-divert --add --rename --divert $S.distrib $S && sed 's/^Name\(\[[^]]*\]\)\?=.*/Name\1=Typhon/' $S.distrib > $S || fail "đổi tên phiên"
fi

step "Kết quả"
for p in gnome-shell gdm3 gnome-control-center typhon-desktop ubuntu-session; do
  printf '%-22s %s\n' $p "$(dpkg-query -W -f='${db:Status-Abbrev} ${Version}' $p 2>/dev/null)"
done
if [ -s $B/problems.log ]; then echo "Việc chưa làm được:"; cat $B/problems.log; else echo "Không có lỗi."; fi
echo XONG
