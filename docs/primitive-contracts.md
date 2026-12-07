# 原语契约与地图、仿真、表现数据交接

本文是十类原语的接口基线，记录现有静态表示、状态所有权、读写和帧内顺序，并约束 M1 的地图与表现数据交接。状态标记的含义如下。

- **已实现**表示已有相应代码和所列回归，适用范围以本节的具体说明为准。
- **仅编译**表示 INI 可静态解析、校验并编码，不能据此推断仿真行为。
- **待实现**表示阶段交付契约，当前没有对应运行接口或行为保证。

字段权威定义是 [INI 字段读取和约束](../crates/engine-schema/src/rule_compiler/compile.rs)、[强类型表](../crates/engine-schema/src/rule_compiler/typed.rs)、[公共类型](../crates/engine-schema/src/lib.rs)及[具名操作签名](../crates/engine-schema/src/rule_compiler/ops.rs)。本文概述字段类别和交接责任，完整字段、枚举及操作参数以这些文件为准。阶段归属及验收见[路线图](roadmap.md)。

## 公共编译和执行边界

`compile_ini` 与分层 `compile_layers` 共用同一编译流程，产出唯一的不可变强类型 `Rules` 和独立符号信息。`Rules` 内各类别的 ID 是 `u32` 类型化索引，名称和源位置属于符号表。同类别按名称分配 ID，新增其他类别不改变已有类别的分配顺序。实体模板默认自动获得同名标签，可通过全局或实体开关关闭；隐式标签始终注册。预设在编译期展开，生成节经过同一套验证。静态检查涵盖类型、引用、字段约束及同步条件和效果组合环。[编译入口与预设](rule-compiler.md) · [编译回归](../crates/engine-schema/tests/rule_compiler.rs)

`Rules` 使用单一强类型表。数值编码使用小端整数、显式枚举值和类型化 ID，版本见[当前格式](rule-compiler.md)。编码布局变化须更新版本及回归基准，符号信息独立保存。

规则表中的整数一般是 `i64`。计数值和增量的量纲由具体规则决定。已运行的 ECA 周期和信号延迟使用帧，执行时序见事件契约。自动武器的冷却使用帧，射程使用 Q32.32 格数。主动技能的充能等时序目前静态编译。`Appearance.Alpha` 是范围为 0 至 1 的 Q32.32 无量纲值，以 `i64` 原始位存储。仿真位置的 `x`、`y` 使用有符号 Q32.32 `SimFixed`，一个水平世界坐标单位等于一个格边长，地图交接见下文。[定点算术](../crates/engine-math/src/lib.rs)

运行状态由 `engine-sim` 单写者持有。`Sim::try_new` 和地图入口以 `RuntimeUnsupported::{Entity, Event, Counter, Status}` 报告不支持的类型化定义，可用符号表定位 INI。运行器检查实体能力、计数器作用域、已挂载和全局事件，以及从模板或可执行效果可达的状态。[能力检查](../crates/engine-sim/src/events/events/validation.rs)

`step` 先提交命令，复核已经到期的状态验证器，再逐根处理命令事件。整个事件桶提交完成后处理新挂载的状态。随后推进移动、投射物和地格并结算命中，再处理自动武器。普通到期计时器与状态脉冲依次在最后派发，各自结算派生命中。桶内使用共同前态，标签清除优先，计数增量合并后限幅。串联阶段等待本阶段命中与派生事件结算。[仿真入口](../crates/engine-sim/src/lib.rs) · [状态契约](status.md)

派生深度上限为 16，每根最多派生 256 个事件，每帧最多派生 4,096 个事件。提交前按实际变化检查预算，超限时记录诊断，舍弃当前事件的整个写集及该链尚未处理的派生事件，保留先前已提交的事件。帧预算熔断时，跳过其余命令事件根及到期事件根，一次性信号随到期移除，周期事件仍按到期帧继续排程。下一帧重新计预算。命令造成的 `StepError` 可发生在部分状态已经提交之后，并使仿真停止接受新的步进。调用方须丢弃或恢复状态。[事件执行](../crates/engine-sim/src/events/events.rs) · [回放回归](../crates/engine-net/tests/recording.rs)

## 十类原语

### 1. 统一实体

INI 入口为 `[Entity:名称]`，包含 `Tags`、`Components` 及各能力引用。编译结果是 `EntityDef` 和 `TemplateId(u32)`，标签与各类规则引用保留各自的类型化 ID 列表，`Vitality.MaxHP` 是可选非负 `i64`。模板及其标签属于不可变 `Rules`。

