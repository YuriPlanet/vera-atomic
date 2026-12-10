# VERA Atomic 文档总索引

> 规则与回放格式 · **Rules V43 / State Hash V56 / Replay V56 / .vrules V2 / VAMAP V2** · [项目概览](../README.md) · [工程约束](../AGENTS.md)

文档按**「Mod 创作者 INI 说明书」**、**「引擎开发与架构参考」**与**「路线图与历史归档」**三层组织；所有配置字段均经源码静态校验，验收记录严格区分**静态编译**、**无头回放 / 规模采样**与**用户窗口手感**三类证据边界。

文档以当前原生 INI、接口和格式为准。旧版产物的复验使用对应构建。 [当前版本合同](../AGENTS.md#仿真与确定性)

`scripts/play.ps1` 默认以 Release 启动 `yr-sandbox`，用于原语回归与单点实验。真人遭遇战手测通过 CnCNet 自选图，按两分钟清单验收，异常用 `F9` 导出现场包。 [双轨启动与五步清单](manual/01-quickstart.md#cncnet-自选图手测)

移动器的各模式 `Speed` 和 `MinSpeed` 使用相同刻度，地面转向使用 `ROT` 刻度。旧版 Atomic INI 与预设需按各自原刻度迁移。 [移动器刻度与迁移](manual/03-movement-and-map.md#locomotor-scales)

S3-0e 将搜索闭合策略与拥堵让格参数开放给地图和规则包作者。路线图记录同机等格速的 20,000 实体对照、地面车辆和子格移动回归。 [寻路配置](manual/03-movement-and-map.md) · [S3-0e 验收](roadmap.md#s3-0e-地面寻路与驾驶)

S3-0f 归并地面行进状态和步进逻辑，并在遭遇战示例包中用既有 INI 原语接入敌军步兵预散与接触碾压。 [S3-0f 验收](roadmap.md#s3-0f-地面寻路收尾)

S3-0g 的盟苏基础遭遇战包通过原生 INI 配置开局、建造、步坦生产、电力、采矿、油井和雷达。数值核对表记录原版注册、素材、单位换算及玩法差异。 [S3-0g 数值核对](reference/skirmish-pack-yr-parity.md)

S3-1a 在客户端增加水体色板动画、SHP 地表痕迹、地图灯光与静态覆盖物，并在零售地图投影中修正视觉过渡瓦片。 [S3-1a 验收范围](roadmap.md#s3-1a-地表与地图视觉) · [表现配置](manual/06-visuals-audio-ui.md#地表动画与痕迹)

S3-1b 核对战术区清屏、灯光、黑幕、建筑施工与侧栏素材，开放原生战斗特效绑定。 [S3-1b 参考与验收](roadmap.md#s3-1b-画面hud-与战斗特效)

---

## 1. Mod 创作者纯 INI 说明书（`docs/manual/`）

| 章节 | 内容覆盖 |
| :--- | :--- |
| [01 · 上手、沙盒与规则分层](manual/01-quickstart.md) | 沙盒与 CnCNet 双轨启动、两分钟手测、INI 分层与 `[#include]`、`F3`/`F4`/`F5`/`F9` 调试与排错 |
| [02 · 泛对象、组件、作用域与地图](manual/02-entities-and-world.md) | `[Entity]` 组件与 `AutoNameTag`、`[Tag]` 5 级与 `[Counter]` 4 级作用域、容器/挂点/蓝图/变形/归属、`TileResource`/`CellQuery`/`CellPlacement`、`scene.ini` |
| [03 · 移动器、寻路、桥梁与飞行](manual/03-movement-and-map.md) | `[Locomotor]` 地面与瞬移、`[Pathfinding]` 全参数表（含 S3-0 路径几何、编队与驾驶参数）、`SubCellSlots`、`NavClearance`、`[SurfaceSpan]`/`[SurfaceLink]` 桥梁隧道、威胁图、`PassageRules`、三维 `Flight`/`Ballistic` 与 `Eff_ApplyImpulse` |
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

- 每篇文档均须严格区分**静态编译通过**、**无头确定性回放 / 规模采样**与**用户窗口手感 / 性能实测**三类证据边界。
- 严禁将 `LOCAL.md` 中的任何本机绝对路径、反编译地址或受版权保护的零售资产写入受跟踪文件。
