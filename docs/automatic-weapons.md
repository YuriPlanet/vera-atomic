# 自动武器基线

实体用 `Weapons.Slots` 挂载槽位。`SearchArea` 指定选敌范围，`TargetFilter` 可追加筛选。能力使用 `TriggerMode=Auto` 和正整数帧 `Cooldown`。`Effects` 进入共享的效果执行器，可组合 `Set`、`SearchArea`、`ApplyStatus` 和 `Sequence`。直击用 `Eff_DealDamage`，发射用 `Eff_SpawnEntity`。当前自动武器需要地图，初始化以实体模板 ID 报告不可执行配置。[纯 INI 回归](../crates/engine-sim/tests/weapons.rs) · [录像回归](../crates/engine-net/tests/weapons_replay.rs)

`SelectCondition` 与区域、武器槽和能力的 `TargetFilter` 对同一候选取交集。筛选支持实体标签与 `Self`、`Ally`、`Enemy`，关系缺省为敌方。关系按当前 House 的 alliance 判断。候选默认来自生命值索引，也可通过区域的 `IndexTag` 读取标签索引。弹头的 `Verses` 只提供命中时的护甲倍率，主动索敌限制写在筛选器中。

每帧先处理命令事件根、状态验证、移动、投射物和地格，再结算挂起命中。自动武器从同一只读前态选择开火意图，按实体槽位交给效果执行器。开火结算后派发普通到期事件和状态脉冲。已接受的即时命中保留选择前态的火力倍率。每个实体按声明顺序查找第一个冷却完成且有合格目标的槽，目标按区域 `SortMode` 选择，同分按实体槽位。槽位冷却互相独立，`Cooldown=n` 且攻速倍率为 1 时，成功开火后过 `n` 帧可再次开火。其他正倍率使用 `ceil(n / 倍率)`，零倍率暂停开火。没有合格目标时不启动冷却，死亡和复用清除旧槽位冷却。[帧内阶段](primitive-contracts.md#公共编译和执行边界)

实体真实位置使用地图边界内统一的 `SpatialIndex`。武器查询、范围伤害与地格信号复用索引和地图边界裁剪。默认自动索敌使用生命值分桶，有生命值的飞行实体也可入选。配置 `IndexTag` 时只读对应标签分桶，普通无生命弹丸不占用这些候选。仅已挂武器的实体参与自动搜索。每实体每帧最多 2,048 次武器槽、分块、候选、关系、条件、标签与倍率检查，全帧最多 65,536 次。实体候选查不完整时丢弃此次查询。地格强攻按槽顺序保留已完整检查的前缀。两条路径均用 `ShooterBudget` 或 `FrameBudget` 诊断，逐帧轮转起点。[预算和强攻顺序回归](../crates/engine-sim/tests/force_attack.rs)

开火意图携带来源、目标、能力效果及选敌前态的火力倍率。发射后，投射物的到达效果可继续使用该倍率。`Source=` 绑定到其他实体时使用该实体的火力。仍绑定发射者时沿用快照。槽位只有在共享执行器接受开火效果后才进入冷却。[投射物契约](projectile-flight.md) · [发射回归](../crates/engine-sim/tests/golden_weapons.rs)

即时直击与范围伤害先准备全部有效命中，再预留事件链及全帧派生事件预算。零伤害或无生命值接触跳过命中扣账，空间查询仍扣工作额度。预算耗尽时丢弃当前桶，串联中已提交的阶段保留。尚无阶段被接受时，下帧可重试开火。发射投射物本身不计即时命中。溅射默认圆形，可显式选择方形。[纯 INI 运行回归](../crates/engine-sim/tests/auto_splash.rs) · [溅射形状](projectile-flight.md#弹头范围伤害)

通用区域查询、事件效果组合及当前筛选能力见[空间查询 ADR](adr-search-filter-cooldown.md)。
