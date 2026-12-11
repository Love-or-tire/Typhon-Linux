"""Curated app catalog & live repository search for Typhon Center."""

from __future__ import annotations

import os
import shutil
import subprocess
from dataclasses import dataclass, field
from typing import List


@dataclass
class AppItem:
    id: str
    name: str
    summary: str
    category: str
    source: str  # "apt", "flatpak", "webapp", "deb_url"
    package: str  # apt package name, flatpak app-id, or webapp URL
    icon: str = "application-x-executable"
    keywords: List[str] = field(default_factory=list)
    webapp_class: str = ""
    installed: bool = False


CURATED_APPS: List[AppItem] = [
    AppItem(
        id="zalo",
        name="Zalo",
        summary="Nhắn tin, gọi video và làm việc nhóm phổ biến tại Việt Nam (chạy cửa sổ riêng siêu nhẹ)",
        category="Liên lạc",
        source="webapp",
        package="https://chat.zalo.me",
        icon="mail-send",
        keywords=["zalo", "chat", "nhắn tin", "việt nam", "call"],
        webapp_class="TyphonZalo",
    ),
    AppItem(
        id="facebook",
        name="Facebook",
        summary="Mạng xã hội Facebook chạy dạng ứng dụng độc lập, tích hợp chặn quảng cáo",
        category="Mạng xã hội",
        source="webapp",
        package="https://www.facebook.com",
        icon="web-browser",
        keywords=["facebook", "fb", "mạng xã hội", "social"],
        webapp_class="TyphonFacebook",
    ),
    AppItem(
        id="messenger",
        name="Messenger",
        summary="Trò chuyện Facebook Messenger cửa sổ riêng biệt, nhận thông báo tức thì",
        category="Liên lạc",
        source="webapp",
        package="https://www.messenger.com",
        icon="user-available",
        keywords=["messenger", "chat", "facebook", "nhắn tin"],
        webapp_class="TyphonMessenger",
    ),
    AppItem(
        id="google-chrome",
        name="Google Chrome",
        summary="Trình duyệt web nhanh, ổn định, tích hợp sẵn chặn quảng cáo Typhon Shield",
        category="Internet",
        source="apt",
        package="google-chrome-stable",
        icon="google-chrome",
        keywords=["chrome", "trình duyệt", "browser", "google", "web"],
    ),
    AppItem(
        id="telegram",
        name="Telegram",
        summary="Ứng dụng nhắn tin siêu nhanh, bảo mật và đồng bộ đa thiết bị",
        category="Liên lạc",
        source="apt",
        package="telegram-desktop",
        icon="telegram",
        keywords=["telegram", "chat", "nhắn tin", "tele"],
    ),
    AppItem(
        id="vlc",
        name="VLC Media Player",
        summary="Trình phát video và nhạc đa định dạng, nhẹ và mượt",
        category="Giải trí",
        source="apt",
        package="vlc",
        icon="vlc",
        keywords=["vlc", "video", "phim", "nhạc", "media", "player"],
    ),
    AppItem(
        id="spotify",
        name="Spotify",
        summary="Nghe nhạc trực tuyến và podcast chất lượng cao",
        category="Giải trí",
        source="flatpak",
        package="com.spotify.Client",
        icon="audio-x-generic",
        keywords=["spotify", "nhạc", "music", "podcast"],
    ),
    AppItem(
        id="discord",
        name="Discord",
        summary="Trò chuyện giọng nói, video và cộng đồng game/làm việc",
        category="Liên lạc",
        source="flatpak",
        package="com.discordapp.Discord",
        icon="call-start",
        keywords=["discord", "voice", "chat", "game"],
    ),
    AppItem(
        id="libreoffice",
        name="LibreOffice",
        summary="Bộ ứng dụng văn phòng Word, Excel, PowerPoint miễn phí tương thích cao",
        category="Văn phòng",
        source="apt",
        package="libreoffice",
        icon="x-office-document",
        keywords=["office", "word", "excel", "powerpoint", "văn phòng", "libreoffice"],
    ),
    AppItem(
        id="onlyoffice",
        name="ONLYOFFICE Desktop",
        summary="Bộ văn phòng giao diện giống Microsoft Office, mở file .docx/.xlsx chuẩn xác",
        category="Văn phòng",
        source="flatpak",
        package="org.onlyoffice.desktopeditors",
        icon="x-office-spreadsheet",
        keywords=["onlyoffice", "word", "excel", "office", "văn phòng"],
    ),
    AppItem(
        id="vscode",
        name="Visual Studio Code",
        summary="Trình soạn thảo mã nguồn phổ biến nhất cho lập trình viên",
        category="Công cụ",
        source="flatpak",
        package="com.visualstudio.code",
        icon="accessories-text-editor",
        keywords=["vscode", "code", "lập trình", "dev", "editor"],
    ),
    AppItem(
        id="steam",
        name="Steam",
        summary="Nền tảng chơi game PC lớn nhất thế giới",
        category="Giải trí",
        source="apt",
        package="steam-installer",
        icon="applications-games",
        keywords=["steam", "game", "chơi game"],
    ),
    AppItem(
        id="youtube",
        name="YouTube",
        summary="Xem video YouTube cửa sổ riêng, tự động chặn quảng cáo qua Chrome Typhon",
        category="Giải trí",
        source="webapp",
        package="https://www.youtube.com",
        icon="video-x-generic",
        keywords=["youtube", "yt", "video", "xem phim"],
        webapp_class="TyphonYouTube",
    ),
    AppItem(
        id="qbittorrent",
        name="qBittorrent",
        summary="Trình tải file Torrent nhẹ, mã nguồn mở, không quảng cáo",
        category="Internet",
        source="apt",
        package="qbittorrent",
        icon="folder-download",
        keywords=["torrent", "qbittorrent", "tải", "download"],
    ),
    AppItem(
        id="obsidian",
        name="Obsidian",
        summary="Ghi chú thông minh dạng Markdown và liên kết tri thức",
        category="Văn phòng",
        source="flatpak",
        package="md.obsidian.Obsidian",
        icon="accessories-dictionary",
        keywords=["obsidian", "note", "ghi chú", "markdown"],
    ),
    AppItem(
        id="thunderbird",
        name="Thunderbird Mail",
        summary="Quản lý nhiều tài khoản email, lịch làm việc và danh bạ",
        category="Văn phòng",
        source="apt",
        package="thunderbird",
        icon="mail-unread",
        keywords=["mail", "email", "thunderbird", "thư"],
    ),
]


