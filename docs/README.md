# VERA Atomic 文档

[项目主页](../README.md) · [INI 说明书](manual/README.md) · [键名索引](manual/README.md#索引) · [工程约束](../AGENTS.md)

> **规则与回放格式** · 首个正式 Release 前只读写当前布局，按源码提交和内容指纹复验。

## 从这里开始

查秘密实验室与空袭的实际范围，请看 [M10 的 40 项核查表](milestones/m10-foundations-plan.md#closeout)。查询克隆、间谍和海战用例时，可先看[预设组合](manual/07-presets-cookbook.md#出厂派生设施交互与挂接)，再对照[分项验证记录](milestones/m10-foundations-plan.md#evidence)。

| 我想做什么 | 入口 |
| --- | --- |
| 配置单位、地图和局内界面 | [Mod 手册](manual/README.md) · [按键名查找](manual/README.md#索引) · [统一战区与地块混排](manual/02-entities-and-world.md#mixed-tiles) |
| 查某个对象能做什么 | [实战名录](reference/skirmish-pack-roster.md)（120 项基础用途、6 项前置用途）· [特殊作战的回归和边界](milestones/m10-foundations-plan.md#special-ops) · [原版参数与实测](reference/skirmish-pack-yr-parity.md) |
| 查和原版的差异 | [差异总表](reference/vera-base-differences.md) · 操作与画面、武器与弹道的专项审查仅在本地保留 · [差异如何排期](roadmap.md#gap-routing) |
| 找正在做的工作 | [M10-4 至 M10-11 实施与回归](milestones/m10-foundations-plan.md) · [M10 三大支柱与战略技能](milestones/m10-ability-plan.md) · [M10-3 空中与载荷](milestones/m10-3-plan.md) · [未完成工作](roadmap.md#pending) · [集中复测](roadmap.md#playtest-batch) |
| 了解引擎边界 | [规格](atomic-engine-spec.md) · [架构与数据流](reference/architecture.md) · [原语与仿真契约](reference/primitive-contracts.md) |

`manual/` 面向作者，按功能解释用法。`reference/` 维护当前行为、测试方法和机器可读的数据。`milestones/` 记录阶段方案和验收证据。后续工作的顺序统一见[路线图](roadmap.md#里程碑总览)。

## 编写 Mod

[M6-8a 三大支柱与运动策略](roadmap.md#pillar-policy) · [移动策略](manual/03-movement-and-map.md) · [技能与生产](manual/05-abilities-and-econ.md)

| 需求 | 说明书与示例 |
| --- | --- |
| 第一次运行、修改、重载 | [入门与配置文件](manual/01-quickstart.md) · [CnCNet 自选图](manual/01-quickstart.md#cncnet-自选图手测) · [沙盒地图](manual/01-quickstart.md#沙盒地图) |
| 添加单位、建筑和资源 | [对象与地图](manual/02-entities-and-world.md) · [速度和寻路](manual/03-movement-and-map.md) |
| 设置矿车容量、混采、续采范围与卸矿时间 | [采矿和卸货](manual/05-abilities-and-econ.md#采矿和卸货) · [YR-Core 预设](manual/07-presets-cookbook.md#yr-core) |
| 制作新机制 | [战斗与事件](manual/04-combat-and-status.md) · [技能与生产](manual/05-abilities-and-econ.md) · [应用实例](manual/07-presets-cookbook.md#应用实例) |
| 调整局内表现 | [外观与效果](manual/06-visuals-audio-ui.md) · [音效与 EVA](manual/audio.md) · [界面与操控](manual/interface.md) |
| 用 YR 风格 INI 改造遭遇战 | [离线编译器](manual/yr-compiler.md) · [新增单位](manual/yr-compiler.md#新增单位) |
| 制作遭遇战包 | [YR-Core](manual/07-presets-cookbook.md#yr-core) · [可编辑示例包](../crates/engine-client/scenarios/skirmish-pack/) · [启动器配置](reference/cncnet-and-testing.md#cncnet-客户端配置文件设置) |

## 测试与问题复现

- 运行[自动化测试](reference/cncnet-and-testing.md#test-flow)，区分无素材 CI、离屏渲染、正版素材与远端规模测试。
- 按[两分钟手测](reference/cncnet-and-testing.md#playtest)检查窗口操作。发生异常时按 `F9`，按[现场包说明](reference/cncnet-and-testing.md#bug-bundle)复现。

## 里程碑与验收

| 记录 | 主要内容 | 对照数据 |
| --- | --- | --- |
| [M6 遭遇战](milestones/m6-acceptance.md) | [建造与经济](milestones/m6-acceptance.md#m65h)、[F9 现场](milestones/m6-acceptance.md#field)、建筑动画与战术提示 | [实战配置](milestones/m6-acceptance.md#live-bindings) |
| [M7 局内反馈](milestones/m7-acceptance.md) | 选中、雷达、声音、侧栏与操控 | [侧栏与文字](reference/vera-base-differences.md#hud-ui) |
| [M8 三阵营](milestones/m8-acceptance.md) | 生产准入、战斗节拍、渲染和[动态 VXL](milestones/m8-acceptance.md#m8-vxl-gpu) | [登记](reference/m8-roster.csv) · [开放状态](reference/m8-access.csv) · [附属形态](reference/m8-forms.csv) |
| [M9 地图与通行](milestones/m9-plan.md) | 统一战区、覆盖物、桥隧、寻路与海军 | [逐图结果](reference/m9-map-audit.csv) · [零售素材](reference/m9-map-art.csv) |
| [M10-1 架构与实战](milestones/m10-1-acceptance.md) | 换装、悬浮和分段飞行 | [预设手册](manual/07-presets-cookbook.md) |
| [M10-2 经济与载员](milestones/m10-2-acceptance.md) | 仓储、驻军、运输、工具箱和扩展预设 | [驻军建筑](reference/m10-2-garrisons.csv) |
| [三大支柱与战略技能](milestones/m10-ability-plan.md) | 对象交接、技能结算、玩家授权、分玩家计时、按槽补充、分层选点、关联派发、跨帧回执与[技能按钮](manual/interface.md)、整队入场、侦察与伞降，六座战略设施、普通心控与永久接管已接入。右栏记录过载边界、多厂接管和连续帧证据 | [分批核验](milestones/m10-ability-acceptance.md) |
| [M10-3 执行与验收](milestones/m10-3-plan.md) | 运动、表面、直升机、舰载机与潜艇 | [A/B](reference/skirmish-pack-yr-parity.md#m10-3-ab) · [C](reference/skirmish-pack-yr-parity.md#m10-3-c1) · [D](reference/skirmish-pack-yr-parity.md#m10-3-d) · [C/D 验收](reference/skirmish-pack-yr-parity.md#m10-3-cd-check) |

## 文档维护约定

- 说明书按功能写作。先说明可观察的结果，分点列出键的用途、默认值和互斥条件，再写文件名及 INI 示例。示例使用行尾注释标明类型、单位或限制。实现路径与验收记录放在开发参考中。
- [示例测试](../crates/engine-schema/tests/movement_manual.rs)读取 `manual/` 中的 INI 代码块。独立规则在代码块前一行写 `<!-- ini:rules -->`。原稿节选写 `<!-- ini:source 相对路径 -->`，路径相对于说明书目录。节选须按原稿连续摘录，可以增补注释和空行。
- 静态编译、运行行为、离屏像素、规模实测与真人手测分别记录。历史结论保留对应构建及测试条件。
- 新文档登记到 Git 后运行 `pwsh -File ./.github/scripts/test.ps1 -Tier ci`。单独检查链接可运行 `pwsh -File ./.github/scripts/check-docs.ps1`。[离线检查](../.github/scripts/check-docs.ps1)覆盖相对路径及大小写、标题与显式锚点、源码行号、本机绝对路径和四份主文档的格式标识。它不访问外部网址。
