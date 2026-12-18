#!/usr/bin/env python3
"""
Typhon Linux Context Menu Extension for Nautilus (GTK4 / Nautilus 4.1)
Provides:
1. Mandatory 'Share ByHand' action on files, images, and folders (auto-archives folders or sends files directly).
2. Windows-style intuitive Image Right-Click Actions:
   - Chỉnh sửa ảnh (Edit Image -> opens typhon-image-edit or installed image editor)
   - Sao chép hình ảnh (Copy Image -> copies raw PNG pixels to Wayland/X11 clipboard for instant paste in Zalo/Chrome/Docs)
   - Xoay thuận chiều kim đồng hồ 90° (Rotate Clockwise 90° -> EXIF-aware high-quality PIL rotation)
   - Xoay ngược chiều kim đồng hồ 90° (Rotate Counterclockwise 90°)
   - Đặt làm hình nền (Set as Wallpaper -> updates both light & dark desktop + lockscreen background)
3. Sao chép đường dẫn tệp (Copy File Path -> convenient Windows-style path copy)
"""

from __future__ import annotations

import io
import os
import shutil
import subprocess
import tempfile
from urllib.parse import unquote, urlparse

import gi

gi.require_version("Nautilus", "4.1")
from gi.repository import Gio, GLib, GObject, Nautilus

IMAGE_MIMES = {
    "image/png",
    "image/jpeg",
    "image/jpg",
    "image/webp",
    "image/bmp",
    "image/gif",
    "image/tiff",
    "image/svg+xml",
}

RASTER_ROTATABLE_MIMES = {
    "image/png",
    "image/jpeg",
    "image/jpg",
    "image/webp",
    "image/bmp",
    "image/tiff",
}


def _uri_to_path(uri: str) -> str | None:
    if not uri.startswith("file://"):
        return None
    parsed = urlparse(uri)
    path = unquote(parsed.path)
    return path if os.path.exists(path) else None


def _notify(title: str, body: str) -> None:
    notify_bin = shutil.which("notify-send")
    if notify_bin:
        subprocess.Popen([notify_bin, "-a", "Typhon", "-i", "typhon-logo", title, body])


def _find_typhon_cli() -> str | None:
    return shutil.which("typhon") or ("/usr/bin/typhon" if os.path.isfile("/usr/bin/typhon") else None)


def _find_image_editor() -> list[str]:
    local_ed = os.path.expanduser("~/.local/bin/typhon-image-edit")
    sys_ed = "/usr/local/bin/typhon-image-edit"
    if os.path.isfile(local_ed) and os.access(local_ed, os.X_OK):
        return [local_ed]
    if os.path.isfile(sys_ed) and os.access(sys_ed, os.X_OK):
        return [sys_ed]
    for candidate in ("drawing", "pinta", "gimp", "loupe"):
        found = shutil.which(candidate)
        if found:
            return [found]
    return ["xdg-open"]


def _copy_text_clipboard(text: str) -> None:
    wl_copy = shutil.which("wl-copy")
    if wl_copy and os.environ.get("WAYLAND_DISPLAY"):
        p = subprocess.Popen([wl_copy], stdin=subprocess.PIPE)
        p.communicate(input=text.encode("utf-8"))
        return
    xclip = shutil.which("xclip")
    if xclip:
        p = subprocess.Popen([xclip, "-selection", "clipboard"], stdin=subprocess.PIPE)
        p.communicate(input=text.encode("utf-8"))


def _copy_image_clipboard(path: str) -> bool:
    try:
        from PIL import Image, ImageOps

        with Image.open(path) as im:
            im = ImageOps.exif_transpose(im)
            buf = io.BytesIO()
            im.save(buf, format="PNG")
            png_bytes = buf.getvalue()

        wl_copy = shutil.which("wl-copy")
        if wl_copy and os.environ.get("WAYLAND_DISPLAY"):
            p = subprocess.Popen([wl_copy, "--type", "image/png"], stdin=subprocess.PIPE)
            p.communicate(input=png_bytes)
            return p.returncode == 0

        xclip = shutil.which("xclip")
        if xclip:
            p = subprocess.Popen([xclip, "-selection", "clipboard", "-t", "image/png"], stdin=subprocess.PIPE)
            p.communicate(input=png_bytes)
            return p.returncode == 0
    except Exception as exc:
        _notify("Không thể sao chép ảnh", str(exc))
    return False


