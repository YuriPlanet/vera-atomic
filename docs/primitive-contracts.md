# 原语契约与地图、仿真、表现数据交接

本文是十类原语的接口基线，记录现有静态表示、状态所有权、读写和帧内顺序，并约束 M1 的地图与表现数据交接。状态标记的含义如下。

- **已实现**表示已有相应代码和所列回归，适用范围以本节的具体说明为准。
- **仅编译**表示 INI 可静态解析、校验并编码，不能据此推断仿真行为。
- **待实现**表示阶段交付契约，当前没有对应运行接口或行为保证。

字段权威定义是 [INI 字段读取和约束](../crates/engine-schema/src/rule_compiler/compile.rs)、[强类型表](../crates/engine-schema/src/rule_compiler/typed.rs)、[公共类型](../crates/engine-schema/src/lib.rs)及[具名操作签名](../crates/engine-schema/src/rule_compiler/ops.rs)。本文概述字段类别和交接责任，完整字段、枚举及操作参数以这些文件为准。阶段归属及验收见[路线图](roadmap.md)。

## 公共编译和执行边界

`compile_ini` 与分层 `compile_layers` 共用同一编译流程，产出唯一的不可变强类型 `Rules` 和独立符号信息。`Rules` 内各类别的 ID 是 `u32` 类型化索引，名称和源位置属于符号表。同类别按名称分配 ID，新增其他类别不改变已有类别的分配顺序。实体模板自动获得同名标签。预设在编译期展开，生成节经过同一套验证。静态检查涵盖类型、引用、字段约束及同步条件和效果组合环。[编译入口与预设](rule-compiler.md) · [编译回归](../crates/engine-schema/tests/rule_compiler.rs)

`Rules` 使用单一强类型表。数值编码为 V12，包含护甲、弹头、武器槽、飞行、地格调度、区域定义与状态，开头为 `56 41 00 0C`，使用小端整数、显式枚举值和类型化 ID。编码布局变化须更新版本及回归基准，符号信息独立保存。[数值编码](../crates/engine-schema/src/rule_compiler/encode.rs)

规则表中的整数一般是 `i64`。计数值和增量的量纲由具体规则决定。已运行的 ECA 周期和信号延迟使用帧，执行时序见事件契约。自动武器的冷却使用帧，射程使用 Q32.32 格数。主动技能的充能等时序目前静态编译。`Appearance.Alpha` 是范围为 0 至 1 的 Q32.32 无量纲值，以 `i64` 原始位存储。仿真位置的 `x`、`y` 使用有符号 Q32.32 `SimFixed`，一个水平世界坐标单位等于一个格边长，地图交接见下文。[定点算术](../crates/engine-math/src/lib.rs)

运行状态由 `engine-sim` 单写者持有。`Sim::try_new` 以 `RuntimeUnsupported::{Entity, Event, Counter}` 的类型化 ID 报告不支持的配置，可用符号表查源。所有计数器定义都检查作用域，实体能力及已挂载或全局事件按运行器支持范围检查，未挂载且非全局的事件不因此触发拒绝。通过静态编译并不保证可初始化仿真。[能力检查](../crates/engine-sim/src/events/validation.rs)

`step` 先推进帧号，按输入顺序提交全部命令，再按命令产生的顺序逐根处理事件，随后推进移动、投射物和地格效果并结算伤害，再处理自动武器，最后派发到期计时器并结算它们产生的伤害。每根的普通派生事件按广度优先处理。串联阶段还等待阶段内产生的伤害和后续事件结算。同桶规则从共同前态求值后合并写入，标签清除优先，计数增量合并后限幅。先后依赖通过显式事件阶段或串联事件表达。[仿真入口](../crates/engine-sim/src/lib.rs) · [事件回归](../crates/engine-sim/tests/simulation.rs)

