# 原子化 INI 驱动 RTS 引擎：架构规格书、工程约束与执行路线图

> **定位**：一份可直接用于立项评审、模块划分与 AI/团队协同开发的创始级技术规格书与执行蓝图。
>
> **核心理念**：终端 Mod 开发者只写 INI 标签、零编程语言门槛；内核彻底原子化与数据驱动；通过多层封装让经典《红警2 / 尤里的复仇》成为新内核上的一套标准预设子集。

---

## §1 项目定位与已锁定基线决策

本引擎**不追求**在内部数据结构与汇编执行步骤上逐字节复刻 `gamemd.exe`，也**不继承**现有 `vera20k` / `MG_vera20k` 中 `sim/` 与 `app/` 的历史重耦合结构。只剥离复用只读二进制资产解码层，从零构建干净、高性能、面向多核并行与 32 玩家槽的新内核。

| 决策维度 | 当前基线结论 | 说明与边界 |
| :--- | :--- | :--- |
| **V1 玩法兼容范围** | **先实现纯原版 RA2/YR 机制** | 纯原版遭遇战/核心机制作为第一套官方预设子集；Ares / Phobos 扩展语法及老战役 `TEvent`/`TAction` 地图触发器留待后续阶段迁移 |
| **父子数据链失联策略** | 支持 `Keep` / `Detach` / `Transfer`（**推荐默认 `Keep`，待最终拍板**） | 工厂与产出单位通过代数句柄建立数据链：工厂被毁或易主时，默认保留已出厂加成（`Keep`），特殊单位（如遥控坦克）显式配 `OnSourceLost=Detach` |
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
7. **`engine-render-proto`**：跨线程只读快照协议（`RenderFramePacket` + `UiBindingPacket`），作为 `engine-sim` 与 `engine-client` 之间唯一合法通道。
8. **`engine-client`**：窗口、输入、指令编码、`wgpu` 批渲染、声明式 UI 画布、音频混音限流，以及外围 CnCNet 入口适配（`-SPAWN` / `spawn.ini` / `spawnmap.ini` / `RA2MD.INI` → 原生 `MatchConfig`），同时完整保留独立命令行与无头启动。

### 2.3 原 VERA20k 系统复用分层表与许可证边界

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
   - **包头署名与完整性**：`.vpak` 包头可携带 `ModID`、作者署名、版本号、许可声明、各文件 `SHA-256` 及可选作者数字签名（如 Ed25519），供启动器与游戏内溯源展示并防二次篡改夹带。
   - **离线 `.fingerprints` 内容指纹库**：官方打包工具在生成 `.vpak` 时，同步为原作者导出纯内容指纹清单（剥离文件名与文件头，仅对 SHP/VXL 像素/体素或音频采样做内容哈希）。即使素材被拆包改名塞入其他包，原作者仍可通过比对工具自动识别重合文件与帧级证据。
   - **禁止破坏 256 色索引格式**：严禁在原版 256 色索引调色板资产（SHP / VXL）内部硬塞像素隐写水印（会直接导致跳色、花屏并破坏阴影/阵营 Remap 色，且另存即被清洗）；未来真彩素材（PNG / WebP 等）的隐写水印亦只作为离线打包器可选功能，引擎运行时保持零水印解码负担。
4. **明确不做的反拆包红线（禁止 `.dll` 与 Wasm 解密插件）**
   - 永久禁止加载原生 `.dll` 自定义资源读取器（破坏跨平台、触发安全拦截并违反 C1）。
   - **V1 亦不引入 `.wasm` 资产解密模块**：在本地开源引擎中，公开接口（`read_file(name) -> bytes`）无法防御“神谕攻击”（直接调用 `.wasm` 吐出明文，无需逆向算法），同时还会引入 Wasm 运行时依赖、拖拽加载性能、制造 Wasm-in-Wasm 嵌套负担并违背 C1 零编程原则。

---

## §3 10 个核心原子原语与底层数据模型

老系统必须是新系统的**严格真子集**；所有上层玩法均由以下 **10 个正交原子原语** 组装而成：

