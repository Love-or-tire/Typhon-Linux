#!/usr/bin/env python3
"""Cài đặt Dynamic Island & AirDrop ByHand cho hệ điều hành Typhon."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import urllib.request

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gio, Gtk

CFG_PATH = os.path.expanduser("~/.config/typhon/airdrop-byhand.json")
SCHEMA_DIR = "/usr/share/typhon/core/airdrop/schemas"
SCHEMA_ID = "org.gnome.shell.extensions.isle"

CSS = """
window, .background { background-color: #0b0b0e; color: #f4f4f5; }
headerbar { background-color: #0e0e13; background-image: none; border-bottom: 1px solid rgba(255,255,255,0.06); }
.card-box { background-color: #14141a; border-radius: 16px; padding: 16px; border: 1px solid rgba(255,255,255,0.07); }
.sec-title { font-size: 16px; font-weight: 800; color: #ffffff; }
.hint { font-size: 12px; color: #a1a1aa; }
button.primary-btn { background-color: #e11d48; background-image: none; border: none; color: #fff; font-weight: 700; border-radius: 10px; padding: 8px 16px; }
button.primary-btn:hover { background-color: #f43f5e; }
button.subtle-btn { background-color: #23232e; background-image: none; border: none; color: #e4e4e7; font-weight: 600; border-radius: 10px; padding: 8px 14px; }
"""


def load_airdrop_cfg() -> dict:
    default = {
        "enabled": True,
        "auto_clipboard_cam": True,
        "cam_timeout_secs": 30,
        "inbox_dir": os.path.expanduser("~/Downloads/AirDrop ByHand"),
        "auto_open_images": True,
        "device_name": open("/etc/hostname").read().strip() if os.path.exists("/etc/hostname") else "Typhon",
        # Must match the daemon defaults (typhon-airdrop-byhand Config::default).
        "lan_enabled": True,
        "require_pairing": True,
        "max_upload_mb": 4096,
    }
    if os.path.exists(CFG_PATH):
        try:
            default.update(json.load(open(CFG_PATH, "r", encoding="utf-8")))
        except Exception:
            pass
    return default


def save_airdrop_cfg(cfg: dict) -> None:
    os.makedirs(os.path.dirname(CFG_PATH), exist_ok=True)
    with open(CFG_PATH, "w", encoding="utf-8") as f:
        json.dump(cfg, f, indent=2, ensure_ascii=False)


def load_island_gsettings():
    try:
        if os.path.isdir(SCHEMA_DIR):
            src = Gio.SettingsSchemaSource.new_from_directory(
                SCHEMA_DIR, Gio.SettingsSchemaSource.get_default(), False
            )
            schema = src.lookup(SCHEMA_ID, True)
            if schema:
                return Gio.Settings.new_full(schema, None, None)
    except Exception:
        pass
    return None


class TyphonIslandSettingsWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application) -> None:
        super().__init__(application=app, title="Cài đặt Dynamic Island & AirDrop ByHand")
        self.set_default_size(700, 620)
        self.cfg = load_airdrop_cfg()
        self.gs = load_island_gsettings()

        prov = Gtk.CssProvider()
        prov.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), prov, Gtk.STYLE_PROVIDER_PRIORITY_USER
        )

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.set_content(root)

        header = Adw.HeaderBar()
        switcher = Adw.ViewSwitcher()
        stack = Adw.ViewStack()
        switcher.set_stack(stack)
        header.set_title_widget(switcher)
        root.append(header)

        stack.add_titled_with_icon(self._build_airdrop_page(), "airdrop", "AirDrop ByHand", "send-to-symbolic")
        stack.add_titled_with_icon(self._build_island_page(), "island", "Dynamic Island", "preferences-desktop-display-symbolic")

        scrolled = Gtk.ScrolledWindow()
        scrolled.set_vexpand(True)
        scrolled.set_child(stack)
        root.append(scrolled)

    def _row_switch(self, title: str, subtitle: str, active: bool, callback) -> Gtk.Box:
        row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        col.set_hexpand(True)
        t = Gtk.Label(label=title, xalign=0)
        s = Gtk.Label(label=subtitle, xalign=0)
        s.add_css_class("hint")
        s.set_wrap(True)
        col.append(t)
        col.append(s)
        sw = Gtk.Switch()
        sw.set_active(active)
        sw.set_valign(Gtk.Align.CENTER)
        sw.connect("state-set", lambda _w, state: (callback(state), False)[1])
        row.append(col)
        row.append(sw)
        return row

    def _build_airdrop_page(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        box.set_margin_top(18)
        box.set_margin_bottom(22)
        box.set_margin_start(22)
        box.set_margin_end(22)

        # Live status card
        status_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        status_card.add_css_class("card-box")
        lbl = Gtk.Label(label="Trạng thái AirDrop ByHand", xalign=0)
        lbl.add_css_class("sec-title")
        status_card.append(lbl)

        self.status_info = Gtk.Label(label=self._fetch_daemon_status(), xalign=0)
        self.status_info.add_css_class("hint")
        self.status_info.set_wrap(True)
        status_card.append(self.status_info)

        btn_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        test_btn = Gtk.Button(label="Thử cử chỉ tay (Gửi ngay)")
        test_btn.add_css_class("primary-btn")
        test_btn.connect("clicked", self._trigger_test_gesture)

        stop_btn = Gtk.Button(label="Tắt camera")
        stop_btn.add_css_class("subtle-btn")
        stop_btn.connect("clicked", self._stop_cam)

        refresh_btn = Gtk.Button(label="Làm mới trạng thái")
        refresh_btn.add_css_class("subtle-btn")
        refresh_btn.connect("clicked", lambda _b: self.status_info.set_text(self._fetch_daemon_status()))

        btn_row.append(test_btn)
        btn_row.append(stop_btn)
        btn_row.append(refresh_btn)
        status_card.append(btn_row)
        box.append(status_card)

        # Config card
        cfg_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        cfg_card.add_css_class("card-box")
        t2 = Gtk.Label(label="Tùy chỉnh chia sẻ không chạm", xalign=0)
        t2.add_css_class("sec-title")
        cfg_card.append(t2)

        cfg_card.append(
            self._row_switch(
                "Bật AirDrop ByHand",
                "Cho phép điện thoại tìm thấy máy Typhon qua Wi-Fi LAN (cổng 5890/5891) & USB ADB",
                self.cfg["enabled"],
                lambda v: self._update_cfg("enabled", v),
            )
        )
        cfg_card.append(
            self._row_switch(
                "Cho phép qua Wi-Fi LAN",
                "Tắt để chỉ nhận qua cáp USB (ADB). Cần khởi động lại dịch vụ để áp dụng.",
                self.cfg["lan_enabled"],
                lambda v: self._update_cfg("lan_enabled", v),
            )
        )
        cfg_card.append(
            self._row_switch(
                "Bắt buộc ghép đôi thiết bị",
                "Điện thoại lạ trong mạng phải được bạn bấm Cho phép trước khi gửi/nhận. Không nên tắt.",
                self.cfg["require_pairing"],
                lambda v: self._update_cfg("require_pairing", v),
            )
        )
        cfg_card.append(
            self._row_switch(
                "Tự bật camera cử chỉ khi sao chép file / link",
                "Copy ảnh, file hoặc đường link rồi giơ 5 ngón → nắm tay để bắn thẳng sang điện thoại",
                self.cfg["auto_clipboard_cam"],
                lambda v: self._update_cfg("auto_clipboard_cam", v),
            )
        )
        cfg_card.append(
            self._row_switch(
                "Tự mở ảnh sau khi nhận",
                "Hiển thị ngay ảnh vừa nhận từ điện thoại bằng trình xem ảnh Typhon",
                self.cfg["auto_open_images"],
                lambda v: self._update_cfg("auto_open_images", v),
            )
        )

        # Device name
        name_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        nl = Gtk.Label(label="Tên thiết bị hiển thị:", xalign=0)
        nl.set_hexpand(True)
        ne = Gtk.Entry()
        ne.set_text(self.cfg["device_name"])
        ne.set_width_chars(20)
        ne.connect("changed", lambda e: self._update_cfg("device_name", e.get_text().strip() or "Typhon"))
        name_row.append(nl)
        name_row.append(ne)
        cfg_card.append(name_row)

        # Timeout slider
        tm_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        tl = Gtk.Label(label="Thời gian chờ camera (giây):", xalign=0)
        tl.set_hexpand(True)
        spin = Gtk.SpinButton.new_with_range(10, 90, 5)
        spin.set_value(float(self.cfg["cam_timeout_secs"]))
        spin.connect("value-changed", lambda s: self._update_cfg("cam_timeout_secs", int(s.get_value())))
        tm_row.append(tl)
        tm_row.append(spin)
        cfg_card.append(tm_row)

        # Inbox dir
        dir_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        dl = Gtk.Label(label="Thư mục lưu file nhận:", xalign=0)
        dl.set_hexpand(True)
        de = Gtk.Entry()
        de.set_text(self.cfg["inbox_dir"])
        de.set_width_chars(28)
        de.connect("changed", lambda e: self._update_cfg("inbox_dir", e.get_text().strip()))
        dir_row.append(dl)
        dir_row.append(de)
        cfg_card.append(dir_row)

        box.append(cfg_card)
        return box

    def _build_island_page(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        box.set_margin_top(18)
        box.set_margin_bottom(22)
        box.set_margin_start(22)
        box.set_margin_end(22)

        card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
        card.add_css_class("card-box")
        lbl = Gtk.Label(label="Tùy chỉnh Dynamic Island", xalign=0)
        lbl.add_css_class("sec-title")
        card.append(lbl)

        if self.gs:
            keys = self.gs.props.settings_schema.list_keys()
            shown = 0
            for key in sorted(keys):
                val = self.gs.get_value(key)
                if val.get_type_string() == "b" and shown < 10:
                    label_nice = key.replace("-", " ").capitalize()
                    card.append(
                        self._row_switch(
                            label_nice,
                            f"Tùy chọn Dynamic Island ({key})",
                            self.gs.get_boolean(key),
                            lambda v, k=key: self.gs.set_boolean(k, v),
                        )
                    )
                    shown += 1
        else:
            info = Gtk.Label(
                label="Đang dùng cấu hình Dynamic Island mặc định của Typhon.", xalign=0
            )
            info.add_css_class("hint")
            card.append(info)

        adv_btn = Gtk.Button(label="Mở trình tùy chỉnh nâng cao Dynamic Island")
        adv_btn.add_css_class("primary-btn")
        adv_btn.set_halign(Gtk.Align.START)
        adv_btn.connect(
            "clicked",
            lambda _b: subprocess.Popen(
                ["gnome-extensions", "prefs", "isle@zickrian.github.io"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            ),
        )
        card.append(adv_btn)
        box.append(card)
        return box

    def _update_cfg(self, key: str, value) -> None:
        self.cfg[key] = value
        save_airdrop_cfg(self.cfg)

    def _fetch_daemon_status(self) -> str:
        try:
            with urllib.request.urlopen("http://127.0.0.1:5890/api/status", timeout=1.5) as resp:
                data = json.loads(resp.read().decode("utf-8"))
            return (
                f"Đang chạy • Thiết bị: {data.get('pc')} • IP LAN: {data.get('ip')}:5890 "
                f"• Chế độ: {data.get('mode')}"
            )
        except Exception:
            return "Dịch vụ AirDrop ByHand chưa phản hồi trên cổng 5890."

    def _trigger_test_gesture(self, _btn) -> None:
        try:
            req = urllib.request.Request("http://127.0.0.1:5890/api/pc-start-send", method="POST", data=b"")
            urllib.request.urlopen(req, timeout=2).read()
            self.status_info.set_text("Đã bật camera cử chỉ tay! Giơ 5 ngón rồi nắm tay để thử gửi.")
        except Exception as exc:
            self.status_info.set_text(f"Lỗi kết nối AirDrop ByHand: {exc}")

    def _stop_cam(self, _btn) -> None:
        try:
            req = urllib.request.Request("http://127.0.0.1:5890/api/pc-stop-cam", method="POST", data=b"")
            urllib.request.urlopen(req, timeout=2).read()
            self.status_info.set_text(self._fetch_daemon_status())
        except Exception:
            pass


class TyphonIslandSettingsApp(Adw.Application):
    def __init__(self) -> None:
        super().__init__(application_id="org.typhon.IslandSettings")

    def do_activate(self) -> None:
        win = self.props.active_window or TyphonIslandSettingsWindow(self)
        win.present()


if __name__ == "__main__":
    raise SystemExit(TyphonIslandSettingsApp().run(sys.argv))
