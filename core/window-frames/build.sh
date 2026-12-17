#!/bin/sh
set -eu
cd "$(dirname "$0")/patched"
# shellcheck disable=SC2046 # pkg-config prints space-separated flags; word splitting is intended
cc -O2 -Wall -I. main.c meta-frame.c meta-frame-content.c meta-frame-header.c meta-window-tracker.c -o ../mutter-x11-frames-macos $(pkg-config --cflags --libs gtk4 gmodule-no-export-2.0 gsettings-desktop-schemas x11 xfixes xi)
