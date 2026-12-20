# VERA Atomic 与 VERA 20K 表现差异审查（二）：世界渲染、战场视效与音视频

> **持续审查文档・第二册**
> 查证日期：2026-12-18。基线同[第一册](vera20k-ui-mouse-differences.md)：`vera-atomic` `main` @ `23ee3fc0`，只读参考 `vera-mod-base` @ `2b49b6823`。本册覆盖世界渲染、地图外观、战场视效、音频、音乐、视频与资产解码；UI、菜单、鼠标与键位交互见第一册，不在此重复。

## 0. 方法、口径与相对第一册的修正

* **证据边界**：结论仍全部来自源码、INI 和仓内验收文档的静态只读比对，**本册未新跑自动化、离屏渲染、音频录制或双进程同帧截图**。涉及真实观感、像素差异、响度与卡顿的结论标为“待运行时 / 手测确认”。

* **分类口径**沿用第一册：**核心缺口**（普通对局可见且偏离参考基线）、**设计差异**（Atomic 的现代化选择）、**Base 扩展示意**（Ares 或 Base `[VERA]` 选配）、**边界外 / 后续里程碑**（产品或 Roadmap 明确不在此处收口）。

* 本文件只写仓内相对路径；Base 路径统一写作 `vera-mod-base:<仓库内路径>`。

### 对旧记录与第一册的修正（防止把已做能力当缺口）

| 项目 | 当前事实 | 依据 |
| --- | --- | --- |
| 伊文炸弹贴图 | Atomic **已有** `bombcurs.shp` 静态挂件，原文“伊文炸弹 `BOMBCURS.SHP` 未接入”应改为“有静态帧，缺计时逐帧动画” | `crates/engine-client/scenarios/skirmish-pack/visuals/soviet/roster.ini` 的 `[Badge:TimedCharge]` |
| 建筑断电与维修图标 | Atomic 已有 `poweroff.shp` 七帧脉冲与 `wrench.shp` 七帧图标，均为状态标签驱动 | `crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/services.ini` |
| 航迹、沉没水线与桥隧 | Atomic 已有 `wake.rs`、`sinking.rs`、桥隧投影与洞顶遮挡；不能沿用旧表“未做” | `crates/engine-client/src/window/visuals/{wake.rs,sinking.rs,map_overlays.rs}`、`docs/reference/m9-plan.md` |
| 半透迷雾 | Atomic 的 `[FogOfWar] FogOpacity` 默认 `0.5`，默认就是半透压暗；Base 的 `translucent_fog` 是默认关闭的 VERA 图形选配，两者不是“有/无”关系 | `crates/engine-client/src/visuals/config/fog.rs`、`vera-mod-base:docs/verax.md` |
| 画面折射 | Atomic 不只有折线光束：`BeamKind::Refraction` 与 `gpu/wave.rs` 确实做屏幕空间背景折射；它与 Base 的原生 `WaveClass` 持久波不是同一套对象 | `crates/engine-client/src/window/visuals/beam.rs`、`crates/engine-client/src/gpu/wave.rs`、`vera-mod-base:src/render/wave_geometry.rs` |
| 资产解码 | Atomic 已支持 PCX、GAME.FNT、WAV（PCM/IMA ADPCM）、Westwood AUD、`audio.bag/.idx`；缺的是 Bink 视频与 Base 的工具类模块，不是“没有 PCX/WAV” | `crates/engine-assets/src/{lib.rs,audio.rs,hud.rs}` |

### 一眼结论

