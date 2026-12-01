# VERA Atomic 架构图纸

箭头表示数据流。实线表示已有的处理链路，虚线表示路线图中的接入点。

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
    Rules -->|受支持的规则| Sim["engine-sim<br/>实体与组件、命令阶段、事件阶段"]
    Log["初始场景、规则摘要、逐帧指令"] --> Net["engine-net<br/>内存离线回放"]
    Net --> Sim
    Sim --> Hash["逐帧 state_hash<br/>Windows / Linux 共用回放基准"]

    AssetBytes["本地资产字节"] --> Assets["engine-assets<br/>MIX / SHP / VXL / HVA / TMP / PAL / CSF"]
    Map["engine-map<br/>静态地形、格子与通行数据"] -.-> Sim
    Sim -.-> Protocol["engine-render-proto<br/>只读画面与 UI 数据包"]
    Protocol -.-> Client["engine-client<br/>窗口、输入、渲染与 UI"]
    Assets -.-> AssetFiles["独立资源转换工具<br/>可交换资源文件"]
    AssetFiles -.-> Client

    classDef ready fill:#e8f3f6,stroke:#39667a,color:#132c38;
    classDef planned fill:#f3f4f6,stroke:#64748b,color:#1e293b,stroke-dasharray:5 3;
    class Compiler,Rules,Binary,Symbols,Math,Sim,Net,Assets,Hash ready;
    class Map,Protocol,Client,AssetFiles planned;
```

## 当前 Cargo 依赖

| 使用方 | 工作区内直接依赖 |
| --- | --- |
| `engine-sim` | `engine-math`、`engine-schema` |
| `engine-net` | `engine-sim`，测试另用 `engine-math`、`engine-schema` |

按路线图接入表现协议后，客户端将读取仿真导出的数据包，世界状态由 `engine-sim` 持有。

`engine-assets` 是按 GPLv3 移植的解码库。工作区门禁禁止其他 crate 链接它。客户端的资产接入路线采用可独立运行的转换工具和公开的文件格式。未来分发时，组合关系应按实际实现和打包方式核对。[依赖门禁](../.github/scripts/check-workspace.ps1) · [资产说明](../crates/engine-assets/NOTICE.md) · [GPLv3 第 5 节](https://www.gnu.org/licenses/gpl-3.0.en.html#section5)

1,000 帧回放以 `compile_ini` 载入规则。六套 INI 场景以 `compile_layers` 验证静态编译，两者使用同一份强类型规则表示。六套玩法的运行时支持按路线图推进。[规则编译器说明](rule-compiler.md) · [离线回放测试](../crates/engine-net/tests/replay.rs)
