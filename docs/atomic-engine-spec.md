# 原子化 INI 驱动 RTS 引擎：架构规格书、工程约束与执行路线图

> **定位**：一份可直接用于立项评审、模块划分与 AI/团队协同开发的创始级技术规格书与执行蓝图。
>
> **项目初心**：**服务于喜欢红色警戒的 Mod 创作者**——保留红警干脆的格网微操手感、直接复用现有 `MIX / SHP / VXL / HVA / TMP / PAL / .map` 素材生态与 CnCNet 启动链、坚持终端 INI 零编程门槛；同时以纯数据驱动的原子化组合取代“改 C++/汇编补丁”，提供 32 玩家、2 万实体、开发态因果调试与去符号发布能力，而不追逐 1:1 复刻 `gamemd.exe` 或非通用历史冷门特例。

---

## §1 项目定位与已锁定基线决策

本引擎定位于**服务喜欢红色警戒的 Mod 创作者的下一代纯 INI 创作引擎**（原版红警手感、素材与经典遭遇战是默认起点与试金石，而非逐字还债的复刻清单）。引擎**不追求**在内部数据结构与汇编执行步骤上逐字节复刻 `gamemd.exe`，也**不继承**现有 `vera20k` / `MG_vera20k` 中 `sim/` 与 `app/` 的历史重耦合结构；仅剥离复用只读二进制资产解码层，从零构建干净、高性能、面向 32 玩家槽的新内核。

| 决策维度 | 当前基线结论 | 说明与边界 |
| :--- | :--- | :--- |
| **V1 玩法兼容范围** | **通用原语底座 + V1 经典遭遇战预设包** | 底层原子原语直接覆盖 YR 与高频扩展通用能力（护盾、拦截、护甲继承、替身等）；V1 官方预设包聚焦可玩经典遭遇战；Ares / Phobos 老补丁 INI 批量迁移与战役 `TEvent`/`TAction` 触发器留待 M6 / V2 |
| **父子数据链失联策略** | 支持 `Keep` / `Detach` / `Transfer`（**编译期显式必填**） | 工厂与产出单位通过代数句柄建立数据链：`DataLink.OnSourceLost` 必须在规则中显式指定（`Keep` / `Detach` / `Transfer`），无隐式默认；例如遥控坦克显式配 `OnSourceLost=Detach` |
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
7. **`engine-render-proto`** 提供表现库读取的快照协议。`RenderFramePacket` 已接入，`UiBindingPacket` 随 M4 交付。
8. **`engine-client`** 的应用入口装配资产源、地图、仿真和只读快照，支持窗口与独立无界面启动。窗口入口处理输入，表现库通过协议读取数据并提供拾取、框选和 `wgpu` 绘制。声明式 UI、音频混音和外围 CnCNet 适配按路线图接入。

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
| 2 | **Sparse Components** | 热公用 SoA（坐标/速度/朝向/阵营/空间格）+ 各组件独立 `DenseSparseSet<T>` | 按需挂载，未挂载的 5 万发炮弹或 26 万空瓦片占 **0 字节**额外组件内存；正交分离 **`Container`**（离散槽位/离图进出）与 **`Attachment`**（在图空间挂点/随 `heading` 同步局部偏移），另含 **`ModifierStack`** | 生命、护甲、无限武器槽、载员/驻军/停机位/奴隶池（`Container`）、寄生/插件/替身/航母甲板炮台（`Attachment`）、IFV 换炮塔与航母子机（双组件 + `DataLink`）、`Status` 倍率、隐反隐、可走表面 |
| 3 | **Scoped Tags** | 基于密集 `TagId(u16)` 的压缩位集 / 稀疏集 | **5 级作用域**：Entity / House / Ally / Side / Global；可由效果器增删、启用/禁用；所有单位默认拥有自身注册名标签 | `InfantryTypes`、`VehicleTypes`、`AircraftTypes` 仅作默认注册标签，不绑定行为 |
| 4 | **Scoped Counters** | 定点数/整数结构 `{ val, min, max, initial, mods }` | **4 级作用域**：Entity / House / Ally / Global；变化可派发事件、可实时绑定 UI、可被它数据按公式修正 | 生命延伸资源（护盾）、弹药、MP、第二经济、雷达计 10、经验值 |
| 5 | **Validators (判定条件)** | 静态编译的树/扁平谓词字节码（`AND/OR/NOT`） | 比较标签、距离、生命值、所属方、计数器数值、状态（如原 Mission）、地形表面 | 技能前置、武器选用条件、科技树按钮显隐、事件触发过滤 |
| 6 | **Target Filters (目标筛选器)** | 基于 Chunk 空间网格的区域查询 + Validator 过滤 | 半径/扇形/全图、敌我关系、Tag 白/黑名单、抑制者/指引者节点、目标表面可达性 | 超武选区与屏蔽、武器索敌（含 **A 射 B 导**）、移动合法目的地（吞并 `MovementZone`） |
| 7 | **ECA (事件-条件-效果器)** | 精准分桶订阅 `EventBus` + 深度限流 BFS `EffectQueue` + **可嵌套效果节点链** + **同步可改写伤害管线** + **一等计时器与声明式 `Status`** | 监听移动/开火/部署/转向/停止/进出容器(`OnEnterContainer`/`OnExitContainer`)/伤害拦截(`OnPreArmorDamage`/`OnPreTakeDamage`/`OnPreFatalDamage`/`OnPostTakeDamage`)/死亡/进出区域/计时/计数变更；`SearchArea`/`Set`/叶效果器沿 `(Caster, Source, Target)` 三锚点透传上下文；`Status` 聚合修饰器、周期计时、伤害响应、视觉层与 `DisableValidator`/`RemoveValidator`；同帧层数增删确定性合并；内置 `ForceMission`/`ClearTarget`/`TransferOwner`/`RestoreOwner`/`SetLocomotorOverride`/`SetControlFlags`/`TransformEntity`/`PreventDeath` | 护盾减伤（含自身护甲/上限/穿透）、点防御拦截、护甲遗传 `Verses` 计算、复仇/反馈、心控转移与还原、混乱毒气、强改移动器、单位变形、辐射瓦片 AE、10 动员兵触发造犀牛 |
| 8 | **Unified Abilities (技能)** | 状态机 `Idle / Charging / Casting / Channeling / Cooldown` | 主动、自动、被动、持续。支持充能、冷却、次数、预付、充能期扣费、货到付款、释放中断与取消、多段技能关联（超时空/玻璃刀）。技能与 UI 解耦。弹道覆盖即时、带距离缩放 `BallisticScatter` 的抛物线、`ROT` 追踪和垂直炸弹，并支持 V3 子机巡航抬升、`Airburst`/`Splits`、`IsGattling`、`BurstDelay`、负伤害医疗与清寄生、`CellSpread`/`PercentAtMax` | 原版超级武器（建筑绑定技能）、全部武器系统、工厂生产技能 + 队列管理器 + 父子数据链 |
| 9 | **Locomotors & Command Chains** | 可序列化运动参数组件 + `VecDeque<CommandNode>`（支持队列与循环） | 统一驱动步兵、履带、轮式、飞行器、抛射体；支持建造/出售/移动/排队/技能/攻击链，**直接承接遭遇战 `AIScript` 指令链** | 统一全部运动器；路径点排队巡逻；建筑蓝图 = 半透明无碰撞普通实体；AI 小队行动 |
| 10 | **Data-Driven UI & Visual Layers** | 声明式画布节点 + 自动排布器 + 排序规则 + `UiBinding` 订阅 + **声明式视觉层（Visual Layers）** | 位置与功能解耦；面板切换；超武排序；**效果器动态授予/回收限时按钮**；计数器绑定；状态条件驱动多态动画（取代 `artmd` 组合膨胀）、步兵 `Sequence`/`InfDeath`、`FireFLH`/炮管后坐、粒子、`Smudge`/`VoxelAnim`/`Paintball`/光源 | 侧边栏、建造页签、第二经济数字条、动态技能按钮、科技树、建筑/单位全表现层 |

