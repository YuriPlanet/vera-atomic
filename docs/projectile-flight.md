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

运行时验收见 `crates/engine-sim/src/projectile/tests.rs` 和 `pose_tests.rs`。默认轨迹为 `Linear`，默认速度为每帧一格，默认寿命为 3600 帧。速度、`Height` 和水平距离使用 Q32.32 世界格坐标，水平距离以两坐标差绝对值的最大值计。所有飞行基于同一帧前态计算，统一提交位置后按槽位处理出生和到达事件；到达后不论事件是否匹配或被熔断都会清理实体，寿命耗尽直接销毁而不发送到达事件。事件全帧熔断不会暂停物理飞行与到期清理。

- `Arc` 在固定 `FlightTime` 内插值发射点和瞄准点，在两端高度的线性基线上叠加以 `Height` 为峰值的抛物线。速度由飞行时间确定。
- `Linear` 和 `Guided` 按本步水平移动量占剩余水平距离的比例推进高度，水平到达时对齐瞄准高度。`Guided` 刷新代际有效的目标，并逐分量限制归一化水平方向的变化量 `TurnRate`。目标失效后保留最后的水平瞄准点和高度。
- `Vertical` 在水平接近时升高，`Raise` 先在原地升高再水平巡航。巡航高度是发射和瞄准高程的较大值加 `Height`，两者都按 `Speed` 降至瞄准高度。
- `Scatter` 在发射时按帧号、发射者和投射物句柄确定两个各自位于 `[-Scatter, Scatter]` 的水平偏移；偏移随制导目标移动。不同帧或实体可能产生不同散布。

实体 `z` 是 Q32.32 绝对世界高度，每一级地形高度对应 13/32 世界格；这是 VERA 的标尺选择，不代表原版兼容性。客户端每级仍投影 8 像素，实体与地形使用同一标尺。飞行从发射者高度起步。散布后的瞄准点仍在目标格时使用目标高度，落到其他格时使用该格地面高度，落点缺格时沿用目标高度。沿途地形阶跃不改变空中轨迹。只读 `projectile_altitude()` 返回绝对高度与脚下格高的有符号差，缺格或无地图时以零为基准。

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
Components=Transform,Locomotor_Ballistic,EcaHost
Locomotor=Shell
Events=Impact
[Event:Impact]
Event=OnReachTarget
Effect=Eff_DealDamage(Self,100,Blast),Eff_DestroySelf
```

`CellSpread` 默认为零，表示只伤害选择器对应的实体；正数范围为 0 到 16 格。`PercentAtMax` 默认 1，允许 0 到 1，按水平最大范数距离从中心的 1 线性插值至边界值，先进行范围衰减再应用护甲倍率。中心由伤害效果的选择器指定：上述例子选择弹丸自身，因此可在原目标移开时按落点造成范围伤害。当前仅有地图入口支持正半径：通过共享 `SpatialIndex` 按实体真实位置查询，使用与自动索敌和地格信号相同的地图边界裁剪；范围及衰减仍按水平最大范数，即切比雪夫正方形。实际格查询和候选访问计入范围伤害全帧共享的 65,536 次工作预算，即使没有有效命中或重复查询也计费；耗尽时记录诊断，丢弃整个事件桶或自动开火意图。全部命中另计入原有事件预算。多格建筑、空中实体、场景对象及地形接触尚未参与范围查询。

范围查询按既定提交顺序先到先使用预算，耗尽后本帧后续查询退避，持续高负载下后续查询可能反复无法执行。普通自动索敌另有轮转起点与独立工作预算，该轮转不保证范围查询公平。

发射接口由仿真内部接收来源、目标和模板。自动武器使用同一 `dispatch_fire` 提交直击或实体发射；发射实体的槽位须显式配置 `AcquireWarhead`，由该弹头的护甲响应决定自动选敌许可。飞行实体保存发射时的火力倍率，直接到达事件产生的伤害和范围接触沿用这一快照，即使来源的倍率发生变化或来源已销毁；其后独立 ECA 派生的伤害沿用自身来源的动态倍率。`crates/engine-sim/tests/projectile_firepower.rs` 以纯 INI 验证这些情况。新发射的弹丸从下一帧开始处理出生事件并移动。飞行功能引入时规则表编码为 V8、状态哈希为 V10、录像格式为 V8。既有三份回放哈希当时按同一场景重新生成，仿真源码提交为 `42d3240`；这些场景验证回放一致性，不代表飞行性能验收。当前版本见 [README](../README.md#工作区与验证)。

## 四步原语评审

1. **拆解。** 发射实体产生有生命周期的飞行状态；自动武器以阵营、标签、条件、范围和显式护甲响应筛选目标；到达时使用现有事件节点和效果列表。飞行按活动状态推进，不新增逐帧 ECA 或玩法专用循环。
2. **检查专属键。** `Trajectory`、`Height`、`FlightTime`、`Scatter`、`TurnRate` 和 `Lifetime` 描述轨迹与约束；`CellSpread`、`PercentAtMax` 描述距离衰减。它们不命名某种武器或玩法。特定游戏里的对应别名与预设映射尚未实现，不能把这些字段当成原版兼容性结论。
3. **替换筛选和叶子。** 已做纯 INI 运行验收的三类组合在 `crates/engine-sim/tests/projectile_combinations.rs`：到达后增加计数器的非伤害投递、到达后设置标签的延迟状态、用现有自动选敌与伤害拦截可受伤飞行实体。黄金 01 的两种弹丸和阵营/护甲选敌另见 `golden_weapons.rs`。当前自动武器要求目标拥有生命值，因此不声称已支持向任意无生命值对象自动投递；轨迹和事件的内部发射边界不依赖伤害叶子。
4. **最小增量与验证。** 内核只新增活动飞行状态、轨迹更新、到达事件和按地图索引收集范围接触；筛选、标签、计数、伤害和销毁沿用现有具名原语。正交参数的合法范围、目标复用、路径高度、散布复现、落点伤害、事件链预算均有测试。通用的定时子实体生成、多目标选择与多格/空中空间接触尚缺；分裂和空爆属于尚待这些通用能力组合的场景，本草稿不声称实现它们。
