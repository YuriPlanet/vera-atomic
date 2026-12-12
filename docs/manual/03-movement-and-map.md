# 03 · 移动器、寻路参数、子格、桥梁与向量飞行

> 适用于 Rules V45 / State Hash V58 / Replay V58 / `.vrules` V2。具体示例的静态编译与运行范围以仓库测试为准。

VERA Atomic 将地面格网 A* 与三维自由空间运动统一归属 `[Locomotor:*]` 家族，底层使用确定性 Q32.32 定点数与 8 邻域格网/向量质点核心，**禁止引入连续物理软碰撞推挤或浮点积分**。

---

## 1. `[Locomotor:名称]` 地面与瞬移模式

<a id="locomotor-scales"></a>

各模式 `Speed` 每点对应每逻辑帧 1/64 格，飞行与弹道的 `MinSpeed` 使用相同刻度。因此 `Speed=6` 为 0.09375 格/帧，`Speed=64` 为 1 格/帧。地面实际单帧推进上限仍为 1 格。非向量模式的 `TurnRate` 使用 `ROT` 刻度，`1` 对应每帧 1/256 圈。各字段均支持小数。

从 Rules V41 迁移时，地面 `Speed` 数值保持不变；瞬移、飞行与弹道的显式 `Speed` 和 `MinSpeed` 乘以 0.64 可保留基准速度。从采用每 100 点对应 1 格/帧的 Rules V40 迁移时，地面速度也乘以 0.64。若旧 `PresetPack` 含这些数值，修改预设 INI 后重新导出。飞行和弹道转向、减速距离与弧线半径的单位保持原样。

编译后的 `Speed` 至少为一个 Q32.32 最小单位，低于该精度时会报错。地面和瞬移的 `TurnRate` 乘以 256 后向下取整。

### 最小可运行示例

```ini
[Locomotor:Loco_Tank]
Mode=Ground
Speed=6
TurnRate=5
MoveWhileTurningAngle=60
CornerSpeedFactor=0.75
CarryOverResidual=true
SubCellSlots=1
NavClearance=1
Surfaces=Ground
SpeedByLand=Road(1.5),Rough(0.75)
UphillSpeedFactor=1
DownhillSpeedFactor=1.2
```

### 地面 / 瞬移字段速查

| 字段 | 类型 / 范围 | 缺省值 | 说明 |
| :--- | :--- | :--- | :--- |
| `Mode` | `Ground` / `Teleport` | 必填 | `Ground` 使用格网寻路；`Teleport` 支持受 `MoveSpeed=0` 暂停、正倍率后整跳瞬移 |
| `Speed` | `(0, 100]` | 运行时缺省 1 格/帧 | 编译为数值除以 64。地面实际单帧推进上限为 1 格 |
| `Surfaces` | `Ground \| Water \| Air` 组合 | 地面 `Ground`；飞行/弹道 `Air` | 允许通行的地面/水体表面掩码 |
| `SpeedByLand` | `地材(0..16)` 列表 | 全部 `1` | 地材名为 `Clear`、`Road`、`Rough`、`Water`、`Beach`、`Rock`、`Cliff`、`Ice`、`Paving`。`0` 表示禁入，地材倍率下的速度最多为 1 格/帧 |
| `UphillSpeedFactor` / `DownhillSpeedFactor` | 正 Q32.32 | `1` / `1` | 相邻格高度不同时生效的上下坡倍率（均须使合法地材实际速度 > 0） |
| `TurnRate` | `[0, 128]` | `128` | 每帧最大转角，`1` 对应 1/256 圈，`128` 可瞬转 |
| `MoveWhileTurningAngle` | `0..180`（度） | `0` | 偏角不超过该值时允许边转向边推进 |
| `CornerSpeedFactor` | `(0, 1]` | `1` | 偏角内边转边走时的速度倍率 |
| `CornerArc` | `None` / `CellArc` / `TwoCellArc` | `None` | 地面独占格的过弯策略。`CellArc` 在转折格内接入两侧直线，`TwoCellArc` 前瞻下一格并在空间受限时回退到格内曲线 |
| `CornerArcRadius` | `(0, 0.5]` Q32.32 格 | `0.5` | 仅 `Mode=Ground` 可显式配置。控制格内弧线的入点和出点到转折格中心的世界距离。斜向按 `1/√2` 换算轴向偏移，保证入出点留在转折格内。`TwoCellArc` 回退到格内曲线时使用此值 |
| `Acceleration` / `Deceleration` | 非负 Q32.32 | `0` / `0` | 地面移动在减速区外逐帧以 `Acceleration` 提升速度比例。区内有正 `Deceleration` 时逐帧制动，低于制动下限的起步则按 `Acceleration` 加速至下限。`Acceleration=0` 表示加速立即到位，`Deceleration=0` 表示进入区内立即取制动下限 |
| `SlowdownDistance` | 非负 Q32.32 格 | `0` | 与终点的直线距离严格小于此值时开始减速。`0` 关闭距离减速。制动下限为 30%，最后一步夹紧到终点 |
| `CarryOverResidual` | `yes \| no` | `true` | 是否结转跨格剩余步长到下一格 |
| `SubCellSlots` | `1 \| 3 \| 5` | `1` | 地面共享子槽位数量（`3` 对齐原版步兵 3 个功能子格；仅同 House 同布局且无多格/蓝图占据时共享；实体显式配置优先） |
| `NavClearance` | `1..255` | `1` | 最小通行净空边长（例如宽体船只设 `2` 或 `3` 只走宽航道） |

