# VERA Atomic 架构图

> 当前格式基线为 Rules V32 / State Hash V44 / Replay V43。历史双平台规模回放见[路线图](roadmap.md#当前基线与阶段总览)。本次源码整理的完整门禁、逐帧回放和 CI 以本批 PR 的门禁记录为准。

箭头表示已接通的数据流。后续接入点见[路线图](roadmap.md)。

```mermaid
flowchart TB
    subgraph Schema["engine-schema · 加载期规则编译"]
        Layered["分层 INI · compile_layers"] --> Compiler["共享的 INI 编译器<br/>合并、展开预设、校验引用"]
        Prototype["单份 INI · compile_ini"] --> Compiler
        Compiler --> Rules["Rules<br/>强类型规则表"]
        Rules --> Binary["版本化数值编码 V32"]
        Compiler --> Symbols["源位置与符号表"]
    end

    Math["engine-math<br/>Q32.32 定点数"] --> Sim
    Rules --> Gate["仿真能力检查<br/>实体、事件、计数器、状态与瓦片资源 ID"] --> Sim["engine-sim<br/>共享效果事务 · 技能与生产调度<br/>空间查询 · 容器、挂点和占位"]
    Log["录像 V43 · 初始场景<br/>规则和地图摘要 · 逐帧指令与哈希"] --> Net["engine-net<br/>离线录制与校验"]
    Net --> Sim
    Sim --> Hash["逐帧 state_hash V44<br/>验收见本批 PR 门禁记录"]

    AssetInputs["本地目录 / MIX"] --> Archive["engine-assets · ArchiveSource<br/>按逻辑名称限量读取"]
    Archive --> Assets["只读资产解码<br/>SHP / VXL / HVA / TMP / PAL / CSF"]
    Map["engine-map<br/>静态地形、格子与通行数据"] --> Sim
    Sim -->|批量姿态、操作进度与已提交的瞬态观察| Session["SessionHost<br/>engine-client app"]
    Rules -->|视觉声明、UI 绑定和按钮| Session
    Map -->|TerrainVisuals 的剧场、瓦片和子图标识| Session
    Session --> Protocol["engine-render-proto<br/>地形、实体状态、瞬态事件和本 House 绑定"]
    Protocol --> Client["engine-client<br/>窗口、框选、移动与巡逻"]
    Math -->|地形与世界高度标尺| Client
    Client -->|类型化指令| Session
    Headless["vera-headless"] --> Session
    Session -->|录制与校验| Net
    Assets --> Map
    Archive -->|目录与 MIX 读取| Session

    classDef ready fill:#e8f3f6,stroke:#39667a,color:#132c38;
    class Compiler,Rules,Binary,Symbols,Math,Gate,Sim,Net,Archive,Assets,Map,Hash,Protocol,Client,Session ready;
```

## 仿真源码组织

`engine-sim/src/` 按七个领域组织，状态仍由仿真单写者持有。这些目录整理代码职责，不表示引入新的 crate 或新的运行阶段。

| 目录 | 主要职责 |
| --- | --- |
| `core` | 帧推进、权威存储、状态哈希、身份与基础操作 |
| `rules_eval` | 条件、筛选、修饰器和规则效果求值 |
| `events` | 事件收集、分发、仲裁和提交 |
| `abilities` | 技能、操作账本、充能和生产队列 |
| `motion` | 地面移动、寻路、飞行和向量运动 |
| `combat` | 伤害、武器、状态、弹体和溅射 |
| `world` | 占位拓扑、空间索引、资源与只读观察 |

根模块通过重新导出保留内部访问路径。`events` 和 `abilities` 使用编译期模块挂载别名，以避免目录与既有模块重名。这些别名不增加运行时状态或行为。[仿真入口](../crates/engine-sim/src/lib.rs) · [验证范围](roadmap.md#当前基线与阶段总览)

本次整理后的 236 个 Rust 源文件最大为 599 行。`world/topology.rs` 为 433 行，`motion/movement/motion.rs` 为 487 行。Windows 定向编译、仿真库测试和源码门禁的结果见路线图。完整工作区门禁与逐帧录像以本批 PR 的门禁记录为准。

## 当前 Cargo 依赖

| 使用方 | 工作区内直接依赖 |
| --- | --- |
| `engine-sim` | `engine-math`、`engine-schema`、`engine-map` |
| `engine-net` | `engine-sim`、`engine-map`、`engine-math`、`engine-schema` |
| `engine-map` | `engine-assets` |
| `engine-client` 表现库 | `engine-render-proto`、`engine-math` |
| `engine-client` 可执行入口的 `app` 特性 | `engine-assets`、`engine-map`、`engine-net`、`engine-schema`、`engine-sim` |

应用入口的 `app` 特性用 `engine-assets` 组合目录和 MIX 读取器，并把有序资产源交给地图导入器。地图提供格坐标、地面高度和静态通行数据，仿真持有可变世界状态。表现库读取表现数据包，并共用 `engine-math` 的地形高度标尺。`vera-headless` 只需要 `app`，`vera-client` 同时启用 `app` 和 `window`。[应用资产装配](../crates/engine-client/src/app/retail/mod.rs) · [接口规范](primitive-contracts.md)

零售地图一次导入同时产出 `StaticMap` 和独立的 `TerrainVisuals`。后者保留可玩格的剧场、地块、子图与坡面标识。窗口入口从本局资产栈解析对应的 TMP 与 ISO 调色板，`vera-client` 在场景加载时构建并上传单份地形图集。地形片元从屏幕位置逆投影到统一的世界像素，再读取图集的颜色与深度以保持分数缩放时的接缝。真实 TMP 场景以未抬高的等距格行为深度基准，地形、精灵和效果分别应用自身的深度偏移。绝对高程参与屏幕投影。CPU 拾取与 `Depth32Float` 渲染共用地形和精灵的逐像素深度、透明度和投影。蓝图等透明覆盖层读取深度，实体外观和计量条由客户端组装。[地图导入](../crates/engine-map/src/retail.rs) · [硬件读回](../crates/engine-client/src/gpu/offscreen.rs)

`SessionHost` 经仿真的单遍只读访问组装实体快照与本 House 的界面绑定。世界点击使用当前快照、观察阵营关系和预编译的模板操控能力。窗口和无界面入口共享宿主，场景 INI 提供初始 House 和出生命令。瞬态事件保留实际提交顺序，实体快照采用最新状态。客户端使用独立的视觉 INI 绑定 SHP、VXL/HVA、调色板与开火偏移。开启或关闭观察使用同一录像和状态哈希。[会话宿主](../crates/engine-client/src/session.rs) · [输入观察](../crates/engine-client/src/session/input.rs) · [表现协议](../crates/engine-render-proto/src/lib.rs)

侧栏按可信观察 House 和当前面板读取资源、队列和技能。绘制和命中使用同一组物理像素矩形，玩家操作由会话入口转换成既有技能与选点命令。蓝图红绿预览读取与实际落位共享的格子判定，保留仿真的占用仲裁与预算。[侧栏布局](../crates/engine-client/src/sidebar/layout.rs) · [蓝图预览](../crates/engine-sim/src/world/topology/preview.rs)

工作区统一采用 `GPL-3.0-only`。门禁允许 `engine-map` 和 `engine-client` 的 `app` 特性单向依赖 `engine-assets`。资产解码库保留上游版权和来源声明。[依赖门禁](../.github/scripts/check-workspace.ps1) · [许可证](../LICENSE) · [资产说明](../crates/engine-assets/NOTICE.md)

索敌、区域效果、溅射和地格信号读取由 `EntityStore` 世界姿态派生的共享空间索引。稀疏状态的验证和脉冲由仿真调度，活跃的伤害响应与同顺序的伤害改写共享前态，后续顺序读取已累计的临时改写。录像校验通过重放输入逐帧核对状态哈希，表现包在已完成的仿真帧上读出。[空间查询](adr-search-filter-cooldown.md) · [状态调度](status.md) · [离线回放测试](../crates/engine-net/tests/replay.rs)

地面寻路与占格、持续飞行和临时冲量均由仿真持有；地表碰撞按有界工作预算检查地形与实体占格。瓦片资源和实体来源共用路线调度，装卸行为通过规则信号与效果表达。600 帧综合用例通过原生录像逐帧回读，覆盖两栖、飞行路线和碰撞。[路线配置](rule-compiler.md#实体来源路线和方向查询) · [综合回放](../crates/engine-net/tests/amphibious_composite.rs)
