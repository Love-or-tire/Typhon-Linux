#!/bin/sh
# Return Phúc's account to how it was before Typhon.
B=/home/phuc/typhon-100/user-backup
xargs -r rm -f < $B/hidden.txt
dconf reset -f / && dconf load / < $B/dconf.ini
rm -rf ~/.local/share/icons/WhiteSur-macOS ~/.local/share/icons/WhiteSur-red ~/.local/share/icons/WhiteSur-red-dark
for v in 3.0 4.0; do rm -rf ~/.config/gtk-$v; [ -d $B/gtk-$v ] && cp -a $B/gtk-$v ~/.config/gtk-$v; done