| 级别 | 结论 | 分类 | Atomic 现状 | VERA 20K 参考 |
| --- | --- | --- | --- | --- |
| **P1** | **地图预置弹痕 `[Smudge]` 完全不显示** | 核心缺口 | `vera-yr` 地图审计把 `smudge` / `smudges` 标为 `unbound`、`visible:false`；`engine-map` 无 `Smudge` 解析 | 地图载入时写入 `SmudgeGrid`，由 `render/smudge.rs` 在对应地格绘制；多格足迹可覆盖相邻格 |
| **P1** | **伪装、原生隐形观感与特殊状态标记未对齐** | 核心缺口 / 待 M10-5 | 无伪装绘制；隐形固定 `0.35` 透明度；无超时空/超武环境光/磁能音爆等状态表现 | 幻影/间谍伪装换图与选中闪烁；原生半透明选择器并在隐形相位隐藏影子；超时空画面旋转发白、核爆/闪电风暴天气与离子波 |
| **P1** | **伊文炸弹只有静态图标，没有倒计时时钟** | 核心缺口 | 定时炸弹挂件只画 `bombcurs.shp` 第 0 帧 | 单位上 `BOMBCURS.SHP` 按剩余时间逐帧变化；侧栏同时有 `bomb_ticks` 倒计时条 |
| **P1** | **普通音效播放没有优先级抢占、没有随机音高/前置延迟/音量抖动** | 核心缺口 / 听感 | 普通音效按 `[Audio] Limit`（包内沿用默认 32）与单音 `Limit` 准入，满额直接丢弃新请求；`[Sound:*]` 未解析 `FShift`、`VShift`、`Delay` | 13 路普通声道加保留语音流，按 `Priority=` 抢占低优先级；`FShift`/`VShift`/`Delay` 让爆炸与语音每次不同 |
| **P1** | **EVA 排队模型是单一 PRIORITY 队列** | 核心缺口 / 听感 | `EVAQueue=4` 单队列，仅 `Critical` 能打断当前较低优先级播报；无 `EvaType` | 四档 priority FIFO、`Standard`/`Interrupt` 单槽、`QueuedInterrupt` 与 `Critical` 独立列表；暂停/挂起深度与 500ms 间隔 |
| **P1** | **音乐只有固定顺序播放列表** | 核心缺口 / Base 扩展 | 仅 `[MusicPlaylist]` 4 首顺序循环或 `Loop=no` 停止，无随机、无主题切换、无曲库目录 | `THEME.INI`/`THEMEMD.INI` 目录、随机选曲、各界面/胜负主题生命周期；VERA 另有 `musics/` 自定义曲库与独占模式 |
| **P2** | **音效与 EVA 没有屏上文字** | 核心缺口 / 文本呈现 | EVA 只有声音，没有字幕行或详细文本名 | `MessageList` 插入 EVA/系统行，`DetailedEvaText` 可选详细播报文本，影片走 `subtitlemd.txt` |
| **P2** | **Bink 视频链缺失** | 边界外 / M14-2 | `engine-assets` 无 Bink/VQA 解码模块，只剩错误枚举残留；无视频播放与字幕叠加 | 完整 Bink 容器/视频/音频解码与 `bink_movie.rs` 渲染；VERA 的心跳通信、胜负片与 Base 战役/片头片尾共用 |
| **P2** | **地图弹痕运行期形态与容量不同** | 设计差异 / 打磨 | 仅表现层 `Smudges`，每格一条、`MAX_SMUDGES=512`、按最旧淘汰；宽高 `1..8` 格区域盖同图 | 仿真持有逐格 `SmudgeGrid` 与多格对象，`data` 字节决定偏移，完整足迹与光照材质进入绘制 |
| **P2** | **VERA 画面选配未接入** | Base 扩展示意 / M11-4 | 无 `SmoothSidebar`、`HdRadar`、`ColorVisionMode`、`HouseColorStrength`、`high_terrain_building_lift`；已做连续缩放、高倍视野与亚帧插值 | 提供 xBR 侧栏、高清雷达、全屏色觉矫正、阵营色强度、地形抬升、滚轮缩放 1:1 离屏放大等选配 |
| **P2** | **没有独立截图热键** | 核心缺口 / 工具 | 只有 `F9` 现场包里的 `screenshot.png` | `ScreenCapture` 热键保存不含软件光标的 `SCRN%04d.pcx` 序列 |
| **—** | **已对等或 Atomic 更强** | 非缺口 | 海军航迹、沉没水线、建筑残影、迷雾边缘、动态光、对象与地形阴影、方向遮罩、SHP 动画生命周期、碎片、电弧、辐射地表染色、桥隧遮挡、运行时弹痕 | 见下文“对等与易误报” |

---

## 1. 地图预置贴花：1,885 条现成弹痕被清空（P1）

* **Atomic**：`crates/engine-client/src/bin/vera-yr/maps/audit.rs` 在解析地图节时，把 `units`、`infantry`、`aircraft`、`smudge`、`smudges` 一起归为“无绑定，已省略”，生成的记录直接写死 `status:"unbound"`、`visible:false`、`destructible:false`、`authority:"none"`。`crates/engine-map/src` 没有 `[Smudge]` / `[Smudges]` 的解析与字段。实际效果是：**地图作者在地图上预画的弹坑、焦痕、轮胎印不会生成任何画面对象**。

* **Base**：`vera-mod-base:src/sim/smudge_grid.rs` 文件头明确写明“per-cell mutable smudge state — runtime craters, scorch marks, and pre-placed map decals；seeded from the map's `[Smudge]` section at sim init”；`vera-mod-base:src/render/smudge.rs` 读取 `SmudgeGrid` 与 `SmudgeTypeRegistry`，在对应地格上、地形之后实体之前提交 `SpriteInstance`。多格 `SmudgeType` 用 `data` 字节重定位，并在同一足迹上合并/重复绘制。

* **不是只影响自制图**：`docs/reference/m9-plan.md` 的官方地图批量统计记录显示，270 张图中有 **1,885 条弹痕**和 8,935 个路径点——这些弹痕在 Atomic 当前转换/装配中全部被跳过。它比“少数冷门 Mod 字段”更接近“官方图画面普遍变干净”。

* **Atomic 运行期弹痕已有但不等价**：`crates/engine-client/src/window/visuals/effects.rs` 的 `Smudges` 持有 `BTreeMap<(i32,i32), Smudge>`，`MAX_SMUDGES = 512`，满额时按 `(frame, sequence, cell)` 淘汰最旧；每个地格按 `Smudge.Width/Height` 把同一张 `SmudgeVisual` 图投到 `1..=8` 格区域，`Smudge.Ticks=0` 持久、否则衰减。`smudge_art.rs` 负责地表投影与材质缓存。与 Base 的差别有三点：① 容量上限会使长时间密集交战后的旧痕消失；② 没有地图预置来源；③ 没有 Base 的多格足迹 `data` 偏移与完整对象语义。

* **判断**：这是本册最明确、成本相对可控的“普通地图可见缺口”。由于弹痕不参与伤害/占用，Atomic 按表现边界可以只在地图导入后生成静态贴花层，不必把整张弹痕网格塞进仿真；若未来有读取地表弹痕的玩法，再按元逻辑合同下沉。验收应在含有 `[Smudge]` 的原版图上做“进入地图即见、缩放/平移不丢、迷雾下不可见、读档/回放不重置”。

**依据**：`crates/engine-client/src/bin/vera-yr/maps/audit.rs`、`crates/engine-map/src`、`crates/engine-client/src/window/visuals/{effects.rs,smudge_art.rs}`、`docs/reference/m9-plan.md`；`vera-mod-base:src/sim/smudge_grid.rs`、`vera-mod-base:src/render/smudge.rs`、`vera-mod-base:src/map/map_file.rs`。

---

## 2. 特殊状态、标记与目标线（P1 / 待 M10-5）

### 2.1 隐形与伪装