**已实现**的运行状态由 `engine-sim` 的 `EntityStore` 管理，包括内部代际槽位、模板、所属 House 与世界姿态。外部以独立注册表分配的 `EntityId` 查询存活、二维位置或完整 `spatial_pose`。`Despawn` 清理稀疏状态并使旧引用失效。`Move` 和 `Patrol` 逐个校验实体存活及发令 House 归属，玩家身份由输入入口绑定。`Spawn`、`Despawn`、`AddCounter` 和 `SetAlliance` 由可信的场景、回放或仿真控制入口提交。生成事件在命令提交后执行，已销毁实体的事件根被跳过。

### 2. 稀疏组件

INI 的 `Entity.Components` 编译为 `Vec<Component>`，其他实体字段按 `Option` 或 ID 列表表达。组件枚举及字段见[类型定义](../crates/engine-schema/src/rule_compiler/typed.rs)。

**已实现**的实体标签使用分页位集，非默认实体计数值与 `Status` 按需挂载，销毁时清理对应条目。初始化支持 `Transform`、`Counters`、`EcaHost`、带生命上限的 `Vitality`、声明式状态及自动 `Weapons`。实体通过 `Locomotor` 引用移动器。投射物使用 `Ballistic`，`GroundTrack`、`GroundWheel` 和 `Infantry` 共用地面移动核心。`CommandQueue` 支持地图移动命令，UI 绑定和外观声明的执行由各自运行器接入。[状态契约](status.md) · [规则编译](rule-compiler.md)

`Cond_HasStatus(Self,Timed)` 仅在所选实体的状态已激活且尚未过期时为真；等待验证、被禁用、过期或不存在时为假。有限状态的只读观察返回剩余帧数与配置总帧数，实体无效、状态未激活、已过期或永久时返回无值。House 条件只读观察使用调用方工作预算，验证和求值分别扣费，并区分预算耗尽与不支持的上下文。[状态和观察回归](../crates/engine-sim/tests/abilities/unified_abilities/priority_status_observation.rs)

### 3. 作用域标签

INI 以 `[Tag:名称]` 声明标签，`Entity.Tags` 挂载初始标签，条件和效果携带 `ActorSelector`、`TagId(u32)` 与布尔值。标签定义与默认模板标签属于 `Rules`，活动标签状态属于 `engine-sim`。

**已实现** Entity、House、Ally、Side 和 Global 标签查询。生成时复制模板标签，事件支持 `Self`、`OwnerHouse`、`OwnerAlliance`、`OwnerSide` 和 `Global` 的标签查询和修改。匹配规则基于事件前态查询，事件提交合并的标签写入后，后续事件才能读取这些变化。联盟切换改变所属联盟，已有状态仍归原联盟。

### 4. 作用域计数器

`[Counter:名称]` 必填 `Scope`、`Min`、`Max`、`Initial`。`CounterDef` 的作用域枚举为 `Entity`、`House`、`Ally`、`Global`，其余三个字段为 `i64`，初值必须处于闭区间内；单位由具体计数器语义决定。

**已实现** Entity、House、Ally 和 Global 计数器状态由 `engine-sim` 持有，通过 `counter` 查询，经 `AddCounter` 或 `Eff_AddCounter` 写入。同一事件对相同目标和计数器的效果增量先合并再限幅，实际变化时派发一个事件。命令事件在整帧命令提交后处理，效果事件排入当前根的广度优先队列。事件主体沿用被修改的作用域。Entity 提供 `Self` 和所属 House，House 提供该 House，Ally 只提供该联盟，Global 只提供全局上下文。模板订阅只匹配 Entity 事件。

### 5. 条件与验证器

`[Condition:名称]` 恰选 `Op`、`All`、`Any` 或 `Not`，编译为 `ConditionDef`、`ConditionOp` 和类型化引用。条件操作携带选择器、标签或计数器 ID、布尔值及 `i64` 比较值。相同操作也可直接写在事件、筛选器等字段中，选择器是操作参数的一部分。

**运行时验收**覆盖 `Cond_Always`、`Cond_EntityAlive`、标签查询、计数器和 `ValueExpr` 比较，以及具名条件的 `Op`、`All`、`Any`、`Not`。单个条件的展开和表达式指令共用 4,096 步上限，超限在仿真初始化时报告不支持。武器与区域筛选还受各自的查询预算约束。事件的条件基于该桶前态求值，验证器各阶段的可读角色见对应契约。[条件回归](../crates/engine-sim/tests/status_and_events/events.rs) · [条件限额](../crates/engine-sim/tests/status_and_events/value_condition_limits.rs)

