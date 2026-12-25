# M10-4 至 M10-11 · 战斗、生产和科技实施计划

**目标**。让遭遇战玩家能用同一套规则完成弹道、特殊交战、生产经济与中立科技闭环。让 Mod 作者通过 YR-Core 短写或直接调用原生 INI 得到相同结果。每种逻辑状态只有一个写入方，客户端只消费获准结果。

**执行方式**。本计划已确认。A–J 是依赖批次，01–40 是可单独复验的工作项。下文陈述目标和验收条件，已跑项目见[本地验证记录](#evidence)。同一批次只有通过所有前置和本批门禁才可标记完成。

## 依赖图与开工规则

| 批次 | 工作项及路线图归属 | 必须先通过 | 交给后续的结果 |
|---|---|---|---|
| A | 01–04 基线、M10-4 真实命中 | 当前工作区 | 直达与飞行共享命中前态、表面、来源与终止 |
| B | 05–08 M10-4 完整弹道与武器分裂 | A | 接触查询、定向及补发、派生预算 |
| C | 09–12 M10-5 持续关系与特殊攻击 | A、B | 附着与释放、强制运动、持续协作、选敌状态 |
| D | 13–16 M10-6 房间输入，M10-5 观察与战略技能 | A、C | 房间条件、观察权限、停电与充能归属 |
| E | 17–20 M10-7 科技与 M10-8 限额 | D | 资格、实际工厂、来源授予、预约与历史累计 |
| F | 21–24 M10-8 生产与提交 | E | 锁价、工时、转移、成功出厂通知 |
| G | 25–28 M10-9 盟苏实战 | B–F | 海战、情报、经济与支援完整链 |
| H | 29–32 M10-10 尤里实战 | C–F、G 的共同服务 | 驻军发电、克隆、回收、吸取和分档武器 |
| I | 33–36 M10-11 中立与渗透 | D–H | 中立服务、秘密授权、渗透、被盗科技 |
| J | 37–40 全部阶段联验 | A–I | 名录差异、逐帧等价、性能记录和发布待验清单 |

**消除反向依赖**。D13 提前提供力场需要的房间输入。C09 先用单一宿主的寄生场景验证关系，G26 再接舰船与维修。E19 在实现临时授权时先放一座固定奖励实验室，I34 再接随机池。F24 先验证一个成功出厂事件，H30 和 I36 各自消费。某项已有完整证据时沿用原实现，只补交叉回归。

**新增原语前的四步记录**。先交最小纯 INI，说明状态、周期、区域、条件和效果链能否组合。能映射就采用预设。举出至少三个彼此独立的复用途径。最后给出确实无法表达的前态、原子提交、失效或授权反例。未通过检视的提案不新增 Schema 字段，改用组合或保留明确的阻断记录。

**每一步一起交付**。同一行为同时更新强类型解析、引用与环检、编码及非法输入、运行能力诊断、纯 INI 正反例、预设、必要的公开绑定和验收条目。只改组合时无需改编码。按责任拆分，保持可编译。设计名仅说明用途，禁止把文中描述当作已支持的 INI 键。

**证据格式**。每个用例记录工作区基线、原版源码相对路径与配置节、输入命令帧、可观察预期、实测值、首差、诊断、日志和未验项。使用官方规则数据进行只读比对，运行时只读 Atomic 原生配置。跟踪内容不得出现本机绝对路径、个人信息、原始地图或正版素材。

## A · 基线与命中语义

**01　确定可复验的起点**。以本地 main 的 `a10109c4` 加现有改动为起点，执行前重新读取 HEAD、工作区差异和未跟踪文件，分开记录提交与工作区。保留用户修改，仅本地 main，不建分支、工作树或推送，不用子代理。以现有场景记录规则指纹、逐帧哈希、事件序列与 15 TPS 时间轴。优先复验两座独立设施、按钮换选、供电、核闪 30+15 渐变及其他天色恢复。旧 20 帧硬切记录不得代替。

**02　冻结名录与行为测试**。对照 `docs/reference/skirmish-pack-roster.md`、差异总表、参数表、实际编译后的生产技能、按钮、禁用原因、原版词典和 1.001 INI。给 125 项、扩展 HIND、附属形态及地图预置设施分别记录可生产、能使用、缺口、责任步骤。先复查 AMRADR 伞降、CAAIRP、仓储、IFV、导弹、现有心控和六种战略技能，杜绝根据旧文档重建。对 14 个实战复查对象保留准入前零扣款断言。

**03　建立一个命中前态**。从 `yr-core/combat.ini` 的 YRStrike、YRLaunch 分别追到 `combat/projectile.rs`、`events/events.rs` 和效果写集。用相同目标和地格走瞬发、飞行、强攻三条输入。记录物理爆点及所在表面、原射手代际、发射所属方、实际受击对象、原始目标和终止原因。区分位置与归因，禁止新建假射手。目标在父伤害中死亡仍按受击前占用判断分裂。地格直击和区域效果不得重复命中同一对象。

**04　统一接触顺序**。复用 `motion/vector_collision/support.rs` 的扫掠和 `world/spatial/surface_domain.rs` 的连续表面。指定起点、终点、同刻接触排序与首个阻挡。先做无武器业务的纯 INI。覆盖双向穿桥、占用桥面、桥下水面、断桥、等高桥头、坡坎、墙角和多格建筑。验桥上移走坦克后强攻空桥仍不以桥下船作命中对象。直射、沿途查询、局部溅射共用表面身份，各自保留几何条件。

## B · 弹道、派生发射与真实反馈

**05　追踪与终止**。在现有向量核心核对初速、重力、转向率、锁航、越障、相对运动最近接近、引信、射程和寿命。目标死亡、代际失效、实际失探按规则决定终止或继续固定落点。持续探测的鱼雷不因目标外观变化丢锁。对同帧接触、越界、超时、拦截取唯一终止，保留可追踪诊断。回归 FV、战机、海军、V3、无畏和潜射导弹，不重写平台补弹。

**06　散布、瞬发和反弹**。用同一目标解析和确定性随机源生成落点，明确何时消耗随机数、地图边缘处理及固定目标重放。瞬发也检查有效路径。反弹借用接触法向和剩余步长，配置损耗、次数、最低有效速度与总寿命。验连续坡面、同面零距离重复接触、角落和预算耗尽。仅见旧 Bouncy 标签的武器不得直接开启反弹。独立夹具覆盖，无残骸物理。

**07　复用发射入口**。用同一个爆点派生武器，候选选择与发射解耦。空爆取八邻格加中心。分裂先以本级真实占用判断触发，再按近至远的稳定格序取合格非友方目标。缺额在 5×5 内确定性随机补发，保留误伤，不定向锁友军。逐级配置空地与建筑触发，默认每级关闭。对同名循环、跨预设间接环做静态拒绝。发射前计入单链深度、单链与全帧预算，超限整桶不写入，其他已提交桶保留。

**08　实战接线与批次门禁**。普通 SREF 命中合格对象产生 5 道，只有 2 个候选时为 2 定向加 3 补发。精英首层 5 道，每个合格次级命中再出 3 道，末级终止。精英 SHK、TTNK 各 2 道。空地或建筑仍结算本次命中，默认无后继。验独立开关、补发落空、目标越层、易主后原射手仍存活及失效句柄。每道从真实爆点绘制，子发射不重复收费、开启冷却或触发母技能揭雾。对照弹数、落点、伤害、击杀、可见光束与触发帧。

## C · 关系与特殊交战

**09　寄生与脱离**。先以 DRON 寄生移动车辆写失败用例。复查 `world/data_link.rs`、`world/topology`、`world/owner.rs`、容器和状态挂接。明确谁占格、是否可见、谁还能执行技能、谁承伤、独占规则和两端移除的处理。复用代际句柄和按关联访问的反向索引。验争同一宿主、清除、宿主死亡弹出、无出口、双方同帧死亡、变形与槽位复用。不得把寄生伪装成易主或普通乘车。

**10　乌贼与海豚**。SQD 组合附着、周期压碎和解缠，核对有机与非有机舰船差异。DLPH 沿声波路径查询实际受影响对象并解缠。复用 A04 的层级和稳定遍历，按波与目标定义接触次数。做同表面多目标、桥下、自己、友方解缠、被缠对象沉没及释放后重新移动测试。音爆折射只读轨迹，不能由像素决定伤害。

**11　持续牵引与抹除**。TELE 使用关系加运动器覆写与落地占位事务，独立验证对建筑武器。CLEG 用协作来源、状态与可中断进度表达冻结、免疫、抹除和瞬移后恢复，核对最大生命 ×10 的进度及辅助者贡献。验多人增减、失距、改令、桥面阻挡、入水、无位、铁幕、心控、运输乘员和宿主换主。释放须恢复合法占位及动作，仅按规则结算一次死亡或静默移除。禁止另写专属运动循环。

**12　狂暴、爆破与载员技能**。CAOS 用 PsychGasCreate 范围与护甲修正时长，排除盟友、免疫者和建筑。只改变索敌与任务，保留阵营。IVAN、CIVAN、工程师拆弹和 C4 共用放置资格、挂接、定时、解除及唯一终止。按各自原版条件区分延时与伤害，核对 Ivan 的 450 帧与 450 基础伤害。补 GHOST、TANY、CCOMAND、IFV 抹除与心控模式，验证换员冷却、死亡、拆除与到期同帧。真实毒云继续后置。

## D · 房间输入、观察权限与战略设施

**13　把 M10-6 的输入先接到底**。沿 `app/cncnet/mod.rs`、`app/cncnet/pack.rs`、`app/session/pack.rs`、`skirmish.ini` 到原生初始化及录像恢复逐项跟踪。统一解析 TechLevel 1–10、基地、超武、多工程师、基地车收起、箱子和断桥选项。已有桥与箱子入口只保留一个消费方。布尔缺省与显式关闭分开，等级越界和未支持项给诊断。覆盖无头、启动协议和不再持有原始文件的回放。多工程师用 26%、25%、低于 25% 和不可占领建筑验伤害或占领分支。

**14　设施贡献、停电和力场**。复用 `yr-core/power.ini`、`grid.ini`、House 条件和定时器。区分全局供电不足、限时停电、手动关机、局部禁用。三座实验室关超武仍提供科技，技能单独受控。力场只作用于中心距离严格小于 4 格的己方与友军建筑，保护 500 帧，施放方停电 1000 帧。间谍停电写同一计时器，重复事件重设而不累加。验证重叠、手动关机不被来电强开、停止充能与恢复、铁幕和已抹除目标。保留原有技能冷却及支付语义。

**15　区分探索、看见与识别**。`world/fog.rs` 已有全图 ExploreMap 写探索位。先验这一路径，不能靠每帧扩大局部揭雾半径。检查卫星多来源、裂缝叠加和撤销、临时视野、区域重盖与最后可见快照。`world/visibility.rs` 分别返回可见、许可身份、自动攻击资格和持续追踪。用己方、盟友、敌人和切换观察者验证同一对象。无授权时渲染、拾取、语音、雷达、消息、倒计时均不得泄露真实模板、动作或路径。

**16　用真实状态驱动反馈**。接通 MGTK 静止拟态、SPY 伪装、犬类识别、通用隐形与脱离渐变。NAPSIS 的被动探测、伪装识别、意图提示与主动揭幕分别验证。被动能力核查 15 格和供电，主动 PsychicRevealSpecial 按 `super.cpp:877–885`、`rulesmd.ini:876,31032–31044` 单独验证 15 格、IsPowered=false、ShowTimer=no、DisableableFromShell=no，不沿用战略超武的统一供电或禁用条件。禁止客户端遍历隐藏命令。复核炸弹、对话、主基地、侦察标记、指针和右下计时队列。Ares 图标与波纹染色用独立夹具。验证多发射源、变形、死亡、失探、断电和重载清理。

## E · 科技准入、派厂与限额

**17　只计算一次资格语义**。从 `YRAdmission`、`abilities/production/request.rs` 和 `admission.rs` 入手，按不可开放、可替代前置、国家和等级、实际执行设施、资源与限额分段输出理由。用原版 `house.cpp:844–1079` 固定特殊授权跳过哪些常规条件。保留技术上未接通的禁用、实际产线、容量和付款校验。Power、Factory、Barracks、Radar、Tech、Proc 六组含 SMIN 替代沿用已有条件。Ares 多组与反向前置仅通过原生组合表达。

**18　实际工厂与接管**。区分玩家国家、当前所属、初始建造者、付款方、临时控制归还方。验证出生标签能否表示 FactoryOwners，只有反例成立才增加不可变事实。`objtype.cpp:244–279`、`house.cpp:6740–6776` 对照停机与失去最后合法工厂。覆盖海陆产线、并发、同类换厂、转手、摧毁、共享队列、主动暂停及恢复。保留前期泛技能重构的 G/H 案例，未完工订单由原主有效工厂接续，已付待放行订单换主后不得重新扣费或退款。

**19　按来源授予科技**。现用机场与被盗科技分别验证当前持有和永久取得。定时授权仍需独立验证，固定奖励、加权池和多来源撤销见 I34。使用 House 标签、计数器、OwnedCount 和既有来源关联。两座同权设施失去一座不撤销，失去最后来源才撤销。永久授权不随原设施消失。测试 SMIN 收放、占领、转手与销毁，不把恢复控制用的原主当作建造者。按钮、热键、直接命令和重新派厂重用同一判定。

**20　正负限额与排队政策**。通过 `production/quota.rs` 和订单生命周期验证正限额为在场与有效预约合计，等待放行不重复计数。负限额使用累计成功生产加未完成预约，取消释放预约、销毁不退历史额度。用 INI 夹具覆盖同帧竞争、变形、免费赠品、克隆、提队、接管、取消及上限越界。可选插队只调排序，不能重新付款。核对原版 AI 例外，仅留受信任身份的资格夹具，M11 再做决策。不得以玩家输入绕过限制。

## F · 一次打通价格、工时、转移与产物

**21　实际开工锁价**。分期订单在合格执行者首次能正速推进时、首笔扣费前锁定。`production/admission.rs` 创建操作，`abilities/production.rs` 即使速率为零也可能创建时钟，两者都不能单独证明开工。沿用 `core/operations.rs`、`operation_store.rs` 和 `operation_charge.rs`。多费用逐项锁定，区分未锁定、零价和已付，锁定事实进入规范状态。暂停、首笔缺钱、换厂及后来失去折扣都不重新定价。即时、预付和连发技能按既有协议回归。

**22　动态工时与实际退款**。用工作时钟先结转已完成工作，再更新余量速率。工时基准包含国家、类型及原规则影响，同类有效厂每多一座工时乘 0.8，区分海陆。低电速度按有效供电比及原参数限制到 0.5–0.8，满电为 1，禁用为 0。用定点逐帧核对 1、2、3 厂工时 1、0.8、0.64 和低电叠加。已付 200 的全退订单只退 200。开门、堵门、结清后换主及重复撤单不能复制产物或退款。

**23　金额转移与舍入**。从 `rule_compiler/typed.rs` 的 TransferCounterScaled 和 `events/events/writes/transfer.rs` 验证动态倍率、预占、目的上限、实际转移与余数。先试值表达式。无法表达再扩展同一转移操作。建议统一按确定性定点累计零头，按收款人及资源通道隔离。直接入账、独立仓储、满仓保留余货和可选丢弃分别验证。上限或冲突不得虚增，提交失败不飘字。只承认已提交金额，不监听资金增加再二次增值。

**24　复用成功出厂事实**。`abilities/production/advance.rs` 的 ProducedFromFactory 已能引用真实产物、工厂和付款方。先用兵营测试原生产、待放行、堵门重试和熔断恢复。克隆和训练只消费有效的一次通知。若静态模板无法引用产物，先试由预设生成受检模板映射，再评估有限集合动态引用。记录直接生产与派生产物的语义，禁止复制原兵生命、命令、付款、宿主关系和队列。核对通知丢失、重入、防环及过期来源。

## G · 盟苏实战与共用服务

**25　接通价格、入账和情报设施**。NAINDP 按生产类别配置倍率，默认载具 ×0.75，其余按各自规则。两辆原价 900 先后排队，中间折扣生效，开工价依次 900 和 675。GAOREP 对实际交矿量每座加 25%，覆盖普通矿与宝石混仓、CMIN、HARV、SLAV，四份单价 25 的矿一次交和分四次交均得 125。油井和回收金额不享受增值。核对断电时设施计数实际变化。GASPYSAT 与 GAGAP 做重叠、重盖、撤销、充能和供电实战，区分静态字段与真正在用的入口。

**26　共用维修、海战和载具服务**。GADEPT、NADEPT、三座船厂及 CAOUTP 共用服务位、靠泊、治疗、付费、清除寄生和离场。对照原版 URepairRate 等与实际调用，不套用建筑维修费用。验证不同水陆面、抢位、满血、资金不足、改令、拆除或换主。接 DLPH、SQD、DRON 的生产、移动、攻击、解除与复战。检查 HTK 的 5 名额与尺寸上限 2、BFRT 碾压资格。高级舰艇按真实武器资格复核，不因名录一句话给 AEGIS 添加未证实的拦截能力。

**27　特种步兵与支援任务**。接通 CLEG、工程师拆弹、GHOST、TANY、IVAN 的实际生产、下令、执行和反馈。BORIS 复用现有场外进场、指示、飞机攻击与退场，按 `airstrike.cpp` 核对普通 2 架、精英 4 架 BPLN，解散后 100 或 50 帧再用及改目标分支。覆盖照射者死亡、目标失效、机群被拦截与连续指定。复验 AMRADR、CAAIRP、侦察航班、JUMPJET 起降与停机、飞行器坠地反馈，按实际差异修复。

**28　盟苏交付门禁**。按九国启动，复验国家互斥、渗透前无偷科技产物、厂间接管、服务与新单位可用性。对照全部实战武器的普通和精英槽、IFV 模式、装甲倍率、有效目标、射程、视觉及语音。常驻自愈与老兵回血分开，核对 TANY、BORIS、APOC、ZEP 等实际声明。把多厂、空袭、折射、揭雾、停电和维修纳入同一对局命令流。对应缺口须有证据方可移除灰色提示。

## H · 尤里实战

**29　驻军发电和探测设施**。YAPOWR 复用容器进出、生命变化、供电贡献和所有权迁移。满血基础 150，每人 100，上限 5 人，满员 650，半血满员 325。验乘员损失、进出与治疗同帧、旧主清零和新主一次接管。落实 NAPSIS 的主动、被动能力与情报提示。NAPSYB 保持 TechLevel=-1，仅在预置或专项场景按实证验证战役控制、触发和解除，不开放常规生产，不扩展局外战役菜单。

**30　克隆与回收**。`NACLON` 只从符合条件的兵营成功放行取得产物模板，在自身合法出口生成免费副本。`YAGRND` 接收可回收对象，先验证入口，再在同一事务内移除与入账。分别验堵门、取消、克隆设施损失、心控归还、嵌套载员及寄生释放。阻塞时不得重复生成或重复结算。明确免费产物与历史生产限额、出厂训练的关系，只有实证或独立扩展预设才允许额外继承。

**31　回收倍率与飞碟吸取**。已定回收跟随生产折扣。建议取回收提交时的有效分类倍率。非零 Soylent 作为基值，其他对象按标准价和退款比例求基值，各乘一次国家与分类倍率。犀牛同倍率生产和回收均为 675，E1 为 100，CIVAN 为 500。测试无显式值的 800 × 50% × 0.75 = 300，设施失效后可恢复原价。DISK 复用独占关系和原子转移，区分电厂、可瘫痪对象及资源目标。`techno.cpp:2456–2475` 按全局 30 帧节拍最多转 30，余额 7 只能转 7。断链、目标变盟友、销毁或改令立即清理。持续吸取结束不清除尚未到期的其他停电原因。

**32　盖特与尤里交战门禁**。YAGGUN 与 YTNK 共用分档计量和技能选择。依据 `techno.cpp:8922–8991`、`unit.cpp:668`、`building.cpp:4649` 判断升降档，普通 200、400、600，精英 100、200、300，RateUp=1、RateDown=50。末值是积累上限，三档各有地空武器。测试瞄准、转向、再装填、失去目标、换地空与晋升，不把每次命中当成唯一升档输入。保留冷却键与中断短间隔。联验 CAOS、TELE、BRUTE、四种普通心控、三阵营超武、极限过载与 256 边界。

## I · 中立设施、间谍与跨阵营科技

**33　中立服务**。CAMACH 给非有机载具 75 帧恢复 5，CATHOSP 与 CAHOSP 给步兵及有机载具 50 帧恢复 20。按全局相位和有效来源数计算恢复量，满血不溢出。照 `techno.cpp:2584–2605`、`house.cpp:8347–8369` 核对自愈叠加。CAOUTP 接单维修位及 HoverMissile，CAPOWR 发电 200。保留 CAAIRP 伞降与 CAOILD 从中立占领 1000、每 100 帧 20 的验收，防转手重复领取。映射、控制、损坏与摧毁须走实际地图初始化和统一战区素材路径。

**34　秘密实验室**。CASLAB 区分固定奖励和地图初始抽取。按 `scenario.cpp:3440–3469`、`building.cpp:9388` 核对实际池和覆盖顺序。原始清单有四种步兵、三种载具和一种建筑。以稳定地图对象顺序和仿真随机源绑定每座实验室的结果，奖励不因夺回重抽。对比同种子、同权多来源、固定覆盖、多实验室和候选不足。明确记录实际重复规则，不能凭数组删除动作推断必定无重复。借用 E19 的持有授权，失去最后来源只撤销该授权。

**35　互斥渗透与充能复位**。用 SPY 走伪装、探测、趋近、资格复验及一次性消费。`building.cpp:8574–8650` 优先顺序为雷达重盖、正发电设施停电、实验室偷科技、超武复位、储存设施偷可用资金的 50%、车辆工厂训练、兵营训练。由互斥条件或单一有序分派选择，禁止多条独立同桶命中。雷达受卫星保护，实验室带力场只偷科技。验目标易主、提前死亡、同帧重复进入、余额不足、友方误点与攻击打断。

**36　复位与被盗科技实战**。已定独立充能只重置被渗透实体，清就绪并恢复全时长，停机同桶保持暂停。共享技能只动受害方该计时器。预置双核弹井验证就绪、半充、同帧到期、失电、恢复、旧句柄和侧栏改选，已发射效果不撤销。三座实验室分别授权 CCOMAND、CIVAN、PTROOP，等级 9、兵营与真实生产能力仍检查。偷科技保持在玩家，训练奖励复用 F24。验证三类被盗产物能生产、作战、失效清理，区分间谍、占领、临时授权和原始建造者。

## J · 集成、验收与交付

**37　名录与真实入口清账**。用十国和既有测试阵营分别核对可见、可点击、可直接提交、会扣费、有真实产物、能执行核心用途。14 项逐项对应下表。其他既有单位逐条关闭 02 的缺口，按原版无此能力、已由前批覆盖、实测通过、明确后置、尚有阻断分类。不得用直接 Spawn、视觉占位或改名来宣称生产链可用。真实能力仍缺失时保持禁用与原因，列为未完成项。

| 待开放对象 | 对应实现 | 放行前必须观察到 |
|---|---|---|
| DLPH、SQD | C10、G26 | 船厂出舰、缠绕、压碎、声波解除与恢复 |
| GASPYSAT、GAOREP、NAINDP | D15、F21–23、G25 | 探索与情报区分、两类交矿有效、分类折扣正确 |
| NACLON | F24、H30 | 满足前置、一次放行、一次合法复制、无递归 |
| CAOS、TELE、DRON、CLEG | C09–12、G26–27、H32 | 真实命中、状态生效、中断和恢复 |
| SPY、CCOMAND、CIVAN、PTROOP | D16、E17–19、I35–36 | 渗透互斥、解锁来源正确、三种产物各自可用 |

**38　确定性和工程门禁**。每个工作项先运行最小正反用例，每批至少复验受影响的引擎测试、实战包和三路等价。复用 `crates/engine-client/tests/yr_core_equivalence` 中 battle、control、field、gunners、handoff、links、nations、naval、storage、support 等用例。分开从明文、导出并挂载 YR-Core PresetPack、直接加载 RuntimeRules 启动，同输入逐帧核对命令结果、指纹、状态哈希与关键读数。验证 StripMode::Bindings、非法二进制、无效符号引用拒绝、缺素材及无设备回退。

**分批回归入口**。下列为本地基线已定位的测试目标，不能代替本批新增断言。先用 `cargo test --locked -p engine-sim --test 目标名 -- --list` 核对实际测试名，按完整名运行，再跑同目标全集。客户端换用 `-p engine-client`。检查退出码、运行数和忽略数。0 项、全忽略、只编译不通过。跨批修改重跑对应上游用例。

| 批次 | engine-sim 既有目标 | engine-client 既有目标 |
|---|---|---|
| A、B | b2_surface_targets、b3_projectile_collision、b4_contact_area、m10_3_c4_projectiles、m10_3_d3_underwater、combat | skirmish_pack_projectiles、m10_3_d3_pack |
| C | m10_3_c2_topology、m10_3_c3_hostfire、m10_3_c4_attribution、status_and_events、vector_override_transitions | m10_3_c2_pack、yr_core_equivalence |
| D | fog_events、fog_targets、fog_runtime_acceptance、status_and_events | skirmish_pack_canvas、yr_core_equivalence |
| E、F | queue_target_admission、production、b3_shared_payment、b4_cooldown_retry、m10_3_d1_operation_cost | vrules_equivalence、yr_core_equivalence |
| G、H、I | m10_3_d2_service、m10_3_d1_strafe、ability_weapon_unified、topology_and_objects、production | m10_3_d1_pack、m10_3_d2_pack、yr_core_equivalence |
| J | 全工作区与原始录像场景 | 统一战区实战包、GPU、零售素材和字体 |

**执行时的本地收口命令**。确认已配置只读正版资产，PowerShell 7 在仓库根目录执行。分档保存退出码与日志，缺失素材按未验登记，不将忽略算通过。本机执行范围和结果见[交接记录](#closeout)。

```powershell
pwsh -File ./.github/scripts/test.ps1 -Tier ci,gpu,retail -IncludeFont
cargo build --locked --release -p engine-client --bin vera-client
cargo build --locked --release -p engine-client --no-default-features --features app --bin vera-headless
git diff --check
```

核对 `ci` 实际执行文档、工作区边界、格式、严格 Clippy、锁定依赖测试和无头回放。另查许可证、禁用项、GPL 头、变更 Rust 文件不超 800 行、无用户信息与绝对路径。无头 app 不引入桌面、GPU 或音频依赖。首个正式 Release 前不加格式版本、不双读。纯表现或重构要求原录像逐帧相同，仿真与编码变更先分离指纹、首差帧和首个差异字段，再按原场景更新确受影响的基准，禁止用重录掩盖未解释差异。

**39　性能和视觉证据**。热循环保持 Q32.32、稳定顺序和紧凑存储，禁止每帧全图查找、每实体每帧派发规则和经客户端反馈结算。为分裂密集区、附着链、重叠迷雾、批量换厂、治疗及资金转移记录候选数、派生峰值、预算熔断、有效关联、重算量、内存、批次和 P95。远端授权后跑 Windows/Linux standard、full 与固定摘要，32 玩家、20,000 实体、同配置同输入。额外对照建议同机三轮取中位数，等价场景 P95 回退超过 5% 先定位。仅有性能实证才考虑融合，并证明逐帧等价。

以遭遇战包实拍光棱两级分裂、桥面隔离、缠绕解缠、磁电落地、伪装揭穿、空袭、力场、双设施复位和天色切换。静态给截图，动态给 15 TPS 参考 GIF 和关键帧索引，颜色与深度以无损帧断言。修改画面前按合同核对表现参考的对应调用路径。观察者切换要做正反像素及音频事件比较。真人复测与远端发布留待后续授权，当前不覆盖 CnCNet。合入或阶段收口前在正版陆战、水域与桥梁地图各做至少两分钟手测，记录地图、环境、构建、结果，异常留 F9 复现。

**40　自审与交接**。对新增分支逐项检查职责与重复实现、纯 INI 与三大支柱、原版可观察行为、退役代码清除、玩家提示与作者预设成本。更新 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/atomic-engine-spec.md`、相关手册、YR-Core 用例、参数表、实战名录、差异总表和验收记录。旧说明标为历史证据或移除，不重复维护两套现状。区分静态核实、编译、运行、性能、正版画面、真人与远端。任何失败需给出最小复现和前置依赖，未通过时不标完成。

## 防止重复重构的最终检查

| 改动点 | 唯一权威 | 必须拒绝的实现 |
|---|---|---|
| 爆点和子武器 | 真实运动接触与事件写集 | 每种电弧、光束各一套伤害或发射器 |
| 关系与占位 | 现有实体关系和占位事务按职责协作 | 每种特殊单位持有独立全局扫描表 |
| 观察与伪装 | 仿真授权结果、客户端只读投影 | 由 HUD 查询隐藏路径、伪装真名或敌方库存 |
| 生产与出厂 | Ability 操作、队列、付款基准、出厂通知 | 折扣另开账本，克隆重下付费订单 |
| 收支与供电 | 现有资源写入、来源贡献和到期计时器 | 每种建筑一套经济倍率循环或全局布尔开关 |
| 内容与格式 | 原生受检规则和 YR-Core | 内核匹配模板名、旧格式兼容层或运行时读取原版规则 |

**边界**。不重做局外大厅、AI 决策、离线前端或版本兼容。粒子、移动火流和毒云的真实持续伤害、装饰与可伤害碎片、AlphaImage 扩展和探照灯归 M10-12。保留现有视觉。实战对象未获原版证据的能力只做独立夹具，不冒充默认行为。

<a id="evidence"></a>

## 本地验证记录

当前为分项实施。已接入的独立机制不代表其所属批次通过验收。

| 工作项 | 实现及证据入口 | 尚需验证 |
|---|---|---|
| A01 | 两座独立充能设施与天色叠加。战术预设的核爆球为 20 帧，核闪渐亮 30 帧、回落 15 帧，恢复仍有效的天色。见 `retail_strategic_` 测试组 | 真人验收与远端规模回放 |
| A02 | `pack_layout::roster_matches_compiled_producers_and_sidebar_actions` 比对 126 项名录、生产者、按钮和逐项分类。`advanced_orders_follow_actual_factory_and_live_prerequisites` 验证最后三张只读卡已退役及生产资格变化 | 静态名录完整。十国逐项操作、特殊用途中断与地图设施仍需联验 |
| J38 | 工程门禁及三路行为验证详见[下方交接记录](#closeout) | 十国逐国与每批新增项的最小正反用例索引需随最终清单补齐，规模回放与双平台差分未在本机执行 |
| B07–08 | 以 `Eff_Distribute` 组合候选搜索、补发接触、子效果。参考 `src/bullet.cpp` 1124–1206 行，`rulesmd.ini` 的 Comet、SuperComet、Electricbounce 和 TeslaFragment。表现对照 `src/sim/combat/shrapnel.rs`、`laser.rs` 与 `electric_bolt.rs`。见 [实战包测试](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs) | 瞬发武器的分裂已接入。`Eff_EmitAt` 可按指定位置派生九枚有原射手归属的子弹，见 `airburst_fans_out_at_contact_retaining_shooter_and_single_flight_context`。飞行接触、散布反弹和跨层实拍仍单独验收 |
| D13、E17 | 房间等级、允许基地车收起和多工程师通过原生全局计数器传入。参考 `src/infantry.cpp` 760 行、`src/building.cpp` 2474 行。见 [房间用例](../../crates/engine-client/tests/yr_core_equivalence/room.rs) | 各国科技替代、特殊授权与工厂接管仍需联合回归 |
| D14 | `src/super.cpp` 745–776 行及 `src/house.cpp` 6607、7733 行。三方实验室按各自设施充能。以建筑占地中心严格小于 4 格筛选友方建筑，保护 500 帧，所属方有效供电归零 1000 帧。界面对照 `src/app/match_runtime/super_selection.rs` 和 `src/app/sidebar_projection.rs`。见 `laboratory_force_shield_observes_centers_relations_and_independent_house_timer` | 声音、渐变、连续覆盖、渗透与多来源停电尚需联合验收 |
| D16 | `NAPSIS` 与地图版共用一份主动揭幕，3600 帧充能，只写探索，不依赖供电或战略开关。对照 `src/super.cpp` 877–885 行和 `src/map.cpp` 的 `RevealArea2`。后者内部限到 10 格，实战采用 `rulesmd.ini` 的 15 格，遵循 L3 合同。界面参考 `src/app/match_runtime/super_selection.rs`、`src/render/sidebar_cameo_atlas.rs`。三条输入通过 `sensor_reveals_only_exploration_without_power_or_strategic_permission` | 被动探测、声音、伪装识别与意图线分开验收 |
| E18 | 沿用泛技能与 `handoff` 测试：`only_the_paid_exit_moves_between_two_house_queues`、`blocked_paid_release_survives_repeated_transfers_without_reopening_payment`、`unfinished_work_stays_with_the_surviving_factory`、`destruction_of_transferred_exit_does_not_refund_or_cancel_the_other_line` 与 `four_contenders_cannot_duplicate_a_paid_release` 覆盖换主、共享队列、已付待放行不重复扣费/退款与未完工接续；`field::low_power_and_manual_switch_revoke_only_their_own_factor` 覆盖主动暂停与供电恢复 | 出生标签与 `FactoryOwners`、海陆同类换厂、临时控制归还、国籍/特殊准入与工厂摧毁后的重新接续仍需专项联验 |
| E19 | `YRFacilityGrant` 在 `yr-core/support.ini` 以 House 访问标签和 `OnHouseTagLost(Provider)` 表达来源授予；`support::tech_airport_changes_hands_and_only_last_loss_resets_charge`、`air_support_only_charges_from_placed_facilities_even_without_power`、`twin_radars_share_one_spy_plane_charge_and_cooldown` 验证多来源、转手、最后来源撤销与离线暂停 | 实验室按实例持有，见 I34。永久取得见 I35–36，定时有效、临时授权和按钮/热键/重派联验仍待补 |
| E20 | 参考 `src/house.cpp` 1003–1069、7548 行。复用产品名额，负数按实际生产累计。见 [配额测试](../../crates/engine-sim/tests/production/product_limit.rs) | 提队、特殊授权及战役例外不由负数配置自动提供 |
| F21 | `opening_price.rs` 逐订单验证正速开工时锁价。两笔 900 先后开工，第二笔按 75% 报价，缺钱、零速、免费、多种费用及撤销分别断言 | 工业设施实造见 G25，价格提示仍需真人复验 |
| F22 | `src/techno.cpp` 842–875 行。同一工作时钟的纯 INI 测试验证工时 100、80、64 帧及第 20 帧变速。带表达式的倍率和报价通过规则包往返 | 双厂接管后复查订单身份、付款人、剩余工作降速与已付出厂 39 帧。工时采用 15 帧采样，仍需验证各国独立工时修正和海陆并行。 |
| F23 | `Eff_TransferCounterScaled` 可选配置 `Scale`、`Remainder`，复用转账私有账本，按实际接收数量和收款方结转小数。四份单价 25 的货物按 1.25 倍分交和一次交均得 125。见 `transfer_carries_only_completed_units_by_owner_and_channel` | 仓储保留与丢弃两种策略已验，经济设施、多种矿物及成交飘字需独立验收 |
| F24 | `OnProducedFromFactory` 在成功放行时对产物、实际完工厂与付款方各触发一次。正常生产、直接生成不触发、OnSpawn 同帧死亡不触发、堵门待放行与 SetOperationHold 暂停后恢复只发一次，并绑定产物、工厂和付款方。见 `production.rs` 的 `spawn_settles_before_produced_and_source_and_payer_are_bound_once`、`a_unit_killed_by_on_spawn_never_fires_produced` 与 `b1_birth_emit.rs` 的 `produced_from_factory_fires_once_after_hold_and_blocked_exit_resume` | 熔断恢复与克隆/训练等派生消费者按 H30、I36 联验；未发现重复通知或直接生成误报 |
| H31 | `src/techtype.cpp` 526–545 与 rulesmd 的 `Soylent`、`RefundPercent`。`YRTrain` 在入厂时按当前生产倍率结算。`grinder_prices_follow_the_product_scale_only_at_intake` 三路验证犀牛 900 → 675 → 900，GI 100、GGI 150、CIVAN 500。未声明基值的 800 造价夹具在 75% 工业倍率下实际入账 300 | 现有对象显式值按原价份额与上限表示。改动造价时应同步核对回收基值。飞碟离开即停收，见 H31。多种倍率叠加仍需联验 |
| H30 | `YAGRND` 使用现有乘客事件和所有权约束。`GrinderIntake` 负责移除，产物绑定的事件在同一桶按 H31 结算。非己方目标不能进入。克隆堵满两个候选环仍放行唯一付费产物，清障后不补发 | 心控、寄生和回收的交互待补 |
| C12 | 工程师 `DefuseBomb` 复用 `IvanBomb` 状态/标签：己方单位被伊文炸弹挂接后，工程师在爆炸前瞄准并移除状态与标签，未拆除在第 450 帧引爆一次，实际伤害受装甲和距离影响。纯 INI 见 `ivan_defuse.rs`；`IVAN`、`IVANBomber` 与 450 基础伤害已在 soviet 规则中 | `CAOS` 狂暴索敌见特种作战。与 IFV 换员的组合未联验。C4 与 CIVAN 见本表后续用例 |
| I33 | `CAHOSP`/`CATHOSP` 共享 `TechHospital` 来源并授予 `InfantryTechAccess`，`CAMACH` 授予 `MachineTechAccess`；步兵 50 帧回复 20、载具 75 帧回复 5 的脉冲只在有来源且未满血时生效，最后来源失去即撤销。`CAPOWR` 提供 200 电力并随易主/死亡/售出结算。见 `economy_support.rs` 的 `skirmish_pack_tech_services_share_hospital_access_and_grant_vehicle_shop` 与 `tech_services.rs` 的 `tech_hospital_pulse_heals_only_when_the_house_holds_access` | `CAOUTP` 单次可支付维修见 I33。`HoverMissile`、`CAAIRP`/`CAOILD` 完整地图实拍及中立设施视觉细节仍需补验 |
| A03、B05 | 弹道真实命中与终止复用统一扫掠和目标前态。纯 INI 见 `crates/engine-sim/tests/a03_b05_projectile_facts.rs`：瞬发、短程飞行和强攻指定格各只命中一次；目标销毁后 `ExpireOnTargetLoss` 走超时终止，默认策略保持固定落点且不命中复用槽位的新对象 | 全量弹道平台名录复验归 J37；A03 的观察权限由 D15 的 `observer_permissions_separate_sight_identity_auto_attack_and_tracking` 交叉覆盖 |
| A04 | 桥面与桥下为独立表面身份，直射按表面接触顺序选择命中对象。纯 INI 见 `crates/engine-sim/tests/a04_contact_order.rs`：坦克在桥面时命中坦克，移走后强攻同一点只保留空桥表面，不落到桥下船；`b2_surface_targets.rs` 继续覆盖禁用表面和伪造点拒绝 | 多格建筑、坡坎与墙角组合仍由碰撞测试组回归 |
| B06 | 散布复用确定性 `Eff_ChooseWeighted`/散布预算，瞬发走有效路径扫掠；既有 `projectile/tests/guidance.rs`、`pose_tests.rs` 与 `b2_surface_targets.rs` 覆盖固定种子、固定目标和表面身份。新增 `Bounce.Count/Restitution/Loss/MinSpeed` 弹道配置：扫掠命中后按接触轴法向反射、扣损耗、检查最低速度与剩余次数，沿法向微移消除同面零距离重复接触，总 `Lifetime` 到期仍终止；未声明 `Bounce.Count` 时保持原到达行为。纯 INI 见 `crates/engine-sim/tests/b06_bounce.rs`（反射与速度衰减、总寿命到期、零反弹/速度不足不反射、非法配置编译拒绝）；`decode` 覆盖 locomotor 扩展字段往返 | 坡面连续接触与角落多面组合尚未单独压测；原版 `Bouncy` 不直接映射到连续反弹 |
| D15 | `Eff_SetMapSight(Actor,true\|false)` 与 `Eff_SetMapShroud(Actor,0..64,true\|false)` 提供持久全图视野源及局部遮蔽源计数；`FogState` 按来源维护位掩码并进入哈希，实体移除/易主清理或转移来源，联盟掩码随所属关系生效。`rules/buildings.ini` 的 `GASPYSAT`/`GAGAP` 改为 15 帧源维护并保留探索位。纯 INI 见 `d15_visibility.rs` 五项（多来源重叠、撤销保留探索、区域压制与解除、联盟变更重算遮蔽、半径编译诊断、观察权限分离）及 `economy_support.rs` 的卫星/裂缝/断电交叉测试 | 多设施长时间规模回放待补 |
| C09 | 无外吊位宿主保留异主挂接资格，外吊位宿主可用 `Attachment.Foreign=yes` 放行异主子体；`Attachment.Exclusive=yes` 限制宿主仅一个挂点子体；挂接后子体保留所属、空间索引与受击资格，不能申请主动技能，宿主可移动并携带子体。宿主 `OnDeath` 通过 `Eff_VisitAttachments` 清除状态并 `Eff_DetachEntity` 弹出，无可用出口时随宿主销毁。纯 INI 见 `crates/engine-sim/tests/c09_parasite_relations.rs` 四项：独占拒绝、清除与重新挂接、宿主死亡弹出/槽位复用、无出口同亡与同帧双方死亡；`decode/tests.rs` 覆盖记录标签往返与伪造拒绝 | DRON 已在遭遇战接入，维修剔除和状态异常路径待补 |
| C10 | 水面舰船通过 `Surfaces=Water` 与 `SpeedByLand=Water(1)` 限定活动面；乌贼附着复用 C09 他方挂接与独占挂点，`OnPeriodicTick`/状态脉冲按舰船标签分表结算有机 20、非有机 10 的周期压碎。海豚声波以目标格 `SearchArea` 选择敌方 `Squid` 标签，同桶先清 `Grappling` 状态再 `Eff_DetachEntity`，友方与自身不命中；释出后恢复移动，宿主沉没走 `OnDeath` 弹出。纯 INI 见 `crates/engine-sim/tests/c10_naval_grapple.rs`（多目标同表面解缠、有机/非有机差异、友方不减缠、沉没弹出与重新移动） | SQD、DLPH 已接入，桥下分层音爆及沿途折射待补 |
| C11 | 瞬移运动器使用离散 `Mode=Teleport` 路线：可跨闭合地形，但目标格被占时不顶替原占用者，清空后整次落位在同一帧提交并推进 `teleport_seq`。纯 INI 见 `crates/engine-sim/tests/c11_teleport_landing.rs`，另有 `m10_3_a3_control.rs` 覆盖速度修饰、强制重定位授权与返回瞬移 | 实战抹除和牵引已完成[部分验证](#special-ops)，持续牵引和跨机制组合待验 |
| I34 | 对照 `src/scenario.cpp` 3440–3469、`src/building.cpp` 9388、`src/house.cpp` 856–861 及 `src/sidebar.cpp` 2180–2205。见[固定和加权预设](../manual/07-presets-cookbook.md#lab-grant)。出生效果只写设施标签，按当前持有者查询。同权多来源合并，收复不重抽。`secret_lab.rs` 与 `lab_production.rs` 验证初始场景顺序、同帧得失、代际复用、真实训练和最后来源失效撤单 | 未接 `EVA_SecretLabCaptured`。实验室替代常规准入分支，仍需适用工厂 |
| G25 | 对照 `src/unit.cpp` 2712–2715、`src/infantry.cpp` 3978–3995、`src/house.cpp` 7821–7833 及 `src/building.cpp` 3277、3988、4078。`NAINDP` 通过已落位 Active 标签与 `PowInt(0.75,OwnedCount)` 进入 `YRTrain` 的 `CostScale`，载具/舰船订单在开工锁价，变卖后恢复原价；`GAOREP` 每座已落位精炼器以 `HarvesterOreScale`/`HarvesterGemScale` 对实际交矿量按 1.25 倍确定性定点结算，矿石与宝石各自结转余数；`GASPYSAT` 受电时贡献持续地图视野并提供 `RadarReady`/手动停机。见 `economy_support.rs`、`rules/buildings.ini` 与 `yr-core/economy.ini` | GASPYSAT 持续全图可见、与 GAGAP 的重叠/撤销及断电重遮罩归 D15 联验；三路真实队列见 G25、J37 |
| G26、G28 | 对照 `src/unit.cpp` 806、842、870 行，`src/techno.cpp` 2574、8084 行及 `RepairRate`。防空履带车载五人，第六人被拒；天生恢复与精英恢复共用 14 帧一次的单一状态。见 `service_limits.rs` 和控制过载回归 | 外部维修与其他载具服务分开验收 |
| H29 | 对照 `src/techno.cpp` 2584–2605、`src/house.cpp` 8347–8369 及 `src/building.cpp` 215–229。`YAPOWR` 使用 `YRGarrisonPlant` 预设，按基础 150、每人 100（上限 5 人）与当前生命比例一起结算，满血满员 650，半血满员 325。占用通过容器进出事件复用 `OnEnterContainer`/`OnExitContainer`，易主与拆除沿用建筑供电总账。数值读取新增只读原语 `ContentsCount(选择器)`，可从容器读者、容量 UI、附着关系等独立复用。`NAPSIS`（及地图版）以 `OnPeriodicTick(15)`、`BuildingPlaced,Connected,HasPower` 与 `Eff_RevealArea(Self,15,15)` 持续探测 15 格内敌人，断电或售出后周期结束并退隐；见 `garrison_power.rs`、`value_expr.rs` 与 `economy_support.rs` | 被动范围探测已接入；伪装识别、雷达波纹/声音情报提示与连续帧实战仍需补验 |
| H32 | 对照 `src/techno.cpp` 8922–8991、`src/unit.cpp` 668、`src/building.cpp` 4649。`Cond_WeaponEngaged(角色)` 复用武器选择的同一有界候选扫描并忽略冷却，使瞄准、连射间隔和装填期间保持交战态。`YRGattlingMeter` 以纯 INI 预设提供普通 200/400/600、精英 100/200/300 的 RateUp=1/RateDown=50 计量与共享地/空冷却键；`YTNK` / `YAGGUN` 三档地空武器按原版面板伤害、射速、射程与弹头复位，断电、晋升与强制攻击排队路径已测。见 `gattling.rs`、`weapon_engagement.rs` 与 `yr-core/combat.ini` | CAOS、TELE、BRUTE、四种普通心控、三阵营超武、极限过载与 256 边界尚未合并联验 |

| C09、C10、G26 | `yr_core_equivalence/naval/grip.rs` 在三种输入下验证真实挂接、压碎、海豚解缠、普通和精英处决。对照 `src/parasite.cpp` 的 UpdateGrapple、UpdateSquid、ExitUnit 与 `src/wave.cpp`。抓取 30 帧，挤压每 40 帧，普通 25% 和精英 50% 触发处决。99 是武器间隔，主动解缠后恢复 297 帧。精英基础 40 仍受包内军衔倍率影响 | `newly_opened_boarders_and_rescuer_use_their_own_factory_and_charge_once` 另验生产资格、扣费和出口介质。未覆盖同一局连续从出厂到交战，沿途声波和维修剔除待补 |
| C12、H30 | 对照 `src/infantry.cpp`、`src/building.cpp` 的破坏与步兵出厂分支。延时爆破共用状态。克隆按成功出厂事件遍历所属设施，以目标附近合法位置产生同模板副本。三路用例 `vat_copies_only_released_infantry_at_the_installed_house_site` 核对待放、出厂、变卖和无递归 | `delayed_demolition_survives_planter_loss_and_does_not_follow_a_reused_slot` 验证安放者离场、27 帧引爆和目标重建隔离。变形和召唤不产生出厂通知 |
| G27（部分） | 原版 `src/infantry.cpp` 2245–2247、`src/display.cpp`、`src/mouse.cpp` 179、594，`DefuseKit`、`BombDisarm` 及词典。对照 VERA `src/app/input/context_order/queue.rs`、`src/app/input/cursor.rs` 和 `src/render/cursor_atlas.rs`。工程师先判拆弹再判维修，驾驶员扩展保留该顺序。鼠标表 369 起的 15 帧速率为零，实战只取首帧。三路 `each_army_trains_an_engineer_and_disarms_a_live_charge_before_detonation` 分三阵营建电厂与兵营、实付 500、实弹打伤电厂、绑弹拆弹，检验工程师生还、上下文恢复维修及过期无伤害 | 拆弹当前仅接受本人所属的其他对象。未声称自动警戒拆弹、敌方炸弹可见权限或逐帧射击音画完整。CLEG 见下方特种作战。BORIS 的双来源恢复与空袭画面见 G27、J39 |
| I35、I36 | 对照 `src/building.cpp` 8574–8650、`src/infantry.cpp` 和原版 Spyable、渗透停电及窃取比例。三路 `support/intelligence.rs` 覆盖两座独立设施只重置目标、断电保持、1000 帧电网中断、奇数现金折半、三种科技常驻授权、三种产物实际出厂与新兵训练资格。`commando_approaches_a_building_and_demolishes_without_a_charge` 验证超时空突击队瞬移后立即拆楼，`timed_charge_detonates_once_on_a_non_demo_target` 逐一验证 IVAN 和 CIVAN 单次引爆 | 间谍伪装、仓储扩展的库存份额、瞬移恢复和连续帧反馈待补 |

**原版与扩展的边界**　原版 `rulesmd.ini` 中 `[Grenade]` 引用 `[Lobbed]`，未找到装备这把武器的实战单位。`src/bullettype.cpp` 读入 `Bouncy`，但 `src/bullet.cpp` 接触分支只在无 Payback 时变换速度，并在接触时置强制引爆。Electricbounce 使用 ShrapnelWeapon 和数量 2。遭遇战不启用多次弹跳。Atomic 的 `Bounce.*` 是可选运动参数，次数为零时不编码系数。反弹本身未引起基线刷新。随后技能编码变化的首差另见 J38。

未列项沿用本页验收条件，不能据此认定已交付。

<a id="special-ops"></a>

### 特种作战阶段复核

依据 `ra2-decomp` 的 `src/techno.cpp`、`src/temporal.cpp`、`src/teleport.cpp`、原版武器与全局词典、`rulesmd.ini`、`artmd.ini` 和 `soundmd.ini`。显示参考 `src/app/presentation/fire_effects.rs`、`src/app/presentation/instances/building_warp_draw_tests.rs`。以下测试位于 [nations.rs](../../crates/engine-client/tests/yr_core_equivalence/nations.rs)。前三项分别在明文、挂载预设和运行规则包上执行相同断言，没有在这些用例中逐帧互比哈希。

| 专题 | 已观察到的行为 | 仍需验证或完善 |
|---|---|---|
| 混乱 | `techno.cpp` 4934–4953、`PsychGasCreate`。超出控制资格的目标不转交所有权。`chaos_pulse_changes_automatic_acquisition_without_transferring_control` 验证付款出厂、免疫、己方排除、同阵营攻击与车辆 300 帧、步兵 600 帧的到期边界 | 二次喷放、强攻中断、心控并存与高密度索敌成本 |
| 抹除 | `temporal.cpp` 159、223、263、384–450。`temporal_contributors_stack_and_only_the_last_departure_releases_the_target` 观察 2 名普通射手每帧合计 16，撤掉 1 人后为 8，最后一人撤离后进度归零。再次施放达到最大生命 ×10 时移除 | 依赖 2 帧刷新状态，冷却 1 帧表示持续施法采样。缺完整动作冻结、工厂接触保护、精英和中断边界实测 |
| 磁力 | `techno.cpp` 9867–9946、`LocomotorBeam`、`MagneShakeWH`。`magnetic_orders_require_a_command_and_move_an_actual_hull` 使用己方强攻，测抬升、发射者离场后的拉近与回落，再测对建造厂的 80 点伤害 | 目前为一次带负径向分量的冲量。持续锁定、悬停、跨水陆跌落及二次伤害未完成。友军静置不构成敌方被动索敌的反例 |
| 生产 | `advanced_orders_follow_actual_factory_and_live_prerequisites` 验证缺少前置时没有扣款和订单，拥有前置后出厂、出售探测器后再次拒绝下单。测试方保留工厂要求 | 未做真人流程与逐帧音画确认 |

**五维自审**

1. **维护性与确定性**　沿用已有状态存储、武器采集、计数器和冲量推进。新策略在现有状态策略字节中占独立位，未知位拒绝读取。新增的友军候选检查会查阅射手活动状态，密集战斗性能未测。
2. **项目初心**　按状态改变隐式敌我筛选，显式关系和可见性仍由原有过滤链决定。模板、时长、强度和素材由包声明，仿真没有按这三个注册名分支。
3. **原版行为**　按 `src/factory.cpp` 201–209 和 `src/techno.cpp` 的生产倍率复核工时。修正 GAOREP、NAINDP 为 1566 帧，GASPYSAT 为 918 帧，CAOS 计入 1.1 倍后为 648 帧。分段牵引与持续抹除的差异保留在上表。
4. **历史清理**　移除退役预览卡、两份预览清单及仅由它们引用的前置条件。战略房间开关归入公共前置。未保留未接入的空袭接口。
5. **操作与封装**　沿用已有车辆、步兵、工厂放行和图层预设。实战卡和战术名称已绑定。真实音画、同帧高频播放及施法中断手感待验。

<a id="closeout"></a>
### 分项交接记录

以下按 40 个工作项列出可复查的最小证据。表内的文件或测试名可在本仓库搜索。三路特指明文规则、挂载 YR-Core 预设包、直接加载运行规则包。只有显式互比的用例才声明逐帧等价。前文保留各专题的差异与未验组合。

| 项目 | 观察与边界 | 复查入口 |
|---|---|---|
| A01 起点 | main 的 a10109c4 加接手时的在制变更，保留原现场和旧录像 | `git diff --check HEAD` |
| A02 名录 | 普通生产 126 项，另核附属形态。名录不等于全功能可用 | `roster_matches_compiled_producers_and_sidebar_actions` |
| A03 命中前态 | 瞬发、飞行和强制攻击同格只命中一次 | `instant_projectile_and_forced_cell_all_hit_the_same_target_once` |
| A04 接触层 | 清空桥面后不穿透误中桥下船 | `emptied_bridge_deck_never_falls_through_to_a_boat_below` |
| B05 目标丢失 | 终止或保留固定落点，代际复用不重锁 | `target_loss_expires_or_freezes_without_hitting_a_reused_slot` |
| B06 反弹 | 次数、能量和寿命配置仅作扩展，默认实战关闭 | `b06_bounce.rs` |
| B07 分裂准入 | 空地和建筑分别显式选择，实战遵循命中资格 | `distribution_opt_in_empty_cell_and_building_are_independent` |
| B08 分裂结算 | 等级、目标不足补发与单次武器提交 | `distribution_matches_rank_and_reuses_one_weapon_commit` |
| C09 异主附着 | 独占挂点、目标失效与弹出。维修清除另验 | `c09_parasite_relations.rs` |
| C10 海战解缠 | 跟随所属舰体，声波解除附着 | `attachment_weapons_follow_only_the_bound_hull_and_sonar_releases_it` |
| C11 持续交战 | 抹除贡献与中断、磁力手动牵引。完整冻结仍缺 | `nations.rs` |
| C12 狂暴与爆破 | 转移索敌不转所有权。爆破、拆弹分开验证 | `chaos_pulse_changes_automatic_acquisition_without_transferring_control` |
| D13 房间输入 | 房间科技与收车资格传入三条路径 | `room_technology_and_repacking_apply_on_all_inputs` |
| D14 设施与力场 | 中心距离、关系、供电与所属方计时 | `laboratory_force_shield_observes_centers_relations_and_independent_house_timer` |
| D15 探索与视野 | 停电后渗透只清除未被观察的记忆 | `radar_infiltration_only_clears_unobserved_memory_after_satellite_power_loss` |
| D16 情报反馈 | 探测与战略权限分离。间谍、幻影、军犬伪装链未开放 | `sensor_reveals_only_exploration_without_power_or_strategic_permission` |
| E17 生产资格 | 国家、占领工厂及全科技测试方共用准入 | `national_orders_share_one_admission_with_captured_factories_and_the_test_side` |
| E18 换厂 | 四个工厂竞争同一已付款出口，不能多次放行 | `four_contenders_cannot_duplicate_a_paid_release` |
| E19 授权 | 最后来源撤销。固定奖励、加权池及永久科技分开测试 | `skirmish_pack_secret_lab_multi_source_and_distinct_rewards_revoke_independently` |
| E20 生产限额 | 累计名额只计成功生产，未提交订单不消耗历史配额 | `cumulative_limit_only_spends_on_committed_production` |
| F21 开工锁价 | 首个正工作量锁定各费用项，缺钱不改变锁定结果 | `each_order_freezes_all_lines_at_first_positive_work_even_without_cash` |
| F22 工时与退款 | 同线已落位活跃厂参与，已付部分按原账退款 | `opening_price.rs` |
| F23 成交转账 | 同受益方、同渠道只对成交量结转余数 | `transfer_carries_only_completed_units_by_owner_and_channel` |
| F24 成功放行 | 克隆仅消费真实放行，直接生成不递归 | `vat_copies_only_released_infantry_at_the_installed_house_site` |
| G25 经济设施 | 真实队列生产工业、精炼、卫星和间谍，卫星落位后检查远格 | `economy_and_spy_entries_produce_from_real_queues_and_activate_satellite` |
| G26 舰船及服务 | 检查生产工厂、出口与单次计费，作战另见 C10 | `newly_opened_boarders_and_rescuer_use_their_own_factory_and_charge_once` |
| G27 支援任务 | 普通两机、精英四机，独立恢复 100 / 50 帧，失去指定目标不换靶 | `boris_multi_source_strike_recharges_only_for_its_own_lost_team` |
| G28 盟苏入口 | 三方真实工程师出厂后拆弹，保留上下文优先级 | `each_army_trains_an_engineer_and_disarms_a_live_charge_before_detonation` |
| H29 发电与探测 | 驻军增容与生命比例结算，探测设施断电分测 | `garrison_power.rs` |
| H30 克隆与回收 | 真实出厂派生，按入厂时倍率结算。跨心控组合未穷举 | `grinder_prices_follow_the_product_scale_only_at_intake` |
| H31 资金吸取 | 离开后停止，仅转移真实资金 | `drain_contact_stops_after_disengagement_and_transfers_only_real_cash` |
| H32 分档武器 | 地空、晋升上限、停火衰减与断电 | `gattling.rs` |
| I33 中立服务 | 前哨站每脉冲只修一辆可支付载具，医院与机修分测 | `captured_outpost_repairs_one_affordable_vehicle_per_pulse` |
| I34 秘密实验室 | 随机与固定按设施归属，三路逐帧验证生产与撤单。占领语音未接 | `secret_lab_grant_cross_production_and_abandon_match_on_three_paths` |
| I35 渗透 | 只复位目标设施，断电约束保留 | `infiltration_resets_only_the_chosen_silo_and_respects_shutdown` |
| I36 被盗科技 | 按渗透来源开放真实订单，只训练放行产物 | `infiltration_authorizes_real_barracks_orders_and_trains_only_released_products` |
| J37 集成 | 核对十四项及实战名录，真实下单与直接布置分列。未穷举所有国家组合 | `econ_entry.rs` |
| J38 确定性 | 三路输入及回放差分。无版本兼容分支，远端规模待验 | `yr_core_skirmish_three_independent_inputs_match_frame_by_frame` |
| J39 画面与性能 | 两组本地连帧，七组小场景采样。未覆盖全套同机退化对照 | `lab_airstrike.rs` |
| J40 交接 | 五维自审与文档门禁，真人和远端独立保留 | `check-docs.ps1` |

#### J38 本地门禁与回放复核

本地 `main` 的 `a10109c4` 加工作区改动，`test.ps1 -Tier ci,gpu,retail -IncludeFont` 整轮退出码 0。普通测试 3,430 项、GPU 60 项、字体 1 项、零售 84 项，共 3,575 项通过。普通阶段列出的 146 个忽略用例中，145 个按上述专项另跑，剩余 1 个属远端 scale。`yr_core_equivalence` 常规 144 项，另 1 项以零售档执行，均已计入总数。Release 窗口客户端和仅 app 的无头程序构建通过，文档、依赖、许可、隔离、格式与严格 Clippy 通过。变更范围内 201 个新增或修改的 Rust 文件检查了版权、许可与行数，上限实测 796 行。没有触发远端工作流、安装到 CnCNet 或进行真人手测。

无头录制后复验沙盒 10 帧（末帧 `1e42a1c9e98750e9`）、移动与战斗各 500 帧。下述数字只涵盖本轮本地输出。远端固定规模摘要沿用旧记录，需另行重算和核对，不能直接作为本轮通过证据。

`AbilityDef` 的 `AbandonWhen` 即使缺省也写入选项标记，影响规则指纹。`engine-sim/src/core/hash.rs` 在状态哈希开头写入仿真规则指纹。两栖综合用例的旧程序与当前程序仅临时排除该字段编码的诊断构建，产生的 600 帧录像逐字节一致。恢复该字段后，地图、初始状态输入及命令字节相同，文件差异仅在规则指纹和逐帧哈希区。首帧 `c755a85353e4bc56` → `244857f0daba26af`，600 帧折叠摘要 `ddc3ad08af35590c` → `d1a0a704a2ec88ac`。同一场景保留抵达、击杀、地形碰撞、两方交货与回放逐帧断言。诊断构建的改动已撤回。

两份黄金夹具相对本轮起点各 500 个状态哈希变化，保留原场景和篡改第 200 帧指令的负例。两栖对照验证的是该场景的字段影响，不将该对照外推成全部场景的跨版本行为证明。

| 场景 | 首帧 | 末帧 |
|---|---|---|
| `movement-lifecycle` | `23c2108aa4e6f64d` → `3747f6aa42271e87` | `c35e51bd4d204445` → `4f569db827af42ef` |
| `combat` | `e4b503f664b66e15` → `2af394d07ad9f1c9` | `2f2c11dfa89c164b` → `1cc22281f0f3d31f` |

#### J39 实拍与本机采样

使用统一战区遭遇战包与 The Alamo 零售地图，在普通玩家授权视图采集。画面序号从零开始，PNG 每逻辑帧一张，GIF 延时按 70、60、70 毫秒循环。录像以外的测试布场只用于控制场景。连续画面证明可见变化，经济读数以仿真断言为准。

- `retail_secret_lab_capture_grant_and_loss_capture_frames` 实拍 000–125。先从实际池选中一次狙击手授权，再让工程师接近。082 所有权变化后准入生效，094 下单，114 由夹具移除实验室。比较撤单前后余额并复查准入。移除不等同于战斗摧毁，侧栏显隐有独立测试。
- `retail_boris_airstrike_sortie_frames` 仿真 623 步。007 已有双机，连续取 470–622 共 153 帧，518 首次投射，621 最后有机，622 离场。分别去掉单架飞机主体重绘，像素发生变化才计为入镜，单有阴影不算。双来源恢复另由 `field_ops.rs` 验证。
- `scripts/check-yr-roster.py` 对照原始 INI 检查 126 项直产费用和工时、24 个关联形态、219 个建筑的深度字段（10 项偏移），以及 143 个动画、16 个地基、12 个门层、8 个体素与 8 个组合层。九组差异涉及 CAAIRP、CASLAB、YAPSYT、NAIRON、GACSPH、YAGNTC、YAPPET、GAWEAT、NAMISL。脚本补识别 SuperAnim 与包内图层校准分别处理。组合层只查相对顺序，不能据此推断每个自然场景的遮挡。

本机 Debug，设置 `VERA_TEST_STEP_PROFILE=1`，逐个启动 `yr_core_equivalence` 测试进程，单线程、单过滤词、`--nocapture`，同输入三轮。对照用例中的 `Match::step` 只计第一路，`skirmish::tick` 统计通过它推进的全部步。只包围 `step_observed`，不含哈希比较、场景装配、GPU 或网络。计时步数不等于单场游戏时长。P95 按升序第 ⌈0.95n⌉ 项。工作峰值是武器预算使用量，关联为 `owner_link_count` 总和峰值。内存是整个测试进程每 50 ms 读取的峰值工作集，取三轮最大观测值。

| 场景 | 计时步数 | P95 三轮（µs） | 中位数（µs） | 候选累计 / 工作峰值 | 实体 / 关联峰值 | 进程峰值 MiB |
|---|---:|---:|---:|---:|---:|---:|
| 武器分裂 | 19 | 1934.6 / 1202.3 / 1740.2 | 1740.2 | 47 / 175 | 7 / 0 | 33.7 |
| 舰体附着 | 1155 | 30.8 / 33.6 / 29.6 | 30.8 | 396 / 104 | 3 / 0 | 33.3 |
| 卫星遮蔽 | 468 | 36.4 / 33.1 / 36.8 | 36.4 | 0 / 0 | 4 / 0 | 33.3 |
| 换厂争用 | 608 | 229.6 / 243.5 / 270.3 | 243.5 | 13 / 562 | 9 / 2 | 33.4 |
| 前哨维修 | 222 | 92.9 / 88.5 / 139.5 | 92.9 | 222 / 178 | 5 / 0 | 33.3 |
| 资金吸取 | 402 | 195.8 / 176.1 / 130.5 | 176.1 | 0 / 116 | 5 / 0 | 33.4 |
| 米格出击 | 1575 | 600.7 / 559.7 / 584.7 | 584.7 | 0 / 93 | 8 / 0 | 33.3 |

三轮的逻辑计数相同，观察到的诊断数峰值和并行武器选择批次均为零。短分裂用例的 P95 即最大样本。首轮与构建并行时空袭曾达 52.045 ms，整组结束后避开构建重测，表中只列串行重测值。没有等价旧构建的同机性能对照，不能判定 5% 门槛。派生深度峰值、局部重算量、GPU 批次及远端 20,000 实体负载未由该探针测量。

单独的离屏门禁 `gpu_twenty_thousand_visible_entities_with_fog_gpu_profile` 在 Intel Arc 140T、Vulkan、1920×1080、缩放 1 下取 60 个样本。18,000 个不透明精灵和 2,000 个透明精灵，省略 0，地形、不透明和透明各一次绘制。稳定帧 P95 为 20.861 ms，改变一格迷雾并上传完整雾纹理后为 22.901 ms。计时到提交完成，排除场景构造和读回。非排他对象共享部分锚点，不能据此推断实战帧率或 32 玩家仿真负载。

#### J40 五维自审

1. **可维护性与确定性**　撤权先完成全部条件求值再按队列顺序退款。复用订单、计费与出口会话，不复制退款账本。修复已付待出口漏撤，保留撤单前失败和修后通过的同一用例。检查成本随活跃队列中的订单数增长，条件预算按单独立，规模开销留待远端验证。
2. **项目初心**　`AbandonWhen` 使用已有条件求值器，`Eff_LinkEntities` 使用原有 DataLink 的正反向索引和代际失效策略。派遣来源由出生事件传递，模板、奖励池和恢复时长归 INI。客户端不参与授权和付款。
3. **原版行为**　以原版授予资格、失去资格后的退款、机队离场和恢复为可观察结果。地图布场、工程师占领、实际队列和授权视图分开核验。实拍中有瞬时橙色菱形，尚未确认与原版的画面差异，保留原始帧复查。
4. **历史包袱**　设施标签是随机结果的唯一记录，取消旧的房主抽奖中转状态。实验室与永久渗透授权分离。无旧编码读取路径，历史验收记录只说明当时基线。
5. **UX 与封装**　固定、加权预设的两份 INI 原稿供回归和手册共用。侧栏按持有来源显示，正常国家资格不被误撤。伪装与反伪装链、占领实验室专属语音不列为已交付。