---

## 2. 全局寻路配置 `[Pathfinding]`

单例节 `[Pathfinding]` 支持按 INI 层逐键覆盖。拥堵权重以 `OrthogonalStepCost` 为单位加在原步价上。默认正交一步穿过正常移动、堵住或静止的友军时，总代价分别是普通正交步的 1、4、8 倍。

| 键 | 缺省值 | 范围与语义 |
| :--- | :--- | :--- |
| `OrthogonalStepCost` | `1000` | 正整数，正交移动一步的基准权重 |
| `DiagonalStepCost` | `1004` | `[Orthogonal, 2×Orthogonal]`。默认 `1004` 保持低对角惩罚（贴原版斜切）；填 `1414` 按真实几何距离选路 |
| `Heuristic` | `Euclidean` | `Euclidean` 用整数欧氏距离偏向目标，低对角步价下偏重路径几何。`Octile` 按配置的正交与斜向步价估计 |
| `SearchClosure` | `WriteOnce` | 初次发现时锁定步价和来路。`ExpandOnce` 在首次展开前接受更低步价，展开后不再重开；`Exact` 允许展开后以更低步价重开，需要按步价寻找最短路时可与 `Heuristic=Octile` 搭配 |
| `DirectionTiebreak` | `yes` | 以固定的八方向次序解决同分展开 |
| `TurnCost` | `0` | `u32`。从上一步改变格网方向时加价，`0` 关闭 |
| `PathSmoothing` | `Octile` | `Octile` 在工作预算内折叠直向和斜向直角，再尝试直连可缩短的非单调绕弯。`DirectRay` 可用通过地形和占位验证的任意角度直线 |
| `GroupFormation` | `Gather` | `Gather` 向点击位置聚拢，`PreserveOffset` 保留原始编队偏移优先级 |
| `GatherRaySteps` | `6` | `u16`。沿成员相对方位从目标探测格数，之后在目标周边尝试紧凑候选 |
| `CloseEnoughRadius` | `3` | `u16`。普通 Move 近目标时，若反复被静止友军挡住，可在后排停稳。`0` 使用一格范围 |
| `TargetCellCost` | `true` | 目标格是否计入占用与硬阻邻格附加费用 |
| `BlockedGoal` | `Adjacent` | `Adjacent`（目标格不可进入时自动落到最近可达邻格） \| `Fail`（直接失败） |
| `UnreachableGoal` | `Stop` | `Stop`（目标不可达时清空目的地） \| `Project`（在工作预算内投影到最近可达格） |
| `CornerMode` | `Loose` | 对角穿缝检查：`Loose`（不查侧格，贴原版） \| `TerrainOnly`（查两侧地形） \| `Strict`（查两侧地形与动态占位） |
| `PathDelay` | `8` | `u16` 逻辑帧数，受阻后自动重寻路冷却（`0` 允许下一次调度即重算） |
| `MovingAllyCost` | `0` | 非负附加权重，前瞻未堵的移动友军 |
| `JammedAllyCost` | `3` | 正附加权重，前瞻发现堵链或中度重规划等级下的移动友军 |
| `RouteAroundAllyCost` | `999` | 正附加权重，最高重规划等级或无法让开的友军 |
| `RouteAroundSearchBudget` | `25` | `0..=100`。普通排他式地面 `WriteOnce` 和 `ExpandOnce` 搜索遇到最高档友军加价时，优先绕行可使用的请求预算百分比。耗尽后用余量按普通拥堵代价重试。`0` 或 `100` 使用一次完整预算的优先绕行 |
| `IdleAllyCost` | `7` | 正附加权重，可让格的静止友军 |
| `EnemyOccupiedCost` | `20` | 正整数倍数，可作为绕路代价的非友军占格 |
| `BlockedNeighborPenalty` | `0` | 非负附加权重，邻居存在硬阻地面单位时的追加惩罚 |
| `JamLookaheadHops` | `10` | `u16`，友军拥堵链前瞻跳数（`0` 保守按拥堵处理） |
| `ReplanUrgencySteps` | `0,1,2` | 3 个严格递增阈值（首项须为 `0`），把重规划次数映射为 urgency `0 / 1 / 2` |
| `ScatterChainDepth` | `2` | `u8`，闲置友军连锁让格的最大深度。`0` 关闭连锁 |
| `ScatterAllSubCells` | `true` | 整格移动者可请求同格所有符合条件的共享子格友军让道 |
| `PreScatterOnContact` | `true` | 启用基于通行规则和可预判接触效果的接触前躲避 |
| `PassageRules` | 规则列表 | 见第 4 节通用动态通行规则表 |
| `OutsidePlayableTag` | `Tag` 名 | 持有该标签的实体可进入地图可玩边界外的已著地形 |
| `FollowingTrailMultiplier` | `0` | `u32`；`>1` 时在 worker 私有表中放大前方同层友军已规划步边代价 |
| `CorridorRetry` | `no` | 走廊搜索失败后是否在本次请求内排除受阻边重试 |

