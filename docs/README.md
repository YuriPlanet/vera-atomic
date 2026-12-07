# VERA Atomic 文档总索引

应用外壳按 `engine-client/src/app/` 与 `src/window/` 分层：`app` 负责共享场景、回放、零售素材和 CnCNet 装配，`window` 只在同时启用 `app` 与 `window` 时编译。`vera-headless` 提供 `run`、`record`、`verify`、`bench`、`spawn` 五个动词，可仅启用 `app` 运行。当前格式保持 **Rules V32 / State Hash V44 / Replay V43**；两份黄金录像各 500 帧本机逐帧核验通过。窗口短帧与真实素材 GPU 定向检查不等同于实机手感或规模性能验收，双平台结果以最终 CI 为准。

> **基线与状态**：已验收历史基线为 **Rules V25 / State Hash V34 / Replay V32**，对应 M0–M4b 与 Locomotor V2。M4c-1 双平台规模回放已通过；#61、纯 INI 画布 #62 和[零升版修补 #63](https://github.com/YuriPlanet/vera-atomic/pull/63) 已合并，其基线为 **Rules V26 / State Hash V35 / Replay V33**。#64 的操作账本与实体位姿代码为 **Rules V26 / State Hash V36 / Replay V34**；四项本地门禁与双平台规模回放已通过，见 [#64 验收](https://github.com/YuriPlanet/vera-atomic/pull/64)。实机手感仍待复验；本批已进行[无头混战测量](roadmap.md#技能生命周期混战测量)。
>
> **总入口**：[工程约束合同](../AGENTS.md) · [项目概览与验证命令](../README.md)

生产是技能的真子集，队列和产物落位的特化建立在共享技能与操作账本之上；参见[技能](abilities.md)和[生产](production.md)。

