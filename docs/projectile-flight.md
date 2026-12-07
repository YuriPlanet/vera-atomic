# 飞行与碰撞

`Locomotor` 的 `Mode=Ballistic` 使用 Q32.32 三维点运动；这些规则不是原版兼容性结论。以下旧语法由规则编译器展开为向量参数，例子为静态编译用例，原稿由 `crates/engine-schema/tests/projectile_flight.rs` 直接编译。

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

旧的 `Trajectory`、`Height` 是输入兼容语法，由编译器展开；其展开不承诺逐帧复刻历史轨迹。各处理阶段按既有顺序生成并提交运动提案与事件。[向量推进器](../crates/engine-sim/src/motion/vector_motion.rs) · [飞行回归](../crates/engine-sim/src/combat/projectile/tests.rs)

#64 将实体持久 XYZ 的所有权统一交给 `EntityStore` 的世界位姿；空军、冲量和弹道积分时从该位姿与各自的速度、方向等运动状态构造临时提案。目标、航路和发射高度仍保留各自含义。状态编码对权威 XYZ 只写一次，不改变规则 INI；#64 的回归覆盖碰撞预算耗尽、落地占格与轨迹事件，并复验录像。[位姿提交](../crates/engine-sim/src/world/entity_view.rs) · [运动核](../crates/engine-sim/src/motion/vector_motion.rs) · [#64 验收](https://github.com/YuriPlanet/vera-atomic/pull/64)

