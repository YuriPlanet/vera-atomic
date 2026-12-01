# VERA Atomic 架构图纸

箭头表示已接通的数据流。后续接入点见[路线图](roadmap.md)。

```mermaid
flowchart TB
    subgraph Schema["engine-schema · 加载期规则编译"]
        Layered["分层 INI · compile_layers"] --> Compiler["共享的 INI 编译器<br/>合并、展开预设、校验引用"]
        Prototype["单份 INI · compile_ini"] --> Compiler
        Compiler --> Rules["Rules<br/>强类型规则表"]
        Rules --> Binary["版本化数值编码"]
        Compiler --> Symbols["源位置与符号表"]
    end

    Math["engine-math<br/>Q32.32 定点数"] --> Sim
    Rules -->|受支持的规则| Sim["engine-sim<br/>实体与组件、命令阶段<br/>事件桶、串联阶段与伤害结算"]
    Log["版本化录像 · 初始场景<br/>规则和地图摘要 · 逐帧指令与哈希"] --> Net["engine-net<br/>离线录制与校验"]
    Net --> Sim
    Sim --> Hash["逐帧 state_hash<br/>Windows / Linux 共用回放基准"]

    AssetInputs["本地目录 / MIX"] --> Archive["engine-assets · ArchiveSource<br/>按逻辑名称限量读取"]
    Archive --> Assets["只读资产解码<br/>SHP / VXL / HVA / TMP / PAL / CSF"]
    Map["engine-map<br/>静态地形、格子与通行数据"] --> Sim
    Sim --> Session["应用装配与快照适配<br/>engine-client 可执行入口"]
    Session --> Protocol["engine-render-proto<br/>只读地形和帧快照"]
    Protocol --> Client["engine-client<br/>窗口、框选、移动与巡逻"]
    Math -->|地形与世界高度标尺| Client
    Client -->|类型化指令| Session
    Headless["vera-headless"] --> Session
    Session -->|录制与校验| Net
    Assets --> Map
    Archive -->|目录与 MIX 读取| Session

    classDef ready fill:#e8f3f6,stroke:#39667a,color:#132c38;
    class Compiler,Rules,Binary,Symbols,Math,Sim,Net,Archive,Assets,Map,Hash,Protocol,Client,Session ready;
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

工作区统一采用 `GPL-3.0-only`。门禁允许 `engine-map` 和 `engine-client` 的 `app` 特性单向依赖 `engine-assets`。资产解码库保留上游版权和来源声明。[依赖门禁](../.github/scripts/check-workspace.ps1) · [许可证](../LICENSE) · [资产说明](../crates/engine-assets/NOTICE.md)

1,000 帧回放以 `compile_ini` 载入规则。六套 INI 场景以 `compile_layers` 验证静态编译，两者使用同一份强类型规则表示。六套玩法的运行时支持按路线图推进。[规则编译器说明](rule-compiler.md) · [离线回放测试](../crates/engine-net/tests/replay.rs)