### 6. 目标筛选

`[Filter:名称]` 的 `AllowRelation`、`RequireTags`、`ForbidTags` 和 `Condition` 编译为 `FilterDef` 的关系枚举、`TagId` 列表及条件操作列表；技能、施放步骤和武器槽通过 `FilterId` 引用。定义属于 `Rules`，拟读取的候选对象和关系属于仿真状态。

**运行时验收**覆盖自动武器槽和事件 `SearchArea` 的候选筛选。筛选器按关系、必需标签、禁止标签、条件的顺序读取实体快照。支持 `Self`、`Ally` 和 `Enemy`，`Neutral` 由运行器报告尚不可执行。区域形状、排序与预算由[区域查询契约](adr-search-filter-cooldown.md)定义。

`SortMode=HighestPriority` 可用 `PriorityTemplates=Tank(10),Worker(-3)` 和 `PriorityTags=Important(5),Exposed(-1)` 设置有符号整数权重。候选分数是匹配模板权重与所有当前匹配标签权重之和，未配置者贡献零；先按分数降序、同分按距离升序、再按句柄排序，之后截取 `MaxTargets`。模板和标签每个候选逐项扣既有区域查询预算，耗尽时整次查询失败且不提交部分结果；其他排序模式不扫描权重。非法引用、重复权重和其他排序模式配置权重均报编译错误。该排序可组合到维修、自动攻击和通用效果器目标选择，筛选依旧由 `Filter` 配置。[规则编译回归](../crates/engine-schema/tests/priority_status.rs) · [运行回归](../crates/engine-sim/tests/abilities/unified_abilities/priority_status_observation.rs)

### 7. 事件、条件与效果

`[Event:名称]` 定义 `Event`、`Condition`、`Effect` 和可选 `Global`，可由 `Entity.Events` 挂载。同步伤害事件还支持 `Order`。`[Effect:名称]` 恰选 `Op`、`Set` 或 `Sequence`。`Set` 将子效果合入同桶，`Sequence` 显式分隔阶段。编译产出 `EventDef`、`EffectDef`、具名操作及类型化 ID，事件的模板订阅在编译链接时建立。事件与操作定义属于 `Rules`，事件队列、诊断和被效果修改的状态属于 `engine-sim`。

事件与自动武器共用效果执行器，具名引用保留原事件角色与桶前态。具名节点受路径和每帧工作预算约束。同桶启动的多个序列按阶段合并。每个阶段产生的事件和伤害结算后才进入下一阶段。序列按代际校验其原始实体角色。跨帧续体单独验收。[串联效果契约](effect-sequences.md)

**运行时验收**涵盖 `OnSpawn`、`OnCounterChanged`、`OnPeriodicTick`、`OnCustomSignal`、同步伤害钩子和投射物到达。生成和计数变化匹配全局规则及实体模板规则。计数变化使用实际被修改的作用域。延迟自定义信号保留排程时的 `Source` 句柄和 `CasterHouse`，到期主体是接收者。通用续体所需的原始 `Target` 保留仍待实现。所有实体角色在使用时校验存活和代际。[延迟信号归属回归](../crates/engine-sim/tests/abilities/caster_attribution.rs)

计时器时长使用正整数帧。全局周期从第 0 帧起算，实体周期从生成帧起算，按全局、实体槽位顺序处理同帧到期。`Eff_ResetTimer(actor,signal,delay)`、`Eff_CancelTimer(actor,signal)` 和 `Eff_AddTimerDuration(actor,signal,delta)` 针对有订阅的实体或全局信号。同桶取消优先，多次重置取最早到期，延长量合并后应用到当前或本桶新建的期限。单独延长需要已有期限。`Cond_TriggeredTimesGTE(actor,signal,count)` 比较该目标实际派发的累计次数。取消或熔断跳过的信号保持计数，实体销毁清除排程和计数。命令根先处理，因此可以在到期帧重置旧信号。[调度回归](../crates/engine-sim/tests/status_and_events/events.rs)

`Eff_SetModifier(target,source,kind,factor)` 和 `Eff_RemoveModifier(target,source,kind)` 对实体按来源保存 Q32.32 非负倍率。同桶同键设值取较小值，移除优先。不同来源按稳定句柄顺序相乘，来源或目标销毁时移除相关记录。战斗和移动已使用 `WeaponDamage`、`DamageTaken`、`MoveSpeed`、`AttackSpeed`、`Range`。活跃状态按稳定顺序在来源修饰器之后贡献倍率，并可挂载周期以及同步伤害响应。[修饰器回归](../crates/engine-sim/tests/status_and_events/events.rs) · [状态契约](status.md)

