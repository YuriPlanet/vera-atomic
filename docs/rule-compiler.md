# 规则静态编译器

十原语的字段类型、状态所有权、运行范围与 M1 交接见 [M0 原语契约](primitive-contracts.md)。

`engine_schema::compile_layers` 接收按优先级排序的 `IniLayer { name, text }`。节写作 `[Kind:Name]`，键和值区分大小写，`;` 开始注释；后层覆盖同名节的同名键。列表用逗号分隔，括号内的逗号属于操作参数。类型化规则和源位置符号信息分开返回，`rules.to_bytes()` 生成版本化数值序列。错误包含文件、节和一基行号。

支持 `Tag`、`Counter`、`Entity`、`Event`、`Condition`、`Effect`、`Ability`、`Filter`、`WeaponSlot`、`UiBinding`、`CastStep`、`DataLink`、`QueueManager`、`UiButton`、`UiSlot`、`UiPanel` 和 `Locomotor`。节及字段的定义见 [compile.rs](../crates/engine-schema/src/rule_compiler/compile.rs)，操作签名见 [ops.rs](../crates/engine-schema/src/rule_compiler/ops.rs)。UI 槽和面板是带类型的具名引用，由数据定义；槽的颜色由 `UiSlot.Color` 统一校验，支持 White 等颜色。未知字段、操作及错误引用会被拒绝。`Counter` 必须提供 `Scope`、`Min`、`Max`、`Initial`，`Event` 必须提供 `Event`，`DataLink` 必须提供 `OnSourceLost`。具体用法见[六个独立示例](../crates/engine-schema/tests/fixtures/rule_compiler/)。

标签条件使用 `Cond_HasTag(Actor,Harvester)`，第三个可选布尔参数可指定是否存在。计数器比较使用 `Cond_CounterGT(Actor,Cnt_OreLoad,0)`、`Cond_CounterGTE` 或 `Cond_CounterLT`，均显式指定选择器。标签和计数器效果分别使用 `Eff_SetTag(Child,Upgrade_A1,true)` 和 `Eff_AddCounter(Self,Cnt_OreLoad,1)`；选择器会保留在类型化规则中。

`Counter.Scope` 支持 `Entity`、`House`、`Ally`、`Global`，初值须在 `Min` 与 `Max` 的闭区间内。编译器为每个实体声明同名标签，显式同名 `Tag` 会报错。省略 `Components` 时从受支持的实体字段推断组件，显式配置时校验与字段一致。`Condition` 的 `All`、`Any`、`Not` 和 `Effect` 的 `Sequence` 等同步引用按循环组报错，每组列出所有构环引用。异步事件链受运行时深度、单根和整帧预算约束。

## 数据驱动预设

内置的 [presets.ini](../crates/engine-schema/src/rule_compiler/presets.ini) 使用与用户层相同的元节定义 `Primary`、`StandardShield`、`ProductionMilestoneReward` 及旧字段映射。用户 INI 可声明新的 `Preset`、`PresetSection`、`PresetBinding`、`PresetCompat`，也可按通常的分层规则覆盖内置定义的单个字段；这些元节只参与展开，不进入数值程序。实体使用一个 `@Preset` 键调用一个或多个预设，例如 `@Preset=StandardShield(300),ProductionMilestoneReward(TriggerTag=E2,Count=10,TargetFactoryTag=Factory_War,RewardUnit=HTNK)`；调用按书写顺序展开，括号内的逗号属于参数。生成的节按普通规则验证并参与链接。同一层重复声明 `@Preset` 键会报错。

`Preset.Arguments` 列出允许的参数，`Required` 列出必填参数，`Positional` 按顺序指定可用的位置参数，位置参数须在具名参数之前。`Default.参数` 提供默认值，`Type.参数=Int` 及可选的 `Min.参数`、`Max.参数` 验证整数范围；未指定类型为合法名称。`${Entity}` 和 `${参数}` 可用于默认值、节名、字段值及绑定。默认值按 `Arguments` 顺序求值，引用应先声明。`Templates` 按顺序列出 `PresetSection`，后者通过 `Kind` 和 `Name` 指定生成的节，其他字段原样展开；`Ensure=yes` 允许已有节且要求生成字段一致。`Bindings` 列出 `PresetBinding`：`Select=Self` 或 `Select=Tag:标签` 选择宿主或带标签的实体模板，`Field` 与 `Value` 将值追加到实体的列表字段。标签选择发生在编译展开时，未匹配报错，不随运行时标签变化。`PresetCompat` 的 `Preset` 和 `Map.参数=旧字段` 把宿主旧字段映射为参数，同一实体不得同时使用同一预设和其兼容字段。

