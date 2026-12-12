# 架构与数据流

[文档目录](../README.md) · [引擎规格](../atomic-engine-spec.md) · [运行契约](primitive-contracts.md) · [测试指南](cncnet-and-testing.md)

## 从配置到画面

`engine-schema` 将 INI 编译为规则，`engine-sim` 持有对局状态。窗口和无头运行器共用场景装配。窗口还会加载视觉、音频和界面配置，并按观察方读取仿真快照。下图只画已接通的数据流，计划见[路线图](../roadmap.md)。

```mermaid
flowchart TB
    subgraph Schema["engine-schema · 加载期规则编译"]
        Layered["分层 INI · compile_layers"] --> Compiler["共享的 INI 编译器<br/>合并、展开预设、校验引用"]
        Prototype["单份 INI · compile_ini"] --> Compiler
        Compiler --> Rules["Rules<br/>强类型规则表"]
        Rules --> Binary["版本化数值编码 V46"]
        Compiler --> Symbols["源位置与符号表"]
    end

    Math["engine-math<br/>Q32.32 定点数"] --> Sim
    Rules --> Gate["仿真能力检查<br/>实体、事件、计数器、状态与瓦片资源 ID"] --> Sim["engine-sim<br/>共享效果事务 · 技能与生产调度<br/>空间查询 · 容器、挂点和占位"]
    Log["录像 V60 · 初始场景<br/>规则和地图摘要 · 逐帧指令与哈希"] --> Net["engine-net<br/>离线录制与校验"]
    Net --> Sim
    Sim --> Hash["逐帧 state_hash V60"]

    AssetInputs["本地目录 / MIX"] --> Archive["engine-assets · ArchiveSource<br/>按逻辑名称限量读取"]
    Archive --> Assets["只读资产解码<br/>SHP / VXL / HVA / TMP / PAL / CSF"]
    Map["engine-map<br/>静态地形、表面、净空与格子数据"] --> Sim
    Sim -->|批量姿态、操作进度、视野与已提交的瞬态观察| Session["SessionHost<br/>engine-client app"]
    Rules -->|UI 数值绑定与按钮条件| Session
    VisualConfig["visuals.ini · 颜色与透明度等表现配置"] --> Client
    SidebarConfig["sidebar.ini · 面板与按钮布局"] --> Client
    Map -->|TerrainVisuals 的剧场、瓦片和子图标识| Session
    Session --> Protocol["engine-render-proto<br/>观察方地形、可见实体、瞬态事件与雷达权限"]
    Protocol --> Client["engine-client<br/>window: 渲染、操控与音频"]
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

`engine-sim/src/` 按七个领域组织，状态由仿真单写者持有；整理目录不引入新 crate 或新运行阶段：

| 目录 | 主要职责 |
| :--- | :--- |
| `core` | 帧推进、权威存储、状态哈希、身份、作用域与基础操作 |
| `rules_eval` | 条件、筛选、修饰器、数值表达式与规则效果求值 |
| `events` | 事件收集、分发、写集仲裁和提交 |
| `abilities` | 技能、操作账本、充能、冷却和生产队列 |
| `motion` | 地面移动、寻路与连通块、表面链接、威胁/轨迹缓存、飞行和向量运动 |
| `combat` | 伤害、武器目标选择、状态、弹体和通用范围查询 |
| `world` | 占位拓扑、空间索引、瓦片资源/效果、采集与只读观察 |

根模块通过重新导出保留内部访问路径，`events` 与 `abilities` 使用编译期模块挂载别名避免重名。[仿真入口](../../crates/engine-sim/src/lib.rs)

## 当前 Cargo 依赖边界（8-Crate 单向 DAG）

| 使用方 | 工作区内直接依赖 |
| :--- | :--- |
| `engine-math` | 无工作区依赖 |
| `engine-assets` | 无工作区依赖 |
| `engine-schema` | 无工作区依赖 |
| `engine-map` | `engine-assets` |
| `engine-sim` | `engine-math`、`engine-schema`、`engine-map` |
| `engine-net` | `engine-sim`、`engine-map`、`engine-math`、`engine-schema` |
| `engine-render-proto` | `engine-math` |
| `engine-client`（`app` 特性） | `engine-assets`、`engine-map`、`engine-net`、`engine-schema`、`engine-sim`、`engine-render-proto`、`engine-math` |
| `engine-client`（`window` 特性） | 在 `app` 之上追加 `wgpu`、`winit`、`pollster`、`bytemuck`、`cpal` |

`vera-headless` 和离线编译器 [`vera-yr`](../manual/yr-compiler.md) 仅需 `app` 特性，不链接窗口或音频设备库。`vera-client` 同时启用 `app` 与 `window`。工作区统一采用 `GPL-3.0-only`。[依赖门禁](../../.github/scripts/check-workspace.ps1) · [许可证](../../LICENSE) · [资产说明](../../crates/engine-assets/NOTICE.md) · [地图来源说明](../../crates/engine-map/NOTICE.md)

## 运行数据流边界

- **地图与地形**：地图导入同时产出 `StaticMap` 与 `TerrainVisuals`（或无头合成 `NEWURBAN` 头信息表）。窗口加载时构建地形图集，CPU 拾取与 `Depth32Float` 渲染共用逐像素深度与投影；窗口需要正版 YR 素材，详见[入门配置](../manual/01-quickstart.md)。
- **跨线程快照**：`SessionHost` 经仿真单遍只读访问构造 `RenderFramePacket` 与 `UiBindingPacket`，关闭观察时零分配且不改变 `state_hash`。客户端侧栏与画布绘制、裁剪、命中共用量化后物理像素边界。
- **技能与武器边界**：实体以有序 `Abilities` 列表挂载技能；`SearchArea`、选择条件与连发参数归 `Ability`。武器目标选择继续使用只读空间查询，技能和生产通过共享操作账本处理充能、费用、连发和冷却；范围伤害通过 `SearchArea`、数值表达式及伤害效果组合。
- **操作暂停接口**：仿真命令 `SetOperationHold` 用 `house`、`operation` 和 `held` 指定操作暂停状态；Replay V60 使用命令标签 `17`，按同一顺序编码这三个字段。
- **确定性寻路与空间索引**：地面静态连通域、8×8 动态局部块修补、`SurfaceId` 表面与 4×4 惰性威胁图均由 `engine-sim` 按有界工作预算维护，4 worker 只读并行计算后按实体槽位顺序仲裁提交。
