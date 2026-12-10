"""Background command runner for Typhon Center (runs hidden terminal + pkexec auth)."""

from __future__ import annotations

import os
import shlex
import shutil
import subprocess
from typing import Callable, List, Tuple

from catalog import AppItem, _webapp_desktop_path

LogCallback = Callable[[str], None]


def _detect_chrome_bin() -> str:
    for candidate in ("google-chrome-stable", "google-chrome", "chromium", "chromium-browser"):
        found = shutil.which(candidate)
        if found:
            return found
    return "google-chrome-stable"


def install_webapp(item: AppItem, on_log: LogCallback) -> Tuple[bool, str]:
    """Install a standalone WebApp launcher (e.g., Zalo, Facebook) without needing root."""
    desktop_path = _webapp_desktop_path(item.id)
    os.makedirs(os.path.dirname(desktop_path), exist_ok=True)
    chrome = _detect_chrome_bin()
    wm_class = item.webapp_class or f"Typhon{item.id.capitalize()}"

    content = f"""[Desktop Entry]
Version=1.0
Type=Application
Name={item.name}
Comment={item.summary}
Exec={chrome} --app={item.package} --class={wm_class}
Icon={item.icon}
Terminal=false
Categories=Network;Chat;
StartupWMClass={wm_class}
"""
    on_log(f"Đang tạo ứng dụng độc lập {item.name} ({item.package})...")
    with open(desktop_path, "w", encoding="utf-8") as f:
        f.write(content)
    os.chmod(desktop_path, 0o755)
    on_log(f"Đã tạo lối tắt tại {desktop_path}")
    return True, f"Đã cài đặt {item.name} thành công."


def remove_webapp(item: AppItem, on_log: LogCallback) -> Tuple[bool, str]:
    desktop_path = _webapp_desktop_path(item.id)
    if os.path.exists(desktop_path):
        os.remove(desktop_path)
        on_log(f"Đã gỡ bỏ {desktop_path}")
        return True, f"Đã gỡ {item.name}."
    return False, f"Không tìm thấy lối tắt của {item.name}."


def _run_stream(cmd: List[str], on_log: LogCallback) -> Tuple[bool, str]:
    on_log("$ " + " ".join(shlex.quote(c) for c in cmd))
    try:
        proc = subprocess.Popen(
            cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
            env={**os.environ, "DEBIAN_FRONTEND": "noninteractive"},
        )
    except Exception as exc:
        return False, f"Không thể khởi chạy lệnh: {exc}"

    assert proc.stdout is not None
    for line in proc.stdout:
        on_log(line.rstrip("\n"))

    code = proc.wait()
    if code == 0:
        return True, "Hoàn tất thành công."
    if code == 126 or code == 127:
        return False, "Đã hủy xác thực mật khẩu hoặc thiếu quyền thực thi."
    return False, f"Tiến trình kết thúc với mã lỗi {code}."


def install_app(item: AppItem, on_log: LogCallback) -> Tuple[bool, str]:
    """Install an AppItem via hidden terminal / pkexec password prompt."""
    if item.source == "webapp":
        return install_webapp(item, on_log)

    if item.source == "apt":
        shell_cmd = f"apt-get update -qq && apt-get install -y {shlex.quote(item.package)}"
        return _run_stream(["pkexec", "bash", "-c", shell_cmd], on_log)

    if item.source == "flatpak":
        if not shutil.which("flatpak"):
            return False, "Chưa có Flatpak trên hệ thống."
        # Ensure flathub remote exists at user level so no root needed if possible
        _run_stream(
            [
                "flatpak",
                "remote-add",
                "--user",
                "--if-not-exists",
                "flathub",
                "https://dl.flathub.org/repo/flathub.flatpakrepo",
            ],
            on_log,
        )
        return _run_stream(["flatpak", "install", "--user", "-y", "flathub", item.package], on_log)

    return False, f"Nguồn cài đặt chưa hỗ trợ: {item.source}"


def remove_app(item: AppItem, on_log: LogCallback) -> Tuple[bool, str]:
    """Remove an AppItem via hidden terminal / pkexec password prompt."""
    if item.source == "webapp":
        return remove_webapp(item, on_log)

    if item.source == "apt":
        shell_cmd = f"apt-get remove -y {shlex.quote(item.package)} && apt-get autoremove -y"
        return _run_stream(["pkexec", "bash", "-c", shell_cmd], on_log)

    if item.source == "flatpak":
        return _run_stream(["flatpak", "uninstall", "-y", item.package], on_log)

    return False, f"Nguồn gỡ cài đặt chưa hỗ trợ: {item.source}"
