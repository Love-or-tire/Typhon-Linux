#!/bin/bash
# Typhon batch D: new Settings, antivirus, Wine, Unikey, remove Ubuntu extras, remove TyHelp and Typhon Center.
# Undo: sudo bash /home/phuc/typhon-100/go-dot-d.sh
set -uo pipefail
export DEBIAN_FRONTEND=noninteractive
W=/home/phuc/typhon-100; B=/var/backups/typhon-apply/dot-d; mkdir -p $B
step() { echo; echo "=== $* ==="; }
fail() { echo "LỖI: $*" | tee -a $B/problems.log; }
# Never let a removal take any of these with it.
KEEP='^(Remv|Purg) (gnome-shell |gdm3 |gnome-control-center|typhon-desktop|ubuntu-session|gnome-shell-ubuntu-extensions|network-manager |apt |grub|shim|linux-image|linux-generic|sudo |pipewire |yelp |gnome-user-docs|ubuntu-docs|ibus|wine|clam|gnome-software|flatpak|xwayland |systemd |polkitd )'

step "Lưu danh sách để hoàn tác"
[ -f $B/packages.txt ] || dpkg-query -W -f='${db:Status-Abbrev} ${Package}\n' | awk '$1=="ii"{print $2}' > $B/packages.txt
[ -f $B/manual.txt ] || apt-mark showmanual > $B/manual.txt
: > $B/problems.log
apt-get update </dev/null || fail "apt update"

step "Cài diệt virus ClamAV"
apt-get install -y clamav clamav-freshclam clamtk </dev/null || fail "clamav"
systemctl enable --now clamav-freshclam </dev/null || fail "clamav-freshclam"

step "Cài Wine (để chạy Zalo desktop)"
apt-get install -y wine wine64 winetricks </dev/null || fail "wine"
dpkg --add-architecture i386 && apt-get update </dev/null
if apt-get -s install wine32:i386 2>/dev/null | grep -qE '^(Remv|Purg)'; then
  fail "bỏ qua wine32: cài nó sẽ gỡ gói khác"
else
  apt-get install -y wine32:i386 </dev/null || fail "wine32"
fi

step "Bộ gõ Unikey"
apt-get install -y ibus-unikey </dev/null || fail "ibus-unikey"

step "Cài Settings của Typhon"
apt-get install -y /home/phuc/typhon-100/dot-d/debs/gnome-control-center_*+typhon1_amd64.deb \
  /home/phuc/typhon-100/dot-d/debs/gnome-control-center-data_*+typhon1_all.deb \
  /home/phuc/typhon-100/dot-d/debs/gnome-control-center-faces_*+typhon1_all.deb </dev/null \
  && apt-mark hold gnome-control-center gnome-control-center-data gnome-control-center-faces || fail "Settings"

step "Trang trợ giúp Typhon trong Help"
for lang in C vi; do
  [ -d /usr/share/help/$lang/gnome-help ] && install -m644 $W/dot-d/help/*.page /usr/share/help/$lang/gnome-help/
done

step "Xoá TyHelp và Typhon Center"
if dpkg -l gnome-control-center | grep -q typhon1; then
  files=""
  for f in /usr/share/applications/tyhelp.desktop /usr/share/applications/typhon-center.desktop \
           /usr/libexec/typhon/tyhelp.py /usr/libexec/typhon/tyhelp-core /usr/share/typhon/center/*.py \
           $(find /usr/local/bin -lname '*tyhelp*' -o -lname '*typhon_center*' -o -lname '*typhon/center*'); do
    [ -e "$f" ] || [ -L "$f" ] && files="$files $f"
  done
  if [ -n "$files" ]; then tar -cpf $B/apps.tar $files && rm -f $files; fi
else
  fail "Settings mới chưa cài được nên giữ TyHelp và Typhon Center"
fi

step "Gỡ snap"
if command -v snap >/dev/null; then
  snap list 2>/dev/null > $B/snaps.txt
  for round in 1 2 3 4; do
    for s in $(snap list 2>/dev/null | awk 'NR>1 && $1!="snapd"{print $1}'); do snap remove --purge "$s" </dev/null >/dev/null 2>&1; done
  done
  snap list 2>/dev/null | awk 'NR>1 && $1!="snapd"{print "còn snap: "$1}'
fi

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
  if apt-get -s purge $SET $p 2>/dev/null | grep -qE "$KEEP"; then fail "giữ $p: gỡ nó sẽ kéo theo thứ quan trọng"; else SET="$SET $p"; fi
done
[ -n "$SET" ] && { apt-get purge -y $SET </dev/null || fail "purge"; }

step "Đổi tên phiên đăng nhập thành Typhon"
S=/usr/share/wayland-sessions/ubuntu.desktop
if [ -f $S ] && ! dpkg-divert --list $S | grep -q .; then
  dpkg-divert --add --rename --divert $S.distrib $S && sed 's/^Name\(\[[^]]*\]\)\?=.*/Name\1=Typhon/' $S.distrib > $S || fail "đổi tên phiên"
fi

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

step "Kết quả"
for p in gnome-shell gdm3 gnome-control-center typhon-desktop ubuntu-session clamav wine ibus-unikey; do
  printf '%-22s %s\n' $p "$(dpkg-query -W -f='${db:Status-Abbrev} ${Version}' $p 2>/dev/null)"
done
if [ -s $B/problems.log ]; then echo "Việc chưa làm được:"; cat $B/problems.log; else echo "Xong, không có lỗi."; fi
