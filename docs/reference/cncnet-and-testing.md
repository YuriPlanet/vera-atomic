# CnCNet 接入契约与五档测试指南

本篇说明 CnCNet 本地启动、Atomic Pack、真人手测、现场包复现与自动化门禁。

---

## 1. CnCNet L1 本地启动适配

L2 联机在单机主线完成后接入。 [联机路线图](../roadmap.md#cncnet-l2)

大厅、房间列表、地图选择与战役菜单由外部 CnCNet 客户端负责。`engine-client/src/app/cncnet/` 解析启动器文件，再用 Atomic 规则与地图初始化仿真。

- L1 接受一个本地人类玩家及可以作为敌方靶子的电脑槽位。网络、战役、观察者和读档请求会得到显式诊断。
- `spawn.ini` 的 `[Settings] Scenario` 默认为同目录的 `spawnmap.ini`。地图 `[Basic] MaxPlayer` 或 `MaxPlayers` 约束可用起点，缺省为八个。`RA2MD.INI` 提供窗口尺寸和三路音量。`GameSpeed=0..1/2/3/4..6` 对应客户端 60/30/20/15 TPS，显式 `--tps` 优先。遇敌逻辑和录像仍以相同的逻辑步推进。
- `VERA_ASSET_ROOT` 指向本机正版 YR 素材目录。需要商业素材的验收复用现有安装。

### CnCNet 客户端配置文件设置

先运行 `./scripts/sync-cncnet.ps1 -TargetDir '<CnCNet 客户端目录>'`。脚本构建 Release，将可执行文件和示例包同步为 `vera-client.exe` 和 `atomic-pack/`。可传 `-Pack '<包目录>'` 部署自己的包。若目标已有 `atomic-pack/`，脚本会保留其备份并输出路径。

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
| **`playtest`** | 寻路、操控、渲染、UI、音频或玩法手感变更合入或阶段收口前 | CnCNet 自选正版地图，执行固定两分钟清单 | 核对真图、标题构建、操控和手感、`F4` 读数以及异常现场采集。纯后端、Schema 和内部重构按其适用自动化门禁验收。 |

<a id="test-flow"></a>

### 三层日常测试流程

**L1 · PR 自动检查**

[CI](../../.github/workflows/ci.yml) 保留双平台检查名称。仅改 Markdown 的 PR 检查文档链接与版本，涉及 `docs/manual/` 时在 Linux 加跑 `movement_manual` 编译手册原稿。其余 PR、无法确认范围的变更和向主分支的推送均执行完整 `ci`。完整检查包括 [yr-core 三路 750 帧等价](../../crates/engine-client/tests/yr_core_equivalence.rs)、`yr-sandbox` 10 帧和两套 500 帧录像的录制与复验。

**L2 · 本机专项回归**

[自动发现](../../.github/scripts/ignored-tests.ps1)读取 Cargo 产物与 `--list --ignored`，按末级函数名的 `gpu_`、`retail_`、`font_`、`scale_` 分类，使用完整名称精确执行。缺前缀会在 `ci` 报错。字体用 `-IncludeFont` 加测，规模测试放在 `engine-sim` 的 `topology_and_objects` 目标。单例可用 `cargo test --locked -p engine-client --lib gpu_tactical_synthetic_pixels_and_rally_clip -- --ignored --test-threads=1`。已有两组原尺寸截图时，可用 [HUD 像素诊断脚本](../../scripts/diagnostics/compare-hud-pixels.ps1) 单独定位差异。

**L3 · 阶段验收**

在 [M2 scale replay](../../.github/workflows/m2-scale.yml) 选择提交所在分支，或运行 `gh workflow run m2-scale.yml --ref (git branch --show-current) -f suite=standard`。工作流传入 Release 无头程序和空输出目录，按[同一清单](../../.github/scripts/scale-plan.ps1)生成并核对结果。

- `standard` 每平台 20 条 500 帧流。混战和迷雾各覆盖 1、4、8 worker 与观察开关，另在关闭观察时分别对比三种 worker 下的导出规则包，另测对象和子格。两套黄金录像各录制与复验三次，对照录像字节、对象录像和满世界变形末帧。
- `full` 每平台 34 条流。涉及调度、并行或专项压力时追加 8 条强制串行对照与 `mixed`、`burst`、`status`、`production`、`abilities`、`yielding`。
- 两档都先核对[版本化 SHA-256](../../.github/baselines/scale-hashes.json) 和黄金夹具，再比较平台间的逐帧文件。仅在可解释的语义或编码变化后同步更新基线。涉及手感的变更还需以下真人手测。

<a id="playtest"></a>

### 两分钟 `playtest`

按上手指南的固定五步执行，并记录地图、战区、构建哈希和手测结果。`F4` 默认关闭，开启后用青色显示当前路径、绿色显示转弯弧线、黄色标目标格、红色和橙色显示附近已占用或预约的格子。读数用于检查单车转向和多车集结。发现异常用 `F9` 保存现场并附触发步骤。 [两分钟清单](../manual/01-quickstart.md#cncnet-自选图手测)

<a id="bug-bundle"></a>

### `F9` 现场包和无头复现

窗口会话从开局在内存记录。首次仿真步进后按 `F9` 保存当前帧现场，随后可以继续操作。目录名包含 UTC 时间和帧号。可用 `VERA_BUG_DIR` 指定输出位置，默认写到工作区 `target/bug-reports/` 或启动目录的 `bug-reports/`。Replay V60 的上限为 100 万帧和 64 MiB。达到上限后游戏继续，`F9` 会提示无法提供覆盖当前帧的录像。录制每帧校验状态连续性，窗口持续录制在 20,000 实体下的额外耗时尚无专项实测。

| 文件 | 内容 |
| :--- | :--- |
| `screenshot.png` | 当前局内画面。大窗口截图会等比缩小，截图失败时 HUD 和 `state.json` 会记录原因，仍可复验录像。 |
| `session.vareplay` | 截至现场帧的 Replay V60 |
| `runtime.vrules` | 当前已编译规则 |
| `map.vamap` | 无头复验所需的 VAMAP V2 投影地图，保存有效坡码与高度 |
| `spawn.ini`、`spawnmap.ini` | CnCNet 模式下启动时读到的原始字节 |
| `state.json` | 构建哈希、帧号、状态哈希、规则与地图指纹、镜头与选中单位的移动和占格读数 |

提交反馈时附上操作步骤和现场帧。`spawn.ini` 包含玩家名，原始地图受其来源的分发条件约束。

```powershell
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify --bundle '<现场包目录>'
```

该命令读取目录中的 `runtime.vrules`、`session.vareplay` 和投影地图，独立校验每一帧的状态哈希。原始 `spawnmap.ini` 可用于检查当时的 CnCNet 地图输入。复验使用与现场编码兼容的构建，构建 git 哈希见 `state.json`。S3-0d 的 Replay V53 与 VAMAP V1 现场包可用其录制构建复验。

### 统一环境变量

- `VERA_ASSET_ROOT`：正版 YR 素材绝对目录（用于 `vera-client` 手测及 `-Tier retail`）。
- `VERA_TEST_ARTIFACT_DIR`：指定 `gpu` / `retail` 离屏截图与日志输出目录（运行 `-Tier ci` 时脚本自动屏蔽此变量以保持纯无头隔离）。
- `VERA_UPDATE_GOLDEN=1`：显式允许在规则或状态哈希升版时更新黄金录像基准文件。

---

## 3. 黄金录像验证与基准更新流程

仓库维护两份 500 帧黄金回归（`movement-lifecycle` 与 `combat`），常规 CI 会在 Windows 与 Linux 分别用独立进程录制、逐帧校验并验证第 200 帧输入扰动产生分歧：

```powershell
# 1. 仅在有明确可解释的规则编码或仿真语义升版时更新基准
$env:VERA_UPDATE_GOLDEN = '1'
cargo test --locked -p engine-client --no-default-features --features app --lib
Remove-Item Env:VERA_UPDATE_GOLDEN

# 2. 移除环境变量后再次全量复验，确保与已提交哈希逐帧匹配
cargo test --locked -p engine-client --no-default-features --features app --lib
```

本地快速单模块检查命令：
- 规则与回放回归：`cargo test -p engine-net --locked`
- 无界面场景回归：`cargo test -p engine-client --no-default-features --features app --lib --locked`
- 客户端 CLI 与沙盒回归：`cargo test -p engine-client --no-default-features --features app --test scenario_cli --test yr_sandbox --locked`
- 资产源回归：`cargo test -p engine-assets --test archive_source --locked`
