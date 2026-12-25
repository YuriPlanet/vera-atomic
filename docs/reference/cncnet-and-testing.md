# CnCNet 接入契约与五档测试指南

[文档目录](../README.md) · [安装与配置](#cncnet-客户端配置文件设置) · [测试分层](#test-flow) · [两分钟手测](#playtest) · [复现问题](#bug-bundle) · [规则包](#rule-pack-tests)

本文说明如何从外部启动器进入对局，以及如何分别验证规则、画面和真人操作。

---

## 1. CnCNet L1 本地启动适配

L2 联机在单机主线完成后接入。 [联机路线图](../roadmap.md#cncnet-l2)

大厅、房间列表、地图选择与战役菜单由外部 CnCNet 客户端负责。`engine-client/src/app/cncnet/` 解析启动器文件，再用 Atomic 规则与地图初始化仿真。

- L1 接受一个本地人类玩家及可以作为敌方靶子的电脑槽位。网络、战役、观察者和读档请求会得到显式诊断。
- `spawn.ini` 的 `[Settings] Scenario` 默认为同目录的 `spawnmap.ini`。地图 `[Basic] MaxPlayer` 或 `MaxPlayers` 约束可用起点，缺省为八个。`RA2MD.INI` 提供窗口尺寸和三路音量。`GameSpeed=0..1/2/3/4/5/6` 对应客户端 60/30/20/15/12/10 TPS，显式 `--tps` 优先。遇敌逻辑和录像仍以相同的逻辑步推进。
- `VERA_ASSET_ROOT` 指向本机正版 YR 素材目录。需要商业素材的验收复用现有安装。

### CnCNet 客户端配置文件设置

先运行 `./scripts/sync-cncnet.ps1 -TargetDir '<CnCNet 客户端目录>'`。脚本构建 Release，将可执行文件和示例包同步为 `vera-client.exe` 和 `atomic-pack/`。可传 `-Pack '<包目录>'` 部署自己的包。使用 YR 风格差异文件时，见[编译并启动遭遇战包](../manual/yr-compiler.md#在-cncnet-中测试)。若目标已有 `atomic-pack/`，脚本会保留其备份并输出路径。

**全科技测试阵营**。给上面的同步命令追加 `-AllTech`，在 CnCNet 选择美国并启用基地。脚本只把[测试映射](../../crates/engine-client/scenarios/skirmish-pack/testing/all-tech.ini)追加到目标包的清单，美国槽位转为测试阵营 10，其他九国照常。开局有三辆不同的基地车，建议选开阔出生点。每座建造厂提供自己的建筑，每座兵营、工厂或机场提供自己的生产线。测试阵营跳过国家和前置研究条件，仍需实际生产者，保留资金、电力、工时、服务位、正限额及未开放提示。再次同步时省略 `-AllTech` 恢复十国普通对局。该选项不编辑启动器或用户的原版配置。

原生包可在 `[Side:编号]` 将 `Base` 写成最多 32 项的基地列表。`BaseSpacing` 为基地之间及普通初始单位到基地的最小棋盘距离，默认 1，可取 1–32。`[SideAliases]` 用入口编号映射到具体阵营，必须两端均显式定义，不允许自引用或链式跳转。映射在房间参数读入后只执行一次，随后开局对象、规则、视角和回放使用同一阵营编号。

将官方 CnCNet YR 客户端目录的 `Resources/ClientDefinitions.ini` 中 `[Settings]` 改为以下启动配置。客户端从 Skirmish 生成 `spawn.ini` 和地图，并直接启动 `vera-client.exe -SPAWN`。

```ini
[Settings]
GameExecutableNames=vera-client.exe
GameLauncherExecutableName=
ExtraCommandLineParams=
SettingsFile=RA2MD.INI
```

### Atomic Pack

`-SPAWN` 优先读取显式 `--pack <目录>`，其次读取 `VERA_PACK`，再查可执行文件同目录和当前目录的 `atomic-pack/`。这些默认目录都不存在时，使用内置极简规则。

- 使用 `runtime.vrules` 加载 V1-2 编译规则。使用 `rules.ini` 时，地图内由规则编译器识别的 `[Kind:Name]` Atomic 节可以覆盖包内配置。`.vrules` 中的规则供开局配置按名称引用时，须保留相应的公开绑定。
- `[Skirmish] MoneyCounter` 指定接收 `Credits` 的 House 计数器。`[Side:<索引>]` 或 `[Side:Default]` 指定 `Base` 和 `Units`。基地开关和初始部队数量来自启动器。跟随地图起点生成，避开阻塞格和已放置的地图实体。
- `[House:<颜色索引>]` 可在 `visuals.ini` 定义启动器 `Color` 与 `HouseColors` 使用的阵营色。`RA2MD.INI` 的 `SoundVolume`、`VoiceVolume` 和 `ScoreVolume` 控制音效、EVA 与音乐。`audio.ini` 通过 `[Audio] StartupMusic` 指定开局曲目。
- `[Retail]` 和 `RetailWall`、`RetailCrate`、`RetailTerrain`、`RetailStructure`、`RetailOwner` 映射沿用 `scene.ini` 的写法。`-SPAWN` 分配专用中立 House，未显式映射归属的建筑进入该 House。仅已映射的零售对象参与导入。
- 包内 `visuals.ini`、`audio.ini`、`sidebar.ini`、`ui-layout.ini`、`strings.ini` 和 `hotkeys.ini` 按存在情况加载，分别接受客户端 CLI 覆盖。视觉配置 `SelectedProfile=Auto` 按地图战区选用同名 `AssetProfile`，可用 `FallbackProfile` 指定回落配置。`Palette=unit{ext}.pal` 使用选中 profile 的 `Extension` 展开单位色板文件名。
- 单独传 `--sidebar` 时使用能列出自定义面板的内置画布。自定义布局可同时显式传 `--ui-layout`，包内两份配置则自动配套加载。

示例包使用原生 INI 声明单位、部署、建造、开局队伍与零售对象映射。 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/)

在自己的包目录生成可分发的规则文件。外部配置引用的规则名称用 `@PublicBinding=yes` 显式公开。`export skirmish` 从包的 `rules.ini` 编译，地图覆盖在使用明文包开局时应用。

```powershell
$pack = '<Atomic Pack 目录>'
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- export skirmish $pack (Join-Path $pack 'runtime.vrules')
```

[M6-4 导出示例](../manual/07-presets-cookbook.md#yr-core)说明如何分别从完整明文和单独的宿主目录生成同一运行包。分发时把生成的 `skirmish.vrules` 命名为 `runtime.vrules`，与 `skirmish.ini` 和原生表现文件同放。保留明文调试时请移走该分发文件，避免优先读取旧运行包。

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
- `presets.vrules` 挂载在宿主 `rules/rules.ini` 前，独立宿主可直接提供 `rules.ini`。`runtime.vrules` 是最终规则，不能再叠加地图内的 Atomic 规则。三条入口共用同一份地图与公开名称。来历不明的旧规则和脚本不会当作 Atomic 规则运行。详见[普查结果与拒绝原因](../milestones/m9-plan.md#m9-1)。

### 无头查验命令

```powershell
# 合成夹具仅校验 spawn 解析与规则层提取（无地图地形包）
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- spawn inspect crates/engine-client/tests/fixtures/cncnet-l1

# 用同一包校验官方客户端生成的地图、规则与开局装配
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- spawn check '<客户端运行目录>' --pack crates/engine-client/scenarios/skirmish-pack
```

---

## 2. 五档测试矩阵

`yr-sandbox` 服务原语回归和单点机制实验。CnCNet `-SPAWN` 与 Atomic Pack 服务真人遭遇战手测。前四档自动化通过 [test.ps1](../../.github/scripts/test.ps1) 的 `-Tier` 选择。统一入口要求 PowerShell 7，文档和工作区检查也可以单独用 Windows PowerShell 5.1 运行。

| 档位 | 触发条件 | 运行入口 | 验收职责 |
| :--- | :--- | :--- | :--- |
| **`ci`** | 每个 PR | `pwsh -File ./.github/scripts/test.ps1 -Tier ci` | 依赖白名单、1,000 行上限、仿真禁用项、格式、严格 Clippy、锁定测试、app-only 依赖图与黄金录像。无需商业素材和 GPU。 |
| **`gpu`** | 修改渲染、拾取、GPU 资源或画布时 | `pwsh -File ./.github/scripts/test.ps1 -Tier gpu` | 用硬件或软件 GPU 验证离屏深度、拾取、裁剪、光照、阴影与 sRGB，可用 `-IncludeFont` 加测字体。 |
| **`retail`** | 修改正版素材加载、地图投影或零售表现时 | 设置 `VERA_ASSET_ROOT` 后运行 `pwsh -File ./.github/scripts/test.ps1 -Tier retail` | 用正版素材与 GPU 校验地形、视觉与解码，包括 `yrsandbox.map` 的合成与正版投影对照。 |
| **`scale`** | 变更规模热路径、调度或确定性策略时 | 远端规模工作流，或 `pwsh -File ./.github/scripts/test.ps1 -Tier scale -Binary <path> -OutputDirectory <dir>` | 用 Release 无头入口测 32 玩家 × 20,000 实体的逐帧哈希与耗时，含存储复用用例。 |
| **`playtest`** | 寻路、操控、渲染、UI、音频或玩法手感变更合入或阶段收口前 | CnCNet 自选正版地图，执行固定两分钟清单 | 核对真图、标题构建、操控和手感、`Shift+F4` 读数以及异常现场采集。纯后端、Schema 和内部重构按其适用自动化门禁验收。 |

<a id="test-flow"></a>

### 三层日常测试流程

**L1 · PR 自动检查**

[CI](../../.github/workflows/ci.yml) 保留双平台检查名称。仅改 Markdown 的 PR 检查文档链接与格式说明，涉及 `docs/manual/` 时在 Linux 加跑 [movement_manual](../../crates/engine-schema/tests/movement_manual.rs)，编译独立 INI 示例并逐行核对配置节选。其余 PR、无法确认范围的变更和向主分支的推送均执行完整 `ci`。完整检查包括 [yr-core 三路 1302 帧等价](../../crates/engine-client/tests/yr_core_equivalence.rs)、`yr-sandbox` 10 帧和两套 500 帧录像的录制与复验。

**L2 · 本机专项回归**

本地已设置 `VERA_ASSET_ROOT` 时，可一次运行 `pwsh -File ./.github/scripts/test.ps1 -Tier ci,gpu,retail -IncludeFont`。按 ci、gpu、retail 顺序执行，忽略测试清单只生成一次，字体只加测一次。只改渲染时可用 `-Tier gpu,retail`。缺少正版目录会提前报错，规模档始终独立执行。

[自动发现](../../.github/scripts/ignored-tests.ps1)读取 Cargo 产物与 `--list --ignored`，按末级函数名的 `gpu_`、`retail_`、`font_`、`scale_` 分类，使用完整名称精确执行。缺前缀会在 `ci` 报错。字体用 `-IncludeFont` 加测，规模测试放在 `engine-sim` 的 `topology_and_objects` 目标。单例可用 `cargo test --locked -p engine-client --lib gpu_tactical_synthetic_pixels_and_rally_clip -- --ignored --test-threads=1`。已有两组原尺寸截图时，可用 [HUD 像素诊断脚本](../../scripts/diagnostics/compare-hud-pixels.ps1) 单独定位差异。

**L3 · 阶段验收**

在 [M2 scale replay](../../.github/workflows/m2-scale.yml) 选择提交所在分支，或运行 `gh workflow run m2-scale.yml --ref (git branch --show-current) -f suite=standard`。工作流传入 Release 无头程序和空输出目录，按[同一清单](../../.github/scripts/scale-plan.ps1)生成并核对结果。

- `standard` 每平台 20 条 500 帧流。混战和迷雾各覆盖 1、4、8 worker 与观察开关，另在关闭观察时分别对比三种 worker 下的导出规则包，另测对象和子格。两套黄金录像各录制与复验三次，对照录像字节、对象录像和满世界变形末帧。
- `full` 每平台 34 条流。涉及调度、并行或专项压力时追加 8 条强制串行对照与 `mixed`、`burst`、`status`、`production`、`abilities`、`yielding`。
- 开发格式不带版本号。移除规则头和状态哈希域的版本字节会改变规则指纹和每帧输入，原场景从第 1 帧起 500 帧均不同。M10 的技能编码调整后，`movement-lifecycle` 末帧 `4f569db827af42ef`，`combat` 末帧 `1cc22281f0f3d31f`。首差与诊断对照见[回放复核](../milestones/m10-foundations-plan.md#closeout)。变更第 200 帧命令仍在该帧检出差异。开发期旧现场应使用录制时的提交复验。
- 以下是移除版本号时的历史规模基准，尚未复验本轮技能编码。彼时本机仅重算 `m54-mixed-1-off` 与 `m54-fog-1-off` 两条 500 帧固定流，末帧分别为 `5d2b8f3fd52be2a6` 与 `e1d5c1317d335e81`。SHA-256 见下方基准。跨平台、跨线程与观察开关组合留给远端规模验收。
- 两档都先核对[固定 SHA-256](../../.github/baselines/scale-hashes.json) 和黄金夹具，再比较平台间的逐帧文件。仅在可解释的语义或编码变化后同步更新基线。涉及手感的变更还需以下真人手测。

<a id="playtest"></a>

### 两分钟 `playtest`

先按[启动步骤](../manual/01-quickstart.md#cncnet-自选图手测)进入对局，建议设置 `UnitCount` 至少为 3。记录地图、战区、构建哈希、手测结果和现场包验证情况。

1. 选正版地图开局，核对地形、矿、树、单位与建筑色板，以及窗口标题中的构建 git 短哈希。
2. 选中单车下达斜向移动，再用连续转向观察 S 弯、起步与停车。
3. 框选多车，分别点空地和建筑旁集结，观察绕行、队形及是否重叠占格。
4. 让单位开火，部署基地车并从侧栏建造一辆本阵营可用的坦克。按 `Shift+F4` 核对路径、弧线、目标格和局部占格。
5. 发现异常时立即按 `F9`，记录 HUD 显示的现场包位置，并随反馈提供该目录及触发步骤。 [现场包与无头复现](#bug-bundle)

`Shift+F4` 默认关闭。青色表示当前路径，绿色表示转弯弧线，黄色标出目标格，红色和橙色标出附近已占用或预约的格子。

复测地面运动时可使用正版地图 `(2) The Alamo` 和 `GameSpeed=2`。记录窗口标题的构建短哈希与地图战区。用五辆坦克排纵队通过窄道，再让步兵与坦克混编经过同一路段。行进中为一辆车重下相邻格指令，随后让车辆上下坡并观察折角、车体姿态和阴影。需要定位时用 `Shift+F4` 查看预约格和路径，发现异常时按 `F9` 保存现场包。

<a id="bug-bundle"></a>

### `F9` 现场包和无头复现

窗口会话从开局在内存记录。首次仿真步进后按 `F9` 保存当前帧现场，随后可以继续操作。目录名包含 UTC 时间和帧号。可用 `VERA_BUG_DIR` 指定输出位置，默认写到工作区 `target/bug-reports/` 或启动目录的 `bug-reports/`。回放 的上限为 100 万帧和 64 MiB。达到上限后游戏继续，`F9` 会提示无法提供覆盖当前帧的录像。录制每帧校验状态连续性，窗口持续录制在 20,000 实体下的额外耗时尚无专项实测。

| 文件 | 内容 |
| :--- | :--- |
| `screenshot.png` | 当前局内画面。大窗口截图会等比缩小，截图失败时 HUD 和 `state.json` 会记录原因，仍可复验录像。 |
| `session.vareplay` | 截至现场帧的 回放 |
| `runtime.vrules` | 当前已编译规则 |
| `map.vamap` | 无头复验所需的 VAMAP 投影地图，保存有效坡码与高度 |
| `spawn.ini`、`spawnmap.ini` | CnCNet 模式下启动时读到的原始字节 |
| `state.json` | 构建哈希、帧号、状态哈希、规则与地图指纹、镜头与选中单位的移动和占格读数 |

提交反馈时附上操作步骤和现场帧。`spawn.ini` 包含玩家名，原始地图受其来源的分发条件约束。

```powershell
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify --bundle '<现场包目录>'
```

该命令读取目录中的 `runtime.vrules`、`session.vareplay` 和投影地图，独立校验每一帧的状态哈希。原始 `spawnmap.ini` 可用于检查当时的 CnCNet 地图输入。历史现场使用 `state.json` 所列 Git 提交对应的录制构建复验。

### 统一环境变量

- `VERA_ASSET_ROOT`：正版 YR 素材绝对目录（用于 `vera-client` 手测及 `-Tier retail`）。
- `VERA_TEST_ARTIFACT_DIR`：指定 `gpu` / `retail` 离屏截图与日志输出目录（运行 `-Tier ci` 时脚本自动屏蔽此变量以保持纯无头隔离）。
- `VERA_UPDATE_GOLDEN=1`：显式允许在规则编码或仿真语义发生变化时更新黄金录像基准文件。

---

## 3. 黄金录像验证与基准更新流程

仓库维护两份 500 帧黄金回归（`movement-lifecycle` 与 `combat`），常规 CI 会在 Windows 与 Linux 分别用独立进程录制、逐帧校验并验证第 200 帧输入扰动产生分歧：

```powershell
# 1. 仅在有明确可解释的规则编码或仿真语义变化时更新基准
$env:VERA_UPDATE_GOLDEN = '1'
cargo test --locked -p engine-client --no-default-features --features app --lib
Remove-Item Env:VERA_UPDATE_GOLDEN

# 2. 移除环境变量后再次全量复验，确保与已提交哈希逐帧匹配
cargo test --locked -p engine-client --no-default-features --features app --lib
```

日常检查从 `pwsh -File ./.github/scripts/test.ps1 -Tier ci` 进入，按[测试分层](#test-flow)补充专项检查。

<a id="rule-pack-tests"></a>

## 规则包验证

[导出规则包](../manual/01-quickstart.md#导出规则包) · [分发预设库](../manual/07-presets-cookbook.md#分发自己的预设库)

[自动回归](../../crates/engine-client/tests/vrules_equivalence.rs)分别从明文库直接挂载 Mod、从磁盘读取 `PresetPack` 再挂载同一 Mod，以及从磁盘直接加载 `RuntimeRules`。两种地图布置各运行 500 帧，逐帧比较完整 `RenderFramePacket` 和 `state_hash`，并比较当前规则字节及指纹；用例还断言实体预设的计数器与出生事件、运动器移动、技能开火和伤害表现实际发生。额外的 `--strip-all` 等价路径使用已知数值 ID 启动，验证无符号运行。

测试同时检查包内不含库源路径、注释或私有模板名，完全剥离的包不含规则节名称；作者缺失、越界和类型错误的参数诊断指向 Mod 中对应行。库模板中表达式引用私有生成名称时，使用示例中的 `@Private(...)`；Mod 中需要供外部配置引用的规则节使用 `@PublicBinding=yes` 发布名称。默认 `RuntimeRules` 保留已发布绑定；完全剥离后不再提供这些名称，依赖名称组装场景的入口需要默认模式。另有回归验证内置护盾 `Ensure=yes` 自动生成的 `StatusBar_Blue` 在三路加载后仍可由 `[Meter:StatusBar_Blue]` 绑定并显示实际计数。

规模工具支持向 `mixed-combat-off/on`、`fog-1/4` 和 `m54-{mixed|fog}-{1|4|8}-{off|on}[-serial]` 注入带公开绑定的运行规则包。缩小规模的混战和雾战已比较原始规则与包加载的每帧哈希；32 玩家、20,000 实体的性能和跨平台结果仍按远端规模验收记录。

规模矩阵需要按名称绑定它所用的实体、技能和计数器，`export scale` 仅导出这些绑定，不接受 `--strip-all`；不带绑定的运行规则包无法用于该入口。

仅在远端规模任务中使用以下命令对指定配置导出和回读规则。

```powershell
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- export scale m54-mixed-1-off target/m54.vrules
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- bench m2-scale m54-mixed-1-off target/m54-hashes.txt --rules target/m54.vrules
```