def _rotate_images(paths: list[str], clockwise: bool) -> None:
    from PIL import Image, ImageOps

    angle = -90 if clockwise else 90  # PIL rotate is counter-clockwise in degrees
    rotated = 0
    for path in paths:
        try:
            with Image.open(path) as im:
                fmt = im.format or "PNG"
                im_clean = ImageOps.exif_transpose(im)
                out = im_clean.rotate(angle, expand=True)
                save_kwargs = {}
                if fmt.upper() in ("JPEG", "JPG"):
                    if out.mode in ("RGBA", "P"):
                        out = out.convert("RGB")
                    save_kwargs["quality"] = 95
                    save_kwargs["subsampling"] = 0
                elif fmt.upper() == "WEBP":
                    save_kwargs["quality"] = 95
                out.save(path, format=fmt, **save_kwargs)
                rotated += 1
        except Exception as exc:
            _notify("Lỗi xoay ảnh", f"{os.path.basename(path)}: {exc}")
    if rotated:
        direction = "thuận chiều 90°" if clockwise else "ngược chiều 90°"
        _notify("Đã xoay ảnh", f"Đã xoay {rotated} ảnh ({direction}).")


def _set_wallpaper(path: str) -> None:
    uri = GLib.filename_to_uri(os.path.abspath(path), None)
    for schema, keys in (
        ("org.gnome.desktop.background", ("picture-uri", "picture-uri-dark")),
        ("org.gnome.desktop.screensaver", ("picture-uri",)),
    ):
        try:
            gs = Gio.Settings.new(schema)
            for k in keys:
                if k in gs.list_keys():
                    gs.set_string(k, uri)
            if "picture-options" in gs.list_keys():
                gs.set_string("picture-options", "zoom")
        except Exception:
            pass
    _notify("Đã đặt hình nền", os.path.basename(path))


def _share_by_gesture(path: str) -> bool:
    """Hand the file to the Share ByHand daemon (127.0.0.1:5890): it opens the camera and sends it on the
    "grab and throw" gesture, the same protocol as the island. False when the daemon is off or refuses."""
    import json
    import urllib.parse
    import urllib.request
    url = "http://127.0.0.1:5890/api/share?file=" + urllib.parse.quote(path)
    try:
        with urllib.request.urlopen(urllib.request.Request(url, method="POST"), timeout=3) as r:
            return bool(json.load(r).get("ok"))
    except Exception:
        return False


def _share_byhand(paths: list[str], uris: list[str]) -> None:
    # Several items or a folder travel as one zip, so one gesture sends them all.
    if len(paths) > 1 or (paths and os.path.isdir(paths[0])):
        tmp_dir = tempfile.mkdtemp(prefix="sharebyhand-")
        stage = os.path.join(tmp_dir, "Share ByHand")
        os.makedirs(stage)
        for p in paths:
            dst = os.path.join(stage, os.path.basename(p.rstrip("/")))
            (shutil.copytree if os.path.isdir(p) else shutil.copy2)(p, dst)
        one = shutil.make_archive(stage, "zip", root_dir=tmp_dir, base_dir="Share ByHand")
    else:
        one = paths[0] if paths else ""
    if one and _share_by_gesture(one):
        _notify("Share ByHand", "Camera đã bật: đưa tay ra trước camera để gửi " + os.path.basename(one))
        return

    typhon = _find_typhon_cli()
    if not typhon:
        _notify("Share ByHand", "Dịch vụ Share ByHand chưa chạy (airdrop-byhand.service).")
        return

    send_targets: list[str] = []
    for p, u in zip(paths, uris):
        if os.path.isdir(p):
            # Zip directory cleanly into temp archive so Share ByHand transfers folders effortlessly
            base = os.path.basename(p.rstrip("/")) or "folder"
            tmp_dir = tempfile.mkdtemp(prefix="sharebyhand-")
            archive_base = os.path.join(tmp_dir, base)
            zip_path = shutil.make_archive(archive_base, "zip", root_dir=os.path.dirname(p), base_dir=base)
            send_targets.append(GLib.filename_to_uri(zip_path, None))
        else:
            send_targets.append(u)

    if send_targets:
        subprocess.Popen([typhon, "share", "--pick", "--notify", "--", *send_targets])


