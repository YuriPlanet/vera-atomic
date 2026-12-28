# 预设与实例

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

预设可以把多个设置组合成一个键。可以直接使用内置预设，也可以随 Mod 提供自己的预设库。视觉预设的定义方式见[单位外观](06-battlefield-visuals.md#视觉预设)。

## 使用预设

### 给单位添加护盾

- 对于提供了简写的预设，可以直接在单位上填写对应的键，也可以用 `@Preset` 调用。下例中的两个单位都拥有 300 点护盾。
- `Shield.Respawn` 指定每次恢复的点数，`Shield.RespawnRate` 指定恢复间隔，`Shield.IdleRate` 指定开始恢复前的等待时间。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Entity:Scout]
Vitality.MaxHP=100
Shield.Strength=300          ; 正整数，必填
Shield.Respawn=10            ; 正整数，默认 10
Shield.RespawnRate=15        ; 逻辑帧，默认 15
Shield.IdleRate=90           ; 逻辑帧，默认 90

[Entity:Guard]
Vitality.MaxHP=100
@Preset=StandardShield(300)  ; 使用相同的默认恢复设置
```

> [!WARNING]
> 同一个对象只能选用一种写法调用同一预设。即使两种写法来自不同的包含文件，也会发生冲突。

### 内置预设

| 预设 | 宿主与说明 |
| :--- | :--- |
| `Primary(Ability)` / `Primary=<能力>` | 实体主武：将能力前置到 `Abilities`；能力本身的 `SearchArea`、筛选和效果须由作者配置。 |
| `Secondary(Ability)` / `Secondary=<能力>` | 实体副武：将能力追加到 `Abilities`。自动武器按该列表顺序选择；重复能力会报编译错误。 |
| `StandardShield(Max,...)` | 实体护盾：前置伤害事件、计数器、延迟回复及状态条。 |
| `PointDefense(Range,Period=15)` | 实体点防御：定时扫描 `Interceptable` 敌方空中实体并销毁。 |
| `Splash(Radius=...,Damage=...,PercentAtMax=0.5,Center=TargetCell)` | 效果：生成地面圆柱搜索、距离衰减表达式和伤害叶节点；`Center` 也可设为 `Self` 或 `Target`。本示范不指定弹头。 |
| `Crush()` | 实体：添加 `AtomicCrusher` 标签和接触销毁事件，并注册 `AtomicCrushable` 标签。作者还须在 `[Pathfinding]` 显式配置敌方 `Prospective` 规则，目标须带 `AtomicCrushable`。其他接触规则应避免对友方触发此事件。 |

`StandardShield` 的 `BarColor` 决定状态条槽名；实际颜色由客户端配置。复杂示范如护甲护盾、吸血与反伤保留在测试专用 [test-mechanics-presets.ini](../../crates/engine-schema/tests/fixtures/test-mechanics-presets.ini)，Mod 可依据该原稿自行定义；使用前需加载相应的预设定义。

### 运动预设

- 在移动器上指定 `Mode=Ballistic` 后，可以使用下列预设。所有距离和时间单位见[飞行与落地](03-movement-and-pathfinding.md#飞行与落地)。

| 运动方式 | 预设名称 | 可直接填写的键 |
| --- | --- | --- |
| 直线 | `LinearMotion` | `Linear.Speed`（每帧 1/64 格） |
| 追踪（角度） | `GuidedMotion` | `Guided.Speed`（每帧 1/64 格）、`Guided.TurnSpeed`（圈/帧） |
| 追踪（增益） | `GuidedSteeringMotion` | `GuidedSteer.Speed`（每帧 1/64 格）、`GuidedSteer.SteeringGain`（0–1） |
| 弧线 | `ArcMotion` | `Arc.Height`、`Arc.Frames` |
| 竖直 | `VerticalMotion` | `Vertical.Height`、`Vertical.Speed`（每帧 1/64 格，上限 63.75） |
| 上升 | `RaiseMotion` | `Raise.Height`、`Raise.Speed`（每帧 1/64 格，上限 63.75） |

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Locomotor:Shell]
Mode=Ballistic
Arc.Height=1  ; 高度，单位为格
Arc.Frames=4  ; 逻辑帧
```

等价调用为 `@Preset=ArcMotion(Height=1,Frames=4)`，展开后得到 `InitialAim=Ballistic`、`FlightTime=4` 和 `Gravity=0.5`。 [弹道静态编译用例](../../crates/engine-schema/tests/motion_rules/projectile_flight.rs)对照底层字段与预设。运动器宿主保留 `Mode=Ballistic`。追踪预设明确区分角度入口 `GuidedMotion` 与增益入口 `GuidedSteeringMotion`，每种入口只使用一种转向单位。