| # | 原子原语 | 核心数据结构与内存形态 | 作用域 / 能力边界 | 传统红警机制映射示例 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | **Unified Entity** | `EntityHandle { slot: u32, gen: u32 }` | 语义层统一涵盖建筑、步兵、载具、战机、抛射体、资源、地形物、建筑蓝图 | 彻底取消单位大类硬切分与独立炮弹系统 |
| 2 | **Sparse Components** | 热公用 SoA（坐标/速度/朝向/阵营/空间格）+ 各组件独立 `DenseSparseSet<T>` | 按需挂载，未挂载的 5 万发炮弹或 26 万空瓦片占 **0 字节**额外组件内存；内置 **`Container / Attachment`**（容器与挂点）与 **`ModifierStack`**（属性修饰器栈） | 生命、护甲、无限武器槽、载员/驻军/IFV 换炮塔/航母子机/停机位/奴隶/寄生/建筑插件/替身、`Status` 倍率、隐反隐、可走表面 |
| 3 | **Scoped Tags** | 基于密集 `TagId(u16)` 的压缩位集 / 稀疏集 | **5 级作用域**：Entity / House / Ally / Side / Global；可由效果器增删、启用/禁用；所有单位默认拥有自身注册名标签 | `InfantryTypes`、`VehicleTypes`、`AircraftTypes` 仅作默认注册标签，不绑定行为 |
| 4 | **Scoped Counters** | 定点数/整数结构 `{ val, min, max, initial, mods }` | **4 级作用域**：Entity / House / Ally / Global；变化可派发事件、可实时绑定 UI、可被它数据按公式修正 | 生命延伸资源（护盾）、弹药、MP、第二经济、雷达计 10、经验值 |
| 5 | **Validators (判定条件)** | 静态编译的树/扁平谓词字节码（`AND/OR/NOT`） | 比较标签、距离、生命值、所属方、计数器数值、状态（如原 Mission）、地形表面 | 技能前置、武器选用条件、科技树按钮显隐、事件触发过滤 |
| 6 | **Target Filters (目标筛选器)** | 基于 Chunk 空间网格的区域查询 + Validator 过滤 | 半径/扇形/全图、敌我关系、Tag 白/黑名单、抑制者/指引者节点、目标表面可达性 | 超武选区与屏蔽、武器索敌（含 **A 射 B 导**）、移动合法目的地（吞并 `MovementZone`） |
| 7 | **ECA (事件-条件-效果器)** | 精准分桶订阅 `EventBus` + 深度限流 BFS `EffectQueue` + **8 步显式伤害管线** + **一等计时器** | 监听移动/开火/部署/转向/停止/进出容器(`OnEnterContainer`/`OnExitContainer`)/8 步伤害(`OnPreTakeDamage`/`OnPreFatalDamage`/`OnPostTakeDamage`)/死亡/进出区域/计时/计数变更；同帧层数增删确定性合并；内置 `ForceMission`/`ClearTarget`/`TransferOwner`/`RestoreOwner`/`SetLocomotorOverride`/`SetControlFlags`/`TransformEntity`/`PreventDeath` | 护盾减伤、护甲遗传 `Verses` 计算、复仇/反馈、心控转移与还原、混乱毒气、强改移动器、单位变形、辐射瓦片 AE、10 动员兵触发造犀牛 |
| 8 | **Unified Abilities (技能)** | 状态机：`Idle / Charging / Casting / Channeling / Cooldown` | 主动/自动/被动/持续；充能/冷却/次数；预付/充能期扣/货到付款；释放中断与取消；**多段技能关联**（超时空/玻璃刀）；与 UI 解耦；覆盖真实 4 类弹道（即时 / 带距离缩放 `BallisticScatter` 抛物线 / 追踪 `ROT` 与 V3 巡航抬升 / 垂直炸弹）、`Airburst`/`Splits`、`IsGattling`、`BurstDelay`、负伤害医疗与清寄生、`CellSpread`/`PercentAtMax` | 原版超级武器（建筑绑定技能）、全部武器系统、工厂生产技能 + 队列管理器 + 父子数据链 |
| 9 | **Locomotors & Command Chains** | 可序列化运动参数组件 + `VecDeque<CommandNode>`（支持队列与循环） | 统一驱动步兵、履带、轮式、飞行器、抛射体；支持建造/出售/移动/排队/技能/攻击链，**直接承接遭遇战 `AIScript` 指令链** | 统一全部运动器；路径点排队巡逻；建筑蓝图 = 半透明无碰撞普通实体；AI 小队行动 |
| 10 | **Data-Driven UI & Visual Layers** | 声明式画布节点 + 自动排布器 + 排序规则 + `UiBinding` 订阅 + **声明式视觉层（Visual Layers）** | 位置与功能解耦；面板切换；超武排序；**效果器动态授予/回收限时按钮**；计数器绑定；状态条件驱动多态动画（取代 `artmd` 组合膨胀）、步兵 `Sequence`/`InfDeath`、`FireFLH`/炮管后坐、粒子、`Smudge`/`VoxelAnim`/`Paintball`/光源 | 侧边栏、建造页签、第二经济数字条、动态技能按钮、科技树、建筑/单位全表现层 |

