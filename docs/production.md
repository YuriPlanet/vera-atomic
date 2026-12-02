# 生产入队与出厂

地面工厂通过 `Entity.Abilities` 挂载生产能力。能力使用 `TriggerMode=Active`、正整数帧 `ChargeTime`、`ProduceEntity` 和 `QueueManager`。生产能力可通过 `Cost=House计数器(正整数)` 与 `CostMode=Prepay` 在入队时扣费。每厂使用一个 `Mode=SingleThread` 队列。`Capacity` 缺省为 1，包含生产中与等待出厂的订单。`ExitOffsets` 按声明顺序相对工厂格探查出口。[纯 INI 原稿](../crates/engine-sim/tests/fixtures/production.ini)

`RequestAbility` 绑定玩家 House、工厂句柄和已挂载能力。`CancelProduction` 用工厂句柄与订单 ID 定位订单。错误请求返回诊断，当帧仍可执行其他命令。成功入队才扣款。取消或工厂销毁将未出厂订单的实扣金额退给原付款 House，并按计数器上限限幅。

每厂先处理队头。到期后，落点缺失、占用或世界实体数达到上限时保留已完成订单，等待后续帧重新尝试。世界最多保留 20,000 笔未出厂订单，每帧按到期帧和工厂槽位检查至多 256 个队头。单位完成实体登记与出生结算且仍存活后，`OnProducedFromFactory` 派发一次。出生结算耗尽全帧派生额度时，待发通知随状态保留到下一可用帧。该事件的 `Self` 与 `Target` 为新单位，`Source` 为仍有效的工厂，`CasterHouse` 为本笔订单的 House。规则销毁造成的退款随该桶仲裁，生产相关伤害死亡造成的退款通知在下笔出厂前结算。

普通计时器可以表达到期，生产所需的核心能力还包括容量与扣费的原子准入，以及出口暂时不可用时保存订单。该能力复用已有 House 计数器、定点占位、代际句柄及事件执行器。付费生产、任务奖励和零费用排产都可以声明相同的队列类型。

黄金移动场景记录堵塞期间的已扣费用、恢复后成功出厂与第二笔订单销毁退款。远端生产规模场景在 32 玩家、20,000 实体下让 9,984 笔订单同时等待出口，并分批释放占用，记录工作量、等待和逐帧哈希。[运行回归](../crates/engine-sim/tests/production.rs) · [规模场景](../crates/engine-client/src/bin/support/scale_production.rs)
