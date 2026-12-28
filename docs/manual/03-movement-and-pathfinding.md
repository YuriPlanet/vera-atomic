# 移动与寻路

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

本页介绍如何改变单位速度、转弯和绕路方式，以及如何设置桥梁、飞行与落地。

## 地面移动

<a id="locomotor-scales"></a>

### 速度和转向

- 在 `[Entity:名称]` 中用 `Locomotor` 指定移动器。不同单位可以使用同一个移动器。
- `SpeedPerTick` 直接使用格/逻辑帧，`SpeedPerTick=0.09375` 表示每帧移动 0.09375 格。地面单位实际每帧最多移动 1 格。飞行和弹道的 `MinSpeedPerTick` 使用相同单位。
- `TurnSpeed` 直接使用圈/逻辑帧，`TurnSpeed=0.01953125` 表示每帧最多转动 5/256 圈。`MoveWhileTurningAngle` 使用角度。下例允许单位在偏角不超过 60 度时边走边转。旧原生键 `Speed`、`MinSpeed`、`Acceleration`、`Deceleration`、`TurnRate`、`AngularTurns` 已退役，填写会明确报错。
- `SpeedByLand` 设置不同地面的速度倍率。下例在道路上提速 50%，在崎岖地面上减速 25%。

同一个数写在原生字段与预设参数中，可能代表不同单位。请先选定一种写法，再核对[预设换算](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)。

| 写法 | 速度 | 转向与加速 |
| --- | --- | --- |
| 原生 `Ground` | `SpeedPerTick` 以格/帧计 | `TurnSpeed` 以圈/帧计，`AccelFraction` 与 `BrakeFraction` 表示每帧满速比例 |
| 原生 `Flight`、`Ballistic` | `SpeedPerTick` 和 `MinSpeedPerTick` 以格/帧计 | `TurnSpeed` 按角度转向，`SteeringGain` 按增益转向，两者互斥。`Thrust` 以格/帧²计 |
| 遭遇战 `YRGroundTravel` | `GroundTravel.Speed` 限制在 0–100，乘 256 后除以 100 取整，封顶 255，再除以 256。例 `6` 对应 `15/256` 格/帧 | `GroundTravel.TurnRate` 除以 256 得圈/帧 |

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Entity:Tank]
Locomotor=Loco_Tank                ; 移动器名称

