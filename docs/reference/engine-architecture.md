# 架构与数据流

[文档目录](../README.md) · [引擎规格](../atomic-engine-spec.md) · [运行契约](primitive-contracts.md) · [测试指南](testing-and-replays.md)

本页回答三个问题。规则和地图怎样进入对局？窗口可以读什么？改一个模块会影响哪些构建？下面两张图的箭头表示数据流向，编译依赖另见[工作区依赖表](#dependencies)。

## 从配置到画面

### 加载一场对局

`engine-schema` 在加载期完成规则编译。三条规则路径分别从独立输入开始，与地图和开局参数一起装配。`.vrules` 只分发规则，不能代替地图、启动参数或视听配置。

```mermaid
flowchart LR
    Text["明文 YR-Core 与宿主 INI"] --> Compile["展开预设、校验类型与引用"]
    Pack["PresetPack 与宿主 INI"] --> Compile
    Compile --> Rules["Rules 与可用绑定"]
    Runtime["RuntimeRules"] --> Read["校验容器与规则表"] --> Rules
    Legacy["旧地图与素材目录"] --> Convert["离线工具 vera-yr"]
    Convert --> Scene["原生 .vascene"]
    Scene --> Map["逻辑地图与初始对象"]
    Scene --> Tiles["地块外观引用"]
    Rules --> Init["场景装配与运行能力检查"]
    Map --> Init
    Setup["玩家、国家与房间选项"] --> Init
    Init --> Sim["engine-sim"]
    Tiles --> Window["窗口素材装配"]
```

- **规则**。`compile_ini` 与 `compile_layers` 使用同一编译流程。`PresetPack` 供宿主展开，`RuntimeRules` 可直接加载。需按名访问的符号在剥离前声明 `@PublicBinding=yes`。见[三路回归](testing-and-replays.md#rule-pack-tests)。
- **地图**。`vera-yr map` 负责旧图转换。原生场景缓存保留可重装的地格、对象来源与起点，玩家与模板绑定在实际启动时确定。逻辑地表与外观引用分开，见[统一战区](../manual/02-entities-and-world.md#mixed-tiles)。
- **素材**。`ArchiveSource` 按逻辑名从本地目录与 MIX 获取受限大小的数据。窗口加载 SHP、VXL、HVA、TMP、PAL、CSF 等素材。画面和声音的绑定失败不应改变仿真判定。见[包内目录](../../crates/engine-client/scenarios/skirmish-pack/README.md)。

按实际单位追踪依赖时，参见[从船厂到导弹的引用图](../../crates/engine-client/scenarios/skirmish-pack/README.md#dreadnought)。预设展开结果和对局行为由编译与运行测试确认。

### 推进与观察

```mermaid
flowchart TB
    Window["vera-client · 操控、HUD、渲染和音频"] -->|受检输入| Session
    Headless["vera-headless · 场景与复验"] --> Session
    Session["engine-client · SessionHost"] -->|本帧命令| Sim["engine-sim · 唯一世界写入者"]
    Sim -->|提交后只读观察| Session
    Session -->|按观察方投影| Packet["engine-render-proto · 地形、实体与界面快照"]
    Packet --> Window
    Visuals["visuals.ini、audio.ini、界面与素材"] --> Window
    Session -->|记录指令与逐帧哈希| Net["engine-net · 回放读写与校验"]
    Net -->|回放输入| Session
```

1. [会话宿主](../../crates/engine-client/src/session.rs)连接窗口、无头入口和同一套仿真。命令携带可验证的发令方与目标。暂停操作 `SetOperationHold` 传递玩家、操作身份和暂停值。
2. 仿真按[帧内阶段](primitive-contracts.md#step)提交。只读寻路可以分配给多个 worker，结果仍按确定顺序仲裁。单机记录与复验比较相同命令流上的每个逻辑帧。
3. [表现协议](../../crates/engine-render-proto/src/lib.rs)与[界面快照](../../crates/engine-render-proto/src/ui.rs)传递已授权的信息。视觉插值、音频时间、相机和残影只在客户端更新。观察开关不改写 `state_hash`。
4. 窗口使用硬件深度缓冲。地形拾取先逆投影再检查高度、表面与遮挡。界面绘制、裁剪与命中共用量化后的物理像素边界。

### 计划中的扩展边界

| 数据 | 产生与消费 | 必须保持的隔离 |
| --- | --- | --- |
| [M10 表现档案](../milestones/m10-skirmish-acceptance.md#mix) | `engine-assets` 读有界字节，`engine-client` 按声明装配候选来源并交给窗口和音频 | 地图转换与缓存校验使用原地图来源。表现 MIX 不能覆盖地图、规则或房间设置 |
| [M10 触发进度](triggers-and-ai.md#l3) | 仿真从实际提交产生位置、权限变化与操作结果。受信规则据此推进任务 | 同一实例只有一个状态所有者。显示通知不负责计次和发奖 |
| [M11 战术](triggers-and-ai.md#modern-ai) | 原生策略和离线导入结果共用指挥官、编组与普通玩家命令 | 电脑不持有世界查询权限，不能自行生成单位或提交费用 |
| [恢复与联机](../roadmap.md#joint-scenario) | M12 保留会话决策进度，M13 约定唯一 AI 发令端 | 录像只重放实际命令。重连不会重新执行已经兑现的动作 |

## 仿真源码组织

从[仿真入口](../../crates/engine-sim/src/lib.rs)按状态所有者查找。七个目录属于同一 crate，执行先后由帧调度定义。

| 目录 | 主要职责 |
| --- | --- |
| [core](../../crates/engine-sim/src/core/) | 帧推进、权威存储、状态哈希、身份与作用域 |
| [rules_eval](../../crates/engine-sim/src/rules_eval/) | 条件、筛选、修饰器、数值表达式与规则效果求值 |
| [events](../../crates/engine-sim/src/events/) | 事件收集、分发、写集仲裁与提交 |
| [abilities](../../crates/engine-sim/src/abilities/) | 技能、费用进度、充能、冷却与生产队列 |
| [motion](../../crates/engine-sim/src/motion/) | 地面寻路与连通块、表面链接、飞行与向量运动 |
| [combat](../../crates/engine-sim/src/combat/) | 武器选敌、伤害、状态、弹体与范围查询 |
| [world](../../crates/engine-sim/src/world/) | 占位拓扑、空间索引、瓦片、采集、视野与只读观察 |

<a id="dependencies"></a>

## 当前 Cargo 依赖边界

| 使用方 | 工作区内直接依赖 |
| --- | --- |
| [engine-math](../../crates/engine-math/Cargo.toml) | 无 |
| [engine-assets](../../crates/engine-assets/Cargo.toml) | 无 |
| [engine-schema](../../crates/engine-schema/Cargo.toml) | 无 |
| [engine-render-proto](../../crates/engine-render-proto/Cargo.toml) | 无 |
| [engine-map](../../crates/engine-map/Cargo.toml) | engine-assets |
| [engine-sim](../../crates/engine-sim/Cargo.toml) | engine-math、engine-schema、engine-map |
| [engine-net](../../crates/engine-net/Cargo.toml) | engine-sim、engine-map、engine-math、engine-schema |
| [engine-client](../../crates/engine-client/Cargo.toml) | 基础依赖 engine-math、engine-render-proto。`app` 再引入 engine-assets、engine-map、engine-net、engine-schema、engine-sim。 |

`app` 与 `window` 是独立的 Cargo 特性，默认同时启用。`vera-client` 需要二者，`vera-headless` 和 [vera-yr](../manual/10-yr-compiler.md) 仅需 `app`。`window` 引入 `wgpu`、`winit`、`pollster`、`bytemuck`、`cpal` 与 `png`。用下面的命令复查无头依赖，自动检查见[测试脚本](../../.github/scripts/test.ps1)。

```powershell
cargo tree --locked -p engine-client --no-default-features --features app --edges normal --prefix none
```

[工作区边界检查](../../.github/scripts/check-workspace.ps1) · [许可证](../../LICENSE) · [素材解码来源](../../crates/engine-assets/NOTICE.md) · [地图代码来源](../../crates/engine-map/NOTICE.md)
