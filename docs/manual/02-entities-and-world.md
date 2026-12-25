# 单位、建筑与地图

从外部启动器加载旧图或预转换的原生场景，见[地图转换与排错](../reference/cncnet-and-testing.md#map-conversion)。预置静态物可在原图标明的位置保留阻挡基底。普通单位移动、动态建造和部署仍需通过地表与租约校验。

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

步兵、载具、建筑、飞行器和地形物都可以用 `[Entity:名称]` 定义。本页介绍如何设置对象的属性、占地、归属与视野。

<a id="mixed-tiles"></a>

## 同一地图使用多套地块

**统一战区（Theater）**。一张地图共用同一套逻辑地格和通行规则。`TileSet` 选择地块集合，`Profile` 指定素材查找规则，`Biome` 决定区域外观。集合可以复用同一个素材预设，例如 `Garden` 和 `Temperate` 都引用 `TEMPERATE`。原版的温带、雪地、城市、新城市、沙漠和月球是随包提供的素材预设，作者可以另外注册集合。导入旧图时，原图的 Theater 只提供缺省外观。

**可执行样例** · 先看包内的[地块表](../../crates/engine-client/scenarios/skirmish-pack/tiles.ini)和[混排图](../../crates/engine-client/scenarios/skirmish-pack/examples/mixed.amap)。地图沿 X 方向每五格换一套外观。坐标 (5,9) 用沙漠道路，按 Road 通行，位于雪地区域。(14,5) 的油井跨越区域边界，整栋显式使用雪地外观。坐标 (22,6) 示范自定义集合复用另一套色板。该图用于小范围验证，启动器是否列出自定义文件由外部客户端决定。

```powershell
$pack = 'crates/engine-client/scenarios/skirmish-pack'
./target/debug/vera-yr map --input "$pack/examples/mixed.amap" --assets $env:VERA_ASSET_ROOT --pack $pack --output target/maps
```

使用[地图转换与排错](../reference/cncnet-and-testing.md#map-conversion)中的构建与启动步骤。地图文本用 UTF-8，坐标按逻辑格 X,Y 书写，矩形按左上格 X,Y、宽、高书写。

### 地块注册与铺设

| 声明位置 | 用法 |
| --- | --- |
| 包根 `tiles.ini` 的 `[TileSet:集合]` | `Profile` 引用 `visuals.ini` 中的 AssetProfile，`Palette` 指定 PAL。`Tile.名称` 直接填 TMP 文件名。自制素材放在包内 `assets/`，优先于安装档案。未铺设的素材无需解码 |
| 同文件 `[Tile:集合.名称]` | 用 `Image` 指定 TMP。与简写二选一。`Number` 为集合内唯一的 0–65535 编号，省略时以限定名派生稳定种子。`Variants` 默认 yes。可指定 `LandType` 和独立的 `Shadow` 引用，后者匹配视觉配置中 TerrainShadow 的 TileIndex，范围 0–65534 |
| 地图 `[AtomicMap]` | `Size` 为宽、高，各 1–512，原点 (0,0)。`Default` 指向单格 TMP，决定默认铺地和缺省对象外观。`Start.0` 至 `Start.31` 分别指定不重复的开局格 |
| `[Fill:区名]` | `Rect` 和 `Tile` 批量铺单格素材。多格素材须指定从 0 起的 `Subtile`。区块间不能重叠 |
| `[Paint:X,Y]` | `Tile` 优先于 Fill。省略 `Subtile` 时以该格为原点展开整个 TMP，跳过空子块。重叠、越界、空子块或缺素材会中止转换 |
| `[Biome:区名]` | `Rect` 和 `TileSet` 只决定对象的区域外观，区域之间不可重叠。实战包使用 `SelectedProfile=Auto` |
| `[Appearance]` 或 Paint 的 `Appearance` | 前者以 X,Y 为键，后者沿用 Paint 原点。值为集合名，优先于区域和地图默认外观。同一锚点不能重复声明 |
| `[Overlays]` | [可运行地图样例](../../crates/engine-client/scenarios/skirmish-pack/examples/ecology.amap)以 X,Y 为键，引用包内 `RetailWall` 或 `RetailCrate` 的原名。墙可附逗号和零基损伤段，省略为完好，实际段必须小于 `DamageLevels`。箱子不接受损伤段。与 `[Resources]` 共享格位，重复即报错 |
| `[Terrain]`、`[Structures]`、`[Resources]` | 原生图以 X,Y 为键，引用遭遇战包已映射的地形对象、中立建筑或资源。资源值还须附逗号与 1–12 的数量。沿用初始场景的落位校验 |

Fill 与 Paint 可用 `Height` 设置绝对高度，`LandType` 覆盖集合默认值。缺省地表来自 TMP 地形码。支持 Clear、Road、Rough、Water、Beach、Rock、Cliff、Ice、Paving。水色随素材，通行随逻辑地格。改变区域不会改变通行资格。

### 过渡与旧图地图层

详细地块声明的 `Group` 指定地貌组，`Connect` 为额外相连的组名，按当前地块一侧判定。不同集合可共用组名。上、右、下、左分别对应 Y−1、X+1、Y+1、X−1，与当前组不连通的方向累加 1、2、4、8。地图外侧不计入。用 `Transition.掩码` 指向另一具名地块，掩码为 1–15。过渡需存在相同子块且坡码一致，不重新推导地表。缺映射会报告数量并保留原图。手铺用 `Transition=Manual`。可直接核对[纯 INI 回归原稿](../../crates/engine-client/src/bin/vera-yr/maps/paint/tests.rs)。

给旧图改外观时，在包根 `maps/` 下建立以原图 SHA-256 小写十六进制摘要命名的 `.ini`，摘要见转换报告。地图层只写 Fill、Paint、Biome 或 Appearance。用 `VisualOnly=yes` 的 Paint 或 Fill 保留原地格，坡码必须吻合，不能同时指定高度或地表。重铺逻辑地格时缺省保留旧图高度和已有阻挡。旧图未覆盖的邻格沿用导入结果，不自动推测具名组。修改底图后须核对坐标并以新摘要绑定。旧图与地图层均不会被写回。

## 对象属性

### 生命值和护甲

- `Vitality.MaxHP` 指定最大生命值。没有生命值的对象不会受到伤害。
- `Vitality.Armor` 引用一种[护甲](04-combat-and-status.md#护甲和弹头)。下例中的单位有 400 点生命值，并带有 `SandboxTarget` 标签。
- 要让该单位出现在地图上，还需要在 [场景](#初始单位) 中放置它。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Armor:HeavyArmor]

[Tag:SandboxTarget]

[Entity:TargetVehicle]
Vitality.MaxHP=400         ; 整数，生命值
Vitality.Armor=HeavyArmor  ; 护甲名称
Tags=SandboxTarget         ; 标签列表
```

### 单位和建筑可用的设置

| 字段 | 类型 / 值域 | 缺省值 | 说明 |
| :--- | :--- | :--- | :--- |
| `ProductionRequiresPlacement` | `yes \| no` | `no` | 仅蓝图可启用。待放期间不能发起队列生产，也不接受共享队列派工。放置自身等非队列技能独立判定。 |
| `ProductionLimit` | 非零整数，绝对值 ≤ 20000 | 不限制 | 每位玩家按模板共享上限，所有工厂、直接施法和队列均预留剩余产物，取消释放未完成名额。正数统计当前持有（含蓝图及场景生成），易主或变形转移名额。负数按绝对值限制累计成功生产，实际生成才转为历史占用，损毁、易主、变形不返还，场景生成不消耗历史名额。 |
| `AutoNameTag` | `yes \| no` | `yes`（受 `[EntityDefaults]` 控制） | 是否在出生时自动获得同名标签；实体同名标签始终在编译器注册，显式声明同名 `[Tag:名称]` 报错 |
| `Tags` | `Tag` 列表 | 空 | 出生初始挂载标签（不允许重复） |
| `Vitality.MaxHP` | 非负整数 | 无（无 `Vitality` 组件时不可受伤） | 最大生命值 |
| `Vitality.Armor` | `Armor` 名 | 无 | 引用 `[Armor:名称]` |
| `Vision.Radius` | 整数 `0..64` | `0` | 启用 `[FogOfWar]` 时每逻辑帧提供的迷雾实时视野半径（格） |
| `Locomotor` | `Locomotor` 名 | 无 | 唯一移动器引用（见 [移动、寻路与桥梁](03-movement-and-map.md)） |
| `SubCellSlots` | `1 \| 3 \| 5` | `1` | 实体独立声明共享容量，静止部署态也适用。共享子格禁止多格占地、蓝图和整格弯道，包括状态覆写 |
| `OccupiesCell` | `yes \| no` | `yes` | `no` 表示非排他占格实体（工具箱、地雷等），不参与排他阻挡，通过 `OnCellContact` 交互 |
| `Footprint` | `Rect(w,h)` / `Offset(x,y)` 列表 | 单格 `(0,0)` | 静态多格占地；`Offset` 坐标 `-64..64`，`Rect` 最大 `65` 且总格数 ≤ 256，必须含 `Offset(0,0)` |
| `Footprint.Surfaces` | `Ground \| Water` 组合 | `Ground` | 多格或静态占位允许的地表 |
| `Footprint.Adjacent` | `Ground \| Water` 组合 | 未设置 | 实际占格的八邻域外环至少需有一格满足该地表（例如船厂 `Ground` 要求临岸），预览、直接命令与落位共用此检查 |
| `Blueprint` | `yes \| no` | 否 | 设为 `yes` 时须同时提供 `Footprint`；出生为待落位蓝图（默认半透明，客户端可配 `PendingBlueprint=Hide` 配合光标虚影预览），经 `Eff_PlaceBlueprint` / `Eff_PlaceBlueprintAt` 确认落地 |
| `Container.Capacity` | `1..256` | 无 | 声明离图容器的总容量 |
| `CargoSize` | `1..256` | 1 | 乘员装载时占用的容量，默认按此值计量。`Container.CountBySize=no` 按人数计量，单体尺寸检查仍生效 |
| `Container.SizeLimit` | `1..256` | 无 | 需要 `Container.Capacity`。设置后额外限制单体尺寸，省略时只检查剩余容量 |
| `ExitSurfaces` | 地表集合 | 不额外限制 | 生产者对出口候选的限制，与产物自身通行资格同时生效。船厂使用 `Water`，两栖产物也只能从水域出港 |
| `Attachment.Offset` | `Offset3(x,y,z)` | 无 | 在图挂点相对宿主的局部 Q32.32 偏移，每轴 `-64..64` |
| `Attachment.Foreign` | 布尔值 | `no` | 宿主带外吊位时允许异主挂接子体（寄生关系）；无外吊位宿主沿用异主挂接资格。需同时声明 `Attachment.Offset` |
| `Attachment.Exclusive` | 布尔值 | `no` | 宿主同时最多接受一个挂点子体 |
| `Collider.Height` | Q32.32 `0..1024` | `0` | 被 `BlockedByTags` 弹道/飞行扫掠检查时从占地格地面起算的碰撞柱体高度 |
| `Events` | `Event` 列表 | 空 | 挂载规则事件 |
| `Statuses` | `Status` 列表 | 空 | 出生即挂载的状态 |
| `Counters` | `Counter` 列表 | 空 | 出生即挂载的实体作用域计数器 |
| `Abilities` | `Ability` 列表 | 空 | 唯一的技能挂载列表；自动能力按声明顺序选择，不允许重复挂载同一能力 |
| `UiBindings` | `UiBinding` 列表 | 空 | 绑定实体计数器到 UI 槽 |
| `Threat.Strength` / `Threat.Range` | 整数 | `0` / `0` | 向 4×4 威胁图贡献强度与切比雪夫半径 |
| `ThreatAvoidanceCoefficient` | `u32` | `0` | 非 0 时该实体寻路会按系数规避敌对威胁区 |
| `Visibility.*` | `HiddenTag` / `DetectorTag` / `DetectorArea` | 无 | 隐形与反隐探测（见 [战斗、伤害、状态与 ECA](04-combat-and-status.md)） |
| `RouteCycle.*` | 复合字段 | 无 | 采集/补给循环路线（见 [泛技能、生产、经济与 AI](05-abilities-and-econ.md)） |

### 自动添加同名标签

- 默认情况下，`[Entity:Scout]` 会为新建的单位添加名为 `Scout` 的标签。用 `AutoNameTag=no` 可以关闭此行为。
- 单位上显式填写的值优先于预设，其次才是 `[EntityDefaults]`。
- 即使关闭自动添加，也可以在 `Tags` 中手动填写同名标签。请勿再声明同名的 `[Tag:Scout]`。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[EntityDefaults]
AutoNameTag=no  ; 布尔值，默认 yes
```

`OccupiesCell=no` 仅取消排他占格。多格实体和蓝图仍逐格检查地表与边界，水面对象须显式允许 `Footprint.Surfaces=Water`；需要临岸的建筑同时声明 `Footprint.Adjacent=Ground`。待放蓝图在生产者处仅保存临时锚点，原地落位与指定位置落位都要重新检查完整地基、邻岸和基地距离。

## 标签与计数器

### 标签

- 在 `[Tag:名称]` 中声明标签即可，不需要额外的键。标签可用于[筛选对象](04-combat-and-status.md#搜索目标)或判断事件条件。
- 标签可以属于单位、玩家、同盟、阵营或全局。分别用 `Self` 或 `Target`、`OwnerHouse`、`OwnerAlliance`、`OwnerSide` 和 `Global` 指定。
- 同一批效果对同一个对象同时添加和移除同一标签时，移除优先。

### 计数器

- 计数器保存一个有上下限的整数。下例为每个持有该计数器的单位分别保存护盾余量。
- 将 `ShieldCharge` 加入单位的 `Counters` 列表。玩家、同盟和全局计数器无需挂在单位上。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Counter:ShieldCharge]
Scope=Entity           ; Entity、House、Ally 或 Global
Min=0                  ; 整数，最小值
Max=300                ; 整数，最大值
Initial=300            ; 整数，初始值

[Entity:Guard]
Counters=ShieldCharge  ; 计数器列表
```

| 字段 | 值域 | 说明 |
| :--- | :--- | :--- |
| `Scope` | `Entity \| House \| Ally \| Global` | 状态持有作用域；`Ability.Cost` 仅支持 `House` 或 `Entity` |
| `Min` / `Max` | `i64`（`Min <= Max`） | 闭区间上下限 |
| `Initial` | `i64`（须在 `[Min, Max]` 内） | 初始值 |

- 同桶对同一目标同一计数器的增量先合并求和再按 `[Min, Max]` 限幅；只有数值**实际发生变化**时才派发 `OnCounterChanged(计数器)`（事件主体为被修改的作用域，因此只有 `Entity` 计数器能触发实体模板订阅与 `Self`）。

## 运输、挂点和变形

- 如需让乘员进入载具后从地图上消失，请在载具上指定 `Container.Capacity`。
- 如需让部件随宿主转动且仍可单独受击，请在部件上指定 `Attachment.Offset`。两种关系都只支持一层。
- 使用 `Blueprint=yes` 可以让建筑在建造完毕后等待玩家选择位置。`Footprint` 指定实际占地。预览图由[建筑外观](06-visuals-audio-ui.md#建筑主体地基与状态槽)控制。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Entity:Transport]
Container.Capacity=5              ; 容量单位总数

[Entity:Component]
Attachment.Offset=Offset3(0,0,1)  ; 前、侧、高，单位为格

[Entity:Outpost]
Blueprint=yes                     ; 布尔值，默认 no
Footprint=Rect(2,2)               ; 宽、高，单位为格
```

| 机制 | 行为契约与核心效果器 |
| :--- | :--- |
| **离散容器 `Container`** | `Eff_EnterContainer(成员,宿主)` 释放地面占位并移出地图与帧快照；`Eff_ExitContainer(成员)` 在宿主所在承载面按乘员的地表资格、净空和占位检查相邻落点。全部失败时保留乘员。成功进出分别派发 `OnEnterContainer` / `OnExitContainer`（`Self`/`Target` 为成员，`Source` 为宿主）。 |
| **容器条件** | `Cond_HasContents(宿主)` 检查是否已有乘员。`Cond_CanEnterContainer(成员,宿主)` 检查当前空间关系、同一地面承载面、尺寸和可用容量。阵营、标签和距离由目标筛选器及技能另行限定。查询不预占，提交仍须通过同桶容量仲裁。 |
| **空间层条件** | `Cond_OnLayer(实体,Ground)` 读取实际空间层，可选 `Ground`、`Air`、`Subterranean`。无空间位姿时不成立。实战绑定见 [登乘与卸载](../../crates/engine-client/scenarios/skirmish-pack/rules/passengers.ini)。 |
| **在图挂点 `Attachment`** | `Eff_AttachEntity(部件,宿主)` 释放独立占位但**保留地图空间索引与受击资格**，按宿主朝向旋转 `Attachment.Offset`；若移动会导致部件出图则宿主停止。`Eff_DetachEntity(部件)` 释放至邻近空格。当前限一层父子关系；宿主销毁会一并清理直接成员与挂点部件，宿主 `OnDeath` 事件可先用 `Eff_VisitAttachments` 解除子体再让宿主销毁（无出口时子体随宿主销毁）。挂接期间子体不能申请主动技能，所属不变。外吊位宿主默认要求子体同属，`Attachment.Foreign=yes` 放行他方子体；无外吊位宿主沿用他方挂接资格。宿主 `Attachment.Exclusive=yes` 拒绝第二个子体。 |
| **蓝图落位 `Blueprint`** | `Eff_PlaceBlueprint(Self)` 或 `Eff_PlaceBlueprintAt(Self,TargetCell)` 在提交前原子校验整块 `Footprint` 与 `Footprint.Surfaces`，通过后落位并扣除相关费用。 |
| **容器成员选择** | `Eff_VisitContents(宿主,效果名)` 在同一前态枚举该代际宿主的实际乘员，按现有舱位顺序绑定 `Target`，不含挂点。成员不在空间索引中，相对距离为零。枚举计入效果预算，静态环及嵌套上限与区域搜索一致。可向乘员逐一发送延迟信号，由下一帧各自申请下车，避免同桶出口互相阻塞。参见[双宿主与释放用例](../../crates/engine-sim/tests/production/gather/passengers.rs)。 |
| **实体变形 `TransformEntity`** | `Eff_TransformEntity(角色,新模板[,Inherit=HealthRatio][,Offset=dx,dy])` 在地面表面 0 上替换为新代际实体。`Offset` 为相对原格的有符号整数格偏移（每轴 `-511..=511`），省略时取 `0,0`。偏移后的格重新校验地形、足迹与占格，失败时保留原实体与移动。成功变形会释放原实体未完成生产订单，目标为蓝图时直接落位。使用 `Inherit=Contents` 或 `Inherit=HealthRatio\|Contents` 可原样携带容器乘员，保留计时和身份，不会再派发进入事件。容量不足、未声明继承但有乘员或另有附着物时拒绝整个变形。 |
| **归属控制** | `Eff_RecordOwner(目标)`、`Eff_TransferOwner(目标,新主)`、`Eff_RestoreOwner(目标)` 按事务提交，同时派发 `OnOwnerChanged`（`PreviousOwner` 与 `NewOwner` 仅在此事件上下文有效）。易主将待处理订单与技能退还给原付款方。 |

> 拓扑操作共用每帧 **65,536** 单位工作预算与每桶最多 **4,096** 条限制；同桶冲突或超限触发 `TopologyWorkLimit` 并回滚整桶。

### 宿主射击与离场

[实战规则](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini)用 `Container.FireFromHost=yes` 提供宿主的射击原点。默认乘员独立开火。`Container.AlternateFire=yes` 按容器成员顺序轮射，成功提交后推进。`Container.RangeBonus` 接受 0–64 格，`Container.FireBlockedBy` 指向宿主上的状态，激活时阻止乘员射击。三项均要求开启宿主射击。装卸事件仍由原有技能和效果处理。

`Eff_ExitContainer(Self,Blocked=Stay)` 可在宿主销毁时按可用落点部分撤离，没找到位置的成员不触发下车事件，仍由容器生命周期处理。省略选项走严格提交。民房所有权通过记录与归还效果处理，离场判定以最后一位乘员为准。

### 实物支持的资金

[仓储预设](../../crates/engine-client/scenarios/skirmish-pack/rules/profiles/storage.ini)在阵营计数器上定义 `Reserve.Stores` 仓库标签和 `Reserve.Capacity` 单仓总份数。每个 `Reserve.Items` 条目按 `Stock(实体库存,单价,载荷计数器,…)` 声明。不同矿种共享容量，只有实际入库的货物计入可用资金。`Reserve.Overflow` 默认为 `Retain`，可改为 `Discard`。仅在存在有效仓库且合法入库事务已提交时丢弃超额货物。需要收放保存库存时设 `Reserve.FollowTransform=yes`。移动形态若无有效仓库标签，暂不参与支付。

### 地格投放与区段

[箱子规则](../../crates/engine-client/scenarios/skirmish-pack/rules/supply.ini)通过 `CellPlacement` 的 `SeedCounter`、`AlternateLandTypes`、`AlternateTemplate` 和 `Order=NearSubject` 区分房间播种、水陆模板和拾取者附近落点。按已提交的拾取事件抽取结果。`Eff_ExploreMap` 只改探索记忆。按所属实体执行效果可用 `Eff_VisitOwned`。

[栅栏预设](../../crates/engine-client/scenarios/skirmish-pack/rules/profiles/fence.ini)通过 `Eff_ReconcileSpan` 调用放置声明。`Span.Axis` 选 X 或 Y，`Span.Endpoint` 引用端点标签，`Span.Displace` 指定受影响标签。候选与总段数受 `MaxCandidates` 和 `MaxExisting` 约束。端点及区段按周期复验，切换电力后须等下一轮生效。

## 地图资源

### 矿石生长和扩散

- `Capacity` 指定每格的最大储量。`Interval` 决定补充和扩散的间隔。下例每 150 帧补充 10 单位矿石，允许向邻格扩散。
- 需要采矿时，可用 `Pulse` 指定信号事件。参见[矿车与精炼厂](05-abilities-and-econ.md#采矿和卸货)。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[TileResource:Ore]
Capacity=100                             ; 正整数，每格上限
Interval=150                             ; 正整数，逻辑帧
Growth=10                                ; 整数，默认 0
Spread=1                                 ; 整数，默认 0
LandTypes=Clear,Rough                    ; 地形类型列表
Cells=Cell(129,114,80),Cell(130,114,80)  ; Cell(X,Y,初始量) 列表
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

### 具有连续强度的地格场

只要按格维持计时器时用 TileEffect。需要叠加多个来源的强度、让每格只读到一个合计值时用 CellField。面积资源仍由 TileResource 记账。纯 INI 运行样例见 engine-sim 的 `tests/status_and_events/cell_fields.rs` 和遭遇战包 `rules/soviet/fields.ini`。

| [CellField:名称] 键 | 约束与用途 |
|---|---|
| MaxLevel | 必填，1–65535，限制每格采样结果 |
| LifetimePerLevel | 必填，1–65535，每级寿命的逻辑帧数 |
| DecayInterval | 必填，1–65535，每隔这些帧推进一次阶梯衰减 |
| PulseInterval | 必填，1–65535，全局帧号为其整数倍时派发 |
| PulseSignal | 必填，引用同名 OnCustomSignal 订阅，必须全局或有实体挂载 |
| Falloff | Linear（默认）或 Uniform，分别为线性或范围内等值 |
| RadiusPadding | 默认 0，范围 [0,1)，影响距离权重，不扩大枚举方格 |

用 `Eff_AddField(中心,场名,强度[,半径])` 施加。强度为 1–65535 的整数或数值表达式，半径为 0–64，省略时仅本格。中心可用 Self、Source、Target、TargetCell 或 FootprintCenter。最后一个取自身足迹包围盒中心，落格向下取整，也能用作 Eff_SearchArea 中心。按半径枚举方格，按格中心的三维距离裁圆，计入地形高差。线性权重从中心 1 降到半径加补偿处的 0。

同类同中心保留已有半径，把剩余寿命折算成整数等级后加上新强度，重置计时。同桶初建合并取最大半径。总寿命为初始等级乘每级寿命，衰减步数为总寿命整除间隔，至少一步。步数走完后地表可先归零，寿命到期再移除场源。不同中心逐格先累加再取整限幅，移除一个来源不会扣掉邻场的贡献。

每个站点预留 16 加边长平方的覆盖预算，总额 65,536。施加超限按事件桶整体拒绝。到期时按实体槽和场编号取样，每帧最多分发 4,096 项，受事件派生余量进一步限制。超额入队按序重试并复核代际与当前强度，尚未派发的同实体同场脉冲合并。检查或待发达到 65,536 项时停止收新项，`field_budget_exhausted()` 可诊断饱和。开发态规则追踪的 FieldUpdate 按站点记录施加、衰减与到期，包含中心格、半径、寿命折算等级和中心合计采样。追踪关闭时不产生记录。

### 搜索地格和放置对象

- `[CellQuery:名称]` 全字段必填，配合 `Eff_SearchCells(中心,查询名,效果名)` 搜索候选格并逐格触发子效果（`TargetCell` 绑定命中格）：
  - `Radius`（`0..64`）、`Shape`（`Square | Circle`）、`IncludeCenter`（`yes | no`）、`LandTypes`、`Blocked`（`Any | Yes | No`）、`Occupancy`（`Any | Empty | Occupied`）、`ResourceFilter`（`Any | Empty | Absent(名) | Present(名)`）、`MaxCandidates`（`1..65536`）、`MaxTargets`（`1..256`）、`Order`（`RowMajor | DeterministicRandom`）、`Seed`。
- `[CellPlacement:名称]` 全字段必填，配合 `Eff_PlaceEntity(配置名)` 按预算随机或按序在图投放实体（如随机空投箱子）：
  - `Template`、`House`（`0..31`）、`LandTypes`、`CountTag`（须存在于 `Template` 上）、`MaxExisting`（`0..20000`，为 `0` 时停止生成）、`MaxCandidates`（`1..65536`）、`Order`（`RowMajor | DeterministicRandom`）、`Seed`。
- 随机加权：`Eff_ChooseWeighted(种子, Choice(权重1,效果1), Choice(权重2,效果2), ...)`（最多 256 项，权重总和为正 `u64`）。

## 场景

### 初始单位

- `House` 是玩家槽号。`Side` 指定所属国家或阵营，`Alliance` 指定同盟。两个玩家可使用相同的阵营而互为敌人。
- 在同一位置放置两辆车时，若一辆在桥上、另一辆在桥下，分别填写对应的 `SurfaceId`。详见[桥面与出入口](03-movement-and-map.md#桥梁和隧道)。

**在 [surface-demo-scene.ini](../../crates/engine-client/scenarios/yr-sandbox/surface-demo-scene.ini) 中** · 原稿节选

<!-- ini:source ../../crates/engine-client/scenarios/yr-sandbox/surface-demo-scene.ini -->
```ini
[House:0]
Side=0
Alliance=0

[Spawn:GroundTank]
Template=HeavyTank  ; 单位名称
House=0             ; 玩家槽号，0 至 31
Cell=84,54          ; X,Y
SurfaceId=0         ; 表面编号，默认 0

[Spawn:DeckTank]
Template=HeavyTank  ; 单位名称
House=0             ; 玩家槽号，0 至 31
Cell=84,54          ; X,Y
SurfaceId=7         ; 表面编号，默认 0
```

- **阵营与玩家**：支持至多 32 个 `[House:0..31]`，设置 `Side` 与 `Alliance`。
- **初始实体**：`[Spawn:名称]` 声明 `Template`、`House`、`Cell=x,y` 与可选 `SurfaceId`（缺省 `0`）。
- **`.map` 映射段**（可选，用于把 `.map` 原生覆盖物/地形物/建筑实体化）：
  - `[Retail]`：`OreResource` / `GemResource` / `OreAmount` / `GemAmount`。
  - `[RetailCrate:原名]`：`Template`、`House`、`Surface=Land|Water|Tile`。前两种严格检查箱址，`Tile` 服从实际地格。实体足迹也须允许对应表面，箱子不会把陆地改成水面。
  - `[RetailWall:原名]`、`[RetailTerrain:原名]`、`[RetailStructure:原名]`、`[RetailOwner:原名]`；建筑占地和玩法字段须在 Atomic 规则 INI 中显式配置。

[YR-Core 地图预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/ecology.ini)复用单格足迹和生命绑定。`YRVegetation` 可传 `Strength`、`Armor`。`YRMineralSource` 绑定起始与释放事件。`YRSupplyBox` 以 `Reward` 指定接触事件。参见[实战事件与地格筛选原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/terrain.ini)，更改金额时同步调整收款条件，避免超出计数器上限。矿柱完成动画后重新选格，失败不积存待产数量。地图转换时，若包声明了地形映射，未登记地形只计入离线诊断。

## 战争迷雾和雷达条件

- 在具有明确地图边界的场景中，设置 `Enabled=yes` 启用视野。单位的 `Vision.Radius` 决定可见距离。
- `RadarCondition` 决定玩家能否使用雷达。要修改黑幕图像或雾的明暗程度，请使用 [visuals.ini](06-visuals-audio-ui.md#战争迷雾建筑残影与雷达) 中的同名节。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[FogOfWar]
Enabled=yes              ; 布尔值，默认 no
Mode=ShroudAndFog        ; ShroudAndFog、ShroudOnly 或 FogOnly
ShareAllianceVision=yes  ; 布尔值，默认 yes

[Entity:Scout]
Vision.Radius=6          ; 整数，单位为格
```

| 字段 | 默认 | 用途 |
| :--- | :--- | :--- |
| `Enabled` | `no` | 设为 `yes` 启用格网视野、按格探索和敌方可见性限制 |
| `Mode` | `ShroudAndFog` | 可选 `ShroudAndFog`、`ShroudOnly` 和 `FogOnly`。三种模式使用相同的敌方实时视野限制，并各自定义地形遮罩的显示方式 |
| `ShareAllianceVision` | `yes` | 合并当前盟友的探索和实时视野。同盟改变后按当前成员计算，各自保留自己的探索记录 |
| `RadarCondition` | 无 | 引用一个能在 House 上下文求值的 `[Condition:名称]`。缺省时雷达权限开启，可用 `Cond_OwnerHasEntityWithTag` 和房主计数器比较组合建筑存亡与电力 |

`[Entity:名称]` 可填写 `Vision.Radius`。半径范围为 `0..64` 格，默认 `0` 表示该模板不产生视野。地图上的视野来源以所在格为中心覆盖整数圆盘。移动、归属变化和进出容器会更新贡献。多个来源重叠时，最后一个有效来源离开后才结束实时视野。

`Eff_RevealArea` 可永久探索或限时提供实时视野。`Eff_ShroudArea` 可按施法方与其他 House 的关系重盖探索。同一事件桶同时提交两种效果时，先重盖再揭幕。重盖影响探索记录，活动视野仍提供观测。`Eff_SetMapSight` 按实体增删持续全图实时视野源，`Eff_SetMapShroud` 按实体增删局部遮蔽源；两类来源都按计数管理，来源实体销毁或易主时清理或转移，解除实时源不会抹掉探索记录。临时来源到期后，已有的探索记录可继续保留地形轮廓。敌方超出实时视野时，实体、弹体、计量条和配套提示会从该观察方的实时快照中移除。 [区域视野原语](04-combat-and-status.md#效果列表)

[← 入门与配置文件](01-quickstart.md) · [说明书目录](README.md) · [移动与寻路 →](03-movement-and-map.md)

## 落位范围与可见性

`Blueprint=yes` 可成对声明 `Placement.ProviderTag` 和 `Placement.Range`（1–32 格）。以目标足迹的外接矩形向四周扩展，环内至少有一格实际被己方存活、已落位且带所需标签的实体占据。省略这对字段就只做原有落位检查。待放蓝图不揭雾，也不充当提供者。部署变形和地图出生沿用各自的占格事务。

[运行原稿](../../crates/engine-client/scenarios/skirmish-pack/yr-core/structures.ini)将 `Adjacent` 加一后传给范围，提供者挂 `BaseNormal`。墙和防御可以受邻接限制，但不能向外延伸基地。

### 按目标落位与探索记录

`CellPlacement.Order=NearTarget` 以效果上下文中的目标实体为中心，`NearSubject` 使用主体。两者都需要有效实体，且不能用作普通 `CellQuery` 的排序。通过 `MaxCandidates` 限制搜索量。放置模板在编译时确定，见 [YRCloneable](../../crates/engine-client/scenarios/skirmish-pack/yr-core/production.ini)。

`Eff_ExploreMap(角色,true)` 写入探索记忆，`false` 仅清除当前不可见格的探索记录。实时视野与遮蔽仍由各自的来源负责。
