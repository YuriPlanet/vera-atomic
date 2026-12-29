# CnCNet 启动、测试与回放

[文档目录](../README.md) · [配置启动器](#cncnet-客户端配置文件设置) · [选包](#pack-options) · [地图排错](#map-conversion) · [自动化测试](#test-flow) · [文档校验](#doc-tests) · [手测](#playtest) · [F9 复现](#bug-bundle) · [三路等价](#rule-pack-tests)

从仓库根目录用 PowerShell 7（`pwsh`）运行脚本。Windows 上的目录联接测试也需要在 `PATH` 中找到 `pwsh`。示例中的尖括号表示本机参数。使用商业素材时复用本机正版安装。

## 1. 从 CnCNet 进入本地对局

大厅、房间列表、地图选择与战役菜单由外部 CnCNet 客户端负责。`engine-client/src/app/cncnet/` 解析启动器文件，再用 Atomic 规则与地图初始化仿真。

- L1 支持一名本地玩家与电脑对战，或本地观战者观看至少两家电脑互打。[M11 开局和观战](../milestones/m11-ai.md#如何运行)由包内原生席位表自动绑定。验证录像只读录制的命令。网络、战役和读档请求仍会得到诊断，存档见 [M12](../roadmap.md#m12)，同引擎锁步联机和观察权限见 [M13](../roadmap.md#cncnet-l2)。
- `spawn.ini` 的 `[Settings] Scenario` 默认为同目录的 `spawnmap.ini`。地图 `[Basic] MaxPlayer` 或 `MaxPlayers` 约束可用起点，缺省为八个。`RA2MD.INI` 提供窗口尺寸和三路音量。启动器显示的速度 6（最快）写入 `GameSpeed=0`，客户端不限速。写入值 1 到 6 依次为 60、30、20、15、12、10 TPS。显式 `--tps` 优先，`--tps max` 直接选择无限制。无限制档按 `FastForwardViewPercent` 自适应合帧。设为 100 可以逐步组装作对照，固定档始终逐步组装。仿真、表现事件和录像仍以相同的逻辑步推进。
- 本地观战使用 `--frames N --sample K` 可按每 K 个逻辑步采样，末段不足 K 步也会输出。区间 TPS 和 FPS 按墙钟时长计算。P50、P95、P99 是相邻成功提交的画面之间的时间，单位为微秒，跨段间隔归入后一个区间。每段保留累计命令数、拒单数、命令摘要和当前状态哈希。命令摘要只用于同一构建内对照。采样本身有开销。总计包含收尾和最后一幅在途画面，可能与分段合计略有出入。
- 本地 `-SPAWN` 可用 `--frames N` 限制逻辑步数，配合 `--record FILE` 保存该局。同一房间可用 `vera-headless battle` 复验，见[观战性能验收](../milestones/m11-ai.md#throughput)。退出日志的 `window_seconds` 从渲染器创建后开始计时，包含暂停和交互。`presented` 只统计成功提交的画面，`tps` 和 `fps` 分别为这段时间内的逻辑步和画面提交速率。

### CnCNet 客户端配置文件设置

在 Windows 上修改 CnCNet YR 客户端 `Resources/ClientDefinitions.ini` 的 `[Settings]` 部分。只修改下列键，保留其他设置。

```ini
[Settings]
GameExecutableNames=vera-client.exe
GameLauncherExecutableName=
ExtraCommandLineParams=
SettingsFile=RA2MD.INI
```

同步默认包后从同一终端启动。在遭遇战中选图，启动器写入 `spawn.ini` 和地图，调用 `vera-client.exe -SPAWN`。

```powershell
$env:VERA_ASSET_ROOT = '<正版 YR 素材目录>'
$client = '<已有 CnCNet 客户端目录>'
./scripts/sync-cncnet.ps1 -TargetDir $client
Start-Process -WorkingDirectory $client -FilePath (Join-Path $client 'YRLauncher.exe')
```

<a id="pack-options"></a>

### 选择默认包、全科技或专题扩展

[同步脚本](../../scripts/sync-cncnet.ps1)构建 Release，安装 `vera-client.exe`、`vera-yr.exe` 和 `atomic-pack/`。默认源为[明文遭遇战包](../../crates/engine-client/scenarios/skirmish-pack/README.md)。替换已有包时脚本会输出旧包的保留位置。自定义源用 `-Pack '<包目录>'`，目录须含 `skirmish.ini`，以及 `rules.ini` 或 `runtime.vrules`。

| 在同步命令后追加 | 用途 |
| --- | --- |
| 不加选项 | 标准十国。默认直接入账。再次从原始明文包同步即可撤掉测试选项。 |
| `-AllTech` | 选择美国并开启基地，改用三辆基地车的测试方。 |
| `-Profile Storage` | 仓储与交矿。 |
| `-Profile Drivers` | 驾驶员与载具交互。 |
| `-Profile Fence` | 可选围栏。 |
| `-Profile IFV` | 额外乘员和换装演示。 |
| `-Profile Extended` | 同时装配上述四个专题。可叠加 `-AllTech`。 |

[扩展装配](../../scripts/assemble-profile.ps1)在目标包的临时目录追加清单。`-Profile` 一次选择一项，需要独立明文源，遇到已有 `runtime.vrules` 或 `presets.vrules` 时拒绝装配。脚本额外构建 `vera-headless` 校验规则。`-AllTech` 需要独立源中的[测试映射](../../crates/engine-client/scenarios/skirmish-pack/testing/all-tech.ini)。

**全科技测试阵营**。美国槽位转为测试阵营 10，其他九国照常。建议选开阔出生点。每座建造厂提供自己的建筑，每座兵营、工厂或机场提供自己的生产线。跳过国家和前置研究条件，仍需实际生产者，保留资金、电力、工时、服务位及限额。不能用测试方替代十国准入测试。

### Atomic Pack

`-SPAWN` 优先读取显式 `--pack <目录>`，其次读取 `VERA_PACK`，再查可执行文件同目录和当前目录的 `atomic-pack/`。这些默认目录都不存在时，使用内置极简规则。

- [明文规则](../../crates/engine-client/scenarios/skirmish-pack/rules.ini)引入预设库与宿主。`presets.vrules` 挂载在独立宿主前。`runtime.vrules` 优先加载最终规则，不能再叠加地图内的 Atomic 规则。切回明文调试时移走分发用的 `runtime.vrules`。
- `[Skirmish] MoneyCounter` 指定接收 `Credits` 的 House 计数器。`[Side:索引]` 或 `[Side:Default]` 声明 `Base` 和 `Forces`。`Forces` 指向 `[StartGroup:名称]`，其 `Main` 和 `Reserve` 以生产技能及所需科技等级组成候选。产物和价格直接从生产定义读取。先安排全部玩家的基地，再按起点、地形、净空、实际占位和本次开局的子格预留放置部队。
- `[StartingForces]` 统一提供 `DefaultCredits`、`DefaultCount`、`BaseStartRadius`、`StartRadius`、`MaxRadius`、`ReserveDivisor` 和 `RetryLimit`。`UnitCount` 用来换算预算，最终人数取决于资格、造价与落点。`[Skirmish] Crates` 为随机投放缺省值。显式零资金、零部队和关闭投放均优先于缺省。
- `[RoomSwitches]` 将同盟、短局、盟友建造、基地、战略技能、基地车收起、多工程师与科技等级绑定到全局计数器。`GameMode=Battle` 或 `1` 允许结盟。`FreeForAll` 或 `2` 拒绝固定同队和局内结盟。`AlliesAllowed=no` 选择禁盟策略。详见[实战开局配置](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini)与[胜负规则](../manual/05-abilities-production-and-economy.md#胜负规则)。
- `[Retail]` 和 `RetailWall`、`RetailCrate`、`RetailTerrain`、`RetailStructure`、`RetailOwner` 映射沿用 `scene.ini` 的写法。`-SPAWN` 分配专用中立 House，未显式映射归属的建筑进入该 House。仅已映射的零售对象参与导入。
- `visuals.ini` 的 `[House:<颜色索引>]` 提供阵营色。`RA2MD.INI` 的 `SoundVolume`、`VoiceVolume`、`ScoreVolume` 分别控制效果音、EVA 和音乐。`audio.ini` 支持[播放列表和单曲入口](../manual/07-audio-and-eva.md)。
- 包内 `visuals.ini`、`audio.ini`、`sidebar.ini`、`ui-layout.ini`、`strings.ini` 和 `hotkeys.ini` 按存在情况加载，分别接受客户端 CLI 覆盖。视觉配置 `SelectedProfile=Auto` 按地图提供的素材标识选择 `AssetProfile`，可用 `FallbackProfile` 指定回落配置。`Palette=unit{ext}.pal` 使用选中 profile 的 `Extension` 展开单位色板文件名。
- 单独传 `--sidebar` 时使用能列出自定义面板的内置画布。自定义布局可同时显式传 `--ui-layout`，包内两份配置则自动配套加载。

原生包可在 `[Side:编号]` 将 `Base` 写成最多 32 项的基地列表。`BaseSpacing` 为基地之间及普通初始单位到基地的最小棋盘距离，默认 1，可取 1–32。`[SideAliases]` 用入口编号映射到具体阵营，必须两端均显式定义，不允许自引用或链式跳转。映射在房间参数读入后只执行一次，随后开局对象、规则、视角和回放使用同一阵营编号。

使用 YR 风格差异文件时，参阅[离线编译前端](../manual/10-yr-compiler.md)。分发规则时，参考[导出与三路验证](#rule-pack-tests)。

<a id="map-conversion"></a>

### 地图转换与排错

`sync-cncnet.ps1` 同步安装 `vera-client`、`vera-yr` 和 `atomic-pack`。旧地图仍在 CnCNet 中正常选择。窗口与无头端捕获同一份地图内容，首次开局将字节通过标准输入交给同目录的转换器，工具通过标准输出返回原生场景。无头调试需先同时构建两个程序。

```powershell
cargo build --locked -p engine-client --no-default-features --features app --bin vera-yr --bin vera-headless
$pack = 'crates/engine-client/scenarios/skirmish-pack'
$maps = 'target/maps'
# 单图或目录。目录只读取当前层的 .map、.mpr、.yrm 和 .amap
./target/debug/vera-yr map --input '<地图或目录>' --assets $env:VERA_ASSET_ROOT --pack $pack --output $maps
# 检查本机档案，保留逐图报告，任意失败时返回非零
./target/debug/vera-yr map --official --assets $env:VERA_ASSET_ROOT --pack $pack --output target/map-audit
```

- 普通转换输出 `<原文件名>.vascene`、逐图 `.report.json` 和批次 `index.json`。`--official` 只普查，另存 `terrain.json` 与 `overlay.json`。带包时使用默认单人房间预检，实际开局重新绑定房间。详细报告包含地图对象，不要提交原图或本地报告。
- 独立调试可将 `.vascene` 与测试用 `spawn.ini` 同放，并在 `Scenario` 指向该文件。使用相同的映射和已安装素材，无需旧地图和转换工具。原生场景含地块、表面、对象、起点和表现引用。仅 `map.vamap` 不能替代完整场景。
- [原生混排图与地图层](../manual/02-entities-and-world.md#mixed-tiles)复用同一转换器。原生文本以 `[AtomicMap]` 开始，允许前置空行和分号注释。独立 `.vascene` 已固化当时的地块选择。改变注册表、地图层或开发版场景布局后，从原始输入重新导出独立场景。
- 地图缓存目录可由 `VERA_MAP_CACHE` 指定。缺省使用本机应用缓存的 `VERA-Atomic/maps`。按输入字节、转换器二进制、`skirmish.ini`、`tiles.ini` 及同源地图层的内容摘要定位，再核对实际读取的档案内容和可选文件缺失状态。校验和错误、依赖改变或缺项出现时重转，装配成功才发布。转换器缺失或失败时直接报告。应用不会修改选中的地图、零售文件或房间配置。
- 旧图中的原版规则与脚本不会当作 Atomic 规则运行。未知对象、拒绝原因与单人探测范围见[地图普查](../milestones/m09-map-and-naval-acceptance.md#m9-1)。

### 无头查验命令

```powershell
# 合成夹具仅校验 spawn 解析与规则层提取（无地图地形包）
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- spawn inspect crates/engine-client/tests/fixtures/cncnet-l1

# 用同一包校验官方客户端生成的地图、规则与开局装配
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- spawn check '<客户端运行目录>' --pack crates/engine-client/scenarios/skirmish-pack
```

<a id="test-flow"></a>

## 2. 五档测试矩阵

`skirmish-pack` 同时提供实战配置与[自动化场景](../manual/01-getting-started.md#自动化场景)。专题覆盖层只在明确选择时加载。前四档自动化使用 [test.ps1](../../.github/scripts/test.ps1)，真人手测从 CnCNet 和实际规则包进入。

| 档位 | 触发条件 | 运行入口 | 验收职责 |
| :--- | :--- | :--- | :--- |
| **`ci`** | 本地大阶段收口，远端 PR 依变更分流 | `pwsh -File ./.github/scripts/test.ps1 -Tier ci` | 依赖白名单、1,000 行上限、仿真禁用项、格式、严格 Clippy、锁定测试、app-only 依赖图与黄金录像。无需商业素材和 GPU。 |
| **`gpu`** | 修改渲染、拾取、GPU 资源或画布时 | `pwsh -File ./.github/scripts/test.ps1 -Tier gpu` | 用硬件或软件 GPU 验证离屏深度、拾取、裁剪、光照、阴影与 sRGB，可用 `-IncludeFont` 加测字体。 |
| **`retail`** | 修改正版素材加载、地图投影或零售表现时 | 设置 `VERA_ASSET_ROOT` 后运行 `pwsh -File ./.github/scripts/test.ps1 -Tier retail` | 用正版素材与 GPU 校验地形、视觉与解码，包括 `skirmish-pack/scenario.map` 的合成与正版投影对照。 |
| **`scale`** | 规模热路径、调度或确定性策略变更 | 远端 [m2-scale.yml](../../.github/workflows/m2-scale.yml) | Release 无头程序复验 32 玩家、20,000 实体的哈希、性能及跨平台等价。 |
| **`playtest`** | 寻路、操控、渲染、UI、音频或玩法手感变更合入或阶段收口前 | CnCNet 自选正版地图，执行固定两分钟清单 | 核对真图、标题中的构建号、操控和手感、`Shift+F4` 读数以及异常现场采集。纯后端、Schema 和内部重构按其适用自动化门禁验收。 |

### 三层日常测试流程

**日常开发。** 按改动选择最小回归。用 `cargo test --locked -p engine-client --test yr_core_equivalence lab_production::` 验证三路实验室生产，或用 `cargo test --locked -p engine-sim --test projectiles` 跑弹体组。新集成用例放入对应 `tests/<专题>/` 并在 `main.rs` 声明模块。无需为每个文件创建一个可执行程序。

**L1 · PR 自动检查**

[变更分流](../../.github/scripts/ci-scope.ps1)与[工作流](../../.github/workflows/ci.yml)在 Windows 和 Linux 检查文档。仅修改 Markdown 时，手册或[原生字段表](native-fields.md)会在 Linux 加跑示例及字段检查，改[生产名录](skirmish-roster.md)还会用纯 `app` 核验生产入口。其他 PR、范围不明或推送到主分支时，双平台运行完整 `ci`，包括全仓测试、忽略用例归档、依赖隔离、遭遇战包 10 帧录制与复验和两套 500 帧录像。

**L2 · 本机专项**

只列用例无需零售素材。`retail` 实跑前须设置 `VERA_ASSET_ROOT`。`-Filter` 以区分大小写的完整测试路径子串匹配，逗号分隔的多个条件取并集，重叠匹配只跑一次。任一条件未命中都会中止，禁止过滤 `ci` 或 `scale`。

```powershell
pwsh -File ./.github/scripts/test.ps1 -Tier gpu,retail -List -Filter tactical
pwsh -File ./.github/scripts/test.ps1 -Tier gpu -Filter gpu_tactical_synthetic_pixels_and_rally_clip
pwsh -File ./.github/scripts/test.ps1 -Tier retail -Filter retail_boris_airstrike_sortie_frames,retail_secret_lab_capture
pwsh -File ./.github/scripts/test.ps1 -Tier ci,gpu,retail -IncludeFont
```

[自动发现](../../.github/scripts/ignored-tests.ps1)读取 Cargo 产物，用 `--list --ignored` 分类、用完整测试名精确执行。`gpu_`、`retail_`、`font_` 属于 `engine-client`。`scale_` 仅在 `engine-sim` 的 `topology_and_objects` 目标中运行。专项只构建客户端测试，Cargo 同时生成地图转换所需的 `vera-yr`。全仓检查在切换到纯 `app` 构建前核对全部归属。多档联跑只发现一次，字体只加测一次。

默认保留仿真、表现更新与所有像素断言。需要连续画面时，在运行相应专项前设置 `VERA_TEST_ARTIFACT_DIR`，结束后清除此变量。已有原尺寸截图可用 [HUD 像素诊断](../../scripts/diagnostics/compare-hud-pixels.ps1)。

<a id="animation-audit"></a>

**动画声明与实战观察**

设置 `VERA_ASSET_ROOT` 后，在 PowerShell 中为本次构建指定独立目录。以下命令保留默认遭遇战与自由交战的房间条件，使用同图混合地表核对实际经过的素材区域。两种房间均使用同一套战区素材声明。

```powershell
$audit = Join-Path (Get-Location) ("target/animation-audit/" + [guid]::NewGuid().ToString("N"))
$previous = $env:VERA_ANIMATION_AUDIT_DIR
try {
    $env:VERA_ANIMATION_AUDIT_DIR = $audit
    & ./.github/scripts/test.ps1 -Tier retail -Filter retail_animation_,retail_mixed_theater_geometry_and_regions,retail_displacement_,retail_battering_plays_one_ground_death
    & ./scripts/diagnostics/animation-audit.ps1 -Directory $audit -RequireClean
} finally {
    $env:VERA_ANIMATION_AUDIT_DIR = $previous
}
```

| 输出 | 可核对的内容 |
| --- | --- |
| `inventory.tsv` | 各套素材的主体、动作、图层、武器、样式和绑定。显式隐藏、可选缺件单列。缺少必需素材会在装载时报告错误。 |
| `samples.tsv` | 逐素材区域按主体、槽和动作调用正式帧解析器，记录合成朝向、步数、解析帧、完全透明帧、主体末帧钳制和无法跟随主体的短图层。仅直接索引能取到的阶段单列。 |
| `sample-profiles.tsv` | 每个素材区域的片段数、合成输入解析数、采样用时和帧缓存占用。该时间不含装载，不代表对局耗时。 |
| `witness-*.tsv` | 地图、房间、观察方、主体和动作的首次及最后采样帧、段数、最大间隔。事件、样式条件、透明帧与实际提交的精灵或片段各有标记。 |
| `summary.tsv`、`coverage.tsv` | 按实际访问的房间和素材区域汇总。未访问的区域只记一次 `InventoryOnly`。没有采样的声明保留为 `NoSample`，不能据此断言动作未触发或已正常播放。 |
| `unmatched.tsv`、`rejected.tsv` | 分别记录对不上声明的动作和预算拒绝。后者的 `Action` 列区分场景、光束、世界三角形、波面、光照贴片和未提交的世界精灵。`Instance` 列记录这次观察的数量，重复绘制会合并。 |

合成采样不能证明房间中实际触发过该动作。`samples.tsv` 不进入实战统计，也不能用来消除 `NoSample`。对 `FrameSync=Body` 图层，用选中主体的实际帧下标核对 `Frame` 行。短底图没有对应下标时记录 `Absent`，与必需素材缺失分开处理。

`-RequireClean` 检查两种房间和各声明区域都留下观察记录，并要求没有未匹配动作和拒绝记录。关闭该选项可以分析局部样本。各阶段的峰值用于定位预算瓶颈，不能相加推算屏内丢失的像素。离屏遮挡、玩家看到的持续时间和实际声音仍按各自用例复核。

**L3 · 阶段验收**

在 [M2 scale replay](../../.github/workflows/m2-scale.yml) 选择提交所在分支，或运行 `gh workflow run m2-scale.yml --ref (git branch --show-current) -f suite=standard`。工作流传入 Release 无头程序和空输出目录，按[同一清单](../../.github/scripts/scale-plan.ps1)生成并核对结果。

- `standard` 每平台 20 条 500 帧流。混战和迷雾各覆盖 1、4、8 worker 与观察开关，另在关闭观察时分别对比三种 worker 下的导出规则包，另测对象和子格。两套黄金录像各录制与复验三次，对照录像字节、对象录像和满世界变形末帧。
- `full` 每平台 34 条流。涉及调度、并行或专项压力时追加 8 条强制串行对照与 `mixed`、`burst`、`status`、`production`、`abilities`、`yielding`。
- 两档都先核对[固定 SHA-256](../../.github/baselines/scale-hashes.json) 和黄金夹具，再比较平台间的逐帧文件。仅在可解释的语义或编码变化后同步更新基线。涉及手感的变更还需以下真人手测。

<a id="doc-tests"></a>

### 文档与引用数据专项

以下命令便于定位文档问题。手册独立 INI 原稿参与编译，配置节选按来源逐行核对。名录、开放矩阵和原生字段也有测试读入，单跑链接检查无法发现内容漂移。

```powershell
pwsh -File ./.github/scripts/check-docs.ps1
pwsh -File ./.github/scripts/check-workspace.ps1
cargo test --locked -p engine-schema --test movement_manual
cargo test --locked -p engine-schema --lib native_host_field_inventory_covers_each_active_name_once
cargo test --locked -p engine-client --no-default-features --features app --test yr_core_equivalence pack_layout::
```

- [手册检查](../../crates/engine-schema/tests/movement_manual.rs) · [原生字段检查](../../crates/engine-schema/src/rule_compiler/schema.rs) · [实战名录检查](../../crates/engine-client/tests/yr_core_equivalence/pack_layout.rs)
- 运行 `python -B scripts/check-yr-roster.py '<原版 INI 所在目录>' --standard '<标准化八文件目录>'`。原版 `rulesmd.ini`、`artmd.ini`、`soundmd.ini` 用于核对[原始登记](unit-registry.csv)、[附属形态](unit-forms.csv)和引用。默认包的训练时间、建筑深度、选框、动画段和固定帧速使用[标准表与正式扩展](../milestones/m10-skirmish-acceptance.md#sources)。检查器还逐个反查建筑动画槽，分别核对完好和受损主体。除[已记录的三项素材缺口](../milestones/m10-5-in-game.md#building-art)外，缺少绑定即报错。省略 `--standard` 会按零售原表严格比较，已知差异会报错。`--print-matrix` 与 `--print-forms` 只输出登记。`python -B scripts/diagnostics/test_yr_roster.py` 可在无游戏文件时测试检查器。

<a id="playtest"></a>

### 两分钟 `playtest`

先按[启动步骤](#cncnet-客户端配置文件设置)进入对局，建议设置 `UnitCount` 至少为 3。记录地图、实际素材集、构建哈希、手测结果和现场包验证情况。

1. 选正版地图开局，核对地形、矿、树、单位与建筑色板，以及窗口标题中的构建 git 短哈希。
2. 选中单车下达斜向移动，再用连续转向观察 S 弯、起步与停车。
3. 框选多车，分别点空地和建筑旁集结，观察绕行、队形及是否重叠占格。
4. 让单位开火，部署基地车并从侧栏建造一辆本阵营可用的坦克。按 `Shift+F4` 核对路径、弧线、目标格和局部占格。
5. 发现异常时立即按 `F9`，记下 HUD 给出的目录与触发步骤，按[现场包说明](#bug-bundle)复验。动画或闪烁另留连续帧。

`Shift+F4` 默认关闭。青色表示当前路径，绿色表示转弯弧线，黄色标出目标格，红色和橙色标出附近已占用或预约的格子。

复测地面运动时可使用正版地图 `(2) The Alamo` 和 `GameSpeed=2`。记录窗口标题的构建短哈希与地图素材集。用五辆坦克排纵队通过窄道，再让步兵与坦克混编经过同一路段。行进中为一辆车重下相邻格指令，随后让车辆上下坡并观察折角、车体姿态和阴影。需要定位时用 `Shift+F4` 查看预约格和路径，发现异常时按 `F9` 保存现场包。

<a id="bug-bundle"></a>

### `F9` 现场包和无头复现

窗口会话默认从开局在内存记录。显示设置的后台录像开关在下局生效，玩家和观战共用。个人 `display.ini` 的 `[Display] BackgroundRecording=yes|no` 覆盖布局默认值。单次可用 `--no-record` 禁用或 `--record FILE` 强制保存，两者互斥。关闭时不创建录像工作线程，无法追溯导出。首次仿真步进后按 `F9` 保存当前帧现场，随后可以继续操作。目录名包含 UTC 时间和帧号。可用 `VERA_BUG_DIR` 指定输出位置，默认写到工作区 `target/bug-reports/` 或启动目录的 `bug-reports/`。回放的上限为 100 万帧和 64 MiB。达到上限后游戏继续，`F9` 会提示无法提供覆盖当前帧的录像。录制每帧校验状态连续性，窗口持续录制在 20,000 实体下的额外耗时尚无专项实测。

| 文件 | 内容 |
| :--- | :--- |
| `screenshot.png` | 当前局内画面。大窗口截图会等比缩小，截图失败时 HUD 和 `state.json` 会记录原因，仍可复验录像。 |
| `session.vareplay` | 截至现场帧的回放 |
| `runtime.vrules` | 当前已编译规则 |
| `map.vamap` | 无头复验所需的 VAMAP 投影地图，保存有效坡码与高度 |
| `spawn.ini`、`spawnmap.ini` | CnCNet 模式下启动时读到的原始字节 |
| `state.json` | 构建哈希、帧号、状态哈希、规则与地图指纹、镜头与选中单位的移动和占格读数 |

先在本机复验。公开报告只写必要的复现步骤、构建、帧号、首差或错误信息。`spawn.ini` 可能含玩家名，原图及图像素材有分发限制。不要把原始现场包、本机路径或个人信息提交到仓库。

```powershell
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify --bundle '<现场包目录>'
```

该命令读取目录中的 `runtime.vrules`、`session.vareplay` 和投影地图，独立校验每一帧的状态哈希。原始 `spawnmap.ini` 可用于检查当时的 CnCNet 地图输入。历史现场使用 `state.json` 所列 Git 提交对应的录制构建复验。

### 统一环境变量

| 变量 | 用途 |
| --- | --- |
| `VERA_ASSET_ROOT` | 本机正版素材绝对目录，供窗口及 `retail` 使用。 |
| `VERA_PACK` | 未显式传 `--pack` 时选择包。 |
| `VERA_MAP_CACHE` | 地图转换缓存目录。 |
| `VERA_BUG_DIR` | `F9` 现场包目录。 |
| `VERA_TEST_ARTIFACT_DIR` | GPU 和零售截图、日志输出根目录。`ci` 脚本会临时移除此变量。 |
| `VERA_UPDATE_GOLDEN` | 仅在明确更新黄金基准时设为 `1`，复验前移除。 |

## 3. 黄金录像验证与基准更新流程

常规 `ci` 独立录制并复验两套 500 帧录像。当前[移动](../../crates/engine-client/tests/fixtures/movement-lifecycle-hashes.txt)与[战斗](../../crates/engine-client/tests/fixtures/combat-hashes.txt)的末帧分别为 `4f569db827af42ef` 和 `1cc22281f0f3d31f`。测试还检查第 200 帧输入扰动的首差。规则指纹变动与实际行为差异分别说明，示例见[J38 复核](../milestones/m10-04-11-combat-and-production-audit.md#verification)。

**普通验证不设置更新开关。** 只有规则编码或仿真语义变化经过解释，才在原场景上运行下列更新流程。检查逐帧差异后再执行完整 `ci`。规模摘要和黄金录像是独立检查项。

```powershell
try {
    $env:VERA_UPDATE_GOLDEN = '1'
    cargo test --locked -p engine-client --no-default-features --features app --lib first_changed_frame_200
    if ($LASTEXITCODE -ne 0) { throw '更新黄金基准失败' }
} finally {
    Remove-Item Env:VERA_UPDATE_GOLDEN -ErrorAction SilentlyContinue
}
cargo test --locked -p engine-client --no-default-features --features app --lib first_changed_frame_200
```

<a id="rule-pack-tests"></a>

## 4. 规则包验证

[导出规则包](../manual/01-getting-started.md#导出规则包) · [分发预设库](../manual/09-presets-and-examples.md#分发自己的预设库)

### 遭遇战的三个独立输入

[yr_core_equivalence](../../crates/engine-client/tests/yr_core_equivalence.rs)分别从明文 `rules.ini`、`PresetPack` 加宿主、独立导出的 `RuntimeRules` 装配。主对照使用相同命令流逐帧比较状态，包含工程师进场、满载交货和雷达供电切换，帧数以实际输入及运行输出为准。经济、科技、授权、空援和其他真实入口另有专项。不要把总用例数量、单条流帧数与黄金录像帧数混用。

```powershell
cargo test --locked -p engine-client --test yr_core_equivalence
```

导出分发用规则时将产物写到源码包外，在部署副本中命名为 `runtime.vrules`，与 `skirmish.ini` 和原生表现文件同放。外部引用的符号用 `@PublicBinding=yes` 显式发布。独立明文库和仅宿主目录的用法见 [YR-Core](../manual/09-presets-and-examples.md#yr-core)。

```powershell
$pack = 'crates/engine-client/scenarios/skirmish-pack'
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- export skirmish $pack target/skirmish.vrules
```

### 通用规则包夹具

[自动回归](../../crates/engine-client/tests/pack_rules/vrules_equivalence.rs)分别从明文库直接挂载 Mod、从磁盘读取 `PresetPack` 再挂载同一 Mod，以及从磁盘直接加载 `RuntimeRules`。两种地图布置各运行 500 帧，逐帧比较完整 `RenderFramePacket` 和 `state_hash`，并比较当前规则字节及指纹；用例还断言实体预设的计数器与出生事件、运动器移动、技能开火和伤害表现实际发生。额外的 `--strip-all` 等价路径使用已知数值 ID 启动，验证无符号运行。

测试同时检查包内不含库源路径、注释或私有模板名，完全剥离的包不含规则节名称；作者缺失、越界和类型错误的参数诊断指向 Mod 中对应行。库模板中表达式引用私有生成名称时，使用示例中的 `@Private(...)`；Mod 中需要供外部配置引用的规则节使用 `@PublicBinding=yes` 发布名称。默认 `RuntimeRules` 保留已发布绑定；完全剥离后不再提供这些名称，依赖名称组装场景的入口需要默认模式。另有回归验证内置护盾 `Ensure=yes` 自动生成的 `StatusBar_Blue` 在三路加载后仍可由 `[Meter:StatusBar_Blue]` 绑定并显示实际计数。

### 远端规模验证

规模工具支持向 `mixed-combat-off/on`、`fog-1/4` 和 `m54-{mixed|fog}-{1|4|8}-{off|on}[-serial]` 注入带公开绑定的运行规则包。缩小规模的混战和雾战已比较原始规则与包加载的每帧哈希；32 玩家、20,000 实体的性能和跨平台结果仍按远端规模验收记录。

规模矩阵需要按名称绑定它所用的实体、技能和计数器，`export scale` 仅导出这些绑定，不接受 `--strip-all`；不带绑定的运行规则包无法用于该入口。

仅在远端规模任务中使用以下命令对指定配置导出和回读规则。

```powershell
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- export scale m54-mixed-1-off target/m54.vrules
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- bench m2-scale m54-mixed-1-off target/m54-hashes.txt --rules target/m54.vrules
```