### 3.1 真实 RA2/YR 机制现实校准补充（基于传统词典与 Kratos 实践）

以下 9 项设计契约参考 RA2/YR `rulesmd` / `artmd` 词典、武器、超武与 AI 机制，以及 Kratos 的触发与效果器实践。已交付能力和验收范围见[路线图](roadmap.md)与[原语契约](primitive-contracts.md)。

1. **显式同步可改写伤害管线、定点数值表达式与统一 `Verses` 继承查表**
   - 严格定序：`基础伤害 → 火力倍率 → OnPreArmorDamage 同步改写拦截（如护盾按自身护甲/Verses 吸收、单次伤害上限截断、穿透与破盾溢出控制）→ 本体 Armor/Verses（支持自定义护甲继承回溯）→ OnPreTakeDamage 同步改写拦截（本体减伤/反弹/转能）→ OnPreFatalDamage（PreventDeath 阻止死亡）→ 扣血 → OnPostTakeDamage（解除隐形/反击/复仇触发）→ OnDeath`。
   - 伤害拦截钩子（`OnPreArmorDamage` / `OnPreTakeDamage` / `OnPreFatalDamage`）按确定性顺序**同步执行**并直接读写改写当次 `DamageContext` 数值与标记，而非事后只读通知。`TargetFilter` 索敌准入与伤害结算共用同一套 `Armor`/`Verses` 继承查表函数，彻底根除旧平台“自动武器按继承护甲开火判断出错”的历史缺陷；负数医疗伤害、是否解除隐形、是否清除寄生、对空/建筑/铁幕/隐形边界与 `CellSpread`/`PercentAtMax` 均由原子参数与微调开关显式控制。
   - **有界无循环定点数值表达式（`ValueExpr`）**：提供非图灵完备、确定性的 Q32.32 算术表达式（仅支持常量、计数器、`HP`/`MaxHP`、`DamageContext.Raw`/`Absorbed`/`Final`、`Distance` 读取与 `+ - * / min max clamp`，限制表达式深度且除零按确定规则饱和），避免为吸血、反伤、百分比扣血、双计数器比较或电量比例缩放硬编码几十种特化效果器。
