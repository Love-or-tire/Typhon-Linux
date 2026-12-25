#!/bin/bash
# One set of window buttons in every app: the desktop's red / yellow / green ones (typhon-window-controls).
# Apps that draw their own are told not to, instead of being drawn over:
#   Qt        its Wayland title bar has fixed buttons, so Qt apps take the desktop's own title bar (XWayland, sharp at any scale)
#   GTK       dialogs, which the desktop leaves alone, get a red button of their own (GTK gives them "close" only)
#   Gecko     Tor Browser and Firefox keep the room for the buttons, but draw nothing there
#   bash scripts/typhon-app-buttons.sh [HOME_DIR]     no sudo; run again after the first start of a new Tor Browser / Firefox
set -euo pipefail
H=${1:-$HOME}; C=$H/.config; STAMP=$(date +%Y%m%d-%H%M%S)

mkdir -p "$C/environment.d"
cat > "$C/environment.d/60-typhon-qt.conf" <<'CONF'
# Qt draws its own window buttons on Wayland; with xcb the desktop draws the title bar.
QT_QPA_PLATFORM=xcb;wayland
CONF

# put_block FILE NAME: replaces the block NAME in FILE by stdin
put_block() {
    local f=$1 name=$2 tmp; tmp=$(mktemp)
    [[ -f $f ]] && { cp -a -- "$f" "$f.before-$STAMP"; sed "\\#^/\\* $name \\*/\$#,\\#^/\\* END $name \\*/\$#d" "$f" > "$tmp"; }
    { echo "/* $name */"; cat; echo "/* END $name */"; } >> "$tmp"
    mkdir -p "$(dirname "$f")"; cat "$tmp" > "$f"; rm -f "$tmp"
    if [[ -f $f.before-$STAMP ]] && cmp -s "$f" "$f.before-$STAMP"; then rm -f "$f.before-$STAMP"; fi
}

# Not .header-bar: that is Chrome, which asks for each button alone and so got a second red one under the desktop's.
gtk_css() { # selector of a "close" that stands alone, its icon size property
    # a drawn circle, not a round background: the button itself is as tall as the title bar
    local dot='background-image: radial-gradient(circle 6px at center, %s 92%%, transparent 100%%);'
    printf "$1 {\n  opacity: 1; min-width: 12px; min-height: 12px; padding: 0;\n  background-color: transparent; background-repeat: no-repeat;\n  $dot\n}\n" '#ff5f57'
    printf "$1:backdrop {\n  $dot\n}\n" '#6b6b70'
    printf "$1:hover, $1:backdrop:hover {\n  $dot\n}\n" '#ff5f57'
    printf "$1:active {\n  $dot\n}\n" '#cc4c46'
    printf "$1 image { $2 opacity: 0; }\n$1:hover image { color: #4c0102; opacity: 1; }\n"
}
for v in 3 4; do
    f=$C/gtk-$v.0/gtk.css
    [[ -f $f ]] || continue
    if [[ $v == 4 ]]; then
        gtk_css 'headerbar:not(.header-bar) windowcontrols > button.close:only-child' '-gtk-icon-size: 8px;'
    else
        gtk_css 'headerbar:not(.header-bar) button.titlebutton.close:only-child' ''
    fi | put_block "$f" TYPHON-DIALOG-CLOSE
done

gecko_profile() {
    local p=$1
    mkdir -p "$p/chrome"
    grep -qs legacyUserProfileCustomizations "$p/user.js" ||
        echo 'user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);' >> "$p/user.js"
    put_block "$p/chrome/userChrome.css" TYPHON-WINDOW-BUTTONS <<'CSS'
.titlebar-buttonbox-container { order: -1 !important; }
.titlebar-buttonbox { padding-inline: 9px 8px !important; }
.titlebar-button { padding-inline: 4px !important; }
.titlebar-button > .toolbarbutton-icon {
  width: 12px !important;
  height: 12px !important;
  opacity: 0 !important;
}
CSS
    echo "window buttons off in $p"
}
shopt -s nullglob
for p in "$H"/.local/share/torbrowser/tbb/*/tor-browser/Browser/TorBrowser/Data/Browser/profile.default \
         "$H"/.mozilla/firefox/*.default* "$H"/snap/firefox/common/.mozilla/firefox/*.default*; do
    [[ -d $p ]] && gecko_profile "$p"
done
echo "done: log out and in"