| 维度 | Atomic | Base | 判断 |
| --- | --- | --- | --- |
| 隐形透明度 | `window/visuals/cloak.rs` 的 `CLOAKED_OPACITY = 0.35`，四相位 `Visible/Cloaking/Cloaked/Decloaking`，按 `CloakFade` 的帧数在 1.0 与 0.35 间线性渐变 | `render/draw_state.rs` 用原生 cloaking selector bits 组合半透明级别，另区分完全隐形、渐隐与渐显；`instances/shp.rs` 的影子准入只在可视化状态 0/1 通过，完全隐形/渐隐阶段不画影子 | Atomic 是统一淡到 35%，且 `CloakFades::apply` 会对同一 handle 的精灵统一乘透明度（影层可能一起变淡）；Base 影子直接消失、透明度按原生选择器。**源码可确认，观感待手测** |
| 伪装 | 场景包在盟军侧栏和警犬提示里明写 `Disguise unavailable`、`no disguise detection`；全仓未发现 `DisguiseRuntime` / `draws_disguise` 对应实现 | `sim/cloak_disguise.rs` 的 `DisguiseRuntime`、`render/draw_state.rs` 的 `draws_disguise` 与闪烁、`instances/shp.rs` 的 `active_disguise` 换图与影子处理 | **核心缺口，归 M10-5**：幻影/间谍伪装不仅缺少玩法，也让当前已上架的 `MGTK` 等模板成为“可生产但无伪装表现” |
| 探测显现 EVA | `AudioEvent::Detected` 已有规则事件，但 `evamd.ini` 无同名原版播报 | 原生有探测/伪装识别的显示与侧栏图标规则，VERA 提供 `AnnounceDetected` 选配 | 边界/里程碑项，待 M10-5 与对应单位一起接，不在本册判为普通缺陷 |

### 2.2 伊文炸弹时钟与其它挂件

* **已对等**：维修扳手、断电标记均由 `When.Tag=Repairing/PowerOff` + 七帧 SHP 驱动，阵营可见性也与 Base 的“盟友见扳手、主人见断电”对齐（`yr-core/visuals/services.ini`）。

* **缺口**：`TimedCharge` 目前是 `[Badge:TimedCharge] Image=bombcurs.shp Frame=0`，**始终静态**。Base 的 `app/presentation/ui_overlays.rs` 有 `HudBomb`、`clock_frame` 与 `sim.bomb_clock`，调用 `BOMBCURS.SHP` 的计时条带；`sidebar_render.rs` 另有 `BombTick` 列表。Atomic 未发现炸弹倒计时选帧或侧栏炸弹计时条。当前普通对局中伊文（`IVANBomber`、`IvanBomb` 状态）已经实现，因此这是**已上架玩法的可见反馈缺项**，建议与 M10-5 的炸弹图标/计时统一补。

* **其它标记**：Base 的 `TalkBubble`（`app/presentation/talk_bubble.rs`）、心控/捕获牵引线、`Primary` 建筑标记、队友文字信标、雷达信标（`render/beacon_art.rs`、`state.rs::beacons`）与间谍偷窥生产图标，在 Atomic 中均未发现对应实现；它们多与未接入的心控、联机、渗透玩法绑定，归 M10/M12，不计入当前基础对局缺陷。第一册已覆盖战略信标入口，本册不重复。

### 2.3 选中行动线与特殊射线

* **对等**：选中/下令 25 帧行动线、建筑集路线与 `Target`/`Attack` 分类在 Atomic 已有，走 `window/controls/{feedback,tactical,rally}.rs` 与 `window/visuals/markers.rs`；`docs/reference/skirmish-pack-visual-audit.md#m67c` 记录了离屏线条验证。

* **未对等**：Base `app/presentation/target_lines.rs` 除了上述，还生成**心灵探测器虚线**（`emit_psychic_detection_line`，`YURI` 心灵感应/`NAPSIS` 探测）与 Ares **空袭照射线**（`app/presentation/airstrike_lines.rs`）。Atomic 只有巡逻规划折线与普通行动线；前者属于 M10 心灵探测与鲍里斯/空袭功能，后者与超武/心控一起接，不能误写成普通选中线问题。

---

## 3. 战斗动画、光束、粒子与超武环境效果

### 3.1 已对等的视觉底座（不要再报“没有”）

* **SHP 动画**：Atomic `visuals/config/animations.rs` 已有 `Mode=Normal/Flat/Tiled`、`LoopStart`/`LoopEnd`/`LoopCount`、`Reverse`、`TicksPerFrame` 与六档 `TicksByRate`、`Opacity`/`OpacityAt`、`ZAdjust`/`YSortAdjust`、`Shadow`；`AnimationBinding` 覆盖 `WeaponFired`、`ProjectileArrived`、`DamageApplied`、`EntityDestroyed`、`Attached`、`FlightTrail`（含拖尾、足迹、延迟与替换主体）。`docs/manual/06-visuals-audio-ui.md` 给出的烟尾、闪光、建筑损伤火点与金属/轮胎碎片配置，均有对应字段。

* **发射器与碎片**：`visuals/config/emitter.rs` 与 `window/visuals/{emitters,particles,animation_pool}.rs` 支持持续点/瞄准发射、`VariantGroup`、`Chance`、`Limit`、`SurfaceHeight`、风/重力/阻力/减速/反弹、`SpiralRadius`/`Twist`、`ChildAnimation`、`ImpactAnimation`、`TailAnimation`、`OnBeam`/`OnDeathWarhead`；`fragments.rs` 支持 SHP 与 VXL 碎片、尾烟、落地动画与 256 名额。**旧总表与早期文档若仍写“无发射器/无粒子/无碎片”已过时**。

