# 规则静态编译器

十原语的字段类型、状态所有权、运行范围与 M1 交接见 [M0 原语契约](primitive-contracts.md)。

`engine_schema::compile_layers` 接收按优先级排序的 `IniLayer { name, text }`。节写作 `[Kind:Name]`，键和值区分大小写，`;` 开始注释；后层覆盖同名节的同名键。列表用逗号分隔，括号内的逗号属于操作参数。类型化规则和源位置符号信息分开返回，`rules.to_bytes()` 生成版本化数值序列。错误包含文件、节和一基行号。

规则节涵盖 `Tag`、`Counter`、`Entity`、`Event`、`Condition`、`Effect`、`Ability`、`Filter`、`WeaponSlot`、`UiBinding`、`CastStep`、`DataLink`、`QueueManager`、`UiButton`、`UiSlot`、`UiPanel`、`Locomotor`、`Armor`、`Warhead`、`TileEffect`、`SearchArea`、`ValueExpr` 和 `Status`。编译器拒绝未知字段、未知操作和错误引用。`Counter` 必须提供 `Scope`、`Min`、`Max`、`Initial`，`Event` 必须提供 `Event`，`DataLink` 必须提供 `OnSourceLost`，`ValueExpr` 必须提供 `Expr`。`UiSlot.Color` 统一校验槽颜色。[节与字段](../crates/engine-schema/src/rule_compiler/compile.rs) · [操作签名](../crates/engine-schema/src/rule_compiler/ops.rs) · [六个静态编译原稿](../crates/engine-schema/tests/fixtures/rule_compiler/)

标签条件使用 `Cond_HasTag(Actor,Harvester)`，第三个可选布尔参数可指定是否存在。计数器比较使用 `Cond_CounterGT(Actor,Cnt_OreLoad,0)`、`Cond_CounterGTE` 或 `Cond_CounterLT`，均显式指定选择器。标签和计数器效果分别使用 `Eff_SetTag(Child,Upgrade_A1,true)` 和 `Eff_AddCounter(Self,Cnt_OreLoad,1)`；选择器会保留在类型化规则中。

`Counter.Scope` 支持 `Entity`、`House`、`Ally`、`Global`，初值须在 `Min` 与 `Max` 的闭区间内。编译器为每个实体声明同名标签，显式同名 `Tag` 会报错。省略 `Components` 时从受支持的实体字段推断组件，显式配置时校验与字段一致。`Condition` 的 `All`、`Any`、`Not` 和 `Effect` 的 `Sequence` 等同步引用按循环组报错，每组列出所有构环引用。异步事件链受运行时深度、单根和整帧预算约束。

## 数据驱动预设

内置和用户预设共用 `Preset`、`PresetSection`、`PresetBinding`、`PresetCompat` 四种元节，可按分层规则覆盖单个字段。元节在加载时展开为普通规则节。实体通过一个 `@Preset` 键调用一个或多个预设，按书写顺序展开，括号内的逗号分隔参数。生成的节经过普通规则校验和链接，同一层重复声明 `@Preset` 会报错。[内置预设原稿](../crates/engine-schema/src/rule_compiler/presets.ini)

`Preset.Arguments` 列出允许的参数，`Required` 列出必填参数，`Positional` 按顺序指定可用的位置参数，位置参数须放在具名参数之前。`Type.参数` 支持 `Name`（缺省）、`Int`、`Fixed`、`Bool`、`List`。`Int` 和 `Fixed` 可用 `Min.参数`、`Max.参数` 约束闭区间。多项列表参数用一对括号包住，展开时去掉该括号。`Default.参数` 按 `Arguments` 顺序求值，只能引用较早声明的参数。`${Entity}` 和 `${参数}` 可用于默认值、节名、字段值及绑定。[参数静态回归](../crates/engine-schema/tests/status.rs)

`Templates` 列出按顺序展开的 `PresetSection`，后者通过 `Kind` 和 `Name` 指定生成节。`Ensure=yes` 允许复用已有节，并校验生成字段一致。`Bindings` 列出 `PresetBinding`。`Select=Self` 或 `Select=Tag:标签` 选择宿主或已有该标签的实体模板，`Field` 与 `Value` 将值追加到实体列表字段。标签选择在编译展开时完成，未匹配报错。`PresetCompat` 通过 `Preset` 和 `Map.参数=旧字段` 映射旧配置，同一实体不得同时调用该预设及其兼容字段。

