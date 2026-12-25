# 战斗与事件

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

本页介绍护甲、目标选择、伤害计算和状态效果。技能的费用、冷却和选点方式请参阅[技能与生产](05-abilities-and-econ.md)。

## 伤害与目标

### 护甲和弹头

- `Armor.Parent` 最多支持 **256** 级继承；查找 `Verses` 时按最近匹配父链读取，未声明的护甲默认倍率 **`1`（100%）**。
- 自动索敌会跳过明确只有单目标直击效果且对目标护甲 `Verses=0%` 的免疫候选。包含范围或其他效果的复合效果不会按单一弹头直接跳过。
- 复合范围武器若需要限制主目标，可在 `SearchArea.TargetFilter` 中按显式标签筛选；标签需由规则作者维护，不会自动跟随护甲继承或 `Verses` 变化。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Armor:BaseArmor]

[Armor:SteelArmor]
Parent=BaseArmor                        ; 父级护甲名称

[Warhead:APShell]
Verses=BaseArmor(100%),SteelArmor(45%)  ; 护甲及对应的伤害倍率
```

### 高地修正

- 高度差等于攻击者所在高度级减去目标所在高度级。下例中，攻击者高出一级时伤害增加 50%，射程增加 25%。低一级时伤害减半，射程不变。
- 未列出的高度差使用倍率 1。每项允许的高度差为 −1024 至 1024，倍率为 0 至 64。每张表最多 256 项，最终射程不超过 64 格。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[ElevationModel]
DamageByDelta=Delta(1,1.5),Delta(-1,0.5)  ; 高度差与伤害倍率
RangeByDelta=Delta(1,1.25)                ; 高度差与射程倍率
```

### 搜索目标

- `Radius` 决定搜索范围。默认只选择最近的一个目标。要同时影响多个目标，请增大 `MaxTargets`。
- `TargetFilter` 可以限制所属关系和标签。下例只搜索半径 5 格内的敌方单位。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Filter:Enemies]
AllowRelation=Enemy   ; 关系列表

