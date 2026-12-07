# 数据驱动遭遇战 AI

> **历史记录**：本文有关 Anytown / Classic 场景的命令和配置路径对应已退役场景，仅作为旧版本验收证据，不是当前运行入口。当前入口见[沙盒手测](manual-testing.md)。

指挥官按 House 授权，通过玩家使用的同一命令入口提交建造、选点、采集、集结、攻移和攻击。仿真负责权限、费用、能力、冷却及占位校验。录像保存这些普通命令与逐帧哈希，读回时直接执行录像输入。AI 的决策状态由应用层维护。Classic 指挥官可使用具名 House 条件；当前代码格式见[文档索引](README.md)。[配置原稿](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/ai.ini) · [命令入口](../crates/engine-client/src/session.rs)

## 无头验收

```powershell
$scene = './crates/engine-client/scenarios/classic-ai'
$replay = './target/classic-ai-v33.vareplay'
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- record-ai-skirmish "$scene/scene.ini" "$scene/rules.ini" "$scene/ai.ini" $replay
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify-ai-skirmish "$scene/scene.ini" "$scene/rules.ini" $replay
```

这个 48×28 格的合成场景为双方配备基地车、矿车与一支小队。矿石每单位折算 25，宝石折算 50，共用 `Money`。两种矿物的独立账户由采集专项回归覆盖。电厂产出随生命值变化，低电使在建工时按半速累计，同类工厂每档叠加 1.25 倍。已落位基地设施拥有 `BaseCore` 标签，失去最后一项后结算败北。围墙作为占格实体参与战斗。[场景原稿](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/scene.ini) · [规则入口](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules.ini) · [采集专项](../crates/engine-sim/tests/production/gather.rs)

以下是旧版 V32 场景的历史观测，并非当前修改后的验收结果。

| 首次达到的逻辑帧 | House 0 | House 1 |
| --- | ---: | ---: |
| 部署建造场 | 4 | 6 |
| 电力就绪 | 40 | 48 |
| 矿场落位 | 80 | 97 |
| 矿石入账 / 宝石入账 | 109 / 109 | 102 / 124 |
| 步兵 / 坦克出厂 | 136 / 256 | 172 / 310 |
| 科技解锁 / 超武 | 272 / 320 | 321 / 370 |
| 胜利 / 败北 | 1,195 | 1,194 |

V32 本机无头录像校验覆盖 1,194 条输入帧，末帧哈希 `39881746d324762c`，全帧摘要 `73e7a1b376c28f69`。应用侧单帧规划工作峰值 3,744，异常预算熔断为零。无头回归比较记录会话、第二个独立会话与录像回读，观察到实际超武伤害 220、高地额外射程、具名弹头和弹道连射、受击还击、隐形与反隐、治疗与解控、辐射、升星、点燃树木和领取工具箱。[固定摘要回归](../crates/engine-client/src/app/skirmish/ai_skirmish/tests.rs) · [可观测行为](../crates/engine-client/src/app/skirmish/ai_skirmish/match_observation.rs)

## 窗口入口

```powershell
$scene = './crates/engine-client/scenarios/classic-ai'
cargo run --locked -p engine-client --bin vera-client -- --grid --scene "$scene/scene.ini" --rules "$scene/rules.ini" --ai "$scene/ai.ini" --sidebar "$scene/sidebar.ini"
```

`--grid` 使用场景的 `[Map]` 和客户端内建图形。现有地图启动方式也可用 `--ai` 指定指挥官文件。样例默认双 AI。想由自己指挥 House 0 时，可复制 AI 配置并移去 `[Commander:0]` 与其独占的 `[Order:WestTeam]`。F5 一起验证玩法规则与指挥官配置。改动其中之一时，从同一场景重启并建立新的录像，以重新建立施法会话的绑定。[场景格网](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/src/bin/support/scene/grid.rs) · [侧栏原稿](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/sidebar.ini)

## Anytown 零售地图

将 `VERA_ASSET_ROOT` 设为自己安装的 YR 素材目录。窗口用相同的经典规则与指挥官配置读取 Anytown 的地形、阵营配色、侧栏图标和资源 SHP。中文覆盖可通过 `--strings` 加载。示例音色复用已经校验过素材名的 Anytown 音频配置。

```powershell
$classic = './crates/engine-client/scenarios/classic-ai'
$anytown = './crates/engine-client/scenarios/anytown'
$game = $env:VERA_ASSET_ROOT
cargo run --locked -p engine-client --bin vera-client -- $game multimd.mix XMP03T4.MAP --scene "$classic/retail-scene.ini" --rules "$classic/retail-rules.ini" --ai "$classic/ai.ini" --sidebar "$classic/sidebar.ini" --visuals "$classic/visuals.ini" --strings "$classic/strings.ini" --audio "$anytown/audio.ini"
```

