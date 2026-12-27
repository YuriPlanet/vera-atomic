# VERA Atomic 文档

[项目主页](../README.md) · [手册与键名](manual/README.md#索引) · [规格](atomic-engine-spec.md) · [路线图](roadmap.md) · [工程约束](../AGENTS.md)

> **规则与回放格式** · 首个正式 Release 前只读写当前布局，按源码提交和内容指纹复验。

## 从这里开始

| 你的目标 | 建议阅读顺序 |
| --- | --- |
| 启动或排查一场对局 | [同步客户端](reference/cncnet-and-testing.md#cncnet-客户端配置文件设置) → [选择默认、全科技或扩展包](reference/cncnet-and-testing.md#pack-options) → [真人手测](reference/cncnet-and-testing.md#playtest) → [F9 复现](reference/cncnet-and-testing.md#bug-bundle) |
| 修改遭遇战 | [包内目录和生产链](../crates/engine-client/scenarios/skirmish-pack/README.md) → [INI 说明书](manual/README.md) → [三路等价验证](reference/cncnet-and-testing.md#rule-pack-tests) |
| 查一个对象的实际行为 | [实战名录](reference/skirmish-pack-roster.md#summary)查准入 → [参数对照](reference/skirmish-pack-yr-parity.md)查数值与条件 → [差异总表](reference/vera-base-differences.md)查未覆盖场景 |
| 修改引擎或审查设计 | [产品与架构约束](atomic-engine-spec.md) → [模块依赖与数据流](reference/architecture.md) → [帧顺序、预算与编码](reference/primitive-contracts.md) → [测试范围](reference/cncnet-and-testing.md#test-flow) |
| 查项目进度 | [里程碑总览](roadmap.md#里程碑总览) → [分项证据](#里程碑与验收) → [未完成工作](roadmap.md#pending) |

## 后续设计与实施顺序

| 当前需要判断的问题 | 设计与验收依据 |
| --- | --- |
| 玩家能看到、识破和控制什么 | [身份和交互回归](milestones/m10-completion-plan.md#identity-evidence) · [原生字段](manual/04-combat-and-status.md#observable-identity) · [原版地图触发如何迁移](reference/triggers-and-ai.md#map-import) |
| 默认遭遇战和自动化共用哪些输入 | [标准化 YR 主表与正式扩展](milestones/m10-completion-plan.md#sources) · [逐项核对](reference/yr-standard-coverage.csv) · [只读 MIX](manual/06-visuals-audio-ui.md#mix) · [首批实测](milestones/m10-completion-plan.md#a1-evidence) · [两种模式](milestones/m10-completion-plan.md#modes) · [六个首批场景](milestones/m10-completion-plan.md#first-six) · [对象与附属形态](milestones/m10-completion-plan.md#roster) |
| 核对 M10 一项行为是否已验证 | [身份与权限](milestones/m10-completion-plan.md#identity-evidence) · [触发器](milestones/m10-completion-plan.md#watch-evidence) · [单位与设施](milestones/m10-completion-plan.md#batch-d) · [武器](milestones/m10-completion-plan.md#batch-e) · [画面、侧栏与声音](milestones/m10-completion-plan.md#batch-f) · [联合验收与待验项](milestones/m10-completion-plan.md#batch-g) |
| M10 哪些依赖必须先验 | [七批 20 步](milestones/m10-completion-plan.md#steps) · [只读 MIX 挂载](milestones/m10-completion-plan.md#mix) · [两种对战模式](milestones/m10-completion-plan.md#modes) · [联合验收](milestones/m10-completion-plan.md#batch-g) |
| M10 之后还有哪些行为差异 | [M10.5 交接](roadmap.md#m10-5-gap) · [差异和复测条件](reference/vera-base-differences.md#priority-checks) · [冻结前已改项](reference/vera-base-differences.md#freeze-evidence) |
| 地图任务和 AI 如何共享能力 | [持续条件与回执](manual/04-combat-and-status.md#watch) · [桥头场景实测](milestones/m10-completion-plan.md#watch-evidence) · [M10-13 触发与权限](reference/triggers-and-ai.md#l3) · [M11 现代 AI](reference/triggers-and-ai.md#modern-ai) · [aimd.ini 四表](reference/triggers-and-ai.md#aimd) · [反核弹双队](reference/triggers-and-ai.md#anti-nuke) |
| 首发之前还有哪些依赖 | [M12 存档](roadmap.md#m12) → [M13 联机](roadmap.md#m13) → [M14 整包迁移](roadmap.md#m14) → [M15 统一复验](roadmap.md#m15) · [贯穿场景](roadmap.md#joint-scenario) · [编号对照](roadmap.md#renumber) |

计划中的接口在通过原生 INI 测试后才进入用法手册。下方的里程碑记录只说明当时已测的输入和输出。

## 编写 Mod

| 手册 | 常用入口 |
| --- | --- |
| [01 入门与配置文件](manual/01-quickstart.md) | [自动化场景](manual/01-quickstart.md#自动化场景) · [修改初始资金](manual/01-quickstart.md#修改初始资金) · [导出规则包](manual/01-quickstart.md#导出规则包) |
| [02 对象与世界](manual/02-entities-and-world.md) | [对象属性](manual/02-entities-and-world.md#对象属性) · [统一战区与地块混排](manual/02-entities-and-world.md#mixed-tiles) |
| [03 运动与地图](manual/03-movement-and-map.md) | 地面寻路、受控飞行、弹体、表面与通行 · [地图转换与排错](reference/cncnet-and-testing.md#map-conversion) |
| [04 战斗与状态](manual/04-combat-and-status.md) | [事件与效果](manual/04-combat-and-status.md#事件条件与效果)、目标、伤害与持续状态 |
| [05 技能与经济](manual/05-abilities-and-econ.md) | [生产队列](manual/05-abilities-and-econ.md#生产队列) · [订单撤销与来源关联](manual/05-abilities-and-econ.md#order-revoke) · [采矿和卸货](manual/05-abilities-and-econ.md#采矿和卸货) |
| [06 表现](manual/06-visuals-audio-ui.md) | [视觉预设](manual/06-visuals-audio-ui.md#视觉预设) · [音频与 EVA](manual/audio.md) · [界面与操控](manual/interface.md) |
| [07 预设与配方](manual/07-presets-cookbook.md) | [YR-Core](manual/07-presets-cookbook.md#yr-core) · [出厂与设施交互](manual/07-presets-cookbook.md#出厂派生设施交互与挂接) · [实验室授权](manual/07-presets-cookbook.md#lab-grant) |
| [YR 风格离线编译器](manual/yr-compiler.md) | [新增单位](manual/yr-compiler.md#新增单位) · [用 CnCNet 测试生成包](manual/yr-compiler.md#在-cncnet-中测试) |

## 测试与问题复现

[五档门禁](reference/cncnet-and-testing.md#test-flow)说明各档适用场合。复现报告应说明使用的输入和构建。配置能编译、运行行为符合断言、离屏像素正确、达到规模目标、真人操作通过是五种不同证据，不能相互替代。

| 查询数据 | 覆盖范围 |
| --- | --- |
| [原版注册参数](reference/m8-roster.csv) · [开放矩阵](reference/m8-access.csv) · [附属形态](reference/m8-forms.csv) | 按类别与注册名核对 125 项原版科技和 1 项扩展。另列 24 条宿主与派生关系，不能计作新增生产按钮。 |
| [地图普查](reference/m9-map-audit.csv) · [素材覆盖](reference/m9-map-art.csv) | 分别按地图、对象统计。档案出现次数、素材可读、开局装配与实际通行分别验证。 |
| [民用驻军建筑](reference/m10-2-garrisons.csv) | 逐模板核对地图出现、占地、容量、生命与窗口。 |

## 里程碑与验收

本表用于查找工作依据和当时的测试记录。当前优先级和待办统一见[路线图](roadmap.md#开发顺序)。

| 范围 | 设计、实测和待验边界 |
| --- | --- |
| [M0–M5 引擎基础](roadmap.md#m0) | [工作区职责](reference/architecture.md) · [原语契约](reference/primitive-contracts.md) · [寻路回归样本](../crates/engine-sim/tests/fixtures/pathfinding_parity/README.md) |
| [M6 遭遇战](milestones/m6-acceptance.md) | [建造与经济](milestones/m6-acceptance.md#m65h) · [F9 现场](milestones/m6-acceptance.md#field) · [实战表现绑定](milestones/m6-acceptance.md#live-bindings) |
| [M7 局内反馈](milestones/m7-acceptance.md) | 选择、雷达、操控、[侧栏](reference/vera-base-differences.md#hud-ui)与[音频](reference/vera-base-differences.md#audio) |
| [M8 三阵营](milestones/m8-acceptance.md) | [战斗与放行](milestones/m8-acceptance.md#m8-d) · [动态 VXL](milestones/m8-acceptance.md#m8-vxl-gpu) · [本地自动化](milestones/m8-acceptance.md#m8-f) |
| [M9 地图、通行与海军](milestones/m9-plan.md) | [地块混排](milestones/m9-plan.md#m9-1b) · [桥隧](milestones/m9-plan.md#m9-3) · [寻路与驾驶](milestones/m9-plan.md#m9-4) · [海军](milestones/m9-plan.md#m9-5) |
| [M10-1 原语审计](milestones/m10-1-acceptance.md) · [M10-2 经济与载员](milestones/m10-2-acceptance.md) | 换装、悬浮、分段飞行、仓储、驻军、运输与工具箱 |
| [M10-3 空中与跨层战斗](milestones/m10-3-plan.md) | [运动与命中面](reference/skirmish-pack-yr-parity.md#m10-3-ab) · [直升机](reference/skirmish-pack-yr-parity.md#m10-3-c1) · [舰载机与潜艇](reference/skirmish-pack-yr-parity.md#m10-3-d) |
| [M10 技能设计](milestones/m10-ability-plan.md) · [原生字段审计](milestones/m10-native-fields.md) | [分批核验](milestones/m10-ability-acceptance.md)覆盖操作结算、空援、六座战略设施、四种普通心控对象与连续帧反馈 |
| [M10-4 至 M10-11](milestones/m10-foundations-plan.md) | [40 项核查](milestones/m10-foundations-plan.md#closeout) · [实战回归](milestones/m10-foundations-plan.md#evidence) · [特种作战](milestones/m10-foundations-plan.md#special-ops) · [本地门禁](milestones/m10-foundations-plan.md#verification) |

## 文档维护约定

- 根目录 README 解释如何运行。本页负责导航。手册写作者操作，规格写不变量，参考页写参数、差异和复现方法。阶段记录保留测试输入、构建与结论，后续工作只在路线图排期。
- [示例测试](../crates/engine-schema/tests/movement_manual.rs)读取 `manual/` 下所有 Markdown 的 INI 代码块。可独立编译的原稿紧前一行标 `<!-- ini:rules -->`。原稿节选标 `<!-- ini:source 相对路径 -->`，上方最近的非空行链接到同一来源。路径相对于手册目录，节选按原稿连续摘录，可补注释和空行。
- 新文件先加入 Git 跟踪，再运行[文档检查](../.github/scripts/check-docs.ps1)。该脚本检查相对链接、大小写、锚点、源码行号、本机绝对路径与四份主文档的格式标识，不访问外部站点。手册有改动时还要核验 INI 示例。改动涉及字段清单或实战名录时，按[专项检查](reference/cncnet-and-testing.md#doc-tests)补跑对应测试。
