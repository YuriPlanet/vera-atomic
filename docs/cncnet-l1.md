# CnCNet L1 场景基线

本入口处于开发验证阶段。它可用客户端生成的地图启动 Atomic 多 House 场景，但不构成原版遭遇战兼容验收：每个活动 House 创建一个演示 Scout，AI 不执行决策；初始资金、初始单位数、游戏速度、随机种子、模式开关、阵营颜色、声音、原版玩法规则和任务触发尚未执行。`Side` 当前仅作为数值身份写入 House，并未完成原版国家到阵营的转换。视角窗口使用 `[Video] ScreenWidth` 和 `ScreenHeight`。

## 合成夹具：解析验证

夹具无地形压缩包，不包含游戏资产，也不能用于运行场景。以下命令只验证启动文件、地图捕获与出生点/类型化层提取：

```powershell
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- spawn inspect crates/engine-client/tests/fixtures/cncnet-l1
```

预期输出：

```text
spawn parsed: scenario=spawnmap.ini houses=2 waypoints=2 typed_rule_bytes=30
spawn parsed: this command does not validate terrain or execute rules
```

## 客户端手动验证前置条件

验收使用 Steam 版 RA2/YR 原版资产，以及 [CnCNet 官网发行的 YR 客户端](https://cncnet.org/yuris-revenge/how-to-play)。在单独目录部署一份官方客户端和 Atomic 可执行文件。`VERA_ASSET_ROOT` 复用 Steam 安装目录。官方客户端当前发行包的 `RequiredFiles` 可用 NTFS 硬链接指向同一磁盘上的相应 Steam 文件。

在官方客户端中打开 Offline Skirmish，选择原版 Anytown 地图并开始场景。检查客户端实际启动的程序、工作目录、生成的 `spawn.ini` 与地图、窗口和出生点。保留客户端版本、启动配置及运行日志。以下 `spawn check` 和 `-SPAWN` 验证 Scout 场景基线。

通过启动进程的环境变量 `VERA_ASSET_ROOT` 指定包含 `ra2md.mix`、`ra2.mix` 及所需地形和规则资产的 Steam 游戏目录绝对路径；`vera-client -SPAWN` 和 `vera-headless spawn check` 均以只读方式访问此资产目录。未设置时仍使用启动目录；空值和相对路径报错。不要从 `spawn.ini` 指定资产目录。由客户端在工作目录写入 `spawn.ini` 和其 `Scenario` 指定的地图；`Scenario` 只接受同目录的文件名，不会回退其他目录的旧地图。可选 `RA2MD.INI` 与启动文件同目录。当前仅接受一个本地人类玩家；网络、战役、观察者和存档入口会报错。旧式联盟须双向且组成完整团队；`HouseTeams` 可用于共享团队号。起始 waypoint 缺失、重复或不可通行时启动失败。

例如，在启动官方客户端的 PowerShell 进程中先设置 `$env:VERA_ASSET_ROOT = '<Steam 游戏目录的绝对路径>'`，使客户端启动的引擎继承该变量；在同一进程中执行 headless 检查也使用相同设置。

构建 `vera-client` 和 `vera-headless`，然后执行 `vera-headless spawn check <客户端工作目录>`。成功时输出地图摘要、规则摘要、House 数和场景能力范围。该命令投影地形、编译类型化规则并构造场景。`spawnmap.ini` 中 `Kind:Name` 节作为最高类型化规则层编译，地图导入仍使用原版相关地形规则。

## 官方客户端实测

Windows 上从官方 CnCNet YR 9.4.2 的本地遭遇战打开 `[4] Anytown, Amerika`。客户端日志记录从 `xmp03t4.map` 生成 `spawn.ini` 与 `spawnmap.ini`，然后以 `-SPAWN` 启动基于 `4b977ed` 构建的 `vera-client.exe`。人工确认显示 Atomic 场景。独立 `spawn inspect` 和 `spawn check` 解析同一输入，设置两个 House，识别四个候选起点，地图摘要为 `9ac8cea222741b15`。验收使用 Steam 原版游戏资产，日志和地图保留在本机。[官方 9.4.2 发行](https://github.com/CnCNet/cncnet-yr-client-package/releases/tag/yr-9.4.2)

## CnCNet 客户端配置

在客户端目录的 `Resources/ClientDefinitions.ini` 中，将现有 `[Settings]` 的对应键设为以下值。

```ini
[Settings]
GameExecutableNames=vera-client.exe
GameLauncherExecutableName=
ExtraCommandLineParams=
SettingsFile=RA2MD.INI
```

官方 9.4.2 默认配置通过 `Syringe.exe` 启动原版进程并追加参数。上述设置让官方客户端直接以 `-SPAWN` 启动 Atomic。将可执行文件部署到客户端能找到的位置，启动工作目录须包含本次 `spawn.ini` 和所选地图。[官方 YR 配置](https://github.com/CnCNet/cncnet-yr-client-package/blob/yr-9.4.2/package/Resources/ClientDefinitions.ini)

## 地图玩家起点范围

`[Basic] MaxPlayer` 声明该地图可用的玩家槽数，玩家起点编号为 `0..MaxPlayer`（右端不包含）；显式指定的起点和自动分配都受此范围约束。`MaxPlayers` 也可声明此范围，两个键同时存在时必须一致；声明值必须在 1 到 32 之间。超出范围的普通地图 waypoint 不参与分配，即使其编号小于 32；声明范围内缺失、重复、越界或不可通行的起点不能用于开局。自动分配会跳过不可用格，并预留其他玩家显式指定的起点。

未声明容量的旧 YR 地图按传统最多八个起点编号 `0..8` 处理；这只是缺省策略，并不推断其他 waypoint 是起点，也不代表战役地图语义已兼容。任务或战役的启动与触发仍未实现。要使用第 8 至第 31 号玩家起点，地图须明确声明足够的容量；引擎玩家槽上限仍为 32。
