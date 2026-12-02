# VERA Atomic 架构图纸

箭头表示已接通的数据流。后续接入点见[路线图](roadmap.md)。

```mermaid
flowchart TB
    subgraph Schema["engine-schema · 加载期规则编译"]
        Layered["分层 INI · compile_layers"] --> Compiler["共享的 INI 编译器<br/>合并、展开预设、校验引用"]
        Prototype["单份 INI · compile_ini"] --> Compiler
        Compiler --> Rules["Rules<br/>强类型规则表"]
        Rules --> Binary["版本化数值编码 V20"]
        Compiler --> Symbols["源位置与符号表"]
    end

    Math["engine-math<br/>Q32.32 定点数"] --> Sim
    Rules --> Gate["仿真能力检查<br/>实体、事件、计数器及状态 ID"] --> Sim["engine-sim<br/>共享效果事务 · 技能与生产调度<br/>空间查询 · 容器、挂点和占位"]
    Log["录像 V26 · 初始场景<br/>规则和地图摘要 · 逐帧指令与哈希"] --> Net["engine-net<br/>离线录制与校验"]
    Net --> Sim
    Sim --> Hash["逐帧 state_hash V28<br/>Windows / Linux 共用回放基准"]

    AssetInputs["本地目录 / MIX"] --> Archive["engine-assets · ArchiveSource<br/>按逻辑名称限量读取"]
    Archive --> Assets["只读资产解码<br/>SHP / VXL / HVA / TMP / PAL / CSF"]
    Map["engine-map<br/>静态地形、格子与通行数据"] --> Sim
    Sim -->|已提交姿态、操作进度与可选瞬态观察| Session["应用装配与快照适配<br/>engine-client 可执行入口"]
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

## 当前 Cargo 依赖

| 使用方 | 工作区内直接依赖 |
| --- | --- |
| `engine-sim` | `engine-math`、`engine-schema`、`engine-map` |
| `engine-net` | `engine-sim`、`engine-map`、`engine-math`、`engine-schema` |
| `engine-map` | `engine-assets` |
| `engine-client` 表现库 | `engine-render-proto`、`engine-math` |
| `engine-client` 可执行入口的 `app` 特性 | `engine-assets`、`engine-map`、`engine-net`、`engine-schema`、`engine-sim` |

应用入口的 `app` 特性用 `engine-assets` 组合目录和 MIX 读取器，并把有序资产源交给地图导入器。地图提供格坐标、地面高度和静态通行数据，仿真持有可变世界状态。表现库读取表现数据包，并共用 `engine-math` 的地形高度标尺。`vera-headless` 只需要 `app`，`vera-client` 同时启用 `app` 和 `window`。[应用资产装配](../crates/engine-client/src/bin/support/retail.rs) · [接口规范](primitive-contracts.md)

零售地图一次导入同时产出 `StaticMap` 和独立的 `TerrainVisuals`。后者保留可玩格的剧场、地块、子图与坡面标识。窗口入口从本局资产栈解析对应的 TMP 与 ISO 调色板，`vera-client` 在场景加载时构建并上传单份地形图集。绘制和地格拾取共用投影矩形、透明度与绘制顺序。[地图导入](../crates/engine-map/src/retail.rs) · [地形图集](../crates/engine-client/src/terrain_art.rs)

应用从仿真的只读查询组装实体快照与本 House 的界面绑定。启用观察的会话在每个成功提交的帧读出逻辑瞬态事件，表现交接在连续帧间保留事件顺序，实体快照采用最新状态。资源、声音和透明度映射由客户端持有。关闭观察的会话沿用相同的录像与状态哈希。[表现协议](../crates/engine-render-proto/src/lib.rs) · [表现边界](primitive-contracts.md#10-数据驱动-ui-与视觉)

工作区统一采用 `GPL-3.0-only`。门禁允许 `engine-map` 和 `engine-client` 的 `app` 特性单向依赖 `engine-assets`。资产解码库保留上游版权和来源声明。[依赖门禁](../.github/scripts/check-workspace.ps1) · [许可证](../LICENSE) · [资产说明](../crates/engine-assets/NOTICE.md)

索敌、区域效果、溅射和地格信号读取由 `EntityStore` 世界姿态派生的共享空间索引。稀疏状态的验证和脉冲由仿真调度，活跃的伤害响应与同顺序的伤害改写共享前态，后续顺序读取已累计的临时改写。录像校验通过重放输入逐帧核对状态哈希，表现包在已完成的仿真帧上读出。[空间查询](adr-search-filter-cooldown.md) · [状态调度](status.md) · [离线回放测试](../crates/engine-net/tests/replay.rs)
