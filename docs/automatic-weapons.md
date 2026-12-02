# 自动武器基线

运行时验收直接编译 [auto-weapons.ini](../crates/engine-sim/tests/fixtures/auto-weapons.ini)。实体用 `Weapons.Slots` 挂载槽位，槽位用 `SearchArea=名称` 指定范围。旧 `Range` 语法仍可由编译器展开。武器能力需要 `TriggerMode=Auto`、正整数帧 `Cooldown`，以及单个 `Eff_DealDamage(Target,damage[,warhead])` 或 `Eff_SpawnEntity(模板)`。缺少参数、旧范围大于 64、其他能力效果或无地图启动会在仿真初始化报告实体模板 ID。主动施放与其他技能状态由后续阶段接入。[运行测试](../crates/engine-sim/tests/weapons.rs) [录像测试](../crates/engine-net/tests/weapons_replay.rs)

`SelectCondition` 与区域、武器槽和能力的 `TargetFilter` 对同一候选取交集。条件支持 `Always`、实体存活、标签、实体计数比较和有界 `ValueExpr` 比较，也可引用具名条件。武器的默认关系为敌方，`Self`、`Ally` 和 `Enemy` 按实体身份及 House 的 alliance 计算。候选默认来自生命值索引，也可通过 `IndexTag` 查询标签索引。配置索敌弹头时，`acquire` 权限必须为真，开火许可和伤害共用护甲继承查表。[筛选能力与预算](../crates/engine-sim/src/target_filter.rs)

每帧先处理命令事件根、状态验证、移动、投射物和地格，再结算挂起命中。自动武器从统一只读前态选择开火意图，按实体槽位提交即时伤害或发射投射物，结算后才派发普通到期事件和状态脉冲。已接受的即时命中保留选择前态的火力倍率。每个实体按声明顺序查找第一个冷却完成且有合格目标的槽，目标按区域 `SortMode` 选择，同分按实体槽位。槽位冷却互相独立，`Cooldown=n` 且攻速倍率为 1 时，成功开火后过 `n` 帧可再次开火。其他正倍率使用 `ceil(n / 倍率)`，零倍率暂停开火。没有合格目标时不启动冷却，死亡和复用清除旧槽位冷却。[帧内阶段](primitive-contracts.md#公共编译和执行边界)

实体真实位置使用地图边界内统一的 `SpatialIndex`。武器查询、范围伤害与地格信号复用索引和地图边界裁剪。默认自动索敌使用生命值分桶，有生命值的飞行实体也可入选。配置 `IndexTag` 时只读对应标签分桶，普通无生命弹丸不占用这些候选。仅已挂武器的实体参与自动搜索。每实体每帧最多 2,048 次武器槽、分块、候选、关系、条件、标签、倍率及护甲继承检查，全帧最多 65,536 次。预算不足时放弃此次全部候选并给出 `ShooterBudget` 或 `FrameBudget`，逐帧轮转起点。密集区域可能连续多帧用尽预算。

自动武器和弹丸共用开火意图，包含来源、目标、效果与冻结的火力倍率。发射槽省略 `AcquireWarhead` 时按筛选器选敌，显式配置时额外检查护甲许可。即时武器仍可沿用伤害效果自带的弹头许可。[投射物契约](projectile-flight.md) · [纯 INI 发射回归](../crates/engine-sim/tests/golden_weapons.rs)

即时直击与范围伤害先准备全部有效命中，再预留事件链及全帧派生事件预算。零伤害或无生命值接触跳过命中扣账，空间查询仍扣工作额度。任一预算不足时整次攻击取消，冷却尚可重试。发射投射物本身不计即时命中。溅射默认圆形，可显式选择方形。[纯 INI 运行回归](../crates/engine-sim/tests/auto_splash.rs) · [溅射形状](projectile-flight.md#弹头范围伤害)

通用区域查询、事件效果组合及当前筛选能力见[空间查询 ADR](adr-search-filter-cooldown.md)。
