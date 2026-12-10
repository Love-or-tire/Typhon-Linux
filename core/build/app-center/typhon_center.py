#!/usr/bin/env python3
"""Typhon Center — Kho ứng dụng tối giản chuẩn App Store / Google Play."""

from __future__ import annotations

import concurrent.futures
import math
import os
import re
import subprocess
import sys
import threading
from typing import Dict, List, Set, Tuple

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gio, GLib, Gtk

from flathub_client import fetch_flathub_browse, fetch_flathub_search, fetch_squircle_icon
from rust_bridge import AppItem, install_app, remove_app, run_exe_sandbox, search_apps

ICON_EXECUTOR = concurrent.futures.ThreadPoolExecutor(max_workers=8)

BASE_DIR = os.path.dirname(os.path.abspath(__file__))
ICONS_DIR = os.path.join(BASE_DIR, "icons")
ASSETS_DIR = os.path.join(os.path.dirname(BASE_DIR), "assets")

SIDEBAR_CATEGORIES: List[Tuple[str, str, str]] = [
    ("Tất cả", "Khám phá", "view-grid-symbolic"),
    ("Game & Windows", "Game & .exe", "input-gaming-symbolic"),
    ("Liên lạc", "Liên lạc", "mail-send-symbolic"),
    ("Mạng xã hội", "Mạng xã hội", "system-users-symbolic"),
    ("Internet", "Internet", "web-browser-symbolic"),
    ("Giải trí", "Giải trí", "multimedia-player-symbolic"),
    ("Văn phòng", "Văn phòng", "x-office-document-symbolic"),
    ("Công cụ", "Công cụ", "applications-engineering-symbolic"),
]

APP_CSS = """
window, .background {
    background-color: #0b0b0e;
    color: #f4f4f5;
}
headerbar {
    background-color: #0b0b0e;
    background-image: none;
    border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    box-shadow: none;
}
.sidebar {
    background-color: #101015;
    border-right: 1px solid rgba(255, 255, 255, 0.06);
    padding: 16px 10px;
}
.brand-title {
    font-weight: 800;
    font-size: 16px;
    color: #ffffff;
}
button.nav-btn {
    background-color: transparent;
    background-image: none;
    border: none;
    box-shadow: none;
    border-radius: 10px;
    padding: 9px 12px;
    color: #a1a1aa;
    font-weight: 600;
    font-size: 13.5px;
}
button.nav-btn:hover {
    background-color: rgba(255, 255, 255, 0.06);
    color: #ffffff;
}
button.nav-btn:checked {
    background-color: rgba(225, 29, 72, 0.20);
    color: #fb7185;
}
button.exe-btn {
    background-color: #1b1b23;
    background-image: none;
    border: 1px solid rgba(225, 29, 72, 0.45);
    box-shadow: none;
    border-radius: 12px;
    padding: 10px 12px;
    color: #fda4af;
    font-weight: 700;
    font-size: 13px;
}
button.exe-btn:hover {
    background-color: #e11d48;
    color: #ffffff;
}
entry.search-input {
    background-color: #16161d;
    background-image: none;
    border: 1px solid rgba(255, 255, 255, 0.09);
    border-radius: 999px;
    padding: 6px 14px;
    color: #ffffff;
    box-shadow: none;
}
.section-heading {
    font-size: 18px;
    font-weight: 800;
    color: #ffffff;
}
.app-card {
    background-color: #14141a;
    border-radius: 18px;
    padding: 14px 16px;
    border: 1px solid rgba(255, 255, 255, 0.06);
}
.app-card:hover {
    background-color: #191922;
    border-color: rgba(255, 255, 255, 0.12);
}
.app-name {
    font-weight: 700;
    font-size: 14.5px;
    color: #ffffff;
}
.app-cat {
    font-size: 12px;
    color: #9ca3af;
}
button.get-btn {
    background-color: #e11d48;
    background-image: none;
    border: none;
    box-shadow: none;
    color: #ffffff;
    font-weight: 700;
    font-size: 13px;
    border-radius: 999px;
    padding: 7px 18px;
    min-width: 82px;
}
button.get-btn:hover {
    background-color: #f43f5e;
}
button.installed-btn {
    background-color: #24242f;
    background-image: none;
    border: none;
    box-shadow: none;
    color: #d4d4d8;
    font-weight: 700;
    font-size: 12.5px;
    border-radius: 999px;
    padding: 7px 16px;
    min-width: 82px;
}
button.installed-btn:hover {
    background-color: #323240;
    color: #ffffff;
}
"""


