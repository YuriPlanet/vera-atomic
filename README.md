# VERA Atomic

[文档目录](docs/README.md) · [Mod 手册](docs/manual/README.md) · [按键名查找](docs/manual/README.md#索引) · [实战名录](docs/reference/skirmish-roster.md) · [路线图](docs/roadmap.md)

VERA Atomic 是面向红警 Mod 作者的局内 RTS 引擎。用 INI 组合单位、技能、生产和局内表现，用本机的《尤里的复仇》素材运行。大厅、房间和选图由外部 CnCNet 客户端提供。

Rust 2024 · Windows / Linux · [GPL-3.0-only](LICENSE) · 15 逻辑帧/秒 · 单局上限 32 个玩家槽、20,000 个存活实体

> **规则与回放格式** · 首个正式 Release 前只读写当前布局，按源码提交和内容指纹复验。

## 开始使用

从仓库根目录运行命令。源码构建需要 Rust 工具链，脚本使用 PowerShell 7（`pwsh`）。进入窗口对局还需要正版 YR 素材。

### 启动遭遇战

在 Windows 上按[启动器设置](docs/reference/testing-and-replays.md#cncnet-客户端配置文件设置)配置 CnCNet。替换下方两个路径，运行同步脚本，再从同一终端启动客户端。这样启动器和游戏可以继承素材目录设置。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
$client = '<CnCNet 客户端目录>'
./scripts/sync-cncnet.ps1 -TargetDir $client
Start-Process -WorkingDirectory $client -FilePath (Join-Path $client 'YRLauncher.exe')
```

脚本构建 Release 客户端与地图转换器，默认同步[明文遭遇战包](crates/engine-client/scenarios/skirmish-pack/README.md)。进入遭遇战选图后，由启动器调用 `vera-client.exe -SPAWN`。需要测试全科技或可选玩法时，查看[同步选项](docs/reference/testing-and-replays.md#pack-options)。遇到异常可按 `F9` [保存现场](docs/reference/testing-and-replays.md#bug-bundle)。

### 在遭遇战包中试验

[修改三方场景的初始资金](docs/manual/01-getting-started.md#修改初始资金)，用 `./scripts/play.ps1` 启动。`Alt+F3` 查看事件，`Shift+F4` 显示路径与占格。正常对局和自动化共用一套规则。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

加 `-Record` 可录制并在退出后校验对局。无商业素材时，可直接运行下方无头验证。

## 当前进展

| 能做什么 | 使用范围 |
| --- | --- |
| 三阵营、十国开局 | [126 个生产条目](docs/reference/skirmish-roster.md#summary)含原版科技和扩展 HIND。按国家、房间与实际设施判定准入，特殊能力逐项说明。 |
| 地图与战斗 | [统一战区](docs/manual/02-entities-and-world.md#mixed-tiles)支持单图混排。桥隧、舰载机与跨层命中见[地图验收](docs/milestones/m09-map-and-naval-acceptance.md)和[空海战对照](docs/reference/skirmish-parameters.md#m10-3-ab)。 |
| 受控出厂 | [生产与出厂](docs/reference/exit-track.md)支持厂内生成、指定出口让行、按速度驶出或垂直升空。前门与顶棚跟随仿真状态。 |
| 高阶玩法 | [战略技能与控制](docs/milestones/m10-ability-acceptance.md)及[经济、渗透、实验室与空袭](docs/milestones/m10-04-11-combat-and-production-audit.md#closeout)有分项回归。已知差异见[差异总表](docs/reference/skirmish-behavior-audit.md)。 |
| 对局边界 | CnCNet 本地对局按电脑席位自动加载[原生命令脚本](docs/manual/05-abilities-production-and-economy.md#遭遇战-ai)。[真人与规模清单](docs/roadmap.md#playtest-batch)单列待验证的项目。 |

[M10 验收记录](docs/milestones/m10-skirmish-acceptance.md#g20)区分已测功能与待验场景。[M10.5](docs/milestones/m10-5-in-game.md) 更新局内操控、高清显示、弹窗、武器表现、[建筑动画与选框](docs/milestones/m10-5-in-game.md#building-art)、[超武开合](docs/manual/06-battlefield-visuals.md#layer-public-timer)、[桥面与雾边](docs/milestones/m10-5-in-game.md#bridge)和[两栖单位上岸](docs/manual/03-movement-and-pathfinding.md#shore)，按功能整理[预设与遭遇战包](crates/engine-client/scenarios/skirmish-pack/README.md)，逐项记录[实战差异](docs/reference/skirmish-behavior-audit.md#priority-checks)。[交火与建筑联验](docs/milestones/m10-5-in-game.md#integration)区分素材装配、事件触发、离屏画面与真人复核。[M11 原版配置 AI](docs/milestones/m11-ai.md) 在普通游玩和 CnCNet 单机房间中自动接管电脑席位。使用 `--watch` [观看电脑互打](docs/milestones/m11-ai.md#如何运行)。启动器速度 6 支持[仿真与渲染分别不限速](docs/milestones/m11-ai.md#throughput)。可离线导入四表，按受击来源和队形距离重组，区分驻守还击与主动索敌。提供[165 条候选的实战记录](docs/milestones/m11-ai.md#matrix)和基地车开局的有雾对战录像复验。存档、联机和传统 Mod 迁移依次安排在 M12–M14，首发条件见 [M15](docs/roadmap.md#m15)。

## 修改 Mod

| 任务 | 从这里开始 |
| --- | --- |
| 从现有单位追到生产者、武器、图像和声音 | [遭遇战包维护指南](crates/engine-client/scenarios/skirmish-pack/README.md) · [原版参数与包内实现](docs/reference/skirmish-parameters.md) |
| 配置单位、建筑和地形 | [对象属性](docs/manual/02-entities-and-world.md#对象属性) · [移动与寻路](docs/manual/03-movement-and-pathfinding.md) |
| 编写技能、经济和战斗规则 | [事件与效果](docs/manual/04-combat-and-events.md#事件条件与效果) · [技能与生产](docs/manual/05-abilities-production-and-economy.md) · [采矿和卸货](docs/manual/05-abilities-production-and-economy.md#采矿和卸货) |
| 修改局内表现 | [视觉预设](docs/manual/06-battlefield-visuals.md#视觉预设) · [跨战区建筑对位](docs/manual/06-battlefield-visuals.md#building-anchor) · [阵营布局](docs/manual/08-interface-and-controls.md#阵营布局) · [音效与 EVA](docs/manual/07-audio-and-eva.md) |
| 复用与分发 | [YR-Core 规则库](docs/manual/09-presets-and-examples.md#yr-core) · [导出规则包](docs/manual/01-getting-started.md#导出规则包) · [Atomic Pack](docs/reference/testing-and-replays.md#atomic-pack) |

日常修改直接编辑明文包。已有 YR 风格 INI 时，先核对[离线编译器支持的子集](docs/manual/10-yr-compiler.md)，再将其转换为 Atomic 包。运行时使用 Atomic 原生规则。

## 开发和测试

[架构与数据流](docs/reference/engine-architecture.md) · [引擎规格](docs/atomic-engine-spec.md) · [仿真与编码](docs/reference/primitive-contracts.md) · [工程约束](AGENTS.md)

```powershell
# 无需商业素材，先验证遭遇战包的三方场景
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- run --scenario skirmish-pack 10

# 完整的本地 CI，包含工作区、规则示例、测试与黄金回放
pwsh -File ./.github/scripts/test.ps1 -Tier ci
```

查找专项用例可运行 `pwsh -File ./.github/scripts/test.ps1 -Tier gpu,retail -List`。用 `-Filter` 选取具体用例。参数、零售素材、规模回放和手测要求见[测试流程](docs/reference/testing-and-replays.md#test-flow)。

## 许可与素材

引擎源码采用 [GPL-3.0-only](LICENSE)。Mod 数据、美术和音频资产的权利归各自作者所有。请勿提交商业素材或本机路径。详见[资产解码来源](crates/engine-assets/NOTICE.md)、[法律声明](crates/engine-assets/LEGAL.md)和[地图代码来源](crates/engine-map/NOTICE.md)。