例如 `Primary=Cannon` 展开为武器槽。`Shield.Strength` 等旧字段与 `@Preset=StandardShield(300)` 展开为同一护盾规则。规则在受击时安排一次恢复信号，并用 `Eff_SignalAfterIf` 在恢复事件的前态判断是否安排下一次。同一实体与信号的待执行计划可以重置。`IdleDelay` 和默认恢复间隔 15 均以帧计。预设及手写原子规则通过数值和类型等价测试。伤害拦截与护盾端到端行为在 M2 验收。[计时器契约](primitive-contracts.md#7-事件条件与效果)

`ProductionMilestoneReward` 目前只展开静态片段：在带触发标签的实体上挂接出厂事件，以雷达存在条件更新 House 计数，并生成独立门槛、工厂存在条件和奖励技能。`RadarTag` 默认为宿主名称标签；这些定义尚未实现奖励结算，工厂存在也不代表队列有容量。生成节名冲突会报错。[生产奖励夹具](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini) 与预设通过静态等价测试；按门槛原子扣减、选择一个可用工厂、余量和待发奖励属于 M3 运行时门禁。科技树示例使用 `OwnerFactory(Factory_War)`，其参数引用声明的工厂标签。

## 数值序列版本 4

`rules.to_bytes()` 直接编码类型化规则表，所有多字节整数使用小端序。开头为 `56 41 00 04`，接着是 `u32` 标签数及按固定顺序编码的计数器、实体、事件、条件、效果、技能、筛选器、武器槽、UI 绑定、施放步骤、数据链、队列、UI 按钮、移动器、UI 槽和面板表。表及列表以 `u32` 数量开头，枚举写显式单字节判别值，可选值先写单字节存在标记。ID 为 `u32`，数值和 Q32.32 定点数为 `i64`。v4 增加移动速度及联盟、阵营分组和全局选择器。名称和位置保留在独立的符号元数据中。[数值编码](../crates/engine-schema/src/rule_compiler/encode.rs)
下面列出十原语在当前静态格式中的表达入口；它们是数据模型映射，不等于对应运行时能力已完成。

| 原语 | 静态表达 |
| --- | --- |
| 统一实体 | `Entity` 及跨节实体引用 |
| 稀疏组件 | `Components` 枚举列表 |
| 作用域标签 | `Tag` 和实体标签引用 |
| 作用域计数器 | `Counter`、`Scope` 和数值范围 |
| 条件 | `Condition`、条件操作和组合引用 |
| 目标筛选 | `Filter`、关系和标签集合 |
| 事件、条件、效果 | `Event`、`Condition`、`Effect` 操作及引用 |
| 技能 | `Ability`、多段 `CastStep`、队列及数据链引用 |
| 移动器和指令链 | `Locomotor` 和组件声明，GroundTrack 的 `Speed` 支持大于 0 且至多 1 格/帧的 Q32.32 数值 |
| 数据驱动 UI | `UiButton`、`UiBinding` 及 UI 授予操作 |

## 仿真入口

`compile_ini` 将单份 INI 交给 `compile_layers`。仿真直接读取共用的 `Rules`，执行生成、计数变化、到期信号和周期事件，以及受支持的标签和计数器操作。`OwnerAlliance`、`OwnerSide` 和 `Global` 选择相应分组数据。地图仿真执行 GroundTrack 的移动和巡逻指令。仿真初始化以类型化 ID 报告不支持的已挂载能力，调用方可从符号表查询来源。六套示例中的战斗、生产和 UI 以静态编译验收。[仿真入口](../crates/engine-sim/src/lib.rs)

`[Event:名称]` 的字段为 `Event`、`Condition`、`Effect` 和 `Global`。同一事件的匹配规则读取同一前态。对同一目标的同名标签同时增删时清除优先，同一计数器的增量先合并再按范围限幅。实际变化按目标和计数器 ID 入队，按广度优先分事件处理。先后依赖通过仿真的显式事件阶段或串联事件表达。后续事件读取已提交的状态。[运行时事件行为](../crates/engine-sim/tests/simulation.rs)
