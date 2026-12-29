# VERA Atomic 文档

[项目主页](../README.md) · [手册与键名](manual/README.md#索引) · [规格](atomic-engine-spec.md) · [路线图](roadmap.md) · [工程约束](../AGENTS.md)

> **规则与回放格式** · 首个正式 Release 前只读写当前布局，按源码提交和内容指纹复验。

## 从这里开始

| 你的目标 | 建议阅读顺序 |
| --- | --- |
| 操控、显示和武器动画 | [局内操作](manual/08-interface-and-controls.md#鼠标操作) → [画面设置](manual/06-battlefield-visuals.md) → [M10.5 复核](milestones/m10-5-in-game.md) · [建筑动画与选框](milestones/m10-5-in-game.md#building-art) · [建筑锚点与占地](reference/skirmish-parameters.md#building-anchor) · [公开计时与图层](manual/06-battlefield-visuals.md#layer-public-timer) · [桥面选图](manual/06-battlefield-visuals.md#deck-visual) · [桥面断修与雾边](milestones/m10-5-in-game.md#bridge) · [沙滩通行与游泳](manual/03-movement-and-pathfinding.md#shore) · [动画清单、逐帧取样与实战记录](reference/testing-and-replays.md#animation-audit) |
| 启动或排查一场对局 | [同步客户端](reference/testing-and-replays.md#cncnet-客户端配置文件设置) → [选择默认、全科技或扩展包](reference/testing-and-replays.md#pack-options) → [真人手测](reference/testing-and-replays.md#playtest) → [F9 复现](reference/testing-and-replays.md#bug-bundle) |
| 修改遭遇战 | [包内目录与生产链](../crates/engine-client/scenarios/skirmish-pack/README.md) → [命名与回放对照](milestones/m10-5-in-game.md#pack) → [INI 说明书](manual/README.md) → [三路等价验证](reference/testing-and-replays.md#rule-pack-tests) |
| 查一个对象的实际行为 | [实战名录](reference/skirmish-roster.md#summary)查准入 → [参数对照](reference/skirmish-parameters.md)查数值与条件 → [差异总表](reference/skirmish-behavior-audit.md)查未覆盖场景 |
| 修改引擎或审查设计 | [产品与架构约束](atomic-engine-spec.md) → [模块依赖与数据流](reference/engine-architecture.md) → [帧顺序、预算与编码](reference/primitive-contracts.md) → [测试范围](reference/testing-and-replays.md#test-flow) |
| 查项目进度 | [里程碑总览](roadmap.md#里程碑总览) → [分项证据](#里程碑与验收) → [未完成工作](roadmap.md#pending) |

## 设计依据与实战范围

| 要核对的内容 | 唯一依据与复核入口 |
| --- | --- |
| 实战配置 | [标准化主表与正式扩展](milestones/m10-skirmish-acceptance.md#sources) · [扩展逐行判定](reference/yr-standard-coverage.csv) · [两种模式](milestones/m10-skirmish-acceptance.md#modes) |
| 原生接口 | [字段清单](reference/native-fields.md) · [运行语义](reference/primitive-contracts.md) · [触发与 AI](reference/triggers-and-ai.md) · [M11 自动电脑席位、本地观战、并行渲染、战术导入和整局验证](milestones/m11-ai.md) · [165 条战术实测](milestones/m11-ai.md#matrix) |
| 已实现的行为 | [身份与权限](milestones/m10-skirmish-acceptance.md#identity-evidence) · [跨帧任务](milestones/m10-skirmish-acceptance.md#watch-evidence) · [设施](milestones/m10-skirmish-acceptance.md#batch-d) · [武器](milestones/m10-skirmish-acceptance.md#batch-e) · [音画与交互](milestones/m10-skirmish-acceptance.md#batch-f) |
| 待办与发布 | [差异优先级](reference/skirmish-behavior-audit.md#priority-checks) · [阶段依赖](roadmap.md#开发顺序) · [联合场景](roadmap.md#joint-scenario) · [首发条件](roadmap.md#m15) |

## 编写 Mod

[INI 手册](manual/README.md)按任务组织，支持[按键名查询](manual/README.md#索引)。未通过原生 INI 验证的规划接口仅在设计文档中说明。

| 规则与对象 | 表现、预设与工具 |
| --- | --- |
| [01 入门与配置文件](manual/01-getting-started.md) | [06 单位外观与战场效果](manual/06-battlefield-visuals.md) |
| [02 单位、建筑与地图](manual/02-entities-and-world.md) | [07 音效与 EVA](manual/07-audio-and-eva.md) |
| [03 移动与寻路](manual/03-movement-and-pathfinding.md) | [08 界面与操控](manual/08-interface-and-controls.md) |
| [04 战斗与事件](manual/04-combat-and-events.md) | [09 预设与实例](manual/09-presets-and-examples.md) |
| [05 技能、生产与经济](manual/05-abilities-production-and-economy.md) · [受控出厂与计时](reference/exit-track.md) | [10 YR 风格 INI 编译器](manual/10-yr-compiler.md) |

## 测试与问题复现

[五档门禁](reference/testing-and-replays.md#test-flow)说明各档适用场合。复现报告应说明使用的输入和构建。配置能编译、运行行为符合断言、离屏像素正确、达到规模目标、真人操作通过是五种不同证据，不能相互替代。

| 查询数据 | 覆盖范围 |
| --- | --- |
| [原版注册参数](reference/unit-registry.csv) · [开放矩阵](reference/production-access.csv) · [附属形态](reference/unit-forms.csv) | 按类别与注册名核对 125 项原版科技和 1 项扩展。另列 24 条宿主与派生关系，不能计作新增生产按钮。 |
| [地图普查](reference/map-inventory.csv) · [素材覆盖](reference/map-assets.csv) | 分别按地图、对象统计。档案出现次数、素材可读、开局装配与实际通行分别验证。 |
| [民用驻军建筑](reference/garrison-buildings.csv) | 逐模板核对地图出现、占地、容量、生命与窗口。 |

## 里程碑与验收

本表用于查找工作依据和当时的测试记录。当前优先级和待办统一见[路线图](roadmap.md#开发顺序)。

| 范围 | 设计、实测和待验边界 |
| --- | --- |
| [M0–M5 引擎基础](roadmap.md#m0) | [工作区职责](reference/engine-architecture.md) · [原语契约](reference/primitive-contracts.md) · [寻路回归样本](../crates/engine-sim/tests/fixtures/pathfinding_parity/README.md) |
| [M6 遭遇战](milestones/m06-skirmish-acceptance.md) | [建造与经济](milestones/m06-skirmish-acceptance.md#m65h) · [F9 现场](milestones/m06-skirmish-acceptance.md#field) · [实战表现绑定](milestones/m06-skirmish-acceptance.md#live-bindings) |
| [M7 局内反馈](milestones/m07-interface-acceptance.md) | 选择、雷达、操控、[侧栏](reference/skirmish-behavior-audit.md#hud-ui)与[音频](reference/skirmish-behavior-audit.md#audio) |
| [M8 三阵营](milestones/m08-combat-acceptance.md) | [战斗与放行](milestones/m08-combat-acceptance.md#m8-d) · [动态 VXL](milestones/m08-combat-acceptance.md#m8-vxl-gpu) · [本地自动化](milestones/m08-combat-acceptance.md#m8-f) |
| [M9 地图、通行与海军](milestones/m09-map-and-naval-acceptance.md) | [地块混排](milestones/m09-map-and-naval-acceptance.md#m9-1b) · [桥隧](milestones/m09-map-and-naval-acceptance.md#m9-3) · [寻路与驾驶](milestones/m09-map-and-naval-acceptance.md#m9-4) · [海军](milestones/m09-map-and-naval-acceptance.md#m9-5) |
| [M10-1 原语审计](milestones/m10-01-architecture-acceptance.md) · [M10-2 经济与载员](milestones/m10-02-economy-and-garrisons-acceptance.md) | 换装、悬浮、分段飞行、仓储、驻军、运输与工具箱 |
| [M10-3 空中与跨层战斗](milestones/m10-03-movement-and-payload-design.md) | [运动与命中面](reference/skirmish-parameters.md#m10-3-ab) · [直升机](reference/skirmish-parameters.md#m10-3-c1) · [舰载机与潜艇](reference/skirmish-parameters.md#m10-3-d) |
| [M10 技能设计](milestones/m10-ability-design.md) · [原生字段审计](reference/native-fields.md) | [分批核验](milestones/m10-ability-acceptance.md)覆盖操作结算、空援、六座战略设施、四种普通心控对象与连续帧反馈 |
| [M10-4 至 M10-11](milestones/m10-04-11-combat-and-production-audit.md) | [40 项核查](milestones/m10-04-11-combat-and-production-audit.md#closeout) · [实战回归](milestones/m10-04-11-combat-and-production-audit.md#evidence) · [特种作战](milestones/m10-04-11-combat-and-production-audit.md#special-ops) · [本地门禁](milestones/m10-04-11-combat-and-production-audit.md#verification) |
| [M10 标准遭遇战](milestones/m10-skirmish-acceptance.md) | [分项记录](milestones/m10-skirmish-acceptance.md#steps)与[冻结范围](milestones/m10-skirmish-acceptance.md#g20) |

## 文档维护约定

- 根目录 README 解释如何运行。本页负责导航。手册写作者操作，规格写不变量，参考页写参数、差异和复现方法。阶段记录保留测试输入、构建与结论，后续工作只在路线图排期。
- [示例测试](../crates/engine-schema/tests/movement_manual.rs)读取 `manual/` 下所有 Markdown 的 INI 代码块。可独立编译的原稿紧前一行标 `<!-- ini:rules -->`。原稿节选标 `<!-- ini:source 相对路径 -->`，上方最近的非空行链接到同一来源。路径相对于手册目录，节选按原稿连续摘录，可补注释和空行。
- 新文件先加入 Git 跟踪，再运行[文档检查](../.github/scripts/check-docs.ps1)。该脚本检查相对链接、大小写、锚点、源码行号、本机绝对路径与四份主文档的格式标识，不访问外部站点。手册有改动时还要核验 INI 示例。改动涉及字段清单或实战名录时，按[专项检查](reference/testing-and-replays.md#doc-tests)补跑对应测试。