* **程序光束**：`BeamKind::Electric|Laser|Radiation|Refraction` 均已实现；Electric 多股折线（`STRANDS=8`/`LEVELS=8`），Laser 双芯与外晕，Radiation 支持目标附近 `GroundRadius` 地表染色与寿命衰减，Refraction 通过 `gpu/wave.rs` 捕获世界色缓冲并偏移采样。不要将“原子没有音爆波/磁能波”误写成“没有折射”。

* **建筑与单位表现**：建造/变卖逆播、吊臂、受损火点、烟尘、残骸、步兵 42 动作、步坦转向与车体摇晃、炮管后坐、步枪/机炮八向枪火与线尾、飞行尾迹、岸波/水面微光/矿格闪烁、港口/海军航迹与沉没水线都已接入，具体验证见 `docs/reference/skirmish-pack-visual-audit.md` 与 `docs/reference/m9-plan.md`。

### 3.2 仍存在的结构差距

| 项目 | Atomic | Base 参考 | 判断 |
| --- | --- | --- | --- |
| 原版动画段链兼容键 | `[Animation:*]` 为固定片段 + 线索绑定；未发现 `Next=`、`ExpireAnim=`、`BounceAnim=`、`RandomRate`、`RandomLoopDelay`、`Bouncer=yes`、`MakeInfantry=` 的对应入口 | `rules/art_data.rs` 与 `sim/anim_class/{ai,bounce}.rs` 支持段链切换、随机节拍、弹跳/落地与死亡生成步兵 | **Mod 兼容性缺口**；当前包死亡/枪火由显式片段覆盖，但带段链或随机节拍的 Ares/原版动画移植时要手写多段绑定，不能声称“所有 art.ini 动画即插即用” |
| 持久 `WaveClass` | 没有与 Base `sim/wave.rs` 对应的独立仿真波对象：音爆、磁能波、震波等的位移、持续伤害与覆盖地格判定未接入；现有 `BeamVisual` 是表现提示，不写伤害 | `sim/wave.rs` 持有生命期、来源/目标关系、双淡出与逐格伤害；`render/wave_geometry.rs` 渲染 Sonic/Magnetic/Laser 多边形，`fire_effects.rs` 按武器 `IsSonic`/`IsMagBeam` 决定位移与颜色 | 待 M10-5/M10-12；**不是屏幕折射缺失**，而是“持续波作为仿真对象 + 原生多边形遮罩”的差距 |
| 气体/火流/轨道光线粒子 | 有烟/火/毒云 SHP 表现和发射器近似，但毒云、移动火流、Railgun 螺旋光点没有仿真位置、来源与周期伤害（`docs/roadmap.md#m10-12` 明确留待后续） | `sim/particles/{gas,fire,railgun}.rs` 与 `ares_system.rs` 持有周期伤害/接触判定与粒子 AI，表现只是结果 | 当前包只有毒云视觉，尚无对应伤害与持久气体场；待 M10-12，勿重复登记“无粒子系统” |
| 超武环境与天气 | 未发现 `chrono_screen`、`terrain_ion_blast`、`ion_level`、`NukeAmbientChangeRate`/`DominatorAmbientChangeRate`、`Weather.Bin` 等实现；地图 `[Lighting]` 与瞬态光已有 | 超时空画面旋转发白（`render/chrono_screen.rs`）、离子炮地形波纹（`render/terrain_ion_blast.rs`）、核爆/支配者环境光渐变与闪电风暴天气（`map/lighting.rs`、`sim/superweapon/lightning_storm.rs`）、`Weather.Bin` 天气 | 随 M10-5 超武接入；当前基础对局未触发，不作为普通缺陷 |
| 地形变形 `TerrainDeformation` | 无地表凹陷/弹坑变形；弹痕只是贴花 | Base 重新接通 TS/YR 休眠的 `[CombatDamage] TerrainDeformation`（`docs/terrain-deformation.md`） | 属于休眠原版/TS 遗留能力重开，不是 YR 默认普通对局基线；作为后续玩法与画面选配 |

---

## 4. 地表、光照、迷雾、天气与地图细节

### 4.1 光照与阴影

* **对等**：地图 `[Lighting]` 的 `Ambient/Red/Green/Blue/Ground/Level`、对象 `ExtraLight`、`AirborneSteps`、点光 `LightVisibility`/`LightTint`、建筑火点烟点、`AlphaImage` 方向遮罩、地形自阴影、`TerrainShadow`、VXL/SHP 多帧阴影、水面着色、桥下/洞口暗化在 Atomic 均有对应实现（`crates/engine-client/src/lighting.rs`、`window/visuals/{illumination,light_stamps,shadow,depth_support}.rs`、`app/retail/terrain_shadows.rs`、`docs/reference/m9-plan.md`）。

* **设计差异**：Atomic 用连续浮点采样公式按实体位置与离地高度计算 `ambient - ground + level × elevation` 与点光；Base 用整数/量化 `CellLightGrid` 与 `LightProfileCache` 缓存逐格 RGB 轮廓再着色。两者在光斑边缘、坡面和高台建筑上的色阶过渡可能不同；Atomic 更平滑、Base 更接近原生分格感。**不能把“数值算法不同”直接写成缺陷，若要逐像素对齐需离屏参考图复核**。

* **待超武**：Base 的环境光渐变、核爆/支配者变色、闪电风暴的 `ion_level` 与降雨/风暴切换在 Atomic 中不存在；见 §3.2。

### 4.2 迷雾与搜索/探测

* **对等**：World 地形、精灵、附着层、残影、雷达共用逐像素雾权重；八邻域边缘选帧、完整菱形补齐、可见区/探索区/未探索区三层、己方单位在未探索格保持可见但影子与残影不得画到黑幕上，均在 `gpu/fog.rs`、`window/visuals/fog_memory.rs` 与 `docs/reference/skirmish-pack-visual-audit.md` 中验证过。

