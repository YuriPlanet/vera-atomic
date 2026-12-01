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

准备本地 YR 资产目录，包含现有应用读取的 `ra2md.mix`、`ra2.mix` 及所需地形和规则资产；由客户端在该目录写入 `spawn.ini` 和其 `Scenario` 指定的地图。`Scenario` 只接受同目录的文件名，不会回退其他目录的旧地图。可选 `RA2MD.INI` 与启动文件同目录。当前仅接受一个本地人类玩家；网络、战役、观察者和存档入口会报错。旧式联盟须双向且组成完整团队；`HouseTeams` 可用于共享团队号。起始 waypoint 缺失、重复或不可通行时启动失败。

构建 `vera-client` 和 `vera-headless`，由用户在资产目录执行 `vera-headless check-spawn .`，成功时打印 `spawn baseline: map=<16位哈希> rules=<16位哈希> houses=<数量> scout_per_house=1`、未执行配置及能力说明。该命令投影地形、编译类型化规则、构造场景，不打开窗口。用客户端指定 `vera-client` 并以相同工作目录和 `-SPAWN` 启动，观察窗口与出生点；这一步需要用户实际操作。`spawnmap.ini` 中 `Kind:Name` 节作为最高类型化规则层编译，其他原版玩法节未转译，地图导入器仍使用相关地形规则。外部客户端是否成功启动和窗口表现尚未实测。
