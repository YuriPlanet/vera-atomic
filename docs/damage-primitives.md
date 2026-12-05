# 生命与同步伤害原语准入

## 四步检视

1. 护盾的吸收容量、恢复条件和间隔由现有实体计数器、具名条件和到期信号组合。受击时从剩余伤害扣减的动作需要阻塞同一笔伤害，直到拦截与致死判定完成。普通派生事件在后续队列中执行，无法满足这个提交顺序。
2. `Shield.Strength` 沿用预设兼容映射，展开为护盾计数器上限。恢复延迟沿用通用计时器，战斗层只识别当前伤害、生命和具名选取器。
3. 同一套阶段可支撑三种独立玩法。护盾用计数器吸收伤害，医疗用恢复效果增加生命，任务事件可以在特定单位或阶段通过致死前条件保护实体。每种用途由 INI 条件、作用域和效果配置。
4. 运行时补齐可同步改写的伤害事务与实体生命周期提交。实体生命采用现有稀疏存储，以生命归零触发死亡阶段并释放实体。弹头保存伤害倍率。索敌由筛选器决定。八步事务由仿真顺序推进，具名事件阶段给 INI 提供介入点，空订阅的阶段无需执行玩法规则。

## 执行与验收

伤害阶段共享其根事件的派生预算。单链或全帧熔断后，先前已接收的命中仍结算基础伤害，受熔断影响的后续规则跳过。护甲父链在编译时限为 256 个定义，循环和超限带 INI 源位置。

普通到期信号在自动武器结算后派发，产生的命中在状态脉冲之前结算。到期状态的护盾恢复因此可以读到同帧受击后的余量。串联效果等待当前阶段的命中、伤害钩子和子续体结算后再继续。[串联效果契约](effect-sequences.md) · [状态回归](../crates/engine-sim/tests/status_and_events/status_presets.rs)

黄金护盾夹具使用现有计数器与信号，在同帧受击时刷新恢复截止帧。纯 INI 回归覆盖护甲继承、护盾溢出、致死前干预、同桶冲突、熔断及场景中的代际复用。当前录像测试覆盖计时器到期帧的生命变化，并从独立初始化重放全部帧。[护盾与伤害回归](../crates/engine-sim/tests/combat/damage.rs) · [录制回归](../crates/engine-net/tests/recording.rs)

## 护甲前改写、数值表达式与阵营归属

正向命中先乘火力倍率，依次进入 `OnPreArmorDamage`、本体护甲和受伤倍率、`OnPreTakeDamage`、致死前判定及生命写入。每个同步钩子支持 `Order=<整数>`。从小到大执行的各组读取前面组写入的临时状态，同一组内保留共同前态。`Eff_SetDamage` 可改写剩余伤害，`Eff_AddCounter` 可同时结算容量扣费。任一组发生冲突或预算耗尽时，丢弃该钩子所有分组的改写、计数器写入与信号调度，已完成的前置钩子保留。没有 `Order` 的规则在所有有序组成功后形成独立桶，并读到有序组提交的状态。`ArmorFactor(护甲名)` 从当前弹头按继承链读取指定护甲倍率。护盾可据此组合容量、上限、穿透和溢出策略。[护盾分层与回滚回归](../crates/engine-sim/tests/combat/damage_values.rs)

数值条件与效果接受整数、内联表达式或 `[ValueExpr:名称]` 引用。表达式最多 16 层和 64 个指令，支持生命、计数器、水平欧氏距离、算术、`Min`、`Max`、`Clamp`、`Floor` 与 `IfGTE`。数值写入向零截断。算术溢出饱和，除零按分子符号饱和，零除零为零。缺失角色或倒置的限幅区间会使该值不可用。表达式指令计入当前查询或事件的工作额度。[表达式回归](../crates/engine-sim/tests/status_and_events/value_exprs.rs)

`DamageContext.Raw` 为火力倍率后的护甲前入参。`DamageContext.Absorbed` 累计改写移出的伤害。`DamageContext.Final` 在同步钩子中读取当前剩余，受击后和死亡钩子中读取实际生命损失。快照可在对应钩子的条件和同步效果中使用。[内联数值 INI 原稿](../crates/engine-sim/tests/fixtures/damage-values.ini)

`Eff_DealDamage(Source,Backlash,Source=Self)` 读取由实际伤害算出的 `Backlash`，并让仍有效的 `Self` 作为本次反伤来源。可用 `Warhead=名称` 指定弹头。省略 `Source=` 时沿用事件来源和已有的弹道火力快照。[反伤回归](../crates/engine-sim/tests/status_and_events/status_presets.rs)

`OnPostDealDamage` 在受击方的 `OnPostTakeDamage` 之后、死亡清理之前派发给有效来源的模板。`Self` 和 `Source` 都指向攻击者，`Target` 绑定原受击实体句柄。纯恢复使用 `Eff_Heal(目标,表达式)`，负值的 `Eff_DealDamage` 同样直接恢复生命至上限，跳过伤害倍率与伤害钩子。[治疗和来源回归](../crates/engine-sim/tests/combat/heal_attribution.rs)

发射、地格和延期信号保存施法者 House，同目标同帧到期的信号从共同前态收集写入。一个桶仅合并目标、弹头、`CasterHouse`、代际来源句柄与火力快照都相同的命中。各来源独立计算火力。重置定时器保留最早到期请求及其归属。旧 `Source` 句柄随代际失效，`CasterHouse` 仍可用于阵营级奖励。三类持久快照都进入状态哈希。[延迟归属回归](../crates/engine-sim/tests/abilities/caster_attribution.rs) · [多来源伤害回归](../crates/engine-sim/tests/combat/damage_sources.rs)
