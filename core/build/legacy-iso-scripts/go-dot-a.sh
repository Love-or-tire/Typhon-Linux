#!/bin/bash
set -uo pipefail
systemctl stop tyhelpd.service
rm -f /usr/libexec/typhon/tyhelpd /usr/libexec/typhon/tyhelp-report /usr/share/polkit-1/actions/io.typhon.help.policy \
  /usr/share/dbus-1/system.d/io.typhon.Help1.conf /usr/share/dbus-1/system-services/io.typhon.Help1.service /etc/systemd/system/tyhelpd.service
systemctl daemon-reload
