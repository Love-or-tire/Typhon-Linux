#!/bin/bash
# Get what is needed to rebuild GNOME Settings with Typhon features. Undo: see go-dot-b.sh
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
# Source repositories, so apt can fetch the Settings source code and its build tools.
sed 's/^Types: deb$/Types: deb-src/' /etc/apt/sources.list.d/ubuntu.sources > /etc/apt/sources.list.d/typhon-src.sources
apt-get update </dev/null
dpkg-query -W -f='${Package}\n' > /var/backups/typhon-apply/dpkg-before-dot-b.txt
apt-get build-dep -y gnome-control-center </dev/null
# The real app store, with Flathub support.
apt-get install -y gnome-software gnome-software-plugin-flatpak </dev/null
runuser -u phuc -- bash -c 'cd /home/phuc/typhon-apps && apt-get source gnome-control-center </dev/null'
echo "Xong."
