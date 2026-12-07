# 主动技能与多段选点

> 技能生命周期迁移批次使用 Rules V28 / State Hash V39 / Replay V37。该批验收以实际运行记录为准；当前格式与历史基线见[文档索引](README.md)。

`RequestAbility` 带玩家 House、施法实体和能力 ID。成功请求后，可从只读快照取得 `CastId`，用 `SelectAbilityTarget` 提交实体或格子，用 `CancelOperation` 的 `EntityCast` 目标取消指定会话。命令入口校验施法者及其 House，过期 ID 无法操作新会话。同一实体可以同时持有不同能力的直接施法会话，同一能力已有直接会话时再次直接请求会返回 `Busy`。队列操作由各自订单和队列容量约束，瞬时武器开火不占用直接施法会话。

客户端可通过 `step_with_ability_receipt` 取得该帧第一条命令实际准入的 `OperationId`；无准入时返回空值，不能从其他命令的诊断推断结果。队列订单的 `OperationId` 标识订单，选点时的 `CastId` 标识当前施法实体上的会话；两者不互换，House 队列更换工厂后会话凭证可能改变。

生产是技能的真子集：生产特化队列分配及产物放置、出厂，复用技能可用性、费用、充能、暂停、取消、退款与提交，不建立独立业务规则或账本。跨帧操作的费用、已付金额、工作时钟和手动暂停等状态收敛到一份操作记录，选点会话和队列引用同一记录。实体队列按实体代际及 `QueueManager` 键控，House 队列按 House 及 `QueueManager` 键控；同一实体的不同管理器分别拥有队列和容量。队列归属与费用账户各按自己的作用域确定。[操作记录](../crates/engine-sim/src/abilities/operation_store.rs) · [队列选点](../crates/engine-sim/src/abilities/abilities/queued.rs) · [生产](production.md)