### 3.1 真实 RA2/YR 机制现实校准补充（基于传统词典与 Kratos 实践）

对照实际 RA2/YR `rulesmd` / `artmd` 词典、武器/超武/AI 机制及 Kratos 触发-效果器对照经验，在 10 个核心原语之上焊死以下 6 项现实契约，防止内核脱离真实玩法：

1. **显式 8 步伤害管线与统一 `Verses` 继承查表**
   - 严格定序：`基础伤害 → 火力倍率 → 护甲 Verses（支持自定义护甲继承回溯）→ OnPreTakeDamage 拦截（护盾/减伤）→ OnPreFatalDamage（PreventDeath 阻止死亡）→ 扣血 → OnPostTakeDamage（解除隐形/反击/复仇触发）→ OnDeath`。
   - `TargetFilter` 索敌准入与伤害结算共用同一套 `Armor`/`Verses` 继承查表函数，彻底根除旧平台“自动武器按继承护甲开火判断出错”的历史缺陷；负数医疗伤害、是否解除隐形、是否清除寄生与 `CellSpread`/`PercentAtMax` 均由原子参数显式控制。
2. **统一 `Container / Attachment`（容器与坐标挂点）组件**
   - 用一套通用容器/挂点组件 + `OnEnterContainer` / `OnExitContainer` + `DataLink` 收编原版与扩展中的 7 类实体关系：运兵载具（`Passengers`）、建筑驻军（`CanBeOccupied` / `CanOccupyFire`）、多功能载具按乘客切换槽位（`IFVMode`）、航母/V3/无畏子机与机场停机位（`Spawns` / `Helipad`）、奴隶矿场（`Enslaves`）、恐怖机器人寄生、建筑升级插件（`PowerUp1..3`）与跟随替身（`Stand`）。
3. **动态修饰器栈、一等计时器、同帧确定性与 6 项核心控制原语**
   - **`ModifierStack`**：所有火力/受伤/移速/攻速/射程倍率、隐形/反隐、特定弹头/心控/辐射免疫、禁止开火/禁止选中均走可叠加可撤销的修饰器表，不直接覆写基础数值。
   - **一等计时器与同帧栈合并**：计时器作为原生原语支持 `Reset` / `Cancel` / `AddDuration` / `TriggeredTimes`，不要求挂空标记假效果；同帧内多次增删栈层数由 BFS 提交期确定性合并。
   - **`TransformEntity(Inherit=...)` 与 6 个必备控制原语**：原生提供变形替换效果器（可选继承血量比例、经验、计数器、标签、归属、挂载态），并将社区高频痛点控制操作直接纳入标准 `EffectOp`：`ForceMission`、`ClearTarget`、`TransferOwner` / `RecordOwner` / `RestoreOwner`、`SetLocomotorOverride`（磁电磁力波强改移动方式）、`SetControlFlags`（混乱毒气友军寻敌与忽略玩家指令）、`PreventDeath`。