2. **分离正交的 `Container`（离散容器）与 `Attachment`（在图挂点）组件**
   - 明确拆分为两个独立稀疏组件，避免将离图槽位与在图随动坐标揉成大一统组件：
     - **`Container`（离散槽位与离图进出）**：管理容量、成员句柄、`OnEnterContainer` / `OnExitContainer`（覆盖运兵载具 `Passengers`、建筑驻军 `CanBeOccupied` / `CanOccupyFire`、机场停机位 `Helipad`、奴隶矿场池 `Enslaves`）；
     - **`Attachment`（在图三维挂点）**：实体留在地图与空间查询中，按宿主 `heading` 确定性同步 `(local_x, local_y, local_z)` 偏移（覆盖恐怖机器人寄生、建筑升级插件 `PowerUp1..3`、跟随替身 `Stand`、航母独立甲板炮台/起降点）；
     - 复合机制（如多功能载具按乘客切换槽位 `IFVMode`、航母/V3/无畏子机 `Spawns`）由 `Container` / `Attachment` + `DataLink` + `OnEnterContainer` 组合而成。
3. **动态修饰器栈、一等 `Status`、可嵌套效果链与细粒度微调法则**
   - **`ModifierStack`**：所有火力/受伤/移速/攻速/射程倍率、隐形/反隐、特定弹头/心控/辐射免疫、禁止开火/禁止选中均走可叠加可撤销的修饰器表，不直接覆写基础数值。
   - **一等计时器、同帧栈合并与声明式 `Status`**：计时器作为原生原语支持 `Reset` / `Cancel` / `AddDuration` / `TriggeredTimes`；同帧内多次增删栈层数由 BFS 提交期确定性合并。进一步将周期计时器、`ModifierStack`、`DamageResponse`（同步伤害拦截）、`VisualLayer` 与两个内置验证器槽位收敛为一等声明式 **`Status`（状态/行为单元）**——`DisableValidator` 不满足时自动暂停并可在条件恢复后重新激活（如能量不足令拦截状态失效），`RemoveValidator` 不满足时直接移除。
   - **可嵌套 `Effect` 节点链、三锚点与死后归属兜底**：效果器支持通过 `SearchArea`（区域搜索）、`Set`（组合节点）与叶效果器（`Damage` / `LaunchProjectile` / `SpawnEntity` / `ApplyStatus` / `ModifyCounter` / 控制原语等）任意组合嵌套，并沿调用链透传 `(Caster, Source, Target)` 上下文与 **`CasterHouse` / 可选 `CasterTemplate` 快照**；即使施法者先于抛射体命中或延迟效果引爆而死亡，阵营级击杀统计、悬赏计数器与触发器仍不丢账（已死 `Caster` 不再接收回血或经验），同时替换任一叶节点即可重构玩法。
   - **细粒度微调开关与双层预设等价法则**：各类细节行为微调 flag（边界条件、免疫/穿透/继承/索敌限制等）保留为原语与管线上的正交一等参数，不退化为孤立特化业务模块；护盾、导弹拦截等高层能力均由底层原语组合而成，同时可通过纯 INI `Preset` 与 `PresetCompat` 暴露简洁语法（例如 `Interceptor.Range` 直接映射为底层 `SearchArea.Radius`），`Preset` 参数类型覆盖 `Name` / `Int` / `Fixed` / `Bool` / `List`。
   - **抛射体按交互类别分桶**。当前自动索敌只索引有生命值的实体，普通无生命值弹体跳过索引。后续用 `Interceptable` 等交互标签登记到专用分桶，让拦截复用 `SearchArea` + `TargetFilter`，并在混战规模场景验证候选开销。[空间查询 ADR](adr-search-filter-cooldown.md)
   - **`TransformEntity(Inherit=...)` 与 6 个必备控制原语**：原生提供变形替换效果器（可选继承血量比例、经验、计数器、标签、归属、挂载态），并将社区高频痛点控制操作直接纳入标准 `EffectOp`：`ForceMission`、`ClearTarget`、`TransferOwner` / `RecordOwner` / `RestoreOwner`、`SetLocomotorOverride`（磁电磁力波强改移动方式）、`SetControlFlags`（混乱毒气友军寻敌与忽略玩家指令）、`PreventDeath`。
4. **遭遇战 AI 归位原子骨架**
   - 原版遭遇战 AI 不另起孤立大系统：`AIBasePlanningSide` 归入基地布局策略，AI 造兵统计与 `AITrigger` 归入 House 级条件/计数器与事件评估，`TaskForce`/`TeamType` 组队执行原语 9 的指令链（承接 `AIScript`）。
