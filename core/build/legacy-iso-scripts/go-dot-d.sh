#!/bin/bash
# Undo batch D. Snaps are listed in snaps.txt and must be reinstalled by hand.
set -uo pipefail
export DEBIAN_FRONTEND=noninteractive
B=/var/backups/typhon-apply/dot-d
S=/usr/share/wayland-sessions/ubuntu.desktop
if dpkg-divert --list $S | grep -q .; then rm -f $S; dpkg-divert --remove --rename $S; fi
apt-mark unhold gnome-control-center gnome-control-center-data gnome-control-center-faces
apt-get update </dev/null
apt-get install -y --allow-downgrades $(for p in gnome-control-center gnome-control-center-data gnome-control-center-faces; do echo "$p=$(apt-cache madison $p | awk 'NR==1{print $3}')"; done) </dev/null
apt-get install -y $(comm -23 <(sort $B/packages.txt) <(dpkg-query -W -f='${db:Status-Abbrev} ${Package}\n' | awk '$1=="ii"{print $2}' | sort)) </dev/null
rm -f /usr/share/help/*/gnome-help/typhon-*.page
[ -f $B/apps.tar ] && tar -xpf $B/apps.tar -C /
systemctl disable typhon-boot-repair.service
rm -f /etc/grub.d/42_typhon /etc/default/grub.d/99-typhon-menu.cfg /etc/systemd/system/typhon-boot-repair.service /usr/libexec/typhon/boot-repair /usr/share/applications/typhon-repair-link.desktop
[ -f $B/grub.cfg ] && install -m600 $B/grub.cfg /boot/grub/grub.cfg
systemctl daemon-reload
[ -f $B/typhon-boot.script ] && cp -a $B/typhon-boot.script /usr/share/plymouth/themes/typhon-boot/ && update-initramfs -u </dev/null
