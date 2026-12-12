"""Bridge from Typhon Center UI to native Rust typhon-pkg-engine."""

from __future__ import annotations

import json
import os
import subprocess
from dataclasses import dataclass
from typing import Callable, List, Tuple

LogCallback = Callable[[str], None]

ENGINE_CANDIDATES = [
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "typhon-pkg-engine"),
    os.path.join(
        os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))),
        "rust",
        "target",
        "release",
        "typhon-pkg-engine",
    ),
    "/usr/local/bin/typhon-pkg-engine",
]


def _engine_bin() -> str:
    for path in ENGINE_CANDIDATES:
        if os.path.isfile(path) and os.access(path, os.X_OK):
            return path
    raise FileNotFoundError("Không tìm thấy binary Rust typhon-pkg-engine")


@dataclass
class AppItem:
    id: str
    name: str
    summary: str
    category: str
    source: str
    package: str
    icon: str = "application-x-executable"
    webapp_class: str = ""
    installed: bool = False


def search_apps(query: str, category: str = "Tất cả") -> List[AppItem]:
    res = subprocess.run(
        [_engine_bin(), "search", query, category],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=10,
    )
    if res.returncode != 0:
        return []
    raw = json.loads(res.stdout or "[]")
    return [AppItem(**row) for row in raw]


def run_engine_action(args: List[str], on_log: LogCallback) -> Tuple[bool, str]:
    try:
        proc = subprocess.Popen(
            [_engine_bin(), *args],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
        )
    except Exception as exc:
        return False, f"Không thể gọi typhon-pkg-engine: {exc}"

    assert proc.stdout is not None
    for line in proc.stdout:
        on_log(line.rstrip("\n"))

    code = proc.wait()
    if code == 0:
        return True, "Hoàn tất thành công."
    if code in (126, 127):
        return False, "Đã hủy xác thực mật khẩu hoặc thiếu quyền."
    return False, f"Tiến trình kết thúc với mã lỗi {code}."


def install_app(item: AppItem, on_log: LogCallback) -> Tuple[bool, str]:
    return run_engine_action(
        [
            "install",
            item.source,
            item.id,
            item.name,
            item.package,
            item.icon,
            item.summary,
            item.webapp_class,
        ],
        on_log,
    )


def remove_app(item: AppItem, on_log: LogCallback) -> Tuple[bool, str]:
    return run_engine_action(["remove", item.source, item.id, item.package], on_log)


def run_exe_sandbox(exe_path: str, on_log: LogCallback) -> Tuple[bool, str]:
    return run_engine_action(["run-exe", exe_path], on_log)