[PR #66](https://github.com/YuriPlanet/vera-atomic/pull/66) 将冲量、受控飞行和弹体收敛为 `EntityStore` 中的一张 `VectorBody` 表。导引和触地策略与帧内实体、弹体阶段正交；两阶段使用同一碰撞预算，实体阶段先执行，剩余预算供弹体阶段使用。预算耗尽时丢弃尚未提交的提案；如果实体阶段持续耗尽预算，弹体可能持续延迟。该历史基线格式为 Rules V26 / State Hash V37 / Replay V35。[运动体](../crates/engine-sim/src/motion/vector_body.rs)

生命周期回归通过纯 INI 配置冲量、移动器状态覆盖、受控航点和落地事件，并检查实体身份、位姿、标签、空中筛选与安全占格。#66 的六组 32 玩家、20,000 实体各 500 帧规模回放及满世界变形在 Windows/Linux 逐帧一致。[生命周期测试](../crates/engine-sim/src/motion/vector_body/lifecycle_tests.rs) · [规模验证](https://github.com/YuriPlanet/vera-atomic/actions/runs/47273683904)

## 向量运动参数

`Mode=Ballistic` 和 `Mode=Flight` 均可声明以下向量参数。`Flight` 接入悬停和最低速度飞行、移动与巡逻命令，并使用实体来源的通用 `RouteCycle`；其参数和逻辑测试不代表原版空军手感的兼容性结论。INI 中填写十进制数，规则与仿真内部采用 Q32.32 定点数。[飞行测试](../crates/engine-sim/tests/vector_flight/air_flight.rs) · [实体路线原稿](../crates/engine-sim/tests/fixtures/route-entity.ini)

| 参数 | 含义和缺省值 |
| --- | --- |
| `Speed`、`MinSpeed` | 推进速度及下限，单位格/帧；缺省分别为 1 和 0。`MinSpeed` 约束推进速度，阻力和重力仍可改变最终速度。 |
| `Acceleration`、`Gravity` | 每帧改变速度的量，单位格/帧²，均缺省 0。重力向下作用。 |
| `Drag` | 每帧去除的速度比例，范围 0 至 1，缺省 0。 |
| `MaxFallSpeed` | 下落速度上限，单位格/帧；缺省为定点数可表示的最大值。 |
| `TurnRate` | 单位方向向量每帧的切向转向步长，范围 0 至 1；缺省 0 表示立即转向。它不是地面模式按整圈分度计量的整数转向率。 |
| `Homing`、`HomingDelay`、`HomingAltitude` | 是否追踪、延迟帧数和高度门槛；缺省分别为 `no`、0、0。对弹丸，高度门槛相对发射高度；延迟和高度门槛均满足后才激活追踪。 |
| `PreferredHeight`、`LiftRate` | 相对脚下地面的目标高度（格）和每帧垂直速度上限（格/帧），缺省均为 0；`LiftRate=0` 不启用高度调整。 |
| `BallisticAim`、`FlightTime` | 是否根据目标、重力和飞行时间求解初速度；缺省 `no`、0。启用时 `FlightTime` 必须为正且不超过 `Lifetime`。 |
| `InitialAim`、`LaunchVelocity` | `InitialAim=Full`（缺省，兼容 `yes`）使用三维目标方向，`None`（兼容 `no`）不添加目标初速度，`Horizontal` 只按水平面指向目标；`LaunchVelocity=Vector3(x,y,z)` 是以格/帧填写的独立偏移，始终叠加到求得的初速度上。`BallisticAim=yes` 时优先采用弹道解算，再叠加偏移。 |
| `Scatter`、`Lifetime` | 发射时确定的最大水平散布距离（格）及寿命（帧），缺省 0 和 3600。持续可控的 `Flight` 不按寿命自动退场；其运行能力要求 `Scatter=0` 和缺省寿命，需定时退场时使用独立 INI 计时器。 |

持续可控 `Flight` 的出生必须有地图；它使用玩家航点或通用路线目标转向，不接受 `BallisticAim`、非零 `FlightTime`、`HomingDelay` 或 `HomingAltitude`。`CirclingRadius` 给出无航点时的盘旋目标半径，速度和转向率仍决定实际可达轨迹。活动飞行实体不支持蓝图、多格占地、容器或挂接；现有 `Eff_ApplyImpulse` 不叠加到常态 `Flight`。若落地没有合法格，实体保持空中阻塞态，由 INI 效果决定移除或恢复升力；成功落地后不会自动再次起飞。[运行验收](../crates/engine-sim/tests/vector_flight/air_flight.rs)

`Status.OverrideLocomotor` 可引用移动器，`OverridePriority` 缺省为 0，数值较高的活动状态优先。最高优先级的多个状态指向同一移动器时兼容；指向不同移动器时发生冲突，地面移动暂停，非显式冲量记录冲突诊断，不按状态名称选择赢家。地面单位不会因为挂载向量移动器而自动离地。`Eff_ApplyImpulse(目标,原点,x,y,z,径向量[,移动器])` 将世界坐标三维偏移与从原点指向目标的径向量相加；正径向量推开，负值拉近。指定的移动器优先于状态覆盖和实体基础移动器，且须支持向量运动。[静态签名原稿](../crates/engine-schema/tests/vector_rules.rs) · [冲量与安全落地运行测试](../crates/engine-sim/src/motion/airborne/tests.rs)

地面出身的实体受到**未显式指定移动器**的冲量后，如果其运动尚未超时或停止，活动状态覆盖切换为有效的可控 `Flight`，同一运动体会在后续实体阶段切换到航点导引，沿用当时位姿、速度和实体身份。覆盖撤销或切换到地面移动器后，它回到惯性运动；安全落格使用当时有效地面移动器的 `Surfaces` 和 `SpeedByLand`。显式指定的冲量移动器仍优先，不被状态覆盖接管。[纯 INI 生命周期与落格回归](../crates/engine-sim/src/motion/vector_body/lifecycle_tests.rs)

可控 `Flight` 同时满足 `MinSpeed=0`、`LiftRate>0` 和 `PreferredHeight>0` 时使用贴地悬停：接触脚下地形时高度不低于地表，实体仍处于空中，也不取得地面占格；其他受控飞行配置按安全落地策略处理。启用 `BlockedByTerrain`、升力小于重力时的连续贴地行为也由纯 INI 回归检查。[悬停回归](../crates/engine-sim/src/motion/vector_body/lifecycle_tests.rs)

到达触发 `OnReachTarget`，寿命耗尽触发 `OnMotionTimeout`；运动器本身不销毁实体。需要回收的弹道必须订阅两个事件并各自执行 `Eff_DestroyEntity(Self)`。到达和超时互斥，终止状态不会再次触发事件。带 `Sequence` 的到达效果应把销毁放在序列的最后一步，以免中间步骤失去事件主体。事件桶熔断仍遵循仿真的预算规则。

实体 `z` 是 Q32.32 绝对世界高度，每一级地形高度对应 13/32 世界格；这是 VERA 的标尺选择，不代表原版兼容性。客户端按 60×30 像素的地格和每级 15 像素的高程投影，地形、实体、裁剪及拾取共享同一坐标变换。飞行从发射者高度起步。散布后的瞄准点仍在目标格时使用目标高度，落到其他格时使用该格地面高度，落点缺格时沿用目标高度。沿途地形阶跃不改变空中轨迹。只读 `projectile_altitude()` 返回绝对高度与脚下格高的有符号差，缺格或无地图时以零为基准。

`BlockedByTerrain=yes` 检查沿途地形；`BlockedByTags` 检查具有真实地表占格且匹配标签的实体柱体，`Collider.Height` 从被占格的当地地表向上计量，多格足迹的每格使用各自高度。扫掠使用实际命中点与命中格。弹体停在命中点；可控 `Flight` 碰撞时停留在该步原合法位置，并在事件中绑定实际碰撞格和对象，以便后续反向移动。几何阻挡提前结束运动时派发 `OnReachTarget`；活体安全降落通过 `OnLanded`，两者不是同一个事件。当前碰撞不包括飞行实体之间互撞；`SplashShape=Sphere` 配合 `SplashLayer=Air` 仍可按三维距离伤害空中实体。[扫掠回归](../crates/engine-sim/src/motion/vector_collision/tests.rs) · [空爆回归](../crates/engine-sim/src/combat/splash/sphere_tests.rs)

碰撞扫掠每帧共用 65,536 单位工作预算。执行顺序为实体运动体（`Body`）阶段、挂点刷新和进格事件、弹体（`Projectile`）阶段；前一阶段未用完的预算供后一阶段使用。每个阶段内部按槽位排序并按帧轮转起点；预算不足时尚未提交的运动提案延期，已提交的其他运动保留，`vector_collision_budget_exhausted()` 提供当帧诊断。实体阶段持续耗尽预算可能使弹体持续延期；该上限是确定性工作预算，不是实测帧耗时。[共享预算回归](../crates/engine-sim/src/motion/vector_body/lifecycle_tests.rs)

## 弹头范围伤害

下例为运行时测试用例原稿，由 `crates/engine-sim/src/combat/splash/tests.rs` 的测试编译并运行。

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
Events=Impact,ProjectileTimeout
[Event:Impact]
Event=OnReachTarget
Effect=Eff_DealDamage(Self,100,Warhead=Blast),Eff_DestroyEntity(Self)
[Event:ProjectileTimeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
```

`CellSpread` 缺省为 0，只伤害选择器对应的实体，正范围最多 16 格。从规则 V14 起，正范围的 `SplashShape` 缺省为 `Circle`，按 XY 欧氏距离包含半径边界并计算衰减。依赖旧方形范围的 INI 应显式填写 `SplashShape=Square`，按切比雪夫距离计算衰减。两种形状均从中心的 1 线性插值到边界的 `PercentAtMax`（缺省 1），再应用护甲倍率。

范围伤害以伤害选择器为中心，`SplashLayer` 和 `SplashSurfaceId` 缺省为 `Ground` 与 0。`SplashLayer=Air` 可选中有生命值的空中实体；`Sphere` 按 XYZ 绝对高度计算距离和衰减。圆、方、球共用索引及每帧 65,536 次块和候选访问预算。耗尽时放弃整个事件桶或自动开火意图，命中另计派生事件预算。[防空溅射测试](../crates/engine-sim/tests/combat/area_weapons.rs) · [溅射回归](../crates/engine-sim/src/combat/splash.rs)

地面与非地面生命实体共享分块索引链接存储。空中溅射只遍历非地面分链。同块放入 2,048 个地面实体与一个空中实体时，空中查询仍只进行一次块访问及一次候选访问。[索引回归](../crates/engine-sim/src/world/spatial/tests.rs)

范围查询按既定提交顺序先到先使用预算，耗尽后本帧后续查询退避，持续高负载下后续查询可能反复无法执行。普通自动索敌另有轮转起点与独立工作预算，该轮转不保证范围查询公平。

自动武器通过共享效果执行器提交直击或实体发射，开火筛选由 `SearchArea` 和 `TargetFilter` 提供。弹丸从下一帧起处理出生并移动。到达事件沿用发射火力快照，可通过具名 `Source=` 选择其他来源并使用其火力。[火力归属回归](../crates/engine-sim/tests/vector_flight/projectile_firepower.rs) · [当前录像版本](../README.md#工作区与验证)

## 四步原语评审

1. **拆解。** 发射实体产生有生命周期的飞行状态；自动武器以阵营、标签、条件、与范围筛选目标；到达时使用现有事件节点和效果列表。飞行按活动状态推进，不新增逐帧 ECA 或玩法专用循环。
2. **检查专属键。** `Trajectory`、`Height`、`FlightTime`、`Scatter`、`TurnRate` 和 `Lifetime` 描述轨迹与约束；`CellSpread`、`PercentAtMax` 描述距离衰减。它们不命名某种武器或玩法。特定游戏里的对应别名与预设映射尚未实现，不能把这些字段当成原版兼容性结论。
3. **替换筛选和叶子。** 现有纯 INI 回归覆盖到达后增加计数器、到达后设置标签，以及自动选敌后用伤害拦截有生命值的飞行实体。默认索敌枚举生命值候选，显式 `IndexTag` 可枚举带标签的无生命值实体。点防御使用区域查询和销毁效果拦截 `Interceptable` 飞行实体。[弹道组合回归](../crates/engine-sim/tests/vector_flight/projectile_combinations.rs) · [黄金武器回归](../crates/engine-sim/tests/combat/golden_weapons.rs) · [点防御回归](../crates/engine-sim/tests/status_and_events/status_presets.rs)
4. **最小增量与验证。** 热路径负责活动飞行状态、轨迹和有界空间接触；筛选、标签、计数、伤害和销毁沿用现有具名原语。正交参数的合法范围、目标复用、路径高度、散布复现、阻挡、三维范围伤害和事件链预算均有测试；空中实体之间的连续碰撞不在本切片内。
