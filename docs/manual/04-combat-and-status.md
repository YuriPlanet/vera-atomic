# 04 · 战斗、伤害管线、状态与 ECA 原语全表

本手册列出截至 **Rules V35** 所有经 `engine-schema` 编译器实证支持的战斗节与 ECA 原语（[ops.rs](../../crates/engine-schema/src/rule_compiler/ops.rs)）。

---

## 1. 护甲、弹头、高地与武器槽

### 护甲继承 `[Armor:名称]` 与弹头 `[Warhead:名称]`

```ini
[Armor:BaseArmor]
[Armor:SteelArmor]
Parent=BaseArmor

[Warhead:APShell]
CellSpread=0.3
PercentAtMax=0.5
SplashShape=Circle
SplashLayer=Ground
SplashSurfaceId=0
Verses=BaseArmor(100%),SteelArmor(45%)
```

- `Armor.Parent` 最多支持 **256** 级继承；查找 `Verses` 时按最近匹配父链读取，未声明的护甲默认倍率 **`1`（100%）**。
- `CellSpread` 范围 `0..=16` 格；**正范围默认 `SplashShape=Circle`**（如需要旧方形溅射，须显式写 `SplashShape=Square`）；三维空爆使用 `SplashShape=Sphere` + `SplashLayer=Air`。
- 自动索敌会跳过对主武器直击显式写死 `Verses=目标护甲(0%)` 的免疫候选；`PercentAtMax` 范围 `0..1`（须配合正 `CellSpread`）。

### 高地修正 `[ElevationModel]`

```ini
[ElevationModel]
DamageByDelta=Delta(1,1.5),Delta(-1,0.5)
RangeByDelta=Delta(1,1.25)
```

差值 = 射手高度级 − 目标高度级（`-1024..1024`，每表至多 256 项，倍率 `0..64`；未配置差值默认为 `1`）。最终射程裁剪至 64 格。

### 搜索区域 `[SearchArea:名称]` 与筛选器 `[Filter:名称]`

| 节 / 字段 | 值域与说明 |
| :--- | :--- |
| **`[SearchArea:名称]`** | `Radius`（必填，`0..64` 世界格）、`Shape`（`Cylinder` 缺省 \| `Sphere` \| `Cone` 需 `CosHalfAngle` 0..1 \| `Line` 需 `HalfWidth` 0..64）、`Layer`（`Ground \| Air \| Subterranean`）、`SurfaceId`、`IndexTag`（指定时仅扫该标签分桶而非全部有生命实体，点防御强烈推荐）、`TargetFilter`、`MaxTargets`（`1..256`，缺省 `1`） |
| `SearchArea.SortMode` | `Nearest`（缺省） \| `Farthest` \| `LowestHP` \| `DeterministicRandom` \| `HighestPriority`（可配 `PriorityTemplates=模板(权重)` 与 `PriorityTags=标签(权重)`） |
| **`[Filter:名称]`** | `AllowRelation`（`Self \| Ally \| Enemy \| Neutral` 列表，注意运行期自动索敌与区域筛选默认支持 `Self \| Ally \| Enemy`）、`RequireTags`、`ForbidTags`、`Condition` |
| **`[WeaponSlot:名称]`** | `Ability`（关联开火 `[Ability]`）、`SearchArea`、`TargetFilter`、`SelectCondition`（满足才选该槽）、`Burst`（`1..256`，>1 时须配正数 `BurstDelay` 帧间隔） |

> **射程测距**：地面多格目标按距离射手最近的实际占用格边缘计算；实体按 `Weapons.Slots` 顺序择第一个冷却完成且命中候选的槽开火；成功提交触发 `OnFire`。

---

## 2. 同步伤害管线与定点数表达式 `[ValueExpr]`

### 八步伤害执行流

1. 命中入参 = 伤害基数 × 攻击者 `WeaponDamage` 倍率 × 高地伤害倍率 → 存入 `DamageContext.Raw`；
2. **`OnPreArmorDamage`**（按 `Order` 从小到大同步执行，可改写剩余伤害并扣减护盾计数器）；
3. 乘以目标本体 `Armor` / `Warhead.Verses` 与目标 `DamageTaken` 倍率；
4. **`OnPreTakeDamage`**（按 `Order` 执行，适合无护甲减伤、闪避、吸血预检）；
5. 若剩余伤害 ≥ 目标当前生命，触发 **`OnPreFatalDamage`**（可执行 `Eff_PreventDeath()` 保留至少 1 HP）；
6. 扣除目标生命；实际发生扣血时派发 **`OnPostTakeDamage`**；
7. 若实际产生正生命损失且攻击者仍有效，向攻击者模板派发 **`OnPostDealDamage`**（`Self`/`Source` 为攻击者，`Target` 为受击者）；
8. 目标生命归零则触发 **`OnDeath`** 并回收代际槽位。

> 独立恢复生命请用 `Eff_Heal(目标, 数量)`（或负值 `Eff_DealDamage`），两者均跳过火力/护甲倍率与伤害钩子。每组同步伤害内若发生写入冲突或预算耗尽，整组回滚。

