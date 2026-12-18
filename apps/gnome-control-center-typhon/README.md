# Typhon Settings (gnome-control-center 50.3 + Typhon panels)

`typhon-settings.patch` holds every source change against the upstream gnome-control-center 50.3
(`debian/` rules, network panel, the new `panels/typhon/` Dynamic Island / Tweaks / Typhon panels, shell hooks).
Build outputs (obj dirs, .deb, .po translations) are not included.

```bash
apt-get source gnome-control-center=50.3-0ubuntu0.3
cd gnome-control-center-50.3
patch -p1 < ../typhon-settings.patch   # the patch uses a/ and b/ directory prefixes of the two trees
dpkg-buildpackage -us -uc -b
```
