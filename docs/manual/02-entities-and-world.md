# 02 · 泛对象、组件、作用域、拓扑与地图实体

VERA Atomic 不按建筑、步兵、载具、战机、抛射体或地形物硬切继承树：所有战场对象统一为 `EntityHandle` 与按需稀疏组件。

---

## 1. `[Entity:名称]` 与组件模型

### 最小可编译示例

```ini
[Entity:TargetVehicle]
Vitality.MaxHP=400
Vitality.Armor=HeavyArmor
Tags=SandboxTarget
```

> 直接声明所需字段：引擎依据实际配置启用能力，无需填写 `Components=`。透明度由客户端 `visuals.ini` 的 `[Visual:名称]` 中 `Alpha` 指定；待落位蓝图默认半透明（配置 `PendingBlueprint=Hide` 时隐身并由放置光标渲染跟随虚影，见 [06 · 视觉配置、音频与 UI](06-visuals-audio-ui.md)）。

### 完整字段表

| 字段 | 类型 / 值域 | 缺省值 | 说明 |
| :--- | :--- | :--- | :--- |
| `AutoNameTag` | `yes \| no` | `yes`（受 `[EntityDefaults]` 控制） | 是否在出生时自动获得同名标签；实体同名标签始终在编译器注册，显式声明同名 `[Tag:名称]` 报错 |
| `Tags` | `Tag` 列表 | 空 | 出生初始挂载标签（不允许重复） |
| `Vitality.MaxHP` | 非负整数 | 无（无 `Vitality` 组件时不可受伤） | 最大生命值 |
| `Vitality.Armor` | `Armor` 名 | 无 | 引用 `[Armor:名称]` |
| `Vision.Radius` | 整数 `0..64` | `0` | 启用 `[FogOfWar]` 时每逻辑帧提供的迷雾实时视野半径（格） |
| `Locomotor` | `Locomotor` 名 | 无 | 唯一移动器引用（见 [03 · 移动、寻路与桥梁](03-movement-and-map.md)） |
| `SubCellSlots` | `1 \| 3 \| 5` | `1` | 实体独立声明共享容量，静止部署态也适用。共享子格禁止多格占地、蓝图和整格弯道，包括状态覆写 |
| `OccupiesCell` | `yes \| no` | `yes` | `no` 表示非排他占格实体（工具箱、地雷等），不参与排他阻挡，通过 `OnCellContact` 交互 |
| `Footprint` | `Rect(w,h)` / `Offset(x,y)` 列表 | 单格 `(0,0)` | 静态多格占地；`Offset` 坐标 `-64..64`，`Rect` 最大 `65` 且总格数 ≤ 256，必须含 `Offset(0,0)` |
| `Footprint.Surfaces` | `Ground \| Water` 组合 | `Ground` | 多格或静态占位允许的地表 |
| `Blueprint` | `yes \| no` | 否 | 设为 `yes` 时须同时提供 `Footprint`；出生为待落位蓝图（默认半透明，客户端可配 `PendingBlueprint=Hide` 配合光标虚影预览），经 `Eff_PlaceBlueprint` / `Eff_PlaceBlueprintAt` 确认落地 |
| `Container.Capacity` | `1..256` | 无 | 声明离散离图容器容量（运兵车、可驻军建筑、机场等） |
| `Attachment.Offset` | `Offset3(x,y,z)` | 无 | 在图挂点相对宿主的局部 Q32.32 偏移，每轴 `-64..64` |
| `Collider.Height` | Q32.32 `0..1024` | `0` | 被 `BlockedByTags` 弹道/飞行扫掠检查时从占地格地面起算的碰撞柱体高度 |
| `Events` | `Event` 列表 | 空 | 挂载规则事件 |
| `Statuses` | `Status` 列表 | 空 | 出生即挂载的状态 |
| `Counters` | `Counter` 列表 | 空 | 出生即挂载的实体作用域计数器 |
| `Abilities` | `Ability` 列表 | 空 | 唯一的技能挂载列表；自动能力按声明顺序选择，不允许重复挂载同一能力 |
| `UiBindings` | `UiBinding` 列表 | 空 | 绑定实体计数器到 UI 槽 |
| `Threat.Strength` / `Threat.Range` | 整数 | `0` / `0` | 向 4×4 威胁图贡献强度与切比雪夫半径 |
| `ThreatAvoidanceCoefficient` | `u32` | `0` | 非 0 时该实体寻路会按系数规避敌对威胁区 |
| `Visibility.*` | `HiddenTag` / `DetectorTag` / `DetectorArea` | 无 | 隐形与反隐探测（见 [04 · 战斗、伤害、状态与 ECA](04-combat-and-status.md)） |
| `RouteCycle.*` | 复合字段 | 无 | 采集/补给循环路线（见 [05 · 泛技能、生产、经济与 AI](05-abilities-and-econ.md)） |

### 全局默认开关 `[EntityDefaults]`

```ini
[EntityDefaults]
AutoNameTag=no
```