`Primary` 展开为武器槽。`Shield.Strength` 等旧字段可等价展开为 `StandardShield`，恢复信号的间隔和延迟使用帧。`Interceptor.Range` 作为 `PointDefense` 的 `Range` 参数展开到 `SearchArea.Radius`。`PointDefense`、`ArmoredShield`、`LifeSteal` 和 `ReflectDamage` 的运行与等价展开已有纯 INI 回归。[基础护盾回归](../crates/engine-sim/tests/damage.rs) · [战斗预设](status.md)

旧 `Locomotor_Track`、`Locomotor_Ballistic` 字段值用于校验与具名 `Locomotor.Mode` 一致，编译后以 `Locomotor` 引用为准。旧操作 `Eff_ModifyWeaponDamage` 归一为按 `Source` 保存的 `Eff_SetModifier`。数据链中的实际执行由 M3 接入。[规则编译回归](../crates/engine-schema/tests/rule_compiler.rs)

`ProductionMilestoneReward` 目前只展开静态片段：在带触发标签的实体上挂接出厂事件，以雷达存在条件更新 House 计数，并生成独立门槛、工厂存在条件和奖励技能。`RadarTag` 默认为宿主名称标签；这些定义尚未实现奖励结算，工厂存在也不代表队列有容量。生成节名冲突会报错。[生产奖励夹具](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini) 与预设通过静态等价测试；按门槛原子扣减、选择一个可用工厂、余量和待发奖励属于 M3 运行时门禁。科技树示例使用 `OwnerFactory(Factory_War)`，其参数引用声明的工厂标签。

## 数值序列版本 14

`rules.to_bytes()` 直接编码类型化规则表，所有多字节整数使用小端序。开头为 `56 41 00 0E`，接着是 `u32` 标签数及按固定顺序编码的规则表。表和列表以 `u32` 数量开头，枚举写显式单字节判别值，可选值先写单字节存在标记。ID 为 `u32`，数值和 Q32.32 定点数为 `i64`。V12 增加状态、状态增删和数值伤害的来源选择器。V13 增加来源侧 `OnPostDealDamage` 与数值治疗 `Eff_Heal`，V14 增加弹头 `SplashShape`。名称和位置保留在独立的符号元数据中。[数值编码](../crates/engine-schema/src/rule_compiler/encode.rs)

下面列出十原语在当前静态格式中的表达入口；它们是数据模型映射，不等于对应运行时能力已完成。

| 原语 | 静态表达 |
| --- | --- |
| 统一实体 | `Entity` 及跨节实体引用 |
| 稀疏组件 | `Components` 枚举列表 |
| 作用域标签 | `Tag` 和实体标签引用 |
| 作用域计数器 | `Counter`、`Scope` 和数值范围 |
| 条件 | `Condition`、`ValueExpr`、条件操作和组合引用 |
| 目标筛选 | `Filter`、`SearchArea`、关系和标签集合 |
| 事件、条件、效果 | `Event`、`Condition`、`Effect`、`Status` 和 `TileEffect` |
| 技能 | `Ability`、多段 `CastStep`、队列及数据链引用 |
| 移动器和指令链 | `Locomotor` 和组件声明，GroundTrack 的 `Speed` 支持大于 0 且至多 1 格/帧的 Q32.32 数值 |
| 数据驱动 UI | `UiButton`、`UiBinding` 及 UI 授予操作 |

## 仿真入口

`compile_ini` 将单份 INI 交给 `compile_layers`。仿真直接读取共用的 `Rules`，并在初始化时报告无法执行的实体、事件、计数器或状态 ID。调用方可从符号表查询 INI 源位置。六份黄金示例均经过静态编译，条件选炮、抛射体和基础护盾另有运行验收。生产、数据链与声明式 UI 的运行支持按路线图推进。[仿真入口](../crates/engine-sim/src/lib.rs) · [黄金示例及证据](atomic-engine-spec.md#4-双层-ini-语法规格与-6-大黄金纯-ini-验证示例)

`[Event:名称]` 的字段为 `Event`、`Condition`、`Effect` 和 `Global`。同一事件的匹配规则读取同一前态。对同一目标的同名标签同时增删时清除优先，同一计数器的增量先合并再按范围限幅。实际变化按目标和计数器 ID 入队，按广度优先分事件处理。先后依赖通过仿真的显式事件阶段或串联事件表达。后续事件读取已提交的状态。[运行时事件行为](../crates/engine-sim/tests/simulation.rs)
