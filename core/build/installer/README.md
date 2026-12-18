# Installer (Calamares)

`rootfs/` is copied over the image by `scripts/typhon-build.sh`; the `calamares` packages are in
`packages/typhon-1.0.1.list`. It installs offline from the live medium: unpack the squashfs, create
the user, remove the live packages and `calamares`, then set up GRUB (`EFI/debian`, so Secure Boot keeps
working with the signed shim).