派生深度上限为 16，每根最多派生 256 个事件，每帧最多派生 4,096 个事件。提交前按实际变化检查预算，超限时记录诊断，舍弃当前事件的整个写集及该链尚未处理的派生事件，保留先前已提交的事件。帧预算熔断时，跳过其余命令事件根及到期事件根，一次性信号随到期移除，周期事件仍按到期帧继续排程。下一帧重新计预算。命令造成的 `StepError` 可发生在部分状态已经提交之后，并使仿真停止接受新的步进。调用方须丢弃或恢复状态。[事件执行](../crates/engine-sim/src/events.rs) · [回放回归](../crates/engine-net/tests/recording.rs)

## 十类原语

### 1. 统一实体

INI 入口为 `[Entity:名称]`，包含 `Tags`、`Components` 及各能力引用。编译结果是 `EntityDef` 和 `TemplateId(u32)`，标签与各类规则引用保留各自的类型化 ID 列表，`Vitality.MaxHP` 是可选非负 `i64`。模板及其标签属于不可变 `Rules`。

**已实现**的运行状态由 `engine-sim` 的 `EntityStore` 管理，包括内部代际槽位、模板、所属 House 和二维定点位置。外部使用独立注册表分配的 `EntityId` 枚举实体并查询存活和位置。`Despawn` 清理稀疏状态并使旧引用失效。玩家输入 `Move` 和 `Patrol` 携带发令 House，在提交时校验所有实体存活及 House 归属。玩家身份由输入入口绑定。`Spawn`、`Despawn`、`AddCounter` 和 `SetAlliance` 是可信的场景、回放或仿真控制命令，由对应入口提交。生成事件在命令提交后执行，已销毁实体的事件根被跳过。

### 2. 稀疏组件

INI 的 `Entity.Components` 编译为 `Vec<Component>`，其他实体字段按 `Option` 或 ID 列表表达。组件枚举及字段见[类型定义](../crates/engine-schema/src/rule_compiler/typed.rs)。

**已实现**的实体标签使用分页位集，非默认实体计数值使用稀疏集合，反向索引支持实体清理。这些可变数据属于 `engine-sim`。初始化支持 `Transform`、`Counters`、`EcaHost` 及带生命上限的 `Vitality`。投射物使用 `Locomotor_Ballistic`，可声明 `Collider`。地图场景支持 `Locomotor_Track`、`CommandQueue` 和自动 `Weapons`，各自校验挂载字段和可执行范围。读写经仿真查询、命令及已支持事件效果发生，顺序遵循公共帧规则。UI 绑定和外观声明可进入规则表，具体行为由对应运行器接入。

### 3. 作用域标签

INI 以 `[Tag:名称]` 声明标签，`Entity.Tags` 挂载初始标签，条件和效果携带 `ActorSelector`、`TagId(u32)` 与布尔值。标签定义与默认模板标签属于 `Rules`，活动标签状态属于 `engine-sim`。

**已实现** Entity、House、Ally、Side 和 Global 标签查询。生成时复制模板标签，事件支持 `Self`、`OwnerHouse`、`OwnerAlliance`、`OwnerSide` 和 `Global` 的标签查询和修改。匹配规则基于事件前态查询，事件提交合并的标签写入后，后续事件才能读取这些变化。联盟切换改变所属联盟，已有状态仍归原联盟。

### 4. 作用域计数器

`[Counter:名称]` 必填 `Scope`、`Min`、`Max`、`Initial`。`CounterDef` 的作用域枚举为 `Entity`、`House`、`Ally`、`Global`，其余三个字段为 `i64`，初值必须处于闭区间内；单位由具体计数器语义决定。

**已实现** Entity、House、Ally 和 Global 计数器状态由 `engine-sim` 持有，通过 `counter` 查询，经 `AddCounter` 或 `Eff_AddCounter` 写入。同一事件对相同目标和计数器的效果增量先合并再限幅，实际变化时派发一个事件。命令事件在整帧命令提交后处理，效果事件排入当前根的广度优先队列。事件主体沿用被修改的作用域。Entity 提供 `Self` 和所属 House，House 提供该 House，Ally 只提供该联盟，Global 只提供全局上下文。模板订阅只匹配 Entity 事件。

