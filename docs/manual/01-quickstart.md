# 01 · 上手、沙盒与规则分层

> **适用格式** · Rules V46 / State Hash V60 / Replay V60 / `.vrules` V3 · 面向纯 INI 配置。

VERA Atomic 是一个**纯局内 RTS 引擎**：Mod 作者无需编写 Rust、C++ 或任何脚本代码，所有单位、武器、技能、生产、寻路、界面与音画表现均通过纯 INI 声明与组合；局外大厅、选图和联机房间由外部 CnCNet 客户端承担。

---

## 1. 双轨启动

窗口客户端 `vera-client` 使用自备的正版《尤里的复仇》（YR）素材。`yr-sandbox` 用于原语自动化回归与单点实验。用 CnCNet 自选完整地图做遭遇战手测。黄金录像和 `yr-sandbox` 有无头验证入口。

### 沙盒实验

在仓库根目录执行。`play.ps1` 默认构建并启动 Release，使用 `-Debug` 切回 Debug。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

### CnCNet 自选图手测

从仓库根目录同步 Release 客户端和示例包，然后在同一环境启动你已有的 CnCNet 客户端。在 Skirmish 中自选地图，开启基地并加入敌方电脑槽位。首次配置启动入口按 [CnCNet 安装与配置](../reference/cncnet-and-testing.md#cncnet-客户端配置文件设置) 操作。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/sync-cncnet.ps1 -TargetDir '<CnCNet 客户端目录>'
```

固定两分钟 `playtest` 清单如下。建议使用 `UnitCount` 至少为 3 的开局，确保有足够的载具做编队。

1. 选正版地图开局，核对地形、矿、树、单位与建筑色板，以及窗口标题中的构建 git 短哈希。
2. 选中单车下达斜向移动，再用连续转向观察 S 弯、起步与停车。
3. 框选多车，分别点空地和建筑旁集结，观察绕行、队形及是否重叠占格。
4. 让单位开火，部署基地车并从侧栏建造一辆灰熊坦克。按 `F4` 核对路径、弧线、目标格和局部占格。
5. 发现异常时立即按 `F9`，记录 HUD 显示的现场包位置，并随反馈提供该目录及触发步骤。 [现场包与无头复现](../reference/cncnet-and-testing.md#bug-bundle)

S3-0e 的两分钟复测使用正版地图 `(2) The Alamo` 和 `GameSpeed=2`。记录窗口标题的构建短哈希与地图战区。用五辆坦克排纵队通过窄道，再让步兵与坦克混编经过同一路段。行进中为一辆车重下相邻格指令，随后让车辆上下坡并观察折角、车体姿态和阴影。需要定位时用 `F4` 查看预约格和路径，发现异常时按 `F9` 保存现场包。

### 常用参数与录像校验

```powershell
# 指定资产目录、自定义场景目录或覆盖 scene.ini
./scripts/play.ps1 -Assets '<本机 YR 素材目录>' -Scenario yr-sandbox
./scripts/play.ps1 -Scene crates/engine-client/scenarios/yr-sandbox/threat-demo-scene.ini

# 可选开启逻辑帧之间的亚帧插值（默认关闭）
./scripts/play.ps1 -SubframeInterpolation

# 录制对局（从首条玩家指令开始计帧，关闭窗口后自动调用 vera-headless 逐帧校验）
./scripts/play.ps1 -Record -Frames 2000 -RecordingPath 'target/my-play.vareplay'
```

- 默认录像保存至 `target/manual-recordings/`，拒绝覆盖已有文件；`-RecordingPath` 的父目录须已存在。
- 校验复用相同的场景目录、`-Scene` 覆盖与素材目录。如果局内按 `F5` 热重载修改了玩法规则或 AI，对局与录像会从新规则重开，校验时须使用最终生效的配置。
- 直接调用 `vera-client` 时可用覆盖参数：`--scenario NAME|DIR`、`--assets DIR`、`--map PATH`、`--scene PATH`、`--rules PATH`、可重复的 `--presets PATH`、`--sidebar PATH`、`--ui-layout PATH`、`--visuals PATH`、`--audio PATH`、`--strings PATH`、`--csf PATH`、`--ai PATH`、`--hotkeys PATH`、`--record PATH`、`--frames N`、`--tps 15|20|30|60`、`--mute`、`--right-click-orders`、`--subframe-interpolation`（默认关闭，开启后在现有重绘节奏下插值逻辑帧；不会提高重绘频率）。

### 规则包与预设库

`PresetPack` 是可挂载的预设库，`RuntimeRules` 是已经完成编译、可直接用于对局的规则。以下命令从仓库根目录运行，使用无窗口构建；`--presets` 可重复，并按给定顺序挂载。预设来源可以是 Atomic 预设 INI 或已导出的 `PresetPack`。

预设生成的内部名称默认不作为外部绑定公开。需要供场景或表现配置引用的共享名称，只可在 `PresetSection` 同时声明 `PublicName=yes`、`Ensure=yes` 和 `Kind=Tag` 或 `Kind=UiSlot`；具体用法见 [07 · 预设手册](07-presets-cookbook.md)。

```powershell
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- export preset crates/engine-client/tests/fixtures/vrules-equivalence/library.ini target/example-presets.vrules
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- export rules --rules crates/engine-client/tests/fixtures/vrules-equivalence/rules.ini --presets target/example-presets.vrules target/example-rules.vrules

# 可执行的公开绑定示例：复用沙盒地图与独立的纯 INI 场景
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- export rules --rules crates/engine-client/tests/fixtures/vrules-cli-demo/rules.ini target/example-scene.vrules
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- record --scenario crates/engine-client/tests/fixtures/vrules-cli-demo target/example.vareplay 30 --map crates/engine-client/scenarios/yr-sandbox/yrsandbox.map --rules target/example-scene.vrules
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- verify --scenario crates/engine-client/tests/fixtures/vrules-cli-demo target/example.vareplay --map crates/engine-client/scenarios/yr-sandbox/yrsandbox.map --rules target/example-scene.vrules

# 为混战规模矩阵导出匹配规则，再交给同一 profile 读取
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- export scale m54-mixed-1-off target/m54.vrules
cargo run -p engine-client --no-default-features --features app --bin vera-headless -- bench m2-scale m54-mixed-1-off target/m54-hashes.txt --rules target/m54.vrules
```

运行规则默认只保留对应规则节中显式声明 `@PublicBinding=yes` 的外部绑定名称，以及预设明确公开的共享 Tag/UiSlot；`export rules` 可加 `--strip-all` 完全去除名称，此时使用名称的场景、视觉、音频或 AI 配置不能解析，需使用支持数字 ID 的入口。`RuntimeRules` 已经包含编译后的规则，不能再与 `--presets` 一起挂载。窗口客户端的 `F5` 会重新读取规则包和每个预设库，按现有候选配置验证流程决定是否重开对局。

规模矩阵需要按名称绑定它所用的实体、技能和计数器，`export scale` 仅导出这些绑定，不接受 `--strip-all`；不带绑定的运行规则包无法用于该入口。

窗口输入配置对照：`vera-mod-base` 的 `src/app/input/keyboard.rs` 调用 `src/app/persistence/keyboard.rs` 重新读取用户键位；本批验收规则来源读取、重载失败保留现有会话，以及场景和视觉绑定解析。

检查器对照：`vera-mod-base` 的 `src/app/debug_tools.rs` 控制局内事件记录，`src/app/telemetry_capture.rs` 读取选中对象的类型与近期事件。Atomic 验收公开绑定按类型、名称和 ID 显示；已剥离的内部名称仅显示类型和 ID，没有来源位置时不显示虚构文件或行号。

### 沙盒场景布局与内置对照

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

---

## 2. INI 分层规则、语法与 `[#include]`

### 基础语法

- **节头**：`[Kind:Name]`（例如 `[Entity:HTNK]`）或单例节（`[Pathfinding]`、`[ElevationModel]`、`[EntityDefaults]`）。
- **大小写敏感**：原生原子规则的节名、键名与值均区分大小写。
- **注释与列表**：`;` 开头为整行注释；列表项以逗号 `,` 分隔，括号 `( ... )` 内的逗号属于操作参数而非外层列表分隔。
- **数字与定点数**：内部逻辑算术为 Q32.32 确定性定点数，支持整数、小数与百分数（如 `50%`、`0.5`）。**原生格式小数须带整数部分**（写 `0.1`，不能写 `.1`）。
- **编译隔离**：加载期静态编译产出强类型数值表与独立符号表；任何引用错误、未知键或同步环都会带精确**文件名、节名、一基行号**报错。

### 分层覆盖与 `[#include]`

规则入口 `rules.ini` 通过 `[#include]` 组织模块文件（见 [yr-sandbox/rules.ini](../../crates/engine-client/scenarios/yr-sandbox/rules.ini)）：

```ini
[#include]
common=rules/common.ini
base=rules/base.ini
combat=rules/combat.ini
```

**优先级与约束**：

1. 按声明顺序深度优先展开，**父文件优先，后声明/后包含的同名节同名键覆盖先前者**。
2. 每个规范文件只读取一次；若多个文件共享包含同一个子文件，该共享文件按展开序列中**最后一次出现**的位置决定优先级。
3. 所有包含路径必须位于入口规则文件所在目录及其子目录内（禁止逃出目录）。
4. 预算上限：**最多 64 个文件、256 条包含、单文件 1 MiB、总计 4 MiB**；包含环会列出整组构环文件。

---

## 3. 局内调试快捷键

| 按键 | 功能说明 |
| :--- | :--- |
| **`F3`** | 切换**只读因果检查器**：选中实体查看其当前标签、实体计数器、活动 `Status` 与有效修饰器倍率；清空选区查看全局/阵营事件、胜负结算。用 `Page Up` / `Page Down` 翻页，`F` 为帧号、`B` 为事件桶编号，明文来源条目附带 INI 节名与行号，规则包只显示公开名称或数字 ID（关闭时零分配、零哈希影响；单帧最多记录 2,048 条）。 |
| **`F4`** | 切换只读路径和占格叠层。选中活动单位后查看路线、弧线、目标格及附近的占用和预约。 |
| **`F5`** | **沙盒热重载**：重新校验所有配置。若只改了视觉、侧栏、音频、字符串或键位，**保留当前帧与录像**继续；若改了玩法规则或 AI，则从初始场景重开对局；候选配置有语法/引用错误时显示诊断并保留当前对局，按 `Esc` 关闭诊断。修改 `scene.ini` 或 `.map` 需重启客户端。 |
| **`F6` / `F7`** | 降低 / 提高客户端播放速度（仅改变墙钟节拍，若开启 `--subframe-interpolation` 也影响亚帧插值，不改变 15 TPS 逻辑基准与 `state_hash`）。 |
| **`F9`** | 保存当前画面、录像、规则和选中单位状态，HUD 短暂显示现场包路径。 |
| **`Esc`** | 取消当前选中/指令模式，或打开局内暂停覆盖层。 |

---

## 4. 常见问题排查

- **启动提示缺少素材目录**：确认已设置 `$env:VERA_ASSET_ROOT` 为绝对路径（含 YR 的 `.mix` 文件）或传入 `-Assets`。
- **`unknown key ...` 或 `unknown ... reference`**：原版 `rulesmd.ini` 的非原子键不可直接粘贴；请先按后续各章或 [07 · 预设手册](07-presets-cookbook.md) 展开为原子节与支持的预设键。
- **`unknown key Components`**：删除旧的 `Components=` 声明，直接配置 `Vitality.MaxHP`、`Abilities` 等实际字段。
- **`invalid section kind or name`（旧 `[WeaponSlot:*]`）或 `unknown key Weapons.Slots`**：将索敌和连发字段移至 `[Ability:名称]`，并通过实体的 `Abilities` 按优先顺序挂载；参见 [04 · 战斗、伤害、状态与 ECA](04-combat-and-status.md)。
- **修改 `F5` 后不生效或报错**：检查报错指向的文件与行号；`[Tag:X]` 与自动生成的 `[Entity:X]` 同名标签冲突时会直接报编译错误，只需删除显式的 `[Tag:X]` 即可。
