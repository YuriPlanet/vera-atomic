# 技能、生产与经济

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

从[施法主体](#施法主体和授权)和[技能设置](#技能设置)开始。要排队或出厂，添加[生产队列](#生产队列)。采矿、卸货、折扣与回收见[资源与胜负](#资源与胜负)。[电脑玩家](#遭遇战-ai)可用同一套命令请求技能。

## 技能

### 施法主体和授权

`Subject=Entity` 是缺省值，由实体显式挂载。`Subject=House` 让玩家本人发起操作，适合无建筑的侦察、地图奖励和全局增益。玩家技能用 `TriggerMode=Active`，只能使用玩家账户。不能同时挂给实体，也不能借用隐式发射点、实体库存、移动、自动索敌或生产工位。需要位置时由步骤选择地格或实体。

`StartCondition` 检查能否启动，临时不满足不会撤销已经接受的选点。需要随授权消失而作废时，使用 `GrantTag` 指定玩家标签。`Eff_SetTag(OwnerHouse,标签,false)` 会同时撤回同一玩家依赖它的待执行操作，未生效的预付按原账户结清。玩家标签与实体同名标签属于不同作用域。仅在首个来源出现时设置玩家标签并启动计时，用 `OnHouseTagChanged` 在最后一座来源消失时清除标签、撤销计时和清空就绪量。

[运行原稿](../../crates/engine-sim/tests/c1_subject.rs)中的 `SCAN` 使用一次性玩家额度，`ACCESS` 用事件和玩家标签组合多个设施共享进度。控制方、主体、会话、步骤和重选代次必须全部一致。

`PublicActivation=yes` 只适用于允许主动请求的技能。第一次有效提交时可以向其他玩家[广播技能 ID](07-audio-and-eva.md)，待选点、充能、拒绝和取消均不触发。它和 `PublicTimer` 的授权相互独立。只需本方语音时选 `Event:Activated`。参见[实战设施](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini)及[无施法来源位置的播报回归](../../crates/engine-client/tests/yr_core_equivalence/support/strategic.rs)。

### 生产单位

- 在工厂的 `Abilities` 中列出生产技能，用 `ProduceEntity` 指定产物。
- `TriggerMode=Active` 允许玩家下令。要把技能显示在侧栏上，另行[添加按钮](08-interface-and-controls.md#侧栏按钮)。
- 下例每次训练耗时 30 帧，最多容纳 5 个订单。出口被占用时，产物会等待空位。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Entity:Barracks]
Abilities=TrainScout                 ; 技能列表

[Entity:Scout]
Vitality.MaxHP=100

[Ability:TrainScout]
TriggerMode=Active                   ; 主动入口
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
| `Subject` / `GrantTag` | `Entity`（默认）或 `House`，可选玩家标签 | 主体决定谁执行操作。玩家技能可通过标签持续授权 |
| `Dispatch` | `All` / `Nearest` / `LeastBusy` | 允许主动实体技能接收多选请求，分别派给全部、距目标最近或负载最低的合法执行者。缺省不开放多选请求 |
| `TriggerMode` |  `Active` / `Auto` / `Active,Auto` / `Vacancy` | 主动与自动可共存。缺省仍允许事件入队。缺位触发单独声明 |
| `StartCondition` | `Condition` 列表 | 启动前置条件 |
| `AbandonWhen` | 一个条件名，仅限队列 | 成立时撤销未放行订单，见[队列撤权](#order-revoke) |
| `SearchArea` | `SearchArea` 名 | 实体/地格目标的武器索敌范围；可与自动或手动入口组合 |
| `RangeElevation` | 可选的 `Planar(层差,增量,上限)` 或 `Spatial(层差,增量,上限)` | 要求非方形 `SearchArea`。仅在地对地时使用。向低处射击每满指定正整数层差增加一档，增量和上限均在 (0,64] 格内。前者按水平距离判定，后者将已限幅的水平增量和正高差合成斜距增量，再按球形范围判定 |
| `SelectCondition` | `Condition` 列表 | 候选目标选择阶段求值，可引用 `Target`；与 `StartCondition` 分别在各自阶段判断 |
| `TargetFilter` | `Filter` 名 | 目标合法性校验 |
| `Burst` / `BurstDelay` | `1..256`（缺省 1）/ 非负整数帧（缺省 0） | 连发次数与间隔；单发间隔必须为零，多发间隔必须为正 |
| `ChargeTime` | 非负整数帧（缺省 0） | 蓄力或工时总帧数 |
| `ChargeCondition` | 一个条件名或内联条件，缺省总是蓄力 | 仅适用于 `ChargeTime>0` 且没有 `QueueManager` 的直接技能。开工快照只取一次条件值。真时取完整工时，假时直接跳过蓄力。连发各发沿用本次取值。费用、资格和提交仍使用同一技能 |
| `ChargeModifier` | `BuildSpeed` 或 `RechargeSpeed` | 指定工时倍率，未写时固定为 `RechargeSpeed`，是否绑定队列不改变其含义。队列生产的 `BuildSpeed` 由规则包的 `YRBuildStructure` / `YRTrainUnit` 显式绑定。该选值同时控制启动、暂停恢复和后续推进 |
| `Cooldown` | 非负整数帧（缺省 0） | 武器每次中间发成功均写入短间隔，成功末发写入完整冷却。中断不会撤销已写的截止帧 |
| `CooldownKey` | 技能名，缺省为自身 | 指定同一施法者的[共享冷却键](#多个技能共用冷却) |
| `Cost` | 1–16 项 `计数器(正整数)`，逗号分隔 | 仅限 `House` 或 `Entity` 计数器。同账合并后须在有符号 64 位正整数范围内。与 `CostMode` 成对声明 |
| `CostMode` | `Prepay` \| `DuringCharge` \| `PayOnCast` | 启动时预扣、按工时分期、首次有效提交时付款。每个付款点的全部应付款一起校验 |
| `CostScope` | `Shot`（默认）或 `Operation` | 分别按发或整轮结算。须配合 `Cost` 和 `CostMode` |
| `CostScale` | 数值表达式名 | 有正工时的队列技能使用 `DuringCharge` 时可[按开工倍率锁价](#费用和取消订单) |
| `CastSteps` | `CastStep` 列表 | 顺序执行的多段选点/自动搜寻步骤（可与 `QueueManager` 组合，完成工时后再选点） |
| `QueueManager` | `QueueManager` 名 | 绑定生产/研发队列（研发可只配 `Effects` 而省略 `ProduceEntity`） |
| `ProduceEntity` | `Entity` 模板名 | 生产出的实体模板 |
| `ProductPlacement` | `Target`、`Exit`、`Exit(帧数)`、[受控出厂](#exit-track) 或 [带交接的出口](#product-handoff) | 需要 `ProduceEntity`。出口延迟范围 0–65535。队列充能完成并取得执行者后才开始等待，暂停冻结剩余帧，撤单走原退款，堵门只重试出口。`Target` 用最终输入或触发目标，`Exit` 依序尝试队列的非空 `ExitOffsets`。省略时，有出口的队列取 `Exit`，其他取 `Target`。只有出口模式派发 `OnProducedFromFactory` |
| `EjectEffect` | `Effect` 列表 | 普通出口在产物出生后、`OnProducedFromFactory` 前执行。`Track` 在解除控制时执行（`Child` 为产物，`Source` 为工厂） |
| `DataLink` | `DataLink` 列表（最多 16） | 建立父子数据链 |
| `Effects` | `Effect` 列表 | 最终提交效果 |

实体通过 `Abilities` 的声明顺序确定自动能力的选择优先级；同一能力不能重复挂载。需要同时筛选区域和技能目标时，分别配置 `[SearchArea]` 的 `TargetFilter` 和 `[Ability]` 的 `TargetFilter`，两者都会参与判断。

### 一次下令给多个执行者

`Dispatch` 适用于主动实体技能。可以无目标，也可以由第一步取得唯一一次外部输入。排队技能只支持无目标派发，选最近者必须有目标。此项决定仿真可接收的命令，不会自动创建按钮。

同一条命令的重复成员只算一次。已失效的成员跳过，仍有效但属于其他玩家的成员令整条命令失败。选最近按平面距离，按负载选人时比较排队数量或该执行者当前的操作数，同分取身份较小者。执行者各自预检和支付。若要所有人一起成功，应使用一个技能统一预检。

[运行夹具](../../crates/engine-sim/tests/b3_shared_payment/dispatch.rs)中，三名成员各有一发弹药，玩家共 150 资金，每次需 100 和一发弹药。多选摘要给出 3 名自身就绪、预计可发动 1 名。发动后变成 2 和 0。摘要不预扣资源，延后支付的费用不报预计人数。受理结果按输入序号查询，不能把已受理当成已生效。

配置 `DataLink.Forward` 后，预览与执行按同一关系扩展候选。两条关系指向同一成员只产生一次申请。原生移动和战斗命令先校验原选区，只有受理的来源能转发。内部自动动作、返航和转发动作都不触发下一跳。查找关系或检查条件超出预算时放弃整批附加成员，保留原移动或战斗命令。多选技能须先取得完整候选再申请。见[关联回归](../../crates/engine-sim/tests/b3_shared_payment/routing.rs)。

### 多个技能共用冷却

`Cooldown` 是本次技能提交后写入的时间，`CooldownKey` 用另一个技能的 ID 标识同一施法者上的冷却。省略键时用自身 ID。键是直接索引，不递归继承另一个技能的配置。声明键必须同时声明冷却。换装、切换精英武器不会绕过已写入的截止帧，不同实体及复用槽位不共享。参看[一人舱装卸与换装](../../crates/engine-client/scenarios/skirmish-pack/rules/passengers.ini)和[三路输入回归](../../crates/engine-client/tests/yr_core_equivalence/gunners.rs)。

### 多次选点

选点命令携带当前施法编号、从零开始的步骤号和本步选点代次。窗口与自动输入从当前等待状态取值。首个合法选择进入处理后，同帧再次点击不能覆盖它。上一步的旧点击不能用作下一步的目的地。落点受阻并重新开放选点时，代次递增，即使障碍物已移走，重发旧命令也不会传送。预算延期保留已受理的输入与代次。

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
| `RequireVisibleStatus` | 仅适用于 `Input=Entity`，要求施法方能观察目标上的指定有效状态。上下文操作、点选、接近与到达时均复核。同属一方或已识别建筑本身不能代替状态探测。见[工程师拆弹](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) |
| `AutoSearchArea` | 自动入口（AI/自动队列）选点所用的 `[SearchArea]`（须同时配 `Input`） |
| `CaptureOrigin` | 必须配 `CaptureArea`。缺省 `Selected` 取本次选择，`Previous` 在当前步重查上次输入处的成员，相对偏移也从上次输入处计算 |
| `AutoSearchOrigin` | `Self`（默认） \| `Previous`（须配 `AutoSearchArea`）。两种 Previous 都要求前面有输入步骤。显式表面点保留层和精确坐标，普通地格使用地面格心，实体按原身份重新验证可见性并取当前位置 |
| `Effects` | 本阶段提交效果 |

> **退款与清理语义**：手动取消或实体付款者死亡/易主时，按尚可退款实付金额退回原账户（受 `Counter.Max` 限幅）；已实际生效的发射不因后续失靶或移动打断退款。

## 生产队列

### 共用工厂和并行生产

- `Scope=Entity` 时，每座工厂各有一条队列。`Scope=House` 时，同一玩家的工厂可以共用队列。
- 增加 `Capacity` 只会增加可排队的订单数。需要同时生产多个单位时，请一并提高 `Concurrency`。

| 字段 | 值域与缺省 | 说明 |
| :--- | :--- | :--- |
| `Scope` | `Entity`（默认） \| `House` | `Entity` 每厂独立队列；`House` 同一玩家共享队列，主厂忙或损毁时按槽位切同 House 可用后备厂接手 |
| `Concurrency` / `Capacity` | 各为 `1..=256`，缺省均为 1 | 并发工位数不得超过订单总容量，后者含待出厂订单 |
| `ExitOffsets` | `Offset(x,y)` 列表（最多 256，`-64..64`） | 工厂出厂探测偏移顺序 |
| `RallyOffset` | `Offset(x,y)`（`-64..64`） | 默认集结相对偏移（玩家显式设定集结点优先） |

- **事件申请**。事件调用 `Eff_EnqueueAbility(主体,能力)`。工厂技能进入原有队列。没有工位时，允许申请无需手动输入、无产物的主动技能。实体必须挂载该技能，玩家必须满足玩家主体与授权约束。受理、预付和撤权与手动施放共用同一操作。
- **手动暂停**：通过命令或侧栏右键暂停/恢复订单；手动暂停期间不扣款、不出厂，且资金恢复或工厂变更不会自动解除手动暂停。

### 费用和取消订单

有正工时且采用 `DuringCharge` 的队列技能可以在 `CostScale` 引用具名数值表达式。按发起方在首次能以正速推进时锁定倍率，尚缺首笔资金也会锁价。零速等待不锁价。此后暂停、继续或丢失折扣均沿用该订单报价。各费用行分别向下取整，倍率下限为零。只允许不依赖实体和战斗上下文的受检输入（含 `OwnedCount` 与常量底数的 `PowInt`）。取消按实付额和退款策略结算。

生产速度通过 `ChargeModifier` 接到已有工作时钟。改变速率前先按旧速率结转工时，余下工作按新速率推进。运行时用例见[开工计价测试](../../crates/engine-sim/tests/production/opening_price.rs)，覆盖两笔订单分别锁价、多费用、零价和中途变速。

一项技能可以同时花费玩家资金和实体弹药。[组合费用运行回归](../../crates/engine-sim/tests/b3_shared_payment/bundles.rs)中的 `Cost=Wallet(30),Ammo(2),Wallet(30)` 与 `Cost=Ammo(2),Wallet(60)` 编译结果相同。启动预付有一项不足就拒绝受理。已经受理的操作等待资金时，任一项不足都不扣本期其他费用。补足后复查全部账户。分期按已完成整帧工时逐项向下取整，只结算相对上次的差额。

首次产生有效结果即消耗本次费用。此前取消只退实际预付和已扣分期。纯选点、捕获、没有改变结果的写入和被拒绝的事务不算有效提交。第一步已改变目标状态时，后续选点失败或取消不会再次扣费或返还首步费用。[多步及自毁回归](../../crates/engine-sim/tests/abilities/operation_refunds.rs)同时覆盖同桶移除与退款。

队列工位驻留至最后一发完成。`CostScope=Shot` 按发结算，`Operation` 按整轮结算。每发按 `ChargeModifier` 指定的倍率推进工时。即时武器的费用跟有效效果同次提交。空地开火遵循[战斗与弹头规则](04-combat-and-events.md)。[冷却和中断回归](../../crates/engine-sim/tests/b4_cooldown_retry.rs)覆盖技能换装、连发、弹药和槽位复用。

`YRStrafingRun` 选用 `PayOnCast` 和 `Operation`，首发前失效不扣款，首发成功后被拦截不退款。后续发次仍受目标、授权与取消约束。

普通 `Exit` 出口确实被堵时下一帧重试。出厂检查预算用完时保留原到期顺序。按有效提交扣款的技能若只向已满计数器增加数值且没有其他效果，既不收费也不启动冷却。自动索敌的即时技能无论有无费用，重复设置已有标签均不消耗这次出手机会，直接效果和序列效果遵循[同一判定](../../crates/engine-sim/tests/abilities/unified_abilities/m4c_weapon_cost.rs)。[运行回归](../../crates/engine-sim/tests/production/burst_lifecycle.rs)覆盖两类作用域、三种费用模式、并行工位与资金等待。

遭遇战预设 [YRPowerPenalty](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/power.ini) 使用 `PowerPenalty.Group` 指定生产线的在线标签，`PowerPenalty.Period` 设采样间隔。只统计本方已落位且开关开启的同组设施。低电按供需比限制在 0.5 至 0.8，满电倍率为 1。每多一座同组工厂，工作速率乘 1.25。手动关闭的工厂立即停工，其他厂的速率在下个采样点更新。

<a id="order-revoke"></a>

### 队列撤权和来源关联

`AbandonWhen` 仅可用于带 `QueueManager` 的技能。它引用一个条件，**成立才撤单**。启动校验只决定能否下单。生产推进前按发起 House 对活跃订单检查持续资格。尚在排队、付款或已付等待出口的订单允许撤销。正在执行提交、已放行的产品不回滚。撤销沿用队列释放、会话取消与已付金额退款路径，同一笔最多退一次。条件预算不足时保留订单并报告 `AdmissionWorkLimit`。用例见[撤单回归](../../crates/engine-sim/tests/production/abandon_when.rs) 和[实验室授权](09-presets-and-examples.md#lab-grant)。

<a id="product-handoff"></a>

### 完工产品随生产者交接

`ProductPlacement=Exit(39,Transfer)` 将完工后的等待和堵门重试纳入同一张订单。只用于有出口的单件、无目标输入的队列生产，延迟必须为正。可免费、预付或按进度付费，不能留到放行时收费。无交接需求时直接使用 `Exit` 或 `Exit(帧数)`。

只有已结清、正在放行或等候出口的产品随易主转交。保留产物、名额与剩余等待，旧持有者不收退款，新持有者不再付费。若接收方队列已满，保留双方原有的已付清订单，容量和生产限额继续约束后续下单。未完工订单仍按取消规则处理。使用 `Exit` 时实际出厂才分配实体，出口阻塞期间不会提前作战。参见[交接回归](../../crates/engine-sim/tests/production/production_during_charge/handoff.rs)。交接保留原订单编号。查询、暂停与取消在授权队列内按编号定位，不要求接收队列按编号排序。

<a id="exit-track"></a>

### 受控出厂

在有地图的单件生产技能中设置 `ProductPlacement=Track(1,Offset(2,1),Door(39,14,2),Drive(-670,-68,68,7),Lift(4,2),Tether(256,Transfer),Scatter)`。标准包用 [YRDockingBay](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/production.ini) 封装。产物需要单格地面运动器或能垂直起飞的飞行运动器。服务槽与受控通道互斥。

| 参数 | 含义 |
| --- | --- |
| 首项、`Offset(x,y)` | 完工到创建的延迟及相对生产者的起点。坐标范围 −64 至 64 格。队列首个 `ExitOffsets` 是唯一出口，不能与起点重合。出口在建筑占地内时用 `Footprint.Passable` 放行。 |
| `Door(duration,period,jitter)` | 开和关分别用 duration 帧。每隔 period 加 0 至 jitter 帧检查，先清出口，再等门打开。 |
| `Drive(x,y,samples,cost)` | 首个采样相对出口中心偏移 x、y，单位为 1/256 格，范围 −16384 至 16384，不能同时为零。地面段按运动器速度推进，每超过 cost 个同单位距离消耗一次采样，共 samples 次再加终点。 |
| `Lift(landable,hover)` | 垂直升空时，以首选高度除以对应分母。可落地和持续悬停分别使用前后两项，实际离地高度严格超过阈值才解除控制。 |
| `Tether(radius[,Transfer])` | 生产者消失时，已开始运动且离起点至少 radius 的产物可脱离。半径为 1 至 65535，单位为 1/256 格。可选 Transfer 允许移交已结清的订单或仍停在厂内的实体。已开始运动的产物保留原主。 |
| 末项 `Scatter` | 可省略。没有手动集结点或目标恰好是出口时，在交接帧按八邻域顺序找可用空格给集结效果。找不到或未启用时沿用队列的 RallyOffset。 |

帧数、样本数、步进开销和分母均为 1 至 65535。抖动和不带交接的创建延迟可为零。创建时立即腾出工位、登记视野并通知 `OnProducedFromFactory`。出厂动作占用宿主通道，后续订单可以充能。门口被堵时请求让行并等待。`Eff_MoveTo(Child,RallyPoint)` 在解绑时使用出生时保存的目标。参见[规则依据和逐帧验收](../reference/exit-track.md)及[纯 INI 用例](../../crates/engine-sim/tests/production/production_during_charge/track.rs)。

### 产物继承工厂效果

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
| `Forward` | 可选，缺省不转发。按逗号列出 `Move`、`Patrol`、`AttackMove`、`Stop`、`Guard`、`Attack`、`ForceAttack` 或 `Dispatch`，不允许重复。只向已激活、同属一方且在场的直接成员转发。成员仍须通过各自命令检查。`Dispatch` 只扩展多选技能的候选，不能给成员授予技能。 |
| `RetainQueue` | 产物存活并保有链接期间继续占用来源队列的一个名额。要求单次生产、同一条实体级队列、无服务槽，每次生产最多一条保留名额的链接，不能转接给其他来源。 |
| `ReuseDelay` | 失去成员后等待几个逻辑帧再开放名额，缺省立即开放。每次损失独立计时，等待结束才可重新下单，工时另计。`FollowTransform` 同时保留存活成员与剩余等待时间。 |
| `Condition` | `Condition` 列表（来源标签变化后按预算重算子体增益） |
| `ApplyToChild` | 来源在链期间向子体施加的状态/贡献 |

### 已有实体之间建链

`Eff_LinkEntities(Source,Self,Link_FlightGroupLink)` 在[空袭机群的出生事件](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/soviet.ini)中把本次派遣来源与新实体按具名 `DataLink` 关联。用来源句柄区分同时派出的不同机群。建链与断链沿用同一套代际检查和来源失效策略。

- `Eff_VisitLinks(Self,Home,Release)` 从指定实体的 `DataLink` 反向索引选取仍在场的有效成员，逐个绑定 `Target` 执行具名效果。按槽位稳定排序，保留原来源与施放方，过滤代际已失效、链路未激活及容器内的成员，检查整段反向列表计入写入预算。可用于回收随从、编队共享效果及宿主失效后的归属转交。纯 INI 回归见[宿主与成员](../../crates/engine-sim/tests/production/gather/retention.rs)。

## 趋近施法与在图服务

`Context=yes` 使手动技能的第一个实体输入步骤参与鼠标上下文选择。它只决定如何选目标。`Approach` 单独决定到哪里提交，要求 `Input=Entity` 和 `TargetFilter`。

- 省略 `Approach` 直接使用当前施法位置。`Approach=Adjacent` 经过实际足迹邻格的占格及连通性检查，到达邻格后复验，适用于拆弹等近身操作。
- `Approach=Enter` 在到达邻格后继续沿地面运动器进入可达的足迹格，抵达格心才提交。目标保留原占地，进入者保留返回用的邻格。中途改令、目标失效、易主或条件不再满足都不施放，也不消费施法者。是否消耗施法者由效果链决定。[工程师原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini)

### 服务槽与自动补充

地面入坪服务与空中补给的入口不同。地面来访者先取得可用位置并行驶入坪。到位后才能按周期执行实际治疗及收费，旁边路过或等待不会扣款。[维修与退出回归](../../crates/engine-client/tests/yr_core_equivalence/repairs.rs)检查槽位、资格和出口，[占领后的前哨站](../../crates/engine-client/tests/yr_core_equivalence/support/field_ops.rs)另验资金不足及恢复。

服务队列沿用 `ExitOffsets`，每个出口是一个独立槽位。必须同时声明位置、资格标签、资源、周期和信号，禁止配置 `RallyOffset`。其余选项按需组合。

| QueueManager 键 | 作用 |
| --- | --- |
| `Service.Offset` | Offset3(x,y,z) 在出口格心的亚格偏移，横纵绝对值小于半格，高度 0–64 格 |
| `Service.Facing` | 停靠朝向（0–65535），缺省取宿主朝向 |
| `Service.ClientTag` | 受控飞行产物必须具有的标签，要求正升降速率和高于槽位的巡航高度 |
| 服务出口 | 服务槽与普通出口共用宿主的 `ExitSurfaces` 限制，按实际停靠格过滤。无合法服务槽时拒绝新增预约，已付普通订单则在出口受阻时等待。 |
| `Service.RetryDelay` | 独立飞行客户失去原服务槽且当前没有己方可用空位时，按此正帧间隔重试。占用、在途预约及排队订单共用容量校验。见[空指部原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini) |
| `Service.Resource` | 产物上的实体计数器，大于下限可出发，到达上限停止补给 |
| `Service.Period`、`Service.Pulse` | 正周期和挂在产物上的同名自定义信号事件。由事件条件和效果决定能否补充与补充量 |
| `Service.Dispatch`、`Service.Release` | 同时启用时分别为检查指令的周期、放行最小间隔。要求正帧数和实体队列 |
| `Service.OffMap` | 缺省 no。yes 让停靠机体离开空间索引，不提供视野，需要启用宿主派发 |
| `Service.MaintainFull` | 缺省 no。yes 在落地后立即计维护周期，等待资源补满且修复才可出发 |
| `Service.Dependent` | 缺省 no。yes 让出击中的成员也随宿主损失或易主而移除 |
| `Service.VacancyDelay` | 缺省无自动补充。配置正帧数时，只接受 `TriggerMode=Vacancy` 的出口产物。宿主只挂一条接管派发或空位的技能，作用域为实体。初配立即申请，后续从实际损失帧开始计时 |
| `Service.QueueVacancies` | 缺省 no，直接提交。yes 让缺位申请与同组其他工作争用工位，此时可以声明 `ChargeTime`。已满编和返航维护不申请 |
| `Service.TargetFilter` | 对宿主指定的实体目标再次过滤。配置此项时不能用空地命令替代实体目标 |

普通生产模式下，已下单数量占用容量，出厂后由向量实体保留宿主代际句柄与槽号，离场期间不腾位。缺省停靠仍在图上。独立机体在空中失去宿主会寻找同队列的己方空位。没有可用空位时，配置了重试间隔的机体继续等待，否则移除。服务对象的发射消耗仍由技能费用处理。可用 `Side(OwnerHouse)` 读取玩家的国家编号，给按钮与技能声明一致的国家条件。[运行原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini) · [四槽测试](../../crates/engine-sim/tests/production/service.rs)

补充技能只生成指定出口的产物，可配置启动条件与费用。到期前不占用工位、不扣费。条件未满足时保留原缺位，条件发生变化后重新检查。出口数决定可拥有多少机体，队列容量约束在途订单，两者可不同。手动指令和其他事件不能插入缺位申请。[实战预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/production.ini) · [付费与共享工位回归](../../crates/engine-sim/tests/m10_3_d2_service/vacancies.rs)

启用 `Service.OffMap=yes` 的机体回收后脱离战场索引，原槽不释放。维护时钟只对现有机体执行补给与治疗。宿主易主仅使原先有机体的槽位新计战损，之前未补齐的槽保留截止帧。[实战参数](../reference/skirmish-parameters.md#m10-3-d)

## 资源与胜负

### 采矿和卸货

- 矿车用 `RouteCycle.Resources` 指定矿种，用 `RouteCycle.Counters` 指定对应的载货量。两份列表按顺序一一对应。
- `RouteCycle.DepotFilter` 决定矿车返回哪座精炼厂。到达卸货位置并完成等待后，`RouteCycle.Signal` 指定的事件将货物换成资金。
- 装卸时间、固定入口、续采范围和共享容量只适用于瓦片资源。配置固定入口后，可选中有货的矿车，点击己方可用精炼厂提前交货。
- 实战包把采集和卸货的公共设置封装在 [YRHarvestOre](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/economy.ini)。超时空采矿车的两种货物合用 20 单位容量，默认每单位矿石 25、宝石 50，满仓纯普通矿在没有加成时入账 500。增长与扩散见[矿区设置](02-entities-and-world.md#矿石生长和扩散)。

**在 [economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini -->
```ini
[Entity:CMIN]
@Preset=YROrderTracking(),YRLoadPassengers(),YRVehicleSlot()
RouteCycle.ReturnMotion=Motion_ReturnShift
RouteCycle.TransferRange=50
@PublicBinding=yes
Locomotor=Motion_Track
Vitality.MaxHP=1000
Vitality.Armor=Medium
Vision.Radius=4
Tags=Radiation_RadImmune,Combat_Unit,Radiation_FieldRecipient,Combat_Crusher,Match_Asset,Combat_Machine,Transport_UnarmedDelivery
Statuses=State_Regenerating,State_VehicleDamagedSpeed
Events=Combat_CrushInfantry
HarvestOre.Ore=Counter_ChronoOre
HarvestOre.Gem=Counter_ChronoGem
HarvestOre.Capacity=20
HarvestOre.Unload=Event_ChronoUnloadCargo
HarvestOre.OreEvent=Event_GatherOre
HarvestOre.GemEvent=Event_GatherGem
```

| 字段 | 说明 |
| :--- | :--- |
| `RouteCycle.Resources` | 瓦片资源 `[TileResource]` 列表（与 `Counters` 数量一一对应；与实体来源二选一） |
| `RouteCycle.SourceFilter` / `SourceSignal` | 实体来源筛选与到达信号（配合 1 个 `RouteCycle.Counters`） |
| `RouteCycle.Counters` | 实体自身挂载的 `Entity` 作用域载荷计数器 |
| `RouteCycle.DepotFilter` | `[Filter]` 名，筛选同 House 可停靠卸货建筑 |
| `RouteCycle.SearchRadius` | 空载自动找资源的半径（正整数格，包含边界，按曼哈顿环搜索），省略时搜至地图边界。没有候选时等待重搜。手动指定的合法资源格不受此半径限制。 |
| `RouteCycle.ReturnEmpty` | 默认 `no`。启用后要求 `DepotLink` 和 `SearchRadius`。搜索完成仍无资源时空载返回绑定宿主，抵达后触发交付信号，可在同一桶转移货物和进入容器。失去链接停止任务。 |
| `RouteCycle.RecallTag` | 启用 `ReturnEmpty` 时可指定。已绑定的宿主带有此标签时召回正在外出的成员，包括空载成员。 |
| `RouteCycle.RescanAfterUnload` | 默认 `no`，保留上次采集目标。设为 `yes` 时，在最后一份货物卸完后从交货处重新找资源。不能与要求交回宿主的 `ReturnEmpty=yes` 同时启用。以上四项仅用于瓦片路线。 |
| `RouteCycle.ResumeOnIdleGuard` | 默认 `no`。启用后，区域警戒已到岗且没有可攻击目标时恢复路线。正在追击、玩家主动停止和当帧索敌预算不足均不会触发。 |
| `RouteCycle.DepotLink` | 可选的 `[DataLink]` 名。只向本单位在该链上仍有效的来源交货，来源还须满足归属、落位和 `DepotFilter`。适用于固定母站、专属补给点或随行回收车。未指定则从符合筛选的设施中择优。来源失效时保留货物，`Keep` 只保留贡献，不能向复用旧槽位的新对象交货。 |
| `RouteCycle.Signal` | 停靠并完成等待后触发的 `OnCustomSignal` 事件 |
| `RouteCycle.LoadTicks` | 默认 `0`，按瓦片的 `Interval` 采集。正值表示停在目标格后每隔指定逻辑帧触发一次该资源的 `Pulse`。路过不触发，离格重新计时。 |
| `RouteCycle.UnloadTicks` | 从有效停靠开始到发送卸货信号的逻辑帧数，默认 `0`。实际触发时间受 `Period` 的检查间隔约束。 |
| `RouteCycle.DockOffset` | 可选。用 `Offset(4,1)` 指定相对建筑锚点的唯一入口。两轴各允许 −64 到 64，入口须可通行。省略时搜索建筑周边。 |
| `RouteCycle.ReturnMotion` / `RouteCycle.TransferRange` | 返程专用的传送运动器与正整数格数。须同时指定 `RouteCycle.DockOffset`，抵达后仍按停靠与卸货规则结算。见[返厂](03-movement-and-pathfinding.md#独立资源时钟与返厂) |
| `RouteCycle.ReverseApproach` | 可选。依赖指定入口。取非零八邻格方向，如 `Offset(-1,0)` 表示倒向地图负 X。进站停稳后按移动器转速朝相反方向对正，再计卸货时间。保证移动器可转向。省略时不要求朝向 |
| `RouteCycle.ContinueRadius` | 本格采尽且已有载荷时继续搜索的曼哈顿距离，单位为格。默认 `0`，直接返程。 |
| `RouteCycle.SharedCapacity` | 可选正整数。各载荷计数器高于下限的部分合计占用容量。瓦片与计数器转入按同一批次剩余空间限量。仓内互转仅计净增长，直接改计数器仍遵循各自上下限。 |
| `RouteCycle.MixResources` | 瓦片路线默认 `no`。`yes` 允许续采时搜索其他已声明矿种。与共享容量独立。 |
| `RouteCycle.Period` / `AutoStart` | 调度周期（正整数帧）与出生是否自动开采（`yes \| no`） |

- `YRHarvestOre` 的 `HarvestOre.SearchRadius` 默认为 48 格，`HarvestOre.ContinueRadius` 为 6 格，`HarvestOre.RescanAfterUnload` 为 `yes`。因此卸货后若近处有空矿位，采矿车会去近处，即使上一处仍有余矿。`YRAircraftSortie` 用 `AircraftSortie.Radius` 同时指定空载和续采范围，空载也要返回所属设施。参见[两种采矿车回交](../../crates/engine-client/tests/yr_core_equivalence/field/delivery.rs)及[指定目标与搜索边界](../../crates/engine-sim/tests/production/gather/route_search.rs)。
- 采矿脉冲用 `Eff_TransferTileCounter`，卸货结算用 `Eff_TransferCounterScaled`。正整数基础单价和可选 `Limit` 分别指定每份入账额和一次最多转出多少份。`Scale` 可引用按收款方计算的 `ValueExpr`，`Remainder` 指定独立 House 结转计数器；`YRHarvestOre`/`YRAircraftSortie` 默认把矿石与宝石分别接到 `Value_HarvesterOreScale`/`Value_HarvesterGemScale`（每座已落位 `GAOREP` 加 25%）与 `Economy_OreBonusCarry`/`Economy_GemBonusCarry`，一次交与分次交均按确定性定点累计。
- 收款目标为 `OwnerHouse` 或 `SourceHouse` 时可成对传入 `Scale` 与 `Remainder`。前者引用具名数值表达式，按事件前态求倍率。结果不为正时不成交。后者引用专用 House 计数器，初值和下限为 0，上限为 4294967295，不能带仓储或与本笔借贷计数器重名。同一玩家共用该计数器的交易共享 Q32.32 小数，独立渠道请分别声明。只对实际成交数量结转，超出上限、丢弃的余货和内部调仓不重复计价。
- [回收入账](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/production.ini)在 `OnEnterContainer` 以进入者为主体，按其生产倍率定价，以 `SourceHouse` 指向接收设施的所属方。盟友交付时两者可以不同。[研磨厂](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini)分别访问乘员和附着物。使用 `OwnedCount(Structure_IndustrialPlantActive,Target)` 按每个对象自己的工业工厂数量结算，收款方仍为研磨厂所属玩家。
- 纯 INI 回归见 [分批交矿](../../crates/engine-sim/tests/production/economy_transfer.rs) 与 [仓储容量](../../crates/engine-sim/tests/production/reserve.rs)。单价 25、倍率 1.25 时连续四次交一份，实收依次为 31、31、31、32。

### 从属采集与迁矿

- 移动设施可挂 `@Preset=YRMobileRefinery(Mobile=SMIN,Condition=Structure_BuildingPlaced,Counter=Structure_Placed)`，从属采集、形态替换和真实行驶各用原有执行路径。默认每 150 帧核对近 8 格与远 48 格，落脚点到矿格的距离加 3 须小于当前距离。无目标保持原位。手动收起不带目的地。
- 使用[地格查询](02-entities-and-world.md#搜索地格和放置对象)的 `Site.Template` 选址时，先按直线距离、同行列顺序选最近资源，超过 `MaxCandidates` 放弃。再在其周围 `Site.Radius`内检查完整足迹和地面租约，跳过有矿的落脚点。可选 `Site.KeepWithin` 与 `Site.MinGain` 以格计，零表示不限制。只返回预选落脚点，抵达时重新校验。
- `Eff_TransformEntity` 的 `Inherit=TargetCell` 把查询结果传给新实体出生事件。用 `Eff_MoveTo(Self,TargetCell)` 行驶，缺少目标时不下令。地面普通移动到达末个路径点才投递 `OnReachTarget`，停止、改令与不可达不视为成功。详见[采集回归](../../crates/engine-sim/tests/production/gather/retention.rs)和[实战规则](../../crates/engine-client/scenarios/skirmish-pack/rules/economy/mining.ini)。

### 按余额提取

`Eff_TransferCounterScaled` 可指定 `Share`，取值大于零且不超过 100%。按可用来源余额计算份额，向下取整后仍受单次上限及目标容量约束。未成交部分保留在来源。该字段和调整收款倍率的 `Scale` 独立。参见[情报效果](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini)的 `Specialist_CompromiseReserve` 和[奇数余额回归](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs)。

### 出厂价值与回收

[YRTrainUnit](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/production.ini) 默认取标准价的一半。用 `TrainUnit.SalvageShare` 改比例，`TrainUnit.SalvageCap` 限制折扣前的整数基值。超时空伊文的配置取全额再封顶 500。回收提交时读取该产品的 `TrainUnit.Scale`，因此工业工厂只影响声明相应倍率的产品。受益方沿用已有余数计数器，产物移除与入账同桶提交。

同一组回归还验证有无折扣、显式上限、未配置基值的 50% 回收和实际到账金额。

### 胜负规则

- 在 `[Event:名称]` 中用 `Eff_DefeatHouse(OwnerHouse)` 判败。`Eff_VictoryHouse(OwnerHouse)` 只让该玩家获胜，`Eff_VictoryHouse(Global)` 同时让所有仍在对局的玩家获胜。终态不会被后续事件覆盖。
- 指定标签的最后一个持有者离开时，`OnHouseTagChanged(标签,Lost)` 在帧末复核。同帧变形或补回资格不会触发误判。`OnHouseTagChanged(标签,Any)` 订阅实际净增减，`TagDelta()` 给出该次的带符号人数差。最后一人离开时两类订阅按同一事件前态求值。延迟交付时合并未处理变化。`YRMobileGenerator` 用 `MobileGenerator.Group` 绑定包内显式声明的共享标签，`MobileGenerator.Amount` 正数发电、负数耗电，同组在不同形态中使用相同数值。见[可运行测试层](../../crates/engine-client/scenarios/skirmish-pack/testing/mobile-power.ini)。首次战败派发一次 `OnHouseDefeated`。可用 `Eff_VisitOwned(OwnerHouse,标签,子效果)` 批量清理，包括非空间成员，子效果的 `Target` 为匹配实体，玩家集合没有空间原点，`AreaDistance` 为零。以实体为起点则仅遍历在图成员，按原点计算距离。
- `ActiveCount(House)`、`ActiveCount(Alliance)`、`ActiveCount(Side)` 分别统计尚在对局的玩家、不同同盟和不同阵营编号。胜者也已进入终态。中立方通过实战包开局规则退出计数。实战包在失败事件后延一帧检查同盟数，同帧全灭不会判出赢家。

`[Diplomacy]` 可通过 `ChangeCondition` 指定在申请者 House 上求值的具名条件，`MinimumAlliances` 取 1–32，默认 1。加入已有同盟时按变更后的活跃组数复核，退出另立一组不受合并下限限制。没有声明该节的原生规则仅使用基础命令检查。遭遇战设为 2，自由交战另关闭变更条件。参见[实战规则](../../crates/engine-client/scenarios/skirmish-pack/rules/common.ini)与[三路运行回归](../../crates/engine-client/tests/yr_core_equivalence/room/outcomes.rs)。

## 遭遇战 AI

默认场景和 CnCNet 单机房间按[电脑席位表](../milestones/m11-ai.md#stage-3)加载对手。用 `--watch` 直接观战默认场景，或从 CnCNet 观战位开局。独立场景可用 `--ai` 显式覆盖。用 [M11 离线编译器](../milestones/m11-ai.md) 将 `aimd.ini` 与同源规则转换为原生战术库。可直接编辑 [Force、Script、Squad、Tactic 与 Commander](../milestones/m11-ai.md#原生配置)。

### 自动训练单位

- 在 `[Commander:玩家编号]` 中用 `Orders` 列出命令。示例要求玩家 0 已有可生产的兵营和战车工厂。可先展开基地车并完成相应建设。
- 每 8 帧检查一次。E1 少于 2 名且资金至少 200 时请求训练，MTNK 少于 2 辆且资金至少 700 时请求生产。实际下单仍须通过对应技能的准入检查。

**在 [ai-production.ini](../../crates/engine-client/scenarios/skirmish-pack/testing/ai-production.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/testing/ai-production.ini -->
```ini
[Commander:0]
Period=8
Work=20000
Orders=Production_Infantry,Production_Tank

[Order:Production_Infantry]
Kind=Request
Caster=GAPILE
Ability=E1_Train
Priority=30
When=OwnBelow(E1,2),CounterAtLeast(Economy_Credits,200)

[Order:Production_Tank]
Kind=Request
Caster=GAWEAP
Ability=MTNK_Train
Priority=30
When=OwnBelow(MTNK,2),CounterAtLeast(Economy_Credits,700)
```

### 命令类型

| `[Order]` `Kind` | 核心字段与语义 |
| :--- | :--- |
| `Request` | 向 `Caster` 发起 `Ability` 请求 |
| `Place` | 将已就绪蓝图按足迹自动寻找靠近己方 `Anchor`（可选 `Toward` 偏向矿区）的合法格落位 |
| `Rally` | 设置指定工厂标签的集结点 |
| `Balance` | 依据 House 结余、实体负载与停用标签，通过指定技能断开或恢复负载 |
| `Gather` | 指派空闲 `Unit` 标签采集单位前往收集 `Resource` |
| `Team` | 按 `Members=Count(标签,数量)` 抽取空闲单位组成小队集结攻移；可选 `AvoidThreats=yes` + `ThreatAvoidanceCoefficient` 启用 4×4 威胁图绕行 |
| `Cast` | 对满足条件的主动技能发起请求并提交后续选点目标 |

- `[Commander:N]`：`Period`（检查周期帧）、`Work`（单次预算，全帧共享上限 65,536）、`Orders`（最多 64 条规则）。`When` 支持 `OwnBelow`/`OwnAtLeast`、House `CounterAtLeast`、`CounterBelow`、`PowerAtLeast`、`PowerBelow` 与 `Condition(名)`；`Priority` 与 `Weight` 控制优先级与同级加权挑选。

- `PowerAtLeast(供电,用电,余量)` 和 `PowerBelow(供电,用电,余量)` 分别检查本方两项计数器的差值是否达到或低于指定余量，等于门槛时仅前者成立。
- `ThreatGrid=分区边长,正邻除数,斜邻除数` 三项均为 1 到 256 的整数，配合 `ThreatWeights=模板:值,模板:值` 使用。权值为 0 到 65535，不得重复模板。脚本的 `LeastThreat` 和 `MostThreat` 只读取经过识别的威胁。
- `AttackStock=成员标签,实体计数器` 在攻击步骤检查全队。存在未使用该库存的成员，或任一成员还有库存时继续执行原步骤。

[← 战斗与事件](04-combat-and-events.md) · [说明书目录](README.md) · [单位外观与战场效果 →](06-battlefield-visuals.md)
