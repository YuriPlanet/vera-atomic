# 投射物飞行草稿

`Locomotor` 的 `Mode=Ballistic` 支持以下引擎内定义的轨迹；这些规则不是原版兼容性结论。下例为静态编译用例，原稿由 `crates/engine-schema/tests/projectile_flight.rs` 直接编译。

```ini
[Locomotor:A]
Mode=Ballistic
Trajectory=Arc
Height=2
FlightTime=4
Scatter=0.25
[Locomotor:B]
Mode=Ballistic
Trajectory=Guided
Speed=0.5
TurnRate=0.125
Lifetime=30
[Locomotor:C]
Mode=Ballistic
Trajectory=Vertical
Height=5
[Locomotor:D]
Mode=Ballistic
Trajectory=Raise
Height=3
```

默认轨迹为 `Linear`，默认速度为每帧一格，默认寿命为 3600 帧。`Linear`、`Guided`、`Vertical` 和 `Raise` 的水平步进采用整数平方根计算 Q32.32 欧氏距离，轴向和对角飞行共用速度上限。每步取整可能在精确距离边界多用一帧。所有飞行基于同一帧前态计算，提交位置后按槽位处理出生与到达。到达和寿命耗尽都会回收实体，寿命耗尽时跳过到达事件。[飞行回归](../crates/engine-sim/src/projectile/tests.rs)

- `Arc` 在固定 `FlightTime` 内插值发射点和瞄准点，在两端高度的线性基线上叠加以 `Height` 为峰值的抛物线。速度由飞行时间确定。
- `Linear` 和 `Guided` 按本步占剩余水平距离的比例推进高度，到达时对齐瞄准高度。`Guided` 刷新有效目标，以同一插值比例调整航向各分量，每分量变化至多为 `TurnRate`。已在单步范围内的近共线前方目标允许定点误差范围内落点对齐。目标失效后保留最后的瞄准点和高度。
- `Vertical` 在水平面按欧氏距离接近目标，同时升高，`Raise` 先在原地升高再水平巡航。巡航高度为发射和瞄准高程的较大值加 `Height`，两者都按 `Speed` 降至瞄准高度。
- `Scatter` 在发射时按帧号、发射者和投射物句柄确定两个各自位于 `[-Scatter, Scatter]` 的水平偏移；偏移随制导目标移动。不同帧或实体可能产生不同散布。

实体 `z` 是 Q32.32 绝对世界高度，每一级地形高度对应 13/32 世界格；这是 VERA 的标尺选择，不代表原版兼容性。客户端按 60×30 像素的地格和每级 15 像素的高程投影，地形、实体、裁剪及拾取共享同一坐标变换。飞行从发射者高度起步。散布后的瞄准点仍在目标格时使用目标高度，落到其他格时使用该格地面高度，落点缺格时沿用目标高度。沿途地形阶跃不改变空中轨迹。只读 `projectile_altitude()` 返回绝对高度与脚下格高的有符号差，缺格或无地图时以零为基准。

到达时只有最初目标的同一代实体仍位于落点格内，事件的 `Target` 才有绑定；尚未扫描沿途接触、落点格内其他实体或多格占用。`Collider` 的具名组件允许挂载，但碰撞体积和显式 `Collider.Enabled` 暂未实现。零半径的直接伤害不能自动命中散布落点处的其他实体。分裂、空爆、武器连发及 Gatling 不由本草稿实现。

## 弹头范围伤害

下例为运行时验收用例原稿，由 `crates/engine-sim/src/splash.rs` 的测试编译并运行。

```ini
[Warhead:Blast]
CellSpread=2
PercentAtMax=0.5
[Locomotor:Shell]
Mode=Ballistic
Speed=1
[Entity:Attacker]
Components=Transform
[Entity:Victim]
Components=Transform,Vitality
Vitality.MaxHP=200
[Entity:Shot]
Components=Transform,EcaHost
Locomotor=Shell
Events=Impact
[Event:Impact]
Event=OnReachTarget
Effect=Eff_DealDamage(Self,100,Warhead=Blast),Eff_DestroyEntity(Self)
```

`CellSpread` 缺省为 0，只伤害选择器对应的实体，正范围最多 16 格。从规则 V14 起，正范围的 `SplashShape` 缺省为 `Circle`，按 XY 欧氏距离包含半径边界并计算衰减。依赖旧方形范围的 INI 应显式填写 `SplashShape=Square`，按切比雪夫距离计算衰减。两种形状均从中心的 1 线性插值到边界的 `PercentAtMax`（缺省 1），再应用护甲倍率。

范围伤害以伤害选择器为中心，`SplashLayer` 和 `SplashSurfaceId` 缺省为 `Ground` 与 0。`SplashLayer=Air` 可选中有生命值的空中实体。圆、方共用索引及每帧 65,536 次块和候选访问预算。耗尽时放弃整个事件桶或自动开火意图，命中另计派生事件预算。[防空溅射测试](../crates/engine-sim/tests/area_weapons.rs) · [溅射回归](../crates/engine-sim/src/splash.rs)

地面与非地面生命实体共享分块索引链接存储。空中溅射只遍历非地面分链。同块放入 2,048 个地面实体与一个空中实体时，空中查询仍只进行一次块访问及一次候选访问。[索引回归](../crates/engine-sim/src/spatial/tests.rs)

范围查询按既定提交顺序先到先使用预算，耗尽后本帧后续查询退避，持续高负载下后续查询可能反复无法执行。普通自动索敌另有轮转起点与独立工作预算，该轮转不保证范围查询公平。

自动武器通过共享效果执行器提交直击或实体发射，开火筛选由 `SearchArea` 和 `TargetFilter` 提供。弹丸从下一帧起处理出生并移动。到达事件沿用发射火力快照，可通过具名 `Source=` 选择其他来源并使用其火力。[火力归属回归](../crates/engine-sim/tests/projectile_firepower.rs) · [当前录像版本](../README.md#工作区与验证)

## 四步原语评审

1. **拆解。** 发射实体产生有生命周期的飞行状态；自动武器以阵营、标签、条件、与范围筛选目标；到达时使用现有事件节点和效果列表。飞行按活动状态推进，不新增逐帧 ECA 或玩法专用循环。
2. **检查专属键。** `Trajectory`、`Height`、`FlightTime`、`Scatter`、`TurnRate` 和 `Lifetime` 描述轨迹与约束；`CellSpread`、`PercentAtMax` 描述距离衰减。它们不命名某种武器或玩法。特定游戏里的对应别名与预设映射尚未实现，不能把这些字段当成原版兼容性结论。
3. **替换筛选和叶子。** 现有纯 INI 回归覆盖到达后增加计数器、到达后设置标签，以及自动选敌后用伤害拦截有生命值的飞行实体。默认索敌枚举生命值候选，显式 `IndexTag` 可枚举带标签的无生命值实体。点防御使用区域查询和销毁效果拦截 `Interceptable` 飞行实体。[弹道组合回归](../crates/engine-sim/tests/projectile_combinations.rs) · [黄金武器回归](../crates/engine-sim/tests/golden_weapons.rs) · [点防御回归](../crates/engine-sim/tests/status_presets.rs)
4. **最小增量与验证。** 内核只新增活动飞行状态、轨迹更新、到达事件和按地图索引收集范围接触；筛选、标签、计数、伤害和销毁沿用现有具名原语。正交参数的合法范围、目标复用、路径高度、散布复现、落点伤害、事件链预算均有测试。通用的定时子实体生成、多目标选择与多格/空中空间接触尚缺；分裂和空爆属于尚待这些通用能力组合的场景，本草稿不声称实现它们。
