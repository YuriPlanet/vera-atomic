# 自动武器基线

运行时验收的输入原稿是 [auto-weapons.ini](../crates/engine-sim/tests/fixtures/auto-weapons.ini)，由 [运行测试](../crates/engine-sim/tests/weapons.rs) 和 [录像测试](../crates/engine-net/tests/weapons_replay.rs) 直接编译。静态规则可使用更多定义；仿真仅接受以下可执行组合：实体挂载 `Weapons.Slots`，槽位有非负、最多 64 格的 `Range`（Q32.32 格数）、`Ability=...`，能力的 `TriggerMode=Auto`、正整数帧 `Cooldown`，恰有一个 `Eff_DealDamage(Target,damage[,warhead])`。范围大于 64、缺少参数、其他能力效果或无地图启动都会在仿真初始化报告实体模板 ID。主动命令、弹丸及其他技能状态尚不由此基线执行。

`SelectCondition`、槽位和能力各自的 `TargetFilter` 对同一候选交集生效。当前条件支持 `Always`、实体范围的 `HasTag` 与计数比较；筛选支持实体标签、`Self`、`Ally`、`Enemy`，不支持 `Neutral`。无任何筛选器默认敌方，定义筛选器但不声明关系也默认敌方。关系按当前 House 的 alliance 判断；同一实体为 `Self`，同联盟的其他实体为 `Ally`。目标须有生命值，且弹头对应目标护甲继承链的 `acquire` 权限为真。权限和实际伤害使用同一 `Rules::damage_response`；非零伤害倍率不代替开火权限。

每帧先提交命令和事件根、移动并处理既有伤害，然后在统一只读前态选择开火意图，按实体槽位顺序提交即时伤害，再运行到期事件。已接受的即时命中保留选择前态的火力倍率，受击方的管线仍按稳定顺序结算。每个实体按声明的武器槽顺序找第一个冷却完成且存在合格目标的槽；该槽选择定点欧氏距离最近的目标，同距离按实体槽位排序。槽位冷却互相独立，成功开火帧为 `f`、`Cooldown=n` 且攻速倍率为 1 时下次可在 `f+n` 开火；其他正倍率使用 `ceil(n / 倍率)`，零倍率暂停开火；开火没有命中候选则不启动冷却。死亡和复用清除旧槽冷却。伤害由现有伤害管线结算，因此可以触发生命、伤害事件和防死机制。

实体位置使用独立的地图边界 8×8 分块索引，出生、位移和销毁维护索引；共享 `SearchArea` 与筛选器负责候选查询，仅已挂武器的实体参与搜索。每个实体每帧最多 2048 次武器槽、分块、候选、关系或逐项条件、标签、倍率及护甲继承检查，全帧最多 65536 次；预算不足时该实体放弃此次全部候选并给出 `ShooterBudget` 或 `FrameBudget` 诊断，逐帧轮转起点防止全帧预算总是从同一实体开始。预算是工作上限，不是 2 万实体性能实测；高密度大范围搜索可能持续无法选择目标。

本变更更新规则编码 V7、状态哈希 V9 与录像格式 V7，并以相同验收场景重新生成回放基准。为后续弹丸提供 `FireIntent {source,target,effect,firepower}` 和 `dispatch_fire` 边界；弹丸尚未接入，不能从弹丸事件推测单一弹头，统一的选敌权限需要显式配置后才能扩展。

元逻辑拆分及仍未解决的通用 INI / 效果执行器边界见 [ADR](adr-search-filter-cooldown.md)。