4. **遭遇战 AI 归位原子骨架**
   - 原版遭遇战 AI 不另起孤立大系统：`AIBasePlanningSide` 归入基地布局策略，AI 造兵统计与 `AITrigger` 归入 House 级条件/计数器与事件评估，`TaskForce`/`TeamType` 组队执行原语 9 的指令链（承接 `AIScript`）。
5. **声明式视觉层（Visual Layers）与真实地图杂项归宿**
   - 加载期将 `artmd` 中数以百计的组合动画键（`Active`/`Special`/`Production`/`LowPower` × `Damaged`/`Garrisoned`/`Powered`）、步兵 `Sequence`/`InfDeath`、`FireFLH`、炮管后坐、粒子系统、弹坑 `Smudge`、体素碎片 `VoxelAnim`、染色 `Paintball` 与点光源统一展开为 **“状态条件 → 视觉层条目”** 送入 `RenderFramePacket`。
   - 可燃树木（`Terrain`）、矿柱与工具箱（`Crate`/`Powerups`）归入统一实体；矿石生长扩散（`Tiberium`）、可破坏围墙（`Wall`）归入稀疏瓦片数据层；高地伤害/射程修正（`[ElevationModel]`）归入通用校验与管线常量表。
6. **传统 INI 迁移前端兼容陷阱**
   - 真实 RA2/YR INI 广泛存在**无前导零小数**（如 `AccelerationFactor=.1`）、**大小写不敏感键名**与**无类型前缀节名**（`[SectionName]`）。原生原子格式保持严格语法，面向原版 INI 的兼容/迁移前端（M4/M6）必须显式覆盖这些历史语法测试。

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

> 下列六份仓库夹具是当前可编译语法的权威示例；现有测试只验证静态编译、链接及指定预设的结构和字节等价。运行时行为属于后续阶段验收，不能由静态编译推断。

1. [条件武器槽与抛射体](../crates/engine-schema/tests/fixtures/rule_compiler/01_weapons.ini)：运行时战斗和原版弹道语义待 M2 验证。
2. [矿车与精炼厂](../crates/engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini)：采集与经济待 M3 验证。
3. [护盾](../crates/engine-schema/tests/fixtures/rule_compiler/03_shield.ini)：受击安排或重置一次恢复信号，未满时再安排；伤害拦截、时间单位和恢复顺序待 M2 验证。显式预设与兼容字段的等价测试见[规则编译测试](../crates/engine-schema/tests/rule_compiler.rs)。
4. [超时空技能](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini)：多段选点及原版超武机制待 M3 验证。
5. [工厂与数据链](../crates/engine-schema/tests/fixtures/rule_compiler/05_factory.ini)：生产与数据链待 M3 验证；MTNK 是该独立示例中的盟军灰熊。
6. [生产奖励的静态片段](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini)：苏军动员兵 E2、犀牛 HTNK、雷达 NARADR 和重工 NAWEAP。出厂事件在雷达存在时对 House 计数；独立的门槛、工厂存在条件与奖励技能尚未接成结算。预设 `ProductionMilestoneReward` 与该片段字节等价，并非可运行的完整奖励规则。

M3 必须实现并以纯 INI 验证：单次原子扣除一个门槛并选定一座有容量的工厂入队；同帧多次出厂不丢失进度，保留余量、雷达离场后的进度和工厂不可用时的待发奖励。多雷达或多工厂不能重复计数或重复奖励；条件恢复后处理待发奖励，并验证回放。

---
## §5 12 条严谨工程约束宪章（CI 与评审红线）

> [!CAUTION]
> 工程执行以 [AGENTS.md](../AGENTS.md) 为规范契约；下表记录设计目标。当前 CI 尚未覆盖所有目标，实际阶段与验证范围以[路线图](roadmap.md)为准。编辑器和 Modder 的规则与资产接口不得因内部迁移而失去数据驱动能力。

