# yr-sandbox 局内手测

仓库提供原创地图 [yrsandbox.map](../crates/engine-client/scenarios/yr-sandbox/yrsandbox.map) 和 [场景配置](../crates/engine-client/scenarios/yr-sandbox/scene.ini)。窗口客户端需要用户自备的《尤里的复仇》素材；仓库不分发商业素材。从仓库根目录运行：

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

脚本使用 `yr-sandbox`，也可用 `-Assets <目录>` 覆盖素材目录、用 `-Scenario <名称或目录>` 指定其他场景，或用 `-Scene <INI>` 覆盖场景配置。相对场景、场景文件及录像路径以仓库根目录为基准。客户端读取场景目录的配置；直接运行客户端时可用 `--map`、`--scene`、`--rules`、`--sidebar`、`--visuals`、`--audio`、`--strings`、`--ai` 和 `--ui-layout` 覆盖相应文件。

```powershell
./scripts/play.ps1 -Record
# 可选：-Frames 2000 -RecordingPath 'target/my-play.vareplay'
```

录像从第一条玩家指令开始计帧；至少下达一条指令，再正常关闭窗口以保存并自动启动无头逐帧校验。默认最多录制 1,000 帧，生成的录像留在 `target/manual-recordings/`。指定 `-RecordingPath` 时父目录须已存在；脚本拒绝覆盖已有文件。校验沿用同一个场景、素材目录与 `-Scene` 覆盖；之后手动复验也必须使用相同的地图投影和规则。如果热重载改变规则或 AI 内容，对局及录像会重新开始，校验时须使用最终配置。

复验会读取当前场景文件以装配会话和投影地图，也会核对地图与规则指纹。真正用于录像重放的阵营、场景初始状态和出生输入来自录像本身，而非当前文件中的出生配置。因此复验通过不能证明修改后的出生配置会产生相同对局。当前场景若无法装配，复验仍会报错。

## 场景区域与可选 AI

场景配置将样本分为寻路、战斗、基地、经济、视觉和侧栏几个区域。主要锚点为寻路坦克 `(82,54)`、基地车 `(84,52)`、战斗坦克 `(120,58)`、建造场 `(154,56)`、南部矿场 `(123,112)`、矿车 `(127,114)` 和视觉样本坦克 `(92,118)`；测试矿格位于 `(129..131,114..115)`。地图数据当前没有非零高度或坡面，旧合成网格的人造屏障、水域和高度不自动等同于新地图地形；这些坐标也不代表已完成窗口手感或各地形通行实测。

默认沙盒不启用指挥官；要观察可选的生产指挥官，可直接运行：

```powershell
cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox --assets $env:VERA_ASSET_ROOT --ai crates/engine-client/scenarios/yr-sandbox/ai-production.ini
```

[AI 配置](../crates/engine-client/scenarios/yr-sandbox/ai-production.ini)使用既有兵营与工厂提交有限的生产请求，具备资金和数量条件；观察侧栏、资金和出厂单位，并以实际执行日志为准。它不是完整对局 AI 的验收声明。

纯无头测试已核对 House 0 的兵营和工厂生产、数量上限及费用。该测试不覆盖窗口操作。

## 寻路两档对照（窗口待人工观察）

以下场景沿用 `yrsandbox.map`，坦克均从 `(82,54)` 出发。开放场景的标记步兵在 `(92,70)`，目标是其左上方相邻空格 `(91,70)`（地图 X 减一）；障碍场景的标记步兵在 `(91,54)`，目标同样是其左上方相邻空格 `(90,54)`。障碍场景在 `(83,53)`、`(85,54)`、`(85,55)` 放置固定围墙，挡住直达线。左键选中坦克，再左键点击标记步兵左上方的空格；必要时滚轮缩小、右键拖动画面以看清目标，不要点击步兵本体。

下面依次启动六次，关闭一个窗口后启动下一次。每次保持相同缩放、速度和目标，不要额外下令：