#### 生命与伤害阶段

`Vitality.MaxHP` 用正整数声明生命上限，`Vitality.Armor` 引用可声明 `Parent` 的护甲，父链至多包含 256 个定义。弹头以 `Verses=Armor(factor)` 表达倍率，继承查表取最近一层的声明，缺省倍率为 1。开火许可来自筛选器。`Eff_DealDamage` 可指定 `Warhead=名称`，负值使用直接恢复语义。

命中按火力、护甲前改写、护甲及受伤倍率、受伤前钩子和可能的致死前拦截推进。同桶不兼容的改写会撤销，`Eff_PreventDeath()` 可保留至少 1 点生命。生命变化触发受击方的 `OnPostTakeDamage`。正生命损失随后触发有效来源模板上的 `OnPostDealDamage`，其 `Self` 和 `Source` 指向攻击者，`Target` 仍绑定受击句柄。死亡钩子在来源侧处理之后执行。`Eff_Heal` 直接在存活目标的生命上限内恢复。`CasterHouse` 可用于来源销毁后的阵营级效果。派生命中沿用原事件根的预算，状态周期恢复在普通伤害结算之后。[伤害契约](damage-primitives.md) · [状态与治疗](status.md)

### 8. 技能

`[Ability:名称]`、`[CastStep:名称]`、`[DataLink:名称]`、`[QueueManager:名称]` 和 `[WeaponSlot:名称]` 表达触发模式、筛选器、冷却和充能、费用模式、多步效果、队列、生产模板与数据链。编译结果是相应 `Def`，字段为可选枚举、布尔值、非负 `i64`、操作列表和类型化 ID。自动武器冷却以帧计，范围使用具名 `SearchArea` 的 Q32.32 半径。

容器进出、挂点、蓝图确认及变形共用占位预检。同桶使用前态预留所有受影响的格；冲突或拓扑预算不足时丢弃整桶。施法重定位与其他改变位置或身份的效果可由 `Sequence` 显式安排先后。[拓扑契约](topology.md)

挂载在武器槽中的自动瞬时伤害和发射实体能力已进入运行时。生产能力支持排队、扣费、出厂和取消，数据链以独立贡献处理 `Keep`、`Detach` 和带显式筛选的 `Transfer`。[生产队列与数据链](production.md) 有地图的主动能力支持充能、三种付费模式、多段选点和取消，按到期帧有界调度，捕获组与重定位在施法阶段直接绑定。[主动技能契约](abilities.md) 槽位筛选在移动后基于同一前态求值，冷却使用到期帧计时器。活动飞行从同一位置快照计算，提交位置后按槽位处理到达事件。发射归属使用发射事件前态。正半径范围伤害共享每帧 65,536 次分块和候选访问预算。[自动武器契约](automatic-weapons.md) · [飞行契约](projectile-flight.md)

### 9. 移动器与指令链

`[Locomotor:名称]` 的 `Mode` 编译为可选 `LocomotorMode`，实体通过 `LocomotorId` 引用。模式枚举在类型表中定义。实体 `CommandQueue` 组件与部分移动效果已有静态名称。

**已实现** 三种地面移动器、`Teleport`、持续可控 `Flight` 和地图上的 `Move`、`Patrol` 命令。地面 `Speed` 为大于 0 且至多 1 格/帧的 Q32.32 数值，默认 1 格/帧。地图场景中的实体在格中心出生。仿真持有可变队列、路径和动态占用，按请求入队帧与句柄排序，并在每帧处理最多 32 个请求。单个单位最多排 8 个目的地，巡逻完成一轮后让已追加的订单先执行。当前地面移动在单线程内按槽位顺序更新临时预留表，计算结束后统一提交位置与持久占用。普通地面移动实际跨格时可触发 `OnCellEntered`。移动和巡逻输入按实体当前位姿及其可用能力判断；持续 `Flight` 的拓扑与碰撞限制见[飞行与碰撞](projectile-flight.md)。[遭遇战底座](skirmish-foundation.md)

`Teleport` 的有效 `MoveSpeed=0` 时保留订单并暂停；恢复正倍率后执行一次瞬移，正倍率不缩放瞬移所需时间。常态 `Flight` 当前不能叠加活体冲量；地面实体的临时冲量沿用现有身份、占格释放与安全落地规则。

一次移动若在同帧依次穿过多个格，`OnCellEntered` 为每个实际进入的格分别保留事件格，使用事件格的效果读取该次经过的格。`Self` 的位置查询读取该帧提交后的实际位姿，不会替换为事件格。