场景的 `[Retail]` 将列出的矿物覆盖物装配为瓦片库存，`OreAmount` 与 `GemAmount` 是每格初始值。零售专用规则入口设置金矿的 `Spread=0` 与可再生地形材料，合成场景仍使用原有规则。`[RetailCrate:原名]` 选择陆箱或水箱实体与表面，`[RetailWall:原名]` 声明实体模板与损坏段数，`[RetailTerrain:原名]` 映射树木，`[RetailStructure:原名]` 与 `[RetailOwner:原名]` 可显式映射地图建筑和所有者；未选择的墙、箱子和地形对象保留原地图投影；未映射的 `[Structures]` 记录仅保留为读取结果，不生成仿真建筑或画面。安装地图原始记录含 80 个建筑（其中 79 个锚点位于当前投影范围），本场景没有映射它们。原始墙段和建筑初始生命值、朝向在出生事件之前装配，所选对象与足迹冲突会拒绝启动。场景导入实体视为已落位；普通 `[Spawn]` 保持原有蓝图出生行为。墙体的生命值采用场景配置，不模拟原版覆盖物 Strength 的概率算法。原版树的直瞄由通用筛选器排除，溅射等效果仍能造成伤害；独立的可燃树 INI 用例验证状态与余烬。中立景物使用专用 House；F5 与录像复验保留启动时的结构化装配。[零售场景](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/retail-scene.ini) · [CnCNet L1](cncnet-l1.md)

在现有安装资源的一次无头导入验收中，Anytown 投影含 10,286 个地格、305 个金矿格、165 个宝石格，以及已实体化的 95 段围墙和 504 棵树；80 条原始建筑记录有 79 个锚点处于投影范围，当前场景未选择这些建筑。资源再生和不扩散按原始矿格验证；窗口手感、GPU 及规模性能不由这一验收证明。

本批还把地图中的 `TIBTRE01`、`TIBTRE02` 映射到独立实体模板，二者各有四条可玩区记录。规则原稿在 [retail-mineral.ini](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules/retail-mineral.ini)：存活矿柱每 120 帧用通用地格查询选取至多一个合法空相邻格，并写入 5 单位金矿；这是可配置的 Atomic 数值，不是原版动画概率或出矿时间的兼容性声明。删除矿柱后停止后续播种，已生成的矿格继续由 `TileResource` 独立再生。原版数据的 `Immune=yes` 在这个场景以无生命组件表达，矿柱仍可由可信场景或通用销毁效果移除。`CellQuery` 参数限定候选数、地形、占格和已有矿资源。参考实现核对了 `src/sim/terrain_spawn.rs`、`src/sim/tiberium/mod.rs`、`src/rules/terrain_object_type.rs`、`src/app/presentation/instances/overlays.rs` 与 `src/render/overlay_atlas.rs`：原版选择相邻空格，产矿地形使用单位调色板、显示位置向上偏移，素材的身体与影子分别占半数帧。当前 INI 中的 11 帧循环仅为表现，独立于仿真计时。安装资源无头解码、场景行为与录像以本批运行记录为准，尚不代表窗口或规模性能实测。

零售场景显式映射 `[Structures]` 中的 `CAOILD`。`NativeFields=yes` 读取选中类型的规则、地图覆盖及 art `Image` 对应的 `Foundation`，并以低优先结构化字段送入规则编译器。Mod 的显式 INI 可覆盖这些值。安装数据的足迹为 2×2，`ProduceCashStartup/Amount/Delay` 为 1000/20/100。被动方首次转为主动方时支付启动金并挂周期状态，主动方出生只挂状态。转手保留周期，脉冲支付给当前主动持有者。零售步兵通过 Orders 按钮捕获带目标标签的实体，演示配置的距离限制为小于 3 格。实体生命 1000 和通用建筑护甲是此配置的 L3 选择。合成原生地图测试覆盖结构导入、占格、非法目标、付款、转手与录像。Anytown 自身没有 CAOILD。参考核对 `src/sim/credit_income.rs`、`src/sim/world/sim_house_ownership.rs`、`src/sim/world/techno_ai.rs`、`src/map/entities.rs` 和 `src/app/input/context_order/entry.rs`。[油井规则](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules/retail-oil.ini) · [捕获规则](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules/capture.ini)

温带油井的可选视觉使用 `CTOILD.SHP` 和 `unittem.pal`，显示主体第 0 帧及其嵌入阴影。166×122 画布的锚点包含参考实现的 15 像素上移。核对路径为 `src/render/locomotor_visual.rs`、`src/render/sprite_atlas.rs` 与 `src/app/presentation/instances/shp.rs`。窗口与规模渲染待实测。

无头指挥官可录制并在另一个进程复验同一零售地图。回放读取已记录的出生和命令，使用与窗口相同的动态覆盖物投影和资源规则。