### 5. 条件与验证器

`[Condition:名称]` 恰选 `Op`、`All`、`Any` 或 `Not`，编译为 `ConditionDef`、`ConditionOp` 和类型化引用。条件操作携带选择器、标签或计数器 ID、布尔值及 `i64` 比较值。相同操作也可直接写在事件、筛选器等字段中，选择器是操作参数的一部分。

**运行时验收**：已挂载事件支持 `Cond_Always`、`Cond_EntityAlive`、标签查询、计数器比较及具名条件的 `Op`、`All`、`Any`、`Not`。条件以非递归方式求值；展开超过 4,096 步的配置在仿真初始化时报告不支持。一个事件的所有条件基于该事件前态求值，随后提交效果。[可直接编译的 INI 与运行断言](../crates/engine-sim/tests/events.rs)

### 6. 目标筛选

`[Filter:名称]` 的 `AllowRelation`、`RequireTags`、`ForbidTags` 和 `Condition` 编译为 `FilterDef` 的关系枚举、`TagId` 列表及条件操作列表；技能、施放步骤和武器槽通过 `FilterId` 引用。定义属于 `Rules`，拟读取的候选对象和关系属于仿真状态。

**运行时验收**覆盖自动武器槽和事件 `SearchArea` 的候选筛选。筛选器按关系、必需标签、禁止标签、条件的顺序读取实体快照。支持 `Self`、`Ally` 和 `Enemy`，`Neutral` 由运行器报告尚不可执行。区域形状、排序与预算由[区域查询契约](adr-search-filter-cooldown.md)定义。

### 7. 事件、条件与效果

`[Event:名称]` 定义 `Event`、`Condition`、`Effect` 和可选 `Global`，可由 `Entity.Events` 挂载。`[Effect:名称]` 恰选 `Op`、`Set` 或 `Sequence`。`Set` 将子效果合入同桶，`Sequence` 显式分隔阶段。编译产出 `EventDef`、`EffectDef`、具名操作及类型化 ID，事件的模板订阅在编译链接时建立。事件与操作定义属于 `Rules`，事件队列、诊断和被效果修改的状态属于 `engine-sim`。

事件和自动武器可以引用由 `Op` 链接到运行器已支持叶操作的具名效果；引用保留原事件角色和桶前态。事件解析的具名节点受到每条路径与每帧工作预算约束。事件还可引用 `Sequence`。同桶启动的多个序列按阶段合并，阶段内提交产生的事件和伤害全部结算后再进入下一阶段。序列使用原事件角色并按代际校验实体。自动武器仍执行单一开火叶；跨帧续体单独验收。[串联效果契约](effect-sequences.md)

**运行时验收**涵盖 `OnSpawn`、`OnCounterChanged`、`OnPeriodicTick`、`OnCustomSignal` 和标签、计数器写入。生成和计数变化匹配全局规则及实体模板规则。`Source`、`Target` 的显式绑定会校验实体存活和代际。命令生成、计数变化和到期计时事件仅绑定主体。伤害、地格信号和投射物事件按各自契约提供来源和目标。计数变化使用实际被修改的作用域。

计时器时长使用正整数帧。全局周期从第 0 帧起算，实体周期从生成帧起算，按全局、实体槽位顺序处理同帧到期。`Eff_ResetTimer(actor,signal,delay)`、`Eff_CancelTimer(actor,signal)` 和 `Eff_AddTimerDuration(actor,signal,delta)` 针对有订阅的实体或全局信号。同桶取消优先，多次重置取最早到期，延长量合并后应用到当前或本桶新建的期限。单独延长需要已有期限。`Cond_TriggeredTimesGTE(actor,signal,count)` 比较该目标实际派发的累计次数。取消或熔断跳过的信号保持计数，实体销毁清除排程和计数。命令根先处理，因此可以在到期帧重置旧信号。[调度回归](../crates/engine-sim/tests/events.rs)