| 编号 | 约束名称 | 刚性条款 | 自动化 / 评审门禁 |
| :--- | :--- | :--- | :--- |
| **C1** | **终端零编程铁律** | 所有玩法新机制必须在同一 PR 暴露 INI 配置与纯 INI 测试；禁止预设 Modder 写 Rust/TS/Wasm；**永久禁止原生 `dlopen`/`.dll` 插件，V1 亦不引入 Wasm 资产解密模块**（见 §2.5，防不了神谕攻击且破坏零编程与极简依赖） | PR 无纯 INI 用例直接拒合；CI 禁止引入动态库或资产 Wasm 插件加载器 |
| **C2** | **原子化准入红线** | 禁止硬编码业务耦合结构（如 `ShieldState`、`SuperWeaponManager`、`UnitCategory`）。新增底层原语必须附 1 页 ADR 证明至少服务 **3 种以上**不同玩法 | 架构评审一票否决 |
| **C3** | **逻辑大一统、物理极稀疏** | 语义与 INI 层万物皆 `EntityHandle(slot, gen)`；内存层严禁大一统胖结构体或 `Option<Box<T>>`。公用热列放 SoA，可选组件放 `DenseSparseSet`，不装占 **0 字节** | `cargo test` 内存尺寸与组件零开销基准断言 |
| **C4** | **加载期全编译、运行期零字符串** | INI 解析、宏展开与校验在加载期一次完成；`engine-sim` 热循环内严禁堆分配 `String`、按字符串查表、或在高频路径使用 `BTreeMap` / 默认 SipHash `HashMap` | 当前门禁禁止 `String`、`BTreeMap` 等；现存 `BTreeSet` 索引迁移后再加入门禁，见 M2 前置任务 |
| **C5** | **确定性与第一天回放** | `engine-sim` 禁用墙钟与非确定浮点；随机数由 `(frame, pass_seed, entity_handle)` 派生每实体独立流。从 M1 起内建指令录像 + 逐帧 `state_hash` | 每次 CI 跑跨平台/多核回放哈希比对，不一致直接红灯 |
| **C6** | **事件零轮询、顺序无关与熔断** | 事件按事件类型与实体模板双重分桶订阅（无订阅者 0 遍历）；**同桶规则基于同一前态快照批量求值条件，严禁依赖节名字母序**（顺序仅可由显式 `Priority`/阶段或串联声明）；配置按到期帧索引的计时器调度器；严禁栈递归，派生事件入帧内 BFS 队列，同时焊死 `MAX_EVENT_DEPTH = 16`、单链上限与**全帧派生事件总预算**，超限熔断并打印成环 INI 路径 | M2 起永久保留“恶意死循环熔断”与**“重命名事件节不改结果”**回归测试 |
| **C7** | **并行读写分离与表现防火墙** | **从 M2 起**所有仿真子系统（即便仍在单线程阶段）统一采用“只读视图计算 → 写本地写集/效果缓冲 → 阶段末权威提交”接口，禁止跨实体 `&mut` 互写；`sim` 与 `client` 只通过瘦身 `RenderFramePacket` + `UiBindingPacket` 通信 | Crate 依赖锁死；禁止整世界 `Clone` |
| **C8** | **句柄隔离、`EntityStore` 与静态一致性** | 内部跨实体关系存 `EntityHandle(slot, gen)`，外部 `Command`/网络协议使用不透明实体 ID 并校验阵营归属（禁止耦合内部槽位）；平行实体容器收拢为 `EntityStore` 统一维护等长与哈希不变量；数据链必须声明 `OnSourceLost = Keep \| Detach \| Transfer`；`[Entity:X]` 与显式 `[Tag:X]` 冲突直接编译报错，`EntityDef` 组件/字段保持单一真相，静态环检查报告各循环组及其全部构环引用 | 数据链/冲突/单源静态校验；跨实体平行表等长不变量与权限检查测试 |
| **C9** | **8-Crate 单向 DAG 与文件上限** | 物理拆分为 8 个单向小 Crate；单业务文件软上限 **1,000 行**（超过即拆） | CI 检查单文件行数与 `Cargo.lock`/workspace 拓扑 |
| **C10** | **双层 INI 封装铁律** | 原子原语与高层预设（隐式兼容 + `@Preset` 模板）同步交付；Mod 管理器仅提供轻量自动重命名/引用补正，绝不将“任意混装零冲突”设为引擎目标 | 预设包编译等价性测试（预设展开产物 == 手写原子表） |
| **C11** | **6 大黄金纯 INI 回归门禁** | CI 持续验证 6 个纯 INI 静态编译夹具；运行时端到端按 M2/M3 阶段逐项验收 | 主干必过测试，不得跳过或放宽断言 |
| **C12** | **遗产与客户端边界隔离** | 严格按 §2.3 四级白名单复用原 VERA（仅剥离只读资产/`.map` 解码，全仓引擎 Crate 统一采用 `GPL-3.0-only`），严禁依赖旧 `vera20k-core` 或搬入旧 `sim/`/`app/`；CnCNet 适配层按 §2.4 锁死在 `engine-client`/`engine-net`，`engine-sim` 禁止引用 `spawn.ini`/CnCNet；自由角点高度网格、立体多层桥梁与全量战役触发器划归 V2 | `Cargo.toml` 统一 `license = "GPL-3.0-only"` 且禁止引用旧 core crate；`engine-sim` 禁止出现 `spawn`/CnCNet 依赖 |

