#!/bin/bash
set -uo pipefail
export DEBIAN_FRONTEND=noninteractive
B=/var/backups/typhon-apply/dot-h
apt-get update </dev/null
apt-get install -y $(comm -23 <(sort $B/packages.txt) <(dpkg-query -W -f='${db:Status-Abbrev} ${Package}\n' | awk '$1=="ii"{print $2}' | sort)) </dev/null
systemctl disable typhon-boot-finale.service
rm -f /etc/systemd/system/typhon-boot-finale.service /etc/opt/chrome/policies/managed/typhon-adblock.json
[ -f $B/typhon-boot.script ] && cp -a $B/typhon-boot.script /usr/share/plymouth/themes/typhon-boot/ && update-initramfs -u </dev/null
systemctl daemon-reload