直线移动的 `Stop` 停在当前实占格内的位置，正常到达目的地时仍停在格中心；绕障时若已预约下一格，停止命令先完成该预约再停下。

### 10. 数据驱动 UI 与视觉

`[UiBinding:名称]` 将 `EntityCounter` 的当前值和区间绑定到具名 `[UiSlot:名称]`。生命值来自实体的 `Vitality`。护盾等附加读数通过同一计数器绑定输出，由客户端选择槽位和显示方式。实体的 `Appearance.Alpha` 编译为 Q32.32，由客户端读取。

`RenderFramePacket` 输出代际句柄、模板、绝对姿态、蓝图待放置标记、主体朝向、可选炮塔朝向和传送序号。插值只发生在句柄与传送序号都相同的两份快照之间。炮塔可作为独立挂件使用自身姿态，专用炮塔朝向当前留空。瞬态观察在帧内捕获实际提交的开火、弹体发射和到达位置。客户端可按武器声明将端点用于 `FireFLH` 和即时光束，按到达位置产生爆炸，并为已配置的声音生成触发。交接按帧和帧内顺序传递，记录上限触发时有显式诊断。观察关闭时不分配缓冲，并沿用相同的仿真哈希与录像。

`UiBindingPacket` 以应用绑定的观察 House 为范围，输出显式订阅的本 House 计数器、该 House 的选中实体、独立生产队列和共享队列。共享队列可在零工厂时观察。进度读取生产或技能实际使用的工作时钟，区分排队、暂停、未分派和待出厂重试。技能另输出目标阶段或冷却截止帧。`[UiButton:名称]` 的面板、排序权重、显隐和启用条件由只读观察求值，缺少绑定上下文或预算不足时给出诊断。侧栏绘制、按钮执行和动态授予随可玩切片接入。[路线图](roadmap.md#m4a-最小可玩垂直切片)

## M1 地图、仿真与表现快照交接

本节定义从 M1 地图交接延伸到 M2 世界高度的最小数据语义。`engine-map` 已提供只读地图导入及通行查询，表现快照与移动的交付状态见[路线图](roadmap.md#m1-真实地图移动与表现快照)。[地图模块](../crates/engine-map/src/lib.rs) · [表现协议模块](../crates/engine-render-proto/src/lib.rs)

| 数据 | 所有者 | 消费和写入边界 |
| --- | --- | --- |
| 格网坐标、地面高度、静态通行性 | `engine-map` | 格网 `x`、`y` 各为有符号 `i32`，地面高度为有符号 `i16` 离散高度级，地面静态阻挡为 `bool`，`true` 表示阻挡。地图加载后向仿真提供只读查询，仿真不修改静态地图。导入器负责将源地图几何、轴向和高度转换到此约定。 |
| 世界位置、动态占用、指令队列 | `engine-sim` | `x`、`y`、绝对 `z` 都是有符号 Q32.32 世界格数，一级地图高度等于 13/32 世界格。该比例是 VERA 的选择，不代表原版兼容性。客户端每级投影 15 像素，实体与地形共用标尺。`Layer` 区分地面、空中和预留的地下层，`surface_id` 目前取 0。地面高度在实际位置跨格提交时对齐所在格。仿真独占状态写入并按确定性顺序处理移动和占用，`Sim::spatial_pose` 返回完整实体姿态。 |
| 帧号、实体 ID、位置、朝向、所属 House、外观资源引用的快照 | `engine-render-proto` | 帧号为 `u64`，实体 ID 是供选择与提交命令使用的不透明 `u64`。`x`、`y`、绝对 `z` 各为有符号 Q32.32，空间层和 `u16` 表面 ID 随实体透传，House ID 为 `u32`，外观资源引用为可选的本局 `u32` 索引。朝向为 `u16` 周角，0 指向格网正 `x`，数值增加时转向格网正 `y`，65536 个等分为一整周。应用在完整帧提交后发布只读快照，保留仿真的规范枚举顺序。 |

世界坐标原点 `(0,0)` 位于格子 `(0,0)` 的双轴低坐标角点。格子 `(i,j)` 覆盖 `[i,i+1) × [j,j+1)`，中心为 `(i+0.5,j+0.5)`。世界坐标分别沿两轴向负无穷取整得到格坐标，负数也遵守该规则。坐标恰在整数边界时归入该轴正方向的下一个格子。源地图几何、轴向和高度到此坐标系的实际转换由导入器负责。

这些字段约定面向进程内交接，回放编码单独管理。历史 M1 验收和当前阶段验证范围见[路线图](roadmap.md)。
