# 技能、生产与经济

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

本页介绍如何让单位使用技能、在工厂中生产单位、采集资源，以及如何让电脑玩家执行这些操作。

## 技能

### 生产单位

- 在工厂的 `Abilities` 中列出生产技能，用 `ProduceEntity` 指定产物。
- `TriggerMode=Active` 允许玩家下令。要把技能显示在侧栏上，另行[添加按钮](interface.md#侧栏按钮)。
- 下例每次训练耗时 30 帧，最多容纳 5 个订单。出口被占用时，产物会等待空位。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Entity:Barracks]
Abilities=TrainScout                 ; 技能列表

[Entity:Scout]
Vitality.MaxHP=100

[Ability:TrainScout]
TriggerMode=Active                   ; Active、Auto 或 Active,Auto
QueueManager=InfantryQueue           ; 队列名称
ChargeTime=30                        ; 非负整数，逻辑帧
ProduceEntity=Scout                  ; 单位名称

[QueueManager:InfantryQueue]
Capacity=5                           ; 订单总数上限
Concurrency=1                        ; 同时进行的订单数
ExitOffsets=Offset(1,0),Offset(0,1)  ; 相对于工厂的出口，按顺序尝试
```

### 技能设置

| 字段 | 值域与缺省 | 说明 |
| :--- | :--- | :--- |
| `TriggerMode` | `Active` / `Auto` / `Active,Auto` | 按需开启主动或自动入口；缺省仍允许事件入队 |
| `StartCondition` | `Condition` 列表 | 启动前置条件 |
| `SearchArea` | `SearchArea` 名 | 实体/地格目标的武器索敌范围；可与自动或手动入口组合 |
| `SelectCondition` | `Condition` 列表 | 候选目标选择阶段求值，可引用 `Target`；与 `StartCondition` 分别在各自阶段判断 |
| `TargetFilter` | `Filter` 名 | 目标合法性校验 |
| `Burst` / `BurstDelay` | `1..256`（缺省 1）/ 非负整数帧（缺省 0） | 连发次数与间隔；单发间隔必须为零，多发间隔必须为正 |
| `ChargeTime` | 非负整数帧（缺省 0） | 蓄力或工时总帧数 |
| `ChargeModifier` | `BuildSpeed` 或 `RechargeSpeed` | 指定工时倍率。未写时编译器为队列选择前者、其他技能选择后者。显式选值同时控制启动、暂停恢复和后续推进 |
| `Cooldown` | 非负整数帧（缺省 0） | 最终阶段成功后启动冷却；连发末次成功发射后开始冷却，武器冷却受 `AttackSpeed` 调节 |
| `Cost` | `计数器(正整数)` | 仅支持 `House` 或 `Entity` 作用域计数器；**`Cost` 与 `CostMode` 必须成对声明** |
| `CostMode` | `Prepay` \| `DuringCharge` \| `PayOnCast` | `Prepay` 在相应操作开始时预扣；`DuringCharge` 随工时分期扣款（缺钱自动停表）；`PayOnCast` 在最终有效提交时扣费 |
| `CastSteps` | `CastStep` 列表 | 顺序执行的多段选点/自动搜寻步骤（可与 `QueueManager` 组合，完成工时后再选点） |
| `QueueManager` | `QueueManager` 名 | 绑定生产/研发队列（研发可只配 `Effects` 而省略 `ProduceEntity`） |
| `ProduceEntity` | `Entity` 模板名 | 生产出的实体模板 |
| `ProductPlacement` | `Target` 或 `Exit` | 需要 `ProduceEntity`。`Target` 用最终输入或触发目标，`Exit` 依序尝试队列的非空 `ExitOffsets`。省略时，有出口的队列取 `Exit`，其他取 `Target`。只有出口模式派发 `OnProducedFromFactory` |
| `EjectEffect` | `Effect` 列表 | 产物出生后、`OnProducedFromFactory` 前执行（`Child` 为产物，`Source` 为工厂） |
| `DataLink` | `DataLink` 列表（最多 16） | 建立父子数据链 |
| `Effects` | `Effect` 列表 | 最终提交效果 |

实体通过 `Abilities` 的声明顺序确定自动能力的选择优先级；同一能力不能重复挂载。需要同时筛选区域和技能目标时，分别配置 `[SearchArea]` 的 `TargetFilter` 和 `[Ability]` 的 `TargetFilter`，两者都会参与判断。

### 多次选点

- `CastSteps` 按顺序列出施放步骤。`Input=Cell` 要求选择地格，`Input=Entity` 要求选择对象。省略 `Input` 时，直接执行该步。
- 下例先选中一个区域里的单位，再指定目的地。`CaptureArea` 保存选中的单位和相对位置，下一步用 `TargetGroup` 引用它们。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Counter:Money]
Scope=House
Min=0
Max=50000
Initial=5000

[Tag:ChronoSick]

[SearchArea:ChronoBox]
Radius=2
MaxTargets=8

[Entity:ChronoLab]
Abilities=ChronoShift

[CastStep:SelectArea]
Input=Cell                     ; 选择地格
CaptureArea=ChronoBox          ; 搜索区域名称
Effects=Eff_SetTag(TargetGroup,ChronoSick,true)

[CastStep:PickDest]
Input=Cell                     ; 选择地格
Effects=Eff_Relocate(TargetGroup,TargetCell)

[Ability:ChronoShift]
TriggerMode=Active
ChargeTime=30                  ; 蓄力帧数
Cooldown=90                    ; 冷却帧数
Cost=Money(1000)               ; 计数器及扣除量
CostMode=Prepay                ; 预先支付
CastSteps=SelectArea,PickDest  ; 按次序执行的步骤
```

