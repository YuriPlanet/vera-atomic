# 遭遇战包参数与行为核对

[文档目录](../README.md) · [YR-Core 用法](../manual/09-presets-and-examples.md#yr-core) · [画面与 HUD 验证](../milestones/m06-skirmish-acceptance.md)

本页保留数值换算、源码出处与回归入口。当前准入查[三阵营名录](skirmish-roster.md)，未闭环的行为查[实战差异总表](skirmish-behavior-audit.md)。单位注册名见[单位与工时](#单位建筑与工时)，阵营操作见[局内表现与验收范围](#局内表现与验收范围)。

本页描述已有包与各次实测输入。M10 收尾的默认目标以[标准化主表和正式扩展](../milestones/m10-skirmish-acceptance.md#sources)为准。[六个优先场景](../milestones/m10-skirmish-acceptance.md#first-six)记录原有差异，对照[首批实测](../milestones/m10-skirmish-acceptance.md#a1-evidence)查看生效结果。

| 要核对的行为 | 参数、来源与验证入口 |
| --- | --- |
| 开局、生产与收入 | [国家与设施](#facilities) · [工时与别名](#单位建筑与工时) · [采集和电力](#resources) · [实验室与机群](#实验室与机群) |
| 运动、装卸和海战 | [运动与命中面](#m10-3-ab) · [武装直升机](#m10-3-c1) · [运输与吊挂](#m10-3-c2) · [舰载机与潜艇](#m10-3-d) |
| 武器和战场状态 | [防御塔与战损](#defenses) · [伪装与识破](#identity) · [武器与弹头](#武器与弹头) · [镭射幽浮 DISK](#disk) · [辐射与核爆](#辐射光束部署与核爆残留) · [战略技能与在场控制](#战略技能与在场控制) |
| 操控与反馈 | [建筑与地表](#建筑地表和节拍核对) · [建筑图像与占格错位](#building-anchor) · [三方播报](#eva) · [战术操作](#tactical) · [侧栏与手测](#局内表现与验收范围) |

原版行为以 `ra2-decomp`、词典和 YR 1.001 原始 INI 为核对依据。下文保留早期 `vera-mod-base` 的相对路径，供追溯当时的实现对照。涉及未提交的核爆时序，按[本地复核记录](../milestones/m10-ability-acceptance.md#nuke-timing)区分工作区和合入基线。

**[M6-5h 原版行为核对与测试](../milestones/m06-skirmish-acceptance.md#m65h)**。空指部有四个在图机位，生产入侵者（ORCA，FALC 模型）或韩国黑鹰（BEAG）。两型造价 1200，生命 150 / 200，轻甲，速度 14，ROT 3，视野 8，载弹 1。两者共用飞行与补给原语。

**M6-8a 规则策略**。`YRBuildStructure` 明确按 `BuildSpeed` 计时并使用队列出口。采集路线显式开 `MixResources` 和共享限容。`YRGroundTravel` 将制动下限设为 `0.3`，只在启用终点减速时生效。这些设置属于 Atomic 的预设选择。多人规模与真人对局验收分开记录。

## 建筑、地表和节拍核对

只读对照 `vera-mod-base` 的 `2b49b6823`、原版词典、`artmd.ini` 和 `rulesmd.ini`。以下路径相对参考仓库。素材从本机安装读取。

| 可观察行为 | 对照路径 | Atomic 实现和验收边界 |
| --- | --- | --- |
| 建造场吊臂与常驻灯光 | `src/sim/production/production_placement.rs` → `src/sim/radio/receive.rs` | 蓝图成功落位后原建造场动作播放一次，连续落位重新起播，常驻灯光独立循环。 |
| 兵营、战车厂出厂 | `src/building.cpp`、`src/unit.cpp`、`src/drive.cpp`、`src/jumpjet.cpp` | 兵营从实际出口偏移衔接 6 帧。三阵营车厂付清后下一帧在厂内生成，通道独立占用。前门与顶棚的选择、任务检查间隔和解除控制条件见[受控出厂](exit-track.md)。 |
| 哨戒炮、油井、苏军精炼厂 | `src/app/presentation/instances/shp.rs` 的建筑绘制点、附属层与炮塔提交 | 炮塔在主体绘制点下移 10 像素，单独处理深度。油井补充抽油机及旗帜。按原图修正精炼厂和苏军车厂深度蒙版位置，主体与附属层在同高度地面上保留可见像素。斜坡、高台遮挡和出厂过渡仍需实机观察。 |
| 矿石、宝石与阵营色 | `src/render/overlay_atlas.rs` → `src/map/theater.rs`、`src/rules/color_scheme.rs` → `src/rules/house_colors.rs` | 按地块素材预设指定资源色板，矿层测试场景深度并在移动实体之前绘制。八组 16 色队色按 HSV 明度和饱和度分级，保留地图照明。测试覆盖色板、队色和单位重叠处的绘制与拾取。 |
| 同号地形变化 | `src/map/theater.rs` → `src/map/tile_variant_selector.rs` | 在地图装配时按连续字母后缀查找同尺寸 TMP，按模板原点和编号稳定选图，雷达与地形同索引。变体与必需图共享预算，优先保留必需图。图案不要求与原版随机序列逐格相同。 |
| 动画与生产计时 | `src/rules/art_data.rs` → `src/sim/game_options.rs`、`src/sim/animation.rs`、`src/app/match_runtime/frame_pacer.rs`、`src/sim/production/factory.rs` | 建筑常驻及工作层按原图 Rate 和 Normalized 换算档位延迟。按 `src/mainloop.cpp` 的本地帧定时与启动器 `Resources/GameOptions.ini` 的 `cmbSkirmishGameSpeedCap` 索引，最快档取消等待，固定档短时落后时在重绘前补逻辑帧。无限制沿用最快的定速动画参数。下表为满电单工厂配置帧数，实际墙钟耗时受客户端负载影响。 |

<a id="building-anchor"></a>

## 建筑图像与占格错位核查（含间谍卫星 GASPYSAT）

### 当前实现与复验

[建筑预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/structures.ini)统一用 `CenterAnchor=yes` 和 `Anchor=0,15`。依据 `ra2-decomp` 的 `src/building.cpp:161–164,872` 与 `src/techno.cpp:6112`，从首格中心向上 15 像素回到北角，再按实际加载的 SHP 画布中心对位。平地和高地使用相同的相对偏移。没有移动实体、修改放置判定或重算通行格。作者配置见[建筑图像与占地](../manual/06-battlefield-visuals.md#building-anchor)。

| 核查点 | 处理和验收依据 |
| --- | --- |
| 主体、建造、受损、进驻和活动层 | [解析器](../../crates/engine-client/src/visuals/config/parse/definition.rs)让未指定锚点的 SHP 层沿用主体的定位方式，各用自己的画布尺寸。显式给定的图标、火点坐标仍独立。间谍卫星 `GASPYSAT` 的 186×102 画布得到 `93,66`，主体、展开、活动与受损层同基准。三面围墙与地图障碍的基准也上移 3 像素。 |
| 不同战区与不同画布 | 机场 `CAAIRP` 温带主体为 `86,101`、旗层为 `94,108`，新城市主体为 `94,108`。超时空传送仪 `GACSPH` 就绪与关闭首帧原点分别为 `73,107`、`184,162`，画布中心差正好是 `111,55`，减去各自锚点后均为 `-32,-5`。伦敦、摩洛哥等民用建筑随实际画布对位。 |
| 文件选择 | 按 `src/objtype.cpp:673–697,745,762–781` 区分原名图与换字母的活动图。[三家船厂](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/shipyards.ini)、`NAPSIS`（含地图版）和 `NAPSYB` 的主体、受损主体及建造层使用 `ImageDiscovery=Literal`。活动图保留战区候选，其他模板的候选顺序不变。 |
| 复合建筑 | `NAMISL` 保留补全底图与井盖，238×202 画布锚点为 `119,116`。`NATBNK` 底座、墙甲、建造层按各自画布取中心，138×126 对应 `69,78`，128×126 对应 `64,78`。 |
| 受损帧 | [苏军战斗碉堡](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini) `NABNKR` 的普通与驻军受损层均为 `When.HealthAtMost=25`，依据 `src/building.cpp:1313–1324`。通用受损预设保持 50%。 |
| 占地 | 标准 `artmd.ini` 的 `[CACITY02]` 明确声明 `Foundation=Custom`、`Foundation.X=5`、`Foundation.Y=4`，并以 `Foundation.0` 至 `Foundation.19` 逐一列出矩形内的 20 格。[原生配置](../../crates/engine-client/scenarios/skirmish-pack/rules/civil.ini)保留 `Rect(5,4)`，符合[正式地图驻军清单](garrison-buildings.csv)。旧程序未识别 Custom 时的 1×1 回退不作为目标。 |

**自动化范围。** [合成 SHP 测试](../../crates/engine-client/src/visuals/tests/shp.rs)检查不同大小的图层最终绘制偏移和显式覆盖。[实战包配置测试](../../crates/engine-client/src/visuals/tests/discovery/roster.rs)核对原名加载与血量阈值。[正版素材回归](../../crates/engine-client/src/visuals/assets/inspection.rs)对温带、雪地、城市、新城市、沙漠和月球分别检查 **223 个主体与 458 个状态层**的有效锚点。主体统计含地图别名，范围大于下方的 219 个注册建筑。这里的 458 层覆盖建造、受损、驻军、旗帜和开合等具名层。[间谍卫星专项](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/selection.rs)在正式地图走蓝图放置、选中和悬停，核对主体首帧左上角相对占地北角为 `(-53,-35)`、2×2 占地中心拾取返回同一实体。另通过建筑挂点、碉堡驻军与核弹井开合的 GPU 回归。未逐张对照全部活动动画与原版截图，未做真人实窗手测。

<details>
<summary>修复前的调查记录与原始偏差表（以下配置、行号、风险和建议均针对修复前的工作树）</summary>

**核对基准与路径约定。** 原版 INI 以[标准化 YR 主表及正式扩展](../milestones/m10-skirmish-acceptance.md#sources)离线解包件 `rulesmd.ini`（`[BuildingTypes]` 共 411 个注册项）与 `artmd.ini` 为准；原版源码只核对 `ra2-decomp`（核对提交 `f5139faf`，下文原版 `src/`、`include/` 均相对该仓库路径）。Atomic 侧基于 HEAD `3979c44d` 上的工作树核对（核对时工作树存在并行任务未提交改动；行号按核对时内容记录，若随后续编辑微移以节名为准），下文 `rules/`、`visuals/`、`yr-core/` 相对 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/)（正文链接均为仓库相对路径）。本节详细结论只在本节维护，[实战差异总表](skirmish-behavior-audit.md)仅保留摘要与链接。

**证据等级与覆盖范围。** 本节把实测与未覆盖范围分开标明：

1. **仿真真实落位实测**：从零售 `rulesmd.ini` `[BuildingTypes]` 411 项中，取包内同时具备 SHP 主体视觉定义与非空 `Footprint` 的 **219 个**建筑（其中 `is_blueprint=true` 52 个、`false` 167 个；三家船厂 `GAYARD`/`NAYARD`/`YAYARD` 在 `land_type=3` 水面地图落位，其余在平地陆地落位），通过 `Sim::try_start_on_map`（[scene.rs](../../crates/engine-sim/src/core/scene.rs#L75) → 初始放置 [frame.rs](../../crates/engine-sim/src/core/frame.rs#L499) 的 `Position::at_cell_center(spawn.cell)`）在 `(20,20)` 走真实初始放置流程放置，确认落位生效后读取真实 `position`、硬阻挡 `movement.occupancy` 与全部占地租约格。注意：直接 `Command::Spawn` 生成的 `blueprint=true` 建筑是未放置幽灵态、不占格且不更新位置，不能用于占格测量；玩家 `PlaceAt` 在裸 `Sim` 探针中未进入施法会话（`placeat_ok` 全 false），故**玩家放置与 `PlaceAt` 只做源码落点公式对照，所有落位动态数字均来自上述 `placed=true` 初始落位实测**。
2. **客户端视觉解析实测**：使用真实 `VisualAssets`（挂载本机零售资产目录，战区 `TEMPERATE`，编译 `skirmish-pack` 明文视觉配置），对每个落位实体调用 `resolve_frame` 与 `resolve_layer`，读取实际解析出的 SHP 路径、默认帧号、画布宽高、帧头 `frame_x/y`、有效锚点 `eff_anchor` 与屏幕左上角坐标；同时用 `ShpFile` 帧尺寸与帧号公式对照原版 `ra2-decomp` 绘制公式计算原版左上角。建筑主体默认姿态取满血 `BSTATE_IDLE` 帧（实测 219 个建筑 Atomic 默认帧与原版 `Shape_Number()` 满血帧号**全部同为 0**）。**临时探针源码跑完后已从源码树删除**（`assets.rs` 已恢复无 diff），未修改任何玩法代码或包内规则，未给默认包添加常驻测试实体。
3. **未覆盖与未验证范围**：
   - 411 个 `[BuildingTypes]` 中剩余 **192 个**未进探针：主要是包内无对应实体/无 SHP 主体视觉或无 `Footprint` 的 `CA*` 民用建筑、路灯装饰或别名项；独立闸门 `GAGATE_*` 未作为带 `Footprint` 的建筑实体进入本批抽样。探针另枚举出的 62 个非 `[BuildingTypes]` 对象（`TREE*`、`SIGN*`、`LT_*` 等树木、标牌、灯柱）在原版走 Overlay/Terrain 地表绘制规则而非 `BuildingClass` 的 `Render_Coord` 公式，**已全部排除在建筑偏差统计之外**（不能拿建筑公式去判树木 `Anchor` 错位）。
   - 仅实测 `TEMPERATE` 战区素材候选，未逐一跑雪地战区变体；平原 `Z=0` 落位，**非零地形高程**（原版 `Coord_Fixup` 取 `Map.Get_Height_GL` 与 Atomic `z` 高程像素换算）下的偏移未在平地探针中触发验证。
   - 结论属于**落位与视觉坐标解析层**核对，**未做 GPU 实机像素截图差分、未跑第 5 档真人手测**。活动层公式假定非 `Flat`/`Tiled` 的普通活动层绘制；原版非零 `YDrawOffset` 与 `Location` 的情况见[坐标公式](#building-formula)末尾说明。

| 子项 | 总体判定与一句话结论 | 明细 |
| --- | --- | --- |
| 主体锚点（同 SHP 212 个） | 182 个精确对齐 `(0,0)`，**30 个存在纯锚点像素偏差**（12 个蓝图 + 18 个非蓝图） | [B1](#building-body-anchor) |
| 间谍卫星 `GASPYSAT` | 部件内部互相贴合、不跳位，但主体与共享锚点层整体相对 `2x2` 占地偏移 `(+8, -29)`（右 8、上 29 px） | [B2](#building-gaspsat) |
| SHP 文件选择（`Letters` 与 `NewTheater`） | 7 个建筑实载主体 SHP 与原版所选文件不同：三家船厂既换文件又偏 `(+32, +13)` 到 `(+96, +47)`；`NAPSIS`/`NAPSYB` 锚点零偏差但文件不同 | [B3](#building-discovery) |
| 复合分层建筑（`NAMISL`/`NATBNK`） | 底座/合成底图属包内有意多层设计，底座跨 SHP 的 `ddiff` 不等于整体视觉错位；`NAMISL` 建造层偏 `(0, +15)`，`NATBNK` 建造层偏 `(+5, 0)` | [B4](#building-composite) |
| 建筑层、层间相对偏移与受损阈值 | 同画布层继承主体锚点而随主体整体偏移；34 个同画布活动层与主体同差，另有 **`CAAIRP` 旗层相对主体多偏 `(+8, +7)`**；148 个可驻军建筑受损层已正确设 `HealthAtMost=25`，**仅 `NABNKR`** 漏写而沿用默认 50% | [B5](#building-layers) |
| 占地 `Footprint` 与 `Foundation` | 219 个中 **218 个占地格集合完全一致**（含 `Footprint.Passable` 可穿行租约格）；唯一例外 `CACITY02`（`Custom` 回退 `1x1` vs 包内 `5x4`） | [B6](#building-footprint) |
| 非异常项（防误修） | `AddOccupy` 只影响遮挡高度、全空帧透明占位、`Footprint.Passable` 通行租约、`GASPST_AD` 16 帧起始、`Layer_Occupied` 进驻显示层帧号均不是错位 | [B7](#building-nonissues) |

<a id="building-formula"></a>

### 原版与 Atomic 的绘制坐标公式

**原版建筑主体坐标链（`ra2-decomp`）**：

1. 位置与参考点：建筑位置格 `cell`（实测对应占地最小角格 `occ_min = (cx, cy)`，`OccupyLists` 的所有偏移从 `(0,0)` 起算，`src/builtype.cpp:91–114`；落格循环 `src/building.cpp:1372`）。`PositionCoord = Class->Coord_Fixup(Coord(cell))`（`src/building.cpp:1433`），其中 `Coord(Cell)` 返回格中心 leptons `(cx*256 + 128, cy*256 + 128, z)`（`include/coord.h:85–86`），`Coord_Fixup` 仅把 `Z` 设为地面高度 `Map.Get_Height_GL`（`src/builtype.cpp:1432–1437`）。
2. `Render_Coord = PositionCoord - Coord(CELL_LEPTON/2, CELL_LEPTON/2, 0)`（`src/building.cpp:161–164`），即 `Render_Coord = (cx*256, cy*256, Z)`——是**占地最小角格的格北角，不是格中心**。`Draw_It` 以 `TacticalMap->Coord_To_Pixel(Render_Coord(), point)` 求屏幕基准点 `drawpoint`（`src/building.cpp:693`）。平地 `Z=0` 时 `Coord_To_Pixel_Absolute`（`src/tactical.cpp:224–231`）的等距投影给出：

   `P_point = ((cx - cy) * 30, (cx + cy) * 15)`（相机屏幕平移常数两边相消）。

   `Height`、`ZShapePointMove` 只进深度参数 `zadjust`/`zdrawpoint`（`src/building.cpp:860–874`、`src/techno.cpp:6112`），不改变主体屏幕 XY。
3. `SHAPE_CENTER` 居中：`Techno_Draw_Object` 在普通可视态强制给 `Draw_Shape` 加上 `SHAPE_CENTER|SHAPE_WIN_REL`（`src/techno.cpp:6112`），`Draw_Shape` 执行 `x -= width / 2; y -= height / 2; x += rect.X; y += rect.Y`（`src/draw.cpp:63–73`，`rect.X/Y` 即 SHP 帧头 `frame_x/y`，`width/height` 为整张 SHP 画布宽高，C++ 整数除法向下取整）。因此平地主体第 `f` 帧左上角：

   `TL_orig(f) = P_point + (frame_x(f) - floor(W/2), frame_y(f) - floor(H/2))`

   建造施工时主体切到 `Get_Buildup_Data()`（`*MK` 建造 SHP，`src/building.cpp:6546`），仍走同一个 `Draw_It`（`src/building.cpp:872`）与同一 `SHAPE_CENTER` 公式，按建造 SHP 自己的 `W/2, H/2` 居中。普通 SHP 帧头 `frame_x/y` 已在各文件中体现美术摆位，所以**同一张 SHP、同一帧号**下只要画布和 `frame_x/y` 相同，原版位置与锚点写法就只取决于这个公式。
4. 原版 `Shape_Number()`（`src/building.cpp:1313–1340`）按 `else if` 互斥分支：
   - `CanBeOccupied`（`:1313–1323`）：未进驻为 0，有进驻者 `+2`；仅当 `HealthRatio <= ConditionRed`（25%）或（`Level > 0` 且 `HealthRatio <= ConditionYellow`（50%））时 `shapenum++`（另有 `Class->Level == -1` 且合并帧为 3 时压回 1 的分支 `:1321–1323`，本次探针只测未进驻态，未触发该合并分支）。
   - `IsGate`（`:1324–1328`）：黄血返回 `GateStages + 1`，否则 `0`。
   - 其余普通建筑（`:1329–1332`）：`HealthRatio <= ConditionYellow`（50%）且 `BState == BSTATE_IDLE` 时 `shapenum++`（即 0 变 1）。
5. 原版 `ActiveAnim`：参考坐标为 `Render_Coord` 加 `Location` 经 `Pixel_To_Coord_Absolute` 换算的世界偏移（`src/building.cpp:6647`），默认帧 `shapenum = Type->Start + Fetch_Stage()`（`src/anim.cpp:451`）。非 `Tiled` 非 `Flat` 的活动层在屏幕坐标加 `YDrawOffset` 后走 `SHAPE_CENTER` 居中（`src/anim.cpp:536`）。零售 `artmd.ini` 全表实测 **`Location` 非零条目为 0 个**，`YDrawOffset` 非零仅 5 个非建筑活动层特效（`FSGRND`、`H2O_EXP1/2/3`、`BIGBLUE`），故**本次受测建筑活动层在原版中的参考点与 `Render_Coord` 相同，`YDrawOffset` 均为 0**；若日后配置带非零 `Location`/`YDrawOffset` 的活动层，需另按该公式叠加屏幕偏移（`Location` 像素偏移换算到屏幕约有 `dx'=(lx-ly)*30/256, dy'=(lx+ly)*15/256` 的各向异性比例，`src/tactical.cpp:224–248`）。

**Atomic 侧坐标与锚点链**：

1. 实例位置：初始落位后 `position` 为占地最小角格中心 `(cx + 0.5, cy + 0.5)`（[frame.rs](../../crates/engine-sim/src/core/frame.rs#L499) `Position::at_cell_center`；`PlaceAt` 与预检落点源码同样用格中心加偏移并乘精度位，见 [commit.rs](../../crates/engine-sim/src/world/topology/commit.rs#L156) 的占格租约提交链）。投影函数 `project(x, y, z)`（[lib.rs](../../crates/engine-client/src/lib.rs#L54-L60)）给出 `P_pos = ((x - y)*30, (x + y)*15 - z_px)`。把 `x = cx + 0.5, y = cy + 0.5` 代入得平地 **`P_pos = P_point + (0, +15)`**（探针在全部 219 个建筑上实测 `pos_minus_ppoint` 均为 `0.00, 15.00`，无一例外）。
2. 锚点与帧偏移：`shp_anchor`（[assets.rs](../../crates/engine-client/src/visuals/assets.rs#L360-L368)）在 `CenterAnchor=yes` 时返回 `eff_anchor = (Anchor_x + floor(W/2), Anchor_y + floor(H/2))`，否则返回 `eff_anchor = Anchor`；`resolve/render.rs` 计算 `offset_x = frame_x - eff_anchor_x`、`offset_y = frame_y - eff_anchor_y`（[render.rs](../../crates/engine-client/src/visuals/assets/resolve/render.rs#L40-L41)）。GPU 精灵绘制左上角为 `project(position) + (offset_x, offset_y)`（[sprite.rs](../../crates/engine-client/src/gpu/sprite.rs#L500-L504)）。
3. 层锚点继承：层未写 `Anchor` 时继承主体 `Visual` 的 `Anchor`（[definition.rs](../../crates/engine-client/src/visuals/config/parse/definition.rs#L182)）。主体与各层默认都从同一实体世界位置投影，层再经 `layer_anchor`（无后坐力等位移时不改变 XY）交给实例绘制（[scene_update.rs](../../crates/engine-client/src/window/visuals/scene_update.rs#L455)）。故**同画布、同 `eff_anchor` 的层与主体拥有完全相同的偏差，层间不会相对跳位**。
4. **左上角偏差合并公式（平地 `Z=0`、同一 SHP 同一帧号）**：

   `diff = TL_atomic - TL_orig = (floor(W/2) - eff_anchor_x, floor(H/2) - eff_anchor_y + 15)`

   - 正负号约定：`dx > 0` 表示 Atomic 图像比原版**向右**偏，`dx < 0` 向**左**；`dy > 0` 向**下**偏，`dy < 0` 向**上**。
   - **为什么对齐值多一个 `+15`**：Atomic 基准点是占地格中心，比原版占格北角在屏幕上低 15 px（`P_pos` 比 `P_point` 下 15）。要让图像左上角与原版重合，必须把锚点在图像内部也往下移 15 px，才能把图像整体抬回 15 px。因此 **`CenterAnchor=no` 时精确对齐条件为 `Anchor = (floor(W/2), floor(H/2) + 15)`**；若用 `CenterAnchor=yes`，则填 `Anchor = (0, 15)`。
   - **纯画布中心写法（`Anchor = W/2, H/2`，或未加 `+15` 的近似中心）会得 `diff = (0, +15)`，即图像整体比原版向下偏 15 px**；反之 `CenterAnchor=yes, Anchor=0,0` 的 `eff_anchor` 也是 `(W/2, H/2)`，同样偏 `(0, +15)`。
   - `Anchor` 是 **Atomic 自有视觉配置键**，原版 `artmd.ini` 中没有 `Anchor` 键（原版直接用 `SHAPE_CENTER` 居中）。因此按固定经验数字手填 `Anchor`（如 `85,95`、`110,110`、`120,120`）是本次大量偏差的直接来源。
   - 该公式不含后坐力 `recoil` 等动态位移；本节探针均在无后坐力的静止默认姿态下读取，且所有 `same_shp=true` 且 `f_atomic == of_orig_norm` 的主体实测 `diff` 与公式结果完全一致。

<a id="building-body-anchor"></a>

### 主体锚点偏差清单（同 SHP、默认第 0 帧）

219 个受测建筑中 **212 个 `same_shp=true`**（Atomic 实载主体 SHP 与原版所选 SHP 文件相同，`W×H` 画布相同，默认绘制帧 `fa` 与原版满血帧号 `fo` 均为 0）：

- `is_blueprint=true`：46 个同 SHP 中 **34 个精确对齐 `(0,0)`，12 个有纯锚点偏差**（另 6 个蓝图 `same_shp=false` 见后文）。
- `is_blueprint=false`：166 个同 SHP 中 **148 个精确对齐 `(0,0)`，18 个有纯锚点偏差**（另 1 个 `NAPSYB` `same_shp=false` 见后文）。

下表 `diff` 同时等于探针实测 `default_drawn_diff` 与上节纯锚点公式值。`对齐所需 Anchor` 列在 `CenterAnchor=no`（本组全部为 `false`）下等于所需 `eff_anchor`，可直接替换 `Anchor`（注意同步检查显式写了 `Anchor` 的层）。

**B1-a. 蓝图建筑（`is_blueprint=true`）12 个有锚点偏差主体**（`GASPYSAT` 置顶）：

| 建筑模板 | 占地 `Footprint` | SHP 画布 `W×H` | 当前 `Anchor` | 像素偏差 `diff(dx, dy)` | 对齐所需 `Anchor` | 成因归类与配置位置 |
| --- | --- | --- | --- | --- | --- | --- |
| `GASPYSAT`（间谍卫星） | `2x2` | `186×102` | `85,95` | **`(+8, -29)`** | `93,66` | 手填常数与真实画布不匹配，见 [GASPYSAT 专例](#building-gaspsat)；[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L231) |
| `GAOREP`（矿石精炼厂） | `3x3` | `150×168` | `110,110` | **`(-35, -11)`** | `75,99` | 手填固定 `110,110`；[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L185) |
| `NAINDP`（工业设施） | `3x3` | `278×220` | `110,110` | **`(+29, +15)`** | `139,125` | 手填固定 `110,110`；[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L276) |
| `NAIRON`（铁幕装置） | `3x3` | `164×162` | `81,80` | `(+1, +16)` | `82,96` | 小残差 + 漏加 `+15`；[superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini#L8) |
| `GACSPH`（超时空传送仪） | `4x3` | `210×194` | `105,97` | `(0, +15)` | `105,112` | 漏加 `+15` 的 `H/2` 中心写法；[superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini#L139) |
| `GAWEAT`（天气控制器） | `3x3` | `154×154` | `77,77` | `(0, +15)` | `77,92` | 漏加 `+15` 的 `H/2` 中心写法；[superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini#L525) |
| `YAGNTC`（基因突变器） | `3x3` | `270×244` | `135,122` | `(0, +15)` | `135,137` | 漏加 `+15` 的 `H/2` 中心写法；[superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini#L265) |
| `YAPPET`（心灵控制器） | `3x3` | `282×204` | `141,102` | `(0, +15)` | `141,117` | 漏加 `+15` 的 `H/2` 中心写法；[superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini#L389) |
| `YAPSYT` | `1x1` | `242×254` | `121,127` | `(0, +15)` | `121,142` | 漏加 `+15`（`artmd` 明确写 `Foundation=1x1`，占格与视觉一致，仅位置偏）；[yuri-defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/yuri-defenses.ini#L212) |
| `GAFWLL`（防火墙） | `1x1` | `102×74` | `51,49` | `(0, +3)` | `51,52` | 3 px 小残差；[yuri-defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/yuri-defenses.ini#L59) |
| `GAWALL` | `1x1` | `78×70` | `39,47` | `(0, +3)` | `39,50` | 3 px 小残差；[defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/defenses.ini#L4) |
| `NAWALL` | `1x1` | `80×64` | `40,44` | `(0, +3)` | `40,47` | 3 px 小残差（温落实载 `ntwall.shp` 与原版一致）；[defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/defenses.ini#L39) |

蓝图建筑 12 个主体偏差按成因分为互不重叠的三类（5 + 3 + 4 = 12）：

- **纯画布中心 `H/2` 漏加 `+15`**（5 个：`GACSPH`、`GAWEAT`、`YAGNTC`、`YAPPET`、`YAPSYT`）：作者直接按 `W/2, H/2` 填锚点，没有补 Atomic 格中心比原版格北角低 15 px 的差值。
- **手填固定常数与真实画布明显失配**（3 个：`GASPYSAT` 的 `85,95`、`GAOREP` 与 `NAINDP` 的 `110,110`）：`GASPYSAT` 填 `85,95` 相当于按约 `170×190` 的想象画布估中心，而实际 `ggspst.shp` 画布是 `186×102`；`GAOREP`/`NAINDP` 更是共用了与本画布不对应的 `110,110`。
- **小残差叠加**（4 个：`NAIRON` 的 `81,80` 得 `(+1,+16)`，`GAFWLL`/`GAWALL`/`NAWALL` 各得 `(0,+3)`）：偏离仅 1–16 px（`NAIRON` 含横向 1 px 残差，纵向为 `16`），多属手绘近似中心后未按真实画布与 `+15` 规则精算的结果。

**B1-b. 非蓝图建筑（`is_blueprint=false`，含地图预置与平民建筑）18 个有锚点偏差主体汇总**（其余 148 个同 SHP 主体均 `(0,0)`）：

| 建筑模板 | 占地 | 画布 `W×H` | 当前 `Anchor` | 像素偏差 `diff` | 对齐所需 `eff_anchor`（`CenterAnchor=no` 时即 `Anchor`） | 配置位置 |
| --- | --- | --- | --- | --- | --- | --- |
| `CAHOSP`、`CATHOSP`（平民医院） | `6x4` | `448×298` | `85,85` | **`(+139, +79)`** | `224,164` | [services.ini:34](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/services.ini#L31)、[:41](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/services.ini#L37)（共用通用 `85,85` 造成最大偏移） |
| `CAMORR02` | `3x3` | `328×216` | `211,166` | `(-47, -43)` | `164,123` | [civil.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L1280) |
| `CALOND06` | `4x4` | `416×278` | `241,165` | `(-33, -11)` | `208,154` | [civil.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L1050) |
| `CAMORR03` | `3x3` | `334×214` | `153,109` | `(+14, +13)` | `167,122` | [civil.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L1303) |
| `CAMACH` | `3x3` | `162×176` | `85,85` | `(-4, +18)` | `81,103` | [services.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/services.ini#L76) |
| `CAPOWR` | `2x2` | `190×120` | `85,85` | `(+10, -10)` | `95,75` | [services.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/services.ini#L107) |
| `CAAIRP`（空指部） | `3x3` | `172×172` | `85,85` | `(+1, +16)` | `86,101` | [radar.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/radar.ini#L141)；另有旗层额外偏差见 [B5](#building-layers) |
| `CASLAB` | `3x3` | `202×168` | `101,84` | `(0, +15)` | `101,99` | [services.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/services.ini#L92) |
| `CALOND05` | `1x1` | `348×388` | `181,202` | `(-7, +7)` | `174,209` | [civil.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L1027) |
| `CAMORR01` | `3x3` | `352×220` | `182,129` | `(-6, -4)` | `176,125` | [civil.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L1257) |
| `CALA05` | `4x4` | `200×218` | `93,121` | `(+7, +3)` | `100,124` | [civil.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L774) |
| `CAEGYP02` | `4x4` | `260×252` | `130,139` | `(0, +2)` | `130,141` | [civil.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L372) |
| `CAFNCB`、`CAFNCP`、`CAFNCW`、`CAKRMW`、`GASAND`（5 个栅栏/沙袋类） | `1x1` | 分别 `68×66`、`130×100`、`68×66`、`98×60`、`68×66` | `0,12`（`CenterAnchor=yes`） | 均 `(0, +3)` | `eff_anchor` 需分别为 `(34,48)`、`(65,65)`、`(34,48)`、`(49,45)`、`(34,48)`；若沿用 `CenterAnchor=yes` 则 `Anchor` 改 `0,15` | 继承 `YRMapBarrierStyle` 的 `Anchor=0,12` + `CenterAnchor=yes`（[effects.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/effects.ini#L102)）；`eff_anchor_y = H/2 + 12` 比所需 `H/2 + 15` 少 3 px |

注：`CAAIRP`（空指部）在包内规则模板字段中 `is_blueprint=false`（探针按该字段分组），同时它也是本节唯一带已证实层间相对偏移的建筑（见 [B5](#building-layers)）。

<a id="building-gaspsat"></a>

### 间谍卫星 GASPYSAT 专例

- **配置来源**：规则模板 `[Entity:GASPYSAT]` 写 `Footprint=Rect(2,2)`（[buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L517)），与零售 `artmd.ini` `[GASPST]` 的 `Foundation=2x2` 一致（`rulesmd` `[GASPYSAT]` 无额外改写；`Foundation` 从 `2x2` 的 4 个格子 `(0,0);(1,0);(0,1);(1,1)` 生成）。探针实测 4 个占格全部进入租约且无 `Footprint.Passable`，`occ_count=4`，落位后实体 `position = (occ_min_x + 0.5, occ_min_y + 0.5)`。
- **SHP 文件选择正确**：`[Visual:GASPYSAT]` 写 `Image=gaspst.shp`（[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L231)），经 `YRBuildingStyle` 的 `Letters` 候选改第 2 字母为 `t`/`g` 后解析为 **`ggspst.shp`**；原版 `[GASPST]` 在 `artmd` 中**没有 `NewTheater` 键**，按 `objtype.cpp` 原名 `gaspst.shp` 找不到时由 `FUN_005F9710` 把第 2 字母改为 `'G'` 回退到 **`ggspst.shp`**（`src/objtype.cpp:693–698, 778–781`）。两者选中同一文件（画布 `186×102`）。同理建造图经 `Letters` 落到 `gtspstmk.shp`，也与原版回退一致。
- **偏移原因与数值**：主体写死 `Anchor=85,95`（[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L231)），而 `186×102` 画布所需的 `eff_anchor` 为 `(93, 66)`（`186/2 = 93`、`102/2 + 15 = 51 + 15 = 66`）。代入公式：`diff = (93 - 85, 51 - 95 + 15) = (+8, -29)`——**主体图像相对原版位置向右偏 8 px、向上偏 29 px**，也就相对自己的 `2×2` 地基偏出了右上方。
- **各层实测表现（内部贴合，整组一起偏）**：

| `GASPYSAT` 部件 | Atomic 实载 SHP 与探针帧号 | 原版对应 | 画布 | 与原版对应位置的 `diff` | 是否层间相对错位 |
| --- | --- | --- | --- | --- | --- |
| 主体（满血） | `ggspst.shp` frame 0 | `ggspst.shp` frame 0 | `186×102` | `(+8, -29)` | 否（基准本身整体偏） |
| `Layer_Activity` | `ggspst_a.shp` frame 0（未写 `Anchor`，继承 `85,95`） | 原版 `ActiveAnim` 起始帧 | `186×102` | `(+8, -29)` | 否，随主体一起偏 |
| `Layer_ActivityDamaged` | `ggspst_a.shp` frame 16（`Idle.Start=16`，继承 `85,95`） | 原版 `ActiveAnimDamaged`（`artmd` 中 `Image=GASPST_A`、`Start=16`） | `186×102` | `(+8, -29)` | 否；`Start=16` 是忠实原版，不是错 |
| `Layer_DamagedBody` | `gaspst.shp`（受损态实测解析 frame 1） | `ggspst.shp` frame 1（`ConditionYellow=50%`） | `186×102` | `(+8, -29)` | 否，随主体一起偏 |
| `Layer_BuildUp` | `gtspstmk.shp` frame 0（显式写 `Anchor=85,95`） | 原版 `gtspstmk.shp` frame 0 | `186×102` | `(+8, -29)` | 否，与主体同差 |

  结论：**`GASPYSAT` 玩家看到的是“整栋间谍卫星连同活动层、受损层、建造层一起偏移”，而不是零件互相散架**。内部层间无相对错位；损坏活动层从第 16 帧开始播与原版一致；文件选择也与原版一致。唯一根因是画布 `186×102` 上填了不匹配的 `Anchor=85,95`。
- **修复提示**：若按原版精确对齐，把主体 `Anchor` 改为 `93,66`（[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L231)），同时把 **`Layer_BuildUp` 第 267 行显式写的 `Anchor=85,95`**（[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L259)）同步改为 `93,66`；其余未写 `Anchor` 的层会自动继承新主体锚点并保持层间贴合（前提是改动后也用像素截图复核阴影与深度，不在本次坐标探针范围内）。

<a id="building-discovery"></a>

### SHP 文件选择差异（Letters 候选顺序与原版 NewTheater）

**原版文件名解析规则**（`src/objtype.cpp:673–697, 745, 762–781`）：

- 仅当 `artmd` 节内 `NewTheater=yes`（`IsNewTheater`，`src/objtype.cpp:745`）时，才调用 `FUN_005F96B0` 改写第 2 字母：且仅当首字母为 `g/n/c/y` 且第 2 字母为 `a/t` 时，才把第 2 字母替换成当前战区 `Letter`（温带 `t`）（`src/objtype.cpp:769–772`）。`IsTheater=yes` 走战区 `Suffix` 后缀分支，不在建筑本节样本内。
- 改写后若 `LoadFile` 失败，调 `FUN_005F9710` 把第 2 字母置 `'G'` 再加载一次（`src/objtype.cpp:778–781`）。
- **若建筑没开 `NewTheater`，原版首选就是 `Image`（或 `GraphicName`）原名**（找不到才回退把第 2 字母改 `'G'`）。

**Atomic 的 `ImageDiscovery=Letters` 候选规则**（[discovery.rs](../../crates/engine-client/src/visuals/config/discovery.rs#L361)）：

- `YRBuildingStyle` 预设开启 `ImageDiscovery=Letters`（[yr-core/visuals/structures.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/structures.ini#L4) 第 8 行）。
- `AssetProfile::candidates` 生成的候选顺序固定为：① `make(self.second)`（温带把文件名第 2 个字符**无条件**换成 `'t'`，**不检查首字母是否为 `g/n/c/y`、不读 `NewTheater` 开关**）→ ② `make(self.fallback_second)`（第 2 字符换成 `'g'`）→ ③ **作者填写的原始 `name` 排在最后**（仅在前面候选因大小写重复被去重时才省略重复项）。
- 结果：**只要改写后的第 ① 或 ② 号候选文件在资产包里存在，作者明确写的 `Image=` 原名就永远不会被选中**。这会在部分建筑上碰巧与原版一致（如 `GASPYSAT` 的 `gaspst.shp` → `ggspst.shp`），但在明确写了 `gayard.shp` 等文件名的建筑上会截胡成不同文件。

**7 个主体 `same_shp=false` 的建筑分两类**：

**B3-a. 因 `Letters` 候选或硬写 `ng` 文件名导致实载文件与原版不同（5 个，其中 3 家船厂同时叠加 `Anchor` 错位）**：

| 模板（蓝图标记） | 包内 `Image=` 写法 | Atomic 实载主体 SHP | 原版解析到的主体 SHP | 画布 `W×H` | `Anchor`（纯锚点 `adiff`） | 默认帧左上角实测偏移 `ddiff` | 说明 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `GAYARD`（盟军船厂，`bp=true`） | `Image=gayard.shp`（[shipyards.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/shipyards.ini#L8)），`Anchor=120,120` | `ggyard.shp` | `gayard.shp`（`artmd` 无 `NewTheater`） | `432×304` | `120,120`（`(96, 47)`） | **`(+96, +47)`** | `gtyard.shp` 类温带候选不存在后落到第 ② 候选 `ggyard.shp`；`Anchor=120,120` 本身就是 `(96,47)` 偏差的全部来源。建造层作者写 `ggyardmk.shp` 实载 `gtyardmk.shp`（原版 `gayardmk.shp`），建造层 `ddiff` 同为 `(+96, +47)` |
| `NAYARD`（苏军船厂，`bp=true`） | `Image=nayard.shp`（[shipyards.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/shipyards.ini#L147)），`Anchor=120,120` | `ngyard.shp` | `nayard.shp`（无 `NewTheater`） | `400×246` | `120,120`（`(80, 18)`） | **`(+80, +18)`** | 第 ② 候选把 `nayard` 改成 `ngyard`；建造层加载 `ntyardmk.shp`（原版 `nayardmk.shp`），建造层 `ddiff` 同为 `(+80, +18)` |
| `YAYARD`（尤里船厂，`bp=true`） | `Image=yayard.shp`（[shipyards.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/shipyards.ini#L301)），`Anchor=120,120` | `ygyard.shp` | `yayard.shp`（无 `NewTheater`） | `304×236` | `120,120`（`(32, 13)`） | **`(+32, +13)`** | 第 ② 候选 `ygyard`；建造层加载 `ygyardmk.shp`（原版 `yayardmk.shp`），建造层 `ddiff` 同为 `(+32, +13)` |
| `NAPSIS`（心灵探测器，`bp=true`） | 直接写死 `Image=ngpsis.shp`（[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L81)） | `ngpsis.shp` | `napsis.shp`（无 `NewTheater`） | `262×210` | `131,120`（`(0, 0)`） | `(0, 0)` | **`Anchor=131,120` 恰好等于 `(W/2, H/2+15)`，位置零偏差**；差异纯粹是主图用了 `ng` 变体而非原版 `napsis.shp`（建造层实载 `ntpsismk.shp` vs 原版 `napsismk.shp`，`ddiff=(0,0)`） |
| `NAPSYB`（`bp=false`） | 写 `ngpsyb.shp`（[technology.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/technology.ini#L135)） | `ngpsyb.shp` | `napsyb.shp` | `306×232` | `153,131`（`(0, 0)`） | `(0, 0)` | 同样锚点已精确对齐 `(0,0)`，只有文件变体不同（建造层实载 `ntpsybmk.shp` vs 原版 `napsybmk.shp`，`ddiff=(0,0)`） |

- **重要结论：船厂位置偏移和换文件是两件事，改一处不会顺带修好另一处。** 三家船厂主体的 `Anchor=120,120` 按各自画布公式算出的纯锚点偏差 `(96,47)`、`(80,18)`、`(32,13)` 与实际 `ddiff` 完全相等（说明这几个第 0 帧文件间 `frame_x/y` 差为 0），建造层的 `adiff` 与 `ddiff` 也全部相等（建造文件对之间 `frame_x/y` 也一致）。所以即使把 `Image` 或 `Letters` 改成原版 `gayard/nayard/yayard.shp`，只要 `Anchor=120,120` 不改，船厂依然会偏 `(+96, +47)`、`(+80, +18)`、`(+32, +13)`（对应精确对齐 `Anchor` 分别为 `216,167`、`200,138`、`152,133`）；反过来只改 `Anchor` 不改 `Letters`/文件名，位置能回到与原版同一画布基准重合，但显示的仍是 `ggyard`/`ngyard`/`ygyard` 这套变体美术。另外船厂活动层中画布与主体相同的匹配层也全部随主体继承 `(120,120)`，故 `GAYARD` 有 4 个活动层同差 `(+96,+47)`、`NAYARD` 有 5 个同差 `(+80,+18)`、`YAYARD` 有 6 个同差 `(+32,+13)`。
- 三家船厂的大量 `Layer_Service*`/`Layer_Idle` 层共享同一套画布与 `Anchor`，修锚点时建议成组统一核对，不要只改主体而漏掉显式写了 `Anchor` 的层。

**B3-b. 包内复合分层设计导致主体 SHP 与原版单体基准 SHP 不同（2 个）**：`NAMISL`（`ngmisl_e.shp` vs `ngmisl.shp`）与 `NATBNK`（`ngtbnkbb.shp` vs `ngtbnk.shp`）属于下一节的专用分层设计，不用 `Letters` 候选截胡解释。

<a id="building-composite"></a>

### 复合分层建筑（NAMISL 与 NATBNK）

这两个建筑是包内**有意拆成多层合成**的实现，不能拿主体单层 SHP 的 `ddiff` 直接当作“整栋建筑偏了多少像素”去改 `Anchor`：

- **`NAMISL`（核导弹发射井，`bp=true`）**：包内在 [superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini#L630) 第 655–656 行有明确中文注释：关闭图提供完整主体和深度基准，开合图在部分帧留出塔身区域，用底图在相同锚点补全。主体用关闭图 `ngmisl_e.shp`（原版基准主体为 `ngmisl.shp`，两文件第 0 帧 `frame_x/y` 不同），整组共享 `Anchor=119,101`——这个值正好等于 `238×202` 画布的 `W/2, H/2`，**没加 `+15`**。
  - 实测把原子主体第 0 帧左上角直接对比原版 `ngmisl.shp` 第 0 帧得 `ddiff=(+45, +67)`（由 `H/2` 未加 `+15` 的 `(0,+15)` 加上 `ngmisl_e` 与 `ngmisl` 两帧 `frame_x/y` 差 `(+45,+52)` 合成）。因为各补全底图/开合层（`Layer_Backplate` 等）共享同一锚点，**层间是按设计互相补全的，不能单改某一层的 `Anchor`**。
  - 同文件建造层 `Layer_BuildUp`（`ntmislmk.shp` 与原版同名同 SHP）实测纯锚点偏差为 **`(0, +15)`**（对齐所需 `Anchor` 为 `119,116`），同样来自 `(W/2, H/2)` 写法漏加 `+15`。若希望 `NAMISL` 整体按原版参考点平移对齐，应由作者选定一组统一的屏幕平移补偿后同步应用到整组共享锚点层，并配合像素截图验收开合各态。
- **`NATBNK`（坦克碉堡，`bp=true`）**：包内从 [yuri-defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/yuri-defenses.ini#L84) 起把主体写为底座 `ngtbnkbb.shp`（`138×126`），再叠 `ngtbnk_a`/`ngtbnk_b` 等墙甲层合成碉堡；原版主体基准为单体 `ngtbnk.shp`（同 `138×126`）。底座第 0 帧与整图第 0 帧 `frame_x/y` 不同，故直接对比底座 `TL` 与原版整图 `TL` 得到 `ddiff=(+11, +60)`，这只是**底座单层与整图的帧头差**，不是碉堡组合体相对地面的偏移量。
  - 底座自身 `Anchor=69,78` 恰好等于 `(69, 63+15)`，满足纯锚点公式 `adiff=(0,0)`；说明底座相对于自身文件锚点已经按对齐公式设置。
  - **真正独立的小偏差在建造层**：`Layer_BuildUp`（`ngtbnkmk.shp` 与原版建造 SHP 同名同文件）写了 `Anchor=64,78`，相对自身画布纯锚点偏差为 **`(+5, 0)`**（向右偏 5 px，`ddiff` 同为 `(+5, 0)`，对齐所需 `Anchor` 为 `69,78`）。这条属于明确的建造动画锚点偏差。

<a id="building-layers"></a>

### 建筑层、层间相对偏移、受损换帧阈值与全空帧占位

**总体分层统计口径**：219 个 `[BuildingTypes]` 在探针的各 `When` 采样窗口中，每个独立 `(template, layer_name)` 层在其条件首次命中的窗口采样一次，共 **1717 条层记录**（1717 个不同 `(template, layer_name)`）。其中 **1115 条为 `unmatched`**（Atomic 自有补充层，如火点 `LayerSet_Fires_*`、电力/维修图标、额外底图等，在探针中未绑定到单一原版 `ActiveAnim`/`Shape_Number`/`Buildup` 条目，**不对它们套用原版单层公式判对错**）；其余 **602 条为非 `unmatched` 层**，按角色/类型分为：建造层 `Buildup` 53 条、活动层（`ActiveAnim*`/`IdleAnim`/`SpecialAnim`/`ProductionAnim`）168 条、主体替换角色（`DamagedBodyShapeNum`）381 条——这 381 条中按层名区分包含 **`Layer_DamagedBody` 210 条**、`Layer_Occupied` 进驻显示层 **149 条**，以及其余 22 条开合门/屋顶/出口/熔炉等替换主体层（`Layer_Close`、`Layer_Open`、`Layer_Ready`、`Layer_Erupt`、`Layer_Exit`、`Layer_Roof` 及对应 Damaged 变体、`Layer_OccupiedDamage` 等）。另外，主体替换层在本节只把 `Layer_DamagedBody` 与原版 `Shape_Number` 受损帧公式做同帧锚点比较；其它替换主体层（如带 `When.Condition=Garrison_OccupiedStructure` 的 `Layer_Occupied`）不在未进驻采样态下判帧号对错（见 [B7](#building-nonissues)）。

**1. 层间相对偏移（重点）**

- **同画布层默认随主体整体偏移，不互相散架**：层未写 `Anchor` 时继承主体 `Anchor`（[definition.rs](../../crates/engine-client/src/visuals/config/parse/definition.rs#L182)）。当层与主体 SHP 画布尺寸相同时，`floor(W/2)` 与 `floor(H/2)` 也相同，所以层与主体得到同一个 `diff`。这就是 `GASPYSAT`、超武五件套、`GAOREP`、`NAINDP` 等建筑**活动层、受损层和主体一样偏同样数值、但层与层之间不错位**的原因。
- **活动层精确比对样本**：在 168 条活动层记录中，有 **158 条 `same_shp=true`**（两边实载同一 SHP）；其余 10 条 `same_shp=false` 不混入纯锚点比对。在这 158 条中，有 60 条在各自采样窗口解析出的 Atomic 帧号与原版参考帧号不同（`fa != f_orig_default`，涉及活动动画起始帧/阶段推进或受损窗口判定差异），**帧号不同会同时改变帧头 `frame_x/y`，不能用来判锚点**。故只保留 `same_shp=true` 且 `fa == f_orig_default` 的 **98 个**样本（每个都是不同的 `(建筑, 层)`，无重复计数）：其中 **63 个精确对齐 `(0,0)`，35 个有非零纯锚点偏差**。35 个非零里 **34 个层画布与主体画布相同**（与主体同差），**只有 1 个层画布与主体不同**：
  - **`CAAIRP` 的 `Layer_Flag`（唯一的已证实“层间相对错位”案例）**：主体画布 `172×172`、`Anchor=85,85`，主体 `diff` 为 `(+1, +16)`；`Layer_Flag`（`ctairp_f.shp`，[radar.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/radar.ini#L169)）未写 `Anchor` 因而继承了 `85,85`，但自身画布是 **`188×186`**。代入自身画布公式：`diff_旗层 = (94 - 85, 93 - 85 + 15) = (+9, +23)`（探针实测 `ddiff` 同为 `(+9, +23)`）。因此旗层不仅跟着主体偏 `(+1, +16)`，**相对主体还额外偏了 `(+8, +7)` px**。
  - **修 `CAAIRP` 时的连带坑**：若只把主体 `Anchor` 从 `85,85` 改成对齐值 `86,101`，旗层若继续继承 `86,101`，它相对原版的偏差会变成 `(94 - 86, 93 - 101 + 15) = (+8, +7)`——**主体修好了，旗层会留下相对主体 `(+8, +7)` 的新错位**。旗层必须与主体分开写自己的对齐 `Anchor`（若 `CenterAnchor=no` 且要对齐原版参考点，旗层自身需 `Anchor=94,108`；若想让旗杆底相对主体美术底座保持特定贴合，则以美术对接点实测为准单独调，不要靠继承主体 `Anchor`）。
  - 34 个同画布非零活动层分布（偏差值均等于该建筑主体的 `diff`）：
    - `CAHOSP`/`CATHOSP` 各 3 个（`Layer_Activity`、`Layer_ActivityDamaged` 默认帧 2、`Layer_Flag`）共 6 个：`(+139, +79)`；
    - 船厂活动层 15 个：`GAYARD` 4 个（`(96,47)`）、`NAYARD` 5 个（`(80,18)`）、`YAYARD` 6 个（`(32,13)`），均随船厂主体；
    - `(0, +15)` 组 4 个：`CASLAB` 的 `Layer_Flag`、`YAPPET` 的 `Layer_Activity` 与 `Layer_ActivityDamaged`（帧 5）、`YAPSYT` 的 `Layer_Active`；
    - 其余 9 个：`CAAIRP` 的 `Layer_Activity`/`Layer_ActivityDamaged` 2 个（`(+1,+16)`）、`GAOREP` 的 `Layer_Activity`/`Layer_ActivityDamaged`（帧 8）2 个（`(-35,-11)`）、`GASPYSAT` 的 `Layer_Activity`/`Layer_ActivityDamaged`（帧 16）2 个（`(+8,-29)`）、`NAINDP` 的 `Layer_Activity` 1 个（`(+29,+15)`）、`CAMACH` 的 `Layer_Flag` 1 个（`(-4,+18)`）、`CAPOWR` 的 `Layer_Activity` 1 个（`(+10,-10)`）。
    - （核对：6 + 15 + 4 + 9 = 34 个同画布层，加 `CAAIRP Layer_Flag` 1 个 = 35 个非零层。）
- **静态风险提示（未匹配到原版单层的继承锚点层）**：探针还看到 `GACSPH` 的 `Layer_Close`/`Layer_CloseDamaged`（`ggcsph_h.shp`，`432×304` 画布，[superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini#L235)）未写 `Anchor` 而继承了主体 `105,97`（主体画布仅 `210×194`），且被探针归为 `unmatched`。这两个层若按自身画布中心 `(216,152)` 居中，当前有效锚点相对画布中心偏 `(-111,-55)`（等价于相对画布中心基准偏 `(+111,+55)` px）。由于它们未与原版单一 `ActiveAnim` 对上（且超武开合动画可能本就有特殊摆位意图），**不直接定性为已证错位 Bug**，列为作者复核点。一般规律：**任何“画布尺寸与主体不同”且未显式写 `Anchor` 的层，都不应盲目继承主体 `Anchor`。**

**2. 建造层 `Layer_BuildUp`（53 个匹配样本）**

- **同 SHP（`same_shp=true`）48 个**：纯锚点差 `adiff=(0,0)` 精确对齐 **37 个**，非零 **11 个**。这 11 个为：
  - `(0, +15)` 6 个：`GACSPH`、`GAWEAT`、`NAMISL`、`YAGNTC`、`YAPPET`、`YAPSYT`（其中 `YAGNTC` 建造 SHP 第 0 帧为全空帧，第 0 帧本身不可见，见下文透明占位说明）；
  - 其余 5 个：`GAOREP (-35, -11)`、`NAINDP (+29, +15)`、`GASPYSAT (+8, -29)`、`NAIRON (+1, +16)`、`NATBNK (+5, 0)`。
  - 前 4 个及超武的偏差值与各自建筑主体 `diff` 一致（同画布共享锚点）。**凡主体 `Anchor` 修正为非零变化的建筑，都要同步检查其建造层是否显式写了 `Anchor` 以及建造 SHP 画布尺寸是否与主体相同**（建造 SHP 若与主体同尺寸且未显式写 `Anchor` 会自动一起对齐；若建造 SHP 画布尺寸与主体不同，继承同一 `Anchor` 就会产生层间偏差）。
- **不同 SHP（`same_shp=false`）5 个**：`GAYARD`、`NAYARD`、`YAYARD`（偏移分别为 `(+96,+47)`、`(+80,+18)`、`(+32,+13)`，原因见 [B3](#building-discovery)），以及 `NAPSIS`、`NAPSYB`（建造层实测 `ddiff=(0,0)` 位置无偏移，只是建造文件变体不同）。

**3. 受损主体层 `Layer_DamagedBody` 的锚点与换帧阈值（两个独立问题）**

受测 219 个建筑中共有 **210 个配置了名为 `Layer_DamagedBody` 的层**（其余 9 个建筑未配置该名称的层）。按原版 `CanBeOccupied` 与层自身 `When.HealthAtMost` 交叉核对，210 个精确拆分为 **61（非可驻军、阈值 50%）+ 148（可驻军、阈值已覆写为 25%）+ 1（可驻军、漏覆写仍用 50%：`NABNKR`）= 210**：

- **锚点方面（61 个非 `CanBeOccupied` 建筑，同帧 `fa=1, fo=1`）**：这 61 个使用 `YRDamagedBodyStyle` 默认 `When.HealthAtMost=50`（[yr-core/visuals/structures.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/structures.ini#L134) 第 138 行），与原版非驻军分支 `ConditionYellow=50%`（`rulesmd.ini:764`，`src/building.cpp:1330–1332`）换帧时机一致。其中同 SHP **54 个中 39 个纯锚点 `(0,0)`、15 个非零**。这 15 个非零项（`CAAIRP (+1,16)`、`CAHOSP (+139,79)`、`CAMACH (-4,18)`、`CAPOWR (+10,-10)`、`CASLAB (0,15)`、`CATHOSP (+139,79)`、`GACSPH (0,15)`、`GAOREP (-35,-11)`、`GASPYSAT (+8,-29)`、`GAWEAT (0,15)`、`NAINDP (+29,15)`、`NAIRON (+1,16)`、`YAGNTC (0,15)`、`YAPPET (0,15)`、`YAPSYT (0,15)`）的偏差**全部与各自建筑主体完全相等**——它们只是继承/共享主体锚点，没有独立的受损层锚点错位。
- **可驻军 `Level=0` 的受损阈值：148 个已正确配置 25%，不是批量 Bug**。原版 `src/building.cpp:1313–1320` 中 `CanBeOccupied` 分支优先于通用 `ConditionYellow` 分支：未进驻（`GetOccupantCount()=0`，`shapenum=0`）时只有 `HealthRatio <= ConditionRed`（`rulesmd.ini:763` 为 `25%`）或（`Level > 0` 且 `<= ConditionYellow`）才 `shapenum++`。Atomic 包内对此**已经做了区分**：149 个 `CanBeOccupied=true, Level=0` 的建筑中，**148 个在各自的 `Layer_DamagedBody` 里显式写了 `When.HealthAtMost=25` 和 `Priority=3`** 覆盖预设默认值（例：[civil.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L9) 第 13 行），与原版 `ConditionRed=25%` 静态阈值一致，因此 **25%–50% 血区间显示完好主体、到红血才换受损第 1 帧的设计本身是对的，不要按预设默认值 50% 去“统一修”它们**。（探针在这 148 行的采样记录里记为 `fa=1, fo=0`，原因是在该层 `When` 激活窗口选取的测试血量点上，`HealthAtMost=25` 已满足而静态原版公式 `HealthRatio <= ConditionRed` 在该边界点判为未达 25%；阈值差异以 INI 静态条件与源码常量核对为准，不靠该边界点的 `fo` 伪差判定。）
- **唯一真实漏配的可驻军受损阈值异常：`NABNKR`（`CanBeOccupied=true, Level=0`，纯阈值偏差，锚点本身无偏）**：
  - `NABNKR` 的 `Layer_DamagedBody` 写在 [visuals/units/soviet.ini:715–717](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini#L712)，只有 `@Preset=YRDamagedBodyStyle` 和 `Image=ngbnkr.shp`，**漏写了其他 148 个可驻军建筑都有的 `When.HealthAtMost=25`**，结果继承了预设默认的 `50`。探针在 50% 受损窗口实测它为 `fa=1, fo=0`：即 **`NABNKR` 会在 `25% < HP <= 50%` 血量区间比原版提前显示受损第 1 帧主体**（原版此区间未进驻仍为第 0 帧）。其该层纯锚点差 `adiff=(0,0)`，位置本身没问题，只差换帧阈值。
  - 同一建筑写在 [visuals/units/soviet.ini:801–806](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini#L798) 的 `Layer_OccupiedDamage`（`Idle.Start=3`，`When.Condition=Garrison_OccupiedStructure`）**同样漏写 `When.HealthAtMost=25`** 而沿用默认 `50`：按原版 `Shape_Number`（`:1315–1319`），有人进驻时 `shapenum` 先到 `2`，也要到 `ConditionRed`（25%）才 `shapenum++` 变 `3`。因此 `NABNKR` 在“有人进驻且血量 25%–50%”时也会提前叠上第 3 帧受损进驻层。
  - **修复建议**：给 `NABNKR` 的 `Layer_DamagedBody` 与 `Layer_OccupiedDamage` 各补一行 `When.HealthAtMost=25`（照抄其余 148 个可驻军建筑的 `civil.ini` 写法），不需要改动 `YRDamagedBodyStyle` 全局预设的 50%（普通非驻军建筑仍应走 50%）。
- **进驻状态覆盖说明**：本批 210 个 `Layer_DamagedBody` 样本全部为 `Level=0`（`Level > 0` 且 `CanBeOccupied` 的组合未出现在该层样本中）；探针未向建筑塞入驻扎步兵（保持 `GetOccupantCount()=0`），带真实步兵进驻后的动态帧切换与 `Class->Level == -1` 的 `3→1` 合并分支（`src/building.cpp:1321–1323`）未做动态仿真验收。

<a id="building-footprint"></a>

### 占地 Footprint 与原版 Foundation 对比

**结论：实际占地格集合 218/219 完全一致，唯一例外是非蓝图民用建筑 `CACITY02`。**

1. **原版 `Foundation` 的读取与枚举语义**：
   - `builtype.cpp` 先把默认 `Size` 初始化为 `BSIZE_11`（`src/builtype.cpp:225`），读 `Foundation` 时先从 `GraphicName` 节（`artmd`）查再按 `IniName` 节（`rulesmd`）查，且 `if (foundation != 0) Size = foundation`（`src/builtype.cpp:1275–1279`）。
   - `CCINIClass::Get_BSizeType` 拿字符串去 22 项 `_foundations` 表逐一比对；**找不到匹配字符串时返回 `BSIZE_FIRST`**（`src/ccini.cpp:434–445`），而 OpenTS 共享头 `bsize.hh` 中 `BSIZE_FIRST = 0 = BSIZE_11`（`1x1`）。所以**未知字符串（如 `Custom`）在原版不是“自定义多边形占地”，而是静默回退为 `1x1`**（`0` 也是 `BSIZE_11` 的枚举值，不是 `BSIZE_NONE`）。
   - 占地格偏移取自 `BuildingTypeClass::OccupyLists[Size]` 固定表（`src/builtype.cpp:91–114`），包含 `3x3Refinery`（`BSIZE_33_REF`，8 格，缺 `(2,1)`）等非满矩形项，偏移从 `(0,0)` 起。
2. **Atomic 落位后的格占用机制**：`occupy_cells`（[commit.rs](../../crates/engine-sim/src/world/topology/commit.rs#L156)）对 `Footprint` 各偏移格调用 `occupy_extra`，后者（[movement.rs](../../crates/engine-sim/src/motion/movement.rs#L397-L402)）对不可穿行格调 `occupancy.insert`，并**对所有格（含可穿行格）调用 `mark_footprint` 保留占地租约**。因此只用 `debug_node_occupied` 或硬阻挡表查占格，会漏掉 `Footprint.Passable` 格子。
3. **实测比对结果**：
   - 把探针实读到的硬占格 `occ_rel` 与 `Footprint.Passable` 可穿行租约格取并集（相对最小角格偏移），与原版 `OccupyLists` 的格子集合逐格比对，**218/219 完全一致（多占 0 格、少占 0 格）**。
   - 包内共 **9 个建筑**带有非空 `Footprint.Passable`，全部是包内显式声明的可穿行口/滑道远端/修理坪：
     - `GAWEAP`、`NAWEAP`、`YAWEAP`：各 1 格 `Offset(4,1)`（[buildings.ini:293](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L293)、[buildings.ini:317](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L317)、[yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini#L84)），硬占格各 14，加 1 格可穿行后共 15（`5×3`）；
     - `GADEPT`（维修厂，`Rect(3,3)` 共 9 格）：硬占 3 格（`x=0` 一列），其余 6 格为可穿行修理坪（`Offset(1,0)` 到 `Offset(2,2)`，`fp_passable` 实测 6 格，[buildings.ini:591](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L591)），3 + 6 = 9 格与原版 `Foundation=3x3` 完全一致；
     - `NADEPT`（苏军维修厂，`Rect(4,3)` 共 12 格）：硬占 3 格，其余 9 格为可穿行格（`x=1,2,3` 三列，`fp_passable` 实测 9 格，[buildings.ini:608](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L608)），3 + 9 = 12 格与原版 `Foundation=4x3` 完全一致（原版 `artmd` 对 `NADEPT` 的 `Foundation` 为 `4x3`，与 `GADEPT` 的 `3x3` 不同，包内两者占地尺寸均与各自 `Foundation` 相符）；
     - 三家船厂 `GAYARD`/`NAYARD`/`YAYARD`：各 4 格滑道远端 `Offset(3,0)..Offset(3,3)`，来自预设 `YRNavalFactory_BindMarineSlip`（[yr-core/rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/buildings.ini#L248-L251)），硬占 12，加 4 格可穿行后共 16（`4×4`）；
     - `CAOUTP`：3 格 `Offset(3,0)..Offset(3,2)`（[support.ini:455](../../crates/engine-client/scenarios/skirmish-pack/rules/support.ini#L455)），硬占 9，加 3 格可穿行后共 12（`4×3`）。
   - 这些 `Footprint.Passable` 格**属于占地租约的一部分**，不应记成“建筑少占格”。其是否允许敌方单位从中穿过属于玩法/通行设计问题，不在本次“图像与占格错位”结论内定性。
   - **唯一差异 `CACITY02`**：`artmd` 给 `[CACITY02]` 写了非标准值 `Foundation=Custom`，`rulesmd` 无覆盖；原版经 `Get_BSizeType("Custom")` 返回 `BSIZE_FIRST`（`1x1`）后 `if (foundation != 0)` 不覆盖默认 `BSIZE_11`，原版占格为 **`1x1`（1 格）**。Atomic 在 [rules/civil.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/civil.ini#L153-L156) 写了 `Footprint=Rect(5,4)`，实测 `occ_count=20`（20 格硬占，无 `Passable`），**比原版多占了外围一圈 19 格**。`CACITY02` 在包内是非蓝图民用建筑（`is_blueprint=false`），不影响玩家建造栏生产落位；修不修属于是否对齐零售民用建筑摆位碰撞的产品取舍（若要按原版对齐应为 `Rect(1,1)`，但需确认地图既有摆放是否刻意用了更大碰撞区）。

<a id="building-nonissues"></a>

### 已排除的非异常项（现代化审视下不要误修）

以下现象在核查中出现过，但对照源码与机制后**不属于建筑图像或占格错位异常**，后续修复时不要一并“顺手改掉”：

1. **`AddOccupy`/`RemoveOccupy` 不影响摆放与移动占格**：`artmd` 里 `[GASPST]` 等节的 `AddOccupy1=-2,-1` 一类键，虽在 `builtype.cpp:1297–1299` 读取到 `RemoveOccupy`/`AddOccupy` 数组（键名交叉属原版源码原貌），但在 `map.cpp` 中只增减格子的 `OccupyHeightsCoveringMe` 计数器（`RemoveOccupy` 增见 `src/map.cpp:1040–1049`、`AddOccupy` 减见 `src/map.cpp:1051–1060`；而地面实体摆放占格走的是 `Occupy_List()` 与 `Occupy_Up`/`Occupy_Down`，见 `src/map.cpp:1077–1085`）。`CanHideThings` 的 `OccupyHeight` 遮挡高度同样只增减 `OccupyHeightsCoveringMe`（`src/map.cpp:1091–1110`）。它们**不改变 `OccupyLists` 的摆放占格列表**。Atomic 是否实现了等价的飞行遮挡/掩护高度语义，本次未核查，不作对齐断言，也不在建筑占格表里计入差异。
2. **`Footprint.Passable` 可穿行格不是“漏占”**：见上一节，可穿行格通过 `mark_footprint` 持有占地租约，只是不进硬阻挡 `occupancy` 表（如车厂出厂门洞 `(4,1)`、船厂滑道、维修厂坪）。用硬阻挡查询误判为“少占格”再去补 `Footprint=Rect(...)` 硬格，反而会把出厂通道堵死。
3. **全空 SHP 帧替换为 1×1 透明精灵不是锚点失效**：当 SHP 某帧为空帧时，`VisualAssets` 会把它替换成 `1×1`、`offset=(0,0)`、`opacity=0.0` 的不可见透明帧（[resolve.rs](../../crates/engine-client/src/visuals/assets/resolve.rs#L569-L585)）。这种帧在屏幕上根本不画像素，探针按 `1×1` 占位尺寸算出的屏幕左上角 `ddiff` 与按真实画布中心算的纯锚点 `adiff` 会不相等。在全部 `same_shp=true` 且 `fa == f_orig_default`（同 SHP 且同帧号）的可比层记录中，唯一出现 `adiff != ddiff` 的就是 **`YAGNTC` 的 `Layer_BuildUp` 第 0 帧**（`adiff=(0, +15)`，而 `ddiff` 因第 0 帧被替换为透明占位显示为 `(135,137)`）：它的第 0 帧空帧本身不可见，不是“位置飞了 137 px”，但其非空施工后续帧仍共享 `YAGNTC` 建造层的真实画布锚点差 `(0, +15)`（随主体一起偏 15 px）。其它 `fa != f_orig_default` 行中出现的 `adiff != ddiff`（如某些活动层受损起始帧 11、15、21 等帧号与原版参考帧 0 不同）是帧号不同导致的正常 `frame_x/y` 差或空帧差，不计入同帧锚点异常。
4. **`GASPST_AD` 受损活动层 `Start=16` 与受损第 16 帧采样不是错**：`artmd` 原版给间谍卫星受损活动层本就指定从 16 帧开始（16–31 共 16 帧），与完好活动层（0–15 帧）用同一 `ggspst_a.shp` 的不同半段。Atomic `Layer_ActivityDamaged` 的 `Idle.Start=16`、`Idle.Frames=16` 与原版一致，且该层画布与主体相同（`186×102`），层间不跳位。
5. **多数建筑的 `Letters` 候选选中结果与原版一致、主体精确 `(0,0)`**：219 个受测建筑里 `Letters` 虽然在机制上与原版 `NewTheater` 不同（候选顺序把改写名放前面、且不读 `NewTheater`），但最终实测落在“同 SHP 且 `(0,0)` 零偏差”的有 **182 个**（例如 `AMRADR`/`GAAIRC` 均为 `ggairc.shp`、`GATECH`、`NAREFN`、`YATECH` 等全部 `(0,0)`）。所以**不能把 `ImageDiscovery=Letters` 一刀切判成错误机制再全局关闭**——全局关掉会让当前依赖 `gt`/`gg` 改写着色图命中的大批 `(0,0)` 建筑直接换图。真正要修的是：(a) 3 家船厂等具体被截胡且与原版选图冲突的 `Image`/`Letters` 组合，以及它们独立的 `Anchor=120,120`；(b) `NAPSIS`/`NAPSYB` 明确硬写 `ng` 变体是否与原版 `napsis`/`napsyb` 保持一致的产品取舍。若未来要改 `Letters` 候选优先级或补 `NewTheater` 开关语义，属于引擎行为变更，必须全量回归 219+ 建筑选图与视觉截图，不能顺手改。
6. **画在外围的装饰与超武多层底图（`NATBNK` 底座 `ddiff`、`NAMISL` 复合 `ddiff`）**：如 [B4](#building-composite) 所述，底座 SHP 或合成底图与原版整图 `frame_x/y` 不同是分层职责所致，不要拿单层 `TL` 差值去改底座 `Anchor`。
7. **`Layer_Occupied` 进驻显示层显示第 2 帧不是“错帧”或“占格错误”**：149 个可驻军建筑的 `Layer_Occupied` 写 `@Preset=YRDamagedBodyStyle`、`Idle.Start=2`、`When.Condition=Garrison_OccupiedStructure`、`When.HealthAtMost=100`（例：[civil.ini:15–21](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/civil.ini#L14)），设计意图是在建筑处于 `Garrison_OccupiedStructure` 进驻状态时把主体显示为第 2 帧（对应原版 `Shape_Number` 里 `GetOccupantCount() > 0` 时 `shapenum = 2` 的有人进驻形态，`src/building.cpp:1315–1317`）。探针未给建筑塞入驻扎步兵、未触发进驻占用动态过程，拿未进驻时的原版参考帧 `fo=0` 去减进驻层的 `fa=2`，自然出现帧差与 `frame_x/y` 差——这是**采样状态不对等造成的比较差，不是层锚点或换帧逻辑异常**。进驻层在未写 `Anchor` 时同样继承主体锚点、与主体同画布时不产生层间相对错位。

</details>

<a id="facilities"></a>

## 阵营、覆盖设施与服务

[十国开局与测试侧](skirmish-roster.md#summary)由 [skirmish.ini](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini) 声明。下表按 [盟军建筑与预置模板](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini)、[尤里设施](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini)及[战略与供电规则](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini)核对。四者均为木甲，预置模板不进入待放蓝图状态。

| 注册名 | 造价 / 生命 | 电力 / 视野 | 占地 | 当前入口与效果 |
| --- | --- | --- | --- | --- |
| GATECH | 2000 / 500 | −100 / 6 | 3×2 | 盟军主建筑队列 1242 帧，要求建造厂、战车厂和雷达。可维修、出售及占领。与另两方作战实验室一样，可独立充能力场护盾。 |
| GAGAP | 1000 / 600 | −100 / 5 | 1×1 | 盟军防御队列 594 帧，要求建造厂与实验室。不可占领。落位通电后，`Structure_GapCoverage` 每 15 帧维护 10 格持续遮蔽并重盖敌方探索。 |
| NAPSIS | 1000 / 750 | −50 / 10 | 2×2 | 尤里主建筑队列 594 帧，地图另有 `NAPSIS_OnMap`。供电后提供雷达、反隐及[区域识破](#identity)。普通视野 10 格。反隐和识破都需要已有视野。另以 15 格接收获准的[行动终点与落点预警](../milestones/m10-skirmish-acceptance.md#batch-g)，不授予索敌或目标句柄。主动揭幕单独充能。 |
| NAPSYB | 1000 / 750 | −100 / 10 | 2×2 | 地图预置、用电和环境音。登记个人识破资格，无正探测半径，不提供区域识破或范围圈。 |

裂缝产生器失电后撤销持续遮蔽，不自动恢复已清除的探索。建筑原稿中另有 120 帧定义，实际 `Events` 只挂 `Structure_GapCoverage` 和 `Structure_GapSilence`。参考实现 `src/rules/effect_asset_catalog.rs` 与零售素材中未找到可用的 `GAGAP_A`，包内没有添加替代循环层。

## YR-Core 规则来源

[宿主规则](../../crates/engine-client/scenarios/skirmish-pack/rules/rules.ini)给出每个模板的参数，[yr-core](../manual/09-presets-and-examples.md#yr-core)负责展开。原版词典中的部署、供电、工厂、仓储、周期收益、晋升和围墙概念仅用于核对职责。延续原包的 15 TPS 工时、低电分档，返厂方式按路线声明，晋升按目标价值计算，未引入零售 INI 运行时读取。载具弧线及炮口位置见[运动预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)。

[三路回归](../../crates/engine-client/tests/yr_core_equivalence.rs)在同一提交上对照明文、挂载库和运行规则包。

<a id="defenses"></a>

## 防御塔、武器与战损表现

下表列出本包直接使用的零售规则与 Atomic 表现选择。施工层与武器效果使用本包的原生配置，不在运行时读取零售规则、音效或美术 INI。原版素材的帧数与名称从本机持有的二进制资产只读核对；实际画面、构建与开火结果以对应自动化验收为准。

| 对象 | YR 规则或素材 | Atomic 包中的行为及边界 |
| --- | --- | --- |
| 光棱塔 `ATESLA` | `Image=GAPRIS`、600 生命、钢甲、1500 费用、−75 电力；`PrismShot` 伤害 120、射程 8、ROF 45、`InvisibleHigh`、`PrismWarhead` | 建造技能走独立 `QueueManager_DefenseQueue`（可与主建筑 `QueueManager_BuildingQueue` 并行），需电厂和雷达资格；放置后只有电力充足才自动攻击。开启 `Remap=House` 与受创换帧；伤害和 11 类护甲倍率照原值，直接效果对应无形弹体；支援来源在实际提交后冷却，支援光线单独绑定。 |
| 磁暴线圈 `TESLA` | `Image=NATSLA`、600 生命、钢甲、1500 费用、−75 电力；`CoilBolt` 伤害 200、射程 7、ROF 80、`Invisible`、`Electric` | 建造技能走独立 `QueueManager_DefenseQueue`，需电厂与雷达；有电或至少两名合格来源时可用。开启 `Remap=House` 与受创换帧；伤害与护甲倍率照原值，电弧为表现层；一名来源可在有电时强化，缺电时需要三名。 |
| 两座塔的启动动画 | GAPRIS / NATSLA 的 `SpecialAnim` 对应 `DelayedFireDelay=28` | `ChargeTime=28` 驱动蓄能。提交前复验目标和供电或有效协作，实际发射才产生开火反馈。 |
| 飞弹与防空弹 | `AAHeatSeeker2` 使用 `DRAGON`；地面 `FlakTProj` 使用 `120MM`，对空 `FlakProj` 为 `Image=none` / `Inviso=yes` | IFV 和两种战机按 `DRAGON` 的 `LineTrailColor=216,216,255` 与 `LineTrailColorDecrement=16` 使用单像素线尾，按逻辑帧采样，未附加 SHP 烟尾。履带车、防空步兵、多功能步兵车和海蝎的地面弹显示无影的 `120MM`，命中播放 `HTRKPUFF`。`FlakProj` 与 `QuadShell` 用 `HiddenBody` 声明显式隐藏，命中分别播放 `SMKPUFF` 和 `PIFFPIFF`。零售主炮的 `Bright=yes` 与本包已移除的着弹橙色点光不是同一机制。 |
| 建筑碎片与残迹 | DebrisAnims 与 MetallicDebris 共 20 种零售 SHP | M6-6c 首批 16 种建筑使用各自的候选表与数量范围。分格爆破和焦痕仍由客户端绘制。M10 将会造成伤害的碎片交给[向量实体和真实接触](../milestones/m10-skirmish-acceptance.md#batch-e)，纯视觉碎片不参与结算。 |
| 步兵死亡 | SA、SSA、HARVWH 为 1，HE 为 2，AP、ORCAAP、FlakWH、FlakTWH 为 3，Electric、PrismWarhead 为 5 | 前两档用步兵自身片段，后两档分别使用 S_BANG34 和 ELECTRO。FLAMEGUY 单独验收。 |
| 建筑受损与维修 | DamageFireOffset、FIRE01/02/03、WRENCH | 普通建筑半血起火，修复超过半血后停止。可维修建筑按友方维修状态显示扳手。 |
| 建筑施工与出售 | `*MK` 主体与影帧，BuildupTime=.06 | 蓝图落地、基地车展开播放施工层。M6-6c 首批 16 种建筑变卖按原片段逆播。收车和战损不触发逆播。缺少战区图时沿用温带回退。 |

原版两塔的音效名分别为 `PrismTowerAttack` 和 `TeslaCoilAttack`。见[原生防御规则](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini)和[音频入口](../../crates/engine-client/scenarios/skirmish-pack/audio.ini)。

通过 CnCNet `-SPAWN` 启动时，`Side=0..4` 使用盟军，`5..8` 使用苏军，`9` 使用尤里。`10` 单列为全科技测试侧。 [规则入口](../../crates/engine-client/scenarios/skirmish-pack/rules.ini) · [开局与地图绑定](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini)

只读核对 Steam 安装内 YR 1.001 的 `expandmd01.mix` 中 `rulesmd.ini`、`soundmd.ini`，以及 `ra2md.mix/localmd.mix` 中 `artmd.ini`、`evamd.ini`。对照 `vera-mod-base` `2b49b6823` 的国家选择、规则换算和资产投影。遭遇战包运行时读取本包 INI；零售档案用于解析二进制资产和地图的既有外围适配。

<a id="m10-3-ab"></a>

## M10-3 A、B 批运动与命中面

本轮用 YR 1.001 `rulesmd.ini` 与词典的 Jumpjet、Hover、Chrono 和 CellSpread 条目核对参数。行为依据为 `ra2-decomp` 的 `f5139faf`。以下区分参考行为、Atomic 的配置选择与本地实测。批次顺序见[执行计划](../milestones/m10-03-movement-and-payload-design.md)。

| 专题 | 参考调用位置 | Atomic 约束与验证 |
| --- | --- | --- |
| 悬浮 | `src/hover.cpp:88–127,590–629` | `YRHoverTravel` 的净高为 120 leptons，阻尼 40%，直行系数 1.5。相对当前支承面恢复高度，速度倍率归零时下沉，装饰起伏独立。LCRF 在 7 号桥面移动和停车后保持净高。ROBO 断电停止并下沉，复电回升 |
| 传送 | `src/teleport.cpp:395–445,546` | `YRTimedDisplacement` 在提交后才计时，2 格和 9 格分别等待 16 和 48 帧。CMIN 返厂仍用无等待的 `Motion_ReturnShift`，轨迹第 509 帧完成传送 |
| 升空与通行 | `src/jumpjet.cpp:829–940`、`src/fly.cpp:660–789` | `YRVerticalFlight` 采用前瞻一格、达到一半升空高度后平移的包内策略。SHAD 测桥面净空，ORCA 测穿过航点后继续飞行。主动降落、冲量和改降共用支承面选择，先判物理高度，再判通行和占位，满桥不可穿透 |
| 目标与弹道 | `src/techno.cpp:3810–3812`、`src/cell.cpp:4002–4019`、`src/bullet.cpp:446–456` | Ctrl 按当前可见像素优先拾取实体，再选可见表面。保留精确位置与表面编号，未授权目标不能替换已有命令。显式断桥目标作废，已发弹体独立飞行 |
| 局部溅射 | `src/combat.cpp:148–215` | 包内采用连续地形隔离。犀牛炮可命中平地与桥面，桥下同格目标受保护。桥段控制对象显式声明 `Collider.LinkedSurface`，破坏、维修、再破坏均可触发。地空两用弹采用分层筛选，AEGIS、FV 打击空中目标不误伤正下方坦克 |

实战包定向测试 `crates/engine-sim/tests/traversal/pack_surface_orders.rs` 使用明文包和受控地图，计时传送另叠加最小 INI。同一组强攻、悬浮和越桥命令在明文、挂载预设和直接加载运行包三条路径上执行 250 帧，挂载路径开启表现采集，逐帧状态哈希一致。另用 [YR-Core 行为回归](../../crates/engine-client/tests/yr_core_equivalence/field.rs)验证供电切换。运动体与弹体共享帧预算，延期不增加运动年龄。局部溅射按实际触及的表面查找，不分配全图标记表。

A4 留存轨迹与修正结果逐行对比，去除哈希字段后 11 组中 10 组一致。`flak_air_direct` 首差在第 98 帧，跨格预测保留飞行目标高度，弹体初始垂直速度由向下变为向上。第 104 帧仍在同格命中，目标生命由 53 降至 22。V3 首枚发射、最高点、抵达分别在第 63、179、217 帧，无畏首对分别在第 83/92、164/173、195/204 帧。重复运行比较完整记录。A、B 批当时的两套 500 帧黄金回放沿用既有文件，末帧分别为 `26f1b3a6eaed27a9` 与 `e2dc481079c41cf5`。

零售离屏用 `examples/crossings.amap` 和新城市参考图复核。前者校速后第 54 帧 FV 仍在洞外，进入洞口后亮度系数为 0.18。测试按实际位置检查进出洞阴影，到达后才返程，双向共隐藏 60 帧。[新城市参考图](../milestones/m09-map-and-naval-acceptance.md)实测两条隧道路段各隐藏 40 帧，高桥、低桥的在桥读数分别为 87、292 帧。入口轮廓、出口轮廓和正面墙体均做连续像素差分。以上帧数只描述本次命令流。

本轮只验证 A、B 及已有对象。吊运放车、伞降和新增平台的联动留给后续批次。真人手测与远端规模验证另行记录。

<a id="m10-3-c1"></a>

## M10-3 C1 SCHP 空地同一实体

对照 YR 1.001 `src/unit.cpp:1519–1584,2636–2639,5421–5427,5467–5469`、`src/jumpjet.cpp:163–191,207–212,581–665`、`src/techno.cpp:3142–3148`，以及本地 `rulesmd.ini`、`artmd.ini`、`soundmd.ini` 的 SCHP 条目。以下区分规则配置、仿真约束与本次实测。

- **同一实体与形态**。空中 `SCHP` 通过 `SCHP_Deploy` 施加 `State_SCHPDescent` 覆盖运动器，以 2 号方向为请求逐帧旋转到落点，抵达触地占位后由 `OnLanded` 以 `Inherit=InPlace|HealthRatio` 变为 `SCHP_FormDeployed`，保留实体代际、归属、生命比例与 `Rank_Experience`；`SCHP_Undeploy` 变回 `SCHP`。`LandingRadius=0` 禁止落点被占时自动漂移。过渡期间射击被禁，改令可取消下降并复飞。
- **火控与伤害**。`SCHP_Primary`/`SCHP_PrimaryElite` 为 35 SA / 40 SSA、射程 6、ROF 40，`HIND` 共用空中机炮；部署 `160mm`/`160mmE` 为 90 伤害、射程 12、ROF 100、`SCHOPWH`、抛物线弹道，精英两发。空中机炮用 `Muzzle.FireFLH=0,0,50`。部署炮只在 `Motion_Shell160mm` 的弹道上设置前向 210、高 290 leptons，避免再次叠加机身偏移。见[两发实测](../../crates/engine-sim/tests/m10_3_c1_schp.rs)。
- **动画与音频**。`schpdepl.shp` 的 22 帧由 11 帧主体和 11 帧配对影帧组成，`[Layer:SCHP_FormDeployed:Layer_Deploy]` 使用 `YRDeployStripStyle`、主体 0–10 帧、固定 1 帧节拍、`ReplaceBody`、`OnceThenHide`、`When.Replaces=SCHP`、`Shadow=yes`。`State_ChangeStance` 在展开与收起各锁定武器 11 帧，`Weapon_Packing` 标签控制 `Playback=Reverse`。逆播结束后由到期事件原位复飞，出生事件清理标签。机体和影帧随动参考 `src/app/presentation/instances/shp.rs` 的替换层采样。部署和收起使用 `SeigeChopperDeploy`。空中、部署后接收攻击命令的应答分别用 `SeigeChopperAttackAir`、`SeigeChopperAttackLand`。空中机枪与 `SHAD`、`HIND` 共用 `BlackOpsAttack` 的实际开火声，部署后炮击用 `SeigeChopperAttackDeployed`。
- **边界与验证**。`crates/engine-sim/tests/m10_3_c1_schp.rs` 的 7 项纯 INI 集成测试覆盖身份/朝向/生命/军衔、过渡禁射与改令复飞、空中与地面伤害及 ROF、落点被抢重试、封闭地形与展开中销毁、展开中途易主、重复点击与同帧完工交接。`vector_override_transitions` 另固定状态刷新不重置飞行年龄以及地面覆盖在落地同帧到期只交接一次。`crates/engine-client` 的视觉、音频与配置测试验证影条、逆播能力、炮口和音效绑定；`m10_3_c1_pack` 验证包内身份字段与炮口配置。未在本次进行零售窗口像素手测。

<a id="m10-3-c2"></a>

## M10-3 C2 HIND 内载与外吊

对照 YR 1.001 `src/airctype.cpp:171`、`src/aircraft.cpp:1007–1174,1515–1522`、`src/unit.cpp:762–778`，以及包内 `rules/passengers.ini`、`rules/units/soviet.ini`、`sidebar/commands.ini`。以下区分规则配置、仿真约束与本次实测。

- **双载与带载起降**。`HIND` 内舱容量 10、单体尺寸上限 2，外吊容量 1、尺寸上限 6、范围 2 且要求 `Transport_VehiclePassenger`，两套名额独立计数。`Ability_PickUpSling` 通过 `Context=yes` 选定目标、`Approach=Adjacent` 接近复验后执行 `Eff_AttachEntity`；飞行中的 HIND 先飞至目标邻近格并落地再挂接。带内载或外吊的 HIND 可起飞与降落，挂载子级的位置和朝向由母机实际姿态与挂点派生，允许被吊车辆保留车内乘员。挂接期间不保留旧地面占格与视野，且拒绝独立移动、主动技能和独立火控选择。
- **拓扑与延迟关系**。新增 `Cond_Contains(host, child)` 并用于 `[Event:Transport_Disembark]` 条件，延迟卸货只退出仍在原宿主中的乘员；同槽新成员不会因旧计时被误卸。Attach 保存原朝向、Detach 后恢复；预检拒绝重复父级、已有外吊子级的宿主再次被吊、过深或成环以及同桶内宿主/子级争用，宿主销毁时递归清理全链。新 Move 指令只取消尚未完成的接近，已完成挂载随母机保留。
- **独立入口与验收**。`Ability_ExitCarrier` 在同一指令中先立即放车，再延迟 1 帧卸本机步兵；`Ability_ExitSling` 只放车，`Ability_ExitPassengers` 只卸兵。车无落点或空间不足时两类载荷保留，步兵无足够格时余员留舱，车内乘员不变；车辆放下成功后恢复朝向、占格与独立移动。`crates/engine-sim/tests/flight_operations/m10_3_c2_hind.rs`（4 项）、`m10_3_c2_topology.rs`（6 项）覆盖双载顺序、满舱吊车、吊车后装人、载荷组合、阻挡与有限空间、独立入口、延迟关系、槽位复用、环/深度、同桶争用与接近取消；`crates/engine-client` 的 `m10_3_c2_pack` 与侧栏 `c2` 测试验证规则字段、视觉、四个 Orders 按钮与仅 `Ability_ExitCarrier` 绑定 `Deploy`。未在本次进行零售窗口手测。

<a id="m10-3-c3"></a>

## M10-3 C3 嵌套射击与命令权限

对照 YR 1.001 `src/techno.cpp:590–630,1524,3180–3189,3847–3848,10009–10030`、`src/infantry.cpp:4070–4078`，以及包内 `rules/passengers.ini`、`rules/garrisons.ini`、`yr-core/rules/combat.ini`、`sidebar/commands.ini`。以下区分规则配置、仿真约束与本次实测。

- **授权边界**。只有直接载车 `Container.FireFromHost=yes` 且所有外层载位同时允许，乘客才能从直接载车射击孔开火；母机机炮独立，内舱、外吊车体与 IFV 换装炮不自动获得射击权。射手、直接宿主、命令所有者与观察对象分开记录；盟友不继承母机命令，普通攻击不会被升格为强攻。乘客的地面与防空炮独立选敌与冷却，冷却耗尽或候选失效时不轮换、不扣费、不撤销母机命令。
- **炮口与增益**。按母机姿态、挂点、车体和五个 `AlternateFLH` 合成真实三维炮口，`Muzzle.FireFLH` 与轮射时钟归直接载车；射程 +2 与伤害 ×1.2 各只应用一次。`WeaponTrigger` 保存 `origin/port` 并在执行前复验；宿主带子级、容器或外吊时 `fire_port` 拒绝借孔发射。非立即武器施法在执行时快照火力倍率，开放载位蓄力嵌套射击使用同一 ×1.2 规则。
- **失效事务**。炮口锁定、脱挂、宿主损失或失效会取消在途蓄力并退还预付费，同时保留母机原命令；蓄力宿主射击被锁定时不产生伤害或扣费。`Condition`/`collector` 清理了重复的 `MobileFire`/`JoinMobile` 打包入口，测试夹具全部使用当前 Atomic 原生配置。
- **验收**。`crates/engine-sim/tests/m10_3_c3_permissions.rs`（6 项）覆盖母机命令优先级、冷却耗尽与攻击范围，地空射手独立开火，火锁取消蓄力并退款且保留母机命令，脱挂/失主取消在途蓄力并退款，载位排序索引变化复验原授权并退款，以及盟友乘客在开放载位内不得借宿主孔位开火；`m10_3_c3_hostfire.rs`（3 项）覆盖直接载车唯一授权与增益单次应用、嵌套 HIND 外吊内的合法 E1 与直接乘客/车体拒绝，以及五孔随八方向与高度变化。C2 的 HIND 定向、外吊与拓扑回归一并复验。未在本次进行零售窗口手测。

<a id="m10-3-c4"></a>

## M10-3 C4 失主、击落与经验

对照 YR 1.001 `src/techno.cpp:5159–5192,6605–6615`、`src/bullet.cpp:700–709,1015–1019`、`src/rocket.cpp:350–372`，以及包内 `yr-core/rules/veterancy.ini`、`rules/veterancy.ini`、`rules/passengers.ini`。以下区分规则配置、仿真约束与本次实测。

- **共享销毁集合与逐层归因**。`topology_subtree` 沿容器与外吊子边生成稳定排序的销毁闭包，退役清理与经验归因共用同一集合；`Phase::Death` 先提交 `Transport_RescueContents` 等救援结果，再对仍存活的真实损失逐个补一次归因。每个损失只触发一次 `Phase::PostDeal` 到既有晋升逻辑，不伪造二次伤害、不重复触发弹头，也不以清舱数替代损失数。
- **收件优先级**。先验证来源/代际/宿主存活、敌我与可计价值；开放载位中可晋升的直接载车优先于合格射手，无晋升响应的导弹子机沿 `VectorBody.launcher.source` 或拓扑宿主回退到有效可晋升平台。宿主与乘客逐层校验敌我：敌方母机内的盟友乘客不加分，敌方乘客仍独立计分。经验归因不通过 `Source=Source` 重读当前火力；不存在的旧伤害保持丢弃语义。
- **在途弹体与发射快照**。弹体在发射时保存 `LauncherContext` 的射手代际、制导归属与火力倍率；命中时使用该快照来源和火力，即使射手被击落、移除或槽位复用也不取消在途伤害，不向新实体发奖。易主/夺回按命中时的当前归属判定敌我。基础伤害 20、发射时双倍增益在命中前消失仍造成 40 点伤害。
- **验收**。`crates/engine-sim/tests/flight_operations/m10_3_c4_attribution.rs`（4 项）覆盖真实包内 HIND+BFRT+15 名 E1 的 17 份造价（1000+2000+15×200=6000）与安全放车后的 11 份（3000），开放地形 `Transport_RescueContents` 幸存者不入账，母机易主/盟友宿主与敌方乘客逐层拒绝，BFRT 可晋升直接载车优先与无晋升载车回退 E1，以及不可晋升导弹子机回退可晋升平台；`m10_3_c4_projectiles.rs`（4 项）覆盖 4 帧旧弹直击与合法范围伤害各记 200 并晋升造价 50 射手，命中前移除双倍增益或击落射手仍造成 40，移除与槽位复用不取消旧弹且新实体不加分，以及开火后丙接管时敌对加 200、友军击杀加 0，以及夺回后的当前归属判定。`m10_3_a1_gap_repros` 保留一车两人原复现基线并断言 40 XP。未在本次进行零售窗口手测。

<a id="m10-3-d"></a>

## M10-3 D 舰载机与潜艇

行为对照为 `ra2-decomp` 的 `f5139faf`、YR 1.001 的 `rulesmd.ini` 和词典的 `DecloakToFire`、`SensorsSight` 等条目。下表按模拟行为列证据。机位时间、可见性和伤害的断言不替代真人画面验收。

| 专题 | 实现边界 | 回归入口 |
| --- | --- | --- |
| D1 扫射 | `YRStrafingRun` 用普通连发与 `CostScope=Operation` 组合五次投放，首发提交扣一份载弹。取消、暂停与失去目标复用技能生命周期。ORCA、BEAG 继续逐发计费，出发时就对准航路 | `engine-sim/tests/flight_operations/m10_3_d1_operation_cost.rs`、`engine-sim/tests/flight_operations/m10_3_d1_strafe.rs` |
| D2 机位 | `src/spawnmanager.cpp:171–252` 按宿主判断放行间距。航母三槽、驱逐舰一槽，10 帧调度、20 帧间隔。入库移出空间索引，150 帧服务事件补弹和治疗。损失后分别等 600、400 帧，换主重算实际损失，不接受手工生产补机 | `engine-sim/tests/m10_3_d2_service.rs`、`engine-client/tests/pack_operations/m10_3_d2_pack.rs` |
| D3 探测 | `src/techno.cpp:457–533` 与 `src/bullet.cpp:398–415`。视野和传感半径分别计算，传感器严格小于半径。保持授权的鱼雷可续追，失探后冻结最后合法坐标，不借此获取新视野。驱逐舰可响应友方探测，航母需要 25 格内显式指令 | `engine-sim/tests/flight_operations/m10_3_d3_underwater.rs`、`engine-client/tests/pack_operations/m10_3_d3_pack.rs` |
| D4 巡航导弹 | `src/rocket.cpp:148–247` 与 `src/spawnmanager.cpp:368–395`。雷鸣对陆 8–20 格，每枚先等 20 帧再抬升 100 帧，每帧 1 lepton。离架提交帧 R 起独立计算 R+80 补弹。这个起点是本项目明确选择。已离架弹保留目标格 | `engine-client/tests/m10_3_d4_pack.rs`、`engine-client/tests/m10_3_d4_pack/lifecycle.rs` |

`src/weapon.cpp:88,158` 将 `DecloakToFire` 缺省置真，`src/techno.cpp:3282` 与 `src/unit.cpp:649–653` 处理显形。鱼雷显式关闭，`CruiseLauncher` 沿用缺省。实战包在发射提交时撤下隐蔽标签，保留水下目标类别。`CloakDelay=.02` 换算为 18 帧，武器恢复为 50 帧，状态按较长的 50 帧重置。这是重隐窗口的近似，未模拟原版逐阶段淡入淡出和持续锁敌时的全部重隐条件。

`BurstDelay` 是武器两次提交的间距。现有无畏 9 帧、雷鸣 1 帧属于预设的齐射节奏，不能解释为原版普通平台的 20 帧管理器计时。可回收机位由 `Service.Dispatch` 和 `Service.Release` 调度，一次性导弹由 `LaunchLink` 保留槽位，物理离架和重装按各自运动与提交时间计算。未对一次性导弹宣称完整复刻原版子机调度。

<a id="m10-3-cd-check"></a>

### C、D 批的本地证据与边界

| 检查 | 本轮结果 |
| --- | --- |
| 仿真与实战包 | 名称以 `m10_3_c`、`m10_3_d` 开头的测试目标共 83 项通过。另由[三路运行](../../crates/engine-client/tests/yr_core_equivalence/motion.rs)对比明文、挂载预设和已编译运行包的逐帧状态 |
| 真实素材 | `hind.hva` 仅一帧，图标使用 `hindicon.shp`。部署态 `schd.vxl` 使用自身的阴影部件。零售测试首轮 62 项通过，修正素材和登记数后复跑失败的 14 项及未运行的 2 项，全部通过 |
| 统一战区 | [外观预设编译](../../crates/engine-client/src/visuals/tests/discovery.rs)分别核对包内零售素材，另用[混排离屏回归](../../crates/engine-client/src/window/visuals/mixed_tests.rs)验证多集合共用地图、区域外观、拾取与残影 |
| 确定性 | [固定场景与首差说明](testing-and-replays.md#test-flow)记录当前格式的黄金录像与两条本地规模摘要。没有执行远端双平台组合或真人窗口复测 |

**五维自审**。扫射复用技能费用，机位维护复用周期效果，调度受工作预算限制。降落朝向、失探和机位维护由原生规则组合。原版行为对照保留潜射重隐和齐射间隔的近似说明。去除重复维护路径和开发格式版本字段。玩家卸载操作及作者侧的服务、扫射预设按各自用例验证，视觉手感留给真人复测。

## 单位、建筑与工时

费用、血量、护甲和视野来自注册段，建筑尺寸来自 `artmd.ini` 的 `Foundation`。灰熊和美国大兵沿用原版登记 ID，图像名分别见 `[MTNK] Image=GTNK` 和 `[E1] Image=GI`，苏联工程师对照 `[SENGINEER] Image=ENGINEER`。原生字段 `SpeedPerTick`、`TurnSpeed` 直接填写每帧格数和每帧圈数；遭遇战 `YRGroundTravel`/`YRHoverTravel` 的 `Speed` 按原版 0–100 限幅后乘 256 整除 100 并封顶 255，写入 lepton/帧（256 leptons/格），`TurnRate` 除以 256 写入 `TurnSpeed`。步兵、舰船、悬浮、Jumpjet 与固定翼的共享运动器直填校准后的 `SpeedPerTick`；武器与分段发射预设按每帧 1/64 格换算并封顶 63.75（255 leptons/帧）。 [移动器刻度](../manual/03-movement-and-pathfinding.md#locomotor-scales)

**M10-3 A4 速度与悬浮**。地面基础值经 `Calc` 写入 `YRGroundTravel`/`YRHoverTravel`；HTNK 为 15、MTNK 17、履带车 10、海蝎/驱逐舰/光棱等共享直填运动器均按零售速度。Jumpjet 按单位 `JumpjetSpeed`/`JumpjetClimb`/`JumpjetTurnRate`/`JumpjetHeight` 区分：JUMPJET/SHAD/SCHP 巡航 30 leptons/帧、ZEP 5、DISK 16；HIND 已接入，`SpeedPerTick=0.15625`、`LiftRate=0.1953125`、`PreferredHeight=1.953125`，对应 40/50/500 leptons。固定翼 `Motion_StrikeFlight` 巡航 35 leptons/帧（原 14 点换算），`MinSpeedPerTick` 与 `Thrust` 为 3.5 leptons/帧。武器 AEGIS 76.5 超过预设上限，按 63.75 即 255 leptons/帧封顶，其余预设弹速（V3 38、无畏 46 等）保持零售换算值。传送恢复、悬浮与飞行净空见[实战包回归](#m10-3-ab)。

工时以 15 TPS 的逻辑时钟取整。原版基础系数为 `[General] BuildSpeed=.7` × 900 帧/分钟 ÷ 1000，应用显式类型倍率与围墙倍率 3。对照 `vera-mod-base/src/sim/production/factory.rs` 的 `type_base_build_time` 和 `time_to_build`；按 `build_step_rate` 将总帧数除以 54，向下取整后限制在 1 到 255，再乘 54 写入包内工时。Atomic 队列仍按完整逻辑帧计时。

| 单位（Atomic / YR） | 费用 | 血量 | 护甲 | 视野 | Speed / ROT | 基础工时（帧） |
| --- | ---: | ---: | --- | ---: | --- | ---: |
| E1 | 200 | 125 | None | 5 | 4 / — | 108 |
| E2 | 100 | 125 | Flak | 5 | 4 / — | 54 |
| ENGINEER / ENGINEER、SENGINEER | 500 | 75 | None | 4 | 4 / — | 270 |
| MTNK | 700 | 300 | Heavy | 8 | 7 / 5 | 648 |
| HTNK | 900 | 400 | Heavy | 8 | 6 / 5 | 702 |
| FV | 600 | 200 | Light | 8 | 10 / 5 | 378 |
| HTK | 500 | 180 | Heavy | 8 | 8 / 5 | 270 |
| CMIN、HARV | 1400 | 1000 | Medium | 4 | 4 / 5 | 864 |
| AMCV、SMCV | 3000 | 1000 | Heavy | 6 | 4 / 5 | 1890 |

| 建筑 | 费用 | 血量 | 护甲 | 视野 | 电力 | 占地 | 基础工时（帧） |
| --- | ---: | ---: | --- | ---: | ---: | --- | ---: |
| GACNST、NACNST | 3000 | 1000 | Concrete | 8 | 0 | 4×4 | 基地车部署 |
| GAPOWR | 800 | 750 | Wood | 4 | +200 | 2×2 | 486 |
| NAPOWR | 600 | 750 | Wood | 4 | +150 | 3×2 | 378 |
| GAREFN、NAREFN | 2000 | 1000 | Wood | 6 | −50 | 4×3 | 1242 |
| GAPILE | 500 | 500 | Steel | 5 | −10 | 3×2 | 270 |
| NAHAND | 500 | 500 | Steel | 6 | −10 | 2×2 | 270 |
| GAWEAP、NAWEAP | 2000 | 1000 | Wood | 4 | −25 | 5×3 | 1242 |
| GAAIRC / AMRADR | 1000 | 600 | Steel | 5 | −50 | 3×2 | 594 |
| GADEPT | 800 | 1200 | Wood | 5 | −25 | 3×3 | 486 |
| NADEPT | 800 | 1200 | Wood | 5 | −20 | 4×3 | 486 |
| NATECH | 2000 | 500 | Wood | 6 | −100 | 3×3 | 1242 |
| NANRCT | 1000 | 1000 | Concrete | 5 | +2000 | 4×4 | 594 |
| NARADR | 1000 | 1000 | Wood | 10 | −50 | 2×2 | 594 |
| GAPILL、NALASR | 500 | 400 | Steel | 7 | 0 | 1×1 | 270 |
| GAWALL、NAWALL | 100 | 300 | Concrete | 1 | 0 | 1×1 | 162 |
| CAOILD | — | 1000 | Steel | 6 | 0 | 2×2 | 地图放置 |

<a id="resources"></a>

### 矿业、入账与供电

盟军矿车容量 20，苏军矿车容量 40。普通矿每份 25，宝石每份 50，两种货物共用车容量。矿厂放置后免费出对应矿车。中立油井首次占领奖励 1000，之后每 100 逻辑帧收入 20。占领收入参考 `src/sim/credit_income.rs`。

尤里矿场由 `YAREFN` 与 `SMIN` 共用五名矿工。每人可携带 4 份，交矿后等待 25 帧，战损补员间隔 500 帧。收放时保留从属关系。详见[尤里矿业原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/economy/mining.ini)。以下泊位和卸矿车型专指盟苏矿车。

- **采集**。对照 `src/sim/miner/miner_system.rs` 的采集阶段，抵达目标矿格后每 19 逻辑帧采一份。路过矿格不采。地图每格初始最多 12 份。采完一格，半载车在曼哈顿距离 6 格内继续找矿，满载或找不到余矿便返厂。搜索从近到远，同格优先当前矿种。出生与交货后允许自动找宝石。普通矿每 660 帧尝试生长、2200 帧尝试扩散，候选率 6%，宝石关闭两项。
- **泊位**。对照 `src/sim/miner/miner_dock.rs`、`src/sim/miner/refinery_dock.rs` 和 `src/app/input/context_order_retail_entry_tests.rs`。CMIN 离入口 50 格以内尝试占位传送，超距先驶近。HARV 地面驶回。选中有货的矿车，指向己方可接收矿厂会显示进入光标，可以提前交货。自动调度使用同一入口的占格与重试，未实现严格先到先服务。入口在矿厂锚点偏移 `(4,1)`，车头朝外，车身用 10 帧倒至 `(3,1)`，逻辑占格留在入口，卸货后向前驶出让出泊位。
- **卸矿**。入口停稳并对正后，服务计时从 0 走到 29。倒车占 10 帧，随后以 `CMON` / `HORV` 替换车身。矿厂 `ggrefnor` / `ngrefnor` 在计时 10 至 29 依次显示 20 帧，最后一帧一次结算。对正沿用 `GroundTravel.TurnRate`，转向耗时另计。倒车只改变画面，仍占入口格。计时与原版的差别见[建筑动画复核](../milestones/m10-5-in-game.md#building-art)。
- **仓灯**。标准美术表的第一档与第三档共用 L3。普通模式使用第一档，载货量显示在矿车上。可选 [Storage](../milestones/m10-02-economy-and-garrisons-acceptance.md) 按每厂 200 份累计，四档依次为 L3、L2、L3、L4。零售盟军缺少 L4 素材，最高保持 L3。停靠和玩家资金不改变仓灯。
- **装甲驻防**。`NATBNK` 占 2×2，造价 400，限一车，伤害与攻击速度倍率 1.3，射程增加 2 格。入位期间禁射。详见[进驻演示和验证边界](../milestones/m10-02-economy-and-garrisons-acceptance.md)。
- **验收**。纯 INI 测试覆盖混装容量、跨格采集、提前交货、泊位竞争、空场离开、阵营隔离和到账时点。三路规则对照在工程师进场后核对 40 单位满载交货，再验证兵营拒绝手动断电、雷达断电与恢复改变电力需求。倒车位移与朝向有客户端测试，实际地图上的坡地、遮挡和转向衔接仍需窗口手测。

工时每 15 帧采样一次。满电倍率为 1，低电按有效供需比限制在 0.5 至 0.8，强制停电取下限。默认工厂按标准包限制手动开关。[可切换工厂覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/switchable-factories.ini)中的手动断电会立即停工。同一所属方按建造厂、兵营、车厂、船厂分组，每多一座已落位且接通的同组设施，剩余工时乘 0.8。已完成工时和已付出厂的开门计时保持不变。雷达要求电力和已放置的空指部或雷达站。机枪碉堡可在低电时射击，哨戒炮虽为零耗电，仍依原版 `Powered=yes` 停火。

## 战斗规则、老兵晋升与局内玩法原语

- **高地与斜坡**：本包不再配置虚构的高差伤害、射程倍率或统一上下坡倍率。零售高差射程是仅对指定抛射体生效、带上限的射程增量；Atomic 的全局倍率表无法准确表达。原版下坡处理还受移动器与速度上限影响，本包现未作等价实现。
- **载具受创与树木**：本包有 11 个实体模板显式挂载 `State_VehicleDamagedSpeed`，在 50% 血量时移速 ×0.75；原版参考实现将该倍率用于 Drive/Ship 的受损移动器（`src/sim/pathfinding/terrain_speed.rs`）。Atomic 的状态覆盖范围与原版各移动器尚未逐项验证。[M9-2 地图对象](../milestones/m09-map-and-naval-acceptance.md#m9-2)中 36 种树及 24 种其他可毁地形沿用 200 生命和木甲，无自动引燃。3 种矿柱单独配置产矿，无生命组件。四组 `HTNK`、`NACNST`、`GAWEAP`、`NAWEAP` 烟雾点粒子仅按零售偏移近似；其他对象也可能有原版烟雾，尚未逐项还原。
- **三阶老兵晋升与 FFA 胜负结算**。受训对象击败合格敌方资产时，以其标准造价乘新兵、老兵、精英各自的 1、2、3 倍累计 `Rank_Experience`。自身标准造价的 3 倍与 6 倍为晋级线。见[经验与武器切换](../../crates/engine-client/tests/yr_core_equivalence/armament.rs)。允许跨级，E1 部署与收起继承经验。友军、树木与中立装饰不给分。可训练的碾压者按接触结算一次，塔、工程师及超时空矿车不挂晋升。开局、同盟和胜负按[两种模式](../milestones/m10-skirmish-acceptance.md#modes)核验，`Economy_NeutralHouse` 不参与。
- **并行生产与集结点**。建筑与防御分别使用 `QueueManager_BuildingQueue` 和 `QueueManager_DefenseQueue`。工厂按默认出口或重设的集结点派发产品。按钮排序由 `SortWeight` 配置。当前生产范围见[名录](skirmish-roster.md#playable-roster)。

<a id="identity"></a>
## 伪装、幻影与识破

M10 收尾 B5 的配置取自[标准化主表及正式扩展](../milestones/m10-skirmish-acceptance.md#sources)。下表源码路径相对 `ra2-decomp`，实战配置见 [YR-Core 身份预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/identity.ini)和[伪装规则](../../crates/engine-client/scenarios/skirmish-pack/rules/identity.ini)。外观只改变观察结果和索敌许可，原实体保留所有权、占位、生命与控制权。

| 行为 | 标准化 INI 与源码 | 实战口径 |
| --- | --- | --- |
| 间谍换装 | `AlliedDisguise`、`SovietDisguise`、`ThirdDisguise`、`MakeupKit`、`Snapshot`。见 `src/techno.cpp:711–721`、`src/bullet.cpp:1004–1007`、`src/infantry.cpp:3789–3836` | 十国间谍按所属阵营默认显示 E1、E2 或 INIT。成功复制可见敌方步兵当时的外观与所属色，目标已有伪装时复制那层外观。立即生效，不造成伤害，冷却 100 帧。目标离场或槽位复用不改变已复制的外观。 |
| 心控与换装 | `SPY` 未声明心控免疫。见 `src/infatype.cpp:159`、`src/techno.cpp:3302`、`src/capturemanager.cpp:146–175` | 间谍保留 `Control_Susceptible` 资格。换装无法阻止具有识破能力的射手在有效距离内施加心控。实战包用 `OnOwnerChanged` 按当前所属方重发默认制服，覆盖接管和归还。 |
| 识破与下令 | `DetectDisguise`、`AttackCursorOnDisguise`。见 `src/techno.cpp:1869–1876,4336–4391`、`src/unit.cpp:5284–5295` | 敌人伪装为友军或无主树木时，普通射手不会主动索敌，仍可手动指定合法目标。第三方眼中的敌对制服仍可引起攻击。ADOG、DOG、YADOG、YDOG、PTROOP、YURI、YAPSYT、NAPSYB 持有 `Disguise_Identify`，仅用于自身已有技能的目标判定，不向其他射手共享，不授予反潜或武器。 |
| 范围侦测 | `NAPSIS` 的 `SensorArray` 与 `SensorsSight` 对应反隐，`DetectDisguise` 与 `DetectDisguiseRange` 对应识破。见 `src/building.cpp:3324–3329,8120–8139,8163–8181`。移动传感器见 `src/foot.cpp:1662–1673,3798–3849` | `NAPSIS` 和 `NAPSIS_OnMap` 在落位、接通且供电正常时分别以 `Vision.Sensors` 和 `Vision.IdentityRadius` 查询。两者均从建筑中心格按距离严格小于 15 格计算。视野仍为 10 格。失电或关机停止探测，重叠区保留其他有效来源。主动技能 `PsychicRevealSpecial` 另行选点，不周期免费揭雾。意图信号独立使用 15 格三维含边界判断，见[行动线与落点](../../crates/engine-client/tests/yr_core_equivalence/identity/signals.rs)。 |
| 幻影坦克 | `DefaultMirageDisguises`、`InfantryBlinkDisguiseTime`、`DisguiseFakeBlinkTime`。见 `src/unit.cpp:3829–3831,5316–5358`、`src/techno.cpp:4986–4991,9401–9418` | 静止时从 TREE01–04 等权选树，移动时显示真身。普通和精英武器开火分别闪现 15 和 5 帧，闪现本身不开放自动索敌。同一表面相邻的敌方地面步兵使其暴露，最后一次接触后维持 20 帧。非致死命中按实际损血量的两倍计暴露帧数，邻接与受伤复用一只可重置计时器，恢复时重抽树形。 |

[武器原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/allied.ini)中，`MirageGun` 和 `MirageGunE` 的基础伤害为 100 / 150，射程 7 / 9，基础间隔 70 / 80 帧。两者都使用 `MirageWH`，按 `InvisibleLow` 直接结算地面命中。普通、老兵和精英对 PCV 实测单发损血 100、110、165，连续两发间隔 70、70、48 帧。精英间隔已计入 `VeteranROF=0.6`。晋升换武器沿用同一个冷却键，击杀当帧仍按实际发射的武器闪现。

**验收边界。** [身份用例](../../crates/engine-client/tests/yr_core_equivalence/identity.rs)、[幻影武器用例](../../crates/engine-client/tests/yr_core_equivalence/mirage.rs)和[潜艇探测用例](../../crates/engine-client/tests/yr_core_equivalence/naval.rs)按观察方检查授权、换装、战斗与舰船跨格识别。行为用例逐帧比较明文、挂载预设、运行包三路哈希。资格清单和剥离后的技能、音效与炮口另做静态绑定检查。伪装光标取 `extenginerules.ini` 的 `Disguise` 首帧 199，`src/mouse.cpp:179–187,572` 中速率为零时停在首帧。换装成功才触发 `soundmd.ini` 的 `SpyAttack`。本批不以这些测试代替窗口手测。己方及同盟稳定显示真身，不复刻原有周期闪烁和个别跳帧检查。幻影武器的上述伤害和射程证据仅覆盖平地，未据此认定高差与遮挡等价。

## 武器与弹头

| 原版武器 | 使用者 | 伤害 | ROF（帧） | 射程（格） | 弹头 | 原版弹体 / Speed |
| --- | --- | ---: | ---: | ---: | --- | --- |
| M60 | E1 | 15 | 20 | 4 | SA | InvisibleLow / 100 |
| Para | E1 部署 | 25 | 15 | 5 | SSA | InvisibleLow / 100 |
| M1Carbine | E2 | 15 | 25 | 4 | SA | InvisibleLow / 100 |
| 105mm | MTNK | 65 | 60 | 5 | AP | Cannon / 40 |
| 120mm | HTNK | 90 | 65 | 5.75 | AP | Cannon / 40 |
| HoverMissile | FV | 25×2 | 50 | 地 6、空 10，最小 1 | HE | AAHeatSeeker2 / 40 |
| FlakTrackGun | HTK 对地 | 25 | 25 | 5 | FlakTWH | FlakTProj / 50 |
| FlakTrackAAGun | HTK 对空 | 35 | 25 | 10 | FlakWH | FlakProj / 100 |
| Vulcan2 | GAPILL | 50 | 26 | 5.5 | SA | InvisibleLow / 100 |
| Vulcan | NALASR | 50 | 26 | 5.5 | SA | InvisibleLow / 100 |
| 20mmRapid | HARV | 30 | 20 | 5.5 | HARVWH | InvisibleLow / 100 |

`Verses` 各列均为百分比，顺序为 None、Flak、Plate、Light、Medium、Heavy、Wood、Steel、Concrete、Special1、Special2。

| 弹头 | None | Flak | Plate | Light | Medium | Heavy | Wood | Steel | Concrete | Special1 | Special2 | 半径（格） | 外沿倍率 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| SA | 100 | 80 | 80 | 50 | 25 | 25 | 75 | 50 | 25 | 100 | 100 | — | — |
| SSA | 100 | 100 | 100 | 60 | 40 | 40 | 75 | 50 | 25 | 100 | 100 | — | — |
| HARVWH | 100 | 80 | 70 | 50 | 20 | 20 | 20 | 15 | 10 | 400 | 100 | — | — |
| AP | 25 | 25 | 15 | 75 | 100 | 100 | 65 | 45 | 60 | 60 | 100 | 0.3 | 0.5 |
| HE | 100 | 100 | 100 | 70 | 70 | 35 | 75 | 40 | 20 | 80 | 100 | 0.5 | 0.5 |
| FlakTWH | 150 | 125 | 100 | 60 | 10 | 10 | 30 | 20 | 10 | 100 | 100 | 1 | 1 |
| FlakWH | 150 | 80 | 50 | 100 | 100 | 20 | 0 | 0 | 0 | 100 | 100 | 1 | 0.1 |

灰熊、犀牛的零售 `Cannon` 和防空履带车对地的 `FlakTProj` 都启用 `Arcing`。两种坦克的 `PrimaryFireFLH` 为 `170,0,100`（标准表 `artmd.ini:826,899`），防空履带车的两套 FLH 为 `65,0,220`，IFV 基础导弹用 `Weapon1FLH=64,48,180`。Atomic 按 256 leptons/格换算并以瞄准方向旋转炮口偏移。原版 `Gravity=6` 换算为每帧每格 `0.0234375`；地面炮弹用距离求解定点弧线，沿用地形碰撞和范围衰减。坦克炮弹以本体 SHP 遮罩绘制地面阴影，对地防空炮沿用原版 `Shadow=no`。导弹使用制导运动，透明的对空防空弹保持直线，M60 和 Vulcan 等即击武器沿用固定 ROF。

发射坐标按 `ra2-decomp` 的 `src/techno.cpp:590–636`、`src/building.cpp:161–164,7452–7475` 核对。固定挂点用 [YRFixedMuzzle](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini) 换算，只有炮管偏移随瞄准方向旋转。Atomic 的自动弧线支持飞行时间倍率、移动目标提前量和陡坎容差。HTK 两套发射点先沿车身移动 −80 lepton，再按瞄准方向叠加 FLH。FV 两发横向交替。散布与地形阻挡采用可调的近似。详见[实测与边界](../milestones/m06-skirmish-acceptance.md)。

<a id="disk"></a>

## 镭射幽浮（DISK）语义与表现差异

**核对基准与路径约定。** 原版配置以[标准化 YR 主表及正式扩展](../milestones/m10-skirmish-acceptance.md#sources)离线解包件 `rulesmd.ini`（`[DISK]` `rulesmd.ini:8700`、`[DiskLaser]` `:24484`、`[DiskDrain]` `:24503`、`[DiskWH]` `:27766`，全局吸取键 `:868–870`）及 `artmd.ini`、`soundmd.ini` 为准；原版源码只核对 `ra2-decomp`（核对提交 `f5139faf`，下文 `src/` 均相对该仓库）。修复前的 Atomic 核查基线为 `3979c44d`，折叠记录中的代码与行号均指该基线，其中 `rules/`、`yr-core/`、`audio/`、`visuals/` 相对 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/)，`sim/` 相对 [engine-sim/src](../../crates/engine-sim/src/)，`window/` 相对 [engine-client/src/window](../../crates/engine-client/src/window/)（正文链接均为仓库相对路径）。词典（《武器系统代码词典 2024》《全局代码解释 2024》）只辅助辨认 `DrainWeapon`、`PenetratesBunker`、低电与吸取键义，结论均以源码调用链和标准 INI 复核。本节与[实战差异总表](skirmish-behavior-audit.md)互链，详细结论只在本节维护。

**操作范围：排除右键。** 原版右键松开只取消目标模式或清空选择（`src/display.cpp:1198–1239` `Mouse_Right_Release`），不承担吸取指令；本节只核对左键攻击令（`Command::Attack`，对应原版 `MISSION_ATTACK`，由 `src/display.cpp:1185` 起及 `src/foot.cpp:4255` 起的左键动作分发进入）与强制攻击（`Command::ForceAttack`，对应 Ctrl 强攻）。

**证据等级与范围。** 本节把三种证据分开标明：
1. **运行时实测**：在测试期间对完整 `skirmish-pack` 明文编译 `Rules` 并在真实 `Sim` 中下发真实命令（`Command::Attack`、`Command::ForceAttack`、`Command::Move`、`Command::Stop`、登车 `Ability_EmbarkCarrier`、电力在线的自然充能铁幕超武）逐帧观察实体、计数、标签、生命、坐标和呈现事件。靶标摆位使用仿真可信入口 `Command::Spawn` 与授权控制命令，未给默认包添加常驻测试单位、调试命令或资源；临时探针源码跑完后已删除，未修改任何 Rust 玩法代码或包内规则。探针结果日志保存在本机未跟踪目录，不作为入库文件引用。
2. **静态核对**：包内 INI、客户端视觉/音频绑定、引擎分支与 `ra2-decomp` 调用链逐行比对。
3. **静态推导（未动态复现）**：只从两端源码分支推出的结论，逐处写明“未动态复现”。

**修复前已有的局部回归**：
- `drain_contact_stops_after_disengagement_and_transfers_only_real_cash`（[field_ops.rs](../../crates/engine-client/tests/yr_core_equivalence/support/field_ops.rs#L7-L75)）用 `Command::Spawn` 把 `DISK` 直接刷在 `NAPOWR` / `NAREFN` 所在格（中心距 0）下 `ForceAttack`，验证贴近吸取的电力标签、出售拒绝、矿厂 30 帧扣款与余额 7 上限；其“脱离”用 `Command::Despawn` 移除飞碟验证，**未测左键远程追击、移动/停止脱离、铁幕或多碟**。
- 语音绑定测试验证了 `DISK` 出厂音 `vflomoe` 和 `Ability_LeechSite` 的 `Order` 事件映射到 `vflosta`（[pack_tests.rs](../../crates/engine-client/src/window/audio/pack_tests.rs#L329-L373)），但未断言远程左键点电厂实际会进入 `Ability_LeechSite` 下令。
- `retail_skirmish_sweeping_laser_rotates_through_acquisition_charge_and_discharge`（[rotor.rs](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/impacts/rotor.rs#L8-L20)）验证激光转台逐帧 `+2048` 转速与蓄能/主束离屏表现，覆盖下面“已对齐基线”中的激光部分。

### L3 修复结果

[三路实战包回归入口](../../crates/engine-client/tests/yr_core_equivalence/skirmish.rs#L9-L10)加载同目录的 `disk.rs`，覆盖明文、挂载预设和运行包。[坠落伤害与到达事件](../../crates/engine-client/tests/yr_core_equivalence/ordnance.rs)、[离屏渲染](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/impacts/rotor.rs)、[低电语音](../../crates/engine-client/src/window/audio/operations_tests.rs)和[循环音](../../crates/engine-client/src/session/audio_output/tests/authority.rs)分别验收。以下各节折叠区保留原版依据与修复前探针，当前行为以各节首段为准。

| 主题 | 自动验收 | 明细 |
| --- | --- | --- |
| 点建筑保持吸取意图 | 已验 · 实体与地格分开处理 | [D1](#disk-select) |
| 超距接令与追击 | 已验 · 可见目标与强攻地格 | [D2](#disk-approach) |
| 铁幕和力场护盾下的吸取 | 已验 · 真实超武施放 | [D3](#disk-shield) |
| 同一接收端只接入一只幽浮 | 已验 · 同帧竞争和接替 | [D4](#disk-multi) |
| 有效供电、生产与低电提示 | 已验 · 生产、停电重叠和 EVA | [D5](#disk-power) |
| 离令、变盟与恢复 | 已验 · L3 快速断吸 | [D6](#disk-release) |
| 穿透有驻车的坦克碉堡 | 已验 · 点碉堡、点格与空碉堡 | [D7](#disk-bunker) |
| 步兵弹头死亡表现 | 已验 · 映射与素材 | [P1](#disk-infdeath) |
| 吸取光环与循环音 | 已验 · 离屏图层与音频生命周期 | [P2](#disk-beam-loop) |
| 可见机体坠落与坠毁声 | 已验 · 50 帧离屏坠落 | [P3](#disk-crash) |
| 落地爆炸与音效 | 已验 · 一次抵达和一次爆炸起音 | [P4](#disk-landing-fx) |

<a id="disk-aligned"></a>

### 已对齐基线（非差异，避免重复立项）

以下为修复前已核对的基线。D1–D7 与 P1–P4 的当前结果见各节首段：

- **主激光周期、伤害矩阵、对空与中断**（运行时实测 + 静态核对）：标准 `[DiskLaser]` `Damage=90, ROF=80, Range=7, LaserDuration=15, Report=FloatingDiscAttack`，`[DiskWH]` `Verses=100%,100%,100%,50%,50%,50%,100%,100%,100%,100%,100%`。Atomic [DiskLaser 与 DiskWH](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L268-L281) 用 `ChargeTime=16` 加 `ApplyHit.Delay=64` 冷却：实测第 1 发在蓄能约 15–16 帧后结算，之后伤害帧严格间隔 **80 帧**（`ApplyHit.Delay` 在结算帧起冷却，非延迟伤害）；孤立 `HTNK`（Heavy 50%）实测 `f=62/142/222` 连续 3 发 `400→355→310→265`（每发 -45），相邻 `1` 格的 `HTNK`（`(31.5,30.5)`）5 发连测（`f=63/143/223/303/383`）主靶 `400→175`、邻靶恒为 `400` 且每发仅 1 条目标 `DamageApplied`（**无溅射或二次命中**）；对 `NAPOWR`（Wood 100%）每发 -90，对 `E1`（None 100%，HP 125）每发 -90 两发致死。`Area_Field7AllHeights`（`Radius=7`、`Filter_AllHeights` 无层限制）与原版 `[InvisibleAll]` `AA=yes, AG=yes` 一致，可对空（实测命中空中 `HIND` 每发 -45）。死亡当帧发出 `Charge { phase: Interrupted }` 中断蓄能，对应原版 `DiskLaserClass` 在 `Owner->IsCrashing` 时立即移除（`src/disklaser.cpp:149–152`）。按项目约定不复刻隐式 `ROF` 随机抖动。`DiskWH` 的 `Verses` 12 项首槽为 Atomic `Armor_Cover(100%)`，后 11 槽与标准 11 护甲槽一一对应。
- **主激光颜色/时长与蓄能汇聚音画**（静态核对 + 既有离屏回归）：主束 [Beam_RimRay](../../crates/engine-client/scenarios/skirmish-pack/visuals/weapons/yuri.ini#L233-L240) 为 `Kind=Laser, InnerColor=D800B8, OuterColor=500058, OuterSpread=000000, Ticks=15`，与原版 `LaserInnerColor=216,0,184`（`0xD8,0,0xB8`）、`LaserOuterColor=80,0,88`（`0x50,0,0x58`）、`LaserOuterSpread=0,0,0`、`LaserDuration=15` 完全一致。蓄能弧 [Visual:DISK](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/yuri.ini#L280-L289) 配 `ChargeArc.DiskLaser=240,8`（半圈 8 步、`interval = 16/8 = 2` 帧），双锋 `side = ±1` 向目标方位 `bearing` 汇聚并在发射时从汇聚边缘点出束（[arcs.rs](../../crates/engine-client/src/window/visuals/cue_effects/arcs.rs#L76-L104) 采样、[cue_effects.rs](../../crates/engine-client/src/window/visuals/cue_effects.rs#L302) 取终点）。原版 `DiskLaserClass::AI`（`src/disklaser.cpp:154–209`）同样每 2 帧推进一次 `Progress`，从背向目标偏移 8 扇区起两对圆周弦段 `ia→ia+1` 与 `ib→ib−1` 相向推进，在第 16 帧（`Progress=8`，`ia==ib`）交汇并从该圆周点射出 `LaserDuration` 主束。两端蓄能 16 帧汇聚节奏与主束时长/配色一致；仅线条造型有细微画法差别（原版直线弦段 `LaserDrawClass` 寿命参数 `8−Progress`，Atomic 为半径 240 的短圆弧段加余晖寿命），不单列为缺陷。转台 `TurretSpinPerTick=2048`（32 帧一周，`disktur.vxl` 独立层）亦有上述离屏回归。
- **激光两声、选择与出厂音资产**（静态核对 + 包内断言）：原版全局 `DiskLaserChargeUp=FloatingDiscChargeUp`（`rulesmd.ini:748`），在 `Progress==0` 播蓄能音（`src/disklaser.cpp:200–201`）；武器 `Report` 经 `src/weapon.cpp:181` 读入 `Weapon->Sound`，在主束射出帧播放（`src/disklaser.cpp:183–187`）。Atomic `[Cue:Charge:DiskLaser]` 绑定 `FloatingDiscChargeUp`（`vfloat1a`，音量 65%）和 `[Cue:Weapon:DiskLaser]` 绑定 `FloatingDiscAttack`（[audio/units.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini#L2109-L2120)），触发时机与素材一致。`FloatingDiscSelect`（`vflos*`）、移动应答 `FloatingDiscMove`、移动循环 `FloatingDiscMoveLoop`、攻击语音 `FloatingDiscAttackCommand` 也已分别绑定（[audio/units.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini#L1979-L2012)，其中 `Attack` 事件在 `:1997–1998`）。
- **军衔、天生回血与基本属性**：`[Entity:DISK]` `Vitality.MaxHP=600`、`Vitality.Armor=Light`、`Vision.Radius=9`、`Statuses=State_Regenerating`（[rules/units/yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini#L200-L213)，对应 `SelfHealing=yes` 的 14 帧周期回血）；`RankProgression.BonusStatus=State_RapidFire` 展开老兵火力/承伤/移速与精英攻速（对应标准 `VeteranAbilities=STRONGER,FIREPOWER,SIGHT,FASTER`、`EliteAbilities=SELF_HEAL,STRONGER,FIREPOWER,ROF` 与 `VeteranROF=0.6`；标准 `VeteranSight=0.0` 使 `SIGHT` 实际无效果）。左/右键指令入口本身区分正常，未见右键专属吸取逻辑。
- **13 项可吸取名单与分配**（静态核对）：包内 `Weapon_Drainable` 授予的 13 个建筑与标准 `Drainable=yes` 名单完全一致：`GAPOWR, GAREFN, NASAM, ATESLA, GTGCAN, NAPOWR, NAREFN, NANRCT, NAFLAK, TESLA, YAPOWR, YAGGUN, YAPSYT`（注意 `YAREFN` 不可吸，`YAPSYT` 是心灵控制塔 `MultipleMindControlTower` 而非 `NAPSIS`）。分配上 4 个电厂挂 `Weapon_TapPower`、2 个固定矿厂挂 `Weapon_TapReserve`、其余 7 个武器/控制建筑挂 `Weapon_TapWeapon`。
- **矿厂吸钱节拍、金额与多源去重**（运行时实测 + 既有回归）：标准全局 `DrainMoneyFrameDelay=30`、`DrainMoneyAmount=30`（`rulesmd.ini:868–869`），原版在全局 `Frame % 30 == 0` 扣 `min(30, 可用资金)` 并转给吸取方 House（`src/techno.cpp:2456–2463`）。Atomic [Weapon_TapReserve](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L349-L352) 用 `Cond_FramePhase(30,0)` 与 `Weapon_CanDebit`（1 帧 `State_ReserveTap` 去重，`:332–338`）实现：实测 90 帧扣款精确发生在全局相位 `90/120/150`、共扣 `90`，余额 `7` 时只吸 `7` 并全额入账吸取方，两只 DISK 同吸同一矿厂也不翻倍。细微静态差别：Atomic 事件挂在 `OnCounterChanged(Weapon_DrainContact)` 上，要求该全局相位帧恰好有一次接触脉冲；连续吸取每帧均有脉冲故结果一致，断续脉冲漏相位属边界情形（未单独构造复现）。
- **被吸建筑禁售、维修与武器塔停火**（运行时实测 + 静态核对）：原版被吸建筑因 `IsBeingDrained()` 在 `Can_Demolish`（`src/building.cpp:4129–4134`）拒绝出售，维修入口不查该标记，所有建筑 `Can_Fire`（`src/building.cpp:3775`）直接返回 `FIRE_ILLEGAL`。Atomic `Structure_Sell` 带 `Weapon_FreeOfTap`（即 `Not(State_TapActive)`，[yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L319-L324)，每次吸取提交刷新 `Duration=2` 的 `State_TapActive`）：实测吸取中出售被拒、归属不变，维修不受禁（与原版一致）。对被吸武器/心控建筑，`Weapon_TapWeapon` 施加 `State_WeaponTap`（`Duration=2`、`Modifiers=AttackSpeed(0)`，`:327–329,346–348`），`AttackSpeed(0)` 使自动/手动选武器在 `rate == 0` 时判停用（[combat/weapons/selection.rs](../../crates/engine-sim/src/combat/weapons/selection.rs#L37) 与 [targeting/selection.rs](../../crates/engine-sim/src/combat/weapons/targeting/selection.rs#L210-L213)）；同时 `Weapon_Tapped` 并入 `Power_Disconnected`（[rules/power.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/power.ini#L17-L22)）。实测近距吸取 `TESLA` 的 240 帧窗口内 `tapStatusFrames=240` 持续成立，另一 150 帧对照窗口中吸取期 `TESLA` `WeaponFired=0`、靶车 0 损血，撤开后恢复开火——停火效果与原版一致（实现路径不同）。
- **吸取下的电网断网与心控断链方向**（静态核对）：原版全阵营低电会使耗电建筑离线（见 D5），心控塔离线或被吸绑定各自 `CaptureManager` 时调用 `FreeAll()` 释放链接（`src/building.cpp:7857–7858`、`src/techno.cpp:9814–9816`）。Atomic 通过 `Match_HasPower` 关闭雷达、多数超武和含该条件的防御武器，并经 `Control_NotPowered` 触发 `Control_DropLinks` 释放控制链接。生产与电力反馈的复验见 [D5](#disk-power)。

<a id="disk-select"></a>

### D1 · 点建筑保持吸取意图

左键或强攻指定敌方可吸取建筑时，[武器选择](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini)按接收端标签排除主激光。获取与保持都用实际占格中心，基础接触半径为 0.25 格。场景在 3×2 电厂两侧下令，均建立连接，电厂 HP 不变。强攻地格保留地面激光打击，不通过地格反查隐藏实体。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：部分（差异，运行时实测 + 静态代码核对）**

- **原版链**：
  - `What_Weapon_Should_I_Use`（`src/techno.cpp:426–428`）只要副武器 `DrainWeapon` 且目标 `TClass->Drainable`、自身 `DrainTarget == NULL`、目标非盟友，**无论距离多远、也无论目标是否正被别的飞碟吸取，都优先返回副武器 `DiskDrain`**。未吸上时不会自动拿主激光 `DiskLaser` 替代射击可吸取建筑。
  - `Can_Fire` 再做硬校验：目标是当前 `DrainTarget` 时禁主武器（`src/techno.cpp:3079`）；`DrainWeapon` 要求目标 `Drainable` 且目标 `DrainingMe == NULL`（未被吸），否则 `FIRE_ILLEGAL`（`:3132–3138`）；射程检查走 `In_Range`（`[DiskDrain]` `Range=1.5`、`CellRangefinding=yes`，`rulesmd.ini:24503–24516`）。
  - `Fire_At` 的 `DrainWeapon` 分支（`src/techno.cpp:3772–3783`）校验 `Drainable`（`FUN_0070FED0` 只返回 `TClass->Drainable`，`src/techno.cpp:9853`）后调 `FUN_0070FD70` 并 `Assign_Target(NULL); return(NULL);`——**不生成子弹、不播 `DiskDrain` 的 `Report=KirovAttack`**（未动态复现，源码提前 `return` 推导；词典《武器系统代码词典 2024》亦记“该类型武器将不会实际发射”）。
  - 真正建立吸取的 `FUN_0070FD70`（`src/techno.cpp:9808–9825`）要求 **`Get_Cell_Ptr()->Cell_Building() == building`（飞碟当前所在格属于目标建筑的占格）** 才写入 `building->DrainingMe = this`、`DrainTarget = building`、置 `House->RecalcPower = true`、清理心控并挂 `DISKRAY` 动画。因此原版的接近目标是**飞到目标建筑格内**，不是靠站在 1.5 格半径圈外隔空吸。
- **Atomic 配置与选择代码**：
  - `DISK` `Abilities=Ability_LeechSite,DiskLaser`（[rules/units/yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini#L213)）。`Ability_LeechSite` 排首位，`TriggerMode=Active, Cooldown=1, SearchArea=Area_PowerPort`，**自身没有 `SelectCondition`**，效果为给目标 `Weapon_DrainContact` +1 与 `State_TapActive`（[rules/weapons/yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L310-L318)）。`Area_PowerPort` `Radius=1.5`，`Filter_PowerPort` 要求敌方 `Weapon_Drainable, Combat_Unit` 且 `Superweapon_Unshielded`（`:306–312`）。
  - `DiskLaser` `SelectCondition=Weapon_UseDiskLaser = Not(Weapon_CanTap)`，而 `Weapon_CanTap = All(Weapon_DrainTarget, Weapon_WithinTap)`：`Weapon_DrainTarget` 只查目标 `Weapon_Drainable` 标签，`Weapon_WithinTap` 为 `Cond_ValueGTE(1.5, Distance(Self, Target))`（[:298–305](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L298-L305)）——这里量的是实体 `Position` 间距。
  - 实际命令选武器走 `select_forced_weapon`（[targeting/selection.rs](../../crates/engine-sim/src/combat/weapons/targeting/selection.rs#L184)）：按 `entity.abilities` 顺序找第一个通过 `weapon_target_matches`（含 `SelectCondition`、冷却和 `require_range=true` 射程检查，[targeting.rs](../../crates/engine-sim/src/combat/weapons/targeting.rs#L299-L302)）的武器。`Area_PowerPort` 的射程/命中检查走 `weapon_area_contact_pose`（[:226–236](../../crates/engine-sim/src/combat/weapons/targeting.rs#L226-L236)），即对多格建筑**逐个占格中心**求到飞碟的距离是否 `<= 1.5`。因此只要占格接触圆命中就直接选 `Ability_LeechSite`，`Weapon_WithinTap` 根本不参与；接触圆外才轮到 `DiskLaser`（中心距 >1.5 时 `Weapon_UseDiskLaser` 为 true）并射击。
- **运行时实测（`NAPOWR` `Footprint=Rect(3,2)`、`Position=(30.5,30.5)`，双向扫描 150 帧）**：`Command::Attack` 与 `Command::ForceAttack` 每一行结果完全相同，`moved` 全部为 `0.000`（原地不动）。

  | 相对建筑 `Position` 的方向与中心距 | 150 帧 `Weapon_DrainContact` 增量 | 150 帧激光发射数 | 电厂损血（HP） | 表现行为 |
  | --- | ---: | ---: | ---: | --- |
  | `+x` 侧 `0.0, 1.0, 1.5` | +150 | 0 | 0 | 纯吸取 |
  | `+x` 侧 `2.0, 2.5, 3.0, 3.5` | +150 | 0 | 0 | 纯吸取（此时中心距已 >1.5，`Weapon_WithinTap` 为 false，但被 `Ability_LeechSite` 优先短路） |
  | `+x` 侧 `4.0, 5.0, 6.0, 6.8, 7.5` | 0 | 2 | 180（每发 90） | 纯激光射击，不吸取（`+x` 最远占格中心在 `Position + 2.0` 处，激光触格距离仍 ≤7） |
  | `-x` 侧 `0.0, 1.0, 1.5` | +150 | 0 | 0 | 纯吸取 |
  | `-x` 侧 `2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 6.8` | 0 | 2 | 180（每发 90） | 纯激光射击，不吸取 |
  | `-x` 侧 `7.5` | 0 | 0 | 0 | 超出 `-x` 侧激光有效距离（`-x` 最左占格中心即 `Position`），原地不动 |

- **差异归纳与影响**：
  1. **吸取窗口偏离名义 1.5 中心距且左右差出 2 格**：`Position` 落在 `3×2` footprint 左上锚点格中心而非几何中心，接触圆以占格中心计距，导致对同一座电厂 `-x` 侧中心距 `1.5` 能吸、`2.0` 就改射激光，而 `+x` 侧 `3.5` 还在吸、`4.0` 才改射激光（左切换边界在 `(1.5, 2.0)`、右切换边界在 `(3.5, 4.0)`，两侧相差约 2 格）。原版以“所在格属于建筑占格”判定绑定，不存在这种左右不对称的中心距窗口。
  2. **吸取稍偏就改打坏电厂**：玩家左键点敌方电厂本意吸电/吸血，若飞碟停的位置稍偏一侧（如 `-x` 侧 2 格），两端选武器逻辑让它直接射主激光掉电厂血，而不是像原版那样继续只选吸取武器；配置里的 `Weapon_WithinTap`（≤1.5 中心距关激光）没有成为真实的吸取/激光分界。

</details>

<a id="disk-approach"></a>

### D2 · 超距接令与追击

[悬停航点引导](../../crates/engine-sim/src/motion/air_flight/step.rs)复用 `AttackMove.Pursue`、现有武器匹配与工作量预算。显式攻击逐帧复核观察权限与目标资格，向最近占格或命令指定的地格、表面靠近，射程满足即停。固定翼、服务飞行和攻击航线保持原引导。实测有侦察视野时可从十格外接近电厂吸取，也能接近步兵碉堡并开火。无视野时拒绝实体命令。[纯 INI 飞行回归](../../crates/engine-sim/tests/vector_flight/air_flight.rs)同时验证关闭追击、到达射程和装填停留。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：未对齐（运行时实测 + 静态代码核对）**

- **原版链**：左键点敌方 `Drainable` 建筑后，`What_Weapon_Should_I_Use` 选副武器 `DiskDrain`；`UnitClass::Approach_Target`（`src/unit.cpp:3868–3875`）遇到 `BalloonHover` 且选中武器弹体 `Bullet->Vertical`（`[DiskDrain]` `Projectile=InvisibleVertical`，`[InvisibleVertical]` `Vertical=yes`，`rulesmd.ini:24509,25611` 起）直接 `Assign_Destination(TarCom, true)` **导航到目标所在位置**，飞抵后在建筑格内建立吸取。对普通非吸取目标也走 `Approach_Target` 接近到所选武器射程（`DiskLaser` `Range=7`）。
- **Atomic 代码根因**：
  - `assign_weapon_target`（[orders.rs](../../crates/engine-sim/src/combat/weapons/orders.rs#L308-L318)）记录 `force_attack` 后调用 `force_movement_start`。
  - `force_movement_start`（[motion/movement/combat.rs](../../crates/engine-sim/src/motion/movement/combat.rs#L291-L311)）先调 `start_ordered_flight`，随后在非地面 locomotor 分支直接 `return`（`combat.rs:308–311`）。DISK 的 `Motion_LiftDISK` 为飞行/悬浮运动器（`rules/units/yuri.ini:208`），走不到后面的地面追击 `ForceHold` 航点逻辑。
  - `start_ordered_flight`（[motion/movement/air.rs](../../crates/engine-sim/src/motion/movement/air.rs#L62-L67)）只处理取消地面 override、无航点悬停保持与起飞 profile，**不根据攻击目标生成飞行目的地或追击航路**；`Ability_LeechSite` 也没有配置接近移动效果。结果：`Attack` 与 `ForceAttack` 对飞行单位只设置武器目标，不驱动追击移动。
- **运行时实测**：飞碟在 `(20.5,30.5)`、距 `NAPOWR` 中心 `10.00` 格（激光射程外）时，分别下发左键攻击对应的 `Command::Attack`、`ForceAttack` 实体目标、`ForceAttack` 目标所在格三种命令：420 帧内（每 30 帧采样至 420）飞碟位置恒为 `(20.5,30.5)`、距离恒为 `10.000`，`Weapon_DrainContact=0`、`tappedPlant=false`、目标 HP 不变、激光 0 发。中心距在 D1 激光窗口（如 `+x` 4.0–7.5 或 `-x` 2.0–6.8）内则原地射激光（`moved=0.000`）。对非 `Drainable` 超距地面目标，左键点攻也走同一 `force_movement_start` 非地面提前返回分支（代码路径同源，本条实测对象为 `NAPOWR`）。
- **附带语音触发时机差异**：原版 `Response_Attack`（`src/techno.cpp:7158–7184`）在下令应答阶段按 `What_Weapon_Should_I_Use(target)==1` 选择副武器语音 `VoiceSecondaryWeaponAttack`（标准 `DISK` 该项与精英项均为 `FloatingDiscSteal`），**在远程刚下令飞过去时就播吸取语音**；Atomic 把 `FloatingDiscSteal` 绑在 `[Event:Order:Ability_LeechSite]`（[audio/units.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini#L2372-L2373)）上，只有 `Ability_LeechSite` 实际进入下令链路才触发。由于超距时 `Ability_LeechSite` 不在接触圆内不会成为被选武器，远程左键点电厂不会触发这条吸取语音（超距实际播哪条攻击/静默由客户端 `Attack` 事件路由决定，本条只断言不触发 `Ability_LeechSite` 的 `Order` 音）。

</details>

<a id="disk-shield"></a>

### D3 · 铁幕和力场护盾下的吸取

吸取只检查敌对关系、接收端和占用状态，不经过伤害免疫筛选。分别施放 `IronCurtainSpecial` 和 `ForceShieldSpecial` 后，在无敌持续期内对电厂下令，均收到接触脉冲且 HP 不变。伤害减免按现有护盾处理。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：未对齐（真实铁幕超武施放的运行时实测 + 静态代码核对）**

- **原版链**：
  - 吸取资格 `FUN_0070FED0`（`src/techno.cpp:9853`）只检查 `TClass->Drainable`；`Fire_At` 吸取分支（`:3772–3783`）与绑定函数 `FUN_0070FD70`（`:9808–9825`）均**不检查铁幕或力场护盾**。
  - `Can_Fire` 中唯一针对铁幕的拦截在 `src/techno.cpp:3106`：`if (!House->IsHuman && techno->IsIronCurtained()) return FIRE_ILLEGAL;`——**只对 AI（非人类玩家）生效**。因此原版**人类玩家的飞碟可以正常吸取铁幕中的电厂、武器塔、矿厂与心控塔**（经典反制：用飞碟废掉铁幕下的电力、防御火力或心控链接；只有 AI 飞碟不会主动对铁幕目标开火/吸取）。
  - 若改用激光直接打中铁幕建筑，铁幕本身提供伤害免疫（掉血 0）。
- **Atomic 配置**：
  - `Filter_PowerPort` 带 `Condition=Superweapon_Unshielded`（`rules/weapons/yuri.ini:309`）。`Superweapon_Unshielded = Not(Superweapon_ProtectedTarget)`，而 `Superweapon_ProtectedTarget = Any(Superweapon_CurtainedTarget, Superweapon_BarrierTarget)`（[rules/superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini#L276-L283)），分别判目标有 `State_IronCurtain` 或 `State_ForceShield`。所以**铁幕和力场护盾中的目标一律不可被吸取，人类玩家同样被禁**，砍掉了人类飞碟克制铁幕的核心战术。
  - 死区成因：`Weapon_CanTap = All(Weapon_DrainTarget, Weapon_WithinTap)` 只看 `Weapon_Drainable` 标签和中心距 `<=1.5`，**不查 `Superweapon_Unshielded`**（`rules/weapons/yuri.ini:298–305`）。目标套铁幕/护盾且中心距 `<=1.5` 时，`Ability_LeechSite` 被 `Filter_PowerPort` 拒绝，而 `DiskLaser` 的 `Weapon_UseDiskLaser` 又因 `Weapon_CanTap` 为 true 而关闭——两个都不选。
- **运行时实测（`NAIRON` 供电在线自然充电 `4480` 帧充满库存后真实施放铁幕超武，目标 `NAPOWR` 确认 `State_IronCurtain` 从开始到结束均为 true）**：

  | 场景（距电厂中心距离） | 指令 | 窗口内激光发射数 | 电厂损血 | `Weapon_DrainContact` 增量 | 结果 |
  | --- | --- | ---: | ---: | ---: | --- |
  | 铁幕电厂近旁（`1.00`） | 左键 `Attack` | 0 | 0 | 0 | **死区：不吸也不射** |
  | 铁幕电厂近旁（`1.00`） | `ForceAttack` | 0 | 0 | 0 | **死区：不吸也不射** |
  | 铁幕电厂远侧（`5.00`） | 左键 `Attack` | 2 | 0（铁幕免疫生效） | 0 | 射激光但打不掉血、也不吸 |
  | 铁幕电厂远侧（`5.00`） | `ForceAttack` | 2 | 0（铁幕免疫生效） | 0 | 射激光但打不掉血、也不吸 |

- **影响**：铁幕下的经济/防御不再能被人类飞碟压制；且玩家指挥飞碟贴近铁幕建筑（1 格多中心距）时会看到飞碟悬停发呆、既不吸电也不发射激光。

</details>

<a id="disk-multi"></a>

### D4 · 同一接收端只接入一只幽浮

首个提交者用 `State_TapActive` 占用接收端，`Sustain.Area` 独立复验距离、身份和敌对关系。`OnSustain` 每帧刷新接触。两只同时点同一矿厂，前 10 帧只有 10 个脉冲，后 60 帧收支各 60。第一只停止后，仍持令的另一只可接替。无需另建锁表。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：未对齐（运行时实测 + 静态代码核对）**

- **原版**：目标上的吸取绑定 `DrainingMe` 是单指针。`Can_Fire`（`src/techno.cpp:3132`）在目标已有 `DrainingMe` 时对 `DiskDrain` 返回 `FIRE_ILLEGAL`，拒绝第二个飞碟建立吸取绑定。注意 `What_Weapon_Should_I_Use`（`:426`）本身不查目标 `DrainingMe`，第二只仍会把武器选成 `DiskDrain`，随后卡在 `Can_Fire` 拒绝处（该现场行为由上述源码分支推导，未动态复现）；总之原版同一建筑同一时刻只有一个吸取者。
- **Atomic**：无单吸取者绑定状态，`Ability_LeechSite` 各飞碟独立以 `Cooldown=1` 提交。实测两只 DISK 先后对同一 `NAPOWR` 下发 `ForceAttack`：第一只单独吸 30 帧 `Weapon_DrainContact` 增加 `+30`，加入第二只后的 30 帧增加 **`+60`**。
- **影响与范围边界**：电力与武器塔效果由布尔状态/标签刷新（`State_PowerTap` / `State_WeaponTap` / `Weapon_TappedPlant`），两只同时吸和一只持续吸在“是否停电网/停火”的最终布尔结果上等价；矿厂扣款因 `State_ReserveTap` 同帧去重也不翻倍（仍为每 30 帧 30）。差异体现在：第一，接触计数 `Weapon_DrainContact` 的变化频率随同时吸取飞碟数量翻倍（任何按该计数频率工作的机制都会加速）；第二，多出的飞碟不会像原版第二只那样因目标已被吸取而吸不上，而是同时参与吸取并各自维持状态。

</details>

<a id="disk-power"></a>

### D5 · 有效供电、生产与低电提示

[电网](../../crates/engine-client/scenarios/skirmish-pack/rules/common.ini)保留装机供电量，`Match_GridOutage` 汇总被吸电厂数和一个可刷新的限时停电来源。断电时有效供电归零，雷达、超武、防御、生产和电力柱采用同一断电条件。[低电 EVA](../../crates/engine-client/src/window/audio.rs)与电力柱共用供需计算。单兵营训练 E1 的生产倍率降到 0.5，断吸后按原有 15 帧周期刷新。双电厂同时被吸时，移除一座仍维持断网，最后一条连接释放后恢复。力场护盾的 1000 帧停电到期时，仍在吸取的电厂继续断网。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：未对齐（运行时实测计数器 + 静态配置/客户端代码核对）**

- **原版电力与低电后果链**：
  - `HouseClass::Recalc_Power_Drain`（`src/house.cpp:6583–6618`）只要存在 `IsBeingDrained() && Power_Output() > 0` 的建筑就置 `drained=true`，然后 `if (PowerBlackoutTimer != 0 || IsBeingDrained) Power = 0;`——**把全阵营供电输出 `Power` 直接归零**（不只是扣掉被吸电厂的 150 发电量；词典《武器系统代码词典 2024》同样记“如果目标为电厂则该所属方整个基地的电力全部停掉”）。解除吸取时 `Stop_Drain`（`src/techno.cpp:6418–6432`）删动画、清 `DrainingMe`/`DrainTarget` 并立即置 `RecalcPower=true`。
  - `Power=0` 使 `Power_Fraction()=0 < 1`，连锁产生：
    - **生产减速**：`Time_To_Build`（`src/techno.cpp:840–854`）在 `power=0` 时把生产速度倍率压到 `MinLowPowerProductionSpeed`（标准 `.5`，`rulesmd.ini:380–382` 另含 `MaxLowPowerProductionSpeed=.8`、`LowPowerPenaltyModifier=1`）——**建造耗时翻倍、速度减半**。
    - **雷达关闭**：`Recalc_Radar_Availability`（`src/house.cpp:6624–6640`）要求 `Power_Fraction() >= 1.0`。
    - **耗电建筑离线**：`IsPowerOnline`（`src/building.cpp:8085–8089`）在 `Power_Fraction()<1`（及 `PoweredSpecial` 受 `IsBeingDrained` 影响）下离线；心控塔离线分支释放链接（`src/building.cpp:7857–7858`）。
    - **超武停用**：`was_low_power != (Power_Fraction()<1.0)` 触发 `Update_Present_Super_Weapons()` 更新侧栏超武可用性。
    - **HUD 电力条与低电 EVA/文字**：电力条按 `Power_Output()` 计算显示（`src/power.cpp:181,200`），`Power=0` 时归零/变红；`HouseClass` 周期逻辑在 `Power_Fraction()<1.0` 且有基地建筑时播放 `EVA_LowPower` 并显示 `TXT_LOW_POWER`（`src/house.cpp:1232–1244`）。
- **Atomic 电力链与实测**：
  - `Weapon_TapPower`（[rules/weapons/yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L339-L345)）在收到 `Weapon_DrainContact` 脉冲且 `Power_Output >= 1` 时施加 `State_PowerTap`（`Duration=2`）并置 `Weapon_TappedPlant=true`，过期事件 `Weapon_TapExpired` 撤标签。**全程不修改 `Power_Supply` 计数器，也不走扣减负载的 `Power_Disconnect` 事件**（后者只由手动 `Power_Switch` 触发并施加 `State_Offline` 等，[rules/power.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/power.ini#L48-L55)）。实测吸取 `NAPOWR` 全程 `Power_Supply` 恒为 **`150`**、`Power_Demand` 不变（`Move` 脱离前后也均为 `150`）。
  - 断网链：`Weapon_TappedPlant` → `Weapon_NoTappedPlant`（`Not(Cond_OwnerHasEntityWithTag(Weapon_TappedPlant))`，`rules/weapons/yuri.ini:294–297`）使 `Match_GridConnected = All(Match_NoBlackout, Weapon_NoTappedPlant)` 变 false（[rules/common.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/common.ini#L36-L39)）→ **`Match_HasPower = All(Match_GridConnected, Match_GridBalanced)` 整个 House 变 false**（[:45–48](../../crates/engine-client/scenarios/skirmish-pack/rules/common.ini#L45-L48)）。只吸住 1 个发电建筑就能让整个 House 的 `Match_HasPower` 变 false，在“按全阵营断网”这一点方向与原版相似。
- **`Match_HasPower` 已接管的下游（这部分与原版低电方向一致）**：
  - 雷达：`Match_RadarAvailable`（[rules/common.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/common.ini#L51-L52)）包含 `Match_HasPower` → 雷达不可用。
  - 超武：[rules/superweapons.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) 中力场护盾、铁幕、超时空传送、基因突变器、心灵控制器、闪电风暴、核弹等超武的 `SelectCondition` 与 `StartCondition` 均含 `Match_HasPower`（如 `:26–27,118–119,262–263,366–367,481–482,564–565,643,647`）→ 拒绝施放/不可选。
  - 武器：棱镜塔武器 `SelectCondition=Power_Connected,Match_HasPower`（[rules/defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini#L41)）、盟军防御武器（[rules/weapons/allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/allied.ini#L31)，及 `:67`）、磁暴塔武器（[rules/weapons/soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/soviet.ini#L29)）、盖特机炮全阶段（[rules/weapons/yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L166-L256)）以及心控塔武器（[rules/weapons/control.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini#L277)）都带 `Match_HasPower`，吸电断网期间停火；棱镜塔另有多塔充电旁路（[rules/defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini#L20-L22) `Defense_CurrentFromOne/Two`）。被吸武器塔本身另由上文一致项所述 `State_WeaponTap` 直接停火。
  - 心灵控制链接：`Control_NotPowered = Not(Match_HasPower)` 并入 `Control_LinkDisabled`，由 `Control_DropLinks` 每 1 帧周期 `Eff_ReleaseOwners(Self)` 释放（[rules/weapons/control.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini#L50-L57)）。由于原版低电 `Power=0` 同样使耗电心控塔离线并 `FreeAll()`，**断链方向本身一致，不计为差异**；实现差别仅在 Atomic 用每帧轮询释放，原版在离线状态转换/绑定/销毁分支一次性释放。
- **真正的差异（未接管的下游）**：
  1. **生产速度不降**：`YRPowerPenalty` 的生产速率表达式 `YRPowerPenalty_DefineProductionRate`（[yr-core/rules/power.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/power.ini#L29-L33)）只看 `Counter(OwnerHouse, Match_GridOutage)`（≥1 给 `0.5`）和 `Power_Supply` 与 `Power_Demand` 的比值（夹在 `0.5`–`0.8`），**不检查 `Match_HasPower` 或 `Weapon_TappedPlant`**。吸取电厂时 `Power_Supply` 与 `Match_GridOutage` 都不变，因此**生产 `BuildSpeed` 保持满速，不触发原版的 0.5 倍速/耗时翻倍**（`State_Offline` 的 `BuildSpeed(0)` 只在手动关机 `Power_Switch` 时施加，吸取不会触发）。
  2. **HUD 电力条不降、低电 EVA 与文字不触发**：HUD 电力条绑定 `Supply=Power_Supply` / `Demand=Power_Demand`（[ui-yr-classic.ini](../../crates/engine-client/src/window/hud/ui-yr-classic.ini#L339-L340)）；客户端低电音判定 `low_power`（[window/audio.rs](../../crates/engine-client/src/window/audio.rs#L546-L555)）同样只判 `power_supply < power_demand`，不读 `Match_HasPower`。吸取时 `Power_Supply` 不变 → **电力条维持原格数/颜色，也不播放已配置的 `LowPower` EVA（尤里 `cyur053`，见[EVA 播报对照](#eva)）**。玩家盯着电力表、听着基地 EVA 完全察觉不到正在被吸电，只能从雷达/超武/部分防御突然失效来推断——这是明显的局内反馈差异。

</details>

<a id="disk-release"></a>

### D6 · 离令、变盟与恢复

移动、停止、失去发射者或目标、敌对关系失效都会中止持续技能。保留两帧状态到期清理，避免额外的旧版轮询延迟。三方对局中先确认外交命令生效，随后 60 帧无新增吸取脉冲。易主时仍由 `Weapon_BreakDrain` 清理接收端。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：部分（离令/停止脱离已运行时实测；变盟差异仅静态核对）**

- **原版绑定与解除链**：
  - 吸取建立后是持续的 `DrainTarget`/`DrainingMe` 指针绑定，不需要每帧重新命中建筑；原版也不要求每帧重新开火来维持吸取。
  - 解除路径：
    - **离开建筑格**：`UnitClass` AI（`src/unit.cpp:334–343`）只在 **`::Frame % 16 == 2`** 的全局相位检查 `Get_Cell_Ptr()->Cell_Building() != DrainTarget`，成立才调 `Stop_Drain`（`FUN_0070FE50`）。因此飞碟离开建筑占格后需等 **0–15 帧** 的全局相位窗口才解除（`DrainAnim != NULL && DrainTarget == NULL` 时有同处兜底清理）。`Stop_Drain`（`src/techno.cpp:6418–6432`）删 `DrainAnim`（停循环音）、清双方指针并置 `RecalcPower=true`，电力在下一次重算恢复。
    - **变盟**：House AI（`src/techno.cpp:2464–2476`）**每帧**检查 `DrainTarget != NULL && DrainTarget->House->Is_Ally(this)`，一旦原目标所属 House 变成自己的盟友立即解除并 `RecalcPower`。
    - **死亡/目标失效分离**：死亡（`src/techno.cpp:5002`）及 `Detach` 分离（`:6466–6468,6477–6480`）等处调用 `Stop_Drain`。
  - 注：原版 `S` 键停止对应 `Do_MISSION_STOP`（`src/mission.cpp:143–146` 返回任务号），本次在 decomp 未追到消费端显式解吸调用，**不把“原版按 S 立即解吸”写成断言**。
- **Atomic 机制与实测**：
  - Atomic 没有跨帧的 `DrainTarget` 对象，靠飞碟每帧脉冲提交刷新目标侧 `Duration=2` 的状态/标签。只要飞碟停止提交吸取，后续最多 2 帧内状态到期并撤掉 `Weapon_TappedPlant`（`Move` 或 `Stop` 命令同时立即取消后续吸取）。
  - 实测对已建立吸取的 DISK 下发 `Command::Stop`：`+1f` 起 `Weapon_DrainContact` 不再增长（`contact=31` 保持不变），`+1f` 采样时 `Weapon_TappedPlant`（`tp`）、`State_TapActive`（`TapActive`）、`State_PowerTap`（`PowerTap`）均已为 false（60 帧内 `contact` 增量为 `0`）。下发 `Command::Move`（远处格）同样在 `+1f` 三项全部变 false，飞碟立即按约 `0.0625` 格/帧飞离（`Move` 后 `Power_Supply` 仍为 `150`，即恢复与否取决于 `Match_HasPower` 的 `Weapon_TappedPlant` 撤除而非电力计数变化）。
  - 与原版对比：Atomic 停止吸取**不要求先离开建筑占格**、也没有 16 帧相位等待（原版离开建筑格后要等 `Frame%16==2` 相位，0–15 帧后才进入 `Stop_Drain` 解除）；同时由于吸取本身不要求在建筑格内（D1），“在接触圈内悬停但已下新目标指令”时 Atomic 立即停吸，原版只要飞碟还没离开该建筑格且未触发其它解绑就仍在 `DrainTarget` 状态。玩家能感到 Atomic 停手/移开后断吸更快、更干脆，但和原版悬停脱离规则不同。
- **变盟触发事件模型差异（静态核对，未动态复现）**：原版按 **House 间外交关系 `Is_Ally`** 每帧检查；Atomic `Weapon_BreakDrain`（[rules/weapons/yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L353-L355)）只监听 **`OnOwnerChanged`**（实体归属易主/被占领）来清 `Weapon_TappedPlant` 和各吸取状态。若只是外交关系变为盟友而建筑 Owner 不变，理论上不会触发 `OnOwnerChanged` 清理。不过 Atomic 当前 `can_change_alliance` 对加入现有对抗同盟组有限制（探针中以 `SetAlliance` 尝试并入活跃同盟组被拒绝，模拟器提示须保持对抗关系），因此**未将“变盟后继续吸盟友电厂”列为实测缺陷**，仅记录上述静态触发条件差异。

</details>

<a id="disk-bunker"></a>

### D7 · 穿透有驻车的坦克碉堡

[坦克碉堡](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini)仅在有乘员且命中弹头为 `DiskWH` 时免去本体伤害。点建筑时按装甲驻车标签访问舱位，强攻地格按落点承载面筛选碉堡，两者共用 `DiskLaser_Hit`。实测 FV 单次扣 45，碉堡扣 0。空坦克碉堡和驻有动员兵的普通战斗碉堡各扣 90，动员兵不掉血。无需向玩家公开车内实体句柄。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：未对齐（运行时实测 + 静态代码核对）**

- **原版语义（按 `ra2-decomp` 逐行核对，`Take_Damage` `src/techno.cpp:4905–4915`）**：
  - 标准 `[DiskWH]` `PenetratesBunker=yes`（`rulesmd.ini:27771`，行内注释 `If shot at a bunkered tank, no means the bunker gets the damage, yes means the unit does`；词典亦记为“是否能直接伤害坦克碉堡内的坦克，实际上是更换了杀伤计算顺序”）。
  - `BunkerLinkedItem` 是碉堡建筑与乘员的双向指针（`src/building.cpp:9299–9300`），坦克碉堡内乘员仍在碉堡所在格。`Take_Damage` 在 `!forced`（普通武器伤害，如激光爆点经 `Explosion_Damage` 走 `forced=false`）时：
    - 受伤者是建筑（`RTTI_BUILDING`，即碉堡本体）且 `warhead->PenetratesBunker` → **`damage = 0` 直接返回 `RESULT_NONE`**（穿透弹头对链接中的碉堡建筑本体免伤）；
    - 受伤者不是建筑且 `!warhead->PenetratesBunker` 且 `Get_Cell_Ptr()->Cell_Building() == BunkerLinkedItem` → **`damage = 0`**（非穿透弹头打在碉堡格上的乘员被豁免，改由碉堡承伤）；
    - 因此 **`PenetratesBunker=yes` 对乘员不做豁免——乘员正常受伤**，而对碉堡建筑本体反而免伤；默认 `PenetratesBunker=no` 的弹头则由碉堡挡伤、乘员不掉血。
  - 目标改指 `Assign_Target` 中对碉堡乘员的重定向只针对 `TemporalImUsing` / `IsLocomotor` / `Airstrike`（`src/techno.cpp:3382–3392`），普通 `DiskLaser` 不会把目标从乘员自动改指为碉堡。
- **Atomic 配置与实测**：
  - `engine-sim` 全量检索 `PenetratesBunker` / `penetrates_bunker` 为 **0 处**；[DiskWH](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini#L268-L270) 只定义了 `Verses`。坦克碉堡 `NATBNK` 在包内存在（`rulesmd.ini:13756`，包内有 `[Entity:NATBNK]` 并有 `retail_staged_emplacement_and_passenger_fire` 覆盖入驻与开火）。
  - 实测用 `FV` 通过真实登车能力 `Ability_EmbarkCarrier` 进入 `NATBNK`，确认座位指针 `seat0=Some(FV)`、乘员存活且空间坐标 **`sim.position(FV) = None`**（在座位里不暴露独立世界坐标）。DISK 距碉堡约 5 格（在 7 格激光射程内），200 帧观察：

  | 攻击方式（`ForceAttack`） | 乘员 `FV` HP 变化（伤害事件数） | 宿主碉堡 `NATBNK` HP 变化 |
  | --- | --- | --- |
  | DISK 指定乘员 `Entity(car)` | `200 → 200`（乘员受伤 0，`DamageApplied` 落在乘员身上 **0** 次） | `1000 → 730`（掉 270，约 3 发激光） |
  | DISK 指定碉堡本体 `Entity(host)` | `200 → 200`（0 伤害） | `1000 → 730`（掉 270） |
  | 对照：`MTNK`（非穿透武器）指定乘员 `Entity(car)` | `200 → 200`（0 伤害） | `1000 → 884`（掉 116，由碉堡承伤） |

- **差异结论**：座位内乘员没有空间位置，无法被直射或范围命中直接选中；对乘员的攻击指令实际落到宿主碉堡上结算。结果是对标 `PenetratesBunker=yes` 的 `DiskWH` 在 Atomic 里**完全穿不透碉堡——打乘员乘员不掉血，碉堡反而掉血；直接打碉堡也掉碉堡的血**。这与原版 `DiskWH`“绕过碉堡直接杀伤乘员、且穿透弹头打链接碉堡本体伤害为 0”的行为方向正好相反。非穿透武器的“乘员免伤、碉堡挨打”（对照组 `MTNK`）在 Atomic 是对的，唯独缺 `PenetratesBunker=yes` 的穿透分支。

</details>

<a id="disk-infdeath"></a>

### P1 · 步兵弹头死亡表现

[步兵视觉预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/units.ini)把 `DiskWH` 接到已有的 `Anim_InfMelt`（`nukedie.shp`），`BlimpHE` 复用对应步兵的第二死亡动作。普通 GI 与工程师使用融化动画，警犬和飞行兵保留专用死亡路径。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：未对齐（静态配置/代码核对，绑定与回退路径明确）**

- **原版**：`[DiskWH]` 配 `InfDeath=7`（`rulesmd.ini:27770`）。`src/infantry.cpp:304` 读取弹头 `InfantryDeath`；对没有自定义 `DeathAnims` 且非 `NotHuman` 的普通人类步兵，`switch` 的 `case 7`（`src/infantry.cpp:372–376`）执行 `new AnimClass(Rule->InfantryNuked, PositionCoord)` 并立即删除步兵实体（不播本体倒地帧）。标准 `InfantryNuked=NUKEDIE`（`rulesmd.ini:569`），即播放 **`NUKEDIE` 特殊核烧/焦亡 SHP 动画**。同理，原版坠毁爆炸弹头 `BlimpHEEffect`（`rulesmd.ini:26920`）配 `InfDeath=2`，走 `src/infantry.cpp` 死亡动作 `case 2` 的爆炸死亡动作（`DO_EXPLOSION_DEATH`），而非普通倒地。
- **Atomic**：
  - `[Warhead:DiskWH]` 无 `InfDeath` 概念字段，客户端按弹头选步兵死亡动作靠 `DeathWarhead.<Warhead名>` 配置（解析见 [definition/bindings.rs](../../crates/engine-client/src/visuals/config/parse/definition/bindings.rs#L101-L114)），运行时 `death_layout` 按 `warhead` 查 `inf_death_warheads`，查不到直接回退默认 `self.inf_death`（普通 `InfDeath` 倒地序列，[poses.rs](../../crates/engine-client/src/visuals/config/poses.rs#L120-L124)）。
  - 全包已配置的 `DeathWarhead.*` 键列表中**没有 `DiskWH`，也没有 `BlimpHE`**；包内 `visuals/` 检索 `NUKEDIE`/`nukedie` 为 **0 匹配**（未建立该特殊死亡动画素材序列）。
- **影响**：`DiskLaser` 击杀 `E1` 等普通人类步兵时，原版播 `NUKEDIE` 特殊动画并立即隐去本体，Atomic 播普通倒地 `InfDeath` 动画。残骸落地爆炸 `BlimpHE` 击杀步兵同样回退默认倒地而非原版的爆炸死亡动作（静态配置回退推导，未逐帧离屏采样像素，但映射键与回退分支已逐行核实）。

</details>

<a id="disk-beam-loop"></a>

### P2 · 吸取光环与循环音

[幽浮图层](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/yuri.ini)通过 `When.Sustain=Ability_LeechSite` 在机体上循环 `DISKRAY` 的前四帧。[音频](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini)通过 `SustainLoop` 播放 `FloatingDiscStealLoop`。两者从同一获准连接取状态，观察方须能识别两端。停止后图层消失，循环音收尾。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：未对齐（静态配置/源码核对；吸取逻辑本身已在 D1/D5 实测运行）**

- **原版表现链**：
  - 配置：`DrainAnimationType=DISKRAY`（`rulesmd.ini:870`，`[Animations]` 注册 `576=DISKRAY` 见 `rulesmd.ini:2584` 一带）。`artmd.ini` `[DISKRAY]`（注释 `gs played on floating disk while draining`）为 `LoopCount=-1, Rate=200, LoopStart=0, LoopEnd=4, StartSound=FloatingDiscStealLoop`；`soundmd.ini` `[FloatingDiscStealLoop]` 为多采样随机组合，`Control=all random loop attack decay`（持续循环并带起音/衰减控制，高优先级、音量 65）。
  - 代码链：绑定函数 `FUN_0070FD70` 在建立吸取时创建 `DrainAnimationType` 的 `AnimClass` 并 **`Attach_To(this)` 挂到正在吸取的飞碟本体上**（`src/techno.cpp` `FUN_0070FD70` 内动画创建段，绑定区间 `:9808–9825` 内）。动画 `StartSound` 被读入 `Type->Report`（先查 `StartSound`，为空再回退 `Report`，`src/animtype.cpp:373–375`），在 `AnimClass::Start` 播放并交给 `StartSoundAudioController`（`src/anim.cpp:988–992`），`AnimClass::AI` 每帧更新该控制器以维持循环（`src/anim.cpp:660–663`）；`Stop_Drain`（`src/techno.cpp:6418–6422`）调用 `DrainAnim->Delete_Me()` 删除动画，析构/清理路径对 `StartSoundAudioController` 调 `EndLooping()`（`src/anim.cpp:338`）停掉循环音。结果：**只要吸取状态在，飞碟身上就持续播放 `DISKRAY` 动画和吸取循环音；吸取一停立即双双终止**。
- **Atomic 现状**：
  - 全包 `visuals/` 与 `yr-core/visuals/` 检索 `DISKRAY` / `DiskRay` / `Weapon_DrainContact` / `State_TapActive` / `State_PowerTap` / `State_WeaponTap`：**没有任何视觉或动画绑定引用它们（0 匹配）**。吸取过程中飞碟本体上没有挂接光束/射线动画，地面上也没有表示吸取连接的光束绑定（只有目标侧被施加的状态/标签效果）。
  - 全包 `audio/` 检索 `FloatingDiscStealLoop`：**0 匹配**——既没有定义这个循环音效，也没有任何循环音事件/Cue 绑定。吸取相关唯一已绑的声音是 `[Event:Order:Ability_LeechSite]` 的一次性语音 `FloatingDiscSteal`（`vflosta` 等攻击应答语音，[audio/units.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini#L2372-L2373)），对应原版下令人声而不是吸取持续循环音。飞碟身上能听到的持续循环声只有移动循环音 `FloatingDiscMoveLoop`（`[Event:MoveLoop:DISK]`，[audio/units.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/units.ini#L2011-L2012)），它只反映飞行移动状态、不反映是否在吸电。
- **影响**：玩家在画面上看不到“飞碟正用光束吸住建筑”的明确连线/本体光效，也听不到原版标志性的吸取循环音；一只悬停在电厂上方正在吸电的飞碟，看起来和单纯停在附近的飞碟几乎一样，脱离吸取也没有专门的断吸声画反馈。

</details>

<a id="disk-crash"></a>

### P3 · 可见机体坠落与坠毁声

空中致死播放 `FloatingDiscDie`，移除原地五连爆炸。`Disc_Wreck` 使用同一套机体和转盘素材，保持可见且允许穿透拾取。采用固定 11.25° 倾角与加快的转盘自旋，L3 保留确定的垂直轨迹，省去随机摇摆。实测连续 50 帧高度递减。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：部分（下落时长与落地伤害数值已对齐；坠毁过程、机体可见性与坠毁音效未对齐）**

- **原版空中死亡与坠毁链**（标准 `[DISK]` `Crashable=yes`、`JumpjetHeight=750`、`JumpjetCrash=15`、`TiltCrashJumpjet=yes`、`CrashingSound=FloatingDiscDie`、`DeathWeapon=BlimpBombEffect`、`DeathWeaponDamageModifier=.1`）：
  - **空中受致命伤进入坠毁的瞬间**：`src/foot.cpp:3885–3921` 在 `Get_Height_AGL() > 0` 时置 `Strength=0`、`IsCrashing=true`、`Stun()`，并设置随机方向的摇晃速率 `RockingSidewaysPerFrame`（±0.1–0.25）和 `RockingForwardsPerFrame`（0.1–0.2）后 `Detach_This_From_All` 返回——**不走 `Explode()`，不在空中原地播放 `Explosion=TWLT070,S_BANG48,S_BRNL58,S_CLSN58,S_TUMU60` 爆炸列表**（该列表属于普通地面/直接爆炸 `Explode()` 路径）。
  - **坠毁音效与停飞行循环音**：`FootClass` 状态处理（`src/foot.cpp:2581–2591`）在进入 `IsCrashing` 时 `MoveSoundAudioController.EndLooping()` 停掉飞行移动循环音，`VoiceCrashing` 未配置（-1，不播坠毁人声），随后立即 `VocClass::PlayAt(CrashingSound = FloatingDiscDie, ...)` **在坠毁起点播放 `FloatingDiscDie` 坠毁音效**。
  - **可见的自旋倾斜下落**：`JumpjetLocomotionClass::Process_Crashing`（`src/jumpjet.cpp:673–797`）让机体**保持可见**下落，下落速率 `JumpjetCrash=15` leptons/帧，从 750 leptons 满高度落到 0 约 `750/15 = 50` 帧；期间每帧机身航向自旋（`Dir256(0x2D)`）并按 `TiltCrashJumpjet=yes` 倾斜（叠加 `foot.cpp` 的 Rocking 摇晃）。
  - **落地结算与爆炸动画**：触地通知（`UnitClass::INoticeSink_Unknown` opcode `0x117C`，`src/unit.cpp:5094–5104`）置 `Height_AGL(0)`，因 `BalloonHover` 调 `FireDeathWeapon(0)` 后 `Delete_Me()`。`FireDeathWeapon`（`src/techno.cpp:8636–8666`）计算 `damage = int(DeathWeapon->Attack * DeathWeaponDamageModifier)`：标准 `[BlimpBombEffect]`（`rulesmd.ini:22651`）`Damage=250`，乘 `.1` 得基础伤害 **`25`**，在当前中心生成弹体并直接 `Detonate`，结算其弹头 `BlimpHEEffect`（`rulesmd.ini:26920`：`CellSpread=2, PercentAtMax=.5, AnimList=EXPLOMED` 等）——**爆炸动画由弹头的 `AnimList` 在落地爆炸点生成**，而不是空中死亡瞬间预支。
- **Atomic 机制与运行时实测**：
  - `DISK` 配 `FallOnDestruction.Payload=Disc_Wreck`（`rules/units/yuri.ini:202`），由 `YRFallOnDestruction`（[yr-core/rules/combat.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini#L487-L509)，条件 `OnDeath` + 空中层 + `HeightAboveSupport>0`）发射残骸弹体 `Disc_Wreck`（[rules/weapons/soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/soviet.ini#L318-L323)）。
  - **空中死亡当帧立即原地播普通爆炸列表**：`[AnimationBinding:Play_DeathDISK]`（[visuals/units/yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/yuri.ini#L297-L300)）以 `Trigger=EntityDestroyed` 在**空中死亡位置立刻播放** `Anim_twlt070, Anim_s_bang48, Anim_s_brnl58, Anim_RetailDeathExplosion, Anim_s_tumu60`。素材映射本身无误：`Anim_RetailDeathExplosion` 的 `Image` 就是 `s_clsn58.shp`（[destruction.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/effects/destruction.ini#L4-L6)），即原版 `S_CLSN58`——**5 个爆炸 SHP 与原版普通 `Explosion` 列表一一对应，连各爆炸动画的 `AnimationSound` 爆炸声也一起在空中死亡时播掉了**。差异在于原版这一刻机体还没炸，只响 `FloatingDiscDie` 并往下掉；Atomic 在天上就直接炸没了，随后只剩看不见的点在下落。
  - **下落残骸完全不可见、无自旋/倾斜**：`Disc_Wreck` 配了 `[HiddenBody:Disc_Wreck]`（[emitters.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/effects/emitters.ini#L32)），全包没有任何 `AnimationBinding` 以它为 `Subject`；下落 50 帧期间画面里没有机体或残骸在掉。运动器 `Motion_DiscFall`（`rules/weapons/soviet.ini:303–304`）使用 `YRLandingDescent`（[yr-core/rules/combat.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini#L511-L536)）：`LandingDescent.Rate=15` 映射为 `SpeedPerTick=15/256` 格/帧、`InitialAim=None`、竖直向下 `LaunchVelocity`，**纯垂直匀速直落，不旋转、不倾斜、不随机摇晃**。
  - **坠毁起始音 `FloatingDiscDie` 完全缺失**：全包 `audio/` 检索 `FloatingDiscDie` 为 **0 匹配**——既无 `[Sound:FloatingDiscDie]` 定义，也无任何 `Event`/`Cue` 绑定它。实测死亡帧事件只有 `DamageApplied`（击杀 DISK 的致命伤害）、`Charge { phase: Interrupted }`（蓄能被打断，已对齐）和 `EntityDestroyed`（DISK）及发射残骸的弹体事件；伴随声音来自 `Play_DeathDISK` 爆炸动画的 `AnimationSound` 爆炸声，而不是 `FloatingDiscDie`。
  - **已对齐的数值部分（实测，不要误改）**：实测 `DISK`（`maximum=600`）在 `z = 2.9296875` 格（即 `750` leptons，对应巡航高度 `JumpjetHeight=750`）于死亡帧 `f=147` 死亡，`Disc_Wreck` 同帧出现、在 `f=196` 为最后存活帧、**第 `197` 帧（死亡后第 `50` 帧）** 触地结算，与原版 `750 leptons ÷ 15 leptons/帧 = 50 帧` 完全吻合。落地伤害用 `Area=Blast_2Ground`（`Radius=2`）与 `Damage=Value_SmallLossDamage`（`rules/weapons/soviet.ini:299`）、`Warhead=BlimpHE`，实测距落点 0 格 `HTNK`（Heavy 35%）掉 **8** HP（`355→347`，`25×0.35=8.75` 取整）、1 格 `HTNK` 掉 **6** HP（`400→394`）、2 格 `HTNK` 掉 **4** HP（`400→396`）、3 格 `HTNK` 不掉血（超半径）、距落点约 1.25 格 `E1`（None 100%）掉 **17** HP（`125→108`）。这套伤害曲线（中心 25、2 格线性衰减到 50% 外沿、半径 2 格与原版 `BlimpHEEffect` `CellSpread=2, PercentAtMax=.5`）和护甲倍率与原版一致。

</details>

<a id="disk-landing-fx"></a>

### P4 · 落地爆炸与音效

复验更正了初查结论。原有 [ProjectileArrived 绑定](../../crates/engine-client/scenarios/skirmish-pack/visuals/units/soviet.ini)可以触发 `EXPLOMED`，本次补上 [Explosion12 起音](../../crates/engine-client/scenarios/skirmish-pack/audio/battle.ini)。启用表现事件后，死亡后第 50 帧记录一次残骸抵达，同帧记录一次动画起音。保留原有中心 25、半径 2 格衰减和一次结算。

<details>
<summary>原版依据与修复前核查记录</summary>

**修复前判定：未对齐（静态配置核对 + 落地帧呈现事件运行时实测）**

- **原版链**：落地 `FireDeathWeapon` 结算 `BlimpBombEffect` 的弹头 `BlimpHEEffect`，其 `AnimList=EXPLOMED` 在爆炸中心生成 `EXPLOMED` 动画。`artmd.ini` `[EXPLOMED]` 定义 `Translucent=yes`、`UseNormalLight=yes`、`Report=Explosion12`、`Crater=yes`、`Scorch=yes`：动画 `Report` 作为 `StartSound` 回退键被读入（`src/animtype.cpp:373–375`），并在 `AnimClass::Start` 播放（`src/anim.cpp:988–990`）。所以原版残骸落地时**既有 `EXPLOMED` 火光爆炸动画，又有 `Explosion12` 爆炸声**。
- **Atomic 现状与实测**：
  - 包内其实已经备好了素材定义：`[Animation:EXPLOMED]` 存在（[impacts.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/effects/impacts.ini#L130-L133)，`Image=explomed.shp`），`[Sound:Explosion12]` 也存在（[battle.ini](../../crates/engine-client/scenarios/skirmish-pack/audio/battle.ini#L239)）——但它目前只通过 `AnimationSound` 绑在别的动画上（如 `Anim_s_brnl58`），没有绑给 `EXPLOMED` 或 `Disc_Wreck`。
  - `Disc_Wreck` 落地只通过 `ProjectileImpact` 结算 `Blast_2Ground` 伤害（`rules/weapons/soviet.ini:318–323`）。全包 `visuals/` 没有任何 `AnimationBinding` 指向 `Disc_Wreck`，也没有按 `Warhead=BlimpHE` 触发 `EXPLOMED` 的绑定（`BlimpHE` 在 `visuals/` 中 0 引用）；音频侧全包没有任何按 `Warhead=` 筛选的音效绑定（`Warhead=` 选择器在 `audio/` 为 0 匹配），因此 `DamageApplied(warhead=BlimpHE)` 不会带出爆炸声。
  - **落地帧呈现事件实测印证**：`f=197` 触地帧事件只有 `ProjectileArrived { contact_land: Some(0), template: Disc_Wreck }`、`EntityDestroyed`（`Disc_Wreck` 弹体自身，其 `warhead` 字段为 `None`）和 4 条 `DamageApplied { warhead: BlimpHE }`——没有任何爆炸动画生成事件或专属爆炸音效提示事件。
- **影响**：与 P3 连起来看，一次完整空中击杀在 Atomic 里变成“天上提前炸一串普通爆炸 → 接下来约 50 帧屏幕上看不到任何坠落物 → 地上单位突然掉血但落点没有爆炸动画也没有爆炸声”。而原版是“天上响起 `FloatingDiscDie` → 50 帧可见机身旋转摇晃着掉下来 → 落地炸开 `EXPLOMED` 并响 `Explosion12`、按落点半径 2 格掉血”。

</details>

### 验收边界

离屏场景为 The Alamo，覆盖吸取、停止、机体坠落和落地触发。音频覆盖素材解码、混音器生命周期与低电提示事件。尚未完成 CnCNet 两分钟真人试玩、实体音频设备听感、全部弹头与碉堡组合或所有战区逐像素对照。右键沿用原操作范围。

<a id="eva"></a>

## 音乐和三方播报

[EVA 事件路由](../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini)按本地观察方的 `Side` 选择录音。尤里样本另见[服务音效](../../crates/engine-client/scenarios/skirmish-pack/audio/services.ini)。下表列出六种常用事件，未匹配的编号使用各事件的默认 `Sound`。

| 局内提示 | 盟军 0–4 | 苏军 5–8 | 尤里 9 |
| --- | --- | --- | --- |
| Building 开始建造 | ceva052 | csof052 | cyur052 |
| Ready 建筑完成 | ceva048 | csof048 | cyur048 |
| Ready 单位就绪 | ceva062 | csof062 | cyur062 |
| Funds 资金不足 | ceva050 | csof050 | cyur050 |
| LowPower 电力不足 | ceva053 | csof053 | cyur053 |
| BaseUnderAttack 基地遇袭 | ceva054 | csof054 | cyur054 |

只读比对 `theme.ini`、`thememd.ini` 后选用四首战场音乐，循环顺序为 Grinder → Drok → BrainFre → HM2。Grinder 和 HM2 来自 `theme.mix`，其余来自 `thememd.mix`。逐项通过客户端无设备解码，语音来自 `audiomd.mix`。原版 INI 仅供开发核对。声像沿用投影视口与默认 10 格衰减范围，远侧声道限幅是 Atomic 的混音选择。参考调用路径见[路线图](../roadmap.md#m6-7b)。

<a id="tactical"></a>

## 战术操作与绘制对照

| 项目 | 零售素材与参考实现 | 遭遇战包实际接入 |
| --- | --- | --- |
| 光标 | `mouse.sha` 配 `mousepal.pal`。选择 18，移动 31，攻击 53，采集 58，部署 110，八向滚屏 2–9 | [光标配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/cursors.ini)声明 44 个片段，独立绑定工程师维修 150–169、按钮修理 170–189、变卖 129–138。修理和变卖每帧 64 ms。允许或禁止切换供电分别用静态 339、384。 |
| 单栋供电 | `Power`、`Powered`、`TogglePower` 与 Ares 命令 | 按 `B` 后点选本方可控建筑，再次操作恢复。已付订单暂停并保留，易主恢复接电，新旧两方各结算一次。图标颜色和权限见 [E23](../milestones/m08-combat-acceptance.md#m8-e23-tools)。 |
| 军衔 | `pips.shp` 的 14 / 15 帧，配 `palette.pal`。参考实现按实体类型定位 | `Badge_Veteran` / `Badge_Elite` 分别绑定公开标签 `Rank_Veteran` / `Rank_Elite`，车体中心偏移 `(10,6)`，步兵中心偏移 `(5,2)`。迷雾遮挡时不展示。 |
| 矿车载荷 | `pips2.shp` 的 0 / 2 / 5 帧分别为空格、矿石、宝石，配 `palette.pal` | `CMIN` 和 `HARV` 复用采集循环已编译的计数器。以车体中心偏移 `(-15,10)` 为首格，选中或悬停己方及可见盟友时显示五格，间距 4 像素，宝石优先。 |
| 集结点 | 本方选中工厂显示所属方颜色虚线 | 兵营和战车厂显示默认出口目标，重设后取最新目标。取消选择、目标不可见或工厂销毁即撤下。旗标尺寸与线型在 `[RallyLine]` 中声明。 |

默认左键选择及下令，右键退出当前工具或取消选择。右拖按偏移持续滚屏，回到按下点或松开即停。选择与下令、取消和滚屏分别改绑。参考源码路径、离屏测试和手测记录见[路线图](../roadmap.md#m6-7a)。

## 局内表现与验收范围

- 侧栏使用四个常驻生产页（基础建筑与防御分别走 `QueueManager_BuildingQueue` 与 `QueueManager_DefenseQueue` 并行队列），生产按钮显示就绪后再进入建筑放置（放置中启用光标实时建筑幽灵预览并屏蔽原始占位符）。生产图标优先使用零售 `Cameo`。包内 `ui-layout.ini` 组织阵营资金牌、顶部外交图标（查看关系）和选项按钮（`Options` -> `ToggleOverlay(Widget_SettingsOverlay)`）、上条雷达框、维修变卖和页签的中板、生产轨道、随整行排布的尾板与滚动箭头、竖向电力表。生产进度、取消与暂停继续使用现有队列观测与命令。Esc 菜单保留设置和选中对象的技能入口。包内 `hotkeys.ini` 显式配置默认快捷键、滚屏与缩放偏好；`audio.ini` 按建筑与单位区分三方 EVA 完成语音、`BaseUnderAttack` 警报、EVA 去重/冷却及防御与油井/围墙摧毁音效。安装素材可用时从对应阵营档案读取图像，图像按钮缺少素材时显示文字。 [布局原稿](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini) · [热键配置](../../crates/engine-client/scenarios/skirmish-pack/hotkeys.ini)
- 局内参考核对：`vera-mod-base/src/app/input/gadget_input.rs` → `src/app/input/dispatch/sidebar.rs` 中外交按钮请求外交界面；`src/sim/combat/projectile_delivery.rs` → `src/app/match_runtime/sim_tick.rs` 创建导弹线性拖尾；`src/sim/particles/spawn.rs` 按对象和受损状态维护烟雾；`src/app/match_runtime/eva_producers.rs` → `src/app/match_runtime/sound_dispatch.rs` 派发 EVA。只读核查零售规则和美术数据确认 `DRAGON` 拖尾色及步兵 Die2 帧，自动化覆盖双方画布配置、命中、表现配置与正版素材解码，不等同真人操作或音频设备播放验收。
- SHP 参考 `vera-mod-base/src/render/sprite_atlas.rs`，VXL 部件和姿态参考 `src/render/unit_atlas.rs` 与 `src/map/voxel_pose.rs`，声音触发参考 `src/app/match_runtime/sound_dispatch.rs`。素材绑定依据零售注册、序列及实际档案，配置沿用 Atomic 自有锚点、深度、阴影和音频 cue。
- 基地车由本方战车厂重造，盟苏需要对应维修厂，尤里需要回收站。盟苏维修厂已接通[实际入坪、按次维修与盟友付费](../../crates/engine-client/tests/yr_core_equivalence/repairs.rs)。美国 `AMRADR` 与其他盟军 `GAAIRC` 均有四个机位，美国另有伞降支援。车厂训练工时以外另有 39 帧放行等待。建造需邻接有效基地，待放蓝图不揭雾。维修按步计费，工程师可点击目标自动接近。IFV 使用[真实乘员与共享冷却](../milestones/m10-01-architecture-acceptance.md#crew)。有基地的短局按 `Match_BaseAsset` 判定，长局和无基地局按 `Match_Asset` 判定。墙及油井不计入存活资产。最终仅剩一个活跃同盟时该组共同获胜。电脑槽位自主建设沿用当前 CnCNet L1 的能力范围，基础包尚未提供 AI 建设脚本。
- [M6-6c 实战绑定、夹具和验收范围](../milestones/m06-skirmish-acceptance.md#m66c)单列记录。[M6-6d 离屏核对](../milestones/m06-skirmish-acceptance.md#m66d)覆盖四组八向机枪、单图火光、双发偏移、碎片落地与死亡动画。[实战对象接线表](../milestones/m06-skirmish-acceptance.md#live-bindings)列出按弹头选取的瞄准点动画、`TIRE`、电厂专用爆炸、战机语音和矿厂储量档位的边界。三种工程师共享服务预设，招募和语音按国家区分；正版音频包中缺少的 IFV 选中变体 `vifvseg` 由同组可用变体覆盖。
- 人工窗口验收使用 `(2) The Alamo`、`GameSpeed=2`，两分钟内检查开局、基地车部署、建造放置、上电、开矿、步坦生产和雷达。出现异常使用 `F9` 记录。 [手测清单](testing-and-replays.md#playtest)

### `vera20k` 侧栏调用链复核

- 在 `vera20k` 主分支 `41076a0f` 与 `vera-mod-base` `2b49b6823` 核对本地阵营到布局的选择路径。`sidebar_layout_spec` 先选阵营主题和构件尺寸，再应用 `veraui.ini` 与玩家列数。一个阵营可以选择自己的边缘、命令栏位置与额外生产网格。 [主题与布局选择](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/app/presentation/sidebar_render.rs#L244) · [阵营布局示例](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/docs/examples/veraui.ini)
- `sidebar_chrome` 解析阵营档案中的雷达、页签和框体纹理。`sidebar_build` 组装生产槽背景、图标、表盘和电力条，输入分派独立处理页签、生产和滚动。上游实验六页还要求选项打开、匹配的美术与横向页签。本遭遇战包的验收范围为四个基础生产分类。 [阵营素材查找](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/render/sidebar_chrome.rs#L133) · [侧栏绘制](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/app/presentation/sidebar_build.rs#L48) · [侧栏输入](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/app/input/dispatch/sidebar.rs#L872)
- 早期验收记录的六槽底栏已被标准包 `uimd.ini:31–38` 替代。[当前配置](../../crates/engine-client/scenarios/skirmish-pack/ui/command-bar.ini)依次是编队一至三、空位、警戒、部署、攻击移动、停止、空位、规划、空位、同类选择、欢呼。规划保留禁用提示，多人布局末尾另加信标。单机信标可按 J。信标上限和操作证据见 [F 批](../milestones/m10-skirmish-acceptance.md#batch-f)。
- `-SPAWN` 自动发现包内画布，按 CnCNet 国家编号选盟军、苏联或尤里主题。底栏展开时从左端收起，收起后从右端展开。常驻右栏和底栏只显示对应的局内命令，顶栏外交图标打开关系面板，设置按钮打开 Atomic 设置；Atomic 专有单位技能从 `Esc` 菜单进入。手测同时检查页签选中、低电雷达、生产进度、滚动与点击位置。 [启动入口](../../crates/engine-client/src/window/launch.rs) · [画布配置说明](../manual/08-interface-and-controls.md#阵营布局)
- 生产项的科技前置条件决定入栏时机。失去前置后，普通已接单项目仍可暂停、取消或完成。配置了 [AbandonWhen](../manual/05-abilities-production-and-economy.md#order-revoke) 的项目在最后一条有效授权消失后撤销未放行订单，退回实付金额。已放行蓝图仍可放置。新下单按当前前置重新检查，资金不足的已接单项目保留进度。离线雷达徽记使用完整外框，在线地图的绘制与拖动使用同一个缩进后的内容区。 [生产项目成员规则](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/sim/production/construction_options_tests.rs) · [生产视图](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/ui/sidebar/sidebar_view.rs)
- 生产槽按可用窗口高度排满整行。整数缩放下，`640 × 480`、`1160 × 620` 和 `1920 × 1080` 分别可见 `4`、`7` 和 `16` 行。空生产页签保持原位并禁用；当项目出现或仍关联订单、待放蓝图时可切换进入。 [窗口布局源码](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/ui/sidebar/mod.rs) · [生产页签来源](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/ui/sidebar/sidebar_view.rs)
- 根据 `src/ui/sidebar/layout_spec.rs` 与 `src/app/presentation/sidebar_build.rs` 核对右栏的 168 逻辑像素宽度及生产槽后的页脚顺序。Atomic 三个阵营的右栏在整数 1 倍时均占 168 屏幕像素，底栏连接到右栏外缘。资金和电力直接读取本地玩家计数器，放置与选目标提示显示在战术区左下。页脚左按钮翻到后续行，右按钮返回前序行，当前方向没有可滚动行时显示禁用并拒绝输入。 [右栏尺寸](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/ui/sidebar/layout_spec.rs) · [页脚绘制与按钮状态](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/app/presentation/sidebar_build.rs#L234)
- 同图截图核对采用零售 `(2) The Alamo`、苏军俄罗斯、`1160 × 620` 和逻辑第 90 帧，分别采集基地车部署后命令栏的展开与收起画面。Atomic 离屏图使用观察者的迷雾。两套程序的启动条件、镜头和局内状态各有差异，像素统计使用固定的 HUD 区域。 [零售截图测试](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_capture.rs)

### M8 瞄准、协作、步兵与视野

伏地组合见[模板挂载清单](skirmish-roster.md#维护与核对)。恐惧不足 100 时受击置 100，否则按剩余生命分档追加 12、25 或 50，上限 300。移动时仍每帧减 1，至少 50 且导航空闲时开始卧倒，低于 50 起身。匍匐移速系数 0.666667。部署 E1 不挂此组合。`ProneDamage` 显式覆盖 18 项，其余沿用 100%。`C` 发出欢呼信号，最短间隔 300 帧，动作逐个核对 `Cheer`，本方一次播放 `ucheer`。

瞄准轴共用实际 `ROT` 和可配置开火容差。西向静止目标的实战夹具中，灰熊在第 24、84 帧各发射一次。冷却期间保持对有效目标的瞄准，失去目标后才允许回正。两塔均在 28 帧蓄能成功后结算，光棱基础值 120，最多 8 个唯一来源各增加 180，支援冷却 45 帧。[支援连线](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)持续 15 帧，接收点高度为 420 leptons。磁暴正常供电时 1 人强化，缺电时 2 人维持基础输出、3 人强化。实战以 1.5 格方形按实际子格位置判定充能范围。见[D 批次核对记录](../milestones/m08-combat-acceptance.md#m8-d)。

实体目标的受害方在射手中心尚不可见时获得 3 格、1 帧临时视野，保留探索。纯地格不指定受害方。`AWP`、`Virusgun`、`MirageGun` 的 `RevealOnFire=no` 在当前包由使用这些武器的三个模板声明。此选择不赋予隐形，也不替代授权探测。见[战斗手册](../manual/04-combat-and-events.md)。

## M9-5 补充核对

生产准入与可用状态见[逐项名录](skirmish-roster.md)，目录约定见[实战包维护指南](../../crates/engine-client/scenarios/skirmish-pack/README.md)。以下按 `rulesmd.ini` 的实际前置和弹体取值核对。

| 对象 | 对照与实现边界 |
| --- | --- |
| YAYARD、YHVR | 尤里建造厂、电厂和矿厂解锁船厂，造价 1000，工时 594。运输船容量 12，单体上限 6。三座船厂共用[维修和下水的显示顺序](../milestones/m10-5-in-game.md#building-art)，各自读取正常和受损动画。 |
| AEGIS | `GAYARD,RADAR`，雷达组设施满足前置。Medusa 对空制导。[拦截回归](../../crates/engine-client/tests/yr_core_equivalence/naval.rs)覆盖无畏导弹离架前后的资格变化，不扩展到所有普通弹体。 |
| DRED、V3 | 分别由苏军船厂加实验室、战车厂加雷达解锁。每发基础伤害 300、200，半径 1.5、1，边缘保留 25%。[待发、脱离、补充、拦截](../milestones/m10-01-architecture-acceptance.md#launch)已接。 |
| IVAN | 苏军兵营加雷达解锁。实际目标挂载一次性状态，450 帧结算，标记不依赖目标注册名。工程师可拆弹。伊文与超时空伊文本人死亡时，[有无外加炸弹](../../crates/engine-client/tests/yr_core_equivalence/field/engagement.rs)都只结算一次死亡爆炸。 |

[参考调用链与验证范围](../milestones/m09-map-and-naval-acceptance.md#m9-5)记录表现近似和真人待验项。

## 辐射光束、部署与核爆残留

实战入口为 `rules/weapons/radiation.ini`、`weapons.ini` 与 `yr-core/rules/combat.ini` 的 YRTerminalField。改变场强、刷新条件、免疫或倍率只改规则包。受害者每次采样合计场强，友军同样受伤。环境脉冲不携带攻击者或击杀归属，不触发遇袭播报。直接爆炸仍走战斗链。

| 对象 | 已接行为 | 参考与边界 |
|---|---|---|
| DESO | 普通和精英光束基础伤害 125 / 200，射程 6 / 8，间隔 50。部署时尝试施加 500/10，之后每 60 帧检查足下同心场剩余等级小于 166 才补发。每次实际放场只播一次 `DesolatorDeploy` 和一次 `DeployedFire`。首次部署过渡结束后接发射动作，强场中重复部署不触发放场声 | 变形保留生命比例及经验。普通与精英共用 RadBeamWarhead 和通用军衔修正。场免疫和直击过滤覆盖 DESO 两形态、CMIN、HARV、SMIN、ROBO |
| DTRUCK | 自爆或提前死亡只结算一次，在本格施加 100/8 | 同一目标若跨过不同数量的 16 帧边界，累计环境伤害可以不同 |
| NANRCT | 4×4 地基中心落场 500/10。战损 NUKE 爆炸按 600 × 0.5，半径 10，边缘约 2%，独立于场强；同时无条件清除半径 10 内已放置的己方围墙（对应原版 NUKE 的 `WallAbsoluteDestroyer`，经 `Warhead=Super` 的绝对伤害生效） | 卖出不爆，不附带超武全局光效，不发 `Superweapon_NukeBurst`/`Superweapon_NuclearFlash`/`Superweapon_NuclearMushroom`（原版直调 `Detonate` 不闪）。单次搜索受配置的 256 个目标限制 |
| NAMISL | 实际发射井上升，从发射台偏移 (+375,+375) leptons 出弹（`PrimaryFirePixelOffset=0,44`），目标格上空投放下落弹；下落初速 1、每帧 +1、上限 25 leptons/tick（对应零售 `Speed=10` 经 `Get_MPHType`/`_Scale_To_256` 换算），约 812 帧落地。落地同帧生成 `NUKEBALL`（`nukeball.shp`，20 帧）与 `Superweapon_NuclearFlash`（对齐 `bullet.cpp:602`）；`NUKEBALL` 结束后由 `Superweapon_NukeBurstStart` 统一结算：伤害 600、半径 10、边缘 2%，辐射 500/10，无条件清除半径 10 内已放置的围墙（`GAWALL`/`NAWALL`/`GAFWLL`），并生成 `Superweapon_NuclearMushroom` 播完整 `nukeanim.shp`（39 帧×2 tick=78 tick），其 `Emitted` 触发 2×2 永久 `SmudgeVisual_Crater` 大弹坑。命中同帧播 `NukeIntro`（`snukintr`），`NUKEBALL` 结束进入爆点时播 `NukeExplosion`（`snukexpl`）。核闪 30 帧淡入 + 15 帧淡出（`When.Ramp=30,15`，`Superweapon_NukeFlashPhase` 1..45）。发射时在目标格触发 `Superweapon_NukeTargetSiren`（`NukeSiren`/`snuksire`），命中时经 `LocateEvent=Superweapon_NukeBall` 登记授权观察方的事件定位，无默认雷达脉冲；就绪与发射播 `EVA_NuclearMissileReady`/`EVA_NuclearMissileLaunched`（三方语音 `ceva/csof/cyur` 003/002） | 侧栏 Defense 页全局核弹 cameo 下令（无需选中发射井），每座井持有实体级 `NAMISL_Charge`/`Event_NukeReady`/`Superweapon_NAMISLReady` 独立充能与出弹，一座发射不重置另一座；这是对零售 House 级 `SuperClass` 的有意差异。核闪覆盖天色并已 30+15 渐变；对象调色板闪白仍待复测。敌方发射井成功落位时由 `Discovered:NAMISL` 播报 `EVA_NuclearSiloDetected`，友军建井只定位。获授权的心灵探测器显示独立 `PSIWARN.SHP` 圆环（`anim.pal`，0–14 帧循环，每帧 1 tick），按用户选择覆盖标准包 `Image=MOUSE`。无建筑单次投射单独验证。原版 `Tiberium=yes` 在零售规则下无 `ChainReaction` 矿 overlay 可作用，且 `Wood=yes` 对墙被绝对破坏覆盖，未额外实现 |

**核对依据**。YR 1.001 规则中的 Radiation、RadEruptionWeapon、RadEruptionWarhead、RadBeamWeapon/E、RadSite、Demobomb、NukePayload 和 NUKE。美术按 DesoSequence 和 NUKEDIE，声音按 DesolatorAttack 与 DesolatorDeploy。VERA `2b49b6823` 的相对路径如下。

- `src/sim/radiation.rs`、`src/sim/world/techno_ai/mission_handlers.rs`、`src/sim/combat/combat_tests/radiation_tests.rs` 提供场源、重新施加与衰减参照。半径 10 的平地，中心为 500，偏移 (3,4) 为 261，偏移 (10,0) 为 23，角格 (10,10) 为 0。年龄 0、90、180、270、360、450 帧中心分别为 500、400、300、200、100、0。单次施加到 500 帧移除。持续部署在第 360 帧检查时余量 140，加 500 后为 640，格采样仍封顶 500。
- `src/sim/combat/world_receiver.rs`、`src/sim/combat/receiver_call.rs`、`src/sim/movement/air_movement.rs`、`src/sim/combat/techno_death.rs` 和 `src/sim/movement/ground_pose.rs` 用于核对采样相位、相对高度、免疫及爆心。每 16 帧采样，离承托面达到 208 leptons 时排除。
- `src/sim/combat/radiation_beam.rs`、`src/render/radiation_beam.rs`、`src/app/presentation/radiation_beams.rs` 与 `src/sim/world/infantry_death.rs` 用于核对 15 帧绿束、40 leptons 振幅和融化死亡。NUKEDIE.SHP 画布 60×60，共 60 帧。

**L3 边界**。按整数帧与定点数实现，保留原版可观察的补发门槛和脉冲相位。未模拟历史浮点截断、雪地颜色溢出和删除后残值。通用伤害管线仍按定点数截断，例如 100 经 10% 倍率可能为 9。显色使用现有场景光照，颜色和强度可调。

**验证入口**。仿真 `tests/status_and_events/cell_fields.rs` 覆盖场值、叠加、清理、预算与 20,000 实体补发。客户端 `tests/yr_core_equivalence/fields.rs` 用三种输入逐帧比较 1,003 帧。另以明文规则记录 510 帧，文件读回后用运行包逐帧复验，包含解除部署与消退。开关规则追踪的 502 帧哈希一致。用《The Alamo》实战包离屏实测普通攻击和部署，同帧撤掉已授权的场数据时绿色消失，恢复后整帧像素一致。以上不代替真人手测。CnCNet 待验部署切换、友军避让、光束与融化动画、两类爆心和迷雾边界。

**本地专项测量**。Release 模式下 `over_dispatch_budget_retries_and_skips_reused_generations` 在 142×141 平地布置 4 个半径 51 的场源和 19,996 个目标。第 16 帧包含首批事件分发的整步墙钟耗时三次分别为 3.569、3.287、3.184 ms，中位数 3.287 ms。预算不足的派发在后续帧处理。替换一个排队目标后，到第 31 帧其余 19,995 个目标各收到一次脉冲，新代际没有承接旧脉冲。这是本机单场景测试，不代表全量混战 P95 或双平台规模验收。

## 战略技能与在场控制

原始定位、时序与验证范围统一查[分项记录](../milestones/m10-ability-acceptance.md)。[控制原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini)通过 `YRTemporaryControl` 配置替换、容量与获取半径。获取后距离不作为解除条件。两种震波按原弹头护甲表分别处理，普通版对载具无效。[战略设施](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini)共享供电，六座超武建筑（`NAIRON`/`GACSPH`/`YAGNTC`/`YAPPET`/`GAWEAT`/`NAMISL`）经 `YRUnitUnlock` 各自持有实体级充能计数器、计时器与就绪标签，独立充能、各自暂停并在发射时只重置自身；空援设施（`AMRADR`/`NARADR`/`CAAIRP`）的库存与 3600 帧冷却仍为 House 级共享。11 个支援/超武 cameo 统一挂在侧栏 Defense 页（`sidebar/support.ini`），有在线设施即显示、未就绪/低电/全局忙时置灰，超武点击由侧栏自动选择已就绪建筑，空援点击从己方对应设施派发；`ui/support.ini` 的浮动控件保留不挂。启用战略房间规则仍须满足正常科技、放置和供电条件。风暴的预告、活动和余云清理分开。控制器先结算伤害，再对核心区仍合法的目标永久交接。发射井与无源投射分别验证，发射后不依赖建筑继续存活。

## 实验室与机群

原版 `rulesmd.ini` 的 `SecretInfantry`、`SecretUnits`、`SecretBuildings` 三组依次为 SNIPE、TERROR、DESO、YURI / TNKD、TTNK、DTRUCK / GTGCAN。对照 `src/scenario.cpp` 3440–3469 和 `src/building.cpp` 9388 起，固定步兵、载具、建筑优先于随机结果。原程序同时有删除候选与用随机下标直接查表的行为，不能据此承诺不放回。实战每座生成时独立等权抽取，允许同奖多来源，换主不重抽。固定奖励用单项预设直接指定。授权与生产限制分开判断，参见 `src/house.cpp` 的生产资格和限额路径。

[地标授权](../../crates/engine-client/tests/yr_core_equivalence/econ_entry/landmarks.rs)复用房主持有条件和同一生产队列。五角大楼四个分区均授权海豹部队，克里姆林宫授权尤里复制人。史密森尼博物馆在场景已指定所属方时授权超时空军团兵，中立时不授予，不能靠派兵进入取得。驻军最后一人退出会撤回该处授权，其他来源仍独立有效。国别、工厂、实付退款与两种供电状态见 [G 批](../milestones/m10-skirmish-acceptance.md#batch-g)。

普通 / 精英鲍里斯标定建筑分别派出 2 / 4 架。只在自身机群检查为空时启动 100 / 50 帧恢复，检查节拍与恢复时间分开。目标染色和标定线分别取色，按两端实际可见的有效关联撤销，见[连续帧和遮罩对照](../milestones/m10-skirmish-acceptance.md#batch-f)。前哨站要求预约、驶入并到位，邻近不付费。实测犀牛每次恢复 8、付费 2，余款 1 时不成交。飞碟吸取按 `src/techno.cpp` 2456–2475 的全局 30 帧相位，单次不超过 30，余额 7 只转 7。
