# 07 · `@Preset` 宏系统与常用机制配方手册

VERA Atomic 坚持**“引擎内核纯正交原语 + 上层 `@Preset` 声明式配方”**：常见机制只需 1–3 行预设即可在 INI 中调用，且编译后 100% 展开为标准原子节，零硬编码、零额外内核分支。

---

## 1. `@Preset` 声明与展开语法

任何内置或 Mod 自定义 INI 层都可通过以下 4 个元节定义新预设（完整内置实现见 [presets.ini](../../crates/engine-schema/src/rule_compiler/presets.ini)）：

```ini
[Preset:MyPreset]
Arguments=Max,Rate,BarColor
Required=Max
Positional=Max
Type.Max=Int
Min.Max=1
Type.Rate=Fixed
Min.Rate=0
Max.Rate=1
Default.Rate=0.5
Default.BarColor=Blue
Templates=MyCounter,MyEvent
Bindings=MyCounterBind,MyEventBind

[PresetSection:MyCounter]
Kind=Counter
Name=${Entity}_Energy
Scope=Entity
Min=0
Max=${Max}
Initial=${Max}
; Ensure=yes 允许多个宿主共享同一个公共生成节并校验字段一致

[PresetBinding:MyCounterBind]
Select=Self
Field=Counters
Value=${Entity}_Energy
```

### 核心规则
- **调用方式**：在 `[Entity:名]` 内写 `@Preset=PresetA(arg1,Key=arg2),PresetB(...)`，位置参数必须写在具名参数前；列表参数用括号包裹，展开时自动剥离外层括号。
- **参数类型**：`Type.<参数>` 支持 `Name`（默认）、`Int`、`Fixed`、`Bool`、`List`；`Int` 与 `Fixed` 支持 `Min.`/`Max.` 闭区间限制；`Default.` 可引用同一预设更早声明的参数；`${Entity}` 自动绑定当前宿主实体模板名。
- **绑定目标 `[PresetBinding]`**：`Select=Self` 绑定宿主自身，或 `Select=Tag:<标签>` 绑定全部带有该静态标签的实体模板；`Field` 与 `Value` 追加到对应列表字段。
- **旧键兼容 `[PresetCompat]`**：通过 `Preset=` 与 `Map.<参数>=<旧字段>` 将扁平旧键（如 `Primary=120mm`、`Shield.Strength=300`）映射到同一个预设。同一实体不得在同优先级既调用 `@Preset` 又写对应的兼容旧键；高优先覆盖层的写法胜出；`AutoNameTag` 为保留键不可映射。

---

## 2. 六大内置成品预设速查

| 预设名 / 兼容写法 | 参数与缺省值 | 展开等价原子机制 |
| :--- | :--- | :--- |
| **`Primary(Ability)`**<br>兼容键：`Primary=<能力>` | `Ability`（必填） | 生成 `[WeaponSlot:${Entity}_Primary]` 并绑定至 `Weapons.Slots` |
| **`StandardShield(...)`**<br>兼容键：`Shield.Strength` / `Shield.Respawn` / `Shield.RespawnRate` / `Shield.IdleRate` | `Max`（必填位置参数，≥1）、`RegenPerSec=10`、`RespawnRate=15`、`IdleDelay=90`、`BarColor=Blue`、`Order=0` | `OnPreTakeDamage` 吸收全部剩余伤害并扣减实体计数器 + `IdleDelay` 后周期回复 + 绑定实体状态条 `[UiSlot:StatusBar_<颜色>]` |
| **`ArmoredShield(...)`** | `Max`（必填）、`Armor`（必填）、`Cap=0`（0=不限单次上限）、`Penetration=0`（0..1 穿透比例）、`Period=15`、`Recovery=10`、`Order=0` | 挂载到 **`OnPreArmorDamage`**（按护盾自身 `Armor` + `ArmorFactor` 计算扣费与吸收、支持穿透与单次吸收上限，超出容量自动溢出到本体，按 `Status` 周期回复） |
| **`PointDefense(Range[,Period])`**<br>兼容键：`Interceptor.Range` | `Range`（必填位置参数，0..64）、`Period=15` | 确保注册 `Interceptable` 标签 + 每 `Period` 帧扫描 `Layer=Air, IndexTag=Interceptable` 的敌方弹体并执行 `Eff_DestroyEntity(Target)` |
| **`LifeSteal(Rate)`** | `Rate`（必填位置参数，0..1） | 在攻击者 `OnPostDealDamage` 读取实际造成伤害 `DamageContext.Final`，调用 `Eff_Heal(Self, Mul(DamageContext.Final, Rate))` |
| **`ReflectDamage(Rate)`** | `Rate`（必填位置参数，0..1） | 在受击者 `OnPostTakeDamage` 检查 `Final > 0`，向来源反伤 `Eff_DealDamage(Source, Mul(DamageContext.Final, Rate), Source=Self)` |

`BarColor` 决定护盾条引用的槽名称；实际颜色属于客户端 `visuals.ini`，例如：

```ini
[Meter:StatusBar_Blue]
Color=Blue
```

可用颜色为 `Blue`、`Red`、`Green`、`Yellow`、`White`；未配置时显示白色。

### 一行 `@Preset` 实战用法