<a id="yr-core"></a>

## YR-Core 遭遇战预设

从[完整入口](../../crates/engine-client/scenarios/skirmish-pack/rules.ini)开始改包。[库入口](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules.ini)定义预设和裸键，[宿主入口](../../crates/engine-client/scenarios/skirmish-pack/rules/rules.ini)组装实际规则。主仓保留两者的明文。分发时可把库或运行规则单独打包。

| 从哪里开始 | 作者写法与约束 |
| --- | --- |
| [基地车](../../crates/engine-client/scenarios/skirmish-pack/rules/yards.ini)和[步兵](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini) | `YRChangeForm` 使用 `ChangeForm.Into`，格偏移 `ChangeForm.X` / `ChangeForm.Y` 缺省为零。展开与收起独立给出目标和偏移，保留生命比例。 |
| [建造与训练](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | `YRBuildStructure` 和 `YRTrainUnit` 分别以 `BuildStructure.*` 和 `TrainUnit.*` 声明产物、队列、价格、帧数。两者均绑定 `ChargeModifier=BuildSpeed`；`YRTrainUnit` 另有 `TrainUnit.Scale` 可绑定 `CostScale` 表达式，车辆/舰船订单用它接入 `NAINDP` 的指数折扣。有出口的队列默认按出口放行。三阵营车厂在 `TrainUnit.*` 之外加 `@Preset=YRDockingBay()`，统一[完工后等待 39 帧与易主交接](05-abilities-production-and-economy.md#product-handoff)，出厂后向集结点移动。`YRGrantProduct` 用于免费赠车。科技前置及按钮顺序由宿主指定。 |
| [建造厂](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/construction.ini)和[建筑](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/buildings.ini) | `YRConstructionYard` 生成独立建筑与防御队列。`YRProductionFacility` 生成训练队列和出口。`YRNavalFactory` 生成舰船队列，并同时绑定 `Footprint.Surfaces=Water`、`Footprint.Adjacent=Ground\|Beach` 与 `ExitSurfaces=Water`；`Adjacent` 默认 12 且约束基地邻接。同名队列通过 `Ensure=yes` 复用，几何冲突会报错。`YRPowerGenerator` 计算受损发电量，产线用 `@Preset=YRPowerPenalty()` 绑定[低电降速](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/power.ini)。 |
| [乘员](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini) | `YRInfantry` 已附带基础登乘绑定；未使用该预设的基础步兵用 `YRPassengerSlot`（如 `E1`/`E2`）。可被运输的载具用 `YRVehicleSlot(Size=...)`，默认尺寸 3；它把 `CargoSize` 设为占用容量并追加 `Transport_VehiclePassenger` 标签和登乘/卸载绑定。容器用 `Container.Capacity` 与可选的 `Container.SizeLimit` 同时限制总容量和单体尺寸。 |
| [建筑实例](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini)和[防御实例](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini) | `YROreRefinery` 绑定并发起赠车技能，`YRRadarFacility` 落地后提供雷达标签。[心灵探测器](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini)的普通视野为 10 格。用 [YRRevealIdentity](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/identity.ini) 分别设置反隐、识破和行动终点接收半径，实战均取 15 格且要求供电。`YROrderTracking` 挂在可被探测的行动方。主动揭幕用持续时间 0 只写探索记忆。`YRStaticDefense` 与 `YRPoweredEmplacement` 区分耗电。`YRBarrierSegment` 是可建造蓝图，`YRPlacedBarrier` 为预置墙提供几何、耐久、护甲和被动障碍标签。 |
| [地图生态预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/terrain.ini)和[实战实例](../../crates/engine-client/scenarios/skirmish-pack/rules/terrain.ini) | `YRTerrainDecoration` 为可毁地形设置单格占地与木甲。与墙共用 `Terrain_PassiveObstacle` 排除普通警戒索敌。`YROreSource` 把触发和产矿分为两个可替换事件。`YRSupplyCrate` 绑定非排他接触事件，以 `Reward` 替换奖励。 |
| [从属派工](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/production.ini) | 在生产技能填写 `LaunchAircraft.Product`、`LaunchAircraft.Queue`、`LaunchAircraft.Frames`、`LaunchAircraft.Link`，或显式使用 `YRLaunchAircraft`。同一条链同时用于产物关联与返程绑定。产物须有同名标签和完整的采集路线，交货点仍须通过 `RouteCycle.DepotFilter`。自动补员用 `YRWorkerPool`，填写 `WorkerPool.Product`、`WorkerPool.Queue`、`WorkerPool.Delay`。队列容量决定总人数，损失后等待 `Delay` 帧再生产，`WorkerPool.Frames` 缺省一帧，来源变形保留成员与等待时间。见[三种写法的静态等价测试](../../crates/engine-client/tests/yr_core_equivalence.rs)。 |
| [采矿与油井](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) | `YRHarvestOre` 用 `HarvestOre.Capacity` 设置矿石与宝石共用的容量，另由 `RouteCycle.MixResources=yes` 允许续采其他矿种。默认每 19 帧采一份，续采 6 格，停靠 29 帧。用 `HarvestOre.LoadTicks`、`HarvestOre.ContinueRadius`、`HarvestOre.UnloadTicks` 修改。入口相对偏移由 `HarvestOre.DockX` 和 `HarvestOre.DockY` 指定，默认分别为 4 和 1。`YRHarvestOre` 与 `YRAircraftSortie` 的 `OreScale`/`GemScale` 和 `OreRemainder`/`GemRemainder` 控制按通道缩放及余数结转，默认接入 `GAOREP` 的 +25% 倍率。`YROilIncome` 将 `OilIncome.Award`、`OilIncome.Income`、`OilIncome.Period` 分别用于首次占领奖励、周期收入和间隔。 |
| [固定挂点与制导](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini) | 固定炮座在实体上用 `YRFixedMuzzle` 的 `PixelX`、`PixelY` 声明等距屏幕偏移，展开为 `Muzzle.WorldOffset`。载具的车身偏移用 `Muzzle.FireFLH`，两者互斥。弹体运动器用 `YRGuidedMissile` 指定 `Speed`、`TurnRate`、`Life`，炮管另填 `Forward`、`Left`、`Height`（leptons）。同一段位移只写一次。 |
| [共享晋升](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/veterancy.ini) | `YRRankProgression` 以 `RankProgression.Counter` 指定经验计数器，击败合格敌方对象时按对方标准造价乘军衔权重 1 / 2 / 3 计分，达到自身标准造价的 3 / 6 倍晋升。`RankProgression.BaseStatus` 在老兵和精英均生效，`RankProgression.BonusStatus` 只授予精英额外能力，`ChangeFormWithRank.Counter` 指定变形继承的计数器。军衔标签及状态由[宿主](../../crates/engine-client/scenarios/skirmish-pack/rules/veterancy.ini)公开。 |
| [姿态与协作](04-combat-and-events.md#协作与来源占用) | 可卧倒的单位挂 `@Preset=YRProneInfantry()`。移动单位用 `TurretTracking.*`，固定阵位只需 `FixedTurret.ROT`，协作接收者使用 `WeaponRelay.*`。三者独立选用，参见[实战防御配置](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini)。 |
| [视觉库](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) | 通过视觉入口单独装配，支持步兵、工程师、部署、载具、建筑与战机；水面舰船复用 `YRHullStyle`，默认带每 8 帧的 `WAKE1` 航迹，沉没裁剪由具体 `Visual` 的 `SinkFrames` 开启。见[视觉配置](06-battlefield-visuals.md)。 |
| [移动器](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini) | `YRGroundTravel` 提供紧弯和速度、转向裸键。`YRBallisticShell` 用 `Calc` 将偏移和重力按每格 256 单位换算，仍由原生运动器求解。`BallisticShell.TimeScale`、`BallisticShell.Lead`、`BallisticShell.Pivot` 和 `BallisticShell.TerrainStep` 缺省为 0.70、1、0 和 4。转轴用 lepton，陡坎用地形级。裸键、显式调用和原语的等价示例见[测试原稿](../../crates/engine-client/tests/yr_core_equivalence.rs)。 |

库按需生成节。宿主负责声明引用的外部符号，如资金、电力计数器、建造条件、资源类型、目标过滤器、军衔状态和 UI 绑定。复用单个预设时一并核对它引用的宿主符号。若 `Name` 完全来自一个形参，则在展开时检查实际重名；带私有前后缀的模板仍须在打包前排除潜在碰撞。

> [!NOTE]
> 视觉预设由 `visuals.ini` 单独包含。分发规则包时仍须提供视觉库、宿主美术配置和其他客户端文件。

### 机场与单位价值

[生产库](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/production.ini)的 `YRTrainSupportUnit` 与普通训练共享造价、工时、费用和产物。通过 `TrainSupportUnit.Product`、`TrainSupportUnit.Queue`、`TrainSupportUnit.Cost`、`TrainSupportUnit.Frames` 指定服务产物与队列。生产预设按产物绑定出生计价事件，初始单位和赠送矿车也按标准价格计算。变形映射明确引用原型的计价事件，避免用实付费用作为价值。

[遭遇战预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules.ini)中，三种工程师通过 `YREngineerActions` 共享服务，招募条件独立。发电量由 `PowerGenerator.Supply` 指定，受损时按现有生命比例更新，`YRPowerGenerator` 接受 1–2,000。

### YR-Core 换装、悬浮与发射

`YRGroundTravel` 显式指定 `BrakeFloor=0.3`。修改减速距离与制动下限可以独立调节接近终点的过程，不改变 `GroundTravel.TurnRate` 对应的 `TurnSpeed` 和格内弧半径。`GroundTravel.Speed=6` 得到 15 leptons/帧，即 `SpeedPerTick=0.05859375`，见[移动器刻度](03-movement-and-pathfinding.md#locomotor-scales)。直填 `SpeedPerTick` 的步兵、舰船、悬浮、Jumpjet 与固定翼运动器同样按零售 lepton 值校准。武器直线、追踪、竖直、上升与分段发射预设的 `Speed` 按每帧 1/64 格换算，超过 63.75 时按 63.75 封顶，即写入 255 leptons/帧。

[等价原稿](../../crates/engine-client/tests/yr_core_equivalence/gunners.rs)中的 `compact_motion_and_gunner_fields_match_native_declarations` 直接编译三种写法并比较规则字节。每行两种调用方式选一种，同一宿主不得混用。引用的标签、条件和技能须先在规则库中定义。

|宿主|显式预设|受检裸键与用法|
|---|---|---|
|技能|[YRPassengerWeapon](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini)|`PassengerWeapon.When` 同时约束选敌和启动，`PassengerWeapon.Clock` 指定共用冷却键。具体武器自己声明冷却、伤害和射程|
|地面运动器|[YRHoverTravel](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)|`HoverTravel.Speed`、`HoverTravel.TurnRate`。使用者可另行指定地表速度表，不附带供电业务|
|弹道运动器|[YRRocketLaunch](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)|`RocketLaunch.Forward`、`Height`、`Speed`、`Accel`、`Turn`、`Pitch`、`Slots`、`Rearm` 均须带 Stage 前缀。可选 `RocketLaunch.Left`、`RocketLaunch.Pause`、`RocketLaunch.Tilt`、`RocketLaunch.Link`、`RocketLaunch.Pool`、`RocketLaunch.RaiseRate`、`RocketLaunch.BodyLength`、`RocketLaunch.LazyCurve` 和 `RocketLaunch.ClimbPitch`。第二个非镜像挂点可另用 [YRSecondaryMuzzle](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/missiles.ini)。默认以节名生成队列和关联，依赖 Match_AttachedToSource 标签|

发射偏移按 256 leptons 一格换算，Height 填 ART 高度，预设另加 10 leptons 离架高度。Accel 用 leptons/帧²，Turn 用弧度/帧，Speed 按每帧 1/64 格换算并封顶 63.75（255 leptons/帧），最终写入 `Thrust`、`TurnSpeed` 与 `SpeedPerTick`。见[V3 显式调用](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/missiles.ini)与[双发裸键](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/missiles.ini)。

### 战损后遗留数值场

在实体上组合 `YRTerminalField`。填写 `TerminalField.Field`、`TerminalField.Level`、`TerminalField.Radius` 三个裸键，或给显式预设传 `Field`、`Level`、`Radius`。预设追加 `OnDeath` 订阅，在足迹中心生成[地格场](02-entities-and-world.md#具有连续强度的地格场)。变形、直接移除和变卖不触发。独立的即时爆炸仍用 `SearchArea` 和伤害效果定义。对照[自毁单位](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/demolition.ini)与[建筑](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini)。

### 出厂派生、设施交互与挂接

以下组合均由遭遇战包原稿编译，运行范围见[分项记录](../milestones/m10-04-11-combat-and-production-audit.md#evidence)。

- [YRCloneOnRelease](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/production.ini) 挂在允许复制的产物上。成功出厂后依次访问所属方的 `Provider`，每处最多尝试 24 个候选格。副本走落位效果，不触发新的出厂事件。
- [YRInfiltrationResponse](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/infiltration.ini) 将接收渗透的设施绑定至 `Reaction` 事件。通用趋近技能负责投递，具体设施决定扣款、停电、授予科技或中断自己的充能。
- [YRLoadPassengers](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini) 在可挂接宿主上集中声明资格、排他与死亡清理。攻击者的动作和周期伤害由状态另行组合。

<a id="lab-grant"></a>

### 按设施实例授予生产资格

[秘密科技实验室](../../crates/engine-client/scenarios/skirmish-pack/rules/support.ini)在 `CASLAB` 上调用[预设库](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/support.ini)的 `YRRandomLabGrant`。每座设施出生时独立抽取一次，允许重复。默认八个等权结果为 SNIPE、TERROR、DESO、YURI、TNKD、TTNK、DTRUCK 和 GTGCAN。夺回同一实例不重抽。奖励效果给设施挂实体标签，`Cond_OwnerHasEntityWithTag` 查询当前持有者是否仍有任一来源。常规资格与设施资格取并集。实验室可绕过常规分支的国家、雷达等门槛，仍需实际工厂。最后来源失效时，依赖授权的未放行订单按 [撤单规则](05-abilities-production-and-economy.md#order-revoke) 处理。

**地标授权也是同一条生产路径。** [地标条件](../../crates/engine-client/scenarios/skirmish-pack/rules/requirements.ini)把可替代的持有来源组合为一个条件，交给 [YRTechnologyGate](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/production.ini) 的 `TechnologyGate.Grant`。普通国家与科技要求放在 `TechnologyGate.Requires`。要在撤权时退单，把 `AbandonWhen` 绑定到最终许可条件的否定。不要仅检查其中一处地标。`YRUrbanGarrison` 给宿主追加驻军事件，与 `TerminalFragments` 等其他预设并用时保留双方监听。[纯 INI 实测](../../crates/engine-client/tests/yr_core_equivalence/econ_entry/landmarks.rs)覆盖两处授权重叠、最后一处撤离与已付退款。

下面两份覆盖层来自[实验室运行回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/secret_lab.rs)。二选一替换同一宿主的整个预设调用，保留被引用的奖励效果。`Grant` 是生成的事件名，在库内使用唯一名称。`Choice` 的首项为相对权重。

[固定奖励运行回归原稿](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/secret_lab/grant-fixed.ini)
<!-- ini:source ../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/secret_lab/grant-fixed.ini -->
```ini
[Entity:CASLAB]
@Preset=YRFixedLabGrant(Fixed=YURI_LabReward,Grant=FixedLabGrant)
```

[加权奖励运行回归原稿](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/secret_lab/grant-pool.ini)
<!-- ini:source ../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/secret_lab/grant-pool.ini -->
```ini
[Entity:CASLAB]
@Preset=YRRandomLabGrant(Grant=WeightedGrant,Choices=(Choice(5,SNIPE_LabReward),Choice(1,TNKD_LabReward)))
```

固定项的 `Fixed` 和加权项引用已有效果。未知引用、漏填必要参数均应编译失败。永久取得的渗透科技使用独立来源，不能随着实验室易主一起清除。

### 导出遭遇战预设库

**从仓库根目录构建和验证**。下例用 PowerShell，输出目录与明文包分离。

```powershell
cargo build --locked --release -p engine-client --no-default-features --features app --bin vera-headless
$exe = './target/release/vera-headless'
$pack = './crates/engine-client/scenarios/skirmish-pack'
$out = './target/yr-core'
New-Item -ItemType Directory -Force -Path $out | Out-Null
& $exe export preset "$pack/yr-core/rules.ini" "$out/yr-core.vrules"
& $exe export skirmish $pack "$out/skirmish.vrules"
& $exe export skirmish "$pack/rules" "$out/mounted.vrules" --presets "$out/yr-core.vrules"
pwsh -File ./.github/scripts/test.ps1 -Tier ci
```

挂载时只传宿主目录，避免重复引入库。`yr-core.vrules` 是编译输入，`skirmish.vrules` 和 `mounted.vrules` 都是带公开绑定的运行包。CnCNet 的分发文件名见[规则包说明](../reference/testing-and-replays.md)。门禁用独立进程导出，再对比三条输入路径的规则字节、公开绑定和逐帧状态。

## 自定义预设

### 声明参数和简写

- 下例定义了一个地面移动预设。`Drive(0.5)` 将 `Mode` 设为 `Ground`，将原生 `SpeedPerTick` 设为 `0.5` 格/帧。
- `PresetCompat` 允许作者为参数指定简写。这里也可以把最后一行换成 `Drive.SpeedPerTick=0.5`。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Preset:Drive]
HostKinds=Locomotor            ; 可使用此预设的节类型
Arguments=SpeedPerTick         ; 参数列表
Required=SpeedPerTick          ; 必填参数
Positional=SpeedPerTick        ; 位置参数，按顺序填写
Type.SpeedPerTick=Fixed        ; 定点数
Bindings=DriveMode,DriveSpeed  ; 绑定列表

[PresetBinding:DriveMode]
Select=Self
Field=Mode
Value=Ground

[PresetBinding:DriveSpeed]
Select=Self
Field=SpeedPerTick
Value=${SpeedPerTick}

[PresetCompat:DriveSpeedKey]
HostKinds=Locomotor            ; 可使用此预设的节类型
Preset=Drive
Map.SpeedPerTick=Drive.SpeedPerTick  ; 参数的简写键

[Locomotor:Walk]
@Preset=Drive(0.5)
```

### 参数和宿主

- `@Preset` 可挂在 `[Entity:*]`、`[Ability:*]`、`[Effect:*]` 和 `[Locomotor:*]`。`HostKinds` 指定允许的宿主类型列表；省略时仅允许实体。`PresetCompat` 的 `HostKinds` 独立指定，省略同样仅匹配实体。
- `${Section}` 是宿主名，`${SectionKind}` 是宿主节类型；例如 `Ability:Gun` 与 `Effect:Gun` 分别得到 `Ability_Gun` 和 `Effect_Gun` 前缀。实体中 `${Entity}` 继续指实体名，其他宿主使用它会报错。这三个名字不能声明为普通参数。
- `Arguments`、`Required`、`Positional` 定义参数；`Type.<参数>` 支持 `Name`、`Int`、`Fixed`、`Bool`、`List`。数值可设 `Min.`/`Max.`，默认值可引用已绑定变量和此前声明的参数。位置参数必须位于具名参数之前。

### 生成新节和绑定字段

- `PresetSection` 用 `Kind` 和 `Name` 创建具名节。相同类型和名称的生成节发生冲突时报错；`Ensure=yes` 仅允许与已有节对应字段一致的共享定义。不同宿主类型同名时，建议在生成名称包含 `${SectionKind}`。
- 向 `PresetPack` 使用者公开共享名称时，必须同时设置 `PublicName=yes`、`Ensure=yes`，且 `Kind` 为 `Tag` 或 `UiSlot`；其余模板与内部节名默认匿名。库中默认参数引用的私有节仍按匿名引用保留语义。
- 预设库作者可用 `@Private(...)` 显式标注私有引用，例如 `Event=OnCustomSignal(@Private(${Entity}_HiddenSignal))`。该标记用于离线预设库输入，展开后的普通 Mod INI 不使用它；编译器会对无法安全判断的裸名称报告歧义。[测试原稿与匿名化回归](../../crates/engine-schema/tests/compilation/preset_pack.rs)覆盖这一信号及默认参数私有引用。
- `PresetBinding.Select=Self` 指向宿主，`Tag:<标签>` 选择实体。缺省 `Mode=Default` 仅补缺。宿主显式原生字段优先，多个预设对缺省字段给出冲突值会报告来源。列表拼接须显式指定 `Append` 或 `Prepend`，按元素稳定合并。
- 每种宿主上一个预设只允许一组裸键映射。不同映射不得抢占同一键、原生字段或组件前缀、保留指令。跨层裸键仅覆盖同名键。同节同预设混用裸键与 `@Preset` 即使跨层也会失败。

同一字段的多个默认值按目标类型比较。例如整数时长 `Calc(Add(1,1))` 与 `2` 相等，负数时长在编译时拒绝。原生显式字段优先。参见[默认值与规则包回归](../../crates/engine-schema/tests/compilation/calculation.rs)。

### 编译期定点运算

`PresetBinding.Value` 可对数值字段或 `Vector3` 分量写 `Calc(...)`。形参须声明为 `Int` 或 `Fixed`。表达式支持二元 `Add/Sub/Mul/Div/Min/Max`、三元 `Clamp`、一元 `Neg` 与 `Trunc`（向零截断到整数）。使用 Q32.32 和受检查的 i128 中间值，除法向零截断，最终写入时检查字段范围。深度最多 16 层，每式最多 128 个节点，拒绝除零、溢出及参数注入。见[静态编译测试](../../crates/engine-schema/tests/compilation/calculation.rs)和[内置定义](../../crates/engine-schema/src/rule_compiler/presets.ini)。

## 应用实例

### 生产奖励

- 玩家拥有雷达时，每训练一名动员兵就给该玩家累计一次生产次数。累计到 10 次后，工厂自动消耗 10 次计数生产一辆犀牛。
- `CostMode=Prepay` 在开始生产时扣除次数。超过门槛的余量保留给下一次奖励。
- 下例来自[生产奖励规则](../../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini)。工时为 2 帧，便于观察队列行为。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Tag:Tech_Radar]

[Tag:BuildingTypes]

[Tag:Factory_War]

[Entity:E2]
Events=NARADR_ProducedNotify

[Entity:NARADR]
Tags=BuildingTypes,Tech_Radar

[Entity:NAWEAP]
Tags=BuildingTypes,Factory_War
Abilities=NARADR_ProduceE2,NARADR_RewardAbility

[Entity:HTNK]

[Counter:NARADR_ProducedCount]
Scope=House                    ; 按玩家分别计数
Min=0
Max=2147483647
Initial=0

[Event:NARADR_ProducedNotify]
Event=OnProducedFromFactory
Condition=Cond_OwnerHasEntityWithTag(Tech_Radar)
Effect=Eff_AddCounter(OwnerHouse,NARADR_ProducedCount,1)

[Condition:NARADR_Threshold]
Op=Cond_ValueGTE(Counter(OwnerHouse,NARADR_ProducedCount),10)

[Condition:NARADR_FactoryPresent]
Op=Cond_OwnerHasEntityWithTag(Factory_War)

[Ability:NARADR_RewardAbility]
TriggerMode=Auto
StartCondition=Cond_OwnerHasEntityWithTag(Tech_Radar),Cond_OwnerHasEntityWithTag(Factory_War)
QueueManager=NARADR_ProductionQueue
ChargeTime=2                   ; 奖励订单耗时，逻辑帧
CostMode=Prepay
Cost=NARADR_ProducedCount(10)  ; 每次消耗的计数
ProduceEntity=HTNK             ; 奖励单位

[Ability:NARADR_ProduceE2]
TriggerMode=Active
QueueManager=NARADR_ProductionQueue
ChargeTime=1
ProduceEntity=E2

[QueueManager:NARADR_ProductionQueue]
Capacity=1                     ; 订单容量
ExitOffsets=Offset(1,0),Offset(0,1)
```

### 占领油井

[油井场景](../../crates/engine-client/scenarios/skirmish-pack/testing/oil.scene.ini)直接使用遭遇战包的工程师、油井、侧栏和视觉定义。请在仓库根目录运行。

```powershell
./scripts/play.ps1 -Scene crates/engine-client/scenarios/skirmish-pack/testing/oil.scene.ini
```

选择工程师，点击相邻的中立油井。首次占领奖励 1,000，随后每 100 个逻辑帧增加 20。[自动回归](../../crates/engine-client/tests/pack_rules/skirmish_oil.rs)同时检查 2×2 占地、侧栏资格、无效目标不消耗工程师、所有权、阵营资金隔离及录像逐帧复验。

[经典油井配置](../../crates/engine-client/tests/fixtures/classic-rules/retail-oil.ini) 使用同一类占领和周期状态原语，并以 `PresetCompat` 参数配置 2×2 占地和收入；[对应回归](../../crates/engine-client/src/app/session/retail_scene/oil_tests.rs)检查原地图建筑位置映射、旧地图与规则字段不覆盖 Atomic 配置、占地、阵营收入和回放。该用例独立验证零售地图导入。

### 随机工具箱

- `OccupiesCell=no` 允许其他单位进入工具箱所在的地格。发生接触时，`Eff_ChooseWeighted` 按权重选择一个效果，然后移除工具箱。可列出最多 256 项 `Choice`，权重总和须为正且不超过 `u64` 上限。
- 下例中奖金和治疗的权重相同。要修改出现位置，请参阅[地格放置](02-entities-and-world.md#搜索地格和放置对象)。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Counter:Money]
Scope=House
Min=0
Max=1000000
Initial=0

[Entity:Crate]
OccupiesCell=no      ; 布尔值，默认 yes
Events=CratePickup

[Event:CratePickup]
Event=OnCellContact  ; 同格接触时触发
Effect=Eff_ChooseWeighted(77,Choice(50,GiveCash),Choice(50,HealUnit)),Eff_DestroyEntity(Self)

[Effect:GiveCash]
Op=Eff_AddCounter(CasterHouse,Money,500)

[Effect:HealUnit]
Op=Eff_Heal(Target,200)
```

### 只允许研发一次的科技

- 使用 `Effects` 而省略 `ProduceEntity`，就可以让队列完成研发而不生成单位。
- 下例中 `TechUnlocked` 初始为 0。研发完成后它变为 1，同一玩家将不能再次启动这项研发。每项研发耗资 1,000，分 180 帧支付。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Counter:Money]
Scope=House
Min=0
Max=50000
Initial=5000

[Entity:Lab]
Abilities=ResearchAdvancedArmor

[QueueManager:LabQueue]
Scope=House
Capacity=1

[Counter:TechUnlocked]
Scope=House
Min=0
Max=1
Initial=0

[Ability:ResearchAdvancedArmor]
TriggerMode=Active
StartCondition=Cond_ValueLT(Counter(OwnerHouse,TechUnlocked),1)  ; 只在尚未解锁时允许启动
QueueManager=LabQueue
ChargeTime=180
Cost=Money(1000)
CostMode=DuringCharge                              ; 随研发进度扣款
Effects=Eff_AddCounter(OwnerHouse,TechUnlocked,1)  ; 完成时解锁
```

对照[可重复研发的运行示例](../../crates/engine-sim/tests/fixtures/unified_research.ini)。该示例使用预付费用，每次完成都会增加研究次数。

### 碾压和范围效果

下例摘自 [基础预设回归原稿](../../crates/engine-sim/tests/fixtures/basic-presets.ini)；[对应运行时测试](../../crates/engine-sim/tests/skirmish_runtime/preset_examples.rs)验收敌方接触、友方保留、空地范围及距离衰减。

**在 [basic-presets.ini](../../crates/engine-sim/tests/fixtures/basic-presets.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-sim/tests/fixtures/basic-presets.ini -->
```ini
[Pathfinding]
PassageRules=Rule(AtomicCrusher,AtomicCrushable,Enemy,Any,Prospective(1))

[Preset:GroundMove]
HostKinds=Locomotor
Bindings=GroundMode,GroundSpeed

[PresetBinding:GroundMode]
Select=Self
Field=Mode
Value=Ground

[PresetBinding:GroundSpeed]
Select=Self
Field=SpeedPerTick
Value=1

[Locomotor:TankMove]
@Preset=GroundMove()

[Entity:Tank]
Locomotor=TankMove
@Preset=Crush()       ; 允许触发碾压事件
Events=CountCrush

[Counter:CrushContacts]
Scope=House
Min=0
Max=10
Initial=0

[Event:CountCrush]
Event=OnContact
Effect=Eff_AddCounter(OwnerHouse,CrushContacts,1)

[Entity:Infantry]
Tags=AtomicCrushable
Vitality.MaxHP=100

[Entity:Emitter]
Abilities=Pulse

[Counter:PulseCount]
Scope=House
Min=0
Max=10
Initial=0

[Preset:CountPulse]
HostKinds=Ability
Bindings=CountPulseEffect

[PresetBinding:CountPulseEffect]
Select=Self
Field=Effects
Mode=Append           ; 绑定方式或移动模式
Value=Eff_AddCounter(OwnerHouse,PulseCount,1)

[Ability:Pulse]
TriggerMode=Active
CastSteps=Choose
@Preset=CountPulse()  ; 记录技能使用次数

[CastStep:Choose]
Input=Cell
Effects=Blast

[Effect:Blast]
@Preset=Splash(Radius=2,Damage=40,PercentAtMax=0.5)
```

[接触场景](../../crates/engine-client/scenarios/skirmish-pack/testing/contact.scene.ini)在实战规则上显式添加[预设覆盖](../../crates/engine-client/scenarios/skirmish-pack/testing/contact.ini)。运行[接触与衰减测试](../../crates/engine-client/tests/pack_rules/skirmish_presets.rs)可同时检查接触阵营和伤害计算。

```powershell
cargo test --locked -p engine-client --test pack_rules skirmish_presets::
```

距中心一格和两格的敌方步兵生命分别由 60 降至 30 和 40。基地车撞向敌方步兵时击毁目标，驶向友军步兵时后者仍存活并保有占格。

> 更多纯 INI 用例见[编译器夹具](../../crates/engine-schema/tests/fixtures/rule_compiler/)与[遭遇战包测试配置](../../crates/engine-client/scenarios/skirmish-pack/testing/)。

### 分发自己的预设库

示例的完整原稿为 [预设库 library.ini](../../crates/engine-client/tests/fixtures/vrules-equivalence/library.ini) 和 [Mod 规则 rules.ini](../../crates/engine-client/tests/fixtures/vrules-equivalence/rules.ini)，均为仓库原创示例。库公开 `PulseShot`、`SteadyDrive`、`SpawnMeter` 及其参数签名，以及 `Drive.SpeedPerTick`、`Meter.Limit` 两个简写键；Mod 在技能、运动器和实体节使用它们。库内模板、绑定及生成的内部逻辑名称不属于公开签名。

使用 `@PublicBinding=yes` 公开其他文件需要的名称。规则包的导出、验证和名称保留策略见[入门](01-getting-started.md#导出规则包)和[规则包测试](../reference/testing-and-replays.md#rule-pack-tests)。

[← 界面与操控](08-interface-and-controls.md) · [说明书目录](README.md) · [YR 风格 INI 编译器 →](10-yr-compiler.md)
