# "ShareByHand" in the file manager's right-click menu (needs python3-nautilus).
# Only glue: the work is done by `typhon share` and the ShareByHand daemon.
import shutil
import subprocess

from gi.repository import GObject, Nautilus


class ShareByHandMenu(GObject.GObject, Nautilus.MenuProvider):
    def get_file_items(self, *args):
        files = args[-1]
        uris = [f.get_uri() for f in files if not f.is_directory()]
        if not uris or len(uris) != len(files) or not all(u.startswith("file://") for u in uris):
            return []
        typhon = shutil.which("typhon")
        if not typhon:
            return []
        item = Nautilus.MenuItem(name="ShareByHand::send", label="ShareByHand", icon="typhon-logo")
        item.connect("activate", lambda _: subprocess.Popen([typhon, "share", "--pick", "--notify", "--", *uris]))
        return [item]
