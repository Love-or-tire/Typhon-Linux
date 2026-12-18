#!/bin/bash
set -e
install -Dm644 /home/phuc/typhon-100/dot-f/help-logo.png /usr/share/typhon/help-logo.png
install -Dm755 /home/phuc/typhon-100/dot-f/rebrand /usr/libexec/typhon/rebrand
/usr/libexec/typhon/rebrand
echo XONG
