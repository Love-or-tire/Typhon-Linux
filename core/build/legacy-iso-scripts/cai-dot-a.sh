#!/bin/bash
# Install the Rust TyHelp service. Undo: sudo bash go-dot-a.sh
set -euo pipefail
A=/home/phuc/typhon-100/dot-a
install -Dm755 $A/tyhelpd /usr/libexec/typhon/tyhelpd
install -Dm755 $A/tyhelp-report /usr/libexec/typhon/tyhelp-report
install -Dm644 $A/io.typhon.help.policy /usr/share/polkit-1/actions/io.typhon.help.policy
install -Dm644 $A/io.typhon.Help1.conf /usr/share/dbus-1/system.d/io.typhon.Help1.conf
install -Dm644 $A/io.typhon.Help1.service /usr/share/dbus-1/system-services/io.typhon.Help1.service
install -Dm644 $A/tyhelpd.service /etc/systemd/system/tyhelpd.service
systemctl daemon-reload
systemctl reload dbus
echo "Đã cài tyhelpd."