当多层规则展开时，`AutoNameTag` 按 **实体显式键 → `@Preset` → `[EntityDefaults]` → 默认 `yes`** 决定。即使关闭 `AutoNameTag`，仍可通过 `Tags=名称` 手动挂载同名标签。

---

## 2. 作用域标签 `[Tag]` 与计数器 `[Counter]`

### `[Tag:名称]`
无必填字段，用于声明可被 `Entity`、`Filter`、事件与条件引用的全局唯一标签。运行时支持 **5 级作用域**：`Entity`（`Self`/`Target`）、`House`（`OwnerHouse`/`CasterHouse`）、`Ally`（`OwnerAlliance`）、`Side`（`OwnerSide`）与 `Global`。
- 同一事件桶内对同一目标同一标签同时增删时，**清除优先**。

### `[Counter:名称]`
所有字段均必填：

```ini
[Counter:ShieldCharge]
Scope=Entity
Min=0
Max=300
Initial=300
```

| 字段 | 值域 | 说明 |
| :--- | :--- | :--- |
| `Scope` | `Entity \| House \| Ally \| Global` | 状态持有作用域；`Ability.Cost` 仅支持 `House` 或 `Entity` |
| `Min` / `Max` | `i64`（`Min <= Max`） | 闭区间上下限 |
| `Initial` | `i64`（须在 `[Min, Max]` 内） | 初始值 |

- 同桶对同一目标同一计数器的增量先合并求和再按 `[Min, Max]` 限幅；只有数值**实际发生变化**时才派发 `OnCounterChanged(计数器)`（事件主体为被修改的作用域，因此只有 `Entity` 计数器能触发实体模板订阅与 `Self`）。

---

## 3. 容器、在图挂点、变形与归属

| 机制 | 行为契约与核心效果器 |
| :--- | :--- |
| **离散容器 `Container`** | `Eff_EnterContainer(成员,宿主)` 释放地面占位并移出地图与帧快照；`Eff_ExitContainer(成员)` 预检宿主周边空格释放。成功进出分别派发 `OnEnterContainer` / `OnExitContainer`（`Self`/`Target` 为成员，`Source` 为宿主）。 |
| **在图挂点 `Attachment`** | `Eff_AttachEntity(部件,宿主)` 释放独立占位但**保留地图空间索引与受击资格**，按宿主朝向旋转 `Attachment.Offset`；若移动会导致部件出图则宿主停止。`Eff_DetachEntity(部件)` 释放至邻近空格。当前限一层父子关系；宿主销毁会一并清理直接成员与挂点部件。 |
| **蓝图落位 `Blueprint`** | `Eff_PlaceBlueprint(Self)` 或 `Eff_PlaceBlueprintAt(Self,TargetCell)` 在提交前原子校验整块 `Footprint` 与 `Footprint.Surfaces`，通过后落位并扣除相关费用。 |
| **实体变形 `TransformEntity`** | `Eff_TransformEntity(角色,新模板[,Inherit=HealthRatio][,Offset=dx,dy])` 在地面表面 0 上替换为新代际实体。`Offset` 为相对原格的有符号整数格偏移（每轴 `-511..=511`），省略时取 `0,0`。偏移后的格重新校验地形、足迹与占格，失败时保留原实体与移动。成功变形会释放原实体未完成生产订单。 |
| **归属控制** | `Eff_RecordOwner(目标)`、`Eff_TransferOwner(目标,新主)`、`Eff_RestoreOwner(目标)` 按事务提交，同时派发 `OnOwnerChanged`（`PreviousOwner` 与 `NewOwner` 仅在此事件上下文有效）。易主将待处理订单与技能退还给原付款方。 |

> 拓扑操作共用每帧 **65,536** 单位工作预算与每桶最多 **4,096** 条限制；同桶冲突或超限触发 `TopologyWorkLimit` 并回滚整桶。

---

## 4. 瓦片资源、地格查询、箱子与场景装配

### `[TileResource:名称]`（大面积再生矿石）

```ini
[TileResource:Ore]
Capacity=100
Interval=150
Growth=10
Spread=1
LandTypes=Clear,Rough
Cells=Cell(129,114,80),Cell(130,114,80)
Pulse=HarvestOrePulse
```

| 字段 | 类型 / 范围 | 缺省值 | 说明 |
| :--- | :--- | :--- | :--- |
| `Capacity` | 正 `i64` | 必填 | 单格最大库存 |
| `Interval` | 正 `u64`（帧） | 必填 | 再生/扩散/脉冲周期 |
| `Growth` | 非负 `i64` | `0` | 每次到期补充库存 |
| `Spread` | 非负 `i64` | `0` | 每次到期向合法空邻格转移的库存 |
| `LandTypes` | 地材列表 | 除 `Water`、`Road`、`Paving` 外的全部地材 | 允许生长与扩散的地形材料 |
| `Cells` | `Cell(x,y,初始量)` 列表 | 空 | 最多 20,000 格，不重复，初始量 `0..=Capacity` |
| `Pulse` | `Event` 名 | 无 | 到期向占用该格地面实体派发的 `OnCustomSignal` |