class TyphonContextMenuExtension(GObject.GObject, Nautilus.MenuProvider):
    def get_file_items(self, *args):
        files = args[-1] if args else []
        if not files:
            return []

        uris: list[str] = []
        paths: list[str] = []
        mimes: list[str] = []

        for f in files:
            uri = f.get_uri()
            path = _uri_to_path(uri)
            if not path:
                return []
            uris.append(uri)
            paths.append(path)
            mimes.append((f.get_mime_type() or "").lower())

        items: list[Nautilus.MenuItem] = []

        # 1. Mandatory Share ByHand top-level item (files, images, and folders)
        if True:
            share_item = Nautilus.MenuItem(
                name="Typhon::ShareByHand",
                label="Share ByHand",
                tip="Chia sẻ nhanh qua cử chỉ tay / thiết bị ghép đôi trong Dynamic Island",
                icon="typhon-logo",
            )
            share_item.connect("activate", lambda *_: _share_byhand(paths, uris))
            items.append(share_item)

        # 2. Windows-style intuitive Image Right-Click Actions
        all_images = all(m in IMAGE_MIMES for m in mimes)
        all_rotatable = all(m in RASTER_ROTATABLE_MIMES for m in mimes)

        if all_images:
            if len(paths) == 1:
                edit_item = Nautilus.MenuItem(
                    name="Typhon::ImageEdit",
                    label="Chỉnh sửa ảnh",
                    tip="Cắt, xoay, chỉnh độ sáng và kích thước ảnh",
                )
                edit_item.connect(
                    "activate",
                    lambda *_: subprocess.Popen([*_find_image_editor(), paths[0]]),
                )
                items.append(edit_item)

                if mimes[0] in RASTER_ROTATABLE_MIMES:
                    copy_img_item = Nautilus.MenuItem(
                        name="Typhon::ImageCopy",
                        label="Sao chép hình ảnh",
                        tip="Sao chép điểm ảnh vào clipboard để dán trực tiếp vào Zalo, Chrome, Tài liệu",
                    )
                    copy_img_item.connect(
                        "activate",
                        lambda *_: (
                            _notify("Đã sao chép hình ảnh", os.path.basename(paths[0]))
                            if _copy_image_clipboard(paths[0])
                            else None
                        ),
                    )
                    items.append(copy_img_item)

            if all_rotatable:
                rot_cw = Nautilus.MenuItem(
                    name="Typhon::RotateCW",
                    label="Xoay phải 90° (Thuận chiều kim đồng hồ)",
                    tip="Xoay ảnh 90° sang phải",
                )
                rot_cw.connect("activate", lambda *_: _rotate_images(paths, clockwise=True))
                items.append(rot_cw)

                rot_ccw = Nautilus.MenuItem(
                    name="Typhon::RotateCCW",
                    label="Xoay trái 90° (Ngược chiều kim đồng hồ)",
                    tip="Xoay ảnh 90° sang trái",
                )
                rot_ccw.connect("activate", lambda *_: _rotate_images(paths, clockwise=False))
                items.append(rot_ccw)

            if len(paths) == 1:
                wp_item = Nautilus.MenuItem(
                    name="Typhon::SetWallpaper",
                    label="Đặt làm hình nền màn hình",
                    tip="Đặt ảnh này làm hình nền Desktop & Màn hình khóa",
                )
                wp_item.connect("activate", lambda *_: _set_wallpaper(paths[0]))
                items.append(wp_item)

        # 3. Convenient Windows-style Copy File Path
        copy_path_item = Nautilus.MenuItem(
            name="Typhon::CopyPath",
            label="Sao chép đường dẫn",
            tip="Sao chép đường dẫn tuyệt đối vào clipboard",
        )
        copy_path_item.connect("activate", lambda *_: _copy_text_clipboard("\n".join(paths)))
        items.append(copy_path_item)

        return items