`CornerMode=Loose` 下，地面共享子格移动按实际斜线检查经过的侧格。单位在一帧结束时停在空侧格，就占用该格的一个有效子槽并保留目标子槽。侧格被占或不可通行时沿公共角点前进。

连锁让格先派遣有出口的单位，再在相邻格实际腾空后派遣下一层。同格需要多个占用者让开时，无法整组派遣会撤销本轮试派的租约。接近终点时，以阻挡者为单位记录已经尝试的让格，避免重复推动同一单位。

<a id="s3-0-sandbox"></a>

### `yr-sandbox` 驾驶手测

1. 用默认参数启动 `yr-sandbox`，在寻路区分别测试 `HTNK` 的 `CellArc`（半径 0.38 格）和 `HeavyTank` 的 `TwoCellArc`。先沿较长空地给出直行命令，再点 L 形障碍另一侧。按 `F4` 看入出弧与格内占位，也可在离目标一格处下达移动命令，观察区内起步和精确停车。
2. 框选数辆地面载具，依次移动到同一个空地点、障碍格和狭窄通道另一侧。观察成员是否各自取得有效落点，以及通道内等待时原命令是否继续执行。
3. 在弯中停止，再点一侧相邻格。用 `F4` 对照车辆当前位置与目标，观察离开格心的车是否先对准实际行驶方向。再让第二辆车通过刚刚腾出的格。对照场景可使用 `pathfinding-low-strict.ini` 在 `Strict` 下检查侧格限制。默认窗口按每个仿真帧显示车身 `facing`，另开 `-SubframeInterpolation` 可观察渲染侧插值。

### 场景坡面

Atomic `scene.ini` 可用 `[TerrainCell:名称]` 为底图中的现有格指定 `Ramp` 和可选基准 `Height`。坡码 0 表示平地，1 至 20 表示坡面或半层平台。坡边连续性取决于相邻格的边高匹配，覆写逻辑坡码时请选用对应几何的地图素材。下列片段由连续爬坡及回放测试直接加载。 [完整场景原稿](../../crates/engine-client/tests/fixtures/terrain-ramp/scene.ini)

