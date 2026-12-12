# 07 · 预设与纯 INI 机制配方

> 适用于 Rules V46 / State Hash V60 / Replay V60 / `.vrules` V3。

引擎内置少量基础示范预设；Mod 作者也可用纯 INI 定义和调用自己的预设。预设在编译时展开成普通原子规则，不要求玩家编写源码。

## 1. 自定义预设与跨节挂载

同一字段的多个默认值按目标类型比较。例如整数时长 `Calc(Add(1,1))` 与 `2` 相等，负数时长在编译时拒绝。原生显式字段优先。参见[默认值与规则包回归](../../crates/engine-schema/tests/calculation.rs)。

以下原稿由 [跨节编译测试](../../crates/engine-schema/tests/preset_cross_section.rs)直接编译，属于**静态编译验收**：

```ini
[Preset:Drive]
HostKinds=Locomotor
Arguments=Speed
Required=Speed
Positional=Speed
Type.Speed=Fixed
Bindings=DriveMode,DriveSpeed
[PresetBinding:DriveMode]
Select=Self
Field=Mode
Value=Ground
[PresetBinding:DriveSpeed]
Select=Self
Field=Speed
Value=${Speed}
[PresetCompat:OldDrive]
HostKinds=Locomotor
Preset=Drive
Map.Speed=OldSpeed
[Locomotor:Walk]
@Preset=Drive(50)
```

- `@Preset` 可挂在 `[Entity:*]`、`[Ability:*]`、`[Effect:*]` 和 `[Locomotor:*]`。`HostKinds` 指定允许的宿主类型列表；省略时仅允许实体。`PresetCompat` 的 `HostKinds` 独立指定，省略同样仅匹配实体。
- `${Section}` 是宿主名，`${SectionKind}` 是宿主节类型；例如 `Ability:Gun` 与 `Effect:Gun` 分别得到 `Ability_Gun` 和 `Effect_Gun` 前缀。实体中 `${Entity}` 继续指实体名，其他宿主使用它会报错。这三个名字不能声明为普通参数。
- `Arguments`、`Required`、`Positional` 定义参数；`Type.<参数>` 支持 `Name`、`Int`、`Fixed`、`Bool`、`List`。数值可设 `Min.`/`Max.`，默认值可引用已绑定变量和此前声明的参数。位置参数必须位于具名参数之前。
- `PresetSection` 用 `Kind` 和 `Name` 创建具名节。相同类型和名称的生成节发生冲突时报错；`Ensure=yes` 仅允许与已有节对应字段一致的共享定义。不同宿主类型同名时，建议在生成名称包含 `${SectionKind}`。
- 向 `PresetPack` 使用者公开共享名称时，必须同时设置 `PublicName=yes`、`Ensure=yes`，且 `Kind` 为 `Tag` 或 `UiSlot`；其余模板与内部节名默认匿名。库中默认参数引用的私有节仍按匿名引用保留语义。
- 预设库作者可用 `@Private(...)` 显式标注私有引用，例如 `Event=OnCustomSignal(@Private(${Entity}_HiddenSignal))`。该标记用于离线预设库输入，展开后的普通 Mod INI 不使用它；编译器会对无法安全判断的裸名称报告歧义。[测试原稿与匿名化回归](../../crates/engine-schema/tests/preset_pack.rs)覆盖这一信号及默认参数私有引用。
- `PresetBinding.Select=Self` 指向宿主，`Tag:<标签>` 选择实体。缺省 `Mode=Default` 仅补缺。宿主显式原生字段优先，多个预设对缺省字段给出冲突值会报告来源。列表拼接须显式指定 `Append` 或 `Prepend`，按元素稳定合并。
- 每种宿主上一个预设只允许一组裸键映射。不同映射不得抢占同一键、原生字段或组件前缀、保留指令与退役键。跨层裸键仅覆盖同名键。同节同预设混用裸键与 `@Preset` 即使跨层也会失败。

### 编译期定点运算

`PresetBinding.Value` 可对数值字段或 `Vector3` 分量写 `Calc(...)`。形参须声明为 `Int` 或 `Fixed`。表达式支持二元 `Add/Sub/Mul/Div/Min/Max`、三元 `Clamp`、一元 `Neg`。使用 Q32.32 和受检查的 i128 中间值，除法向零截断，最终写入时检查字段范围。深度最多 16 层，每式最多 128 个节点，拒绝除零、溢出及参数注入。见[静态编译测试](../../crates/engine-schema/tests/calculation.rs)和[内置定义](../../crates/engine-schema/src/rule_compiler/presets.ini)。