* **风格差**：Atomic `[FogOfWar] FogOpacity` 默认 `0.5`，探索过的地形会以 50% 压暗显示；Base 默认使用原版观感，`[graphics] translucent_fog=true` 才让地形透出同时隐藏未见敌方对象（`vera-mod-base:docs/verax.md`、`src/app/presentation/instances/helpers.rs`）。这是**默认观感选择**，不是缺失；若产品目标是“默认更像原版”，需要把该值降到 1.0 或提供选项，而不是补功能。

* **特殊遮蔽与揭幕**：Base 的 `GAGAP`（裂缝产生器）逐格反隐/遮罩、`NAPSIS` 心灵感应、间谍卫星、闪电风暴环境视野在 Atomic 中仍按 `docs/roadmap.md` 的 M10 清单未全部完成；当前包只有 `GAGAP` 范围指示圈与 `NAPSIS` 预置占位。对局中可观察的“视野染色/大范围重遮罩”尚未完整。

### 4.3 地图外观与地表动效

* **对等/更强**：多战区混合调色板、独立地块色板、资源按密度/坡面选图、`WaterCycleStart/End/Ticks` 调色板轮转、水面与矿格微光、开局矿格 `InitialAnimation`、弹痕运行期贴花、`MapOverlayVisual` 墙/树/洞顶/桥面与阴影、Tunnel 洞顶深度遮挡均已具备。Atomic 的 `[TerrainAnimation] Shore.*` 岸波是**Atomic 自有可选项**（Base 没有同名表现），属于增强而不是缺口。

* **待逐图复核**：`docs/reference/m9-plan.md#m9-3` 明确剩余边界包括完整桥坡变体、桥头关联逐图复核、`LOBRDG27/28` 尚未解码以及更多官方图的桥隧画面；这属于验证与少量素材覆盖缺口，不应写成“无桥隧渲染”。

### 4.4 弹痕生命周期（与 §1 呼应的 P2）

Atomic 是表现层字典：最多 512 个格位，满额删除最旧；`Smudge.Ticks>0` 到期淡出；`Smudge.Ticks=0` 保留到同格替换或容量淘汰。Base 是仿真侧 `SmudgeGrid`：不设 512 上限、按格保存对象与足迹，存档、回放与多格对象一致。对普通两分钟手测影响很小，但对超长对局或大规模轰炸场景，Atomic 会出现“战场回春”现象（旧弹坑被挤掉），建议至少在预置地图接入后统一评估容量和持久化策略。

---

## 5. 缩放、像素呈现与显示选配

* **设计差异**：Atomic 在 `0.05..=8.0` 之间连续缩放，单位/地形直接重采样（仅 VXL 投影阴影等少数做滤波），保持像素边缘但高倍时会有跳像素；Base 的 `MouseWheelZoom` 默认关闭，开启后使用离散视野档与 `WorldZoomPass`（世界先 1:1 合成再边界放大，`vera-mod-base:src/render/upscale_pass.rs`），所以 Base 高倍整体放大与 Atomic 逐元素重采样在边缘和阴影上会不同。两者都能清楚观察战场，不是“谁缺缩放”。

* **Base/VERA 选配**（产品上归 M11-4，明确最后再做，见 `docs/roadmap.md#m11-4` 与 `docs/reference/vera-base-differences.md` 的 VERA 清单）：

  * `SmoothSidebar` / xBR 侧栏平滑、`HdRadar` 高清雷达；
  * `ColorVisionMode` 全屏色觉矫正（`vera-mod-base:src/render/color_vision.rs`，覆盖世界、侧栏、菜单与软件光标）；
  * `HouseColorStrength` 阵营色强度、`high_terrain_building_lift` 高台建筑 1–2px 抬升；
  * `HighRefreshRateInBattle` 与高刷插值（Atomic 已有可选的亚帧插值启动项，但选项入口与默认值不同）；
  * `MouseWheelZoom` 四档视野与中键复位（与第一册 §5.4 的滚轮差异一致）。

* **截图**：Base 在 `hotkeys/catalog.rs` 有 `ScreenCapture` 命令，`render/screenshot.rs` 把上一帧组合（无软件光标）写成 `SCRN%04d.pcx` 序列，`frame.rs` 同时支持高刷下的已呈现帧缓存；Atomic 只在 `F9` 现场包里生成 `screenshot.png`（`window/bug_report.rs`、`loop_events/redraw.rs`），没有面向玩家的独立截图热键。若玩家需要留图，建议补一个不依赖调试上报的截图动作。

---

## 6. 音频、EVA 与音乐

### 6.1 音频引擎与播放