| 字段 | 说明 |
| :--- | :--- |
| `Input` | `Cell`（选格） \| `Entity`（选实体）；无 `Input` 时自动步进 |
| `CaptureArea` | 引用 `[SearchArea]`，按玩家选点捕获实体进 `TargetGroup`（记录相对偏移以便 `Eff_Relocate`） |
| `TargetFilter` | 约束该步骤输入目标 |
| `AutoSearchArea` | 自动入口（AI/自动队列）选点所用的 `[SearchArea]`（须同时配 `Input`） |
| `AutoSearchOrigin` | `Self`（默认） \| `Previous`（以上一步 `Input` 绑定的位置为原点；须配 `AutoSearchArea`） |
| `Effects` | 本阶段提交效果 |

> **退款与清理语义**：手动取消或实体付款者死亡/易主时，按尚可退款实付金额退回原账户（受 `Counter.Max` 限幅）；已实际生效的发射不因后续失靶或移动打断退款。

## 生产队列

### 共用工厂和并行生产

- `Scope=Entity` 时，每座工厂各有一条队列。`Scope=House` 时，同一玩家的工厂可以共用队列。
- 增加 `Capacity` 只会增加可排队的订单数。需要同时生产多个单位时，请一并提高 `Concurrency`。

| 字段 | 值域与缺省 | 说明 |
| :--- | :--- | :--- |
| `Scope` | `Entity`（默认） \| `House` | `Entity` 每厂独立队列；`House` 阵营共享队列，主厂忙或损毁时按槽位切同 House 可用后备厂接手 |
| `Concurrency` / `Capacity` | 各为 `1..=256`，缺省均为 1 | 并发工位数不得超过订单总容量，后者含待出厂订单 |
| `ExitOffsets` | `Offset(x,y)` 列表（最多 256，`-64..64`） | 工厂出厂探测偏移顺序 |
| `RallyOffset` | `Offset(x,y)`（`-64..64`） | 默认集结相对偏移（玩家显式设定集结点优先） |

- **事件入队**：事件调用 `Eff_EnqueueAbility(工厂, 能力)`。
- **手动暂停**：通过命令或侧栏右键暂停/恢复订单；手动暂停期间不扣款、不出厂，且资金恢复或工厂变更不会自动解除手动暂停。

### 费用和取消订单

