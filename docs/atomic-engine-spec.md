# 原子化 INI 驱动 RTS 引擎：架构规格书、工程约束与执行蓝图

> **规则与回放格式** · **Rules V46 / State Hash V60 / Replay V60 / .vrules V3 / VAMAP V2** · 本规格书阐述项目初心、架构边界、8-Crate 拓扑、十类核心原语与 12 条工程宪章。各阶段的实测见[路线图](roadmap.md)，配置写法见[INI 说明书](manual/01-quickstart.md)。

> **项目初心**为服务喜欢红色警戒的 Mod 创作者。引擎用 Atomic 原生 INI 组合玩法，保留干脆的格网微操、只读二进制素材解码和外部 CnCNet 启动链。局内引擎面向 32 玩家与 2 万实体，Mod 作者通过高级 INI 标签和参数创作。

架构以当前 Atomic 原生配置、接口和格式为准。历史配置按当前规格迁移，历史产物按其源码提交复验。 [当前版本合同](../AGENTS.md#仿真与确定性)

---

## §1 项目定位、基本约定与工程权衡

本引擎定位于**服务喜欢红色警戒的 Mod 创作者的下一代纯 INI 局内创作引擎**（原版红警手感、素材与经典遭遇战是默认起点与试金石，而非逐字还债的复刻清单）。引擎**不追求**在内部数据结构与汇编执行步骤上逐字节复刻 `gamemd.exe`，也**不继承**现有 `vera20k` / `MG_vera20k` 中 `sim/` 与 `app/` 的历史重耦合结构；仅剥离复用只读二进制资产解码层，从零构建干净、高性能、面向 32 玩家槽的新内核。

### 1.1 四项产品基本约定

1. **谁是用户（终端零编程边界）**：用户严格分为**引擎开发者**与 **Mod 开发者**。只有引擎开发者编写 Rust 算法；面向 Mod 开发者的所有玩法能力必须通过纯 INI 标签与参数接口暴露，绝不预设 Mod 作者编写任何编程语言源码（在终端编程语言自由度上投入的设计均为无效设计）。
2. **功能原子化**：拒绝硬编码业务整体模块（例如写死整体护盾类或单独闸门/列车移动支线）；应下沉为通用计数器、伤害拦截改写、状态、动态通行规则与筛选组合，让老系统成为新原语在特定配置下的完整子集。
3. **多层封装**。底层原语提供可组合的 INI 接口。引擎开发者维护成品 `@Preset` / `PresetCompat`，Mod 作者使用公开的高级标签与参数，可视化构筑工具沿用同一入口。
4. **交付与纯局内边界**：外部 CnCNet 客户端负责局外大厅、联机房间、选图与战役菜单壳，**本仓库只负责局内引擎与外围启动/传输适配，绝不在引擎内重复造大厅或主菜单 UI**；允许 Mod 混装并可由外部构筑/管理工具提供轻量自动重命名与引用补正，但**任何情况下不将“任意 Mod 混装零冲突”设为引擎目标**。

### 1.2 原生配置与迁移边界

**当前运行时边界**。规则使用 Atomic 原生 INI、编译期 `@Preset` / `PresetCompat` 或 `.vrules`（`PresetPack` 与 `RuntimeRules`）。`engine-schema` 统一解析、展开与校验，`engine-sim` 只接收强类型规则，`engine-client` 读取原生 `visuals.ini`、`audio.ini` 等配置。冻结已有零售外围读取，不新增原版规则、美术或音频 INI 运行时解析。保留二进制素材解码与 CnCNet 薄协议。

**路线 A**。主仓永久保留明文 `skirmish-pack`。[M6-4](roadmap.md#m6-4) 的 [yr-core](manual/07-presets-cookbook.md#yr-core) 在编译期展开，运行时只消费强类型规则。明文、独立挂载预设库、直接加载运行包三路均核对规则字节、公开绑定和逐帧状态。整名由单个参数提供的模板在展开后按实参检查重名，涉及匿名改写的名称仍由打包器预先检查潜在碰撞。

**后续规划**。[M6-8a](roadmap.md#m6-8a) 将以同一库为编译目标，离线转换 `rulesmd.ini`、`artmd.ini`、`soundmd.ini` 的盟苏子集，支持常用 Phobos 语法糖与独立 Atomic 补丁层。原版文件中不混写 Atomic 键。[M6-8](roadmap.md#offline-migration) 再扩展到 Ares/Phobos、AI、战区与旧地图内联规则并迁出冻结读取。

- [M6-3a](roadmap.md#m6-3a) 规定队列与施法会话分阶段接管同一操作的时钟与费用。产物通过统一提交事务落位，省略冷却与显式零冷却的计费和连发语义相同。预设数值先按目标类型求值，再检查时序和组件约束。
- [M6-3b](roadmap.md#m6-3b) 将同版本固定基线、跨 worker 与双平台比对分开校验。执行和比较共用[规模清单](../.github/scripts/scale-plan.ps1)，缺失结果即失败。自动化范围见[测试流程](reference/cncnet-and-testing.md#test-flow)。
- **当前版本与分工**：Rules V46 / State Hash V60 / Replay V60 / `.vrules` V3 / `VAMAP` V2。规则与寻路核心演进至通用向量运动器、编译期 `Calc` 与 7 项常用、21 项进阶寻路配置、单位变形格偏移（`Offset=±511`）及盟苏遭遇战示例；地表过渡/水体循环/SHP 痕迹/程序光束、原生像素 HUD 与待放蓝图光标虚影（`PendingBlueprint` + `ignore_fog`）保持表现与仿真严格隔离。M6-7a 的光标、军衔、矿车载荷和集结线由客户端根据输入状态与只读观察绘制，按现有命令提交操作。[M6-7b](roadmap.md#m6-7b) 已验证多曲目 BGM、声像与距离衰减和按阵营路由 EVA。各里程碑的版本演进、黄金哈希与双平台规模记录见[开发路线图](roadmap.md)与[历史归档](archive/release-history.md)，编码契约见[原语契约](reference/primitive-contracts.md)。

### 1.3 三大统一支柱与务实工程权衡

- **泛对象化**：建筑、步兵、载具、战机、抛射体、可燃地形、围墙、工具箱与建筑蓝图统一抽象为 `EntityHandle(slot, gen)` 与稀疏组件；实体默认自动持有同名标签（可通过 `[EntityDefaults]` 或个体 `AutoNameTag` 开关配置），不再把行为绑定在旧式注册大类上。[02 · 泛对象与世界](manual/02-entities-and-world.md)
- **泛技能化**：生产是技能的真子集。超武、武器、工厂生产、部署、维修、变卖与科技研发统一向单条正交 `[Ability:*]` 管线合流；生产特化队列分配和产物放置、出厂，共享技能可用性、费用、充能、暂停、取消、退款和提交，不设独立业务规则或账本。队列可处理仅有 `Effects` 的研发，UI 与技能逻辑彻底解耦。[05 · 泛技能与经济](manual/05-abilities-and-econ.md)
- **通用向量与格网运动器**：地面格网 A*（固定 `ExpandOnce`，可配正交/对角步长与 `CornerMode`、`Entity.SubCellSlots=1|3|5`、8×8 局部修补、4 worker 只读并行、`SurfaceId` 桥隧、`NavClearance` 净空、4×4 威胁图与泛对象 `PassageRules`）与自由空间 `VectorBody` 质点向量核心（悬停/固定翼/弹道/三维冲量/状态覆写移动器/沿途碰撞与碾压）共同对齐 **15 TPS（1 秒 = 15 帧）** 逻辑基准；客户端以调速与高刷亚帧插值分离视觉流畅度与逻辑时钟。[03 · 移动与寻路](manual/03-movement-and-map.md)

> [!NOTE]
> **三项不走极端的务实权衡**：
> 1. **`[Armor]`/`[Warhead]` 是 `Eff_DealDamage` 的倍率表与标识**。V1-1A 将溅射几何和距离衰减收归 `SearchArea`、`ValueExpr` 与效果器组合。状态、截击、按弹头区分死亡动画由效果器、状态与表现提示表达。
> 2. **大面积再生矿石走稀疏瓦片层，单柱资源/树木/工具箱走统一实体**：在 2 万同时存活实体配额下，避免成千上万格矿石挤占 `EntityStore` 热槽位。
> 3. **角点自由高度网格与立体多层桥留待 V2**。V1/M5 先以通用稀疏 `SurfaceId(u16)` 覆盖单层桥梁，沿用 TMP 素材和冻结中的地图外围读入。

| 决策维度 | 当前基线结论 | 说明与边界 |
| :--- | :--- | :--- |
| **V1 玩法兼容范围** | **通用原语底座 + 现代直觉经典遭遇战** | 底层原子原语覆盖 YR 与高频扩展通用能力；遭遇战预设坚持 L3 现代直觉并保留原生寻路/表现对齐选项，不还原 `gamemd` 历史崩溃/内存怪癖；Ares/Phobos 配置由计划中的离线工具批量迁移 |
| **父子数据链失联策略** | 编译期显式指定 | `DataLink.OnSourceLost` 必须显式指定 `Keep` / `Detach` / `Transfer`（`Transfer` 须配 `TransferFilter`） |
| **高层封装 INI 语法** | **Atomic 高级标签与显式 `@Preset`** | `PresetCompat` 处理已定义的 Atomic 高级标签别名。历史语法入口以当前 Schema 为界冻结。 |
| **V1 地形系统边界** | **原版高度/阻挡导入 + 稀疏瓦片 AE + `SurfaceId` 桥梁表面** | 辐射等效果作为稀疏 `TileEffect` 挂在地图格；桥梁/隧道经 `[SurfaceSpan]`/`[SurfaceLink]` 表达；自由角点网格划入 V2 |
| **现有 CnCNet 客户端接入** | **外围两阶段适配（L1 已就绪、L2 延后）** | 适配器严格隔离在 `engine-client` 与 `engine-net`，`engine-sim` 完全无感知，不与旧 `gamemd.exe` 跨引擎联机 |
| **Mod 分发与资产保护** | **去符号 `.vrules` + `.vpak` 署名清单与内容指纹，不搞 DRM/插件** | 不承诺防逆向 DRM，永久禁止 `.dll`/Wasm 解密插件（详情见 §2.5） |

---

## §2 总体 5 层架构与 8-Crate 单向 DAG 拓扑

### 2.1 五层逻辑与数据流

```mermaid
flowchart TD
    subgraph L1["1. 规则与宏编译层 (engine-schema · 加载期一次完成)"]
        INI["多层 INI 与 Mod 包"] --> EXP["双层展开器 (隐式经典键值与 @Preset 模板 -> 原子)"]
        EXP --> COMP["静态编译器 (Tag / Counter / Condition / Effect -> 密集数字索引与字节码)"]
    end

    subgraph L2["2. 资产与地图底座 (engine-assets / engine-map)"]
        AST["只读资产解码 (MIX / SHP / VXL / TMP / PAL / CSF)"]
        MAP["瘦身静态地形 + SurfaceId 表面 + 1B/格 Clearance + 8x8 分块"]
    end

    subgraph L3["3. 统一原子仿真内核 (engine-sim · 运行期零字符串)"]
        ENT["统一 EntityHandle(slot, gen) + 热 SoA 表 + DenseSparseSet 按需组件池"]
        SCOPES["多级作用域 Tags(5级) & Counters(4级)"]
        BUS["精准分桶事件总线 (EventBus) + 深度限流 BFS 效果队列"]
        PIPE["确定性管线: 指令链 -> 只读并行寻路与仲裁 -> 向量运动 -> 索敌/技能与弹道 -> 权威提交"]
    end

    subgraph L4["4. 表现防火墙协议 (engine-render-proto)"]
        PKT["极瘦只读 RenderFramePacket + UiBindingPacket (永不克隆世界)"]
    end

    subgraph L5["5. 纯数据驱动客户端 (engine-client)"]
        REN["wgpu 深度渲染 + 15 TPS/亚帧插值 + 音频 EVA"]
        UI["纯 INI UiCanvas 画布 + 侧栏/小地图 + F3/F5 沙盒调试"]
    end

    COMP --> PIPE
    MAP --> PIPE
    ENT <--> PIPE
    SCOPES <--> PIPE
    BUS <--> PIPE
    PIPE --> PKT
    AST --> REN
    PKT --> REN
    PKT --> UI
```

### 2.2 Workspace 8-Crate 物理分层（编译器强制无环）

1. **`engine-math`**：确定性定点数 `SimFixed`、检查算术与地形高度标尺。
2. **`engine-assets`**：只读二进制解码器（`.mix` / `.shp` / `.vxl` / `.hva` / `.tmp` / `.pal` / `.csf` / `.wav` / `.bag` / `.idx`）及 `ArchiveSource` 抽象，零玩法逻辑。
3. **`engine-schema`**：INI 层叠与 `[#include]`、双层预设宏展开器、静态交叉引用与环检查、密集数字 ID 与版本化编码编译器。
4. **`engine-map`**：静态地形底盘、`.map` 导入、`SurfaceSpan`/`SurfaceLink` 表面与静态 `Clearance` 净空计算。
5. **`engine-sim`**：10 大原子原语的唯一权威宿主，源码按 `core`、`rules_eval`、`events`、`abilities`、`motion`、`combat`、`world` 七领域组织（`#![forbid(unsafe_code)]`，禁用 `String`、`HashMap`/`HashSet`、`BTreeMap`/`BTreeSet`、浮点与墙钟）。
6. **`engine-net`**：版本化回放格式、逐帧 `state_hash` 校验，以及后续锁步协议与 CnCNet L2 传输封装。
7. **`engine-render-proto`**：跨线程只读表现协议（`RenderFramePacket` / `TerrainPacket` / `UiBindingPacket`）。
8. **`engine-client`**：应用装配（`app/`）与原生窗口客户端（`window/`，`vera-client` 强制 YR 素材），`vera-headless` 仅启用 `app` 特性零图形链接。

更详尽的模块职责与编译依赖矩阵见[架构图纸](reference/architecture.md)。

### 2.3 原 VERA20k 资产解码复用边界与许可证

- **全仓 `GPL-3.0-only`**：全部 8 个工作区 Crate 统一采用 `GPL-3.0-only`；Mod 作者编写与分发的 INI、`.vrules`、`.vpak` 与美术音频数据属于外部数据输入，版权与许可归原作者所有。
- **4 级复用红线**。二进制素材解码归 `engine-assets` / `engine-map`，旧 `.map` 外围读取在迁出前冻结。渲染数学与深度方案按 `RenderFramePacket` 在 `engine-client` 独立实现。`spawn.ini` / `RA2MD.INI` 与 Tunnel 薄适配隔离在 `engine-client` / `engine-net`。禁止引入旧 `vera20k-core`、`sim/`、`rules/`、`app/` 代码。 [局内表现参考合同](../AGENTS.md)

### 2.4 CnCNet 启动适配与 2.5 Mod 分发安全策略

- **CnCNet 分阶段接入**：L1（本地 `-SPAWN` / `spawn.ini` / `spawnmap.ini` / `RA2MD.INI`）已隔离在 `engine-client/src/app/cncnet/`；L2（同引擎借道房间/Tunnel 联机与 `rules_fingerprint` 握手）延后至单机打磨及 V1 Schema / `.vrules` 完成后接入 `engine-net`；永久保留纯 CLI 与无头测试作为一等入口。[接入契约与五档测试](reference/cncnet-and-testing.md)
- **去逻辑符号 `.vrules` 与署名 `.vpak` / `.fingerprints`**：M6-2 提供两种 `.vrules` 载荷。`PresetPack` 保留编译所需的预设定义，供宿主展开。`RuntimeRules` 默认剥离源码路径、行号、注释、预设定义与内部逻辑节名。允许的表现、场景和 AI 绑定通过对应规则节的 `@PublicBinding=yes` 显式公开，包括 UI 和 AI 引用的 `Condition`；预设可声明公开共享 Tag/UiSlot。`--strip-all` 完全去符号，适用于无需名称绑定的入口。`SHA-256` 校验容器完整性，不是签名或防逆向保证。后续 `.vpak` 支持现代压缩、包头署名元数据（`SHA-256` + 可选 Ed25519）与离线像素/音频纯内容指纹 `.fingerprints` 抓拆包盗用；**永久禁止 `.dll` 原生插件与 Wasm 资产解密扩展**，严禁对 256 色 SHP/VXL 做破坏调色板与 Remap 的隐写水印。

---

## §3 10 个核心原子原语与底层设计契约

所有下述原语的完整字段参数见 [INI 说明书（02–06 章）](manual/02-entities-and-world.md)，运行期阶段顺序与预算上界见[原语契约](reference/primitive-contracts.md)。

| # | 原子原语 | 核心形态 | 能力与契约摘要 |
| :--- | :--- | :--- | :--- |
| 1 | **Unified Entity** | `EntityHandle(slot, gen)` | 统一建筑、步兵、载具、战机、抛射体、资源、可燃地形、围墙、箱子与蓝图；单局上限 32 玩家 / 20,000 活实体 |
| 2 | **Sparse Components** | SoA 热列 + 按需组件池 | `Transform`、`Vitality`、`Weapons`、`Appearance`、`Collider`、`EcaHost`、`Counters`、`Abilities`、`CommandQueue`、`UiBindings` 与 `Container`/`Attachment` |
| 3 | **Scoped Tags** | `TagId(u32)` + 分页位集 | Entity / House / Ally / Side / Global 五级作用域；支持 `AutoNameTag` 与同桶清除优先 |
| 4 | **Scoped Counters** | `{ val, min, max, initial }` | Entity / House / Ally / Global 四级作用域；增量合并后限幅、实变派发、可绑定 `ValueExpr` 与 UI |
| 5 | **Validators** | 树/扁平谓词字节码 | `All`/`Any`/`Not`、标签/计数/状态/存活/所属/概率、`ValueExpr` 比较（深度 ≤ 16，指令 ≤ 64） |
| 6 | **Target Filters & Spatial** | 8×8 分块网格 + 筛选器 | `Cylinder`/`Sphere`/`Cone`/`Line`、`IndexTag` 标签分桶、`SortMode`、`Verses` 继承及可选 32 玩家实时视野门控 |
| 7 | **ECA & Status** | 分桶 `EventBus` + BFS + 伤害钩子 | 25 类事件、`Set` 与 `Sequence` 阶段屏障、三阶段同步伤害改写、`Status`（修饰/周期/脉冲/验证器）与稀疏 `TileEffect` |
| 8 | **Unified Abilities** | 统一 `OperationStore` 账本 | 涵盖武器、主动超武、`CastStep` 多段选点、统一生产队列（`Concurrency` 控制工位，`Capacity` 控制总容量）、`Effects` 纯研发、`DataLink`（`Keep`/`Detach`/`Transfer`）与采集 `RouteCycle` |
| 9 | **Locomotors & Surfaces** | 格网 A* × `VectorMotion` × 队列 | 可配 `[Pathfinding]`、`Entity.SubCellSlots=1\|3\|5`、`SurfaceSpan`/`SurfaceLink` 桥梁隧道、`NavClearance` 净空、4×4 威胁、`PassageRules`、三维 `VectorBody` 与冲量 |
| 10 | **Data-Driven UI & Visuals** | 只读快照、Atomic `visuals.ini` 与 `UiCanvas` | `RenderFramePacket` / `UiBindingPacket`、原生素材发现、步兵序列、建筑状态层、独立 SHP 动画、持续粒子、状态染色与体素残骸、体素光照与姿态、侧栏与画布、`audio.ini` / EVA、F3/F5 沙盒 |

---

## §4 六大黄金纯 INI 验证基线

六套黄金原型原稿持续参与编译与回归验证（详见 [07 · 预设与配方手册](manual/07-presets-cookbook.md)）：
1. [条件武器技能与抛射体](../crates/engine-schema/tests/fixtures/rule_compiler/01_weapons.ini)
2. [矿车与精炼厂（通用采集循环原型）](../crates/engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini)
3. [黄金护盾与伤害拦截](../crates/engine-schema/tests/fixtures/rule_compiler/03_shield.ini)
4. [两次选格多段主动技能](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini)
5. [工厂、集结与数据链](../crates/engine-schema/tests/fixtures/rule_compiler/05_factory.ini)
6. [雷达与生产里程碑奖励](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini)

---

## §5 12 条工程约束宪章（CI 与评审红线）

> [!CAUTION]
> 工程执行以仓库根目录 [AGENTS.md](../AGENTS.md) 为规范最高真相；下表为长期架构红线摘要。

| 编号 | 约束名称 | 核心红线 |
| :--- | :--- | :--- |
| **C1** | **终端零编程铁律** | 引擎能力必须同步暴露纯 INI 与纯 INI 回归测试；永久禁止 `.dll` / Wasm 解密插件或预设 Modder 编程 |
| **C2** | **原子化准入红线** | 禁止硬编码业务耦合结构；入核前必须通过四步“元逻辑不可再分检视” |
| **C3** | **逻辑大一统、物理极稀疏** | 语义统一为 `EntityHandle(slot, gen)`；内存层严禁胖结构体，未挂载稀疏组件占 0 字节 |
| **C4** | **加载期全编译、运行期零字符串** | 仿真源码禁止 `String`、`HashMap`/`HashSet`、`BTreeMap`/`BTreeSet`、浮点与墙钟 |
| **C5** | **确定性与第一天回放** | `engine-sim` `#![forbid(unsafe_code)]`，Q32.32 确定性算术 + 逐帧 `state_hash` 跨平台对齐 |
| **C6** | **事件零轮询、顺序无关与熔断** | 事件分桶、同桶共同前态、BFS 派生预算熔断并带 INI 源位置诊断 |
| **C7** | **并行读写分离与表现防火墙** | 只读计算后确定顺序仲裁提交，表现协议永不克隆世界、关闭观察零哈希差异 |
| **C8** | **句柄隔离与 `EntityStore` 不变量** | 对外仅暴露不透明 `EntityId`，校验发令 House 与存活；实体同名标签与显式 `[Tag]` 冲突报错 |
| **C9** | **8-Crate 单向 DAG 与文件上限** | 物理无环 8 Crate；单 `.rs` 文件软预警 800 行（超限先拆后扩）、硬上限 1,000 行 |
| **C10** | **双层 INI 封装与混装边界** | 底层原语与高层 `@Preset` 同步推进；不将“任意 Mod 混装零冲突”设为引擎目标 |
| **C11** | **6 大黄金纯 INI 与五档门禁** | `ci`（无商业素材纯无头）/ `gpu` / `retail` / `scale` / `playtest`（CnCNet 自选图两分钟实机手测）分层验收 |
| **C12** | **遗产与客户端边界隔离** | 严守局内引擎定位（无大厅/主菜单），局内表现参考 `vera-mod-base` 按 L3 独立实现，禁止泄密本机绝对路径 |

---

## §6 长期演进蓝图

```mermaid
flowchart LR
    M0["M0–M4c 原语与大一统 ✅"] --> M5["M5-2/P/3/4 寻路/表现/迷雾/性能 ✅"]
    M5 --> M6["M6 单机规则、预设、遭遇战与表现"]
    M6 --> M7["M7 CnCNet L2 与锁步终验"]
    M7 --> M8["M8 分发与作者工具"]
    M8 --> M9["M9 立体地图与战役"]
```

各里程碑的详细拆解、格式基线与验收状态见[开发路线图](roadmap.md)。