| 维度 | Atomic | Base | 判断 |
| --- | --- | --- | --- |
| 解码与输出 | 预解码 WAV（8/16 位 PCM、IMA ADPCM、单/立体声）与 Westwood AUD（含 `audio.bag/.idx`），CPAL 软件混音；效果/EVA 缓存预算默认 32 MiB（实测包 64 MiB），音乐缓存 96 MiB；256 个混音声部，无设备时静音可玩 | `assets/{wav_file,aud_file,audio_bag,ima_adpcm}.rs` 解码，rodio 输出；原生风格的声道/流播放层，完整 Bink 音频另有解码 | **实现不同但基础音质/格式对等**；Atomic 的预解码缓存换来了曲目即时切换与确定性，代价是内存与启动解码；Base Bink 音频随 Bink 视频缺失 |
| 声道仲裁 | 单音 `[Sound:*] Limit`、`Cooldown`、`Dedup`、`Priority`；全局 `[Audio] Limit`（默认 32，最大 256）；同帧按优先级降序逐条处理，但**普通 `Effect` 满额后直接丢弃新请求，没有抢占** | `audio/arbiter.rs`：16 个 DirectSound 缓冲中 13 路普通声道、3 路保留给 EVA/语音/电影流；按 `Priority=` 抢占最低优先级，`Limit=`、`Delay=`、循环与播完排队均有独立规则 | P1 听感差异：Atomic 并发更多，但大战/密集开火时重要音（如超武、警报）可能被较低优先级先占满后丢失；Base 会按优先级替换 |
| 音高/延迟/音量抖动 | `[Sound:*]` 解析 `Volume`（路径内）、`Spatial`、`Limit`、`Cooldown`、`Priority`、`Dedup`、`Control`；**未解析 `FShift`、`VShift`、`Delay`** | `rules/sound_ini.rs` 与 `audio/sfx.rs` 使用 `FShift` 随机百分比音高、`VShift` 随机音量、`Delay` 毫秒前置延迟，且有明确的整数 x87 语义 | P1/P2 听感差异：Atomic 的连续爆炸、枪声与重复语音完全同音同拍，Base 有原生随机变化；属于通用可配置参数，补进 `[Sound:*]` 即符合零编程合同 |
| 立体声与空间衰减 | `[Audio] SpatialRange=10`、`PanLimit=85%`；`Source=Screen/Local/Global`；视口内不衰减，超出按水平越界与两倍垂直越界取大、线性衰减，增益低于 5% 裁切；镜头移动实时更新在播源；带 `Visibility=Visible/Explored` 权限门控 | `sfx.rs::calc_volume_and_pan` 基于投影后的客户端点与视口中心计算，`MinVolume` 默认 20%、`Range` 默认 10、`PanLimit` 表；同样有 `SHROUD` 门控 | 两者都有空间衰减、声像和权限过滤，但曲线、默认最小音量、缩放相关口径不同；**实际听感需手测**，不要写“没有 3D 音效” |
| 暂停/切出 | 暂停时暂停世界/EVA/跟随声源与音乐采样位置，保留非位置菜单反馈（`audio_output.rs`） | 原生暂停/菜单音频逻辑由播放层持有，VERA 另有音量渐变与音频健康诊断（`output_health.rs`） | 设计差异，不列为缺口 |

* **覆盖粒度**：Atomic 的 `AudioEvent` 枚举为 `Select/Move/MoveStart/MoveLoop/Ambient/Attack/Building/Ready/Funds/LowPower/BaseUnderAttack/Cheer/CreditUp/CreditDown/HarvesterUnderAttack/UnitLost/Cloak/Decloak/Detected/TagEntered/RemovedBy/Victory/Defeat`；加上 `AudioKey`（`Assist/Charge/Weapon/ProjectileLaunch/ProjectileArrival/EntityDestroyed/DamageApplied/UnitProduced/BlueprintPlaced`）、`AnimationSound` 与 `TagEntered/RemovedBy`，现有包的大部分语音和销毁/技能音已能挂上。Base `audio/events.rs` 另有独立的 `EntityCrushed`（`CrushSound`）、`WallCrushed`、`EntityDeployed`/`EntityUndeployed`、`BuildingGarrisonedSfx`、`BridgeRepaired` 等语义事件；Atomic 尚无对应枚举，需要借标签/技能声音组合，不能声称“所有原版音效字段一键兼容”。当前基础包中这些机制多未接入，故归入后续玩法音效，而非普遍缺音效。

### 6.2 EVA 排队

* **Atomic**：`presentation/audio.rs` 维护单一 `pending` 队列，`EVAQueue` 在实战包设为 `4`；同帧按 `AudioPriority` 降序处理，`Critical` 可取消当前正在播放的较低优先级 EVA；`session/audio_output.rs` 固定 500ms 的 EVA 播报间隔并在通道上互斥回执。`[Sound:*]` 没有 `EvaType` 字段。

* **Base**：`rules/sound_ini.rs` 解析 `EvaType`（`Standard`/`Queue`/`QueuedInterrupt`/`Critical` 等）与 `EvaPriority`；`audio/vox.rs` 维护四个优先级 FIFO、单槽 `pending`、`interrupt_list`、`critical_list`、当前条目、暂停深度 `pause_depth` 与挂起深度 `suspend_depth`，间隔同样是 500ms。`audio/voice_queue.rs` 还管理对象语音的重复抑制与待播/在播状态。

* **判断**：两者都重放 500ms 间隔和基本优先播报，但 Atomic 把“中断/排队/最高优先”压成 5 档 `Priority` + 单一容量 4 的队列，和 Base 的多队列深度与 `EvaType` 不是同一个语义。连续警报（基地受击、矿车受击、缺电、单位就绪同时到达）时，Atomic 更容易丢播或把不同类播报按统一队列重新排序。补 `EvaType` 或至少把队列容量按类别拆开，属于不需要新仿真的表现层可配置能力。

### 6.3 音乐

* **Atomic**：`session/audio_output/score.rs` 只做固定列表顺序播放：`[MusicPlaylist] Tracks=A,B,C,D`（实战包 4 首）与 `Loop=yes/no`，首尾相接、缺少/空曲目跳过；`StartupMusic=<Sound>` 是开局单曲一次，和播放列表互斥。`presentation/audio.rs` 对音乐还检查队列/通道冲突，但**没有随机选曲、没有主题切换、没有自定义目录、没有曲间淡入淡出**。本地暂停冻结当前采样位置并在恢复时续播。

* **Base**：`audio/theme.rs` 持有 `THEMEMD.INI`（并追加 VERA `THEME.INI`）目录、可用性扫描、`Next_Song` 随机/允许集合、队列与 `g_intro/score/credits` 等界面生命周期槽（`active/retained/pending`），`audio/music.rs` 做流式播放与音量渐变；VERA `audio/custom_music.rs` 另支持 `musics/music.ini` 自定义 WAV/AUD 曲库、`ExclusiveMode=yes` 仅使用自定义曲目。

