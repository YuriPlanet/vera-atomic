# VERA Atomic 路线图

> **规则与回放格式** · **Rules V46 / State Hash V60 / Replay V60 / .vrules V3 / VAMAP V2** · 更新于 2026 年 12 月 12 日。

阶段迁移按当前格式集中收口。复验旧版规则包、地图快照或回放时使用其生成时的构建。[当前版本合同](../AGENTS.md#仿真与确定性)

应用外壳按 `engine-client/src/app/` 与 `src/window/` 分层：`app` 负责共享场景、回放、零售素材和 CnCNet 装配，`window` 只在同时启用 `app` 与 `window` 时编译；`vera-headless` 提供 `run`、`record`、`verify`、`export`、`bench`、`spawn` 命令。无头和离屏门禁验证逻辑与渲染输出，真人窗口手感、设备音频和实机表现列入[CnCNet 手测](manual/01-quickstart.md#cncnet-自选图手测)。

## 里程碑总览

M 编号表示交付范围，子编号用于追踪同一范围内的工作。原 V1、S3 和阶段编号只作历史索引。格式版本沿用独立的 V 编号。跨批次并行的工作按主题归档，表中顺序不表示合并时间。

| 里程碑 | 目标与历史编号 | 状态与下一步 |
| --- | --- | --- |
| [M0–M3](#m0) | 工程、规则、实体、事件、战斗与技能 | 底座已交付 |
| [M4](#m4) | 客户端、通用运动器、技能与对象合流（M4a–c） | 主体已交付，区域监听与剖析待补 |
| [M5](#m5) | 规模、地形表面、表现、迷雾与并行（M5-1–4、M5-P） | 已交付，锁步联机单列 M7 |
| [M6-1 至 M6-4](#m6) | Schema、规则包、原语去重与预设库（原 V1-1A/B、V1-2/3/4） | M6-4 明文预设库与三路回归已接入 |
| [M6-5](#m6-5) | 地面行驶与盟苏遭遇战（原 S3-0、S3-T、S3-0b–h） | 主线已接通，[M6-5h](#m6-5h) 待排期 |
| [M6-6 至 M6-7](#m6-6) | 地表、战斗表现、光标与音频（原 S3-1a/b、S3-2a/b） | 已验收项与[纯客户端待办](#client-feedback)分列 |
| [M6-8](#offline-migration) | 强 AI、离线迁移与存档（原阶段 4） | [M6-8a 前端 v0](#m6-8a) 在 M6-4 后先行 |
| [M7](#cncnet-l2) | CnCNet L2、重连、跨平台联机终验（原 M5-5 联机） | 单机闭环后 |
| [M8](#m8) | 打包、签名和作者工具（原 M6 分发） | 延后 |
| [M9](#m9) | 地形、立体地图和战役（原 V2 远景） | 长期规划 |

当前进展见 [M6-4 遭遇战预设库与等价门禁](#m6-4)。历史格式、性能数据及 PR 详见[版本归档](archive/release-history.md)。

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
- [ ] **待实测**：由创作者与玩家通过 CnCNet `-SPAWN` 自选图按[两分钟手测清单](reference/cncnet-and-testing.md#playtest)核对操控、音频与 GPU 手感（异常使用 `F9` 导出现场包）。
- [x] **Locomotor V2**：地形材料 `SpeedByLand`、上下坡倍率、8 向地面手感与 `F`/`O` 客户端拖线/锁阵编队、统一 `VectorBody`、三维冲量与活体抛射、可控 `Flight`、地表扫掠碰撞与碾压。

### M4c · 泛技能化大一统与泛对象收口
- [x] **M4c-1 / M4c-2（PR #61–#64）**：泛技能生命周期合流（主动/队列共享 `CastStep` 与研发）、`DataLink` `Transfer` 筛选与防环、`PriorityTemplates`/`PriorityTags` 排序、纯 INI `UiCanvas` 通用画布与 `OperationStore` 单一操作账本。
- [x] **泛对象与沙盒统一（PR #73–#88）**：`AutoNameTag`、结构化初始场景（墙/树/矿柱/矿田/油井/非排他箱子）与 512×512 2 万实体资源规模验收；全仓统一为 `yr-sandbox`（`yrsandbox.map`）与 7 域仿真结构/8 域集成测试。
- [ ] 区域进出监听（`OnEnterArea`）与 `M4c-3` **2 万实体混战火焰图剖析**（量化实体标签堆分配、`EffectiveModifiers` 与热路径开销后复验哈希）。
- 作者工具归入 [M8](#m8)。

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

### M5-P 贴近 YR 表现层对齐（纯表现层，零格式升版）
> **架构红线**：本专题所有改动限制在 `engine-client`（必要时在 `engine-render-proto` 补充只读表现提示字段），**严禁污染 `engine-sim` 状态或改变 `state_hash` / 录像格式**；玩法伤害、状态和死亡判定仍严格由仿真原语驱动。
> **配置入口**：P1–P4 使用 Atomic 原生严格 `visuals.ini` / `audio.ini`。素材发现、动作序列和动画均由作者显式声明。原版规则、美术、音频、AI、战区 INI 与旧地图内联规则由外部离线批处理工具迁移。既有零售外围读取在迁出前冻结。 [迁移计划](#offline-migration)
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
- [x] **M5-3A**。每格维护 32 位探索和实时视野位图，使用引用计数增量更新。规则提供 `[FogOfWar]`、`Vision.Radius`、限时揭幕、重盖和房主雷达条件。按观察方过滤快照与瞬态提示。 [原生规则入口](manual/02-entities-and-world.md#5-战争迷雾和雷达条件)
- [x] **M5-3B**。观察方格网接入 GPU 黑幕、迷雾边缘和单位渐隐，支持可选的 `SHROUD.SHP` / `FOG.SHP` 遮罩。客户端保存静态建筑残影，在线小地图按格显示，雷达休眠时停止实时标记和交互。延续 V36 / V47 / V47。 [沙盒演示与视觉字段](manual/06-visuals-audio-ui.md#战争迷雾建筑残影与雷达)
- 本机 RTX 5060 / Vulkan 在 1920×1080 离屏提交 20,000 个完全入镜的实例。雾图稳定时 P50/P95 为 6.440 / 7.676 ms，每帧重传雾图时为 5.852 / 7.391 ms。 [场景、测量方法和边界](archive/shp-vxl-render-comparison.md#m5-3b-离屏像素与规模验收)

### M5-4 实证只读并行化与渲染性能收口
- [x] **M5-4A**。按阶段实测选定 `SearchArea` 自动索敌，使用同一只读视图并行计算候选，再按既有游标顺序扣减预算并复核提交。显式配置 1、4、8 个工作线程。混战、迷雾和两份 V47 黄金录像在 Windows 与 Linux 上逐帧一致。 [前后剖析与同程序对照](archive/release-history.md#5-m5-4a-只读武器索敌)
- [x] **M5-4B**。复用观察方快照缓冲，跳过未配置的场景扫描，以硬件实例化绘制世界精灵。20,000 个实例完全入镜且零遗漏，每帧世界精灵上传从约 7.68 MB 降至 1.44 MB，固定离屏画面 RGBA 逐字节一致。 [同机分段剖析与像素对照](archive/shp-vxl-render-comparison.md#m5-4b-同机离屏对照)
- [x] 步兵同格多子位（`SubCellSlots=1|3|5`）已由 PR #83 交付并通过 20,000 实体双平台规模验收（`yr-sandbox` 对齐原版配置 `3`）。

---

<a id="m6"></a>

## M6 · 单机规则、表现与可玩闭环

> 在维持双平台 + 多线程确定性 CI 门禁的前提下，先把单机内核、`.vrules` 分发格式、红警味表现与强 AI 打磨成型，再统一接入 CnCNet L2 联机与 `.vpak` 分发。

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

实体独立声明子格，队列仅由工位数决定并发。五类弹道使用编译期预设，裸键和显式调用共用校验。寻路保留 7 项常用与 21 项高级配置。宽弧主动退役，沙盒四处切换格内弧，转弯轨迹允许变化。[迁移表](manual/07-presets-cookbook.md#v1-3-迁移表) · [寻路参考](manual/03-movement-and-map.md#进阶寻路参数)

**V59 本地回放**。Windows Release 的 `movement-lifecycle` 与 `combat` 各 500 帧，1、4、8 worker 录制文件分别逐字节一致，末帧为 `fd4e725ae6bec9cc` 与 `e818c97e360f4529`。M5-4 混战与迷雾单 worker 末帧分别为 `9bddae4ccd8c84d9` 和 `5d4b15b1c3057114`。双平台完整流按 [规模工作流](../.github/workflows/m2-scale.yml) 校验。

**32 玩家、20,000 实体、500 帧混战**。同机 Release 使用 `mixed-combat-off`，按 ABC、BCA、CAB 各跑一轮。A 为 `a58853fa` 原始配置，B 使用同一代码和目标搜索策略，C 为迁移配置。该夹具原本启用余量结转，无宽弧配置。各版本内部三次哈希流完全相同。

| 组 | 取出候选 | 实际展开 | 格代价检查 | 平面预算耗尽 | 抵达率 | 末段停滞 | 步进 P95 中位数 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| A | 5,666,932 | 5,652,419 | 46,491,766 | 1,391 | 97.19% | 79 | 8.569 ms |
| B | 5,670,037 | 4,680,638 | 38,626,486 | 1,123 | 97.74% | 65 | 7.949 ms |
| C | 5,670,037 | 4,680,638 | 38,626,486 | 1,123 | 97.74% | 65 | 8.033 ms |

B 至 C 的 P95 增幅为 1.06%。展开数、平面搜索预算耗尽和移动状态使用独立观测构建计数，不计入耗时。抵达率按 4,160 个地面单位中至少一次抵达的比例计算。末段停滞指末帧仍未就绪且连续至少 60 帧位置不变，可能包含等待让路，不能据此断定永久卡死。

跨版本对照仅在观测构建中统一哈希域并排除规则指纹。两套黄金场景的状态投影 A/B/C 各 500 帧一致。混战 A 与 B 从首帧起分化，B 与 C 逐帧一致。正式录像仍包含规则指纹。用户确认 Release 客户端（SHA-256 前缀 `B1ACBF54`）在 CnCNet `-SPAWN`《The Alamo》（URBAN）盟苏两局手测未发现异常，范围包括步兵共享、炮弹、生产并发和跟驰。

**独立五子格规模夹具**。25 列满排时，默认让格会在回收命令发出前移走接替者。仅此夹具显式指定 `IdleAllyCost=100`，使穿越闲置友军的代价高于绕开队形。Windows Release 在 32 玩家、20,000 实体、500 帧下验证 32 次原槽回收、64 个受令单位移动与其余单位原位不动。保留小队回归并补充满排用例。遭遇战包与引擎默认值保持不变。

<a id="m6-3a"></a>

### M6-3a · 统一操作结算与原语类型校验

- **技能执行**。所有队列订单在工时完成后挂载同一种施法会话。产物和效果可以组合提交。订单保留工位，后续连发由会话独占计时。免费与收费的瞬发攻击、序列效果共用有效写入判定，空效果不会触发冷却。工位等待、出厂受阻和本帧预算耗尽分别处理，未获检查预算的操作保留原排序。按次计费、缺钱唤醒、暂停和取消覆盖 [纯 INI 回归](../crates/engine-sim/tests/production/burst_lifecycle.rs)。
- **规则边界**。目标类型决定预设默认值是否相等。字面量、`Calc` 与二进制规则共用时序及费用约束。共享槽位要求排他占格，模板和初始状态统一验证控制器，运行中出现不兼容覆写时暂停并报告。瞬移拒绝无效速度和转向键。详见[预设手册](manual/07-presets-cookbook.md)、[移动手册](manual/03-movement-and-map.md)与[技能手册](manual/05-abilities-and-econ.md)。
- **格式与范围**。操作阶段、计费状态的哈希与执行语义有变，State Hash / Replay 升至 V60。Rules V46、`.vrules` V3 和 VAMAP V2 的布局保持不变。Windows 本地重录两套 500 帧黄金流，`movement-lifecycle` 末帧为 `210154595e78d10a`，`combat` 为 `ad1897d881531c8a`。上节 V59 的规模实测仅作历史对照。
- **本地验证**。Windows Release 的两份录像均已逐帧回放，1、4、8 worker 生成的同场景文件逐字节相同。混战与迷雾规模场景在关闭观察时各运行 500 帧，三种 worker 数的同场景哈希流一致。生产与技能场景各跑完 500 帧。V60 双平台全量规模校验与真人手测另行验收。

<a id="m6-3b"></a>

### M6-3b · 自动化测试分层与规模回归

- 沿用 M6-3a 的 V60 回放与哈希，全部格式保持不变。PR 保留 Windows、Linux 两项检查，按差异选择文档、手册原稿或完整门禁，Rust 作业启用构建缓存。
- Windows 本地通过 52 项离屏、1 项字体与 29 项零售测试，含战术光标和集结点像素回归。CI 枚举所有忽略测试，未归类即失败。
- [远端规模验收](reference/cncnet-and-testing.md#test-flow)分为常规和完整两档。两档都校验固定指纹、逐帧流和录像，完整档加测串行对照及细分压力场景。实际结果以对应提交的运行记录为准，历史规模耗时仅适用于当时场景。

<a id="m6-4"></a>

### M6-4 · 遭遇战预设库与等价门禁（原 V1-4）

**已接入完整 CI，格式不变。** 主仓永久保留明文 INI 为单一真相。二进制库与运行包均为可再生的分发产物。

- [x] [yr-core 库](../crates/engine-client/scenarios/skirmish-pack/yr-core/library.ini)提供 19 个预设及对应的 `PresetCompat` 映射。基地车和步兵形态切换、发电与低电、双矿货、油井、生产队列、三级晋升、围墙与移动参数通过通用原语展开。[宿主](../crates/engine-client/scenarios/skirmish-pack/rules/rules.ini)保留实体数值、科技条件、公开符号和表现绑定。
- [x] [三路独立输入回归](../crates/engine-client/tests/yr_core_equivalence.rs)实际调用 `export preset` 与 `export skirmish`，比较规则指纹、编码字节、公开绑定以及初态和每帧的 `state_hash`。命令由第一路生成，三套仿真使用同一命令序列。

| 独立输入 | 验收路径 |
| --- | --- |
| [完整明文入口](../crates/engine-client/scenarios/skirmish-pack/rules.ini) | 读取库与宿主的全部 INI 层，直接编译 |
| `yr-core.vrules` 与宿主 | 只读取宿主子目录的 INI，挂载库后独立编译。缺库必须失败 |
| `skirmish.vrules` | 由独立无头进程从完整明文导出，第三路仅加载运行包 |

**本地实测**。基线 `a452e4bd` 的运行包与迁移后两种导出逐字节相同。32×32 合成平地图上，盟苏双方与中立方的 750 帧回归末帧均为 `4886ac96b8bb67ba`。覆盖展开与收车、低电恢复、并行建造、两种矿货入账、油井首次与周期收益、步兵部署及晋升。该结果限于此命令流，未覆盖地图内联补丁或真人手感。详见[预设手册](manual/07-presets-cookbook.md#yr-core)。

<a id="m6-8a"></a>

### M6-8a · 路线 A，独立 Modder 编译前端 v0（规划前置）

**创作工具推进顺序**为 [M6-3 原语定型](#m6-3) → [M6-4 明文预设库与三路等价](#m6-4) → M6-8a 盟苏可玩切片 → [M6-8 全量离线迁移](#offline-migration)。M6-8a 从迁移工具中先行拆出，编号保留其归属。

**运行时边界已确定。** `engine-schema` 处理 Atomic 原生 INI、`@Preset`、编译期裸键映射及 `.vrules` 两类载荷。`engine-sim` 只消费编译后的强类型规则，`engine-client` 使用原生 `visuals.ini`、`audio.ini` 等表现配置。三者均不新增 `rulesmd.ini`、`artmd.ini` 或 `soundmd.ini` 运行时直读。现有零售外围读取冻结至迁出，二进制素材解码和 CnCNet 薄协议保持独立。

**前端 v0 待实施。** 作者可按原版词典编写三份 INI，使用常用 Phobos 语法糖，并另附可选的 Atomic 原生补丁层。独立工具先映射为调用 `yr-core` 的原生定义，再应用补丁，输出可直接启动的 Atomic 明文包或 `.vrules` 规则产物与配套原生表现文件。诊断须定位源文件、节、键与行号，差异报告逐项说明近似映射、未支持字段和覆盖关系。

- [ ] 先覆盖盟苏基础遭遇战子集。用两阵营输入分别直接生成可玩包，验证部署、建造、电力、采矿、训练及交战，核对表现与语音绑定。未经手工修补即可运行后再扩展输入范围。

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

#### M6-5h · 遭遇战功能待排期（原 S3-0h）

- [ ] 建造邻接（`Adjacent=`）与蓝图视野抑制、`OnPostHeal` 触发器、持续开关维修（非单点每次触发）。
- [ ] 多格混仓续挖、矿石与采集分离计时、工程师右键趋近施法、4 槽机场起降补弹与多势力/CnCNet `--ai` 启动集成。 [基础遭遇战现状](reference/skirmish-pack-yr-parity.md#局内表现与验收范围)
- [ ] 老兵晋升改为按被击杀目标与晋升单位的造价比例累计经验，目标对齐 `VeteranRatio=3.0`。当前[晋升预设](../crates/engine-client/scenarios/skirmish-pack/yr-core/veterancy.ini)对每次合格击杀加 1 点，累计 3 / 6 次分别晋升老兵、精英。

#### M6-5i · 二期内核深化候选

以下为与 `vera20k` 对照后待评估的差距。按实际依赖合批，是否升版取决于编码或语义变化。

- **寻路与行驶**。评估 `subcell_motion::loose_step` 的集群放宽与非零表面、`scatter_chain` 和 `pre_scatter_contacts` 跨表面让格、70% 进度中途切弧、三级层次 Zone 与增量剪边重搜。真实地图另验双层桥、断桥、隧道、海军贴岸与矿车倒车入场。
- **Schema 重叠**。评估 `Eff_SetModifier` 与 `Status.Modifiers` 的双账本、三套定时与周期机制、`Cond_Counter*` 与 `Cond_Value*`、`CellPlacement` 与 `CellQuery`。对 `[Pathfinding]` 的 21 项进阶参数逐项判断是否可内化，当前继续保留。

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
- 基地车展开在 `Eff_TransformEntity` 中声明 `Offset=-1,-1`，收车声明反向偏移。地面占格事务统一校验偏移后的格点和足迹。建筑源图保持原锚点，展开表现由成功提交的变形事件起播。规则、状态哈希与录像集中升为 V43、V56、V56，规则包和地图容器仍为 V2。 [实体变形](manual/02-entities-and-world.md)
- PR #117 新增纯 INI `PendingBlueprint=Show|Hide`（默认 `Show`，`skirmish-pack` 全部 16 个可建建筑设 `Hide`），隐藏待放蓝图本体/选区/小地图/血条/敌方快照，并在放置模式下在光标处渲染绕过黑幕涂黑（`ignore_fog`）的 0.5 透明度预览。 [视觉配置](manual/06-visuals-audio-ui.md)
- Windows 无头本地验收录制并验证两套各 500 帧的 V56 黄金录像，1、4、8 worker 的录像字节一致，移动与战斗末帧分别为 `c8bc54df69e0bf9c` 与 `8acf42d86207ac8f`。V56 的 32 玩家、20,000 实体、500 帧混战和迷雾样本末帧分别为 `ceaef9667103b270` 与 `d5dab4769a006c21`。
- 对照 `src/render/native_z.rs`、`src/render/zsprite_shader.wgsl` 和 `src/render/foot_depth.rs` 的底边行梯度、附着基准与低处崖脚条件。Atomic 将移动精灵的局部深度与体素内部光栅化分开，世界绘制与点选共用深度顺序。 [地形遮挡配置](manual/06-visuals-audio-ui.md#移动精灵与地形遮挡)
- 零售离屏验收覆盖 HTNK 与 AMCV 在坡底、坡中、坡顶和接缝的完整轮廓，高崖与建筑对 HTNK 的遮挡，以及两种矿石共 48 组单位与生长阶段组合的遮挡与拾取顺序。

<a id="client-feedback"></a>

#### M6-6c · SHP 战斗与建筑动画（原 S3-3，待实施）

本项与 [M6-7c](#m6-7c) 均限定为纯客户端与表现配置，复用既有只读观察，不改仿真，格式零升版，回放逐帧一致。下列素材名为待核对的接入目标。

- [ ] 按弹头选择独立步兵死亡 SHP（如 `ELECTRO`、`FLAMEGUY`）。建筑黄血与红血按损伤阶段配置 `FIRE1`、`FIRE2`、`FIRE3` 火焰，维修时在顶部显示 `wrench.shp`。
- [ ] 将遭遇战包 16 种建筑当前的体素碎片近似替换为零售 `MetallicDebris`（`DBRIS*`）。变卖时逆播 `*MK`，补齐苏军建造厂生产动作 `NACNST_B`。
- [ ] 增加通用飞行弹体 SHP 烟雾尾迹原语，保留 [`IFVMissile` 现有 `D8D8FF` 线性拖尾](../crates/engine-client/scenarios/skirmish-pack/visuals.ini)。

### M6-7 · 局内操控反馈与音频

<a id="m6-7a"></a>
<a id="s3-2a-战术光标与集结反馈"></a>

#### M6-7a · 战术光标与集结反馈（原 S3-2a）

本批客户端改动沿用炮弹修复后的 Rules V45、State Hash V58、Replay V58、`.vrules` V2、VAMAP V2。未增加仿真字段。配置见[战术光标、军衔、载荷与集结点](manual/06-visuals-audio-ui.md#战术光标军衔载荷与集结点)。

只读核对 `vera-mod-base` 的 `2b49b6823`，范围如下。

- `src/render/cursor_atlas.rs`、`src/app/input/cursor.rs`、`src/app/input/camera.rs` 提供图源、帧段、动画节拍、热点与边缘方向。`src/app/persistence/options_profile.rs`、`src/app/input/dispatch.rs`、`src/app/input/radar.rs`、`src/app/input/context_order/action.rs` 和 `src/app/input/context_order/click_command.rs` 用于核对经典左键操作优先级、右键取消、雷达与可选右键下令。
- `src/render/selection_overlay.rs`、`src/app/presentation/ui_overlays.rs`、`src/app/presentation/render/object_extras.rs` 和 `src/rules/object_type/queries.rs` 用于核对军衔、矿货帧、槽数和定位。Atomic 按血条锚点定位，矿货仅本地选中时显示。
- `src/app/presentation/render/build_instances.rs` 调用 `src/app/presentation/target_lines.rs` 绘制本方工厂集结虚线。预设采用 5 实 3 空、两行所属方色加一行黑边。参考实现的相位周期为 15，Atomic 按虚线长度循环，终点增配几何旗标。

Windows 本地通过六战区规则绑定精简往返、正版素材解码、合成与正版离屏像素测试。两套 500 帧录像在 1、4、8 worker 下与本批起点逐字节一致。Intel Arc 140T、Vulkan、1920×1080 调试构建各测 60 帧，20,000 实体全不透明与九成不透明场景 P95 分别为 15.66 和 27.73 ms，均无精灵遗漏。全不透明场景再叠加 100,000 个合成载荷格时 P95 为 34.39 ms，1 次主体绘制加 2 次纹理绘制。计时含动态上传至 GPU 完成，不含构造场景及回读。

2026 年 12 月 12 日，用户确认 CnCNet `-SPAWN`《The Alamo》两分钟手测通过，Release 客户端 SHA-256 前缀 `7A8D5619`。未提供异常现场包。跨平台规模校验以 CI 为准。

<a id="m6-7b"></a>
<a id="s3-2b-局内音频"></a>

#### M6-7b · 局内音频（原 S3-2b）

沿用 Rules V45、State Hash V58、Replay V58、`.vrules` V2 和 VAMAP V2。只读核对 `vera-mod-base` 的 `2b49b6823`，范围如下。

- `src/app/audio_runtime.rs` 调度音乐和语音。`src/audio/theme.rs` 选择后续曲目，`src/audio/music.rs` 处理播放结束、暂停和音量。Atomic 在现有音频回调中按采样位置顺序换曲。
- `src/app/presentation/building_anim.rs` 到 `src/audio/sfx.rs` 的监听器按水平偏移和视口外距离计算声像与增益。`src/audio/arbiter.rs` 与 `src/audio/sfx/playback.rs` 用于核对请求仲裁和播放。Atomic 在并发与冷却判断前过滤超距请求。
- `src/app/loading/transitions.rs`、`src/app/match_runtime/restore.rs` 绑定观察方上下文，`src/audio/vox.rs` 与 `src/rules/sound_ini.rs` 选择语音列。Atomic 直接按观察方 Side 查询原生事件覆写。

本地验收覆盖曲目衔接、暂停恢复、声像与裁切、设置滑块、阵营及模板回退、无声卡降级和正版档案解码。六战区绑定精简往返通过，两套 500 帧黄金录像在 1、4、8 个 worker 下分别与 V58 基线逐字节一致。2026 年 12 月 12 日，用户确认使用 Release 客户端（SHA-256 前缀 `99A3B3BD`）在 CnCNet `-SPAWN` 的《The Alamo》（URBAN）完成盟苏各两分钟手测，并确认首曲结束后自动换曲。未收到异常 F9 现场包。[配置说明](manual/06-visuals-audio-ui.md#播放列表视口声像与阵营播报) · [素材核对表](reference/skirmish-pack-yr-parity.md#s3-2b-音乐和阵营播报)

<a id="m6-7c"></a>

#### M6-7c · 指令、选中与 HUD 反馈（原 S3-3，待实施）

沿用 [M6-6c 的纯客户端边界](#client-feedback)。只读展示现有指令与可见信息，不新增仿真状态或变更格式。

- [ ] `TargetLine` 确认移动用绿线，攻击用红线，按住 Shift 连续下令时绘制路径点折线。选框角显示编队号 `1`–`9`，避让军衔与矿货 Pip。
- [ ] 悬停名称提示须先通过观察方迷雾可见性检查，隐藏的待放蓝图不显示名称或提示。
- [ ] 左上角增加有界战术消息队列，资金牌平滑滚数（Credits Ticker），建筑竣工待放时在 Cameo 显示 `READY`。在已有矿车载荷格之外补齐载客与弹药 Pip。

#### M6-7d · 依赖仿真或地图底座的高阶表现（独立评估）

以下候选需先确认状态、事件或地图数据是否足够，不纳入 M6-6c / M6-7c 的零升版交付范围。

- 战斗与运动依赖包括独立炮塔朝向 `turret_facing`、光棱塔支援折射 `PrismSupport`、`DelayedFireDelay` 蓄能前摇、特种状态视觉、炮弹散布与飞机倾转。
- 地图与资源依赖包括矿石动态生长过渡、水面像素闪光、船只水花、宝石闪光、双层桥梁与隧道遮罩。

<a name="offline-migration"></a>

### M6-8 · 单机完整可玩闭环（强 AI + 离线迁移工具 + 单机存档）

- [ ] 演进现有 `AiPlan` 为高强度声明式/效用对战 AI（不复刻 YR 四层套娃）：按敌方 `Tag` 观测动态调权反制、可读多步小队战术剧本（集结/登船/绕后/卸货/定向打击/残血回修）、基地应急与经济管理，并对接 M5-3 观察方视野提供公平迷雾/难度开关。
- [ ] 在 [M6-8a](#m6-8a) 后补齐全量离线迁移工具，将原版 RA2/YR、Ares、Phobos 的 `rulesmd.ini`、`artmd.ini`、`soundmd.ini`、`aimd.ini`、战区 INI 和旧 `.map` 内联规则统一转换为 Atomic 原生配置。覆盖无前导零小数、大小写不敏感与无前缀节名，输出未覆盖差异报告，迁出既有零售外围读取，并持续沉淀高频 `@Preset` 配方。引擎保留二进制资产解码与 CnCNet 薄协议。
- [ ] 根据实机手测评估长途行军是否需要前瞻重检。若实施，通过原生 INI 配置前瞻格数，并验证寻路行为与回放确定性。
- [ ] 实现规范态确定性快照序列化，支持单机存档/读档与录像快进（读档续跑与连续运行 `state_hash` 逐帧一致）。

<a name="cncnet-l2"></a>

## M7 · CnCNet L2 锁步与 2 万实体联机终验收（原 M5-5 联机部分）

- [ ] 在单机打磨完成后接入锁步命令流、规则摘要握手（`rules_fingerprint`）、基于规范态快照的断线重连、断线检测与 `engine-net` UDP / Tunnel 适配（仅连接使用本引擎的两端）。
- [ ] 在 32 玩家槽、20,000 活实体混合场景完成 1 / 8 线程与跨平台 1,200 帧哈希一致及同引擎双端 CnCNet Tunnel 联机验收（目标保持仿真帧均值 < 15 ms、客户端渲染 < 4 ms，验收记录硬件与运行配置）。

<a id="m8"></a>

## M8 · `.vpak`、LSP 与工具生态（原 M6 分发部分）

- [ ] 实现 `.vpak` 打包与 `ArchiveSource` 后端（包头署名、`SHA-256` 校验、可选 Ed25519 签名、外部启动器模组面板规范展示与离线 `.fingerprints` 内容比对；不承诺防逆向 DRM，永久禁止 `.dll`/Wasm 解密插件）。
- [ ] 在 Schema 稳定后跟进 IDE 补全 / LSP 与外部可视化构筑工具（如模板打包工程）的词典及模块导出契约，并交付轻量 Mod 混装管理器（自动重命名、引用补正，不以混装零冲突为目标）。

<a id="m9"></a>

## M9 · 长期演进（原 V2）

- [ ] 实现自由角点高度网格（彻底铲除预制斜坡）、立体多层桥梁地图与寻路、原版战役 `TEvent`/`TAction` 触发器迁移，以及可选的隔离极客扩展口（保持纯 INI 终端零编程生态主线）。

## 附录 · M6-3 迁移前基线

- **历史 V58 黄金与规模基线**。Windows 本地录制并校验两套 500 帧黄金录像，1、4、8 个 worker 的文件逐字节一致。`movement-lifecycle` 末帧为 `2df25d025e85d901`，`combat` 末帧为 `b86768806be14d5d`。本地 32 玩家、20,000 实体、500 帧单 worker 规模样本中，混战末帧为 `7070578f597abd78`，迷雾末帧为 `3fc1aab42320c98f`。V58 跨平台规模校验待运行。[五档测试指南](reference/cncnet-and-testing.md)
