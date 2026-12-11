"""Live Flathub server catalog client + automatic macOS squircle icon cache."""

from __future__ import annotations

import io
import json
import os
import time
import urllib.parse
import urllib.request
from typing import Dict, List, Optional

from PIL import Image

from rust_bridge import AppItem

CACHE_DIR = os.path.expanduser("~/.cache/typhon-center")
ICON_CACHE_DIR = os.path.join(CACHE_DIR, "icons")
API_CACHE_DIR = os.path.join(CACHE_DIR, "api")
os.makedirs(ICON_CACHE_DIR, exist_ok=True)
os.makedirs(API_CACHE_DIR, exist_ok=True)

HEADERS = {"User-Agent": "TyphonCenter/1.0"}

# Map Typhon Center categories to Flathub server categories
FLATHUB_CATEGORY_MAP: Dict[str, str] = {
    "Tất cả": "popular",
    "Game & Windows": "game",
    "Liên lạc": "network",
    "Mạng xã hội": "network",
    "Internet": "network",
    "Giải trí": "audiovideo",
    "Văn phòng": "office",
    "Công cụ": "utility",
}

_SQUIRCLE_MASK_128: Optional[Image.Image] = None


def _get_squircle_mask() -> Image.Image:
    global _SQUIRCLE_MASK_128
    if _SQUIRCLE_MASK_128 is not None:
        return _SQUIRCLE_MASK_128
    size = 128
    s2 = size * 2
    mask = Image.new("L", (s2, s2), 0)
    px = mask.load()
    half = (s2 - 1) / 2.0
    r = half * 0.96
    n = 4.6
    for y in range(s2):
        dy = abs((y - half) / r)
        yn = dy ** n
        for x in range(s2):
            dx = abs((x - half) / r)
            if (dx ** n + yn) <= 1.0:
                px[x, y] = 255
    _SQUIRCLE_MASK_128 = mask.resize((size, size), Image.Resampling.LANCZOS)
    return _SQUIRCLE_MASK_128


def fetch_squircle_icon(app_id: str, icon_url: str) -> Optional[str]:
    """Download official publisher icon from server and cache as macOS squircle PNG."""
    if not icon_url or not icon_url.startswith("http"):
        return None
    safe_id = "".join(c if c.isalnum() or c in ".-_" else "_" for c in app_id)
    dest = os.path.join(ICON_CACHE_DIR, f"{safe_id}.png")
    if os.path.exists(dest):
        return dest
    try:
        req = urllib.request.Request(icon_url, headers=HEADERS)
        with urllib.request.urlopen(req, timeout=4) as resp:
            data = resp.read()
        im = Image.open(io.BytesIO(data)).convert("RGBA")
        canvas = Image.new("RGBA", (128, 128), (24, 24, 30, 255))
        px0 = im.getpixel((0, 0))
        if px0[3] < 40:
            inner = im.resize((98, 98), Image.Resampling.LANCZOS)
            canvas.alpha_composite(inner, (15, 15))
        else:
            inner = im.resize((128, 128), Image.Resampling.LANCZOS)
            canvas.alpha_composite(inner, (0, 0))
        canvas.putalpha(_get_squircle_mask())
        canvas.save(dest, "PNG", optimize=True)
        return dest
    except Exception:
        return None


def _fetch_json_cached(cache_key: str, url: str, body: Optional[bytes] = None, ttl: int = 1800) -> dict:
    cache_file = os.path.join(API_CACHE_DIR, f"{cache_key}.json")
    if body is None and os.path.exists(cache_file):
        age = time.time() - os.path.getmtime(cache_file)
        if age < ttl:
            try:
                with open(cache_file, "r", encoding="utf-8") as f:
                    return json.load(f)
            except Exception:
                pass
    try:
        headers = {**HEADERS}
        if body is not None:
            headers["Content-Type"] = "application/json"
        req = urllib.request.Request(url, data=body, headers=headers)
        with urllib.request.urlopen(req, timeout=5) as resp:
            data = json.loads(resp.read().decode("utf-8"))
        if body is None:
            with open(cache_file, "w", encoding="utf-8") as f:
                json.dump(data, f)
        return data
    except Exception:
        return {}


def _hits_to_items(hits: list, fallback_cat: str, installed_fp: set) -> List[AppItem]:
    items: List[AppItem] = []
    for hit in hits:
        app_id = hit.get("app_id") or hit.get("id") or ""
        name = hit.get("name") or app_id
        summary = hit.get("summary") or ""
        icon_url = hit.get("icon") or ""
        if not app_id:
            continue
        items.append(
            AppItem(
                id=app_id,
                name=name,
                summary=summary,
                category=fallback_cat,
                source="flatpak",
                package=app_id,
                icon=icon_url or "system-software-install",
                webapp_class="",
                installed=app_id in installed_fp,
            )
        )
    return items


def fetch_flathub_browse(category: str, installed_fp: set, limit: int = 36) -> List[AppItem]:
    """Fetch popular/category apps directly from Flathub servers."""
    key = FLATHUB_CATEGORY_MAP.get(category, "popular")
    if key == "popular":
        url = f"https://flathub.org/api/v2/collection/popular?page=1&per_page={limit}"
    else:
        url = f"https://flathub.org/api/v2/collection/category/{key}?page=1&per_page={limit}"
    data = _fetch_json_cached(f"cat_{key}", url)
    hits = data.get("hits", [])
    return _hits_to_items(hits, category if category != "Tất cả" else "Phổ biến", installed_fp)


def fetch_flathub_search(query: str, installed_fp: set, limit: int = 30) -> List[AppItem]:
    """Live server search against Flathub's entire catalog (~2,500+ desktop apps)."""
    if len(query.strip()) < 2:
        return []
    payload = json.dumps({"query": query.strip(), "hits_per_page": limit}).encode("utf-8")
    data = _fetch_json_cached(
        f"q_{urllib.parse.quote_plus(query.strip())}",
        "https://flathub.org/api/v2/search",
        body=payload,
        ttl=0,
    )
    hits = data.get("hits", [])
    return _hits_to_items(hits, "Kho trực tuyến", installed_fp)