[SearchArea:Nearby]
Radius=5              ; 数值，单位为格
TargetFilter=Enemies  ; 筛选器名称
MaxTargets=4          ; 整数，默认 1
```

| 节 / 字段 | 值域与说明 |
| :--- | :--- |
| **`[SearchArea:名称]`** | `Radius`（必填，`0..64` 世界格）、`Shape`（`Cylinder` 缺省 \| `Square` \| `Sphere` \| `Cone` 需 `CosHalfAngle` 0..1 \| `Line` 需 `HalfWidth` 0..64）、`Layer`（`Ground \| Air \| Subterranean`）、`SurfaceId`、`SurfaceSource`（`Fixed` 缺省 \| `Contact`，动态使用命中接触面；仅限地面且与 `SurfaceId` 互斥）、`IndexTag`（指定时仅扫该标签分桶，可选中无生命组件对象）、`Sample`（`Auto` 采用默认采样，`Anchor` 取实体锚点，`Center` 取占地中心，`Occupied` 按实际占格搜索）、`TargetFilter`、`MaxTargets`（`1..256`，缺省 `1`） |
| `SearchArea.SortMode` | `Nearest`（缺省） \| `Farthest` \| `LowestHP` \| `DeterministicRandom` \| `HighestPriority`（可配 `PriorityTemplates=模板(权重)` 与 `PriorityTags=标签(权重)`） |
| **`[Filter:名称]`** | `AllowRelation`（`Self \| Ally \| Enemy \| Neutral` 列表，注意运行期自动索敌与区域筛选默认支持 `Self \| Ally \| Enemy`）、`RequireTags`、`ForbidTags`、`Condition` |
| **`[Ability:名称]`** | `SearchArea` 引用共享区域；`SelectCondition` 在候选选择时求值；`TargetFilter` 校验能力目标；`Burst`（`1..256`，缺省 `1`）大于 `1` 时须配正数 `BurstDelay` 帧间隔 |

> **射程与顺序**：地面多格目标按距离射手最近的实际占用格边缘计算。实体使用唯一的 `Abilities` 列表挂载技能；自动武器要求 `TriggerMode` 包含 `Auto`（包括 `Active,Auto`）并配置 `SearchArea`，按列表顺序选取可用能力，成功提交触发 `OnFire`。同一技能不能在同一实体重复挂载。

`SearchArea.TargetFilter` 属于区域候选筛选；`Ability.TargetFilter` 还用于技能目标合法性校验，二者均配置时共同生效。`SelectCondition` 在候选选择时求值，可以引用 `Target`；`StartCondition` 是能力准入条件，手动准入不能依赖尚未绑定的目标。自动和强制攻击的目标检查会保留可用的候选目标。带 `SearchArea` 的能力也可配置 `QueueManager`。地格强制攻击不能直接提供实体目标，因此实体输入的 `CastStep` 须声明 `AutoSearchArea` 以自动选择实体。

### 自动选择技能

同一实体的同一 `Ability` 在主动、自动与强制攻击入口共用冷却。[纯 INI 运行时回归](../../crates/engine-sim/tests/ability_weapon_unified.rs)覆盖三入口连发逐发扣费、`Prepay` 后目标失效退款、手动首目标射程检查、首发无效果时的后备选择，以及队列缺少目标时不扣费的行为；这些均已通过本地回归。

运行时验收原稿见 [自动技能优先与筛选 fixture](../../crates/engine-sim/tests/fixtures/auto-weapons.ini)、[连发与开火事件测试](../../crates/engine-sim/tests/combat/weapon_burst_order.rs) 和[队列武器付款矩阵](../../crates/engine-sim/tests/combat/weapon_costs.rs)；这些测试的存在不代表跨平台或规模性能已经验收。

### 命中后派生投射物

`Eff_EmitAt` 的可选参数 `From` 指定发射位置，可取 `Self`、`Target`、`Source`。在接触时取样，父弹销毁后子弹仍保留原发射者。与即时分配效果不同，每发子弹独立推进并独立终止。运行时用例见 [空爆九格与补发误伤](../../crates/engine-sim/src/combat/area_rebound_tests.rs)。

### 范围伤害

- `Eff_SearchArea` 从指定位置搜索对象，对每个选中的目标执行一次效果。
- `Eff_Distribute(中心,候选区域,补发区域,散布半径,子效果)` 按候选区域的排序每格取一个目标，排除中心格、原点实体和发起者。数量取候选区域的 `MaxTargets`。缺额在中心前后各半径格的方形内有放回地逐次抽格，半径 0–64。越界或无连通面的抽取消耗次数，空格不执行伤害，也不重新选敌。补发区域须设 `MaxTargets=1` 并与候选区使用相同的表面来源，它的过滤条件独立决定是否误伤。命中时只绑定 `Target`，补发落空时只绑定所抽取的 `TargetCell` 及表面。默认分裂预设只消费对象命中，作者可在子效果中显式选择 `TargetCell` 处理落空。所有分支仍受原桶预算和引用环检查。示例见 [YRSpread](../../crates/engine-client/scenarios/skirmish-pack/yr-core/combat.ini) 和[实战回归](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs)。
- `Distance(AreaCenter,Target)` 返回当前搜索中心到该目标的距离。下例中玩家选择一个地格，距离中心 1 格的目标受到 30 点伤害，距离 2 格的目标受到 20 点伤害。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Entity:Caster]
Abilities=Pulse  ; 技能列表

[Entity:Victim]
Vitality.MaxHP=100

[Warhead:Blast]

[SearchArea:PulseArea]
Radius=2         ; 作用半径，单位为格
MaxTargets=8     ; 最多影响的目标数

[ValueExpr:Falloff]
Expr=Mul(40,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))

[Effect:Damage]
Op=Eff_DealDamage(Target,Falloff,Warhead=Blast)

[Ability:Pulse]
TriggerMode=Active
CastSteps=Pick   ; 选点步骤列表

[CastStep:Pick]
Input=Cell       ; 由玩家选择一个地格
Effects=Eff_SearchArea(TargetCell,PulseArea,Damage)
```

搜索中心 `Target` 使用目标实体坐标，`TargetCell` 使用选中格中心；抛射体 `OnReachTarget` 中使用 `Self` 可取实际落点，包括提前扫掠碰撞点。范围子效果中的 `Target` 是当前命中对象；嵌套搜索使用最近一层搜索中心。需要多格建筑按最近实际占地格计算范围与衰减时配置 `Sample=Occupied`。面积查询每帧共享工作预算，超限时记录 `AreaWorkLimit` 并拒绝整桶写入。

`SearchArea.SurfaceSource=Contact` 让地面区域使用实际接触面而非固定编号：爆点位于桥面时从该桥面出发，沿局部相邻、共享边实际等高、区段启用且零延时的同面格或跨面连接传播，再截取 `MaxTargets`。它不会跨断口、平行独立桥、延时隧道、桥下同 XY、仅差一层或半径外的绕行岸路，也不受站位占用或移动单向入口限制。抛射体命中时保存接触面快照，延迟到达的效果仍以命中面为准，不按已移动目标倒推；固定 `Layer`/`SurfaceId` 与原有三维形状筛选行为保持不变。