连发按每次发射分别结算费用和效果；已生效的一发不因后续中断退款。有工时或队列的操作按所选费用模式预扣或分期。零工时、无队列、无步骤和产物的即时武器，以及符合这些条件的连发，费用与有效效果在提交时一并结算；地格范围效果的空命中按 [战斗、伤害、状态与 ECA](04-combat-and-status.md) 的地面开火规则处理。

队列按工位分配初次工时。工时完成后，实体生产、纯效果及两者组合共用施法提交，最后一发完成才释放订单。连发间隔之后按本发的 `ChargeTime` 重新计时，队列技能的每一发都受 `BuildSpeed` 影响。每发单独计费，取消只退当前尚可退款的预付款。省略 `Cooldown` 与填写零值具有相同执行行为。

出口确实被堵时下一帧重试。出厂检查预算用完时保留原到期顺序。按有效提交扣款的技能若只向已满计数器增加数值且没有其他效果，既不收费也不启动冷却。自动索敌的即时技能无论有无费用，重复设置已有标签均不消耗这次出手机会，直接效果和序列效果遵循[同一判定](../../crates/engine-sim/tests/abilities/unified_abilities/m4c_weapon_cost.rs)。[运行回归](../../crates/engine-sim/tests/production/burst_lifecycle.rs)覆盖两类作用域、三种费用模式、并行工位与资金等待。

### 产物继承工厂效果

- `DataLink` 可以让产物根据来源的状态获得加成。下例在工厂拥有 `Upgrade` 标签时给产物加上 `Linked` 标签。
- `OnSourceLost` 决定失去来源后是否保留加成。要转交其他工厂，使用 `Transfer` 并设置 `TransferFilter`。

