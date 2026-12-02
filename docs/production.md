# 生产入队与出厂

地面工厂通过 `Entity.Abilities` 挂载生产能力。能力使用 `TriggerMode=Active`、正整数帧 `ChargeTime`、`ProduceEntity` 和 `QueueManager`。生产能力可通过 `Cost=House计数器(正整数)` 与 `CostMode=Prepay` 在入队时扣费。每厂使用一个 `Mode=SingleThread` 队列。`Capacity` 缺省为 1，包含生产中与等待出厂的订单。`ExitOffsets` 按声明顺序相对工厂格探查出口。[纯 INI 原稿](../crates/engine-sim/tests/fixtures/production.ini)

`RequestAbility` 绑定玩家 House、工厂句柄和已挂载能力。`CancelProduction` 用工厂句柄与订单 ID 定位订单。错误请求返回诊断，当帧仍可执行其他命令。成功入队才扣款。取消或工厂销毁将未出厂订单的实扣金额退给原付款 House，并按计数器上限限幅。

每厂先处理队头。到期后，落点缺失、占用或世界实体数达到上限时保留已完成订单，等待后续帧重新尝试。世界最多保留 20,000 笔未出厂订单，每帧按到期帧和工厂槽位检查至多 256 个队头。单位完成实体登记与出生结算且仍存活后，`OnProducedFromFactory` 派发一次。出生结算耗尽全帧派生额度时，待发通知随状态保留到下一可用帧。该事件的 `Self` 与 `Target` 为新单位，`Source` 为仍有效的工厂，`CasterHouse` 为本笔订单的 House。规则销毁造成的退款随该桶仲裁，生产相关伤害死亡造成的退款通知在下笔出厂前结算。

普通计时器可以表达到期，生产所需的核心能力还包括容量与扣费的原子准入，以及出口暂时不可用时保存订单。该能力复用已有 House 计数器、定点占位、代际句柄及事件执行器。付费生产、任务奖励和零费用排产都可以声明相同的队列类型。

黄金移动场景记录堵塞期间的已扣费用、恢复后成功出厂与第二笔订单销毁退款。远端生产规模场景在 32 玩家、20,000 实体下让 9,984 笔订单同时等待出口，并分批释放占用，记录工作量、等待和逐帧哈希。[运行回归](../crates/engine-sim/tests/production.rs) · [规模场景](../crates/engine-client/src/bin/support/scale_production.rs)

## 工厂数据链与集结

黄金 05 使用生产能力的 `DataLink` 和 `EjectEffect=Eff_MoveTo(Child,RallyPoint)`；`RallyOffset` 相对工厂格定义集结目标。运行器支持 `OnSourceLost=Keep` 与 `Detach`，并将数据链提供的标签和武器伤害倍率作为子体的独立贡献。`Keep` 在来源销毁后保留贡献；`Detach` 移除该链贡献，不清除子体独立拥有的标签或修饰器。`Transfer` 等其他失联策略在初始化时报不支持。[黄金原稿](../crates/engine-schema/tests/fixtures/rule_compiler/05_factory.ini) · [运行测试](../crates/engine-sim/tests/factory_data_link.rs)

数据链在单位登记后、出生事件前采集工厂的贡献。工厂进入离图容器时保留队列、付款和原到期帧，暂停出厂调度。重新占位后恢复调度，已到期的队头可以尝试出厂。在图挂点使用随宿主变换后的坐标探查出口。多格单位的全部占地必须可用，每帧的出口工作按候选足迹预留并计费。[容器内工厂回归](../crates/engine-sim/tests/contained_production.rs)

## 自动奖励与矿车经济

生产能力可用 `TriggerMode=Auto`，配合正数的 House 计数费用和 `StartCondition`。余额增加、条件标签变化或队列腾空时，按槽位挑选首个合格的空闲工厂。自动检查每帧最多 65,536 次工作，单个能力的启动条件合计最多 4,096 次；条件预算不足时从原候选重试。手动生产条件使用独立的每 House 帧预算，耗尽时返回 `AdmissionWorkLimit`。黄金 06 用实际出厂事件累计进度，用同一生产费用扣除一个门槛。待发额度保存在 House 计数器中，工厂销毁时未出厂奖励退回该计数器。[纯 INI 原稿](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini) · [运行回归](../crates/engine-sim/tests/production_reward.rs)

`Eff_TransferCounterScaled(来源,源计数器,目的,目的计数器,倍率,Limit=上限)` 同时扣除源计数并增加目标计数。倍率为正整数，`Limit` 可省略，以源计数单位表示。同桶先合并普通计数写入，再按来源、目的和转账参数稳定分配。无法容纳的部分留在来源。黄金 02 用周期区域效果采矿与卸货，同主筛选隔离同一联盟的其他 House。[纯 INI 原稿](../crates/engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini) · [运行回归](../crates/engine-sim/tests/economy_transfer.rs)
