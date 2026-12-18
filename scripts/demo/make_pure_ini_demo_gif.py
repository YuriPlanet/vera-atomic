# Copyright (c) 2026 VERA Atomic Contributors
# SPDX-License-Identifier: GPL-3.0-only
"""Generate a schematic GIF demonstrating the six pure-INI units added to skirmish-pack."""
from pathlib import Path
import math
from PIL import Image, ImageDraw, ImageFont

W, H = 780, 430
BG, PANEL, LINE = (10, 17, 29), (17, 27, 43), (45, 66, 92)
ACCENT, GOLD, GREEN, RED, CYAN = (84, 196, 255), (255, 201, 94), (102, 224, 154), (255, 104, 104), (94, 226, 215)
WHITE, MUTED = (238, 244, 252), (142, 162, 184)
FONT = "msyh.ttc"
FONT_B = "msyhbd.ttc"


def f(size, bold=False):
    return ImageFont.truetype(FONT_B if bold else FONT, size)


p = (Path(__file__).resolve().parents[2] / "pure-ini-units-demo.gif")

UNITS = [
    dict(id="YAYARD", cn="尤里船厂", en="Yuri Submarine Pen", kind="建筑",
         stats=["$1000 / 594 帧", "HP 1500 · Concrete", "电力 -25 · 4×4", "需 YACNST + 电厂 + 矿厂"],
         note="临岸落位 · 退款 500 · 生产 YHVR",
         lines=["纯 INI：YRShipyard + 新 HasYuriShipyard 条件", "侧栏：BuildYAYARD"]),
    dict(id="YHVR", cn="尤里气垫运兵船", en="Hover Transport Yuri", kind="载具",
         stats=["$900 / 540 帧", "HP 300 · Heavy", "速度 6 · ROT 5", "载员 12 · SizeLimit 6"],
         note="HoverHull · Crusher · ExitCarrier",
         lines=["复用两栖容器：Container.Capacity=12", "侧栏：TrainYHVR · 前置 YAYARD"]),
    dict(id="AEGIS", cn="神盾巡洋舰", en="Aegis Cruiser", kind="舰船",
         stats=["$1200 / 756 帧", "HP 800 · Light", "速度 4 · ROT 1", "伤害 100 · 范围 12 · ROF 15"],
         note="对空导弹 · SAMWH · 未接导弹拦截",
         lines=["AEGISPrimary：YRLaunch 独立弹体", "需雷达设施 · 侧栏：TrainAEGIS"]),
    dict(id="DRED", cn="无畏级战舰", en="Dreadnought", kind="舰船",
         stats=["$2000 / 1242 帧", "HP 800 · Heavy", "速度 4 · ROT 1", "2×300 伤害 · 范围 25 · 最小 8"],
         note="ROF 50 · DMISLWH 半径 1.5",
         lines=["DREDPrimary：Burst=2 双发齐射", "需苏军实验室 · 侧栏：TrainDRED"]),
    dict(id="V3", cn="V3 火箭发射车", en="V3 Launcher", kind="载具",
         stats=["$800 / 486 帧", "HP 150 · Light", "速度 4 · ROT 5", "伤害 200 · 范围 18 · 最小 5"],
         note="ROF 150 · V3WH 半径 1 · 未接导弹拦截",
         lines=["V3Primary：YRLaunch 独立弹体", "需苏军雷达 · 侧栏：TrainV3"]),
    dict(id="IVAN", cn="疯狂伊文", en="Crazy Ivan", kind="步兵",
         stats=["$600 / 378 帧", "HP 125 · None", "速度 4", "伤害 450 · 延迟 450 帧"],
         note="IvanBomb 状态：30 秒倒计时爆炸",
         lines=["IVANBomber：对敌方单位/建筑施加状态", "需苏军雷达 · 侧栏：TrainIVAN"]),
]


def base(tag="纯 INI 接入演示 · 示意图解"):
    im = Image.new("RGB", (W, H), BG)
    d = ImageDraw.Draw(im)
    for x in range(0, W, 40):
        d.line((x, 0, x, H), fill=(14, 23, 38))
    for y in range(0, H, 40):
        d.line((0, y, W, y), fill=(14, 23, 38))
    d.rectangle((0, 0, W, 42), fill=(13, 23, 39))
    d.line((0, 42, W, 42), fill=LINE, width=2)
    d.text((20, 9), "VERA ATOMIC · SKIRMISH PACK", font=f(16, True), fill=ACCENT)
    tw = d.textlength(tag, font=f(13))
    d.text((W - 20 - tw, 12), tag, font=f(13), fill=MUTED)
    return im, d


