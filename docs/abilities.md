# 主动技能与多段选点

本切片提供有地图场景的主动技能会话。`RequestAbility` 带玩家 House、施法实体和能力 ID；成功请求后，可从只读会话快照取得 `CastId`，用 `SelectAbilityTarget` 提交实体或格子，并用 `CancelAbility` 取消。命令入口校验施法者存活、所属 House 和能力挂载。`CastId` 用于区分同一实体的新旧会话，过期 ID 不会操作新会话。录像 V23 编码实体和格子两类选择及取消命令。

仿真初始化用类型化诊断报告当前运行器无法执行的配置。省略 `ChargeTime` 时按零帧充能，`Cooldown` 在最后阶段成功后开始。`Cost=Money(100)` 引用正数 House 计数费用。`Prepay` 请求时扣款，`DuringCharge` 在充能过程中分期扣款，余额不足时等待并重试。`PayOnCast` 随最后阶段首笔有效效果事务提交。取消会退还已付金额。充能、阶段执行和重试共用每帧 256 次能力尝试。捕获区域消耗空间查询预算，全局最多保留 65,536 个捕获成员关系。超限返回诊断，保留原捕获组。

## 黄金 04：两次选格

[04 原稿](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini) 是可复制的 INI 源文件；[主动技能回归](../crates/engine-sim/tests/active_abilities.rs) 直接编译该原稿，并添加运行场景所需实体与地图。首个 `CastStep` 的 `Input=Cell` 和 `CaptureArea` 在选定格子附近按区域筛选捕获成员，保存成员句柄和相对格子偏移；第二个 `Input=Cell` 选择目的地。`Eff_Relocate(TargetGroup,TargetCell)` 将捕获组按保存的偏移迁移，原稿用 `Eff_SetTag(TargetGroup,Tag_ChronoSick,true)` 标记成员。这里的标签是示例效果，并不证明原版超时空的完整行为。

捕获独占一个选点阶段，命中空组时保持在该阶段。落点检查失败时保持原捕获组并等待重新选点。捕获成员或施法者失效时取消会话。普通 `Set`、`Sequence`、`SearchArea` 沿用共享效果执行器及其预算和事件语义。`TargetGroup` 标签、计数增量、治疗和 `Eff_Relocate(TargetGroup,TargetCell)` 在施法阶段直接绑定。完全无效的 `PayOnCast` 结算返回 `NoEffect`，保留余额与冷却。

## 只读因果追踪

开发态通过 `set_rule_trace_enabled(true)` 记录技能请求、选择、取消、阶段、捕获成员和提交、阻塞或拒绝结果。`rule_trace()` 提供只读访问，关闭后丢弃缓冲。追踪关闭时不分配追踪记录，开关和记录均不进入 `state_hash`。使用 `vera-headless trace-synthetic combat OUTPUT` 保存合成战斗的记录。
