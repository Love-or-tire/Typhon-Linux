#!/bin/bash
# 1) Keep the boot loader in EFI/ubuntu. 2) Remove the Ubuntu names still shown system-wide.
set -euo pipefail
# The GRUB and shim package scripts derive the EFI folder from GRUB_DISTRIBUTOR, which follows the
# OS name. With NAME=Typhon the next update would install to EFI/typhon, where the signed GRUB finds
# no config. Pin it; the signed GRUB only reads EFI/ubuntu.
mkdir -p /etc/default/grub.d
cat > /etc/default/grub.d/99-typhon-efi.cfg <<'CFG'
# Do not change: decides the EFI folder (see /home/phuc/typhon-100/bo-ubuntu.sh).
GRUB_DISTRIBUTOR=Ubuntu
CFG
echo "Đã khoá thư mục khởi động EFI/ubuntu."
sed -i -E 's#^(HOME_URL|SUPPORT_URL|BUG_REPORT_URL|PRIVACY_POLICY_URL)=.*#\1="https://github.com/Love-or-tire/Typhon-Linux"#; s/^VERSION=.*/VERSION="1.0.0"/' /etc/os-release
printf 'Typhon 1.0.0 \\n \\l\n\n' > /etc/issue; printf 'Typhon 1.0.0\n' > /etc/issue.net
# Ubuntu's message-of-the-day ads: switched off, not deleted.
for f in /etc/update-motd.d/{10-help-text,50-motd-news,91-contract-ua-esm-status}; do if [ -e "$f" ]; then chmod -x "$f"; fi; done
echo "Xong."