```ini
[TerrainCell:Slope]
Cell=1,0
Ramp=1
Height=0

[TerrainCell:Top]
Cell=2,0
Height=1
```

---

## 3. 桥梁、隧道与表面事务（`SurfaceSpan` / `SurfaceLink`）

在基础地形（`SurfaceId=0`）上方用纯 INI 定义单层桥面与单/双向隧道：

```ini
[SurfaceSpan:NorthBridge]
SurfaceId=7
From=84,54
To=90,54
Height=2
LandType=Road

[SurfaceLink:WestEntrance]
From=83,54,0
To=84,54,7
EntryDirections=E,NE,SE

[SurfaceLink:WestExit]
From=84,54,7
To=83,54,0
```

- **`[SurfaceSpan:名称]`**：`SurfaceId` 取 `1..65535`（`0` 保留给基础地形），每轴跨度 `1..512`。同格不同表面独立维护占用、租赁与接触。
- **`[SurfaceLink:名称]`**：声明有向连接 `X,Y,SurfaceId`。双向桥端写两条反向 `SurfaceLink`；`EntryDirections` 默认 `Any`，可限定 `E,S,W,N,SE,SW,NW,NE`（`E`=+X，`S`=+Y）——用于限制隧道入向或特定斜坡接入。
- **断桥与修桥**：在事件内调用 `Eff_SetSurfaceSpan(NorthBridge, false, Destroy|Reject)` 或 `true`：
  - `Reject`：桥面上仍有占用实体时拒绝整桶写入；
  - `Destroy`：按统一销毁事务清理桥面残留单位与租赁；
  - 修改后只增量重算受影响的 **8×8 局部连通块**，不重建全图。

向量冲量与 `Flight` 覆写从实体当前表面的实际高度离地，并释放该表面的占位。受控飞行的目标高度相对于当前位置下方启用的支撑面计算；在桥面上起飞和移动不会以底层地面作为桥面高度。下降时按高度穿过表面，选择可用且能取得租约的落点；上层关闭或被占时可继续落到底层。实体位于桥面下方时不会被向上拉到桥面。桥面与底层均被占用时，实体停在接触高度并保留空中状态；惯性运动或返回地面的运动器会继续尝试落地。 [运行时纯 INI 原稿](../../crates/engine-sim/tests/fixtures/vector-surface-bridge.ini)

---

## 4. 威胁规避与泛对象通行规则 `PassageRules`

### 威胁规避（默认零开销）
- 产生威胁：实体模板配 `Threat.Strength` 与 `Threat.Range`。引擎按 4×4 格划分 House 粗粒度威胁图（全员系数为 0 时完全不构建，零额外开销）。
- 消费威胁：实体设 `ThreatAvoidanceCoefficient=<整数>`，或在 AI `[Order]` 中配 `AvoidThreats=yes` 与 `ThreatAvoidanceCoefficient=<整数>`（覆盖队员设置）。

### 通用动态通行规则 `PassageRules`

按顺序匹配首条命中的规则，格式为 `Rule(移动者标签, 占用者标签, 关系, 可见性, 决定)`，用通用原语替代硬编码“闸门/围墙/隐形”分支：

```ini
[Pathfinding]
PassageRules=Rule(Any,AlliedGate,Ally,Any,Prospective(1)),Rule(Any,WallTag,Any,Any,Cost(60)),Rule(Any,Any,Enemy,Hidden,Cost(1000))
```

| 参数 | 可选值 |
| :--- | :--- |
| `移动者标签` / `占用者标签` | `Any` 或任意 `[Tag:名称]` |
| `关系` | `Any` \| `Self` \| `Ally` \| `Enemy` |
| `可见性` | `Any` \| `Visible` \| `Hidden`（按移动者所属 House 观测） |
| `决定` | `Block`（禁止通过） \| `Cost(n)`（加 `n` 倍正交代价，原有准入不变） \| `Prospective(n)`（搜索期预判可通过，常配合 `OnContact` 开门移除门体后再实际进格） |

碾压可以用同一机制组合：给移动者和目标配置标签，用 `Enemy` 限制阵营；接触事件负责销毁目标。以下原稿由仓库测试直接进行静态编译；对应运行行为由接触回归和 `yr-sandbox` 验证：

