# VERA Atomic 引擎规格

> **规则与回放格式** · 首个正式 Release 前只读写当前布局，按源码提交和内容指纹复验。

开发期的规则流以 `VA\0` 标识，状态哈希以 `VERA-SIM-STATE` 区分数据域。`VAREPL\0` 后直接存规则和地图指纹，`VAMAP\0` 标记地图快照。`.vrules` 头共 58 字节，依次为 8 字节签名、各 1 字节的类型和剥离模式、各 8 字节的指纹和长度、32 字节 SHA-256。校验覆盖前 26 字节和载荷。上述格式没有版本字段，只接受当前布局。指纹和校验和不能替代结构、引用、长度及预算校验。复验历史记录请使用录制时的源码提交，布局变化后重新导出包和地图缓存。

[文档目录](README.md) · [架构与数据流](reference/architecture.md) · [运行契约](reference/primitive-contracts.md) · [里程碑](roadmap.md) · [INI 说明书](manual/README.md)

状态策略中 `AcquireAllies` 仅放宽自动索敌的缺省关系，保留显式关系、可见性、层面与对象资格过滤。状态从未生效变为生效时清除持有者原武器指令，不转交所有权。计数器、可刷新状态和事件可组合表达[合力抹除](milestones/m10-foundations-plan.md#special-ops)。磁电抬升仍由向量运动器执行。

后续玩法按 [M10-4 至 M10-11](milestones/m10-foundations-plan.md) 分批验收。持有授权从有效实体标签派生。队列按施法方的条件撤回尚未提交的订单，退出等待包含在内。退款只用该操作尚未结算的实付余额。飞行子体出生事件保留发起者，数据链沿用代际句柄及既有失效处理。全图实时视野与局部遮蔽由 `Eff_SetMapSight`、`Eff_SetMapShroud` 按实体来源计数并参与哈希，来源移除或易主时清理或转移。解除视野保留探索记忆。`Eff_ExploreMap` 显式写入探索或清除非可见区的探索记录。

区域分发和访问挂接宿主共用效果写集和预算。后者按代际句柄定位唯一宿主，无需空间扫描。设施附近的出厂派生使用编译期模板、成功放行通知和以目标为中心的有界落位。生产配额按模板和所属方记录，累计模式的历史占用参与规范哈希。订单在首次正速开工时锁价，费率变化不回算已完成工时。比例转账先确定可提供份额，再受余额和容量约束，缩放零头随成交写入收款方指定的计数器。

队列技能的 `AbandonWhen` 由发起方条件决定。先对活跃订单求值，再按队列顺序释放未提交项并按实付退款，包含已付待放行阶段。来源撤销不追收已放行产物。出生事件中的派遣来源可以通过 `Eff_LinkEntities`（操作编码 95）绑定到已有 DataLink，按来源查询和失效，不维护第二份成员表。边界见[订单与来源关联](manual/05-abilities-and-econ.md#order-revoke)。

本文规定产品范围、模块职责和开发约束。当前实现与计划分别列出。配置示例由说明书维护，[实战差异总表](reference/vera-base-differences.md)记录可观察差异，测试记录按场景和构建保存在[里程碑目录](README.md#里程碑与验收)。

**技能主体与授权**。命令分别携带受信任发令方、实体或玩家主体。实体须通过代际、归属与挂载检查。玩家只能代表自己，不能借队列取得授权。玩家授权标签的清除与未生效操作的退款在同一事件桶仲裁。信号计时按全局、玩家和代际实体区分，同名信号只重置其自身目标的期限。规则与回放只读写当前结构。

**多选与回执**。主动实体技能可声明多选派发。仿真先校验候选所属方和目标，再按稳定身份独立受理。每条命令有零到多项受理回执，按该帧的输入序号关联。观察接口只读，同一命令流开启或关闭回执产生相同的状态哈希。受理不代表效果已提交。表现采集按原命令帧、序号和操作身份向发起方提供后续变化。首个有效提交只通知一次，排队转入施法不更换公开操作身份。`DataLink.Forward` 显式开启来源到成员的单向联动，沿现有反向索引取一跳，同一输入内按接收者去重。

**服务与补充**。服务槽维护宿主、机位和空缺截止帧。到期由自动生产索引唤醒技能，按代际、机位与该次期限复验。费用与出生沿用技能事务。排队只在显式配置时占用工位，回收维护保留原句柄。停靠是否离图在发布空间成员和视野前确定。

**技能支付与冷却**。一次操作保存一份规范费用清单的结算进度。按原账户整组预检和扣款，首次有效提交锁定本次费用。纯选点、空写和被否决的写集不能以扣款本身作为生效依据。显式表面点贯穿捕获、再次搜索、占位和提交，失去支承后原操作失效。连发中间命中或有效投出后保留同键短间隔，末发写入完整冷却。见[作者接口](manual/05-abilities-and-econ.md)和[分批核验](milestones/m10-ability-acceptance.md)。

**动态 VXL**。客户端按可见姿态准备投影，模型和占用列按资产共享。新姿态的颜色、遮罩和深度由 GPU 批量生成，复用世界精灵的材质、雾和深度测试。精确拾取、坡面支撑和设备能力不足时，CPU 可用同一姿态按需生成像素。两条路径均不回写仿真，见[缓存边界与 F9 对照](milestones/m8-acceptance.md#m8-vxl-gpu)。

**M6-6d 动画采样**。客户端从已提交提示取得发射点和瞄准方向，独立 SHP 片段与碎片落地共用节拍和分段透明度。切速保留已播进度。SHP 与 VXL 碎片共用运动参数，独立表现资源无需占用模板 ID。变卖逆播、销毁音效和战术提示分别按提交事件的来源技能匹配。逻辑帧驱动尾烟和线尾，渲染重绘不重复触发。热重载仅在片段表一致时保留引用旧片段编号的实例。详见[画面对照与测试边界](milestones/m6-acceptance.md#m66d)。

**M6-7c 战术反馈**。Shift 下令复用现有移动命令的追加位。客户端从观察帧获取目标意图，对本方选中实体按需读取剩余命令目标与容器内模板序列。查询不返回寻路节点、临时让格或附着物。悬停名称、编队号和载荷按完整句柄与可见性过滤。显示时钟、消息缓存与几何预算仅属于客户端，不修改仿真状态或编码。见[配置与边界](manual/06-visuals-audio-ui.md#tactical-feedback)。

**M6-6c 只读表现边界**。开启采集时按带代际的蓝图句柄关联原生产者，成功落位消费一次，易主和销毁使关联失效。投影只保留观察者可见的生产者。直接销毁效果携带提交技能的可选 ID。客户端按 [SHP 配置](manual/06-visuals-audio-ui.md#shp-lifecycle) 选择退出片段，复用同一组可见提示驱动画面与声音。展示关联与播放时钟不参与规则结算、状态哈希或录像编码。

## §1 产品范围与设计原则

### 1.1 产品边界

1. **面向 INI 作者。** Mod 作者通过纯 INI 定义玩法与表现。每项新增玩法都要有配置入口和可复现的 INI 测试。
2. **优先组合现有能力。** 例如护盾由计数器、伤害拦截和恢复事件组成。只有现有机制无法表达时，才新增底层原语。
3. **允许两种使用方式。** 作者可以直接使用底层字段，也可以调用 `@Preset` 或它提供的简写。同一对象上的同一预设只能选用一种入口。多个 Mod 的命名冲突由作者或外部工具处理。
4. **只负责局内。** 引擎提供窗口客户端、命令行和无头运行器。大厅、房间、选图与战役菜单由外部 CnCNet 客户端提供。目标为最多 32 个玩家槽和 20,000 个存活实体。

### 1.2 输入与分发

- **规则。** `engine-schema` 统一读取 Atomic INI、展开预设并校验引用。`engine-sim` 接收强类型规则。主仓保留[遭遇战明文包](../crates/engine-client/scenarios/skirmish-pack/)。[三路回归](reference/cncnet-and-testing.md#rule-pack-tests)对照明文、挂载预设库与直接加载运行规则包。
- **客户端。** `engine-client` 读取 [YR-Core 视觉库](manual/06-visuals-audio-ui.md#视觉预设)、[阵营布局](manual/interface.md#阵营布局)和[音频](manual/audio.md)。视觉预设、阵营布局与显示时钟不进入规则指纹或仿真状态。窗口通过只读观察获取事件和状态，通过受检命令入口提交操作。
- **原版输入。** 保留只读二进制素材解码、现有地图外围读取与 CnCNet 启动协议，不增加原版规则、美术或音频 INI 的运行时解析。原版文件中不写入 Atomic 键。
- **格式。** 正式 Release 前只维护当前配置、接口和格式。语义改变时保留场景和操作序列，重录受影响的基准。历史实测结果按原构建复验。详见[工程约束](../AGENTS.md#仿真与确定性)。

**[三大支柱的策略边界](roadmap.md#pillar-policy)**。空间排他与地表许可分别验证。技能编译后持有确定的工时通道和产物位置策略，触发来源不参与选择。移动器的速度范围、航点引导、制动下限与落位搜索各自独立。它们决定热路径上的速度积分、姿态和租约，事件链不能替代逐帧积分。生产、采集和状态覆写均复用既有状态所有者。相同表面逐边验证，余量不跨链接。

**瓦片采集路线**。瓦片脉冲看不到移动目标、连续停留时长和泊位有效性。定时装载、续采、交付与入口重选沿用 `RouteCycle` 的稀疏任务和有界搜索，适用于采集、装运和到站服务。任务计时起点进入状态哈希。共享容量在既有转账写集上仲裁。采集量、价格和结算仍由 INI 计数器与事件定义。可见的倒车偏移和卸货车型只属于客户端。详见[采集配置](manual/05-abilities-and-econ.md)。

**[M6-5h 规则与验证](milestones/m6-acceptance.md#m65h)**。蓝图占格与揭雾共用落位生命周期。实体目标施法沿用原会话，治疗事件在同桶写入提交后派生。地面传送走原占格事务，驻留服务沿用队列出口、受控向量和实体计数器。预约、阶段与到期帧参与状态哈希。开发期按当前格式原地重录。

[M6-5h 现场复验](milestones/m6-acceptance.md#field) 核对出击返航、部署开火、追踪目标失效、矿格密度、移动阴影与兵营和战车厂出厂显示。旧录像输入差分与重新导图验收分开记录。

**[M6-8a 离线前端](manual/yr-compiler.md)**。`engine-client` 的独立 `vera-yr` 目标按基础包、YR 差异、Atomic 原生补丁的顺序生成文件，复用原生规则、开局和客户端配置校验。工具独占三份 YR 差异文件的语法和注册名映射。运行时不解析差异文件，仿真与格式不变。[M9-1](milestones/m9-plan.md#m9-1) 已在独立工具中接入遭遇战地图与地块素材投影。[M11-3](roadmap.md#offline-migration) 继续扩展 Ares、Phobos、AI、战区扩展项与旧地图内联规则迁移。

**表现素材**。只读核对 `vera-mod-base` 的 `2b49b6823`。在 `src/assets/asset_manager.rs` 中，`from_roots` 登记 Mod 散装文件并保留安装副本，`mod_asset_candidates` 经 `presentation_asset_candidates` 按来源选择候选。Atomic 在 CnCNet 导入地图后，使用 `RetailSources` 将包内 `assets/` 放在安装档案前，供单位、图标与声音使用。只验证散装素材优先级与安装源隔离，不挂载作者的 MIX 或改变地图投影。

- [M6-3a](roadmap.md#m6-3a) 规定队列与施法会话分阶段接管同一操作的时钟与费用。产物通过统一提交事务落位，省略冷却与显式零冷却的计费和连发语义相同。预设数值先按目标类型求值，再检查时序和组件约束。
- [M6-3b](roadmap.md#m6-3b) 将固定基线、跨 worker 与双平台比对分开校验。执行和比较共用[规模清单](../.github/scripts/scale-plan.ps1)，缺失结果即失败。自动化范围见[测试流程](reference/cncnet-and-testing.md#test-flow)。

### 1.3 对象、技能与运动

运动控制只产生本帧意图，悬浮相对高度、速度和传送恢复截止帧归仿真持有。下降先确定实际支承面，再检查通行与占位。强攻命令保存授权的实体或明确表面及坐标，回放不重复拾取。弹体在接触或抵达时冻结命中面，区域搜索先按局部地表连续性过滤再截断候选。空中命中没有地面编号，地表 0 仍是有效节点。C1 的 SCHP 以同一代际完成降落占位与变形，落点预检失败发出 `OnLandingBlocked`，过渡期禁射，状态刷新不重置飞行年龄。C2 的 HIND 将十座内舱与单车外吊分离计数；挂载关系校验唯一父级、深度、代际与同桶争用，延迟卸货按原宿主关系复核，带载起降由母机姿态与挂点派生并恢复原朝向。`Attachment.Foreign` 允许保留各自所属的异主挂接，`Attachment.Exclusive` 限制宿主仅一个挂点子体；挂接子体不可申请主动技能，宿主 `OnDeath` 可用 `Eff_VisitAttachments` 解除后再销毁，无出口时子体随宿主一并销毁。C3 把嵌套射击限定为直接载车开放载位与全外层授权同时成立，射手、直接宿主、命令所有者与观察对象分开记录，按母机姿态和 AlternateFLH 合成炮口，增益单次应用，锁定或脱挂时取消蓄力并退款。C4 以共享拓扑子树界定销毁闭包，在救援提交后逐层归因损失并只派发一次 `Phase::PostDeal`；在途弹体保留发射时代际、制导归属与火力快照，射手死亡或槽位复用不取消伤害，易主按命中时归属计分。见 [M10-3 A、B 批](reference/skirmish-pack-yr-parity.md#m10-3-ab)、[C1](reference/skirmish-pack-yr-parity.md#m10-3-c1)、[C2](reference/skirmish-pack-yr-parity.md#m10-3-c2)、[C3](reference/skirmish-pack-yr-parity.md#m10-3-c3)与 [C4](reference/skirmish-pack-yr-parity.md#m10-3-c4)。[D 批核对](reference/skirmish-pack-yr-parity.md#m10-3-d)涵盖整轮扫射计费、移动机位回收、潜艇探测和逐槽补弹。

[空援](milestones/m10-ability-acceptance.md)沿用玩家技能、费用和计时器。整队入场一次预检实体位，成员直接进入容器，离舱沿用原句柄。航次和下降状态参与哈希。选点只读取观察方获准的地形，投放时再核实际通行和支承面。

战略设施以玩家标签授权，常规核弹从实际发射井执行。临时控制使用带代际的单一归还关系，永久接管先撤销归还权。归属变化沿用同桶预检、订单交接与视野更新。另一座合格工厂仍在时，原主的共享在产订单保留。仅已结清且声明随厂移交的放行订单迁移，保留编号与期限，不再建立付款关系。无源投射保存发令方，物理起点和可选射手分别处理。计时器按主体、事件寻址，暂停时保留剩余帧，撤权与取消分别处理。铁幕复用运营条件、库存费用、区域查询和状态修饰。空地释放仍提交下一轮计时，未提交的选点不扣费。

[M10-2](milestones/m10-2-acceptance.md) 的库存复用实体计数器，支付沿用技能费用提交。容器拓扑持有轮射游标及截止帧。乘员使用自己的技能与冷却，宿主提供空间原点和命令。进驻阶段用有限状态控制准入，表现读取剩余时间，不提交额外移动或占位。

[M10-1](milestones/m10-1-acceptance.md) 将计数器比较统一为值比较。候选枚举可复用，事件前态查询与写入时的出生预约独立校验。定时信号和状态截止共享索引堆实现，各自保留到期阶段、载荷与预算。单槽截止和连续技能操作按原职责调度。

容器提交的有序内容决定条件结果。多个技能可明确共享一个冷却键，不受换乘影响。表面判定使用当前支撑层，视觉抬升不改仿真坐标。待发弹体使用来源关联和原队列额度，离架后按槽计时，飞行由统一向量运动器推进。客户端只读获准条件和发射阶段。

- **泛对象化**：建筑、步兵、载具、战机、抛射体、可燃地形、围墙、工具箱与建筑蓝图统一抽象为 `EntityHandle(slot, gen)` 与稀疏组件；实体默认自动持有同名标签（可通过 `[EntityDefaults]` 或个体 `AutoNameTag` 开关配置），行为由组件和配置决定。[泛对象与世界](manual/02-entities-and-world.md)
- **泛技能化**：生产是技能的真子集。超武、武器、工厂生产、部署、维修、变卖与科技研发统一向单条正交 `[Ability:*]` 管线合流；生产特化队列分配和产物放置、出厂，共享技能可用性、费用、充能、暂停、取消、退款和提交，不设独立业务规则或账本。队列可处理仅有 `Effects` 的研发，UI 与技能逻辑彻底解耦。[泛技能与经济](manual/05-abilities-and-econ.md)
- **通用向量与格网运动器**：地面格网 A*（固定 `ExpandOnce`，可配正交/对角步长与 `CornerMode`、`Entity.SubCellSlots=1|3|5`、8×8 局部修补、4 worker 只读并行、`SurfaceId` 桥隧、`NavClearance` 净空、4×4 威胁图与泛对象 `PassageRules`）与自由空间 `VectorBody` 质点向量核心（悬停/固定翼/弹道/三维冲量/状态覆写移动器/沿途碰撞与碾压）共同对齐 **15 TPS（1 秒 = 15 帧）** 逻辑基准；客户端以调速与高刷亚帧插值分离视觉流畅度与逻辑时钟。原生运动字段使用显式单位：`SpeedPerTick`/`MinSpeedPerTick` 为格/帧，`TurnSpeed` 为圈/帧，`SteeringGain` 为向量转向增益，`AccelFraction`/`BrakeFraction` 为每帧满速比例，`Thrust` 为格/帧²；旧原生键 `Speed`、`MinSpeed`、`Acceleration`、`Deceleration`、`TurnRate`、`AngularTurns` 明确报错，作者侧 `Drive.*`/`Hover.*` 等简写在预设内换算为同一组原生字段。[移动与寻路](manual/03-movement-and-map.md)


> [!NOTE]
> 以下三项约束决定了实现方式。
> 1. **`[Armor]`/`[Warhead]` 是 `Eff_DealDamage` 的倍率表与标识**。将溅射几何和距离衰减收归 `SearchArea`、`ValueExpr` 与效果器组合。状态、截击、按弹头区分死亡动画由效果器、状态与表现提示表达。
> 2. **大面积再生矿石走稀疏瓦片层，单柱资源/树木/工具箱走统一实体**：在 2 万同时存活实体配额下，避免成千上万格矿石挤占 `EntityStore` 热槽位。
> 3. **角点自由高度网格与立体多层桥列入长期规划**。当前以通用稀疏 `SurfaceId(u16)` 覆盖单层桥梁，沿用 TMP 素材和冻结中的地图外围读入。

| 决策维度 | 当前基线结论 | 说明与边界 |
| :--- | :--- | :--- |
| **V1 玩法兼容范围** | **通用原语底座 + 现代直觉经典遭遇战** | 底层原子原语覆盖 YR 与高频扩展通用能力；遭遇战预设坚持 L3 现代直觉并保留原生寻路/表现对齐选项，不还原 `gamemd` 历史崩溃/内存怪癖；Ares/Phobos 配置由计划中的离线工具批量迁移 |
| **父子数据链失联策略** | 编译期显式指定 | `DataLink.OnSourceLost` 必须显式指定 `Keep` / `Detach` / `Transfer`（`Transfer` 须配 `TransferFilter`） |
| **高层封装 INI 语法** | **Atomic 高级标签与显式 `@Preset`** | `PresetCompat` 处理已定义的 Atomic 高级标签别名。同一宿主不得混用同一预设的两种入口。 |
| **V1 地形系统边界** | **原版高度/阻挡导入 + 稀疏瓦片 AE + `SurfaceId` 桥梁表面** | 辐射等效果作为稀疏 `TileEffect` 挂在地图格；桥梁/隧道经 `[SurfaceSpan]`/`[SurfaceLink]` 表达；自由角点网格划入 V2 |
| **现有 CnCNet 客户端接入** | **外围两阶段适配（L1 已就绪、L2 延后）** | 适配器严格隔离在 `engine-client` 与 `engine-net`，`engine-sim` 完全无感知，不与旧 `gamemd.exe` 跨引擎联机 |
| **Mod 分发与资产保护** | 现有 `.vrules` 支持去除符号，`.vpak` 署名清单与内容指纹列入规划 | 不提供 DRM 或解密插件。详见[启动与分发](#24-cncnet-启动与-mod-分发)。 |

---

## §2 逻辑分层与模块依赖

### 2.1 五层逻辑与数据流

```mermaid
flowchart TD
    subgraph L1["1. 规则与宏编译层 (engine-schema · 加载期一次完成)"]
        INI["多层 INI 与 Mod 包"] --> EXP["双层展开器 (隐式经典键值与 @Preset 模板 -> 原子)"]
        EXP --> COMP["静态编译器 (Tag / Counter / Condition / Effect -> 密集数字索引与字节码)"]
    end

    subgraph L2["2. 资产与地图底座 (engine-assets / engine-map)"]
        AST["只读资产解码 (MIX / SHP / VXL / TMP / PAL / CSF)"]
        MAP["瘦身静态地形 + SurfaceId 表面 + 1B/格 Clearance + 8x8 分块"]
    end

    subgraph L3["3. 统一原子仿真内核 (engine-sim · 运行期零字符串)"]
        ENT["统一 EntityHandle(slot, gen) + 热 SoA 表 + DenseSparseSet 按需组件池"]
        SCOPES["多级作用域 Tags(5级) & Counters(4级)"]
        BUS["精准分桶事件总线 (EventBus) + 深度限流 BFS 效果队列"]
        PIPE["确定性管线: 指令链 -> 只读并行寻路与仲裁 -> 向量运动 -> 索敌/技能与弹道 -> 权威提交"]
    end

    subgraph L4["4. 表现防火墙协议 (engine-render-proto)"]
        PKT["极瘦只读 RenderFramePacket + UiBindingPacket (永不克隆世界)"]
    end

    subgraph L5["5. 纯数据驱动客户端 (engine-client)"]
        REN["wgpu 深度渲染 + 15 TPS/亚帧插值 + 音频 EVA"]
        UI["纯 INI UiCanvas 画布 + 侧栏/小地图 + F3/F5 沙盒调试"]
    end

    COMP --> PIPE
    MAP --> PIPE
    ENT <--> PIPE
    SCOPES <--> PIPE
    BUS <--> PIPE
    PIPE --> PKT
    AST --> REN
    PKT --> REN
    PKT --> UI
```

### 2.2 Workspace 8-Crate 物理分层（编译器强制无环）

1. **`engine-math`**：确定性定点数 `SimFixed`、检查算术与地形高度标尺。
2. **`engine-assets`**：只读二进制解码器（`.mix` / `.shp` / `.vxl` / `.hva` / `.tmp` / `.pal` / `.csf` / `.wav` / `.bag` / `.idx`）及 `ArchiveSource` 抽象，零玩法逻辑。
3. **`engine-schema`**：INI 层叠与 `[#include]`、双层预设宏展开器、静态交叉引用与环检查、密集数字 ID 与版本化编码编译器。
4. **`engine-map`**：静态地形底盘、`.map` 导入、`SurfaceSpan`/`SurfaceLink` 表面与静态 `Clearance` 净空计算。
5. **`engine-sim`**：10 大原子原语的唯一权威宿主，源码按 `core`、`rules_eval`、`events`、`abilities`、`motion`、`combat`、`world` 七领域组织（`#![forbid(unsafe_code)]`，禁用 `String`、`HashMap`/`HashSet`、`BTreeMap`/`BTreeSet`、浮点与墙钟）。
6. **`engine-net`**：版本化回放格式、逐帧 `state_hash` 校验，以及后续锁步协议与 CnCNet L2 传输封装。
7. **`engine-render-proto`**：跨线程只读表现协议（`RenderFramePacket` / `TerrainPacket` / `UiBindingPacket`）。
8. **`engine-client`**：应用装配（`app/`）与原生窗口客户端（`window/`，`vera-client` 强制 YR 素材），`vera-headless` 仅启用 `app` 特性零图形链接。

更详尽的模块职责与编译依赖矩阵见[架构图纸](reference/architecture.md)。

### 2.3 原 VERA20k 资产解码复用边界与许可证

- **全仓 `GPL-3.0-only`**：全部 8 个工作区 Crate 统一采用 `GPL-3.0-only`；Mod 作者编写与分发的 INI、`.vrules`、`.vpak` 与美术音频数据属于外部数据输入，版权与许可归原作者所有。
- **4 级复用红线**。二进制素材解码归 `engine-assets` / `engine-map`，旧 `.map` 外围读取在迁出前冻结。渲染数学与深度方案按 `RenderFramePacket` 在 `engine-client` 独立实现。`spawn.ini` / `RA2MD.INI` 与 Tunnel 薄适配隔离在 `engine-client` / `engine-net`。禁止引入旧 `vera20k-core`、`sim/`、`rules/`、`app/` 代码。 [局内表现参考合同](../AGENTS.md)

### 2.4 CnCNet 启动与 Mod 分发

- **CnCNet 分阶段接入**：L1（本地 `-SPAWN` / `spawn.ini` / `spawnmap.ini` / `RA2MD.INI`）已隔离在 `engine-client/src/app/cncnet/`；L2（同引擎借道房间/Tunnel 联机与 `rules_fingerprint` 握手）延后至单机打磨及 V1 Schema / `.vrules` 完成后接入 `engine-net`；永久保留纯 CLI 与无头测试作为一等入口。[接入契约与五档测试](reference/cncnet-and-testing.md)
- **去逻辑符号 `.vrules` 与署名 `.vpak` / `.fingerprints`**：M6-2 提供两种 `.vrules` 载荷。`PresetPack` 保留编译所需的预设定义，供宿主展开。`RuntimeRules` 默认剥离源码路径、行号、注释、预设定义与内部逻辑节名。允许的表现、场景和 AI 绑定通过对应规则节的 `@PublicBinding=yes` 显式公开，包括 UI 和 AI 引用的 `Condition`；预设可声明公开共享 Tag/UiSlot。`--strip-all` 完全去符号，适用于无需名称绑定的入口。`SHA-256` 校验容器完整性，不是签名或防逆向保证。后续 `.vpak` 支持现代压缩、包头署名元数据（`SHA-256` + 可选 Ed25519）与离线像素/音频纯内容指纹 `.fingerprints` 抓拆包盗用；**永久禁止 `.dll` 原生插件与 Wasm 资产解密扩展**，严禁对 256 色 SHP/VXL 做破坏调色板与 Remap 的隐写水印。

---

## §3 十类原语与设计契约

各项配置见 [INI 说明书索引](manual/README.md#索引)，运行期阶段顺序与预算上界见[原语契约](reference/primitive-contracts.md)。

| # | 原子原语 | 核心形态 | 能力与契约摘要 |
| :--- | :--- | :--- | :--- |
| 1 | **Unified Entity** | `EntityHandle(slot, gen)` | 统一建筑、步兵、载具、战机、抛射体、资源、可燃地形、围墙、箱子与蓝图；单局上限 32 玩家 / 20,000 活实体 |
| 2 | **Sparse Components** | SoA 热列 + 按需组件池 | `Transform`、`Vitality`、`Weapons`、`Appearance`、`Collider`、`EcaHost`、`Counters`、`Abilities`、`CommandQueue`、`UiBindings` 与 `Container`/`Attachment` |
| 3 | **Scoped Tags** | `TagId(u32)` + 分页位集 | Entity / House / Ally / Side / Global 五级作用域；支持 `AutoNameTag` 与同桶清除优先 |
| 4 | **Scoped Counters** | `{ val, min, max, initial }` | Entity / House / Ally / Global 四级作用域；增量合并后限幅、实变派发、可绑定 `ValueExpr` 与 UI |
| 5 | **Validators** | 树/扁平谓词字节码 | `All`/`Any`/`Not`、标签/计数/状态/存活/所属/概率、`ValueExpr` 比较（深度 ≤ 16，指令 ≤ 64） |
| 6 | **Target Filters & Spatial** | 8×8 分块网格 + 筛选器 | `Cylinder`/`Sphere`/`Cone`/`Line`、`IndexTag` 标签分桶、`SortMode`、`Verses` 继承及可选 32 玩家实时视野门控 |
| 7 | **ECA & Status** | 分桶 `EventBus` + BFS + 伤害钩子 | 25 类事件、`Set` 与 `Sequence` 阶段屏障、三阶段同步伤害改写、`Status`（修饰/周期/脉冲/验证器）与稀疏 `TileEffect` |
| 8 | **Unified Abilities** | 统一 `OperationStore` 账本 | 涵盖武器、主动超武、`CastStep` 多段选点、统一生产队列（`Concurrency` 控制工位，`Capacity` 控制总容量）、`Effects` 纯研发、`DataLink`（`Keep`/`Detach`/`Transfer`）与采集 `RouteCycle` |
| 9 | **Locomotors & Surfaces** | 格网 A* × `VectorMotion` × 队列 | 可配 `[Pathfinding]`、`Entity.SubCellSlots=1\|3\|5`、`SurfaceSpan`/`SurfaceLink` 桥梁隧道、`NavClearance` 净空、4×4 威胁、`PassageRules`、三维 `VectorBody` 与冲量 |
| 10 | **Data-Driven UI & Visuals** | 只读快照、Atomic `visuals.ini` 与 `UiCanvas` | `RenderFramePacket` / `UiBindingPacket`、原生素材发现、步兵序列、建筑状态层、独立 SHP 动画、持续粒子、状态染色与体素残骸、体素光照与姿态、侧栏与画布、`audio.ini` / EVA、F3/F5 沙盒 |

---

**稀疏地格场**。单格定时效果不能表达多个独立来源的连续强度、同心续期和逐格叠加后的一次采样。由规则表定义计时、衰减、强度上限和信号，仿真只维护有界场源和待发的代际句柄，逐格和与到期索引可重建。权威状态按规范顺序哈希，空场空队列不写入额外字节。相同查询与信号可用于环境伤害、区域补给或移动抑制。数值倍率、施加对象、免疫和刷新条件由规则组合，客户端只接收获准显示的格。当前包使用这套能力表达 DESO、DTRUCK、NANRCT 的地面残留，未开放 NAMISL。

## §4 六大黄金纯 INI 验证基线

六套黄金原型原稿持续参与编译与回归验证（详见 [07 · 预设与配方手册](manual/07-presets-cookbook.md)）：
1. [条件武器技能与抛射体](../crates/engine-schema/tests/fixtures/rule_compiler/01_weapons.ini)
2. [矿车与精炼厂（通用采集循环原型）](../crates/engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini)
3. [黄金护盾与伤害拦截](../crates/engine-schema/tests/fixtures/rule_compiler/03_shield.ini)
4. [两次选格多段主动技能](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini)
5. [工厂、集结与数据链](../crates/engine-schema/tests/fixtures/rule_compiler/05_factory.ini)
6. [雷达与生产里程碑奖励](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini)

---

## §5 工程约束

> [!CAUTION]
> 下表概括长期约束。开发与评审流程以 [AGENTS.md](../AGENTS.md) 为准。

| 编号 | 约束名称 | 核心红线 |
| :--- | :--- | :--- |
| **C1** | **终端零编程铁律** | 引擎能力必须同步暴露纯 INI 与纯 INI 回归测试；永久禁止 `.dll` / Wasm 解密插件或预设 Modder 编程 |
| **C2** | **原子化准入红线** | 禁止硬编码业务耦合结构；入核前必须通过四步“元逻辑不可再分检视” |
| **C3** | **逻辑大一统、物理极稀疏** | 语义统一为 `EntityHandle(slot, gen)`；内存层严禁胖结构体，未挂载稀疏组件占 0 字节 |
| **C4** | **加载期全编译、运行期零字符串** | 仿真源码禁止 `String`、`HashMap`/`HashSet`、`BTreeMap`/`BTreeSet`、浮点与墙钟 |
| **C5** | **确定性与第一天回放** | `engine-sim` `#![forbid(unsafe_code)]`，Q32.32 确定性算术 + 逐帧 `state_hash` 跨平台对齐 |
| **C6** | **事件零轮询、顺序无关与熔断** | 事件分桶、同桶共同前态、BFS 派生预算熔断并带 INI 源位置诊断 |
| **C7** | **并行读写分离与表现防火墙** | 只读计算后确定顺序仲裁提交，表现协议永不克隆世界、关闭观察零哈希差异 |
| **C8** | **句柄隔离与 `EntityStore` 不变量** | 对外仅暴露不透明 `EntityId`，校验发令 House 与存活；实体同名标签与显式 `[Tag]` 冲突报错 |
| **C9** | **8-Crate 单向 DAG 与文件上限** | 物理无环 8 Crate；单 `.rs` 文件软预警 800 行（超限先拆后扩）、硬上限 1,000 行 |
| **C10** | **双层 INI 封装与混装边界** | 底层原语与高层 `@Preset` 同步推进；不将“任意 Mod 混装零冲突”设为引擎目标 |
| **C11** | **6 大黄金纯 INI 与五档门禁** | `ci`（无商业素材纯无头）/ `gpu` / `retail` / `scale` / `playtest`（CnCNet 自选图两分钟实机手测）分层验收 |
| **C12** | **遗产与客户端边界隔离** | 严守局内引擎定位（无大厅/主菜单），局内表现参考 `vera-mod-base` 按 L3 独立实现，禁止泄密本机绝对路径 |

---

## §6 长期演进蓝图

```mermaid
flowchart TD
    M0["M0–M4 规则与通用原语"] --> M5["M5 寻路、表现、迷雾与规模"]
    M5 --> M6["M6 预设、遭遇战与局内表现基线"]
    M6 --> M7["M7 HUD、操控与音频"]
    M7 --> M8["M8 三阵营基础、战场画面与战斗反馈"]
    M8 --> M9["M9 统一战区、地图生态、桥隧、寻路与基础海军"]
    M9 --> M10["M10 高阶玩法、运动与三阵营科技树"]
    M10 --> M11["M11 AI、存档与离线迁移"]
    M11 --> M12["M12 CnCNet L2 与联机终验"]
    M12 --> M13["M13 分发与作者工具"]
    M13 --> M14["M14 立体地图与战役"]
```

图中箭头表示规划顺序。[未完成工作](roadmap.md#pending)包括集中真人复测、远端规模门禁与 M9 起的后续计划。优先按 YR 和 Ares 的实际游戏行为验收，VERA 独有增强另列。[M7](milestones/m7-acceptance.md) 通过既有 INI 原语组合四栋建筑，收支从已提交的计数器差额单向投影。采集开关不改变结算、状态哈希或回放格式，M8 起涉及新规则的反馈须先有可验证的事件来源。[开火暴露](roadmap.md#m8-7)由仿真决定可见性，画面和声音服从观察权限。[生产准入](roadmap.md#m8-tech)在仿真侧校验，侧栏只读查询手动下单结果。按 House、产物模板统计的在场与待生产数由实体和技能操作派生，操作最后一个持有者释放剩余名额。指定交货来源时复用 `DataLink` 代际关联，缺少来源不扩大搜索范围。生产完成后的出口等待沿用同一订单的施法调度，显式允许交接时只转移已完工订单。仿真维护独立瞄准轴、蓄能操作、协作来源及其预算进度。客户端读取已授权的轴向、动作和放行产物，其他玩家的待执行目标不参与投影。欢呼通过可回放的 `SignalUi` 传递，不写入玩法状态。见 [M8 D 批次](milestones/m8-acceptance.md#m8-d)。详见[差异与排期](roadmap.md#gap-routing)、[新旧编号对照](roadmap.md#renumber)与[现有基线差异总表](reference/vera-base-differences.md)。

**M8 的表现边界**。技能准入由仿真提供。侧栏、热键及指针复用同一检查，`PickSelf` 只确定施法者。维修、出售和切换单栋供电复用已有机制，不在客户端维护费用与供电账本。观察权限先于图标配对、声音和缓存更新。建筑只记忆最后可见的组合层，世界绘制共享逐像素雾权重。帧缓存、音频与光效都不参与状态哈希。见[三路对照及离屏验收](milestones/m8-acceptance.md#m8-f)。

### M9 地图与表现边界

- **地图输入**。外部 CnCNet 完成选图，启动薄适配在开局前调用独立 `vera-yr` 转换旧图。原生输入与转换结果共用装配和校验流程。新增旧格式解析留在离线工具，F9 复验只依赖已装配的原生数据。
- **[M9-2 地图生态](milestones/m9-plan.md#m9-2)**。地图基底持有固有通行属性，资源只写入分页瓦片，可毁障碍、矿柱和预置箱使用原生实体。包声明地形映射时，离线工具报告未映射项并跳过，不将缺失的对象固化为阻挡。天然岩石或桥位上的地形物消失时保留基底限制。围墙按可见快照维护相邻四格，队色和帧选择不参与仿真。矿柱的周期、延迟、筛格和箱子的接触奖励均由 INI 组合。
- **[M9-3 桥隧](milestones/m9-plan.md#m9-3)**。地图保存分段表面、控制位置及有向连接。仿真复用现有占位事务，定时通过仅持有出口租约，途中退出空间观察。通行时间、开闭与延后命令影响后续状态，地形阴影和洞口遮光仅在客户端采样。
- **[M9-1b 混排](milestones/m9-plan.md#m9-1b)**。离线工具将包内具名地块、旧图可选覆盖层或原生地图解析为唯一的逻辑地格。装配时先计算支撑高度、坡码、阻挡和双向边，再解析 LAT。场景的表现区保存实际引用的 TMP、色板、变体种子、阴影引用、子块和外观锚点。渲染器共享地形图集和解码预算，区域只切换素材绑定。逻辑地格参与 VAMAP 指纹，表现区只参与场景完整性校验。详见[作者入口](manual/02-entities-and-world.md#mixed-tiles)。
- **[M9-1 原生场景](milestones/m9-plan.md#m9-1)**。`.vascene` 封装 VAMAP、地块素材引用、对象来源与起点表。缓存不保存房间归属、玩家选择或编译后的模板 ID。VAMAP 地格标志位 `0x04` 标识阻挡基底上的静态预置锚点，参与逻辑指纹。该标志仅允许受信的初始单格静态实体申请既有租约，不改变地表类型、通行权限或动态放置。地图原有表面和规则新增表面合计检查容量、重复节点、端点与有向连接。F9 保存规则和原始拓扑，复验时按同一顺序装配。
- **[M9-5 基础海军与两栖运输](milestones/m9-plan.md#m9-5)**。待放蓝图保留生产者临时锚点。预览和落位以 `Footprint.Adjacent`、`Footprint.Surfaces` 与基地邻接条件判断临岸水域。出口以 `ExitSurfaces` 与产物通行条件取交集。三阵营船厂共用 `YRShipyard`、`QueueManager` 和通用运动器。船厂交付动画由 `UnitProduced` 驱动，建筑落位与单位交付分别判断。装卸事务按 `CargoSize` 消耗容器容量，并检查可选的 `Container.SizeLimit`。沉没水线、水花/航迹和 `When.WaterType` 图层切换只保存在客户端表现态，按实体代际记录水线，不进入状态哈希或回放。
- **[三大支柱交叉回归](milestones/m9-plan.md#shared-admission)**。目标引用按发令方的实际可见性校验。武器按同一前态收集候选、按稳定顺序复验提交。定时连接只保留通行身份与到期帧，待执行命令归原移动队列。装卸和自主着陆先校验实际承载面，再由占位事务取得落点。服务关系的反向索引由预约派生，蓝图生产来源代数仅供表现使用。

以下两项仍为计划。

- **[统一战区](milestones/m9-plan.md#m9-1b)**。地块素材集合、逻辑地表和区域外观分别配置。单图可混用多套零售与自定义地块集合，共用一套逻辑地格。原图 Theater 只决定默认素材预设。`engine-map` 提供静态地格、表面与连接。`engine-client` 通过 `engine-render-proto` 使用按素材绑定的色板和地块索引。等价外观替换不影响通行、逻辑指纹或逐帧哈希。
- **[动态通行](milestones/m9-plan.md#m9-3)**。`engine-sim` 统一持有表面启闭、在途状态、占格与出口预约。三级 Zone 复用 8×8 连通分量标记，以 32、128 格区域筛选通道。串行阶段确定分段目的地，工作线程只读同一批次。出口缓存按拓扑变更局部失效。命中与重建消耗相同逻辑预算，缓存内容不参与哈希，未来出口、前瞻游标与切弧进度进入移动哈希。船厂和运输沿用生产与容器事务。详见[分项验收](milestones/m9-plan.md#m9-4)。
