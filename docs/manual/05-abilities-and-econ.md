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
| `ProductPlacement` | `Target`、`Exit`、`Exit(帧数)` 或 [带交接的出口](#product-handoff) | 需要 `ProduceEntity`。出口延迟范围 0–65535。队列充能完成并取得执行者后才开始等待，暂停冻结剩余帧，撤单走原退款，堵门只重试出口。`Target` 用最终输入或触发目标，`Exit` 依序尝试队列的非空 `ExitOffsets`。省略时，有出口的队列取 `Exit`，其他取 `Target`。只有出口模式派发 `OnProducedFromFactory` |
| `EjectEffect` | `Effect` 列表 | 产物出生后、`OnProducedFromFactory` 前执行（`Child` 为产物，`Source` 为工厂） |
| `DataLink` | `DataLink` 列表（最多 16） | 建立父子数据链 |
| `Effects` | `Effect` 列表 | 最终提交效果 |

实体通过 `Abilities` 的声明顺序确定自动能力的选择优先级；同一能力不能重复挂载。需要同时筛选区域和技能目标时，分别配置 `[SearchArea]` 的 `TargetFilter` 和 `[Ability]` 的 `TargetFilter`，两者都会参与判断。

<a id="product-handoff"></a>

### 完工产品随生产者交接

`ProductPlacement=Exit(39,Transfer)` 将完工后的等待和堵门重试纳入同一张订单。只用于有出口的单件、无目标输入的队列生产，延迟必须为正。可免费、预付或按进度付费，不能留到放行时收费。无交接需求时直接使用 `Exit` 或 `Exit(帧数)`。

只有已结清、正在放行或等候出口的产品随易主转交。保留产物、名额与剩余等待，旧持有者不收退款，新持有者不再付费。若接收方队列已满，保留双方原有的已付清订单，容量和生产限额继续约束后续下单。未完工订单仍按取消规则处理。产物实际出厂时才分配实体，出口阻塞期间不会提前作战。参见[战车厂预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/production.ini)及[交接回归](../../crates/engine-sim/tests/production/production_during_charge.rs#L660)（`handoff`）。 交接保留原订单编号。查询、暂停与取消在授权队列内按编号定位，不要求接收队列按编号排序。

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

- 移动设施可挂 `@Preset=YRSurvey(Mobile=SMIN,Condition=BuildingPlaced,Counter=Placed)`，从属采集、形态替换和真实行驶各用原有执行路径。默认每 150 帧核对近 8 格与远 48 格，落脚点到矿格的距离加 3 须小于当前距离。无目标保持原位。手动收起不带目的地。
- `[CellQuery]` 的 `ResourceFilter=PresentAny` 匹配任一非空资源。指定 `Site.Template` 后，需 `PresentAny` 或 `Present(ID)`、`MaxTargets=1`、`Order=RowMajor`。查询先按直线距离、同行列顺序选最近资源，超过 `MaxCandidates` 放弃。再在其周围 `Site.Radius`（1–8 格）内检查完整足迹和地面租约，跳过有矿的落脚点。可选 `Site.KeepWithin` 与 `Site.MinGain` 均小于查询半径，零表示不限制。只返回预选落脚点，抵达时重新校验。
- `Eff_TransformEntity` 的 `Inherit=TargetCell` 把查询结果传给新实体出生事件。用 `Eff_MoveTo(Self,TargetCell)` 行驶，缺少目标时不下令。地面普通移动到达末个路径点才投递 `OnReachTarget`，停止、改令与不可达不视为成功。用例见 `production/gather/retention.rs`、`yr_core_equivalence/skirmish.rs`。
- `Eff_VisitLinks(Self,Home,Release)` 从指定实体的 `DataLink` 反向索引选取仍在场的有效成员，逐个绑定 `Target` 执行具名效果。按槽位稳定排序，保留原来源与施放方，过滤代际已失效、链路未激活及容器内的成员，检查整段反向列表计入写入预算。可用于回收随从、编队共享效果及宿主失效后的归属转交。纯 INI 回归见 `production/gather/retention.rs`。
- `DataLink` 可以让产物根据来源的状态获得加成。下例在工厂拥有 `Upgrade` 标签时给产物加上 `Linked` 标签。
- `FollowTransform` 复用转交的预算与防环检查。变形后按新来源重算链条件。若新形态暂不满足交货筛选，货物留在成员身上，恢复可接收形态后可继续交货。同格重建和复用旧槽位都不能继承该关联。该选项适用于移动收货点、变形增益源及可收放的服务设施，不继承来源自身的订单或计时器。见[往返与失效回归](../../crates/engine-sim/tests/production/gather/linked_depot.rs)。
- `OnSourceLost` 决定失去来源后是否保留加成。要转交其他工厂，使用 `Transfer` 并设置 `TransferFilter`。

**在 [unified_product.ini](../../crates/engine-sim/tests/fixtures/unified_product.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-sim/tests/fixtures/unified_product.ini -->
```ini
[DataLink:Link]
OnSourceLost=Keep                           ; Keep、Detach、Transfer 或 FollowTransform
Condition=Cond_HasTag(Source,Upgrade)       ; 检查工厂的标签
ApplyToChild=Eff_SetTag(Child,Linked,true)  ; 对产物施加的效果
```

| 字段 | 说明 |
| :--- | :--- |
| `OnSourceLost` | 必填：`Keep`（保留最后贡献） \| `Detach`（移除本链全部标签与修饰贡献） \| `Transfer`（按槽位转接给首个同 House 匹配 `TransferFilter` 的候选且静态/动态防环） \| `FollowTransform`（只跟随同一变形事务产生的同所有者新实体，普通销毁即解绑） |
| `TransferFilter` | `Filter` 名（仅 `Transfer` 必填；不支持 `Neutral` 或 `Source`） |
| `RetainQueue` | 产物存活并保有链接期间继续占用来源队列的一个名额。要求单次生产、同一条实体级队列、无服务槽，每次生产最多一条保留名额的链接，不能转接给其他来源。 |
| `ReuseDelay` | 失去成员后等待几个逻辑帧再开放名额，缺省立即开放。每次损失独立计时，等待结束才可重新下单，工时另计。`FollowTransform` 同时保留存活成员与剩余等待时间。 |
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
| `RouteCycle.SortieRadius` | 配合 `DepotLink` 使用。限定从成员当前位置开始的空载找矿半径（正整数格，曼哈顿环）。没有可采目标也返航，抵达后签发正常交付信号，可在同一桶同时转移货物和进入容器。失去链接停止任务。 |
| `RouteCycle.RecallTag` | 启用 `SortieRadius` 时可指定。已绑定的宿主带有此标签时召回正在外出的成员，包括空载成员。 |
| `RouteCycle.DepotLink` | 可选的 `[DataLink]` 名。只向本单位在该链上仍有效的来源交货，来源还须满足归属、落位和 `DepotFilter`。适用于固定母站、专属补给点或随行回收车。未指定则从符合筛选的设施中择优。来源失效时保留货物，`Keep` 只保留贡献，不能向复用旧槽位的新对象交货。 |
| `RouteCycle.Signal` | 停靠并完成等待后触发的 `OnCustomSignal` 事件 |
| `RouteCycle.LoadTicks` | 默认 `0`，按瓦片的 `Interval` 采集。正值表示停在目标格后每隔指定逻辑帧触发一次该资源的 `Pulse`。路过不触发，离格重新计时。 |
| `RouteCycle.UnloadTicks` | 从有效停靠开始到发送卸货信号的逻辑帧数，默认 `0`。实际触发时间受 `Period` 的检查间隔约束。 |
| `RouteCycle.DockOffset` | 可选。用 `Offset(4,1)` 指定相对建筑锚点的唯一入口。两轴各允许 −64 到 64，入口须可通行。省略时搜索建筑周边。 |
| `RouteCycle.ReverseApproach` | 可选。依赖指定入口。取非零八邻格方向，如 `Offset(-1,0)` 表示倒向地图负 X。进站停稳后按移动器转速朝相反方向对正，再计卸货时间。保证移动器可转向。省略时不要求朝向 |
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
| 服务出口 | 服务槽与普通出口共用宿主的 `ExitSurfaces` 限制，按实际停靠格过滤。无合法服务槽时拒绝新增预约，已付普通订单则在出口受阻时等待。 |
| `Service.Resource` | 产物上的实体计数器，大于下限可出发，到达上限停止补给 |
| `Service.Period`、`Service.Pulse` | 正周期和挂在产物上的同名自定义信号事件。由事件条件和效果决定能否补充与补充量 |

已下单数量占用容量，出厂后由向量实体保留宿主代际句柄与槽号，离场期间不腾位。停靠仍在图上。空中失去宿主会寻找同队列的己方空位，无位时移除。服务对象的发射消耗仍由技能费用处理。可用 `Side(OwnerHouse)` 读取玩家编号，给按钮与技能声明一致的国家条件。[运行原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini) · [四槽测试](../../crates/engine-sim/tests/production/service.rs)

## 多个技能共用冷却

`Cooldown` 是本次技能提交后写入的时间，`CooldownKey` 用另一个技能的 ID 标识同一施法者上的冷却。省略键时用自身 ID。键是直接索引，不递归继承另一个技能的配置。声明键必须同时声明冷却。换装、切换精英武器不会绕过已写入的截止帧，不同实体及复用槽位不共享。参看[一人舱装卸与换装](../../crates/engine-client/scenarios/skirmish-pack/rules/passengers.ini)和[三路输入回归](../../crates/engine-client/tests/yr_core_equivalence/gunners.rs)。
