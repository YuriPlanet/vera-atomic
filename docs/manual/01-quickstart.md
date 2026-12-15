# 入门与配置文件

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

日常对局直接修改[盟苏遭遇战包](../../crates/engine-client/scenarios/skirmish-pack/)，或用[离线编译器](yr-compiler.md)把 YR 风格的增量 INI 转为 Atomic 包。单独验证引擎原语时可以使用沙盒。

## 开始游戏

### CnCNet 自选图手测

从仓库根目录同步 Release 客户端和示例包，然后在同一环境启动你已有的 CnCNet 客户端。在 Skirmish 中自选地图，开启基地并加入敌方电脑槽位。首次配置启动入口按 [CnCNet 安装与配置](../reference/cncnet-and-testing.md#cncnet-客户端配置文件设置) 操作。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/sync-cncnet.ps1 -TargetDir '<CnCNet 客户端目录>'
```

要测试生成包，在上述同步命令后加 `-Pack '<生成包目录>'`。在局内按 `F9` 可以保存画面、指令录像和现场配置。复现问题时一并记录地图、战区和窗口标题中的构建编号。详见[两分钟手测与现场包](../reference/cncnet-and-testing.md#playtest)。

### 在沙盒中修改初始资金

- `yr-sandbox` 自带地图和测试单位。请先准备正版《尤里的复仇》素材。在仓库根目录运行以下命令，脚本默认使用 Release 构建。需要调试时加上 `-Debug`。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

- 打开 [common.ini](../../crates/engine-client/scenarios/yr-sandbox/rules/common.ini)，找到 `[Counter:Money]`。将 `Initial=50000` 改为 `Initial=60000`。
- 切回游戏，按 `F5`。新对局开始时应显示 60,000 资金。试验结束后将数值改回并重新加载。
- 要让某个单位拥有独立的计数器，请参阅[计数器](02-entities-and-world.md#计数器)。

> [!IMPORTANT]
> 修改玩法或 AI 会重新开始对局和录像。修改地图或 `scene.ini` 后需重启客户端。只修改美术、界面、音效、字符串或热键时，`F5` 会保留当前进度。

## 配置文件

### 选择文件

| 要修改的内容 | 使用的文件 |
| --- | --- |
| 单位、技能、资源、移动与视野 | [rules.ini](../../crates/engine-client/scenarios/skirmish-pack/rules.ini) |
| 玩家、出生位置与地形覆盖 | [scene.ini](../../crates/engine-client/scenarios/yr-sandbox/scene.ini) |
| 模型、动画、阴影与光标 | [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) |
| 声音、音乐与 EVA | [audio.ini](../../crates/engine-client/scenarios/skirmish-pack/audio.ini) |
| 生产按钮和面板 | [sidebar.ini](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini) |
| 阵营布局、雷达与动态控件 | [ui-layout.ini](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini) |
| 电脑玩家的命令 | [ai-production.ini](../../crates/engine-client/scenarios/yr-sandbox/ai-production.ini)，使用 `--ai` 指定 |
| 键位与滚屏 | [热键文件](interface.md#热键)，使用 `--hotkeys` 指定 |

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
core=yr-core/library.ini  ; 预设库
host=rules/rules.ini      ; 使用这些预设的规则
```

- 多个入口引用同一个子文件时，只读取一份文件内容，按最后一次展开的位置决定优先级。
- 包含路径不能超出入口文件所在的目录。最多包含 64 个文件、256 条引用，单个文件最大 1 MiB，合计最大 4 MiB。文件之间不能循环包含。

## 调试与录像

### 调试按键

| 按键 | 功能说明 |
| :--- | :--- |
| **`Alt+F3`** | 切换**只读因果检查器**：选中实体查看其当前标签、实体计数器、活动 `Status` 与有效修饰器倍率；清空选区查看全局/阵营事件、胜负结算。用 `Page Up` / `Page Down` 翻页，`F` 为帧号、`B` 为事件桶编号，明文来源条目附带 INI 节名与行号，规则包只显示公开名称或数字 ID（关闭时零分配、零哈希影响；单帧最多记录 2,048 条）。 |
| **`Shift+F4`** | 切换只读路径和占格叠层。选中活动单位后查看路线、弧线、目标格及附近的占用和预约。 |
| **`F5`** | **沙盒热重载**：重新校验所有配置。若只改了视觉、侧栏、音频、字符串或键位，**保留当前帧与录像**继续；若改了玩法规则或 AI，则从初始场景重开对局；候选配置有语法/引用错误时显示诊断并保留当前对局，按 `Esc` 关闭诊断。修改 `scene.ini` 或 `.map` 需重启客户端。 |
| **`F6` / `F7`** | 降低 / 提高客户端播放速度（仅改变墙钟节拍，若开启 `--subframe-interpolation` 也影响亚帧插值，不改变 15 TPS 逻辑基准与 `state_hash`）。 |
| **`F9`** | 保存当前画面、录像、规则和选中单位状态，HUD 短暂显示现场包路径。 |
| **`Esc`** | 取消当前选中/指令模式，或打开局内暂停覆盖层。 |

### 常用参数与录像校验

```powershell
# 指定资产目录、自定义场景目录或覆盖 scene.ini
./scripts/play.ps1 -Assets '<本机 YR 素材目录>' -Scenario yr-sandbox
./scripts/play.ps1 -Scene crates/engine-client/scenarios/yr-sandbox/scene.ini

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
| 操作 | `--hotkeys PATH`、`--right-click-orders` |
| 录制 | `--record PATH`、`--frames N` |
| 速度 | `--tps` 可选 10、12、15、20、30、60。`--subframe-interpolation` 在两帧之间插值，默认关闭，不改变重绘频率。 |

### 导出规则包

- `PresetPack` 保存预设。用 `--presets` 按顺序加载一个或多个预设库，来源可以是 INI 或已导出的库。
- `RuntimeRules` 保存编译后的规则。加载这种文件时不能再指定 `--presets`。
- 使用 `@PublicBinding=yes` 保留供外部配置引用的名称。对预设生成的共享名称，另见[公开名称](07-presets-cookbook.md#自定义预设)。
- `export rules --strip-all` 会删除全部名称。依赖具名绑定的场景、美术、音频和 AI 将无法解析这些名称。

以下命令在仓库根目录运行，依次导出预设和规则，再用独立场景录制并校验 30 帧录像。

```powershell
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- export preset crates/engine-client/tests/fixtures/vrules-equivalence/library.ini target/example-presets.vrules
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- export rules --rules crates/engine-client/tests/fixtures/vrules-equivalence/rules.ini --presets target/example-presets.vrules target/example-rules.vrules

# 可执行的公开绑定示例：复用沙盒地图与独立的纯 INI 场景
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- export rules --rules crates/engine-client/tests/fixtures/vrules-cli-demo/rules.ini target/example-scene.vrules
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- record --scenario crates/engine-client/tests/fixtures/vrules-cli-demo target/example.vareplay 30 --map crates/engine-client/scenarios/yr-sandbox/yrsandbox.map --rules target/example-scene.vrules
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- verify --scenario crates/engine-client/tests/fixtures/vrules-cli-demo target/example.vareplay --map crates/engine-client/scenarios/yr-sandbox/yrsandbox.map --rules target/example-scene.vrules
```

## 沙盒地图

仓库提供原创地图 [yrsandbox.map](../../crates/engine-client/scenarios/yr-sandbox/yrsandbox.map)（`NEWURBAN` 战区）及 [scene.ini](../../crates/engine-client/scenarios/yr-sandbox/scene.ini)：

| 区域 | 典型实体与锚点 | 用途 |
| :--- | :--- | :--- |
| `A` 寻路区 | 寻路坦克 `(82,54)`、基地车 `(84,52)`、零售犀牛 `(87,57)`、两栖车 `(92,73)` | L 形障碍、子槽与绕行测试 |
| `B` 战斗区 | 战斗坦克 `(120,58)`、激光/导弹站、空中/地面靶标 | 武器、弹道、护甲与冲量 |
| `C` 基地与经济 | 建造场 `(154,56)`、电厂、矿场、兵营、重工、科技中心 | 建造、研发与生产数据链 |
| `D` 矿区与地形物 | 南部矿场 `(123,112)`、矿车 `(127,114)`、围墙、可燃/不可燃树 | 采矿循环、占格与燃烧状态 |
| `E` 视觉样本 | 坦克 `(92,118)`、步兵 `(95,118)`、战机 `(98,118)` | 三阵营 Remap 与素材绘制 |
| `F` 本地控制台 | `SandboxConsole (111,81)` | 触发局部测试效果 |

仓库同时在 [yr-sandbox 目录](../../crates/engine-client/scenarios/yr-sandbox/) 预置了可点击观察的手测专题：

- **步坦混合行军** 使用 `mixed-formation-demo-scene.ini` 与 `mixed-formation-demo-rules.ini`。先把三名步兵从 `(82,56)`、`(82,57)`、`(82,58)` 调到 `(85,56)` 共用三个子格，再与 `(82,54)` 的坦克编队，向 `(89,54)` 下达移动命令。场景加载和抵达行为由沙盒测试覆盖。

- **可选生产 AI**：`--ai crates/engine-client/scenarios/yr-sandbox/ai-production.ini`（观察 House 0 自动造兵与资金条件）。
- **寻路两档与角点对照**（`OrthogonalStepCost=1000`，低对角 `1004` vs 几何 `1414`，`Loose` vs `Strict`）：`pathfinding-scene.ini` / `pathfinding-obstacle-scene.ini` 搭配 `pathfinding-low.ini`、`pathfinding-geometric.ini`、`pathfinding-low-strict.ini`、`pathfinding-geometric-strict.ini`。
- **威胁规避对照**：`threat-demo-scene.ini` + `threat-demo-rules.ini`（对比 `ThreatAvoidanceCoefficient=0` 与 `1` 绕过 4×4 威胁区）。
- **同盟通行门对照**：`passage-demo-scene.ini` + `passage-demo-rules.ini`（`PassageRules` + `OnContact` 开门让行）。
- **双层表面桥梁对照**：`surface-demo-scene.ini` + `surface-demo-rules.ini`（`SurfaceId=7` 桥面周期禁用/修复与跨层下桥）。

> 无头无素材时，引擎使用仓库内合成 `NEWURBAN` 头信息表 [theater-headers.txt](../../crates/engine-client/scenarios/yr-sandbox/theater-headers.txt) 与 [theater.ini](../../crates/engine-client/scenarios/yr-sandbox/theater.ini) 投影地形；若自行编辑 `.map` 引入了表中未登记的地砖或地形对象/建筑/覆盖物，无素材无头模式会拒绝加载，需传入 `--assets`。

[说明书目录](README.md) · [单位、建筑与地图 →](02-entities-and-world.md)
