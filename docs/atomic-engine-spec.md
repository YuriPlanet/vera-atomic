# VERA Atomic 引擎规格

[文档目录](README.md) · [模块与数据流](reference/engine-architecture.md) · [运行契约](reference/primitive-contracts.md) · [INI 说明书](manual/README.md) · [路线图](roadmap.md)

> **规则与回放格式** · 首个正式 Release 前只读写当前布局，按源码提交和内容指纹复验。

这里规定谁持有状态、何时提交以及什么可以被观察。字段用法由手册维护，具体单位参数见[遭遇战对照](reference/skirmish-parameters.md)。查已知偏差用[差异总表](reference/skirmish-behavior-audit.md)，查自动化和现场证据用[里程碑记录](README.md#里程碑与验收)。

[产品边界](#scope) · [输入与分发](#inputs) · [运行规则](#runtime) · [回归基线](#fixtures) · [工程约束](#constraints) · [演进边界](#evolution)

<a id="scope"></a>

## §1 产品范围与设计原则

1. **面向 INI 作者。** Mod 作者通过纯 INI 定义玩法与表现。每项新增玩法都要有配置入口和可复现的 INI 测试。
2. **优先组合现有能力。** 例如护盾由计数器、伤害拦截和恢复事件组成。只有现有机制无法表达时，才新增底层原语。
3. **允许两种使用方式。** 作者可以直接使用底层字段，也可以调用 `@Preset` 或它提供的简写。同一对象上的同一预设只能选用一种入口。多个 Mod 的命名冲突由作者或外部工具处理。
4. **只负责局内。** 引擎提供窗口客户端、命令行和无头运行器。大厅、房间、选图与战役菜单由外部 CnCNet 客户端提供。单局上限为 32 个玩家槽和 20,000 个存活实体。

### 三大支柱

| 权威状态 | 引擎负责 | 由作者组合 |
| --- | --- | --- |
| 泛对象化 | `EntityHandle(slot, gen)`、生命周期、组件、占格与关联 | 建筑、步兵、载具、抛射体、树木、矿柱、工具箱与蓝图 |
| 泛技能化 | 受理、充能、操作进度、费用、冷却、提交与取消 | 武器、生产、研发、战略技能、部署、维修与变卖 |
| 通用运动器 | 确定性定点积分、路径意图、通行许可及落位事务 | 地面行驶、悬浮、飞行、弹道、降落伞、传送与冲量 |

优先拆成状态或周期触发、目标筛选和效果链。简写交给 `Preset` 与 `PresetCompat`。新增底层能力前，按[四步检视](../AGENTS.md#下沉内核前的四步元逻辑检视)说明无法组合的缺口、跨玩法复用场景、边界和纯 INI 回归。热路径按数据结构批处理，逐帧积分、寻路和伤害算术不改写成逐实体事件。

<a id="inputs"></a>

## §2 输入、编译与分发

### 2.1 规则与表现

- **规则。** `engine-schema` 统一读取 Atomic INI、展开预设并校验引用。`engine-sim` 接收强类型规则。主仓保留[遭遇战明文包](../crates/engine-client/scenarios/skirmish-pack/)。[三路回归](reference/testing-and-replays.md#rule-pack-tests)对照明文、挂载预设库与直接加载运行规则包。首个差异帧、受影响的规则编码与未变的行为投影见 [M10 联合验收](milestones/m10-skirmish-acceptance.md#batch-g)。
- **客户端。** `engine-client` 读取 [YR-Core 视觉库](manual/06-battlefield-visuals.md#视觉预设)、[阵营布局](manual/08-interface-and-controls.md#阵营布局)和[音频](manual/07-audio-and-eva.md)。视觉预设、阵营布局与显示时钟不进入规则指纹或仿真状态。窗口通过只读观察获取事件和状态，通过受检命令入口提交操作。
- **原版输入。** 保留只读二进制素材解码、现有地图外围读取与 CnCNet 启动协议，不增加原版规则、美术或音频 INI 的运行时解析。原版文件中不写入 Atomic 键。
- **格式。** 正式 Release 前只维护当前配置、接口和格式。语义改变时保留场景和操作序列，重录受影响的基准。历史实测结果按原构建复验。详见[工程约束](../AGENTS.md#编译执行与确定性)。

预设参数和 `Calc` 在编译期展开。原生键和受检简写共用字段清单，重复映射、冲突默认值和同一预设的双入口都须明确诊断。宿主显式的原生字段优先，列表拼接显式选择 `Append` 或 `Prepend`。类型、引用、静态环由 `engine-schema` 校验，实际运行能力由接收模块复验。

### 2.2 旧数据与地图

**[YR 风格离线前端](manual/10-yr-compiler.md)**。`engine-client` 的独立 `vera-yr` 目标按基础包、YR 差异、Atomic 原生补丁的顺序生成文件，复用原生规则、开局和客户端配置校验。工具独占三份 YR 差异文件的语法和注册名映射。运行时不解析差异文件，仿真与格式不变。[M9-1](milestones/m09-map-and-naval-acceptance.md#m9-1) 已在独立工具中接入遭遇战地图与地块素材投影。[M11](milestones/m11-ai.md) 的 `vera-yr ai` 离线编译 `aimd.ini` 四表。手写与生成的配置都由同一份 AiPlan 解析，指挥官只能读取本方获准的事实、公开起点和命令回执。队伍及生产需求由应用维护。仿真按受击方投影当帧的有效伤害，匿名来源不提供身份或位置。观察缓存不进逻辑哈希。`Guard` 的是否允许受击还击随命令编码，驻守姿态进入逻辑哈希，与单位自主索敌分开。[M14](roadmap.md#offline-migration) 复用同一编译路径，扩展整包迁移、地图脚本、内联规则、Ares 和 Phobos 行为映射。

- **地图输入**。外部 CnCNet 完成选图，启动薄适配在开局前调用独立 `vera-yr` 转换旧图。原生输入与转换结果共用装配和校验流程。新增旧格式解析留在离线工具，F9 复验只依赖已装配的原生数据。
- **[M9-1 原生场景](milestones/m09-map-and-naval-acceptance.md#m9-1)**。`.vascene` 封装 VAMAP、地块素材引用、对象来源与起点表。缓存不保存房间归属、玩家选择或编译后的模板 ID。VAMAP 地格标志位 `0x04` 标识阻挡基底上的静态预置锚点，参与逻辑指纹。该标志仅允许受信的初始单格静态实体申请既有租约，不改变地表类型、通行权限或动态放置。地图原有表面和规则新增表面合计检查容量、重复节点、端点与有向连接。F9 保存规则和原始拓扑，复验时按同一顺序装配。
- **[M9-1b 混排](milestones/m09-map-and-naval-acceptance.md#m9-1b)**。离线工具将包内具名地块、旧图可选覆盖层或原生地图解析为唯一的逻辑地格。装配时先计算支撑高度、坡码、阻挡和双向边，再解析 LAT。场景的表现区保存实际引用的 TMP、色板、变体种子、阴影引用、子块和外观锚点。渲染器共享地形图集和解码预算，区域只切换素材绑定。逻辑地格参与 VAMAP 指纹，表现区只参与场景完整性校验。详见[作者入口](manual/02-entities-and-world.md#mixed-tiles)。

- **[开局和同盟](milestones/m10-skirmish-acceptance.md#modes)**。地图只保存对战类别资格。装配层从房间选择和包内缺省值生成初始命令，部队复用生产定义、地表通行和子格容量。`SetAlliance` 在修改视野前检查 `[Diplomacy]`，落位按提交时的提供者筛选器复核。`ActiveCount` 按 `HouseOutcome` 与当前玩家设置分组，胜负由实战包订阅帧末标签变化决定。

### 2.3 素材与许可

**表现素材**。源码行为统一核对 `ra2-decomp`。`src/init.cpp` 先登记补丁档案再登记基础档案，`src/ccfile.cpp` 的只读打开先查散装文件。`src/startup.cpp` 与 `src/wpaudio/audio.cpp` 分别装配语言和音频档案。Atomic 由作者显式声明额外表现档案的顺序。现有 [CnCNet 装配](../crates/engine-client/src/app/cncnet/mod.rs)在调用[场景缓存](../crates/engine-client/src/app/map_package/cache.rs)前将包内 `assets/` 散装目录挂入 `RetailSources`。[地图转换](../crates/engine-client/src/bin/vera-yr/maps.rs)也挂载包目录。地图依赖与表现资源应按用途分别确定可见来源。

**[M10 只读挂载设计](milestones/m10-skirmish-acceptance.md#mix)** 要求表现档案由包显式声明，查找顺序由调用方持有。世界画面、HUD 和音频共用受限读取，成对数据必须来自同一实际来源。只替换表现档案时，场景内容、地图依赖回执、缓存键、规则指纹与逐帧状态不变。无头仿真不需要表现档案。

八个 crate 采用 [GPL-3.0-only](../LICENSE)。解码保留[素材来源与许可](../crates/engine-assets/NOTICE.md)以及[地图代码来源](../crates/engine-map/NOTICE.md)。Mod 配置与资产由各自权利人授权。只读参考原版可观察行为，独立实现仿真和表现，禁止直接引入旧引擎的玩法、规则和应用代码。

### 2.4 CnCNet 启动与 Mod 分发

- 本地 `-SPAWN`、`spawn.ini`、`spawnmap.ini` 和 `RA2MD.INI` 的适配位于 [CnCNet 入口](../crates/engine-client/src/app/cncnet/)。同引擎锁步、Tunnel 与握手见 [M13](roadmap.md#cncnet-l2)。命令行和无头入口独立可用。
- `PresetPack` 保留宿主展开所需的预设。`RuntimeRules` 直接提供编译结果，默认剥离路径、行号、注释、预设及内部节名。用 `@PublicBinding=yes` 公开需要按名引用的符号，包括界面和 AI 使用的条件。`--strip-all` 适用于无需名称绑定的入口。
- `.vrules` 使用 SHA-256 检查内容完整性，不提供签名或防逆向保证。禁止引入原生或 Wasm 解密插件、破坏调色板和队色的隐写水印。参见[导出与挂载](reference/testing-and-replays.md#rule-pack-tests)。

<a id="runtime"></a>

## §3 运行规则与观察边界

### 3.1 十类原语

| 类别 | 状态与职责 |
| --- | --- |
| 对象 | 代际句柄统一身份，外部接口使用不透明 `EntityId`。槽位重用不能继承旧引用。 |
| 组件 | `EntityStore` 维护等长热列和按需附加的组件。预约与稀疏索引随生命周期更新。 |
| 标签 | 区分实体、玩家、同盟、阵营和全局作用域。自动同名标签与显式同名定义冲突时报错。 |
| 计数器 | 区分实体、玩家、同盟和全局账户。同桶增量合并后限幅，事件主体取实际写入的作用域。 |
| 条件 | 组合布尔判断、值表达式和受检选择器。同桶读取共同前态。 |
| 目标与空间 | 所属关系、可见性、资格、表面与空间范围分别检查。候选搜索与最终提交分别复验。 |
| 事件与状态 | 按模板和触发点订阅，按根顺序和广度优先派生。状态到期和周期使用各自的结算阶段。 |
| 技能 | `Ability` 共用操作身份和费用进度，`QueueManager` 负责队列容量、并发与工时。 |
| 运动与表面 | `Locomotor` 统一速度和运动策略。表面、边和支承决定合法位置，落位须取得实际租约。 |
| 界面与表现 | 客户端从已授权的只读快照和回执生成图形、声音与交互，不直接改写世界。 |

具体执行阶段、预算、熔断、状态哈希与文件布局见[运行契约](reference/primitive-contracts.md)。八个 crate 的依赖方向见[架构图](reference/engine-architecture.md)。

### 3.2 对象、地图与关联

- **[M9-2 地图生态](milestones/m09-map-and-naval-acceptance.md#m9-2)**。地图基底持有固有通行属性，资源只写入分页瓦片，可毁障碍、矿柱和预置箱使用原生实体。包声明地形映射时，离线工具报告未映射项并跳过，不将缺失的对象固化为阻挡。天然岩石或桥位上的地形物消失时保留基底限制。围墙按可见快照维护相邻四格，队色和帧选择不参与仿真。矿柱的周期、延迟、筛格和箱子的接触奖励均由 INI 组合。
- **[M9-3 桥隧](milestones/m09-map-and-naval-acceptance.md#m9-3)**。地图保存分段表面、控制位置及有向连接。仿真复用现有占位事务，定时通过仅持有出口租约，途中退出空间观察。通行时间、开闭与延后命令影响后续状态，地形阴影和洞口遮光仅在客户端采样。
- **[M9-5 基础海军与两栖运输](milestones/m09-map-and-naval-acceptance.md#m9-5)**。待放蓝图保留生产者临时锚点。预览和落位以 `Footprint.Adjacent`、`Footprint.Surfaces` 与基地邻接条件判断临岸水域。出口以 `ExitSurfaces` 与产物通行条件取交集。三阵营船厂共用 `YRNavalFactory`、`QueueManager` 和通用运动器。`SurfaceMask` 的 `Ground`、`Water`、`Air` 和 `Beach` 分别占 1、2、4、8 位值。地面通行、邻岸、地基和出口共用[接触面分类](manual/03-movement-and-pathfinding.md#shore)。沙滩保留独立地材，导图不按履带速度把沙滩设为全局障碍。船厂交付动画由 `UnitProduced` 驱动，建筑落位与单位交付分别判断。装卸事务按 `CargoSize` 消耗容器容量，并检查可选的 `Container.SizeLimit`。沉没水线、水花/航迹和 `When.WaterType` 图层切换只保存在客户端表现态，按实体代际记录水线，不进入状态哈希或回放。

**关系与生命周期**。`DataLink.OnSourceLost` 显式选择 `Keep`、`Detach` 或 `Transfer`，转移同时指定 `TransferFilter`。`Forward` 通过已有反向索引从来源向成员传播一跳，同一输入对接收者去重。`Eff_LinkEntities` 可从派遣出生事件的来源建立关联，沿用代际校验和失效策略。

**载位与挂接**。有序内容决定容器条件。内舱和外吊分开计量，校验唯一父级、深度、代际与同桶争用。`Attachment.Foreign` 允许异主挂接，`Attachment.Exclusive` 限制唯一子体。宿主死亡先处理显式救援，再对子树中实际损失的对象各结算一次。嵌套射击要求直接载位和全部外层授权，使用射手自己的技能与冷却，宿主提供空间原点和命令。见[驻军与轮射](milestones/m10-02-economy-and-garrisons-acceptance.md)、[外吊与嵌套射击](reference/skirmish-parameters.md#m10-3-c2)。

**瓦片采集路线**。定时装载、续采、交付与入口重选沿用 `RouteCycle` 的稀疏任务和有界搜索，适用于采集、装运和到站服务。任务计时起点进入状态哈希。共享容量在既有转账写集上仲裁。采集量、价格和结算仍由 INI 计数器与事件定义。可见的倒车偏移和卸货车型只属于客户端。详见[采集配置](manual/05-abilities-production-and-economy.md)。

### 3.3 技能、费用与生产

| 时点 | 判定和提交 |
| --- | --- |
| 受理 | 受信任的发令方只能代表自己。实体检查代际、归属与挂载，玩家技能检查玩家授权。进入队列不能绕过授权。 |
| 多选 | 按稳定身份逐个判定，各自结算。回执按输入帧、序号和操作身份关联，受理与实际生效分开通知。排队转入施法保留身份。 |
| 开工 | 队列按 `Concurrency` 分配工位，首次产生正工时才锁定动态价格。费率变化不回算已完成工时。无产物的研发可以只交付效果。 |
| 支付 | 同一操作沿用一份费用进度，按原账户整组预检。首次有效提交锁定费用，选点、空写和被否决的写集不算生效。 |
| 连发 | 允许多个技能共享冷却键。中间有效发射保留短间隔，末发写入完整冷却。换乘后原键继续计时。 |
| 完工与放行 | 出生提交结清订单并发出生产通知。普通出口在落位前保留订单。[受控出厂](reference/exit-track.md)在厂内登记实体和视野，独占宿主通道，按门状态、出口占用和运动器解除控制。解除前不能接令、开火或受普通伤害。 |
| 撤销 | `AbandonWhen` 按发起方条件求值，依队列顺序释放未提交项，含已付待放行阶段。按尚可退的实付余额结算一次，已放行产物保留。 |
| 易主 | 原主另有合格工厂时可保留共享订单。只有结清且配置允许移交的待放行订单随厂迁移，保留编号和期限，不重复付款。 |

配额按模板和所属方统计，累计占用参与哈希。比例转账受可提供份额、余额与容量共同约束，缩放余数随成交写入收款方指定计数器。见[作者接口](manual/05-abilities-production-and-economy.md)、[订单撤销与来源关联](manual/05-abilities-production-and-economy.md#order-revoke)及[技能验收](milestones/m10-ability-acceptance.md)。

**服务与补充**。服务槽维护宿主、机位和空缺截止帧。到期由自动生产索引唤醒技能，按代际、机位与该次期限复验。费用与出生沿用技能事务。排队只在显式配置时占用工位，回收维护保留原句柄。停靠是否离图在发布空间成员和视野前确定。

**授权与接管**。实体标签可以提供玩家技能授权。信号计时按全局、玩家或代际实体寻址，同名信号只重置自身目标的期限。无源投射分别保存发令方、物理起点和可选射手。临时控制持有唯一归还关系，永久接管先撤销归还权。归属变更同步处理视野与订单。

### 3.4 运动与战斗

- **地面运动**。`Entity.SubCellSlots` 决定共享容量。格网 A* 使用 `ExpandOnce`、稳定方向排序和受限绕行预算。通行、占位、弯道与速度分别判定，跨格余量不穿越表面链接。寻路配置仍为七项常用、二十一项进阶，见[移动手册](manual/03-movement-and-pathfinding.md)。
- **自由运动**。悬浮相对高度、速度与传送恢复期限由仿真持有。`Status.OverrideLocomotor` 复用离地和落地事务。下降先确定实际支承面再验证通行与占位，完好桥面被占时不得穿透。落点失败可触发 `OnLandingBlocked`。见[桥面、落点与弹道](reference/skirmish-parameters.md#m10-3-ab)。
- **命令与命中**。强攻保存获准的实体或明确表面与坐标，回放不重复拾取。命中时冻结接触面，区域查询先按局部表面连续性过滤再截断。空中无地面编号，`SurfaceId=0` 是有效地表。显式表面失效时终止依赖它的操作。
- **伤害与归因**。`Armor` 和 `Warhead` 提供倍率及标识。溅射和衰减由 `SearchArea`、`ValueExpr` 与 `Eff_DealDamage` 组合。在途弹体保留发射时代际、制导归属与火力快照，射手死亡或槽位复用不取消伤害，射手易主按命中时归属计分。见[损失归因](reference/skirmish-parameters.md#m10-3-c4)。
- **状态与目标**。状态策略中 `AutoTargets=Ally|Any` 只调整自动索敌的缺省关系，保留显式关系、可见性、层面与对象资格过滤。状态从未生效变为生效时清除持有者原武器指令，不转交所有权。技能持续关系与状态、计数和事件可组合表达[合力抹除](milestones/m10-04-11-combat-and-production-audit.md#special-ops)。磁电抬升仍由向量运动器执行。

[空援](milestones/m10-ability-acceptance.md)沿用玩家技能、费用和计时器。整队入场一次预检实体位，成员直接进入容器，离舱沿用原句柄。航次和下降状态参与哈希。选点只读取观察方获准的地形，投放时再核实际通行和支承面。

**稀疏地格场**。单格定时效果不能表达多个独立来源的连续强度、同心续期和逐格叠加后的一次采样。由规则表定义计时、衰减、强度上限和信号，仿真只维护有界场源和待发的代际句柄，逐格和与到期索引可重建。权威状态按规范顺序哈希，空场空队列不写入额外字节。相同查询与信号可用于环境伤害、区域补给或移动抑制。数值倍率、施加对象、免疫和刷新条件由规则组合，客户端只接收获准显示的格。实例见[地格场与高阶玩法](milestones/m10-04-11-combat-and-production-audit.md#closeout)。核弹的发射、命中和表现另见[战略技能验收](milestones/m10-ability-acceptance.md)。

### 3.5 信息权限与画面

**视野**。`Eff_SetMapSight`、`Eff_SetMapShroud` 按实体来源维护全图视野与局部遮蔽，纳入哈希，来源删除或易主时清理或转移。解除视野保留探索记忆。`Eff_ExploreMap` 负责显式探索或清除非可见区域的探索记录。

**准入与可见性**。技能准入由仿真提供。侧栏、热键及指针复用同一检查，`PickSelf` 只确定施法者。维修、出售和切换单栋供电复用已有机制，不在客户端维护费用与供电账本。观察权限先于图标配对、声音和缓存更新。建筑只记忆最后可见的组合层，世界绘制共享逐像素雾权重。帧缓存、音频与光效都不参与状态哈希。见[三路对照及离屏验收](milestones/m08-combat-acceptance.md#m8-f)。

**事件来源**。开启采集时按带代际的蓝图句柄关联原生产者，成功落位消费一次，易主和销毁使关联失效。投影只保留观察者可见的生产者。直接销毁效果携带提交技能的可选 ID。客户端按 [SHP 配置](manual/06-battlefield-visuals.md#shp-lifecycle) 选择退出片段，复用同一组可见提示驱动画面与声音。展示关联与播放时钟不参与规则结算、状态哈希或录像编码。

**[建筑对位](manual/06-battlefield-visuals.md#building-anchor)**。客户端在选定战区素材后按每张 SHP 的画布解析中心锚点。图层继承锚点时保留坐标方式，主体、配对阴影与深度采样共用对应的有效锚点。显式原名加载可覆盖预设的文件名替换，图像切换不改变仿真占地。

**动画采样**。客户端从已提交提示取得发射点和瞄准方向，独立 SHP 片段与碎片落地共用节拍和分段透明度。切速保留已播进度。SHP 与 VXL 碎片共用运动参数，独立表现资源无需占用模板 ID。变卖逆播、销毁音效和战术提示分别按提交事件的来源技能匹配。逻辑帧驱动尾烟和线尾，渲染重绘不重复触发。热重载仅在片段表一致时保留引用旧片段编号的实例。详见[画面对照与测试边界](milestones/m06-skirmish-acceptance.md#m66d)。

**动态 VXL**。客户端按可见姿态准备投影，模型和占用列按资产共享。新姿态的颜色、遮罩和深度由 GPU 批量生成，复用世界精灵的材质、雾和深度测试。精确拾取、坡面支撑和设备能力不足时，CPU 可用同一姿态按需生成像素。两条路径均不回写仿真，见[缓存边界与 F9 对照](milestones/m08-combat-acceptance.md#m8-vxl-gpu)。

**战术反馈**。Shift 下令复用现有移动命令的追加位。客户端从观察帧获取目标意图，对本方选中实体按需读取剩余命令目标与容器内模板序列。查询不返回寻路节点、临时让格或附着物。悬停名称、编队号和载荷按完整句柄与可见性过滤。显示时钟、消息缓存与几何预算仅属于客户端，不修改仿真状态或编码。见[配置与边界](manual/06-battlefield-visuals.md#tactical-feedback)。

<a id="fixtures"></a>

## §4 六套纯 INI 回归原稿

下列原稿用于规则编译回归。运行行为看[配方与测试说明](manual/09-presets-and-examples.md)，逐帧确定性另由[黄金回放和三路对照](reference/testing-and-replays.md#rule-pack-tests)验证。

1. [条件武器技能与抛射体](../crates/engine-schema/tests/fixtures/rule_compiler/01_weapons.ini)
2. [矿车与精炼厂（通用采集循环原型）](../crates/engine-schema/tests/fixtures/rule_compiler/02_harvesting.ini)
3. [黄金护盾与伤害拦截](../crates/engine-schema/tests/fixtures/rule_compiler/03_shield.ini)
4. [两次选格多段主动技能](../crates/engine-schema/tests/fixtures/rule_compiler/04_chronosphere.ini)
5. [工厂、集结与数据链](../crates/engine-schema/tests/fixtures/rule_compiler/05_factory.ini)
6. [雷达与生产里程碑奖励](../crates/engine-schema/tests/fixtures/rule_compiler/06_production_reward.ini)

<a id="constraints"></a>

## §5 工程约束

完整约束及五维自审见 [AGENTS.md](../AGENTS.md)。下表保留工程记录引用的 C1–C12 编号。

| 编号 | 约束 | 检查重点 |
| --- | --- | --- |
| C1 | 终端零编程 | 玩法提供 INI 与纯 INI 回归，运行时不依赖作者编程。 |
| C2 | 原语准入 | 四步检视后才扩展底层，业务默认值放在预设。 |
| C3 | 稀疏组件 | 统一身份，热列紧凑，冷数据按需挂载。 |
| C4 | 加载期编译 | 仿真使用强类型 ID，遵守[源码禁用项](../.github/scripts/check-workspace.ps1)。 |
| C5 | 确定性 | 禁用不安全代码。仿真采用 Q32.32、稳定顺序、15 TPS 和逐帧哈希。 |
| C6 | 事件仲裁 | 同桶共同前态，广度优先派生，超预算丢弃整桶并诊断。 |
| C7 | 观察隔离 | 快照并行读取、确定顺序提交。开关表现采集不改变哈希。 |
| C8 | 句柄与命令 | 防止跨代引用和越权发令，维护平行存储与哈希不变量。 |
| C9 | 依赖与规模 | 八个 crate 单向依赖。Rust 文件超过 800 行先拆分再扩展，硬上限 1,000 行。 |
| C10 | 双层配置 | 底层原语独立可用，上层封装常见组合，明确混装冲突。 |
| C11 | 回归与门禁 | 六套原稿和 [ci、gpu、retail、scale、playtest](reference/testing-and-replays.md#test-flow) 按范围验证。 |
| C12 | 产品边界 | 聚焦局内，隔离旧数据与外部协议，依据可观察行为独立实现。 |

<a id="evolution"></a>

## §6 演进边界

**配置依据。** 默认遭遇战按[固定的标准化 YR 主表与全部正式扩展](milestones/m10-skirmish-acceptance.md#sources)核对。[声明追溯](milestones/m10-skirmish-acceptance.md#复现配置审计)按类别保留来源和重写位置，静态登记与实际运行分别验收。旧输入保留为差异和离线转换样本。运行时只新增原生配置入口。原版源码解释执行语义，商业素材不随源码分发。[差异总表](reference/skirmish-behavior-audit.md)记录每个版本实际可观察的结果。

**实战包与测试共用输入。** 对战从 `skirmish.ini` 及房间装配，自动化从同一包的 [scene.ini](../crates/engine-client/scenarios/skirmish-pack/scene.ini) 及地图装配。两者使用同一套明文规则、预设库和表现配置。专题覆盖层按测试显式组合，指定独立规则文件时不注入示例实体。场景的阵营计数器初值按规则上下限校验，以已有初始写入进入录像。

**提交与反馈。** [持续观察](manual/04-combat-and-events.md#watch)使用同一身份、可见性和订单结果。携带实际战果的[毒云、火流与碎片](milestones/m10-skirmish-acceptance.md#batch-e)由仿真持有时钟、接触和结算。弹体抵达记录保留真实位姿，接触地类由命中支承面单独给出。表现预算、隐藏或删除画面均不改变落水、伤害或第二次派生的资格。[标定染色、动态光、公开计时与语音](milestones/m10-skirmish-acceptance.md#batch-f)只消费当前观察方获准信息，客户端不得据此反查隐藏目标或修改仿真。

**材料读取与逻辑隔离。** [assets.ini](manual/06-battlefield-visuals.md#mix) 只参与客户端的二进制表现资源选择。地图导入、转换缓存和规则编译都不依赖该清单。换包或热重载先构造候选，失败保留现有视图。新 [Status 生命周期选项](manual/04-combat-and-events.md#follow-transform) 复用状态计时器，未开启时保留原有语义。

**局内并行边界。** 事件线程独占仿真、命令和表现事件的消费。渲染线程只取得当前画面的几何、精灵和授权快照，至多一帧在途。成功提交后才更新拾取和 HUD，重配视口及退出时收回前一帧。录像可以把只读的规范字节交给独立线程，最多暂存一个未完成的摘要。每帧都要保留原有字节顺序和状态哈希，导出和结束必须收齐。仅本地不限速档可按包内 `FastForwardViewPercent` 合并画面组装。表现事件逐步入队，玩家视图每步仍走授权过滤。固定速度逐步组装。逻辑时钟、AI 预算和出厂时间均不依赖画面刷新。见[实测与范围](milestones/m11-ai.md#throughput)。

**观察与交互。** 实体的真实句柄、所属方、占格与外观分离。复制外观读取同桶前态，按代际保存模板及当时归属。[身份授权](milestones/m10-skirmish-acceptance.md#identity-evidence)分别判断位置可见、识破、手动或自动攻击、持续追踪和控制。近身操作沿用同一施法会话，鼠标上下文选择与邻格提交、进入后提交分开配置。

**公共信息的最小投影。** `Vision.Public` 只共享在场来源的常规视野。`Vision.IntentRadius` 与 `Visibility.Intent` 只授权符合条件的行动线或落点。`PublicActivation` 只在主动技能首次生效时广播技能 ID，不能推导目标、进度或取消。三者互不授予额外权限。客户端只消费投影，观察方变化时清空旧记录。见[公开信息检视与实测](milestones/m10-skirmish-acceptance.md#batch-g)。

**条件订阅与实际操作。** [`OnWatch`](manual/04-combat-and-events.md#watch) 复用 `EventDef`、条件依赖及到期索引。启动时按有效地图块、表面和玩家槽校验。实际位姿提交产生进出事实，帧末对变化键采样，下一到期帧在玩家命令之后复核。观察订阅只保留获准位置，真实目标句柄不进入玩家的动作上下文。`OnReceipt` 通过操作槽和代际回送受理、首次提交、实际出厂或失败。额度在受理期间占用，按所需的成功证据计次。取消、转移和失效各自解绑。进度、分配顺序、额度、期限和未完成关联进入状态哈希，地图块索引和只读开发追踪可重建或丢弃。普通规则没有订阅时不分配此运行态。

**M10 与 M11 的设计边界。** [L3 通用触发](reference/triggers-and-ai.md#l3)由仿真依据世界事实或获准的观察结果驱动，复用事件桶、计时器和技能提交。受理、扣费、产生效果和实际放行分别取证。[原生与导入战术](reference/triggers-and-ai.md#modern-ai)只读本方可知状态，经受信的玩家入口发令。[队伍行为](milestones/m11-ai.md#队伍字段与-l3-验收)按本方观察和操作回执推进，临时归属结束后撤销对应任务。[本地观战与电脑席位](milestones/m11-ai.md#stage-3)由客户端将原生策略绑定到实际参战席位。旁观者不占起点，无指挥权。离线全图快照仅供观战表现，电脑仍按各自合法视野决策，回放复验不重跑控制器。地图任务脱离电脑控制器也能运行，客户端提示不能代替真实操作回执。 [M10.5](roadmap.md#m10-5-gap) 单列本次冻结后的实战差异，按[同一张表](reference/skirmish-behavior-audit.md#priority-checks)留存来源、复现条件和验收证据。

**局内交互与观察。** [M10.5](milestones/m10-5-in-game.md) 用最近提交的视口解释指针输入。按下、移动与释放由同一捕获方消费。命令按发出时的成员和目标入队。仅受信任的开局配置选择黑幕或动态雾，回放记录相同取值。观察权限由仿真决定。客户端只对已获准显示的地表做边缘和光照插值，按可见体素材质做抗锯齿。跨高度的雾边按地形深度过滤黑幕和雾的浓度。[桥面选图](manual/06-battlefield-visuals.md#deck-visual)读取当前可见的桥节和受损状态，允许车道取帧与桥轴定位分离。动态雾中的旧画面仅属于原观察者。[建筑选框](milestones/m10-5-in-game.md#building-art)可从已编译的模板高度计算投影，也可由视觉配置指定高度。[计时图层](manual/06-battlefield-visuals.md#layer-public-timer)只读已授权的公开计时行，同一观察者连续看见阈值变化才播放过渡。样式、相机、字形、阴影与动画时钟留在表现层。必需素材在进局和重载提交前检查，无头入口保留纯规则路径。显式隐藏弹体仍可按真实弹着事件播放效果。对已识别实体的标签变化和获准通知分别采样。首次观察不补播历史闪烁，重绘不重复启动动画、声音或冷却时钟。[逐帧素材取样](reference/testing-and-replays.md#animation-audit)和局内事件分别记录。

**原生包与预设。** [遭遇战包](../crates/engine-client/scenarios/skirmish-pack/README.md#命名与查找)按用途划分清单。明文入口按包含顺序装配预设和宿主。外部挂载预设时只加载宿主。原版对象以注册名查找，资产名由表现配置独立指定。调整同类标识符可能重排编号，[改名核验](milestones/m10-5-in-game.md#pack)分别比较编译结果和录像。

**恢复与发布。** 影响后续仿真的任务进度进入规范态。影响后续发令的 AI 状态由会话保存。快放消费已记录的合并命令，恢复实时对局才继续决策。M12 负责存档，M13 验证唯一发令与跨端重连，M14 补齐整包转换与分发。正式首发在 [M15 复验](roadmap.md#m15)通过后进行。当前实现与待验项见[路线图](roadmap.md#开发顺序)。