def pill(d, x, y, text, color, size=13):
    w = d.textlength(text, font=f(size, True)) + 18
    d.rounded_rectangle((x, y, x + w, y + 26), 8, fill=(22, 36, 56), outline=color, width=1)
    d.text((x + 9, y + 3), text, font=f(size, True), fill=color)
    return w


def draw_ship(d, cx, cy, scale=1.0, color=ACCENT, hull=True):
    s = scale
    if hull:
        d.ellipse((cx - 58 * s, cy - 8 * s, cx + 58 * s, cy + 26 * s), fill=(24, 42, 64), outline=(18, 30, 48))
        d.polygon([(cx - 60 * s, cy + 4 * s), (cx + 48 * s, cy + 4 * s), (cx + 30 * s, cy + 24 * s), (cx - 42 * s, cy + 24 * s)], fill=(42, 76, 110), outline=color)
    d.polygon([(cx - 34 * s, cy - 2 * s), (cx + 28 * s, cy - 2 * s), (cx + 40 * s, cy - 16 * s), (cx - 20 * s, cy - 16 * s)], fill=(58, 100, 142), outline=color)
    d.rectangle((cx - 18 * s, cy - 34 * s, cx + 8 * s, cy - 16 * s), fill=(38, 66, 94), outline=color)


def draw_icon(d, uid, cx, cy, scale=1.0, t=0.0):
    s = scale
    if uid == "YAYARD":
        d.rounded_rectangle((cx - 62 * s, cy + 18 * s, cx + 62 * s, cy + 46 * s), 10, fill=(16, 44, 72), outline=CYAN)
        for k in range(3):
            off = 8 * math.sin(t * 6 + k)
            d.arc((cx - 50 * s + off, cy + 24 * s + k * 5, cx + 50 * s + off, cy + 34 * s + k * 5), 0, 180, fill=CYAN, width=2)
        d.rectangle((cx - 38 * s, cy - 18 * s, cx + 22 * s, cy + 18 * s), fill=(44, 70, 98), outline=ACCENT, width=2)
        d.rectangle((cx - 14 * s, cy - 44 * s, cx + 4 * s, cy - 18 * s), fill=(58, 92, 124), outline=ACCENT, width=2)
        d.line((cx + 28 * s, cy - 40 * s, cx + 28 * s, cy + 8 * s), fill=GOLD, width=3)
        d.line((cx + 28 * s, cy - 40 * s, cx - 12 * s + 10 * math.sin(t * 3) * s, cy - 40 * s), fill=GOLD, width=3)
        d.polygon([(cx + 46 * s, cy + 10 * s), (cx + 60 * s, cy + 16 * s), (cx + 46 * s, cy + 22 * s)], fill=GREEN, outline=WHITE)
    elif uid == "YHVR":
        bob = 3 * math.sin(t * 8) * s
        d.ellipse((cx - 66 * s, cy - 4 * s + bob, cx + 66 * s, cy + 34 * s + bob), fill=(22, 46, 68), outline=CYAN, width=2)
        d.rounded_rectangle((cx - 48 * s, cy - 24 * s + bob, cx + 48 * s, cy + 14 * s + bob), 8, fill=(54, 90, 122), outline=ACCENT, width=2)
        d.rectangle((cx - 14 * s, cy - 40 * s + bob, cx + 14 * s, cy - 22 * s + bob), fill=(38, 68, 96), outline=ACCENT)
        for k in range(5):
            x = cx - 32 * s + k * 16 * s
            d.ellipse((x - 4 * s, cy - 14 * s + bob, x + 4 * s, cy - 6 * s + bob), fill=GOLD)
        d.text((cx - 50 * s, cy + 42 * s), "HOVER", font=f(max(9, int(11 * s)), True), fill=MUTED)
    elif uid == "AEGIS":
        draw_ship(d, cx, cy + 16 * s, s, ACCENT)
        d.rectangle((cx - 4 * s, cy - 26 * s, cx + 12 * s, cy - 4 * s), fill=(70, 108, 142), outline=ACCENT)
        for k in range(3):
            ph = (t * 1.8 + k * 0.33) % 1
            x = cx + 8 * s + 28 * s * math.sin(ph * 2.4)
            y = cy - 26 * s - 74 * s * ph
            d.line((x, y, x + 4 * s, y + 12 * s), fill=GOLD, width=3)
            if ph > 0.86:
                d.ellipse((x - 10 * s, y - 10 * s, x + 14 * s, y + 14 * s), outline=GOLD, width=2)
        d.ellipse((cx + 42 * s, cy - 78 * s, cx + 62 * s, cy - 62 * s), outline=RED, width=2)
        d.line((cx + 28 * s, cy - 74 * s, cx + 76 * s, cy - 66 * s), fill=GOLD, width=3)
    elif uid == "DRED":
        draw_ship(d, cx, cy + 16 * s, s, GOLD)
        d.rectangle((cx - 32 * s, cy - 22 * s, cx + 18 * s, cy - 4 * s), fill=(70, 106, 138), outline=GOLD)
        for k in range(2):
            ph = (t * 1.5 + k * 0.25) % 1
            x = cx + 28 * s + 74 * s * ph
            y = cy - 20 * s - 26 * s * math.sin(ph * math.pi)
            d.polygon([(x - 10 * s, y - 5 * s), (x + 8 * s, y), (x - 10 * s, y + 5 * s)], fill=GOLD)
            if ph > 0.8:
                r = 10 + 24 * (ph - 0.8) / 0.2
                d.ellipse((x - r * s, y - r * s, x + r * s, y + r * s), outline=RED, width=3)
                d.ellipse((x - r * 0.4 * s, y - r * 0.4 * s, x + r * 0.4 * s, y + r * 0.4 * s), fill=(255, 190, 90))
    elif uid == "V3":
        d.rounded_rectangle((cx - 46 * s, cy + 2 * s, cx + 32 * s, cy + 26 * s), 6, fill=(58, 88, 112), outline=ACCENT, width=2)
        d.ellipse((cx - 38 * s, cy + 20 * s, cx - 18 * s, cy + 40 * s), fill=(24, 30, 40), outline=LINE)
        d.ellipse((cx + 2 * s, cy + 20 * s, cx + 22 * s, cy + 40 * s), fill=(24, 30, 40), outline=LINE)
        ang = -0.6 - 0.25 * math.sin(t * 4)
        ex, ey = cx - 20 * s + 46 * s * math.cos(ang), cy - 2 * s + 46 * s * math.sin(ang)
        d.line((cx - 20 * s, cy - 2 * s, ex, ey), fill=GOLD, width=7)
        d.rectangle((cx - 30 * s, cy - 16 * s, cx - 4 * s, cy + 2 * s), fill=(42, 70, 94), outline=ACCENT)
        ph = t % 1
        x = cx + 18 * s + 92 * s * ph
        y = cy - 16 * s - 80 * s * math.sin(ph * math.pi)
        d.line((x, y, x - 10 * s, y + 16 * s), fill=GOLD, width=4)
        if ph > 0.84:
            r = 12 + 30 * (ph - 0.84) / 0.16
            d.ellipse((x - r * s, y - r * s, x + r * s, y + r * s), outline=RED, width=3)
    elif uid == "IVAN":
        d.ellipse((cx - 22 * s, cy - 38 * s, cx + 6 * s, cy - 12 * s), fill=(224, 192, 162), outline=ACCENT, width=2)
        d.rectangle((cx - 26 * s, cy - 12 * s, cx + 2 * s, cy + 22 * s), fill=(150, 40, 40), outline=ACCENT, width=2)
        d.line((cx - 24 * s, cy + 22 * s, cx - 32 * s, cy + 44 * s), fill=(70, 90, 110), width=5)
        d.line((cx - 2 * s, cy + 22 * s, cx + 8 * s, cy + 44 * s), fill=(70, 90, 110), width=5)
        tx = cx + 70 * s
        d.rectangle((tx - 26 * s, cy - 18 * s, tx + 26 * s, cy + 26 * s), fill=(52, 76, 98), outline=RED, width=2)
        ph = min(1.0, t)
        d.arc((tx - 18 * s, cy - 10 * s, tx + 18 * s, cy + 26 * s), -90, -90 + 360 * ph, fill=GOLD, width=4)
        if ph > 0.86:
            r = 10 + 38 * (ph - 0.86) / 0.14
            d.ellipse((tx - r * s, cy + 4 * s - r * s, tx + r * s, cy + 4 * s + r * s), outline=RED, width=4)
            d.ellipse((tx - r * 0.45 * s, cy + 4 * s - r * 0.45 * s, tx + r * 0.45 * s, cy + 4 * s + r * 0.45 * s), fill=(255, 184, 72))


