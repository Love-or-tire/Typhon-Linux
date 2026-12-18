# Third-party licenses

This file is the short index. The authoritative license texts for a running
system are the ones shipped inside the ISO, under `/usr/share/licenses` and
`/usr/share/doc/<package>/`.

## GPL-2.0 / GPL-3.0

The Linux kernel, bash, coreutils, util-linux, GRUB and most distribution
packages. Distributing a modified ISO means you must keep the source offer for
the GPL-covered parts that the image contains.

## LGPL-2.1

Wine and several desktop libraries. Relinking rules apply if you modify the
library itself.

## BSD / Apache-2.0 / MPL-2.0

Chromium, its components, and a number of desktop and Rust crates. These keep
their own notices; do not strip `LICENSES/` or `NOTICE` files from packages you
redistribute.

## Fonts and artwork

Inter, Font Awesome icons and third-party icon sets are used under the SIL Open
Font License and CC-BY respectively. Typhon's own logo, screenshots and boot
animation are covered by [BRANDING.md](BRANDING.md), not by these licenses.
