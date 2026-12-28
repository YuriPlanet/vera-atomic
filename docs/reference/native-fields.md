# 三大支柱原生字段清单

[文档目录](../README.md#里程碑与验收) · [架构方案 A2](../milestones/m10-ability-design.md) · [分批核验](../milestones/m10-ability-acceptance.md) · [当前字段用法](../manual/README.md#索引)

## 怎样核查

字段按节分为 [Entity](#entity) · [Ability](#ability) · [Locomotor](#locomotor) · [Effect](#effect) · [Event](#event) · [QueueManager](#queue-manager)。字段名按 `宿主.键名` 展示，在对应节中只写第一个点之后的部分。例如 `Entity.RouteCycle.Resources` 表示在 `[Entity:名称]` 中写 `RouteCycle.Resources`。

前五表由 [Schema 字段清单测试](../../crates/engine-schema/src/rule_compiler/schema.rs)逐个核对字段名。队列及服务槽另对照 [QueueManager 编译](../../crates/engine-schema/src/rule_compiler/compile.rs)和[服务约束](../../crates/engine-schema/src/rule_compiler/typed/entity.rs)。反例列说明字段为何独立。表内缺省值以相关组件已启用为前提，数值和执行结果仍需对应运行测试。格和帧为逻辑单位，定点使用 Q32.32。

- 解析器的 `host_fields` 控制宿主字段准入。预设只展开为同一套原生键。退役键不能通过映射重新引入。表达式和裸键约束见[预设手册](../manual/09-presets-and-examples.md)。
- 对照[编译规则](../../crates/engine-schema/src/rule_compiler/compile/)、[强类型记录](../../crates/engine-schema/src/rule_compiler/typed/)和编解码。消费端按 [world](../../crates/engine-sim/src/world/)、[abilities](../../crates/engine-sim/src/abilities/)、[events](../../crates/engine-sim/src/events/)、[motion](../../crates/engine-sim/src/motion/) 追查。
- [对象与地图](../manual/02-entities-and-world.md)、[运动](../manual/03-movement-and-pathfinding.md)及[技能与经济](../manual/05-abilities-production-and-economy.md)列出配置示例。核对队列支付和冷却可查 [b3_shared_payment](../../crates/engine-sim/tests/b3_shared_payment.rs) 与 [b4_cooldown_retry](../../crates/engine-sim/tests/b4_cooldown_retry.rs)。

<a id="entity"></a>

## Entity（111）

`Muzzle.FireFLH`、`Muzzle.WorldOffset`、`AlternateFLH0` 至 `AlternateFLH4` 和 `Container.SlingOffset` 均可用 [`Offset3(x,y,z)`](../../crates/engine-schema/src/rule_compiler/parse.rs)，每个分量限制在 −64 至 64 格。`Muzzle.WorldOffset` 只接受此形式。其余字段另支持[直接写三个整数](../../crates/engine-schema/src/rule_compiler/compile/cargo.rs)，单位为 leptons（256 为 1 格）。

**发射坐标的四步检视**。① 弹体生成前必须确定三维起点，事后的事件链无法修正首次碰撞或命中时间。② `LaunchOffset` 沿瞄准轴，`Muzzle.FireFLH` 沿载体，二者都无法保证平台调头后挂点仍朝同一世界方向。③ 固定炮台、独立转动的甲板设备和垂直投放平台都能在同一发射事务中选择参考轴。④ 将世界偏移作为同一个挂点的互斥选项，沿用现有定点位置、代际和射孔逻辑。预设负责像素换算，内核不保存建筑类别或第二份发射位置。

| 原生字段 | 类型和缺省 | 消费语义 | 独立变化、拒绝条件或迁移 |
| --- | --- | --- | --- |
| `Entity.Abilities` | AbilityId 列表，空 | 挂载与优先级 | 同一目标交换两项顺序，候选优先级改变；重复挂载拒绝 |
| `Entity.Events` | EventId 列表，空 | 事件订阅 | 移除订阅后标签和库存仍存在 |
| `Entity.Statuses` | StatusId 列表，空 | 初始状态 | 移除状态后仍可挂载技能 |
| `Entity.Tags` | TagId 列表，空 | 空间索引与筛选 | 同句柄换形时保留交集，不重复登记 |
| `Entity.AutoNameTag` | bool，继承全局 | 编译期身份 | 关闭后显式业务标签仍可用 |
| `Entity.Counters` | CounterId 列表，空 | 实体库存 | 删除弹药挂载不应连带删除玩家资金 |
| `Entity.UiBindings` | UiBindingId 列表，空 | 观察投影 | 按钮隐藏不产生权限 |
| `Entity.Locomotor` | LocomotorId，可缺 | 运动器挂载 | 静止态仍可声明子格 |
| `Entity.OccupiesCell` | bool，默认是 | 占位排他性 | 非排他不豁免地表与边界 |
| `Entity.Footprint` | 相对格偏移列表，缺省单格 | 拓扑事务 | 用非矩形足迹验证空洞 |
| `Entity.Footprint.Surfaces` | SurfaceMask，未指定 | 落位地表 | 水上建筑不因此获得水面移动 |
| `Entity.Footprint.Adjacent` | SurfaceMask，未指定 | 足迹外环 | 邻岸合格仍须满足基地距离 |
| `Entity.Footprint.Passable` | 不重复格偏移，空 | 保留建筑足迹但允许同面通行 | 只取排他占地内非原点的格，不能在外部开路 |
| `Entity.Service.Slots` | 通行格子集，服务组必填 | 分配实际停靠位置 | 允许穿越的格不必提供服务 |
| `Entity.Service.StartDelay` | u32 帧，0 | 入位后等待 | 不改变循环间隔 |
| `Entity.Service.Period` | 正 u64 帧，服务组必填 | 在位周期 | 与出厂时长无关 |
| `Entity.Service.Pulse` | 已订阅的自定义 EventId，服务组必填 | 服务动作 | 换效果不更换泊位 |
| `Entity.Service.CompleteCondition` | ConditionId，服务组必填 | 判断完成和释放 | 服务失败不能凭计时误判完成 |
| `Entity.SubCellSlots` | 枚举 1、3、5，默认 1 | 同格容量 | 整格弯道与共享子格冲突 |
| `Entity.Blueprint` | bool，默认否，启用须有 Footprint | 待放生命周期 | 待放不提供视野和有效邻接 |
| `Entity.Placement.ProviderFilter` | FilterId，与距离成对 | 提供者筛选 | 候选是实际占格且已落位的 `Target` |
| `Entity.Placement.Range` | u16 格，与筛选器成对 | 邻接预检 | 距离外拒绝，不改变地表要求 |
| `Entity.ProductionLimit` | i16，可缺 | 产物配额 | 在造加正数模式的当前持有或负数模式的累计生产 |
| `Entity.ProductionRequiresPlacement` | bool，默认否 | 产物交接 | 区分直接部署与生产后待放 |
| `Entity.Attachment.Offset` | 三轴定点，可缺 | 挂点位姿 | 改变附着偏移不改变枪口 |
| `Entity.Attachment.Foreign` | 布尔，默认 no | 外吊位异主挂接资格 | 带外吊位宿主关闭时拒绝异主，开启仍需 Offset；无外吊位宿主沿用原异主资格 |
| `Entity.Attachment.Exclusive` | 布尔，默认 no | 宿主占用上限 | 开启后第二个挂点子体被拒 |
| `Entity.ExitSurfaces` | SurfaceMask，可缺 | 退出候选 | 运载体能站立不保证乘员可落位 |
| `Entity.Vitality.MaxHP` | i64，可缺 | 生命与伤害 | 无生命组件不能按常规血量受击 |
| `Entity.Vitality.Armor` | ArmorId，可缺 | 弹头倍率 | 相同上限切换护甲检查实际伤害 |
| `Entity.Vision.Radius` | u16 格，0 | 圆形视野 | 可见不自动获得隐形识别 |
| `Entity.Vision.Public` | bool，默认 no | 所有玩家共享该实体的常规视野 | 须有正半径。传感器、操作和目标不会随之公开 |
| `Entity.Vision.Sensors` | u16 格，0 | 隐藏目标传感半径，以设施或移动探测者的中心格计算 | 正好位于半径上时不识别 |
| `Entity.Vision.IdentityRadius` | u16 格，0 | 身份识别半径，仅向本方提供 | 半径为零的个人识破能力不扩散 |
| `Entity.Vision.IntentRadius` | u16 格，0 关闭 | 向有电且获得授权的传感器所有者投影敌方目标或落点 | 不授予整格视野、实体句柄或完整路径 |
| `Entity.Visibility.Intent` | Orders(Tag) 或 Impact(Tag)，可缺 | 信号源及发出资格 | 无订阅源或缺少该标签时不产生信号 |
| `Entity.Vision.ActiveCondition` | ConditionId，可缺 | 控制所挂载的传感范围 | 无正半径时拒绝，缺电后仍可有普通视野 |
| `Entity.Visibility.HiddenTag` | TagId，可缺 | 隐藏资格 | 移除标签后仍服从迷雾 |
| `Entity.Visibility.DetectorTag` | TagId，可缺 | 识别来源 | 来源被撤销重算可见性 |
| `Entity.Visibility.DetectorArea` | SearchAreaId，可缺 | 反隐区域 | 改变检测范围不扩大常规视野 |
| `Entity.Visibility.IdentityDetectorTag` | TagId，可缺 | 指定能识破该外观的观察源 | 不赋予控制权或声呐 |
| `Entity.Visibility.StationaryOnly` | 布尔，默认 no | 运动时暂停替身 | 停止后恢复，不改变占格 |
| `Entity.Visibility.ManualAttack` | 布尔，默认 no | 手动攻击可选未识破的目标 | 仍须满足武器条件，不授予自动锁定 |
| `Entity.Visibility.ExposedTag` | TagId，可缺 | 资格暂时中断，恢复真实身份 | 标签撤销后允许继续伪装 |
| `Entity.Visibility.BlinkTag` | TagId，可缺 | 暂时显示真实姿态 | 闪现本身不增加自动锁定许可 |
| `Entity.Threat.Range` | u16 格，0 | 方形威胁范围 | 只改投射范围 |
| `Entity.Threat.Strength` | u32，0 | 区域代价写入 | 不改变自身规避系数 |
| `Entity.ThreatAvoidanceCoefficient` | u32，0 | 寻路代价读取 | 无攻击单位仍可规避 |
| `Entity.Collider.Height` | 定点格，0 | 向量净空和碰撞 | 高度不改变占地 |
| `Entity.Collider.LinkedSurface` | bool，默认否 | 表面接触 | 同一格上下层分别验命中 |
| `Entity.Aim.TurnRate` | u8 每帧 1/256 圈，0 | 独立瞄准 | 炮塔旋转不改车身航向 |
| `Entity.Aim.InitialFacing` | u8，1/256 圈，0 | 独立轴初始方向 | 不旋转地基，空闲回正另算 |
| `Entity.Aim.Tolerance` | u8，1/256 圈，0 | 发射准入 | 同角速度改变最早合法帧 |
| `Entity.Aim.HoldFrames` | u16 帧，0 | 失靶保持 | 保持时长独立于回正速度 |
| `Entity.Aim.ReturnRate` | u8 每帧 1/256 圈，取 TurnRate | 空闲回正 | 显式 0 保持末朝向 |
| `Entity.Targeting.Acquire` | Always、Stationary 或 CombatOrder，缺省 Always | 自动扫描资格 | 普通移动可禁扫，手动命令仍直接校验 |
| `Entity.Targeting.TrackBody` | bool，否 | 以车体跟随目标朝向 | 不授权独立炮塔开火 |
| `Entity.AttackMove.Pursue` | bool，否 | 攻击移动途中的追击 | 失靶后仍保留原路线 |
| `Entity.Assist.Area` | SearchAreaId，启用时必需 | 来源检索 | 边范围和来源上限归区域 |
| `Entity.Assist.SourceAbility` | AbilityId，启用时必需 | 贡献资格 | 区域内无挂载不得贡献 |
| `Entity.Assist.Depth` | u8，1 | 转发层数 | 切换直接和多级，去环去重 |
| `Entity.Assist.WhileCharging` | AbilityId，可缺 | 蓄能期贡献 | 失去来源时复验 |
| `Entity.Assist.Cooldown` | u16 帧，0 | 协作冷却 | 贡献冷却和攻击冷却分开 |
| `Entity.Assist.Interval` | u16 帧，可缺 | 协作节拍 | 不改变来源数量 |
| `Entity.CargoSize` | u16，1–256，默认 1 | 乘员尺寸 | 座位有余但超过单件上限仍拒绝 |
| `Entity.Container.Capacity` | u16，1–256，可缺 | 内部容量 | 外吊不占内载名额 |
| `Entity.Container.MaxDepth` | u8，1–3，默认 2 | 嵌套层数 | 单件能入座，加入后超过祖先的深度限制仍拒绝 |
| `Entity.Container.CountBySize` | bool，默认按尺寸 | 容量核算 | 改计人数仍检查单件上限 |
| `Entity.Container.SizeLimit` | u16，1–256，须有容量 | 单件限制 | 总容量和单件上限独立 |
| `Entity.Container.FireFromHost` | bool，否 | 射口启用 | 不授予宿主额外技能 |
| `Entity.Container.AlternateFire` | bool，否 | 射口选择 | 同样乘员换射口取样 |
| `Entity.Container.NestedFire` | bool，否 | 嵌套射口 | 吊起载具时检查车内射手 |
| `Entity.Container.PlatformFire` | bool，否 | 平台开火 | 允许直接入座的载具开火，内层乘员要另验射口权限 |
| `Entity.Container.FireBlockedBy` | StatusId，可缺 | 射口抑制 | 暂停开火不逐出成员 |
| `Entity.Container.RangeBonus` | u8 格，0 | 射口射程 | 不改乘员独立基础射程 |
| `Entity.Container.DamageMultiplier` | 定点倍率，6/5 | 射口火力 | 在载与离载分开核对 |
| `Entity.Container.SlingCapacity` | u16，启用时 1–16 | 外吊名额 | 同一宿主已载人时仍可吊车 |
| `Entity.Container.SlingSizeLimit` | u16，1–256，默认 256 | 外吊尺寸 | 超过上限不消耗名额 |
| `Entity.Container.SlingRange` | u16，0–64 格，默认 0 | 连接距离 | 超距不凭空挂接 |
| `Entity.Container.SlingRequireTags` | TagId 列表，空 | 外吊资格 | 不合标签且尺寸合法仍拒绝 |
| `Entity.Container.SlingOffset` | 三轴偏移，默认零向量 | 挂载位置 | 改变高度不改容量 |
| `Entity.Muzzle.FireFLH` | 三轴偏移，可缺 | 前、左、高随载体旋转，先于运动器发射偏移求值 | 射孔另用宿主坐标，不叠加乘客挂点 |
| `Entity.Muzzle.WorldOffset` | 三轴偏移，可缺 | 世界 X、Y、Z 相对发射者的位置，不随朝向旋转 | 与 FireFLH 互斥，未配置时默认实体原点 |
| `Entity.AlternateFLH0` | 三轴偏移，可缺 | 备用射口 0 | 换乘员次序核对来源 |
| `Entity.AlternateFLH1` | 三轴偏移，可缺 | 备用射口 1 | 保持前一项，只改第二发射点 |
| `Entity.AlternateFLH2` | 三轴偏移，可缺 | 备用射口 2 | 同一宿主第三点独立 |
| `Entity.AlternateFLH3` | 三轴偏移，可缺 | 备用射口 3 | 同一宿主第四点独立 |
| `Entity.AlternateFLH4` | 三轴偏移，可缺 | 备用射口 4 | 同一宿主第五点独立 |
| `Entity.RouteCycle.Resources` | TileResourceId 列表，按来源选择 | 瓦片资源 | 不能混用实体来源对 |
| `Entity.RouteCycle.SourceFilter` | FilterId，实体来源必需 | 实体采集 | 瓦片不依赖实体标签 |
| `Entity.RouteCycle.SourceSignal` | EventId，实体来源必需 | 采集端事件 | 不应被交货事件替代 |
| `Entity.RouteCycle.Counters` | CounterId 列表，必需 | 货物账本 | 矿种分桶，混装仍分别入账 |
| `Entity.RouteCycle.DepotFilter` | FilterId，必需 | 交货筛选 | 禁止交给不合法设施 |
| `Entity.RouteCycle.DepotLink` | DataLinkId，可缺 | 交货宿主绑定 | 两矿场相邻不串货 |
| `Entity.RouteCycle.SearchRadius` | 正 u16 格，可缺 | 空载自动搜索半径 | 不限制手动指定资源格 |
| `Entity.RouteCycle.ReturnEmpty` | bool，否 | 空载无矿时返回绑定宿主 | 要求有效 DepotLink 与 SearchRadius |
| `Entity.RouteCycle.RecallTag` | TagId，可缺 | 召回 | 要求启用 ReturnEmpty |
| `Entity.RouteCycle.RescanAfterUnload` | bool，否 | 卸完后重选资源格 | 余货未清时继续交付，与 ReturnEmpty 互斥 |
| `Entity.RouteCycle.ResumeOnIdleGuard` | bool，否 | 已到岗且无可攻击目标时恢复路线 | 主动停止不恢复 |
| `Entity.RouteCycle.Signal` | EventId，必需 | 路线信号 | 不取代资源来源信号 |
| `Entity.RouteCycle.Period` | u64 帧，必需 | 路线调度 | 与资源再生分开 |
| `Entity.RouteCycle.AutoStart` | bool，否 | 启动策略 | 关闭后保留手动入口 |
| `Entity.RouteCycle.DockOffset` | 相对格偏移，可缺 | 泊位 | 同一设施只改交货口 |
| `Entity.RouteCycle.ReverseApproach` | 邻格向量，可缺 | 最后进场方向 | 单独配置拒绝 |
| `Entity.RouteCycle.LoadTicks` | u64 帧，0 | 装载延迟 | 不拖慢已满载的返程 |
| `Entity.RouteCycle.UnloadTicks` | u64 帧，0 | 卸载延迟 | 不修改每份矿价 |
| `Entity.RouteCycle.ContinueRadius` | u16 格，0 | 续采 | 当前矿耗尽后检查邻格 |
| `Entity.RouteCycle.SharedCapacity` | u32，可缺 | 混仓上限 | 单种未满但合计满仓即返 |
| `Entity.RouteCycle.MixResources` | bool，否 | 混装许可 | 总量限制不能隐含允许混装 |
| `Entity.RouteCycle.ReturnMotion` | LocomotorId，可缺 | 返程策略 | 去程保持地面运动 |
| `Entity.RouteCycle.TransferRange` | u16 格，0 | 返程切换距离 | 超距先接近，不越过泊位租约 |

<a id="ability"></a>

## Ability（32）

| 原生字段 | 类型和缺省 | 消费语义 | 独立变化、拒绝条件或迁移 |
| --- | --- | --- | --- |
| `Ability.Dispatch` | Dispatch，可省略 | 多选中的全部、最近或负载最小 | 仅主动实体技能。保留单个请求、目标输入与每个执行者独立计费 |
| `Ability.GrantTag` | TagId，可省略 | 玩家技能的授权标签 | 仅限玩家主体，清除时作废未提交请求，普通启动条件不撤权 |
| `Ability.Subject` | AbilitySubject，Entity | 施法主体 | 玩家技能不借用建筑实体，队列作用域不决定授权 |
| `Ability.TriggerMode` | TriggerMode 位集，可缺 | 入站触发资格 | 自动与手动可同时允许，Vacancy 独占。选敌范围不能授权 |
| `Ability.PublicActivation` | bool，默认 no | 首次实际提交向各观察方公开技能 ID | 必须允许主动请求。取消、目标和施法者信息不公开 |
| `Ability.StartCondition` | ConditionOp 列表，空 | 启动门槛 | 前置不足时不可启动，即使目标有效 |
| `Ability.SearchArea` | SearchAreaId，可缺 | 空间候选 | 扩大索敌范围不改费用时点 |
| `Ability.RangeElevation` | Planar 或 Spatial，可缺 | 地对地射程 | 下射时按高差分级增加射程，对空武器不借用地面加成 |
| `Ability.SelectCondition` | ConditionOp 列表，空 | 候选选择 | 只从可攻击对象中选缺血者 |
| `Ability.TargetFilter` | FilterId，可缺 | 整次目标准入 | 与单步输入约束取交集 |
| `Ability.AbandonWhen` | 单个条件，缺省无 | 未放行订单的撤单条件 | 条件为真按已付额退款一次。[仿真准入](../../crates/engine-sim/src/abilities/abilities/validation.rs)要求队列，且只能引用受理时可用的目标 |
| `Ability.Burst` | u16 发，1 | 连发总量 | 一次付款仍可发多次 |
| `Ability.BurstDelay` | u32 帧，0 | 下一发最早时刻 | 中断不抹去短间隔，单发拒绝正值 |
| `Ability.Cooldown` | i64 帧，缺省无 | 截止帧 | 末发冷却与连发间隔可不同 |
| `Ability.CooldownKey` | AbilityId，随技能自身 | 同主体共享截止帧 | 切换挂载后原键仍计时，未声明冷却不能单设 |
| `Ability.ChargeTime` | i64 帧，可缺 | 工时与蓄能 | 相同冷却的预热可不同 |
| `Ability.ChargeCondition` | Condition，可缺 | 蓄力条件 | 起手时不满足则跳过这段蓄力，保留其余准入和冷却 |
| `Ability.Sustain.Area` | SearchAreaId，可缺 | 首次提交后维持实体目标的范围 | 离开后断开，不扩大起手范围 |
| `Ability.Sustain.Period` | 正 u32 帧，1 | 维持期间触发 OnSustain | 不重复结算起手费用 |
| `Ability.Sustain.Key` | AbilityId，缺省本技能 | 持续关联共享键 | 引用同一根键，禁止嵌套指向另一个键 |
| `Ability.ChargeModifier` | ModifierKind，RechargeSpeed | 速率修正 | 显式 BuildSpeed 才应用建造倍率，入队不换倍率 |
| `Ability.Cost` | 1–16 项正数费用，缺省免费 | 账本与扣费 | 同币合并，弹药和资金不能互相抵扣 |
| `Ability.CostScale` | 可选的具名 ValueExpr，仅限正工时的分期队列 | 首次正速推进时锁定全部费用行倍率 | 同一队列两单开工之间取得折扣，只有第二单享受 |
| `Ability.CostMode` | CostMode，随 Cost 必填 | 预付、按工时或提交支付 | 费用相同但撤销前可退额不同 |
| `Ability.CostScope` | CostScope，Shot | 支付覆盖范围 | Operation 下首发与续发不重复支付 |
| `Ability.QueueManager` | QueueManagerId，可缺 | 工位分配 | 仅效果研发也能排队 |
| `Ability.CastSteps` | CastStepId 列表，空 | 有序选点与提交 | 同类型第二次选点不接收首步旧输入 |
| `Ability.Effects` | EffectOp 列表，空 | 结算写集 | 无产物也可改变计数 |
| `Ability.ProduceEntity` | TemplateId，可缺 | 准入与产物交接 | 订单完成仍可能受出口阻挡 |
| `Ability.ProductPlacement` | ProductPlacement，Target，有出口的队列产物缺省 Exit | 产物安放 | 相同产物可以从工厂出口放行 |
| `Ability.EjectEffect` | EffectOp 列表，空 | 出厂效果 | 只在实际移交时检查副作用 |
| `Ability.DataLink` | DataLinkId 列表，空 | 实体关联，可用 `DataLink.Forward` 分别授权命令 | 关联失效独立于付款，默认不转发 |

<a id="locomotor"></a>

## Locomotor（83）

| 原生字段 | 类型和缺省 | 消费语义 | 独立变化、拒绝条件或迁移 |
| --- | --- | --- | --- |
| `Locomotor.Mode` | LocomotorMode，必需 | 运动生命周期 | 相同速度不决定占格与离地 |
| `Locomotor.SpeedPerTick` | 定点格每帧，大于 0 且不超过 1.5625，可缺 | 速度尺度 | 传送拒绝，弧线可按时间求解 |
| `Locomotor.MinSpeedPerTick` | 定点格每帧，0 | 向量速度下界 | 不自动打开进场引导 |
| `Locomotor.TurnSpeed` | 定点圈每帧，地面半圈、向量 0 | 角速度硬限 | 固定步幅与当前角差比例不同 |
| `Locomotor.SteeringGain` | 定点比例，0 | 向量转向 | 仅向量，不能与角速度并写 |
| `Locomotor.Surfaces` | SurfaceMask，向量 Air、其余 Ground | 可通行表面 | [接触面](../manual/03-movement-and-pathfinding.md#shore)允许通行不保证静态建筑可落位 |
| `Locomotor.NavClearance` | 1–255 格，默认 1 | 最小净空 | 窄道可通单车但拒绝宽车 |
| `Locomotor.SpeedByLand` | 九项定点倍率，均为 1 | 地类速度 | 同坡度上水陆可不同 |
| `Locomotor.UphillSpeedFactor` | 定点倍率，1 | 上坡推进 | 不影响下坡 |
| `Locomotor.DownhillSpeedFactor` | 定点倍率，1 | 下坡推进 | 不影响平地 |
| `Locomotor.AccelFraction` | 定点满速比例，0 | 地面起步 | 同巡航速度不同起步帧 |
| `Locomotor.BrakeFraction` | 定点满速比例，0 | 地面减速 | 不改变加速 |
| `Locomotor.SlowdownDistance` | 定点格，0 | 减速触发距离 | 同制动率可以更早制动 |
| `Locomotor.BrakeFloor` | 定点比例，0.3 | 减速下限 | 不决定触发距离 |
| `Locomotor.MoveWhileTurningAngle` | 定点转角转 u16，0 | 边转边走许可 | 不改变每帧最大转角 |
| `Locomotor.CornerArc` | CornerArc，None | 格网转弯 | 启用后才接受半径 |
| `Locomotor.CornerArcCut` | 定点进度，可缺 | 改令释放门槛 | 无改令时弯道仍完整执行 |
| `Locomotor.CornerArcRadius` | 定点格，0.5 | 弯道几何 | 相同角速度可改变轨迹 |
| `Locomotor.CornerSpeedFactor` | 定点倍率，1 | 转向时速度 | 不改变直行上限 |
| `Locomotor.RideHeight` | 定点格，三项成组 | 悬浮净高 | 水平占格不随高度改变 |
| `Locomotor.RideAcceleration` | 定点格每帧平方，成组 | 竖向响应 | 同净高下起伏幅度不同 |
| `Locomotor.RideDamping` | 定点比例，成组 | 竖向阻尼 | 不影响水平制动 |
| `Locomotor.StraightFactor` | 定点倍率，可缺 | 悬浮直行 | 无悬浮组拒绝 |
| `Locomotor.RecoveryDistancePerTick` | 定点格每帧，可缺 | 传送恢复 | 同位移只改变恢复时间 |
| `Locomotor.MinimumRecovery` | u16 帧，0 | 恢复下限 | 短距也须等待，单独设置拒绝 |
| `Locomotor.ClearanceAhead` | 1–16 格，可缺 | 前向净空 | 能提前爬升但不放宽着陆要求 |
| `Locomotor.ClearanceSource` | Occupied 或 Surface，默认 Occupied | 净空采样是否计入障碍 | 仅有前瞻时合法，不取消落地检测 |
| `Locomotor.DepartureFraction` | 定点比例，可缺 | 起飞许可 | 不影响巡航高度 |
| `Locomotor.Thrust` | 定点格每帧平方，0 | 向量加速 | 无地面起步参数依赖 |
| `Locomotor.Drag` | 定点比例，0 | 向量阻力 | 自由飞行衰减与地面制动独立 |
| `Locomotor.Gravity` | 定点格每帧平方，0 | 下落与弧线 | 相同飞行时间仍有不同高度 |
| `Locomotor.MaxFallSpeed` | 定点格每帧，最大值 | 下落限速 | 不限制上升 |
| `Locomotor.PreferredHeight` | 定点格，0 | 相对巡航高度 | 目标高度不决定升力 |
| `Locomotor.LiftRate` | 定点格每帧，0 | 追高 | 同高度改变爬升时间 |
| `Locomotor.GroundContact` | GroundContactPolicy，按运动参数推导 | 落格或悬停 | 触地时核对占格和受阻事件 |
| `Locomotor.FlightGuidance` | FlightGuidance，Direct | 进场方式 | Course 才启用航线复入 |
| `Locomotor.ApproachTolerance` | 定点格，0.25 | 进场横向容差 | 位置偏离但方向正确 |
| `Locomotor.ApproachAlignment` | 定点点积，0.98 | 进场朝向 | 同一航线上反向接近 |
| `Locomotor.ReentryDistance` | 定点半径倍数，3 | 复入选点 | 越过目标后改变回转距离 |
| `Locomotor.ReentryAlignment` | 定点点积，0.9 | 复入确认 | 距重入点相同但朝向不同 |
| `Locomotor.LandingRadius` | 0–16 格，默认 4 | 落地点候选 | 0 仅试当前格，受阻不能穿透桥面 |
| `Locomotor.CirclingRadius` | 定点格，0 | 无目标盘旋 | 不改变追击时进场容差 |
| `Locomotor.InitialAim` | InitialAim，Full | 初速求解 | 只在发射时求解，不代表持续追踪 |
| `Locomotor.LaunchVelocity` | 三轴定点格每帧，零向量 | 附加初速 | 不改变出生位置 |
| `Locomotor.VelocitySpread` | 三轴定点半幅，格每帧，可缺 | 逐实体初速离散 | 不改变目标坐标与后续重力 |
| `Locomotor.LaunchOffset` | 三轴定点格，零向量 | 发射局部坐标 | 炮口前向不等于车身前向 |
| `Locomotor.FollowupOffsets` | 1–255 个 Vector3，可缺 | 第二发起的局部位置 | 不是给同轮每发重复相加的位置差 |
| `Locomotor.LaunchPivot` | 定点格，0 | 车身转轴 | 仅车身转动时发射点随之改变 |
| `Locomotor.MirrorBurst` | bool，否 | 交替偏移 | 同一连发偶数发才镜像 |
| `Locomotor.InheritFirepower` | bool，是，仅 Ballistic | 发射者火力传递 | 独立火箭使用自身伤害，平台的火力倍率不叠加 |
| `Locomotor.FlightTime` | u32 帧，缺省自动 | 定时弧线 | 仅弹道求解允许显式时间 |
| `Locomotor.ArcTimeScale` | 定点倍率，1 | 自动弧线时间 | 显式飞行时间拒绝再调倍率 |
| `Locomotor.LeadFactor` | 定点比例，0 | 单次预瞄 | 非零不与追踪并用 |
| `Locomotor.Scatter` | 定点格，0 | 落点散布 | 不扩大伤害区域 |
| `Locomotor.Homing` | bool，缺省不追踪 | 持续制导 | 目标转向后修正 |
| `Locomotor.HomingDelay` | u32 帧，0 | 制导等待 | 满足高度仍需等时间 |
| `Locomotor.HomingAltitude` | 定点格，0 | 制导高度 | 时间满足仍需满足高度 |
| `Locomotor.ReachTolerance` | 定点格，0 | 相对运动接近 | 高速穿过也命中 |
| `Locomotor.PassRadius` | 定点格，0 | 掠过引爆 | 近距错过后开始远离 |
| `Locomotor.GroundReachDelay` | u16 帧，0 | 地面近炸等待 | 不延迟空中命中 |
| `Locomotor.ExpireOnTargetLoss` | bool，否 | 失锁终止 | 复用旧槽不续锁 |
| `Locomotor.Lifetime` | u32 帧，弹道 3600、飞行无限 | 寿命 | 无命中时仍可按时终止 |
| `Locomotor.LifetimeMax` | 正 u16 帧，可缺 | 弹道出生时选择寿命上界 | 未配置时使用固定寿命 |
| `Locomotor.Drift.Step` | 定点格，漂移组必填 | 每次随机位移长度 | 不参与惯性加速 |
| `Locomotor.Drift.Interval` | 正 u16 帧，漂移组必填 | 漂移检查周期 | 不替代区域伤害的脉冲 |
| `Locomotor.Drift.Chance` | 定点概率，漂移组必填 | 到期时是否漂移 | 未移动仍继续倒计时 |
| `Locomotor.Bounce.Count` | u8，0..16，默认 0 | 弹道反弹次数 | 0 次时撞墙即到达，不受旧 Bouncy 影响 |
| `Locomotor.Bounce.Restitution` | 定点，0..1，默认 1 | 反弹速度保留率 | 与损耗共同限制出射速度 |
| `Locomotor.Bounce.Loss` | 定点，>=0 格每帧，默认 0 | 每次反弹速度损耗 | 损耗过高时不再反弹 |
| `Locomotor.Bounce.MinSpeed` | 定点，>=0 格每帧，默认 0 | 最低有效反弹速度 | 低于门槛按原到达事件结束 |
| `Locomotor.BlockedByTerrain` | bool，否 | 地表扫掠 | 不指定实体标签仍可撞地 |
| `Locomotor.BlockedByTags` | 最多 8 个 TagId，默认空 | 柱体碰撞 | 不能靠地形开关排除己方 |
| `Locomotor.TerrainStep` | u16 地形级，0 | 上升沿检查 | 0 逐段检查，正值依赖地形阻挡 |
| `Locomotor.LaunchLink` | DataLinkId，和延时成对 | 发射平台关联 | 离架前失主与离架后分开 |
| `Locomotor.LaunchDelay` | u16 帧，和关联成对 | 离架准备 | 不作为补弹间隔 |
| `Locomotor.ClimbHeight` | 定点格，和俯仰成对 | 分段爬升 | 同角度不同切段高度 |
| `Locomotor.ClimbPitch` | 定点角，和高度成对 | 爬升俯仰 | 不决定等待姿态 |
| `Locomotor.RestPitch` | 定点角，沿用爬升角 | 待发姿态 | 改变静置角不改变爬升角 |
| `Locomotor.TiltDelay` | u16 帧，0 | 俯仰等待 | 不改变离架后速度 |
| `Locomotor.DescentRatio` | 定点倍率，1 | 俯冲 | 上升阶段不变 |
| `Locomotor.BlendDescent` | bool，否 | 渐进式俯冲 | 与显式 DescentRatio 互斥 |
| `Locomotor.DescentProbe` | 定点格，0 | 判断进入下降段的探测距离 | 与碰撞半径、俯冲速率独立 |
| `Locomotor.RaiseRate` | 定点速率，0 | 升起 | 不改变弹体散布 |

<a id="effect"></a>

## Effect（3）

| 原生字段 | 类型和缺省 | 消费语义 | 独立变化、拒绝条件或迁移 |
| --- | --- | --- | --- |
| `Effect.Op` | 效果操作 | 单一叶节点 | 不能同时声明集合或序列 |
| `Effect.Sequence` | 有序效果引用 | 前一步生效后执行后续步骤 | 不提供跨帧等待 |
| `Effect.Set` | 同桶效果引用 | 统一前态求值与仲裁 | 不靠列表顺序强制先后 |

<a id="event"></a>

## Event（21）

| 原生字段 | 类型和缺省 | 消费语义 | 独立变化、拒绝条件或迁移 |
| --- | --- | --- | --- |
| `Event.Event` | 事件，必填 | 普通事件、OnWatch 或 OnReceipt | 受理、提交与放行分开判定 |
| `Event.Global` | 布尔，否 | 全局订阅 | 不代表只执行一次 |
| `Event.Order` | i32，缺省无 | 仅同步伤害前置阶段 | 不能给异步动作排序 |
| `Event.Condition` | 条件列表，缺省真 | 普通事件守卫或持续谓词 | 下降沿消费已判断的变化 |
| `Event.Effect` | 效果列表 | 经原有桶统一结算 | 跟踪请求只发出一笔有效操作 |
| `Event.Watch.Scope` | 枚举，OnWatch 必填 | Global、House、Entity、Visible、Identified | 看见外观不保证识破 |
| `Event.Watch.House` | u8，省略时按各方 | 限定玩家槽 | 须在本局存在 |
| `Event.Watch.Rect` | 四个 i32，缺省不限 | 包含两端的格坐标矩形 | 拒绝端点倒置 |
| `Event.Watch.Surface` | u16，缺省不限 | 物理支承面 | 同 XY 桥下不算桥面 |
| `Event.Watch.Filter` | FilterId，缺省无 | 观察方可知的阵营和静态标签 | 不许用隐藏状态探测伪装 |
| `Event.Watch.Edge` | 默认 Rise | Rise、Fall、Enter、Leave 或 Death | 进出按实际路径，目击死亡须有权限 |
| `Event.Watch.Hold` | u32 正帧数，1 | 首次达标帧计入 | 瞬时事件必须为 1 |
| `Event.Watch.Initial` | Evaluate | Baseline 只记初值 | 瞬时事件不设基线 |
| `Event.Watch.Enabled` | ConditionId，缺省启用 | 独立启停 | 停用不等于失联 |
| `Event.Watch.Disable` | Reset | Reset 清等待，Pause 保留剩余帧 | Pause 须有启停条件 |
| `Event.Watch.Limit` | u32，0 不限 | 成功次数上限 | 未受理不计成功 |
| `Event.Watch.Quota` | Instance | Instance、House 或 Global | 多目标可共享每方限额 |
| `Event.Watch.Cooldown` | u32 帧，0 | 按额度范围冷却 | 不替代武器冷却 |
| `Event.Watch.Until` | Dispatch | Dispatch、Committed、Released | 实际出厂才算 Released |
| `Event.Watch.RetryDelay` | u32 帧，0 | 未受理后的重试间隔 | 不重发已扣费操作 |
| `Event.Watch.Retries` | u16，0 | 额外尝试次数 | 与间隔一起为正或一起为零 |

<a id="queue-manager"></a>

## QueueManager（20）

| 原生字段 | 类型和缺省 | 消费语义 | 独立变化、拒绝条件或迁移 |
| --- | --- | --- | --- |
| `QueueManager.Scope` | Entity 或 House，默认 Entity | 调度主体 | 共享工位不产生玩家施法资格 |
| `QueueManager.Concurrency` | u16，1–256，默认 1 | 并发工位 | 队尾可等待 |
| `QueueManager.Capacity` | u16，1–256，默认 1 | 订单容量 | 上限不小于工位数 |
| `QueueManager.ExitOffsets` | 最多 256 个不重复格偏移，默认空 | 候选出口 | 出口受阻不改订单数 |
| `QueueManager.RallyOffset` | 格偏移，可缺 | 集结起点 | 有服务槽时拒绝 |
| `QueueManager.Service.Offset` | 定点三轴，服务组必填 | 槽内位置 | X、Y 的绝对值均小于半格，Z 在 0–64 格之间，必须有出口 |
| `QueueManager.Service.Facing` | u16，可缺 | 停放方向 | 不决定进场速度 |
| `QueueManager.Service.Period` | u64 正帧数，服务组必填 | 服务周期 | 维护原机不应产生新机 |
| `QueueManager.Service.Pulse` | EventId，服务组必填 | 服务动作 | 更换效果不影响周期 |
| `QueueManager.Service.Resource` | CounterId，服务组必填 | 库存 | 续补库存与战损分开 |
| `QueueManager.Service.ClientTag` | TagId，服务组必填 | 候选资格 | 标签不授予生产权 |
| `QueueManager.Service.Dispatch` | u64 帧，0 | 起飞间隔 | 与 Release 同为正值或均为 0，正值须用 Entity 队列 |
| `QueueManager.Service.Release` | u64 帧，0 | 出击放行 | 不替代服务周期 |
| `QueueManager.Service.OffMap` | bool，否 | 停放位置 | 离图要求 Dispatch 与 Release 均为正 |
| `QueueManager.Service.MaintainFull` | bool，否 | 维护策略 | 独立于停放和出击间隔 |
| `QueueManager.Service.Dependent` | bool，否 | 失去宿主 | 决定在途成员是否随宿主失效 |
| `QueueManager.Service.RetryDelay` | 正 u32 帧，可缺 | 暂无有效服务位时等待再申请 | 不产生新机，也不吞掉排队订单 |
| `QueueManager.Service.VacancyDelay` | u64 正帧数，可缺 | 空位补充等待 | 仅限 Entity 队列，需匹配 Vacancy 技能 |
| `QueueManager.Service.QueueVacancies` | bool，否 | 补充的工位选择 | 依赖 VacancyDelay，延时结束后才能申请工位 |
| `QueueManager.Service.TargetFilter` | FilterId，可缺 | 派发目标 | 依赖正 Dispatch 与 Release，机体自身的武器筛选另算 |

## 空中编队与投放

以下是上述字段的组合用例，包含效果、步骤和表现键，不计入宿主字段数。

- `Eff_SendFlight(carrier)` 指向地格。带成员时写 `Eff_SendFlight(carrier,member,count,passes)`，成员数 1–64 且不超过容器容量。显式航次数 1–254。载体需空中飞行，乘员为地面实体，均不能是蓝图。
- 主动地格步骤可组合 `KnownLandTypes` 与 `SearchRadius`（最多 16 格）。附近全是已知不合格地形才拒绝。未知格不透露隐藏占用，投放时执行权威检查。
- `Cond_InPassRange(Self,距离)` 依当前航次目标计算平面距离。`Eff_ReleaseAirborne(Self,下降运动器,横向偏移)` 尝试释放队首，受阻保留成员，成功重置无进展航次。下降通过 `LandToGrid` 交接占格和控制权。`When.DescentAge` 只控制可见实体的图层。
- 可编译的完整原稿见[实战包](../../crates/engine-client/scenarios/skirmish-pack/rules/support.ini)。

## 供电与演出

- `Eff_SetTimerPaused(OwnerHouse,Event_IronReady,true)` 挂起已有计时器。传 `false` 从剩余时长恢复，重复设置同值不重计。暂停中追加时长累加到余量，重置建立新的活动截止帧，取消清除整个键。见 [YRGridUnlock](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/infiltration.ini)。
- [铁幕着色](../../crates/engine-client/scenarios/skirmish-pack/visuals/structures/superweapons.ini)按状态剩余帧选用 `Brightness.Start`、`Brightness.Loop`、`Brightness.End`，各曲线从第 0 帧起，支持 2–32 个节点，亮度 0–2。
- [坠落碎片](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/fragments.ini)可声明 `MaxFallSpeed`，单位为 leptons/帧。视觉落地不结算第二次伤害。
