# 05 · 泛技能、生产队列、经济采集与遭遇战 AI

VERA Atomic 将**超武、武器、生产队列、部署、维修、变卖、召唤与科技研发**统一收敛到同一条正交 `[Ability:*]` 管线：**生产是技能的真子集**，两者共享准入、费用、充能、冷却、手动暂停、取消、退款与操作账本。

---

## 1. `[Ability:名称]` 与 `[CastStep:名称]`

### 最小示例：研发与两段超武

```ini
[CastStep:SelectArea]
Input=Cell
CaptureArea=ChronoBox
Effects=Eff_SetTag(TargetGroup,ChronoSick,true)

[CastStep:PickDest]
Input=Cell
Effects=Eff_Relocate(TargetGroup,TargetCell)

[Ability:ChronoShift]
TriggerMode=Active
ChargeTime=30
Cooldown=90
Cost=Money(1000)
CostMode=Prepay
CastSteps=SelectArea,PickDest
```

### `[Ability:名称]` 完整字段

| 字段 | 值域与缺省 | 说明 |
| :--- | :--- | :--- |
| `TriggerMode` | `Active` / `Auto` / `Active,Auto` | 按需开启主动或自动入口；缺省仍允许事件入队 |
| `StartCondition` | `Condition` 列表 | 启动前置条件 |
| `SearchArea` | `SearchArea` 名 | 实体/地格目标的武器索敌范围；可与自动或手动入口组合 |
| `SelectCondition` | `Condition` 列表 | 候选目标选择阶段求值，可引用 `Target`；与 `StartCondition` 分别在各自阶段判断 |
| `TargetFilter` | `Filter` 名 | 目标合法性校验 |
| `Burst` / `BurstDelay` | `1..256`（缺省 1）/ 非负整数帧（缺省 0） | 连发次数与间隔；单发间隔必须为零，多发间隔必须为正 |
| `ChargeTime` | 非负整数帧（缺省 0） | 蓄力/工时总帧数；武器受 `RechargeSpeed`，队列受 `BuildSpeed`（包含绑定射手的队列武器） |
| `Cooldown` | 非负整数帧（缺省 0） | 最终阶段成功后启动冷却；连发末次成功发射后开始冷却，武器冷却受 `AttackSpeed` 调节 |
| `Cost` | `计数器(正整数)` | 仅支持 `House` 或 `Entity` 作用域计数器；**`Cost` 与 `CostMode` 必须成对声明** |
| `CostMode` | `Prepay` \| `DuringCharge` \| `PayOnCast` | `Prepay` 在相应操作开始时预扣；`DuringCharge` 随工时分期扣款（缺钱自动停表）；`PayOnCast` 在最终有效提交时扣费 |
| `CastSteps` | `CastStep` 列表 | 顺序执行的多段选点/自动搜寻步骤（可与 `QueueManager` 组合，完成工时后再选点） |
| `QueueManager` | `QueueManager` 名 | 绑定生产/研发队列（研发可只配 `Effects` 而省略 `ProduceEntity`） |
| `ProduceEntity` | `Entity` 模板名 | 生产出的实体模板 |
| `EjectEffect` | `Effect` 列表 | 产物出生后、`OnProducedFromFactory` 前执行（`Child` 为产物，`Source` 为工厂） |
| `DataLink` | `DataLink` 列表（最多 16） | 建立父子数据链 |
| `Effects` | `Effect` 列表 | 最终提交效果 |

实体通过 `Abilities` 的声明顺序确定自动能力的选择优先级；同一能力不能重复挂载。需要同时筛选区域和技能目标时，分别配置 `[SearchArea]` 的 `TargetFilter` 和 `[Ability]` 的 `TargetFilter`，两者都会参与判断。

连发按每次发射分别结算费用和效果；已生效的一发不因后续中断退款。有工时或队列的操作按所选费用模式预扣或分期。零工时、无队列、无步骤和产物的即时武器，以及符合这些条件的连发，费用与有效效果在提交时一并结算；地格范围效果的空命中按 [04 · 战斗、伤害、状态与 ECA](04-combat-and-status.md) 的地面开火规则处理。

