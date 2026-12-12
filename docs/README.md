# VERA Atomic 文档总索引

> [M0–M9 里程碑](roadmap.md#里程碑总览) · [M6-3a 操作结算与类型校验](roadmap.md#m6-3a) · [M6-3b 测试分层](roadmap.md#m6-3b) · [M6-4 明文预设库与三路等价](roadmap.md#m6-4)

> **规则与回放格式** · **Rules V46 / State Hash V60 / Replay V60 / `.vrules` V3 / `VAMAP` V2** · [开发路线图](roadmap.md) · [项目概览](../README.md) · [工程约束](../AGENTS.md)

文档以当前原生 INI、接口和格式为准；历史产物使用对应提交构建复验。[当前版本合同](../AGENTS.md#仿真与确定性)

- `scripts/play.ps1` 默认以 Release 启动 `yr-sandbox`（原语回归与单点实验）；真人遭遇战手测通过 CnCNet `-SPAWN` 自选图按两分钟清单验收，异常用 `F9` 导出现场包。[双轨启动与手测](manual/01-quickstart.md#cncnet-自选图手测)
- 近期进展包括 [M6-5g 盟苏基础遭遇战](roadmap.md#m6-5g)、[M6-6a 地表](roadmap.md#m6-6a)、[M6-6b 战场表现与 HUD](roadmap.md#m6-6b)、[M6-7a 战术光标与集结反馈](roadmap.md#m6-7a) 和 [M6-7b 局内音频](roadmap.md#m6-7b)。详见[遭遇战数值核对](reference/skirmish-pack-yr-parity.md)。
- [yr-core 预设库和分发命令](manual/07-presets-cookbook.md#yr-core)已用于盟苏遭遇战。[三路运行测试](../crates/engine-client/tests/yr_core_equivalence.rs)随完整 CI 执行。后续规划为 [M6-8a 独立编译前端 v0](roadmap.md#m6-8a) 和[M6-8 全量离线迁移](roadmap.md#offline-migration)。客户端待办分为 [SHP 动画](roadmap.md#client-feedback) 和 [指令与 HUD 反馈](roadmap.md#m6-7c)。

---

## 1. Mod 创作者纯 INI 说明书（`docs/manual/`）

| 章节 | 内容覆盖 |
| :--- | :--- |
| [01 · 上手、沙盒与规则分层](manual/01-quickstart.md) | 沙盒与 CnCNet 双轨启动、两分钟手测、INI 分层与 `[#include]`、`F3`/`F4`/`F5`/`F9` 调试与排错 |
| [02 · 泛对象、组件、作用域与地图](manual/02-entities-and-world.md) | `[Entity]` 组件与 `AutoNameTag`、`[Tag]` 5 级与 `[Counter]` 4 级作用域、容器/挂点/蓝图/变形/归属、`TileResource`/`CellQuery`/`CellPlacement`、`scene.ini` |
| [03 · 移动器、寻路、桥梁与飞行](manual/03-movement-and-map.md) | `[Locomotor]` 地面与瞬移、`[Pathfinding]` 7 项常用策略与 21 项进阶参数、`Entity.SubCellSlots`、`NavClearance`、`[SurfaceSpan]`/`[SurfaceLink]` 桥梁隧道、威胁图、`PassageRules`、三维 `Flight`/`Ballistic` 与 `Eff_ApplyImpulse` |
| [04 · 战斗、伤害、状态与 ECA 全表](manual/04-combat-and-status.md) | `[Armor]`/`[Warhead]`/`[ElevationModel]`、`[Ability]`/`[SearchArea]`/`[Filter]`、8 步同步伤害管线、`[ValueExpr]`、`[Status]`、隐形反隐、`[TileEffect]` 与全部 `EventOp`/`ConditionOp`/`EffectOp` 速查表 |
| [05 · 泛技能、生产队列、经济与 AI](manual/05-abilities-and-econ.md) | `[Ability]`/`[CastStep]` 选点与研发、`[QueueManager]`（`Entity`/`House`）、`[DataLink]`（`Keep`/`Detach`/`Transfer`）、`RouteCycle` 采矿循环、胜负事件与 `[Commander]`/`[Order]` 遭遇战 AI |
| [06 · 视觉、音频 EVA、UI 画布与操控](manual/06-visuals-audio-ui.md) | 原生素材发现、步兵动作、建筑状态槽、独立 SHP 动画与持续粒子、状态染色、体素姿态与残骸、`audio.ini` / EVA、INI 画布与侧栏、RTS 默认键位 |
| [07 · `@Preset` 宏系统与配方手册](manual/07-presets-cookbook.md) | `@Preset`/`PresetSection`/`PresetBinding`/`PresetCompat` 语法、六大内置成品预设，以及雷达奖励/油井/工具箱/研发纯 INI 拼装范例 |

---

## 2. 引擎规格、路线图与开发参考（`docs/reference/`）

| 文档 | 内容说明 |
| :--- | :--- |
| [总规格书与长期蓝图](atomic-engine-spec.md) | 项目初心、三大统一支柱、务实工程权衡、8-Crate 架构、10 大原子原语与 12 条工程宪章 |
| [开发路线图与验收状态](roadmap.md) | 当前基线、M5-2/P/3/4 已完成验收、单机优先主线（V1 Schema 收口、`.vrules`、单机精磨/强 AI/存档与离线迁移）及延后的 CnCNet L2 联机与生态分发 |
| [架构图纸](reference/architecture.md) | 模块数据流图、Cargo 依赖矩阵、仿真 7 域组织与 `app`/`window` 边界 |
| [原语契约与内部运行机制](reference/primitive-contracts.md) | 编译与初始化门控、帧内阶段顺序、空间索引 ADR 契约、工作预算上限与编码契约 |
| [CnCNet 接入与五档测试指南](reference/cncnet-and-testing.md) | CnCNet L1 `-SPAWN` 与 Atomic Pack、`ci`/`gpu`/`retail`/`scale`/`playtest`、黄金录像与现场包复现 |
| [盟军与苏联遭遇战包数值核对](reference/skirmish-pack-yr-parity.md) | `skirmish-pack` 原版数值换算、局内表现接入状态与验收边界 |
| [KratosPP 能力对照备忘](reference/kratospp-gap-analysis.md) | 后期扩展能力差距对照与纯 INI `@Preset` / 元逻辑演进方向 |

---

## 3. 历史证据归档（`docs/archive/`）

| 文档 | 内容说明 |
| :--- | :--- |
| [历史版本与规模验收归档](archive/release-history.md) | 历史格式基线、黄金录像哈希与 20,000 实体实测，含迷雾和自动索敌的双平台确定性、阶段耗时与线程对照 |
| [Anytown 历史对局档案](archive/anytown-skirmish.md) | 已退役 `anytown` / `classic-ai` 场景的历史验收记录与截图 |
| [SHP / VXL 渲染对照与离屏验收](archive/shp-vxl-render-comparison.md) | M5-P、M5-3B 与 M5-4B 的参考调用路径、沙盒固定机位、战争迷雾像素回归及 20,000 实体离屏实测 |

---

## 文档维护约定

- [三层测试流程与五档入口](reference/cncnet-and-testing.md#test-flow)涵盖 PR、专项和阶段验收。文档与工作区检查支持 Windows PowerShell 5.1 及 PowerShell 7，统一测试入口使用 PowerShell 7。
- 在仓库根目录运行 `pwsh -NoProfile -File .github/scripts/check-docs.ps1`。该[离线检查](../.github/scripts/check-docs.ps1)也随 CI 执行，覆盖 Git 已跟踪 Markdown 的相对路径与大小写、标题和显式锚点、源码行号范围、常见本机绝对路径，以及四份主文档与源码格式版本的一致性。新文件先加入 Git。检查跳过外部网址，不验证性能或手测结论。
- 每篇文档均须严格区分**静态编译通过**、**无头确定性回放 / 规模采样**与**用户窗口手感 / 性能实测**三类证据边界。
- 严禁将 `LOCAL.md` 中的任何本机绝对路径、反编译地址或受版权保护的零售资产写入受跟踪文件。