class CircularProgressRing(Gtk.DrawingArea):
    """App Store / Google Play style spinning circular progress ring with % label."""

    def __init__(self, size: int = 44) -> None:
        super().__init__()
        self.set_content_width(size)
        self.set_content_height(size)
        self.progress = 0.0  # 0..100
        self.angle = 0.0
        self._active = False
        self.set_draw_func(self._on_draw)

    def start(self) -> None:
        self._active = True
        self.progress = 5.0
        GLib.timeout_add(40, self._tick)

    def set_progress(self, pct: float) -> None:
        self.progress = max(self.progress, min(100.0, pct))
        self.queue_draw()

    def stop(self) -> None:
        self._active = False

    def _tick(self) -> bool:
        if not self._active:
            return False
        self.angle = (self.angle + 0.16) % (2.0 * math.pi)
        # Gentle creep up to 92% while waiting for backend milestones
        if self.progress < 92.0:
            self.progress += 0.35
        self.queue_draw()
        return True

    def _on_draw(self, _area, cr, width, height) -> None:
        cx, cy = width / 2.0, height / 2.0
        radius = min(width, height) / 2.0 - 4.0

        # Background track circle
        cr.set_line_width(3.2)
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.14)
        cr.arc(cx, cy, radius, 0, 2.0 * math.pi)
        cr.stroke()

        # Progress arc (crimson)
        start_a = -math.pi / 2.0
        sweep = (self.progress / 100.0) * 2.0 * math.pi
        cr.set_source_rgba(0.88, 0.11, 0.28, 1.0)
        cr.arc(cx, cy, radius, start_a, start_a + max(sweep, 0.25))
        cr.stroke()

        # Subtle spinning highlight arc
        cr.set_line_width(2.0)
        cr.set_source_rgba(1.0, 0.45, 0.56, 0.95)
        cr.arc(cx, cy, radius, self.angle, self.angle + 0.7)
        cr.stroke()

        # Center percentage text
        pct_text = f"{int(self.progress)}%"
        cr.select_font_face("Sans", 0, 1)
        cr.set_font_size(10.5)
        ext = cr.text_extents(pct_text)
        cr.set_source_rgba(0.98, 0.98, 0.99, 1.0)
        cr.move_to(cx - ext.width / 2.0 - ext.x_bearing, cy + ext.height / 2.0)
        cr.show_text(pct_text)


class TyphonCenterWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application) -> None:
        super().__init__(application=app, title="Typhon Center")
        self.set_default_size(1040, 680)
        self.current_category = "Tất cả"
        self.search_timer_id = 0
        self.active_rings: Dict[str, CircularProgressRing] = {}

        self._apply_css()
        self._build_ui()
        self._refresh_list()

    def _apply_css(self) -> None:
        provider = Gtk.CssProvider()
        provider.load_from_data(APP_CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_USER,
        )

    def _build_ui(self) -> None:
        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.set_content(root)

        # Clean HeaderBar with pill search
        header = Adw.HeaderBar()
        self.search_entry = Gtk.SearchEntry()
        self.search_entry.set_placeholder_text("Tìm ứng dụng, game...")
        self.search_entry.set_size_request(420, -1)
        self.search_entry.add_css_class("search-input")
        self.search_entry.connect("search-changed", self._on_search_changed)
        header.set_title_widget(self.search_entry)
        root.append(header)

        # Main split: Sidebar + App Grid
        body = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=0)
        body.set_vexpand(True)
        root.append(body)

        # Left Sidebar
        sidebar = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        sidebar.set_size_request(205, -1)
        sidebar.add_css_class("sidebar")

        brand_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        brand_row.set_margin_bottom(14)
        brand_row.set_margin_start(4)
        store_icon = os.path.join(ASSETS_DIR, "typhon-center-icon.png")
        if os.path.exists(store_icon):
            pic = Gtk.Picture.new_for_filename(store_icon)
            pic.set_size_request(34, 34)
            pic.set_can_shrink(True)
            brand_row.append(pic)
        b_title = Gtk.Label(label="Typhon Center", xalign=0)
        b_title.add_css_class("brand-title")
        brand_row.append(b_title)
        sidebar.append(brand_row)

        self.nav_buttons: List[Gtk.ToggleButton] = []
        for idx, (cat_key, label, icon_name) in enumerate(SIDEBAR_CATEGORIES):
            btn = Gtk.ToggleButton()
            btn.add_css_class("nav-btn")
            row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            ic = Gtk.Image.new_from_icon_name(icon_name)
            ic.set_pixel_size(16)
            lbl = Gtk.Label(label=label, xalign=0)
            row.append(ic)
            row.append(lbl)
            btn.set_child(row)
            if idx == 0:
                btn.set_active(True)
            btn.connect("toggled", self._on_category_toggled, cat_key)
            sidebar.append(btn)
            self.nav_buttons.append(btn)

        spacer = Gtk.Box()
        spacer.set_vexpand(True)
        sidebar.append(spacer)

        exe_btn = Gtk.Button(label="Mở file .exe / .msi")
        exe_btn.add_css_class("exe-btn")
        exe_btn.connect("clicked", self._on_pick_exe_clicked)
        sidebar.append(exe_btn)

        body.append(sidebar)

        # Right Scrollable Store Grid
        scrolled = Gtk.ScrolledWindow()
        scrolled.set_hexpand(True)
        scrolled.set_vexpand(True)
        scrolled.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)

        content_col = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        content_col.set_margin_top(18)
        content_col.set_margin_bottom(24)
        content_col.set_margin_start(22)
        content_col.set_margin_end(22)
        scrolled.set_child(content_col)
        body.append(scrolled)

        self.section_label = Gtk.Label(label="Khám phá", xalign=0)
        self.section_label.add_css_class("section-heading")
        content_col.append(self.section_label)

        self.flow = Gtk.FlowBox()
        self.flow.set_selection_mode(Gtk.SelectionMode.NONE)
        self.flow.set_homogeneous(True)
        self.flow.set_min_children_per_line(1)
        self.flow.set_max_children_per_line(2)
        self.flow.set_column_spacing(12)
        self.flow.set_row_spacing(12)
        content_col.append(self.flow)

    def _on_category_toggled(self, btn: Gtk.ToggleButton, category: str) -> None:
        if not btn.get_active():
            return
        self.current_category = category
        for other in self.nav_buttons:
            if other is not btn and other.get_active():
                other.set_active(False)
        self._refresh_list()

    def _on_search_changed(self, _entry: Gtk.SearchEntry) -> None:
        if self.search_timer_id:
            GLib.source_remove(self.search_timer_id)
        self.search_timer_id = GLib.timeout_add(220, self._trigger_search)

    def _trigger_search(self) -> bool:
        self.search_timer_id = 0
        self._refresh_list()
        return False

    def _clear_grid(self) -> None:
        child = self.flow.get_first_child()
        while child is not None:
            nxt = child.get_next_sibling()
            self.flow.remove(child)
            child = nxt

    def _installed_flatpaks(self) -> Set[str]:
        try:
            out = subprocess.check_output(
                ["flatpak", "list", "--app", "--columns=application"],
                stderr=subprocess.DEVNULL,
                text=True,
                timeout=3,
            )
            return {line.strip() for line in out.splitlines() if line.strip()}
        except Exception:
            return set()

    def _refresh_list(self) -> None:
        query = self.search_entry.get_text().strip()
        category = self.current_category

        def worker() -> None:
            local_items = search_apps(query, category)
            seen_pkgs = {it.package.lower() for it in local_items}
            installed_fp = self._installed_flatpaks()

            if query:
                remote_items = fetch_flathub_search(query, installed_fp, limit=30)
            else:
                remote_items = fetch_flathub_browse(category, installed_fp, limit=36)

            merged = list(local_items)
            for r in remote_items:
                if r.package.lower() not in seen_pkgs:
                    seen_pkgs.add(r.package.lower())
                    merged.append(r)

            GLib.idle_add(self._render_items, merged, query, category)

        threading.Thread(target=worker, daemon=True).start()

    def _render_items(self, items: List[AppItem], query: str, category: str) -> bool:
        self._clear_grid()
        if query:
            self.section_label.set_text(f"Kết quả cho \"{query}\"")
        else:
            self.section_label.set_text("Khám phá" if category == "Tất cả" else category)

        if not items:
            empty = Gtk.Label(label=f"Không tìm thấy \"{query}\"")
            empty.set_margin_top(40)
            empty.add_css_class("app-cat")
            self.flow.append(empty)
            return False

        for item in items:
            self.flow.append(self._build_app_card(item))
        return False

    def _make_app_icon(self, item: AppItem) -> Gtk.Widget:
        squircle_png = os.path.join(ICONS_DIR, f"{item.id}.png")
        if os.path.exists(squircle_png):
            pic = Gtk.Picture.new_for_filename(squircle_png)
            pic.set_size_request(54, 54)
            pic.set_can_shrink(True)
            pic.set_valign(Gtk.Align.CENTER)
            return pic

        # Remote publisher icon URL from Flathub server -> download & macOS-squircle async
        if item.icon.startswith("http"):
            pic = Gtk.Picture()
            pic.set_size_request(54, 54)
            pic.set_can_shrink(True)
            pic.set_valign(Gtk.Align.CENTER)

            def load_remote() -> None:
                cached = fetch_squircle_icon(item.id, item.icon)
                if cached:
                    GLib.idle_add(pic.set_filename, cached)

            ICON_EXECUTOR.submit(load_remote)
            return pic

        img = Gtk.Image.new_from_icon_name(item.icon)
        img.set_pixel_size(48)
        img.set_valign(Gtk.Align.CENTER)
        return img

    def _build_app_card(self, item: AppItem) -> Gtk.Widget:
        card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=14)
        card.add_css_class("app-card")

        card.append(self._make_app_icon(item))

        info = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
        info.set_hexpand(True)
        info.set_valign(Gtk.Align.CENTER)

        name_lbl = Gtk.Label(label=item.name, xalign=0)
        name_lbl.add_css_class("app-name")
        name_lbl.set_ellipsize(3)
        info.append(name_lbl)

        sub_lbl = Gtk.Label(label=item.category, xalign=0)
        sub_lbl.add_css_class("app-cat")
        info.append(sub_lbl)

        card.append(info)

        # Action container: switches cleanly between Button <-> CircularProgressRing (%)
        action_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL)
        action_box.set_valign(Gtk.Align.CENTER)

        if item.installed:
            btn = Gtk.Button(label="Gỡ")
            btn.add_css_class("installed-btn")
            btn.connect("clicked", self._on_action_clicked, item, False, action_box)
        else:
            btn = Gtk.Button(label="Cài đặt")
            btn.add_css_class("get-btn")
            btn.connect("clicked", self._on_action_clicked, item, True, action_box)

        action_box.append(btn)
        card.append(action_box)
        return card

    def _on_action_clicked(
        self, _btn: Gtk.Button, item: AppItem, do_install: bool, action_box: Gtk.Box
    ) -> None:
        # Swap button for App Store style circular progress ring with %
        child = action_box.get_first_child()
        while child is not None:
            nxt = child.get_next_sibling()
            action_box.remove(child)
            child = nxt

        ring = CircularProgressRing(44)
        action_box.append(ring)
        ring.start()

        pct_re = re.compile(r"PROGRESS:(\d+)")

        def on_line(line: str) -> None:
            m = pct_re.search(line)
            if m:
                val = float(m.group(1))
                GLib.idle_add(ring.set_progress, val)

        def worker() -> None:
            fn = install_app if do_install else remove_app
            ok, _msg = fn(item, on_line)

            def finish() -> bool:
                if ok:
                    ring.set_progress(100.0)
                ring.stop()
                GLib.timeout_add(350, self._refresh_after_action)
                return False

            GLib.idle_add(finish)

        threading.Thread(target=worker, daemon=True).start()

    def _refresh_after_action(self) -> bool:
        self._refresh_list()
        return False

    def _on_pick_exe_clicked(self, _btn: Gtk.Button) -> None:
        dialog = Gtk.FileDialog()
        dialog.set_title("Chọn file .exe hoặc .msi")
        flt = Gtk.FileFilter()
        flt.set_name("Ứng dụng Windows (*.exe, *.msi)")
        for pat in ("*.exe", "*.EXE", "*.msi", "*.MSI"):
            flt.add_pattern(pat)
        filters = Gio.ListStore.new(Gtk.FileFilter)
        filters.append(flt)
        dialog.set_filters(filters)
        dialog.open(self, None, self._on_exe_selected)

    def _on_exe_selected(self, dialog: Gtk.FileDialog, result: Gio.AsyncResult) -> None:
        try:
            gfile = dialog.open_finish(result)
        except Exception:
            return
        if not gfile:
            return
        exe_path = gfile.get_path()
        if not exe_path:
            return

        threading.Thread(
            target=lambda: run_exe_sandbox(exe_path, lambda _line: None),
            daemon=True,
        ).start()


class TyphonCenterApp(Adw.Application):
    def __init__(self) -> None:
        super().__init__(
            application_id="org.typhon.Center",
            flags=Gio.ApplicationFlags.FLAGS_NONE,
        )

    def do_activate(self) -> None:
        win = self.props.active_window
        if not win:
            win = TyphonCenterWindow(self)
        win.present()


def main() -> int:
    app = TyphonCenterApp()
    return app.run(sys.argv)


if __name__ == "__main__":
    raise SystemExit(main())
