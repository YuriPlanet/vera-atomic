# 状态与战斗预设

`[Status:名称]` 聚合数值修饰、周期事件、同步伤害响应和生命周期条件。`[Entity] Statuses=` 初始化挂载，`Eff_ApplyStatus` 和 `Eff_RemoveStatus` 操作指定角色上的状态。同一实体每种状态只有一份。重复挂载保留当前周期，同桶同时添加与移除以移除为准。实体销毁同时清理挂载和计时，复用槽位的实体按新模板初始化。[静态定义回归](../crates/engine-schema/tests/status.rs) [运行回归](../crates/engine-sim/tests/status_and_events/status.rs)

| 字段 | 运行语义 |
| --- | --- |
| `Modifiers` | 活跃时贡献火力、受伤、移速、攻速或射程倍率。按修饰种类及稳定顺序与已有来源修饰器相乘。 |
| `Period`、`Pulse` | 成对填写正整数帧数和一个独立的 `OnCustomSignal` 事件。状态第一次生效及每次恢复时，从该帧重新计算首次到期。 |
| `DamageResponse` | 引用独立的护甲前、受伤前或致死前事件，与同一 `Order` 的事件规则共享前态。有序组成功后，省略 `Order` 的规则在独立桶中结算。 |
| `DisableValidator` | 条件为假时关闭修饰、响应及周期，保留挂载。条件恢复后恢复状态并重启周期。 |
| `RemoveValidator` | 条件为假时移除挂载，重新生效需要再次添加。先于禁用条件求值。 |

状态条件以挂载实体为 `Self`，可读其当前阵营。命令提交后、命令事件根开始前复核本帧到期的验证器。运行时新挂载在完整事件桶提交后激活或验证，通过后可被后续桶和命中读取。无验证器的挂载直接激活。状态脉冲在当帧伤害与普通计时器之后，同一实体的同时到期状态共享前态和写入桶，共用信号在该桶内计数一次。[仿真阶段](../crates/engine-sim/src/lib.rs)

状态验证按到期帧、实体槽位和状态 ID 调度。每帧最多执行 65,536 次候选、条件节点和数值字节码工作。余额不足时保留完整待验记录及原到期帧，已有状态保留上次判定，新挂载等待初次验证。挂载状态、验证顺序和脉冲期限计入状态哈希。远端规模回放的 `status` 场景记录实际工作、延期量与帧耗。[预算运行回归](../crates/engine-sim/tests/status_and_events/status_budget.rs)

独立状态事件若用 `Self` 安排或操作普通信号，可能承载状态的实体模板需要订阅该信号。只在模板挂载的状态校验实际模板。可由效果动态添加的状态按所有模板校验。武器和伤害响应查询扣除实际检查的工作量，验证条件的运行量随挂载的验证器数量增长。

| 内置预设 | 纯 INI 验收范围 |
| --- | --- |
| `PointDefense(Range,Period=15)` | 周期搜索带 `Interceptable` 标签的敌方空中实体。`Interceptor.Range` 展开出相同规则，普通无标签弹体通过。 |
| `ArmoredShield(Max=…,Armor=…)` | 护甲前按盾自身护甲吸收，容量不足时允许伤害溢出，周期恢复容量。支持 `Cap`、`Penetration`、`Period` 和 `Recovery`。在同一个伤害钩子中配置多层盾时，用 `Order` 指定各层顺序。 |
| `LifeSteal(Rate)` | 来源模板的 `OnPostDealDamage` 按目标实际损失为存活攻击者恢复生命。自伤、零实际损失和失效来源不会触发。 |
| `ReflectDamage(Rate)` | 从自身实际丢失的生命计算对存活来源的回伤。反伤者及其 House 是新命中的来源，反伤循环由事件链预算约束。 |

吸血和反伤均以 `Rate × 实际生命损失` 求值。吸血使用 `Eff_Heal`，在生命上限内恢复，跳过火力、护甲、受伤倍率和伤害钩子。反伤产生带来源的新命中，继续通过共享伤害管线。负值的 `Eff_DealDamage` 同样使用恢复语义。[预设运行回归](../crates/engine-sim/tests/status_and_events/status_presets.rs)
