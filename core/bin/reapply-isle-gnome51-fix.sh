#!/usr/bin/env bash
set -euo pipefail
ISLE_SRC="$HOME/.local/share/gnome-shell/extensions/isle@zickrian.github.io/src"
[ -d "$ISLE_SRC" ] || exit 0

if [ -f "$ISLE_SRC/shader.js" ] && grep -q 'while (GObject\.type_from_name(GTypeName) !== GObject\.TYPE_INVALID)' "$ISLE_SRC/shader.js"; then
  sed -i 's/while (GObject\.type_from_name(GTypeName) !== GObject\.TYPE_INVALID)/while (Boolean(GObject.type_from_name(GTypeName)) \&\& GObject.type_from_name(GTypeName) !== GObject.TYPE_INVALID)/' "$ISLE_SRC/shader.js"
fi
if [ -f "$ISLE_SRC/compact.js" ]; then
  sed -i 's/Number\.isFinite(value) && value >= 0 ? value : 0/Number.isFinite(value) \&\& value >= 0 \&\& value < 16384 ? value : 0/' "$ISLE_SRC/compact.js"
fi