### `[CastStep:名称]`

| 字段 | 说明 |
| :--- | :--- |
| `Input` | `Cell`（选格） \| `Entity`（选实体）；无 `Input` 时自动步进 |
| `CaptureArea` | 引用 `[SearchArea]`，按玩家选点捕获实体进 `TargetGroup`（记录相对偏移以便 `Eff_Relocate`） |
| `TargetFilter` | 约束该步骤输入目标 |
| `AutoSearchArea` | 自动入口（AI/自动队列）选点所用的 `[SearchArea]`（须同时配 `Input`） |
| `AutoSearchOrigin` | `Self`（默认） \| `Previous`（以上一步 `Input` 绑定的位置为原点；须配 `AutoSearchArea`） |
| `Effects` | 本阶段提交效果 |

> **退款与清理语义**：手动取消或实体付款者死亡/易主时，按尚可退款实付金额退回原账户（受 `Counter.Max` 限幅）；已实际生效的发射不因后续失靶或移动打断退款。

---

## 2. 生产队列 `[QueueManager]` 与数据链 `[DataLink]`

### `[QueueManager:名称]`

队列按工位分配初次工时。工时完成后，实体生产、纯效果及两者组合共用施法提交，最后一发完成才释放订单。连发间隔之后按本发的 `ChargeTime` 重新计时，队列技能的每一发都受 `BuildSpeed` 影响。每发单独计费，取消只退当前尚可退款的预付款。省略 `Cooldown` 与填写零值具有相同执行行为。

出口确实被堵时下一帧重试。出厂检查预算用完时保留原到期顺序。按有效提交扣款的技能若只向已满计数器增加数值且没有其他效果，既不收费也不启动冷却。自动索敌的即时技能无论有无费用，重复设置已有标签均不消耗这次出手机会，直接效果和序列效果遵循[同一判定](../../crates/engine-sim/tests/abilities/unified_abilities/m4c_weapon_cost.rs)。[运行回归](../../crates/engine-sim/tests/production/burst_lifecycle.rs)覆盖两类作用域、三种费用模式、并行工位与资金等待。

| 字段 | 值域与缺省 | 说明 |
| :--- | :--- | :--- |
| `Scope` | `Entity`（默认） \| `House` | `Entity` 每厂独立队列；`House` 阵营共享队列，主厂忙或损毁时按槽位切同 House 可用后备厂接手 |
| `Concurrency` / `Capacity` | 各为 `1..=256`，缺省均为 1 | 并发工位数不得超过订单总容量，后者含待出厂订单 |
| `ExitOffsets` | `Offset(x,y)` 列表（最多 256，`-64..64`） | 工厂出厂探测偏移顺序 |
| `RallyOffset` | `Offset(x,y)`（`-64..64`） | 默认集结相对偏移（玩家显式设定集结点优先） |

- **事件入队**：事件调用 `Eff_EnqueueAbility(工厂, 能力)`。
- **手动暂停**：通过命令或侧栏右键暂停/恢复订单；手动暂停期间不扣款、不出厂，且资金恢复或工厂变更不会自动解除手动暂停。

### `[DataLink:名称]`

```ini
[DataLink:MindLink]
OnSourceLost=Detach
; 或 Keep / Transfer（Transfer 须同时配 TransferFilter）
Condition=Cond_EntityAlive(Source)
ApplyToChild=LinkBuffStatus
```

| 字段 | 说明 |
| :--- | :--- |
| `OnSourceLost` | 必填：`Keep`（保留最后贡献） \| `Detach`（移除本链全部标签与修饰贡献） \| `Transfer`（按槽位转接给首个同 House 匹配 `TransferFilter` 的候选且静态/动态防环） |
| `TransferFilter` | `Filter` 名（仅 `Transfer` 必填；不支持 `Neutral` 或 `Source`） |
| `Condition` | `Condition` 列表（来源标签变化后按预算重算子体增益） |
| `ApplyToChild` | 来源在链期间向子体施加的状态/贡献 |

---

## 3. 采集循环 `RouteCycle` 与胜负判定