```powershell
$scenario = 'crates/engine-client/scenarios/yr-sandbox'
$cases = @(
    @('pathfinding-scene.ini', 'pathfinding-low.ini'),
    @('pathfinding-scene.ini', 'pathfinding-geometric.ini'),
    @('pathfinding-obstacle-scene.ini', 'pathfinding-low.ini'),
    @('pathfinding-obstacle-scene.ini', 'pathfinding-geometric.ini'),
    @('pathfinding-obstacle-scene.ini', 'pathfinding-low-strict.ini'),
    @('pathfinding-obstacle-scene.ini', 'pathfinding-geometric-strict.ini')
)
foreach ($case in $cases) {
    cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox --assets $env:VERA_ASSET_ROOT --scene "$scenario/$($case[0])" --rules "$scenario/$($case[1])"
}
```

各份规则均显式设置 `OrthogonalStepCost=1000`；低对角代价为 `1004`、几何对照为 `1414`。开放场景使用默认 `CornerMode=Loose`；障碍场景分别使用默认 Loose 与显式 `CornerMode=Strict`，只有角点模式相同的结果才能直接比较障碍的影响。窗口内观察是否到达目标、沿途方向变化及是否出现频繁左右折返；记录每档的路线、转向和感受，以及素材、分辨率、缩放和播放速度。规则代价和单位实际斜向移动距离并非同一数值；低斜向代价并不保证窗口中没有锯齿。若使用录像，给每次指定不同的 `--record` 文件，再以相同场景、规则及素材运行无头 `verify`；录像校验只验证仿真一致，不替代窗口观察。

以下自动化使用同一地图、出生和精确目标，断言两档到达目标以及围墙场景绕开占格，输出每帧采样后变化的格坐标、格转移数、移动帧数、按实际 XY 位移累加的距离和仿真朝向变化。格转移不等于实际转向；仿真朝向与 XY 结果也不替代窗口动画和人工手感：

```powershell
cargo test --locked -p engine-client --no-default-features --features app --lib authored_map_pathfinding_comparison_reaches_the_same_marked_goal -- --nocapture
```

一次本地无头采样中，开放场景两档均为 37 个移动帧、18.357560 格、朝向变化 0 次；Loose 围墙场景两档均为 17 帧、8.246641 格、朝向变化 1 次；Strict 围墙场景低对角档绕经 `y=56`，19 帧、9.171289 格、朝向变化 2 次，几何档绕经 `y=53`，17 帧、8.235172 格、朝向变化 1 次。这里的朝向变化是仿真方向字段的帧间变化，距离是 XY 位移累加；这些数字只覆盖该场景和当次代码，不是窗口手感或规模性能结论。

## 威胁规避对照（窗口待人工观察）

以下可选场景保留默认沙盒与录像配置。两辆车使用相同的 Track 移动器：`HeavyTank` 从 `(82,54)` 出生，威胁系数为 0；`HTNK` 从 `(82,55)` 出生，系数为 1。敌方固定的目标车辆位于 `(88,54)`，威胁强度为 100、范围为 0，自己不发射武器，也不占格。它提供威胁代价，不是墙；本例中受到影响的 4×4 区域为 `x=88..91, y=52..55`。

```powershell
$scenario = 'crates/engine-client/scenarios/yr-sandbox'
cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox --assets $env:VERA_ASSET_ROOT --scene "$scenario/threat-demo-scene.ini" --rules "$scenario/threat-demo-rules.ini"
```

先单独选中 `(82,54)` 的 HeavyTank，点击 `(95,54)` 标记步兵左上方紧邻空格 `(94,54)`，等待到达；再单独选中 `(82,55)` 的 HTNK，点击另一名标记步兵左上方紧邻空格 `(94,55)`。无头对照中前车沿 `y=54` 穿过受威胁区域，后车先绕到 `y=57` 再从南侧返回，均到达目标；注意不要点击标记步兵或敌车本体。这是当前规则和地图上的路线示例，并非对任何威胁场景保证固定走向。观察窗口时请记录两辆车是否可辨认、点击是否容易、绕行与转向的实际观感。

规则与出生配置分别见 [威胁对照规则](../crates/engine-client/scenarios/yr-sandbox/threat-demo-rules.ini) 和 [出生配置](../crates/engine-client/scenarios/yr-sandbox/threat-demo-scene.ini)。以下无头测试通过真实 app 场景加载、玩家选择生成的普通 Move 与模拟执行，检查二者到达及是否进入威胁区域；它不验证窗口拾取、画面或实际手感。本次尚未进行真人窗口验收。

