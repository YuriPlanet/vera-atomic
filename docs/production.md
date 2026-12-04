# 生产入队与出厂

> M4c-1 回归及双平台规模回放已通过；[#63](https://github.com/YuriPlanet/vera-atomic/pull/63) 客户端修补沿用 Rules V26 / State Hash V35 / Replay V33。当前操作账本代码为 Rules V26 / State Hash V36 / Replay V34；四项本地门禁与双平台规模回放已通过，详见 [#64 验收](https://github.com/YuriPlanet/vera-atomic/pull/64)；用户窗口手感仍待实测。

工厂通过 `Entity.Abilities` 挂载生产能力。既有生产使用 `TriggerMode=Active`、`ChargeTime`、`ProduceEntity` 和 `QueueManager`；M4c-1 支持使用同一队列但不产出实体的研发效果及多段选点。生产费用由 `Cost=House计数器(正整数)` 指定。`CostMode=Prepay` 入队扣费，`CostMode=DuringCharge` 随生产进度分期扣费，资金恢复后继续。`Scope=Entity` 是缺省值，`Mode=SingleThread` 一次处理一笔订单，`Mode=MultiThread_Parallel` 配合 `Concurrency` 可同时处理多笔。`Capacity` 缺省为 1，包含生产中与等待出厂的订单。`ExitOffsets` 按声明顺序相对工厂格探查出口。[预付原稿](../crates/engine-sim/tests/fixtures/production.ini) · [分期运行回归](../crates/engine-sim/tests/production_during_charge.rs) · [并发与变速运行回归](../crates/engine-sim/tests/production_parallel.rs)

`RequestAbility` 绑定玩家 House、工厂句柄和已挂载能力。`CancelOperation` 的 `EntityProduction` 目标包含工厂句柄和订单 ID。错误请求返回诊断，当帧仍可执行其他命令。成功入队才扣款。取消订单或销毁 Entity 队列的工厂时，将未出厂订单的实扣金额退给原付款 House，并按计数器上限限幅。

`SetProductionHold` 对指定 Entity 或 House 订单显式暂停或恢复。暂停保留已完成工时、付款和队列位置，阻止扣款和出厂；工厂、速度或资金变化不解除手动暂停。资金不足的自动停表仍可在到账后自动恢复。侧栏同一生产按钮首次右键暂停、再次右键取消退款，左键恢复手动暂停。此处为 VERA Atomic 交互规格，不声明已对原版游戏实测。[纯 INI 运行回归](../crates/engine-sim/tests/production_during_charge.rs)

生产是技能的真子集，只特化队列分配以及产物放置、出厂，技能可用性、费用、充能、暂停、取消、退款和提交遵循共享语义，不另设生产业务账本。生产订单与选点会话的费用、实付、时钟和暂停各有一份权威操作记录；订单 `OperationId` 管理队列生命周期，临时 `CastId` 只用于当前施法实体的选点会话。队列亦可用于仅执行 `Effects` 的研发，无须 `ProduceEntity`。各入口原有调度顺序、阶段预算与命令编码保持各自契约，已有 INI 语法不变。[操作记录](../crates/engine-sim/src/operation_store.rs) · [选点研发原稿](../crates/engine-sim/tests/fixtures/unified_research_target.ini)

同一槽位的旧代实体已终止施法、但其队列暂未释放时，若变形产生的新代实体在 `OnSpawn` 中尝试向该槽入队，系统拒绝这次交易，不扣除资金，也不破坏队列。旧代清理后，新代实体的合法请求仍可正常受理。包含该场景的 `operation_ledger` 定向回归已通过 6/6，覆盖扣款、无孤儿订单及新工厂后续受理。[回归源码](../crates/engine-sim/tests/operation_ledger.rs)

元逻辑检视：① 暂停不是周期筛选及效果链，必须在工时和出厂提交前同步截断；② 没有新增专属 INI 参数，沿用队列和工作时钟；③ 可暂停工时也适用于技能充能、冷却和通用计时任务；④ 实现仅补充操作状态并复用工作时钟及到期索引，不增设逐帧扫描。关联回归验证资金唤醒、恢复、工厂替换和退款；性能规模尚未单独实测。

`Scope=House` 按 House 和队列管理器共享容量与订单。每笔订单优先使用自己的工厂。尚未绑定选点会话的工厂不可用时，按槽位选择同 House、挂载对应能力且可用的后备工厂，并按该工厂的 `BuildSpeed` 结算进度。没有合格工厂的订单暂停并保留进度，让出并发槽，直到工厂恢复。即使失去最后一座工厂，付款 House 仍可按管理器查询队列，或用 `CancelOperation` 的 `HouseProduction` 目标和订单 ID 取消并释放队列额度。[House 队列运行回归](../crates/engine-sim/tests/house_production.rs)

事件效果 `Eff_EnqueueAbility(Self|Source|Target,能力)` 使用选择器绑定工厂，并验证工厂挂载、启动条件、队列容量和费用。同桶竞争按队列、工厂槽位和能力 ID 仲裁；预付费用与其他计数器写入合并，事件改名不影响结果。[入队竞争运行回归](../crates/engine-sim/tests/event_enqueue.rs)

队列按入队顺序启动至并发上限，到期订单按到期帧和订单 ID 选择。`BuildSpeed` 在倍率改变时结算已完成的定点工作量，剩余工作按新倍率重新安排；零倍率暂停进度。到期后，落点缺失、占用或世界实体数达到上限时保留已完成订单，等待后续帧重新尝试。世界最多保留 20,000 笔未出厂订单，每帧至多尝试 256 笔到期订单。单位完成实体登记与出生结算且仍存活后，`OnProducedFromFactory` 派发一次。出生结算耗尽全帧派生额度时，待发通知随状态保留到下一可用帧。该事件的 `Self` 与 `Target` 为新单位，`Source` 为仍有效的工厂，`CasterHouse` 为本笔订单的 House。规则销毁造成的退款随该桶仲裁，生产相关伤害死亡造成的退款通知在下笔出厂前结算。

普通计时器可以表达到期，生产所需的核心能力还包括容量与扣费的原子准入，以及出口暂时不可用时保存订单。该能力复用已有 House 计数器、定点占位、代际句柄及事件执行器。付费生产、任务奖励和零费用排产都可以声明相同的队列类型。

黄金移动场景记录堵塞期间的已扣费用、恢复后成功出厂与第二笔订单销毁退款。远端生产规模场景在 32 玩家、20,000 实体下让 9,984 笔订单同时等待出口，并分批释放占用，记录工作量、等待和逐帧哈希。[运行回归](../crates/engine-sim/tests/production.rs) · [规模场景](../crates/engine-client/src/bin/support/scale_production.rs)

## M4c-1 队列研发与选点

[无产物研发 INI 原稿](../crates/engine-sim/tests/fixtures/unified_research.ini) 使用 House 队列、预付费用和 `Effects` 增加本 House 的研发计数，不配置 `ProduceEntity`。对应[回归源码](../crates/engine-sim/tests/unified_abilities.rs)覆盖暂停、取消退款、完成和阵营隔离。[选点研发原稿](../crates/engine-sim/tests/fixtures/unified_research_target.ini)展示队列中多段 `CastSteps`。

有 `QueueManager` 的地面或 `Flight` 产物使用 `ExitOffsets`；无队列的 `ProduceEntity` 需要最终目标格。`Ballistic` 从施法者发射；队列产物优先使用明确选中的目标，否则按声明顺序使用第一个合法的 `ExitOffset`。常规产物和组合效果产物共用出生预检、登记和通知，各入口仍保留自己的调度顺序。复合队列订单在通知之前释放队列占位；直接主动能力的选点落位受阻时需重新选点，无选点生产则自动重试。[弹道产物 INI](../crates/engine-sim/tests/fixtures/unified_ballistic.ini) · [组合产物 INI](../crates/engine-sim/tests/fixtures/unified_product.ini) · [测试源码](../crates/engine-sim/tests/unified_abilities.rs)

## 工厂数据链与集结

黄金 05 使用 `DataLink` 和 `EjectEffect=Eff_MoveTo(Child,RallyPoint)`。`RallyOffset` 相对工厂格定义集结目标。出厂效果可组合集结和普通叶效果，移动落点在同桶占位预检中确定。缺集结点时移动叶跳过，其余效果继续执行。已验收运行器支持 `OnSourceLost=Keep` 与 `Detach`，并将数据链提供的标签和武器伤害倍率作为子体的独立贡献。`Keep` 在来源销毁后保留贡献；`Detach` 移除该链贡献，不清除子体独立拥有的标签或修饰器。M4c-1 的 `Transfer` 显式筛选与失联行为见下文。[黄金原稿](../crates/engine-schema/tests/fixtures/rule_compiler/05_factory.ini) · [运行测试](../crates/engine-sim/tests/factory_data_link.rs)

`OnSourceLost=Transfer` 要求显式声明 `TransferFilter`，`Keep` / `Detach` 不接受该字段；筛选器不支持 `Neutral` 关系或 `Source`，使用 `Source` 会在初始化时得到类型化诊断。同桶先清退贡献，再从共同后态按槽位选择首个与原来源同 House 的合格存活候选，排除退场实体；按稳定顺序先在临时反向图纳入已规划转接并判定是否成环，跳过成环候选后再批量应用。转接后重新求值数据链贡献；每帧固定 65,536 单位工作预算，无合格候选或预算耗尽时移除该链贡献，耗尽可诊断。[转接测试源码](../crates/engine-sim/tests/data_link_transfer.rs)

`EjectEffect` 使用共享效果执行器，`Child` 是产出的单位，`Source` 是工厂。增益和移动可放在同一效果桶；无集结点时移动为空操作，目标不可用导致桶预检失败时整桶不提交。[组合效果运行回归](../crates/engine-sim/tests/eject_effects.rs)

`DataLink` 可配置以逗号分隔的多个定义，按配置顺序组合倍率，标签取并集，单个能力最多挂载 16 条。运行时在单位登记后、出生事件前建立全部数据链，条件初始不满足的链也保留。来源有效标签变化后，关联子体的条件与贡献按确定性队列重算；单帧最多消耗 65,536 工作单位，条件、标签合并和扫描均计费。预算耗尽时整个子体的更新留待后续帧，期间继续使用上一次已提交的标签与倍率；来源按轮转顺序扫描，变化期间先完成当前轮，再安排下一轮；预算紧张时更新可能跨帧。来源销毁时 `Keep` 冻结最近一次已提交的贡献，`Detach` 移除贡献。待处理队列及扫描位置纳入状态哈希。[多链和条件变化运行回归](../crates/engine-sim/tests/multiple_data_links.rs)

实体工厂进入离图容器时保留付款和已完成的工时，暂停生产与出厂。退出后按当前 `BuildSpeed` 继续，已经完成的订单可尝试出厂。House 订单仍可由合格的在图工厂接手。在图挂点使用随宿主变换后的坐标探查出口。多格单位的全部占地必须可用，每帧的出口工作按候选足迹预留并计费。单格实体的所有有效出口均被阻挡时，工厂可以请求一名符合条件的友军从出口让开一格。[容器内工厂回归](../crates/engine-sim/tests/contained_production.rs) · [让格回归](../crates/engine-sim/tests/local_yield.rs)

## 自动奖励与矿车经济

采集导航由 `RouteCycle` 组合既有瓦片资源、实体计数器、目标过滤器和具名事件：到达矿格后的采集仍由 `TileResource.Pulse` 和 `Eff_TransferTileCounter` 处理，只有到达自身所属且匹配过滤器的建筑实际占地相邻格后，循环任务才发送结算信号，由事件调用 `Eff_TransferCounterScaled`。账户空间不足时货物保留并按声明周期重试；矿格耗尽或装满后返航，结算后回原矿，原矿耗尽再寻新矿。玩家与 AI 均通过 `Gather` 命令选择资源类型和可选目标格。

新增底座的四步检视：货物状态、采集脉冲、筛选条件与结算效果均可拆成既有原语；`RouteCycle` 字段直接引用这些原语，不另存资金倍率或采集数量；可复用的底层能力是带条件终点的持续寻址和抵达信号，可用于补给、回收或采集等不同路线任务；现有事件图缺少持续的瓦片目标寻址与回到相邻有效对象的执行状态，因此该状态和有界重试位于仿真，交易规则仍由纯 INI 事件描述。行为以 [运行回归](../crates/engine-sim/tests/gather.rs) 为准；规模性能尚未实测。

生产能力可用 `TriggerMode=Auto`，配合正数的 House 计数费用和 `StartCondition`。余额增加、条件标签变化或队列腾空时，按槽位挑选首个合格的空闲工厂。自动检查每帧最多 65,536 次工作，单个能力的启动条件合计最多 4,096 次；条件预算不足时从原候选重试。手动生产条件使用独立的每 House 帧预算，耗尽时返回 `AdmissionWorkLimit`。事件也可用 `Eff_EnqueueAbility(工厂,能力)` 请求同一队列，预付费用和入队占槽一起仲裁。黄金 06 用实际出厂事件累计进度，用同一生产费用扣除一个门槛。待发额度保存在 House 计数器中，工厂销毁时未出厂奖励退回该计数器。[纯 INI 原稿](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini) · [运行回归](../crates/engine-sim/tests/production_reward.rs)

自动启动条件还支持工厂实体和所属 House 的计数比较，以及只依赖这些计数器和算术运算的值表达式；计数增减均可唤醒对应候选。血量、距离和联盟或全局计数依赖尚无完整唤醒链，自动生产在初始化时拒绝这些条件。主动生产在请求时使用通用条件验证。[条件唤醒运行回归](../crates/engine-sim/tests/auto_conditions.rs)

`Eff_TransferCounterScaled(来源,源计数器,目的,目的计数器,倍率,Limit=上限)` 同时扣除源计数并增加目标计数。倍率为正整数，`Limit` 可省略，以源计数单位表示。同桶先合并普通计数写入，再按来源、目的和转账参数稳定分配。无法容纳的部分留在来源。黄金 02 用周期区域效果采矿与卸货，同主筛选隔离同一联盟的其他 House。[纯 INI 原稿](../crates/engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini) · [运行回归](../crates/engine-sim/tests/economy_transfer.rs)