`Eff_SetModifier(target,source,kind,factor)` 和 `Eff_RemoveModifier(target,source,kind)` 对实体按来源保存 Q32.32 非负倍率。同桶同键设值取较小值，移除优先。不同来源按稳定句柄顺序相乘，来源或目标销毁时移除相关记录。当前支持 `WeaponDamage`、`DamageTaken`、`MoveSpeed`、`AttackSpeed`、`Range` 的配置、查询和哈希，战斗和移动的消费路径按阶段接入。[修饰器回归](../crates/engine-sim/tests/events.rs)

#### 生命与伤害阶段

`Vitality.MaxHP` 用正整数声明生命上限，`Vitality.Armor` 引用可声明 `Parent` 的护甲，父链至多包含 256 个定义。弹头以 `Verses=Armor(factor,acquire,retaliate,force)` 分别表达倍率和三种许可。继承查表取最近一层的声明，缺省为倍率 1 和允许。`Eff_DealDamage` 可携带弹头引用，负值恢复生命并按上限截断。

一次命中依次应用火力、护甲和受伤倍率，再运行受击前拦截。同桶可共同拦截一个计数器，命中同时要求从不同计数器拦截时会诊断并舍弃该桶写入。剩余伤害达到当前生命时进入致死前拦截，`Eff_PreventDeath()` 将本次结算的生命下限设为 1。生命变化触发 `OnPostTakeDamage`，死亡触发 `OnDeath` 后释放实体。伤害阶段将被击实体绑定为 `Self` 和 `Target`，存活且代际有效的来源绑定为 `Source`。派生伤害的各阶段沿用原事件根的预算。熔断后，先前已接收的命中仍可结算基础伤害，受熔断影响的后续规则跳过。移动、投射物、地格和自动武器阶段的命中先于到期恢复，计时阶段生成的命中在当帧收尾结算。[伤害原语检视](damage-primitives.md) · [伤害回归](../crates/engine-sim/tests/damage.rs)

### 8. 技能

`[Ability:名称]`、`[CastStep:名称]`、`[DataLink:名称]`、`[QueueManager:名称]` 和 `[WeaponSlot:名称]` 表达触发模式、筛选器、冷却和充能、费用模式、多步效果、队列、生产模板与数据链。编译结果是相应 `Def`，字段为可选枚举、布尔值、非负 `i64`、操作列表和类型化 ID。自动武器冷却以帧计，旧 `Range` 编译成圆柱 `SearchArea` 的 Q32.32 半径。

挂载在武器槽中的自动瞬时伤害和发射实体能力已进入运行时。槽位筛选在移动后基于同一前态求值，冷却使用到期帧计时器。活动飞行从同一位置快照计算，提交位置后按槽位处理到达事件。正半径范围伤害共享每帧 65,536 次分块和候选访问预算，耗尽时诊断并丢弃当前事件桶或自动开火意图。主动施放、付费、取消、技能状态机和数据链在 M3 定义并验收。[自动武器契约](automatic-weapons.md) [飞行契约](projectile-flight.md)

### 9. 移动器与指令链

`[Locomotor:名称]` 的 `Mode` 编译为可选 `LocomotorMode`，实体通过 `LocomotorId` 引用。模式枚举在类型表中定义。实体 `CommandQueue` 组件与部分移动效果已有静态名称。

**已实现** GroundTrack 和地图上的 `Move`、`Patrol` 命令。`Speed` 为大于 0 且至多 1 格/帧的 Q32.32 数值，默认 1 格/帧。地图场景中的实体在格中心出生。仿真持有可变队列、路径和动态占用，按请求入队帧与句柄排序，并在每帧处理最多 32 个请求。单个单位最多排 8 个目的地，巡逻完成一轮后让已追加的订单先执行。当前移动在单线程内按槽位顺序更新临时预留表，计算结束后统一提交位置与持久占用。其他移动器和并行移动按阶段推进。

