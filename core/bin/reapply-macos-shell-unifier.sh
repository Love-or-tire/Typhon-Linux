#!/usr/bin/env bash
set -euo pipefail
UT_DIR="$HOME/.local/share/gnome-shell/extensions/user-theme@gnome-shell-extensions.gcampax.github.com"
STORE="$HOME/.config/macos-unified-buttons/shell-unifier"
[ -d "$UT_DIR" ] && [ -d "$STORE" ] || exit 0
if [ ! -f "$STORE/extension.js" ] || [ ! -f "$STORE/macos_unifier.js" ]; then
  exit 0
fi
if ! cmp -s "$STORE/extension.js" "$UT_DIR/extension.js" || \
   ! cmp -s "$STORE/macos_unifier.js" "$UT_DIR/macos_unifier.js"; then
  cp -f "$STORE/macos_unifier.js" "$UT_DIR/macos_unifier.js"
  cp -f "$STORE/extension.js" "$UT_DIR/extension.js"
fi