地表 0 可以是命中面。对空命中不自动生成地面接触点，兼顾地空的弹药可用 [YRLayeredRound](../../crates/engine-client/scenarios/skirmish-pack/yr-core/combat.ini) 分开声明地面接触域和空中筛选。搜索命中后派生的子效果使用新目标，不能沿用上一层的接触面。非排他对象可用 `Collider.LinkedSurface=yes` 接受自身所在格的关联区段命中。对象必须实际位于该区段内，远程开关和普通桥下单位不因此承受桥面伤害。

`MaxTargets` 是筛选上限：候选超过上限时按 `SortMode` 选出前几项并正常提交，其他候选不受效果影响；它与工作预算耗尽的整桶回滚不同。

地面武器显式使用 `TargetCell` 选择区域时，即使范围内没有目标或最终伤害为零，也可以完成地面开火；直接单目标的零伤害仍按优先顺序尝试后续能力。普通主动技能的范围查询若没有有效结果或仅产生零伤害，不会扣除 `PayOnCast` 费用。

## 伤害计算

### 结算顺序

1. 命中入参 = 伤害基数 × 攻击者 `WeaponDamage` 倍率 × 高地伤害倍率 → 存入 `DamageContext.Raw`。
2. **`OnPreArmorDamage`**（按 `Order` 从小到大同步执行，可改写剩余伤害并扣减护盾计数器）。
3. 乘以目标本体 `Armor` / `Warhead.Verses` 与目标 `DamageTaken` 倍率。
4. **`OnPreTakeDamage`**（按 `Order` 执行，适合无护甲减伤、闪避、吸血预检）。
5. 若剩余伤害 ≥ 目标当前生命，触发 **`OnPreFatalDamage`**（可执行 `Eff_PreventDeath()` 保留至少 1 HP）。
6. 扣除目标生命；实际发生扣血时派发 **`OnPostTakeDamage`**。
7. 若实际产生正生命损失且攻击者仍有效，向攻击者模板派发 **`OnPostDealDamage`**（`Self`/`Source` 为攻击者，`Target` 为受击者）。
8. 目标生命归零则触发 **`OnDeath`** 并回收代际槽位。

> 独立恢复生命请用 `Eff_Heal(目标, 数量)`（或负值 `Eff_DealDamage`），两者均跳过火力/护甲倍率与伤害钩子。每组同步伤害内若发生写入冲突或预算耗尽，整组回滚。

### 数值表达式

`PowInt` 将第二个参数向零取整并限制在 0 到 4294967295，指数为零时返回 1。每次定点乘法沿用 `Mul` 的截断和饱和。事件中 `Eff_SetModifier` 的倍率可以填非负定点常量或具名 `ValueExpr`。按事件前态求一次，动态结果最低为零，条件变化后须再次触发才能刷新。持续关联的 `DataLink` 仍只接收常量倍率。

- `[ValueExpr:名称]` 中的 `Expr` 定义可以反复使用的数值表达式，也可以把表达式直接写入接受它的参数。
- 最多嵌套 16 层、包含 64 条指令。按 Q32.32 定点数计算，向零截断，溢出时取边界值。

| 原语 | 含义 |
| :--- | :--- |
| `HP(选择器)` / `MaxHP(选择器)` | 实体的当前生命 / 最大生命 |
| `ContentsCount(选择器)` | 实体容器中的直属成员数，不含外挂与嵌套成员 |
| `Counter(选择器, 计数器)` | 读取作用域计数器数值 |
| `Distance(角色A, 角色B)` | 两实体水平欧氏距离（格） |
| `Distance(AreaCenter,Target)` | 当前范围搜索中心到命中目标的距离；圆柱使用水平距离、球形包含高度、方形使用轴向最大距离，可反转参数顺序。仅在搜索的子效果中可用。 |
| `ArmorFactor(护甲名)` | 在当前弹头继承链中查询指定护甲倍率 |
| `DamageContext.Raw` / `Absorbed` / `Final` | 简写 `Raw` / `Absorbed` / `Final`：护甲前原伤 / 已被改写吸收量 / 当前剩余（或战后实损） |
| `Add(a,b)` / `Sub(a,b)` / `Mul(a,b)` / `Div(a,b)` | 四则运算（除零按分子符号饱和，`0/0=0`） |
| `Min(a,b)` / `Max(a,b)` / `Clamp(v,min,max)` / `Floor(v)` | 极值、限幅与下取整 |
| `IfGTE(a, b, 真值, 假值)` | 若 `a >= b` 取真值，否则取假值 |

## 状态和地格效果

### 周期性效果

- `Duration` 指定持续时间。`Period` 和 `Pulse` 一起使用，让状态定期触发事件。
- 下例中的树木受伤后着火。每 10 帧触发一次 `TreeBurnTick`，每次扣除 5 点生命值。重复施加同一状态时，会保留原来的触发周期。