### `[ValueExpr:名称]`（支持直接内联写在数值参数中）

最多 16 层嵌套、64 条指令，采用有符号 Q32.32 定点运算（向零截断，溢出饱和）：

| 原语 | 含义 |
| :--- | :--- |
| `HP(选择器)` / `MaxHP(选择器)` | 实体的当前生命 / 最大生命 |
| `Counter(选择器, 计数器)` | 读取作用域计数器数值 |
| `Distance(角色A, 角色B)` | 两实体水平欧氏距离（格） |
| `ArmorFactor(护甲名)` | 在当前弹头继承链中查询指定护甲倍率 |
| `DamageContext.Raw` / `Absorbed` / `Final` | 简写 `Raw` / `Absorbed` / `Final`：护甲前原伤 / 已被改写吸收量 / 当前剩余（或战后实损） |
| `Add(a,b)` / `Sub(a,b)` / `Mul(a,b)` / `Div(a,b)` | 四则运算（除零按分子符号饱和，`0/0=0`） |
| `Min(a,b)` / `Max(a,b)` / `Clamp(v,min,max)` / `Floor(v)` | 极值、限幅与下取整 |
| `IfGTE(a, b, 真值, 假值)` | 若 `a >= b` 取真值，否则取假值 |

---

## 3. 状态 `[Status:名称]`、可见性与地格效果 `[TileEffect:名称]`

| 字段 | 说明 |
| :--- | :--- |
| **`[Status:名称]`** | 同一实体同种状态同时挂载 1 份，重复挂载保留周期：`Modifiers=WeaponDamage(1.2),...`、`Duration`（正整数帧，到期派发 `OnStatusExpired(状态名)`）、`Period` 与 `Pulse`（成对必填，周期派发 `OnCustomSignal`）、`DamageResponse`（关联同步伤害钩子 `Event`）、`DisableValidator` / `RemoveValidator`（引出具名 `Condition`，先检查移除再检查禁用）、`OverrideLocomotor` / `OverridePriority` |
| **隐形与反隐** | `[Entity]` 配 `Visibility.HiddenTag=隐形标签` 进入隐身（所有自动索敌、区域与快照均遵循同盟共享可见性）；探测单位配 `Visibility.DetectorTag` + `Visibility.DetectorArea`（引用 `SearchArea`，支持 `Cylinder`/`Sphere`）实施反隐 |
| **`[TileEffect:名称]`** | 必填 `Duration`（正帧）、`Interval`（正帧）、`Signal`（具名 `Event`）；通过 `Eff_ApplyTileEffect(位置, 名称)` 施加于地格（辐射/修理区/检查点），按周期向该格占用地面实体派发 `OnCustomSignal`（同格每类仅保留 1 份，最大同时保留 65,536 个格-类型组合，每帧最多处理 4,096 节点） |

---

## 4. ECA 原语完整速查表（规则编排权威参考）

### 事件结构 `[Event:名称]` 与效果容器 `[Effect:名称]`
- `[Event:名称]`：`Event=<EventOp>`（必填）、`Condition=<条件>`（可选）、`Effect=<效果列表>`（可选）、`Global=yes|no`（可选）、`Order=<i32>`（仅同步伤害事件可用）。
- `[Effect:名称]` 恰选其一：`Op=<EffectOp>`、`Set=<同桶并行效果列表>`、`Sequence=<同帧分阶段串联效果列表>`（前阶段含其派生事件和命中全部结算后，才以新前态进入下一阶段）。

### `ActorSelector`（角色选择器）与 `ModifierKind`（修饰器种类）
- **选择器**：`Self`（订阅者/主体）、`Target`（目标/受击者/接触者）、`Source`（触发来源）、`Actor`（当前操作发起者）、`Child`（生产/出厂子体）、`OwnerHouse`（当前所属方）、`CasterHouse`（捕获的施法/发射方，来源死亡后仍有效）、`OwnerAlliance`、`OwnerSide`、`Global`、`PreviousOwner`、`NewOwner`（仅 `OnOwnerChanged`）、`TargetGroup`（仅 `CastStep` 捕获组）。
- **地格与目的地选择器**：地格 `CellSelector` 支持 `Self` / `Source` / `Target` / `TargetCell`；移动目的地 `DestinationSelector` 支持 `RallyPoint` / `Target` / `TargetCell`。
- **修饰器 `ModifierKind`**：`WeaponDamage`、`DamageTaken`、`MoveSpeed`、`BuildSpeed`、`RechargeSpeed`、`AttackSpeed`、`Range`。

### `EventOp` 全部 25 个事件触发器