def roster_frame(k):
    im, d = base()
    d.text((24, 58), "剩余可用单位接入完成", font=f(28, True), fill=WHITE)
    d.text((24, 98), "本轮新增 6 个纯 INI 单位 · 只读预览卡 35 → 29 · 生产声明 96", font=f(14), fill=MUTED)
    x0, y0, rowh = 24, 128, 43
    for i, u in enumerate(UNITS):
        active = (k % 12) == i or k >= 12
        y = y0 + i * rowh
        fill = (22, 38, 58) if active else PANEL
        outline = ACCENT if (k % 12) == i else LINE
        d.rounded_rectangle((x0, y, 732, y + 35), 7, fill=fill, outline=outline, width=1)
        d.text((x0 + 12, y + 6), u["id"], font=f(15, True), fill=ACCENT)
        d.text((x0 + 110, y + 6), u["cn"], font=f(15), fill=WHITE)
        d.text((x0 + 290, y + 7), u["kind"], font=f(13), fill=MUTED)
        d.text((x0 + 540, y + 6), "已接入 / 可生产", font=f(14, True), fill=GREEN)
    d.text((24, 398), "来源：skirmish-pack/rules + sidebar + visuals；GIF 为规则与效果示意图", font=f(12), fill=MUTED)
    return im


def unit_frame(u, k, n):
    t = k / max(1, n - 1)
    im, d = base("纯 INI 接入演示 · 示意图解")
    d.text((24, 56), u["id"], font=f(26, True), fill=ACCENT)
    d.text((24, 92), u["cn"], font=f(17, True), fill=WHITE)
    d.text((24 + d.textlength(u["cn"], font=f(17, True)) + 14, 96), u["en"], font=f(14), fill=MUTED)
    pill(d, 24, 122, u["kind"], GOLD, 12)
    x = 24
    for s in u["stats"]:
        x += pill(d, x, 160, s, ACCENT, 12) + 8
    # icon panel
    d.rounded_rectangle((24, 198, 312, 384), 12, fill=PANEL, outline=LINE, width=1)
    draw_icon(d, u["id"], 168, 300, 1.15, t)
    # right details
    d.rounded_rectangle((328, 198, 756, 384), 12, fill=PANEL, outline=LINE, width=1)
    d.text((346, 214), "接入要点", font=f(14, True), fill=GOLD)
    d.text((346, 242), u["note"], font=f(16, True), fill=WHITE)
    for i, line in enumerate(u["lines"]):
        d.text((346, 278 + i * 26), "• " + line, font=f(13), fill=CYAN)
    d.text((346, 342), "规则 / 数值已对齐原版与 YR-Core", font=f(13), fill=GREEN)
    # progress
    d.rounded_rectangle((24, 396, 756, 404), 4, fill=(23, 36, 54))
    d.rounded_rectangle((24, 396, 24 + int(732 * ((k + 1) / n)), 404), 4, fill=ACCENT)
    return im