```ini
[Tag:Crusher]
[Tag:Crushable]
[Pathfinding]
PassageRules=Rule(Crusher,Crushable,Enemy,Any,Prospective(1))
[Locomotor:TankMove]
Mode=Ground
Speed=100
[Entity:Tank]
Tags=Crusher
Locomotor=TankMove
Events=CrushContact
[Entity:Infantry]
Tags=Crushable
[Event:CrushContact]
Event=OnContact
Condition=Cond_HasTag(Target,Crushable)
Effect=Eff_DestroyEntity(Target)
```

`Prospective` 只允许搜索预判，实际进入仍须在接触事件处理后取得空闲占格；同一移动命令对同一目标只触发一次接触，目标存活时不会反复触发。新移动命令可重试，标签变化影响之后的匹配。可在现有 `yr-sandbox` 中将坦克驶向敌方步兵手测，友方和无 `Crushable` 标签目标不会被此规则碾压。

---

## 5. `[Locomotor]` 自由空间飞行、弹道与三维冲量

`Mode=Flight`（受控飞行器）与 `Mode=Ballistic`（抛射体）共用三维向量运动核与共享碰撞预算：

以下片段摘自运行时回归的纯 INI 原稿：`Flight` 缺省 `Lifetime` 表示不超时，`TimedFlight` 显式配置 15 帧，`Fall` 缺省 3600 帧。 [完整原稿](../../crates/engine-sim/tests/fixtures/vector-override.ini) · [静态编译与默认值用例](../../crates/engine-schema/tests/vector_contact_lifetime.rs)

```ini
[Locomotor:Flight]
Mode=Flight
Speed=32
PreferredHeight=3
LiftRate=0.5
GroundContact=HoverClamp

[Locomotor:Fall]
Mode=Ballistic
Speed=32
Gravity=0.25
MaxFallSpeed=0.5
GroundContact=LandToGrid

[Locomotor:TimedFlight]
Mode=Flight
Speed=32
PreferredHeight=3
LiftRate=0.5
GroundContact=HoverClamp
Lifetime=15
```

### 完整向量运动字段表

| 字段 | 类型 / 范围 | 缺省值 | 说明 |
| :--- | :--- | :--- | :--- |
| `Speed` / `MinSpeed` | `(0, 100]` / `[0, 100]`（且 `<= Speed`） | 运行时 1 格/帧 / `0` | 推进速度和下限，`64` 对应 1 格/帧 |
| `TurnRate` | `[0, 1]` | `0` | 归一化切向步长，`0` 表示立即转向 |
| `Acceleration` / `Drag` / `Gravity` | `>=0` / `0..1` / `>=0` | `0` / `0` / `0` | 加速、阻尼比例、向下重力（格/帧²） |
| `MaxFallSpeed` | `>=0` | 最大定点 | 垂直下落上限 |
| `PreferredHeight` / `LiftRate` | `>=0` / `>=0` | `0` / `0` | 相对脚下地形目标高度（格）及垂直调整速度 |
| `GroundContact` | `LandToGrid` / `HoverClamp` | 编译期推导，见下文 | 受控飞行或冲量实体触地时落入格网或夹在接触高度；仅 `Flight` / `Ballistic` 可声明。武器抛射体沿用撞击行为 |
| `CirclingRadius` | `0..64`（仅 `Flight`） | `0` | 无航点目标时的盘旋半径 |
| `Homing` / `HomingDelay` / `HomingAltitude` | `yes\|no` / 帧 / `>=0` | `no` / `0` / `0` | 追踪开关、延迟激活帧、高度门槛 |
| `BallisticAim` / `FlightTime` | `yes\|no` / `0..65535` | `no` / `0` | 反解到达目标的初速度。正数 `FlightTime` 指定飞行帧数且不得超过 `Lifetime`。`Mode=Ballistic` 可省略时间，用正 `Gravity` 和射击距离计算，要求寿命至少为 2 帧 |
| `InitialAim` / `LaunchVelocity` | `Full\|Horizontal\|None` / `Vector3(x,y,z)` | `Full` / `(0,0,0)` | 发射初速方向与叠加速度向量 |
| `LaunchOffset` | `Vector3(forward,left,up)`，每轴 `-64..64` 格 | `(0,0,0)` | 仅 `Mode=Ballistic` 的武器抛射体。以瞄准方向为前向，移动出生位置。水平瞄准距离为零时使用发射者朝向 |
| `Scatter` / `Lifetime` | `0..64` / `1..65535` | `0` / `Flight` 无超时、`Ballistic` 为 `3600` | 水平落点散布半径、运动持续帧数；显式 `Lifetime=0` 报错，到期派发 `OnMotionTimeout` |
| `BlockedByTerrain` / `BlockedByTags` | `yes\|no` / 最多 8 个 Tag | `no` / 空 | 扫掠沿途地形或实体柱体（依被撞实体 `Collider.Height` 判定）；撞击提前终止派发 `OnReachTarget` |
| `Trajectory` / `Height` | `Linear\|Arc\|Guided\|Vertical\|Raise` / `0..1024` | 无 | 传统弹道简写语法，编译期自动展开为上述向量参数 |

