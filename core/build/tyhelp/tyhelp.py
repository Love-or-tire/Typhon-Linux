#!/usr/bin/env python3
"""TyHelp — Trung tâm chẩn đoán, tự sửa chữa và khôi phục hệ thống Typhon."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import threading

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gio, GLib, Gtk

BASE_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

CSS = """
window, .background { background-color: #0b0b0e; color: #f4f4f5; }
headerbar { background-color: #0e0e13; background-image: none; border-bottom: 1px solid rgba(255,255,255,0.06); }
.card { background-color: #14141a; border-radius: 16px; padding: 16px; border: 1px solid rgba(255,255,255,0.07); }
.title-lg { font-size: 18px; font-weight: 800; color: #ffffff; }
.metric-val { font-size: 15px; font-weight: 700; color: #ffffff; }
.muted { font-size: 12px; color: #a1a1aa; }
.ok-badge { color: #34d399; font-weight: 700; }
.warn-badge { color: #fb7185; font-weight: 700; }
button.fix-btn { background-color: #e11d48; background-image: none; border: none; color: #fff; font-weight: 700; border-radius: 12px; padding: 10px 18px; }
button.fix-btn:hover { background-color: #f43f5e; }
button.sub-btn { background-color: #22222c; background-image: none; border: none; color: #e4e4e7; font-weight: 600; border-radius: 10px; padding: 9px 14px; }
button.sub-btn:hover { background-color: #2e2e3b; }
"""


TELEMETRY_CONF = "/etc/typhon/telemetry.conf"
TELEMETRY_TOGGLE = "/usr/libexec/typhon/telemetry-toggle"


def _telemetry_enabled() -> bool:
    try:
        with open(TELEMETRY_CONF, encoding="utf-8") as f:
            for line in f:
                key, _, val = line.partition("=")
                if key.strip() == "enabled":
                    return val.strip().lower() == "true"
    except OSError:
        pass
    return False


# The system service tyhelpd (core/rust/services/tyhelpd) does the work; this window never runs as root.
HELP_NAME = "io.typhon.Help1"
HELP_PATH = "/io/typhon/Help1"
ROOT_REPAIRS = ("packages", "network", "cleanup")
USER_UNITS = ("airdrop-byhand.service", "isled.service", "typhon-powerd.service")
ADBLOCK_DNS = ("94.140.14.14", "adguard")


def _help_call(method: str, args: GLib.Variant | None, timeout_ms: int) -> tuple:
    bus = Gio.bus_get_sync(Gio.BusType.SYSTEM, None)
    reply = bus.call_sync(
        HELP_NAME, HELP_PATH, HELP_NAME, method, args, None,
        Gio.DBusCallFlags.ALLOW_INTERACTIVE_AUTHORIZATION, timeout_ms, None,
    )
    return reply.unpack()


def diagnosis_view(report: dict, adblock: bool) -> dict:
    """Turns the service's report into the fields the window shows."""
    issues = []
    if report.get("broken_packages"):
        issues.append("Phát hiện gói cài đặt bị gián đoạn (có thể tự sửa 1-chạm).")
    if report.get("failed_units"):
        issues.append("Dịch vụ lỗi: " + ", ".join(report["failed_units"][:3]))
    if not adblock:
        issues.append("DNS chặn quảng cáo Typhon chưa kích hoạt.")
    battery = report.get("battery")
    if battery:
        percent = f"{battery['percent']}% ({battery['status']})"
        health = battery.get("health_percent")
        health_text = f"{health}%" if health is not None else "không rõ"
    else:
        percent, health_text = "Nguồn điện trực tiếp", "Không có pin"
    return {
        "battery": percent,
        "battery_health": health_text,
        "disk": report.get("disk", "?"),
        "memory": report.get("memory", "?"),
        "adblock_dns": adblock,
        "issues": issues,
    }


def diagnose() -> dict:
    report = json.loads(_help_call("Diagnose", None, 20_000)[0])
    status = subprocess.run(["resolvectl", "status"], capture_output=True, text=True, timeout=5).stdout
    return diagnosis_view(report, any(marker in status for marker in ADBLOCK_DNS))


def repair(action: str) -> int:
    """Runs one repair; 0 on success. `services` needs no privileges, the rest go to tyhelpd."""
    code = 0
    if action in ("services", "full-auto"):
        for unit in USER_UNITS:
            # try-restart leaves units that are not running or not installed alone.
            subprocess.run(["systemctl", "--user", "try-restart", unit], check=False)
    wanted = ROOT_REPAIRS if action == "full-auto" else (action,)
    for name in (n for n in wanted if n in ROOT_REPAIRS):
        # A dialog may wait for the password and apt may be slow: allow ten minutes.
        result, _log = _help_call("Repair", GLib.Variant("(s)", (name,)), 600_000)
        code = code or result
    return code


class TyHelpWindow(Adw.ApplicationWindow):
    def __init__(self, app: Adw.Application) -> None:
        super().__init__(application=app, title="TyHelp")
        self.set_default_size(780, 620)

        prov = Gtk.CssProvider()
        prov.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), prov, Gtk.STYLE_PROVIDER_PRIORITY_USER
        )

        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.set_content(root)

        header = Adw.HeaderBar()
        header.set_title_widget(Gtk.Label(label="TyHelp — Hỗ trợ & Khôi phục Typhon"))
        root.append(header)

        scroll = Gtk.ScrolledWindow()
        scroll.set_vexpand(True)
        body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        body.set_margin_top(18)
        body.set_margin_bottom(22)
        body.set_margin_start(22)
        body.set_margin_end(22)
        scroll.set_child(body)
        root.append(scroll)

        # Health Summary Card
        top_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        top_card.add_css_class("card")
        row_h = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        self.health_title = Gtk.Label(label="Đang kiểm tra sức khỏe hệ thống...", xalign=0)
        self.health_title.add_css_class("title-lg")
        self.health_title.set_hexpand(True)
        self.spinner = Gtk.Spinner()
        row_h.append(self.health_title)
        row_h.append(self.spinner)
        top_card.append(row_h)

        self.metrics_lbl = Gtk.Label(label="", xalign=0)
        self.metrics_lbl.add_css_class("muted")
        self.metrics_lbl.set_wrap(True)
        top_card.append(self.metrics_lbl)

        self.issues_lbl = Gtk.Label(label="", xalign=0)
        self.issues_lbl.set_wrap(True)
        top_card.append(self.issues_lbl)

        cta_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        self.auto_fix_btn = Gtk.Button(label="Tự động sửa toàn diện (1-chạm)")
        self.auto_fix_btn.add_css_class("fix-btn")
        self.auto_fix_btn.connect("clicked", lambda _b: self._run_repair("full-auto", "Sửa toàn diện"))

        rescan_btn = Gtk.Button(label="Quét lại")
        rescan_btn.add_css_class("sub-btn")
        rescan_btn.connect("clicked", lambda _b: self._diagnose())
        cta_row.append(self.auto_fix_btn)
        cta_row.append(rescan_btn)
        top_card.append(cta_row)
        body.append(top_card)

        # Quick Repair Tools Grid
        tools_card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        tools_card.add_css_class("card")
        tl = Gtk.Label(label="Công cụ khôi phục nhanh", xalign=0)
        tl.add_css_class("title-lg")
        tools_card.append(tl)

        grid = Gtk.FlowBox()
        grid.set_selection_mode(Gtk.SelectionMode.NONE)
        grid.set_homogeneous(True)
        grid.set_max_children_per_line(2)
        grid.set_column_spacing(10)
        grid.set_row_spacing(10)

        for label, act in [
            ("Sửa lỗi gói cài đặt", "packages"),
            ("Khôi phục Mạng & Chặn quảng cáo", "network"),
            ("Khởi động lại Dynamic Island & AirDrop", "services"),
            ("Dọn rác & giải phóng ổ đĩa", "cleanup"),
        ]:
            b = Gtk.Button(label=label)
            b.add_css_class("sub-btn")
            b.connect("clicked", lambda _btn, a=act, l=label: self._run_repair(a, l))
            grid.append(b)
        tools_card.append(grid)
        body.append(tools_card)

        # Privacy: automatic error reports are on by default, the user can turn them off here.
        priv_card = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        priv_card.add_css_class("card")
        priv_text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        priv_text.set_hexpand(True)
        pt = Gtk.Label(label="Gửi báo cáo lỗi tự động", xalign=0)
        pt.add_css_class("metric-val")
        pd = Gtk.Label(
            label="Mỗi 6 giờ gửi các dòng log lỗi hệ thống (đã che tên người dùng) để nhóm Typhon sửa lỗi. Tắt để không gửi gì.",
            xalign=0,
        )
        pd.add_css_class("muted")
        pd.set_wrap(True)
        priv_text.append(pt)
        priv_text.append(pd)
        self.telemetry_switch = Gtk.Switch(valign=Gtk.Align.CENTER)
        self.telemetry_switch.set_active(_telemetry_enabled())
        self.telemetry_switch.connect("state-set", self._on_telemetry_toggled)
        priv_card.append(priv_text)
        priv_card.append(self.telemetry_switch)
        body.append(priv_card)

        # Action feedback
        self.feedback_lbl = Gtk.Label(label="", xalign=0)
        self.feedback_lbl.add_css_class("muted")
        self.feedback_lbl.set_wrap(True)
        body.append(self.feedback_lbl)

        self._diagnose()

    def _on_telemetry_toggled(self, switch: Gtk.Switch, state: bool) -> bool:
        def worker() -> None:
            # pkexec asks for the admin password; the helper edits the config and the timer.
            res = subprocess.run(["pkexec", TELEMETRY_TOGGLE, "on" if state else "off"])
            GLib.idle_add(done, res.returncode == 0)

        def done(ok: bool) -> bool:
            if ok:
                switch.set_state(state)
                self.feedback_lbl.set_text(
                    "Đã bật gửi báo cáo lỗi tự động." if state else "Đã tắt gửi báo cáo lỗi tự động."
                )
            else:
                switch.set_active(_telemetry_enabled())
                switch.set_state(_telemetry_enabled())
                self.feedback_lbl.set_text("Không đổi được cài đặt báo cáo lỗi (cần quyền quản trị).")
            return False

        threading.Thread(target=worker, daemon=True).start()
        return True  # the state is applied in done() once the change succeeded

    def _diagnose(self) -> None:
        self.spinner.start()
        self.health_title.set_text("Đang quét hệ thống và nhật ký lỗi...")

        def worker() -> None:
            try:
                data = diagnose()
            except Exception as exc:
                data = {"error": str(exc)}
            GLib.idle_add(self._apply_diag, data)

        threading.Thread(target=worker, daemon=True).start()

    def _apply_diag(self, data: dict) -> bool:
        self.spinner.stop()
        if "error" in data:
            self.health_title.set_text("Không thể đọc chẩn đoán")
            self.issues_lbl.set_text(data["error"])
            return False

        issues = data.get("issues", [])
        if not issues:
            self.health_title.set_text("Typhon đang hoạt động ổn định")
            self.issues_lbl.set_text("Không phát hiện sự cố nghiêm trọng trong nhật ký hệ thống.")
            self.issues_lbl.remove_css_class("warn-badge")
            self.issues_lbl.add_css_class("ok-badge")
        else:
            self.health_title.set_text(f"Phát hiện {len(issues)} vấn đề cần xử lý")
            self.issues_lbl.set_text("• " + "\n• ".join(issues))
            self.issues_lbl.remove_css_class("ok-badge")
            self.issues_lbl.add_css_class("warn-badge")

        adblock = "Đang bật" if data.get("adblock_dns") else "Chưa bật"
        self.metrics_lbl.set_text(
            f"Pin: {data.get('battery')} (Sức khỏe: {data.get('battery_health')})  •  "
            f"RAM: {data.get('memory')}  •  Ổ đĩa: {data.get('disk')}  •  Chặn quảng cáo DNS: {adblock}"
        )
        return False

    def _run_repair(self, action: str, title: str) -> None:
        self.spinner.start()
        self.feedback_lbl.set_text(f"Đang chạy: {title}... (nhập mật khẩu nếu hệ thống hỏi)")

        def worker() -> None:
            try:
                code = repair(action)
                msg = f"Đã hoàn tất: {title}." if code == 0 else f"Chưa hoàn tất ({title}) — mã {code}."
            except GLib.Error as exc:
                msg = f"Chưa hoàn tất ({title}): {exc.message}"
            GLib.idle_add(self._finish_repair, msg)

        threading.Thread(target=worker, daemon=True).start()

    def _finish_repair(self, msg: str) -> bool:
        self.spinner.stop()
        self.feedback_lbl.set_text(msg)
        self._diagnose()
        return False


class TyHelpApp(Adw.Application):
    def __init__(self) -> None:
        super().__init__(application_id="org.typhon.TyHelp")

    def do_activate(self) -> None:
        win = self.props.active_window or TyHelpWindow(self)
        win.present()


if __name__ == "__main__":
    raise SystemExit(TyHelpApp().run(sys.argv))
