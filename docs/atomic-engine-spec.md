# 原子化 INI 驱动 RTS 引擎：架构规格书、工程约束与执行路线图

应用外壳按 `engine-client/src/app/` 与 `src/window/` 分层：`app` 负责共享场景、回放、零售素材和 CnCNet 装配，`window` 只在同时启用 `app` 与 `window` 时编译。`vera-headless` 提供 `run`、`record`、`verify`、`bench`、`spawn` 五个动词，可仅启用 `app` 运行。

当前局内测试使用 [yr-sandbox 手测入口](manual-testing.md)；历史场景验收记录只说明对应旧版本，不能证明当前窗口或性能结果。

当前格式基线为 **Rules V35 / State Hash V46 / Replay V46**。地面寻路通过 `[Pathfinding]` 配置步长权重、目标处理、角点检查和重寻路冷却。M5-2B 为桥梁和隧道引入通行表面及有向连接，并以静态净空约束宽体移动。M5-2C 提供可选威胁图、基于实体标签和观察可见性的通行规则、请求内走廊摘链和只读 worker 前车轨迹加权。关闭增量配置时沿用 B 批的原始状态哈希。工作区 CI、黄金录像、规模回放和用户窗口手感各有独立验收记录。[参数规格](rule-compiler.md#地形材料与移动) · [路线图](roadmap.md#当前基线与阶段总览)

仿真源码按 `core`、`rules_eval`、`events`、`abilities`、`motion`、`combat` 和 `world` 七个领域组织，不新增 crate 或仿真阶段。[领域职责](architecture.md#仿真源码组织)及[本次整理的验证范围](roadmap.md#当前基线与阶段总览)单独记录。

> **定位**：一份可直接用于立项评审、模块划分与 AI/团队协同开发的创始级技术规格书与执行蓝图。
>
> **项目初心**：**服务于喜欢红色警戒的 Mod 创作者**——保留红警干脆的格网微操手感、直接复用现有 `MIX / SHP / VXL / HVA / TMP / PAL / .map` 素材生态与外部 CnCNet 启动链、坚持终端 INI 零编程门槛；同时以纯数据驱动的原子化组合取代“改 C++/汇编补丁”，只做纯粹、高性能、面向 32 玩家与 2 万实体的**局内引擎**，不追求 1:1 复刻 `gamemd.exe` 或非通用历史冷门特例。

---

## §1 项目定位、基本约定与工程权衡

本引擎定位于**服务喜欢红色警戒的 Mod 创作者的下一代纯 INI 局内创作引擎**（原版红警手感、素材与经典遭遇战是默认起点与试金石，而非逐字还债的复刻清单）。引擎**不追求**在内部数据结构与汇编执行步骤上逐字节复刻 `gamemd.exe`，也**不继承**现有 `vera20k` / `MG_vera20k` 中 `sim/` 与 `app/` 的历史重耦合结构；仅剥离复用只读二进制资产解码层，从零构建干净、高性能、面向 32 玩家槽的新内核。

### 1.1 四项产品基本约定

1. **谁是用户（终端零编程边界）**：用户严格分为**引擎开发者**与 **Mod 开发者**。只有引擎开发者编写 Rust 算法；面向 Mod 开发者的所有玩法能力必须通过纯 INI 标签与参数接口暴露，绝不预设 Mod 作者编写任何编程语言源码（在终端编程语言自由度上投入的设计均为无效设计）。
2. **功能原子化**：拒绝硬编码业务整体模块（例如写死整体护盾类）；应下沉为通用计数器、伤害拦截改写、状态与筛选组合，让老系统成为新原语在特定配置下的完整子集（如无限武器槽取代写死的 `Primary`/`Secondary`，无限绑定能力取代独立的超级武器表）。
3. **多层封装**：先打牢可直接用 INI 调用的原子原语（事件、计数器、标签、移动器覆盖、效果器链、筛选器、UI 绑定），再通过 `@Preset`/`PresetCompat` 提供成套高层成品 INI 语法，为后续可视化模板编辑器预留清晰的可替换部件边界。
4. **交付与纯局内边界**：外部 CnCNet 客户端负责局外大厅、联机房间、选图与战役菜单壳，**本仓库只负责局内引擎与外围启动/传输适配，绝不在引擎内重复造大厅或主菜单 UI**；允许 Mod 混装并可由外部构筑/管理工具提供轻量自动重命名与引用补正，但**任何情况下不将“任意 Mod 混装零冲突”设为引擎目标**。

### 1.2 三大统一支柱与三项务实工程权衡

- **泛对象化**：建筑、步兵、载具、战机、抛射体、可燃地形、围墙、工具箱与建筑蓝图统一抽象为 `EntityHandle(slot, gen)` 与稀疏组件；实体默认自动持有同名标签，可通过全局或个体开关配置，不再把行为绑定在旧式注册大类上。[同名标签规则](rule-compiler.md)
- **泛技能化（M4c 彻底合流）**：生产是技能的真子集。超武、武器、工厂生产、部署、维修、变卖与科技研发统一向单条正交 `[Ability:*]` 管线合流；生产特化队列分配和产物放置、出厂，共享技能可用性、费用、充能、暂停、取消、退款和提交，不设独立业务规则或账本。队列可处理仅有 `Effects` 的研发，UI 与技能逻辑解耦。[技能](abilities.md) · [生产](production.md)
- **通用向量运动器（已随 Locomotor V2 交付）**：统一驱动 8 邻域/直行格网单位、悬停、固定翼、弹道与 `Eff_ApplyImpulse` 三维冲量（支持活体抛射、受控下降与 `Status.OverrideLocomotor`）；具名降落伞能力仍待纯 INI 验证；逻辑规则标称时钟对齐 **15 TPS（1 秒 = 15 帧）**，客户端通过多档调速与高刷亚帧插值分离视觉流畅度与逻辑帧率。

[PR #66](https://github.com/YuriPlanet/vera-atomic/pull/66) 将冲量、受控飞行与弹体统一存储并共享碰撞预算，格式为 Rules V26 / State Hash V37 / Replay V35；六组 32 玩家、20,000 实体的 500 帧回放在 Windows 与 Linux 逐帧一致，另覆盖满世界变形。[规模验证](https://github.com/YuriPlanet/vera-atomic/actions/runs/47273683904) · [飞行与碰撞](projectile-flight.md)

[PR #67](https://github.com/YuriPlanet/vera-atomic/pull/67) 使用 Rules V27 / State Hash V38 / Replay V36，配置角度门控、转弯倍率和跨格余量，调整绕障平滑、让格、编队和静态连通域预检。[双平台 CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278701085) 已通过；[双平台规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278703387) 覆盖 32 玩家、20,000 存活实体各配置 500 帧并比较双平台哈希。回放不测窗口手感或实际混战渲染性能。客户端已实现 `F` 拖线编队、`O` 锁阵、普通移动保持队形、地面波纹和最短弧朝向插值；客户端可执行程序无头测试 152 项通过、10 项忽略，两份既有 V36 录像各 500 帧逐帧一致，第 200 帧输入扰动产生分歧。客户端改动保持 V27 / V38 / V36；实机窗口手感和 GPU 性能待测。[纯 INI 用例](../crates/engine-sim/tests/movement/pathfinding_feel.rs)

子格专题的历史验收使用 **Rules V32 / State Hash V44 / Replay V43**。实体或其静态移动器以纯 INI 选择 1、3、5 个槽；实体显式配置优先，缺省为 1，同一格仅同 House 同布局共享，显式 1×1 footprint 可共享，多格和蓝图占整格，不同 House（含盟友）互斥。普通实体的布局在临时移动器覆盖期间保持稳定，位置与占格索引由事务维护，表现层读取真实位置，不叠加第二次偏移。本机纯 INI 回归覆盖出生、预留、死亡、变形和拓扑事务，非中心直线及途中遇占用后的回退，客户端无头快照核对 XY；[双平台规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769)已完成，窗口手感待实测。[参数与验收范围](rule-compiler.md#地形材料与移动) · [参考对照](../crates/engine-sim/tests/fixtures/pathfinding_parity/README.md)

上一批寻路已合并：8×8 局部组件按结构占格事务更新，地形断连可投影，动态封门不报告到达；独立路径任务按稳定顺序提交，粗走廊失败可在剩余预算内回退。[双平台无头对照](roadmap.md#寻路专题无头规模对照)不代表用户窗口体验或 GPU 性能。历史录像保留原源码版本用于校验。

主动与手动队列准入共享每 House 工作预算和条件、账户检查；瞬时扣款由操作层返回计数变化事件，各入口保持自己的派发时点，事件入队和 `PayOnCast` 仍在写集事务内仲裁。武器瞬发与跨帧路径共用单发收尾，生产仅特化队列分配和产物放置、出厂。性能测量与验收记录见[技能生命周期混战测量](roadmap.md#技能生命周期混战测量)。

> [!NOTE]
> **三项不走极端的务实权衡（架构推荐）**：
> 1. **保留轻量 `[Armor]`/`[Warhead]` 数值倍率表作为 `Eff_DealDamage` 参数**：仅用纯数据表表达护甲继承倍率与溅射几何（兼顾 `Verses=0%` 自动跳选性能优化），其余全部附加效应（状态、截击、按弹头区分死亡动画）统一交由效果器与事件钩子表达。
> 2. **大面积再生矿石走稀疏瓦片层，单柱资源/树木/工具箱走统一实体**：在 2 万同时存活实体配额下，避免成千上万格矿石挤占 `EntityStore` 热槽位。
> 3. **角点自由高度网格与立体多层桥留待 V2**：V1/M5 先以通用稀疏 `SurfaceId(u16)` 覆盖单层桥梁并完整兼容现有 `.map`/TMP 地形资产，不在 V1 阶段提前掀翻等距地图底座。

| 决策维度 | 当前基线结论 | 说明与边界 |
| :--- | :--- | :--- |
| **V1 玩法兼容范围** | **通用原语底座 + V1 现代直觉经典遭遇战包** | 底层原子原语直接覆盖 YR 与高频扩展通用能力（护盾、拦截、护甲继承、替身等）；V1 官方预设包按现代直觉重做经典遭遇战（保留“神似”手感，不复刻 `Verses=2%` 挂标签或负伤害清寄生等历史怪癖），视觉聚焦现有 `SHP / VXL / TMP / PAL`（真彩序列帧留后期）；Ares / Phobos 老补丁 INI 批量迁移与战役 `TEvent`/`TAction` 触发器留待 M6 / V2 |
| **父子数据链失联策略** | 编译期显式指定；M4c-1 集成 `Transfer` | 工厂与产出单位通过代数句柄建立数据链：`DataLink.OnSourceLost` 必须在规则中显式指定（`Keep` / `Detach` / `Transfer`），无隐式默认；`Transfer` 与显式 `TransferFilter` 已通过 M4c-1 本机回归；例如遥控坦克显式配 `OnSourceLost=Detach` |
| **高层封装 INI 语法** | **同时支持隐式兼容键值与显式模板调用** | 编译器加载期同时展开传统键值对（如 `Primary=120mm`、`Shield.Strength=300`）与显式模板语法（如 `@Preset=StandardShield(300)`） |
| **V1 地形系统边界** | **原版高度/阻挡导入 + 稀疏瓦片 AE + 桥梁表面 ID** | 辐射等效果直接作为稀疏 AE 挂在地形瓦片上；桥梁作为普通实体通过表面 ID 取代 `OnBridge`；自由角点高度网格划入 V2 |
| **现有 CnCNet 客户端接入** | **作为外围适配层分两阶段接入（L1 进 M2、L2 进 M5）** | 复用 Modder 现成的 DTA/XNA CnCNet 客户端处理大厅/选图/战役菜单；适配器严格隔离在 `engine-client` 与 `engine-net`，`engine-sim` 完全无感知，不与旧 `gamemd.exe` 跨引擎联机 |
| **原 VERA20k 系统复用与许可证** | **按 4 级白名单分层复用 + 全仓统一 `GPL-3.0-only`** | 纯只读资产与 `.map` 压缩块解码可直接剥离；等距渲染数学/Shader 与 `spawn.ini`/Tunnel 协议仅作参考按新接口重写；旧 `sim/`/`rules/`/`app/` 仅作规格字典严禁搬入（详见 §2.3）；全部 8 个引擎 Crate 统一采用 `GPL-3.0-only`，Mod 数据文件（INI / `.vrules` / `.vpak`）版权与许可归原作者所有 |
| **Mod 分发与资产防拆包策略** | **去符号 `.vrules` + `.vpak` 署名清单与内容指纹，不搞 DRM/插件** | 发布期导出剥离 `symbols` 的 `.vrules` 防抄玩法逻辑；`ArchiveSource` 原生支持 `.vpak`（带包头署名与离线纯内容 `.fingerprints` 指纹库抓改名偷素材）；不承诺防逆向 DRM，永久禁止 `.dll`/Wasm 资产解密插件（详见 §2.5） |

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
        AST["只读资产解码 (从原仓库剥离 MIX / SHP / VXL / TMP / PAL / CSF)"]
        MAP["瘦身静态地形 (8-16B/格) + 分块空间网格 + 稀疏瓦片 AE 表 + 32位迷雾位图"]
    end

    subgraph L3["3. 统一原子仿真内核 (engine-sim · 运行期零字符串)"]
        ENT["统一 EntityHandle(slot, gen) + 热 SoA 表 + DenseSparseSet 按需组件池"]
        SCOPES["多级作用域 Tags & Counters (Entity / House / Ally / Side / Global)"]
        BUS["精准分桶事件总线 (EventBus) + 深度限流 BFS 效果队列"]
        PIPE["确定性并行管线: 指令链 -> 并行移动 -> 并行筛选索敌 -> 并行技能与弹道 -> 权威提交"]
    end

    subgraph L4["4. 表现防火墙协议 (engine-render-proto)"]
        PKT["极瘦只读 RenderFramePacket + UiBindingPacket (几百 KB, 永不克隆世界)"]
    end

    subgraph L5["5. 纯数据驱动客户端 (engine-client)"]
        REN["wgpu 批渲染画布"]
        UI["声明式 UI 画布 + 动态效果器按钮 + 计数器实时绑定 + 自动排布与排序"]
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

从第一天起拒绝“百万行代码塞进 1~2 个巨型 Crate”，由 Cargo 依赖图在编译期斩断循环依赖：

1. **`engine-math`**：确定性定点数 `SimFixed`、坐标与向量、角度与查表几何。
2. **`engine-assets`**：只读剥离自现有仓库 `src/assets/` 的二进制解码器（`.mix` / `.shp` / `.vxl` / `.hva` / `.tmp` / `.pal` / `.csf` / 音频）及零外部重依赖 `ArchiveSource` 抽象（支持散落目录 / `.mix` / 原生 `.vpak` 容器与包头署名读取），零玩法逻辑。
3. **`engine-schema`**：INI 层叠合并、双层预设宏展开器、静态交叉引用与死循环检查、密集数字 ID 与字节码编译器（支持导出剥离 `symbols` 的发布态 `.vrules`）。
4. **`engine-map`**：静态只读地形底盘（8–16 字节/格）、分块空间网格（Chunk Spatial Grid，如 `8x8` 格一块）、稀疏瓦片 AE 挂载表、桥梁可走表面 ID、32 位玩家迷雾位图；地图导入器可复用原 VERA 只读 `.map` 二进制压缩块解码（`IsoMapPack5` / `OverlayPack`），并抛弃旧运行时胖 `MapGrid`。
5. **`engine-sim`**：10 大原子原语的唯一权威宿主，包含统一实体池、多级作用域表、分桶事件总线、BFS 效果队列、技能/移动/战斗并行阶段与权威提交阶段。
6. **`engine-net`**：锁步指令流、规则编译器产物摘要校验（含展开后原子表哈希）、回放录制与断线检测，以及外层 CnCNet UDP / `[Tunnel]` 传输封装适配。
7. **`engine-render-proto`** 提供表现库读取的快照协议，`RenderFramePacket` 与 `UiBindingPacket` 已正式交付。
8. **`engine-client`** 的应用入口装配资产源、地图、仿真和只读快照，支持局内窗口（`vera-client`）与无界面（`vera-headless`）启动。窗口入口只负责局内操控与渲染（含 15 TPS + 亚帧插值、声明式侧栏与小地图、SHP/VXL 深度渲染、`cpal` 音频混音与 CnCNet L1 本地启动适配）；局外大厅/选图留由外部 CnCNet 启动器承担，CnCNet L2 锁步传输随 M5 接入。

### 2.3 原 VERA20k 系统复用分层表与许可证边界

局内 UI、操控表现和画面绘制的源码核对及独立实现要求，以根目录 [AGENTS.md](../AGENTS.md) 的局内表现参考合同为准。

为避免重写底层二进制格式浪费工期，同时杜绝历史耦合回流，对原 `vera20k` 代码按以下 **4 级白名单** 严格分层处理：

| 分层 | 原 VERA 可复用/参考内容 | 新引擎中的处理方式 | 收益与边界 |
| :--- | :--- | :--- | :--- |
| **1. 直接剥离复用（零玩法耦合）** | `src/assets/`（`MIX` / `SHP` / `VXL` / `HVA` / `TMP` / `PAL` / `CSF` / `AUD` / `BAG` / `IDX`）与 `.map` 二进制压缩块解码（`IsoMapPack5` / `OverlayPack` / `OverlayDataPack` / LZO / LCW） | 抽成纯只读解析器放进 `engine-assets` 与 `engine-map` 导入器，**严禁带入旧运行时胖 `MapGrid`** | 省掉 M0–M1 啃专有压缩格式与字节码的数周脏活 |
| **2. 图形与算法参考（按新接口重写）** | `render/` 中的等距投影公式、SHP 调色板 Remap 着色器、VXL 法线查表、Z-Buffer 深度偏移 | 仅借鉴数学与 Shader 算法，在新 `engine-client` 中直接对接瘦身 `RenderFramePacket` | 避免重踩等距渲染穿模、偏色与体素发黑坑 |
| **3. 协议与兼容性参考（按新边界重写）** | 原仓 `spawn.ini` / `spawnmap.ini` / CnCNet Tunnel 字段定义与实测兼容坑点 | 参考字段语义，在 `engine-client` 与 `engine-net` 适配层独立重实现 | 加快现有客户端接入，不把旧运行时假设带进内核 |
| **4. 仅作规格字典（严禁搬代码）** | `vera20k-core`、`sim/`、`rules/`、`app/`、`ui/` | 仅用于核对原版 RA2/YR 默认值、规则语义与交互细节，并翻译为纯 INI 高层预设 | 彻底隔绝旧系统耦合与历史债 |

> [!IMPORTANT]
> **已锁定许可证策略（全仓 `GPL-3.0-only`）**：本引擎全部 8 个工作区 Crate 统一采用 **`GPL-3.0-only`**（与剥离自原 VERA20k 的 `engine-assets` 保持一致），从根上禁止闭源改版与私有加密壳分支。同时明确边界：**Mod 开发者编写与打包的 INI、`.vrules` 与 `.vpak` 美术/音频资源属于引擎运行时读取的外部数据输入，不受引擎 GPLv3 传染**，版权与分发许可完全归 Mod 作者自行决定。

### 2.4 现有 CnCNet 客户端接入规范（外围适配层）

借助 Modder 手中现成的 DTA / XNA CnCNet 客户端，可将局外大厅、地图列表、模式选择与战役菜单直接复用到新引擎，但必须遵守 **“两阶段落地、严格隔离、不锁死核心”** 原则：

1. **L1（M2 落地）—— 本地 / 遭遇战 / 战役启动适配**
   - 支持 `-SPAWN` 启动参数，由 `engine-client` 解析 `spawn.ini`（地图、玩家/AI 槽位、阵营、颜色、出生点、初始资金、游戏速度、模式开关、随机种子）及 `RA2MD.INI` 的基础音画配置，统一翻译为引擎原生的 `MatchConfig`。
   - 将客户端自动合并生成的 `spawnmap.ini` 送入 `engine-schema` 的最高覆盖层（或后续叠加层），与多层 INI 编译器无缝对接。
2. **L2（M5 落地）—— 同引擎借道 CnCNet 房间与 Tunnel 联机**
   - 解析 `spawn.ini` 中的 `[Other1]..[OtherN]`、`[Tunnel]`、本地 `Port` 与 `Seed`。
   - 让 `engine-net` 的确定性锁步包通过 CnCNet UDP / Tunnel 转发通道收发，并在握手阶段强制校验 `rules_fingerprint`，防止版本或规则包不一致进入对局。
3. **四条硬性隔离与不做清单**
   - **架构单向隔离**：`spawn.ini` / `RA2MD.INI` 解析只允许留在 `engine-client`，Tunnel 帧封装只允许留在 `engine-net`；`engine-sim` 永远只认 `MatchConfig` 与原子规则表，**不知道世上有 CnCNet 或 `spawn.ini`**。
   - **不做跨引擎联机**：只支持双方均运行本引擎时借道 CnCNet 房间/Tunnel 联机，不兼容原版 `gamemd.exe` 联机协议。
   - **不走 `Syringe.exe` / DLL 注入链**：CnCNet 客户端直接拉起新引擎可执行文件。
   - **不被旧 8 人上限绑死核心，且保留独立入口**：适配层兼容 `spawn.ini` 传统 8 人槽位，但引擎内部 `MatchConfig` 支持至多 32 个玩家槽；同时永久保留纯命令行与无头启动作为一等入口，不让自动化回归测试、2 万单位压测与未来独立启动器被 CnCNet 绑架。

### 2.5 Mod 分发、去符号规则包与 `.vpak` 署名指纹策略

面向开源跨端引擎，必须把**“防抄 INI 玩法”**与**“防扒美术素材”**拆开处理，用零架构污染的务实方案抬高伸手党门槛：

1. **防抄 INI 玩法逻辑 —— 发布去符号预编译规则包（`.vrules`）**
   - 依托 `engine-schema` 将纯数字可执行程序与 `symbols` 符号表彻底分离的设计，Modder 开发期使用明文 INI，正式分发给玩家时可导出**剥离 `symbols` 与注释的 `.vrules`**。
   - 即使引擎完全开源，`.vrules` 中仅保留 `Tag #142`、`Counter #37`、`Op 18(Ref 9, 10)` 等纯数字索引与指令流，无节名、无注释、无预设宏结构，既加快加载与联机哈希校验，又有效阻止抄袭与随手二改（是否允许他人基于源码混装由作者自行在 INI 与 `.vrules` 间选择）。
2. **`ArchiveSource` 与现代打包容器 `.vpak`**
   - 在 `engine-assets` 内定义零外部重依赖的 `ArchiveSource` trait，原生统一支持：**散落目录**（开发调试）、**原版 `.mix`**（兼容原版与老 Mod）与**引擎原生 `.vpak`**（支持现代压缩、快速索引、消除 MIX 哈希碰撞）。
   - `.vpak` 的核心价值是加载性能与统一分发，并顺带将只会使用 XCC Mixer / FinalMix 一键拖文件的用户挡在门外；**引擎明确不承诺“抗逆向加密 DRM”**。
3. **`.vpak` 包头署名清单 + 离线纯内容指纹（专克拆包改名党）**
   - **包头署名与完整性**：`.vrules` 与 `.vpak` 包头均可携带只读署名元数据（`ModName`、`ModID`、作者署名、版本号、许可声明、`Homepage`）、各文件 `SHA-256` 及可选作者数字签名（如 Ed25519），供外部启动器的加载页或模组信息面板规范展示（不埋设带副作用的暗桩）并防二次篡改夹带；定位为挡住伸手党随手搬运与提供帧级盗用取证，不承诺抗逆向 DRM。
   - **离线 `.fingerprints` 内容指纹库**：官方打包工具在生成 `.vpak` 时，同步为原作者导出纯内容指纹清单（剥离文件名与文件头，仅对 SHP/VXL 像素/体素或音频采样做内容哈希）。即使素材被拆包改名塞入其他包，原作者仍可通过比对工具自动识别重合文件与帧级证据。
   - **禁止破坏 256 色索引格式**：严禁在原版 256 色索引调色板资产（SHP / VXL）内部硬塞像素隐写水印（会直接导致跳色、花屏并破坏阴影/阵营 Remap 色，且另存即被清洗）；未来真彩素材（PNG / WebP 等）的隐写水印亦只作为离线打包器可选功能，引擎运行时保持零水印解码负担。
4. **明确不做的反拆包红线（禁止 `.dll` 与 Wasm 解密插件）**
   - 永久禁止加载原生 `.dll` 自定义资源读取器（破坏跨平台、触发安全拦截并违反 C1）。
   - **V1 亦不引入 `.wasm` 资产解密模块**：在本地开源引擎中，公开接口（`read_file(name) -> bytes`）无法防御“神谕攻击”（直接调用 `.wasm` 吐出明文，无需逆向算法），同时还会引入 Wasm 运行时依赖、拖拽加载性能、制造 Wasm-in-Wasm 嵌套负担并违背 C1 零编程原则。

---

## §3 10 个核心原子原语与底层数据模型

长期目标是用以下十类原语组合上层玩法。表中的传统机制用于说明映射目标。各原语当前能执行的字段和操作见实现契约。[原语契约](primitive-contracts.md)

| # | 原子原语 | 核心数据结构与内存形态 | 作用域 / 能力边界 | 传统红警机制映射示例 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | **Unified Entity** | `EntityHandle { slot: u32, gen: u32 }` | 语义层统一涵盖建筑、步兵、载具、战机、抛射体、资源、地形物、建筑蓝图 | 彻底取消单位大类硬切分与独立炮弹系统 |
| 2 | **Sparse Components** | 热公用 SoA 与按需分配的稀疏组件 | 按实际挂载维护组件记录。已实现生命与状态等稀疏数据，`Container`（离散槽位）与 `Attachment`（在图挂点）由 M3 验收 | 生命、数值修饰、载员、驻军、寄生、插件与航母子机 |
| 3 | **Scoped Tags** | `TagId(u32)` 与分页位集 | Entity / House / Ally / Side / Global 五级作用域。效果可增删标签，实体默认得到自身模板的同名标签，可配置关闭 | `InfantryTypes`、`VehicleTypes`、`AircraftTypes` 可在迁移时映射为注册标签 |
| 4 | **Scoped Counters** | 定点数/整数结构 `{ val, min, max, initial, mods }` | **4 级作用域**：Entity / House / Ally / Global；变化可派发事件、可实时绑定 UI、可被它数据按公式修正 | 生命延伸资源（护盾）、弹药、MP、第二经济、雷达计 10、经验值 |
| 5 | **Validators (判定条件)** | 静态编译的树/扁平谓词字节码（`AND/OR/NOT`） | 比较标签、距离、生命值、所属方、计数器数值、状态（如原 Mission）、地形表面 | 技能前置、武器选用条件、科技树按钮显隐、事件触发过滤 |
| 6 | **Target Filters (目标筛选器)** | 基于 Chunk 空间网格的区域查询 + Validator 过滤 | 半径/扇形/全图、敌我关系、Tag 白/黑名单、抑制者/指引者节点、目标表面可达性 | 超武选区与屏蔽、武器索敌（含 **A 射 B 导**）、移动合法目的地（吞并 `MovementZone`） |
| 7 | **ECA (事件-条件-效果器)** | 精准分桶订阅 `EventBus` + 深度限流 BFS `EffectQueue` + **可嵌套效果节点链** + **同步可改写伤害管线** + **一等计时器与声明式 `Status`** | 监听移动/开火/部署/转向/停止/进出容器(`OnEnterContainer`/`OnExitContainer`)/伤害拦截(`OnPreArmorDamage`/`OnPreTakeDamage`/`OnPreFatalDamage`/`OnPostTakeDamage`)/死亡/计时/计数变更；区域进出监听为待评估目标；`SearchArea`/`Set`/叶效果器沿 `(Caster, Source, Target)` 三锚点透传上下文；`Status` 聚合修饰器、周期计时、伤害响应、视觉层与 `DisableValidator`/`RemoveValidator`；同帧层数增删确定性合并；内置 `ForceMission`/`ClearTarget`/`TransferOwner`/`RestoreOwner`/`SetLocomotorOverride`/`SetControlFlags`/`TransformEntity`/`PreventDeath` | 护盾减伤（含自身护甲/上限/穿透）、点防御拦截、护甲遗传 `Verses` 计算、复仇/反馈、心控转移与还原、混乱毒气、强改移动器、单位变形、辐射瓦片 AE、10 动员兵触发造犀牛 |
| 8 | **Unified Abilities (技能)** | 状态机 `Idle / Charging / Casting / Channeling / Cooldown`（M4c 向单条正交管线合流） | `TriggerMode` 支持 `Active`、`Auto` 及组合；被动、持续等为设计目标。技能与 UI 解耦。自动阶段选点及跨入口组合正在本批验收；M4c-1 主动与队列的共享效果步进、武器条件及可选费用已有本机回归 | 原版超级武器（建筑绑定技能）、全部武器系统、工厂生产技能 + 队列管理器 + 父子数据链、科技研发 |
| 9 | **Locomotors & Command Chains** | 统一 `GroundGrid`（8 向 A* + 直行拉直 + `LandType`）× `VectorMotion`（Q32.32 3D 质点向量）× `VecDeque<CommandNode>`（`Locomotor V2` 已交付） | 统一驱动步兵、履带、轮式、海军/两栖、悬停/固定翼、瞬移与弹道；受控下降已有验证，具名降落伞待纯 INI 验证；支持 `Status.OverrideLocomotor`、`Eff_ApplyImpulse` 三维冲量、沿途碰撞、通用 `Crush` 碾压与安全离/落地占格 | 统一全部运动器；RA3 牛蛙式活体抛射；路径点排队巡逻；建筑蓝图 = 半透明无碰撞普通实体；AI 小队行动 |
| 10 | **Data-Driven UI & Visual Layers** | 声明式画布节点 + 自动排布器 + 排序规则 + `UiBinding` 订阅 + **声明式视觉层（Visual Layers）** | 位置与功能解耦；面板切换；超武排序；**效果器动态授予/回收限时按钮**；计数器绑定；状态条件驱动多态动画（取代 `artmd` 组合膨胀）、步兵 `Sequence`/`InfDeath`、`FireFLH`/炮管后坐、粒子、`Smudge`/`VoxelAnim`/`Paintball`/光源 | 侧边栏、建造页签、第二经济数字条、动态技能按钮、科技树、建筑/单位全表现层 |

### 3.1 真实 RA2/YR 机制现实校准补充（基于传统词典与 Kratos 实践）

以下 9 项设计契约参考 RA2/YR `rulesmd` / `artmd` 词典、武器、超武与 AI 机制，以及 Kratos 的触发与效果器实践。已交付能力和验收范围见[路线图](roadmap.md)与[原语契约](primitive-contracts.md)。

1. **显式同步可改写伤害管线、定点数值表达式与统一 `Verses` 继承查表**
   - 命中依次应用火力、护甲前改写、本体 `Armor`/`Verses` 和受伤倍率，再进入受伤前及可能的致死前钩子。生命写入后先派发受击方的 `OnPostTakeDamage`，有效来源的 `OnPostDealDamage` 读取实际正向生命损失，随后执行死亡钩子。`Eff_Heal` 用于独立恢复生命。[伤害契约](primitive-contracts.md#生命与伤害阶段) · [状态与治疗](status.md)
   - 三个前置钩子可同步改写当次命中。选敌的 `acquire` 与伤害结算共用 `Armor`/`Verses` 继承查表。护盾自身护甲、穿透、单次上限、溢出和有符号伤害已有纯 INI 回归。解除隐形、清除寄生及原版免疫边界待各自验收。[伤害契约](damage-primitives.md)
   - `ValueExpr` 使用有界 Q32.32 表达式，读取生命、计数器、水平距离或当前伤害上下文，支持 `Add`、`Sub`、`Mul`、`Div`、`Min`、`Max`、`Clamp`。吸血、反伤与按比例写入使用同一套数值能力。[静态与运行证据](damage-primitives.md#护甲前改写数值表达式与阵营归属)
2. **分离正交的 `Container`（离散容器）与 `Attachment`（在图挂点）组件**
   - 明确拆分为两个独立稀疏组件，避免将离图槽位与在图随动坐标揉成大一统组件：
     - **`Container`（离散槽位与离图进出）**：管理容量、成员句柄、`OnEnterContainer` / `OnExitContainer`（覆盖运兵载具 `Passengers`、建筑驻军 `CanBeOccupied` / `CanOccupyFire`、机场停机位 `Helipad`、奴隶矿场池 `Enslaves`）；
     - **`Attachment`（在图三维挂点）**：实体留在地图与空间查询中，按宿主 `heading` 确定性同步 `(local_x, local_y, local_z)` 偏移（覆盖恐怖机器人寄生、建筑升级插件 `PowerUp1..3`、跟随替身 `Stand`、航母独立甲板炮台/起降点）；
     - 复合机制（如多功能载具按乘客切换槽位 `IFVMode`、航母/V3/无畏子机 `Spawns`）由 `Container` / `Attachment` + `DataLink` + `OnEnterContainer` 组合而成。
3. **动态修饰器栈、一等 `Status`、可嵌套效果链与细粒度微调法则**
   - **`ModifierStack`**：所有火力/受伤/移速/攻速/射程/**生产速率（`BuildSpeed`）**/**技能充能速率（`RechargeSpeed`）**倍率（支持归零暂停，生产队列按变更惰性重算进度以表达多厂加速、低电减速与 EMP 停摆）、隐形/反隐、特定弹头/心控/辐射免疫、禁止开火/禁止选中均走可叠加可撤销的修饰器表，不直接覆写基础数值。
   - **计时器与声明式 `Status`**。计时器提供 `Reset`、`Cancel`、`AddDuration` 和 `TriggeredTimes`。每实体每种状态保留一个挂载，支持数值修饰、周期脉冲、同步伤害响应、禁用和移除条件。同一实体同时到期的脉冲从同一前态求值。视觉层和多层叠加是后续设计。[状态契约](status.md)
   - **效果组合与死后归属**。事件可用 `Set` 合并写入、用 `Sequence` 编排同帧阶段、用 `SearchArea` 重新绑定 `Target`。投射物、地格与一次性信号保存 `CasterHouse` 和来源句柄。来源失效后仍可向原 House 归账。独立导引者、`CasterTemplate` 和跨帧角色续体另行验收。[串联效果](effect-sequences.md) · [阵营归属](damage-primitives.md)
   - **细粒度微调开关与双层预设等价法则**：各类细节行为微调 flag（边界条件、免疫/穿透/继承/索敌限制等）保留为原语与管线上的正交一等参数，不退化为孤立特化业务模块；护盾、导弹拦截等高层能力均由底层原语组合而成，同时可通过纯 INI `Preset` 与 `PresetCompat` 暴露简洁语法（例如 `Interceptor.Range` 直接映射为底层 `SearchArea.Radius`），`Preset` 参数类型覆盖 `Name` / `Int` / `Fixed` / `Bool` / `List`。
   - **按交互标签查询抛射体**。默认索敌遍历生命值分桶，显式 `IndexTag` 查询相应的独立标签分桶。点防御已通过 `Interceptable` 标签、`SearchArea` 和敌方筛选完成纯 INI 运行验收。混战候选开销列入 M5。[空间查询 ADR](adr-search-filter-cooldown.md) · [点防御回归](../crates/engine-sim/tests/status_and_events/status_presets.rs)
   - **`TransformEntity(Inherit=...)` 与 6 个必备控制原语**：原生提供变形替换效果器（可选继承血量比例、经验、计数器、标签、归属、挂载态），并将社区高频痛点控制操作直接纳入标准 `EffectOp`：`ForceMission`、`ClearTarget`、`TransferOwner` / `RecordOwner` / `RestoreOwner`、`SetLocomotorOverride`（磁电磁力波强改移动方式）、`SetControlFlags`（混乱毒气友军寻敌与忽略玩家指令）、`PreventDeath`。
4. **遭遇战 AI 归位原子骨架**
   - 原版遭遇战 AI 不另起孤立大系统：`AIBasePlanningSide` 归入基地布局策略，AI 造兵统计与 `AITrigger` 归入 House 级条件/计数器与事件评估，`TaskForce`/`TeamType` 组队执行原语 9 的指令链（承接 `AIScript`）。
5. **声明式视觉层（Visual Layers）与真实地图杂项归宿**
   - 视觉表现是与逻辑原语并列的一等声明式原语，而非后期补丁：加载期将 `artmd` 中数以百计的组合动画键（`Active`/`Special`/`Production`/`LowPower` × `Damaged`/`Garrisoned`/`Powered`）、步兵 `Sequence`/`InfDeath`、`FireFLH`、炮管后坐、激光/电弧/拖尾、护盾受击/破盾特效与血条状态、粒子系统、弹坑 `Smudge`、体素碎片 `VoxelAnim`、染色 `Paintball` 与点光源统一展开为 **“状态条件 → 视觉层条目”** 送入 `RenderFramePacket`。
   - 树木（`Terrain`）、围墙（`Wall`）、矿柱与工具箱（`Crate`/`Powerups`）归入统一实体；大面积矿石生长扩散（`Tiberium`）归入稀疏瓦片数据层；高地伤害/射程修正（`[ElevationModel]`）归入通用校验与管线常量表。
6. **传统 INI 迁移前端兼容陷阱**
   - 真实 RA2/YR INI 广泛存在**无前导零小数**（如 `AccelerationFactor=.1`）、**大小写不敏感键名**与**无类型前缀节名**（`[SectionName]`）。原生原子格式保持严格语法，面向原版 INI 的兼容/迁移前端（M4/M6）必须显式覆盖这些历史语法测试。
7. **轻量 2.5D 高度、通用稀疏 `SurfaceId` 与 `SearchArea` 排序**
   - 已交付实体热列中的 `z: SimFixed`、`Layer(Ground | Air | Subterranean)` 与预留 **`surface_id: u16`**。地面和飞行分别使用 `Ground` 与 `Air`，`Subterranean` 预留。默认地表 `surface_id = 0` 沿用扁平数组直接索引。[实体姿态与表现契约](primitive-contracts.md)
   - M5 使用**通用稀疏 `SurfaceId` 表面图**接入非零表面，使单层桥梁与 V2 多层立交桥共享寻路规则、各自维护动态占用，并支持桥体损毁连锁。M4 提供硬件深度缓冲与分层拾取。
   - 后续通用 `SearchArea` 显式区分 **2D 圆柱 / 3D 球体**半径与**目标排序/平局决胜规则**（`Nearest` / `Farthest` / `LowestHP` / `DeterministicRandom`），明确 `MaxTargets` 截断前的排序。
8. **多格建筑占地、YR 格网寻路手感与大尺度挂点单位（M3 / M5）**
   - **保留原版 YR 格网寻路与占位手感 + 友军局部让格**：所有移动单位继续使用既有格网 A* 与离散格占位（保留红警干脆停格、敌我卡位与 2 万单位确定性预算，不引入连续物理碰撞体或软排斥推挤）；在此之上增加一条确定性**友军局部主动让格**轻规则（闲置且未锁定的友军在阻塞友军通道、工厂出口或狭窄路口时，优先向相邻空可行格让出 1 格）。
   - **静态多格建筑（M3）**：支持多格占地（如 `2x2`、`3x2`、`4x4`、船厂海陆混合占地与出厂净空位 `Bib`）及“点到最近占地格边缘”的射程/交互测距；移动单位保持轻量格网占用，并以局部邻格轻规则处理碾压（`Crusher` / `Crushable`）与工厂出厂让路。
   - **动态连通和独立寻路批次（本批）**：8×8 局部连通组件与跨块出口按占格事务有界更新；可碾目标按移动器、阵营和接触条件判断，未知或预算耗尽不会当作墙。静态地形断连可投影，结构封闭不虚报到达。按到期顺序冻结请求，同一只读世界上计算独立路径，再按稳定槽位顺序仲裁提交。长途粗走廊和邻块是优先搜索范围，精细 A* 失败后在同一预算内回退全图，不承诺走廊结果是全图最优。[纯 INI 运行回归](../crates/engine-sim/tests/movement/pathfinding_parity/zone.rs)
   - **大尺度移动单位（M3 挂点 / M5 净空图）**：写实航空母舰等大型单位不搞离散多格涂色，也不写连续碰撞物理，直接组合两项轻量能力：
     - **`Attachment`** 支持随 `heading` 旋转的局部三维挂点偏移 `(local_x, local_y, local_z)`（M3）：船首/船中/船尾受击与近距测距部位、独立近防炮/舰炮、可击毁局部模块与甲板起降点直接用标准子实体 + `DataLink` 表达；
     - `engine-map` 按地形层预计算 `1 B/格` 静态 **`Clearance` 净空距离图**（M5）。有净空约束的单位沿用 YR 格网 A*，通过 `O(1)` 判定 `clearance >= unit.nav_clearance` 选择足够宽的航道。寻路状态按格和 `SurfaceId` 记录。无额外拓扑的地图沿用扁平寻路。
9. **因果诊断、确定性快照、音频节流与迷雾/操控边界**
   - **开发态因果诊断**。当前事件预算诊断可通过 `symbols` 定位源位置。完整无头因果追踪随 M3 首个复杂技能编排验收，关闭时要求零分配与零哈希影响。客户端检查面板与热重载随 M4 推进。
   - **规范态确定性快照**：`engine-sim` 所有参与 `state_hash` 的状态保持平坦、无指针、可完整导出；M4/M5 交付二进制快照序列化（读档后逐帧 `state_hash` 与连续运行 100% 一致，支撑存档/读档、录像快进与断线重连）。
   - **音频节流、迷雾隔离与完整操控集**：声明式音频/EVA 规则带同音效并发上限与冷却节流；`TargetFilter` 预留 `RequireVisibleToCaster`，迷雾下建筑残影记忆只留在客户端表现层（不进 32 玩家仿真状态，且显式声明纯锁步不防本机内存全图挂）；区分底层 RTS 命令（攻移/停/警戒/强攻/强移/部署/变卖/维修/集结点/姿态）与客户端编组宏，并在 `.csf` 之外同步支持 UTF-8 INI 字符串表。

---

## §4 双层 INI 语法规格与 6 大黄金纯 INI 验证示例

### 4.1 两段式 INI 处理流（加载期完成）

```text
[Mod INI 文件群 (多层覆盖)]
   │
   ├── 入口 A：隐式经典键值 (Primary=120mm / Shield.Strength=300)
   ├── 入口 B：显式模板调用 (@Preset=StandardShield(300))
   └── 入口 C：纯底层原子链 (Entities / Abilities / ECA / Counters / Tags / Filters / UI)
   ▼
[engine-schema: MacroExpander] ──► 全部统一展开为纯底层原子表
   ▼
[engine-schema: StaticCompiler] ──► 校验引用、静态探测显式死循环、编译成 u16/u32 索引与字节码
   ▼
[engine-sim] ──► 运行期 100% 跑纯数字表与字节码（0 字符串、0 哈希查名）
```

> 六份仓库夹具均已通过静态编译、引用校验和各自范围的运行时回归；主武器、护盾和生产奖励预设另有与手写规则的等价校验（详情见[路线图](roadmap.md)与各专题契约文档）。

1. [条件武器槽与抛射体](../crates/engine-schema/tests/fixtures/rule_compiler/01_weapons.ini)：已验收条件选炮、发射、飞行与命中。[武器运行回归](../crates/engine-sim/tests/combat/golden_weapons.rs)
2. [矿车与精炼厂](../crates/engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini)：已验收固定路线、原子计数器转移及本 House 卸货；完整采矿自治已升级为通用采集循环。[生产与经济回归](production.md) · [战术自治](tactical-autonomy.md)
3. [黄金护盾原稿](../crates/engine-schema/tests/fixtures/rule_compiler/03_shield.ini)：原稿配合测试驱动已验收基础拦截、溢出与同帧受击先于周期恢复；其他护盾用例另验收护甲前改写、盾甲倍率、穿透与单次上限。[基础回归](../crates/engine-sim/tests/combat/damage.rs) · [护甲前回归](../crates/engine-sim/tests/combat/damage_values.rs) · [高级预设回归](../crates/engine-sim/tests/status_and_events/status_presets.rs)
4. [超时空技能](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini)：已验收有地图跨帧多段选点、捕获组、重定位与取消退款（黄金例聚焦通用多段技能，不承诺逐字复刻原版超时空全部特例）。[主动技能](abilities.md)
5. [工厂与数据链](../crates/engine-schema/tests/fixtures/rule_compiler/05_factory.ini)：已验收出厂、`Keep`/`Detach` 数据链与集结行为（MTNK 为该示例中的盟军灰熊）。[工厂数据链与集结](production.md#工厂数据链与集结)
6. [生产奖励与条件触发](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini)：已通过 M3 里程碑运行时验收——雷达在场累计每 10 个动员兵免费向有空位重工排产 1 辆犀牛，覆盖余量保留、雷达离场暂停与恢复补发、队列等待及阵营隔离。[生产与经济回归](production.md) · [规则编译器说明](rule-compiler.md)

以上六项黄金纯 INI 用例与 M3 生产里程碑均已闭环并通过回归验证。

---
## §5 12 条严谨工程约束宪章（CI 与评审红线）

> [!CAUTION]
> 工程执行以 [AGENTS.md](../AGENTS.md) 为规范契约；下表记录设计目标。当前 CI 尚未覆盖所有目标，实际阶段与验证范围以[路线图](roadmap.md)为准。编辑器和 Modder 的规则与资产接口不得因内部迁移而失去数据驱动能力。

| 编号 | 约束名称 | 刚性条款 | 自动化 / 评审门禁 |
| :--- | :--- | :--- | :--- |
| **C1** | **终端零编程铁律** | 所有玩法新机制必须在同一 PR 暴露 INI 配置与纯 INI 测试；禁止预设 Modder 写 Rust/TS/Wasm；**永久禁止原生 `dlopen`/`.dll` 插件，V1 亦不引入 Wasm 资产解密模块**（见 §2.5，防不了神谕攻击且破坏零编程与极简依赖） | PR 无纯 INI 用例直接拒合；CI 禁止引入动态库或资产 Wasm 插件加载器 |
| **C2** | **原子化准入红线** | 禁止硬编码业务耦合结构（如 `ShieldState`、`SuperWeaponManager`、`UnitCategory`）。任何机制入核前须经 **4 步元逻辑不可再分检视**：(1) 能否拆成“触发/状态 + 区域/目标筛选 + 效果链”（如拦截导弹可彻底拆解，禁止单立模块）；(2) 专属键是否为通用原语的参数别名（如 `Interceptor.Range` → `SearchArea.Radius`，应走 `Preset`/`PresetCompat`）；(3) 替换筛选或叶效果后能否复用至 **3 种以上**无关玩法；(4) 仅当确实触及底层能力缺口（如护盾拆解后暴露的“同步可改写伤害拦截”）时，才允许下沉为元逻辑并配套正交微调参数 | 架构评审与元逻辑检视清单（ADR 说明通用组合及 3+ 复用场景），不通过一票否决 |
| **C3** | **逻辑大一统、物理极稀疏** | 语义与 INI 层万物皆 `EntityHandle(slot, gen)`；内存层严禁大一统胖结构体或 `Option<Box<T>>`。公用热列放 SoA，可选组件放 `DenseSparseSet`，不装占 **0 字节** | `cargo test` 内存尺寸与组件零开销基准断言 |
| **C4** | **加载期全编译、运行期零字符串** | INI 解析、宏展开与校验在加载期一次完成。仿真源码遵守项目禁用项，运行期规则查找使用类型化数字 ID | 工作区门禁已检查 `String`、`BTreeMap`、`BTreeSet`、`HashMap`、`HashSet` 等仿真禁用项。[门禁脚本](../.github/scripts/check-workspace.ps1) |
| **C5** | **确定性与第一天回放** | `engine-sim` 禁用墙钟与非确定浮点；随机数由 `(frame, pass_seed, entity_handle)` 派生每实体独立流。从 M1 起内建指令录像 + 逐帧 `state_hash` | 每次 CI 跑跨平台/多核回放哈希比对，不一致直接红灯 |
| **C6** | **事件零轮询、顺序无关与熔断** | 事件按类型与实体模板分桶。同桶规则基于同一前态批量求值，先后依赖由显式事件阶段或串联事件表达。计时器按到期帧索引，派生事件按广度优先处理。深度上限为 16，并执行单链与全帧派生预算。超限记录诊断并熔断 | 保留循环熔断与事件重命名回归。诊断带规则 ID，可通过符号表定位 INI。M2 补齐来源展示 |
| **C7** | **并行读写分离与表现防火墙** | 计算阶段通过局部写集递交跨实体写入，冲突按确定顺序仲裁，阶段末权威提交。当前地面移动单线程顺序更新临时预留表，M5 接入独立意向收集与并行计算。应用入口装配仿真与协议，表现库只消费帧快照协议，`UiBindingPacket` 随 M4 接入 | 锁定 crate 依赖边界与表现数据所有权，禁止整世界 `Clone` |
| **C8** | **句柄隔离、`EntityStore` 与静态一致性** | 内部关系使用 `EntityHandle(slot, gen)`，外部命令使用不透明实体 ID。`Move`、`Patrol` 校验存活与所属 House，`Spawn`、`Despawn`、`AddCounter`、`SetAlliance` 由可信入口提交。由 `EntityStore` 维护等长与哈希不变量。数据链声明 `OnSourceLost = Keep \| Detach \| Transfer`；`Keep` / `Detach` / `Transfer` 及显式筛选均有本机运行回归。实体同名标签冲突报错，组件与字段保持单一真相，静态环检查报告各循环组的全部构环引用 | 数据链与静态校验、平行表等长不变量、玩家命令归属回归 |
| **C9** | **8-Crate 单向 DAG 与文件上限** | 物理拆分为 8 个单向小 Crate；单业务文件软上限 **1,000 行**（超过即拆） | CI 检查单文件行数与 `Cargo.lock`/workspace 拓扑 |
| **C10** | **双层 INI 封装铁律** | 原子原语与高层预设（隐式兼容 + `@Preset` 模板）同步交付；Mod 管理器仅提供轻量自动重命名/引用补正，绝不将“任意混装零冲突”设为引擎目标 | 预设包编译等价性测试（预设展开产物 == 手写原子表） |
| **C11** | **6 大黄金纯 INI 回归门禁** | CI 持续验证 6 个纯 INI 静态编译夹具；运行时端到端按 M2/M3 阶段逐项验收 | 主干必过测试，不得跳过或放宽断言 |
| **C12** | **遗产与客户端边界隔离** | 严格按 §2.3 四级白名单复用原 VERA（仅剥离只读资产/`.map` 解码，全仓引擎 Crate 统一采用 `GPL-3.0-only`），严禁依赖旧 `vera20k-core` 或搬入旧 `sim/`/`app/`；CnCNet 适配层按 §2.4 锁死在 `engine-client`/`engine-net`，`engine-sim` 禁止引用 `spawn.ini`/CnCNet；自由角点高度网格、立体多层桥梁与全量战役触发器划归 V2 | `Cargo.toml` 统一 `license = "GPL-3.0-only"` 且禁止引用旧 core crate；`engine-sim` 禁止出现 `spawn`/CnCNet 依赖 |

---

## §6 分阶段执行路线图（M0 → M6 / V2）

> [!NOTE]
> 各阶段的实际完成勾选项与最新验证基线以 [开发路线图与验收状态](roadmap.md) 为单一真相源。

```mermaid
flowchart LR
    M0["M0 规格冻结与资产剥离 ✅"] --> M1["M1 统一实体与防火墙 ✅"]
    M1 --> M2["M2 ECA 总线与战斗 ✅"]
    M2 --> M3["M3 技能工厂与数据链 ✅"]
    M3 --> M4a["M4a 最小可玩垂直切片 ✅"]
    M4a --> M4b["M4b 经典遭遇战与表现 ✅"]
    M4b --> LV2["Locomotor V2 向量运动器 ✅"]
    LV2 --> M4c["M4c 泛技能化大一统与局内打磨"]
    M4c --> M5["M5 迷雾桥梁、实证并行与 CnCNet L2"]
    M5 --> M6["M6 迁移工具、.vrules/.vpak 与构筑器生态"]
    M6 --> V2["V2 角点高度网格与立体多层桥"]
```

- **M0–M4b 与 Locomotor V2（已完成）**：规则编译器、8-Crate 边界、ECA 总线、伤害管线、双模队列与数据链、wgpu 硬件深度渲染、F3/F5 创作者调试、15 TPS + 亚帧插值、`cpal` 音频、双 AI 无头与零售 Anytown 闭环，以及 `LandType` / 8 向寻路 / 3D 定点数向量核心 / 冲量抛射 / 空军 / 撞墙 / 碾压均已合入主干并持续回归（已验收历史基线 **Rules V25 / State Hash V34 / Replay V32**）；M4c-1 本机验收格式 **Rules V26 / State Hash V35 / Replay V33**；双平台规模回放已通过。
- **M4c（当前阶段）：泛技能化大一统与局内体验打磨**：M4c-1 已通过主动与队列共用效果步进、武器条件及可选费用、`DataLink` 的 `Transfer` 与显式目标优先级权重的本机回归。#61、[纯 INI 通用 HUD 画布](ui-layout.md) #62 及[零升版修补 #63](https://github.com/YuriPlanet/vera-atomic/pull/63) 已合并，其基线为 Rules V26 / State Hash V35 / Replay V33。#64 将操作的付款与时钟归入单一账本，并以实体位姿作为飞行与弹道的唯一持久坐标；代码格式为 Rules V26 / State Hash V36 / Replay V34，四项本地门禁和双平台规模回放已通过。[#64 验收](https://github.com/YuriPlanet/vera-atomic/pull/64) 用户指出手感与参考有差距；窗口手感待实测，后续[无头混战剖析](roadmap.md#技能生命周期混战测量)已记录（严格局内，绝不建设局外大厅/主菜单）。
- **M5（规模、迷雾、桥梁与联机）**：32 玩家战争迷雾（残影留表现层）、`SurfaceId(u16)` 桥梁与 `Clearance` 净空图、实证只读阶段并行化、规范态确定性快照、CnCNet L2 锁步联机与 `< 15ms / < 4ms` 性能验收。
- **M6（生态迁移与模组分发）**：RA2/YR/Ares/Phobos INI 迁移脚本与差异清单、去符号 `.vrules` 与署名 `.vpak`/`.fingerprints`、Schema 稳定后的 LSP 与可视化模板工程词典导出、轻量 Mod 混装管理器（自动重命名/引用补正，不承诺无冲突）。
- **V2（地图底座演进）**：自由角点高度网格（铲除预制斜坡）、立体多层桥梁寻路、原版战役触发器迁移与可选隔离极客扩展口（保持纯 INI 生态底线）。
