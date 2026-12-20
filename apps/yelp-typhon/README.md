# Help (yelp 49.0 + Typhon Help & System-Wide 1-Click Repair)

Typhon has one unified Help & Recovery system spanning **GRUB**, the **command line (`typhon-help` / `typhon-repair`)**, and **GNOME Help (`yelp`)**:

- **Machine health**: battery, memory, disk, failed systemd services, package state, and system-wide AdGuard DNS status.
- **System-wide 1-click repairs**: invokes `/usr/local/bin/typhon-help` via Polkit (`--auto`, `--desktop`, `--packages`, `--network`, `--boot`) to fix full disks, stuck `apt`/`dpkg` locks, broken packages, `/tmp` & `/etc/sudoers.d` permissions, D-Bus/Polkit/systemd failed units, GDM3/GNOME Shell/schemas/extensions, NetworkManager/DNS, and `/etc/fstab` / `initramfs` / GRUB — safely backing up touched configs to `/var/backups/typhon-repair-*` and never deleting anything in `/home`.
- **CLI / TUI launcher**: opens `/usr/local/bin/typhon-help` interactive Vietnamese menu (`[1]`–`[7]`) directly in the terminal, or run `typhon-help` / `typhon-help --auto` / `typhon-help --check` from any TTY.
- **GRUB 1-click boot repair**: pick **"Typhon Help — Tự chẩn đoán & Sửa lỗi toàn máy (1 chạm)"** in the GRUB menu (boots `typhon-boot-repair.target` on `/dev/tty1` even when GDM/GNOME/GUI is completely dead, fixes the system, and reboots cleanly), or schedule it for the next boot straight from Help.
- **Repair log & diagnostic report**: view `/var/log/typhon-repair.log` or copy a privacy-scrubbed diagnostic report.

`yelp typhon:` opens the window directly on the Typhon page (`typhon:` URI scheme is registered in the desktop file).

```bash
sudo apt-get build-dep yelp
apt-get source yelp=49.0-5ubuntu0.1
cd yelp-49.0
patch -p1 < ../typhon-yelp.patch
dpkg-buildpackage -us -uc -b
sudo apt-get install ./yelp_*typhon*_amd64.deb ./libyelp-1-0_*typhon*_amd64.deb
```
