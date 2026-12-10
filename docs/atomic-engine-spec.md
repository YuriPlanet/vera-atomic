# 原子化 INI 驱动 RTS 引擎：架构规格书、工程约束与执行蓝图

> **规则与回放格式** · **Rules V42 / State Hash V55 / Replay V55 / .vrules V2 / VAMAP V2** · 本规格书阐述项目初心、架构边界、8-Crate 拓扑、十类核心原语与 12 条工程宪章。各阶段的实测见[路线图](roadmap.md)，配置写法见[INI 说明书](manual/01-quickstart.md)。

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

Atomic 运行时的新增内容入口采用原生严格 INI。RA2/YR、Ares、Phobos 的规则、美术、音频、AI、战区 INI 与旧 `.map` 内联规则由外部离线批处理工具迁移。已有零售外围读取在迁出前冻结，禁止新增原版解析或向原版文件混写 Atomic 键。运行时保留二进制素材解码和 CnCNet `spawn.ini` / `RA2MD.INI` 薄协议。 [迁移路线图](roadmap.md#offline-migration)

M5-P 在 Rules V35、State Hash V46 和 Replay V46 下交付。M5-3A 集中升版到 V36 / V47 / V47，M5-3B 沿用三项版本。V1-1A 升至 V37 / V48 / V48，收缩弹头溅射与历史接口；V1-1B 将武器合流到 `Ability` 并扩展跨节预设，V38 / V49 / V49 是 V1 Schema 稳定编码基线。 [V1 Schema 收口与验收范围](roadmap.md#v1-schema)

S3-0 升至 V39 / V50 / V50。V1-2 的预设包保留配置展开所需的驾驶字段，运行包写入已编译的寻路和驾驶策略。规则字段、定点载具弧线和速度比例参与确定性校验，表现层从仿真快照取得车身方向。 [S3-0 行为与验收范围](roadmap.md#s3-0-地面寻路与驾驶)

S3-T 沿用 V39 / V50 / V50。CnCNet 初始场景、运行规则和资源映射在 `app` 层装配，速度与音量由窗口使用。调试查询只读访问当前移动与占格状态，现场包在仿真和回放编码之外保存复验所需的输入。 `yr-sandbox` 验证原语与回归，CnCNet 自选图验证真人手感。 [五档测试指南](reference/cncnet-and-testing.md)

S3-0b 的 Rules V40 记录 `CornerArcRadius`。`CellArc` 使用同一世界距离计算直向和斜向入出点。地面终点减速按 `Deceleration` 逐帧扣除速度比例，保持 Q32.32 积分与精确到格。State Hash 和 Replay 同步升至 V52，体素朝向取档继续由表现层负责。 [S3-0b 行为与验收范围](roadmap.md#s3-0b-载具行驶朝向与接地)

S3-0c 在 INI 编译期换算移动器刻度。所有模式的 `Speed` 为 `(0, 100]`，飞行和弹道的 `MinSpeed` 为 `[0, 100]`，`100` 对应每逻辑帧 1 格。地面与瞬移 `TurnRate` 为 `[0, 128]`，每单位对应每帧 1/256 圈，`128` 可在一帧转向任意朝向。飞行和弹道的 `TurnRate` 继续使用 `[0, 1]` 的归一化系数，`SlowdownDistance` 与 `CornerArcRadius` 仍以格为单位。编译后的定点语义与 Rules V40 / State Hash V52 / Replay V52 一致。 [INI 迁移方法](manual/03-movement-and-map.md#locomotor-scales)

S3-0d 的地面整格移动从当前位置朝向本次位移目标。目标为本格路径段的格心或下一条格内弧线的入点。共享子格的门户步进及起点等于目标的情形继续使用离散格方向。State Hash 与 Replay 升至 V53，规则编码沿用 V40。 [S3-0d 验收范围](roadmap.md#s3-0d-地面载具位移与朝向)

S3-0e 在既有工作预算内对折角与非单调绕弯做两阶段平滑，并按当前通行成本判断替换。格网移动进入已租入的目标格即交接占位，后车按既有槽位顺序申领刚释放的格。地形坡度元数据供仿真定点高度和客户端 VXL 姿态共用，CnCNet `GameSpeed` 只控制客户端墙钟节拍。本批统一升至 Rules V41、State Hash V54、Replay V54 及 VAMAP V2。 [S3-0e 验收范围](roadmap.md#s3-0e-地面寻路与驾驶)

`SearchClosure=WriteOnce` 在首次发现搜索状态时写入步价和来路。`Exact` 保留松弛。平面排他式地面 `WriteOnce` 在最高拥堵等级遇到实际抬升步价的友军时，按 `RouteAroundSearchBudget` 限定优先绕行额度。优先搜索在额度内找到路线或证明无路时归还预留余量，耗尽时按普通拥堵权重在同一个请求预算内重试。地形、占位和接触判断继续沿用同一管线。

格内弧线出弧后可用当帧剩余路程接续同表面下一个合法弯道。共享子格在宽松角模式下可对点斜走，所经侧格须通过地形与预留校验，帧末位置仍由合法租约覆盖。连锁让格按稳定槽位顺序和帧工作预算执行。遇到可预判的移除、冲量或致死接触时，空闲目标可提前一步躲避，随后按正常接触规则处理。地面 VXL 的起停摇晃、开火反冲与炮塔归位由客户端配置和已有表现事件驱动。

S3-0f 以强类型阶段保存地面行进状态和预占租约，路径几何与暂停原因分别表示。V54 哈希还原既有字段值并按同一顺序写入。主推进与帧尾余量调用共同的步进几何与租约提交，各自沿用原有的准入顺序和预算结算时机。示例包通过已有 `PassageRules` 和 `OnContact` 让指定履带车对敌方步兵生效。 [S3-0f 验收范围](roadmap.md#s3-0f-地面寻路收尾)

通用向量运动器收口将所有模式的速度刻度统一为每 64 点对应每帧 1 格。`GroundContact` 在规则中显式保存受控飞行与冲量实体的触地策略，武器抛射体沿用撞击行为；`Lifetime` 区分不超时与配置的超时时长。状态覆写通过统一离地与占格事务切换地面、飞行和弹道；显式冲量先完成，挂起的运动事件根先于重新启动处理。多表面离地使用当前表面高度，落地依据高度、表面状态与租约选择落点。规则编码、状态哈希、录像与规则包分别使用 V42、V55、V55 和 V2，地图格式保持 V2。 [配置与迁移](manual/03-movement-and-map.md#locomotor-scales)

盟苏基础遭遇战内容通过 `skirmish-pack` 的原生规则、开局和客户端表现 INI 交付。蓝图放置、生产、采集、电力计数和雷达条件组合现有原语，零售 INI 核对在运行时之外完成。 [S3-0g 数值与验证范围](reference/skirmish-pack-yr-parity.md)

地表表现使用零售导入输出的视觉瓦片索引、地图灯光与覆盖物数据。过渡瓦片在通行、地面类型与坡面已确定后求值。水波使用客户端时钟，地表痕迹根据已存在的表现事件生成，原生 INI 可以覆写地图灯光。该路径保持当前规则、地图快照、状态哈希与录像编码。 [S3-1a 验收范围](roadmap.md#s3-1a-地表与地图视觉)

迷雾的格网视野、实时目标授权与雷达规则由仿真求值。客户端只消费观察方快照，用表现配置决定遮罩颜色、边缘素材与雷达离线样式。敌方对象的亚帧显示位置须通过当前格网视野检查。客户端从已披露画面维护有界残影，观察方切换或视觉配置重载后重新建立记录。渲染纹理和残影只随客户端会话生存。 [规则入口](manual/02-entities-and-world.md#5-战争迷雾和雷达条件)

仿真可以指定寻路与自动索敌的工作线程数。自动索敌的并行批次由剩余帧预算约束，批内每个射手都能获得完整的原定工作额度。游标、真实耗用及诊断按原顺序归并，尾部不足完整额度时以实际剩余预算串行计算。射击复核及提交继续使用同一稳定顺序。线程配置属于运行时策略；所链接实测针对历史 V47 基线。 [双平台 1、4、8 线程实测](archive/release-history.md#5-m5-4a-只读武器索敌)

观察方快照的实体和仪表向量由窗口交替复用。过滤、预算消耗、瞬态提示授权和输出顺序仍位于同一观察入口。世界精灵用固定六顶点矩形和每实例 72 字节的 GPU 记录绘制。建筑逐像素深度、目标压暗、迷雾与绘制顺序由既有表现语义决定。 [20,000 实体离屏前后对照](archive/shp-vxl-render-comparison.md#m5-4b-同机离屏对照)

### 1.3 三大统一支柱与务实工程权衡

- **泛对象化**：建筑、步兵、载具、战机、抛射体、可燃地形、围墙、工具箱与建筑蓝图统一抽象为 `EntityHandle(slot, gen)` 与稀疏组件；实体默认自动持有同名标签（可通过 `[EntityDefaults]` 或个体 `AutoNameTag` 开关配置），不再把行为绑定在旧式注册大类上。[02 · 泛对象与世界](manual/02-entities-and-world.md)
- **泛技能化**：生产是技能的真子集。超武、武器、工厂生产、部署、维修、变卖与科技研发统一向单条正交 `[Ability:*]` 管线合流；生产特化队列分配和产物放置、出厂，共享技能可用性、费用、充能、暂停、取消、退款和提交，不设独立业务规则或账本。队列可处理仅有 `Effects` 的研发，UI 与技能逻辑彻底解耦。[05 · 泛技能与经济](manual/05-abilities-and-econ.md)
- **通用向量与格网运动器**：地面格网 A*（可配正交/对角步长与 `CornerMode`、`SubCellSlots=1|3|5`、8×8 局部修补、4 worker 只读并行、`SurfaceId` 桥隧、`NavClearance` 净空、4×4 威胁图与泛对象 `PassageRules`）与自由空间 `VectorBody` 质点向量核心（悬停/固定翼/弹道/三维冲量/状态覆写移动器/沿途碰撞与碾压）共同对齐 **15 TPS（1 秒 = 15 帧）** 逻辑基准；客户端以调速与高刷亚帧插值分离视觉流畅度与逻辑时钟。[03 · 移动与寻路](manual/03-movement-and-map.md)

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
- **去逻辑符号 `.vrules` 与署名 `.vpak` / `.fingerprints`**：V1-2 提供预设库和运行规则两种 `.vrules` 载荷，默认剥离源码路径、行号、注释、`@Preset` 宏定义与内部逻辑节名；允许的表现、场景和 AI 绑定通过对应规则节的 `@PublicBinding=yes` 显式公开，包括 UI 和 AI 引用的 `Condition`；预设可声明公开共享 Tag/UiSlot。`--strip-all` 完全去符号，适用于无需名称绑定的入口。`SHA-256` 校验容器完整性，不是签名或防逆向保证。后续 `.vpak` 支持现代压缩、包头署名元数据（`SHA-256` + 可选 Ed25519）与离线像素/音频纯内容指纹 `.fingerprints` 抓拆包盗用；**永久禁止 `.dll` 原生插件与 Wasm 资产解密扩展**，严禁对 256 色 SHP/VXL 做破坏调色板与 Remap 的隐写水印。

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
| 8 | **Unified Abilities** | 统一 `OperationStore` 账本 | 涵盖武器、主动超武、`CastStep` 多段选点、双模生产队列、`Effects` 纯研发、`DataLink`（`Keep`/`Detach`/`Transfer`）与采集 `RouteCycle` |
| 9 | **Locomotors & Surfaces** | 格网 A* × `VectorMotion` × 队列 | 可配 `[Pathfinding]`、`SubCellSlots=1\|3\|5`、`SurfaceSpan`/`SurfaceLink` 桥梁隧道、`NavClearance` 净空、4×4 威胁、`PassageRules`、三维 `VectorBody` 与冲量 |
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
| **C11** | **6 大黄金纯 INI 与四档门禁** | `ci`（无商业素材纯无头）/ `gpu` / `retail` / `scale` 分层验收 |
| **C12** | **遗产与客户端边界隔离** | 严守局内引擎定位（无大厅/主菜单），局内表现参考 `vera-mod-base` 按 L3 独立实现，禁止泄密本机绝对路径 |

---

## §6 长期演进蓝图

```mermaid
flowchart LR
    M0["M0–M4c 原语与大一统 ✅"] --> M5["M5-2/P/3/4 寻路/表现/迷雾/性能 ✅"]
    M5 --> V1["V1 Schema 极简收口与 .vrules"]
    V1 --> SP["单机精磨 / 强AI / 离线迁移 / 存档快照"]
    SP --> NET["CnCNet L2 锁步联机与 .vpak/LSP（延后）"]
    NET --> V2["V2 自由角点网格与立体多层桥"]
```

各里程碑的详细拆解、格式基线与验收状态见[开发路线图](roadmap.md)。