---

## §6 分阶段执行路线图（M0 → M6）

```mermaid
flowchart LR
    M0["M0 规格冻结与资产剥离 · 1-2 周"] --> M1["M1 统一实体与防火墙 · 2-3 周"]
    M1 --> M2["M2 ECA 总线与战斗 · 3-4 周"]
    M2 --> M3["M3 技能工厂与数据链 · 3-4 周"]
    M3 --> M4["M4 数据UI与原版预设 · 2-3 周"]
    M4 --> M5["M5 多核 32 玩家压测 · 3-4 周"]
    M5 --> M6["M6 迁移工具与 V2 地形 · 持续演进"]
```

### 阶段 M0：规格冻结、8-Crate 建仓与资产剥离（1–2 周）
* **目标**：锁定 10 原语精确字段与 INI 编译格式，搭好极速编译骨架。
* **关键任务**：
  1. 建立 8-Crate Workspace 与 CI 门禁（统一声明 `license = "GPL-3.0-only"`、文件行数上限、禁 `String`/`BTreeMap` 扫描、Crate DAG 校验）；
  2. 按 §2.3 从原仓库剥离 `engine-assets`，定义零外部重依赖 `ArchiveSource` trait（目录 / `.mix` / `.vpak`），跑通 MIX / SHP / VXL / HVA / TMP / PAL / CSF 只读解码；
  3. 落地 `engine-schema`：INI 层叠解析、隐式键值与 `@Preset` 宏展开器、密集数字 ID 编译器、静态断链/成环报错，并锁死纯数字执行程序与 `symbols` 分离（为发布态 `.vrules` 奠基）。
* **硬退出门禁**：§4 中 6 个黄金 INI 场景全部通过 `engine-schema` 编译并生成零字符串二进制表，非法引用与环路精准报出文件名和节名。

### 阶段 M1：最小活内核、统一实体、渲染防火墙与回放地基（2–3 周）
* **目标**：画面点亮、单位动起来、防火墙与回放确定性第一时间就位。
* **关键任务**：
  1. `EntityHandle(slot, gen)`、热 SoA、`DenseSparseSet<T>`、5 级 `Tags`、4 级 `Counters`；
  2. 瘦身静态地形（8–16 B/格，复用原 VERA 只读 `.map` 二进制压缩块解码导入原版地形高度与阻挡，参考 `render/` 等距与着色算法）+ 分块空间网格；
  3. 指令链队列（支持排队、循环）+ 第 1 个地面移动器；
  4. `RenderFramePacket` 协议 + 极简 `wgpu` 批渲染客户端 + **输入录像与逐帧 `state_hash`**。
* **硬退出门禁**：加载真实红警地图，框选 1,000 个统一实体编队排队巡逻，录像回放 1,000 帧哈希 100% 一致，增量单 Crate 测试 `< 5s`。