**在 [unified_product.ini](../../crates/engine-sim/tests/fixtures/unified_product.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-sim/tests/fixtures/unified_product.ini -->
```ini
[DataLink:Link]
OnSourceLost=Keep                           ; Keep、Detach 或 Transfer
Condition=Cond_HasTag(Source,Upgrade)       ; 检查工厂的标签
ApplyToChild=Eff_SetTag(Child,Linked,true)  ; 对产物施加的效果
```

| 字段 | 说明 |
| :--- | :--- |
| `OnSourceLost` | 必填：`Keep`（保留最后贡献） \| `Detach`（移除本链全部标签与修饰贡献） \| `Transfer`（按槽位转接给首个同 House 匹配 `TransferFilter` 的候选且静态/动态防环） |
| `TransferFilter` | `Filter` 名（仅 `Transfer` 必填；不支持 `Neutral` 或 `Source`） |
| `Condition` | `Condition` 列表（来源标签变化后按预算重算子体增益） |
| `ApplyToChild` | 来源在链期间向子体施加的状态/贡献 |

## 资源与胜负

### 采矿和卸货

- 矿车用 `RouteCycle.Resources` 指定矿种，用 `RouteCycle.Counters` 指定对应的载货量。两份列表按顺序一一对应。
- `RouteCycle.DepotFilter` 决定矿车返回哪座精炼厂。到达卸货位置并完成等待后，`RouteCycle.Signal` 指定的事件将货物换成资金。
- 装卸时间、固定入口、续采范围和共享容量只适用于瓦片资源。配置固定入口后，可选中有货的矿车，点击己方可用精炼厂提前交货。
- 下例中矿车装满 10 单位矿石可以得到 250 资金。需要改变矿石生长速度时，修改[矿区设置](02-entities-and-world.md#矿石生长和扩散)。

**在 [economy.ini](../../crates/engine-client/scenarios/yr-sandbox/rules/economy.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/yr-sandbox/rules/economy.ini -->
```ini
[Counter:OreCargo]
Scope=Entity
Min=0
Max=10
Initial=0

[Entity:Harvester]
Locomotor=Wheel
Statuses=VehicleDamagedSpeed
Vitality.MaxHP=200
Vitality.Armor=HeavyArmor
Counters=OreCargo
Events=GatherOre,UnloadOre
RouteCycle.Resources=OreField       ; 矿种列表
RouteCycle.Counters=OreCargo        ; 单位计数器列表
RouteCycle.DepotFilter=OwnRefinery  ; 精炼厂筛选器
RouteCycle.Signal=UnloadOre         ; 卸货事件
RouteCycle.Period=4                 ; 检查间隔，逻辑帧
RouteCycle.AutoStart=yes            ; 出生后自动采集

[TileResource:OreField]
Capacity=100                        ; 每格最大储量
Interval=5
Growth=1
Spread=1
Cells=Cell(129,114,100),Cell(130,114,100),Cell(131,114,100),Cell(129,115,100),Cell(130,115,100),Cell(131,115,100)
Pulse=GatherOre

[Filter:OwnRefinery]
RequireTags=RefineryReady
Condition=Cond_SameOwner(Self,Target)

[Event:GatherOre]
Event=OnCustomSignal(GatherOre)
Effect=Eff_TransferTileCounter(OreField,Self,OreCargo,1,2)

[Event:UnloadOre]
Event=OnCustomSignal(UnloadOre)
Effect=Eff_TransferCounterScaled(Self,OreCargo,OwnerHouse,Money,25)
```

| 字段 | 说明 |
| :--- | :--- |
| `RouteCycle.Resources` | 瓦片资源 `[TileResource]` 列表（与 `Counters` 数量一一对应；与实体来源二选一） |
| `RouteCycle.SourceFilter` / `SourceSignal` | 实体来源筛选与到达信号（配合 1 个 `RouteCycle.Counters`） |
| `RouteCycle.Counters` | 实体自身挂载的 `Entity` 作用域载荷计数器 |
| `RouteCycle.DepotFilter` | `[Filter]` 名，筛选同 House 可停靠卸货建筑 |
| `RouteCycle.Signal` | 停靠并完成等待后触发的 `OnCustomSignal` 事件 |
| `RouteCycle.LoadTicks` | 默认 `0`，按瓦片的 `Interval` 采集。正值表示停在目标格后每隔指定逻辑帧触发一次该资源的 `Pulse`。路过不触发，离格重新计时。 |
| `RouteCycle.UnloadTicks` | 从有效停靠开始到发送卸货信号的逻辑帧数，默认 `0`。实际触发时间受 `Period` 的检查间隔约束。 |
| `RouteCycle.DockOffset` | 可选。用 `Offset(4,1)` 指定相对建筑锚点的唯一入口。两轴各允许 −64 到 64，入口须可通行。省略时搜索建筑周边。 |
| `RouteCycle.ContinueRadius` | 本格采尽且已有载荷时继续搜索的曼哈顿距离，单位为格。默认 `0`，直接返程。 |
| `RouteCycle.SharedCapacity` | 可选正整数。各载荷计数器高于下限的部分合计占用容量。瓦片与计数器转入按同一批次剩余空间限量。仓内互转仅计净增长，直接改计数器仍遵循各自上下限。 |
| `RouteCycle.MixResources` | 瓦片路线默认 `no`。`yes` 允许续采时搜索其他已声明矿种。与共享容量独立。 |
| `RouteCycle.Period` / `AutoStart` | 调度周期（正整数帧）与出生是否自动开采（`yes \| no`） |

- **原子转账**：采矿脉冲用 `Eff_TransferTileCounter(TileResource, Actor, Counter, 倍率[, 上限])`；卸货结算用 `Eff_TransferCounterScaled(源, 源计数, 目, 目计数, 倍率[, Limit=上限])`（折算不同矿物单价与账户限幅，溢出部分留存车内）。

### 胜负规则

- 在 `[Event]` 中调用 `Eff_DefeatHouse(OwnerHouse)` 或 `Eff_VictoryHouse(OwnerHouse|Global)`；
- 首次战败触发 `OnHouseDefeated`；当某 House 拥有指定标签的最后一个实体消失时在帧末触发 `OnHouseTagLost(标签)`（同帧内重新补回则取消通知）。

## 遭遇战 AI

### 自动训练单位

- 通过 `--ai` 指定配置文件。在 `[Commander:玩家编号]` 中用 `Orders` 列出电脑可以执行的命令。
- 下例每 8 帧检查一次。步兵少于 6 名且资金至少为 100 时，电脑会向兵营请求训练步兵。资金不足或数量已足够时，跳过这条命令。

**在 [ai-production.ini](../../crates/engine-client/scenarios/yr-sandbox/ai-production.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/yr-sandbox/ai-production.ini -->
```ini
[Commander:0]
Period=8                ; 检查间隔，逻辑帧
Work=20000              ; 每次检查的工作量上限
Orders=Infantry,Tank    ; 命令列表

[Order:Infantry]
Kind=Request            ; 请求使用技能
Caster=SandboxBarracks  ; 执行者标签
Ability=TrainInfantry   ; 技能名称
Priority=30             ; 整数，优先级
When=OwnBelow(Infantry,6),CounterAtLeast(Money,100)  ; 所有条件均需满足

[Order:Tank]
Kind=Request            ; 请求使用技能
Caster=SandboxFactory   ; 执行者标签
Ability=TrainTank       ; 技能名称
Priority=30             ; 整数，优先级
When=OwnBelow(HeavyTank,4),CounterAtLeast(Money,500)  ; 所有条件均需满足
```

### 命令类型

| `[Order]` `Kind` | 核心字段与语义 |
| :--- | :--- |
| `Request` | 向 `Caster` 发起 `Ability` 请求 |
| `Place` | 将已就绪蓝图按足迹自动寻找靠近己方 `Anchor`（可选 `Toward` 偏向矿区）的合法格落位 |
| `Rally` | 设置指定工厂标签的集结点 |
| `Gather` | 指派空闲 `Unit` 标签采集单位前往收集 `Resource` |
| `Team` | 按 `Members=Count(标签,数量)` 抽取空闲单位组成小队集结攻移；可选 `AvoidThreats=yes` + `ThreatAvoidanceCoefficient` 启用 4×4 威胁图绕行 |
| `Cast` | 对满足条件的主动技能发起请求并提交后续选点目标 |

- `[Commander:N]`：`Period`（检查周期帧）、`Work`（单次预算，全帧共享上限 65,536）、`Orders`（最多 64 条规则）。`When` 支持 `OwnBelow`/`OwnAtLeast`、House `CounterAtLeast`、`HasPower` 与 `Condition(名)`；`Priority` 与 `Weight` 控制优先级与同级加权挑选。

[← 战斗与事件](04-combat-and-status.md) · [说明书目录](README.md) · [单位外观与战场效果 →](06-visuals-audio-ui.md)

## 趋近施法与在图服务

实体输入步骤 `ApproachAdjacent=yes` 要求 `Input=Entity` 和 `TargetFilter`。复用当前施法会话，先对实际足迹的邻格做有预算的占格及连通性检查。到达后重新检查对象、所属和条件。中途改令、目标失效或无法到达时不执行最后的效果。[工程师原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini)

服务队列沿用 `ExitOffsets` 列表，每个出口是一个独立槽位。下列字段需同时填写，不能再写 `RallyOffset`。

| QueueManager 键 | 作用 |
| --- | --- |
| `Service.Offset` | Offset3(x,y,z) 在出口格心的亚格偏移，横纵绝对值小于半格，高度 0–64 格 |
| Service.Facing | 停靠朝向（0–65535），缺省取宿主朝向 |
| `Service.ClientTag` | 受控飞行产物必须具有的标签，要求正升降速率和高于槽位的巡航高度 |
| `Service.Resource` | 产物上的实体计数器，大于下限可出发，到达上限停止补给 |
| `Service.Period`、`Service.Pulse` | 正周期和挂在产物上的同名自定义信号事件。由事件条件和效果决定能否补充与补充量 |

已下单数量占用容量，出厂后由向量实体保留宿主代际句柄与槽号，离场期间不腾位。停靠仍在图上。空中失去宿主会寻找同队列的己方空位，无位时移除。服务对象的发射消耗仍由技能费用处理。可用 `Side(OwnerHouse)` 读取玩家编号，给按钮与技能声明一致的国家条件。[运行原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini) · [四槽测试](../../crates/engine-sim/tests/production/service.rs)
