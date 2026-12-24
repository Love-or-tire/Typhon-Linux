#!/bin/bash
# Fixes: (1) the closed island no longer leaves a sliver at the top edge over a full-screen video, and an alert
# comes down whole there (window-controls un-parks the island while it shows one);
# (2) "Share ByHand" in YouTube's own player menu (Chrome extension 1.1.0). Backs up first; undo: restore the backup.
# Needs a new login for the island (shell code), and Chrome restarted for the extension.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
HERE="$(dirname "$(readlink -f "$0")")"
SRC="$HERE/../core/desktop"
EXT=/usr/share/gnome-shell/typhon/sharebyhand@typhon.os
BK=/var/backups/typhon-ytisland-$(date +%Y%m%d-%H%M%S)
mkdir -p "$BK/src" "$BK/chrome"
cp -a "$EXT/src/island.js" "$EXT/src/controller.js" "$BK/src/"
WC=/usr/share/gnome-shell/typhon/typhon-window-controls@typhon.os
cp -a "$WC/window-controls.js" "$BK/"
cp -a /usr/share/typhon/chrome/. "$BK/chrome/"
install -m 644 "$SRC/extensions/sharebyhand@typhon.os/src/island.js" "$SRC/extensions/sharebyhand@typhon.os/src/controller.js" "$EXT/src/"
install -m 644 "$SRC/extensions/typhon-window-controls@typhon.os/"{window-controls,edge-tiling,covers}.js "$WC/"
install -m 644 "$SRC/chrome/dist/sharebyhand.crx" "$SRC/chrome/dist/updates.xml" /usr/share/typhon/chrome/
echo "backup: $BK"
echo "ALL DONE: log out and in for the island; restart Chrome for Share ByHand in YouTube"