def _webapp_desktop_path(app_id: str) -> str:
    return os.path.expanduser(f"~/.local/share/applications/typhon-webapp-{app_id}.desktop")


def is_app_installed(item: AppItem) -> bool:
    """Check whether an AppItem is currently installed."""
    if item.source == "webapp":
        return os.path.exists(_webapp_desktop_path(item.id))

    if item.source == "apt":
        res = subprocess.run(
            ["dpkg-query", "-W", "-f=${Status}", item.package],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        return res.returncode == 0 and "install ok installed" in res.stdout

    if item.source == "flatpak" and shutil.which("flatpak"):
        res = subprocess.run(
            ["flatpak", "info", item.package],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        return res.returncode == 0

    return False


def refresh_installed_flags(items: List[AppItem]) -> List[AppItem]:
    for item in items:
        item.installed = is_app_installed(item)
    return items


def search_curated(query: str, category: str = "Tất cả") -> List[AppItem]:
    q = query.strip().lower()
    results: List[AppItem] = []
    for item in CURATED_APPS:
        if category != "Tất cả" and item.category != category:
            continue
        if not q:
            results.append(item)
            continue
        haystack = " ".join([item.name, item.summary, item.package, *item.keywords]).lower()
        if q in haystack:
            results.append(item)
    return refresh_installed_flags(results)


def search_apt_live(query: str, limit: int = 18) -> List[AppItem]:
    """Query local apt-cache for additional packages matching query."""
    q = query.strip()
    if len(q) < 2 or not shutil.which("apt-cache"):
        return []

    curated_pkgs = {a.package for a in CURATED_APPS if a.source == "apt"}
    try:
        res = subprocess.run(
            ["apt-cache", "search", "--names-only", q],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            timeout=5,
        )
    except Exception:
        return []

    items: List[AppItem] = []
    for line in res.stdout.splitlines():
        if " - " not in line:
            continue
        pkg, desc = line.split(" - ", 1)
        pkg = pkg.strip()
        # Skip low-level libraries, dev headers, and internal packages
        if (
            pkg in curated_pkgs
            or pkg.startswith(("lib", "python3-", "gir1.2-", "fonts-", "node-", "golang-", "r-cran-"))
            or pkg.endswith(("-dev", "-doc", "-dbg", "-dbgsym", "-common", "-data", "-bin", "-l10n"))
        ):
            continue
        items.append(
            AppItem(
                id=f"apt-{pkg}",
                name=pkg,
                summary=desc.strip(),
                category="Kho hệ thống",
                source="apt",
                package=pkg,
                icon="package-x-generic",
            )
        )
        if len(items) >= limit:
            break

    return refresh_installed_flags(items)


def search_flatpak_live(query: str, limit: int = 10) -> List[AppItem]:
    """Query Flatpak remotes (e.g., Flathub) if configured."""
    q = query.strip()
    if len(q) < 2 or not shutil.which("flatpak"):
        return []

    curated_fp = {a.package for a in CURATED_APPS if a.source == "flatpak"}
    try:
        res = subprocess.run(
            ["flatpak", "search", "--columns=name,description,application", q],
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
            timeout=6,
        )
    except Exception:
        return []

    items: List[AppItem] = []
    for line in res.stdout.splitlines():
        parts = line.split("\t")
        if len(parts) < 3:
            continue
        name, desc, app_id = parts[0].strip(), parts[1].strip(), parts[2].strip()
        if not app_id or app_id in curated_fp:
            continue
        items.append(
            AppItem(
                id=f"fp-{app_id}",
                name=name or app_id,
                summary=desc or app_id,
                category="Flatpak",
                source="flatpak",
                package=app_id,
                icon="system-software-install",
            )
        )
        if len(items) >= limit:
            break

    return refresh_installed_flags(items)