5. **声明式视觉层（Visual Layers）与真实地图杂项归宿**
   - 视觉表现是与逻辑原语并列的一等声明式原语，而非后期补丁：加载期将 `artmd` 中数以百计的组合动画键（`Active`/`Special`/`Production`/`LowPower` × `Damaged`/`Garrisoned`/`Powered`）、步兵 `Sequence`/`InfDeath`、`FireFLH`、炮管后坐、激光/电弧/拖尾、护盾受击/破盾特效与血条状态、粒子系统、弹坑 `Smudge`、体素碎片 `VoxelAnim`、染色 `Paintball` 与点光源统一展开为 **“状态条件 → 视觉层条目”** 送入 `RenderFramePacket`。
   - 可燃树木（`Terrain`）、矿柱与工具箱（`Crate`/`Powerups`）归入统一实体；矿石生长扩散（`Tiberium`）、可破坏围墙（`Wall`）归入稀疏瓦片数据层；高地伤害/射程修正（`[ElevationModel]`）归入通用校验与管线常量表。
6. **传统 INI 迁移前端兼容陷阱**
   - 真实 RA2/YR INI 广泛存在**无前导零小数**（如 `AccelerationFactor=.1`）、**大小写不敏感键名**与**无类型前缀节名**（`[SectionName]`）。原生原子格式保持严格语法，面向原版 INI 的兼容/迁移前端（M4/M6）必须显式覆盖这些历史语法测试。
7. **轻量 2.5D 高度、通用稀疏 `SurfaceId` 与 `SearchArea` 排序**
   - 已交付实体热列中的 `z: SimFixed`、`Layer(Ground | Air | Subterranean)` 与预留 **`surface_id: u16`**。地面和飞行分别使用 `Ground` 与 `Air`，`Subterranean` 预留。默认地表 `surface_id = 0` 沿用扁平数组直接索引。[实体姿态与表现契约](primitive-contracts.md)
   - M5 使用**通用稀疏 `SurfaceId` 表面图**接入非零表面，使单层桥梁与 V2 多层立交桥共享寻路规则、各自维护动态占用，并支持桥体损毁连锁。M4 提供硬件深度缓冲与分层拾取。
   - 后续通用 `SearchArea` 显式区分 **2D 圆柱 / 3D 球体**半径与**目标排序/平局决胜规则**（`Nearest` / `Farthest` / `LowestHP` / `DeterministicRandom`），明确 `MaxTargets` 截断前的排序。
8. **多格建筑占地、YR 格网寻路手感与大尺度挂点单位（M3 / M5）**
   - **保留原版 YR 格网寻路与占位手感**：所有移动单位继续使用既有格网 A* 与离散格占位（不引入连续物理碰撞体或软排斥推挤，保持红警干脆停格、精准卡位手感与 2 万单位确定性预算）。
   - **静态多格建筑（M3）**：支持多格占地（如 `2x2`、`3x2`、`4x4`、船厂海陆混合占地与出厂净空位 `Bib`）及“点到最近占地格边缘”的射程/交互测距；移动单位保持轻量格网占用，并以局部邻格轻规则处理碾压（`Crusher` / `Crushable`）与工厂出厂让路。
   - **大尺度移动单位（M3 挂点 / M5 净空图）**：写实航空母舰等大型单位不搞离散多格涂色，也不写连续碰撞物理，直接组合两项轻量能力：
     - **`Attachment`** 支持随 `heading` 旋转的局部三维挂点偏移 `(local_x, local_y, local_z)`（M3）：船首/船中/船尾受击与近距测距部位、独立近防炮/舰炮、可击毁局部模块与甲板起降点直接用标准子实体 + `DataLink` 表达；
     - `engine-map` 按地形层预计算 `1 B/格` 静态 **`Clearance` 净空距离图**（M5）。有净空约束的单位沿用 YR 格网 A*，通过 `O(1)` 判定 `clearance >= unit.nav_clearance` 选择足够宽的航道。寻路状态仍按格记录。
9. **因果诊断、确定性快照、音频节流与迷雾/操控边界**
   - **开发态因果诊断**：严格隔离在只读/开发开关下（关闭时零分配、不影响 `state_hash`）——M2 提供无头规则因果追踪（经 `symbols` 定位 `文件:行号` 阻塞/失效原因），M4 提供客户端因果检查面板与沙盒规则热重载。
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

> 六份仓库夹具均通过静态编译和引用校验。规则编译测试还校验指定预设的结构和字节等价。运行时验收范围由下列独立测试确定。

