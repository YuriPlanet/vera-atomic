# VERA Atomic

[INI 说明书](docs/manual/README.md) · [按键名查找](docs/manual/README.md#索引) · [文档目录](docs/README.md) · [路线图](docs/roadmap.md)

VERA Atomic 是面向红警 Mod 作者的局内 RTS 引擎。用 INI 定义单位、技能、生产、AI 和界面，使用本机的《尤里的复仇》二进制素材。在外部 CnCNet 客户端中选图并启动遭遇战。

**Rust 2024** · Windows / Linux · [GPL-3.0-only](LICENSE) · 设计上限 32 个玩家槽、20,000 个同时存活的实体

> **规则与回放格式** · 首个正式 Release 前只读写当前布局，按源码提交和内容指纹复验。

## 当前进展

- 遭遇战包已接入步兵克隆、间谍渗透与被盗科技生产，海战增加缠绕、处决和解缠。实战准入与剩余限制见[对象名录](docs/reference/skirmish-pack-roster.md)。

- [M10-4 至 M10-11](docs/milestones/m10-foundations-plan.md) 的[逐项验收](docs/milestones/m10-foundations-plan.md#closeout)覆盖秘密实验室授权、失权退款、鲍里斯独立机群和实际生产入口。[实战名录](docs/reference/skirmish-pack-roster.md) 126 项均有生产入口，含 6 项前置用途。混乱、合力抹除、磁电牵引与既有经济和战斗机制的验证范围见[分项记录](docs/milestones/m10-foundations-plan.md#evidence)。
- [M10 三大支柱与战略技能](docs/milestones/m10-ability-plan.md)正在实施。已接入[多资源支付、首次生效锁费、玩家施法、按槽补充、分层选点、多选派发与单跳联动](docs/manual/05-abilities-and-econ.md)。[技能按钮](docs/manual/interface.md)可显示自身就绪数或预计可发动数。进度和待验项见[分批核验](docs/milestones/m10-ability-acceptance.md)。
- [M10-3 空中、载荷与跨层战斗](docs/milestones/m10-3-plan.md)已推进到 D 批。查[运动与地表](docs/reference/skirmish-pack-yr-parity.md#m10-3-ab)、[直升机与载位](docs/reference/skirmish-pack-yr-parity.md#m10-3-c1)、[舰载机与潜艇](docs/reference/skirmish-pack-yr-parity.md#m10-3-d)的落地范围。侦察机、美国伞兵和科技机场伞兵已接入[空援回归](docs/milestones/m10-ability-acceptance.md)。六座战略设施与四种普通心控对象已接入遭遇战。极限过载、双厂订单归属、控制环和天色叠加已有自动化回归。分项实测和剩余差异见[技能验收记录](docs/milestones/m10-ability-acceptance.md)，真人待验。
- [统一战区](docs/manual/02-entities-and-world.md#mixed-tiles)允许一张地图混排不同地块集。用[原生示例](crates/engine-client/scenarios/skirmish-pack/examples/mixed.amap)查看地块、地貌和对象外观如何分开配置。
- 查具体单位能做什么，读[实战名录](docs/reference/skirmish-pack-roster.md)。对照原版行为，读[差异总表](docs/reference/vera-base-differences.md)。[路线图](docs/roadmap.md#pending)单列未完成项和待复测场景。

## 开始使用

直接编辑 `skirmish-pack` 即可修改日常对局。使用 YR 风格 INI 时，先用[离线编译前端](docs/manual/yr-compiler.md)生成 Atomic 包。[技能与生产](docs/manual/05-abilities-and-econ.md)可以独立选择工时倍率、产物出口与混采策略。[运动器](docs/manual/03-movement-and-map.md)可设置制动下限、航点引导和落位搜索范围。

### 启动遭遇战

窗口客户端需要本机正版 YR 素材。从源码运行需要 Rust 工具链和 PowerShell 7。在仓库根目录执行以下命令，首次启动会构建 Release 客户端。

[三阵营遭遇战包](crates/engine-client/scenarios/skirmish-pack/) 包含可编辑的单位、经济、建造、作战和表现配置。按[启动器设置](docs/reference/cncnet-and-testing.md#cncnet-客户端配置文件设置)配置 CnCNet 后，将客户端与示例包同步到目标目录。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/sync-cncnet.ps1 -TargetDir '<CnCNet 客户端目录>'
```

默认同步仓库里的明文包。要安装自己生成的包，给同步命令加上 `-Pack '<生成包目录>'`。在 CnCNet 中选择地图进入遭遇战。当前支持 `-SPAWN` 启动。局外大厅、选图和房间由外部客户端提供，锁步联机列入 [M12](docs/roadmap.md#cncnet-l2)。

### 在沙盒中试验

`yr-sandbox` 用于隔离验证单项机制和自动回归。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

进入局内后，尝试[修改初始资金](docs/manual/01-quickstart.md#在沙盒中修改初始资金)。按 `Alt+F3` 查看事件，`Shift+F4` 显示路径和占格，`F5` 重新加载配置，`F9` 保存问题现场。可用 `./scripts/play.ps1 -Record` 录制并在退出后校验对局。

## 修改 Mod

| 要做的事 | 从这里开始 |
| --- | --- |
| 修改现有单位或建筑 | [对象属性](docs/manual/02-entities-and-world.md#对象属性) · [移动与寻路](docs/manual/03-movement-and-map.md) |
| 编写新的玩法 | [事件与效果](docs/manual/04-combat-and-status.md#事件条件与效果) · [生产与费用](docs/manual/05-abilities-and-econ.md#生产队列) |
| 调整矿车和精炼厂 | [采矿和卸货](docs/manual/05-abilities-and-econ.md#采矿和卸货) · [遭遇战包行为对照](docs/reference/skirmish-pack-yr-parity.md) |
| 复用红警风格的设置 | [YR-Core 规则库](docs/manual/07-presets-cookbook.md#yr-core) · [视觉预设](docs/manual/06-visuals-audio-ui.md#视觉预设) |
| 调整界面与音效 | [阵营布局](docs/manual/interface.md#阵营布局) · [音效与 EVA](docs/manual/audio.md) |
| 打包和分发 | [导出规则包](docs/manual/01-quickstart.md#导出规则包) · [Atomic Pack](docs/reference/cncnet-and-testing.md#atomic-pack) |

只想调整几项造价、速度或增加同类单位时，使用 [YR 风格 INI 编译器](docs/manual/yr-compiler.md)。[用 CnCNet 测试生成包](docs/manual/yr-compiler.md#在-cncnet-中测试)时给同步脚本加上 `-Pack`。`vera-yr` 将差异编译为独立明文包或保留公开绑定的 `runtime.vrules` 与配套配置。

## 开发和测试

[架构图与模块职责](docs/reference/architecture.md) · [引擎规格](docs/atomic-engine-spec.md) · [仿真与编码](docs/reference/primitive-contracts.md) · [贡献约定](AGENTS.md)

无头 CI 无需商业素材。它会检查工作区依赖、文档和 INI 示例，执行格式检查、Clippy、测试与回放验证。

```powershell
pwsh -File ./.github/scripts/test.ps1 -Tier ci
```

渲染、正版素材、远端规模与两分钟实机手测各有独立的[验证范围](docs/reference/cncnet-and-testing.md#test-flow)。引擎按 15 逻辑帧每秒计算，仿真使用定点数，画面与声音只读取仿真状态。

## 许可与素材

引擎源码采用 [GPL-3.0-only](LICENSE)。Mod 数据、美术和音频资产的权利归各自作者所有。请勿提交商业素材或本机路径。详见[资产解码来源](crates/engine-assets/NOTICE.md)、[法律声明](crates/engine-assets/LEGAL.md)和[地图代码来源](crates/engine-map/NOTICE.md)。
