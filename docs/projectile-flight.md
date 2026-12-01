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

运行时验收见 `crates/engine-sim/src/projectile.rs` 的测试。默认轨迹为 `Linear`，默认速度为每帧一格，默认寿命为 3600 帧。速度和水平距离使用 Q32.32 格坐标，水平距离以两坐标差绝对值的最大值计。飞行结束或者寿命耗尽后不占用地面移动格；寿命耗尽直接销毁，不发送到达事件。

- `Arc` 使用固定 `FlightTime` 在发射点和瞄准点之间插值，高度为以 `Height` 为峰值的抛物线；不接受 `Speed`。
- `Guided` 每帧更新活目标位置，对最大范数归一化的方向向量逐分量限制变化量 `TurnRate`。目标失效后保留最后瞄准点，生命期限制防止永久飞行。
- `Vertical` 在水平接近时升高，达到目标上方高度后垂直下降；`Raise` 先在原地升高，再水平巡航并垂直下降。两者高度变化速率与 `Speed` 相同。
- `Scatter` 在发射时按帧号、发射者和投射物句柄确定两个各自位于 `[-Scatter, Scatter]` 的水平偏移；偏移随制导目标移动。不同帧或实体可能产生不同散布。

高度是相对地面的抽象高度，地形高低和目标高度尚未参与。到达时只有最初目标的同一代实体仍位于落点格内，事件的 `Target` 才有绑定；尚未扫描沿途接触、落点格内其他实体或多格占用。`Collider` 的具名组件允许挂载，但碰撞体积和显式 `Collider.Enabled` 暂未实现。零半径的直接伤害不能自动命中散布落点处的其他实体。分裂、空爆、武器连发及 Gatling 不由本草稿实现。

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

`CellSpread` 默认为零，表示只伤害选择器对应的实体；正数范围为 0 到 16 格。`PercentAtMax` 默认 1，允许 0 到 1，按水平最大范数距离从中心的 1 线性插值至边界值，先进行范围衰减再应用护甲倍率。中心由伤害效果的选择器指定：上述例子选择弹丸自身，因此可在原目标移开时按落点造成范围伤害。当前仅有地图入口支持正半径：按格查询占位并去重，单个实体在两格临时占位时只计一次。全部命中计入事件预算，超限时整桶丢弃并记录诊断。多格建筑、空中实体、场景对象及地形接触尚未参与范围查询。

发射接口由仿真内部接收来源、目标和模板；独立的自动武器层尚需接入，并明确武器选敌与弹头权限。新发射的弹丸从下一帧开始处理出生事件并移动。规则表编码版本在本草稿中为 7，状态哈希版本为 8；合并其他并行变更后须统一版本并重录同一回放验收场景。