1. [条件武器槽与抛射体](../crates/engine-schema/tests/fixtures/rule_compiler/01_weapons.ini)已按原稿验收条件选炮、发射、飞行和命中。原版弹道兼容仍待验收。[武器运行回归](../crates/engine-sim/tests/golden_weapons.rs)
2. [矿车与精炼厂](../crates/engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini)：采集与经济待 M3 验证。
3. [护盾](../crates/engine-schema/tests/fixtures/rule_compiler/03_shield.ini)使用以帧为单位的恢复信号。受击安排或重置信号，恢复事件基于本桶前态的护盾值决定是否继续安排。已按原稿验收基础伤害拦截、护盾溢出和同帧受击延后恢复。护甲前同步改写仍待验收。[伤害运行回归](../crates/engine-sim/tests/damage.rs) · [预设编译等价测试](../crates/engine-schema/tests/rule_compiler.rs)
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
| **C2** | **原子化准入红线** | 禁止硬编码业务耦合结构（如 `ShieldState`、`SuperWeaponManager`、`UnitCategory`）。任何机制入核前须经 **4 步元逻辑不可再分检视**：(1) 能否拆成“触发/状态 + 区域/目标筛选 + 效果链”（如拦截导弹可彻底拆解，禁止单立模块）；(2) 专属键是否为通用原语的参数别名（如 `Interceptor.Range` → `SearchArea.Radius`，应走 `Preset`/`PresetCompat`）；(3) 替换筛选或叶效果后能否复用至 **3 种以上**无关玩法；(4) 仅当确实触及底层能力缺口（如护盾拆解后暴露的“同步可改写伤害拦截”）时，才允许下沉为元逻辑并配套正交微调参数 | 架构评审与元逻辑检视清单（ADR 说明通用组合及 3+ 复用场景），不通过一票否决 |
| **C3** | **逻辑大一统、物理极稀疏** | 语义与 INI 层万物皆 `EntityHandle(slot, gen)`；内存层严禁大一统胖结构体或 `Option<Box<T>>`。公用热列放 SoA，可选组件放 `DenseSparseSet`，不装占 **0 字节** | `cargo test` 内存尺寸与组件零开销基准断言 |
| **C4** | **加载期全编译、运行期零字符串** | INI 解析、宏展开与校验在加载期一次完成。仿真源码遵守项目禁用项，运行期规则查找使用类型化数字 ID | 工作区门禁已检查 `String`、`BTreeMap`、`BTreeSet`、`HashMap`、`HashSet` 等仿真禁用项。[门禁脚本](../.github/scripts/check-workspace.ps1) |
| **C5** | **确定性与第一天回放** | `engine-sim` 禁用墙钟与非确定浮点；随机数由 `(frame, pass_seed, entity_handle)` 派生每实体独立流。从 M1 起内建指令录像 + 逐帧 `state_hash` | 每次 CI 跑跨平台/多核回放哈希比对，不一致直接红灯 |
| **C6** | **事件零轮询、顺序无关与熔断** | 事件按类型与实体模板分桶。同桶规则基于同一前态批量求值，先后依赖由显式事件阶段或串联事件表达。计时器按到期帧索引，派生事件按广度优先处理。深度上限为 16，并执行单链与全帧派生预算。超限记录诊断并熔断 | 保留循环熔断与事件重命名回归。诊断带规则 ID，可通过符号表定位 INI。M2 补齐来源展示 |
| **C7** | **并行读写分离与表现防火墙** | 计算阶段通过局部写集递交跨实体写入，冲突按确定顺序仲裁，阶段末权威提交。当前地面移动单线程顺序更新临时预留表，M5 接入独立意向收集与并行计算。应用入口装配仿真与协议，表现库只消费帧快照协议，`UiBindingPacket` 随 M4 接入 | 锁定 crate 依赖边界与表现数据所有权，禁止整世界 `Clone` |
| **C8** | **句柄隔离、`EntityStore` 与静态一致性** | 内部关系使用 `EntityHandle(slot, gen)`，外部命令使用不透明实体 ID。`Move`、`Patrol` 校验存活与所属 House，`Spawn`、`Despawn`、`AddCounter`、`SetAlliance` 由可信入口提交。由 `EntityStore` 维护等长与哈希不变量。数据链声明 `OnSourceLost = Keep \| Detach \| Transfer`。实体同名标签冲突报错，组件与字段保持单一真相，静态环检查报告各循环组的全部构环引用 | 数据链与静态校验、平行表等长不变量、玩家命令归属回归 |
| **C9** | **8-Crate 单向 DAG 与文件上限** | 物理拆分为 8 个单向小 Crate；单业务文件软上限 **1,000 行**（超过即拆） | CI 检查单文件行数与 `Cargo.lock`/workspace 拓扑 |
| **C10** | **双层 INI 封装铁律** | 原子原语与高层预设（隐式兼容 + `@Preset` 模板）同步交付；Mod 管理器仅提供轻量自动重命名/引用补正，绝不将“任意混装零冲突”设为引擎目标 | 预设包编译等价性测试（预设展开产物 == 手写原子表） |
| **C11** | **6 大黄金纯 INI 回归门禁** | CI 持续验证 6 个纯 INI 静态编译夹具；运行时端到端按 M2/M3 阶段逐项验收 | 主干必过测试，不得跳过或放宽断言 |
| **C12** | **遗产与客户端边界隔离** | 严格按 §2.3 四级白名单复用原 VERA（仅剥离只读资产/`.map` 解码，全仓引擎 Crate 统一采用 `GPL-3.0-only`），严禁依赖旧 `vera20k-core` 或搬入旧 `sim/`/`app/`；CnCNet 适配层按 §2.4 锁死在 `engine-client`/`engine-net`，`engine-sim` 禁止引用 `spawn.ini`/CnCNet；自由角点高度网格、立体多层桥梁与全量战役触发器划归 V2 | `Cargo.toml` 统一 `license = "GPL-3.0-only"` 且禁止引用旧 core crate；`engine-sim` 禁止出现 `spawn`/CnCNet 依赖 |