[Locomotor:Loco_Tank]
Mode=Ground                        ; 移动方式，必填
SpeedPerTick=0.09375              ; 格/帧
TurnSpeed=0.01953125              ; 圈/帧，5/256 圈
MoveWhileTurningAngle=60           ; 整数，度
CornerSpeedFactor=0.75             ; 转向时的速度倍率
NavClearance=1                     ; 整数，最小通行宽度
Surfaces=Ground                    ; 可通行的表面列表
SpeedByLand=Road(1.5),Rough(0.75)  ; 地形及对应的速度倍率
UphillSpeedFactor=1                ; 上坡倍率，默认 1
DownhillSpeedFactor=1.2            ; 下坡倍率，默认 1
```

<a id="shore"></a>

### 沙滩通行与游泳

`Surfaces` 决定能否接触该类表面。地材 `Water` 需要水面许可，`Beach` 需要单独的沙滩许可，其他地材使用陆地许可。`Ground|Water` 不能上沙滩。行驶时还须满足地材速度、坡向、净空和占位约束。硬障碍不因具有许可而失效。桥上用实际承托面，桥下才看底图。

- 海豹和谭雅的[运动器原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini)允许三种接触面。沙滩速度为基速的 60%，水上为 100%。[悬浮预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)的沙滩速度为 75%。普通步兵与履带车保留陆地许可。
- 瞬移按目的地许可判断。给地面运动器设置 `SpeedByLand=Beach(0)` 只禁用该地材速度，不会把表面权限不符与速度为零合并成同一种强制位移结果。地基、邻岸和出口见[实体手册](02-entities-and-world.md)。
- [运行回归](../milestones/m10-5-in-game.md#shore)覆盖跨滩移动、混合编队和卸载，海豹与谭雅在水面和沙滩移动时用游泳动作，回到陆地恢复站姿。

### 瞬移与共享子格

- `Mode=Teleport` 允许一次到达目标位置。`MoveSpeed=0` 可暂停瞬移，恢复为正值后允许整跳。此模式拒绝 `SpeedPerTick`、`MinSpeedPerTick`、`TurnSpeed`、`SteeringGain` 和 `SpeedByLand`；只使用 `Surfaces` 与 `NavClearance` 判定通行。
- `RecoveryDistancePerTick` 取 (0,64] 格/帧。成功搬移后按三维距离除以该值向下取整，至少等待 `MinimumRecovery` 帧，期间限制移动与开火。未配置恢复速率时不等待，不能单独配置下限。`YRTimedDisplacement` 使用 48 leptons/帧和 16 帧下限，采矿返厂使用无等待的 `Motion_ReturnShift`。
- `Ground` 的 `RideHeight`（0 至 16 格，不含 0）、`RideAcceleration`（正且不超过目标高度，格/帧²）和 `RideDamping`（大于 0 且小于 1）成组配置。高度相对当前占用的地表计算，移动倍率归零后下沉，恢复后回升。附带的 `StraightFactor` 取 (0,16]，只调整直线路段随高度恢复的速度上限，不能突破额定速度。
- `Flight` 的 `ClearanceAhead` 前瞻 1–16 格，按有效支承面与占用物碰撞高度调整净空。`DepartureFraction` 取 (0,1]，达到指定升空比例后才推进水平航程。两项要求正的升力和目标高度。见 [YR-Core 运动预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)。
- 要让步兵共用一个地格，请在单位上设置 `SubCellSlots=3` 或 `5`。单位必须占用单格且不能是蓝图，移动器不能启用整格转弯。使用状态更换移动器时也要符合这些要求。
- 地面 `TurnSpeed` 以圈/帧 Q32.32 保存，运行时按 1/65536 圈归一化为角步长。向量模式选择一个指向式的 `TurnSpeed` 时，正值不得小于 1/65536 圈/帧。

| 字段 | 类型 / 范围 | 缺省值 | 说明 |
| :--- | :--- | :--- | :--- |
| `Mode` | `Ground` / `Teleport` | 必填 | `Ground` 使用格网寻路；`Teleport` 支持受 `MoveSpeed=0` 暂停、正倍率后整跳瞬移 |
| `SpeedPerTick` | `(0, 1.5625]` 格/帧 | 缺省 1 格/帧 | 直接填写格/逻辑帧。地面实际单帧推进上限仍为 1 格 |
| `Surfaces` | `Ground`、`Water`、`Beach` 的组合，仅 `Ground` / `Teleport` | 地面 `Ground`；飞行/弹道固有 `Air` | 至少指定一种接触面。单独的 `Air` 无法通行，飞行与弹道不接受此键 |
| `SpeedByLand` | `地材(0..16)` 列表，仅 `Ground` | 全部 `1` | 地材名为 `Clear`、`Road`、`Rough`、`Water`、`Beach`、`Rock`、`Cliff`、`Ice`、`Paving`。`0` 表示禁入，地材倍率下的速度最多为 1 格/帧 |
| `UphillSpeedFactor` / `DownhillSpeedFactor` | 正 Q32.32，仅 `Ground` | `1` / `1` | 相邻格高度不同时生效的上下坡倍率（均须使合法地材实际速度 > 0） |
| `TurnSpeed` | `[0, 0.5]` 圈/帧 | `0.5` | 每帧最大转角。`0.01953125` 对应 5/256 圈，`0.5` 可瞬转 |
| `MoveWhileTurningAngle` | `0..180`（度），仅 `Ground` | `0` | 当帧可转正时直接推进，否则仅起始偏角不超过该值时边走边转 |
| `CornerSpeedFactor` | `(0, 1]`，仅 `Ground` | `1` | 转向后仍有偏角且同时推进时的速度倍率。当帧已对齐时按直行速度推进。格内弧与直线共享同一帧的转角预算，弧段也应用此倍率 |
| `CornerArc` | `None` / `CellArc`，仅 `Ground` 独占格 | `None` | 独占格地面运动器可在拐点格内连续转弯，跨格余量自动结转，遇到阻挡、接触或预算不足时安全停止 |
| `CornerArcRadius` | `(0,0.5]` 格 | `0.5` | 仅 `CellArc` 允许显式配置，直腿与斜腿使用相同世界距离 |
| `CornerArcCut` | Q32.32，严格在 0 和 1 之间 | 走完整弧 | 仅 `CellArc` 可用。改发移动或攻击移动命令时，最早在指定曲线进度按切线离弧。已过该点就地改道，追加路径点不切弧。遭遇战 `YRGroundTravel` 取 0.7 |
| `AccelFraction` / `BrakeFraction` | `[0, 1]`，仅 `Ground` | `0` / `0` | 每帧可改变的全速比例。地面移动在减速区外逐帧以 `AccelFraction` 提升速度比例。区内有正 `BrakeFraction` 时逐帧制动，低于制动下限的起步则按 `AccelFraction` 加速至下限。`AccelFraction=0` 表示加速立即到位，`BrakeFraction=0` 表示进入区内立即取制动下限 |
| `SlowdownDistance` | 非负 Q32.32 格，仅 `Ground` | `0` | 与终点的直线距离严格小于此值时开始减速。`0` 关闭距离减速。最后一步夹紧到终点 |
| `BrakeFloor` | `(0,1]`，仅 `Ground` | `0.3` | 地面制动速度下限占全速的比例。仅在减速区生效，仍叠加地形、坡度与状态倍率 |
| `NavClearance` | `1..255`，仅 `Ground` / `Teleport` | `1` | 最小通行净空边长（例如宽体船只设 `2` 或 `3` 只走宽航道） |

## 寻路设置

- 在 `[Pathfinding]` 中设置全局寻路行为。初次调整时可以先试下面四个选项。
- 要让单位绕开对角方向的障碍物，将 `CornerMode` 设为 `Strict`。要让编队尽量保持原有队形，将 `GroupFormation` 设为 `PreserveOffset`。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Pathfinding]
GroupFormation=Gather  ; Gather 或 PreserveOffset
BlockedGoal=Adjacent   ; Adjacent 或 Fail
UnreachableGoal=Stop   ; Stop 或 Project
CornerMode=Loose       ; Loose、TerrainOnly 或 Strict
```

单例节 `[Pathfinding]` 支持按 INI 层逐键覆盖。拥堵权重以 `OrthogonalStepCost` 为单位加在原步价上。默认正交一步穿过正常移动、堵住或静止的友军时，总代价分别是普通正交步的 1、4、8 倍。