自动弧线按炮口至落点的三维距离 `d` 估算飞行时间 `sqrt(2d / Gravity)`，向上取整并夹到寿命内，再用实际积分步数解初速度。瞄准使用出生时的目标位置，沿途地形扫掠和命中事件照常执行。炮口、机翼挂架或发射管均可用同一个位置偏移表达。INI 原稿见 [遭遇战炮弹配置](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini)，运行验证见 [炮口与地形碰撞回归](../../crates/engine-client/tests/skirmish_pack_projectiles.rs)。

### 冲量与状态覆盖移动器

省略 `GroundContact` 时，编译器仅对 `Mode=Flight` 且 `MinSpeed=0`、`LiftRate>0`、`PreferredHeight>0` 的配置选择 `HoverClamp`，其余选择 `LandToGrid`。显式填写覆盖这一兼容默认值；运行时读取已编译策略。静态编译用例同时覆盖显式值、缺省值与预设绑定。 [原稿](../../crates/engine-schema/tests/vector_contact_lifetime.rs)

- **冲击与抛飞**：`Eff_ApplyImpulse(目标, 原点, x, y, z, 径向量[, 移动器])`。向实体施加三维世界偏移与径向冲量（正推开、负拉近）。
- **状态覆写移动器**：`[Status:名称]` 配 `OverrideLocomotor=移动器名` 与可选 `OverridePriority=<整数>`（默认 `0`，高优先级胜出；同最高优先级指向不同移动器时暂停推进并报冲突）。地面实体获得 `Flight` 覆写后可自动离地，无须另加冲量；覆写结束后安全降落。原生飞行实体可通过 `Ballistic` 或 `Ground` 覆写下降，`Ground` 落地后可按地面移动器行驶；覆写移除时恢复飞行。没有基础移动器的实体结束临时飞行后也可落地。无地图仿真不接受 `Flight` 状态覆写。 [运行时回归原稿](../../crates/engine-sim/tests/fixtures/vector-override.ini) · [测试](../../crates/engine-sim/tests/vector_override_transitions.rs)
- **起飞与冲量的先后**：显式冲量进行中获得 `Flight` 覆写时，先完成冲量落地；若状态仍有效，再起飞。固定翼起飞保持起飞朝向并建立配置的最低水平速度；`LiftRate=0` 本身不提供向上的抬升速度。
- **落地与事件预算**：落地成功派发 `OnLanded`；找不到可用落点时派发一次 `OnLandingBlocked`，本次受阻期间不会每帧重复派发。惯性或返回地面的运动器继续尝试，落点恢复后可落地；受控航点飞行若没有可用抬升则等待配置提供抬升或规则介入。待处理的运动事件根须先于新运动器重新启动；根尚未执行但本帧已熔断时保留到后续帧，已开始执行的根若耗尽派生预算则遵循整桶丢弃规则，不重复执行。 [事件预算回归](../../crates/engine-sim/src/motion/airborne/tests/overrides.rs)
- **绝对高度标尺**：逻辑 `z` 单位为世界格，**每 1 级地图地形高度 = `13/32` 世界格**（客户端按每格 60×30 像素、每级高 15 像素投影）。