---

## §6 分阶段执行路线图（M0 → M6）

```mermaid
flowchart LR
    M0["M0 规格冻结与资产剥离"] --> M1["M1 统一实体与防火墙"]
    M1 --> M2["M2 ECA 总线与战斗"]
    M2 --> M3["M3 技能工厂与数据链"]
    M3 --> M4a["M4a 最小可玩垂直切片"]
    M4a --> M4b["M4b 完整遭遇战与生态工具"]
    M4b --> M5["M5 压测迷雾与按需并行"]
    M5 --> M6["M6 迁移工具与 V2 演进"]
```

### 阶段 M0：规格冻结、8-Crate 建仓与资产剥离
* **目标**：锁定 10 原语精确字段与 INI 编译格式，搭好极速编译骨架。
* **关键任务**：
  1. 建立 8-Crate Workspace 与 CI 门禁（统一声明 `license = "GPL-3.0-only"`、文件行数上限、禁 `String`/`BTreeMap` 扫描、Crate DAG 校验）；
  2. 按 §2.3 从原仓库剥离 `engine-assets`，定义零外部重依赖 `ArchiveSource` trait（目录 / `.mix` / `.vpak`），跑通 MIX / SHP / VXL / HVA / TMP / PAL / CSF 只读解码；
  3. 落地 `engine-schema`：INI 层叠解析、隐式键值与 `@Preset` 宏展开器、密集数字 ID 编译器、静态断链/成环报错，并锁死纯数字执行程序与 `symbols` 分离（为发布态 `.vrules` 奠基）。
* **硬退出门禁**：§4 中 6 个黄金 INI 场景全部通过 `engine-schema` 编译并生成零字符串二进制表，非法引用与环路精准报出文件名和节名。

### 阶段 M1：最小活内核、统一实体、渲染防火墙与回放地基
* **目标**：画面点亮、单位动起来、防火墙与回放确定性第一时间就位。
* **关键任务**：
  1. `EntityHandle(slot, gen)`、热 SoA、`DenseSparseSet<T>`、5 级 `Tags`、4 级 `Counters`；
  2. 瘦身静态地形（8–16 B/格，复用原 VERA 只读 `.map` 二进制压缩块解码导入原版地形高度与阻挡，参考 `render/` 等距与着色算法）+ 分块空间网格；
  3. 指令链队列（支持排队、循环）+ 第 1 个地面移动器；
  4. `RenderFramePacket` 协议 + 极简 `wgpu` 批渲染客户端 + **输入录像与逐帧 `state_hash`**。
* **硬退出门禁**：加载真实红警地图，框选 1,000 个统一实体编队排队巡逻，录像回放 1,000 帧哈希 100% 一致，增量单 Crate 测试 `< 5s`。

