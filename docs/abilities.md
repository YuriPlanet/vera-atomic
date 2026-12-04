# 主动技能与多段选点

> 当前技能生命周期迁移代码使用 Rules V27 / State Hash V39 / Replay V37。本批验收以实际运行记录为准。历史基线与验证范围见[文档索引](README.md)。

`RequestAbility` 带玩家 House、施法实体和能力 ID。成功请求后，可从只读快照取得 `CastId`，用 `SelectAbilityTarget` 提交实体或格子，用 `CancelOperation` 的 `EntityCast` 目标取消指定会话。命令入口校验施法者及其 House，过期 ID 无法操作新会话。同一实体可以同时持有不同能力的直接施法会话，同一能力已有直接会话时再次直接请求会返回 `Busy`。队列操作由各自订单和队列容量约束，瞬时武器开火不占用直接施法会话。

客户端可通过 `step_with_ability_receipt` 取得该帧第一条命令实际准入的 `OperationId`；无准入时返回空值，不能从其他命令的诊断推断结果。队列订单的 `OperationId` 标识订单，选点时的 `CastId` 标识当前施法实体上的会话；两者不互换，House 队列更换工厂后会话凭证可能改变。

生产是技能的真子集：生产特化队列分配及产物放置、出厂，复用技能可用性、费用、充能、暂停、取消、退款与提交，不建立独立业务规则或账本。直接施法与队列订单的费用、已付金额、工作时钟和手动暂停等状态收敛到一份操作记录，选点会话和订单引用同一记录；各入口的调度顺序、工作预算和命令编码仍按既有契约执行。该实现不引入新的 INI 字段。[操作记录](../crates/engine-sim/src/operation_store.rs) · [队列选点](../crates/engine-sim/src/abilities/queued.rs) · [生产](production.md)

省略 `ChargeTime` 时按零帧充能，`Cooldown` 在最后阶段成功后开始。冷却按施法实体的代际句柄和能力 ID 键控，直接施法与队列施法使用同一能力键。武器按同一实体的武器槽另行键控。主动及队列技能的冷却使用配置帧数，`RechargeSpeed` 调整直接技能充能，`BuildSpeed` 调整生产工时，武器开火的 `AttackSpeed` 调整射速，连射间隔使用配置的 `BurstDelay`。

`Cost=Money(100)` 引用正数计数费用。付款账户由计数器的 `Scope` 决定，`House` 账户锁定准入时的 House，`Entity` 账户锁定发起实体的代际句柄，且该实体必须挂载计数器。`Prepay` 请求时扣款，`DuringCharge` 在产生下一笔费用时扣款。`PayOnCast` 在最后阶段与有效提交一起扣款。直接或队列施法在最后阶段缺资时保留会话并等待同一账户入账后重试，入账不会解除手动暂停。取消时退还尚可退款的实付金额，退款受计数器上限限制。实体付款者销毁或换属时相关操作取消，退款只可返回仍有效的原账户，不能转给同槽新实体、接手工厂或 House 钱包。

每个会话每帧最多处理一次充能结算，效果执行与重试另受每帧 256 次尝试上限约束。`RechargeSpeed` 按 Q32.32 倍率更新剩余进度，归零或进入容器时暂停，出容器后保留原会话与已付金额。捕获区域消耗空间查询预算，全局最多保留 65,536 个捕获成员关系。[充能与容器回归源码](../crates/engine-sim/tests/charge_scheduler.rs)

## M4c-1 共享能力

主动与队列能力接入共享的具名效果步进、`StartCondition`、充能和费用处理；队列可只运行 `Effects` 而不声明 `ProduceEntity`。队列充能后的多段选点复用 `CastId`，订单保留队列位置和费用所有权，`Hold` 可暂停选点。已绑定选点会话的来源或捕获实体失效时取消订单并退款；未绑定会话的 House 待办仍可由合格工厂接手。[无产物研发 INI 原稿](../crates/engine-sim/tests/fixtures/unified_research.ini) · [选点研发 INI 原稿](../crates/engine-sim/tests/fixtures/unified_research_target.ini) · [回归源码](../crates/engine-sim/tests/unified_abilities.rs)

武器入口支持 `StartCondition` 和可选费用。武器费用须使用 `PayOnCast`，账户为 House 计数器或武器实体已挂载的 Entity 计数器，余额按计数器 `Min` 检查，每次连射分别付费。费用与首个有效效果或 `Sequence` 同桶提交。无效效果、缺资、预算拒绝或提交失败不扣款，也不启动冷却。瞬时武器缺资时不建立跨帧付款等待会话。武器入口仍不支持 `ChargeTime` 和 `CastSteps`，不能将主动技能的所有字段直接套用到武器。[武器条件与费用回归源码](../crates/engine-sim/tests/unified_abilities/m4c_weapon_cost.rs)

## 黄金 04：两次选格

[04 原稿](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini) 是可复制的 INI 源文件；[主动技能回归](../crates/engine-sim/tests/active_abilities.rs) 直接编译该原稿，并添加运行场景所需实体与地图。首个 `CastStep` 的 `Input=Cell` 和 `CaptureArea` 在选定格子附近按区域筛选捕获成员，保存成员句柄和相对格子偏移；第二个 `Input=Cell` 选择目的地。`Eff_Relocate(TargetGroup,TargetCell)` 将捕获组按保存的偏移迁移，原稿用 `Eff_SetTag(TargetGroup,Tag_ChronoSick,true)` 标记成员。这里的标签是示例效果，并不证明原版超时空的完整行为。

捕获可与同一阶段的效果及最终结算组合，命中空组时保持在该阶段。效果失败时恢复此前捕获组；落点检查失败时保留原捕获组并等待重新选点。捕获成员或施法者失效时取消会话。`TargetGroup` 标签、计数增量、治疗、状态增删、伤害和销毁既可直接声明，也可放在具名 `Set`、`Sequence` 与 `SearchArea` 的效果内；各阶段沿用共享效果执行器及其预算和事件语义。`Eff_Relocate(TargetGroup,TargetCell)` 在施法阶段直接绑定。完全无效的 `PayOnCast` 结算返回 `NoEffect`，保留余额与冷却。[目标组运行回归](../crates/engine-sim/tests/cast_target_group.rs)

## 只读因果追踪

开发态通过 `set_rule_trace_enabled(true)` 记录技能请求、选择、取消、阶段、捕获成员和提交、阻塞或拒绝结果。`rule_trace()` 提供只读访问，关闭后丢弃缓冲。追踪关闭时不分配追踪记录，开关和记录均不进入 `state_hash`。使用 `vera-headless trace-synthetic combat OUTPUT` 保存合成战斗的记录。