| 键 | 缺省值 | 范围与语义 |
| :--- | :--- | :--- |
| `PassageRules` | 空 | 见[通行规则](#通行规则) |
| `OutsidePlayableTag` | 无 | 持有该标签的实体可进入地图可玩边界外的已有地形 |
| `GroupFormation` | `Gather` | `Gather` 向点击位置聚拢，`PreserveOffset` 保留原始编队偏移优先级 |
| `CloseEnoughRadius` | `3` | `u16`。普通 Move 近目标时，若反复被静止友军挡住，可在后排停稳。`0` 使用一格范围 |
| `BlockedGoal` | `Adjacent` | `Adjacent`（目标格不可进入时自动落到最近可达邻格） \| `Fail`（直接失败） |
| `UnreachableGoal` | `Stop` | `Stop`（目标不可达时清空目的地） \| `Project`（在工作预算内投影到最近可达格） |
| `CornerMode` | `Loose` | 对角穿缝检查：`Loose`（不查侧格，贴原版） \| `TerrainOnly`（查两侧地形） \| `Strict`（查两侧地形与动态占位） |

### 进阶寻路参数

以下 21 项仍在同一个 `[Pathfinding]` 节。搜索按稳定方向次序解同分，首次展开前允许更低代价替换，展开后不重开（`ExpandOnce`）。普通地面高代价友军绕行在触发额外拥堵代价后限用四分之一预算，其余工作量留给回退搜索。默认欧氏估价对相邻对角格可达 1414，高于代价 1004，不保证全局最短路。

| 键 | 缺省值 | 范围与语义 |
| :--- | :--- | :--- |
| `OrthogonalStepCost` | `1000` | 正整数，正交移动一步的基准权重 |
| `DiagonalStepCost` | `1004` | `[Orthogonal, 2×Orthogonal]`。默认 `1004` 保持低对角惩罚（贴原版斜切）；填 `1414` 按真实几何距离选路 |
| `Heuristic` | `Euclidean` | `Euclidean` 用整数欧氏距离偏向目标，低对角步价下偏重路径几何。`Octile` 按配置的正交与斜向步价估计 |
| `TurnCost` | `0` | `u32`。从上一步改变格网方向时加价，`0` 关闭 |
| `PathSmoothing` | `Octile` | `Octile` 在工作预算内折叠直向和斜向直角，再尝试直连可缩短的非单调绕弯。`DirectRay` 可用通过地形和占位验证的任意角度直线 |
| `GatherRaySteps` | `6` | `u16`。沿成员相对方位从目标探测格数，之后在目标周边尝试紧凑候选 |
| `TargetCellCost` | `true` | 目标格是否计入占用与硬阻邻格附加费用 |
| `PathDelay` | `8` | `u16` 逻辑帧数，受阻后自动重寻路冷却（`0` 允许下一次调度即重算） |
| `MovingAllyCost` | `0` | 非负附加权重，前瞻未堵的移动友军 |
| `JammedAllyCost` | `3` | 正附加权重，前瞻发现堵链或中度重规划等级下的移动友军 |
| `RouteAroundAllyCost` | `999` | 正附加权重，最高重规划等级或无法让开的友军 |
| `IdleAllyCost` | `7` | 正附加权重，可让格的静止友军 |
| `EnemyOccupiedCost` | `20` | 正整数倍数，可作为绕路代价的非友军占格 |
| `BlockedNeighborPenalty` | `0` | 非负附加权重，邻居存在硬阻地面单位时的追加惩罚 |
| `JamLookaheadHops` | `10` | `u16`，友军拥堵链前瞻跳数（`0` 保守按拥堵处理） |
| `ReplanUrgencySteps` | `0,1,2` | 3 个严格递增阈值（首项须为 `0`），把重规划次数映射为 urgency `0 / 1 / 2` |
| `ScatterChainDepth` | `2` | `u8`，闲置友军连锁让格的最大深度。`0` 关闭连锁 |
| `ScatterAllSubCells` | `true` | 整格移动者可请求同格所有符合条件的共享子格友军让道 |
| `PreScatterOnContact` | `true` | 启用基于通行规则和可预判接触效果的接触前躲避 |
| `FollowingTrailMultiplier` | `0` | `u32`；`>1` 时在 worker 私有表中放大前方同层友军已规划步边代价 |
| `CorridorRetry` | `no` | 走廊搜索失败后是否在本次请求内排除受阻边重试 |

`CornerMode=Loose` 下，地面共享子格移动按实际斜线检查经过的侧格。单位在一帧结束时停在空侧格，就占用该格的一个有效子槽并保留目标子槽。侧格被占或不可通行时沿公共角点前进。

连锁让格先派遣有出口的单位，再在相邻格实际腾空后派遣下一层。同格需要多个占用者让开时，无法整组派遣会撤销本轮试派的租约。接近终点时，以阻挡者为单位记录已经尝试的让格，避免重复推动同一单位。

<a id="s3-0-driving"></a>

### 遭遇战包驾驶手测

1. 用 `./scripts/play.ps1` 开启[三方场景](01-getting-started.md#自动化场景)，让 `(82,54)` 的坦克连续转向。用 `CornerArc=CellArc` 开启格内转向。子格数在 [Entity](02-entities-and-world.md) 声明。
2. 框选数辆地面载具，依次移动到同一个空地点、障碍格和狭窄通道另一侧。观察成员是否各自取得有效落点，以及通道内等待时原命令是否继续执行。
3. 在弯中停止，再点一侧相邻格。用 `Shift+F4` 对照车辆当前位置与目标，观察离开格心的车是否先对准实际行驶方向。再让第二辆车通过刚刚腾出的格。对照场景可使用 `pathfinding-low-strict.ini` 在 `Strict` 下检查侧格限制。默认窗口按每个仿真帧显示车身 `facing`，另开 `-SubframeInterpolation` 可观察渲染侧插值。

## 地形与通行

### 坡面

Atomic `scene.ini` 可用 `[TerrainCell:名称]` 为底图中的现有格指定 `Ramp` 和可选基准 `Height`。坡码 0 表示平地，1 至 20 表示坡面或半层平台。坡边连续性取决于相邻格的边高匹配，覆写逻辑坡码时请选用对应几何的地图素材。下列片段由连续爬坡及回放测试直接加载。 [完整场景原稿](../../crates/engine-client/tests/fixtures/terrain-ramp/scene.ini)

**在 [scene.ini](../../crates/engine-client/tests/fixtures/terrain-ramp/scene.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/tests/fixtures/terrain-ramp/scene.ini -->
```ini
[TerrainCell:Slope]
Cell=1,0  ; X,Y
Ramp=1    ; 坡码，0 至 20
Height=0  ; 基准高度级

[TerrainCell:Top]
Cell=2,0  ; X,Y
Height=1  ; 基准高度级
```

### 桥梁和隧道

- `SurfaceSpan` 定义一块独立的通行表面。`SurfaceLink` 连接两个位置，方向为 `From` 到 `To`。
- 双向通行需要分别设置入口和出口。下例在桥的西端设置一对连接。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[SurfaceSpan:NorthBridge]
SurfaceId=7              ; 整数，0 保留给地面
From=84,54
To=90,54
Height=2                 ; 高度级
LandType=Road            ; 地形类型

[SurfaceLink:WestEntrance]
From=83,54,0             ; X,Y,表面编号
To=84,54,7
EntryDirections=E,NE,SE  ; 允许进入的方向，默认 Any

[SurfaceLink:WestExit]
From=84,54,7
To=83,54,0
```

- **`[SurfaceSpan:名称]`**：`SurfaceId` 取 `1..65535`（`0` 保留给基础地形），每轴跨度 `1..512`。同格不同表面独立维护占用、租赁与接触。
- **`[SurfaceLink:名称]`**：声明有向连接 `X,Y,SurfaceId`。双向桥端写两条反向 `SurfaceLink`；`EntryDirections` 默认 `Any`，可限定 `E,S,W,N,SE,SW,NW,NE`（`E`=+X，`S`=+Y）——用于限制隧道入向或特定斜坡接入。

**定时通行**。规则 `SurfaceLink.TransitTicks` 缺省为 0，相邻正交通行边连续步进。非零时先取得出口租约，再离开普通空间，计时结束恢复。入口或出口无效时不入洞。容器中的乘员随宿主通行。有在图附着物或非排他占位的对象在规划时就排除定时边。在途改令、追加、指定表面和停止仍使用原移动队列，出洞后执行。无效改令保留原队列，销毁释放预约。纯 INI 回归见 [surface_link_motion.rs](../../crates/engine-sim/tests/topology_and_objects/surface_link_motion.rs)。

**原生地图的桥面。** [实战包示例](../../crates/engine-client/scenarios/skirmish-pack/examples/crossings.amap)用 `[Deck:名称]` 从 `From` 到 `To` 沿 X 或 Y 递增铺桥，包含两端。`Height` 指桥面的绝对高度级，`Width` 可取 1、3、5。每前进一格算一节，整节横跨全部车道。

- `Image` 选覆盖物图，`Frame` 选初始图号，缺省为 0。图号本身不改变通行。实战包的 [桥面外观](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/ecology.ini)用 `BRIDGE1` 沿 X、`BRIDGE2` 沿 Y。后者也可省略 `Frame`，由外观配置映射到基帧 9。
- `Broken` 指定开局关闭的一个桥节，从 `From` 算第 0 节，省略时全桥开放。示例的桥从 `12,12` 到 `18,12`，加上 `Broken=3` 就会关闭 `X=15` 的三条车道。用 `Controls` 关联维修屋坐标，多处用竖线分隔。示例在 `[Structures]` 中另行放置两座 `CABHUT`。

**旧图转换。** `vera-yr map` 保留高桥的裂纹和断头，这些桥节仍能通行。只有同轴、同材质、同高度的相向断头之间，三道地形完整且没有冲突，才会补记可修复的关闭桥节。孤立断头保留原图并报告警告。桥下地形和地面岩石的阻挡保持原样。低桥图号 0、1、2 分别对应三条车道，`LOBRDG` 和 `LOBRDB` 名称末尾的 27、28 分别表示沿 X、Y 的缺口。这套识别规则只用于旧图转换。

**实战包的修复。** [桥节规则](../../crates/engine-client/scenarios/skirmish-pack/rules/terrain.ini)按累计伤害关闭桥节。仅有裂纹时，维修屋不接受修桥指令。出现缺口后，工程师进入关联的维修屋，[修桥技能](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini)恢复该跨通行，画面随之补回桥身，清除原有裂纹和断头。实战包按配置选图，原版随机毁桥和修复时随机选图的差异见[地图行为审计](../reference/skirmish-behavior-audit.md#sim-map-physics)。

**隧道入口。** 一条 `[Passage:名称]` 只表达一个方向，`Entry` 限制入向，`Ticks` 为正逻辑帧数。洞顶后退一格的入口或出口可用 `FromInset`、`ToInset` 指定相邻的高地坐标，往返两条连接共用高地下的通行格。计时只包括隐藏段。

旧地图转换时，[实战包](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini)用 `[RetailPortal:地块文件名主干]` 声明洞口。`Cover` 引用地图覆盖图层，`Subtile` 是挂接子格，`Inward` 取 `+X`、`-X`、`+Y` 或 `-Y`。`MaxApproach` 限制洞口记录后允许继续步进的同高道路格数，紧接山壁时填 0。只在范围内找到更高地形时才延长明路，每一格从隐藏段扣除对应通行时间。

桥段的非排他静态锚点可以落在已关联分段的不可通行中心。这不会改变底层通行性或给普通单位开放落位。
- **断桥与修桥**：在事件内调用 `Eff_SetSurfaceSpan(NorthBridge, false, Destroy|Reject)` 或 `true`：
  - `Reject`：桥面上仍有占用实体时拒绝整桶写入；
  - `Destroy`：按统一销毁事务清理桥面残留单位与租赁；
  - 修改后只增量重算受影响的 **8×8 局部连通块**，不重建全图。

向量冲量与 `Flight` 覆写从实体当前表面的实际高度离地，释放该表面的占位。受控飞行的目标高度相对于当前位置下方启用的支承面计算。桥下实体不会被向上拉到桥面。

- 从上方下降时，完好的桥面即使已被占用也会截住实体。允许改降时只在同一表面找空位，无合法位置则停在接触高度并保留空中状态。不会穿过桥面占用底层空位。
- 桥面关闭后重新检查下方支承。实体实际下降到下层后才能落位。受阻恢复与 `OnLandingBlocked` 见[冲量与覆写](#冲量与状态覆盖移动器)。
- [运行时纯 INI 原稿](../../crates/engine-sim/tests/fixtures/vector-surface-bridge.ini) · [占用、断桥与同层改降回归](../../crates/engine-sim/tests/fixtures/vector-surface-bridge.rs)

### 威胁规避

- 产生威胁：实体模板配 `Threat.Strength` 与 `Threat.Range`。引擎按 4×4 格划分 House 粗粒度威胁图（全员系数为 0 时完全不构建，零额外开销）。
- 消费威胁：实体设 `ThreatAvoidanceCoefficient=<整数>`，或在 AI `[Order]` 中配 `AvoidThreats=yes` 与 `ThreatAvoidanceCoefficient=<整数>`（覆盖队员设置）。

### 通行规则

- `PassageRules` 按从左到右的顺序检查。第一个匹配项决定如何处理占用者。
- 每条规则依次指定移动者标签、占用者标签、双方关系、可见性和通行方式。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Tag:AlliedGate]

[Tag:WallTag]

[Pathfinding]
PassageRules=Rule(Any,AlliedGate,Ally,Any,Prospective(1)),Rule(Any,WallTag,Any,Any,Cost(60)),Rule(Any,Any,Enemy,Hidden,Cost(1000))
```

| 参数 | 可选值 |
| :--- | :--- |
| `移动者标签` / `占用者标签` | `Any` 或任意 `[Tag:名称]` |
| `关系` | `Any` \| `Self` \| `Ally` \| `Enemy` |
| `可见性` | `Any` \| `Visible` \| `Hidden`（按移动者所属 House 观测） |
| `决定` | `Block`（禁止通过） \| `Cost(n)`（加 `n` 倍正交代价，原有准入不变） \| `Prospective(n)`（搜索期预判可通过，常配合 `OnContact` 开门移除门体后再实际进格） |

### 接触事件

- 允许寻路时预判某格可以通过，并不会自动移除格内的单位。可用 `OnContact` 指定接触时的行为。
- 下例只允许带有 `Crusher` 标签的单位碾压带有 `Crushable` 标签的敌人。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Tag:Crusher]

[Tag:Crushable]

[Pathfinding]
PassageRules=Rule(Crusher,Crushable,Enemy,Any,Prospective(1))

[Locomotor:TankMove]
Mode=Ground
SpeedPerTick=1.5625

[Entity:Tank]
Tags=Crusher                             ; 标签列表
Locomotor=TankMove
Events=CrushContact                      ; 事件列表

[Entity:Infantry]
Tags=Crushable                           ; 标签列表

[Event:CrushContact]
Event=OnContact                          ; 发生接触时
Condition=Cond_HasTag(Target,Crushable)  ; 检查被接触者的标签
Effect=Eff_DestroyEntity(Target)         ; 移除被接触者
```

`Prospective` 只允许搜索预判，实际进入仍须在接触事件处理后取得空闲占格。同一移动命令对同一目标只触发一次接触。新移动命令可重试，标签变化影响之后的匹配。在[接触回归](../../crates/engine-client/tests/pack_rules/skirmish_presets.rs)中对照敌军、友军及不带 `Crushable` 的目标。

## 飞行与落地

### 飞行时间和离地高度

- `Mode=Flight` 适用于受控飞行，`Mode=Ballistic` 适用于自由运动。
- `Lifetime` 限制运动持续的逻辑帧数。下例中 `Flight` 不超时，`TimedFlight` 在 15 帧后超时，`Fall` 使用 3,600 帧的默认值。
- [运行示例](../../crates/engine-sim/tests/fixtures/vector-override.ini) · [缺省值测试](../../crates/engine-schema/tests/motion_rules/vector_contact_lifetime.rs)

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Locomotor:Flight]
Mode=Flight
SpeedPerTick=0.5         ; 格/帧
PreferredHeight=3         ; 相对于支撑面的高度，单位为格
LiftRate=0.5
GroundContact=HoverClamp  ; 触地方式

[Locomotor:Fall]
Mode=Ballistic
SpeedPerTick=0.5         ; 格/帧
Gravity=0.25
MaxFallSpeed=0.5
GroundContact=LandToGrid  ; 触地方式

[Locomotor:TimedFlight]
Mode=Flight
SpeedPerTick=0.5         ; 格/帧
PreferredHeight=3         ; 相对于支撑面的高度，单位为格
LiftRate=0.5
GroundContact=HoverClamp  ; 触地方式
Lifetime=15               ; 正整数，逻辑帧
```

### 飞行与弹道设置

| 字段 | 类型 / 范围 | 缺省值 | 说明 |
| :--- | :--- | :--- | :--- |
| `SpeedPerTick` / `MinSpeedPerTick` | `(0, 1.5625]` / `[0, 1.5625]` 格/帧（且 `<= SpeedPerTick`） | 巡航 1 格/帧 / `0` | 直接给推进速度和下限；`0.5` 即每帧半格。定时或重力求解的初速不要求额外填写 `SpeedPerTick` |
| `TurnSpeed` | `0`，或 `[1/65536, 0.5]` 圈/帧，仅向量 | `0` | 与 `SteeringGain` 互斥。填写后按每帧角度上限转向，`0.25` 即每帧四分之一圈 |
| `SteeringGain` | `[0, 1]`，仅向量 | `0` | 归一化切向转向增益，与角度单位无关，不能与 `TurnSpeed` 同时出现；地面拒绝 |
| `Thrust` / `Drag` / `Gravity` | `>=0` 格/帧² / `0..1` / `>=0` 格/帧² | `0` / `0` / `0` | 向量推进加速度、阻尼比例与向下重力。每帧应用顺序为推力与巡航速度选择、阻力、升力、重力与下落上限，再按朝向积分位置 |
| `MaxFallSpeed` | `>=0` | 最大定点 | 垂直下落上限 |
| `PreferredHeight` / `LiftRate` | `>=0` / `>=0` | `0` / `0` | 相对脚下地形目标高度（格）及垂直调整速度（格/帧） |
| `GroundContact` | `LandToGrid` / `HoverClamp` / `LandWhenIdle` | 编译期推导，见下文 | 受控飞行或冲量实体触地时落入格网或夹在接触高度；仅 `Flight` / `Ballistic` 可声明。武器抛射体沿用撞击行为 |
| `FlightGuidance` | `Direct` 或 `Course`，仅 `Flight` | `Direct` | 直追航点或沿进场线引导。`MinSpeedPerTick` 控制最低速度，正值不会自动开启进场线 |
| `ApproachTolerance` / `ApproachAlignment` | `[0,64]` 格 / `[0,1]` | `0.25` / `0.98` | 仅 `Course`。横向偏差超过容差或朝向点积低于门槛时，若有正最低速度则减速到该速度 |
| `ReentryDistance` / `ReentryAlignment` | `(0,64]` / `[0,1]` | `3` / `0.9` | 仅 `Course`。飞过目标后按转弯半径倍数选取再进场点，靠近该点且朝向点积高于门槛后重试 |
| `LandingRadius` | 整数 `0..16` | `4` | 自由运动尝试普通落位时的最大搜索圈数。`0` 只试当前格。明确命中支承面时先试接触节点，改降只能选同一表面上的合法候选。自动选点逐格复查最高有效支承，受阻沿用 `OnLandingBlocked` |
| `CirclingRadius` | `0..64`（仅 `Flight`） | `0` | 无航点目标时的盘旋半径 |
| `ReachTolerance` / `PassRadius` | 格，0–64 | 0 | 仅 Ballistic 追踪。相对运动线段进入容差即可命中。非零掠过半径不得小于容差，开始远离时在弹体当前位置引爆 |
| `GroundReachDelay` | 0–65535 帧 | 0 | 地面目标的近炸延迟，不延迟直接接触。空中目标立即允许近炸 |
| `ExpireOnTargetLoss` | yes / no | no | 追踪实体代际失效后走一次 OnMotionTimeout，固定地格没有代际目标。Lifetime 仍限制总飞行帧数 |
| `Homing` / `HomingDelay` / `HomingAltitude` | `yes\|no` / 帧 / `>=0` | `no` / `0` / `0` | 追踪开关、延迟激活帧、高度门槛 |
| `FlightTime` | `1..65535` | 省略 | 仅 `InitialAim=Ballistic` 可指定帧数。省略时按距离和正重力求解 |
| `InheritFirepower` | `yes` 或 `no`，仅 `Ballistic` | `yes` | 设为 `no` 时弹体按自身参数计算伤害，发射平台的火力修正不传给弹体。默认包用它分开普通和精英火箭的威力 |
| `ArcTimeScale` | 定点数，(0,4] | 1 | 自动弧线的飞行时间倍率，在向上取整前生效。与下项均要求 `InitialAim=Ballistic` 且省略固定帧数 |
| `LeadFactor` | 定点数，0–1 | 0 | 地面目标在途时按预计飞行时间和当前航向、速度前推一次。非零值不得与追踪并用 |
| `LaunchPivot` | 定点数，−64 至 64 格 | 0 | 转轴沿发射者车身前向的偏移，独立于 `LaunchOffset` 的瞄准方向 |
| `MirrorBurst` | 布尔 | no | 同次连射第 2、4 等偶数发翻转横向偏移。新一轮重新开始 |
| `TerrainStep` | 0–65535 地形级 | 0 | 正数要求 `BlockedByTerrain=yes`。相邻上升达到阈值且高于发射地时检查崖面。其他地面允许弹体低于表面至阈值，0 逐段检查地表 |
| `InitialAim` | `None\|Full\|Horizontal\|Ballistic` | `Full` | 无目标初向、三维、水平或弹道求解。参见[五类运动预设](09-presets-and-examples.md#运动预设) |
| `LaunchVelocity` | `Vector3(x,y,z)` | `(0,0,0)` | 叠加的初速向量 |
| `LaunchOffset` | `Vector3(forward,left,up)`，水平两轴 `-64..64` 格，高度 `-128..128` 格 | `(0,0,0)` | 仅 `Mode=Ballistic` 的武器抛射体。以瞄准方向为前向，移动出生位置。水平瞄准距离为零时使用发射者朝向 |
| `Scatter` / `Lifetime` | `0..64` / `1..65535` | `0` / `Flight` 无超时、`Ballistic` 为 `3600` | 水平落点散布半径、运动持续帧数；显式 `Lifetime=0` 报错，到期派发 `OnMotionTimeout` |
| `BlockedByTerrain` / `BlockedByTags` | `yes\|no` / 最多 8 个 Tag | `no` / 空 | 扫掠沿途地形或实体柱体（依被撞实体 `Collider.Height` 判定）；撞击提前终止派发 `OnReachTarget` |
| `Bounce.Count` / `Bounce.Restitution` / `Bounce.Loss` / `Bounce.MinSpeed` | `0..16` / `0..1` / `>=0` 格每帧 / `>=0` 格每帧 | `0` / `1` / `0` / `0` | 仅 `Mode=Ballistic`。每次撞击按接触法向反射，速度乘保留率再减损耗；剩余速度低于最低值、次数耗尽或总 `Lifetime` 到期时不再反弹并走原到达/超时事件。须显式设置正的 `Bounce.Count` 才会反弹 |

自动弧线按炮口至落点的三维距离 `d` 估算飞行时间 `sqrt(2d / Gravity) × ArcTimeScale`，向上取整并夹到寿命内，再用实际积分步数解初速度。默认使用出生时的目标位置，启用 `LeadFactor` 时估计一次目标位移，沿途地形扫掠和命中事件照常执行。炮口、机翼挂架或发射管均可用同一个位置偏移表达。INI 原稿见 [遭遇战炮弹配置](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini)，运行验证见 [炮口与地形碰撞回归](../../crates/engine-client/tests/pack_rules/skirmish_pack_projectiles.rs)。

### 冲量与状态覆盖移动器

省略 `GroundContact` 时，编译器仅对 `Mode=Flight` 且 `MinSpeedPerTick=0`、`LiftRate>0`、`PreferredHeight>0` 的配置选择 `HoverClamp`，其余选择 `LandToGrid`。显式填写覆盖默认值；运行时读取已编译策略。静态编译用例同时覆盖显式值、缺省值与预设绑定。 [原稿](../../crates/engine-schema/tests/motion_rules/vector_contact_lifetime.rs)

**空闲着陆**。显式 `GroundContact=LandWhenIdle` 用于能垂直起降的 `Flight`。要求 `LiftRate` 和 `PreferredHeight` 为正，`MinSpeedPerTick` 和 `CirclingRadius` 为零，不与服务槽返航共用。出生先取得地面占位，飞行指令生效后起飞。空闲时尝试在下方最高承载面降落，受阻则悬停等待，不穿过桥面寻找下层空位。参见[夜鹰配置](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini#L448-L455)及[受阻恢复与非法配置回归](../../crates/engine-sim/tests/topology_and_objects/shared_admission.rs)。

- **冲击与抛飞**：`Eff_ApplyImpulse(目标, 原点, x, y, z, 径向量[, 移动器])`。向实体施加三维世界偏移与径向冲量（正推开、负拉近）。
- **状态覆写移动器**：`[Status:名称]` 配 `OverrideLocomotor=移动器名` 与可选 `OverridePriority=<整数>`（默认 `0`，高优先级胜出；同最高优先级指向不同移动器时暂停推进并报冲突）。地面实体获得 `Flight` 覆写后可自动离地，无须另加冲量；覆写结束后安全降落。原生飞行实体可通过 `Ballistic` 或 `Ground` 覆写下降，`Ground` 落地后可按地面移动器行驶；覆写移除时恢复飞行。没有基础移动器的实体结束临时飞行后也可落地。无地图仿真不接受 `Flight` 状态覆写。 [运行时回归原稿](../../crates/engine-sim/tests/fixtures/vector-override.ini) · [测试](../../crates/engine-sim/tests/traversal/vector_override_transitions.rs)
- **起飞与冲量的先后**：显式冲量进行中获得 `Flight` 覆写时，先完成冲量落地；若状态仍有效，再起飞。固定翼起飞保持起飞朝向并建立配置的最低水平速度；`LiftRate=0` 本身不提供向上的抬升速度。
- **落地与事件预算**：落地成功派发 `OnLanded`；找不到可用落点时派发一次 `OnLandingBlocked`，本次受阻期间不会每帧重复派发。惯性或返回地面的运动器继续尝试，落点恢复后可落地；受控航点飞行若没有可用抬升则等待配置提供抬升或规则介入。待处理的运动事件根须先于新运动器重新启动；根尚未执行但本帧已熔断时保留到后续帧，已开始执行的根若耗尽派生预算则遵循整桶丢弃规则，不重复执行。 [事件预算回归](../../crates/engine-sim/src/motion/airborne/tests/overrides.rs)
- **绝对高度标尺**：逻辑 `z` 单位为世界格，**每 1 级地图地形高度 = `13/32` 世界格**（客户端按每格 60×30 像素、每级高 15 像素投影）。

## 悬浮与待发阶段

地面运动器选择可走表面、地表速度与制动。条件 `Cond_OnLand(Self,Water)` 按当前支撑层取地表，多种地表为任选其一。只在水面失去支撑的对象使用此条件，桥上与桥下不能按同一个底图水格处理。读[断电条件与脉冲](../../crates/engine-client/scenarios/skirmish-pack/rules/power.ini)和[通行表](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini)。仅希望画面起伏时使用视觉配置。

弹道运动器可成对声明 `LaunchLink`、`LaunchDelay`。关联须以 Detach 断开并占用实体作用域的保留队列。待发帧数须大于零且小于 Lifetime。释放时归还名额，按关联的 `ReuseDelay` 延迟可用。多发镜像由 `MirrorBurst` 控制，奇数序号反转横向偏移，序号从 0 起算。

当每根炮管的位置都不同时，使用 `FollowupOffsets` 列出 1–255 个 `Vector3`。按第二发起的顺序查表，坐标以发射者为原点，覆盖该发次的镜像。首发使用 `LaunchOffset`，没有对应项的后续发次沿用原有回退。发射者在待发期间旋转时，未脱离的载荷按当前朝向换算。见[交错挂点预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)与[雷鸣潜艇原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/missiles.ini)。

分段爬升使用 `InitialAim=None`、正 `SpeedPerTick` 和正 `Thrust`。显式给出 `ClimbHeight`、`ClimbPitch`。有待发关联时，挂点与起竖方向跟随来源的瞄准轴，未配置独立轴时跟随来源朝向。离架后保持该航向爬升，转入巡航或俯冲时才朝目标转向。角度模式下，水平转向和三维转角共用 `TurnSpeed` 上限。近距横向转弯时，单帧步长还受转弯剩余空间约束，避免绕目标打转。可用 `TiltDelay` 留出起竖前的静止期，`RestPitch` 和 `ClimbPitch` 分别指定初始和爬升姿态。角度尺度为四分之一圈等于 1，0.5 表示仰角 45°。俯冲系数 `DescentRatio` 默认 1。完整原稿与实测见[两类发射平台](../milestones/m10-01-architecture-acceptance.md#launch)。

- `BlendDescent=yes` 进入下降段时记下剩余水平距离，随后按距离混合俯冲姿态，不能同时指定固定的 `DescentRatio`。`DescentProbe` 是向前探测的长度（0–16 格），为零时使用轴心。下降追踪时探针前端也参与连续碰撞。`RocketLaunch.BodyLength`、`RocketLaunch.LazyCurve`、`RocketLaunch.RaiseRate` 分别设置预设的弹体长度、俯冲曲线和起竖抬升速度。见[连发、起竖及拦截验收](../milestones/m10-skirmish-acceptance.md#batch-e)。
- 需要抛洒时使用 `VelocitySpread` 的三轴初速扰动，同一模板可独立抽取多次。需要在途漂移时成组配置 `Drift.Step`、`Drift.Interval` 与 `Drift.Chance`，分别表示每次位移格数、正帧周期和触发概率。`LifetimeMax` 为含端点的寿命上限，不能低于 `Lifetime`。移动检查、脉冲和可见动画各按自己的时钟推进。可直接查看[实体碎片](../../crates/engine-client/scenarios/skirmish-pack/rules/fragments.ini)和[漂移气体](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/spores.ini)的完整原稿。

## 独立资源时钟与返厂

矿格生长和扩散的批次节拍见[矿石生长和扩散](02-entities-and-world.md#矿石生长和扩散)。采集、返程和入账见[采矿和卸货](05-abilities-production-and-economy.md#采矿和卸货)。

- 地格采集路线可同时指定 `RouteCycle.ReturnMotion` 和正整数 `RouteCycle.TransferRange`。前者引用传送运动器，并要求有泊位偏移。仅返厂段在距离内尝试占位，交货仍要通过有效矿厂、抵达与卸货计时检查。

[← 单位、建筑与地图](02-entities-and-world.md) · [说明书目录](README.md) · [战斗与事件 →](04-combat-and-events.md)
