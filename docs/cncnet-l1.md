# CnCNet L1 场景基线

本入口处于开发验证阶段。它可用客户端生成的地图启动 Atomic 多 House 场景，但不构成原版遭遇战兼容验收：每个活动 House 创建一个演示 Scout，AI 不执行决策；初始资金、初始单位数、游戏速度、随机种子、模式开关、阵营颜色、声音、原版玩法规则和任务触发尚未执行。`Side` 当前仅作为数值身份写入 House，并未完成原版国家到阵营的转换。视角窗口使用 `[Video] ScreenWidth` 和 `ScreenHeight`。

## 合成夹具：解析验证

夹具无地形压缩包，不包含游戏资产，也不能用于运行场景。以下命令只验证启动文件、地图捕获与出生点/类型化层提取：

```powershell
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- inspect-spawn crates/engine-client/tests/fixtures/cncnet-l1
```

预期输出：

```text
spawn parsed: scenario=spawnmap.ini houses=2 waypoints=2 typed_rule_bytes=30
spawn parsed: this command does not validate terrain or execute rules
```

## 客户端手动验证前置条件

正式 L1 客户端验收尚未进行。验收由用户手动完成，使用 Steam 版 RA2/YR 原版资产和 [CnCNet 官网发行的 YR 客户端](https://cncnet.org/yuris-revenge/how-to-play)，不使用任何 Mod。官方客户端与本工程构建产物放在单独的客户端目录，复用 Steam 安装目录中的资产，不复制整个游戏，也不修改 Steam 安装目录。官方客户端自身所附文件属于该客户端的一部分。

在官方客户端中打开 Offline Skirmish，选择原版 Anytown 地图并开始场景，检查客户端实际启动的程序、工作目录、生成的 `spawn.ini` 与地图、窗口和出生点；保留客户端版本、配置及运行日志。以下 `check-spawn` 和 `-SPAWN` 只验证场景基线，不能证明原版玩法或 AI 可执行。官方客户端本身对游戏路径和必需文件的要求仍需在安装时验证。

通过启动进程的环境变量 `VERA_ASSET_ROOT` 指定包含 `ra2md.mix`、`ra2.mix` 及所需地形和规则资产的 Steam 游戏目录绝对路径；`vera-client -SPAWN` 和 `vera-headless check-spawn` 均以只读方式访问此资产目录。未设置时仍使用启动目录；空值和相对路径报错。不要从 `spawn.ini` 指定资产目录。由客户端在工作目录写入 `spawn.ini` 和其 `Scenario` 指定的地图；`Scenario` 只接受同目录的文件名，不会回退其他目录的旧地图。可选 `RA2MD.INI` 与启动文件同目录。当前仅接受一个本地人类玩家；网络、战役、观察者和存档入口会报错。旧式联盟须双向且组成完整团队；`HouseTeams` 可用于共享团队号。起始 waypoint 缺失、重复或不可通行时启动失败。

例如，在启动官方客户端的 PowerShell 进程中先设置 `$env:VERA_ASSET_ROOT = '<Steam 游戏目录的绝对路径>'`，使客户端启动的引擎继承该变量；在同一进程中执行 headless 检查也使用相同设置。

构建 `vera-client` 和 `vera-headless`，由用户在资产目录执行 `vera-headless check-spawn .`，成功时打印 `spawn baseline: map=<16位哈希> rules=<16位哈希> houses=<数量> scout_per_house=1`、未执行配置及能力说明。该命令投影地形、编译类型化规则、构造场景，不打开窗口。用客户端指定 `vera-client` 并以相同工作目录和 `-SPAWN` 启动，观察窗口与出生点；这一步需要用户实际操作。`spawnmap.ini` 中 `Kind:Name` 节作为最高类型化规则层编译，其他原版玩法节未转译，地图导入器仍使用相关地形规则。外部客户端是否成功启动和窗口表现尚未实测。

## CnCNet 客户端配置

计划在客户端目录的 `Resources/ClientDefinitions.ini` 中，将现有 `[Settings]` 的对应键设为以下值；实际官方发行版及启动行为仍需手动核实：

```ini
[Settings]
GameExecutableNames=vera-client.exe
GameLauncherExecutableName=
ExtraCommandLineParams=
SettingsFile=RA2MD.INI
```

客户端配置应让客户端直接启动引擎，并由客户端传入 `-SPAWN`；将可执行文件部署到客户端能找到的位置，并保证启动工作目录包含本次 `spawn.ini`、所选地图及可读取的资产。[官方 YR 包源码中的配置](https://github.com/CnCNet/cncnet-yr-client-package/blob/develop/package/Resources/ClientDefinitions.ini)包含上述键：当前源码的默认配置通过 `Syringe.exe` 注入组件并追加参数，因此需要按上例调整；源码不代表已验证的发行版运行结果。传统 profile 也可能附带 `-CD`、`-SPEEDCONTROL`、`-LOG`、`-AFFINITY` 等额外参数；必须清空对应启动器和额外参数配置。本入口目前仅接受裸 `-SPAWN`，附带参数会报错，尚不兼容原版注入链或这些启动开关。

## 地图玩家起点范围

`[Basic] MaxPlayer` 声明该地图可用的玩家槽数，玩家起点编号为 `0..MaxPlayer`（右端不包含）；显式指定的起点和自动分配都受此范围约束。`MaxPlayers` 也可声明此范围，两个键同时存在时必须一致；声明值必须在 1 到 32 之间。超出范围的普通地图 waypoint 不参与分配，即使其编号小于 32；声明范围内缺失、重复、越界或不可通行的起点不能用于开局。自动分配会跳过不可用格，并预留其他玩家显式指定的起点。

未声明容量的旧 YR 地图按传统最多八个起点编号 `0..8` 处理；这只是缺省策略，并不推断其他 waypoint 是起点，也不代表战役地图语义已兼容。任务或战役的启动与触发仍未实现。要使用第 8 至第 31 号玩家起点，地图须明确声明足够的容量；引擎玩家槽上限仍为 32。
