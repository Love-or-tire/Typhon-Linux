#!/usr/bin/env python3
"""
Typhon Settings — Bảng điều khiển hợp nhất cho các tính năng hệ điều hành Typhon Linux:
1. Giao diện & Thanh Dock (Traffic Lights macOS, Ẩn Top Bar khi Toàn màn hình, Dock Magnification & Autohide, Genie Minimize, Bộ sưu tập 10 hình nền 4K macOS).
2. Dynamic Island & Thông báo (Vị trí/Kiểu hiển thị, Gom nhóm thông báo thông minh, Tiện ích CPU/RAM/Nhiệt độ, Hiệu ứng Face ID / Touch ID).
3. Share ByHand (Chia sẻ không chạm bằng cử chỉ tay, Ghép đôi LAN, Thư mục nhận tệp, Thời gian chờ camera).
4. Hệ thống & Hiệu năng (Chế độ năng lượng, RAM nén zram, Chẩn đoán TyHelp, Trạng thái hệ thống bất biến A/B OTA).
"""

from __future__ import annotations

import glob
import json
import os
import shutil
import subprocess
import sys

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gio, GLib, Gtk

CFG_PATH = os.path.expanduser("~/.config/typhon/airdrop-byhand.json")
WALLPAPER_DIRS = [
    os.path.expanduser("~/.local/share/backgrounds/typhon-macos"),
    "/usr/share/backgrounds/typhon",
]

ISLE_SCHEMA_DIRS = [
    "/usr/share/gnome-shell/extensions/sharebyhand@typhon.os/schemas",
    "/usr/share/gnome-shell/extensions/isle@zickrian.github.io/schemas",
    "/usr/share/typhon/core/airdrop/schemas",
]
DOCK_SCHEMA_DIRS = [
    "/usr/share/gnome-shell/extensions/typhon-dock@typhon.os/schemas",
]
VITALS_SCHEMA_DIRS = [
    "/usr/share/gnome-shell/extensions/Vitals@CoreCoding.com/schemas",
]

CSS = """
window, .background { background-color: #0d0d11; color: #f4f4f6; }
headerbar { background-color: rgba(20, 20, 26, 0.92); background-image: none; border-bottom: 1px solid rgba(255,255,255,0.08); }
.card-box { background-color: #16161d; border-radius: 14px; padding: 16px; border: 1px solid rgba(255,255,255,0.08); }
.sec-title { font-size: 15px; font-weight: 700; color: #ffffff; }
.hint { font-size: 12px; color: #a1a1aa; }
.pill-good { background-color: rgba(39, 201, 63, 0.16); color: #4ade80; border-radius: 999px; padding: 4px 10px; font-size: 12px; font-weight: 600; }
button.primary-btn { background-color: #0A84FF; background-image: none; border: none; color: #fff; font-weight: 600; border-radius: 9px; padding: 7px 14px; }
button.primary-btn:hover { background-color: #3399ff; }
button.subtle-btn { background-color: #242430; background-image: none; border: 1px solid rgba(255,255,255,0.08); color: #e4e4e7; font-weight: 600; border-radius: 9px; padding: 7px 12px; }
button.subtle-btn:hover { background-color: #2e2e3d; }
"""


def load_schema_settings(schema_id: str, extra_dirs: list[str] | None = None) -> Gio.Settings | None:
    default_src = Gio.SettingsSchemaSource.get_default()
    if default_src:
        schema = default_src.lookup(schema_id, True)
        if schema:
            return Gio.Settings.new_full(schema, None, None)
    for d in extra_dirs or []:
        if os.path.isdir(d) and os.path.isfile(os.path.join(d, "gschemas.compiled")):
            try:
                src = Gio.SettingsSchemaSource.new_from_directory(d, default_src, False)
                schema = src.lookup(schema_id, True)
                if schema:
                    return Gio.Settings.new_full(schema, None, None)
            except Exception:
                continue
    return None


def load_airdrop_cfg() -> dict:
    default = {
        "enabled": True,
        "auto_clipboard_cam": True,
        "cam_timeout_secs": 30,
        "inbox_dir": os.path.expanduser("~/Downloads/Share ByHand"),
        "auto_open_images": True,
        "device_name": open("/etc/hostname", encoding="utf-8").read().strip() if os.path.exists("/etc/hostname") else "Typhon",
        "lan_enabled": True,
        "require_pairing": True,
        "max_upload_mb": 4096,
    }
    if os.path.exists(CFG_PATH):
        try:
            with open(CFG_PATH, "r", encoding="utf-8") as f:
                default.update(json.load(f))
        except Exception:
            pass
    return default


