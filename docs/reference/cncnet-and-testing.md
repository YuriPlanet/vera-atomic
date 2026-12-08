# CnCNet 接入契约与四档测试指南

本篇面向工具与 CI 维护者，说明外部 CnCNet 启动器适配边界、工作区四档测试矩阵以及黄金录像基线更新规程。

---

## 1. CnCNet L1 本地启动适配

L2 联机在单机主线完成后接入。 [联机路线图](../roadmap.md#cncnet-l2)

VERA Atomic **严格只做局内引擎**，大厅、房间列表、地图选择与战役菜单统一由外部 CnCNet（DTA / XNA）客户端承担：

- **架构隔离**：`-SPAWN`、`spawn.ini`、`spawnmap.ini` 与 `RA2MD.INI` 解析隔离在 `engine-client/src/app/cncnet/`；`engine-sim` 永远只接收 `MatchConfig` 与原子规则表；永久保留纯 CLI 与无头入口。
- **L1 当前能力与边界**：
  - 当前处于**本地验证阶段**：读取 `spawn.ini` 与同目录 `spawnmap.ini`（其中 `Kind:Name` 节作为最高优先级规则覆盖层编译），为活动 House 装配基础出生与视角尺寸 `[Video] ScreenWidth` / `ScreenHeight`；尚未覆盖原版规则自动转换、任务触发、AI 对战完整映射或联机帧同步。
  - 当前仅接受一个本地人类玩家；网络、战役、观察者或存档字段入参时显式报错退出。
  - `[Basic] MaxPlayer` / `MaxPlayers`（`1..32`）约束可用起点 `0..MaxPlayer`；缺省按传统 `0..8` 处理。
  - 启动器须将环境变量 `VERA_ASSET_ROOT` 设为正版游戏素材目录的绝对路径。

### CnCNet 客户端配置文件设置

在官方 CnCNet YR 客户端目录的 `Resources/ClientDefinitions.ini` `[Settings]` 中修改以下键值，使启动器直接拉起 `vera-client.exe -SPAWN`（而非经 `Syringe.exe` 注入原版进程）：

```ini
[Settings]
GameExecutableNames=vera-client.exe
GameLauncherExecutableName=
ExtraCommandLineParams=
SettingsFile=RA2MD.INI
```

### 无头查验命令

```powershell
# 合成夹具仅校验 spawn 解析与规则层提取（无地图地形包）
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- spawn inspect crates/engine-client/tests/fixtures/cncnet-l1

# 在包含真实 spawn.ini 与地图的目录校验地形投影、规则编译与会话装配
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- spawn check <客户端运行目录>
```

---

## 2. 四档自动化测试矩阵（`.github/scripts/test.ps1`）

所有自动化测试通过统一脚本 [test.ps1](../../.github/scripts/test.ps1) 按 `-Tier` 分档运行；全仓全部 `#[ignore]` 测试必须在该脚本中显式分类（发现未分类或缺失条目将直接报错）：

| 档位 | 运行命令 | 前置条件 | 覆盖范围 |
| :--- | :--- | :--- | :--- |
| **`ci`**（默认 PR 门禁） | `pwsh -File ./.github/scripts/test.ps1 -Tier ci` | 无（**无需商业素材、无需 GPU**） | 运行 `check.ps1`（依赖白名单、1000 行上限、`engine-sim` 禁用项与 `#![forbid(unsafe_code)]`、格式检查、严格 Clippy、锁定测试）；用 `cargo tree` 验证 `vera-headless` 不含 `wgpu`/`winit`/`cpal`/`alsa`；用纯无头二进制运行 `yr-sandbox` 并独立进程录制/校验 `movement-lifecycle` 与 `combat` 黄金录像 |
| **`gpu`** | `pwsh -File ./.github/scripts/test.ps1 -Tier gpu` | 硬件或软件 GPU 适配器 | 离屏 GPU 深度、像素拾取、裁剪、光照与阴影、画布排版及 sRGB 回归，可追加 `-IncludeFont` 验证系统字体光栅 |
| **`retail`** | `pwsh -File ./.github/scripts/test.ps1 -Tier retail` | 绝对路径环境变量 `VERA_ASSET_ROOT` + GPU 适配器 | 正版 YR 资产测试，覆盖 `yrsandbox.map` 合成与正版地形一致性、单位深度和视觉回归、SHP/VXL/Cameo 与音频解码 |
| **`scale`** | `pwsh -File ./.github/scripts/test.ps1 -Tier scale -Binary <path> -OutputDirectory <dir>` | Release 构建的 `vera-headless` | 运行 `run-m2-scale.ps1` 的 32 玩家 × 20,000 实体规模套件（`-Suite default\|objects`）及全图变形存储槽位复用测试 |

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
