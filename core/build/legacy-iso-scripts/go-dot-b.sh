#!/bin/bash
set -uo pipefail
rm -f /etc/apt/sources.list.d/typhon-src.sources
apt-get purge -y $(comm -13 <(sort /var/backups/typhon-apply/dpkg-before-dot-b.txt) <(dpkg-query -W -f='${Package}\n' | sort)) </dev/null