```ini
[Entity:EliteTank]
Vitality.MaxHP=600
@Preset=StandardShield(400,IdleDelay=60,BarColor=Blue),PointDefense(6),LifeSteal(0.25)
```

---

## 3. 高频机制纯 INI 拼装配方（均取自仓库回归原稿）

### 配方 A · 雷达在场每生产 10 个动员兵赠送 1 辆犀牛（[06_production_reward.ini](../../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini)）

```ini
[Tag:Tech_Radar]
[Tag:Factory_War]
[Counter:ProducedCount]
Scope=House
Min=0
Max=2147483647
Initial=0

[Entity:E2]
Events=ProducedNotify
[Event:ProducedNotify]
Event=OnProducedFromFactory
Condition=Cond_OwnerHasEntityWithTag(Tech_Radar)
Effect=Eff_AddCounter(OwnerHouse,ProducedCount,1)

[Entity:NAWEAP]
Tags=Factory_War
Abilities=RewardTank
[Ability:RewardTank]
TriggerMode=Auto
StartCondition=Cond_OwnerHasEntityWithTag(Tech_Radar),Cond_OwnerHasEntityWithTag(Factory_War)
QueueManager=WarQueue
ChargeTime=120
CostMode=Prepay
Cost=ProducedCount(10)
ProduceEntity=HTNK
```

### 配方 B · 占领中立油井（首次 1,000 + 周期 20）

**运行时验收：yr-sandbox 独立手测场景。** 场景、玩法、侧栏和视觉配置分别见 [oil-demo-scene.ini](../../crates/engine-client/scenarios/yr-sandbox/oil-demo-scene.ini)、[oil-demo-rules.ini](../../crates/engine-client/scenarios/yr-sandbox/oil-demo-rules.ini)、[oil-demo-sidebar.ini](../../crates/engine-client/scenarios/yr-sandbox/oil-demo-sidebar.ini) 和 [oil-demo-visuals.ini](../../crates/engine-client/scenarios/yr-sandbox/oil-demo-visuals.ini)。以工作区为当前目录并设置 `VERA_ASSET_ROOT` 后，在 PowerShell 运行：

```powershell
cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox --assets $env:VERA_ASSET_ROOT --scene crates/engine-client/scenarios/yr-sandbox/oil-demo-scene.ini --rules crates/engine-client/scenarios/yr-sandbox/oil-demo-rules.ini --sidebar crates/engine-client/scenarios/yr-sandbox/oil-demo-sidebar.ini --visuals crates/engine-client/scenarios/yr-sandbox/oil-demo-visuals.ini
```

选中工程师，在侧栏点击 **CAPTURE**，再点击相邻的中立油井。油井的规则占地为 2×2；玩家初始资金为 50,000，首次占领后为 51,000，此后每 100 个逻辑帧增加 20（15 TPS 时约 6.67 秒）。如将工程师移远到距离 3 格或更远，选择油井不会完成占领。独立场景复用本地只读素材，不修改默认沙盒。

[自动回归](../../crates/engine-client/tests/oil_demo.rs)加载同一套 INI，检查占地拒绝重叠、侧栏按钮、无效目标、首次及周期收入、阵营资金隔离和录像校验；本机额外验证了引用的 SHP 与调色板可从已有安装读取并解码。画面内鼠标操作仍需按上述步骤手测。

**运行时验收：经典规则模式。** [经典油井配置](../../crates/engine-client/tests/fixtures/classic-rules/retail-oil.ini) 使用同一类占领和周期状态原语，并以 `PresetCompat` 参数配置 2×2 占地和收入；[对应回归](../../crates/engine-client/src/app/session/retail_scene/oil_tests.rs)检查原地图建筑位置映射、旧地图与规则字段不覆盖 Atomic 配置、占地、阵营收入和回放。这一用例与上述独立沙盒场景分别运行。

### 配方 C · 同格触碰工具箱随机奖励（[cell_placement / crate 模式](02-entities-and-world.md)）

```ini
[Entity:Crate]
OccupiesCell=no
Events=CratePickup
[Event:CratePickup]
Event=OnCellContact
Effect=Eff_ChooseWeighted(77,Choice(50,GiveCash),Choice(50,HealUnit)),Eff_DestroyEntity(Self)
[Effect:GiveCash]
Op=Eff_AddCounter(CasterHouse,Money,500)
[Effect:HealUnit]
Op=Eff_Heal(Target,200)
```

### 配方 D · 无产物科技研发 + 一次性研发解锁（[unified_research.ini](../../crates/engine-sim/tests/fixtures/unified_research.ini)）

```ini
[Counter:TechUnlocked]
Scope=House
Min=0
Max=1
Initial=0

[Ability:ResearchAdvancedArmor]
TriggerMode=Active
StartCondition=Cond_CounterLT(OwnerHouse,TechUnlocked,1)
QueueManager=LabQueue
ChargeTime=180
Cost=Money(1000)
CostMode=DuringCharge
Effects=Eff_AddCounter(OwnerHouse,TechUnlocked,1)
```

> 更多回归级示例可直接查阅仓库内六套黄金原稿 [crates/engine-schema/tests/fixtures/rule_compiler/](../../crates/engine-schema/tests/fixtures/rule_compiler/) 与沙盒规则目录 [crates/engine-client/scenarios/yr-sandbox/rules/](../../crates/engine-client/scenarios/yr-sandbox/rules/)。