* **判断**：Atomic 当前等价于“固定歌单循环”，普通对局内有稳定音乐；但 Base 的选曲随机性、菜单/开场/结算的主题切换与 Mod 曲库扩展在 Atomic 全缺。属于 P1 听感与 Mod 扩展缺口，且应坚持纯 INI（主题目录、播放类别、随机/顺序），不要做硬编码主题名。

### 6.4 EVA/系统文本与字幕

* Atomic 只有第一册 §2 所述的 `TacticalFeedback` 四类系统文案；EVA 播放时没有同步文本行、没有发言者/颜色/逐字显示，也没有 Base 的 `DetailedEvaText`（详细 EVA 文本名）或视频 `subtitlemd.txt` 字幕通道。Base 在 `ui/messages.rs`、`docs/convenience-help.md` 与 `commander_feedback.rs` 中把 EVA 文本、字幕和影片音频统一接入消息/字幕层。对听障玩家和嘈杂环境，这是明显的信息可发现性差异；建议至少给 EVA 事件增加可选文本行，后续再并入消息区。

---

## 7. 资产、视频与启动画面

| 能力 | Atomic | Base | 判断 |
| --- | --- | --- | --- |
| SHP/TMP/VXL/HVA/VPL/PAL/CSF | 有，`engine-assets` 导出并按需求解码 | 有，且另带 `fnt_file.rs`、`pcx_file.rs`、`format_sniff.rs`、`xcc_database.rs` 等工具/格式模块 | Atomic 已用 `hud.rs` 覆盖 PCX/FONT 运行时用途；其余工具模块不是局内表现缺口 |
| WAV/AUD/BAG/IMA ADPCM | 有 | 有 | 对等 |
| Bink 视频与音频 | **无**。`engine-assets/src/lib.rs` 未导出任何 Bink/VQA 模块；`error.rs` 仍残留 `BinkError`/`BinkFrameOutOfRange`/`BinkAudioError` 三个变体，属于未清理的死兼容枚举 | `assets/bink_file.rs`、`bink_decode.rs`、`bink_data.rs`、`bink_bits.rs`、`bink_audio.rs`、`bink_audio_data.rs` 与 `render/bink_movie.rs`；VQA 仅被 `format_sniff` 识别，Base 运行时不解码 VQA（`shell_movies_credits.rs` 注明零售 YR 无 VQA 素材） | **Bink 是本项唯一实质资产解码缺口**；影响原版战役/片头片尾与 VERA 雷达通信/胜负片。Atomic `docs/roadmap.md#m14-2` 将 BIK/VQA 与字幕联动列为 M14 远景评估 |
| 雷达通信与字幕 | 无视频窗口、无 `subtitlemd.txt` 字幕 | `app/commander_feedback.rs` 在雷达窗口播放 Bink；战役/片头片尾与 VERA `[EndGameScreens]` 另有 Bink 通道 | 雷达通信本身是 Base 的 VERA 扩展，不是原版 Skirmish 必需；但 Bink 解码底座对战役与片头有影响，归边界外 / M14 |
| 载入画面 | 无载入界面，直接进入战场 | `render/loading_screen_chrome.rs` 与 `app/loading/` 支持原版国家图/任务图、地图预览、进度条与阵营色标记 | 属于对局启动壳层。按产品边界可由外部启动器承担，但若是本地直接启动体验，玩家会看到黑白过渡而非地图预览；列为边界外/体验取舍 |
| 截图 | 仅 F9 现场包 `screenshot.png` | `ScreenCapture` 写不含光标的 `SCRN%04d.pcx` | P2 玩家工具差异，见 §5 |

* **死代码清理提示**：`engine-assets/src/error.rs` 的 Bink 错误变体若无调用方，按“历史包袱”审查口径应删除或在接入 M14 时统一启用；保留错误文本会误导读者以为已有 Bink 解码。

---

## 8. 对等与易误报清单（复核以免重复排期）

1. **水面/岸线/矿格**：Atomic 已有水色轮转、岸波 `Shore.*`（Atomic 自选增强）、水面与矿格 glint、矿格开局闪烁；不要把“岸波”当 Base 原版必需，也不要把“无水面动画”写进缺口。

2. **运行期弹痕、建筑残影、建筑火点、烟尘、碎片**：已有，见 `docs/manual/06-visuals-audio-ui.md` 与 `docs/reference/skirmish-pack-visual-audit.md`；真正的缺口是**地图预置 `[Smudge]` 缺失**与 512 格容量/多格足迹差异。

3. **建筑/单位动画**：建造逆播、工厂吊臂、维修扳手、断电图标、步兵 42 动作、炮塔后坐/车体摇晃、八向枪火、线尾、盾/状态染色均已有；不要再写“无逆播/无扳手/无 poweroff”。

4. **光束与折射**：Electric/Laser/Radiation/Refraction 四类都存在；Refraction 的屏幕偏移在 `gpu/wave.rs`，不是“没有折射”；缺的是 Base `WaveClass` 的持久波形对象/区域伤害与音爆/磁能武器语义。

5. **光照、阴影、迷雾**：地图 `[Lighting]`、对象附加亮度、点光、地形投影、动态阴影、AlphaImage、逐像素雾、残影均已有；Atomic 与 Base 的光照采样/单位量化不同是设计差异，不是缺功能。

6. **音频基础**：WAV/AUD/BAG 解码、空间声像、可见/探索门控、500ms EVA 间隔、暂停保持音乐位置均已实现；不要写“无空间音频/无混音”。缺的是**效果抢占、FShift/VShift/Delay、EVA 类型多队列、音乐主题随机与曲库**。