### 阶段 M2：ECA 事件总线、判定字节码、目标筛选器与原子战斗（3–4 周）
* **目标**：跑通整套引擎的中枢神经网络——顺序无关且零轮询的事件总线、筛选器与 8 步伤害管线，并夯实平行架构接口。
* **前置架构整改与关键任务**：
  0. **M2 前置底座加固**：`[Entity:X]` 与显式 `[Tag:X]` 冲突报错、`EntityDef` 单一真相、`check_cycles` 报告各循环组及其全部构环引用；收拢 `EntityStore` 并解耦 `Command`/回放外部不透明实体 ID 与归属校验；全仿真子系统确立“只读视图 → 局部缓冲 → 权威提交”接口边界；
  1. 静态判定字节码 `Validator` + 空间分块 `TargetFilter`（支持抑制者/指引者/表面检查、共享 `Armor`/`Verses` 继承查表，吞并 `MovementZone`）；
  2. 按模板与事件双重分桶的 `EventBus` + 同桶前态快照求值（支持显式 `Priority`/阶段）+ 深度/单链/全帧总预算限流 BFS 效果队列（含同帧叠层确定性合并）+ **按到期帧索引的一等计时器调度器**（`Reset`/`Cancel`/`AddDuration`/`TriggeredTimes`）；
  3. 无限武器槽（按条件选炮 + A 射 B 导）+ 抛射体实体化（覆盖 4 类真实弹道、`BallisticScatter` 距离缩放、`IsGattling`、`Airburst`/`Splits`、`BurstDelay`、负伤害医疗、`CellSpread`/`PercentAtMax`）+ **8 步显式伤害管线**（含 `ModifierStack`、`OnPreTakeDamage`、`OnPreFatalDamage`/`PreventDeath`）+ **稀疏瓦片 AE 表**（辐射挂瓦片）；
  4. **CnCNet L1 本地/遭遇战/战役接入**：在 `engine-client` 解析 `-SPAWN`、`spawn.ini`、`spawnmap.ini` 覆盖层与 `RA2MD.INI` 基础配置并映射为 `MatchConfig`（完整保留独立 CLI/无头启动）。
* **硬退出门禁**：0 行硬编码跑通 §4 **示例 1（条件双武器+炮弹实体）**、**示例 3（纯 INI 护盾）**、瓦片辐射 AE、恶意循环/全帧超预算熔断测试、**事件重命名结果不变性回归测试**，以及可通过现有 CnCNet 客户端直接拉起本地遭遇战（同时不破坏无头 CLI 启动）。

### 阶段 M3：统一技能、容器挂点、工厂生产、蓝图实体与父子数据链（3–4 周）
* **目标**：彻底消灭独立的超武、载员与工厂排队代码，全归入统一技能、容器挂点、队列管理器与数据链。
* **关键任务**：
  1. 统一 `Ability` 状态机（4 种触发、充能/冷却/次数、3 种扣费、释放中断、多段关联、与 UI 解耦）；
  2. **`Container / Attachment` 容器与挂点组件**（统一载员/驻军/IFV 换炮塔/子机/停机位/奴隶/寄生/插件/替身 + `OnEnterContainer`/`OnExitContainer`）+ **`TransformEntity(Inherit=...)` 变形替换** + **核心控制效果器**（`ForceMission`、`ClearTarget`、`TransferOwner`/`RecordOwner`/`RestoreOwner`、`SetLocomotorOverride`、`SetControlFlags`）；
  3. 建筑蓝图 = 半透明无碰撞普通实体；工厂 = 生产技能 + 队列管理器（单/多线程可配）+ 工厂↔子单位代数句柄数据链（`Keep/Detach/Transfer`）+ 出厂踢出移动与动画；
  4. 预置效果打包（支持按位置参数调用）。
* **硬退出门禁**：0 行硬编码跑通 §4 **示例 2（矿车计数器经济）**、**示例 4（超时空二段释放）**、**示例 5（工厂升级数据链）**，以及**示例 6（雷达在场造 10 动员兵送 1 犀牛）**。

