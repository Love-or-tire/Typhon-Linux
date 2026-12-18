#!/bin/bash
B=/var/backups/typhon-apply/dot-f
pam-auth-update --package --remove fprintd </dev/null
rm -f /etc/apt/apt.conf.d/99typhon-rebrand /usr/libexec/typhon/rebrand
[ -f $B/help.tar ] && tar -xf $B/help.tar -C /
[ -f $B/lsb-release ] && cp -a $B/lsb-release /etc/lsb-release
update-grub