**在 `rules.ini` 中** · 静态编译

<!-- ini:rules -->
```ini
[Entity:BurningTree]
Vitality.MaxHP=100
Events=IgniteTree   ; 事件列表

[Status:TreeFire]
Duration=90         ; 正整数，逻辑帧
Period=10           ; 正整数，逻辑帧
Pulse=TreeBurnTick  ; 周期事件名称

[Event:IgniteTree]
Event=OnPostTakeDamage
Effect=Eff_ApplyStatus(Self,TreeFire)

[Event:TreeBurnTick]
Event=OnCustomSignal(TreeBurnTick)
Effect=Eff_DealDamage(Self,5)
```

完整配置见[沙盒中的树木](../../crates/engine-client/scenarios/yr-sandbox/rules/economy.ini)。

### 状态、隐形和地格效果的设置

| 字段 | 说明 |
| :--- | :--- |
| **`[Status:名称]`** | 同一实体同种状态同时挂载 1 份，重复挂载保留周期：`Modifiers=WeaponDamage(1.2),...`、`Duration`（正整数帧，到期派发 `OnStatusExpired(状态名)`）、`Period` 与 `Pulse`（成对必填，周期派发 `OnCustomSignal`）、`DamageResponse`（关联同步伤害钩子 `Event`）、`DisableValidator` / `RemoveValidator`（引出具名 `Condition`，先检查移除再检查禁用）、`OverrideLocomotor` / `OverridePriority`。声明覆盖运动器时可用 `LandingFacing=0..7` 指定八方向的着陆朝向，按运动器转速逐帧对准。`CancelOnMove=yes` 允许移动命令撤销该状态。`AcquireAllies=yes` 让自动索敌也考虑己方和盟军的其他对象，首次生效清除原攻击指令，默认关闭。显式 `AllowRelation` 优先，所有权和视野不变，详见[混乱回归](../milestones/m10-foundations-plan.md#special-ops) |
| **隐形与反隐** | `[Entity]` 配 `Visibility.HiddenTag=隐形标签` 进入隐身（所有自动索敌、区域与快照均遵循同盟共享可见性）；探测单位配 `Visibility.DetectorTag` + `Visibility.DetectorArea`（引用 `SearchArea`，支持 `Cylinder`/`Sphere`）实施反隐 |
| **`[TileEffect:名称]`** | 必填 `Duration`（正帧）、`Interval`（正帧）、`Signal`（具名 `Event`）；通过 `Eff_ApplyTileEffect(位置, 名称)` 施加于地格（辐射/修理区/检查点），按周期向该格占用地面实体派发 `OnCustomSignal`（同格每类仅保留 1 份，最大同时保留 65,536 个格-类型组合，每帧最多处理 4,096 节点） |

### 地格场如何结算

`FieldLevel(Self,Radiation)` 查询脚下合计强度，`SiteLevel(Self,Radiation)` 只查该格作中心的剩余寿命折算等级。两个读数分开，邻格强光不会阻断本格的新场。用 `HeightAboveSupport(Self)` 取相对承托面高度，单位为格。三种查询均可使用合法的实体选择器。

脉冲以当前受影响实体为 Self，没有攻击者与施法方。遭遇战包的 RadPulse 只允许 FieldRecipient，排除 RadImmune 和离地达到 208/256 格的单位。用 `Div(FieldLevel(Self,Radiation),5)` 取得基础伤害，满级为 100，再走 RadSite 弹头、护甲和修正。保留通用定点截断，避免把 0.2 的近似值提前乘进基础伤害。直接武器另按目标过滤器判定，不能只在环境脉冲里检查免疫。

## 事件、条件与效果

### 事件与效果

- `Event` 指定何时触发。`Condition` 决定是否执行。`Effect` 可以填写一个或多个效果。要让单位响应这个事件，请把事件名加入它的 `Events` 列表。
- 需要多个效果同时读取触发前的状态时使用 `Set`。后一个效果需要读取前一个效果的结果时使用 `Sequence`。

- `[Event:名称]`：`Event=<EventOp>`（必填）、`Condition=<条件>`（可选）、`Effect=<效果列表>`（可选）、`Global=yes|no`（可选）、`Order=<i32>`（仅同步伤害事件可用）。
- `[Effect:名称]` 恰选其一：`Op=<EffectOp>`、`Set=<同桶并行效果列表>`、`Sequence=<同帧分阶段串联效果列表>`（前阶段含其派生事件和命中全部结算后，才以新前态进入下一阶段）。

### `ActorSelector`（角色选择器）与 `ModifierKind`（修饰器种类）
- **选择器**：`Self`（订阅者/主体）、`Target`（目标/受击者/接触者）、`Source`（触发来源）、`Actor`（当前操作发起者）、`Child`（生产/出厂子体）、`OwnerHouse`（当前所属方）、`CasterHouse`（捕获的施法/发射方，来源死亡后仍有效）、`OwnerAlliance`、`OwnerSide`、`Global`、`PreviousOwner`、`NewOwner`（仅 `OnOwnerChanged`）、`TargetGroup`（仅 `CastStep` 捕获组）。
- **地格与目的地选择器**：地格 `CellSelector` 支持 `Self` / `Source` / `Target` / `TargetCell`；移动目的地 `DestinationSelector` 支持 `RallyPoint` / `Target` / `TargetCell`。
- **修饰器 `ModifierKind`**：`WeaponDamage`、`DamageTaken`、`MoveSpeed`、`BuildSpeed`、`RechargeSpeed`、`AttackSpeed`、`Range`。

### 事件列表

| 分类 | 事件与参数 |
| :--- | :--- |
| 生命周期 | `OnSpawn`、`OnDeath`、`OnOwnerChanged`、`OnProducedFromFactory`、`OnCounterChanged(计数器)` |
| 移动与接触 | `OnOrderAccepted`、`OnReachTarget`、`OnLanded`、`OnLandingBlocked`、`OnMotionTimeout`、`OnContact`、`OnCellEntered`、`OnCellContact` |
| 容器与状态 | `OnEnterContainer`、`OnExitContainer`、`OnStatusExpired(状态)` |
| 战斗与伤害 | `OnFire`、`OnPreArmorDamage`、`OnPreTakeDamage`、`OnPreFatalDamage`、`OnPostTakeDamage`、`OnPostDealDamage` |
| 计时与阵营 | `OnPeriodicTick(正整数帧)`、`OnCustomSignal(事件名)`、`OnHouseDefeated`、`OnHouseTagLost(标签)` |

### 条件列表

- 在 `[Condition:名称]` 中，使用 `Op` 声明单个条件，`All` 要求所有条件满足，`Any` 要求至少满足一个条件，`Not` 对一个条件取反。每节只能选择一种写法。
- 无条件或随机触发可用 `Cond_Always`、`Cond_Chance(pct[,salt])`。概率为 0 至 100%，可指定随机盐值。
- 检查对象可用 `Cond_EntityAlive(角色)`、`Cond_HasStatus(角色,状态)`、`Cond_SameOwner(A,B)`、`Cond_TriggeredTimesGTE(角色,事件,次数)`。
- 检查标签可用 `Cond_HasTag(角色,标签[,true|false])`、`Cond_OwnerHasEntityWithTag(标签)`。
- 检查武器交战可用 `Cond_WeaponEngaged(角色)`，只接受 `Self`、`Source`、`Target`。角色存活时，以当前帧武器选择的同一有界候选扫描判断当前阶段任一自动武器是否仍有合法可见目标；瞄准、连射间隔和装填冷却期间保持为真，目标失效、超出射程、能力准入或阶段条件不满足时为假。它只读观察结果，不替代开火、扣费、冷却或目标选择。见 [YRGattlingMeter](../../crates/engine-client/scenarios/skirmish-pack/yr-core/combat.ini) 与 `weapon_engagement.rs` 纯 INI 回归。
- 计数器作为普通数值输入，例如 `Cond_ValueGT(Counter(Self,Placed),0)`。比较表达式可用 `Cond_ValueGT(左值,右值)`、`Cond_ValueGTE`、`Cond_ValueLT`。

### 效果列表

| 类别 | 效果与参数 |
| :--- | :--- |
| 标签与计数 | `Eff_SetTag(角色,标签,true\|false)`、`Eff_AddCounter(角色,计数器,值)`、`Eff_SetCounter(角色,计数器,值)`、`Eff_ResetCounter(角色,计数器)`、`Eff_TransferCounterScaled(源,源计数,目,目计数,正倍率[,Limit=上限])` |
| 修饰与状态 | `Eff_SetModifier(目标,来源,种类,非负倍率)`、`Eff_RemoveModifier(目标,来源,种类)`、`Eff_ApplyStatus(角色,状态)`、`Eff_RemoveStatus(角色,状态)` |
| 伤害与治疗 | `Eff_DealDamage(目标,值[,Warhead=弹头,Source=来源])`、`Eff_Heal(目标,正值)`、`Eff_SetDamage(值)`（仅同步伤害钩子）、`Eff_PreventDeath`（仅 `OnPreFatalDamage`） |
| 空间与搜索 | `Eff_SearchArea(中心角色或TargetCell,SearchArea,效果)`、`Eff_SearchCells(中心格,CellQuery,效果)`、`Eff_PlaceEntity(CellPlacement)`、`Eff_ChooseWeighted(种子,Choice(权,效果),...)` |
| 区域视野 | `Eff_RevealArea(地格,半径,持续帧数[,Beneficiary=实体][,IfHidden=yes])`、`Eff_ShroudArea(地格,半径,关系)`。半径为 `0..64` 格，持续帧数为 `0` 时仅探索，正值提供限时实时视野。默认给事件所属方。Beneficiary 选择实体所属方，目标缺失时不执行。IfHidden 按该方及授权共享视野判断中心格，已有实时视野时跳过。实战包的 `OnFire` 用 `Eff_RevealArea(Self,3,1,Beneficiary=Target,IfHidden=yes)`，按射击提交时的目标所属方结算，支持致死一击，强攻空地无对象。重盖可按 `Self`、`Ally` 或 `Enemy` 筛选 House。全图实时视野源用 `Eff_SetMapSight(实体,true|false)` 增删，局部遮蔽源用 `Eff_SetMapShroud(实体,半径0..64,true|false)` 增删；两类源按实体计数、实体移除或易主时清理或转移，解除后只保留已写入的探索记忆 |
| 瓦片 | `Eff_ApplyTileEffect(地格,TileEffect)`、`Eff_AddTileResource(地格,TileResource,正数量)`、`Eff_TransferTileCounter(TileResource,角色,计数器,正倍率[,上限])`、`Eff_SetSurfaceSpan(SurfaceSpan,true\|false,Reject\|Destroy)` |
| 移动与拓扑 | `Eff_MoveTo(角色,目的地)`、`Eff_Relocate(角色,目的地)`、`Eff_ApplyImpulse(目标,原点,x,y,z,径向[,Locomotor])`、`Eff_SpawnEntity(模板)`、`Eff_DestroyEntity(角色)`、`Eff_EnterContainer(成员,宿主)`、`Eff_ExitContainer(成员)`、`Eff_AttachEntity(部件,宿主)`、`Eff_DetachEntity(部件)`、`Eff_PlaceBlueprint(角色)`、`Eff_PlaceBlueprintAt(角色,目的地)`、`Eff_TransformEntity(角色,模板[,Inherit=HealthRatio][,Offset=dx,dy])` |
| 归属与技能 | `Eff_RecordOwner(角色)`、`Eff_TransferOwner(角色,新主)`、`Eff_RestoreOwner(角色)`、`Eff_EnqueueAbility(主体,Ability)` |
| 计时器与胜负 | `Eff_SignalAfter(角色,事件,正延迟)`、`Eff_SignalAfterIf(角色,事件,正延迟,Condition)`、`Eff_ResetTimer(角色,事件,正延迟)`、`Eff_CancelTimer(角色,事件)`、`Eff_AddTimerDuration(角色,事件,正增量)`、`Eff_SetTimerPaused(角色,事件,true或false)`、`Eff_VictoryHouse(角色)`、`Eff_DefeatHouse(角色)` |

> **安全熔断预算**：同步事件单链最大派生深度 **16**、每根最多 **256** 个事件、全帧最多 **4,096** 个事件、全帧效果工作预算 **65,536**；超限仅丢弃违规桶并记录带源位置行号的诊断。

[← 移动与寻路](03-movement-and-map.md) · [说明书目录](README.md) · [技能、生产与经济 →](05-abilities-and-econ.md)

## 实际治疗与经验继承

`OnPostHeal` 在同桶治疗结算后仅对实际增加的生命派生。`HealAmount()` 读取本次实际增量，满血或无效治疗不派生该事件。能确定治疗来源时可引用 `Source`。发电厂受伤和治疗后重算出力。

`Cond_SameOwner` 和 `Cond_SameAlliance` 接受实体选择器、`OwnerHouse` 与 `CasterHouse`。前者要求同一玩家，后者按当前联盟判定。例如筛选施法玩家本人拥有的设施时，用 `Cond_SameOwner(Target,CasterHouse)` 排除盟友。变形的 `Counter` 选项只携带指定的实体计数器，可与 `Inherit=HealthRatio`、`Inherit=Contents` 或两者以 `|` 连接的组合共用。新形态通过计数变化重建派生状态。[运行原稿](../../crates/engine-client/scenarios/skirmish-pack/yr-core/veterancy.ini) · [治疗回归](../../crates/engine-sim/src/events/events/cast/tests.rs)

## 强制攻击

**独立瞄准轴**。在挂有自动选敌技能的实体上声明 `Aim.TurnRate=1..128`，每帧转角上限按整圈的 1/256 计，多个技能共享一次转向预算。`Aim.Tolerance=0..128` 使用同一单位，缺省要精确对准。冷却期间仅复核上一发的目标、归属、射程、条件和可见性。仍然合法时追随其位置，不扫描新目标，不产生额外费用。失去目标后，距上次提交已达到 `Aim.HoldFrames` 才按 `Aim.ReturnRate` 转向车体，缺省与转速相同，0 禁用回正，此时不能指定正保持时间。没有独立轴的对象沿用原有动作。移动对象可用 `Turret.ROT=5` 配合 `Turret.Tolerance`、`Turret.Hold` 和 `Turret.Return`。该预设的保持时间缺省 41 帧，禁用回正时也要把保持时间设为 0。固定阵位只需 `Emplacement.ROT=8`，精确瞄准且空闲不回正。见 [YRTracking 与 YREmplacement](../../crates/engine-client/scenarios/skirmish-pack/yr-core/combat.ini)，转向、预扣时机、回正和哈希回归见[纯 INI 测试](../../crates/engine-sim/src/combat/weapons/tests/axis.rs)。

**点名与提交**。关闭地图雾仍需通过隐形与探测校验。指定实体的主动技能、攻击和强攻都要获得目标权限，盲打地格沿用独立的地格目标。单发、连射和蓄能武器在本帧收集后统一复验，先提交的效果若令目标不再满足筛选条件，后续候选不能凭旧结果开火。见[隐形目标对照](../../crates/engine-sim/tests/fog_targets.rs)。

自动选敌默认只找敌军。若希望强攻允许可见友军，在武器的目标筛选器省略 `AllowRelation`，保留标签、层、高度与射程限制。显式写出的关系过滤仍生效。对地格的直接命中需要绑定地格效果。在[遭遇战原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini)中，瞬发主武器的实体命中与 `Eff_SearchArea(TargetCell,DirectImpact,...)` 共用一个伤害定义和一次冷却，空地也能触发开火。带弹体的武器继续用实际落点。

### 协作与来源占用

在接收实体上用 `Assist.Area` 选择具名区域，`Assist.SourceAbility` 指定同主协作者必须挂载的能力。可用来源按区域顺序加入，来源技能按来源为 `Self`、直接接收者为 `Target` 检查 `StartCondition`，不会对友军施放攻击效果。原地警戒可参与，有移动任务、交战目标、强攻命令、技能占用或冷却、待放与未上图对象不可参与。区域 `MaxTargets` 是整棵树的来源上限（1–32），`Assist.Depth` 缺省 1，最大 8 且不能超过来源上限。多级转发广度优先，每个来源只能归属一个接收者，父边失效时释放整支。无生命的来源请用 `IndexTag`，普通区域默认检索生命索引。每帧复核有单次和全帧预算，超支释放不完整的树并记录诊断。全帧预算用完时，下一帧从第一个未完成搜索的接收者继续。

- 设 `Assist.WhileCharging` 时，接收者只在指定的单发直接选敌技能蓄能时招募。提交后才给参与的来源应用 `Assist.Cooldown`，取消不扣来源冷却。
- 省略该键时保持常驻连接，可用正 `Assist.Interval` 设定表现脉冲间隔。第一次连接立刻发出一次，间隔不改变贡献值。
- `Contributors(Self)`、`Contributors(Source)`、`Contributors(Target)` 返回唯一来源数，可复用在条件和数值表达式中。实体攻击与地格攻击各绑定一种目标。后者在 `Distance(Self,Target)` 中以目标格中心计距，不会提供实体血量。

[YRRelay 预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/combat.ini)将来源标签、能力、距离与总数收为 `Relay.Source`、`Relay.Ability`、`Relay.Range` 和 `Relay.Limit`。`Relay.Shape` 沿用搜索区形状，磁暴充能用边缘距离 1.5 格的方形，避免第二圈的子格进入充能范围。可运行原稿见[两种接收策略](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini)、[多级转发测试](../../crates/engine-sim/src/combat/weapons/tests/cooperation.rs)与[实战供电边界测试](../../crates/engine-client/tests/yr_core_equivalence/networks.rs)。

### 行进状态与卧倒

`OnOrderAccepted` 仅在对象收到有效的玩家行动指令时发布，涵盖移动、巡逻、停止、警戒、攻击、散开、采集和主动施法。无效指令、效果器内部的移动和队列下单不触发。与 `OnOwnerChanged` 配合，可撤销自动任务的延迟信号。

计时效果的目标可用 `Global`、`OwnerHouse`、`CasterHouse` 或受支持的实体选择器。玩家计时以具体玩家和信号为键，复用 `Global=yes` 监听器，回调主体为该玩家。`Global` 只有一条同名期限。重设、延长、取消都限定在同一目标内。[两个玩家的错峰计时](../../crates/engine-sim/tests/c1_subject.rs)给出全局与独立计时对照。

`Cond_TransformFits(Self,模板,yes)` 只读预检当前锚点的零偏移变形，末项表示是否继承容器内容。支持实体选择器 `Self`、`Source`、`Target`。它不预约地格，提交时仍重新仲裁。不要用作客户端探查隐藏占位的条件。[YRArrival](../../crates/engine-client/scenarios/skirmish-pack/yr-core/economy.ini) 把此预检与一次性计时器组合，在自动选址受阻 30 帧后再试一次，仍受阻才重新选址。手动落点不会被重新指派。[实战包回归](../../crates/engine-client/tests/yr_core_equivalence/skirmish.rs)覆盖释放、持续阻挡、改令、停止和易主。

`Cond_NavigationIdle(Self)` 可换用 `Source` 或 `Target`。对象须存活、已在场、无待完成的移动或飞行任务，原地警戒可满足。用它约束开始卧倒即可，已经卧倒后仍可匍匐。[YRCrawl](../../crates/engine-client/scenarios/skirmish-pack/yr-core/veterancy.ini) 只把恐惧计数器和四个事件挂给符合条件的实体。[受击和恢复规则](../../crates/engine-client/scenarios/skirmish-pack/rules/veterancy.ini)独立计算恐惧衰减、姿态标签、移速和护甲。动作表中有卧倒图像不自动授予减伤。

## 容器条件与来源生命周期

`Cond_ContentTag(Self,0,CrewRepair)` 查当前容器的第一个有效成员是否具有指定标签。索引为从零起算的无符号 16 位整数。空位、装载失败或成员失效都不能激活模式。多个座位应按装卸后的实际次序重新求值。

实体计数器比较使用 `Cond_Value*` 和 `Counter` 输入。直接属性写入、关联贡献与状态修改按既有顺序合成。同一状态再次施加会刷新期限。要按来源单独撤销倍率，可用来源关联，或在目标明确时由原来源发延迟信号撤销其自身贡献。离开范围后重新搜索可能选到其他目标，不能代替稳定关联。见[机制边界与实测](../milestones/m10-1-acceptance.md)。

## F–H　施法位置、归属与可见反馈

| 接口 | 唯一语义与限制 | 可执行原稿 |
| --- | --- | --- |
| `PreviousCell`、`Eff_Relocate` 的 `Available` | 使用已确认的上一步位置，再次检查实际可用的成员和空位。移动与原区域效果分别声明 | [区域释放](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini) |
| `Cond_HitBy`、`CasterHouse` | 判定实际命中的弹头，延迟转换使用施法玩家。致死才由死亡事件派生新形态 | 同上 |
| `Eff_BindOwner`、`Eff_ReleaseOwners`、`Eff_ClaimOwner` | 已存在的两个实体间建立临时归还关系，按来源释放或永久撤销归还权。`Replace` 与正数容量互斥，普通易主不占用归还快照 | [控制关系](../../crates/engine-sim/tests/g1_owner_links.rs) |
| `Cond_OwnerBound`、`Cond_OwnerLinksGTE` | 分别查询是否存在临时或永久接管标记、指定来源的当前临时关联数 | [实战控制](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/control.ini) |
| `Eff_EmitAt` | `TargetCell` 或 `Self` 的分层地格。可选方形半径、尝试上限及同层同模板曼哈顿最小距离。非排他标记或非制导弹体。弹体默认从落点上方起射，须声明正的发射高度。末参数 `From=Self`、`From=Source` 或 `From=Target` 可改用提交前的实体姿态作为发射原点，子弹保留母弹的射手代际与火力，不重新借用发射平台。禁用挂载等待 | [独立投射](../../crates/engine-sim/tests/c1_subject/emission.rs) |
| `Source=PublicTimer` 与 `Clock.*` | 只读公开计时绑定。按玩家、计时事件和库存取值 | [反馈](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/tactical.ini) |
| `Lighting:优先级` | 只允许一个全局标签或全局正计数条件。优先级 0–255 且唯一，最高生效值退出时重新选取，最后回到基础设置或地图 | [光照配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/grid.ini) |

### 挂接关系与接触效果

`Eff_VisitAttachmentHost(Self,效果)` 只将当前有效的挂接宿主绑定为子效果目标。没有宿主时跳过，宿主失效不会改选邻近单位。反向遍历用 `Eff_VisitAttachments`。见[挂接和解缠规则](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/guns.ini)与三路时序测试 `yr_core_equivalence/naval/grip.rs`。

可选的运动器 `Bounce.Count`、`Bounce.Restitution`、`Bounce.Loss`、`Bounce.MinSpeed` 控制接触后的反弹次数、恢复系数、损失和停止速度。遭遇战包不启用该扩展。命中后发射子弹使用独立的分发效果。