主动与手动队列请求共享按 House 计量的准入工作预算；各自保留条件和付款检查顺序。即时付款由操作层产生计数变化事件，调用入口按原有阶段派发；事件入队与 `PayOnCast` 的付款仍随效果桶一起仲裁。武器即时与跨帧触发共用单发完成处理。[准入与付款](../crates/engine-sim/src/core/operations.rs) · [混战测量口径](roadmap.md#技能生命周期混战测量)

省略 `ChargeTime` 时按零帧充能。主动与普通队列技能在最终阶段成功后开始 `Cooldown`，按施法实体的代际句柄和能力 ID 键控；武器按同一实体的武器槽另行键控。`RechargeSpeed` 调整直接施法和直接武器的充能，`BuildSpeed` 调整队列工时，包括绑定射手的队列武器。武器最后一发成功后开始槽位冷却，`AttackSpeed` 调整该恢复速度；连射间隔使用显式配置的 `BurstDelay`。

`Cost=Money(100)` 引用正数计数费用。付款账户由计数器的 `Scope` 决定，`House` 账户锁定准入时的 House，`Entity` 账户锁定发起实体的代际句柄，且该实体必须挂载计数器。`Prepay` 请求时扣款，`DuringCharge` 在产生下一笔费用时扣款。主动和普通队列技能的 `PayOnCast` 在最后阶段与有效提交一起扣款，武器按下述逐发提交边界结算。主动或普通队列施法在最后阶段缺资时保留会话并等待同一账户入账后重试，入账不会解除手动暂停。取消时退还尚可退款的实付金额，退款受计数器上限限制。实体付款者销毁或换属时相关操作取消，退款只可返回仍有效的原账户，不能转给同槽新实体、接手工厂或 House 钱包。

每个会话每帧最多处理一次充能结算，效果执行与重试另受每帧 256 次尝试上限约束。`RechargeSpeed` 按 Q32.32 倍率更新剩余进度，归零或进入容器时暂停，出容器后保留原会话与已付金额。捕获区域消耗空间查询预算，全局最多保留 65,536 个捕获成员关系。[充能与容器回归源码](../crates/engine-sim/tests/abilities/charge_scheduler.rs)

## M4c-1 共享能力

主动与队列能力接入共享的具名效果步进、`StartCondition`、充能和费用处理；队列可只运行 `Effects` 而不声明 `ProduceEntity`。队列充能后的多段选点复用 `CastId`，订单保留队列位置和费用所有权，`Hold` 可暂停选点。已绑定选点会话的来源或捕获实体失效时取消订单并退款；未绑定会话的 House 待办仍可由合格工厂接手。[无产物研发 INI 原稿](../crates/engine-sim/tests/fixtures/unified_research.ini) · [选点研发 INI 原稿](../crates/engine-sim/tests/fixtures/unified_research_target.ini) · [回归源码](../crates/engine-sim/tests/abilities/unified_abilities.rs)

`WeaponSlot` 引用能力并提供触发上下文，本身即是武器入口。能力不必另声明 `TriggerMode=Auto`。无额外跨帧流程的零充能武器复用共同准入和提交函数。费用模式有效且当前可支付时，射击在当帧提交。有充能、多阶段、队列或连射生命周期的武器使用操作记录。连射的每发分别结算费用并在成功后触发 `OnFire`。一发成功后，下一发等待配置的 `BurstDelay`，再开始该发配置的充能。需要采样的速率倍率按相应提交前态确定。队列武器保留原射手和队列位置直到末发完成。已成功提交的射击不会因后续取消退款。本机定向回归覆盖普通连射的 `OnFire` 和末发帧序。[连射帧序用例](../crates/engine-sim/tests/combat/weapon_burst_order.rs) · [武器条件与费用用例](../crates/engine-sim/tests/abilities/unified_abilities/m4c_weapon_cost.rs)

武器每发在首次实际游戏效果提交时结算该发费用并触发一次 `OnFire`。这包括延迟 `Sequence` 中首个实际写入。没有有效效果的前置阶段可以推进而不扣费。首次有效提交时若资金不足，该阶段保留并等待付款账户入账。首次有效提交后的阶段即使失靶或取消，也不会退还已经提交的这一发。本机定向回归覆盖首阶段致死、有效阶段后停止、缺资等待和无实效退款。同桶费用竞争中，若只有无法支付的内部入队，则不扣费、不入队且不触发开火。若另有独立有效效果，则提交射击费用和该效果并触发一次 `OnFire`，竞争的入队仍不发生。[武器提交用例](../crates/engine-sim/tests/combat/weapon_commit.rs) · [空阶段用例](../crates/engine-sim/tests/combat/weapon_noop.rs) · [费用用例](../crates/engine-sim/tests/combat/weapon_costs.rs)

格强攻可以使用仅有 `ProduceEntity` 的能力，也可以执行施法阶段效果。每个阶段的输入都必须能由触发上下文或自动搜索解析。未配置 `AutoSearchArea` 的 `Input=Entity` 需要实体触发目标，格目标不能直接满足该输入。普通实体 `TargetFilter` 不会自动阻挡格目标。本机定向回归覆盖纯产物、阶段效果、实体搜索、地格弹体与溅射倍率。[格强攻用例](../crates/engine-sim/tests/combat/weapon_ground.rs) · [弹体与溅射用例](../crates/engine-sim/tests/combat/weapon_ground_effects.rs) · [地格筛选用例](../crates/engine-sim/tests/combat/force_attack.rs)

跨帧武器保留触发时的目标。目标死亡、失效或超出有效范围会导致操作取消；被接受的 `Move` 或 `Stop` 也会中断该实体尚未完成的武器操作。取消通过同一退款入口返还未完成部分已支付且符合退款条件的费用，不撤回已提交的射击。自动选点可为阶段选择其他目标，但不会改变武器操作本身锁定的触发目标。上述跨帧武器、连射及中断行为以本批运行验收结果为准。[目标校验与中断](../crates/engine-sim/src/combat/weapons/operations.rs)

## 自动触发与阶段选点

`TriggerMode` 接受 `Active`、`Auto` 或 `Active,Auto`，逗号分隔的顺序不影响编译结果；空项、重复项和未知值是静态错误。`Active` 允许主动请求，`Auto` 允许自动排队；仅由事件入队的队列能力可以省略该字段，`WeaponSlot` 也可直接触发其引用的能力。声明队列并在实体上挂载自动能力时，自动排队由启动条件和队列规则控制，费用可以省略。

`CastStep` 可用 `AutoSearchArea` 引用 `[SearchArea:*]`，供自动入口选择该阶段的输入；它与选点后捕获成员的 `CaptureArea` 是两个独立字段。手动入口仍接收玩家选点。自动武器未配置搜索区域时可使用触发时绑定的目标；自动队列没有这个目标，所需输入须能由配置解析。`AutoSearchOrigin=Self` 以施法者为搜索原点，也是未配置时的默认值；`Previous` 使用此前最后一个成功完成输入阶段时绑定的格位置快照，中间无输入阶段不会清除该位置。静态编译要求 `AutoSearchArea` 同时声明 `Input`，`AutoSearchOrigin` 同时声明 `AutoSearchArea`，而引用 `Previous` 的能力须在它之前声明带 `Input` 的施法阶段。未知区域、原点或上述字段组合会报告对应字段或能力的 `CastSteps` 位置。

`Input=Cell` 只绑定格位置，不会仅凭格子绑定实体 `Target`。直接要求实体 `Target` 的效果或值表达式，在仿真初始化时会以能力、施法阶段和操作信息报告不支持。区域搜索可为嵌套效果绑定候选实体，捕获区域可供 `TargetGroup` 使用。无 `Input` 的武器阶段读取原触发绑定。本机定向回归已覆盖 Cell 输入诊断、搜索效果和捕获组的实体绑定。[Cell 输入诊断用例](../crates/engine-sim/tests/combat/automatic_diagnostics.rs) · [区域绑定用例](../crates/engine-sim/tests/abilities/cast_binding.rs) 自动会话不接受人工目标选择，但可以暂停和取消。[入口权限用例](../crates/engine-sim/tests/status_and_events/trigger_authority.rs)

这些字段的可复制 INI 与静态编译断言见[规则测试原稿](../crates/engine-schema/tests/ability_automatic_config.rs)。不同自动入口能否提供所需输入由仿真初始化检查。本机定向回归已通过同一能力的按钮、自动队列和武器两阶段运行，以及自动选点筛选和输入缺失诊断。[跨入口用例](../crates/engine-sim/tests/combat/automatic_pipeline.rs) · [筛选用例](../crates/engine-sim/tests/combat/automatic_filters.rs) · [诊断用例](../crates/engine-sim/tests/combat/automatic_diagnostics.rs)

本机定向回归还覆盖武器费用、失靶和移动中断退款，以及队列连射和产物放置。[费用](../crates/engine-sim/tests/combat/weapon_costs.rs) · [中断](../crates/engine-sim/tests/combat/weapon_interrupt.rs) · [队列与产物](../crates/engine-sim/tests/combat/weapon_queue.rs) 充能武器取消和目标槽位复用的逐帧录像回归已通过。[录像用例](../crates/engine-net/tests/pr3_weapon_replay.rs) 客户端侧栏和 AI 的组合触发定向用例也已通过。[侧栏](../crates/engine-client/src/window/sidebar/tests/batch.rs) · [AI](../crates/engine-client/src/session/ai/tests.rs) 工作区全套门禁、双平台 CI 与混合规模剖析仍以最终验收记录为准。

## 黄金 04：两次选格

[04 原稿](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini) 是可复制的 INI 源文件；[主动技能回归](../crates/engine-sim/tests/abilities/active_abilities.rs) 直接编译该原稿，并添加运行场景所需实体与地图。首个 `CastStep` 的 `Input=Cell` 和 `CaptureArea` 在选定格子附近按区域筛选捕获成员，保存成员句柄和相对格子偏移；第二个 `Input=Cell` 选择目的地。`Eff_Relocate(TargetGroup,TargetCell)` 将捕获组按保存的偏移迁移，原稿用 `Eff_SetTag(TargetGroup,Tag_ChronoSick,true)` 标记成员。这里的标签是示例效果，并不证明原版超时空的完整行为。

捕获可与同一阶段的效果及最终结算组合，命中空组时保持在该阶段。效果失败时恢复此前捕获组；落点检查失败时保留原捕获组并等待重新选点。捕获成员或施法者失效时取消会话。`TargetGroup` 标签、计数增量、治疗、状态增删、伤害和销毁既可直接声明，也可放在具名 `Set`、`Sequence` 与 `SearchArea` 的效果内；各阶段沿用共享效果执行器及其预算和事件语义。`Eff_Relocate(TargetGroup,TargetCell)` 在施法阶段直接绑定。完全无效的 `PayOnCast` 结算返回 `NoEffect`，保留余额与冷却。[目标组运行回归](../crates/engine-sim/tests/abilities/cast_target_group.rs)

## 只读因果追踪

开发态通过 `set_rule_trace_enabled(true)` 记录技能请求、选择、取消、阶段、捕获成员和提交、阻塞或拒绝结果。`rule_trace()` 提供只读访问，关闭后丢弃缓冲。追踪关闭时不分配追踪记录，开关和记录均不进入 `state_hash`。使用 `vera-headless record --suite combat --trace OUTPUT` 保存合成战斗的记录。
