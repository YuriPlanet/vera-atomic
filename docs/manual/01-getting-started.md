# 入门与配置文件

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

日常对局与自动化使用同一份[三阵营遭遇战包](../../crates/engine-client/scenarios/skirmish-pack/)。局部试验使用包内的 [testing](../../crates/engine-client/scenarios/skirmish-pack/testing/) 场景和覆盖层。已有 YR 风格增量 INI 的作者可先用[离线编译器](10-yr-compiler.md)核对支持范围，再转成原生包。

## 开始游戏

### CnCNet 自选图手测

从仓库根目录同步 Release 客户端和示例包，然后在同一环境启动你已有的 CnCNet 客户端。在 Skirmish 中自选地图，开启基地并加入敌方电脑槽位。默认包会按国家与难度加载对手。选本地观战位并加入至少两家电脑，即可[观看电脑对战](../milestones/m11-ai.md#如何运行)。首次配置启动入口按 [CnCNet 安装与配置](../reference/testing-and-replays.md#cncnet-客户端配置文件设置) 操作。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
$cnc = '<CnCNet 客户端目录>'
./scripts/sync-cncnet.ps1 -TargetDir $cnc
Start-Process -WorkingDirectory $cnc -FilePath (Join-Path $cnc 'YRLauncher.exe')
```

在同步命令上选用以下参数。先退出上一局，再同步。

- `-Pack '<生成包目录>'` 指定自己的包。默认安装仓库自带的 `skirmish-pack`。
- `-Profile` 选择一项专题 `Storage`、`Drivers`、`Fence` 或 `IFV`，`Extended` 一起装配这些扩展。使用独立于安装目录的明文源包。
- `-AllTech` 选用包内的[全科技测试配置](../../crates/engine-client/scenarios/skirmish-pack/testing/all-tech.ini)，仅用于本地测试。

在局内按 `F9` 保存画面、指令录像和现场配置。复现问题时记录地图、战区和窗口标题中的构建编号。详见[两分钟手测与现场包](../reference/testing-and-replays.md#playtest)。

### 修改初始资金

直接启动 `skirmish-pack` 时，客户端从包内地图和 [scene.ini](../../crates/engine-client/scenarios/skirmish-pack/scene.ini) 开始。下面的练习只影响这张本地场景。请先准备正版素材。在仓库根目录运行以下命令，脚本默认使用 Release 构建。调试时加 `-Debug`。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

- 关闭窗口。在 `scene.ini` 的 `[House:0]` 下，将 `Counter.Economy_Credits=10000` 改成 `Counter.Economy_Credits=15000`。这是该玩家的初值，允许范围由阵营计数器定义。
- 重新运行 `./scripts/play.ps1`，确认资金为 15,000，其他玩家仍从 10,000 起步。练习结束后恢复原值。CnCNet 开局仍使用房间配置。
- 要让某个单位拥有独立的计数器，请参阅[计数器](02-entities-and-world.md#计数器)。

有关重新载入、保留进度和错误处理，见[调试按键](#调试按键)。

## 配置文件

### 选择文件

| 要修改的内容 | 使用的文件 |
| --- | --- |
| 单位、技能、资源、移动与视野 | [rules.ini](../../crates/engine-client/scenarios/skirmish-pack/rules.ini) |
| 遭遇战开局与地图对象映射 | [skirmish.ini](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini) |
| 同图混用地块和战区素材 | [tiles.ini](../../crates/engine-client/scenarios/skirmish-pack/tiles.ini) 与[地块注册](02-entities-and-world.md#mixed-tiles) |
| 本地场景的玩家、初始计数器与出生位置 | [scene.ini](../../crates/engine-client/scenarios/skirmish-pack/scene.ini) |
| 只读扩展档案及优先顺序 | [assets.ini](../../crates/engine-client/scenarios/skirmish-pack/assets.ini) |
| 模型、动画、阴影与光标 | [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) |
| 声音、音乐与 EVA | [audio.ini](../../crates/engine-client/scenarios/skirmish-pack/audio.ini) |
| 生产按钮和面板 | [sidebar.ini](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini) |
| 阵营布局、雷达与动态控件 | [ui-layout.ini](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini) |
| 电脑玩家的命令 | [ai-production.ini](../../crates/engine-client/scenarios/skirmish-pack/testing/ai-production.ini)，使用 `--ai` 指定 |
| 键位与滚屏 | [热键文件](08-interface-and-controls.md#热键)，使用 `--hotkeys` 指定 |

### 节名和键值

- 同一种对象使用相同的节类型。例如 `[Entity:Scout]` 定义名为 `Scout` 的单位。`[Pathfinding]` 等全局节没有对象名。
- 规则中的名称和键区分大小写。分号后的文字为注释。列表使用逗号分隔，括号内的逗号分隔参数。
- 数值字段按各条目的说明接受整数、小数或百分数。小数应写成 `0.5`。规则时间以逻辑帧为单位，标准速度下每秒 15 帧。
- 遇到未知键或无效引用时，请先检查诊断中的文件、节名和行号。Atomic 的规则文件使用本说明书列出的键。原版素材可以直接读取，原版规则不能直接粘贴到这里。

### 包含其他文件

- 使用 `[#include]` 可以把同一套配置拆成多个文件。每行左边是条目名，右边是相对于当前文件的路径。
- 先读取父文件，再依次展开子文件。同一节中的同名键以后读到的值为准。下例先载入预设库，再载入遭遇战规则。

**在 [rules.ini](../../crates/engine-client/scenarios/skirmish-pack/rules.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/rules.ini -->
```ini
[#include]
core=yr-core/rules.ini  ; 预设库
host=rules/rules.ini      ; 使用这些预设的规则
```

- 同一入口经多条路径引用同一个子文件时，只读取一份文件内容，按最后一次展开的位置决定优先级。
- 包含路径不能超出入口文件所在的目录。含入口在内最多 64 个文件、256 条引用，单个文件最大 1 MiB，合计最大 4 MiB。文件之间不能循环包含。

## 调试与录像

### 调试按键

| 按键 | 功能说明 |
| :--- | :--- |
| **`Alt+F3`** | 切换**只读因果检查器**：选中实体查看其当前标签、实体计数器、活动 `Status` 与有效修饰器倍率；清空选区查看全局/阵营事件、胜负结算。用 `Page Up` / `Page Down` 翻页，`F` 为帧号、`B` 为事件桶编号，明文来源条目附带 INI 节名与行号，规则包只显示公开名称或数字 ID（关闭时零分配、零哈希影响；单帧最多记录 2,048 条）。 |
| **`Shift+F4`** | 切换只读路径和占格叠层。选中活动单位后查看路线、弧线、目标格及附近的占用和预约。 |
| **`F5`** | 本地场景热重载。只改视觉、侧栏、音频、字符串或键位时保留当前帧与录像。玩法规则或 AI 发生变化时从初始场景重开。候选配置错误时显示诊断并保留原对局，按 `Esc` 关闭诊断。修改 `scene.ini` 或 `.map` 需重启客户端。 |
| **`F6` / `F7`** | 降低 / 提高客户端播放速度（仅改变墙钟节拍，若开启 `--subframe-interpolation` 也影响亚帧插值，不改变 15 TPS 逻辑基准与 `state_hash`）。 |
| **`F9`** | 保存当前画面、录像、规则和选中单位状态，HUD 短暂显示现场包路径。 |
| **`Esc`** | 取消当前选中/指令模式，或打开局内暂停覆盖层。 |

### 常用参数与录像校验

```powershell
# 指定资产目录、自定义场景目录或覆盖 scene.ini
./scripts/play.ps1 -Assets '<本机 YR 素材目录>' -Scenario skirmish-pack
./scripts/play.ps1 -Scene crates/engine-client/scenarios/skirmish-pack/testing/oil.scene.ini

# 可选开启逻辑帧之间的亚帧插值（默认关闭）
./scripts/play.ps1 -SubframeInterpolation

# 录制对局（从首条玩家指令开始计帧，关闭窗口后自动调用 vera-headless 逐帧校验）
./scripts/play.ps1 -Record -Frames 2000 -RecordingPath 'target/my-play.vareplay'
```

- 默认录像保存至 `target/manual-recordings/`，拒绝覆盖已有文件；`-RecordingPath` 的父目录须已存在。
- 校验复用相同的场景目录、`-Scene` 覆盖与素材目录。如果局内按 `F5` 热重载修改了玩法规则或 AI，对局与录像会从新规则重开，校验时须使用最终生效的配置。

### 命令行选项

直接启动 `vera-client` 时可以指定下列参数。

| 用途 | 选项 |
| --- | --- |
| 场景和素材 | `--scenario NAME` 或 `--scenario DIR`、`--assets DIR`、`--map PATH`、`--scene PATH` |
| 规则和 AI | `--rules PATH`、`--presets PATH`（可重复）、`--ai PATH` |
| 美术和声音 | `--visuals PATH`、`--audio PATH`、`--mute` |
| 侧栏和文本 | `--sidebar PATH`、`--ui-layout PATH`、`--strings PATH`、`--csf PATH` |
| 操作 | `--hotkeys PATH` |
| 录制 | `--record PATH`、`--frames N` |
| 速度 | `--tps` 可选 10、12、15、20、30、60。`--subframe-interpolation` 在两帧之间插值，默认关闭，不改变重绘频率。 |

### 导出规则包

开发期的规则、规则包、录像和地图快照不写入版本号。请保留明文配置。切换引擎提交后，按对应源码重新导出规则包和地图快照，历史录像使用录制时的引擎与配置复验。

- `PresetPack` 保存预设。用 `--presets` 按顺序加载一个或多个预设库，来源可以是 INI 或已导出的库。
- `RuntimeRules` 保存编译后的规则。加载这种文件时不能再指定 `--presets`。
- 使用 `@PublicBinding=yes` 保留供外部配置引用的名称。对预设生成的共享名称，另见[公开名称](09-presets-and-examples.md#自定义预设)。
- `export rules --strip-all` 会删除全部名称。依赖具名绑定的场景、美术、音频和 AI 将无法解析这些名称。

以下命令用同一套配置独立导出预设库和实战规则包，再用公开绑定的运行包录制并校验 40 帧录像。

```powershell
$pack = 'crates/engine-client/scenarios/skirmish-pack'
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- export preset "$pack/yr-core/rules.ini" target/yr-core.vrules
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- export skirmish $pack target/skirmish.vrules
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- record --scenario skirmish-pack --rules target/skirmish.vrules target/example.vareplay 40
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify --scenario skirmish-pack --rules target/skirmish.vrules target/example.vareplay
```

[三路对照测试](../../crates/engine-client/tests/yr_core_equivalence/scenario.rs)还会独立编译明文包、以 `--rules "$pack/rules/rules.ini" --presets target/yr-core.vrules` 挂载预设库，逐帧复验后比较三份完整录像。提供 `--rules` 时须给出完整规则入口。

## 自动化场景

`--scenario skirmish-pack` 使用包内原创 [scenario.map](../../crates/engine-client/scenarios/skirmish-pack/scenario.map) 和 [scene.ini](../../crates/engine-client/scenarios/skirmish-pack/scene.ini)。三个玩家分别持有基地车、装甲和步兵，一共 11 个在场实体。直接启动时，开局覆盖只来自明确选用的场景。CnCNet 从所选地图和 `skirmish.ini` 开局。

| 目的 | 入口 |
| --- | --- |
| 验证入账与占地 | 单独指定 [oil.scene.ini](../../crates/engine-client/scenarios/skirmish-pack/testing/oil.scene.ini)，使用工程师占领油井 |
| 步坦混编 | 单独指定 [mixed-formation.scene.ini](../../crates/engine-client/scenarios/skirmish-pack/testing/mixed-formation.scene.ini) |
| 生产脚本 | 用 `--ai` 指定 [ai-production.ini](../../crates/engine-client/scenarios/skirmish-pack/testing/ai-production.ini) |
| 通行、威胁、跨层、视野和装备 | 由[专题测试](../../crates/engine-client/src/app/skirmish/pack/)依次组合实战规则与 [testing](../../crates/engine-client/scenarios/skirmish-pack/testing/) 的局部覆盖。覆盖文件本身不构成完整规则包 |

这张图采用 `NEWURBAN` 素材。无头运行未提供素材时，使用项目自制的 [地块头表](../../crates/engine-client/scenarios/skirmish-pack/testing/theater-headers.txt) 和 [战区定义](../../crates/engine-client/scenarios/skirmish-pack/testing/theater.ini)。引入额外地砖或零售对象时需指定 `--assets`。

[说明书目录](README.md) · [单位、建筑与地图 →](02-entities-and-world.md)