| 分类 | 事件与参数 |
| :--- | :--- |
| 生命周期 | `OnSpawn`、`OnDeath`、`OnOwnerChanged`、`OnProducedFromFactory`、`OnCounterChanged(计数器)` |
| 移动与接触 | `OnReachTarget`、`OnLanded`、`OnLandingBlocked`、`OnMotionTimeout`、`OnContact`、`OnCellEntered`、`OnCellContact` |
| 容器与状态 | `OnEnterContainer`、`OnExitContainer`、`OnStatusExpired(状态)` |
| 战斗与伤害 | `OnFire`、`OnPreArmorDamage`、`OnPreTakeDamage`、`OnPreFatalDamage`、`OnPostTakeDamage`、`OnPostDealDamage` |
| 计时与阵营 | `OnPeriodicTick(正整数帧)`、`OnCustomSignal(事件名)`、`OnHouseDefeated`、`OnHouseTagLost(标签)` |

### `ConditionOp` 全部条件原语

- `[Condition:名称]` 恰选其一：`Op=<条件>`、`All=<条件列表>`、`Any=<条件列表>`、`Not=<单个条件>`。
- 可用 `ConditionOp`：`Cond_Always`、`Cond_Chance(pct[,salt])`（0..100% 带可选盐可复现）、`Cond_EntityAlive(角色)`、`Cond_HasStatus(角色,状态)`、`Cond_SameOwner(A,B)`、`Cond_TriggeredTimesGTE(角色,事件,次数)`、`Cond_HasTag(角色,标签[,true|false])`、`Cond_OwnerHasEntityWithTag(标签)`、`Cond_CounterGT(角色,计数器,值)`、`Cond_CounterGTE(...)`、`Cond_CounterLT(...)`、`Cond_ValueGT(左值,右值)`、`Cond_ValueGTE(...)`、`Cond_ValueLT(...)`。

### `EffectOp` 全部效果原语

| 类别 | 效果与参数 |
| :--- | :--- |
| 标签与计数 | `Eff_SetTag(角色,标签,true\|false)`、`Eff_AddCounter(角色,计数器,值)`、`Eff_SetCounter(角色,计数器,值)`、`Eff_ResetCounter(角色,计数器)`、`Eff_TransferCounterScaled(源,源计数,目,目计数,正倍率[,Limit=上限])` |
| 修饰与状态 | `Eff_SetModifier(目标,来源,种类,非负倍率)`、`Eff_RemoveModifier(目标,来源,种类)`、`Eff_ApplyStatus(角色,状态)`、`Eff_RemoveStatus(角色,状态)` |
| 伤害与治疗 | `Eff_DealDamage(目标,值[,Warhead=弹头,Source=来源])`、`Eff_Heal(目标,正值)`、`Eff_SetDamage(值)`（仅同步伤害钩子）、`Eff_PreventDeath`（仅 `OnPreFatalDamage`） |
| 空间与搜索 | `Eff_SearchArea(中心角色,SearchArea,效果)`、`Eff_SearchCells(中心格,CellQuery,效果)`、`Eff_PlaceEntity(CellPlacement)`、`Eff_ChooseWeighted(种子,Choice(权,效果),...)` |
| 区域视野 | `Eff_RevealArea(地格,半径,持续帧数)`、`Eff_ShroudArea(地格,半径,关系)`。半径为 `0..64` 格，持续帧数为 `0` 时仅探索，正值提供限时实时视野。重盖可按 `Self`、`Ally` 或 `Enemy` 筛选 House |
| 瓦片 | `Eff_ApplyTileEffect(地格,TileEffect)`、`Eff_AddTileResource(地格,TileResource,正数量)`、`Eff_TransferTileCounter(TileResource,角色,计数器,正倍率[,上限])`、`Eff_SetSurfaceSpan(SurfaceSpan,true\|false,Reject\|Destroy)` |
| 移动与拓扑 | `Eff_MoveTo(角色,目的地)`、`Eff_Relocate(角色,目的地)`、`Eff_ApplyImpulse(目标,原点,x,y,z,径向[,Locomotor])`、`Eff_SpawnEntity(模板)`、`Eff_DestroyEntity(角色)`、`Eff_EnterContainer(成员,宿主)`、`Eff_ExitContainer(成员)`、`Eff_AttachEntity(部件,宿主)`、`Eff_DetachEntity(部件)`、`Eff_PlaceBlueprint(角色)`、`Eff_PlaceBlueprintAt(角色,目的地)`、`Eff_TransformEntity(角色,模板[,Inherit=HealthRatio])` |
| 归属与技能 | `Eff_RecordOwner(角色)`、`Eff_TransferOwner(角色,新主)`、`Eff_RestoreOwner(角色)`、`Eff_EnqueueAbility(工厂,Ability)` |
| 计时器与胜负 | `Eff_SignalAfter(角色,事件,正延迟)`、`Eff_SignalAfterIf(角色,事件,正延迟,Condition)`、`Eff_ResetTimer(角色,事件,正延迟)`、`Eff_CancelTimer(角色,事件)`、`Eff_AddTimerDuration(角色,事件,正增量)`、`Eff_VictoryHouse(角色)`、`Eff_DefeatHouse(角色)` |

> **安全熔断预算**：同步事件单链最大派生深度 **16**、每根最多 **256** 个事件、全帧最多 **4,096** 个事件、全帧效果工作预算 **65,536**；超限仅丢弃违规桶并记录带源位置行号的诊断。