### V1-3 迁移表

| 旧写法 | 当前写法 |
| --- | --- |
| `PresetBinding.Mode=Legacy` | 缺省补值，列表改用显式拼接 |
| 移动器的 `SubCellSlots` | 移到实体，缺省 1 |
| `QueueManager.Mode` | 删除，串行用缺省工位，独立声明容量和并发数 |
| `CastStep.Range` | 移除无效字段，范围由能力与目标筛选约束 |
| `Trajectory=Linear` | `LinearMotion` 或 `Linear.Speed` |
| `Trajectory=Guided` | `GuidedMotion` 或 `Guided.Speed` 与 `Guided.TurnRate` |
| `Trajectory=Arc` 和移动器 `Height` | `ArcMotion` 或 `Arc.Height` 与 `Arc.Frames`，重力按 8 倍高度除以帧数平方计算 |
| `Trajectory=Vertical` | `VerticalMotion` 或 `Vertical.Height`、可选 `Vertical.Speed`，水平初向，延迟一帧追踪 |
| `Trajectory=Raise` | `RaiseMotion` 或 `Raise.Height`、可选 `Raise.Speed`，无目标初向 |
| `BallisticAim=yes`、布尔 `InitialAim` | 选择 `InitialAim=Ballistic` 或显式 `None/Full/Horizontal` |
| `TwoCellArc`、`CarryOverResidual` | 改用格内弧，删除结转开关 |
| `SearchClosure`、`DirectionTiebreak`、`RouteAroundSearchBudget` | 删除三键，参见[进阶寻路参数](03-movement-and-map.md#进阶寻路参数) |

[五类弹道静态编译用例](../../crates/engine-schema/tests/projectile_flight.rs)对照底层字段与预设。运动器宿主保留 `Mode=Ballistic`。

```ini
[Locomotor:Shell]
Mode=Ballistic
Arc.Height=1
Arc.Frames=4
```

等价调用为 `@Preset=ArcMotion(Height=1,Frames=4)`，展开后得到 `InitialAim=Ballistic`、`FlightTime=4` 和 `Gravity=0.5`。

## 2. 内置基础示范

| 预设 | 宿主与说明 |
| :--- | :--- |
| `Primary(Ability)` / `Primary=<能力>` | 实体主武：将能力前置到 `Abilities`；能力本身的 `SearchArea`、筛选和效果须由作者配置。 |
| `Secondary(Ability)` / `Secondary=<能力>` | 实体副武：将能力追加到 `Abilities`。自动武器按该列表顺序选择；重复能力会报编译错误。 |
| `StandardShield(Max,...)` | 实体护盾：前置伤害事件、计数器、延迟回复及状态条。 |
| `PointDefense(Range,Period=15)` | 实体点防御：定时扫描 `Interceptable` 敌方空中实体并销毁。 |
| `Splash(Radius=...,Damage=...,PercentAtMax=0.5,Center=TargetCell)` | 效果：生成地面圆柱搜索、距离衰减表达式和伤害叶节点；`Center` 也可设为 `Self` 或 `Target`。本示范不指定弹头。 |
| `Crush()` | 实体：添加 `AtomicCrusher` 标签和接触销毁事件，并注册 `AtomicCrushable` 标签。作者还须在 `[Pathfinding]` 显式配置敌方 `Prospective` 规则，目标须带 `AtomicCrushable`。其他接触规则应避免对友方触发此事件。 |

以下片段来自 [基础预设回归原稿](../../crates/engine-sim/tests/fixtures/basic-presets.ini)；[对应运行时测试](../../crates/engine-sim/tests/preset_examples.rs)验收敌方接触、友方保留、空地范围及距离衰减：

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
Field=Speed
Value=100
[Locomotor:TankMove]
@Preset=GroundMove()
[Entity:Tank]
Locomotor=TankMove
@Preset=Crush()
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
Mode=Append
Value=Eff_AddCounter(OwnerHouse,PulseCount,1)
[Ability:Pulse]
TriggerMode=Active
CastSteps=Choose
@Preset=CountPulse()
[CastStep:Choose]
Input=Cell
Effects=Blast
[Effect:Blast]
@Preset=Splash(Radius=2,Damage=40,PercentAtMax=0.5)
```

`StandardShield` 的 `BarColor` 决定状态条槽名；实际颜色由客户端配置。复杂示范如护甲护盾、吸血与反伤保留在测试专用 [test-mechanics-presets.ini](../../crates/engine-schema/tests/fixtures/test-mechanics-presets.ini)，Mod 可依据该原稿自行定义；它们不再属于内置库。

**运行时验收：yr-sandbox 独立场景。** [场景](../../crates/engine-client/scenarios/yr-sandbox/preset-demo-scene.ini)与[规则](../../crates/engine-client/scenarios/yr-sandbox/preset-demo-overrides.ini)以 `Crush` 挂载轻型车辆，以 `Splash` 在出生时造成一次范围伤害。以工作区为当前目录并设置 `VERA_ASSET_ROOT` 后运行：

```powershell
cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox --assets $env:VERA_ASSET_ROOT --scene crates/engine-client/scenarios/yr-sandbox/preset-demo-scene.ini --rules crates/engine-client/scenarios/yr-sandbox/preset-demo-rules.ini
```

场景启动后，靠近范围中心一格和两格的敌方步兵生命分别为 30 和 40（初始 60）。选择轻型车辆并命令其驶向附近敌军步兵所在格，步兵应被接触销毁；再命令其驶向友军步兵所在格，友军应存活并保有占格。[自动回归](../../crates/engine-client/tests/preset_demo.rs)加载同一规则与场景，检查生命、敌军接触次数及友军占格；画面内操作仍需手测。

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

<a id="yr-core"></a>

### 盟苏遭遇战的 yr-core 预设库

**静态编译和运行时验收。** 从[完整入口](../../crates/engine-client/scenarios/skirmish-pack/rules.ini)开始改包。[库入口](../../crates/engine-client/scenarios/skirmish-pack/yr-core/library.ini)定义预设和裸键，[宿主入口](../../crates/engine-client/scenarios/skirmish-pack/rules/rules.ini)组装实际规则。主仓保留两者的明文。分发时可把库或运行规则单独打包。

| 从哪里开始 | 作者写法与约束 |
| --- | --- |
| [基地车](../../crates/engine-client/scenarios/skirmish-pack/rules/yards.ini)和[步兵](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini) | `YRTransform` 使用 `Transform.Into`，格偏移 `Transform.X` / `Transform.Y` 缺省为零。展开与收起独立给出目标和偏移，保留生命比例。 |
| [建造与训练](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | `YRBuild` 和 `YRTrain` 分别以 `Build.*` 和 `Train.*` 声明产物、队列、价格、帧数。训练额外向集结点移动。`YRGrant` 用于免费赠车。科技前置及按钮顺序由宿主指定。 |
| [建造厂](../../crates/engine-client/scenarios/skirmish-pack/yr-core/yards.ini)和[建筑](../../crates/engine-client/scenarios/skirmish-pack/yr-core/structures.ini) | `YRYard` 生成独立建筑与防御队列。`YRFactory` 生成训练队列和出口。同名队列通过 `Ensure=yes` 复用，几何冲突会报错。`YRPlant` 计算受损发电量，产线用 `@Preset=YRLowPower()` 绑定[低电降速](../../crates/engine-client/scenarios/skirmish-pack/yr-core/power.ini)。 |
| [建筑实例](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini)和[防御实例](../../crates/engine-client/scenarios/skirmish-pack/rules/s3-1b-defense.ini) | `YRRefinery` 绑定并发起赠车技能，`YRRadar` 落地后提供雷达标签。`YRDefense` 与 `YRPoweredDefense` 区分耗电。`YRWall` 是可建造蓝图，`YRMapWall` 只提供地图围墙的几何与耐久。 |
| [采矿与油井](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) | `YRMiner` 生成两种载荷计数器、采集与卸货事件，并配置往返路线。`YROil` 将 `Oil.Award`、`Oil.Income`、`Oil.Period` 分别用于首次占领奖励、周期收入和间隔。 |
| [共享晋升](../../crates/engine-client/scenarios/skirmish-pack/yr-core/veterancy.ini) | `YRRank` 以 `Rank.Counter` 指定经验计数器，缺省 3 / 6 次合格击杀晋升。军衔标签及状态由[宿主](../../crates/engine-client/scenarios/skirmish-pack/rules/veterancy.ini)公开。 |
| [移动器](../../crates/engine-client/scenarios/skirmish-pack/yr-core/motion.ini) | `YRDrive` 提供紧弯和速度、转向裸键。`YRCannon` 用 `Calc` 将偏移和重力按每格 256 单位换算，仍由原生运动器求解。裸键、显式调用和原语的等价示例见[测试原稿](../../crates/engine-client/tests/yr_core_equivalence.rs)。 |

库按需生成节。宿主负责声明引用的外部符号，如资金、电力计数器、建造条件、资源类型、目标过滤器、军衔状态和 UI 绑定。复用单个预设时一并核对它引用的宿主符号。若 `Name` 完全来自一个形参，则在展开时检查实际重名；带私有前后缀的模板仍须在打包前排除潜在碰撞。

**从仓库根目录构建和验证**。下例用 PowerShell，输出目录与明文包分离。

```powershell
cargo build --locked --release -p engine-client --no-default-features --features app --bin vera-headless
$exe = './target/release/vera-headless'
$pack = './crates/engine-client/scenarios/skirmish-pack'
$out = './target/yr-core'
New-Item -ItemType Directory -Force -Path $out | Out-Null
& $exe export preset "$pack/yr-core/library.ini" "$out/yr-core.vrules"
& $exe export skirmish $pack "$out/skirmish.vrules"
& $exe export skirmish "$pack/rules" "$out/mounted.vrules" --presets "$out/yr-core.vrules"
cargo test --locked -p engine-client --no-default-features --features app --test yr_core_equivalence
```

挂载时只传宿主目录，避免重复引入库。`yr-core.vrules` 是编译输入，`skirmish.vrules` 和 `mounted.vrules` 都是带公开绑定的运行包。CnCNet 的分发文件名见[规则包说明](../reference/cncnet-and-testing.md)。门禁用独立进程导出，再对比三条输入路径的规则字节、公开绑定和逐帧状态。

### 原创预设库的编译与运行验收

**静态编译和运行时验收。** 示例的完整原稿为 [预设库 library.ini](../../crates/engine-client/tests/fixtures/vrules-equivalence/library.ini) 和 [Mod 规则 rules.ini](../../crates/engine-client/tests/fixtures/vrules-equivalence/rules.ini)，均为仓库原创示例。库公开 `PulseShot`、`SteadyDrive`、`SpawnMeter` 及其参数签名，以及 `Drive.Speed`、`Meter.Limit` 两个兼容键；Mod 在技能、运动器和实体节使用它们。库内模板、绑定及生成的内部逻辑名称不属于公开签名。

[自动回归](../../crates/engine-client/tests/vrules_equivalence.rs)分别从明文库直接挂载 Mod、从磁盘读取 `PresetPack` 再挂载同一 Mod，以及从磁盘直接加载 `RuntimeRules`。两种地图布置各运行 500 帧，逐帧比较完整 `RenderFramePacket` 和 `state_hash`，并比较当前规则（Rules V46 / `.vrules` V3）字节及指纹；用例还断言实体预设的计数器与出生事件、运动器移动、技能开火和伤害表现实际发生。额外的 `--strip-all` 等价路径使用已知数值 ID 启动，验证无符号运行。

测试同时检查包内不含库源路径、注释或私有模板名，完全剥离的包不含规则节名称；作者缺失、越界和类型错误的参数诊断指向 Mod 中对应行。库模板中表达式引用私有生成名称时，使用示例中的 `@Private(...)`；Mod 中需要供外部配置引用的规则节使用 `@PublicBinding=yes` 发布名称。默认 `RuntimeRules` 保留已发布绑定；完全剥离后不再提供这些名称，依赖名称组装场景的入口需要默认模式。另有回归验证内置护盾 `Ensure=yes` 自动生成的 `StatusBar_Blue` 在三路加载后仍可由 `[Meter:StatusBar_Blue]` 绑定并显示实际计数。

规模工具支持向 `mixed-combat-off/on`、`fog-1/4` 和 `m54-{mixed|fog}-{1|4|8}-{off|on}[-serial]` 注入带公开绑定的运行规则包。缩小规模的混战和雾战已比较原始规则与包加载的每帧哈希；32 玩家、20,000 实体的性能和跨平台结果仍按远端规模验收记录。
