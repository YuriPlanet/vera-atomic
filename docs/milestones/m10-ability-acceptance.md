# M10 · 三大支柱、空援与战略技能验收

[里程碑目录](../README.md#里程碑与验收) · [设计与判据](m10-ability-plan.md) · [原生字段](m10-native-fields.md) · [技能与经济](../manual/05-abilities-and-econ.md) · [后续战斗、生产与科技](m10-foundations-plan.md#closeout)

## 范围

这份记录从调查基线 `f5c61ab3` 开始，追踪对象交接、技能调度与战略设施。查单个对象先看[三种空援、六座战略设施和四种普通心控](#strategic-cases)，查边界看[过载、接管与连续帧](#gh-boundaries)。生产入口以[实战名录](../reference/skirmish-pack-roster.md)为准。

各轮测试按当时的规则和输入记录。早期构建的哈希只供追溯，合入 #134 时的回放基准见 [J38](m10-foundations-plan.md#verification)。核弹的落地、核闪和蘑菇云另列[工作区调整](#nuke-timing)，不能用旧图或旧统计证明调整后的画面通过。

## 按批次看进度

| 批次 | 有独立记录的结果 | 证据边界 |
| --- | --- | --- |
| [A 对象与字段](#对象层反例) | 同句柄跨格换形、限额、双矿场、外吊蓄能、换代与 20,000 槽临时存储复用 | 预算读数不代表整场耗时 |
| [B 结算](#费用冷却和重试) | 产物与发射位仲裁、首效锁费、复合费用、储能、短间隔和受阻重试 | 矿场部署与搜矿周期分开验证 |
| [C 玩家主体](#原生入口与玩家主体)与[按槽补充](#机位补充与空位仲裁) | 无建筑施法、独立计时、撤权、收费与排队补机 | 只对已列授权和补充场景作结论 |
| [D 命令与界面](#command-tests) | 分层选点、前一步取样、单跳派发、多选回执、两类角标和换局清理 | 未测大规模全选收益 |
| [E 空援](#air-support) | 三项授权、整队入场、侦察、伞降及击落前后的乘员处理 | 水面、桥面、末帧争用与实机表现待联验 |
| [F 战略设施](#strategic-cases) | 供电与计时、铁幕、超时空传送、基因突变 | 逐项区分常规科技生产与定向布场 |
| [G 心控](#gh-boundaries) | 四种普通控制、过载、重复接管、心灵控制器的永久接收 | 已测 50/51 目标与四方争厂，未外推到满负载 |
| [H 联验](#gh-boundaries) | 核弹与风暴分阶段结算、控制环、闪电与光照切换 | 仍缺全部 13 项从正常科技起步到多轮使用的联合对照、真人与远端规模验收 |

### 对象层反例

[换形态测试](../../crates/engine-sim/tests/production/product_limit.rs)检查同一实体跨格更换模板，成功时按原位置撤销视野与索引，按新位置建立，保留冷却。目的地被占或达到正限额时原地不变。[关系迁移测试](../../crates/engine-sim/src/world/data_link/transfer_tests.rs)在 20,000 个历史槽位下连续结算两次，复用访问代次后两次均成功，65,536 工作预算剩余超过 20,000。这个数字是访问预算，不能换算为整局性能或 20,000 单位同屏帧耗时。

[外吊与借用射口](../../crates/engine-sim/tests/m10_3_c3/charge.rs)以遭遇战包的 HIND、BFRT 搭载纯 INI 的 60 帧蓄能乘员。起吊前已在预付，起吊后保留同一施法编号，倍率调整后一个逻辑帧积累两帧工时。母机改令时第一发仍指向原目标，第二发转向新目标，都用车体的 0 号口，余额从 1,000 变为 970 再到 940。最初测试把停止和解挂放在同帧，飞机尚在空中。[原生条件](../../crates/engine-client/scenarios/skirmish-pack/rules/passengers.ini)明确要求先落地。保留这个拒绝用例，确认落地后不会执行旧请求。重新下令才解挂，车内仍有一名乘员，车体武器恢复。

[卸载顺序](../../crates/engine-sim/tests/m10_3_c2_hind.rs)只留两个邻格。先落车，次帧四名机舱乘员中三人离舱。另等九帧，未重复解挂，最后一人仍在原机。空出一席后须重新下令，余员才会离舱。这两项验证没有调整仿真或预设。三组外吊和射口测试共 14 项通过。

[延时卸载对照](../../crates/engine-sim/tests/m10_3_c2_topology.rs)保留同一名乘员和同一停靠位置。原机继续持有乘员时，40 帧延迟到期允许离舱。提前卸下乘员、移除原机、在唯一释放的位置重新分配实体并装回同一人时，旧信号不会卸下新机的乘员。新机重新下令后可以卸下。拓扑专项 7 项通过。

## 费用、冷却和重试

| 范围 | 核验入口 | 判据 |
| --- | --- | --- |
| 同桶出生与发射位 | `cargo test --locked -p engine-sim --test b1_birth_emit` | 同一空位不能分给两个出生请求，拒绝时无产物、无扣费，有容量时逐项通知 |
| 首次有效提交 | `cargo test --locked -p engine-sim --test abilities operation_refunds` | 余额 100，三个操作各预付 20，零项、一项、三项生效后取消分别剩 100、80、40。空写、纯捕获与同桶自毁分开验证 |
| 多资源 | `cargo test --locked -p engine-sim --test b3_shared_payment` | 同账户同计数器合并后校验，总价溢出拒绝。玩家资金和实体弹药任一不足均无部分扣款。分期按累计完工量取整后做差，退款按实付部分结算 |
| 共键与连发 | `cargo test --locked -p engine-sim --test b4_cooldown_retry` | 形态切换保留原键，短间隔在中断后仍生效。首枚成功支付整轮弹药，最后一枚写完整冷却 |
| 矿场受阻 | `cargo test --locked -p engine-client --test yr_core_equivalence survey_` | 实战包自动到站、足迹被占，29 帧不改变，30 帧重新检查，同点可放则部署，仍受阻才重选。手动指定、合法停止和易主撤销意图，非法停止不撤销 |

`Cost` 最多声明 16 项。单价能力沿用本来的精度和分期节奏。只有多项分期共用工时分数。待款只订阅首个缺额的账户和计数器，被唤醒时复验全单。哈希中 0 表示无等待，1 至 16 代表规范费用表内的位置。玩家账户固定为受理时发令方，实体账户使用带代际句柄。会话只用一次本发提交标记，操作中保留可退余额与已付整轮进度。

`ChargeModifier` 的缺省值为 `RechargeSpeed`。实际采用生产倍率的规则和夹具显式声明 `BuildSpeed`，不由队列是否存在决定。侧栏单一价格保留原显示，多项按规则表列出。核对表现入口为 `src/app/input/tooltips.rs`、`src/app/presentation/sidebar_build.rs` 与 `src/ui/tooltips.rs`。

### 矿场为何需要两个接口

原版依据为 `ra2-decomp` 的 `src/slavemanager.cpp` 中迁移、尝试部署与等待重试的转换，以及 `src/unit.cpp` 的变形准入。原版 YR 的 `SMIN` 和 `YAREFN` 分别对应移动与部署形态。30 帧为部署受阻后的单次等待，150 帧是另一个搜矿周期。`src/factory.cpp` 的生产扣款与取消供对照，复合费用与首个有效提交为 Atomic 的约定。

目标进入地格不代表新足迹可放。`Cond_TransformFits` 复用变形事务的位姿预检，不抢占、不修改地图，也不能用于客户端查询未授权占格。`OnOrderAccepted` 只对已被接受的相应外部指令派发，内部效果移动不自行撤销。前者可用于部署、展开和换形时的空间预检，后者可撤销自动采集、巡逻和施法的旧意图。已有计时器、标签和区域查询完成后续策略，30 帧仅由 `YRArrival` 配置。实际提交仍须复验，预检不保证本桶的竞争结果。

### 回放差分

`classic-rules/base.ini` 的 `TankFire` 为两发、间隔 3 帧。固定测试 `authored_ai_completes_economy_combat_and_victory_with_exact_replay`，只切换有效首发是否写入共享短间隔。关闭时复现旧摘要 `f5c340e2055fa080`，开启时为 `b14cc1ab49b1dcc8`。两组各记录 2774 帧，其中 633 帧的状态哈希有差异。首差为第 2 帧，`b7775026a9f37d9a` 变为 `ffcbe737e09c55f5`。第 4 帧重新相同。两组均由玩家 1 在第 2775 帧获胜，末帧 `6a9884d79d6a9a0d`，峰值 AI 工作量均为 2334。只更新这条对局摘要并增加末帧断言。两套 500 帧黄金场景的原断言保持不变。

## 储能和目标身份

`b3_shared_payment/bundles.rs` 中的 `stock_recovery_is_one_bounded_order_and_full_stock_stops_the_clock` 使用两份实体库存、单个自动工位、10 帧生产工时与独立的 3 帧释放冷却。库存不足时不产生效果，恢复倍率归零后的 20 帧保留同一订单，倍率翻倍后续充，达到两份后连续 80 帧不再建单。随后连续点击验证冷却不能靠余额绕过。已经有界的计数器、自动队列、倍率和预付足以完成这一组合。

`abilities/active_abilities.rs` 用原来的 `04_chronosphere.ini` 复现首个地格命令重发。改动前第二步误把重发包当成目的地，等待会话消失。现在 `SelectAbilityTarget` 在施法编号后、目标类别前记录两个小端 16 位数，依次为步骤号和当前提示的代次。普通实体、纯地格、分层地格共用同一处理。观察者选点、受信任输入、回放、现场包和追踪保留该步骤。对单次待处理输入，第一条合法选择先得，尚未消费时的再次选择拒绝。旧步骤无法移动已捕获的对象或扣款。受阻后仍在等待的当前步骤允许重新选择。

同文件的原传送夹具另复现过同一步骤内的旧命令重放。首次选定 (9,9) 被挡，移走障碍后重放同一份输入，修正前单位从 (4,4) 自动传至 (9,9)。现在只有使用新代次的选择才会生效。每步代次从 0 开始，已消费的手动选择失败时递增，溢出拒绝并结束操作，禁止回绕。纯延期不重开选择。阶段和代次合入同一 32 位哈希字段。跨授权重建与读档仍需和玩家授权生命周期一起验证。回放命令布局已经改变，使用当前构建录制复验，同一命令的逻辑结果不依赖客户端缓存。

## A、B 批五维自审

| 维度 | 已处理的风险与保留的验证边界 |
| --- | --- |
| 可维护性 | 费用表与触发模式分开。统一账本保留可退余额，未新增第二份锁费标记。武器准入按规范费用项数计算支付工作量。尚无远端规模成本结论 |
| 项目初心 | 阻塞重试由原生事件和条件组合，缺额只挂实际所需的等待索引。受检裸键和预设不改变运行时动作类型 |
| 原版行为 | 将部署等待与重新搜矿分开。短间隔和首次有效提交按本项目决定。开关对照保留旧场景和首差 |
| 历史包袱 | 移除临时差分输出与原队列倍率推导。选点只解码当前布局，保留非法目标、截断和跨格反例 |
| UX 与封装 | 同型多步选点按步骤校验，真实阻挡仍可重选。复合价格分项展示。矿场调用只声明业务参数，匿名化名称由预设生成。有图手感仍待复测 |

## 原生入口与玩家主体

| 证据 | 复验方式与结论 |
| --- | --- |
| 退役字段 | `engine-schema` 的 `preset_cross_section`、`vrules/preset.rs` 和 `schema.rs` 测试分别覆盖明文、独立预设包与原生清单。复现过旧字段能通过裸键映射重新进入的漏洞。现在编译器只拒绝，禁止别名、回填、转换、双读。保留的 `PresetCompat` 用于受检的新预设。 |
| 跨触发来源 | `b3_shared_payment/bundles.rs` 的手动与自动触发对照验证同一技能接续付费。真实命中后资金从 100 变为 90，再到 85，弹药从 1 变为 0。目标失效不扣接续费用。 |
| 主体身份 | `cargo test --locked -p engine-sim --test c1_subject` 覆盖两名玩家、无建筑、一次性额度、预付取消和迟到输入。将敌人放在槽 0，玩家选定地格后，半径内的该敌人从 100 HP 降到 82，友方与范围外目标均保持 100。 |
| 命令读写 | `engine-net` 的 `player_cast_wire_identity_must_match_issuer` 在读写两端拒绝发令方与玩家主体不一致的输入。实体仍在仿真中校验代际与归属。操作、目标步骤、重选代次共同约束提交。 |
| 进度与撤权 | `c1_subject` 的两种计时夹具将同一事件分别绑定全局与玩家。全局只剩后一次的 3700 帧，玩家各自为 3600、3700 帧。3599 帧增加来源不重置，失去一座保留，最后一座消失撤权。重建重新等待 3600 帧，旧选点无效。预付 30 与同桶额外扣除 9 的余额为 91，迟到取消后不变。 |

原版行为定位在 `src/house.cpp` 的设施更新、`src/super.cpp` 的授予与挂起、`src/taction.cpp` 的单次授予。Atomic 将三件事分开。已有标签、信号与计数器负责表达授予、时钟和次数。`StartCondition` 只决定能否启动，无法撤回正在等待的选点。`GrantTag` 将清除授权与在途操作关联，复用预付仲裁，可用于设施共享技能、临时委派和一次性地图授权。只在玩家失去标签时查该玩家的在途操作，不扫描世界。作用域计时复用到期堆，按实际启用的玩家分配记录，涵盖增援、资源发放与跨实体共享冷却。

### 触发、权限与执行者

`c1_subject` 的 14 项纯 INI 用例覆盖手动发起和事件申请。`Eff_EnqueueAbility` 可提交不需要额外输入且无产物的主动技能。事件与点击竞争同一操作和账户，撤权与重复申请同桶不扣费。无授权的玩家、未挂载技能的实体不能借这条路径发起操作。规则解码的 `house_activation` 负例覆盖篡改主体与授权标记。

固定执行实体消失或换代后，旧操作不能自动改用新实体。按步选择的夹具用 `Eff_SearchArea` 对目标点附近设施排序，`Cond_SameOwner(Target,CasterHouse)` 排除更近的盟友设施。第一座消失后第二步使用剩余的己方设施，整次施法只付一份费用。这验证了条件与目标选择，不能据此认定已经支持借用任意设施的炮口或库存。

### 验收边界

跨载位交接见[对象层反例](#对象层反例)，玩家技能界面见 [D 批](#command-tests)，设施与实战对象见[分项证据](#strategic-cases)。本批未作远端规模或真人手测结论。

## 机位补充与空位仲裁

原版依据为 `src/spawnmanager.cpp:69–95,309–341,474–483`、`src/slavemanager.cpp:490–499` 和原版 `rulesmd.ini` 的机组数量、战损与维护周期。航母 3 槽、驱逐舰 1 槽，分别等待 600 和 400 帧，返航维护均为 150 帧。五人矿场的成员补充和一次性导弹的离架计时不经过这一入口。

原语检视的结论是，费用、工时、条件与出生已有统一操作。缺少的是实际空出的服务槽、该次缺位的截止帧和操作之间的关联。通用服务可用于可见停机坪、离图机组和按费用投放的受控飞行器。`TriggerMode=Vacancy` 是独占触发源，`Service.VacancyDelay` 不再推导空间成员、维护、失主策略或排队方式。原先的 `Service.Replace` 已移除，没有旧名映射。`YRReplenish` 封装了遭遇战的免费出口技能。

[服务槽原稿](../../crates/engine-sim/tests/m10_3_d2_service.rs)及[追加对照](../../crates/engine-sim/tests/m10_3_d2_service/vacancies.rs)共 17 项通过。以下是行为观测，不能推导规模吞吐。

| 场景 | 实测结果 |
| --- | --- |
| 同一平台错峰损失 | 2 号位在 100 帧损失，0 号位在 120 帧损失。699 帧两位仍空，700 帧只补 2 号，720 帧补 0 号，均为新句柄。未扣款，未占用工位 |
| 独立条件与账户 | 余额 90 时条件恢复仍不下单。同帧两次各加 5 仅补一架，再加 100 补余下一架，余额 0。第一架的生产通知关闭条件时只扣 30，余额 70 |
| 单工位 | 两槽共用一工位，10 帧工时分别在 11、21 帧出现机体。另测与纯效果研发竞争、挂起后撤单、恢复及平台易主。旧主获退款至 100，新主完成两架后剩 40 |
| 可见性 | 修复离图机体建立后再移除视野造成的探索残留。出生信号和生产通知各三次，旁格由错误的已探索变为未探索。手动生产可选择离图停放，损失后不会自动补充 |
| 争用与预算 | 同一玩家两个平台竞争一个限额，计数不超限。90 个平台同时初配 270 槽，首帧 256 次，次帧 14 次，第三帧零次。预付每架 1，初始 500，最终 230。未据此宣称完成 20k 验收 |

自审中发现并移除了服务宿主直接创建机体的旁路。按在途操作建立反向索引，未来缺位按宿主的最早期限进入现有到期堆，条件依赖沿用自动生产唤醒。无旧字段解析或旧格式双读。默认实战停放、调度、维护与损失时机分别显式配置，作者可复用 [YR-Core](../../crates/engine-client/scenarios/skirmish-pack/yr-core/production.ini)。收费、排队、条件与撤单属于独立配置验证，不改变默认遭遇战的免费补机。跨平台规模与真人操作仍待验。

## C 批串行复验

本机 `test.ps1 -Tier ci` 通过，工作区合计 3,234 项通过。移动和战斗各 500 帧复验，末帧分别为 `c35e51bd4d204445` 和 `2f2c11dfa89c164b`。同一工作区串行构建 Release 窗口客户端、无头程序成功。此处统计截止到 C4。较早的 GPU、零售、字体结果未覆盖全部后续变更。

<a id="command-tests"></a>

## D1　明确选点、取样与落点

`src/super.cpp:572–679` 的第一步记录起点，在第二次确认后才遍历起点附近的对象。Atomic 中用当前步的 `CaptureArea` 和 `CaptureOrigin=Previous` 表达。保留首步捕获后使用 `TargetGroup` 的独立语义。现有区域筛选和位移已经可以完成成员匹配与落点预检，缺少的是取样原点、表面和身份的连续传递。沿用上次输入和同一个区域查询，适用于组传送、分步标记与指定区域的自动搜敌。没有另存一份区域成员账本。

- [桥面夹具](../../crates/engine-sim/tests/b4_contact_area.rs)修复前重现产物错到第 0 层、桥面目标仍为 100 血、组传送遗漏桥上对象。修复后出生在第 7 层，同 XY 下层单位仍为 100 血，桥上目标为 60 血。受阻重选、同 XY 换层、桥头连续地形、冻结成员与确认时重查、自动选点均有独立断言。
- [断桥夹具](../../crates/engine-sim/tests/b2_surface_targets.rs)确认首点后断桥并修复，迟到的次点不能作用于新目标。换层预检按目的节点生成接触候选，提交后使用同一表面更新高度和占位。
- [配置检验](../../crates/engine-schema/tests/cast_steps.rs)拒绝未提供区域、输入或前一步选择的配置。[运行包](../../crates/engine-schema/tests/runtime_pack.rs)将确认时重查配置分别按两种剥离模式写出，并比对读回后的规则与指纹。
- 以上验证的是原生取样与落点能力。九格超武的对象资格、费用与个体失效策略留在 F3 验收。

## D2 与 D3　多选计费、目标和受理回执

- [多选夹具](../../crates/engine-sim/tests/b3_shared_payment/dispatch.rs)在同一玩家内打乱三组输入、重复成员，结果哈希相同。首轮只有一个执行者付出 100 资金和一发弹药并进入冷却。只读摘要依次为 3/1、2/0，补 150 后为 2/2。即使资金耗尽，缺弹者也不会计入自身就绪数。预览不改变状态哈希。
- 目标先确认再选最近者。超过工作预算时没有部分受理或扣款。最小负载使用已有队列和施法索引。越权混选整条拒绝，失效成员跳过。配置检查覆盖玩家主体、无目标选最近及多步输入限制。
- [同帧回执](../../crates/engine-sim/tests/abilities/ability_receipts.rs)使用命令序号，受理后同帧取消仍能查到原操作。四条命令的受理数依次为 0、2、1、1，关闭回执执行相同命令的哈希一致。客户端只留调用者输入的回执。回放仍然只记录命令，不录回执。
- [关系夹具](../../crates/engine-sim/tests/b3_shared_payment/routing.rs)用三代对象、每对两条关系检验单跳。一次移动只通知来源和直接成员各一次，连续两次追加再各通知两次。关闭转发仅来源收到。越权混选、原来源退场后复用槽位均不能操纵旧关系。关联扩展使用已有代际索引。条件求值曾漏记预算，三项候选工作加两次标签检查给定预算 4 时现报告超限，不能返回两人全部就绪。
- [生命周期](../../crates/engine-sim/tests/b3_shared_payment/bundles.rs)开关表现采集逐帧对比直接与排队技能。只有发起方看到原帧、输入序号、操作和阶段。受理时为 `Waiting`，首次实际提交产生一次 `FirstEffect`，正常完成为 `Completed`，取消或失效为 `Cancelled`。队列进入施法共用原操作，最后持有者释放时清理观察。覆盖同帧取消、空写、两发连射、槽位复用和未受理。观察随每帧清空，超过单帧预算计丢弃，禁止用作命令来源。
- 元逻辑检视。移动、停止与攻击均需保留原输入及受理顺序，标签或周期触发无法重建表面目标、追加标志和命令身份。`Forward` 是现有关系的明确权限，默认关闭。沿用原指令执行器，覆盖移动、战斗和独立技能。预览无需另一套条件或费用表。

## D4　玩家技能按钮与选区反馈

只读核对 `ra2-decomp` 的 `src/sidebar.cpp:2323–2347` 和 `vera-mod-base` 的 `src/app/input/commands.rs:775–792`、`src/app/input/ares_cursor.rs:400–441`。侧栏先检查资格，再直接执行或转入选点。多选数量来自 Atomic 的独立结算约定。

[窗口测试](../../crates/engine-client/src/window/hud/tests/dispatch.rs)检查未选单位时调用玩家技能、首名尚在冷却时选择后续成员、资金变动、切换选区与两种角标。按下和释放重新校验原身份。需要先确定目标的多选操作直接保留本地提示，取消不申请技能。未配置角标不显示计数。使用方法见[界面手册](../manual/interface.md)。

两个按钮引用同一技能时，共用一份摘要。连续八个逻辑帧各查询三次，包含重复渲染、切换尺寸、冷却、清选和恢复，数量和禁用状态逐项等于重新创建的画布。该对照仅测试选区和画布，无大规模性能结论。

同帧切换两局，第一局有资格、第二局没有，旧画布曾把第一局按钮带入第二局。现在每次更换会话或观察方都丢弃已呈现命中区、按下记录和旧查询。窗口重载本身会重建画布，复现针对直接复用同一画布的情况。

`D4-reload2` 窗口 HUD 19 项通过。可完整跟踪的玩家条件和玩家技能对照余额、标签及设施是否存在。连续四个空帧和两种分辨率只各求值一次。开关资格、支付、三帧冷却、花完余额和补款均对照新画布，状态哈希不因读取改变。最后一座设施丢失后按钮和资格同时更新。随机条件连续五帧求值五次。缓存命中仍按完整求值的工作量预留预算，分析用尽或条件含未知依赖时重新求值。实体选区在每个逻辑帧重算，尚未证明全选收益。

## D 批五维自审

| 维度 | 核对结果与限制 |
| --- | --- |
| 职责与成本 | 复用原命令校验、关系索引及操作释放点。计入关系和条件工作，预算耗尽不取部分候选。观察表以操作槽及代际定位，结束即移除记录。未测大规模压力下的峰值。 |
| 原生接口 | 转发权限、技能派发和角标分开配置。界面不授予技能、不改资金。双层剥离测试核对完整及部分转发掩码。 |
| 原版行为 | 核对点击与选点路径，确认多选独立计费和数量上限为项目决定。实战空援与战略按钮没有据此签收。 |
| 清理 | 单一受理返回值、旧的按槽直接生成功能和退役运动键的转换入口均已撤下。曾复现未实例化的预设节可接受旧补机键。现在原稿及独立预设包都会拒绝。保留拒绝清单和失败用例，当前预设仍可声明与原生字段不冲突的新裸键。 |
| 玩家与作者 | 冷却中的首个单位不会挡住可用成员。取消组瞄准不扣费。缺少可靠估计时隐藏预计数量。已检查玩家条件跨帧失效，待测全选成本、实战组合和真人反馈。 |

## D 批本地门禁

`D4-final` 执行 `test.ps1 -Tier ci` 通过，普通测试合计 3,264 项。包含严格 Clippy、格式、文档链接、依赖与许可、无头隔离和三路规则包逐帧对照 `yr_core_skirmish_three_independent_inputs_match_frame_by_frame`。回放按原场景录制复验，`movement-lifecycle` 500 帧 `c35e51bd4d204445`、`combat` 500 帧 `2f2c11dfa89c164b`。客户端和仅 `app` 的无头程序 Release 构建均通过。

本次另外单跑 `retail_observer_strip_fixture_is_display_only` 通过。前面批次的 GPU 与零售实测只代表当时的实现。本次没有重跑全套 GPU、零售档、远端规模回放和真人手测。

`D4-inputs-ci` 包含跨帧与换局回归，普通测试 3,268 项通过。`A4-D4-gate` 增加外吊组合对照后重跑 `test.ps1 -Tier ci`，3,269 项通过，三路对照和上述三条回放的末帧保持一致。最后增加的宿主换代用例单独跑完 `m10_3_c2_topology` 与工作区严格 Clippy，没有把它计入 3,269。两份 Release 和零售观察席结果来自较早的 `D4-final`。

<a id="air-support"></a>

## E1　空援依据与授权

原版 `rulesmd.ini:241–251,12362,12630,13904–13927,30952–30980,30999–31013` 和词典的 `IsPowered`、`RechargeTime` 条目给出三项独立授权。美国机场 AMRADR 对应 8 名 E1，苏军雷达 NARADR 对应 SPYP。科技机场 CAAIRP 按拥有方使用 6 名 E1、9 名 E2 或 6 名 INIT。`artmd.ini:3464–3517` 定义科技机场为 3×3，活动层与旗帜分别声明。当前实战包的雷达类设施按 `Placed` 变化激活，不能在待放蓝图出生时授予。科技机场按地图建筑落位。占领、换主和撤权见[实战用例](../../crates/engine-client/tests/yr_core_equivalence/support.rs)。

`ra2-decomp` 的 `src/house.cpp:7395–7525` 依据在场来源更新授权，首次授予会向 `Grant` 传入当前电力不足状态。`src/super.cpp:170–217` 的挂起与首次授予路径不同于后续电力更新。`src/super.cpp:777–875` 按授权类型选择飞机和投放清单。按本项目行为约定，三项均以四分钟即 3,600 帧计时，获得时与途中均不因低电暂停。对应授权和出动验证见下文。

### E2–E4　整队入场、侦察和投放

- [实战包](../../crates/engine-client/tests/yr_core_equivalence/support.rs)核对授权、更换拥有方、低电、待放蓝图和三种阵营编组。`rules/support.ini` 复用 `YRFacilityGrant`，五个空援技能挂在对应设施实体上，库存与 3600 帧冷却仍为 House 共享；对应 cameo 已迁入侧栏 Defense 页（`sidebar/support.ini`），`ui/support.ini` 的浮动控件保留但不再挂载。`CAAIRP` 走零售建筑映射，原版素材 `ctairp` 主体、活动层和旗帜分别为 8、20、32 帧。
- [独立 INI 回归](../../crates/engine-sim/tests/e2_sortie.rs)覆盖一机八人余 8 位拒绝、余 9 位同帧竞争、已知深水与未知地形、非法编组、飞机移动揭雾、正常离场、连续三趟受阻第四趟成功和五趟受阻离场。核对 `ra2-decomp` 的 `src/aircraft.cpp:647–741,787–825`，`rulesmd.ini` 的 SPYP 与 PDPLANE，`artmd.ini` 的 PARACH。仅已离舱的乘员进入下降阶段。
- 表现核对 `vera-mod-base` 的 `src/app/input/commands.rs`、`src/app/presentation/sidebar_build.rs` 及 `src/app/presentation/instances/shp.rs`、`overlays.rs`。零售视觉加载通过，SPYP 的 HVA 为 2 帧 4 部件，PDPLANE 为 1 帧 1 部件。已修正侦察机动画帧和影子部件。实际画面、选点交互和击落表现仍待核验。

## F1　房间开关

`ra2-decomp` 的 `src/rules.cpp:698,1947` 和 `src/init.cpp:551` 用于核对战略武器缺省开启。`[RoomSwitches]` 把 `Bases` 与 `SuperWeapons` 投影为开局全局计数器。`room_switches_apply_without_requiring_crates` 覆盖省略、开启和关闭。三项空援独立于战略开关。仅验证开关不等于已开放战略设施。

### E4 补验与 F1–F2 实战

- [整队与投放](../../crates/engine-sim/tests/e2_sortie.rs)分别击落满载与已释放一人的运输机。前者清空机内成员，后者保留伞降者的代际句柄并实际落地。对照 `src/foot.cpp:3883–3919`、`NoParachuteMaxFallRate` 及表现参考 `src/app/presentation/instances/units.rs`。残骸使用独立视觉碎片，落水、桥面与击杀归属联合场景仍待验。
- 计时器四问。事件可以捕捉停电，预设能组合授权和满充，但无法精确保留任意在途计时器的余量。该能力适用于供电充能、科研和状态提醒。只给已有计时器增加暂停语义，沿用同一到期索引和哈希，没有第二份倒计时。暂停中的重复暂停、恢复和重置见[计时器回归](../../crates/engine-sim/tests/status_and_events/events.rs)。
- 依据 `rulesmd.ini:13011–13045`、`artmd.ini:2278–2400` 及 `src/super.cpp:249–298,711–743`。待命段使用 `NAIRON_F` 后半段。表现参考 `src/app/presentation/lighting.rs:396–411` 和 `src/sim/superweapon/invulnerability.rs:176–192`。亮度曲线采用规则时钟，省略随机闪烁。
- [实战回归](../../crates/engine-client/tests/yr_core_equivalence/support.rs)覆盖真实生产、限额、全科技关房、未落位、停电、满充保留、复电、空地再次计时、九格边界和 750 帧到期。明文、挂载预设与剥离运行包分别验证。`src/techno.cpp:9064–9073`、`src/infantry.cpp:3748–3752`、`src/foot.cpp:3867–3878`、`src/building.cpp:8813–8821` 用于核对对象资格。现有生物分支直接移除，尚未等价验证 C4 致死事件、固定状态、附着炸弹和心控。本轮不覆盖公开计时和释放演出的全部场景。后续表现证据见 [G/H 收尾专项](#gh-boundaries)。

## F3 至 H　遭遇战与可复核边界

游戏行为按 `ra2-decomp` 的 `src/` 相对路径核对，原始数值来自 YR 1.001 的 `rulesmd.ini`、`artmd.ini` 和 `soundmd.ini`。表现调用链对照 `vera-mod-base` 的 `src/app/presentation/ui_overlays.rs`、`mind_control_pip_tests.rs`、`super_timers.rs` 与 `lighting.rs`。下表记录各自断言，不将局部夹具扩写为整局验收。

### 原语审查

- 现有计数器能表达控制数量的阈值，事件可组合过载和停电。它们无法原子表达两个现存代际句柄间可归还的所有权，也无法保证接管失败时原关系不丢。租借、临时征用、永久接收复用普通易主预检与退款路径。只为目标存归还依据，来源维护排序反查，独立于显式的所有权快照。检查[关系原稿](../../crates/engine-sim/tests/g1_owner_links.rs)与[提交前预检](../../crates/engine-sim/src/events/events/writes/bindings.rs)。
- 预告、区域筛选、打击、延迟和收尾均可由事件组合。已有发射要求实体原点，不能表达玩家在选定表面上空独立投射。`Eff_EmitAt` 只补分层位置、候选及派生预算，适用定点信号、散布场源与独立投射。弹体复用既有向量积分、到达与移除，禁止借此生产受限单位。见[无源投射与同帧争用](../../crates/engine-sim/tests/c1_subject/emission.rs)。
- 临时控制的热路径只访问相关句柄，分档检查沿用到期计时。过载以来源自伤结算。一次性永久交接即便不改变所属值也清理旧来源，代际复用不得继承关系。规则不识别单位注册名。`YRLease` 封装半径筛选、间隔及替换或容量策略。

<a id="strategic-cases"></a>

### 分项证据

[空援、铁幕、传送与突变](../../crates/engine-client/tests/yr_core_equivalence/support.rs) · [控制器、风暴与核弹](../../crates/engine-client/tests/yr_core_equivalence/support/strategic.rs) · [普通心控](../../crates/engine-client/tests/yr_core_equivalence/control.rs)

`inputs()` 表示从同一原稿独立生成明文、挂载预设包及剥离运行包。逐项运行相同断言与整场逐帧哈希比较分开统计。`strategic_site` 使用真实建造与付费，实验室和供电用场景夹具建立。控制战斗夹具直接生成战斗双方。另以 `control_roster_requires_real_tech_and_one_prime_per_house` 从 PCV 开局，三路建造电厂、矿场、兵营、重工、雷达与实验室，核对四项科技拒绝、实际生产扣费与尤里 X 限额。

| 对象 | 准入、提交、结算与限制 | 测试定位或待验 |
| --- | --- | --- |
| 侦察机 | 已放置授权，失电与失去设施分开；地面目标投放；多雷达仍共享一份库存与冷却 | `air_support_only_charges_from_placed_facilities_even_without_power`、`twin_radars_share_one_spy_plane_charge_and_cooldown` |
| 美国伞降 | 部署、编队、空中损失、已释放人员与未释放乘员分开 | [整队实测](../../crates/engine-sim/tests/e2_sortie.rs)，地图联动待验 |
| 科技机场 | 占领授予，按现主阵容派出，失去最后来源重置；多机场共享库存 | `tech_flight_uses_the_captor_roster`、`tech_airport_changes_hands_and_only_last_loss_resets_charge` |
| NAIRON | 关房与限额拒绝，实放后该建筑自身充能 4500，断电/低电/关闭战略暂停并从余量恢复，九格效果 750 | `grid_follows_factory_prerequisites_room_switch_and_one_order_limit`、`installed_source_keeps_its_own_grid_charge_and_pauses_while_offline` |
| GACSPH | 逐建筑充能 6300，关闭供电时拒绝新施法，二次确认保留相对偏移，受阻者留在原处 | `chrono_preserves_offsets_and_only_moves_available_members_at_confirmation`，`super.cpp:572–679` |
| YAGNTC | 逐建筑充能 4500，按实际致死弹头转换，原格等待 60 帧 | `mutation_is_tied_to_a_lethal_hit_then_delayed_at_the_original_cell`，`super.cpp:890–923`、`infantry.cpp:389–413`、`anim.cpp:875–907`，GENDEATH 共 60 帧 |
| YURI | 兵营与探测器，单一来源，归还和免疫，三阵营基地车受控展开后仍占一个控制名额，解除后归还方可收车 | `single_controller_returns_a_live_vehicle_and_rejects_immune_units`、`all_yards_keep_the_lease_on_deploy_and_require_release_before_repack` |
| YURIPR | 兵营与实验室，限额一，可接管明确许可建筑。接管已结清车厂后旧主支付 700，放行一辆，归还工厂保留已放行产物归属 | `prime_takes_a_paid_exit_once_and_freeing_the_site_leaves_product_alone` |
| YAPSYT | 建造厂与探测器，三目标上限，断电释放，复电重获 | `tower_caps_at_three_and_power_loss_releases_all` |
| MIND | 重工与实验室，四个目标时实测生命 500→450→400，相邻损伤相隔 60 帧，致死释放 | `overload_follows_actual_links_instead_of_weapon_damage` |
| YAPPET | 无实验室拒绝，付款 5000，逐建筑充能 9000。释放后第 12 帧七格伤害，第 13 帧永久接收合格存活者，第 60 帧释放全局名额 | `dominator_claims_survivors_after_damage_but_not_the_outer_ring`，`ion.cpp:666–788` |
| GAWEAT | 相同成本与逐建筑充能。预告 250，活动至第 431 帧关闭干扰，云层独立清理，第 490 帧可再竞争 | `weather_has_separate_warning_activity_and_cloud_drain`，`ion.cpp:327–396,441–479,494–587` |
| NAMISL | 相同成本与逐建筑充能 9000。由真实发射井执行，已发射后拆除不撤回，落地先播 `NUKEBALL` 20 帧再结算一次，核闪持续 45 帧（30 帧淡入 + 15 帧淡出），并无条件清除半径 10 内各方墙段；两座井各自充能、各自出弹，一座发射不重置另一座 | `silo_launch_survives_loss_of_its_source_and_hits_once`、`nuke_clears_every_faction_wall_in_the_blast_and_spares_far_walls`、`twin_superweapon_buildings_charge_fire_and_pause_independently`，`super.cpp:925–968`、`building.cpp:5118–5164`、`bullet.cpp:598–614,1345–1363`、`combat.cpp:189–208`、`ion.cpp:494–510,600–618` |

六座超武建筑（`NAIRON`/`GACSPH`/`YAGNTC`/`YAPPET`/`GAWEAT`/`NAMISL`）现由 `yr-core/grid.ini` 的 `YRUnitGrant` 预设持有实体级 `*Charge` 计数器（`Scope=Entity`）、实体 `*Ready` 计时器与 `*Ready` 标签：安装/接管时置 1 并计时，到期置 2 并挂就绪标签；施法为挂在建筑上的实体技能，扣自身计数器、重置自身计时器并摘除就绪标签。手动关电立即暂停，低电或关闭战略准入由 15 帧周期检查暂停/恢复（最坏 15 帧粒度），另一座建筑不受影响。这是对零售 `SuperClass`（House 级一份充能、发射时查找 `IsNukeSilo` 建筑）的有意差异，不再提供房主级 `*Clock` 倒计时绑定。全局 cameo 在侧栏 Defense 页（`rules/` 的 `[UiButton:Call*]` 与 `sidebar/support.ini`）：房主任一在线设施存在即显示，未就绪/低电/全局忙时经 `EnabledCondition` 置灰，点击由侧栏 House 面板自动选择已准入的设施施法；多座就绪时取较早的实体。空援五技能同样挂在设施实体上，但 `*Stock` 与 `SupportReady*` 仍为 House 级共享，不随设施数量复制。

### 细节与未验项

- 核对 `capturemanager.cpp:106–305`、`techno.cpp:7567–7581`、`factory.cpp:213–245` 及 `rulesmd.ini:848–853,5197,5246,8639,13685,24040–24108,27125–27133,27169–27183`。震波范围为 3 和 5，边缘 85%，普通版对载具为零，强化版对三类载具护甲为 50%。`YURIPR` 排除震波。控制数 0–3、4–6、7–10、11 以上对应 0、50、100、500，自检间隔为 30 或 60。两厂迁移、堵门后反复接管与极端 51 目标见[收尾专项](#gh-boundaries)。
- 以 (28,22) 为中心的固定输入中，施法者改为实体后前六朵云分别在 +255 (26,27)、+260 (24,17)、+260 (28,22)、+265 (32,24)、+270 (28,22)、+270 (29,27) 出现。每朵云延迟 30 帧打击，首个中心打击在 +290。散布用格偏移 ±5、同层曼哈顿距离 3、最多三次候选。中心不受散布间距限制。未宣称随机流与原程序逐位一致。
- 全局同类技能使用选择阶段复验。先前单靠启动条件会允许两份待选会话同时扣费。两份独立锁允许异类并存。天色参考 `ion.cpp:1200–1216` 和 `scenario.cpp` 的缺省光照，按核闪、风暴、心灵控制器、地图依次回退。静态天色仍瞬时切换；核闪改用 `When.Ramp=30,15` 按 `NukeFlashPhase` 逐帧在基础光照与目标色之间插值（`scene_override_over`），测试见 `global_lighting_ramp_blends_over_base_and_restores`。
- 已在统一战区实查 `ygpsyt.shp`、`yuri.shp`、`yurix.shp`、`nukeball.shp`、`nuketo.shp`。发射井主体采用有像素的 `ngmisl_e`。临时与永久环、20 帧关联线及选中端、容量格、公开计时和语音分别走既有表现接口。环和连线需要真实可见端点。`YuriXSequence` 末段保留有效两帧，动画一致性须连续帧核验。

### 联合回归中的修正

- `skirmish::control::both_pulses_exclude_friendlies_and_only_the_strong_one_damages_armor` 首次复现普通震波在载具上造成 250 伤害。缺省倍率会继承，现按 `PsiPulse` 和 `SuperPsiPulse` 明列全部护甲，实际子格距离参与衰减。相同输入下普通为 0，强化为 116，再次立即调用无额外损失。`overload_samples_live_links_at_the_due_frame` 在第 119 帧确认有效关系数，第 120 帧检查 3、6、7、10、11 个目标的存活及释放。另有四目标持续过载直至损失的回归。

<a id="nuke-timing"></a>

#### 核弹时序与工作区调整

区分两份输入。帧号从离开发射井开始计，具体采样以[战略投射断言](../../crates/engine-client/tests/yr_core_equivalence/support/strategic.rs)和[离屏采样用例](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/strategic.rs)为准。

| 对照 | 下落限速（leptons/帧） | 命中 | 核闪开始 | 伤害与辐射 |
| --- | ---: | ---: | ---: | ---: |
| #134 合入点 `f767a678` | 10 | +2194 | +2214 | +2214 |
| [调整后的规则](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini)与配套断言 | 25 | +1002 | +1002 | +1022 |

**本次文档复核**。工作区的 `retail_strategic_lighting` 零售离屏用例 1/1 通过，未设置截图导出。另跑[三路输入](../../crates/engine-client/tests/yr_core_equivalence.rs)的 `yr_core_skirmish_three_independent_inputs_match_frame_by_frame`，1,522 帧逐帧一致，末帧 `50d2069922bb513c`。三路证明该命令流的等价性，核弹实际时序看上表对应的专项断言。没有据此更新远端或真人状态。

以下三条记录调整后的设计、原版依据与断言。连帧记录中 `retail_strategic_lighting` 的采样区间对应调整后的时序。历史 `GH-*` 统计对应当时构建。

- 初版投射按连续弧线实现。复核 `bullet.cpp:475–500,1345–1363`、`building.cpp:5120–5163`、`weapon.cpp:176` 与 `artmd.ini:14813–14818,16174–16177` 后，改用两个垂直向量阶段。由初速 10 和每帧加速 1 计算，189 帧累计 19845 leptons，第 190 帧越过 20000。上升到期保留选定表面，向目标格上空 78.125 格投出下落段；下落初速 1 leptons/tick、每帧加 1，上限 25 leptons/tick（对应 NukePayload 的 `Speed=10` 经 `Get_MPHType`/`_Scale_To_256` 换算），812 帧落地，`Lifetime=850` 兜底。原发射偏移高度上界 64 不足，现仅高度允许 ±128，前向、横向、转轴保持 ±64。无新积分器。出弹点按 `PrimaryFirePixelOffset=(0,44)` 的像素换算为 `(+375,+375)` leptons，由 `NAMISL` 的 `Muzzle.FireFLH=375,-375,0` 给出。零售 `NKMSLUP`、`NKMSLDN` 分别为 68×288 的 2 帧与 68×318 的 1 帧。`NUKETO` 仅用于起飞动画。独立夹具另验无建筑授权。
- NUKE 弹头的附加字段按 `combat.cpp:189–208`、`terrain.cpp:94`、`warhead.cpp:85,172–174` 复核：只有 `WallAbsoluteDestroyer=yes` 产生可观察差距——半径 10 内墙 overlay 走 `Reduce_Wall(-1)` 无条件拆除，而原子弹墙是 300 HP / `Concrete` 实体，只吃 `Verses` 的 8%（爆心至多 48）。现由 `rules/soviet/fields.ini` 的 `YWallAllied/YWallSoviet/YWallYuri`（`GAWALL`/`NAWALL`/`GAFWLL` + `Combatant` 标签）与 `YWallBreak`（`Eff_DealDamage(Target,MaxHP(Target),Warhead=Super)`，经全局 `[Event:AbsoluteDamage]` 置满伤）挂在核弹与核电站殉爆上。`Wood=yes` 对墙被绝对破坏短路，对树由 `Verses Wood(60%)` 等价；`Tiberium=yes` 依赖的 `IsChainReaction` 默认 false 且零售矿 overlay 未开启，实际无行为；`Sparky=no` 仅影响建筑受击电火花。`ReactorBlast` 清墙见 `skirmish_pack_reactor_blast_clears_walls_in_its_blast_radius`。新增段名排在各自类别末尾，已有表项序号不变。
- 核闪触发按 `bullet.cpp:598–614`、`ion.cpp:600`、`techno.cpp:8636–8667` 复核：原版在 `BulletClass::AI` 的爆炸分支对 `Warhead=="NUKE"` 的子弹判一次，同时做 `NukeFlash` 光照、`RADAREVENT_SUPERWEAPON_ACTIVATED` 与 `NUKEBALL`；`FireDeathWeapon` 直调 `Detonate` 所以殉爆不闪。原子弹侧保持单一 `[Entity:NukeBurst]` 结算入口：`NuclearImpact` 同帧执行 `Eff_EmitAt(Self,NukeBall),Eff_EmitAt(Self,NuclearFlash),Eff_DestroyEntity(Self)`，生成 20 帧 `NUKEBALL` 与 45 tick 核闪；`NukeBallEnd` 再 `Eff_EmitAt(Self,NukeBurst)`；`NukeBurstStart` 的 `OnSpawn` 统一执行伤害搜索、清墙、`AddField` 辐射与 `Eff_EmitAt(Self,NuclearMushroom)`（`nukeanim.shp` 39 帧×2 tick=78 tick）；`ReactorBlast` 不经过 `NukeBurst`，且由 `skirmish_pack_reactor_blast_clears_walls_in_its_blast_radius` 断言无 `NuclearFlash`/`NuclearMushroom` 且 `FlashCount==0`。核弹用例断言落地同帧出现 `NukeBall` 与 `NuclearFlash`、伤害仍延后至 `NUKEBALL` 结束，`NukeFlashPhase` 从 1 计到 45 后归零，`FlashCount` 同期归零，`NuclearMushroom` 持续 78 tick；`[Visual:NuclearMushroom]` 配 `Smudge.Trigger=Emitted`、`Smudge.Art=Crater`、`Width=2`、`Height=2`、`Ticks=0`，在爆点生成 2×2 永久大弹坑；命中同帧经 `Emitted:NukeBall` 播 `NukeIntro`（`snukintr`），爆点经 `Emitted:NuclearMushroom` 播 `NukeExplosion`（`snukexpl`）。核闪以外新增：发射时 `NukeTargetSiren` 经 `[Cue:Emitted:NukeTargetSiren]` 播 `NukeSiren`（`snuksire`，Global），命中时 `Emitted:NukeBall` 触发 `TacticalFeedback.RadarEvent` 脉冲，就绪/发射分别经 `TagEntered:NAMISLReady`/`TagEntered:NukeLaunchedNotice` 播三方 EVA 语音（`ceva/csof/cyur` 003/002）。敌方建井的 `EVA_NuclearSiloDetected`、对象调色板闪白和条件可见的 `PSIWARN` 仍未接。新增 NUKE 投送只需 `Eff_EmitAt(..., NukeBurst)` 一次；`NukeBurst` 作为实体插入按名分配的表，实体表序号随名称顺序变化。

#### 风暴散布与时钟

- 增加上升段模板时，旧散布算法把模板序号当作随机输入，第一个候选由 (33,25) 变为 (33,26)。改成实际格坐标、表面及事件熵后暴露了两个独立周期桶的顺序问题，第 260 帧出现两朵中心云。最终按到期事件交替调度，每次双发先写中心再散布。`weather_has_separate_warning_activity_and_cloud_drain` 比较上述六次生成，逐个五帧采样检查有效中心云数与散布间距。开局固定摘要与这些新增场景的坐标断言分别维护。

### 五维自审

| 维度 | 核查与边界 |
| --- | --- |
| 可维护性与确定性 | 归属变动沿用同一提交路径，候选和接管使用预算。客户端关联线只在存在关联且配置启用时遍历可见包。光照优先级切换重建采样，持续帧不重复全图重算。大规模同时解除及天色切换耗时尚未量测。 |
| 项目初心 | 不读取零售规则。关系、数量、治疗或伤害响应、时钟、候选生成、授权都由原生字段组合，角色名只在预设、测试和文档中出现。 |
| 原版行为 | 核对射程与护甲、过载间隔、中心云优先、垂直分段、光照恢复、核弹落地动画延迟与核闪 30+15 渐变。使用定点步进及规则帧，未按渲染回调推进伤害。原始 `rulesmd.ini` 无启用 `LightningRod` 的对象。`techtype.cpp:313,734,1418` 有默认值、读取和校验和，`ion.cpp:423–484,539–576` 的候选与打击链未见重定向，本批不凭字段名推断玩法。对象调色板闪白、敌方建井 EVA 与 `PSIWARN` 仍待核。 |
| 历史包袱 | 删除已开放对象的只读占位入口，演示乘员不再占用正式尤里 X 的符号。无旧格式读取分支。 |
| UX 与封装 | 共享 `YRLease`、`YRGridGrant`、`YRUnitGrant`、`YRFacilityGrant`、`YRPowerService`、断电与维修图层。11 个支援/超武 cameo 统一走侧栏 Defense 页全局按钮，超武点击自动选已就绪设施，无需先选中建筑；`ui/support.ini` 浮钮定义保留但不挂载。观察端和三方 HUD 仍须真人复核。 |

### G/H 联合验收

- `GH-streams` 的 18 个控制与战略支援用例通过。`dropping_links_before_the_overload_deadline_uses_the_remaining_band` 验证第 120 帧从 7 个降至 6 个关联，过载结算扣 50，下一次只剩 3 个时不再扣血。来源消失后存活的 3 个对象归还。两个临界点前后均比较完整状态哈希。
- `charged_strike` 分别从明文、挂载预设和运行包准备对应设施，比较就绪状态。自放入目标起，按 1、4、8 个工作线程执行，第二路开启表现采集。心灵控制器、风暴、核弹分别比较选点、实际释放至清理的每帧哈希，三路无首差。此对照未逐帧采样此前的建造及 9000 帧充能期。三路与工作线程组合固定，不能替代所有排列的远端差分。
- `Emitted` 沿用表现采集、观察过滤与声音调度。对照 `ion.cpp:441–479`、`rulesmd.ini:711,722` 与 `soundmd.ini` 的 `WeatherStrike` 和 `PsychicDominatorActivate`，落雷取四个候选，控制器激活取一段。只在真实非弹体投射成功后记录，未向观察方暴露施法者或未到期目标。

### 统一战区素材预算与本地门禁

- `GH-final` 首轮零售混合地图在加载 `lobrdb26.des` 时触及累计预算。此时单一外观场景的解码上限为 160 MiB，混排为 224 MiB。该文件是累计超限的触发点，未发现它的 SHP 文件损坏。停止旧构建的剩余零售用例，用新构建重新运行全档。
- `GH-planes2` 先在原混排上限下复现修复效果。只共享内容完全相同的不可变索引平面，帧偏移、调色板、雷达色独立，单文件解码前仍检查剩余预算。再按约定将两条入口统一为 256 MiB，`GH-256-mixed` 的整表别名、不同头同像素和 `retail_mixed_theater_geometry_and_regions` 均通过。单像素差异仍产生预算开销。该上限只覆盖 SHP 像素索引和 VPL 表字节，不代表总显存或进程峰值。
- `GH-roster` 99 通过，1 项按默认清单忽略。`GH-residue` 实测核闪消退后爆心残留强度 500，半径 10 的外缘有衰减，第 11 格为零。后续强度降至 400，500 帧后清空。落雷的首个 `StormBolt` 只在开启采集的路径产生一次表现事件。`GH-spot` 复核零售声音和观察过滤。
- 早期并行重建遇到 Windows 中正在使用的测试程序及 `vera-yr` 文件锁。最终 `GH-post-retail` 整档 CI 退出 0，工作区 3307 项通过。移动与生产 500 帧 `c35e51bd4d204445`，战斗 500 帧 `2f2c11dfa89c164b`，无头录制与复验一致。`GH-256-build` 客户端和无头 Release 均构建通过。日志保留在 `target/m10-abilities/` 下对应子目录。
- `GH-256-gpu` 60 项 GPU 和 1 项字体通过，`GH-256-retail` 76 + 1 + 1 共 78 项零售测试通过。`retail_generated_packs_start_on_the_alamo` 仍有未绑定单位与建筑的地图导入提示，属于地图内容覆盖边界。解码回归不证明所有原版地图对象都已接入。图形与零售门禁部分并行，耗时不作同机独占性能结论。
- 此轮未覆盖的过载、接管及画面边界见下方补验。全十三项正常科技起步至多轮施放的逐帧矩阵、远端规模对照及真人手测仍单列。

<a id="gh-boundaries"></a>
### G/H 收尾专项

#### 多目标与工厂交接

`GH-extra7` 的 [六项实战包回归](../../crates/engine-client/tests/yr_core_equivalence/handoff.rs)通过。沿用明文、挂载预设、运行包三路，分别使用 1、4、8 个工作线程，只有中路采集表现。布场后对齐状态，从争用命令起至断言终点每帧比较完整哈希。场景直接放置设施和指定对象，不作为正常科技开局的证据。

- `MIND` 生命 500，按原有 10 帧间隔获取目标。已落位铁幕充能 4500 帧，先保护控制车再分批取得控制，未改生命、技能冷却或自伤。以确认保护为第 0 帧，+700 与 +777 检查全部关联和满生命。+778 在 50、51、同帧 51→50 三组均致死，所有幸存者回原主，反向关系清空。另一路在 +778 移去 41 个，剩 10 个时变为 400 生命，+837 仍为 400，+838 为 300。该用例证明按到期帧存活数分档，未用耗时推断规模上限。
- 两座 `GAWEAP` 共享一条队列。接管未完工订单的原执行者再移除它，另一厂保留订单编号、付款方和期限，原主只付 700。两笔订单中一笔已付等待放行时，仅这笔保留编号转给新主，付款关联清空，完工 +38 无车，+39 交付。下一笔在旧主另一厂如期放行，旧主共付 1400，新主未付款。移除已转移的工厂时首笔不再退款，次笔正常交付。
- 封住全部五处出口，超过放行期再重复接管、立即归还两轮。每次只保留原订单，打开一个出口后最终仅放行一辆。另用五玩家场景让四个对手同帧争夺一座车厂。第一方取得工厂，第二方在放行帧单独控制车辆。撤去四个来源后，车厂回原主，车辆回放行方。五方余额合计只扣一次 700。

#### 连续帧与动画调色板

[离屏场景](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/strategic.rs)使用遭遇战包和零售《The Alamo》。设施及供电为受控布场，等待实际 9000 帧充能，通过请求与选点施放。观察包、地形、精灵、控制线和计量条走实际绘制接口。帧号为各自场景相对确认时刻，连续帧以 15 TPS 播放。本机保存无损帧，动图仅供查看，不用量化后的 GIF 判断颜色。 表中列出每个场景的取样与判据。核弹相关区间见[工作区调整](#nuke-timing)，其余专项保留各自的采样条件。

| 场景 | 核对点 |
| --- | --- |
| `retail_strategic_control_links` | 临时控制相对帧 0–30。0–19 显示连线，20–23 只留环，24–26 选来源、27–29 选目标恢复连线，同帧切到无视野的原主再切回，30 移除来源。另对同一目标施放控制器，0–12 未接收，13–28 连续两圈永久环。对每帧比较带和不带 HUD 的画面，排除连线后分别核对八帧互异和周期复现。 |
| `retail_strategic_overload_slots` | 四个实战目标逐个建立关系。连续 66 帧检查选中、悬停和无选择时的标记帧与位置。三格依次填满，第四个目标额外显示过载标记。核对扣 50，继续运行至控制车死亡，确认四车归还并清除标记。 |
| `retail_strategic_lighting` | 核弹 190 帧上升 + 812 帧下落，+1002 命中并启动 45 tick 核闪；逐帧记录核闪 30+15 渐变（+1002–1045）、风暴光照（+830–1001）与心灵控制器光照（+1046–1052）。画面取 +828–831 和 +960–1054 两段，在同一帧移除顶层作对照，取右侧受光建筑区域的 RGB 均值。另在 +1011 比较有无顶层的像素差，确认云团实际遮挡屋顶。 |
| `retail_strategic_bolt` | 独立风暴相对帧 +278–304。取首个中心落雷区域检查 +290–292 三帧蓝白像素和相邻各两帧的清理。`GH-bolt-before` 三帧均为 0，`GH-bolt-after` 分别为 2386、2344、1777。边界外样本为 0。 |

核对 `ra2-decomp` 的 `src/ion.cpp:426–462,674,742`、`src/animtype.cpp:118–122,314`、`src/anim.cpp:502–533`、`src/init.cpp:5855–5860` 与 `artmd.ini:14858–14882,15760–15765`。词典 `3.art词典2024.ini` 的 `AltPalette` 条目与默认色盘选择一致。`vera-mod-base` 的 `src/app/presentation/lighting.rs:222–265,1074–1089` 区分动画亮度和场景色，`ui_overlays.rs`、`mind_control_pip_tests.rs` 记录容量与解除。只有云团使用单位色盘，闪电、控制器头像和地面环使用 `anim.pal`。四者通过 `IntensityOnly=yes` 保留亮度，避免再次乘环境色。无新增仿真分支。测试地图的云团最终解析为 `uniturb.pal`，早期按温带猜测的断言已纠正。

#### 本次五维自审

- **可维护性与确定性**。过载和工厂用例复用同一匹配器、费用与订单查询。画面只读，未改动仿真。光照仍按观察包的实体表更新，四个具备亮度配置的模板会启用一次已有的对象筛选。没有新增逐像素 CPU 查询，不据此声称大规模零开销。
- **项目初心**。模板选择和调色板留在原生 INI。控制线、标记、光照与场景使用窗口已有接口。补入观察者作为同帧光源缓存键，防止两方均无可见场时沿用前一方的光源。
- **原版行为**。按实际关系到期分档、放行实体的归属与动画色相检查。保持现代色彩精度，未模拟旧程序色阶舍入。此处验证 `WCLBOLT1`，未覆盖所有原版图像候选。
- **历史包袱**。只维护一套亮度采样与配置，不保留错误色盘映射或按技能名称改色的旁路。早期整屏红色比例断言会把正常灰云误判为环境光失败，改为分区域检查实际受光建筑和独立闪电。
- **UX 与封装**。控制关系用同一槽位预设。选中任一端显示连线，释放后立即清空。`IntensityOnly` 仅改变接收光照的方式，作者不必复制场景颜色或新增渲染器。

四种普通心控、六种战略设施与三种空援的签收范围仍按上文分项记录。连续帧不覆盖完整音画同步、`YuriXSequence` 未触发的起身片段、三方玩家 HUD 的所有交互或旧版逐帧渐变。真人手测集中后置。

#### 收尾门禁

以下结果早于 #134。`GH-close-ci2` 的 CI 退出 0，全仓通过 3313 项。两套 500 帧无头复验末帧仍为 `c35e51bd4d204445`、`2f2c11dfa89c164b`。`GH-close-style` 严格 Clippy 和格式通过。`GH-review2` 四项新增零售离屏用例及原有编队、军衔、载荷回归共五项通过，保留 31、29、66、75、27 张控制连线、永久接管、过载、天色及闪电专项帧。`GH-close-light` 迷雾遮光、体素高光与瞬态光三项通过。`GH-close-release` 客户端及无头构建通过。无头构建报告仅窗口使用的方法未引用，限定窗口编译后 `GH-headless-final` 无头严格 Clippy 和 Release 复验通过。此轮使用零售与 GPU 专项，未将前次全档结果重复计入。日志和画面均保留在本机。

### 世界图层与心灵控制器构图

- 只读对照 `ra2-decomp` 的 `src/tactical.cpp:2320–2416`、`src/display.cpp:918–951`（世界层、标记及反向拾取），`src/tunnel.cpp:563`、`src/bullet.cpp:794`、`src/fly.cpp`、`src/jumpjet.cpp:285–302`、`src/rocket.cpp`（地下过渡、水面、地面、空中和顶层），以及 `src/animtype.cpp:124,313`、`src/anim.cpp:584–594,973–981`、`src/particle.cpp`、`src/vanim.cpp`、`src/wave.cpp`。交叉核对 `vera-mod-base` 的 `src/rules/art_data.rs:680–704`、`src/render/native_z.rs:185–211,475–517` 和 `src/app/presentation/instances/shp.rs:731–824`。Atomic 复用硬件深度和层内排序，不读取零售 INI。
- `src/ion.cpp:674,742` 的首段在目标上方 750 leptons，第二段仍位于地面中心。按 `src/tactical.cpp` 的等距投影比例，预设以 `round(750 × 15 / 104) = 108` 个原生像素上移首段锚点。`retail_strategic_control_links` 在 29 帧中复验归属、标记与解除，并在第 18 帧比较两张裁切后图像的中心高差与拾取穿透。该偏移只影响美术，不移动命中格、伤害中心或地面环。
- `artmd.ini` 中 `WCCLOUD1` 在顶层，`WCLBOLT1` 在地面层，`PDFXCLD` 和 `PDFXLOC` 沿用独立动画空中层。`rulesmd.ini` 的鱼雷图像 `SUBT` 对应 `Flat=yes` 的体素，使用水面层。`gpu_mobile_parts_and_static_occluder_match_gpu_picking` 在同一像素叠放不同层、反向深度及穿透装饰，比较实际读回颜色与点击结果。合成样例检验层间顺序，零售测试检验预设及选定镜头，未逐图人工验收。