def ending_frame(k):
    im, d = base("验证完成")
    d.text((24, 76), "6 个纯 INI 单位接入完成", font=f(32, True), fill=WHITE)
    d.text((24, 126), "YAYARD · YHVR · AEGIS · DRED · V3 · IVAN", font=f(20, True), fill=ACCENT)
    items = ["yr_core_equivalence：32 passed / 1 ignored", "skirmish_pack_：46 passed / 1 ignored",
             "名册核对：production 96 · preview only 29", "cargo fmt / clippy / check-docs 通过"]
    for i, s in enumerate(items):
        d.rounded_rectangle((24, 174 + i * 48, 756, 214 + i * 48), 8, fill=PANEL, outline=LINE)
        d.ellipse((38, 188 + i * 48, 54, 204 + i * 48), fill=GREEN)
        d.text((68, 185 + i * 48), s, font=f(16), fill=WHITE)
    d.text((24, 392), "说明：本 GIF 用示意图展示规则/数值与效果，不代表原版素材实机录屏", font=f(12), fill=MUTED)
    return im


frames = []
durations = []
for k in range(24):
    frames.append(roster_frame(k)); durations.append(85)
for u in UNITS:
    for k in range(14):
        frames.append(unit_frame(u, k, 14)); durations.append(95)
for k in range(12):
    frames.append(ending_frame(k)); durations.append(110)

frames[0].save(p, save_all=True, append_images=frames[1:], duration=durations, loop=0, optimize=True)
print(p, p.stat().st_size, len(frames))