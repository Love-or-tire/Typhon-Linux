#!/bin/sh
# Install and start the root half of typhon-powerd. Run with sudo after `cargo build --release`.
set -eu
here=$(dirname "$(readlink -f "$0")")
install -Dm755 "$here/../../../target/release/typhon-powerd" /usr/libexec/typhon/typhon-powerd
install -Dm644 "$here/typhon-powerd-system.service" /etc/systemd/system/typhon-powerd-system.service
systemctl daemon-reload
systemctl enable typhon-powerd-system.service
systemctl restart typhon-powerd-system.service
