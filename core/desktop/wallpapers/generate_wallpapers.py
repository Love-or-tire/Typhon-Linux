#!/usr/bin/env python3
"""
Trình tạo bộ 10 hình nền 4K (3840x2160) phong cách macOS cho Typhon OS.
Sử dụng toán học float32 + sóng lụa / đồi cát / hào quang đa lớp + triangular dither
để loại bỏ hoàn toàn hiện tượng banding trên màn hình Retina / OLED / HiDPI.
"""

from __future__ import annotations

import argparse
import os
import time
import numpy as np
from PIL import Image

W, H = 3840, 2160


def smoothstep(edge0: float, edge1: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def make_grid() -> tuple[np.ndarray, np.ndarray]:
    y = np.linspace(0.0, 1.0, H, dtype=np.float32)[:, None]
    x = np.linspace(0.0, 1.0, W, dtype=np.float32)[None, :]
    return x, y


def radial_glow(
    u: np.ndarray,
    v: np.ndarray,
    cx: float,
    cy: float,
    rx: float,
    ry: float,
    angle: float = 0.0,
    power: float = 2.2,
) -> np.ndarray:
    dx = u - cx
    dy = v - cy
    if angle != 0.0:
        ca, sa = np.cos(angle), np.sin(angle)
        dx, dy = dx * ca + dy * sa, -dx * sa + dy * ca
    d2 = (dx / rx) ** 2 + (dy / ry) ** 2
    return np.exp(-d2 * power)


def silk_ribbon(
    u: np.ndarray,
    v: np.ndarray,
    y0: float,
    amp1: float,
    freq1: float,
    phase1: float,
    amp2: float,
    freq2: float,
    phase2: float,
    slope: float,
    softness: float,
) -> np.ndarray:
    curve = (
        y0
        + slope * (u - 0.5)
        + amp1 * np.sin(u * freq1 + phase1)
        + amp2 * np.cos(u * freq2 + phase2)
    )
    return smoothstep(curve - softness, curve + softness, v)


def save_dithered(
    out_dir: str,
    filename: str,
    canvas: np.ndarray,
    rng: np.random.Generator,
) -> str:
    # Triangular-like dither (sum of two uniform [-0.6, 0.6]) eliminates 8-bit gradient banding
    dither = (
        rng.uniform(-0.55, 0.55, canvas.shape).astype(np.float32)
        + rng.uniform(-0.55, 0.55, canvas.shape).astype(np.float32)
    )
    arr = np.clip(canvas * 255.0 + dither, 0.0, 255.0).astype(np.uint8)
    path = os.path.join(out_dir, filename)
    Image.fromarray(arr, "RGB").save(path, format="PNG", compress_level=3)
    return path


def paint_gradient(u: np.ndarray, v: np.ndarray, top: tuple, mid: tuple, bot: tuple) -> np.ndarray:
    t = np.clip(v * 0.92 + u * 0.08, 0.0, 1.0)
    c0 = np.array(top, dtype=np.float32)[None, None, :] / 255.0
    c1 = np.array(mid, dtype=np.float32)[None, None, :] / 255.0
    c2 = np.array(bot, dtype=np.float32)[None, None, :] / 255.0
    w1 = smoothstep(0.0, 0.52, t)[..., None]
    w2 = smoothstep(0.45, 1.0, t)[..., None]
    base = c0 * (1.0 - w1) + c1 * w1
    return base * (1.0 - w2) + c2 * w2


def add_layer(img: np.ndarray, mask: np.ndarray, color: tuple, alpha: float) -> np.ndarray:
    col = np.array(color, dtype=np.float32)[None, None, :] / 255.0
    a = np.clip(mask * alpha, 0.0, 1.0)[..., None]
    return img * (1.0 - a) + col * a


def add_screen(img: np.ndarray, mask: np.ndarray, color: tuple, strength: float) -> np.ndarray:
    col = np.array(color, dtype=np.float32)[None, None, :] / 255.0
    g = np.clip(mask * strength, 0.0, 1.0)[..., None] * col
    return 1.0 - (1.0 - img) * (1.0 - g)


def generate_all(out_dir: str) -> list[str]:
    os.makedirs(out_dir, exist_ok=True)
    u, v = make_grid()
    rng = np.random.default_rng(202612)
    written: list[str] = []

    # 1. Typhon Sequoia Sunrise (Light/Warm)
    img = paint_gradient(u, v, (250, 224, 198), (242, 168, 128), (110, 96, 138))
    img = add_screen(img, radial_glow(u, v, 0.68, 0.24, 0.42, 0.34, 0.2, 1.8), (255, 240, 200), 0.72)
    img = add_screen(img, radial_glow(u, v, 0.25, 0.42, 0.45, 0.28, -0.15, 2.0), (255, 185, 145), 0.42)
    r1 = silk_ribbon(u, v, 0.56, 0.045, 4.2, 0.4, 0.018, 9.0, 1.1, -0.10, 0.035)
    r2 = silk_ribbon(u, v, 0.69, 0.038, 5.1, 2.0, 0.015, 11.0, 0.3, 0.08, 0.028)
    r3 = silk_ribbon(u, v, 0.81, 0.025, 6.2, 3.8, 0.012, 13.0, 2.1, -0.05, 0.020)
    img = add_layer(img, r1, (162, 110, 118), 0.58)
    img = add_layer(img, r2, (98, 72, 98), 0.72)
    img = add_layer(img, r3, (54, 44, 68), 0.88)
    written.append(save_dithered(out_dir, "typhon-sequoia-sunrise.png", img, rng))

    # 2. Typhon Sequoia Midnight (Dark)
    img = paint_gradient(u, v, (12, 22, 36), (18, 42, 54), (9, 14, 24))
    img = add_screen(img, radial_glow(u, v, 0.65, 0.25, 0.46, 0.35, 0.15, 1.9), (42, 135, 145), 0.48)
    img = add_screen(img, radial_glow(u, v, 0.30, 0.38, 0.40, 0.30, -0.2, 2.1), (75, 95, 180), 0.30)
    r1 = silk_ribbon(u, v, 0.56, 0.045, 4.2, 0.4, 0.018, 9.0, 1.1, -0.10, 0.035)
    r2 = silk_ribbon(u, v, 0.69, 0.038, 5.1, 2.0, 0.015, 11.0, 0.3, 0.08, 0.028)
    r3 = silk_ribbon(u, v, 0.81, 0.025, 6.2, 3.8, 0.012, 13.0, 2.1, -0.05, 0.020)
    img = add_layer(img, r1, (19, 44, 56), 0.68)
    img = add_layer(img, r2, (13, 28, 39), 0.80)
    img = add_layer(img, r3, (7, 13, 21), 0.92)
    written.append(save_dithered(out_dir, "typhon-sequoia-midnight.png", img, rng))

    # 3. Typhon Sonoma Horizon Light
    img = paint_gradient(u, v, (195, 226, 242), (168, 210, 214), (218, 206, 186))
    img = add_screen(img, radial_glow(u, v, 0.28, 0.24, 0.48, 0.32, 0.1, 1.7), (255, 248, 232), 0.65)
    s1 = silk_ribbon(u, v, 0.50, 0.05, 3.4, 1.2, 0.02, 7.5, 0.5, 0.12, 0.05)
    s2 = silk_ribbon(u, v, 0.64, 0.04, 4.8, 2.6, 0.016, 9.5, 1.8, -0.09, 0.04)
    s3 = silk_ribbon(u, v, 0.78, 0.032, 5.6, 0.4, 0.012, 11.2, 3.0, 0.06, 0.03)
    img = add_layer(img, s1, (124, 174, 166), 0.55)
    img = add_layer(img, s2, (88, 142, 138), 0.70)
    img = add_layer(img, s3, (64, 108, 112), 0.85)
    written.append(save_dithered(out_dir, "typhon-sonoma-horizon-light.png", img, rng))

    # 4. Typhon Sonoma Horizon Dark
    img = paint_gradient(u, v, (14, 28, 42), (20, 48, 62), (11, 19, 28))
    img = add_screen(img, radial_glow(u, v, 0.32, 0.26, 0.45, 0.32, -0.1, 1.9), (48, 155, 165), 0.42)
    img = add_screen(img, radial_glow(u, v, 0.78, 0.42, 0.35, 0.28, 0.2, 2.2), (82, 128, 210), 0.25)
    img = add_layer(img, s1, (22, 58, 66), 0.62)
    img = add_layer(img, s2, (16, 41, 50), 0.76)
    img = add_layer(img, s3, (9, 21, 29), 0.90)
    written.append(save_dithered(out_dir, "typhon-sonoma-horizon-dark.png", img, rng))

    # 5. Typhon Ventura Amber Bloom (Light/Warm Sculptural)
    img = paint_gradient(u, v, (252, 232, 210), (244, 190, 142), (214, 122, 86))
    img = add_screen(img, radial_glow(u, v, 0.50, 0.48, 0.44, 0.42, 0.4, 1.8), (255, 228, 178), 0.68)
    petal1 = radial_glow(u, v, 0.45 + 0.08 * np.sin(v * 4.0), 0.54, 0.24, 0.42, -0.45, 2.3)
    petal2 = radial_glow(u, v, 0.58 - 0.06 * np.cos(v * 4.5), 0.50, 0.22, 0.38, 0.35, 2.5)
    rim = np.clip((petal1 * (1.0 - petal2)) * 2.2, 0.0, 1.0)
    img = add_layer(img, petal1, (238, 134, 62), 0.52)
    img = add_layer(img, petal2, (252, 176, 86), 0.48)
    img = add_screen(img, rim, (255, 240, 200), 0.42)
    written.append(save_dithered(out_dir, "typhon-ventura-amber-bloom.png", img, rng))

    # 6. Typhon Ventura Obsidian Bloom (Dark Sculptural)
    img = paint_gradient(u, v, (14, 14, 20), (24, 20, 32), (10, 10, 15))
    img = add_screen(img, radial_glow(u, v, 0.52, 0.48, 0.38, 0.38, 0.3, 2.0), (190, 62, 88), 0.44)
    img = add_screen(img, radial_glow(u, v, 0.44, 0.55, 0.32, 0.34, -0.4, 2.2), (240, 128, 64), 0.28)
    img = add_layer(img, petal1, (44, 26, 48), 0.58)
    img = add_layer(img, petal2, (24, 22, 34), 0.54)
    img = add_screen(img, rim, (255, 132, 105), 0.45)
    written.append(save_dithered(out_dir, "typhon-ventura-obsidian-bloom.png", img, rng))

    # 7. Typhon Monterey Silk Day
    img = paint_gradient(u, v, (240, 232, 248), (222, 198, 240), (186, 156, 226))
    m1 = silk_ribbon(u, v, 0.34, 0.08, 4.5, 0.2, 0.03, 9.0, 1.4, -0.18, 0.06)
    m2 = silk_ribbon(u, v, 0.54, 0.07, 3.8, 2.1, 0.025, 8.2, 0.6, 0.14, 0.055)
    m3 = silk_ribbon(u, v, 0.72, 0.06, 5.2, 1.0, 0.02, 10.5, 2.4, -0.10, 0.05)
    img = add_layer(img, m1, (206, 138, 228), 0.46)
    img = add_layer(img, m2, (168, 108, 214), 0.54)
    img = add_layer(img, m3, (124, 78, 192), 0.62)
    img = add_screen(img, radial_glow(u, v, 0.75, 0.22, 0.40, 0.30, 0.0, 2.0), (255, 225, 248), 0.45)
    written.append(save_dithered(out_dir, "typhon-monterey-silk-day.png", img, rng))

    # 8. Typhon Monterey Silk Night
    img = paint_gradient(u, v, (18, 12, 36), (34, 18, 66), (14, 10, 28))
    img = add_screen(img, radial_glow(u, v, 0.72, 0.26, 0.42, 0.32, 0.2, 1.9), (156, 64, 212), 0.44)
    img = add_layer(img, m1, (76, 34, 128), 0.52)
    img = add_layer(img, m2, (52, 24, 104), 0.62)
    img = add_layer(img, m3, (28, 14, 62), 0.74)
    img = add_screen(img, np.abs(m1 - m2), (225, 118, 245), 0.24)
    written.append(save_dithered(out_dir, "typhon-monterey-silk-night.png", img, rng))

    # 9. Typhon Titanium Mist (Light Silver/Blue Frosted Glass Match)
    img = paint_gradient(u, v, (238, 242, 248), (214, 224, 238), (188, 202, 222))
    img = add_screen(img, radial_glow(u, v, 0.30, 0.28, 0.48, 0.38, -0.25, 1.7), (255, 255, 255), 0.55)
    img = add_screen(img, radial_glow(u, v, 0.75, 0.72, 0.42, 0.34, 0.3, 1.8), (185, 212, 245), 0.48)
    wave = silk_ribbon(u, v, 0.52, 0.06, 3.2, 0.8, 0.02, 7.2, 1.7, -0.15, 0.08)
    img = add_layer(img, wave, (176, 194, 218), 0.35)
    written.append(save_dithered(out_dir, "typhon-titanium-mist.png", img, rng))

    # 10. Typhon Cosmos Nebula (Deep OLED Indigo/Crimson Signature Match)
    img = paint_gradient(u, v, (7, 8, 14), (16, 12, 28), (6, 6, 11))
    neb1 = radial_glow(u, v, 0.36 + 0.06 * np.sin(v * 5.0), 0.44, 0.36, 0.28, -0.35, 1.9)
    neb2 = radial_glow(u, v, 0.68 - 0.05 * np.cos(v * 4.5), 0.58, 0.38, 0.30, 0.42, 1.8)
    neb3 = silk_ribbon(u, v, 0.48, 0.09, 4.0, 0.5, 0.03, 8.8, 2.0, -0.22, 0.07)
    img = add_screen(img, neb1, (225, 36, 86), 0.46)
    img = add_screen(img, neb2, (64, 92, 224), 0.42)
    img = add_layer(img, neb3, (12, 11, 22), 0.45)
    img = add_screen(img, neb1 * neb2, (255, 148, 185), 0.35)
    written.append(save_dithered(out_dir, "typhon-cosmos-nebula.png", img, rng))

    return written


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--out-dir",
        default=os.path.expanduser("~/.local/share/backgrounds/typhon-macos"),
        help="Thư mục lưu 10 hình nền 4K",
    )
    args = parser.parse_args()
    t0 = time.time()
    paths = generate_all(args.out_dir)
    print(f"Đã tạo {len(paths)} hình nền 4K trong {time.time() - t0:.2f}s tại {args.out_dir}")
    for p in paths:
        print(" -", os.path.basename(p))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