### 10. 数据驱动 UI 与视觉

`[UiBinding:名称]`、`[UiSlot:名称]`、`[UiPanel:名称]`、`[UiButton:名称]` 分别编译为数据源及槽 ID、颜色枚举、面板 ID 和按钮的面板、排序权重 `i64`、条件及效果。实体的 `Appearance.Alpha` 编译为 Q32.32。`Source` 当前静态形式支持实体计数器，槽和面板是具名类型化引用。

这些字段和 UI 操作目前**仅编译**，没有 UI 执行或表现导出。挂载 UI 绑定、视觉字段等不受支持的实体能力会在仿真初始化时报错。规则声明属于 `Rules`，逻辑数据未来由仿真提供，客户端消费只读表现数据；UI 求值、按钮输入与写回顺序在 M4 接入时定义。M1 最小表现快照交接见下节，资源解码已有独立实现，视觉规则展开及渲染尚未由此证明。

## M1 地图、仿真与表现快照交接

本节定义从 M1 地图交接延伸到 M2 世界高度的最小数据语义。`engine-map` 已提供只读地图导入及通行查询，表现快照与移动的交付状态见[路线图](roadmap.md#m1-真实地图移动与表现快照)。[地图模块](../crates/engine-map/src/lib.rs) · [表现协议模块](../crates/engine-render-proto/src/lib.rs)

| 数据 | 所有者 | 消费和写入边界 |
| --- | --- | --- |
| 格网坐标、地面高度、静态通行性 | `engine-map` | 格网 `x`、`y` 各为有符号 `i32`，地面高度为有符号 `i16` 离散高度级，地面静态阻挡为 `bool`，`true` 表示阻挡。地图加载后向仿真提供只读查询，仿真不修改静态地图。导入器负责将源地图几何、轴向和高度转换到此约定。 |
| 世界位置、动态占用、指令队列 | `engine-sim` | `x`、`y`、绝对 `z` 都是有符号 Q32.32 世界格数，一级地图高度等于 13/32 世界格。该比例是 VERA 的选择，不代表原版兼容性。客户端每级投影 8 像素，实体与地形共用标尺。`Layer` 区分地面、空中和预留的地下层，`surface_id` 目前取 0。地面高度在实际位置跨格提交时对齐所在格。仿真独占状态写入并按确定性顺序处理移动和占用，`Sim::spatial_pose` 返回完整实体姿态。 |
| 帧号、实体 ID、位置、朝向、所属 House、外观资源引用的快照 | `engine-render-proto` | 帧号为 `u64`，实体 ID 是供选择与提交命令使用的不透明 `u64`。`x`、`y`、绝对 `z` 各为有符号 Q32.32，空间层和 `u16` 表面 ID 随实体透传，House ID 为 `u32`，外观资源引用为可选的本局 `u32` 索引。朝向为 `u16` 周角，0 指向格网正 `x`，数值增加时转向格网正 `y`，65536 个等分为一整周。应用在完整帧提交后发布只读快照，保留仿真的规范枚举顺序。 |

世界坐标原点 `(0,0)` 位于格子 `(0,0)` 的双轴低坐标角点。格子 `(i,j)` 覆盖 `[i,i+1) × [j,j+1)`，中心为 `(i+0.5,j+0.5)`。世界坐标分别沿两轴向负无穷取整得到格坐标，负数也遵守该规则。坐标恰在整数边界时归入该轴正方向的下一个格子。源地图几何、轴向和高度到此坐标系的实际转换由导入器负责。

这些字段约定面向进程内交接，回放编码单独管理。历史 M1 验收和当前阶段验证范围见[路线图](roadmap.md)。