```powershell
$classic = './crates/engine-client/scenarios/classic-ai'
$game = $env:VERA_ASSET_ROOT
$replay = './target/classic-anytown-v33.vareplay'
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- record-ai-skirmish "$classic/retail-scene.ini" "$classic/retail-rules.ini" "$classic/ai.ini" $replay --retail $game multimd.mix XMP03T4.MAP
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify-ai-skirmish "$classic/retail-scene.ini" "$classic/retail-rules.ini" $replay --retail $game multimd.mix XMP03T4.MAP
```

历史 V32 验收在关闭矿石扩散并显式允许原矿格材料后，Anytown 无头录制在 856 条输入帧内由 House 0 获胜，103 条 AI 命令由标准玩家入口提交。独立进程复验全部 856 帧，末帧哈希为 `32c59dca9525abf6`，事件诊断和 AI 预算延期均为零。这些数字不代表当前修改后的重跑结果。本次第 241 帧同机位 GPU 离屏读回确认 470/470 个存活资源格来自原始地图，矿场、兵营和重工存在可绘制且可拾取的像素。离屏画面使用零售地形和 Cameo，不能代替用户窗口交互和设备音频实测。

## 声明契约

- `[Commander:编号]` 的 `Period` 定义决策节拍，`Work` 定义单次预算，`Orders` 最多列 64 条规则。到期 House 共用一次在图实体观测，按优先级处理，通过确定性加权挑选同级规则。逐帧总决策工作上限 65,536，每个指挥官最多提交一条命令。共享额度不够时按原到期帧优先重试。
- `When` 支持 House 计数器阈值、在图拥有数量、供电净额及 `Condition(名称)`。具名条件在所属 House 上只读求值并计入指挥官预算；依赖实体上下文的条件在此上下文不适用。它控制新命令的启动条件。已启动的主动能力按原会话等待并提交目标。经典场景的超武同时在能力准入和 AI 策略中检查 `HasPower`。
- `Request` 按能力与角色选择实体，生产同时查看实体或 House 队列。`Place` 按实占足迹寻找与己方锚点相邻的合法格，`Toward` 可让候选偏向矿区。`Rally` 设置指定工厂的出口集结。`Gather` 让带指定 `Unit` 标签的空载采集单位采集 `Resource`，寻矿、近距卸货和重试使用玩家共用的路线调度。
- `Team` 按 `Members` 声明顺序从空闲单位挑选，每个存活单位只分给一支队伍。标签重叠的配置可先声明约束更窄的组员。小队依次集结、攻移、追击或原地警戒，目标死亡、队伍失员或连续停滞时重新规划。`Cast` 使用标准命令启动技能，只有发起策略持有该施法实例的后续选点。[AI 配置校验](../crates/engine-client/src/session/ai/config.rs) · [经济与放置](../crates/engine-client/src/session/ai/economy.rs) · [战术](../crates/engine-client/src/session/ai/tactics.rs)

`Kind=Team` 可设置 `AvoidThreats=yes` 和 `ThreatAvoidanceCoefficient=数值`，在集结和攻移寻路时使用小队系数。二者缺省分别为 `no` 和 `0`；只有 `yes` 且系数非零才覆盖成员实体的系数。`no` 或 `0` 不覆盖实体自己的配置。系数是无符号 32 位整数；威胁由规则中实体的 `Threat.Strength` 和 `Threat.Range` 提供。此设置改变路径代价，不改变目标选择。

无头运行时回归使用[地图、场景、规则和 AI INI 原稿](../crates/engine-client/tests/fixtures/ai-threat/)对照禁用、零系数和系数 4：小队提交实际集结与攻移命令，零系数与禁用逐帧状态哈希相同；两条路线到达相同目标，启用后绕过地图索引坐标对应的 4×4 威胁块。测试还将两种录像逐帧回放核对。这验证小场景地面寻路，不代表大规模性能或窗口手感。运行命令：

```powershell
cargo test --locked -p engine-client --no-default-features --features app --lib ini_team_avoid_threats_changes_actual_route_and_reaches_its_target -- --nocapture
```



| 旧数据 | 转写到现有 INI 的含义 |
| --- | --- |
| `AIBasePlanningSide` | 给对应 House 的指挥官编排可用建造能力、锚点标签和供电条件。布局继续由实际地图与占位决定。 |
| `TaskForce` / `TeamType` | `Members=Count(标签,数量)` 表达组员，`Kind=Team` 绑定本方集结锚点与敌方目标标签。 |
| `AIScript` / `ScriptTypes` | 将集结、移动、进攻和能力施放拆为可读的动作与条件。现有编组策略提供集结、攻移、攻击及重规划。 |
| `AITrigger` | `When` 对应触发条件，`Priority` 与 `Weight` 对应顺序和同级选择，`Orders` 决定指挥官挂载的规则。 |

以上是迁移映射。旧数字操作、战役脚本和自动转换器沿路线图推进。[后续归属](roadmap.md#m6-模组分发与-v2)
