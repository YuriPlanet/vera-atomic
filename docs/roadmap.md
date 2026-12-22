# VERA Atomic 路线图

> **规则与回放格式** · **Rules V46 / State Hash V60 / Replay V60 / .vrules V3 / VAMAP V2** · 更新于 2026 年 12 月 16 日。

[文档目录](README.md) · [架构规格](atomic-engine-spec.md) · [现有基线总差异](reference/vera-base-differences.md) · [M7 验收记录](reference/m7-acceptance.md) · [验收流程](reference/cncnet-and-testing.md#test-flow) · [旧编号对照](#renumber)

## 里程碑总览

前半部记录 M0–M6 已实现的功能与对应版本的验收证据。后半部集中列出[未完成工作](#pending)、[集中复测清单](#playtest-batch)和[后续开发计划](#开发顺序)。本地实现、自动化验证、真人复测分别记录，编号与格式版本相互独立。

| 历史编号 | 实现范围 | 证据入口 |
| --- | --- | --- |
| [M0–M3](#m0) | 工程、规则、实体、事件、战斗与技能 | 黄金 INI、仿真与回放 |
| [M4](#m4) | 客户端、通用运动器、技能与对象合流 | 画布、编队与运动回归 |
| [M5](#m5) | 规模、通行表面、表现、迷雾与并行 | 合成场景与规模实测 |
| [M6](#m6) | 规则与预设、盟苏遭遇战、局内表现、离线前端 v0 | [M6-5h](#m6-5h) · [M6-6c](#client-feedback) · [M6-6d](#m6-6d) · [M6-7c](#m6-7c) · [M6-8a](#m6-8a) |

### 当前基线

- **当前本地验收**。[M8 自动化记录](reference/m8-acceptance.md#m8-f)覆盖三阵营实战基础、战斗时序和世界画面，包含本机三路规则等价、黄金录像及离屏性能对照。真人复测和远端规模流待验。
- **历史范围**。`576a25a7` 的[本地记录](reference/skirmish-pack-visual-audit.md#live-bindings)覆盖 Windows `ci`、`gpu`、`retail`、三路规则等价和两套黄金回放。当时的明文包移除了碎片占位模板，二进制实战包需要重新导出。历史数据见[验收归档](archive/release-history.md)，固定摘要见[规模清单](../.github/baselines/scale-hashes.json)。

<a id="m0"></a>

## M0–M3 · 规则、实体、战斗与技能

- [x] **M0**：8-Crate 单向 DAG、工作区依赖/禁令/行数门禁、分层 INI 与 `@Preset` 展开、静态环检测、6 套黄金 INI 静态编译、MIX/SHP/VXL/HVA/TMP/PAL/CSF 只读解码与 `ArchiveSource`。
- [x] **M1**：代际 `EntityStore`、Q32.32 定点算术、5 级标签与 4 级计数器、真实 `.map` 导入、`RenderFramePacket` 与硬件深度地形/拾取、1,000 实体框选巡逻录像回放。
- [x] **M2**：事件分桶广度优先派生与预算熔断、同步三阶段可改写伤害管线、`ValueExpr`、`SearchArea` 分块索引（`Cone`/`Line`/`IndexTag`）、`Status`、稀疏 `TileEffect` 地格信号、`Sequence` 阶段屏障与 CnCNet L1 本地 `-SPAWN`。
- [x] **M3**：有地图多段选点主动技能、`Container` 容器与 `Attachment` 旋转挂点、变形继承与归属转移、生产队列（现由 `QueueManager.Concurrency` 统一控制并发）、`DataLink`（`Keep`/`Detach`/`Transfer`）与黄金 06 生产里程碑验收。

<a id="m4"></a>

## M4 · 客户端与通用原语

### M4a – M4b & Locomotor V2 · 客户端垂直切片与运动核心
- [x] **M4a–M4b**：统一 60×30 / 15px 投影、`UiBindingPacket`、`BUILDNGZ.SHA` 深度遮罩（已通过 `wrapping_sub(65)` 与原版字节偏置等值对齐）、F3 因果检查与 F5 热重载、`cpal` 音频/EVA、`RouteCycle` 采集、散开/还击、隐形探测与双 AI 无头对局。
- [x] **Locomotor V2**：地形材料 `SpeedByLand`、上下坡倍率、8 向地面手感与 `F`/`O` 客户端拖线/锁阵编队、统一 `VectorBody`、三维冲量与活体抛射、可控 `Flight`、地表扫掠碰撞与碾压。

### M4c · 泛技能化大一统与泛对象收口
- [x] **M4c-1 / M4c-2（PR #61–#64）**：泛技能生命周期合流（主动/队列共享 `CastStep` 与研发）、`DataLink` `Transfer` 筛选与防环、`PriorityTemplates`/`PriorityTags` 排序、纯 INI `UiCanvas` 通用画布与 `OperationStore` 单一操作账本。
- [x] **泛对象与沙盒统一（PR #73–#88）**：`AutoNameTag`、结构化初始场景（墙/树/矿柱/矿田/油井/非排他箱子）与 512×512 2 万实体资源规模验收；全仓统一为 `yr-sandbox`（`yrsandbox.map`）与 7 域仿真结构/8 域集成测试。

<a id="m5"></a>

## M5 · 规模、寻路、表现、迷雾与并行

### M5-1 规模基线
- [x] 建立 20,000 实体的稀疏状态回归，覆盖实际挂载数据的存储与哈希一致性。[规模回归](../crates/engine-sim/src/core/tests.rs)

### M5-2 寻路原生手感对齐、`SurfaceId` 桥梁表面与 `Clearance` 净空图
> 分三批合入：**M5-2A**（[PR #89](https://github.com/YuriPlanet/vera-atomic/pull/89) / V33/V45/V44）、**M5-2B**（[PR #90](https://github.com/YuriPlanet/vera-atomic/pull/90) / V34/V46/V45）、**M5-2C**（[PR #91](https://github.com/YuriPlanet/vera-atomic/pull/91) / V35/V46/V46）；详细规模对比见[版本与规模归档](archive/release-history.md)。

- [x] **A. 核心寻路数值与行为对齐**：`[Pathfinding]` 当时全部参数开放纯 INI 配置，当前分级见 [M6-3](#m6-3)（默认正交/对角 `1000/1004`、`TargetCellCost=true`、`BlockedGoal=Adjacent`、`UnreachableGoal=Stop`、`CornerMode=Loose`、`PathDelay=8`；附加费用按正交基底倍数 `idle_ally=8×`、`enemy_occupied=20×`、`crushable=60×` 统一量纲）；升级为 90° 折角消除 + 严格空闲直段重写；`yr-sandbox` 步兵采用 `SubCellSlots=3`；2 万混战 Linux Ground 均值由 7.932 ms 降至 **3.473 ms**，各 House 穿门升至 88–114。
- [x] **B. 通用 `SurfaceId` 桥梁表面、隧道与 `Clearance` 净空图**：`[SurfaceSpan]` / `[SurfaceLink]` 多层表面与限向连接、同坐标分层独立占位与 `Eff_SetSurfaceSpan` 8×8 局部修补；`1 B/格` 静态 `NavClearance` 宽窄航道与 `Footprint.Surfaces` 海陆混合占地；基面 `SurfaceId(0)` 保持直接数组快路径。
- [x] **C. 可选增量项**：4×4 惰性威胁图（`ThreatAvoidanceCoefficient=0` 时零分配跳过）与 AI 小队 `AvoidThreats`；泛对象动态通行规则表 `PassageRules`（零硬编码兵种分支，支持 `Cost`/`Block`/`Prospective` 与 `OnContact` 开门）；`OutsidePlayableTag` 外域移动；请求内局部走廊摘链 `CorridorRetry` 与 worker 私有表前车轨迹加权 `FollowingTrailMultiplier`。
- [x] **M5-2 搜索底座**：保留直线 probe、8×8 局部修补、每搜索代价缓存、4 worker 只读并行与槽序仲裁、编队二部图和 100,000 搜索预算。S3-0 增加可选的整数距离估算与方向状态。

### M5-P 贴近 YR 表现层对齐
> **架构红线**：本专题所有改动限制在 `engine-client`（必要时在 `engine-render-proto` 补充只读表现提示字段），**严禁污染 `engine-sim` 状态或改变 `state_hash` / 录像格式**；玩法伤害、状态和死亡判定仍严格由仿真原语驱动。
> **配置入口**：P1–P4 使用 Atomic 原生严格 `visuals.ini` / `audio.ini`。素材发现、动作序列和动画均由作者显式声明。运行时只消费 Atomic 原生配置，既有零售外围读取冻结。
> **已核确认**：`BUILDNGZ.SHA` 的非零像素 `wrapping_sub(65)` 与 8 位无符号加 `+191` 完全等价，建筑深度基线已对齐（仅补充核对地基宽 > 7 时忽略 `ZShape` 的边界）；**不复刻** 2×2 粗像素 VXL 深度、256×256 单字节索引离屏面、8 位查表伪半透明、内存不足清空全部缓存与软件环形 `A-buffer`。

- [x] **P1 · 光照系统与全对象目标压暗阴影**：
  - 从 Atomic `visuals.ini` 的 `[Lighting]` 配置环境光、RGB、地面与高程光阶，配合模板格网光源、附加光与空中高度步长，在 `engine-client` 分离强度与色调。由同一原生配置声明地形阴影映射；
  - 阴影渲染统一改为 **GPU 目标像素压暗（Multiply/Darken）** 而非叠半透明黑遮罩；
  - 实现 **VXL 压扁模型阴影**（复制 HVA 帧 0 矩阵并乘压扁/地面斜坡矩阵，航空单位按 0.5 缩放，消费 `Shadow_Point` 离地高度与 `NoShadow`/`ShadowIndex` 开关）、**步兵独立 `INFSHDW.SHP`**、**弹体独立阴影**（剩余高度 > 0 且启用阴影，区别于主体深度）与**地形瓦片/覆层/悬崖阴影**；
  - 现有 8,192 帧 / 128 MB 解码与阴影缓存升级为**有界 LRU 驱逐**（消除超限硬报错）。
  - 原生配置版本本地通过 `ci`、23 项合成离屏 `gpu` 与 15 项 `retail`。两份 500 帧黄金录像与 `927987e` 基线逐字节一致，末帧为 `c54e55dd277b4da1` / `59d120e862f23042`。弹体离屏用例以合成余高验证接收像素和主体遮挡，正式场景从会话读取余高。 [参考源码路径与验收范围](archive/shp-vxl-render-comparison.md#m5-p1-实施前核对)
- [x] **P2 · 原生素材发现链、步兵 `Sequence` 与建筑五件套组合**：
  - 在 `visuals.ini` 声明战区扩展名表、次字符替换、缺失回退及 VXL 四件套发现（主模型 / `%sTUR` / `%sBARL` / 替代体素 `%sWO`）；
  - 在 `visuals.ini` 用强类型结构定义 **42 条步兵动作序列及 32 向帧组跨度映射**（含 `Stride < Frames` 重叠帧组、水域自动切换涉水动作与 8 向/32 向相位映射）；
  - 扩展建筑 SHP 组合能力：主体帧半区钳制（防止越界进后半阴影区）、`Bib` 地基动画、屋顶与地面双门（按黄血切换）、建造/部署/变卖替换动画，以及突破每模板 8 层限制的**状态驱动多动画槽**（支持受损火焰、停电切换与驻军动画）。
  - 本地通过 `ci`、23 项离屏 `gpu` 和 15 项 `retail`。两份 500 帧黄金录像与 `927987e` 基线逐字节一致，末帧 `c54e55dd277b4da1` / `59d120e862f23042`。沙盒零售档覆盖重型坦克自动部件、干地步兵和低电建筑标记，涉水、双门及替换体采用合成验收。 [参考源码与验收范围](archive/shp-vxl-render-comparison.md#m5-p2-实施前核对)
- [x] **P3 · 独立 SHP 动画池、层排序微调、持续粒子与弹体姿态**：
  - 原生 `visuals.ini` 的独立瞬时与附着 SHP 动画池覆盖炮口、弹体到达、受击、已观测弹头的致死动画和建筑多格延时爆炸。支持 `AnimList`、25/50/75% 不透明度、`Flat` / `Tiled`、`ZAdjust` / `YSortAdjust` 以及原生 `audio.ini` 起止音效；
  - 实现**持续跟随粒子发射器**（受损载具持续冒烟与指向目标火流，配合粒子亚帧插值）；
  - 补齐体素弹体按速度矢量自动旋转（水平 + 俯仰）、炮管三段枢轴链、VXL 相邻朝向四元数 Slerp 插值与 `FirersPalette`；
  - 合成离屏用例验证动画透明与摆放、排序和弹体旋转。沙盒验证低血量烟雾与主动瞄准粒子。无头验收维持 Rules V35、State Hash V46 与 Replay V46。 [参考源码与验收范围](archive/shp-vxl-render-comparison.md#m5-p3-实施前核对)
- [x] **P4 · 状态合成染色、体素残骸与视觉对照验收**：
  - 原生 `[StateTint:模板:名称]` 组合标签、状态、房主计数器、RGB、强度和闪烁。体素光照增加 17 级漫反射和 Blinn–Phong 高光；
  - 体素碎片有滚转、落地和定时退场。同帧匹配的 `ProjectileArrived`、`DamageApplied` 和 `EntityDestroyed` 合并内置闪光。沙盒配置真实 SHP 命中爆炸；
  - `yr-sandbox` 以固定相机、朝向和光照做像素对照，记录 20,000 实体同屏的实际准入、绘制批次和离屏耗时。两份 500 帧黄金回放保持一致。 [对照路径及离屏实测](archive/shp-vxl-render-comparison.md#m5-p4-实施前核对)

### M5-3 32 玩家战争迷雾与雷达权限
- [x] **M5-3A**。每格维护 32 位探索和实时视野位图，使用引用计数增量更新。规则提供 `[FogOfWar]`、`Vision.Radius`、限时揭幕、重盖和房主雷达条件。按观察方过滤快照与瞬态提示。 [原生规则入口](manual/02-entities-and-world.md#战争迷雾和雷达条件)
- [x] **M5-3B**。观察方格网接入 GPU 黑幕、迷雾边缘和单位渐隐，支持可选的 `SHROUD.SHP` / `FOG.SHP` 遮罩。客户端保存静态建筑残影，在线小地图按格显示，雷达休眠时停止实时标记和交互。延续 V36 / V47 / V47。 [沙盒演示与视觉字段](manual/06-visuals-audio-ui.md#战争迷雾建筑残影与雷达)
- 本机 RTX 5060 / Vulkan 在 1920×1080 离屏提交 20,000 个完全入镜的实例。雾图稳定时 P50/P95 为 6.440 / 7.676 ms，每帧重传雾图时为 5.852 / 7.391 ms。 [场景、测量方法和边界](archive/shp-vxl-render-comparison.md#m5-3b-离屏像素与规模验收)

### M5-4 实证只读并行化与渲染性能收口
- [x] **M5-4A**。按阶段实测选定 `SearchArea` 自动索敌，使用同一只读视图并行计算候选，再按既有游标顺序扣减预算并复核提交。显式配置 1、4、8 个工作线程。混战、迷雾和两份 V47 黄金录像在 Windows 与 Linux 上逐帧一致。 [前后剖析与同程序对照](archive/release-history.md#5-m5-4a-只读武器索敌)
- [x] **M5-4B**。复用观察方快照缓冲，跳过未配置的场景扫描，以硬件实例化绘制世界精灵。20,000 个实例完全入镜且零遗漏，每帧世界精灵上传从约 7.68 MB 降至 1.44 MB，固定离屏画面 RGBA 逐字节一致。 [同机分段剖析与像素对照](archive/shp-vxl-render-comparison.md#m5-4b-同机离屏对照)
- [x] 步兵同格多子位（`SubCellSlots=1|3|5`）已由 PR #83 交付并通过 20,000 实体双平台规模验收（`yr-sandbox` 对齐原版配置 `3`）。

---

<a id="m6--单机规则表现与可玩闭环"></a>
<a id="m6"></a>

## M6 · 规则、遭遇战与局内表现基线

[规则参数对照](reference/skirmish-pack-yr-parity.md) · [表现验证](reference/skirmish-pack-visual-audit.md) · [离线前端 v0](#m6-8a)

<a name="v1-schema"></a>

### M6-1 · Schema 极简收口（原 V1-1A/B）

此项拆为 V1-1A 与 V1-1B 两个顺序批次，V38 / V49 / V49 为 V1 Schema 稳定编码基线。规模、录像及性能对照各自的验证范围见上方记录。

- [x] 补齐 `Eff_SearchArea` 按落点坐标中心搜索能力，将 `Warhead` 溅射几何迁至通用 `SearchArea` 效果器包，内核保留 `Verses` 护甲倍率表与 `WarheadId` 标识。
- [x] 清理历史 Schema 残余：`Locomotor.CrushTags` / `CrushFilter` 并入 `PassageRules`、`[WeaponSlot]` 收归 `[Ability]`（合并连发与自动槽序）、移出 `Appearance.Alpha` / `Component::Appearance` / `UiSlot.Color` / 空壳 `UiPanel` 等纯表现字段、移除 `GroundTrack` / `GroundWheel` / `Infantry` 别名、消除冗余强制 `Components=` 声明，并移除 `NativeFields=yes` 历史入口。
- [x] 扩展 `@Preset` / `PresetCompat` 支持非实体节（如 `Ability` / `Effect` / `Locomotor`）挂载，夯实“引擎开发者维护预设、Mod 作者使用成品高级标签”分工。

### M6-2 · `.vrules` 二进制规则导出与加载（原 V1-2）

- [x] 在定型 V1 Schema 上实现 `.vrules` 离线编译导出、校验与运行时直接加载：`PresetPack` 支持 Mod 纯 INI 挂载预设，`RuntimeRules` 支持直接启动（容器头包含版本、载荷类型、指纹、长度及覆盖头部与载荷的 `SHA-256` 校验）。
- [x] 默认剥离源码路径、行号、注释、`@Preset` 定义及内部 `Event` / `Effect` / `ValueExpr` / `Filter` / `SearchArea` 节名；外部表现、场景和 AI 按名称引用的允许类型需在对应节声明 `@PublicBinding=yes`，其中 `Condition` 可供 UI 与 AI 使用。公开的 Ensure Tag/UiSlot 按预设声明保留；`--strip-all` 完全去符号，需要名称绑定的场景应使用默认模式。
- [x] 规模回归门禁：Windows/Linux 的 32 玩家、20,000 实体 mixed/fog 验收按 1/4/8 工作线程比较规则包与原生输入的 500 帧哈希；具体运行结果见对应 PR 的验收记录。

<a id="m6-3"></a>

### M6-3 · 原语去重与寻路分级（原 V1-3）

子格数由实体声明，队列的并发数由工位决定。五类[运动预设](manual/07-presets-cookbook.md#运动预设)的简写与显式调用共用校验。[寻路](manual/03-movement-and-map.md#寻路设置)保留 7 项常用与 21 项进阶配置。

[寻路和运动实测](archive/release-history.md#m6-3-寻路与运动)记录三组搜索代价、抵达率、耗时和回放差异。

**独立五子格规模夹具**。25 列满排时，默认让格会在回收命令发出前移走接替者。仅此夹具显式指定 `IdleAllyCost=100`，使穿越闲置友军的代价高于绕开队形。Windows Release 在 32 玩家、20,000 实体、500 帧下验证 32 次原槽回收、64 个受令单位移动与其余单位原位不动。保留小队回归并补充满排用例。遭遇战包与引擎默认值保持不变。

<a id="m6-3a"></a>

### M6-3a · 统一操作结算与原语类型校验

- **技能执行**。所有队列订单在工时完成后挂载同一种施法会话。产物和效果可以组合提交。订单保留工位，后续连发由会话独占计时。免费与收费的瞬发攻击、序列效果共用有效写入判定，空效果不会触发冷却。工位等待、出厂受阻和本帧预算耗尽分别处理，未获检查预算的操作保留原排序。按次计费、缺钱唤醒、暂停和取消覆盖 [纯 INI 回归](../crates/engine-sim/tests/production/burst_lifecycle.rs)。
- **规则边界**。目标类型决定预设默认值是否相等。字面量、`Calc` 与二进制规则共用时序及费用约束。共享槽位要求排他占格，模板和初始状态统一验证控制器，运行中出现不兼容覆写时暂停并报告。瞬移拒绝无效速度和转向键。详见[预设手册](manual/07-presets-cookbook.md)、[移动手册](manual/03-movement-and-map.md)与[技能手册](manual/05-abilities-and-econ.md)。
- 同场景多线程录像与操作结算结果见[阶段验收](archive/release-history.md#m6-3a-操作结算)。

<a id="m6-3b"></a>

### M6-3b · 自动化测试分层与规模回归

- PR 保留 Windows、Linux 两项检查，按差异选择文档、手册原稿或完整门禁，Rust 作业启用构建缓存。
- Windows 本地通过 52 项离屏、1 项字体与 29 项零售测试，含战术光标和集结点像素回归。CI 枚举所有忽略测试，未归类即失败。
- [远端规模验收](reference/cncnet-and-testing.md#test-flow)分为常规和完整两档。两档都校验固定指纹、逐帧流和录像，完整档加测串行对照及细分压力场景。实际结果以对应提交的运行记录为准，历史规模耗时仅适用于当时场景。

<a id="m6-4"></a>

### M6-4 · 遭遇战预设库与等价门禁（原 V1-4）

**已接入完整 CI，格式不变。** 主仓永久保留明文 INI 为单一真相。二进制库与运行包均为可再生的分发产物。

- [x] [yr-core 库](../crates/engine-client/scenarios/skirmish-pack/yr-core/library.ini)提供 48 个预设及 32 组 `PresetCompat` 映射。基地车和步兵形态切换、发电与低电、双矿货、油井、生产队列、三级晋升、围墙与移动参数通过通用原语展开。[宿主](../crates/engine-client/scenarios/skirmish-pack/rules/rules.ini)保留实体数值、科技条件、公开符号和表现绑定。
- [x] [三路独立输入回归](../crates/engine-client/tests/yr_core_equivalence.rs)实际调用 `export preset` 与 `export skirmish`，比较规则指纹、编码字节、公开绑定以及初态和每帧的 `state_hash`。命令由第一路生成，三套仿真使用同一命令序列。

| 独立输入 | 验收路径 |
| --- | --- |
| [完整明文入口](../crates/engine-client/scenarios/skirmish-pack/rules.ini) | 读取库与宿主的全部 INI 层，直接编译 |
| `yr-core.vrules` 与宿主 | 只读取宿主子目录的 INI，挂载库后独立编译。缺库必须失败 |
| `skirmish.vrules` | 由独立无头进程从完整明文导出，第三路仅加载运行包 |

**当前采矿回归**。盟苏预设使用定时采集、混装续采、固定泊位与卸货结算。地面倒车由客户端表现。当前合成地图回归保留第 750 帧检查，延长到第 1300 帧以核对两方交货。第 1301、1302 帧追加兵营断电与复电。CMIN 现可传送返厂，仓储经济未启用。详见[遭遇战对照](reference/skirmish-pack-yr-parity.md)。

**预设迁移时的实测**。基线 `a452e4bd` 的运行包与迁移后两种导出逐字节相同。32×32 合成平地图上，盟苏双方与中立方的 750 帧回归末帧均为 `4886ac96b8bb67ba`。覆盖展开与收车、低电恢复、并行建造、两种矿货入账、油井首次与周期收益、步兵部署及晋升。该结果限于此命令流，未覆盖地图内联补丁或真人手感。详见[预设手册](manual/07-presets-cookbook.md#yr-core)。

<a id="m6-5"></a>

### M6-5 · 地面运动与遭遇战（原 S3-0、S3-T）

- 早期 **S3-0 / S3-T / S3-0b–0f 与通用向量运动器收口**（Rules V39–V42）详见 [历史版本、回放哈希与规模归档](archive/release-history.md#四s3-0-寻路与驾驶专题历史记录pr-107111)。

- 核对 `vera-mod-base` `2b49b6823` 的 `src/sim/pathfinding/core.rs`。参考实现的 `1.009` 比较只允许重新判断部分已登记候选，已登记节点的路径代价仍只写一次。[M6-3](#m6-3) 已将 `ExpandOnce` 固化为唯一策略，首次展开前允许更低代价替换，展开后闭合。已删除 `WriteOnce`、`Exact` 及闭合策略配置键。默认启发式不承诺严格最短路。
- 核对 `src/sim/movement/walk_admission.rs` 与 `src/sim/movement/walk_head.rs` 的子格目标与占用。Atomic 在宽松角模式按实际斜线校验经过的格。慢速单位停在空侧格时把占位迁到侧格，继续持有原定目的格的租约。严格角模式以及斜线侧格被占或不可通行时使用公共角点。
- 核对 `src/sim/movement/scatter.rs` 的整格占用者筛选。Atomic 在有界探测中安排多层让格，按实际腾空顺序取得租约。同格共享占用者有合法出口时可成组让开。终点附近按阻挡者记录已尝试的让格请求，并保留近停和通行校验。
- **历史对照，早于 M6-3。** Windows 同机使用同一 Release 二进制复测 32 玩家、20,000 实体、500 帧单 worker 混战。两种闭合策略各运行两次。`WriteOnce` 取出 5,666,932 个搜索候选并检查 46,491,766 次格代价，步进 P95 为 16.40–17.09 ms。`ExpandOnce` 取出 5,670,037 个搜索候选并检查 38,626,486 次格代价，步进 P95 为 13.75–14.31 ms。

- **地面炮弹**。对照 `vera-mod-base` 的炮口、射距重力求解与投影流程，增加纯 INI `LaunchOffset`，地面炮弹用距离求解定点弧线。坦克炮弹启用飞行阴影，保留地形碰撞和着弹伤害。范围、参考源码和原版差异见[遭遇战对照表](reference/skirmish-pack-yr-parity.md#武器与弹头)。

<a id="m6-5g"></a>
<a id="s3-0g-盟苏基础遭遇战"></a>

#### M6-5g · 盟苏基础遭遇战（原 S3-0g）

- `skirmish-pack` 扩充为盟苏双阵营基础建造和步坦生产树，并在后续接入已有引擎机制与表现/音频/UI 项（并行防御队列、集结点、`SortWeight`、受损载具减速、3 级老兵、FFA 胜负结算、部分损伤烟雾与 HE 步兵死亡帧近似、EVA 区分与顶部设置按钮）。 [原版数值核对与手测范围](reference/skirmish-pack-yr-parity.md)

<a id="m6-5h"></a>
<a id="s3-0h-遭遇战功能待排期"></a>

#### M6-5h · 建造、采矿、指令与四槽机场（原 S3-0h）

- 建造预览和提交共用足迹邻接，待放蓝图不供视野。工程师点击目标后趋近并复验，建筑维修可开关，供电随实际受伤、治疗更新。
- 以生产价格和敌方损失价值累计经验，GI 两形态继承计数器。按住 `Ctrl` 可对地格与可见友军强攻，自动索敌仍受敌我关系限制。
- 普通矿独立生长、扩散，宝石不再生。CMIN 驶入许可距离后走泊位传送，HARV 全程地面返厂。
- 空指部四槽预约、起降、补弹与失去基地后的改降已接入。韩国生产 BEAG，其余盟军生产 ORCA。详见[核对与自动化证据](reference/m6-5h-audit.md)和[遭遇战对照](reference/skirmish-pack-yr-parity.md)。
- [现场复验](reference/m6-5h-field.md)记录首轮五项回归和后续返航盘旋、移动阴影、兵营遮挡与战车厂出厂时序。

<a id="m6-6"></a>

### M6-6 · 地表与战场表现

<a id="m6-6a"></a>
<a id="s3-1a-地表与地图视觉"></a>

#### M6-6a · 地表与地图视觉（原 S3-1a）

- 只读核对 `vera-mod-base` 的 `2b49b6823`。`src/map/lat.rs` 按 Rough、Sand、Green、Pave 顺序选过渡瓦片，使用 N/E/S/W 邻格掩码、战区豁免和两遍坡角修整。Atomic 在构建静态地图后独立修正视觉索引，验收逐格比较高度、坡码、阻挡和地面类型。
- `src/render/palette_textures.rs` 与 `src/render/terrain_draw.rs` 提供地形色板与批次绘制参考。`src/render/pixel_fx_sparkles.rs` 是独立的水面像素闪光。Atomic 的 `240..=246` 色位循环采用原生表现配置，验收对比动画与静态像素、地形批次数和客户端耗时。
- `src/render/smudge.rs` 在本格地表绘制后处理弹坑或焦痕的覆盖范围。`src/map/lighting.rs` 提供零售场景基础环境色与高度项。`src/render/overlay_atlas.rs` 及 `src/app/presentation/instances/overlays.rs` 提供覆盖物素材、地面深度和遮挡参考。验收分别检查贴坡与实体遮挡、发光与地表色温，以及只读覆盖物映射。
- 正版素材离屏回归验证六个战区的两阶段弹坑和焦痕。`The Alamo` 验证 `CAFNCP` 与地图环境光，`Anytown` 验证 `CAFNCB`、`CAFNCW` 和 `CAKRMW` 的实际使用帧。另有像素回归覆盖水色循环、未探索锚点和地表遮挡。
- Intel Arc 140T / Vulkan、1920×1080 的同机离屏 A/B 每组取 60 帧。20,000 个实体全部入镜，地形保持 1 个绘制调用，128 处同材质痕迹增加 1 个透明绘制调用。25% 水面的关闭与开启 P95 分别为 16.99–18.12 和 17.37–18.59 ms。全水压力场景分别为 16.48–16.58 和 18.39–20.27 ms。测量覆盖绘制提交与 GPU 完成等待，使用调试构建的合成场景。

<a id="m6-6b"></a>
<a id="s3-1b-画面hud-与战斗特效"></a>

#### M6-6b · 画面、HUD 与战斗特效（原 S3-1b）

- 以 `883f94b1` 的《The Alamo》第 90 逻辑帧作为像素对照基线。只读核对 `vera-mod-base` 的 `2b49b6823`。`src/render/palette_light.rs` 与同目录 shader 提供色板编码空间调色，`src/render/shroud_buffer.rs` 提供地图羽化、遮罩与合成顺序，`src/app/input/camera.rs` 以可玩区与战术视口限制镜头。
- `src/sim/building_art.rs`、`src/app/presentation/building_anim.rs` 与 `src/sim/building_construction.rs` 提供建筑主体施工阶段和独立附件的衔接。`src/ui/sidebar/layout_spec.rs`、`src/app/presentation/sidebar_render.rs` 与 `src/render/sidebar_chrome.rs` 提供侧栏资产位置、按钮状态与滚动边界。
- HUD 和世界 SHP 共用色板解码。HUD 像素对比按原始截图 RGB 统计，分别报告完全相同、最大通道差不超过 4 与至少为 16 的占比。
- `src/render/electric_bolt.rs` 及 `src/app/presentation/electric_bolts.rs` 提供多股折线和寿命；`src/render/laser.rs` 及 `src/app/presentation/lasers.rs` 提供光芯、外晕和分段淡出；`src/render/radiation_beam.rs` 及 `src/app/presentation/radiation_beams.rs` 提供波束的分段与衰减。Atomic 的染色仅投射到客户端地表，不参与辐射伤害。
- `src/render/terrain_ion_blast.rs` 提供战术区调色，`src/app/presentation/screen_shake.rs`、`src/app/presentation/combat_lights.rs`、`src/app/presentation/line_trails.rs` 提供相机偏移、短时光源、轨迹与退出清理。Atomic 接入规则已输出的表现事件，特效参数和绑定由原生 `visuals.ini` 声明。
- 基地车展开在 `Eff_TransformEntity` 中声明 `Offset=-1,-1`，收车声明反向偏移。地面占格事务统一校验偏移后的格点和足迹。建筑源图保持原锚点，展开表现由成功提交的变形事件起播。 [实体变形](manual/02-entities-and-world.md)
- PR #117 新增纯 INI `PendingBlueprint=Show|Hide`（默认 `Show`，`skirmish-pack` 全部 16 个可建建筑设 `Hide`），隐藏待放蓝图本体/选区/小地图/血条/敌方快照，并在放置模式下在光标处渲染绕过黑幕涂黑（`ignore_fog`）的 0.5 透明度预览。 [视觉配置](manual/06-visuals-audio-ui.md)
- [当时的本地回放与规模读数](archive/release-history.md#基地车与建筑预览)。
- 对照 `src/render/native_z.rs`、`src/render/zsprite_shader.wgsl` 和 `src/render/foot_depth.rs` 的底边行梯度、附着基准与低处崖脚条件。Atomic 将移动精灵的局部深度与体素内部光栅化分开，世界绘制与点选共用深度顺序。 [地形遮挡配置](manual/06-visuals-audio-ui.md#移动精灵与地形遮挡)
- 零售离屏验收覆盖 HTNK 与 AMCV 在坡底、坡中、坡顶和接缝的完整轮廓，高崖与建筑对 HTNK 的遮挡，以及两种矿石共 48 组单位与生长阶段组合的遮挡与拾取顺序。

<a id="client-feedback"></a>

<a id="m6-6c--shp-战斗与建筑动画本地实现待集中手测"></a>

#### M6-6c · SHP 战斗与建筑动画（本地实现）

本项沿用客户端动画池、图层与碎片预算。只读采集补充实际销毁技能及成功落位的生产者，维持规则、伤害、退款、占格和五项格式。详见[表现核对与验证范围](reference/skirmish-pack-visual-audit.md#m66c)及[编写手册](manual/06-visuals-audio-ui.md#shp-lifecycle)。

- [x] [YR-Core](manual/06-visuals-audio-ui.md#视觉预设) 共享步兵、工程师、部署、载具、建筑与战机外观。迷雾遮罩按八邻域组合选择边缘，完整菱形修补上沿漏亮。
- [x] 步兵按弹头选择原死亡序列或独立 SHP。普通建筑沿用各自火点及 50% 阈值。16 种建筑使用维修扳手、独立碎片列表及建造层逆播。成功落位只触发实际建造厂的一轮工作动作。
- [x] 通用飞行烟尾及八向燃烧死亡有独立 INI 夹具。实战包保留三条浅色线尾，未添加不存在的燃烧弹头。

<a id="m6-6d"></a>
<a id="m6-6d--枪火弹体线尾与碎片动画复核本地实现待集中手测"></a>

#### M6-6d · 枪火、弹体线尾与碎片动画复核（本地实现）

依据 VERA `2b49b6823` 的 `src/sim/combat/fire_coord.rs`、`src/app/presentation/line_trails.rs`、`src/sim/anim_class/ai.rs` 与 `src/app/presentation/instances/overlays.rs`，逐项对照 YR 原始声明和 Atomic 离屏图。详见[参考调用链、实测与保留项](reference/skirmish-pack-visual-audit.md#m66d)。

- [x] 恢复四组八向 MGUN 第三次亮帧，修正固定建筑瞄准时的火点。保留已交替的 FV 连射起点，去掉未声明炮口动画时的额外闪光。三条 DRAGON 线尾按配置衰减。
- [x] 统一独立动画、碎片落地和尾烟的分段透明度。区分固定节拍与按速度档换算的每图驻留时间，按全局逻辑帧间隔放烟。
- [x] 复查三种建筑活动段、火点、维修扳手、逆播和沙盒体素碎片。未更改仿真、规则包格式或回放基准。
- [x] 表现层复核。变卖按来源技能独立过滤，切速保留动画进度，烟尾按发射序号轮换。碎片共用运动参数，接入矿车轮胎、战机和围墙爆炸、瞄准点命中动画及片段音效。参见[实战对象覆盖与保留项](reference/skirmish-pack-visual-audit.md#live-bindings)。

### M6-7 · 局内操控反馈与音频

<a id="m6-7a"></a>
<a id="s3-2a-战术光标与集结反馈"></a>

#### M6-7a · 战术光标与集结反馈（原 S3-2a）

配置见[战术光标、军衔、载荷与集结点](manual/06-visuals-audio-ui.md#战术光标军衔载荷与集结点)。

只读核对 `vera-mod-base` 的 `2b49b6823`，范围如下。

- `src/render/cursor_atlas.rs`、`src/app/input/cursor.rs`、`src/app/input/camera.rs` 提供图源、帧段、动画节拍、热点与边缘方向。`src/app/persistence/options_profile.rs`、`src/app/input/dispatch.rs`、`src/app/input/radar.rs`、`src/app/input/context_order/action.rs` 和 `src/app/input/context_order/click_command.rs` 用于核对经典左键操作优先级、右键取消、雷达与可选右键下令。
- `src/render/selection_overlay.rs`、`src/app/presentation/ui_overlays.rs`、`src/app/presentation/render/object_extras.rs` 和 `src/rules/object_type/queries.rs` 用于核对军衔、矿货帧、槽数和定位。Atomic 按血条锚点定位，矿货仅本地选中时显示。
- `src/app/presentation/render/build_instances.rs` 调用 `src/app/presentation/target_lines.rs` 绘制本方工厂集结虚线。预设采用 5 实 3 空、两行所属方色加一行黑边。参考实现的相位周期为 15，Atomic 按虚线长度循环，终点增配几何旗标。

Windows 本地通过六战区规则绑定精简往返、正版素材解码、合成与正版离屏像素测试。两套 500 帧录像在 1、4、8 worker 下与本批起点逐字节一致。Intel Arc 140T、Vulkan、1920×1080 调试构建各测 60 帧，20,000 实体全不透明与九成不透明场景 P95 分别为 15.66 和 27.73 ms，均无精灵遗漏。全不透明场景再叠加 100,000 个合成载荷格时 P95 为 34.39 ms，1 次主体绘制加 2 次纹理绘制。计时含动态上传至 GPU 完成，不含构造场景及回读。

2026 年 12 月 12 日，用户确认 CnCNet `-SPAWN`《The Alamo》两分钟手测通过，Release 客户端 SHA-256 前缀 `7A8D5619`。未提供异常现场包。跨平台规模校验以 CI 为准。

<a id="m6-7b"></a>
<a id="s3-2b-局内音频"></a>

#### M6-7b · 局内音频（原 S3-2b）

只读核对 `vera-mod-base` 的 `2b49b6823`，范围如下。

- `src/app/audio_runtime.rs` 调度音乐和语音。`src/audio/theme.rs` 选择后续曲目，`src/audio/music.rs` 处理播放结束、暂停和音量。Atomic 在现有音频回调中按采样位置顺序换曲。
- `src/app/presentation/building_anim.rs` 到 `src/audio/sfx.rs` 的监听器按水平偏移和视口外距离计算声像与增益。`src/audio/arbiter.rs` 与 `src/audio/sfx/playback.rs` 用于核对请求仲裁和播放。Atomic 在并发与冷却判断前过滤超距请求。
- `src/app/loading/transitions.rs`、`src/app/match_runtime/restore.rs` 绑定观察方上下文，`src/audio/vox.rs` 与 `src/rules/sound_ini.rs` 选择语音列。Atomic 直接按观察方 Side 查询原生事件覆写。

本地验收覆盖曲目衔接、暂停恢复、声像与裁切、设置滑块、阵营及模板回退、无声卡降级和正版档案解码。六战区绑定精简往返通过，两套 500 帧黄金录像在 1、4、8 个 worker 下分别与 V58 基线逐字节一致。2026 年 12 月 12 日，用户确认使用 Release 客户端（SHA-256 前缀 `99A3B3BD`）在 CnCNet `-SPAWN` 的《The Alamo》（URBAN）完成盟苏各两分钟手测，并确认首曲结束后自动换曲。未收到异常 F9 现场包。[配置说明](manual/audio.md#播放列表) · [素材核对表](reference/skirmish-pack-yr-parity.md#s3-2b-音乐和阵营播报)

<a id="m6-7c"></a>

<a id="m6-7c--指令选中与-hud-反馈原-s3-3本地实现待集中手测"></a>

#### M6-7c · 指令、选中与 HUD 反馈（原 S3-3，本地实现）

沿用 [M6-6c](#client-feedback) 的只读展示边界。复用当前命令、编队、观察帧与占位数据，不改变仿真状态和格式。详见[配置手册](manual/06-visuals-audio-ui.md#tactical-feedback)与[VERA 调用路径、词典和验证记录](reference/skirmish-pack-visual-audit.md#m67c)。

- [x] 移动绿线与攻击红线按逻辑帧计时。Shift 点空地追加移动并显示剩余路径点折线。选中或悬停时在血条左上显示本方编队号 1–9，避开军衔和矿货格。
- [x] 悬停名称优先使用显式配置和本地化表，缺省复用生产按钮文字，每次重绘复核迷雾、隐藏对象和待放蓝图。
- [x] 阵营布局、资金滚数、电力过渡、雷达开合和待放标签沿用既有实现，Cameo 保留已有 READY。
- [x] 左上角有界战术消息。保留矿车货格，战机空弹时隐藏弹药格。乘员格使用真实容器夹具验收，本批未给实战单位添加运输能力。

<a id="m6-8a"></a>

### M6-8a · YR 风格 INI 离线编译前端 v0

[编译器说明书](manual/yr-compiler.md) · [输入夹具](../crates/engine-client/tests/fixtures/vera-yr/) · [自动回归](../crates/engine-client/tests/yr_compiler/mod.rs)

- [x] 在 M6-4 的盟苏明文包上应用规则、美术、音频差异及独立 Atomic 补丁，保留 YR-Core。默认输出明文，可导出带绑定的运行包。首版不含 Ares 或 Phobos。
- [x] 从注册表与图像推断普通步兵、工程师、可部署步兵和常规车辆。验证盟苏生产权限、扣款、出厂、选中语音、占领、部署往返、供电和退款。
- [x] 空差异的两种产物与基础包对比公开绑定及 1302 帧状态。含新增对象的明文包和运行包逐帧对比至第 1200 帧。范围为合成地图上的固定命令流。
- [x] 使用本机正版《The Alamo》分别加载盟军明文包和苏军运行包。通过 CnCNet 局内装配入口各推进 90 帧。

<a id="m6-8a--三大支柱正交性与运动策略收口"></a>
<a id="pillar-policy"></a>
#### 同期交付 · 三大支柱正交性与运动策略收口

- **泛对象化**。非排他对象与蓝图共用逐格地表预检。预散开按效果解析结果评估单一接触效果，直接、具名、集合和序列包装遵守同一边界。
- **泛技能化**。`ChargeModifier` 明确工时倍率，`ProductPlacement` 明确产物落点。`RouteCycle.MixResources` 控制选矿，`SharedCapacity` 限定转入总量。两类转账共享账本，保留同仓换算时的净增量。
- **通用运动器**。`BrakeFloor`、`FlightGuidance`、进场参数和 `LandingRadius` 由规则控制。当帧转正后按直行速度推进，仍在转向且允许移动时才使用转弯速度倍率。格内弧遵守剩余转角预算。子格斜穿、让格、连续弯道与帧内余量按当前表面校验，跨层链接另行准入。
- **验收范围**。用合成地图验证叠层占格和连续弯道，保留 `yr-sandbox` 仅作原语试验与自动回归。规则编码按开发期合同就地更新。M6-8a 当时两套 500 帧录像重录末帧为 `8f8eebce2ffb7ce0`（移动）与 `90f79ea20686cae7`（战斗）。
- **双平台确定性**。Windows 与 Linux 的 `standard` 产物每平台 20 条 500 帧流逐帧一致，6 份黄金录像及对象录像逐字节一致，满世界变形末帧相同。混战和迷雾分别核对 1、4、8 worker、观察开关和编译包，摘要见[固定基准](../.github/baselines/scale-hashes.json)。

---

<a id="pending"></a>

## 未完成工作与后续里程碑

**优先还原 YR 1.001 与 Ares 3.0 的实际游戏行为。** 同一场景先核对 YR 基线，再按 Ares 配置验证触发条件、时机、可见结果和失效处理。用 Atomic 原生 INI 与预设表达这些行为，无需复刻内部实现。VERA 独有的增强功能单列选配，不阻塞后续里程碑。

<a id="当前基线与集中复测"></a>
<a id="playtest-batch"></a>

### 集中复测与版本验证

沿用 [CnCNet 手测清单](reference/cncnet-and-testing.md#playtest)，累积一批表现改动后统一进行。使用明文遭遇战包，通过 CnCNet `-SPAWN` 在《The Alamo》分别开普通盟军、韩国、苏军，每局至少两分钟。记录地图、战区、构建和结果。异常用 `F9` 留档，动画与闪烁另留连续帧证据。

- [ ] **M4a–M4b**。核对基本操控、设备音频与 GPU 画面流畅度。
- [ ] **[M6-5h](#m6-5h)**。复验[现场问题](reference/m6-5h-field.md)，重点看高地机场与密集停机坪的出击、返航姿态、断电补弹时机及矿厂高负载排队。现场地图与《The Alamo》分开记录。
- [ ] **[M6-6c](#client-feedback)**。检查建筑落位吊臂、半血火点、维修恢复、变卖逆播、战损碎片、步兵死亡与遮挡。
- [ ] **[M6-6d](#m6-6d)**。检查不同朝向的机枪火点、IFV 连射、导弹线尾和多人交战时的烟团能见度。
- [ ] **[M6-7c](#m6-7c)**。复查两种下令键位、Shift 追加、目标消失、编队、名称、消息、矿货和战机发射与补弹。
- [ ] **远端验证**。发布时对实际提交补跑 Windows / Linux 双平台门禁，按构建单独记录。既往版本的手测和规模数据只证明对应版本。

### 早期里程碑遗留工作

- [ ] **M4c 区域监听**。补齐区域进出监听（`OnEnterArea`），与 [M10-1](#m10-1) 的状态及事件边界一并评估。
- [ ] **M4c-3 性能剖析**。对 20,000 实体混战采集火焰图，量化实体标签堆分配、`EffectiveModifiers` 与热路径开销，优化后复验逐帧哈希。
- **已归入后续专题**。M6-5h 的仓储与驻军归 [M10-2](#m10)，美国空指部归 [M8-0](#m8-tech)，伞兵归 [M10-9](#m10-rosters)，多势力 AI 归 [M11-1](#m11)。M6-8a 生成包适配与手测归 [M11-3](#offline-migration)，作者工具归 [M13](#m13)。

### 开发顺序

**M8 已完成本地自动化验收。** [M7](reference/m7-acceptance.md) 与 [M8](reference/m8-acceptance.md#m8-f) 的手感和画面统一复验。下一项为 [M9 统一 Theater、地图生态与陆海通行](#m9-map)，VERA 独有辅助功能归 [M11-4](#m11-4)。

| 编号 | 范围 | 当前状态或完成条件 |
| --- | --- | --- |
| [M7](#m7-client) | 选择、雷达、侧栏、操控与音频 | 待集中复测可读性、操作一致性和密集播报 |
| [M8](#m8-world) | 三阵营基础、世界绘制、战斗节拍与动态反馈 | [本地自动化通过](reference/m8-acceptance.md#m8-f)，待真人与远端复验 |
| [M9](#m9-map) | 统一 Theater、地图生态、桥隧、寻路与基础海军 | [六阶段计划](reference/m9-plan.md)，一个完整 PR |
| [M10](#m10) | 高阶玩法、生产准入与三阵营科技树 | [生产与解锁](#m10-tech)先验证通用条件，再扩充国家、尤里和中立科技 |
| [M11](#m11) | 多势力 AI、存档与离线迁移 | 先验证单机对局与续跑，稳定后扩展生成包 |
| [M12](#cncnet-l2) | CnCNet L2 与联机终验 | 依赖单机闭环和确定性快照 |
| [M13](#m13) | 分发与作者工具 | 依赖稳定的规则及内容格式 |
| [M14](#m14) | 立体地图与战役 | 长期候选，另行论证 |

- **共同约束**。表现参数走 Atomic 原生 INI，玩法由通用原语和明文 YR-Core 组合。实现前核对参考调用链、词典与原版声明。保持局内边界，不引入旧 INI 运行时直读，不追逐旧硬件降色、旧光栅缓存或历史浮点怪癖。沿用[工程合同](../AGENTS.md)与[五档验证](reference/cncnet-and-testing.md#test-flow)。

<a id="gap-routing"></a>

### 差异如何排期

[现有基线总差异](reference/vera-base-differences.md)已按 M7 收口后的 `925b9925` 与 VERA Base `2b49b6823` 统一合并；M7 已落地项的验证明细见 [M7 验收记录](reference/m7-acceptance.md)。按下表分配后续任务，实际验收以对应场景的运行结果为准。

| 差异来源 | 先做 | 依赖与验收边界 |
| --- | --- | --- |
| [HUD 与音频残余差异](reference/vera-base-differences.md#hud-ui) | [E23](reference/m8-acceptance.md#m8-e23) 已核对选框、图标提示、三阵营主题和声音权限，按[集中复测清单](#playtest-batch)检查操作手感 | 单栋关电已接入。超武倒计时归 M10-5，聊天、实时外交与观察席归 M12 |
| [世界表现与渲染差异](reference/vera-base-differences.md#visuals-world) | [M8](#m8-world) 按 [M8 核实对照](reference/vera-base-differences.md#m8-audit)已核对雾边、深度、动态影与战损连续帧 | 开火揭雾归 [M8-7](#m8-7)。桥面承影和沉没水线须先有 M9 表面与船体状态 |
| [来源归属总表](reference/vera-base-differences.md#origin-classification) | 按 [Ares 扩展清单](reference/vera-base-differences.md#origin-ares)核对雷达、指针、金额提示、粒子和围墙染色 | 军衔、Shift 批量下单、PCX、GAME.FNT 与部分浮动金额保留回归。VERA 独有新功能（见 [§6.3](reference/vera-base-differences.md#origin-vera) 与 [M11-4](#m11-4)）**明确最后再做** |
| [三阵营科技树差异](reference/vera-base-differences.md#tech-gaps) | [M8-0](#m8-tech) 国家、基础前置、正限额与三阵营经济。房间与进阶生产归 [M10](#m10-tech) | [M10-9 至 M10-11](#m10-rosters) 以同一套条件验收三阵营和中立科技。M11 的 AI 和离线工具复用这些规则 |

<a id="m7"></a>
<a id="m7-client"></a>

## M7 · 局内 HUD、操控与音频（本地实现，待集中复测）

[本地验收、参考调用链及差异](reference/m7-acceptance.md)记录已接入的行为和测试范围；相对 Base 的 M7 收口项及剩余 HUD 残余详见[差异总表第一至二节](reference/vera-base-differences.md#progress)。实战包新增四栋建筑，单独比较三路编译。两套原场景录像保留原基准。

<a id="m7-1"></a>

### M7-1 · 选框、血条与编队号

- 已接入步兵 8 格、载具和战机 17 格、建筑斜排血条。悬停与选中分别决定血条和括号，实战包使用白色拖框与十组编号。横排复用预合成贴图。
- 集中复测缩放、坡面、多选、军衔和载荷位置，以及维修跨越红黄阈值。

<a id="m7-2"></a>

### M7-2 · 雷达告警与事件轮巡

- 按观察权限筛选本方开火、受击、出厂、损失、落位。区分基地、矿车与普通受击，按位置和时间抑制重复提示。雷达按实际占地投影，Space 轮巡最近 8 项，间隔达到 1600 ms 重新从最新项开始。
- 缺少信标、修桥、间谍等事件时不作推断。自定义雷达轮廓与实际足迹不同的情况待补对照。高清雷达归 [M11-4](#m11-4)。

<a id="m7-3"></a>

### M7-3 · EVA 调度和声音生命周期

- EVA 采用混音播放回执和半秒间隔。单位语音区分对象代次，已有飞行循环、电台前后缀、局部声源和镜头衰减。
- 真人复听三方密集告警、暂停、镜头移动和连续起降。探测事件只验独立夹具，坠落和触地声音等待真实事件源。

<a id="m7-4"></a>

### M7-4 · 字体、生产图标与侧栏读数

- 已接入 GAME.FNT、PCX、备用图标、生产时钟、禁用遮罩、资金跳字音效、电力动画、就绪闪动与控件提示。观察席底板、旗帜、耗时只用独立夹具，正式准入归 M12。
- 经典布局保持单侧栏，每行两枚生产图标。待真人核对三阵营主题下的暂停、断电、滚动、READY、小分辨率裁剪与文字遮挡。无限连造与超武就绪只跟随有效订单和计时数据。

<a id="m7-5"></a>

### M7-5 · 下令、快捷键和局内菜单

- 六槽命令栏默认保留禁用的规划位置。M/N 前后选单位，Tab 看外交，P/Y/U 按战斗资格、军衔和血量筛选，V 跟随。四个书签与用户按键覆盖独立于包内配置。
- 已接入小地图、禁滚和射程外指针，落位图使用现有预检，局内设置分开游戏、音量、按键、开发工具和退出确认。
- [维修、出售与单建筑供电](reference/m8-acceptance.md#m8-e23-tools)按点选的己方对象发起技能。继续手测两种鼠标习惯和菜单焦点。修桥、信标及超武等待对应命令来源。联机外交、聊天和观察者准入归 M12。

<a id="m7-6"></a>

### M7-6 · 战场提示与范围预览

- 收支仅取成功提交且可归因的差额，实战绑定混矿卸货和油井周期收入。范围圈共用选中、放置、瞄准配置，GAGAP 10 格、NAPSIS 15 格。NAPSYB 无正半径，不画圈。
- GATECH、GAGAP 可生产。NAPSIS、NAPSYB 仅预置。重盖、雷达和供电按现有原语组合，[高阶能力](#m10)另排。

<a id="m6-7d--依赖仿真或地图底座的高阶表现独立评估"></a>
<a id="m8-world"></a>

## M8 · 三阵营科技树基础、战场画面与战斗反馈（本地自动化通过，待真人与远端验收）

[本地收口与自审](reference/m8-acceptance.md#m8-f) · [逐项开放状态](reference/m8-access.csv) · [按类别核对的 125 项原版登记表](reference/m8-roster.csv)

<a id="m8-tech"></a>
### M8-0 · 基础生产与十国开局

- **0a–b** 已验经典单侧栏、生产提示、选框、迷雾与声音权限。125 项中 84 项基础可用、6 项提供前置、35 项仅预览。登记、素材解码、生产准入及实际行为分别验收，未完成的核心机制不允许下单扣款。
- **0c–e** 已接国家与实际工厂准入、基础前置组、在场加在造的正限额及国家特色。异阵营工厂、同帧竞争与撤单走同一生产准入。参见[开放矩阵](reference/m8-access.csv)，纯特殊用途缺主机制时只显示禁用原因。
- **0f–g** 已接独立 `Side=9` 的基地车、建造厂、电厂、五人矿场、兵营、重工、雷达、实验室和 HUD / EVA。迁矿、交货与补员结合实际宿主关系验证。完整心控、回收和克隆归 M10。

### M8-1 至 M8-5 · 画面和战斗

依据[差异总表第三节](reference/vera-base-differences.md#visuals-world)与[第九节 M8 核实对照](reference/vera-base-differences.md#m8-audit)。[战斗记录](reference/m8-acceptance.md#m8-d)核对真实结算，[画面记录](reference/m8-acceptance.md#m8-e)区分实战触发、独立夹具和暂缓项。

| 编号 | 工作与边界 | 验收重点 |
| --- | --- | --- |
| M8-1 光影与残影 | 已统一逐像素雾权重，冻结最后获准的建筑组合层。六战区实测活动层影帧，主体与阴影共享 HVA 采样 | 对照未探索、临时雾和重新揭雾。含深度、裁切和运输机飞越建造厂的逐帧拾取 |
| M8-2 姿态与打击反馈 | 保留自身后坐与起停摇晃。已接同表面连续贴坡和飞行速度门槛。已按实际来源接入受击方向摇摆，有界双轴震屏使用独立 INI 验证 | 连续帧检查坡缝、转弯、起降和命中衰减。HUD、拾取和命令坐标保持稳定 |
| M8-3 光束与粒子 | 已接电弧、双芯光束、支援、弹着光、烟火、毒云片段、反弹碎片与有界弹痕。三种 DRAGON 保留渐变线尾 | [真实触发与独立配置](reference/m8-acceptance.md#m8-e21)分列。毒云伤害归 M10，实时合成与粒子重构归 [M10-12](#m10-12) |
| M8-4 地表动效 | 已接水面和矿区微光、开局矿格闪烁及实战包选用的岸波。探照灯与 `AlphaImage` 扩展归 [M10-12](#m10-12) | [四相位水岸和矿量往返](reference/m8-acceptance.md#m8-e22)已验。`XMP20T6` 初始落位由 [M9-1](reference/m9-plan.md#m9-1) 修复。水线、船体航迹与沉没遮挡归 M9-5 |
| M8-5 瞄准与蓄能 | 仿真推进独立瞄准轴，两塔按 28 帧蓄能驱动动作和声音。光棱转发和磁暴充能共用有界来源网络 | 已验中断、重新蓄能、同源竞争、断链和预算续查，见 [D 批次](reference/m8-acceptance.md#m8-d)。多人手感另验 |

<a id="m8-pixels"></a>

### M8-1 至 M8-4 的连续帧验收

[连续帧证据](reference/m8-acceptance.md#m8-e)按地图、观察方、镜头和时钟区分测试环境。以下为验收范围。缺少可见事件时只用独立夹具，不推断隐藏对象状态。

| 专项 | 现场与判定 |
| --- | --- |
| 雾边与遮挡 | 大建筑、覆盖物与地表跨雾边时逐像素渐变，不能整栋跳暗。核对 `AlphaShape` 辉光遮罩、`SLOP01Z..04Z` 坡面矿格遮挡、左边缘裁切与高地建筑脚点。对照现有 12 档矿图和深度偏置，不复制旧硬件缓冲 |
| 部件与投影 | 以多帧 HVA 夹具检查旋翼、尾翼、镜面部件与影子是否同相。区分静帧投影、动态影和离地阴影，覆盖低空、落地及导弹飞越坡顶。桥面承影归 M9-3 |
| 战损与线尾 | 建筑火点、伤损烟迹和维修恢复走各自的可见状态。零售全局 `OnFire` 未声明效果，受击起火只验证独立配置。三种导弹以 32 点、1 像素线尾验证转折、渐隐与深度 |
| 照明 | 地图 `[Lighting]` 与实战 `Light.*` 瞬态光共同生效，不能揭开迷雾。方向辉光用独立夹具。建筑聚光归 [M10-12](#m10-12) |

<a id="m8-6"></a>

### M8-6 · 步兵姿态与工厂出场

- [x] 依 `Crawls` 等资格挂载 `YRCrawl`，共用恐惧、卧倒、匍匐、起身与连续受击恢复。`C` 触发己方空闲步兵欢呼，指令可回放。游泳仅验动作夹具，水陆通行随 M9。
- [x] 三阵营车厂按完工、开门 39 帧、放行、关门推进。按产物选择地面门或顶棚，已完工订单可随厂交接。回归覆盖堵塞、取消、暂停、易主及三阵营兵营出口的像素与拾取，保留 [M6-5h 现场回归](reference/m6-5h-field.md)。

<a id="m8-7"></a>

### M8-7 · 开火暴露与视野权限

- [x] `OnFire` 接入[受益方揭雾](../crates/engine-sim/tests/fog_targets.rs)。有效实体受害方在中心不可见时获得 3 格、1 帧视野。按实战武器排除不开图者，区分探索、隐形、重盖和盟友授权。
- [x] [D 批次本地回归](reference/m8-acceptance.md#m8-d)覆盖纯 INI、三路规则等价、预算与逐帧确定性。观察方只能取得授权的动作和反馈，不能读取他方待执行的命令目标。真人与远端验收分列。

<a id="m8-8"></a>

### M8-8 · 本地自动化验收

- [x] [验收记录与五维自审](reference/m8-acceptance.md#m8-f)包括完整本地门禁、两套黄金录像、明文与两种规则包路径的逐帧对照，以及同机 20,000 实体离屏复测。
- [x] [动态 VXL 与阴影缓存](reference/m8-acceptance.md#m8-vxl-gpu)将新姿态交给 GPU，保留车身颠簸、后坐和贴坡。固定镜头与模拟平移缩放分别复跑，精确拾取与坡面支撑按需采样。
- [ ] 真人集中复验十国开局、三方基地发展、战斗时序、雾边与 HUD。按[集中复测清单](#playtest-batch)记录地图、战区、构建哈希和异常现场。
- [ ] 后续授权发布时在 Windows 和 Linux 分别执行 `standard`、`full`。本机 GPU 实测与远端仿真规模门禁分开记录。

<a id="m6-5i--地图生态桥隧海军与寻路深化计划"></a>
<a id="m9-map"></a>

<a id="m9--地图生态桥隧海军与寻路深化计划"></a>

## M9 · 统一 Theater、地图生态、桥隧、寻路与基础海军（进行中）

承接原 M6-5i。M9-1、M9-1b 和 M9-2 已接入本地自动化验收，M9-3 已有本地桥隧专项回归，M9-4、M9-5 已接入本地专项回归，[M6-5h 现场复测](reference/m6-5h-field.md)仍待真人确认。保留一个完整 PR，按六个阶段独立提交与回归。[实施与验收计划](reference/m9-plan.md)记录接口、状态归属、失败处理和实测要求。 [三大支柱交叉回归](reference/m9-plan.md#shared-admission)补齐同一套规则在命令、自动技能、在途移动和最终占位间的一致性，真人验收另计。

| 阶段 | 交付与判定依据 |
| --- | --- |
| [M9-1 地图普查与转换](reference/m9-plan.md#m9-1) | 本地已接入。两个 `XMP20T6` 样本可装配。270 条官方记录中 266 条通过单人探测，4 条明确拒绝。[逐图结果](reference/m9-map-audit.csv)与真人复测分列 |
| [M9-1b 统一 Theater](reference/m9-plan.md#m9-1b) | 本地已接入[地图层、地貌组与区域外观](manual/02-entities-and-world.md#mixed-tiles)。混排图与单战区对照图共享一套通行规则，按锚点选择对象外观。桥头仅验证地块，动态桥面归 M9-3 |
| [M9-2 地形与覆盖物](reference/m9-plan.md#m9-2) | 本地已接入。78 种地形登记中 63 种有零售图像，覆盖官方图出现的 62 种。验证复产、障碍打通、围墙连接和损伤、队色与一次拾取。预置箱发基础资金，随机生成和完整奖励池另排 |
| [M9-3 桥隧](reference/m9-plan.md#m9-3) | 已接入高低桥转换、分层移动、`BridgeDestroy`、`CABHUT` 断修、双向定时通行与出口预约。实战包样图验证交会及洞口遮挡，官方逐桥通行、混战与真人复测另验 |
| [M9-4 寻路与驾驶](reference/m9-plan.md#m9-4) | 本地接入三级 Zone、局部剪边与恢复、远途分段及提前改道。覆盖移动集群斜穿、步行连接让格、贴岸、切弧及矿车倒车。工作量对照见分项记录，真人与远端规模待验 |
| [M9-5 海军实战](reference/m9-plan.md#m9-5) | 本地已接入三阵营船厂、驱逐舰、海蝎、神盾巡洋舰、无畏舰与三种两栖运输船。火箭弹道仍为近似，未接完整拦截。已测临岸落位、水域出港、桥下航行、按尺寸装卸和乘员 Pip。零售离屏另测航迹和沉没水线，真人海战待验 |

**[专项门禁](reference/m9-plan.md#acceptance)**。远端双平台执行 `standard` 和 `full`。同机同配置对照 32 玩家、20,000 实体、500 帧各三轮，步进 P95 中位数退化超过 5% 阻断。单列混排渲染开销和导航工作量。按普查结果选图手测，补原生混排图，再回《The Alamo》复查陆战。

<a id="m10"></a>

## M10 · 高阶玩法、通用运动与三阵营科技树（按依赖分批评估）

先用已有原语和纯 INI 夹具验证差异。新增底层能力按[元逻辑检视](../AGENTS.md)评估，保持一条技能管线与同一套运动器。优先核验可观察结果，不按原版类名另建执行器。

<a id="后续独立候选"></a>
<a id="m10-1"></a>

### M10-1 · 七领域架构与实战验证

- [M10-1 验收记录](reference/m10-1-acceptance.md)列出本地实现和待验项。收敛值条件、地格候选遍历、到期队列和技能目标上下文，核对属性来源、状态撤销与临时支撑，按原职责保留 21 项进阶寻路配置。
- 实战覆盖单座载员换装和共享冷却、悬浮水陆支撑、V3 与无畏舰待发和脱离、逐槽补充、可拦截与失去母体。正式收口仍需真人与远端验收。
- 后续按实战需求评估同一状态的独立来源期限、复制、技能动态授撤和冷却改写。已有预声明与关联可以表达的行为优先走预设。详见[能力对照](reference/kratospp-gap-analysis.md)。

### M10-2 至 M10-5 · 玩法与相应表现

[M10-2 本地进度与验收](reference/m10-2-acceptance.md)已覆盖两种碉堡、战斗要塞、145 种民房映射、逃生和随机箱。仓储、驾驶员、栅栏、特殊乘员可单独装配。心控与抹除归 M10-5。真人复测与双平台规模对照待验。

| 编号 | 规则与预设 | 依赖及回归 |
| --- | --- | --- |
| M10-2 经济与载员 | 矿仓容量与交矿分配、驻军和多窗口开火、IFV 未开放乘员模式、逃生、驾驶员移除与夺车、随机箱、激光栅栏 | 仓容与货值守恒，矿厂 L1–L4 只按真实库存切换，缺图单列。复用 M9 装卸，覆盖损毁、易主与无落点 |
| M10-3 空中与悬浮运动 | A、B 批覆盖统一运动接口、悬浮响应、传送计时、飞行净空、落地与分层强攻。后续继续固定翼扫射折返、坠落与撞击、吊运、侦察和伞降 | 现有场景见 [A、B 批核对](reference/skirmish-pack-yr-parity.md#m10-3-ab)。后续补放车、伞降、航迹尾烟、坠落与触地两段声音，独立空指部及高级海军按依赖另验 |
| M10-4 弹体与地形 | 复核锁航、末段接近、越障、丢失目标、散布、瞬发、空爆、分裂破片、坡面反弹与墙桥碰撞。核对移动火流的多次接触、毒云周期范围及碎片接触与落地结算，先验证通用技能与区域效果组合 | 优先组合现有向量运动与命中事件，沿用 M9 的桥面身份。覆盖移动目标、无穷绕行防护、跨层误命中、派生上限及每次合法触发只结算一次 |
| M10-5 特殊状态与超武 | 隐形、伪装、寄生、心控、抹除、铁幕、超时空、力场、核爆与风暴。随状态接入炸弹、对话、主基地及侦察标记 | 按状态接入牵引线、屏幕扭曲、地表波纹、特殊指针、建筑和右下角计时队列。验证可见性、暂停、中断及状态消失 |

**已接通的区域残留**。地格场、强度查询和环境脉冲已供遭遇战包使用。DESO 可部署维持辐射，DTRUCK 与 NANRCT 战损分别留下不同半径的场。核电站的即时爆炸与持续伤害分别结算。NAMISL 发射流程、超武选点及核爆全局天色仍归 M10。见[参数、来源与验收边界](reference/skirmish-pack-yr-parity.md)。

[M10-3 计划](reference/m10-3-plan.md)中 A1/A2 的 11 组轨迹扣除指纹后无行为差异。A4 后的复核另列首差，防空弹提前量修正保留空中目标高度。B 批用同格桥上桥下、普通地面、空中和无视野目标验收。C 批尚未开始。

**表现依赖**。M7 已接通卸矿和油井。M10-2 新收入须继续从提交结果归因。M10 补齐 GAGAP 持续遮蔽计数、特殊揭幕与充能，NAPSIS 供电联动的反隐、意图探测及伪装识别，NAPSYB 战役控制和 GATECH 力场护盾。M10-5 按生效、失效与授权观察者核对核爆、闪电风暴、心灵支配全图变色，心灵探测及空袭照射线，音爆和磁能波的背景折射。按 Ares 声明验证自定义炸弹图标与波纹染色，覆盖未设置时的原版回退。VERA 紧凑计时列表另作选配。

<a id="m10-tech"></a>

### M10-6 至 M10-8 · 房间规则、科技准入与生产结算

先用已有盟苏对象复现[科技树审计](reference/vera-base-differences.md#tech-gaps)中的差异。`-SPAWN` [解析开关](../crates/engine-client/src/app/cncnet/mod.rs#L351-L367)与[开局装配](../crates/engine-client/src/app/session/pack.rs#L127-L138)分开核查。当前从 `switches` 读取的是 `bases`，`TechLevel` 尚未接入。已有机位容量、低电工时和韩国战机分流不能覆盖通用生产限制。

| 编号 | 计划 | 可观察验收 |
| --- | --- | --- |
| M10-6 房间与国家 | 核对房间级 `TechLevel` 1–10 与禁用项。国家准入由 M8-0 提供。逐项追踪超武、箱子、多工程师、基地车收起等开关从启动输入到规则执行的路径 | 用同一场景逐项开关，对比按钮、直接命令、实际结算及回放。未支持项明确诊断。桥梁开关沿用 M9-3 |
| M10-7 通用前置与归属 | 复用 M8-0 的基础前置与工厂归属。按 Ares 声明核对多组前置、反向条件与 `FactoryOwners` 限制 | 覆盖占领异阵营建造厂、兵营与重工，失去前置、在产订单、共享队列和厂间派发。按钮与技能提交共用判定 |
| M10-8 工时、价格与限额 | 对照 `MultipleFactory=0.8` 多厂累乘与低电叠加，核对工业设施折扣、矿石精炼增值和 `BuildLimit`。复用队列和费用提交，避免另建收支账本 | 沿用 M8-0 正限额口径。补负限额的累计生产加在造。逐帧检查并行下单、撤单退款、工厂损失、扣款和完成帧。另测变灰与隐藏差异、AI 例外及可选插队 |

<a id="m10-rosters"></a>

### M10-9 至 M10-11 · 阵营、国家与中立科技

以下是扩展顺序。逐对象清单由[差异总表](reference/vera-base-differences.md#tech-gaps)维护。每批分别核对可建、可用和可见，覆盖开局、生产、易主、失效、视野、阵营界面及语音。只有图标或可解析模板的对象不计入实战覆盖。

- [ ] **M10-9 盟苏科技树**。基础生产归 M8-0。分批核实工业设施、矿石精炼、特殊兵种和超武的完整依赖。首批海军沿用 M9，高级舰种另验。
- [ ] **M10-10 尤里**。开局与矿业归 M8-0。补充驻军发电、克隆、回收、心控和专属超武。原版不可建项目不因模板存在而开放。
- [ ] **M10-11 中立设施与渗透**。保留油井回归，分批覆盖医院、机械商店、前哨站、机场、电站与秘密实验室。核实间谍窃取科技与随机解锁，验证首次占领、转手、重复进入、失去设施及相同种子的结果。M9 仅扩展与桥头维修直接相关的中立建筑。

**跨阵营验收**。同一命令流分别从明文、挂载预设和运行包启动。对照可见按钮、准入结果、产物、工时、资金、队列与状态哈希。加入禁用科技、占领异阵营工厂后撤单、限额边界及失去前置的负例。

<a id="m10-12"></a>

### M10-12 · 粒子、碎片与投影光效（待做）

在 M10-4 的接触判定和持续区域效果有独立回归后再做。M8 保留[现有粒子与碎片验收](reference/m8-acceptance.md#m8-e21)，毒云和飞散碎片目前只有画面。

- [ ] **先分清命中与绘制**。对照 VERA `src/sim/particles/{fire,gas,railgun}.rs`。火流可能在移动中多次作用，气体按周期和范围生效，二者由仿真持有位置、来源、命中与失效。优先复用向量运动、状态、区域查询与效果提交。烟雾、火花及轨道光线的螺旋点列由客户端从已授权事件生成，绘制不触发第二次伤害。
- [ ] **碎片复用两种已有能力**。纯装饰保留 `FragmentMotion`、尾烟与落地片段。能伤人的碎片由仿真确定初速、轨迹和触地点，复用通用运动、接触事件和弹头效果，表现只跟随结果。对照 VERA `src/sim/anim_class/bounce.rs` 与 `src/sim/world/voxel_anim_effects.rs`，分清接触、弹跳、终止与落水。以 `DBRIS1LG` 和 `PIECE` 分别验证 SHP 与 VXL，覆盖桥面、水面、来源消失、同帧接触和终止。换素材、删掉落地动画或超出客户端预算都不能改变结算。
- [ ] **让作者用预设组合效果**。针对爆炸、烟气、火流、螺旋光迹分别组合发射形状、运动、颜色与尺寸曲线、光照、地表接触、分阶段派生和 SHP 片段。复用已有动画和粒子池，按实测瓶颈决定哪些批次交给 GPU。用同一组原生 INI 对比素材片段和实时合成，清掉被替代的重复路径。
- [ ] **扩展 `AlphaImage`，探照灯作为其预设**。保留现有随主体朝向变化的 SHP 遮罩。后续将遮罩来源、锚点、扫动、接收面和可选边缘增亮组合成投影效果，探照灯用同一条渲染路径。对照 VERA `src/sim/world/spotlight.rs`、`src/render/building_light.rs`、`src/app/presentation/instances/particles.rs` 与 `src/render/surface_line.rs`。用前后景遮挡、坡面、屋顶和雾边的连续帧验证光斑深度与两条边线，黑色背景保持黑色，灯光不得揭雾。
- [ ] **验收**。固定命令流，分别关闭表现、正常播放和耗尽粒子预算，逐帧核对命中对象、次数、生命与状态哈希。连续帧检查遮挡、迷雾与视口恢复。20,000 实体同屏下分别记录 CPU、GPU、批次、峰值与丢弃量，先测再决定执行位置。

<a id="m6-8--单机完整可玩闭环强-ai--离线迁移工具--单机存档"></a>
<a id="m11"></a>
<a name="offline-migration"></a>

## M11 · 单机闭环与离线迁移（计划）

- [ ] **M11-1 多势力 AI**。在明文遭遇战包接通 CnCNet `-SPAWN` 与 `--ai`，从现有 `AiPlan` 和脚本回归出发，补主动建造、经济、反制调权、集结、登船、绕行、卸载、进攻与回修。按本方视野决策，复用 M10 的科技和生产条件。先验证盟苏，再验证尤里及混合国家对局，不读取敌方隐藏信息。
- [ ] **M11-2 快照与存档**。规范态快照覆盖分配器、事件、命令、预约和到期任务。验证存档续跑、连续运行与录像快进逐帧 `state_hash` 一致，为重连提供依据。
- [ ] **M11-3 离线迁移**。稳定版本后恢复 [`vera-yr` 生成包](#m6-8a)适配。复用 [M9 地图与地块投影](reference/m9-plan.md#m9-1)，以明文 `yr-core` 为目标库，分批覆盖 RA2/YR、Ares、Phobos、`aimd.ini`、其余战区扩展项、旧地图内联规则、触发器和编组。支持无前导零小数与大小写差异，输出行号、注册名和未覆盖项。迁出冻结的零售外围读取，保留二进制资产解码与启动薄协议。对照生成明文、挂载预设和运行包的独立输入。补做 M6-8a 生成包自选图两分钟真人手测，核对新增单位的画面、声音和操作手感。

<a id="m11-4"></a>
<a id="m7-7"></a>

### M11-4 · 局内辅助显示与 VERA 独有功能收尾（明确最后再做）

> [!NOTE]
> 本小节及各里程碑末尾标注的 VERA Base 独有现代化选配（完整清单见 [§6.3](reference/vera-base-differences.md#origin-vera)）**统一在 M8–M11/M12 主线完全稳定后作为最后阶段收尾选配**，绝不阻塞主线还原。

- [ ] 比较现有缩放与 1:1 合成后放大的清晰度和开销。`SmoothSidebar`、`HdRadar` 分别评估，文字、时钟、指针热点和拾取边界保持一致。
- [ ] 评估红弱、绿弱、蓝弱三种 `ColorVisionMode` 及 `HouseColorStrength`。检查战场、侧栏、指针与敌我识别，关闭后逐像素回到基线。
- [ ] 选配详细 EVA 文本、维修和补弹提示、胜负画面及主题曲。超武计时折叠和多观察者切换分别归 M10-5 与 M12。辅助提示不得绕过可见性或透露敌方载荷。

<a id="m7--cncnet-l2-锁步与-2-万实体联机终验收原-m5-5-联机部分"></a>
<a id="m12"></a>
<a name="cncnet-l2"></a>

## M12 · CnCNet L2 与联机终验（计划）

- [ ] **M12-1**。同引擎双端接入锁步命令、`rules_fingerprint` 握手、断线检测、快照重连与 `engine-net` UDP / Tunnel 适配。补局内聊天输入和消息揭示、联机通知、外交盟约和观察权限。按队友权限验收信标图案、队色文字框、换行与删除。小地图放置信标、多观察者条及轮切单列 VERA 选配。
- [ ] **M12-2**。32 玩家槽、20,000 活实体混战，比较 1 / 8 线程及跨平台 1,200 帧哈希并实测双端 Tunnel。目标为仿真帧均值低于 15 ms、客户端渲染低于 4 ms，记录硬件与运行配置。大厅、匹配和战后统计页继续由外部客户端负责。

<a id="m8"></a>
<a id="m8--vpaklsp-与工具生态原-m6-分发部分"></a>
<a id="m13"></a>

## M13 · 分发与作者工具（计划）

- [ ] **M13-1**。提供 `.vpak` 打包与 `ArchiveSource` 后端，保留包头署名、SHA-256、可选 Ed25519 签名和离线 `.fingerprints` 内容比对。署名供外部启动器展示，不承诺防逆向，禁止 DLL 或 Wasm 解密插件。
- [ ] **M13-2**。Schema 稳定后跟进 IDE 补全、LSP、外部可视化构筑词典和模块导出契约。轻量混装工具辅助重命名与引用修正，冲突由作者解决。

<a id="m9"></a>
<a id="m9--长期演进原-v2"></a>
<a id="m14"></a>

## M14 · 立体地图与战役（长期候选）

- [ ] **M14-1**。评估自由角点高度网格和通用立体地图，复用 M9 已规划的分层通行与遮挡边界。
- [ ] **M14-2**。以 M11 离线投影为输入，评估战役 `TEvent` / `TAction`、任务脚本、雷达通信视频、BIK / VQA 解码与字幕联动。单独评估隔离的高级扩展接口，保留终端作者只写 INI 的主线。

<a id="renumber"></a>

## 新旧编号对照

M0–M6 保留已落地的编号，便于查找提交、测试夹具和现场记录。原 V1、S3 编号沿用各节的历史索引。旧书签 `#m8` 和 `#m9` 仍指向工具与远景，新链接使用 [`#m8-world`](#m8-world) 和 [`#m9-map`](#m9-map)。

| 原计划 | 现归属 |
| --- | --- |
| M6-6c / M6-6d / M6-7c 的剩余体验差异 | [M7](#m7-client) 负责操作和 HUD，[M8](#m8-world) 负责世界画面 |
| M6-7d 高阶表现 | [M8](#m8-world) 负责战斗、姿态与环境，[M9](#m9-map) 负责桥隧和船只，[M10](#m10) 负责特殊状态与超武 |
| M6-5i 地图与寻路 | [M9](#m9-map) 保留整个专题。Schema 重叠评估单列 [M10-1](#m10-1) |
| M6-8 单机闭环 | [M6-8a](#m6-8a) 只记录前端 v0 和同期原语工作。AI、存档、全量迁移归 [M11](#m11) |
| 原 M7 联机 / M8 工具 / M9 远景 | 分别顺延至 [M12 联机](#cncnet-l2)、[M13 工具](#m13)、[M14 远景](#m14) |
