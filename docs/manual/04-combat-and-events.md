# 战斗与事件

[说明书](README.md) · [按键名查找](README.md#索引) · [项目文档](../README.md)

本页介绍护甲、目标选择、伤害计算和状态效果。技能的费用、冷却和选点方式请参阅[技能与生产](05-abilities-production-and-economy.md)。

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

同一实体的同一 `Ability` 在主动、自动与强制攻击入口共用冷却。[纯 INI 运行时回归](../../crates/engine-sim/tests/ability_weapon_unified.rs)覆盖三入口连发逐发扣费、`Prepay` 后目标失效退款、手动首目标射程检查、首发无效果时的后备选择，以及队列缺少目标时不扣费的行为。

`Targeting.Acquire` 可选 `Always`（默认）、`Stationary` 或 `CombatOrder`。它决定何时自动搜敌，手动点攻单独检查命令资格。[实战策略](../../crates/engine-client/scenarios/skirmish-pack/rules/common.ini)中 `Diplomacy.InitialScanSpread` 分散首轮查找，`AutoTargetExemptTag` 排除有对应可见身份或所属方标签的自动目标，`AutoTargetLeaseDelay` 约束刚被控制的目标。`AttackMove.Pursue` 决定是否追击。能悬停的自由飞行单位开启它后，显式点攻也会接近获准的实体、地格或承载面，进入首个可用武器的射程即停。冷却不额外缩短接近距离，服务飞行、固定翼和攻击航线仍由各自引导。参见[主动、被动和混编命令回归](../../crates/engine-client/tests/yr_core_equivalence/field/acquisition.rs)。

玩家控制的步兵默认保留手动部署。需要自动策略时，复用[可选部署覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/auto-deploy.ini)的 `AutomaticDeployment.Order` 和 `AutomaticDeployment.When`。切换姿态仍提交实际技能，不能靠换图跳过技能条件。

运行时验收原稿见 [自动技能优先与筛选原稿](../../crates/engine-sim/tests/fixtures/auto-weapons.ini)、[连发与开火事件测试](../../crates/engine-sim/tests/combat/weapon_burst_order.rs) 和[队列武器付款矩阵](../../crates/engine-sim/tests/combat/weapon_costs.rs)。

**独立瞄准轴**。在挂有自动选敌技能的实体上声明 `Aim.TurnRate=1..128`，每帧转角上限按整圈的 1/256 计，多个技能共享一次转向预算。`Aim.Tolerance=0..128` 使用同一单位，缺省要精确对准。冷却期间仅复核上一发的目标、归属、射程、条件和可见性。仍然合法时追随其位置，不扫描新目标，不产生额外费用。失去目标后，距上次提交已达到 `Aim.HoldFrames` 才按 `Aim.ReturnRate` 转向车体，缺省与转速相同，0 禁用回正，此时不能指定正保持时间。没有独立轴的对象沿用原有动作。移动对象可用 `TurretTracking.ROT=5` 配合 `TurretTracking.Tolerance`、`TurretTracking.Hold` 和 `TurretTracking.Return`。该预设的保持时间缺省 41 帧，禁用回正时也要把保持时间设为 0。固定阵位只需 `FixedTurret.ROT=8`，精确瞄准且空闲不回正。见 [YRTurretTracking 与 YRFixedTurret](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini)，转向、预扣时机、回正和哈希回归见[纯 INI 测试](../../crates/engine-sim/src/combat/weapons/tests/axis.rs)。

`Aim.InitialFacing` 只设独立轴的第一帧朝向，单位为整圈的 1/256。若要在固定阵位上朝屏幕正北，参考 [YRFixedTurret_BindEmplacementNorth](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini)。`Targeting.TrackBody` 使用主体跟随确认的目标，适用于没有独立旋转部件的对象。

### 强制攻击

**点名与提交**。关闭地图雾仍需通过隐形与探测校验。指定实体的主动技能、攻击和强攻都要获得目标权限，盲打地格沿用独立的地格目标。单发、连射和蓄能武器在本帧收集后统一复验，先提交的效果若令目标不再满足筛选条件，后续候选不能凭旧结果开火。见[隐形目标对照](../../crates/engine-sim/tests/observation/fog_targets.rs)。

自动选敌默认只找敌军。若希望强攻允许可见友军，在武器的目标筛选器省略 `AllowRelation`，保留标签、层、高度与射程限制。显式写出的关系过滤仍生效。对地格的直接命中需要绑定地格效果。在[遭遇战原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini)中，瞬发主武器的实体命中与 `Eff_SearchArea(TargetCell,Area_DirectImpact,...)` 共用一个伤害定义和一次冷却，空地也能触发开火。带弹体的武器继续用实际落点。

### 协作与来源占用

在接收实体上用 `Assist.Area` 选择具名区域，`Assist.SourceAbility` 指定同主协作者必须挂载的能力。可用来源按区域顺序加入，来源技能按来源为 `Self`、直接接收者为 `Target` 检查 `StartCondition`，不会对友军施放攻击效果。原地警戒可参与，有移动任务、交战目标、强攻命令、技能占用或冷却、待放与未上图对象不可参与。区域 `MaxTargets` 是整棵树的来源上限（1–32），`Assist.Depth` 缺省 1，最大 8 且不能超过来源上限。多级转发广度优先，每个来源只能归属一个接收者，父边失效时释放整支。无生命的来源请用 `IndexTag`，普通区域默认检索生命索引。每帧复核有单次和全帧预算，超支释放不完整的树并记录诊断。全帧预算用完时，下一帧从第一个未完成搜索的接收者继续。

- 设 `Assist.WhileCharging` 时，接收者只在指定的单发直接选敌技能蓄能时招募。提交后才给参与的来源应用 `Assist.Cooldown`，取消不扣来源冷却。
- 省略该键时保持常驻连接，可用正 `Assist.Interval` 设定表现脉冲间隔。第一次连接立刻发出一次，间隔不改变贡献值。
- `Contributors(Self)`、`Contributors(Source)`、`Contributors(Target)` 返回唯一来源数，可复用在条件和数值表达式中。实体攻击与地格攻击各绑定一种目标。后者在 `Distance(Self,Target)` 中以目标格中心计距，不会提供实体血量。

[YRWeaponRelay 预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini)将来源标签、能力、距离与总数收为 `WeaponRelay.Source`、`WeaponRelay.Ability`、`WeaponRelay.Range` 和 `WeaponRelay.Limit`。`WeaponRelay.Shape` 沿用搜索区形状，磁暴充能用边缘距离 1.5 格的方形，避免第二圈的子格进入充能范围。可运行原稿见[两种接收策略](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini)、[多级转发测试](../../crates/engine-sim/src/combat/weapons/tests/cooperation.rs)与[实战供电边界测试](../../crates/engine-client/tests/yr_core_equivalence/networks.rs)。

### 命中后派生投射物

`Eff_ChooseWeighted` 的种子后可以插入 `Draws(最少次数,最多次数)`，0 ≤ 最少次数 ≤ 最多次数 ≤ 256，最多次数必须为正，两端均可取，省略时只抽一次。每次有放回选择一条效果，整桶仍受事件预算限制。`YRTerminalFragments` 把该选择器与真实死亡事件组合，离体载荷以 `FootprintCenter` 为发射原点。画面预算不影响接触结算。参见[实际发射与抽取](../../crates/engine-client/scenarios/skirmish-pack/rules/fragments.ini)、[预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/debris.ini)与[三路回归](../../crates/engine-client/tests/yr_core_equivalence/field/fragments.rs)。

`Eff_Distribute(中心,候选区域,接触区域,补发半径,子效果)` 适合立即分发效果。两个区域分别引用 `SearchArea`。先按候选区域筛选目标，再按它的 `MaxTargets` 补足余次。每次补发在半径 0–64 格的方形内独立抽格，用接触区域判断实际命中。允许重复抽中同格。空格、无效格或越界均消耗一次机会。若接触区域未排除己方，就有误伤可能。对照[分发预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini)和[空位与误伤回归](../../crates/engine-sim/src/combat/area_rebound_tests.rs)。

`Eff_EmitAt` 的可选参数 `From` 指定发射位置，可取 `Self`、`Target`、`Source`。在接触时取样，父弹销毁后子弹仍保留原发射者。与即时分配效果不同，每发子弹独立推进并独立终止。运行时用例见[空爆九格](../../crates/engine-sim/src/combat/area_rebound_tests.rs)。

### 范围伤害

**接触与受害资格。** `Shape=Line` 配合 `StopAtTarget=yes` 将直线截在瞄准点，命中对象按句柄去重。多格单位穿过几格也只结算一次。`Shape=GridSquare`、`Radius=0`、`Sample=Occupied` 和 `SurfaceSource=Support` 组合时查询中心下方最近有效支承面，只检查占到该格的对象。桥面完好时不得穿透到桥下。实际命中仍由过滤器和效果决定，烧灼可在移动载体到期前终止。见[独立 INI 原稿](../../crates/engine-client/scenarios/skirmish-pack/testing/contact-weapons.ini)和[运行回归](../../crates/engine-client/tests/yr_core_equivalence/field/contact.rs)。

- `Eff_SearchArea` 从指定位置搜索对象，对每个选中的目标执行一次效果。
- `Eff_Distribute(中心,候选区域,补发区域,散布半径,子效果)` 按候选区域的排序每格取一个目标，排除中心格、原点实体和发起者。数量取候选区域的 `MaxTargets`。缺额在中心前后各半径格的方形内有放回地逐次抽格，半径 0–64。越界或无连通面的抽取消耗次数，空格不执行伤害，也不重新选敌。补发区域须设 `MaxTargets=1` 并与候选区使用相同的表面来源，它的过滤条件独立决定是否误伤。命中时只绑定 `Target`，补发落空时只绑定所抽取的 `TargetCell` 及表面。默认分裂预设只消费对象命中，作者可在子效果中显式选择 `TargetCell` 处理落空。所有分支仍受原桶预算和引用环检查。示例见 [YRAreaDamage](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini) 和[实战回归](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs)。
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

地表 0 可以是命中面。对空命中不自动生成地面接触点，兼顾地空的弹药可用 [YRLayeredImpact](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini) 分开声明地面接触域和空中筛选。搜索命中后派生的子效果使用新目标，不能沿用上一层的接触面。非排他对象可用 `Collider.LinkedSurface=yes` 接受自身所在格的关联区段命中。对象必须实际位于该区段内，远程开关和普通桥下单位不因此承受桥面伤害。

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

- `[ValueExpr:名称]` 中的 `Expr` 定义可以反复使用的数值表达式，也可以把表达式直接写入接受它的参数。
- 最多嵌套 16 层、包含 64 条指令。按 Q32.32 定点数计算，向零截断，溢出时取边界值。

| 原语 | 含义 |
| :--- | :--- |
| `OwnedCount(标签)` / `Side(OwnerHouse)` | 事件所属玩家持有该标签的实体数 / 玩家国家编号 |
| `OwnedCount(标签,角色)` | 按 `Self`、`Source` 或 `Target` 的当前所有者计数。用于已绑定相应实体的表达式，不可用于生产 `CostScale` 或 `OnWatch` |
| `OwnedCount(标签,Alliance)` | 统计事件所属玩家及其当前盟友持有该标签的实体总数，与共享视野无关 |
| `Contributors(角色)` | [协作网络](#协作与来源占用)的唯一有效来源数 |
| `FieldLevel(角色,场名)` / `SiteLevel(角色,场名)` | [脚下合计强度 / 本格场源等级](#地格场如何结算) |
| `HeightAboveSupport(角色)` | 相对支承面的高度，单位为格 |
| `Draw(最大值,盐值)` | 根据当前事件、逻辑帧和盐值确定 0 至最大值之间的整数，两端均包含 |
| `HealAmount()` | `OnPostHeal` 中实际增加的生命值 |
| `HP(选择器)` / `MaxHP(选择器)` | 实体的当前生命 / 最大生命 |
| `ContentsCount(选择器)` | 实体容器中的直属成员数，不含外挂与嵌套成员 |
| `Counter(选择器, 计数器)` | 读取作用域计数器数值 |
| `Distance(角色A, 角色B)` | 两实体水平欧氏距离（格） |
| `Distance3D(角色A, 角色B)` | 两个实体的三维直线距离（格），高度也计入。用于按斜距限制最小射程。范围中心的距离仍使用下一行的写法 |
| `Distance(AreaCenter,Target)` | 当前范围搜索中心到命中目标的距离；圆柱使用水平距离、球形包含高度、方形使用轴向最大距离，可反转参数顺序。仅在搜索的子效果中可用。 |
| `ArmorFactor(护甲名)` | 在当前弹头继承链中查询指定护甲倍率 |
| `DamageContext.Raw` / `Absorbed` / `Final` | 简写 `Raw` / `Absorbed` / `Final`：护甲前原伤 / 已被改写吸收量 / 当前剩余（或战后实损） |
| `Add(a,b)` / `Sub(a,b)` / `Mul(a,b)` / `Div(a,b)` | 四则运算（除零按分子符号饱和，`0/0=0`） |
| `Min(a,b)` / `Max(a,b)` / `Clamp(v,min,max)` / `Floor(v)` | 极值、限幅与下取整 |
| `PowInt(底数,指数)` | 整数次幂，指数的转换与乘法规则见下文 |
| `IfGTE(a, b, 真值, 假值)` | 若 `a >= b` 取真值，否则取假值 |

`PowInt` 将第二个参数向零取整并限制在 0 到 4294967295，指数为零时返回 1。每次定点乘法沿用 `Mul` 的截断和饱和。事件中 `Eff_SetModifier` 的倍率可以填非负定点常量或具名 `ValueExpr`。按事件前态求一次，动态结果最低为零，条件变化后须再次触发才能刷新。持续关联的 `DataLink` 仍只接收常量倍率。

### 实际治疗与经验继承

`OnPostHeal` 在同桶治疗结算后仅对实际增加的生命派生。`HealAmount()` 读取本次实际增量，满血或无效治疗不派生该事件。能确定治疗来源时可引用 `Source`。发电厂受伤和治疗后重算出力。

[变形的 `Counter` 选项](02-entities-and-world.md#实体变形)只携带指定的实体计数器。新形态通过计数变化重建派生状态。[运行原稿](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/veterancy.ini) · [治疗回归](../../crates/engine-sim/src/events/events/cast/tests.rs)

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

上例为可独立编译的最小组合。地图对象的注册与条件请参阅[遭遇战包地形配置](../../crates/engine-client/scenarios/skirmish-pack/rules/terrain.ini)。

### 状态、隐形和地格效果的设置

| 字段 | 说明 |
| :--- | :--- |
| **`[Status:名称]`** | 同一实体同种状态同时挂载 1 份，重复挂载保留周期：`Modifiers=WeaponDamage(1.2),...`、`Duration`（正整数帧，到期派发 `OnStatusExpired(状态名)`）、`Period` 与 `Pulse`（成对必填，周期派发 `OnCustomSignal`）、`DamageResponse`（关联同步伤害钩子 `Event`）、`DisableValidator` / `RemoveValidator`（引出具名 `Condition`，先检查移除再检查禁用）、`OverrideLocomotor` / `OverridePriority`。声明覆盖运动器时可用 `LandingFacing=0..7` 指定八方向的着陆朝向，按运动器转速逐帧对准。`CancelOnMove=yes` 允许移动命令撤销该状态。`AutoTargets=Ally` 只允许自动获取本方和同盟的其他对象，`Any` 允许获取敌我双方，缺省只搜敌方。多个同时有效时 `Ally` 优先。首次生效清除原攻击指令。用 `BlockOrders=yes` 独立控制新指令。`ClearOrdersOnActivate=yes` 在状态首次生效和从禁用恢复时各清除一次既有行军和作战任务，缺省关闭。显式 `AllowRelation` 优先，所有权和视野不变，详见[混乱回归](../milestones/m10-04-11-combat-and-production-audit.md#special-ops) |
| **隐形与反隐** | 隐藏对象声明 `Visibility.HiddenTag` 和 `Visibility.DetectorTag`。具有后一个标签的探测者用 `Visibility.DetectorArea` 作几何查询，或用 `Vision.Sensors` 作中心格传感。两者都不扩大普通视野 |
| **状态的可见性** | `[Status:名称]` 可成对设置 `Visibility.DetectorTag` 和 `Visibility.DetectorRadius`，半径为 `1..65535` 格。目标可见、身份已确认，且本方有效探测者中心与目标中心的三维距离严格小于半径时才显示。`Visibility.RevealToCaster=yes` 额外允许原施加方在识别目标后查看，缺省为 `no`。未配置这组字段时状态没有额外观察限制 |
| **`[TileEffect:名称]`** | 必填 `Duration`（正帧）、`Interval`（正帧）、`Signal`（具名 `Event`）；通过 `Eff_ApplyTileEffect(位置, 名称)` 施加于地格（辐射/修理区/检查点），按周期向该格占用地面实体派发 `OnCustomSignal`（同格每类仅保留 1 份，最大同时保留 65,536 个格-类型组合，每帧最多处理 4,096 节点） |

<a id="follow-transform"></a>

<a id="observable-identity"></a>

### 观察身份

[可运行的原生用例](../../crates/engine-sim/tests/observation/identity.rs)和[实战预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/identity.ini)分别验证身份及其组合。`Eff_SetAppearance` 的第一个参数是接收外观的实体。第二个参数有三种形式。

- `Template(模板,所属选择器)` 保存指定模板和当时的颜色归属。所属写 `None` 可表示无主的环境物。
- `Copy(Target)` 复制当前外观及所属，不追踪样本后续的易主、死亡或槽位复用。`Clear` 清除替身。
- 同桶快照从写前读取。给同一对象同时指定冲突外观会拒绝整桶。外观不能改变占格、阵营、武器或控制权。

有普通视野仍需独立判定反隐。传感距离按探测者足迹中心格到目标格，平方距离严格小于半径平方。`Vision.Sensors` 可共享同盟反隐。`Vision.IdentityRadius` 要求有目标指定的识破标签，向探测者所属方授权。`Vision.ActiveCondition` 同时控制这两个正半径，待放蓝图不参与。具备识破标签但没有范围的射手只能自行识别。

`Visibility.ExposedTag` 生效时按真实对象处理。`Visibility.BlinkTag` 只闪现真身，不自动准许索敌。允许手动攻击也要通过射程和武器筛选。未识破的普通交互只能用当前外观的静态标签和展示归属，无法从选目标条件试探真实标签、计数或载员。

### 变形时保留限时状态

在 `[Status:名称]` 声明 `FollowTransform=yes`，让 `Eff_TransformEntity` 换代后保留该状态的**原始到期帧和下一次脉冲**。默认关闭。重新赋予完整时长会使单位能靠反复部署延长保护，因而不能用重新施加替代。若新模板也挂载同一状态，只保留一份。原地变化沿用原实体。

该选项不能与 `OverrideLocomotor` 同时声明。新形态必须通过自身的占格与通行检查。见[铁幕配置](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini)、[步兵双向变形测试](../../crates/engine-client/tests/yr_core_equivalence/standard.rs)及[设计边界](../reference/primitive-contracts.md)。

### 行进状态与卧倒

`Cond_NavigationIdle(Self)` 可换用 `Source` 或 `Target`。对象须存活、已在场、无待完成的移动或飞行任务，原地警戒可满足。用它约束开始卧倒即可，已经卧倒后仍可匍匐。[YRProneInfantry](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/veterancy.ini) 只把恐惧计数器和四个事件挂给符合条件的实体。[受击和恢复规则](../../crates/engine-client/scenarios/skirmish-pack/rules/veterancy.ini)独立计算恐惧衰减、姿态标签、移速和护甲。动作表中有卧倒图像不自动授予减伤。

### 地格场如何结算

`FieldLevel(Self,Field_Radiation)` 查询脚下合计强度，`SiteLevel(Self,Field_Radiation)` 只查该格作中心的剩余寿命折算等级。两个读数分开，邻格强光不会阻断本格的新场。用 `HeightAboveSupport(Self)` 取相对承托面高度，单位为格。三种查询均可使用合法的实体选择器。

脉冲以当前受影响实体为 Self，没有攻击者与施法方。遭遇战包的 Radiation_RadPulse 只允许 Radiation_FieldRecipient，排除 Radiation_RadImmune 和离地达到 208/256 格的单位。用 `Div(FieldLevel(Self,Field_Radiation),5)` 取得基础伤害，满级为 100，再走 RadSite 弹头、护甲和修正。保留通用定点截断，避免把 0.2 的近似值提前乘进基础伤害。直接武器另按目标过滤器判定，不能只在环境脉冲里检查免疫。

## 事件、条件与效果

即时事件用 `[Event:*]` 声明。跨帧达标和操作完成使用下面两类订阅。参见[触发系统边界](../reference/triggers-and-ai.md#l3)。

<a id="watch"></a>

### 持续条件与真实回执

最常见的写法可以直接用 [YR-Core 事件预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/events.ini)。`YRWatchState` 监听发现和守区，`YRCrossThreshold` 监听资金等计数达标，`YROrderOnChange` 请求工厂增援，`YRCounterReceipt` 统计真实回执。[五个组合示例](../../crates/engine-client/scenarios/skirmish-pack/testing/watch-presets.ini)用于静态编译。常规事件和原生 `Watch.*` 仍可独立使用。

以下摘自[桥头场景](../../crates/engine-client/scenarios/skirmish-pack/testing/bridge-watch.ini)，运行时还需该文件的桥、筛选器、回执和实战包。1 号观察方在 7 号桥面连续识破目标 45 帧，随后申请一次坦克生产。没有空位时每隔 12 帧再试，最多两次。普通遭遇战不会安装这条地图任务。

<!-- ini:source ../../crates/engine-client/scenarios/skirmish-pack/testing/bridge-watch.ini -->
```ini
[Event:Test_BridgeAlarm]
OrderOnChange.Filter=Filter_BridgeRaid
OrderOnChange.Factory=NAWEAP
OrderOnChange.Ability=HTNK_Train
OrderOnChange.Hold=45
OrderOnChange.RetryDelay=12
OrderOnChange.Retries=2
Watch.House=1
Watch.Rect=20,6,26,6
Watch.Surface=7
```

| `Event=OnWatch` 字段 | 作者可选择的行为 |
|---|---|
| `Watch.Scope` 必填 | `Global` 整局、`House` 每家、`Entity` 每个实体代际、`Visible` 每名观察者的可见对象、`Identified` 已获准确认身份的对象。只有 Entity 可由模板的 `Events` 订阅，其他范围需 `Global=yes` |
| `Watch.House` | House、Visible、Identified 可指定一个有效槽位 0–31，省略时对各槽位独立判断 |
| `Watch.Rect`、`Watch.Surface` | 空间条件可填闭区间 `x0,y0,x1,y1` 和地面支承面 ID。面 0 是主面。要求明确支承面时不匹配飞越上空的对象 |
| `Watch.Filter` | 仅观察订阅使用。关系和静态标签按该玩家所见外观判断，未获授权时不提供真实对象句柄。`Condition` 另外约束主体自身可读的标签、计数或所属方持有量 |
| `Watch.Edge`、`Watch.Initial` | 缺省 `Rise` 从假到真，`Fall` 从真到假。首帧默认 `Evaluate`，`Baseline` 只记首帧初值。`Enter`、`Leave` 限 Entity 区域，传送只计算端点。`Death` 仅在观察者可确认死亡时触发，撤出场景不算死亡 |
| `Watch.Hold` | 缺省 1。连续 N 帧满足后在下一逻辑帧命令处理完毕时复核，再执行。Enter、Leave、Death 是瞬时事实，按提交顺序在当帧处理，不能延期或重试 |
| `Watch.Enabled`、`Watch.Disable` | 用具名条件启停。默认 `Reset` 清除未提交的等待，`Pause` 保存剩余等待。停用不清除已经用掉的次数，不撤销真实受理的订单 |
| `Watch.Quota`、`Watch.Limit`、`Watch.Cooldown` | 默认 `Instance`，也可按 `House`（玩家或观察订阅）或 `Global` 共享次数与冷却。两数缺省 0 表示不限次数、无冷却。持续保持真值不会反复触发 |
| `Watch.Until` | 默认 `Dispatch` 按事件派发，`Committed` 等关联操作首次提交，`Released` 等非蓝图产物出厂。后两者只允许一次可追踪请求，可从本方有资格的设施中选一家。受理即占用可用名额，失败释放 |
| `Watch.RetryDelay`、`Watch.Retries` | 两者同时为正才启用，且只重试未受理请求。已受理的生产由原订单负责等待、取消与退款 |

`Event=OnReceipt(Test_BridgeAlarm,Released)` 只响应这条触发器发起的那一笔订单。声明 `Global=yes`，按受理时的玩家 `CasterHouse` 结算。`Accepted` 表示受理，`Committed` 是首个有效提交，`Released` 是真实出厂，`Rejected` 是未受理，`Cancelled` 和 `Failed` 对应取消和失败。订阅范围到 `Watch.Until` 指定的终点为止。执行实体有效时可用 `Source`，未受理或玩家直接发起的操作没有执行实体。只有放行时才有产物 `Target`。身份或归属失效时不给出旧句柄。

### 事件与效果

- `Event` 指定何时触发。`Condition` 决定是否执行。`Effect` 可以填写一个或多个效果。要让单位响应这个事件，请把事件名加入它的 `Events` 列表。
- 需要多个效果同时读取触发前的状态时使用 `Set`。后一个效果需要读取前一个效果的结果时使用 `Sequence`。

- `[Event:名称]`：`Event=<EventOp>`（必填）、`Condition=<条件>`（可选）、`Effect=<效果列表>`（可选）、`Global=yes|no`（可选）、`Order=<i32>`（仅同步伤害事件可用）。
- `[Effect:名称]` 恰选其一：`Op=<EffectOp>`、`Set=<同桶并行效果列表>`、`Sequence=<同帧分阶段串联效果列表>`（前阶段含其派生事件和命中全部结算后，才以新前态进入下一阶段）。

### `ActorSelector`（角色选择器）与 `ModifierKind`（修饰器种类）

- **选择器**包括 `Self`（订阅者/主体）、`Target`（目标/受击者/接触者）、`Source`（触发来源）、`Actor`（当前操作发起者）、`Child`（生产/出厂子体）、`OwnerHouse`（当前所属方）、`SourceHouse`（事件来源实体的当前所属方，来源失效后不再绑定）、`CasterHouse`（捕获的施法/发射方，来源死亡后仍有效）、`OwnerAlliance`、`OwnerSide`、`Global`、`PreviousOwner`、`NewOwner`（仅 `OnOwnerChanged`）、`TargetGroup`（仅 `CastStep` 捕获组）。
- **地格与目的地选择器**：地格 `CellSelector` 支持 `Self` / `Source` / `Target` / `TargetCell`，部分效果还可使用 `FootprintCenter` 或 `PreviousCell`。移动目的地 `DestinationSelector` 支持 `RallyPoint` / `Target` / `TargetCell`。
- **修饰器 `ModifierKind`**：`WeaponDamage`、`DamageTaken`、`MoveSpeed`、`BuildSpeed`、`RechargeSpeed`、`AttackSpeed`、`Range`。

### 事件列表

| 分类 | 事件与参数 |
| :--- | :--- |
| 生命周期 | `OnSpawn`、`OnDeath`、`OnOwnerChanged`、`OnProducedFromFactory`、`OnCounterChanged(计数器)` |
| 移动与接触 | `OnOrderAccepted`、`OnReachTarget`、`OnLanded`、`OnLandingBlocked`、`OnMotionTimeout`、`OnContact`、`OnCellEntered`、`OnCellContact` |
| 容器与状态 | `OnEnterContainer`、`OnExitContainer`、`OnStatusExpired(状态)` |
| 战斗与伤害 | `OnFire`、`OnPreArmorDamage`、`OnPreTakeDamage`、`OnPreFatalDamage`、`OnPostTakeDamage`、`OnPostDealDamage`、`OnPostHeal` |
| 计时与阵营 | `OnPeriodicTick(正整数帧)`、`OnCustomSignal(事件名)`、`OnHouseDefeated`、`OnHouseTagChanged(标签,Lost)` 或 `OnHouseTagChanged(标签,Any)` |

`OnOrderAccepted` 仅在对象收到有效的玩家行动指令时发布，涵盖移动、巡逻、停止、警戒、攻击、散开、采集和主动施法。无效指令、效果器内部的移动和队列下单不触发。与 `OnOwnerChanged` 配合，可撤销自动任务的延迟信号。

计时效果的目标可用 `Global`、`OwnerHouse`、`CasterHouse` 或受支持的实体选择器。玩家计时以具体玩家和信号为键，复用 `Global=yes` 监听器，回调主体为该玩家。`Global` 只有一条同名期限。重设、延长、取消都限定在同一目标内。[两个玩家的错峰计时](../../crates/engine-sim/tests/c1_subject.rs)给出全局与独立计时对照。

`Cond_FramePhase(周期,相位)` 按全局逻辑帧取余。相位须在 0 至周期减 1 之间，不随附着时刻重置。例 `Cond_FramePhase(30,0)` 见[持续汲取](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/yuri.ini)。

### 条件列表

- 在 `[Condition:名称]` 中，使用 `Op` 声明单个条件，`All` 要求所有条件满足，`Any` 要求至少满足一个条件，`Not` 对一个条件取反。每节只能选择一种写法。
- 无条件或随机触发可用 `Cond_Always`、`Cond_Chance(pct[,salt])`。概率为 0 至 100%，可指定随机盐值。
- 检查对象可用 `Cond_EntityAlive(角色)`、`Cond_HasStatus(角色,状态)`、`Cond_SameOwner(A,B)`、`Cond_TriggeredTimesGTE(角色,事件,次数)`。
- `Cond_SameOwner` 和 `Cond_SameAlliance` 接受实体选择器、`OwnerHouse` 与 `CasterHouse`。前者要求同一玩家，后者按当前联盟判定。例如筛选施法玩家本人拥有的设施时，用 `Cond_SameOwner(Target,CasterHouse)` 排除盟友。

- 检查标签可用 `Cond_HasTag(角色,标签[,true|false])`、`Cond_OwnerHasEntityWithTag(标签)`。
- 检查武器交战可用 `Cond_WeaponEngaged(角色)`，只接受 `Self`、`Source`、`Target`。角色存活时，以当前帧武器选择的同一有界候选扫描判断当前阶段任一自动武器是否仍有合法可见目标；瞄准、连射间隔和装填冷却期间保持为真，目标失效、超出射程、能力准入或阶段条件不满足时为假。它只读观察结果，不替代开火、扣费、冷却或目标选择。见 [YRWeaponStages](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini) 与[纯 INI 回归](../../crates/engine-sim/tests/projectiles/weapon_engagement.rs)。
- 计数器作为普通数值输入，例如 `Cond_ValueGT(Counter(Self,Placed),0)`。比较表达式可用 `Cond_ValueGT(左值,右值)`、`Cond_ValueGTE`、`Cond_ValueLT`。

`Cond_TransformFits(Self,模板,yes)` 只读预检当前锚点的零偏移变形，末项表示是否继承容器内容。支持实体选择器 `Self`、`Source`、`Target`。它不预约地格，提交时仍重新仲裁。不要用作客户端探查隐藏占位的条件。[YRArrivalEvent](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/economy.ini) 把此预检与一次性计时器组合，在自动选址受阻 30 帧后再试一次，仍受阻才重新选址。手动落点不会被重新指派。[实战包回归](../../crates/engine-client/tests/yr_core_equivalence/skirmish.rs)覆盖释放、持续阻挡、改令、停止和易主。

### 效果列表

| 类别 | 效果与参数 |
| :--- | :--- |
| 标签与计数 | `Eff_SetTag(角色,标签,true\|false)`、`Eff_AddCounter(角色,计数器,值)`、`Eff_SetCounter(角色,计数器,值)`、`Eff_ResetCounter(角色,计数器)`、`Eff_TransferCounterScaled(源,源计数,目,目计数,正倍率[,Limit=上限])`。可选 [`Share`、`Scale` 与 `Remainder`](05-abilities-production-and-economy.md#按余额提取) |
| 修饰与状态 | `Eff_SetModifier(目标,来源,种类,非负倍率或具名表达式)`、`Eff_RemoveModifier(目标,来源,种类)`、`Eff_ApplyStatus(角色,状态)`、`Eff_RemoveStatus(角色,状态)` |
| 伤害与治疗 | `Eff_DealDamage(目标,值[,Warhead=弹头,Source=来源])`、`Eff_Heal(目标,正值)`、`Eff_SetDamage(值)`（仅同步伤害钩子）、`Eff_PreventDeath`（仅 `OnPreFatalDamage`） |
| 空间与搜索 | `Eff_SearchArea(中心角色或TargetCell,SearchArea,效果)`、`Eff_SearchCells(中心格,CellQuery,效果)`、`Eff_PlaceEntity(CellPlacement)`、`Eff_ChooseWeighted(种子,Choice(权,效果),...)`、[即时分发与派生弹体](#命中后派生投射物) |
| 区域视野 | `Eff_RevealArea(地格,半径,持续帧数[,Beneficiary=实体][,IfHidden=yes])`、`Eff_ShroudArea(地格,半径,关系)`。半径为 `0..64` 格，持续帧数为 `0` 时仅探索，正值提供限时实时视野。默认给事件所属方。Beneficiary 选择实体所属方，目标缺失时不执行。IfHidden 按该方及授权共享视野判断中心格，已有实时视野时跳过。实战包的 `OnFire` 用 `Eff_RevealArea(Self,3,1,Beneficiary=Target,IfHidden=yes)`，按射击提交时的目标所属方结算，支持致死一击，强攻空地无对象。重盖可按 `Self`、`Ally` 或 `Enemy` 筛选 House。全图实时视野源用 `Eff_SetMapSight(实体,true\|false)` 增删，局部遮蔽源用 `Eff_SetMapShroud(实体,半径0..64,true\|false)` 增删；两类源按实体计数、实体移除或易主时清理或转移，解除后只保留已写入的探索记忆 |
| 全图探索 | `Eff_ExploreMap(实体或House,true\|false)` 按实体所属方或指定 House 增删探索记忆。清除时保留现有视野来源覆盖的格。见[战争迷雾和雷达条件](02-entities-and-world.md#战争迷雾和雷达条件) |
| 单帧通知 | `Eff_Notify(接收方,锚点,标签)` 在提交时登记，不会把标签挂到对象上。`AnchorOwner` 授权给锚点原所有者，`CasterHouse` 授权给施加方，`Observed` 仅发送给当帧仍能识别锚点且可见该位置的观察者。锚点为实体选择器。前两者会直接授予位置和模板信息，应只用于确实有权获知的当事人。标签需公开才能供[声音](07-audio-and-eva.md)或[战术提示](06-battlefield-visuals.md)绑定 |
| 瓦片 | `Eff_ApplyTileEffect(地格,TileEffect)`、`Eff_AddTileResource(地格,TileResource,正数量)`、`Eff_TransferTileCounter(TileResource,角色,计数器,正倍率[,上限])`、`Eff_SetSurfaceSpan(SurfaceSpan,true\|false,Reject\|Destroy)` |
| 移动与拓扑 | `Eff_MoveTo(角色,目的地)`、`Eff_Relocate(角色,目的地)`、`Eff_ApplyImpulse(目标,原点,x,y,z,径向[,Locomotor])`、`Eff_SpawnEntity(模板)`、`Eff_DestroyEntity(角色)`、`Eff_EnterContainer(成员,宿主)`、`Eff_ExitContainer(成员)`、`Eff_AttachEntity(部件,宿主)`、`Eff_DetachEntity(部件)`、`Eff_PlaceBlueprint(角色)`、`Eff_PlaceBlueprintAt(角色,目的地)`、[`Eff_TransformEntity` 选项](02-entities-and-world.md#实体变形) |
| 关联与成员 | [`Eff_LinkEntities`、`Eff_VisitLinks`](05-abilities-production-and-economy.md#已有实体之间建链)、[`Eff_VisitContents`、`Eff_VisitAttachments`](02-entities-and-world.md#外吊与嵌套)、[`Eff_VisitAttachmentHost`](#挂接关系与接触效果) |
| 归属与技能 | `Eff_RecordOwner(角色)`、`Eff_TransferOwner(角色,新主)`、`Eff_RestoreOwner(角色)`、`Eff_EnqueueAbility(主体,Ability)` |
| 计时器与胜负 | `Eff_SignalAfter(角色,事件,正延迟)`、`Eff_SignalAfterIf(角色,事件,正延迟,Condition)`、`Eff_ResetTimer(角色,事件,正延迟)`、`Eff_CancelTimer(角色,事件)`、`Eff_AddTimerDuration(角色,事件,正增量)`、`Eff_SetTimerPaused(角色,事件,true或false)`、`Eff_VictoryHouse(角色)`、`Eff_DefeatHouse(角色)` |

> **安全熔断预算**：同步事件单链最大派生深度 **16**、每根最多 **256** 个事件、全帧最多 **4,096** 个事件、全帧效果工作预算 **65,536**；超限仅丢弃违规桶并记录带源位置行号的诊断。

## 容器条件与来源生命周期

`Cond_ContentTag(Self,0,Transport_CrewRepair)` 查当前容器的第一个有效成员是否具有指定标签。索引为从零起算的无符号 16 位整数。空位、装载失败或成员失效都不能激活模式。多个座位应按装卸后的实际次序重新求值。

实体计数器比较使用 `Cond_Value*` 和 `Counter` 输入。直接属性写入、关联贡献与状态修改按既有顺序合成。同一状态再次施加会刷新期限。要按来源单独撤销倍率，可用来源关联，或在目标明确时由原来源发延迟信号撤销其自身贡献。离开范围后重新搜索可能选到其他目标，不能代替稳定关联。见[机制边界与实测](../milestones/m10-01-architecture-acceptance.md)。

## 施法位置、归属与可见反馈

| 接口 | 唯一语义与限制 | 可执行原稿 |
| --- | --- | --- |
| `PreviousCell`、`Eff_Relocate` 的 `Available` | 使用已确认的上一步位置，再次检查实际可用的成员和空位。移动与原区域效果分别声明 | [区域释放](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) |
| `Cond_HitBy`、`CasterHouse` | 判定实际命中的弹头，延迟转换使用施法玩家。致死才由死亡事件派生新形态 | 同上 |
| `Eff_BindOwner`、`Eff_ReleaseOwners`、`Eff_ClaimOwner` | 临时接管、按来源释放或永久接管。来源战死、效果移除或主动释放时，仍存活的临时对象按原方归还。实际易主只发一次 `OnOwnerChanged`，未完成订单按原付款方结算。可信场景管理命令 `Despawn` 不派发玩法事件 | [控制关系](../../crates/engine-sim/tests/relations/g1_owner_links.rs) |
| `Cond_OwnerBound`、`Cond_OwnerLinksGTE` | 分别查询是否存在临时或永久接管标记、指定来源的当前临时关联数 | [实战控制](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) |
| `Eff_EmitAt` | `TargetCell` 或 `Self` 的分层地格。可选方形半径、尝试上限及同层同模板曼哈顿最小距离。非排他标记或非制导弹体。弹体默认从落点上方起射，须声明正的发射高度。末参数 `From=Self`、`From=Source` 或 `From=Target` 可改用提交前的实体姿态作为发射原点，子弹保留母弹的射手代际与火力，不重新借用发射平台。禁用挂载等待 | [独立投射](../../crates/engine-sim/tests/c1_subject/emission.rs) |

展示公开计时、控制关系与全局光照时，见[战术反馈与光照绑定](06-battlefield-visuals.md#全局光照关联标记与计时)。

### 挂接关系与接触效果

`Eff_VisitAttachmentHost(Self,效果)` 只将当前有效的挂接宿主绑定为子效果目标。没有宿主时跳过，宿主失效不会改选邻近单位。反向遍历用 `Eff_VisitAttachments`。见[挂接和解缠规则](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/naval-guns.ini)与[三路时序测试](../../crates/engine-client/tests/yr_core_equivalence/naval/grip.rs)。

运动器的[反弹选项](03-movement-and-pathfinding.md#飞行与弹道设置)控制弹体自身接触后的运动，遭遇战包不启用该扩展。命中后发射子弹使用[派生投射物](#命中后派生投射物)。

[← 移动与寻路](03-movement-and-pathfinding.md) · [说明书目录](README.md) · [技能、生产与经济 →](05-abilities-production-and-economy.md)