### 阶段 M2：ECA 事件总线、判定字节码、目标筛选器与原子战斗
* **目标**：跑通整套引擎的中枢神经网络——顺序无关且零轮询的事件总线、筛选器与同步可改写伤害管线，并夯实平行架构接口。
* **已验收基础**为同帧 `Sequence`、共享空间候选查询、实体世界姿态与五种引擎弹道。通用 `SearchArea` INI、跨帧续体、原版弹道兼容与完整伤害改写仍各有验收项。[实施状态](roadmap.md#m2-事件目标筛选与战斗)
* **前置架构整改与关键任务**：
  0. **M2 前置底座加固**。拒绝实体与显式同名标签的冲突，保持 `EntityDef` 单一真相并报告全部静态循环组。收拢 `EntityStore`，使用不透明实体 ID，验证玩家移动与巡逻的 House 归属。确立局部缓冲、确定性仲裁与权威提交接口。
  1. **按交互类别拆分空间分桶 & 还清 `adr-search-filter-cooldown` 临时债务**：把 `spatial.rs` 拆为战斗实体 / 带交互标签（如 `Interceptable`）抛射体 / 资源等独立稀疏分桶（不可交互实体不入战斗搜索索引）；落地通用 `SearchArea` INI + `PresetCompat` 取代临时 `WeaponSlot.Range` 别名，并将效果执行器从单一即时 `Eff_DealDamage` 泛化为可嵌套效果链；补全 `Validator`、`TargetFilter`（`SearchArea` 2D/3D 与 `SortMode`、预留 `RequireVisibleToCaster`、抑制者/指引者/表面检查、共享 `Armor`/`Verses` 继承查表，吞并 `MovementZone`）。
  2. 按模板与事件分桶，同桶基于共同前态求值，先后依赖使用显式事件阶段或串联事件。广度优先队列限制深度、单链和全帧派生数，并确定性合并同帧叠层。按到期帧索引的一等计时器提供 `Reset`、`Cancel`、`AddDuration`、`TriggeredTimes`。
  3. **核心武器与战斗链**。在数据定义的武器槽、条件选炮和实体弹道基础上接入 A 射 B 导、`BurstDelay` 和负伤害医疗，并验收原版弹道、距离缩放 `BallisticScatter` 与 `CellSpread`/`PercentAtMax`。完善**同步可改写伤害管线**（含 `OnPreArmorDamage` / `OnPreTakeDamage` / `OnPreFatalDamage`、有界定点 `ValueExpr`、`ModifierStack`、`PreventDeath`）、**可嵌套 `(Caster, Source, Target)` 效果链**（含 `CasterHouse`/`CasterTemplate` 死后归属快照、`SearchArea` / `Set` / 叶效果器）、**声明式 `Status`**（`DisableValidator` / `RemoveValidator`）、**稀疏瓦片 AE 表**（辐射挂瓦片）和**开发态无头规则因果追踪**（关闭时零分配，不影响状态哈希）。长尾武器扩展包括 `V3 子机巡航抬升`、`IsGattling`、`Airburst`/`Splits`。
  4. **CnCNet L1 本地/遭遇战/战役接入**：在 `engine-client` 解析 `-SPAWN`、`spawn.ini`、`spawnmap.ini` 覆盖层与 `RA2MD.INI` 基础配置并映射为 `MatchConfig`（完整保留独立 CLI/无头启动）。
* **硬退出门禁**：0 行硬编码跑通 §4 **示例 1（条件双武器+炮弹实体）**、**示例 3（纯 INI 护盾，覆盖护盾自身护甲/改写拦截/恢复与受击顺序）**、**纯 INI 导弹拦截**（底层 `Status + Timer + SearchArea + TargetFilter + Effect` 组合与 `PresetCompat` 如 `Interceptor.Range → SearchArea.Radius` 等价编译与运行，按需扩展 `Preset` 参数类型 `Fixed`/`Bool`/`List`）、`ValueExpr` 与死后 `CasterHouse` 归属回归、瓦片辐射 AE、恶意循环/全帧超预算熔断与无头因果定位测试、**事件重命名结果不变性回归测试**，以及可通过现有 CnCNet 客户端直接拉起本地遭遇战（同时不破坏无头 CLI 启动）。

### 阶段 M3：统一技能、容器与挂点、工厂生产、蓝图实体与父子数据链
* **目标**：彻底消灭独立的超武、载员与工厂排队代码，全归入统一技能、正交 `Container`/`Attachment`、队列管理器与数据链。
* **关键任务**：
  1. 统一 `Ability` 状态机（4 种触发、充能/冷却/次数、3 种扣费、释放中断、多段关联、与 UI 解耦）；
  2. **分离实现正交稀疏组件 `Container`（离散槽位/离图进出）与 `Attachment`（在图空间挂点）**（支持 `OnEnterContainer`/`OnExitContainer`，`Attachment` 支持随 `heading` 旋转的局部三维偏移 `(local_x, local_y, local_z)` 挂载独立炮台/寄生/替身/插件/甲板起降点，配合 `DataLink` 表达运兵/驻军/IFV 换炮塔/子机/停机位/奴隶池）+ **`TransformEntity(Inherit=...)` 变形替换** + **核心控制效果器**（`ForceMission`、`ClearTarget`、`TransferOwner`/`RecordOwner`/`RestoreOwner`、`SetLocomotorOverride`、`SetControlFlags`）；
  3. 建筑蓝图 = 半透明无碰撞普通实体；**静态建筑多格占地**（含海陆混合占地、`Bib` 与最近占地格边缘测距）+ 移动局部 `Crusher`/`Crushable` 碾压与出厂让路；工厂 = 生产技能 + 队列管理器（单/多线程可配）+ 工厂↔子单位代数句柄数据链（`Keep/Detach/Transfer`）+ 出厂踢出移动与动画；
  4. 预置效果打包（支持按位置参数调用）。
* **硬退出门禁**：0 行硬编码跑通 §4 **示例 2（矿车计数器经济）**、**示例 4（超时空二段释放）**、**示例 5（工厂升级数据链）**，以及**示例 6（雷达在场造 10 动员兵送 1 犀牛）**。

### 阶段 M4a：最小可玩垂直切片（先打通真实渲染、UI 与 1 张可玩对局）
* **目标**：在接入复杂 AI 与全套 presets 前，尽早验证真 SHP/VXL/TMP 渲染、基础 RTS 手感与最小 UI 对局闭环。
* **关键任务**：
  1. **硬件深度缓冲渲染 + 核心 SHP/VXL/TMP 视觉层**：提交静态地形与不透明实体批次（保留遮挡、透明层与拾取），实现单位/建筑核心动画、朝向帧与 `FireFLH`/弹道绘制；
  2. **`UiBindingPacket` 与最小声明式 UI**：接通生命/护盾/经济/技能充能绑定，落地最小侧边栏建造队列、科技树显隐、面板切换与动态按钮；
  3. **核心 RTS 操控集与最小遭遇战切片**：攻移/停/警戒/强攻/强移/部署/变卖/维修/集结点，用 1 张零售地图 × 2 阵营 × 少量核心单位与建筑纯 INI 打通从开基地、采矿造兵到拆光对手的完整对局。
* **硬退出门禁**：真 SHP/VXL/TMP 资产 + 最小侧边栏可在零售地图上从开局打完一局；记录硬件 Z-Buffer 的 draw call 与帧耗基线。

### 阶段 M4b：完整遭遇战 AI、生态工具与扩展表现层
* **目标**：补全遭遇战 AI、音频节流、Modder 调试工具与完整经典遭遇战预设包，并将长尾视觉/地图杂项与主线解耦。
* **关键任务**：
  1. **遭遇战 AI 归位原子骨架**：`AIBasePlanningSide` + `TaskForce`/`TeamType` + `AIScript`（走 `CommandQueue`）+ `AITrigger`（走 House 条件/计数器）；
  2. **客户端开发态因果检查面板与沙盒规则热重载**（关闭时零开销、不影响 `state_hash`）；
  3. **音频节流、声明式视觉全集与文本表**：落地声明式音频/EVA 并发与冷却节流、`.csf` + UTF-8 INI 字符串表，补齐步兵 `Sequence`/`InfDeath`、炮管后坐、粒子、`Smudge`、`Tiberium` 生长扩散、`Wall`、`[ElevationModel]`；
  4. **经典遭遇战预设包**：交付覆盖经典 RA2/YR 核心单位/建筑/武器/超武/科技树的官方高层预设宏包（同时支持传统键值与 `@Preset`）；
  5. **Extended 长尾视觉与杂项**（不阻断 M4b 闭环）：`Paintball` 染色、点光源、`VoxelAnim` 碎片、`Crate`/`Powerups` 工具箱、可燃 `Terrain` 树木。
* **硬退出门禁**：纯 INI 驱动完整打通一局带 AI 对手的经典原版遭遇战（开基地 → 电力与科技树显隐 → 建兵营/重工/矿场 → 采矿与双经济 → 放超武技能 → 拆光对手获胜）。

### 阶段 M5：32 玩家迷雾、锁步联机、2 万单位压测与实证并行
* **目标**：兑现 32 玩家槽、确定性快照与 2 万单位规模预算；坚持“**保留 YR 格网手感，先测后并行**”。
* **关键任务**：
  1. **实证驱动的只读并行化**：保留 YR 格网寻路与离散占位手感（**不做流场替代寻路**）；先在 2 万实体混战场景采集火焰图定热点，仅将实证高耗的**只读阶段**（如只读寻路、只读 `SearchArea` 索敌意向、表现快照打包）接入多线程并行，再按确定顺序仲裁提交；
  2. **32 位玩家战争迷雾位图**（迷雾建筑残影保留在客户端表现层，不进仿真状态）+ **通用稀疏 `SurfaceId(u16)` 表面图**（`surface_id = 0` 保留扁平快速路径，同时覆盖单层桥与 V2 多层立交桥语义）+ **大尺度单位航道净空**：`1 B/格` 静态 `Clearance` 净空图直接接入既有格网 A*（保留 YR 格网占位手感，不引入连续物理碰撞）；
  3. 接入 `engine-net` 锁步联机、规则编译产物摘要校验与**规范态确定性快照序列化**（存档/读档、录像快进、断线重连与 uninterrupted `state_hash` 一致性），并落地 **CnCNet L2 联机通道适配**（解析 `[OtherN]` / `[Tunnel]`，通过 CnCNet UDP / Tunnel 转发同引擎锁步包并校验 `rules_fingerprint`）；
  4. 20,000 同时存活实体 × 32 玩家槽混合护盾/辐射/技能/ECA 大规模压测与热点调优（含评估必要时语义等价的编译期融合 Fast Path 与模板共享标签）。
* **硬退出门禁**：1 线程 vs 8 线程 vs 跨平台 1,200 帧大规模混战 `state_hash` 100% 一致；同引擎双端可借道 CnCNet Tunnel 完成联机校验；32 玩家槽、2 万活实体混合场景仿真帧均值 `< 15 ms`，客户端渲染 `< 4 ms`。

### 阶段 M6：生态迁移脚本与 V2 长期演进（持续）
* **目标**：把引擎底座转化为活跃的 Mod 创作生态，并逐步释放 V2 特性。
* **关键任务**：
  1. **原版 / Ares / Phobos INI 迁移转换脚本**：自动将传统 INI（含无前导零小数如 `.1`、大小写不敏感键名、无类型前缀节名 `[Section]`）转为本引擎高层预设 INI，并输出“未覆盖差异清单”；
  2. **Mod 分发与防抄工具链**：提供去符号 `.vrules` 导出工具、带包头署名与可选数字签名的 `.vpak` 打包器、离线纯内容 `.fingerprints` 指纹比对工具，以及多 Mod 混装管理器与轻量自动重命名/引用补正（坚持不把无冲突设为目标）；
  3. **Extended 生态工具**（后置可选）：可视化打包模板工程；
  4. **V2 演进**：自由角点高度网格（铲除预制斜坡）、立体多层桥梁地图/建筑扩展与战役触发器迁移、可选的外部极客沙盒扩展口（绝不打破 C1 零代码生态原则）。
