# 自动武器基线

运行时验收直接编译 [auto-weapons.ini](../crates/engine-sim/tests/fixtures/auto-weapons.ini)。实体用 `Weapons.Slots` 挂载槽位，槽位用 `SearchArea=名称` 指定范围。旧 `Range` 语法仍可由编译器展开。武器能力需要 `TriggerMode=Auto`、正整数帧 `Cooldown`，以及单个 `Eff_DealDamage(Target,damage[,warhead])` 或 `Eff_SpawnEntity(模板)`。缺少参数、旧范围大于 64、其他能力效果或无地图启动会在仿真初始化报告实体模板 ID。主动施放与其他技能状态由后续阶段接入。[运行测试](../crates/engine-sim/tests/weapons.rs) [录像测试](../crates/engine-net/tests/weapons_replay.rs)

`SelectCondition` 与区域、武器槽和能力的 `TargetFilter` 对同一候选取交集。条件支持 `Always`、实体范围的 `HasTag` 与计数比较。筛选支持实体标签、`Self`、`Ally` 和 `Enemy`，关系缺省为敌方。关系按当前 House 的 alliance 判断。候选默认来自生命值索引，也可通过区域的 `IndexTag` 查询标签索引。弹头的 `acquire` 权限必须为真，开火权限和实际伤害使用同一护甲继承查表。

每帧先提交命令和事件根、移动并处理既有伤害，然后在统一只读前态选择开火意图，按实体槽位顺序提交即时伤害或发射投射物，再运行到期事件。已接受的即时命中保留选择前态的火力倍率，受击方的管线仍按稳定顺序结算。每个实体按声明的武器槽顺序找第一个冷却完成且存在合格目标的槽。该槽按区域的 `SortMode` 选第一个目标，同分按实体槽位。槽位冷却互相独立，成功开火帧为 `f`、`Cooldown=n` 且攻速倍率为 1 时下次可在 `f+n` 开火；其他正倍率使用 `ceil(n / 倍率)`，零倍率暂停开火；开火没有命中候选则不启动冷却。死亡和复用清除旧槽冷却。伤害由现有伤害管线结算，因此可以触发生命、伤害事件和防死机制。

实体真实位置使用地图边界内统一的 `SpatialIndex`。武器查询、范围伤害与地格信号复用索引和地图边界裁剪。默认自动索敌使用生命值分桶，有生命值的飞行实体也可入选。配置 `IndexTag` 时只读对应标签分桶，普通无生命弹丸不占用这些候选。仅已挂武器的实体参与自动搜索。每实体每帧最多 2,048 次武器槽、分块、候选、关系、条件、标签、倍率及护甲继承检查，全帧最多 65,536 次。预算不足时放弃此次全部候选并给出 `ShooterBudget` 或 `FrameBudget`，逐帧轮转起点。密集区域可能连续多帧用尽预算。

自动武器和弹丸共用开火意图，包含来源、目标、效果与冻结的火力倍率。发射槽省略 `AcquireWarhead` 时按筛选器选敌，显式配置时额外检查护甲许可。即时武器仍可沿用伤害效果自带的弹头许可。[投射物契约](projectile-flight.md) · [纯 INI 发射回归](../crates/engine-sim/tests/golden_weapons.rs)

即时直击与范围伤害先准备全部有效命中，再预留事件链及全帧派生事件预算。零伤害或无生命值接触跳过命中扣账，空间查询仍扣工作额度。任一预算不足时整次攻击取消，冷却尚可重试。发射投射物本身不计即时命中。溅射默认圆形，可显式选择方形。[纯 INI 运行回归](../crates/engine-sim/tests/auto_splash.rs) · [溅射形状](projectile-flight.md#弹头范围伤害)

元逻辑拆分及仍未解决的通用 INI / 效果执行器边界见 [ADR](adr-search-filter-cooldown.md)。
