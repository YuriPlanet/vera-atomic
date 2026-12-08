# 01 · 上手、沙盒与规则分层

> **适用版本（V1-1B 候选，验收中）**：Rules V38 / State Hash V49 / Replay V49 · 仅面向纯 INI 配置（零编程语言要求）。

VERA Atomic 是一个**纯局内 RTS 引擎**：Mod 作者无需编写 Rust、C++ 或任何脚本代码，所有单位、武器、技能、生产、寻路、界面与音画表现均通过纯 INI 声明与组合；局外大厅、选图和联机房间由外部 CnCNet 客户端承担。

---

## 1. 启动 `yr-sandbox` 局内沙盒

窗口客户端 `vera-client` **强制要求自备正版《尤里的复仇》（YR）素材目录**（仓库不分发任何商业素材）；无头客户端 `vera-headless` 保持纯无头，无需商业素材即可运行与校验录像。

在仓库根目录执行：

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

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
- 直接调用 `vera-client` 时可用覆盖参数：`--scenario NAME|DIR`、`--assets DIR`、`--map PATH`、`--scene PATH`、`--rules PATH`、`--sidebar PATH`、`--ui-layout PATH`、`--visuals PATH`、`--audio PATH`、`--strings PATH`、`--csf PATH`、`--ai PATH`、`--hotkeys PATH`、`--record PATH`、`--frames N`、`--tps 15|20|30|60`、`--mute`、`--right-click-orders`、`--subframe-interpolation`（默认关闭，开启后在现有重绘节奏下插值逻辑帧；不会提高重绘频率）。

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
| **`F3`** | 切换**只读因果检查器**：选中实体查看其当前标签、实体计数器、活动 `Status` 与有效修饰器倍率；清空选区查看全局/阵营事件、胜负结算。用 `Page Up` / `Page Down` 翻页，`F` 为帧号、`B` 为事件桶编号，条目附带 INI 节名与行号（关闭时零分配、零哈希影响；单帧最多记录 2,048 条）。 |
| **`F5`** | **沙盒热重载**：重新校验所有配置。若只改了视觉、侧栏、音频、字符串或键位，**保留当前帧与录像**继续；若改了玩法规则或 AI，则从初始场景重开对局；候选配置有语法/引用错误时显示诊断并保留当前对局，按 `Esc` 关闭诊断。修改 `scene.ini` 或 `.map` 需重启客户端。 |
| **`F6` / `F7`** | 降低 / 提高客户端播放速度（仅改变墙钟节拍，若开启 `--subframe-interpolation` 也影响亚帧插值，不改变 15 TPS 逻辑基准与 `state_hash`）。 |
| **`Esc`** | 取消当前选中/指令模式，或打开局内暂停覆盖层。 |

---

## 4. 常见问题排查

- **启动提示缺少素材目录**：确认已设置 `$env:VERA_ASSET_ROOT` 为绝对路径（含 YR 的 `.mix` 文件）或传入 `-Assets`。
- **`unknown key ...` 或 `unknown ... reference`**：原版 `rulesmd.ini` 的非原子键不可直接粘贴；请先按后续各章或 [07 · 预设手册](07-presets-cookbook.md) 展开为原子节与支持的预设键。
- **`unknown key Components`**：删除旧的 `Components=` 声明，直接配置 `Vitality.MaxHP`、`Abilities` 等实际字段。
- **`invalid section kind or name`（旧 `[WeaponSlot:*]`）或 `unknown key Weapons.Slots`**：将索敌和连发字段移至 `[Ability:名称]`，并通过实体的 `Abilities` 按优先顺序挂载；参见 [04 · 战斗、伤害、状态与 ECA](04-combat-and-status.md)。
- **修改 `F5` 后不生效或报错**：检查报错指向的文件与行号；`[Tag:X]` 与自动生成的 `[Entity:X]` 同名标签冲突时会直接报编译错误，只需删除显式的 `[Tag:X]` 即可。
