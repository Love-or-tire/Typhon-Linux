#!/usr/bin/env bash
# Rebuild a .deb from an installed package (files, control data, maintainer scripts), no root needed.
set -euo pipefail
pkg=$1 out=$2
D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
mkdir -p "$D/DEBIAN"
# control: the installed status minus fields that only make sense on the installed system
dpkg-query -s "$pkg" | awk '
  /^(Status|Config-Version|Conffiles|Installed-Size):/ {skip=($1=="Conffiles:"); next}
  skip && /^ / {next}
  {skip=0; print}' > "$D/DEBIAN/control"
echo "Installed-Size: $(dpkg-query -W -f='${Installed-Size}' "$pkg")" >> "$D/DEBIAN/control"
for s in preinst postinst prerm postrm triggers conffiles shlibs symbols; do
  [[ -f /var/lib/dpkg/info/$pkg.$s ]] && cp -a /var/lib/dpkg/info/$pkg.$s "$D/DEBIAN/$s"
done
dpkg -L "$pkg" | grep -vx '/.' | grep -vx '/' > "$D/files.txt"
tar -C / --no-recursion -T "$D/files.txt" -cf - 2>"$D/tar.err" | tar -C "$D" -xf - || true
grep -v 'Removing leading' "$D/tar.err" | head -3 || true
rm -f "$D/files.txt" "$D/tar.err"
dpkg-deb --root-owner-group -Zxz -b "$D" "$out" >/dev/null
echo "$(basename "$out")  $(du -h "$out" | cut -f1)"
