#!/bin/bash
# Typhon batch F: replace remaining "Ubuntu" text, and allow fingerprint for sudo and login.
# Undo: sudo bash /home/phuc/typhon-100/go-dot-f.sh
set -uo pipefail
W=/home/phuc/typhon-100; B=/var/backups/typhon-apply/dot-f; mkdir -p $B
echo "=== Đổi chữ Ubuntu còn sót ==="
install -Dm755 $W/dot-f/rebrand /usr/libexec/typhon/rebrand
echo 'DPkg::Post-Invoke { "[ -x /usr/libexec/typhon/rebrand ] && /usr/libexec/typhon/rebrand || true"; };' > /etc/apt/apt.conf.d/99typhon-rebrand
/usr/libexec/typhon/rebrand
grep -h '<title>.*Desktop Guide' /usr/share/help/C/gnome-help/index.page
grep -cE "(menuentry|submenu) .*Ubuntu" /boot/grub/grub.cfg
echo "=== Vân tay cho sudo và đăng nhập (mật khẩu vẫn dùng được) ==="
[ -d $B/pam.d ] || cp -a /etc/pam.d $B/pam.d
pam-auth-update --package --enable fprintd </dev/null
if grep -q pam_fprintd /etc/pam.d/common-auth && grep -q pam_unix /etc/pam.d/common-auth; then
  echo "Đã bật vân tay. Mật khẩu vẫn là đường dự phòng."
else
  cp -a $B/pam.d/. /etc/pam.d/
  echo "LỖI: cấu hình đăng nhập không đúng như mong đợi, đã trả lại bản cũ."
fi
echo XONG