### `[Entity]` 采集循环配置

矿车与补给单位通过通用 `RouteCycle.*` 绑定**瓦片矿区**或**实体来源**（例如补给站/油井），全部由事件与筛选器驱动：

```ini
[Entity:Harvester]
Counters=OreLoad
Events=UnloadCargo
RouteCycle.Resources=Ore
RouteCycle.Counters=OreLoad
RouteCycle.DepotFilter=OwnRefinery
RouteCycle.Signal=UnloadCargo
RouteCycle.Period=15
RouteCycle.AutoStart=yes
```

| 字段 | 说明 |
| :--- | :--- |
| `RouteCycle.Resources` | 瓦片资源 `[TileResource]` 列表（与 `Counters` 数量一一对应；与实体来源二选一） |
| `RouteCycle.SourceFilter` / `SourceSignal` | 实体来源筛选与到达信号（配合 1 个 `RouteCycle.Counters`） |
| `RouteCycle.Counters` | 实体自身挂载的 `Entity` 作用域载荷计数器 |
| `RouteCycle.DepotFilter` | `[Filter]` 名，筛选同 House 可停靠卸货建筑 |
| `RouteCycle.Signal` | 停靠卸货格后触发的 `OnCustomSignal` 事件 |
| `RouteCycle.Period` / `AutoStart` | 调度周期（正整数帧）与出生是否自动开采（`yes \| no`） |

- **原子转账**：采矿脉冲用 `Eff_TransferTileCounter(TileResource, Actor, Counter, 倍率[, 上限])`；卸货结算用 `Eff_TransferCounterScaled(源, 源计数, 目, 目计数, 倍率[, Limit=上限])`（折算不同矿物单价与账户限幅，溢出部分留存车内）。

### 胜负规则

- 在 `[Event]` 中调用 `Eff_DefeatHouse(OwnerHouse)` 或 `Eff_VictoryHouse(OwnerHouse|Global)`；
- 首次战败触发 `OnHouseDefeated`；当某 House 拥有指定标签的最后一个实体消失时在帧末触发 `OnHouseTagLost(标签)`（同帧内重新补回则取消通知）。

---

## 4. 数据驱动遭遇战 AI（`--ai`）

AI 指挥官在应用层按节拍观测所属 House，并**复用与玩家完全相同的命令入口与权限校验**：

```ini
[Commander:0]
Period=8
Work=20000
Orders=Infantry,AttackWave

[Order:Infantry]
Kind=Request
Caster=SandboxBarracks
Ability=TrainInfantry
Priority=30
When=OwnBelow(Infantry,6),CounterAtLeast(Money,100)

[Order:AttackWave]
Kind=Team
Members=Count(HeavyTank,3),Count(Infantry,4)
RallyAnchor=SandboxFactory
TargetTag=EnemyBase
AvoidThreats=yes
ThreatAvoidanceCoefficient=2
Priority=20
When=OwnAtLeast(HeavyTank,3)
```

| `[Order]` `Kind` | 核心字段与语义 |
| :--- | :--- |
| `Request` | 向 `Caster` 发起 `Ability` 请求 |
| `Place` | 将已就绪蓝图按足迹自动寻找靠近己方 `Anchor`（可选 `Toward` 偏向矿区）的合法格落位 |
| `Rally` | 设置指定工厂标签的集结点 |
| `Gather` | 指派空闲 `Unit` 标签采集单位前往收集 `Resource` |
| `Team` | 按 `Members=Count(标签,数量)` 抽取空闲单位组成小队集结攻移；可选 `AvoidThreats=yes` + `ThreatAvoidanceCoefficient` 启用 4×4 威胁图绕行 |
| `Cast` | 对满足条件的主动技能发起请求并提交后续选点目标 |

- `[Commander:N]`：`Period`（检查周期帧）、`Work`（单次预算，全帧共享上限 65,536）、`Orders`（最多 64 条规则）。`When` 支持 `OwnBelow`/`OwnAtLeast`、House `CounterAtLeast`、`HasPower` 与 `Condition(名)`；`Priority` 与 `Weight` 控制优先级与同级加权挑选。
