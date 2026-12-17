# VERA Atomic 文档

[项目主页](../README.md) · [INI 说明书](manual/README.md) · [键名索引](manual/README.md#索引) · [工程约束](../AGENTS.md)

> **规则与回放格式** · **Rules V46 / State Hash V60 / Replay V60 / `.vrules` V3 / `VAMAP` V2**

[里程碑总览](roadmap.md#里程碑总览) · [未完成工作](roadmap.md#pending) · [旧编号对照](roadmap.md#renumber) · [M7 局内体验](roadmap.md#m7-client) · [M7 验收与差异](reference/m7-acceptance.md) · [M8 科技树与战斗反馈](roadmap.md#m8-world) · [M8 本地验收](reference/m8-acceptance.md) · [M9 统一战区与陆海通行](roadmap.md#m9-map) · [M10 高阶玩法](roadmap.md#m10) · [三阵营基础](roadmap.md#m8-tech) · [M11 单机闭环](roadmap.md#m11)

**[M9 完整实施与验收计划](reference/m9-plan.md)** · [选图自动转换与验收](reference/m9-plan.md#m9-1) · [逐图统计](reference/m9-map-audit.csv) · [六战区素材索引](reference/m9-map-art.csv) · [编写混排地图](manual/02-entities-and-world.md#mixed-tiles) · [M9-1b 验收与边界](reference/m9-plan.md#m9-1b) · [M9-2 地图生态与自动化证据](reference/m9-plan.md#m9-2) · [矿柱、墙与箱子样图](../crates/engine-client/scenarios/skirmish-pack/examples/ecology.amap) · [桥隧与断修](reference/m9-plan.md#m9-3) · [往返样图](../crates/engine-client/scenarios/skirmish-pack/examples/crossings.amap) · [M9-4 三级 Zone、前瞻与驾驶验收](reference/m9-plan.md#m9-4) · [M9-5 临岸造船、装卸与水线验收](reference/m9-plan.md#m9-5) · [遭遇战 INI 目录与修改入口](../crates/engine-client/scenarios/skirmish-pack/README.md)

## 当前实现与待复测项

[动态 VXL 与阴影](reference/m8-acceptance.md#m8-vxl-gpu)记录同一份 F9 输入的逐帧校验、GPU 与 CPU 像素对照、移动段耗时及复测限制。

M8 的[生产上限与落位要求](manual/02-entities-and-world.md)、[采集路线与宿主绑定](manual/05-abilities-and-econ.md)和[按钮说明](manual/06-visuals-audio-ui.md#生产按钮说明)可单独使用。实战接入状态见[开放矩阵](reference/m8-access.csv)与[兵种与能力全景文档](reference/skirmish-pack-roster.md)。

[M8 D 批次](reference/m8-acceptance.md#m8-d)串联[独立瞄准与协作](manual/04-combat-and-status.md#协作与来源占用)、[出口交接](manual/05-abilities-and-econ.md#product-handoff)、[欢呼与门层](manual/06-visuals-audio-ui.md#combat-feedback)和观察权限。 [E 批次](reference/m8-acceptance.md#m8-e)核对雾边、深度、战损、岸波、音频和 HUD。维修、变卖、手动断电共用[点选技能](reference/m8-acceptance.md#m8-e23-tools)。[本地收口](reference/m8-acceptance.md#m8-f)记录门禁、回放、20,000 实体对照及待验项。

[M6-6d 枪火与碎片](roadmap.md#m6-6d) · [逐项离屏核对](reference/skirmish-pack-visual-audit.md#m66d) · [命中位置、动画节拍与碎片配置](manual/06-visuals-audio-ui.md#动画与特效)

[M6-7c 指令与选中反馈](roadmap.md#m6-7c) · [名称、消息与 Pip 配置](manual/06-visuals-audio-ui.md#tactical-feedback) · [参考与验证边界](reference/skirmish-pack-visual-audit.md#m67c)

[M6-6c 表现对照](reference/skirmish-pack-visual-audit.md#m66c) · [SHP 生命周期与绑定](manual/06-visuals-audio-ui.md#shp-lifecycle) · [集中复测清单](roadmap.md#playtest-batch)

[M6-5h 核对表](reference/m6-5h-audit.md) · [现场复验与出厂时序](reference/m6-5h-field.md) · [遭遇战规则、资产与验收边界](reference/skirmish-pack-yr-parity.md) · [路线图](roadmap.md#m6-5h)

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
- 核对[遭遇战数值与规则](reference/skirmish-pack-yr-parity.md)、[画面、迷雾和 HUD](reference/skirmish-pack-visual-audit.md)，区分原版参考、当前行为和已验证范围。

## 开发参考

| 文档 | 适用问题 |
| --- | --- |
| [架构规格](atomic-engine-spec.md) | 引擎负责哪些功能，哪些由外部工具承担？ |
| [架构与数据流](reference/architecture.md) | 八个 crate 如何依赖，代码和状态分别放在哪里？ |
| [原语与仿真契约](reference/primitive-contracts.md) | 规则何时校验，事件如何排序，状态如何编码？ |
| [开发路线图](roadmap.md#里程碑总览) | 哪些已经交付，哪些还在规划或需要进一步验证？见[差异与排期](roadmap.md#gap-routing)。 |
| [遭遇战兵种、建筑与能力全景](reference/skirmish-pack-roster.md) | 当前基线（`ef7f70be` + 工作区）125 项原版单位/建筑、24 条衍生形态与中立设施的已接范围、缺口与原语就绪度 |
| [VERA Base 现有基线差异总表](reference/vera-base-differences.md) | M7 完成后对照 `vera-mod-base`，现存 HUD、表现、音频、运动器、玩法、来源归属（YR / Ares / VERA）与[三阵营生产条件](reference/vera-base-differences.md#tech-gaps)的总差异对照 |
| [KratosPP 能力对照](reference/kratospp-gap-analysis.md) | 哪些功能可以用现有 INI 组合，哪些还需底层支持？ |

## 历史验收记录

以下记录对应文中注明的构建和场景。当前配置请以[说明书](manual/README.md)和源码为准。

| 文档 | 内容说明 |
| :--- | :--- |
| [历史版本与规模验收归档](archive/release-history.md) | 历史格式基线、黄金录像哈希与 20,000 实体实测，含迷雾和自动索敌的双平台确定性、阶段耗时与线程对照 |
| [Anytown 历史对局档案](archive/anytown-skirmish.md) | 已退役 `anytown` / `classic-ai` 场景的历史验收记录与截图 |
| [SHP / VXL 渲染对照与离屏验收](archive/shp-vxl-render-comparison.md) | M5-P、M5-3B 与 M5-4B 的参考调用路径、沙盒固定机位、战争迷雾像素回归及 20,000 实体离屏实测 |

## 文档维护约定

- 说明书按功能写作。先说明可观察的结果，分点列出键的用途、默认值和互斥条件，再写文件名及 INI 示例。示例使用行尾注释标明类型、单位或限制。实现路径与验收记录放在开发参考中。
- [示例测试](../crates/engine-schema/tests/movement_manual.rs)读取 `manual/` 中的 INI 代码块。独立规则在代码块前一行写 `<!-- ini:rules -->`。原稿节选写 `<!-- ini:source 相对路径 -->`，路径相对于说明书目录。节选须按原稿连续摘录，可以增补注释和空行。
- 静态编译、运行行为、离屏像素、规模实测与真人手测分别记录。历史结论保留对应构建及测试条件。
- 新文档登记到 Git 后运行 `pwsh -File ./.github/scripts/test.ps1 -Tier ci`。单独检查链接可运行 `pwsh -File ./.github/scripts/check-docs.ps1`。[离线检查](../.github/scripts/check-docs.ps1)覆盖相对路径及大小写、标题与显式锚点、源码行号、本机绝对路径和四份主文档的格式标识。它不访问外部网址。
