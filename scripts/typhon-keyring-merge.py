#!/usr/bin/env python3
"""Move every secret from a non-login keyring into the login keyring, then make login the default.

Why: PAM (pam_gnome_keyring) unlocks only the keyring named "login", with the password typed at the
login screen. Secrets kept in any other keyring (e.g. "Default Keyring") make GNOME ask for that
keyring's password every session.

Safe by construction:
  * Both collections must already be unlocked: this script never asks for or handles a password.
  * Each item is copied (same schema, attributes, label, secret, content type), read back, and its
    secret compared byte for byte; only then is the original deleted.
  * Secret values are never printed. Use --dry-run to list what would move.
  * Back up ~/.local/share/keyrings before running (the encrypted files restore everything).
"""
import argparse
import sys

import gi

gi.require_version('Secret', '1')
from gi.repository import Secret  # noqa: E402

LOGIN = '/org/freedesktop/secrets/collection/login'


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--dry-run', action='store_true')
    args = ap.parse_args()

    service = Secret.Service.get_sync(Secret.ServiceFlags.LOAD_COLLECTIONS)
    cols = {c.get_object_path(): c for c in service.get_collections()}
    login = cols.get(LOGIN)
    if login is None:
        sys.exit('No login keyring: log in with a password once so PAM creates it.')
    sources = [c for p, c in cols.items() if p != LOGIN and not p.endswith('/session')]
    if any(c.get_locked() for c in [login, *sources]):
        sys.exit('A keyring is locked; unlock it (Passwords and Keys) and run again. Nothing changed.')

    moved = failed = 0
    for col in sources:
        col.load_items_sync(None)
        for item in col.get_items() or []:
            item.load_secret_sync(None)
            value = item.get_secret()
            attrs = item.get_attributes()
            print(f'{"would move" if args.dry_run else "moving"}: [{col.get_label()}] {item.get_label()!r}')
            if args.dry_run:
                continue
            copy = Secret.Item.create_sync(login, None, attrs, item.get_label(), value,
                                           Secret.ItemCreateFlags.NONE, None)
            copy.load_secret_sync(None)
            got = copy.get_secret()
            if got is None or got.get() != value.get():
                print('  copy did not verify; original kept', file=sys.stderr)
                failed += 1
                continue
            item.delete_sync(None)
            moved += 1

    if not args.dry_run:
        service.set_alias_sync('default', login, None)
        print(f'moved {moved}, failed {failed}; default keyring is now "login"')
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
