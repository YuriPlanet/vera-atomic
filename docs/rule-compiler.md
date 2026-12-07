# 规则静态编译器

十原语的字段类型、状态所有权、运行范围与 M1 交接见 [M0 原语契约](primitive-contracts.md)。

`engine_schema::compile_layers` 接收按优先级排序的 `IniLayer { name, text }`。节写作 `[Kind:Name]`，键和值区分大小写，`;` 开始注释；后层覆盖同名节的同名键。列表用逗号分隔，括号内的逗号属于操作参数。类型化规则和源位置符号信息分开返回，`rules.to_bytes()` 生成版本化数值序列。错误包含文件、节和一基行号。

`RuleSources::read` 将入口规则文件与 `[#include]` 列出的相对文件按父文件在前、声明顺序深度优先展开，后出现的同名键覆盖先前值。每个规范文件只读取一次；共享文件按展开序列中最后一次出现的位置确定覆盖优先级。例如入口包含 A、B，二者均包含 Shared 时，层顺序为入口、A、B、Shared。包含路径以声明文件所在目录为基准且不能逃出入口目录，源文件和行号在覆盖及错误中保留。循环和文件、引用、字节预算限制见[规则文件入口](skirmish-foundation.md#规则文件和占地)。[静态编译回归](../crates/engine-schema/tests/rule_sources.rs)

调用方也可向 `compile_layers_with_defaults` 提供有来源和行号的结构化字段作为最低优先层，仍经过同一预设展开与规则编译；普通 INI 层按键覆盖这些字段。对于同一预设，较高优先的显式调用覆盖较低优先的兼容字段，较高优先的兼容字段也可覆盖较低优先的显式调用；同优先级同时使用二者仍报错。普通 INI 各层之间沿用既有冲突规则。[字段合并和来源回归](../crates/engine-schema/tests/structured_fields.rs)

规则节涵盖 `Tag`、`Counter`、`Entity`、`Event`、`Condition`、`Effect`、`Ability`、`Filter`、`WeaponSlot`、`UiBinding`、`CastStep`、`DataLink`、`QueueManager`、`UiButton`、`UiSlot`、`UiPanel`、`Locomotor`、`Armor`、`Warhead`、`TileEffect`、`TileResource`、`SearchArea`、`ValueExpr`、`CellPlacement`、`CellQuery`、`SurfaceSpan`、`SurfaceLink` 和 `Status`，另有单例节 `[Pathfinding]`、`[ElevationModel]` 与 `[EntityDefaults]`。编译器拒绝未知字段、未知操作和错误引用。`Counter` 必须提供 `Scope`、`Min`、`Max`、`Initial`，`Event` 必须提供 `Event`，`DataLink` 必须提供 `OnSourceLost`，`ValueExpr` 必须提供 `Expr`。`UiSlot.Color` 统一校验槽颜色。[节与字段](../crates/engine-schema/src/rule_compiler/compile.rs) · [操作签名](../crates/engine-schema/src/rule_compiler/ops.rs) · [六个静态编译原稿](../crates/engine-schema/tests/fixtures/rule_compiler/)

标签条件使用 `Cond_HasTag(Actor,Harvester)`，第三个可选布尔参数可指定是否存在。计数器比较使用 `Cond_CounterGT(Actor,Cnt_OreLoad,0)`、`Cond_CounterGTE` 或 `Cond_CounterLT`，均显式指定选择器。标签和计数器效果分别使用 `Eff_SetTag(Child,Upgrade_A1,true)` 和 `Eff_AddCounter(Self,Cnt_OreLoad,1)`；选择器会保留在类型化规则中。

`Counter.Scope` 支持 `Entity`、`House`、`Ally`、`Global`，初值须在 `Min` 与 `Max` 的闭区间内。省略 `Components` 时从受支持的实体字段推断组件，显式配置时校验与字段一致。`Condition` 的 `All`、`Any`、`Not` 和 `Effect` 的 `Sequence` 等同步引用按循环组报错，每组列出所有构环引用。异步事件链受运行时深度、单根和整帧预算约束。

编译器为每个实体注册同名标签，显式同名 `Tag` 始终报错。实体默认自动获得该标签；`[EntityDefaults] AutoNameTag=no` 可关闭自动添加，`[Entity:名称] AutoNameTag=yes|no` 可单独覆盖。分层规则先合并，预设展开后按实体显式键、预设、全局默认、`yes` 的顺序决定开关；多个预设提供该标量时首先展开的值生效。关闭自动添加仍可通过 `Tags=名称` 手动添加同名标签，且不会改变标签 ID 分配。[静态编译回归](../crates/engine-schema/tests/auto_name_tag.rs) · [出生、筛选与变形运行回归](../crates/engine-sim/tests/autonomy_and_ui/auto_name_tag.rs)

## 数据驱动预设

内置和用户预设共用 `Preset`、`PresetSection`、`PresetBinding`、`PresetCompat` 四种元节，可按分层规则覆盖单个字段。元节在加载时展开为普通规则节。实体通过一个 `@Preset` 键调用一个或多个预设，按书写顺序展开，括号内的逗号分隔参数。生成的节经过普通规则校验和链接，同一层重复声明 `@Preset` 会报错。[内置预设原稿](../crates/engine-schema/src/rule_compiler/presets.ini)

`Preset.Arguments` 列出允许的参数，`Required` 列出必填参数，`Positional` 按顺序指定可用的位置参数，位置参数须放在具名参数之前。`Type.参数` 支持 `Name`（缺省）、`Int`、`Fixed`、`Bool`、`List`。`Int` 和 `Fixed` 可用 `Min.参数`、`Max.参数` 约束闭区间。多项列表参数用一对括号包住，展开时去掉该括号。`Default.参数` 按 `Arguments` 顺序求值，只能引用较早声明的参数。`${Entity}` 和 `${参数}` 可用于默认值、节名、字段值及绑定。[参数静态回归](../crates/engine-schema/tests/status.rs)

`Templates` 列出按顺序展开的 `PresetSection`，后者通过 `Kind` 和 `Name` 指定生成节。`Ensure=yes` 允许复用已有节，并校验生成字段一致；已有实体节的 `AutoNameTag` 按上述标量优先级填补缺省值，不参与一致性比较。`Bindings` 列出 `PresetBinding`。`Select=Self` 或 `Select=Tag:标签` 选择宿主或已有该标签的实体模板，`Field` 与 `Value` 将值追加到实体列表字段；`AutoNameTag` 是遵循上述优先级的标量。标签选择在编译展开时完成，未匹配报错；同名模板匹配不受 `AutoNameTag` 影响，因为该开关只控制实体出生标签。`PresetCompat` 通过 `Preset` 和 `Map.参数=旧字段` 映射旧配置，普通 INI 层中同一实体不得同时调用该预设及其兼容字段；结构化默认字段按上述来源优先级处理。`AutoNameTag` 为保留字段，兼容映射不得消费它；映射指向该字段且实体提供了它时报告编译错误。

`Primary` 展开为武器槽。`Shield.Strength` 等旧字段可等价展开为 `StandardShield`，恢复信号的间隔和延迟使用帧。`Interceptor.Range` 作为 `PointDefense` 的 `Range` 参数展开到 `SearchArea.Radius`。`PointDefense`、`ArmoredShield`、`LifeSteal` 和 `ReflectDamage` 的运行与等价展开已有纯 INI 回归。[基础护盾回归](../crates/engine-sim/tests/combat/damage.rs) · [战斗预设](status.md)

实体以 `Locomotor=名称` 引用唯一的移动器，模式由 `Locomotor.Mode` 决定。武器槽以 `SearchArea=名称` 引用范围与形状。`Warhead.Verses` 每项只声明护甲与倍率，例如 `Light(50%)`。采用 `TargetFilter` 编写开火条件。[武器运行回归](../crates/engine-sim/tests/combat/golden_weapons.rs)

### 地形材料与移动

下例为静态编译用例原稿，由 [规则测试](../crates/engine-schema/tests/vector_rules.rs) 直接编译；地表准入和速度另有[运行回归](../crates/engine-sim/tests/movement/movement/ground_v2.rs)。

```ini
[Locomotor:L]
Mode=GroundTrack
Speed=0.5
Surfaces=Ground|Water
SpeedByLand=Road(1.5),Rough(0.5)
TurnRate=42
[TileResource:R]
Capacity=10
Interval=1
LandTypes=Clear,Rough
```

`Surfaces` 决定允许使用的表面，可用 `Ground`、`Water`、`Air`，用 `|` 组合。地面模式缺省 `Ground`，`Flight` 和 `Ballistic` 缺省 `Air`；声明 `Air` 本身不会使地面单位自动离地。地图材料为 `Clear`、`Road`、`Rough`、`Water`、`Beach`、`Rock`、`Cliff`、`Ice`、`Paving`。`SpeedByLand` 的各项是基础 `Speed` 的倍率，可填写 0 至 16；未列出的材料缺省为 1，倍率 0 禁止进入该材料。不同速度表项的声明顺序不影响结果。

单例 `[Pathfinding]` 按 INI 层逐键覆盖，同层重复节或键报错。未填字段使用下表缺省值。步长权重用于搜索选路，移动距离和每帧速度仍由地面移动器决定。附加费用以正交步长为单位。基底为 `1000` 时，`IdleAllyCost=8` 实际增加 `8000`，`EnemyOccupiedCost=20` 增加 `20000`，`CrushableCost=60` 增加 `60000`，`RouteAroundAllyCost=1000` 增加 `1000000`。

| 键 | 缺省值 | 含义 |
| :--- | ---: | :--- |
| `OrthogonalStepCost` | 1000 | 正交步长权重，正整数 |
| `DiagonalStepCost` | 1004 | 对角步长权重，允许范围为正交权重至其两倍。使用 `1000 / 1414` 可按近似几何距离选路 |
| `TargetCellCost` | `true` | 为目标格计入占用和硬阻邻格附加费用 |
| `BlockedGoal` | `Adjacent` | 目标格不可进入时，`Adjacent` 选择可达邻格，`Fail` 结束本次路径请求 |
| `UnreachableGoal` | `Stop` | 目标可进入但不可达时，`Stop` 清除当前目的地，`Project` 在工作预算内投影到可达格 |
| `CornerMode` | `Loose` | 对角穿缝策略。`TerrainOnly` 检查两侧地形，`Strict` 同时检查两侧地形和占用 |
| `PathDelay` | 8 | 自动重寻路冷却的逻辑帧数，`u16`。`0` 允许在调度器下一次处理时重寻路 |
| `MovingAllyCost` | 1 | 前瞻未发现堵链的移动友军 |
| `JammedAllyCost` | 4 | 堵链或较高重规划等级下的移动友军 |
| `RouteAroundAllyCost` | 1000 | 最高重规划等级下的移动友军，以及途中无法及时让开的可让格友军 |
| `EnemyOccupiedCost` | 20 | 可作为绕路代价处理的非友军占格 |
| `CrushableCost` | 60 | 符合碾压条件的非友军占格者 |
| `IdleAllyCost` | 8 | 可让格的静止友军 |
| `BlockedNeighborPenalty` | 4 | 有符合条件的硬阻地面单位邻格时每步追加一次的费用 |
| `JamLookaheadHops` | 10 | 堵链前瞻最大跳数；0 不做前瞻并保守按堵链处理 |
| `ReplanUrgencySteps` | `0,1,2` | 三档重规划次数阈值，首项为 0 且严格递增，例如 `0,2,5` |

步长与占用费用使用 `u32`。占用附加费用须为正，`BlockedNeighborPenalty` 可为 0。前瞻跳数使用 `u16`，重规划阈值各使用 `u8`。累积代价以 `u64` 计算，极端设置达到上限时饱和，并继续按确定顺序选择路径。前瞻、可达性查询和精细搜索受工作预算限制。动态加权只影响选路，实际移动仍检查地形、租赁和接触条件。关闭 `TargetCellCost` 时，仅取消最终格的附加费用，进入条件仍需满足。普通 Move 在侧向不可让且前格合法时，可让闲置友军向前让一格。同一条 Move 最多成功一次，并排除原 Move 的终点。[运行回归](../crates/engine-sim/tests/movement/congestion_pathfinding.rs)

地面布局可在 `[Locomotor:名称]` 或 `[Entity:名称]` 填写 `SubCellSlots=1|3|5`（实际填写其中一个数）。实体显式值优先于模板中静态声明的移动器值，均缺省时为 1；普通实体在 `Status.OverrideLocomotor` 期间沿用原布局。单槽为格中心，三槽为对称三角形，五槽为中心加四个偏移四分之一格的角点。仅同 House 且布局相同的地面实体可共享；不同 House（包括盟友）、不同布局和整格占地不共享。显式 `Footprint=Rect(1,1)` 可使用子槽，蓝图及多格 footprint 按整格处理。槽位对应的 XY 是仿真位置，表现层不得再次叠加偏移；移动预留、出生、死亡、换主、变形、容器和遥移保持位置与占格事务一致。本机纯 INI 行为回归 20/20，包含同形及部分重叠多格变形、四向对角实际坐标一致性；[双平台规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769)已完成，窗口待实测。[纯 INI 用例](../crates/engine-sim/tests/fixtures/subcell-occupancy.ini) · [运行回归](../crates/engine-sim/tests/movement/subcell_occupancy.rs)

单格墙与多格结构通过占格事务更新动态连通。请求原目标格、不可进入时选邻格和可达性投影具有各自的结束条件。按距离选择候选时，搜索避开占格和同阵营的目标认领。碾压资格取决于实际移动器、阵营和接触条件。查询预算耗尽或连接信息未知时保留相应诊断。非排他占格沿用其自身通行语义。[运行回归](../crates/engine-sim/tests/movement/pathfinding_parity/zone.rs) · [参考轨迹及差异](../crates/engine-sim/tests/fixtures/pathfinding_parity/README.md)

#### 通行表面、净空与占地

`[SurfaceSpan:名称]` 在基础地图已有坐标上声明额外表面。`SurfaceId` 使用 `1..65535`，`From` 和 `To` 填写包含边界的 `X,Y` 矩形，`Height` 使用地图高度级，`LandType` 按地材配置。`SurfaceId=0` 表示基础地形。附加表面格总数受基础地图格槽数约束。场景 `[Spawn:名称]` 可指定 `SurfaceId`，缺省为 0。地图指纹覆盖实际装配的表面和连接，场景及逐帧状态保存实际层位。 [静态表面验证](../crates/engine-map/tests/surface_topology.rs) · [沙盒 INI 原稿](../crates/engine-client/scenarios/yr-sandbox/surface-demo-rules.ini)

`[SurfaceLink:名称]` 的 `From` 和 `To` 填写 `X,Y,SurfaceId`，声明一次有向连接。双向桥端写两条反向连接。`EntryDirections` 缺省为 `Any`，也可填写 `E,S,W,N,SE,SW,NW,NE` 的子集。方向按地图坐标定义，`E` 为 X 增大，`S` 为 Y 增大。桥端和隧道使用同一连接数据。显式连接的步长费用为正交基底乘以格网切比雪夫距离，同格换面计一步。地形、地材、净空与占用条件都通过后才可提交切换，搜索状态按格和表面记录，限制入向的连接按实际入向判定。

`Eff_SetSurfaceSpan(名称,是否开放,占用处置)` 在同一事件桶内提交整段通行性。关闭时 `Reject` 在仍有占用时拒绝整桶，`Destroy` 通过既有销毁事务处理该段的占用者和租赁。修复重新开放对应表面格和连接，受影响的 8×8 块及边界连接按需更新。 [纯 INI 事务验收](../crates/engine-sim/tests/topology_and_objects/surface_transactions.rs)

地面移动器的 `NavClearance` 为 `1..255`，缺省 `1`。静态净空以每个表面格 1 字节存储，值为从该格沿 X、Y 正向展开可容纳的最大同地表方形边长，受障碍、孔洞、边界和关闭的内部边限制。水与陆分别形成净空域。A* 使用常数时间查询净空，实际进格同时检查动态占用和移动器的地材配置。 [宽窄航道运行回归](../crates/engine-sim/tests/movement/nav_clearance.rs)

静态实体可用 `Footprint.Surfaces=Ground|Water` 指定占地允许的地表。出生、变形和蓝图落位检查占地的每一格，费用和租赁作为同一事务处理。移动实体沿用其移动器的 `Surfaces` 和 `SpeedByLand`。 [混合地表蓝图回归](../crates/engine-sim/tests/topology_and_objects/blueprint_place_at.rs)

`TileResource.LandTypes` 限制自然生长和向邻格扩散，缺省允许除 `Water`、`Road`、`Paving` 以外的材料。例子只允许 `Clear` 和 `Rough`；需要水面、道路或铺装资源时可显式列出。已配置的正数初始存量仍会保留并可采集。[资源处理](../crates/engine-sim/src/world/tile_resources.rs)

#### 可选寻路权重与通行原语

实体通过 `Threat.Strength` 和 `Threat.Range` 向地图提供威胁强度和切比雪夫半径，二者缺省为零。区域按地图左上界划分为 4×4 格，覆盖范围内各区按 House 的敌我关系累加强度。实体 `ThreatAvoidanceCoefficient` 缺省为零。`[Order:名称]` 的 `Kind=Team` 可设置 `AvoidThreats=yes` 和非零系数，覆盖该小队集结与攻移订单中的单位配置。寻路对正交步长尺度下的威胁代价计费，直线探测与平滑使用同一威胁条件。 [AI 订单配置](skirmish-ai.md) · [实走与逐帧回放原稿](../crates/engine-client/tests/fixtures/ai-threat/)

`[Pathfinding] PassageRules` 按声明顺序处理 `Rule(移动者标签,占用者标签,关系,可见性,决定)`，每个实际占用者使用首条匹配规则。标签可填 `Any`，关系可填 `Self`、`Ally`、`Enemy` 或 `Any`，可见性可填 `Visible`、`Hidden` 或 `Any`，由移动者所属 House 的观测决定。`Block` 拒绝该格，`Cost(n)` 以正交步为单位加入路径代价，`Prospective(n)` 允许考虑可通过已有 `OnContact` 规则处理的占用者。实际移动根据同一地面移动阶段的前态检查硬门控，然后按槽序仲裁暂占。 `CornerMode=Strict` 的地面斜步也检查两个侧格。瞬移与显式表面连接检查目的节点。接触触发后仍按既有事务校验地形和租赁再进入。

`OutsidePlayableTag` 指定允许移动到可玩区外已著地形的实体标签。启用时地图保留原有外部地形，仍检查地材、占位和净空。相机与地图显示使用原可玩边界。规则重载沿用启动地图，改变外部地形装配时需重开场景。独立录像验证按记录的地图指纹选用对应投影。 [外部地形运行回归](../crates/engine-sim/tests/outside_playable.rs)

`FollowingTrailMultiplier` 缺省为 `0`，`1` 为中性，较大的值放大前方同层友军已规划的有向步边代价。采样受 `JamLookaheadHops` 和搜索预算约束，临时表只由当前 worker 请求持有。`CorridorRetry` 缺省为 `no`，启用后失败走廊可在本次请求内排除候选连接并重新查询，回退细搜仍共用剩余预算。

### 有界地格查询与资源写入

以下为[静态编译测试](../crates/engine-schema/tests/cell_query.rs)直接编译的原稿；静态编译不表示窗口、规模或原版兼容性已经实测。

```ini
[TileResource:Ore]
Capacity=100
Interval=5
[TileEffect:Flame]
Duration=10
Interval=2
Signal=Pulse
[Event:Pulse]
Event=OnCustomSignal(Pulse)
Global=yes
[Entity:Plant]
Events=Produce
[Event:Produce]
Event=OnPeriodicTick(15)
Effect=Eff_SearchCells(Self,Nearby,Add)
[Effect:Add]
Op=Eff_AddTileResource(TargetCell,Ore,20)
[Effect:Burn]
Op=Eff_ApplyTileEffect(TargetCell,Flame)
[Effect:BurnActor]
Op=Eff_ApplyTileEffect(Self,Flame)
[CellQuery:Nearby]
Radius=1
Shape=Square
IncludeCenter=no
LandTypes=Clear,Rough
Blocked=No
Occupancy=Empty
ResourceFilter=Absent(Ore)
MaxCandidates=9
MaxTargets=1
Order=DeterministicRandom
Seed=123
```

`Eff_SearchCells(中心,查询名,效果名)` 按查询配置遍历中心附近的候选格，并对每个匹配格执行具名效果。中心可选择有位置的实体或当前 `TargetCell`；没有目标格时以 `TargetCell` 为中心的查询没有结果。子效果的 `TargetCell` 绑定为该命中格，原有实体选择器和来源上下文保留，嵌套查询结束后恢复外层地格。`Eff_ApplyTileEffect` 同时支持实体选择器与 `TargetCell`，后者要求事件或外层查询已提供地格。查询效果引用也参加静态循环检查。

`CellQuery` 的字段均必填：`Radius` 为 0–64；`Shape` 为 `Square` 或 `Circle`，圆形包含满足 `dx²+dy²≤Radius²` 的格；`IncludeCenter` 控制中心格。`LandTypes` 限制地材；`Blocked=Any|Yes|No` 和 `Occupancy=Any|Empty|Occupied` 控制阻挡及实体占格筛选。占格筛选包括地面排他占格和索引中的非排他实体，不含离地的空中实体。`ResourceFilter=Any` 不筛资源，`Empty` 要求格上没有任何资源，`Absent(资源名)` 与 `Present(资源名)` 只检查指定资源。`MaxCandidates` 为 1–65536，限制正方形包围盒的探测次数，包括圆外、被排除的中心及地图外的格；`MaxTargets` 为 1–256，达到后停止。`Order=RowMajor|DeterministicRandom` 和 `Seed` 指定确定性顺序；`RowMajor` 先按 Y 升序，同一行按 X 升序。配置上限截断时返回已命中的格；全局效果工作预算不足时诊断 `EffectWorkLimit` 并拒绝整桶。具体运行验收以本批记录为准。

`Eff_AddTileResource(地格,资源名,数量)` 的数量须为正整数。已有同类资源按 `Capacity` 限幅；首次在格上加入资源时，以当前帧加 `Interval` 作为首次再生到期帧，补充已有格不重设计时。地材和阻挡可通过查询筛选，直接写入要求目标格在地图内。零初始库存不创建活跃条目；采空或扩散耗尽后释放该格条目和配额，可再次创建。同桶采集使用事件前态的已有库存，随后合并新增量并限幅；需要先添后采时应使用显式串联阶段。配额或事件预算不足的具体处理和运行回归以本批验收为准。

地面 `Speed` 以格/帧填写，须大于 0 且至多为 1。编译器检查 `Speed × SpeedByLand` 的每一项不能超过 1 格/帧；例如 `Speed=0.75` 和 `Road(1.5)` 会被拒绝。地面移动器可选 `UphillSpeedFactor`、`DownhillSpeedFactor`，均为严格正数 Q32.32 倍率，缺省 1；依相邻格高度比较选择，不改变地形通行性。非默认坡度倍率须使基础速度与所有可用地材倍率按实际定点次序相乘后仍大于零，否则编译报错；地材倍率为 0 或地表不允许的地材不参与这一检查。运行时合成 `MoveSpeed`、地材和坡度倍率后限制在 0 至 1 格/帧，因而 `DownhillSpeedFactor=1.2` 合法。经典遭遇战和沙盒使用地面上下坡倍率 1 / 1.2；其选定车辆通过 `Status` 和血量条件在生命值不超过一半时应用 `MoveSpeed(0.75)`，不是内核按兵种硬编码。[经典规则](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules/base.ini) · [沙盒规则](../crates/engine-client/scenarios/yr-sandbox/rules/common.ini)。本机纯 INI 坡度运行测试覆盖上下坡、平地、折返、余量和半血；参考坡度倍率的逐帧行为尚未证明一致。极低速度在斜向格角若不足以同时量化两个轴，移动会暂缓，以保持占格一致。地面 `TurnRate` 是整数，每帧单位为一整圈的 1/65536，范围 0 至 32768；缺省 32768 可在一帧完成任意方向的转向，0 不转向。它与向量运动的 `TurnRate` 数值含义不同，见[向量运动参数](projectile-flight.md#向量运动参数)。

地面移动器可配置 `MoveWhileTurningAngle`（角度，0 至 180，缺省 0）、`CornerSpeedFactor`（转弯移动速度倍率，范围大于 0 且不超过 1，缺省 1）和 `CarryOverResidual`（跨格余量结转，缺省 `true`）。偏角不超过阈值时可同时转向和推进；偏角较大时先转向。结转只在后续格可通行且满足转向门控时执行。经典遭遇战中坦克使用 `60 / 0.75 / true`，步兵使用 `180 / 1 / true`；MCV 与轮式采矿车沿用各自配置。纯 INI 运行场景和本专题验证结果见[地面移动验收](../crates/engine-sim/tests/movement/pathfinding_feel.rs)。

静态地形连通域按移动器的实际地表和地材通行能力缓存，初始化时最多预热 8 种模板通行签名；运行时每帧静态冷构建最多扫描 262,144 格。动态结构另以 8×8 块维护局部组件与跨块出口，仅修复受占格变化影响的块。每帧先冻结最多 32 个已到期路径请求，目标投影和认领按顺序处理；独立路径任务从只读世界计算，结果按稳定槽位顺序提交。新增或重试的请求留到后续帧。

长距离请求在粗组件可证明连通时，可优先在粗路径及其邻块范围内运行精细 A*；找不到路径或预算不足时，以该请求剩余的同一工作预算回退全图。走廊内找到的路线不承诺是全图最低代价。静态投影、粗图、精细搜索和等待均有工作限制；结构结果未知不会作为不连通的证据。可持续的无条件查询可跨帧续作，竞争和超龄查询安全回退。上述预算是确定性工作上限，不是帧耗时保证。[寻路验收](../crates/engine-sim/tests/movement/pathfinding_parity.rs)

生产里程碑黄金原稿已通过运行验收。同一套生产费用配置处理门槛扣减和订单退款。[生产奖励夹具](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini) · [M3 玩法门禁](roadmap.md#m3-技能容器挂点生产与数据链)

`CastStep.Input` 可声明 `Entity` 或 `Cell`，`CaptureArea` 引用具名 `SearchArea`。例如黄金 04 使用两次格子选择，先捕获区域内单位，再以 `Eff_Relocate(TargetGroup,TargetCell)` 传送；当前运行约束见[主动技能契约](abilities.md)。[04 原稿](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini)

### 实体来源路线和方向查询

`RouteCycle` 可保留原有 `Resources` 瓦片资源来源，也可使用 `SourceFilter` 与 `SourceSignal` 选择实体来源。实体来源必须挂载一个路线计数器，并在载具自身订阅来源信号；信号的 `Self`、`Target` 是载具，`Source` 是选中的来源实体。计数达到上限后转往 `DepotFilter` 选中的同主终点，到下限后寻找来源。信号与效果由规则决定装载和交付内容，普通矿车继续使用原配置。[运行原稿](../crates/engine-sim/tests/fixtures/route-entity.ini) · [路线回归](../crates/engine-sim/tests/production/route_entity.rs)

`SearchArea.Shape=Cone` 以 `Radius` 和 `CosHalfAngle` 描述正向扇区；`Shape=Line` 以 `Radius` 和 `HalfWidth` 描述前方矩形。两者包含边界，显式瞄准使用实际方向，零方向使用实体朝向。显式瞄准时，直线上共线目标以精确方向和欧氏长度判定；正宽直线对非共线目标按 Q32.32 归一化方向计算，存在定点舍入。[方向查询运行回归](../crates/engine-sim/tests/combat/directional_area.rs)

## 数值序列版本 34

`rules.to_bytes()` 直接编码类型化规则表，所有多字节整数使用小端序。当前 V35 开头为 `56 41 00 23`，接着是 `u32` 标签数及按固定顺序编码的规则表；本批门禁与回放验收以实际运行记录为准。表和列表以 `u32` 数量开头，枚举写显式单字节判别值，可选值先写单字节存在标记。ID 为 `u32`，数值和 Q32.32 定点数为 `i64`。V12 增加状态、状态增删和数值伤害的来源选择器。V13 增加来源侧 `OnPostDealDamage` 与数值治疗 `Eff_Heal`，V14 增加弹头 `SplashShape`。V15 统一表达式输入、编码同步伤害顺序并简化弹头护甲表。V16 编码技能生产费用及队列容量和出口偏移。V17 增加启动条件、同主筛选和计数转移上限。V18 增加施法输入、捕获区域及重定位。V19 增加拓扑、归属与变形原语，并编码队列集结偏移。V20 一次编码队列作用域和并发上限、变形继承标志及多个数据链，并移除未接通的配置。V21 增加目标格蓝图落位、House 胜负写入和标签消失事件。V22 编码瓦片资源、高地倍率、连射、状态期限、概率、开火和跨格事件，并收口未接通的 UI 旧字段。V23 加入自治规则，V24 编码地表与向量运动，V25 增加实体路线、飞行碰撞与方向形状。V26 编码 M4c-1 新增规则字段；V27 增加地面转弯与跨格余量配置。V28 将技能触发编码为 Active 和 Auto 的标志集合，并编码阶段自动搜索区域与原点。V29 增加非排他占格、同格接触、地格放置配置及加权效果；V30 增加地格查询、地格资源效果和归属变更事件；V31 增加寻路配置和上下坡倍率；V32 增加实体与移动器的子格布局。V33 编码步长权重、敌方占用代价、目标处理、角点策略与重寻路冷却。V34 编码导航表面、有向连接、净空、占地地表和表面通行性效果。V35 增加可选的威胁来源与系数、通行规则、可玩边界、轨迹权重和走廊重试。仿真指纹在这些选项关闭时沿用 V34 逻辑编码。非零小队订单通过版本化状态哈希扩展绑定其系数及规则威胁来源。名称和位置保留在独立的符号元数据中。[数值编码](../crates/engine-schema/src/rule_compiler/encode.rs) · [字段语法](abilities.md#自动触发与阶段选点)

下面列出十原语在当前静态格式中的表达入口；它们是数据模型映射，不等于对应运行时能力已完成。

| 原语 | 静态表达 |
| --- | --- |
| 统一实体 | `Entity` 及跨节实体引用 |
| 稀疏组件 | `Components` 枚举列表 |
| 作用域标签 | `Tag` 和实体标签引用 |
| 作用域计数器 | `Counter`、`Scope` 和数值范围 |
| 条件 | `Condition`、`ValueExpr`、条件操作和组合引用 |
| 目标筛选 | `Filter`、`SearchArea`、关系和标签集合 |
| 事件、条件、效果 | `Event`、`Condition`、`Effect`、`Status` 和 `TileEffect` |
| 技能 | `Ability`、多段 `CastStep`、队列及数据链引用 |
| 移动器和指令链 | `Locomotor` 和组件声明，地面模式的 `Speed` 支持大于 0 且至多 1 格/帧的 Q32.32 数值 |
| 数据驱动 UI | `UiButton`、`UiBinding`、UI 槽位和面板 |

## 仿真入口

`compile_ini` 将单份 INI 交给 `compile_layers`。仿真直接读取共用的 `Rules`，并在初始化时报告无法执行的实体、事件、计数器或状态 ID。调用方可从符号表查询 INI 源位置。六份黄金示例均经过静态编译，条件选炮、抛射体和基础护盾另有运行验收。生产、数据链与声明式 UI 的运行支持按路线图推进。[仿真入口](../crates/engine-sim/src/lib.rs) · [黄金示例及证据](atomic-engine-spec.md#4-双层-ini-语法规格与-6-大黄金纯-ini-验证示例)

`[Event:名称]` 的字段为 `Event`、`Condition`、`Effect` 和 `Global`。同步伤害事件还支持 `Order`。同一事件的匹配规则读取同一前态。对同一目标的同名标签同时增删时清除优先，同一计数器的增量先合并再按范围限幅。实际变化按目标和计数器 ID 入队，按广度优先分事件处理。先后依赖通过仿真的显式事件阶段或串联事件表达。后续事件读取已提交的状态。[运行时事件行为](../crates/engine-sim/tests/topology_and_objects/simulation.rs)


同格接触由实体的 `OccupiesCell=no` 与 `Event=OnCellContact` 配置。`Self` 为非排他实体，`Target` 为进入者，`CasterHouse` 为进入者所属方；`Eff_ChooseWeighted` 的 `Choice(权重,效果名)` 引用具名效果。`CellPlacement` 通过周期事件和 `Eff_PlaceEntity` 指定地形、数量上限、候选预算与种子，原稿见[经典规则](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules/extended.ini)。静态编译、运行及规模验收分别以对应测试结果为准。

以下是[静态编译测试](../crates/engine-schema/tests/structured_fields.rs)直接编译的归属变更语法。`OnOwnerChanged` 的 `Self` 为归属发生变化的实体，`PreviousOwner` 和 `NewOwner` 选择该次变化时捕获的旧、新 House；`OwnerHouse` 继续选择事件执行时的当前所属方。其他上下文没有旧、新 House 绑定。运行行为与时序以本批验收记录为准。

```ini
[Tag:Passive]
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=0
[Entity:E]
Events=Changed
[Event:Changed]
Event=OnOwnerChanged
Condition=Cond_HasTag(PreviousOwner,Passive,true)
Effect=Eff_AddCounter(NewOwner,Money,1)
```
