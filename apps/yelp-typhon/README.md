# Help (yelp 49.0 + Typhon page)

Typhon has exactly one Help app: GNOME's own Help (yelp), patched. The window gets a **Typhon** toggle in the
header bar that switches the document view for a page with

- the machine's health (battery, memory, disk, failed services, packages, ad-blocking DNS),
- one-click repairs (packages, network, cleanup, Typhon services) done by the `tyhelpd` system service,
- the boot-menu repair: what the GRUB entry "Typhon: tự sửa lỗi (một chạm)" does, when it last ran, and a button
  to run it at the next boot (`pkexec /usr/libexec/typhon/boot-repair --schedule`),
- a diagnostic report with private data removed.

`yelp typhon:` opens the window on that page (the `typhon:` link scheme is registered in the desktop file).

```bash
sudo apt-get build-dep yelp
apt-get source yelp=49.0-5ubuntu0.1
cd yelp-49.0
patch -p1 < ../typhon-yelp.patch
dpkg-buildpackage -us -uc -b
sudo apt-get install ./yelp_*typhon1_amd64.deb ./libyelp-1-0_*typhon1_amd64.deb
```

The repair itself (`core/system/repair/`) is plain POSIX shell and works without this app: pick the entry in the
GRUB menu.
