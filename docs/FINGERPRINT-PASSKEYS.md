# Fingerprint login and passkeys (1.1.1)

Typhon treats the laptop's fingerprint reader the way Windows Hello does.

## System: sudo, polkit, lock screen, login
`scripts/typhon-fingerprint.sh` turns on `pam_fprintd` for the whole system (`pam-auth-update --enable fprintd`).
The password stays as a fallback after 10 seconds. The Dynamic Island shows the scan and the green tick, because it
follows fprintd's own `VerifyStatus` signal. Undo: `scripts/typhon-fingerprint.sh --undo`.
Limit: a fingerprint cannot unlock the GNOME keyring; give the `login` keyring an empty password (Passwords and
Keys → Login → Change Password) if you do not want a prompt after a fingerprint login.

## Websites: Typhon Hello
Chrome on Linux has no platform authenticator, but it talks to FIDO2 security keys. `typhon-hello` is one: a virtual
USB key (uhid) that keeps credentials under `~/.local/share/typhon-hello` (mode 600) and asks fprintd for *any* enrolled
finger before it signs. On a site that offers a passkey or security key, choose the key and touch the sensor.
- Discoverable credentials work (sign in without typing an email). Algorithm ES256, attestation `none`.
- It is a roaming key to websites: sites that accept only a platform authenticator will not take it.
- Credentials live on this machine only; keep a recovery method for important accounts.
- `sudo bash scripts/typhon-hello-install.sh` installs it; `--undo` removes it (credentials are kept).
- `typhon-hello --selftest` checks CTAP2 and the HID framing without a sensor.

## Share ByHand in Chrome
The Chrome extension (1.1.1) adds "Share ByHand" to the right-click menu, including YouTube's own player menu.