```powershell
cargo test --locked -p engine-client --no-default-features --features app --lib sandbox_threat_demo_real_scene_distinguishes_routes -- --nocapture
```

外域准入使用纯 INI 的 `[Pathfinding] OutsidePlayableTag=Permit` 和实体当前 `Permit` 标签；地图还须包含实际著作的可玩边界外地形，缺失的格子不能行走。可重复的内存地图与配置见 [外域回归](../crates/engine-sim/tests/outside_playable.rs)，测试覆盖有无标签、标签撤销后的回域和缺格；默认 `yrsandbox.map` 的上述威胁对照不作为外域窗口样例。地图导入与场景装配入口见[无素材无头投影](#无素材无头投影)。

## 同盟通行门（窗口待人工观察）

以下可选场景中，`LightVehicle` 从 `(82,54)` 出生，同盟目标车辆作为门占据 `(85,54)`，标记步兵位于 `(89,54)`。保持单位不动时门仍在、资金不变；选中 LightVehicle，点击标记步兵左上方紧邻空格 `(88,54)`。车辆到达门前 `(84,54)` 后，同盟门因接触事件被移除，玩家资金加 1；车辆随后取得空出的门格并驶向目标。这里用通用销毁效果模拟一次性开门，不会自动复原。

```powershell
$scenario = 'crates/engine-client/scenarios/yr-sandbox'
cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox --assets $env:VERA_ASSET_ROOT --scene "$scenario/passage-demo-scene.ini" --rules "$scenario/passage-demo-rules.ini"
```

[通行规则](../crates/engine-client/scenarios/yr-sandbox/passage-demo-rules.ini)使用 `PassageRules=Rule(Any,TargetVehicle,Ally,Any,Prospective(1))`，并给移动单位配置 `OnContact`；真实进入仍需门被清除和正常占格事务成功。该样例设置斜向代价以便观察门，其他地图上单位可能选择绕行。以下 app 无头回归从选择生成普通移动命令，验证门在车辆进入 `(85,54)` 前移除、资金增量及最终到达；窗口选取、单位辨识和实际观感尚未人工验证。

```powershell
cargo test --locked -p engine-client --no-default-features --features app --lib sandbox_allied_gate_opens_on_contact_before_cell_entry -- --nocapture
```

## 双层表面与周期通行性（窗口待人工观察）

使用同一张原创地图和纯 INI 对照，地面和表面 7 的坦克从同一格 `(84,54)` 出生，桥面两端由四条有向链接连接。计时器每 150 帧交替禁用和启用表面；禁用使用 `Destroy` 处置其上仍存活的单位，侧栏资金随禁用减 1、启用加 1，以便观察循环。保持两辆坦克不动时，首次禁用后桥面坦克消失、地面坦克保留；修复不会自动重生已销毁的单位。客户端速度按 15 TPS 基准计算，实际墙钟间隔会随速度档位变化。

```powershell
$scenario = 'crates/engine-client/scenarios/yr-sandbox'
cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox --assets $env:VERA_ASSET_ROOT --scene "$scenario/surface-demo-scene.ini" --rules "$scenario/surface-demo-rules.ini"
```

规则与场景分别见 [表面规则](../crates/engine-client/scenarios/yr-sandbox/surface-demo-rules.ini) 和 [出生配置](../crates/engine-client/scenarios/yr-sandbox/surface-demo-scene.ini)。本机无头回归通过，覆盖同一地图的重叠出生、表面内普通移动、输入生成的下桥命令、显式重返、反复启停和资金变化；它不验证窗口拾取或显示。当前对照只定义通行表面，没有桥面绘图资产或显式选择目标表面的交互；普通移动优先使用所选单位当前表面的同格目标；当前表面没有该格且地面可用时，命令明确指向地面。窗口是否能清楚区分和选中两辆坦克、桥上移动的实际手感均待人工实测。

```powershell
cargo test --locked -p engine-client --no-default-features --features app --lib surface_demo_authored_ini_spawns_two_layers_and_repeats_transactions
```

实施前只读对照 `vera-mod-base` 的 `src/app/match_runtime/sim_tick.rs`（屏幕坐标到地形格）、`src/app/input/commands.rs`（普通移动目标校验）、`src/app/input/entity_pick.rs`（实体拾取）及 `src/sim/bridge_state/occupants.rs`（结构变化后的占用者处理）；`src/app/input/bridge_click_tests.rs` 对照地面与桥面落点及到达后所在层。本例只验 Atomic 当前表面事务和普通移动入口，不声明原版点击、桥梁绘制或损毁效果兼容。


隧道表现的参考核对见 `vera-mod-base` 的 `src/sim/movement/tube_movement.rs::unit_tube_exit`（按出口中心与层高提交）、`src/app/presentation/frame.rs` 与 `src/app/presentation/instances/helpers.rs`（在途状态不参与普通绘制）。Atomic 的显式远距链接使用现有快照跳变序号；相关无头验收范围是出入口位置和避免沿地面插值的快照信号，真人窗口效果仍待观察。

## 无素材无头投影

无头入口可使用仓库内的合成 `NEWURBAN` 地砖头信息解析当前沙盒地图，不需要商业像素。头信息表只覆盖已纳入的地砖。编辑地图并引入未知地砖后，无素材投影可能拒绝加载，需要补充对应头信息或使用真实素材。地图包含地形对象、建筑记录或非空覆盖物时，需要提供素材目录进行投影。合成投影不验证真实素材的显示效果。

本次已验证真实素材窗口启动并推进三帧，也运行了 13 项仅启用 `app` 的沙盒行为测试。它们不证明 F5 的实际按键操作、窗口手感、设备音频或 GPU 性能。

## 控制与热键

- `F3`：切换只读因果检查；选择实体可查看相关状态与事件。
- `F5`：重新校验配置。仅表现配置改变时保留当前帧；规则或 AI 有效内容改变时从初始场景重新开始。校验失败保留当前对局。场景地图或出生配置改变后应重启客户端。
- `F6` / `F7`：降低 / 提高客户端播放速度；调速不改变仿真规则时钟。
- `Esc`：取消当前操作或打开局内暂停覆盖层。其他选择、移动和编队操作见[局内操控](rts-controls.md)。

## 自动测试入口

`pwsh -File ./.github/scripts/test.ps1 -Tier ci` 运行工作区门禁及无头回放；`gpu` 需要离屏 GPU；`retail` 需要将 `VERA_ASSET_ROOT` 设为现存素材目录的绝对路径，并需要 GPU。`gpu` 或 `retail` 可选 `-IncludeFont` 运行字体测试（需要已安装的 Windows 中文字体）。`scale` 还需提供 `-Binary` 和 `-OutputDirectory`，可选 `-Suite default|objects`；默认套件还运行满世界变形测试，正式双平台 32 玩家 × 20,000 实体验收使用规模工作流。各档结果以执行日志及 CI 为准，窗口手感与设备音频仍需实机验证。

可设置 `VERA_TEST_ARTIFACT_DIR` 收集 `gpu` / `retail` 测试产物，脚本按运行及测试程序创建子目录；`ci` 运行时暂时屏蔽该变量以保持无头。

## 参考与验收范围

只读核对 `vera-mod-base` 的 `src/map/theater.rs` 与 `src/app/loading/init_helpers.rs`：`NEWURBAN` 地形和单位分别使用 `isoubn.pal`、`unitubn.pal`；`src/headless_scenario.rs` 与 `src/map/resolved_terrain/build.rs` 展开地图范围并叠加地图中显式记录。此处仅为地图与素材路径的静态对照，不等于 Atomic 的窗口渲染、拾取或 GPU 性能验收。

寻路场景实施前另只读核对 `vera-mod-base` 的 `src/app/input/dispatch.rs`、`src/app/input/context_order/click_command.rs` 与 `src/sim/pathfinding/core.rs`：选择和下令经战术输入分发，移动动作进入寻路；目标可观察范围是玩家点击、单位路线与转向。本场景沿用 Atomic 的输入与绘制，不声明原版行为或窗口手感已经验收。