[PR #66](https://github.com/YuriPlanet/vera-atomic/pull/66) 统一自由空间运动体，格式为 Rules V26 / State Hash V37 / Replay V35；Windows 与 Linux 六组 32 玩家、20,000 实体规模回放各 500 帧逐帧一致，并覆盖满世界变形。[规模验证](https://github.com/YuriPlanet/vera-atomic/actions/runs/47273683904) · [飞行与碰撞](projectile-flight.md)

[PR #67](https://github.com/YuriPlanet/vera-atomic/pull/67) 的代码格式为 Rules V27 / State Hash V38 / Replay V36；[双平台 CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278701085) 与 [双平台规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278703387) 已通过，规模回放覆盖 32 玩家、20,000 存活实体各配置 500 帧及双平台哈希比较。客户端已实现 `F` 拖线编队、`O` 锁阵、普通移动保持队形、地面波纹和最短弧朝向插值；客户端可执行程序无头测试 152 项通过、10 项忽略，两份既有 V36 录像各 500 帧逐帧一致，第 200 帧输入扰动产生分歧。格式保持 V27 / V38 / V36；实机窗口手感和 GPU 性能待测。[移动规则](rule-compiler.md#地形材料与移动) · [验收原稿](../crates/engine-sim/tests/pathfinding_feel.rs)

当前子格批次格式为 **Rules V32 / State Hash V44 / Replay V43**。`SubCellSlots` 可在实体或静态移动器上声明 1、3、5 个位置；实体显式配置优先，默认 1。仅同 House、同布局的实体可共享一格，显式单格 footprint 可共享，多格与蓝图占整格；普通实体的布局不随临时移动器覆盖变化。本机无头行为和录像回归已运行，[双平台规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769)已完成，窗口体验待实测。[规则语法](rule-compiler.md#地形材料与移动) · [验收记录](roadmap.md#当前基线与阶段总览) · [参考轨迹及差异](../crates/engine-sim/tests/fixtures/pathfinding_parity/README.md)

上一批寻路工作已合并：8×8 局部组件跟踪动态结构，静态地形断连可投影，动态封门不报告到达；路径任务稳定提交并在预算内回退完整搜索。[双平台无头对照](roadmap.md#寻路专题无头规模对照)不代表窗口体验或 GPU 性能。

实体同名标签可在编译期按全局和实体配置控制，规则、哈希与回放格式保持不变。[配置及回归范围](rule-compiler.md)

---

## 1. 宪章、总规格与路线图

| 文档 | 内容说明 |
| :--- | :--- |
| [工程约束合同](../AGENTS.md) | 终端零编程、纯局内边界、三大统一支柱、仿真确定性、文件/升版上限与评审合并铁律 |
| [总规格书与长期蓝图](atomic-engine-spec.md) | 项目初心与基本约定、三大统一支柱与务实工程权衡、8-Crate 拓扑、VERA20K 复用分层、CnCNet 边界与 10 大原子原语 |
| [开发路线图与验收状态](roadmap.md) | 当前基线总览、M0–M4b 与 Locomotor V2 已勾选项、M4c/M5/M6/V2 待办里程碑与实测记录 |
| [架构图纸](architecture.md) | 模块数据流图、Cargo 依赖边界矩阵、深度缓冲渲染与各运行阶段衔接 |

## 2. 原语契约与规则编译

| 文档 | 内容说明 |
| :--- | :--- |
| [原语接口契约](primitive-contracts.md) | 十类核心原语的所有权、阶段顺序、坐标交接、生命周期与跨线程表现边界 |
| [规则编译器说明](rule-compiler.md) | 分层 INI 与 `[#include]`、`@Preset` 宏与旧键展开、静态环检查、数值编码与地形材料/方向查询 |
| [主动技能](abilities.md) | 有地图的多段选点、费用模式、捕获组、取消退款与因果追踪 |
| [生产与经济](production.md) | 双模生产队列（`Scope=Entity` / `Scope=House`）、分期扣费与停表、`BuildSpeed` 与工厂数据链 |
| [容器、挂点与拓扑](topology.md) | 离散 `Container`、在图旋转 `Attachment`、蓝图占地、变形继承与归属控制 |
| [状态与预设组合](status.md) | 稀疏 `Status` 生命周期、修饰器栈、周期脉冲、同步伤害响应与状态预设回归 |

## 3. 战斗、弹道、移动与瓦片机制

| 文档 | 内容说明 |
| :--- | :--- |
| [自动武器与冷却预算](automatic-weapons.md) | 武器槽位选择、连射 `Burst`/`BurstDelay`、多格建筑测距、冷却计算与预算上限 |
| [伤害原语与数值表达式](damage-primitives.md) | 同步可改写伤害阶段、有界定点 `ValueExpr`、护甲继承查表与 `CasterHouse` 阵营归属 |
| [串联效果与同桶语义](effect-sequences.md) | `Set` 合并写入、`Sequence` 同帧分阶段提交、事件重命名回归与派生预算熔断 |
| [向量弹道、溅射与碰撞](projectile-flight.md) | 统一 3D 向量运动、三维冲量 `Eff_ApplyImpulse`、沿途地表/墙体碰撞、通用碾压与弹头溅射 |
| [瓦片信号与战斗回放](tile-effects.md) | 稀疏地格信号区（辐射/医疗）、周期刷新以及 500 帧战斗黄金录像契约 |
| [战术自治与可见性](tactical-autonomy.md) | 全玩家共享采集循环、地面散开与受击还击、隐形可见性与观察过滤、自动索敌护甲过滤 |
| [遭遇战底座契约](skirmish-foundation.md) | 分期生产、稀疏瓦片资源再生、`[ElevationModel]` 高地修正、矩形占地与可破坏占格实体 |

## 4. 局内体验、AI、表现与 CnCNet 适配

| 文档 | 内容说明 |
| :--- | :--- |
| [RTS 操控、落位与胜负](rts-controls.md) | 默认键表与 `--hotkeys` 覆盖、上下文指令、小地图、编组、巡逻与数据化胜负规则 |
| [局内 HUD 画布配置](ui-layout.md) | 纯 INI 画布节点、资源与官方预设、可编译示例及验收范围 |
| [沙盒局内侧栏配置](../crates/engine-client/scenarios/yr-sandbox/sidebar.ini) | 沙盒当前使用的 INI 侧栏 |
| [沙盒手测入口](manual-testing.md) | 启动、录像校验、场景与调试按键 |
| [Anytown 历史验收](anytown-skirmish.md) | 已退役场景的历史证据 |
| [数据驱动遭遇战 AI](skirmish-ai.md) | 指挥官 INI 语法、旧 `AIBasePlanningSide`/`TeamType`/`AIScript`/`AITrigger` 映射、双 AI 无头及零售整局验收 |
| [声明式音频与 EVA 调度](presentation-audio.md) | `.wav`/`audio.bag`/`audio.idx` 解码、并发上限、冷却优先级、EVA 队列及本地设备输出 |
| [扩展表现与地图实体](extended-effects.md) | 状态染色 `Paintball`、渐淡点光斑、有界 `VoxelAnim` 碎片、工具箱与可燃树木纯 INI 回归 |
| [CnCNet L1 本地场景启动](cncnet-l1.md) | 外部 CnCNet 启动器 `-SPAWN` / `spawn.ini` 适配契约、边界隔离与本地实测范围 |

## 5. 架构决策记录（ADR）

| 文档 | 内容说明 |
| :--- | :--- |
| [具名效果叶与多级引用](adr-named-effect-leaves.md) | 事件与自动武器复用具名 `Op` 叶效果、保留三锚点上下文与工作预算的决策记录 |
| [空间查询、筛选与冷却顺序](adr-search-filter-cooldown.md) | 分块空间索引、交互标签分桶 `IndexTag`、`SearchArea` 排序截断与零浪费冷却顺序 |

---

## 文档维护约定

- 每篇文档均须严格区分**静态编译通过**、**无头确定性回放验收**与**用户窗口手感 / 性能实测**三类证据边界。
- 严禁将 `LOCAL.md` 中的任何本机绝对路径或受版权保护的零售资产写入本目录任意文件。