7. **视频/字幕**：Base 没有 VQA 运行时解码器，只有 Bink；Atomic 缺的是 Bink 及字幕/视频播放，而不是“缺 VQA 解码”本身。雷达通信片与自定义胜负片属于 VERA 扩展，不是原版 Skirmish 基线。

8. **Base/VERA 画面选配**：`SmoothSidebar`、`HdRadar`、`ColorVisionMode`、`HouseColorStrength`、`health_bars=1/2`、`high_terrain_building_lift`、`translucent_fog`、`MouseWheelZoom` 等均为选配或后续 M11-4 项，不应与普通对局缺口混列。

---

## 9. 建议的后续行动（按收益排序）

1. **地图 `[Smudge]` 导入 + 静态贴花（P1）**：先让 `engine-map` 或地图装配层保留 `[Smudge]`/`[Smudges]` 的类型、坐标、数据字节，再投影成静态贴花层（表现层即可）；同时对官方图审计的 1,885 条弹痕做覆盖验收，并为多格足迹/`data` 偏移预留表示。

2. **炸弹时钟与特殊状态标记（P1）**：把 `TimedCharge` 从静态帧升级为按炸弹剩余时间选帧的挂件，补侧栏倒计时；与 M10-5 的伪装、隐形原生选择器、心控/捕获牵引线、`Primary` 标记、心灵探测虚线统一排期，避免只补单个图标。

3. **音效仲裁与随机变化（P1/P2）**：为 `[Sound:*]` 补 `FShift`/`VShift`/`Delay`（纯 INI），在 `AudioOutput` 满额时按 `Priority` 淘汰最低优先级效果；至少让高优先级 `Critical`/`High` 效果可抢占低优先级占用，而不是丢弃新声音。

4. **EVA 类型与队列（P1）**：把 `EvaType`（Standard / Queue / QueuedInterrupt / Critical）映射到表现层队列，支持按优先级的多队列/挂起，保持 500ms 间隔不变；补可选 EVA 文本行，复用第一册建议的消息底座。

5. **音乐主题与随机（P1）**：以纯 INI 暴露主题/分类（菜单、对局、胜负）与随机/顺序策略，支持 Mod 曲库目录；移除“四首固定循环”的配置局限，同时保留 `[MusicPlaylist]` 作为简单显式列表。

6. **Bink 与载入/字幕（P2，边界/后续）**：在 M14 评估中把 Bink 解码、影片字幕、载入画面接入外部启动壳或本地壳；若产品决定保持“开局直接进战场”，则把载入画面明确记为边界外，而不是随手塞一个简易黑屏。

7. **像素呈现对照（P2，需手测）**：对同一张官方图、同一镜头在 1× / 2× / 4× / 8× 缩放下做 Atomic 与 Base 离屏对照，重点记录高倍直采样的锯齿/跳像素、光照平滑差异、隐形阴影与 `FogOpacity` 默认效果，再决定是否需要 Base 的 `WorldZoomPass` 类选配。

8. **运行时验证清单（尚未执行）**：带 `[Smudge]` 官方图进图与缩放/平移/迷雾；伊文炸弹逐秒选帧；Mirage 与隐形单位对敌/友/己方视角；密集交战时双仓音频优先抢占与 EVA 连播；`FShift`/`Delay` 开启前后重复爆炸音；Base 主题切歌/自定义 `musics/` 与 Atomic 固定 playlist 对比；Bink 影片解码与字幕（M14）。

---

## 10. 后续分册

本册与[第一册](vera20k-ui-mouse-differences.md)已覆盖局内 UI/鼠标交互与战场渲染/音视频。下轮继续只读核对并另起主题文档：

* **第三册（已建立）：[终局呈现、战绩与对局管理](vera20k-hud-gameplay-differences.md)**—— 胜负卡与计分页、战绩账本、终局输入/退出流程、存档/读档/回放与辅助 HUD。

* **第四册（已建立）：[外部适配、边界复核与未闭环清单](vera20k-boundary-and-open-items.md)**—— CnCNet `-SPAWN`、`spawn.ini`、观察席与局内边界复验，以及分册缺口/待验证/边界总表。

* **第五册（已建立）：[文字字体、本地化与战场辅助指示](vera20k-text-and-world-indicators.md)**—— 文字整形/字体回退与多语言目录、径向范围圈、选中建筑状态与产物图标、控制连线/飘字及电条/括号/Pip 复核。

* **第六册（已建立）：[小地图 / 战术雷达专题复核](vera20k-minimap-differences.md)**—— 雷达底图/overlay 动态格、原生几何与 shroud 高度、对象 tracker/可见性、17 类雷达事件与 Space 环、外壳开合与音画、点击/动作白名单/Mini 光标/信标及 HdRadar/干扰器。

* **第七册（已建立）：[鼠标输入与光标专题复核](vera20k-mouse-input-differences.md)**—— OS 硬件光标/帧内软件光标、焦点与锁定、左右键状态机、选择与敌友点按、右键拖屏/边滚/滚轮/中键、UI 捕获与生产格时机、编队线与编队锁定。

## 修订记录

* 2026-12-18：建立第二册；固定 Atomic `23ee3fc0` / Base `2b49b6823`；完成地图 `[Smudge]`、运行时弹痕、伪装/隐形、伊文炸弹、目标线、动画链、持久波、超武环境、光照、迷雾、桥隧、缩放、图形选配、音频仲裁、EVA 队列、音乐、字幕、Bink 与资产解码的只读源码审查，并修正第一册及旧总表的过时项。续建[第三册](vera20k-hud-gameplay-differences.md)、[第四册](vera20k-boundary-and-open-items.md)、[第五册](vera20k-text-and-world-indicators.md)与[第六册](vera20k-minimap-differences.md)。

* 2026-12-18：同步[第七册](vera20k-mouse-input-differences.md)（鼠标输入与光标专题复核）分册入口。