# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
"""Compose six individual real-engine GIFs (one per pure-INI unit)."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

SRC = (Path(__file__).resolve().parents[2] / "target/pure-ini-sim/world")
OUT = (Path(__file__).resolve().parents[2] / "docs/media/pure-ini")
OUT.mkdir(parents=True, exist_ok=True)
FONT = "msyh.ttc"
FONT_B = "msyhbd.ttc"
W, H = 560, 340
TOP, BOT = 30, 34
ACCENT = (84, 196, 255)
GOLD = (255, 201, 94)


def f(sz, bold=False):
    return ImageFont.truetype(FONT_B if bold else FONT, sz)


UNITS = {
    "YAYARD": dict(
        cn="尤里船厂", color=GOLD,
        info="Cost 1000 · HP 1500 Concrete · Power -25 · 4×4 · 水面放置",
        caps=[(0, 16, "水面合成落位 · BuildUp 原版建造序列（yayardmk.shp）"),
              (17, 69, "IdleAnim + ActiveAnimThree 船厂待机动画循环")]),
    "YHVR": dict(
        cn="尤里气垫运兵船", color=(94, 226, 215),
        info="Cost 900 · HP 300 Heavy · Speed 6 · 载员 12 / SizeLimit 6",
        caps=[(0, 59, "真实 Move 命令 · 斜向穿越水面 + 航迹")]),
    "AEGIS": dict(
        cn="神盾巡洋舰", color=ACCENT,
        info="Cost 1200 · HP 800 Light · 射程 12 · 对空伤害 100",
        caps=[(0, 21, "真实 Attack 命令 · 在水面发射 AEGISPrimary 导弹")]),
    "DRED": dict(
        cn="无畏级战舰", color=GOLD,
        info="Cost 2000 · HP 800 Heavy · 射程 25 · 双发伤害 300×2",
        caps=[(0, 28, "真实 Attack 命令 · 水面双发 DMISL 齐射命中")]),
    "V3": dict(
        cn="V3 火箭发射车", color=(94, 226, 215),
        info="Cost 800 · HP 150 Light · 射程 18 · 伤害 200",
        caps=[(0, 22, "真实 Attack 命令 · V3 抛物弹道命中")]),
    "IVAN": dict(
        cn="疯狂伊文", color=(255, 104, 104),
        info="Cost 600 · HP 125 None · 伤害 450 · 延迟 450 帧",
        caps=[(0, 26, "真实施放 IVANBomber · 犀牛标记与延时爆炸")]),
}


def make(uid):
    cfg = UNITS[uid]
    folder = SRC / uid.lower()
    frames = sorted(folder.glob("*.png"))
    out_frames, durations = [], []
    for i, path in enumerate(frames):
        game = Image.open(path).convert("RGBA")
        canvas = Image.new("RGB", (W, H + TOP + BOT), (9, 15, 25))
        canvas.paste(game, (0, TOP))
        d = ImageDraw.Draw(canvas)
        d.rectangle((0, 0, W, TOP), fill=(13, 23, 39))
        d.text((12, 5), f"{uid}", font=f(14, True), fill=cfg["color"])
        x = 12 + d.textlength(uid, font=f(14, True)) + 10
        d.text((x, 5), cfg["cn"], font=f(14, True), fill=(238, 244, 252))
        right = "VERA ATOMIC · 实机引擎渲染"
        d.text((W - 12 - d.textlength(right, font=f(11)), 8), right, font=f(11), fill=(142, 162, 184))
        d.rectangle((0, TOP + H, W, H + TOP + BOT), fill=(13, 23, 39))
        d.text((12, TOP + H + 2), cfg["info"], font=f(11), fill=(160, 178, 198))
        cap = ""
        for a, b, text in cfg["caps"]:
            if a <= i <= b:
                cap = text
                break
        d.rectangle((0, TOP + H + 19, 5, H + TOP + BOT), fill=cfg["color"])
        d.text((12, TOP + H + 18), cap, font=f(12, True), fill=cfg["color"])
        out_frames.append(canvas)
        durations.append(110 if uid == "YAYARD" else 130)
    durations[-1] = 900
    dest = OUT / f"{uid}.gif"
    out_frames[0].save(dest, save_all=True, append_images=out_frames[1:], duration=durations, loop=0, optimize=True)
    print(dest, dest.stat().st_size, len(out_frames))


for unit in UNITS:
    make(unit)