# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
"""Compose real engine-rendered skirmish-pack frames into the gameplay GIF."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

SRC = (Path(__file__).resolve().parents[2] / "target/pure-ini-showcase/world/pure-ini")
OUT = (Path(__file__).resolve().parents[2] / "pure-ini-units-real.gif")
FONT = "msyh.ttc"
FONT_B = "msyhbd.ttc"
CROP_L = 60


def f(size, bold=False):
    return ImageFont.truetype(FONT_B if bold else FONT, size)


LABELS = [
    ("YAYARD 尤里船厂", 62, 58, 196, 108, 0, 19),
    ("YHVR 气垫运兵船", 300, 40, 356, 88, 0, 19),
    ("AEGIS 神盾巡洋舰", 552, 42, 566, 106, 20, 33),
    ("DRED 无畏舰", 368, 286, 404, 240, 34, 49),
    ("V3 火箭发射车", 48, 222, 178, 208, 50, 69),
    ("IVAN 疯狂伊文", 576, 262, 606, 218, 70, 91),
]

CAPTIONS = [
    (0, 19, "6 个纯 INI 单位 · 原版零售素材引擎实机渲染", (102, 224, 154)),
    (20, 33, "AEGIS · 防空导弹发射（对空追踪弹体）", (84, 196, 255)),
    (34, 49, "DRED · 无畏舰双发齐射", (255, 201, 94)),
    (50, 69, "V3 · 远程火箭发射车发射", (94, 226, 215)),
    (70, 91, "IVAN · 疯狂伊文定时炸弹引爆", (255, 104, 104)),
]


def compose(i):
    src = Image.open(SRC / f"{i:03}.png").convert("RGBA")
    frame = src.crop((CROP_L, 0, src.width, src.height))
    w, h = frame.size
    overlay = Image.new("RGBA", frame.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(overlay)
    # top title bar
    d.rectangle((0, 0, w, 34), fill=(8, 14, 24, 225))
    d.text((14, 7), "VERA ATOMIC · 实战包实机渲染", font=f(15, True), fill=(84, 196, 255, 255))
    title = "YAYARD · YHVR · AEGIS · DRED · V3 · IVAN"
    tw = d.textlength(title, font=f(12))
    d.text((w - 14 - tw, 9), title, font=f(12), fill=(160, 178, 198, 255))
    # bottom caption bar
    d.rectangle((0, h - 40, w, h), fill=(8, 14, 24, 225))
    for a, b, text, color in CAPTIONS:
        if a <= i <= b:
            d.rectangle((0, h - 40, 5, h), fill=(*color, 255))
            d.text((16, h - 31), text, font=f(15, True), fill=(*color, 255))
            break
    # unit labels
    for name, tx, ty, px, py, a, b in LABELS:
        active = a <= i <= b
        color = (255, 201, 94, 255) if active else (150, 195, 225, 235)
        fnt = f(12, active)
        tw = d.textlength(name, font=fnt)
        d.rounded_rectangle((tx - 6, ty - 4, tx + tw + 6, ty + 20), 5, fill=(8, 14, 24, 205), outline=color, width=1)
        d.line((tx + tw / 2, ty + 20 if ty < py else ty - 4, px, py), fill=color, width=1)
        d.text((tx, ty), name, font=fnt, fill=color)
    out = Image.alpha_composite(frame, overlay).convert("RGB")
    return out


frames = [compose(i) for i in range(92)]
durations = [95] * 92
# Slightly longer hold on the final frame.
durations[-1] = 700
frames[0].save(OUT, save_all=True, append_images=frames[1:], duration=durations, loop=0, optimize=True)
print(OUT, OUT.stat().st_size, len(frames), frames[0].size)