### 阶段 M4：数据驱动 UI/视觉层、遭遇战 AI 与纯原版 RA2/YR 高层预设包（2–3 周）
* **目标**：打通 UI 与声明式视觉表现层，落地遭遇战 AI，并交付第一套可玩纯原版红警遭遇战预设。
* **关键任务**：
  1. `UiBindingPacket` + 声明式 UI 画布（位置与功能分离、自动排布、面板切换、超武排序、效果器动态授予/回收限时按钮与完整科技树）；
  2. **声明式视觉层（Visual Layers）**：加载期展开 `artmd` 组合状态动画、步兵 `Sequence`/`InfDeath`、`FireFLH`、炮管后坐、粒子系统、`Smudge`、`VoxelAnim`、`Paintball` 与点光源；
  3. **遭遇战 AI 归位原子骨架**：`AIBasePlanningSide` + `TaskForce`/`TeamType` + `AIScript`（走 `CommandQueue`）+ `AITrigger`（走 House 条件/计数器）；以及地图杂项（`Tiberium` 生长扩散、`Wall`、`Crate`/`Powerups`、可燃 `Terrain`、`[ElevationModel]`）；
  4. 完成覆盖经典 RA2/YR 遭遇战核心单位/建筑/武器/超武/科技树的官方高层预设宏包（同时支持传统键值与 `@Preset`）。
* **硬退出门禁**：纯 INI 驱动完整打通一局带 AI 对手的经典原版遭遇战（开基地 → 电力与科技树显隐 → 建兵营/重工/矿场 → 采矿与双经济 → 放超武技能 → 拆光对手获胜）。

### 阶段 M5：多核并行管线、32 玩家迷雾、锁步联机与 2 万单位压测（3–4 周）
* **目标**：彻底兑现新架构的多核扩展性与 32 玩家槽上限。
* **关键任务**：
  1. 启用分阶段多线程并行管线（并行移动与流场/分层寻路、并行筛选索敌、并行技能与弹道生成线程本地 `EffectQueue`、确定性权威提交）；
  2. **32 位玩家战争迷雾位图** + **桥梁实体表面 ID**（取代 `OnBridge`）；
  3. 接入 `engine-net` 锁步联机与规则编译产物摘要校验，并落地 **CnCNet L2 联机通道适配**（解析 `[OtherN]` / `[Tunnel]`，通过 CnCNet UDP / Tunnel 转发同引擎锁步包并校验 `rules_fingerprint`）；
  4. 20,000 同时存活实体 × 32 玩家槽混合护盾/辐射/技能/ECA 大规模压测与热点调优。
* **硬退出门禁**：1 线程 vs 8 线程 vs 跨平台 1,200 帧大规模混战 `state_hash` 100% 一致；同引擎双端可借道 CnCNet Tunnel 完成联机校验；32 玩家槽、2 万活实体混合场景仿真帧均值 `< 15 ms`，客户端渲染 `< 4 ms`。

### 阶段 M6：生态迁移脚本、可视化模板与 V2 长期演进（持续）
* **目标**：把引擎底座转化为活跃的 Mod 创作生态，并逐步释放 V2 特性。
* **关键任务**：
  1. **原版 / Ares / Phobos INI 迁移转换脚本**：自动将传统 INI（含无前导零小数如 `.1`、大小写不敏感键名、无类型前缀节名 `[Section]`）转为本引擎高层预设 INI，并输出“未覆盖差异清单”；
  2. **Mod 分发与防抄工具链**：提供去符号 `.vrules` 导出工具、带包头署名与可选数字签名的 `.vpak` 打包器、离线纯内容 `.fingerprints` 指纹比对工具，以及多 Mod 混装管理器与轻量自动重命名/引用补正（坚持不把无冲突设为目标）；
  3. **可视化打包模板工程**：针对超复杂组合系统暴露可替换槽位并一键导出 INI；
  4. **V2 演进**：自由角点高度网格（铲除预制斜坡）、立体多层桥梁表面寻路、可选的外部极客沙盒扩展口（绝不打破 C1 零代码生态原则）。
