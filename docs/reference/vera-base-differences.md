# VERA Atomic 与 VERA Base 现有基线差异总表（M7 完成）

> **文档性质**：整合原《VERA Base 对照检查与当前基线差异汇总》与《玩家可见表现深化对照》的**唯一现行跨仓差异总账**，按 **M7 本地收口后基线** 逐项确认“已收口 / 部分收口 / 仍缺口 / 有意不复刻”，并标明 **YR 原生 / Ares 3.0 / VERA 新增** 来源归属。
>
> **对照基线**：
> - **VERA Atomic**：本地 `main` 提交 `925b9925`（`Rules V46 / State Hash V60 / Replay V60 / .vrules V3 / VAMAP V2`，已合入 `M6-5h`、`M6-6c`、`M6-6d`、`M6-7c` 及 **M7-1 至 M7-6 局内 HUD、操控、音频与四栋新建筑收口**）。
> - **VERA Base（参考端）**：`vera-mod-base` 提交 `2b49b6823`（`Base-for-modders`，YR 1.001 原生复刻 + Ares 3.0 + `[VERA]` 扩展参考）。下文标注的 `vera-mod-base` 路径均相对其仓库根目录。
>
> **证据边界声明**：本文结论来自两仓源码与原生配置文件的直接静态对照及本地自动化记录；实测构建、性能采样与真机/人工复测范围参见 [M7 验收与剩余差异](m7-acceptance.md)、[遭遇战表现核对](skirmish-pack-visual-audit.md) 与 [测试流程](cncnet-and-testing.md#test-flow)。

相关现行文档：[文档目录](../README.md) · [开发路线图](../roadmap.md#里程碑总览) · [M7 验收记录](m7-acceptance.md) · [遭遇战数值对照](skirmish-pack-yr-parity.md) · [KratosPP 能力对照](kratospp-gap-analysis.md)

---

<a id="progress"></a>

## 一、相对 `576a25a7` 的当前收口确认（M6 + M7 已完成部分）

截至 `925b9925`，下列前序基线差异已完成接入或主体收口，不再计为“完全缺失”：

| 专题项 | 当前基线 `925b9925` 已实现范围 | 现存残余 / 未全覆盖部分 | 依据路径 |
|---|---|---|---|
| **选框、拖框、分格血条与编队号 (`M7-1`)** | 拖拽选框改为 **1px 纯白实线**；接入步兵 `8` 格 / 载具战机 `17` 格 / 建筑斜排 `PIPS.SHP`（红/黄/绿）与 `PIPBRD0/1` 底板及白色角括号；编队号支持 **`0–9` 十组**；横排同帧血条片段预合成批处理 | [geometry.rs](../../crates/engine-client/src/geometry.rs#L677-L706) 仍会为选中主精灵叠画**黄色菱形锚点框**；未配置 `HealthBar` 模板回退条仍常绿；无强制全显/仅受损 `HealthBarMode` 开关 | [geometry.rs](../../crates/engine-client/src/geometry.rs#L529-L534) · [gauges.rs](../../crates/engine-client/src/window/visuals/gauges.rs#L140-L178) · [insignia.rs](../../crates/engine-client/src/window/visuals/gauges/insignia.rs#L36-L79) |
| **资产解码器 (`M7-4`)** | 新增 `BitmapFont`（`GAME.FNT` 位图字体）与调色板 `PCX` 解码（含中文回退与现代色板支持） | 无 **`BIK` / `VQA` 视频解码器** | [hud.rs](../../crates/engine-assets/src/hud.rs#L10-L100) · [bitmap.rs](../../crates/engine-client/src/sidebar/bitmap.rs#L1-L22) |
| **Cameo 网格、时钟、资金跳字、电力动画与提示 (`M7-4`)** | 接入 `DARKEN.SHP` (`SlotMask`) 遮罩、`gclock2.shp` `stage + 1` 取帧、悬停 `1px` 白框、`AltCameo` 切换、移除 `full_cameo` 底部多余绿色进度条；接入 `CreditTicker=yes`（`1/8` 步长 `1..=143`）+ `CreditUp`/`CreditDown` 跳字音；电力条接入 `16ms` 逐格步进、`FLASH_COUNT=10` 与顶端 `FlashFrame=4`；标签页就绪脉冲；普通按钮与电力条（`demand / supply`）接入 `1000ms` 延迟 / `10000ms` 自动隐藏提示 | 完整图标已显示名称与价格，待复验经典底栏、小分辨率裁剪和无限连造 `+` 标的订单来源。`Observer` 底板/旗帜/耗时只验证于独立测试夹具，暂未开放 `-SPAWN` 观察者实战入口 | [grid.rs](../../crates/engine-client/src/sidebar/layout/grid.rs) · [frame.rs](../../crates/engine-client/src/window/hud/frame.rs#L75-L353) · [power_bar.rs](../../crates/engine-client/src/window/hud/power_bar.rs#L35-L145) · [ui-layout.ini](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini#L101-L106) |
| **外交/退出菜单、命令栏、热键与光标 (`M7-5`)** | 接通顶部 `Diplomacy` 弹窗（只读显示参战方/阵营/盟友）、`"LEAVE MATCH?"` 退出确认弹窗与 `SettingsOverlay` 分页（`Game`/`Audio`/`Developer`/`Hotkeys`/`Exit`）；命令栏扩展为 6 槽（含禁用的 `Planning` 槽）；热键补齐 `M/N`、`P/Y/U`、`V`、`A`、4 视角书签与用户热键编辑器；光标从 26 项扩展至 **42 项**（补齐禁滚动 `BlockedN..NW`、小地图 `MiniDefault..MiniBlocked`、超距 `AttackFar` 与迷雾 `FogMove`）；建筑放置预览接入 `PlaceImage=place.shp` 原生贴图 | 命令栏仍缺 `AttackMove`/`Beacon`/`Stop`/`Cheer` 槽位；无实时聊天 `EditLine` 输入框；维修/变卖/施法提示仍走系统窗口标题栏；无失建筑时自动退出变卖模式；缺 `TogglePower` / 修桥 / 信标 / 超武光标及 Ares `[MouseCursors]` | [redraw.rs](../../crates/engine-client/src/window/loop_events/redraw.rs#L422-L460) · [cursor.rs](../../crates/engine-client/src/visuals/config/cursor.rs#L42-L46) · [controls/feedback/pointer.rs](../../crates/engine-client/src/window/controls/feedback/pointer.rs#L63-L164) · [visuals/pointer.rs](../../crates/engine-client/src/window/visuals/pointer.rs#L21-L44) · [hotkeys.ini](../../crates/engine-client/scenarios/skirmish-pack/hotkeys.ini#L1-L28) |
| **小地图事件与战场即时反馈 (`M7-2`, `M7-6`)** | 雷达按观察权限投影建筑真实多格占地与受击闪烁；区分 `Combat`/`Base`/`Collector` 抑重与 **8 项环形 `Space` 事件轮巡（`1600ms` 重置）**；战场接入**仅从真实提交投影的上浮收支数字**（矿车卸矿与油井，绿/红）及 **`GAGAP` (`10` 格) / `NAPSIS` (`15` 格) 范围指示圈**；实战包新增 `GATECH`/`GAGAP`（可建）与 `NAPSIS`/`NAPSYB`（地图预置） | 缺 17 类完整 `RadarEvent` 分型/独立色表及侦测/渗透/夺取/修桥/信标事件；`GATECH` 配套单位/超武与 `NAPSIS`/`NAPSYB` 所属高阶逻辑未接入（见第五节） | [minimap/mod.rs](../../crates/engine-client/src/window/minimap/mod.rs#L294-L536) · [feedback.rs](../../crates/engine-client/src/window/controls/feedback.rs#L299-L361) · [indicators.rs](../../crates/engine-client/src/window/controls/tactical/indicators.rs#L19-L220) · [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L249-L309) |
| **EVA 回执与语音生命周期 (`M7-3`)** | EVA 基于混音采样回执 + `0.5s` 间隔释放，消除变速碰撞丢音；接入对象代次语音、无线电前后缀（`gradio1/3`）、战机飞行循环（`FlightEngine`）、`037`/`064` 告警与 `Local` 格距衰减 | 缺 `Type=SHROUD` 静音、坠机两段（呼啸+触地）事件及侦测隐形 EVA (`AnnounceDetected`) | [audio_output.rs](../../crates/engine-client/src/session/audio_output.rs#L136-L189) · [spatial.rs](../../crates/engine-client/src/presentation/audio/spatial.rs#L47-L79) · [window/audio.rs](../../crates/engine-client/src/window/audio.rs#L187-L243) · [audio.ini](../../crates/engine-client/scenarios/skirmish-pack/audio.ini#L590-L844) |
| **M6 建筑、武器与战场反馈底座 (`M6-5h/6c/6d/7c`)** | 已接入建筑吊臂/建造逆播与 16 组半血 `FIRE`、`24` 个 `DamageSmoke` 发射器（`Visual` 层）、`GTNK`/`HTNK` 起停摇晃与炮管后坐、`M60`/`Para`/`Vulcan` 八向枪口、`DRAGON` 线尾、指令绿/红确认线、Shift 折线、世界实体 1s 悬停名、军衔/载荷/弹药 Pip（接口）与其余建筑 `Bib` 阴影 | `GACNST/GAPOWR/GAWEAP/NAPOWR` 活动层未配 `Shadow=yes`；`skirmish-pack` 未配置 `ImpactShake`；粒子仅 2px 菱形；`FV` 未挂乘员容器与切换炮塔 | [skirmish-pack-visual-audit.md](skirmish-pack-visual-audit.md) · [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini#L278-L320) |

---

<a id="hud-ui"></a>

## 二、局内 HUD、操控与音频现存差异（`925b9925` 基线）

对比 Base 的 `InGameShellLayout`、`Sidebar`、`TooltipService` 与 `audio` 管线，M7 之后客户端仍存在以下明确差异：

1. **生产提示与经典主题验证范围**：
   - **生产图标提示**。M8-0a 已将完整图标提示改为名称与价格，移除状态黑条，保留数量、暂停与 READY。普通卡片仍可显示资源名称与前置。
   - **经典画布**。M8-0a 已接入外交、禁用遮罩、资金跳字与电力柱闪烁。[实战布局](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini)采用固定宽度的单侧栏，每行两枚生产图标。待验收底栏、滚动和小分辨率裁剪。
   - **观察者实战入口**。观察者侧栏底板、13 国旗帜条与对局耗时切换仅验证于独立夹具（见 [m7-acceptance.md#L16](m7-acceptance.md#L16)），尚未开放 `-SPAWN` 观察席入口，待 M12。
2. **选中视觉残留与血条/状态开关**：
   - **选框与回退血条**。窗口 [重绘入口](../../crates/engine-client/src/window/loop_events/redraw.rs) 在调用几何层前已剔除专用血条实体，不能仅凭几何层回退代码判定叠绘。M8-0a 让缺图和默认血条复用血量分档。
   - **缺少辅助显示开关**：无 Base / `[VERA]` 提供的 `HealthBars` 全显开关、便捷维修/装弹文字行（`ConvenienceHelp`）与详细 EVA 文本名（`DetailedEvaText`）。
3. **超武/停电倒计时与雷达通信视频**：
   - **无战场右下角倒计时队列 & 建筑上充能读数**：`vera-mod-base`（`src/app/presentation/super_timers.rs`, `ui_overlays.rs`）在视口右下角显示 Scenario/Super/Blackout 闪烁倒计时（及 Compact 折叠模式），并在停电/超武建筑上方绘制充能倒计时 `*` 行；Atomic 仅能在控件底部画 `3px` 黄条（`draw.rs`），需待 M10-5 真超武队列接入。
   - **无雷达通信视频与字幕**：因缺 `BIK`/`VQA` 解码器，雷达窗口只展示在线/离线遮罩与地图，无将军通信视频与 `subtitlemd.txt` 字幕联动（`src/app/commander_feedback.rs`）。
4. **命令栏、聊天框、退出模式与热键细度**：
   - 底部命令栏缺少 `AttackMove`、`Beacon`、`Stop`、`Cheer` 实体按钮；无局内按 `Enter` 激活的聊天 `EditLine` 输入框与 8 字符白色打字高亮（`src/ui/messages.rs`，待 M12）；
   - 维修和变卖模式在 [窗口更新](../../crates/engine-client/src/window/mod.rs) 已检查最后一个合法对象并清理模式。仍需验证局内提示与指针同步。
   - 缺 **`TogglePower` / `NoTogglePower` 单体关电指针**（依赖单体关电状态）、工程师修桥、信标及超武指针，亦无 Ares `[MouseCursors]` 数据表与 `SmoothSidebar` (xBR) / `HdRadar` 选项（归 M11-4）。
5. **音频残余细节**：
   - `audio.rs` 尚不支持 `Type=SHROUD` 类声效按本地迷雾可见性静音。现有 `set_listener` 和 `follow_motion` 已更新声像，需单独验证暂停时的刷新；未拆出战机击毁坠落“高空呼啸 + 触地爆炸”两段独立声音事件及发现隐形单位时的 `AnnounceDetected` EVA 播报。

---

<a id="visuals-world"></a>

## 三、世界空间表现、战场视效与渲染差异

本节概述 M8 / M9 / M10 待收口的玩家可见世界画质与物理表现差异；**M8（M8-1 至 M8-7）的源码路径、词典/INI 依据与逐项实态核实见[第九节 M8 核实对照](#m8-audit)**：

1. **战争迷雾过渡、发光穿透与坡面深度掩码**：
   - **精灵跨雾边粒度 (`ABuffer`)**：Base（`src/render/shroud_buffer.rs`, `shroud_compose.wgsl`）采用屏幕级平面 `R8 ABuffer` 与 `256` 亮度行混合，跨视野边缘的大型建筑与斜坡接缝可**逐像素渐变暗化**；Atomic（[fog.rs](../../crates/engine-client/src/gpu/fog.rs)）仅对地表作 47 帧遮罩及 `0.15` 格过渡，地面精灵与静态覆盖物以锚点所在格 `floor(pos)` 整栋切换明暗。
   - **发光穿透迷雾 (`AlphaShapeClass`)**：Base 在 `fs_glow` 通道将车灯、探照光锥、电弧/光棱高亮直接乘上迷雾权重打亮暗区地表；Atomic 无 `AlphaShapeClass` 辉光叠加层。
   - **坡面矿石/左裁切建筑深度掩码**：Base（`src/render/overlay_zshape.rs`, `zshape_skips.rs`）加载战区 `SLOP01Z..04Z` 解决斜坡矿与行驶载具前后遮挡，并对左边缘裁切建筑补 RLE skip；Atomic 仅以邻格探测和经验偏置 `SlopeDepthBias`/`CliffDepthBias` 近似。
2. **动态场景光照、高架桥投影与载具受力摇晃**：
   - **环境光与超武变色零绑定**：Atomic 虽建成 `SceneLighting` 格网光源与 `[Lighting]` 读取通道，但 `skirmish-pack` 至今**未配置任何 `Illumination` 光强、`Light.*` 爆炸照明或 `TerrainShadow` 地形自阴影映射**；亦无 Base 的**闪电风暴 `IonLevel` 压暗闪光、核弹/支配仪全图渐变色、高架桥底减 `500` 暗化、铁幕/力场/爆炸瞬态 `CombatLight` 与哨戒炮 `BuildingLight` 聚光盘**。
   - **受击摇晃与连续跨坡**：Atomic `vehicle_motion.rs` 仅观察自身加减速/开火反冲，不受敌方弹头冲击 `ApplyRocker`（`1 / Weight`）影响；载具贴坡仅采样单格梯度而非 Base 的跨格连续插值 `VxlSlopeBlend`。
   - **建筑 `Shadow=yes` 与受击震屏缺项**：`skirmish-pack` 中 `GACNST/GAPOWR/GAWEAP/NAPOWR` 的 `Activity*` 图层仍未配 `Shadow=yes`；客户端虽支持 `ImpactShake=0..=4`，但 `skirmish-pack` 未启用任何 `ImpactShake` 且缺少 Base `screen_shake.rs` 的双向随机振幅与奇偶帧滞留。
3. **VXL 多帧 HVA、空中/桥面影与沉船水线**：
   - **VXL 阴影与多帧 HVA**：Atomic 的 [voxel/shadow.rs](../../crates/engine-client/src/visuals/voxel/shadow.rs) 已随可见主体采样 HVA 帧，地空动画夹具通过。实战包 VXL 单位尚未启用多帧 `HVA` 部件动画（如基洛夫尾翼/螺旋桨、攻城直升机旋翼、光棱折射镜等）；另缺结构高架桥面承接航空阴影及导弹独立高度投影。
   - **沉船水线硬裁剪 (`FX_SINKING_CLIP`) 与两栖换图 (`WaterType`)**：均待 M9 海军实装后接入。
4. **武器光束、战损火烟物理、波纹折射与导弹尾迹**：
   - **光棱塔 & 磁暴线圈高阶演出**：缺 `ATESLA`/`TESLA` 开火前 `SpecialAnim` 与 `DelayedFireDelay=28` 前摇、光棱多塔支援折射网络及阵营激光色、磁暴步兵给磁暴线圈充能增幅。
   - **激光/电弧/辐射波束 & 屏幕波纹 (`WaveClass`)**：Atomic 用 [beam.rs](../../crates/engine-client/src/window/visuals/beam.rs) 屏幕正交四边形条带近似 `EBolt`/`LaserDraw`/`RadBeam`，缺少海豚 `Sonic`、磁电 `Magnetic` 及 Ares 自定义色激光波的背景像素折射扭曲。
   - **粒子与弹头起火**：Atomic 在 `skirmish-pack` 已配置 16 组半血 `FIRE` 与 24 个 `DamageSmoke` 发射器，但底层粒子（[effects.rs](../../crates/engine-client/src/window/visuals/effects.rs)）**仅支持 2px 线性初速+透明度衰减菱形**，不支持多帧 SHP 烟雾贴图、重力加速度、空气阻力、风向与二次生成，亦未接武器弹头触发 `OnFire` 点燃建筑与地面 `Smudge` 无限轮替留痕（默认上限 512 处且 600 帧淡出）。
   - **导弹线尾质感与隐形/伪装呈现**：Base 用 `A`-buffer/深度裁剪的 1px 32 点环形渐变线尾；Atomic 对 32 点平滑插值成柔和丝带。隐形目前固定 `0.35` 透明度（[cloak.rs](../../crates/engine-client/src/window/visuals/cloak.rs)）而不藏影子；间谍/幻影 `DisguiseDrawInput` 伪装闪烁、伊文炸弹 `BOMBCURS.SHP`、建筑断电 `POWEROFF.SHP`、对话气泡 `TalkBubble`、心控/捕获牵引线、`Primary` 建筑标记、间谍偷窥生产图标、鲍里斯激光照射线与队友文字信标均待接入。
   - **地形/步兵细节动效**：缺水面及矿石微光闪烁 `DrawPixelFXSparkles`、海岸波纹、船只航迹、矿量 12 档动态过渡（非资产配置矿藏退化为小菱形块）、探照灯 `Spotlight`、`Aircraft` 转弯滚转倾角、迷雾建筑残影记忆复合附属层（`fog_memory.rs` 当前只存主精灵 `body+shadow`）。实战已由授权事件与姿态驱动开火暴露、卧倒、匍匐及欢呼。游泳动作仅验独立夹具，通行资格归 M9。
5. **高倍缩放像素风格**：Atomic 使用 `0.05..=8.0` 直接重采样（仅投射型 VXL 阴影 Alpha 做双线性插值），区别于 Base 先 `1:1` 离线合成世界再整体放大边界的策略（`upscale_pass.rs`）。

---

<a id="sim-map-physics"></a>

## 四、地图生态、物理运动器与核心玩法差异

1. **零售 `.map` 解析与桥梁/隧道截断**：
   - [native.rs](../../crates/engine-map/src/native.rs) 仍仅解析地图头、`IsoMapPack5`、`OverlayPack`、`Terrain` 与 `Structures`，**不读地图预置 `[Units]`/`[Infantry]`/`[Aircraft]`/`[Smudges]`/`[Waypoints]`/`[Triggers]`/`[Tags]`/`[Events]`/`[Actions]`/`[CellTags]`/`[Tubes]` 与内嵌 AI 脚本**；
   - [retail.rs](../../crates/engine-map/src/retail.rs) 仍把全部 `wall_or_bridge` 索引硬标为 `blocked = true`，尚未将高低桥、桥坡、断桥/修桥（`CABHUT`）和双向隧道接入底层已建成的 `[SurfaceSpan]` / `[SurfaceLink]`。
2. **高阶单位与战场系统缺项**（M9 / M10 / M11 规划范围）：
   - **海军与贴岸生态**：缺船厂建造、贴岸选址、`Naval=yes` 潜航/反潜与两栖登乘卸载；
   - **驻军、IFV 换装、乘员逃生、偷车与工具箱**：底层 `Container` 存在，但实包未接建筑物驻军开火、`IFV` 17 槽乘员换装、建筑/载具销毁逃生 `Survivors`、驾驶员移除偷车、激光栅栏通断与完整 `Powerups` 随机箱池；
   - **超武与特殊状态武器**：缺核弹、闪电风暴、铁幕、超时空传送、力场护盾、基因突变、心灵终结等超武（及右下角计时与目标选点），缺心控/寄生/时空抹除状态；状态系统尚缺多实例叠加/来源追踪/复制（`Status Stack/Copy/Trace`）；
   - **矿仓仓储经济与强 AI**：`skirmish-pack` 采用直接入账，缺 200 份仓储容量与 `GAREFN`/`NAREFN` L1–L4 动态仓储灯；缺对接 `-SPAWN` 的多势力主动建造与进攻 AI；[yr-compiler.md](../manual/yr-compiler.md) 前端尚不支持 Ares/Phobos/`aimd.ini`/旧地图触发器投影。
3. **抛射体、战机 / `Jumpjet` / `Rocket` 与 `Hover` 运动器底座差异**：
   - **抛射体（`VectorMotion` vs `BulletClass`）**：Atomic 收敛为单一 Q32.32 定点 `VectorState` 管线（`InitialAim`、提前量 `LeadFactor`、球面转向 `Tracking::Intercept`、`BlockedByTerrain`）。对比 Base（`src/sim/projectile/{homing.rs,launch.rs}`, `projectile_collision.rs`），Atomic 缺发射锁航/奇数帧加速 `CourseLockDuration`、15 帧正弦摇摆 `MissileROTVar`、近距离 `ROT×1.5`、前瞻 6 帧越障爬升、60 帧防绕圈衰减引爆、`Inaccurate`/`FlakScatter` 双套散射、`Cluster`/`Airburst`/`SpawnShrapnel` 内置子母分裂管线（需事件组合实现）、斜坡法线+`Elasticity` 弹性反弹，以及活体墙体/悬崖/结构桥面上下穿越判定。
   - **固定翼、`Jumpjet` 与 `Rocket`**：Atomic 仅通过 `Mode=Flight`（`FlightGuidance=Course`）复用 `QueueManager` 跑道与 `Payload` 完成基本出击/返航/备降（[air_flight/service.rs](../../crates/engine-sim/src/motion/air_flight/service.rs#L11-L56)）；缺少 Base 专用 `AttackMission` 状态 4..10（含扫射 `Strafe`/战斗机折返）、击落自旋下坠撞击、定期航迹尾烟 `Trailer`、`Carryall` 载具吊运与空投任务；**且无独立的 7 态 `Jumpjet`（悬停正弦晃动/四段逼近/前瞻 1 格顶高越障/水上悬停）与 7 态 `Rocket`（`Pause`/`Tilt`/`Climb`/`LazyCurve`/`Dive`/`Raise`）运动器**，只能由 `Mode=Flight` (`HoverClamp`) 或 `VerticalMotion` 近似。
   - **`Hover` 运动器完全缺失**：Atomic `LocomotorMode` 只有 `Ground`、`Flight`、`Ballistic`、`Teleport`（`HoverClamp` 只是 `Flight` 的触底夹紧），无 Base `HoverLocomotionClass` 的惯性斜坡、`HoverBoost`、转向误差 `<= 0x2000` 移动约束、`HoverHeight`/`HoverBob`/`HoverDampen` 起伏以及断电/EMP 贴坡下沉与水面尾波。

---

<a id="tech-gaps"></a>

## 五、盟苏尤三阵营科技树、国家分流与生产解锁机制差异

### 5.1 阵营、9 国特色与科技清单对照（M7 加入 4 栋建筑后）

| 阵营 / 分类 | Atomic 当前基线 (`925b9925` `skirmish-pack`) | `vera-mod-base` (`rulesmd.ini` 1–10 级完整科技) 缺失项 |
|---|---|---|
| **盟军建筑 (`0..=4`)** | 已有 `GACNST`、`GAPOWR`、`GAREFN`（赠 `CMIN`）、`GAPILE`、`GAWEAP`、`GAAIRC`（雷达+4机位）、`GAPILL`、`GAWALL`、`ATESLA`（缺光棱支援网），及 M7 新增 **`GATECH`**、**`GAGAP`**（周期 `Eff_ShroudArea` 重遮罩） | **缺 10 栋**：`AMRADR`（美国空指部 + 伞兵超武）、`GADEPT`（维修厂，原版也是 `AMCV` 前置）、`GAYARD`（船厂）、`NASAM`（爱国者）、`GAROBO`（控制中心）、`GASPYSAT`（间谍卫星）、`GAOREP`（矿石精炼器，+25%）、`GACSPH`（超时空传送仪）、`GAWEAT`（闪电风暴）、`GTGCAN`（法国巨炮）；已有 `GATECH` 尚缺 `ForceShieldSpecial` 超武 |
| **盟军单位 (`0..=4`)** | 已有 `GI`（含部署）、`ENGINEER`、`GTNK`、`FV`（缺乘员换装）、`CMIN`、`AMCV`、`ORCA`（`Side 0,2,3,4`）、`BEAG`（韩国 `Side 1`） | **缺 15 种陆空 + 5 种海军**：`ADOG`、`GGI`、`JUMPJET`、`SPY`、`GHOST`、`SNIPE`（英国）、`TANY`（`BuildLimit=1`）、`CLEG`、`CCOMAND`（偷盟军科技）、`TNKD`（德国）、`ROBO`（需 `GAROBO`）、`SHAD`、`MGTK`、`SREF`、`BFRT`；海军 `LCRF`/`DEST`/`AEGIS`/`DLPH`/`CARRIER`（+ `HORNET`） |
| **苏联建筑 (`5..=8`)** | 已有 `NACNST`、`NAPOWR`、`NAREFN`（赠 `HARV`）、`NAHAND`、`NAWEAP`、`NARADR`、`NALASR`、`NAWALL`、`TESLA`（缺磁暴步兵充能） | **缺 9 栋**：`NABNKR`（5 格驻军碉堡）、`NADEPT`（维修厂，原版也是 `SMCV` 前置）、`NAYARD`（船厂）、`NAFLAK`、`NATECH`（+ `ForceShieldSpecial`）、`NANRCT`（核子反应堆 +2000 电）、`NAINDP`（工业工厂 `UnitsCostBonus=0.75`, `BuildLimit=1`）、`NAIRON`（铁幕）、`NAMISL`（核弹井） |
| **苏联单位 (`5..=8`)** | 已有 `E2`、`ENGINEER`（与盟军共用模板/语音，未分出 `SENGINEER`）、`HTNK`、`HTK`、`HARV`、`SMCV` | **缺 16 种陆空 + 5 种海军**：`DOG`、`SENGINEER`、`FLAKT`、`SHK`、`IVAN`、`TERROR`（古巴）、`DESO`（伊拉克）、`BORIS`（`BuildLimit=1`）、`CIVAN`（偷苏联科技）、`DRON`、`V3`、`SCHP`、`ZEP`、`APOC`、`TTNK`（俄国）、`DTRUCK`（利比亚）；海军 `SAPC`/`SUB`/`HYD`/`DRED`/`SQD` |
| **尤里阵营 (`Side 9`)** | M7 仅在 [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L294-L309) 与 [skirmish.ini](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini) 新增 **`NAPSIS`**（地图预置 RadarReady + 15 格圈）与 **`NAPSYB`**（地图预置环境声），均**不可建造**；实战包 `YuriCountry` 仍为 **0 可玩科技树、0 HUD 主题** | **尤里建筑与单位（含附属对象及条件解锁）**：`YACNST`、`YAPOWR`（`InfantryAbsorb=yes, Passengers=5, ExtraPower=100`）、`YAREFN`（奴隶矿场）、`YABRCK`、`YAWEAP`、`NAPSIS`（可建版含 `PsychicRevealSpecial`）、`YAYARD`、`GAFWLL`、`YAGGUN`、`NATBNK`（1 格坦克碉堡）、`YAPSYT`、`YAGRND`（粉碎机）、`YATECH`、`NACLON`（复制中心 `BuildLimit=1`）、`YAGNTC`、`YAPPET`（另有 `YADEPT` `TechLevel=15` 不可造）；`INIT`、`YENGINEER`、`BRUTE`、`VIRUS`、`YURI`、`YURIPR`（`BuildLimit=1`）、`PTROOP`（偷尤里科技）、`YDOG`/`YADOG`、`SMIN`+`SLAV`（`PrerequisiteProcAlternate=SMIN`）、`LTNK`、`YTNK`、`CAOS`、`TELE`、`MIND`、`DISK`、`PCV`、`YHVR`、`BSUB` |
| **中立科技建筑** | 仅 [skirmish.ini#L53](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini#L53) 接入 **`CAOILD`**（油井） | 缺 `CAHOSP`/`CATHOSP`（医院步兵自疗）、`CAMACH`（机修厂载具自修）、`CAOUTP`（前哨站武装+修车）、`CAAIRP`（空降机场 `ParaDropSpecial`）、`CASLAB`（`SecretLab=yes` 秘密实验室）、`CAPOWR`（+200 电）及桥头维修小屋 `CABHUT` |

### 5.2 科技树底层门控与生产账本差异

1. **房间开关与 `TechLevel` 未贯通 `-SPAWN`**：
   - Base `can_build`（`src/sim/production/can_build.rs`）统一检查 `RoomBans`、房间 **`TechLevel` (1–10)**、`RequiredHouses`/`ForbiddenHouses` 与 `DisableableFromShell`；
   - Atomic 在 [cncnet/mod.rs#L351-L404](../../crates/engine-client/src/app/cncnet/mod.rs#L351-L404) 虽读取了 `superweapons`、`crates`、`multiengineer`、`mcvredeploy` 等开关到 `MatchConfig.switches`，但 [session/pack.rs#L129-L139](../../crates/engine-client/src/app/session/pack.rs#L129-L139) **目前仅消费了 `bases`**，且 **`TechLevel` 未进入白名单**（直接归入 `unconsumed`）。
2. **泛型前置组 (`POWER`/`PROC`/...) 与 `Owner` / `FindFactory`**：
   - Base 复现原版 6 组泛型前提（`POWER`/`FACTORY`/`BARRACKS`/`RADAR`/`TECH`/`PROC` + `PrerequisiteProcAlternate=SMIN`，`src/rules/prerequisite.rs`）、Ares `Prerequisite.Lists`/`Negative`/`RequiredTheaters`（`src/rules/ares_techno_type.rs`），并在 `FindFactory` 校检 `ownable(factory) & ownable(product) != 0` 与 `naval` 隔离，精准界定占领敌厂能否跨阵营造兵/拼科技。
   - Atomic 除 `TrainENGINEER` 使用 `HasBarracks`（合并盟苏两军工程师）与 `TrainORCA`/`TrainBEAG` 判断 `Side(OwnerHouse)` 外，其余生产技能（[production.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini)、[s3-1b-defense.ini#L57](../../crates/engine-client/scenarios/skirmish-pack/rules/s3-1b-defense.ini#L57)）大多硬绑本方具体建筑 Tag（如 `BuildATESLA` 写死 `GAPOWR,GAAIRC`；`BuildGATECH` 写死 `GACNST,GAWEAP,GAAIRC`；`TrainAMCV`/`TrainSMCV` 跳过维修厂前置）；且因缺乏 `Owner=` 约束，占领敌方建造厂/兵营/车厂后可直接从共有 `House` 队列（[house.rs#L152-L190](../../crates/engine-sim/src/abilities/production/house.rs#L152-L190) 按 `(HouseId, AbilityId)` 精确指派）跨阵营制造。
3. **多厂加速、动态折扣与建造限额 (`MultipleFactory` / `BuildLimit`)**：
   - Base 实现了 **`MultipleFactory=0.8`**（工时按 `0.8^(同类工厂数-1)` 递减，`src/sim/production/factory.rs`）、`NAINDP`（仅 `UnitsCostBonus=0.75`）、`GAOREP`（`(OrePurifier数 + AIVirtualPurifiers[难度]) × 0.25` 矿价加成）、`NACLON`/`YAGRND` 拆分与 **`CheckBuildLimit`**（含在造占用：正数限在场、达标变灰 `AtLimit`；负数限累计产量、达标移除图标 `CanBuild::No`；原版 AI 默认不受其限）。
   - Atomic `QueueManager`（[compile.rs#L412-L473](../../crates/engine-schema/src/rule_compiler/compile.rs#L412-L473)、[admission.rs#L13-L49](../../crates/engine-sim/src/abilities/production/admission.rs#L13-L49)）支持 `Concurrency`、`Capacity`、`Service` 机位校验与 `BuildSpeed`（目前仅用于 [power.ini#L7-L56](../../crates/engine-client/scenarios/skirmish-pack/yr-core/power.ini#L7-L56) 低电 0.8/0.65/0.5 惩罚），**无同类多厂累乘加速**；技能 `Cost=` 为静态 `计数器(正整数)`（[compile.rs#L279-L309](../../crates/engine-schema/src/rule_compiler/compile.rs#L279-L309)），**暂无动态价格折扣**，亦未在 `skirmish-pack` 落地 `BuildLimit` 限额控制。
4. **间谍渗透窃取科技与秘密实验室**：Base 完整实现原版 6 条 `SPY` 渗透分支（含 `RequiresStolenAlliedTech`/`SovietTech`/`ThirdTech`）及 Ares `SpyEffect.*` 与 `CASLAB` 局前/占领授技（`src/sim/{spy_infiltration.rs,secret_lab.rs}`）；Atomic 尚未建立相应支线。

---

<a id="origin-classification"></a>

## 六、来源归属速查：YR 原生 vs Ares 3.0 vs VERA 新增

为严格区分“原版必做基线”、“Ares 扩展合同”与“VERA 现代化选配”（对应路线图 [M8–M12 排期](../roadmap.md#gap-routing)），按来源归类现存差异如下：

<a id="origin-yr"></a>

### 6.1 YR 原生 (`gamemd.exe 1.001`) 核心特性（仍待后续里程碑覆盖）
- **世界视效与地图**：`ABuffer` 像素级渐隐迷雾、`AlphaShapeClass` 发光穿透、`SLOP01Z..04Z` 斜坡深度掩码与左裁切 RLE、`[Lighting]` 动态光照/超武天色/`CombatLight`/`BuildingLight`、多帧 `HVA` 与桥顶阴影、沉船水线裁剪 `FX_SINKING_CLIP`、弹头 `OnFire` 燃火与多帧 SHP/重力/风粒子、`Sonic`/`Magnetic` 折射波、32 点 1px `LineTrail`、光棱支援网/磁暴充能/`SpecialAnim` 28 帧前摇、`DrawPixelFXSparkles`、探照灯、飞机滚转、开火破雾 `RevealOnFire`、`Type=SHROUD` 静音。
- **HUD/交互与战场标**：Cameo 调试文本替换为 `"%s $%d"`、无限连造 `+` 标、右下角/建筑上超武倒计时、雷达通信视频与字幕、`EditLine` 局内聊天、伊文炸弹 `BOMBCURS.SHP` / 停电 `POWEROFF.SHP` / `TalkBubble` / 心控捕获线 / `Primary` 标 / 间谍图标 / 鲍里斯激光 / 队友 `Beacon`、高阶状态指针与 `HealthBarMode` 开关。
- **科技与玩法**：三阵营全部 T1–T10 科技树（含尤里专有与 9 国专属）、6 组泛型前置与 `FindFactory`、`MultipleFactory=0.8`、`BuildLimit`、间谍 6 分支与 `SecretLab`、海军与桥隧、驻军/IFV/乘员逃生/工具箱、200 份仓储经济。

<a id="origin-ares"></a>

### 6.2 Ares 3.0 (`Ares.dll`) 扩展机制与表现
| Ares 扩展特性 | Base 依据模块 | Atomic `925b9925` 对照状态 |
|---|---|---|
| **自定义军衔徽章 (`Insignia`)** & **Shift 左键连造 (`10064520`)** & **`PCX` 读取** & **`[MouseCursors]` 数据表** & **上浮金额 (`DisplayCredits`)** | `selection_overlay.rs`、`dispatch/sidebar.rs`、`sidebar_cameo_atlas.rs`、`cursor_atlas_ares.rs`、`flying_credits.rs` | **已在 M6–M7 落地或原生等价实现**（上浮金额在 Atomic 中支持矿车卸矿与油井提交差额投影，赏金与更多收益来源归 M10） |
| **围墙阵营染色 (`WallRemap`)** | `src/render/overlay_atlas.rs` (`1005D410`) | 待 M9-2 围墙体系验证 |
| **两栖载具入水换图 (`WaterType`)** | `src/app/presentation/instances/shp.rs` (`10048190`) | 待 M9-5 海军与两栖接入 |
| **伊文炸弹定制图 (`IvanBomb.Image`)** & **传感器探测 EVA (`AnnounceDetected`)** | `selection_overlay.rs` (`10057970`)、`radar/events.rs` (`100174F0`) | 待 M10 对应事件与挂件接入 |
| **自定义粒子帧率/调色板 (`DrawParticleSystems`)** & **电弧/激光波三色染色** | `particles.rs`、`electric_bolt.rs`、`wave_geometry.rs` | Atomic 用 `[Beam:*]` / `[Emitter:*]` 数据配置颜色，但粒子系统仅 2px 菱形、缺激光波 |
| **任意尺寸建筑雷达外形 (`FoundationRadarShape`)** | `src/render/radar/tracker.rs` (`1000F510`) | Atomic 已在 M7-2 接入按实际占用格投影雷达像素 |
| **Ares 前置扩展 / `FactoryOwners` / `SpyEffect.*` / `AI BuildLimit` / `FactoryPlant.Multiplier`** | `src/rules/ares_*.rs`、`can_build.rs`、`spy_infiltration.rs` | 归 M10-6 至 M10-8 与 M11-3 离线转译器对照验证 |

<a id="origin-vera"></a>

### 6.3 VERA Base 新增 (`[VERA]` / `VERA-only`) 现代化特性（明确最后再做）

> [!IMPORTANT]
> **排期定位（明确最后再做）**：本节所列全部是 `vera-mod-base` 团队在 **YR 1.001 与 Ares 3.0 之外** 独创的新功能。除 Atomic 已在底座/客户端等价实现者外，**其余可搬入项全部排在 M8–M11/M12 原版与 Ares 主线还原全部收口之后再作最后选配落地**，绝不阻塞或插入主线开发；属于局外大厅/房间壳或外部平台目标的条目按 [AGENTS.md](../../AGENTS.md) 边界合同不予搬入。

1. **已在 Atomic 等价实现**：
   - 无级滚轮镜头缩放（Atomic `0.05..=8.0` 直接片元重采样；Base 为 `MouseWheelZoom` + `WorldZoomPass` `1:1` 离屏合成后放大：`src/render/upscale_pass.rs`）；
   - `FormationLine` 编队阵型线（[formation_line](../../crates/engine-client/src/window/formation_line/mod.rs)；Base 另有方阵 `FormationBlock` 与编队锁定 `FormationLock`：`docs/formation-line.md`）；
   - **纯 INI 数据驱动泛规则与泛技能引擎**：Base 仅留有设计草案 `docs/behavior-rule-engine-roadmap.md`，实际未在 `src/sim/` 落地 `behavior_engine`；Atomic 已直接建成泛对象、`[Ability:*]` 与操作器/事件引擎底座。

2. **明确排在最后再做的可搬选配（仅在 M8–M11/M12 主线完成后评估）**：
   - **微操与指令便利**：`Ctrl+D` 十合一智能上下文指令（`docs/smart-command.md`，旧名 `AutoLoad`）、`Ferry` 自动往返运输（`src/app/input/ferry.rs`）、`FormationBlock`/`FormationLock`（`O` 键）、`RotatePrimary` 多同类工厂轮流出兵（`I` 键，`docs/primary-rotation.md`）、`AutoRepair` 自动修理建筑（`docs/auto-repair.md`）、`MinimapBeacons` 小地图放信标（`docs/minimap-beacons.md`）、非 Ares 模式的 `ShiftQueue` / `ShiftQueueCount` + `Shift+右键` 整批取消 + `Ctrl+左键` 无限连造 + `Alt+左键` 队列插队（`src/app/input/dispatch/sidebar.rs`）、`RightClickOrders`（含双击选屏内同类，`src/app/persistence/options_profile.rs`）、自定义相机热键（`src/app/input/hotkeys/catalog.rs`）。
   - **HUD、画面与无障碍显示**：`HealthBars`（`0` 原版 / `1` 可见全显 / `2` 仅伤残，`docs/health-bars.md`）、`RelationColors` 敌我关系蓝绿红切换（`Alt+A`，`docs/relation-colours.md`）、`veraui.ini` 布局与 `Ctrl+Alt+E` 局内拖拽编辑器（`docs/interface-layout.md`）、`CompactSuperTimers` / `GroupedSuperTimers` / `SuperweaponBuildingTimers` 建筑上方超武读数（`Ctrl+Alt+T`，`docs/superweapon-limit.md`）、`ConvenienceHelp` 修理与装填倒计时行（`Ctrl+Alt+H`）与 `DetailedEvaText`（`docs/convenience-help.md`）、`SmoothSidebar` (xBR) / `HdRadar`、`ColorVisionMode` 全屏色盲矫正滤镜（`docs/color-vision-config.md`）、`HouseColorStrength` 阵营色增艳、`1:1` 离屏缩放与高刷插值 `HighRefreshRateInBattle`、高地建筑脚点 1–2 px 抬升 `high_terrain_building_lift`、半透战争迷雾 `translucent_fog`（`docs/verax.md`）、`[AIPersonalities]` / `[EndGameScreens]` 指挥官视频与自定义胜负结算（`docs/ini-commander-personalities.md`、`docs/ini-end-game-screens.md`）。
   - **玩法规则与扩展开关**：`BuildingProductionQueue=yes` 建筑排队建造（`docs/building-production-queue.md`）、`SuperweaponLimit` (2–20) 与 `SuperWeaponPerBuilding=yes`（`docs/superweapon-limit.md`）、`AINearestEnemy=yes` 修复混战 AI 集火 1 号玩家（`docs/ai-nearest-enemy.md`）、`[JumpjetControls] LandNearby=`/`SmoothFacing=`（`docs/jumpjet-land-nearby.md`、`docs/jumpjet-smooth-facing.md`）、多人同房多观察者与 `Tab` 观战看条扩展（*注：单人观察者条 `StripClass` 本身为 YR 原生*，`src/app/presentation/observer_strip.rs`）、离线遭遇战作弊码 `SkirmishCheats`（`docs/skirmish-cheats.md`）、可选 `--features npbug` 原版缺陷修复分支与 2 处默认放行修复（`docs/npbug.md`）。

3. **依工程边界不予搬入（交外部 CnCNet 启动器或跨仓取舍）**：局外大厅/联机房 UI、房主 `RoomBans`（禁尤/法/间谍/偷科技，`src/sim/game_options.rs`）、`30` 人联机房 GUI 与 `120` 席离线/随机地图编辑器前端、`mod.ini` 与更新器壳、`campaign.ini` 多人战役外围壳、大厅/局内聊天自动翻译 `TranslateChat`/`TranslateMatches`、`Wasm`/`Android` 移植壳与 `verax` 选图热重载。

4. **来源澄清（勿误判为 VERA 原创）**：`TerrainDeformation`（`src/sim/` 重接 `Deform=` 与 TS 角点下陷，`docs/terrain-deformation.md`）与 `PlanMgr` 路径规划模式实为 **TS 遗留 / YR 自带休眠功能重开**；`TurretAnim=` 32 帧炮塔、`Assaulter=`、`CanDetonateTimeBomb=` 属于 **YR 1.001 休眠规则键**（`docs/dormant-stock-rules.md`、`docs/ini-shp-turret-anims.md`）；`Shift 5连造`、`[#include]`、部分 `HasSpotlight` 恢复等来自 **Ares 3.0**（`$Inherits=` 来自 `ra2-mono` 适配，`docs/ini-directives.md`）；`AIBuildLimit=`/`VehicleParachute=` 来自 **NPatch**（`docs/npatch.md`）。

---

<a id="non-goals"></a>

## 七、架构边界上刻意不复刻的差异（不计为缺口）

以下差异由 [工程约束合同](../../AGENTS.md) 锁定为既定设计取舍：
1. **局外外壳 UI**：大厅、房间、选图、战役菜单壳与战后统计页全部交由外部 CnCNet 客户端承担，仓库严格只做纯局内引擎。
2. **历史底层渲染妥协**：不复刻 `2×2` 粗像素 VXL 深度、256×256 单字节索引离屏面、8-bit 查表伪半透明、软件环形 `A-buffer` 或内存满清空纹理缓存。
3. **历史 `gamemd.exe` 数值怪癖**：遭遇战采用 15 TPS + 现代直觉规则，不复刻负伤害清寄生、负伤害 `8 leptons` 截断、隐式 `ROF` 随机抖动或 `Verses=2%` 等历史 bug。
4. **旧式 INI 运行时直读**：主引擎永久不直读 `rulesmd.ini`/`artmd.ini`/`soundmd.ini`/`aimd.ini` 混合包与 Ares/Phobos 键；迁移统一交由离线编译前端与 `@Preset`。

---

<a id="gap-priority"></a>

## 八、后续按里程碑收口建议

1. **客户端轻量抛光 & M7 集中手测（对应 [M7 复测清单](../roadmap.md#playtest-batch)）**：
   - 修复低成本直观遗留：清理 [geometry.rs#L677-L706](../../crates/engine-client/src/geometry.rs#L677-L706) 与白色角括号重叠的黄色选中菱形框；将 Cameo 网格（[grid.rs#L546-L569](../../crates/engine-client/src/sidebar/layout/grid.rs#L546-L569)）开发风 Tooltip 改为常规本地化名称+造价，同步修正 [ui-yr-classic.ini](../../crates/engine-client/src/window/hud/ui-yr-classic.ini)；按清单完成真机手测。
2. **战场画质与技能触发事件同步（[M8](../roadmap.md#m8-world) · 详查[第九节 M8 核实对照](#m8-audit)）**：
   - [D 批次](m8-acceptance.md#m8-d)已把蓄能动画、协作光线和开火视野接至仿真事件。建筑活动影、受击摇摆、跨雾渐变、发光渗透、地形照明、`HVA` 多帧、弹头起火与粒子物理由 E 批次逐项复验。
3. **地图、物理、海军与三阵营全科技树（[M9](../roadmap.md#m9-map) / [M10](../roadmap.md#m10) / [M11](../roadmap.md#m11)）**：
   - 打通 `engine-map` 预置单位/触发器/桥隧与 `SurfaceSpan`，接入基础海军、驻军/IFV/工具箱、`Hover`/`Jumpjet`/`Rocket`/导弹分裂反弹运动原语；
   - [M8-0](../roadmap.md#m8-tech) 已接国家、基础前置、正限额实战挂载与尤里矿业。按 [M10-6 至 M10-11](../roadmap.md#m10-tech) 逐层补齐 `TechLevel`、`-SPAWN` 开关消费、泛型前置组、`MultipleFactory`/`BuildLimit` 账本、间谍渗透与尤里/中立科技体系，并在 [M11](../roadmap.md#m11) 接通多势力主动 AI 与全量离线迁移前端。
4. **VERA Base 独有新功能最终收尾（明确最后再做，见 [§6.3](#origin-vera)）**：
   - 待 M8–M11/M12 原版 YR 与 Ares 主线全部稳定收口后，再统一从 [§6.3](#origin-vera) 筛选需要引入的 VERA 现代化微操与辅助选项作为最后阶段收尾，不在主线里程碑内提前穿插。

---

<a id="m8-audit"></a>

## 九、M8（战场画面与战斗反馈）源码 / 词典 / INI 逐项核实对照

依据 [路线图 M8 规划](../roadmap.md#m8-world)（`M8-1` 至 `M8-7`），逐项核对 `vera-mod-base`（`2b49b6823`）、本地 RA2/YR 词典与原版 `rulesmd`/`artmd` 口径，以及 Atomic（`925b9925`）当前实现与明文实战包绑定如下（下文 `vera-mod-base` 路径均相对其仓库根目录）：

| M8 分项 | 差异核心结论（实态核实） | 原版词典 / INI 依据 | `vera-mod-base` 源码地址 | `vera-atomic` 源码与实战包地址 |
|---|---|---|---|---|
| **M8-1 光影与残影** | ① **跨雾与辉光**：Base 用整屏 GPU R8 `ABuffer` 与 `AlphaShapeClass`（Ares 随实体移动），跨雾边逐像素渐变、车灯/光弧穿透迷雾；Atomic 仅对地形做 47 帧遮罩与 `0.15` 格边缘过渡，精灵按锚点整栋切明暗，无 `AlphaShape` 通道。<br>② **斜坡与左裁切深度**：Base 加载 `SLOP01Z..04Z`、`BUILDNGZ.SHA` 与 `ZShapeSkips`（左边界 RLE 跳过表）；Atomic 仅邻格探测斜坡深度支撑与经验偏置。<br>③ **光照与聚光**：Atomic **已建成** `Lighting` / `LightGrid` / `SceneLighting`（含实体 `Illumination` 与瞬态点光）与 `TerrainShadows` 框架，但实战包**零绑定**；缺 `IonLevel` 超武天色、`CombatLight`（铁幕/力场）与 `BuildingLight` 聚光盘，且未按桥底暗化。<br>④ **VXL 多帧 HVA 与投影**：Atomic 已从 VERA20K 适配平面 VXL 光照页 + `Diffuse`/`BlinnPhong`，但 `rasterize_shadow_with_pose` 硬编码 `hva.get_transform(0, ...)`，且 `Layer::Air` 影只查地高 `terrain.ground_height`、无高架桥面承影。<br>⑤ **`Shadow=yes` 与残影**：实战包中 `YRBuildingLayer` 预设不含 `Shadow=yes`，导致 `GACNST`/`GAPOWR`/`GAWEAP`/`NAPOWR` 的 `Activity*` 图层仍缺阴影；`fog_memory` 的 `Building` 只存主精灵 `body` + `shadow`，不像 Base `FoggedObjectClass` 保存完整附属动画记录列表。 | 《art 词典 2024》：`Shadow=yes`、`AlphaImage=`；《全局代码解释 2024》：`AmbientChangeRate`；`rulesmd.ini` `[Lighting]` 与 `BUILDNGZ.SHA` / `SLOP01Z..04Z` | `src/render/shroud_buffer.rs`、`src/sim/world/alpha_shape.rs`、`src/render/overlay_zshape.rs`、`src/render/building_zshape.rs`、`src/render/zshape_skips.rs`、`src/app/presentation/lighting.rs`、`src/render/combat_light.rs`、`src/sim/world/spotlight.rs`、`src/render/building_light.rs`、`src/render/vxl_shadow.rs`、`src/render/vxl_native.rs`、`src/render/aircraft_shadow.rs`、`src/sim/vision/fog_objects.rs`、`src/app/presentation/instances/fogged.rs` | [gpu/fog.rs](../../crates/engine-client/src/gpu/fog.rs)、[sprite/fog.rs](../../crates/engine-client/src/sprite/fog.rs)、[depth_support.rs](../../crates/engine-client/src/window/visuals/depth_support.rs)、[lighting.rs](../../crates/engine-client/src/lighting.rs)、[illumination.rs](../../crates/engine-client/src/window/visuals/illumination.rs)、[terrain_shadows.rs](../../crates/engine-client/src/app/retail/terrain_shadows.rs)、[voxel/lighting.rs](../../crates/engine-client/src/visuals/voxel/lighting.rs)、[voxel/shadow.rs#L69-L95](../../crates/engine-client/src/visuals/voxel/shadow.rs#L69-L95)、[visuals/shadow.rs#L45-L58](../../crates/engine-client/src/window/visuals/shadow.rs#L45-L58)、[fog_memory.rs#L28-L36](../../crates/engine-client/src/window/visuals/fog_memory.rs#L28-L36)、[yr-core/visuals.ini#L140-L184](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini#L140-L184)、[skirmish-pack/visuals.ini#L278-L325](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini#L278-L325) |
| **M8-2 姿态与打击反馈** | ① **受击摇晃 (`ApplyRocker`)**：Atomic `VehicleMotion::sample` 仅靠本地速度变化量与自身开火 `kick = 1024.0` 驱动摇晃，不接收敌方弹头冲击 `Rocker=yes`（`min(damage*0.01, 4.0) / Weight`）。<br>② **连续贴坡**：Base 通过 `SlopeRenderPhase` 与 `slope_blend` 做跨格斜坡过渡插值；Atomic 的 `YRVehicle` 已按 0.25 格接触半径在同表面连续边采样，悬崖截断，保留逻辑帧平滑。<br>③ **固定翼转向滚转**：Base `normal_fly_pose` 当空速大于 `PitchSpeed` 时按 `PitchAngle` 与转向 `RotationDirection` 施加 `RollAngle`；Atomic 按可见位置差与航向变化计算，使用速度门槛和可配角度。两架战机在常规巡航速度下不强制滚转。<br>④ **受击震屏 (`ImpactShake`)**：Atomic **已建成** `ViewportShake` 与 `ImpactShake=0..=4` 解析及 `CueKind::ProjectileArrived` 触发（正余弦衰减平滑偏移），但实战包**全部模板均为默认值 `0`**，且未复刻 Base `GScreenClass` 偶帧整数衰减/奇帧停顿逻辑。 | 《单位属性 rules 词典 2024》：`Weight=`、`IsTilter=`、`PitchSpeed=`、`PitchAngle=`、`RollAngle=`；《武器系统代码词典 2024》：`Rocker=`（强制 7×7 需非零 `CellSpread`）；《全局代码解释 2024》：`ShakeScreen=` | `src/sim/combat/area_rocker.rs`、`src/app/presentation/screen_shake.rs`、`src/sim/movement/slope_transition.rs`、`src/app/presentation/render_pose.rs`、`src/app/presentation/instances/units.rs` | [vehicle_motion.rs#L36-L102](../../crates/engine-client/src/window/visuals/vehicle_motion.rs#L36-L102)、[voxel/pose.rs#L10-L39](../../crates/engine-client/src/visuals/voxel/pose.rs#L10-L39)、[ground_pose.rs#L25-L67](../../crates/engine-client/src/window/visuals/ground_pose.rs#L25-L67)、[voxel_pose.rs#L191-L223](../../crates/engine-client/src/window/visuals/voxel_pose.rs#L191-L223)、[display.rs#L51-L160](../../crates/engine-client/src/window/display.rs#L51-L160)、[definition.rs#L347-L353](../../crates/engine-client/src/visuals/config/parse/definition.rs#L347-L353)、[yr-core/visuals.ini#L115-L125](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini#L115-L125) |
| **M8-3 光束与粒子** | ① **波束与屏幕折射**：Atomic `BeamKind` 仅支持 `Electric`/`Laser`/`Radiation` 屏幕空间条带，缺 Base `EBolt` 持续绑定发射器 `FLH`、以及 `WaveClass`（海豚 `IsSonic`、磁电 `IsMagBeam`、Ares 自定义色波 `WaveColorData`）对背景像素的多边形折射扫描。<br>② **粒子系统物理**：Base 实现 `ParticleSystem` 五态机（`Gas`/`Smoke`/`Fire`/`Spark`/`Railgun`）、`StateAIAdvance`、重力、阻力、风、`Spark` 弹跳与二次派生及 Ares 定制调色板/帧率；Atomic `Effect::particle` 仅绘制线性初速+透明度衰减菱形小点。<br>③ **弹头起火与地面弹痕**：Base 对 `Sparky=yes` 弹头在红血建筑地基各格随机播 `[AudioVisual] OnFire`（并随 Ares 复原森林 `IsFlammable` 蔓延），且 `SmudgeGrid` 为永久网格态弹坑/焦痕；Atomic 无 `OnFire` 触发路径，且 `Smudges` 上限 `512` 格并在 `Smudge.Ticks=600` 后过期移除、目前仅接在 `EntityDestroyed`/`ProjectileArrived` 上。<br>④ **导弹线尾**：Base 为 32 点 `1px` 环形实线梯度并逐像素做原生 `Z` 裁剪；Atomic 用平滑宽/细丝带（`Trail.*`）。 | 《武器系统代码词典 2024》：`IsLaser`、`IsElectricBolt`（3 股色）、`IsRadBeam`、`IsSonic`、`IsMagBeam`、`Sparky=`、`AttachedParticleSystem=`；《粒子系统说明书 20171213》：`BehavesLike=`、`StateAIAdvance=`、`Deacc=`；《污染物和 Voxel 碎片及杂项词典》：`[SmudgeType]` `Burn`/`Crater` | `src/sim/combat/electric_bolt.rs`、`src/render/electric_bolt.rs`、`src/sim/combat/radiation_beam.rs`、`src/render/radiation_beam.rs`、`src/sim/wave.rs`、`src/render/wave_geometry.rs`、`src/sim/particles/{system_ai.rs,ares_system.rs,spark.rs,smoke.rs,fire.rs,gas.rs,railgun.rs,wind.rs}`、`src/app/presentation/instances/particles.rs`、`src/sim/combat/building_hit_fire.rs`、`src/sim/terrain_fire.rs`、`src/sim/smudge_grid.rs`、`src/render/smudge.rs`、`src/app/presentation/line_trails.rs`、`src/render/line_trail.rs` | [config/beam.rs](../../crates/engine-client/src/visuals/config/beam.rs)、[visuals/beam.rs](../../crates/engine-client/src/window/visuals/beam.rs)、[effects.rs#L16-L214](../../crates/engine-client/src/window/visuals/effects.rs#L16-L214)、[skirmish-pack/visuals.ini#L54-L58](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini#L54-L58)、[skirmish-pack/visuals.ini#L2597-L2645](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini#L2597-L2645) |
| **M8-4 地表动效** | ① **水面与矿石闪烁**：Base 既有开局矿格随机播 `OreTwinkle` SHP（并构建 `GasCloudSys`），又有每帧 `DrawPixelFXSparkles` 像素脉动微光；Atomic 已实现水色板循环动画，但缺两者闪烁逻辑。<br>② **矿量分级与岸波/探照灯**：实战包 **已配置** `[ResourceVisual:OreField]` 12 档矿图（`tib01..12`）与斜坡矿图（`tib13..20`）（仅未配资产场景才退化为菱形块）；海岸波纹、船只航迹（随 M9 海军）与 `HasSpotlight` 探照灯仍缺。 | 《单位属性 rules 词典 2024》：`HasSpotlight=`（TS 遗留，Ares 复原）；`artmd`/`rulesmd` `OreTwinkle` / `Tiberium` 12 级矿图；原生 `DrawPixelFXSparkles` | `src/render/pixel_fx_sparkles.rs`、`src/sim/ore_twinkle.rs`、`src/sim/world/spotlight.rs`、`src/render/building_light.rs`、`src/sim/building_art.rs` | [water_tests.rs](../../crates/engine-client/src/gpu/offscreen/water_tests.rs)、[skirmish-pack/visuals.ini#L14-L80](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini#L14-L80)、[fog_memory.rs](../../crates/engine-client/src/window/visuals/fog_memory.rs) |
| **M8-5 瞄准与蓄能** | 仿真以 `Aim.*` 限制转速、发射角、保持与回正，客户端采样同一轴向。两塔的 28 帧蓄能驱动 `SpecialAnim` 和音效。光棱按来源计数增伤，磁暴按供电与贡献数选择工作和强化状态。共享有界广度优先搜索，允许配置多级转发，不追求旧引擎的遍历顺序。 | 《全局代码解释 2024》：`PrismType=`、`PrismSupportModifier=`、`PrismSupportMax=8`、`PrismSupportDelay=45`；《单位属性 rules 词典 2024》：`Overpowerable=`、`IsChargeTurret=`；《art 词典 2024》：`SpecialAnim=`；Ares `PrismForwarding.*` | `src/sim/movement/turret.rs`、`src/sim/world/techno_ai/building_missions.rs`、`src/sim/world/techno_ai/ares_prism_forwarding.rs`、`src/sim/tesla_charging.rs` | [瞄准](../../crates/engine-sim/src/combat/weapons/axis.rs) · [协作](../../crates/engine-sim/src/combat/weapons/network.rs) · [实战声明](../../crates/engine-client/scenarios/skirmish-pack/rules/s3-1b-defense.ini) · [蓄能回归](../../crates/engine-client/src/window/visuals/building_event_tests/charge.rs) |
| **M8-6 步兵姿态与工厂出场** | 可卧倒模板用恐惧计数、导航状态和弹头护甲组合。`C` 对发令时可见且空闲的所属步兵播放欢呼。三方车厂完工后等待 39 帧，再尝试真实落位。地面门与顶棚按产品模板选择，已付清产品可随工厂易主。兵营三方均验出门遮挡和拾取。 | 《单位属性 rules 词典 2024》：`Fearless`、`Crawls=`；《武器系统代码词典 2024》：`ProneDamage=`；`artmd.ini` 车厂 `GAWEAP_1..4`/`NAWEAP_1..4`/`YAWEAP_1..4` 四层声明与 `[Sequence]` 42 动作表 | `src/sim/infantry.rs`、`src/sim/movement/infantry_action.rs`、`src/sim/door.rs`、`src/sim/world/techno_ai/building_missions.rs`、`src/app/presentation/instances/factory_door_tests.rs` | [恐惧](../../crates/engine-client/scenarios/skirmish-pack/rules/veterancy.ini) · [欢呼](../../crates/engine-client/src/window/visuals/animation.rs#L17)（`gestures`） · [交接](../../crates/engine-sim/src/abilities/production.rs#L11)（`handoff`） · [地面与空中门层](../../crates/engine-client/src/window/visuals/building_event_tests.rs#L477)（`handoff`） |
| **M8-7 开火暴露与视野权限** | Base 实现武器 `RevealOnFire=yes`（`reveal_on_fire`）：非 `Cell` 目标开火时，向受害方人类玩家公开开火者所在位置 **半径 3 格视野** 并刷新 `6` 格/`4` 格视野边界，受“未发现/隐蔽迷雾/非己方战机”条件约束。Atomic 已把 `OnFire` 接到实际受击方，中心格尚不可见时提供 3 格、1 帧视野。强攻空地跳过，致死一击保留受益方。已验持续交火、隐形、重盖、观察切换和三种不开图的武器。视野授权不公开他方的未执行目标。 | 《武器系统代码词典 2024》：`RevealOnFire=`（默认 `yes`，攻击非空地目标时在黑幕中短暂揭露开火者）；《全局代码解释 2024》：`RevealByHeight=yes` | `src/sim/combat/world_fire.rs`（`reveal_on_fire`）、`src/sim/vision/cell_reveal.rs` | [受益方与期限](../../crates/engine-sim/tests/fog_targets.rs) · [三路实战](../../crates/engine-client/tests/yr_core_equivalence/skirmish.rs#L6)（`battle`） · [事件脱敏](../../crates/engine-client/src/session/snapshot/fog.rs) |