### `[CellQuery:名称]` 与 `[CellPlacement:名称]`

- `[CellQuery:名称]` 全字段必填，配合 `Eff_SearchCells(中心,查询名,效果名)` 搜索候选格并逐格触发子效果（`TargetCell` 绑定命中格）：
  - `Radius`（`0..64`）、`Shape`（`Square | Circle`）、`IncludeCenter`（`yes | no`）、`LandTypes`、`Blocked`（`Any | Yes | No`）、`Occupancy`（`Any | Empty | Occupied`）、`ResourceFilter`（`Any | Empty | Absent(名) | Present(名)`）、`MaxCandidates`（`1..65536`）、`MaxTargets`（`1..256`）、`Order`（`RowMajor | DeterministicRandom`）、`Seed`。
- `[CellPlacement:名称]` 全字段必填，配合 `Eff_PlaceEntity(配置名)` 按预算随机或按序在图投放实体（如随机空投箱子）：
  - `Template`、`House`（`0..31`）、`LandTypes`、`CountTag`（须存在于 `Template` 上）、`MaxExisting`（`0..20000`，为 `0` 时停止生成）、`MaxCandidates`（`1..65536`）、`Order`（`RowMajor | DeterministicRandom`）、`Seed`。
- 随机加权：`Eff_ChooseWeighted(种子, Choice(权重1,效果1), Choice(权重2,效果2), ...)`（最多 256 项，权重总和为正 `u64`）。

### 场景文件 `scene.ini` 格式

```ini
[House:0]
Side=0
Alliance=0
[House:1]
Side=1
Alliance=1

[Spawn:RetailAMCV]
Template=AMCV
House=0
Cell=84,52
SurfaceId=0
```

- **阵营与玩家**：支持至多 32 个 `[House:0..31]`，设置 `Side` 与 `Alliance`。
- **初始实体**：`[Spawn:名称]` 声明 `Template`、`House`、`Cell=x,y` 与可选 `SurfaceId`（缺省 `0`）。
- **`.map` 映射段**（可选，用于把 `.map` 原生覆盖物/地形物/建筑实体化）：
  - `[Retail]`：`OreResource` / `GemResource` / `OreAmount` / `GemAmount`。
  - `[RetailCrate:原名]`：`Template`、`House`、`Surface=Land|Water`。
  - `[RetailWall:原名]`、`[RetailTerrain:原名]`、`[RetailStructure:原名]`、`[RetailOwner:原名]`；建筑占地和玩法字段须在 Atomic 规则 INI 中显式配置。

油井占地与捕获收入可由 Atomic INI 显式配置。只读参考 `vera-mod-base: src/rules/art_data.rs` 的 Foundation 解析、`src/app/input/entity_pick.rs` 的建筑占地拾取与 `src/app/presentation/instances/units.rs` 的占地相关深度处理。自动回归检查 2×2 占地、捕获收入、旧地图字段不覆盖规则以及回放。

## 5. 战争迷雾和雷达条件

在 Atomic 规则 INI 中最多声明一个 `[FogOfWar]`。场景最多有 32 个 House，启用格网迷雾需要有界地图。

| 字段 | 默认 | 用途 |
| :--- | :--- | :--- |
| `Enabled` | `no` | 设为 `yes` 启用格网视野、按格探索和敌方可见性限制 |
| `Mode` | `ShroudAndFog` | 可选 `ShroudAndFog`、`ShroudOnly` 和 `FogOnly`。三种模式使用相同的敌方实时视野限制，并各自定义地形遮罩的显示方式 |
| `ShareAllianceVision` | `yes` | 合并当前盟友的探索和实时视野。同盟改变后按当前成员计算，各自保留自己的探索记录 |
| `RadarCondition` | 无 | 引用一个能在 House 上下文求值的 `[Condition:名称]`。缺省时雷达权限开启，可用 `Cond_OwnerHasEntityWithTag` 和房主计数器比较组合建筑存亡与电力 |

`[Entity:名称]` 可填写 `Vision.Radius`。半径范围为 `0..64` 格，默认 `0` 表示该模板不产生视野。地图上的视野来源以所在格为中心覆盖整数圆盘。移动、归属变化和进出容器会更新贡献。多个来源重叠时，最后一个有效来源离开后才结束实时视野。

`Eff_RevealArea` 可永久探索或限时提供实时视野。`Eff_ShroudArea` 可按施法方与其他 House 的关系重盖探索。同一事件桶同时提交两种效果时，先重盖再揭幕。重盖影响探索记录，活动视野仍提供观测。临时来源到期后，已有的探索记录可继续保留地形轮廓。敌方超出实时视野时，实体、弹体、计量条和配套提示会从该观察方的实时快照中移除。 [区域视野原语](04-combat-and-status.md#effectop-全部效果原语)