def save_airdrop_cfg(cfg: dict) -> None:
    os.makedirs(os.path.dirname(CFG_PATH), exist_ok=True)
    with open(CFG_PATH, "w", encoding="utf-8") as f:
        json.dump(cfg, f, indent=2, ensure_ascii=False)


def discover_wallpapers() -> list[tuple[str, str]]:
    found: list[tuple[str, str]] = []
    seen: set[str] = set()
    for d in WALLPAPER_DIRS:
        if not os.path.isdir(d):
            continue
        for p in sorted(glob.glob(os.path.join(d, "*.png")) + glob.glob(os.path.join(d, "*.jpg"))):
            base = os.path.basename(p)
            if base in seen:
                continue
            seen.add(base)
            pretty = (
                base.replace("typhon-", "")
                .replace(".png", "")
                .replace(".jpg", "")
                .replace("-", " ")
                .title()
            )
            found.append((f"Typhon {pretty}", p))
    return found


def system_summary() -> dict[str, str]:
    mem_total = "N/A"
    zram_info = "Đang tắt"
    swappiness = "10"
    try:
        with open("/proc/meminfo", encoding="utf-8") as f:
            for line in f:
                if line.startswith("MemTotal:"):
                    kb = int(line.split()[1])
                    mem_total = f"{kb / (1024 * 1024):.1f} GB"
                    break
    except Exception:
        pass
    try:
        with open("/proc/swaps", encoding="utf-8") as f:
            for line in f:
                if "zram" in line:
                    cols = line.split()
                    zram_info = f"Đang bật ({int(cols[2]) / (1024 * 1024):.1f} GB zram nén)"
                    break
    except Exception:
        pass
    try:
        with open("/proc/sys/vm/swappiness", encoding="utf-8") as f:
            swappiness = f.read().strip()
    except Exception:
        pass
    ro_usr = "Read-Only (Bất biến)" if not os.access("/usr", os.W_OK) else "Read-Write (Dev Sandbox)"
    return {
        "mem_total": mem_total,
        "zram": zram_info,
        "swappiness": swappiness,
        "rootfs_mode": ro_usr,
    }


class TyphonSettingsWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application) -> None:
        super().__init__(application=app, title="Cài đặt Hệ thống Typhon")
        self.set_default_size(820, 660)

        self.cfg = load_airdrop_cfg()
        self.shell_gs = load_schema_settings("org.gnome.shell")
        self.iface_gs = load_schema_settings("org.gnome.desktop.interface")
        self.bg_gs = load_schema_settings("org.gnome.desktop.background")
        self.lock_gs = load_schema_settings("org.gnome.desktop.screensaver")
        self.dock_gs = load_schema_settings("org.gnome.shell.extensions.dash-to-dock", DOCK_SCHEMA_DIRS)
        self.isle_gs = load_schema_settings("org.gnome.shell.extensions.isle", ISLE_SCHEMA_DIRS)
        self.vitals_gs = load_schema_settings("org.gnome.shell.extensions.vitals", VITALS_SCHEMA_DIRS)

        display = Gdk.Display.get_default()
        if display:
            prov = Gtk.CssProvider()
            prov.load_from_data(CSS.encode("utf-8"))
            Gtk.StyleContext.add_provider_for_display(display, prov, Gtk.STYLE_PROVIDER_PRIORITY_USER)

        toast_overlay = Adw.ToastOverlay()
        self._toast_overlay = toast_overlay
        self.set_content(toast_overlay)

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        toast_overlay.set_child(root)

        header = Adw.HeaderBar()
        switcher = Adw.ViewSwitcher()
        stack = Adw.ViewStack()
        switcher.set_stack(stack)
        switcher.set_policy(Adw.ViewSwitcherPolicy.WIDE)
        header.set_title_widget(switcher)
        root.append(header)

        stack.add_titled_with_icon(
            self._build_appearance_page(),
            "appearance",
            "Giao diện & Dock",
            "preferences-desktop-appearance-symbolic",
        )
        stack.add_titled_with_icon(
            self._build_island_page(),
            "island",
            "Dynamic Island",
            "preferences-system-notifications-symbolic",
        )
        stack.add_titled_with_icon(
            self._build_sharebyhand_page(),
            "sharebyhand",
            "Share ByHand",
            "send-to-symbolic",
        )
        stack.add_titled_with_icon(
            self._build_system_page(),
            "system",
            "Hệ thống & Hiệu năng",
            "utilities-system-monitor-symbolic",
        )

        stack_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, vexpand=True)
        stack_box.append(stack)
        root.append(stack_box)

    def _toast(self, msg: str) -> None:
        self._toast_overlay.add_toast(Adw.Toast.new(msg))

    def _is_ext_enabled(self, uuid: str) -> bool:
        if not self.shell_gs:
            return False
        return uuid in self.shell_gs.get_strv("enabled-extensions")

    def _set_ext_enabled(self, uuid: str, enabled: bool) -> None:
        if not self.shell_gs:
            return
        cur = list(self.shell_gs.get_strv("enabled-extensions"))
        if enabled and uuid not in cur:
            cur.append(uuid)
            self.shell_gs.set_strv("enabled-extensions", cur)
        elif not enabled and uuid in cur:
            cur.remove(uuid)
            self.shell_gs.set_strv("enabled-extensions", cur)

    def _page_scroll(self) -> tuple[Gtk.ScrolledWindow, Gtk.Box]:
        scroll = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        clamp = Adw.Clamp(maximum_size=720, margin_top=18, margin_bottom=24, margin_start=18, margin_end=18)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=16)
        clamp.set_child(box)
        scroll.set_child(clamp)
        return scroll, box

    def _build_appearance_page(self) -> Gtk.Widget:
        scroll, box = self._page_scroll()

        # Traffic lights & Window Controls group
        grp_win = Adw.PreferencesGroup(
            title="Cửa sổ & Thanh điều khiển chuẩn macOS",
            description="Đèn giao thông 12px đồng nhất, chia cửa sổ trên nút xanh lá và tự ẩn Top Bar khi toàn màn hình.",
        )
        row_tl = Adw.SwitchRow(
            title="Nút cửa sổ macOS Traffic Lights & Tiling nút xanh",
            subtitle="Đỏ (Đóng), Vàng (Thu nhỏ Genie), Xanh (Toàn màn hình / Giữ để chia đôi màn hình)",
            active=self._is_ext_enabled("typhon-window-controls@typhon.os"),
        )
        row_tl.connect(
            "notify::active",
            lambda r, _: (
                self._set_ext_enabled("typhon-window-controls@typhon.os", r.get_active()),
                self._toast("Đã cập nhật nút điều khiển cửa sổ macOS"),
            ),
        )
        grp_win.add(row_tl)

        if self.iface_gs:
            is_dark = self.iface_gs.get_string("color-scheme") == "prefer-dark"
            row_dark = Adw.SwitchRow(
                title="Giao diện Kính mờ Tối (Dark Frosted Glass)",
                subtitle="Đồng bộ bảng màu tối trên GTK3, GTK4/Libadwaita, menu chuột phải và trình duyệt",
                active=is_dark,
            )
            row_dark.connect(
                "notify::active",
                lambda r, _: self.iface_gs.set_string(
                    "color-scheme", "prefer-dark" if r.get_active() else "prefer-light"
                ),
            )
            grp_win.add(row_dark)
        box.append(grp_win)

        # Dock group
        grp_dock = Adw.PreferencesGroup(
            title="Thanh Dock & Hiệu ứng Genie",
            description="Tự động ẩn thông minh, phóng đại sóng mượt Raised-Cosine và thu nhỏ hút về biểu tượng.",
        )
        if self.dock_gs:
            row_autohide = Adw.SwitchRow(
                title="Tự động ẩn thanh Dock (Auto-hide)",
                subtitle="Tự trượt xuống sau khi đăng nhập và hiện mượt khi đưa chuột xuống cạnh dưới",
                active=self.dock_gs.get_boolean("autohide"),
            )
            row_autohide.connect(
                "notify::active",
                lambda r, _: self.dock_gs.set_boolean("autohide", r.get_active()),
            )
            grp_dock.add(row_autohide)

            adj = Gtk.Adjustment(
                value=self.dock_gs.get_int("dash-max-icon-size"),
                lower=36,
                upper=72,
                step_increment=2,
            )
            row_size = Adw.SpinRow(
                title="Kích thước biểu tượng thanh Dock (px)",
                subtitle="Mặc định chuẩn macOS: 56 px (phóng đại sóng lên 1.5x khi rê chuột)",
                adjustment=adj,
            )
            row_size.connect(
                "notify::value",
                lambda r, _: self.dock_gs.set_int("dash-max-icon-size", int(r.get_value())),
            )
            grp_dock.add(row_size)
        box.append(grp_dock)

        # Wallpapers group
        wallpapers = discover_wallpapers()
        grp_wp = Adw.PreferencesGroup(
            title=f"Bộ sưu tập Hình nền 4K phong cách macOS ({len(wallpapers)} ảnh)",
            description="Tối ưu tương phản cho hiệu ứng kính mờ sáng/tối, đã loại bỏ toàn bộ hình nền Ubuntu cũ.",
        )
        if wallpapers and self.bg_gs:
            names = Gtk.StringList.new([n for n, _ in wallpapers])
            row_wp = Adw.ComboRow(
                title="Chọn nhanh hình nền màn hình & màn hình khóa",
                model=names,
            )
            cur_uri = self.bg_gs.get_string("picture-uri-dark") or self.bg_gs.get_string("picture-uri")
            for idx, (_, path) in enumerate(wallpapers):
                if cur_uri.endswith(os.path.basename(path)):
                    row_wp.set_selected(idx)
                    break

            def on_wp_selected(r, _):
                sel = r.get_selected()
                if 0 <= sel < len(wallpapers):
                    _, chosen_path = wallpapers[sel]
                    uri = GLib.filename_to_uri(chosen_path, None)
                    self.bg_gs.set_string("picture-uri", uri)
                    self.bg_gs.set_string("picture-uri-dark", uri)
                    if self.lock_gs:
                        self.lock_gs.set_string("picture-uri", uri)
                    self._toast(f"Đã đặt hình nền: {wallpapers[sel][0]}")

            row_wp.connect("notify::selected", on_wp_selected)
            grp_wp.add(row_wp)

        row_open_gnome_bg = Adw.ActionRow(
            title="Mở thư viện hình nền đầy đủ trong Cài đặt GNOME",
            subtitle="Xem trước trực quan cả 10 hình nền 4K Sáng/Tối",
        )
        btn_bg = Gtk.Button(label="Mở Giao diện", valign=Gtk.Align.CENTER)
        btn_bg.add_css_class("subtle-btn")
        btn_bg.connect("clicked", lambda *_: subprocess.Popen(["gnome-control-center", "background"]))
        row_open_gnome_bg.add_suffix(btn_bg)
        grp_wp.add(row_open_gnome_bg)
        box.append(grp_wp)

        return scroll

    def _build_island_page(self) -> Gtk.Widget:
        scroll, box = self._page_scroll()

        grp_island = Adw.PreferencesGroup(
            title="Dynamic Island (Tích hợp gốc hệ điều hành)",
            description="Thay thế đồng hồ Ubuntu mặc định; gom nhóm thông báo theo ứng dụng & hội thoại tin nhắn, kèm hiệu ứng xác thực Face ID / Touch ID.",
        )

        row_status = Adw.ActionRow(
            title="Trạng thái Gom nhóm Thông báo & Xác thực Face ID",
            subtitle="Ứng dụng thường gom theo app_id (1 icon); Zalo/Telegram/Messenger tách riêng theo hội thoại",
        )
        badge = Gtk.Label(label="Đang hoạt động", valign=Gtk.Align.CENTER)
        badge.add_css_class("pill-good")
        row_status.add_suffix(badge)
        grp_island.add(row_status)

        if self.isle_gs:
            keys = set(self.isle_gs.list_keys())
            if "replace-osd" in keys:
                row_osd = Adw.SwitchRow(
                    title="Hiển thị Âm lượng & Độ sáng trên Dynamic Island",
                    subtitle="Thay thế hộp thoại OSD mặc định của GNOME bằng thanh trạng thái mượt trên đảo",
                    active=self.isle_gs.get_boolean("replace-osd"),
                )
                row_osd.connect(
                    "notify::active",
                    lambda r, _: self.isle_gs.set_boolean("replace-osd", r.get_active()),
                )
                grp_island.add(row_osd)
            if "alerts-over-fullscreen" in keys:
                row_fs = Adw.SwitchRow(
                    title="Ẩn hoàn toàn Dynamic Island khi xem Toàn màn hình",
                    subtitle="Chuẩn macOS: ẩn 100% khi fullscreen, trượt mượt xuống khi rê chuột lên mép trên",
                    active=not self.isle_gs.get_boolean("alerts-over-fullscreen"),
                )
                row_fs.connect(
                    "notify::active",
                    lambda r, _: self.isle_gs.set_boolean("alerts-over-fullscreen", not r.get_active()),
                )
                grp_island.add(row_fs)

        box.append(grp_island)

        # CPU / RAM / Temp System Monitor Widgets
        grp_vitals = Adw.PreferencesGroup(
            title="Tiện ích Giám sát CPU, RAM & Nhiệt độ trên Thanh trạng thái",
            description="Đọc trực tiếp bất đồng bộ từ /proc & sysfs với chu kỳ tối ưu (0% nghẽn CPU).",
        )
        row_vitals = Adw.SwitchRow(
            title="Hiển thị thông số CPU / RAM / Nhiệt độ thời gian thực",
            subtitle="Tích hợp trực tiếp trên góc phải thanh trạng thái hệ thống",
            active=self._is_ext_enabled("Vitals@CoreCoding.com"),
        )
        row_vitals.connect(
            "notify::active",
            lambda r, _: self._set_ext_enabled("Vitals@CoreCoding.com", r.get_active()),
        )
        grp_vitals.add(row_vitals)

        if self.vitals_gs and "update-time" in set(self.vitals_gs.list_keys()):
            adj_v = Gtk.Adjustment(
                value=self.vitals_gs.get_int("update-time"),
                lower=2,
                upper=15,
                step_increment=1,
            )
            row_poll = Adw.SpinRow(
                title="Chu kỳ làm mới cảm biến (giây)",
                subtitle="Khuyến nghị 4–5 giây để tiết kiệm pin tối đa và giữ UI luôn mượt 60/120Hz",
                adjustment=adj_v,
            )
            row_poll.connect(
                "notify::value",
                lambda r, _: self.vitals_gs.set_int("update-time", int(r.get_value())),
            )
            grp_vitals.add(row_poll)

        box.append(grp_vitals)
        return scroll

    def _build_sharebyhand_page(self) -> Gtk.Widget:
        scroll, box = self._page_scroll()

        grp = Adw.PreferencesGroup(
            title="Share ByHand (Tính năng chia sẻ cử chỉ tay trong Dynamic Island)",
            description="Chia sẻ tệp, hình ảnh và liên kết tức thì giữa máy tính Typhon và điện thoại qua cử chỉ tay hoặc menu chuột phải.",
        )

        row_en = Adw.SwitchRow(
            title="Bật dịch vụ Share ByHand",
            subtitle="Cho phép gửi/nhận tệp từ Dynamic Island và mục 'Share ByHand' trong menu chuột phải",
            active=bool(self.cfg.get("enabled", True)),
        )
        row_cam = Adw.SwitchRow(
            title="Nhận diện cử chỉ tay qua Camera",
            subtitle="Tự động kích hoạt gửi nhanh khi sao chép tệp hoặc vẫy tay truyền sang thiết bị ghép đôi",
            active=bool(self.cfg.get("auto_clipboard_cam", True)),
        )
        row_pair = Adw.SwitchRow(
            title="Yêu cầu xác nhận ghép đôi bảo mật (Require Pairing)",
            subtitle="Chỉ nhận tệp từ thiết bị đã xác thực khóa ghép đôi trên mạng nội bộ",
            active=bool(self.cfg.get("require_pairing", True)),
        )
        row_inbox = Adw.EntryRow(
            title="Thư mục lưu tệp nhận được",
            text=str(self.cfg.get("inbox_dir", os.path.expanduser("~/Downloads/Share ByHand"))),
        )

        def save_all(*_):
            self.cfg["enabled"] = row_en.get_active()
            self.cfg["auto_clipboard_cam"] = row_cam.get_active()
            self.cfg["require_pairing"] = row_pair.get_active()
            self.cfg["inbox_dir"] = row_inbox.get_text().strip() or os.path.expanduser("~/Downloads/Share ByHand")
            save_airdrop_cfg(self.cfg)
            self._toast("Đã lưu cấu hình Share ByHand")

        for w in (row_en, row_cam, row_pair):
            w.connect("notify::active", save_all)
        row_inbox.connect("apply", save_all)

        grp.add(row_en)
        grp.add(row_cam)
        grp.add(row_pair)
        grp.add(row_inbox)
        box.append(grp)
        return scroll

    def _build_system_page(self) -> Gtk.Widget:
        scroll, box = self._page_scroll()
        info = system_summary()

        grp_perf = Adw.PreferencesGroup(
            title="Hiệu năng Hệ thống & Kiến trúc Hệ điều hành",
            description="Trạng thái tối ưu bộ nhớ, khởi động nhanh và phân vùng hệ thống Typhon Linux.",
        )

        for title, val in (
            ("Tổng bộ nhớ vật lý (RAM)", info["mem_total"]),
            ("Bộ nhớ nén tốc độ cao (zram)", info["zram"]),
            ("Độ ưu tiên hoán đổi (vm.swappiness)", info["swappiness"]),
            ("Chế độ phân vùng hệ thống (/usr)", info["rootfs_mode"]),
        ):
            r = Adw.ActionRow(title=title)
            lbl = Gtk.Label(label=val, valign=Gtk.Align.CENTER)
            lbl.add_css_class("hint")
            r.add_suffix(lbl)
            grp_perf.add(r)

        row_emoji = Adw.ActionRow(
            title="Bảng chọn Biểu tượng cảm xúc nhanh (Super + .)",
            subtitle="Hỗ trợ tìm kiếm tiếng Việt, Kaomoji, Ký tự đặc biệt và tự động chép nhanh",
        )
        btn_emoji = Gtk.Button(label="Mở thử", valign=Gtk.Align.CENTER)
        btn_emoji.add_css_class("subtle-btn")
        emoji_cmd = os.path.expanduser("~/.local/bin/typhon-emoji-picker")
        if not os.path.isfile(emoji_cmd):
            emoji_cmd = "/usr/local/bin/typhon-emoji-picker"
        btn_emoji.connect("clicked", lambda *_: subprocess.Popen([emoji_cmd]))
        row_emoji.add_suffix(btn_emoji)
        grp_perf.add(row_emoji)

        if os.path.isfile("/home/phuc/typhon-src/core/build/tyhelp/tyhelp.py") or shutil.which("tyhelp"):
            row_help = Adw.ActionRow(
                title="Trung tâm Chẩn đoán & Tự phục hồi TyHelp",
                subtitle="Kiểm tra sức khỏe dịch vụ, mạng, DNS chặn quảng cáo và sửa lỗi hệ thống",
            )
            btn_help = Gtk.Button(label="Mở TyHelp", valign=Gtk.Align.CENTER)
            btn_help.add_css_class("primary-btn")
            cmd = [shutil.which("tyhelp")] if shutil.which("tyhelp") else ["python3", "/home/phuc/typhon-src/core/build/tyhelp/tyhelp.py"]
            btn_help.connect("clicked", lambda *_: subprocess.Popen(cmd))
            row_help.add_suffix(btn_help)
            grp_perf.add(row_help)

        box.append(grp_perf)
        return scroll


class TyphonSettingsApp(Adw.Application):
    def __init__(self) -> None:
        super().__init__(application_id="io.typhon.Settings", flags=Gio.ApplicationFlags.FLAGS_NONE)

    def do_activate(self) -> None:
        win = self.props.active_window
        if not win:
            win = TyphonSettingsWindow(self)
        win.present()


def main() -> int:
    if "--self-test" in sys.argv:
        # Non-GUI smoke verification of config, wallpaper discovery, and system summary
        cfg = load_airdrop_cfg()
        wps = discover_wallpapers()
        summary = system_summary()
        assert isinstance(cfg, dict) and "enabled" in cfg
        assert len(wps) >= 10, f"Expected >=10 curated macOS wallpapers, found {len(wps)}"
        assert "mem_total" in summary
        print(f"TYPHON SETTINGS SELF-TEST OK: {len(wps)} wallpapers, zram={summary['zram']}")
        return 0

    app = TyphonSettingsApp()
    return app.run(sys.argv)


if __name__ == "__main__":
    sys.exit(main())
