# 数据驱动遭遇战 AI

指挥官按 House 授权，通过玩家使用的同一命令入口提交建造、选点、采集、集结、攻移和攻击。仿真负责权限、费用、能力、冷却及占位校验。录像保存这些普通命令与逐帧哈希，读回时直接执行录像输入。AI 的决策状态由应用层维护。当前基线为 Rules V23、State Hash V32、Replay V30。[配置原稿](../crates/engine-client/scenarios/classic-ai/ai.ini) · [命令入口](../crates/engine-client/src/session.rs)

## 无头验收

```powershell
$scene = './crates/engine-client/scenarios/classic-ai'
$replay = './target/classic-ai-v30.vareplay'
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- record-ai-skirmish "$scene/scene.ini" "$scene/rules.ini" "$scene/ai.ini" $replay
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify-ai-skirmish "$scene/scene.ini" "$scene/rules.ini" $replay
```

这个 48×28 格的合成场景从双方各一辆基地车和矿车开始。电力供应、建筑耗电、双资源、兵种前置、防御和胜负在多层包含的规则中声明。已落位基地设施拥有 `BaseCore` 标签，失去最后一项时结算败北。围墙作为占格实体参与战斗。验收读取原稿，观察部署、供电、矿场、两种资源入账、步兵和坦克出厂、科技、超武伤害及基地失守，再比较两个独立 AI 会话与录像读回的全部帧。[场景原稿](../crates/engine-client/scenarios/classic-ai/scene.ini) · [规则入口](../crates/engine-client/scenarios/classic-ai/rules.ini) · [运行回归](../crates/engine-client/src/bin/support/ai_skirmish/tests.rs)

| 首次达到的逻辑帧 | House 0 | House 1 |
| --- | ---: | ---: |
| 部署建造场 | 4 | 6 |
| 电力就绪 | 40 | 48 |
| 矿场落位 | 80 | 97 |
| 矿石入账 / 晶体入账 | 86 / 109 | 102 / 124 |
| 步兵 / 坦克出厂 | 136 / 256 | 165 / 303 |
| 科技解锁 / 超武 | 272 / 336 | 321 / 391 |
| 败北 / 胜利 | 825 | 826 |

录像校验覆盖 825 条输入帧，末帧哈希 `951f1a94f27dd87b`，全帧摘要 `c352c123da870cae`。跟踪到一次 150 点的超武实际伤害，应用侧单帧规划工作峰值 2,581，异常预算熔断为零。此结果来自合成场景的无头运行。[固定摘要回归](../crates/engine-client/src/bin/support/ai_skirmish/tests.rs)

## 窗口入口

```powershell
$scene = './crates/engine-client/scenarios/classic-ai'
cargo run --locked -p engine-client --bin vera-client -- --grid --scene "$scene/scene.ini" --rules "$scene/rules.ini" --ai "$scene/ai.ini" --sidebar "$scene/sidebar.ini"
```

`--grid` 使用场景的 `[Map]` 和客户端内建图形。现有地图启动方式也可用 `--ai` 指定指挥官文件。样例默认双 AI。想由自己指挥 House 0 时，可复制 AI 配置并移去 `[Commander:0]` 与其独占的 `[Order:WestTeam]`。F5 一起验证玩法规则与指挥官配置。改动其中之一时，从同一场景重启并建立新的录像，以重新建立施法会话的绑定。[场景格网](../crates/engine-client/src/bin/support/scene/grid.rs) · [侧栏原稿](../crates/engine-client/scenarios/classic-ai/sidebar.ini)

## 声明契约

- `[Commander:编号]` 的 `Period` 定义决策节拍，`Work` 定义单次预算，`Orders` 最多列 64 条规则。到期 House 共用一次在图实体观测，按优先级处理，通过确定性加权挑选同级规则。逐帧总决策工作上限 65,536，每个指挥官最多提交一条命令。共享额度不够时按原到期帧优先重试。
- `When` 支持 House 计数器阈值、在图拥有数量和供电净额。它控制新命令的启动条件。已启动的主动能力按原会话等待并提交目标。
- `Request` 按能力与角色选择实体，生产同时查看实体或 House 队列。`Place` 按实占足迹寻找与己方锚点相邻的合法格，`Toward` 可让候选偏向矿区。`Rally` 设置指定工厂的出口集结。`Gather` 让带指定 `Unit` 标签的空载采集单位采集 `Resource`，寻矿、近距卸货和重试使用玩家共用的路线调度。
- `Team` 按 `Members` 声明顺序从空闲单位挑选，每个存活单位只分给一支队伍。标签重叠的配置可先声明约束更窄的组员。小队依次集结、攻移、追击或原地警戒，目标死亡、队伍失员或连续停滞时重新规划。`Cast` 使用标准命令启动技能，只有发起策略持有该施法实例的后续选点。[AI 配置校验](../crates/engine-client/src/session/ai/config.rs) · [经济与放置](../crates/engine-client/src/session/ai/economy.rs) · [战术](../crates/engine-client/src/session/ai/tactics.rs)

| 旧数据 | 转写到现有 INI 的含义 |
| --- | --- |
| `AIBasePlanningSide` | 给对应 House 的指挥官编排可用建造能力、锚点标签和供电条件。布局继续由实际地图与占位决定。 |
| `TaskForce` / `TeamType` | `Members=Count(标签,数量)` 表达组员，`Kind=Team` 绑定本方集结锚点与敌方目标标签。 |
| `AIScript` / `ScriptTypes` | 将集结、移动、进攻和能力施放拆为可读的动作与条件。现有编组策略提供集结、攻移、攻击及重规划。 |
| `AITrigger` | `When` 对应触发条件，`Priority` 与 `Weight` 对应顺序和同级选择，`Orders` 决定指挥官挂载的规则。 |

以上是迁移映射。旧数字操作、战役脚本和自动转换器沿路线图推进。[后续归属](roadmap.md#m6-模组分发与-v2)
