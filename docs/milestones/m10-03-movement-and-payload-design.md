# M10-3 · 运动、载荷与跨层战斗设计判据

[文档目录](../README.md) · [路线图](../roadmap.md#m10) · [实战参数对照](../reference/skirmish-parameters.md#m10-3-ab) · [技能与空援验收](m10-ability-acceptance.md) · [组合验收](#acceptance)

本页保留从 `d7d5a5e8` 起的设计判据与边界样本。A–D 的实施证据分别见下表。[E 空中支援](#support)已由后续泛技能化专题承接，F 的综合检查分散在各次记录中。下文的测试预期不能直接当成实测结果。

| 批次 | 判据 | 实现证据 |
|---|---|---|
| A 运动器 | 接口迁移与参数校准独立比较 | [轨迹与换算](../reference/skirmish-parameters.md#m10-3-ab) · [字段](../reference/native-fields.md#locomotor) |
| B 表面 | B1–B4 拾取、瞄准、阻挡和伤害各自有层面身份 | [接触与命中](../reference/skirmish-parameters.md#m10-3-ab) · [后续碰撞](m10-04-11-combat-and-production-audit.md#evidence) |
| C 起降与载荷 | C1–C4 原句柄变形、双载、嵌套射击、损失与晋升 | [部署](../reference/skirmish-parameters.md#m10-3-c1) · [吊运](../reference/skirmish-parameters.md#m10-3-c2) · [借射](../reference/skirmish-parameters.md#m10-3-c3) · [归因](../reference/skirmish-parameters.md#m10-3-c4) |
| D 舰载与潜艇 | D1–D4 飞行、武器、机位、探测各自有唯一来源 | [舰机与潜艇](../reference/skirmish-parameters.md#m10-3-d) · [缺位补机](m10-ability-acceptance.md#机位补充与空位仲裁) |
| E 侦察与伞降 | 从获得资格到撤离或被击落 | [三项空援](m10-ability-acceptance.md#air-support) |
| F 联合复验 | 真实包与独立夹具分验 | [C/D 复核](../reference/skirmish-parameters.md#m10-3-cd-check) · [技能专题联验](m10-ability-design.md#regression) |

原版行为依据 [ra2-decomp 固定提交](https://github.com/gibbo101/ra2-decomp/tree/f5139fafbe6f56c69b475d41bef7ea81e6b7652d)，C++ 路径相对其根目录。原版 INI、词典与只读素材核对数值、注册名和美术。局内画面另按表现合同核对。`engine-sim` 路径相对 [src](../../crates/engine-sim/src/)，测试相对 crate 根目录。下文的包指[统一战区遭遇战包](../../crates/engine-client/scenarios/skirmish-pack/README.md)。

## A · 运动参数与单次步进

[运动手册](../manual/03-movement-and-pathfinding.md)与[原生字段清单](../reference/native-fields.md#locomotor)说明当前接口。对照起点见 [M10-2](m10-02-economy-and-garrisons-acceptance.md)。本节的轨迹 A/B/C 指旧参数、仅换接口、再校速三组输入，与本文件的依赖批次分开。

字段声明以 [Schema 运动器编译](../../crates/engine-schema/src/rule_compiler/compile/locomotor.rs)为准。步进见 [vector_motion](../../crates/engine-sim/src/motion/vector_motion.rs)，原版单位换算见 [YR-Core](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)。

- 仅换接口时，HTNK 的 `Drive.Speed=6` 仍为 0.09375 格/帧，原 StrikeFlight 的 14 和 1.4 对应 0.21875 与 0.021875。校速后的 HTNK 见下表。
- `Drive.TurnRate=5` 与 `Hover.TurnRate=5` 对应 5/256 圈，角步长 1280。原 `rules/air.ini` 为 3/256，`rules/passengers.ini` 为 60/256。`Guided.TurnRate=0.125` 是转向增益，换成 45 度会改变轨迹。
- 地面换段、飞行任务交接和弹道推进都以一帧一次积分为界。主动与返厂传送在零速时等待，极小正倍率仍须完整交接泊位和表面。运动体与弹体共用 65536 次工作量，持续满载下两者都应有进展，暂停步不增加年龄。

| 来源 | ra2-decomp 定位 | 可验事实 |
|---|---|---|
| 地面与步行 | `src/techtype.cpp:614–620,842–844`、`src/techno.cpp:9454–9460`、`src/foot.cpp:2680–2690`、`src/drive.cpp:601–640`、`src/walk.cpp:447–454` | 基础值为 0–100 限幅后乘 256 整除 100，封顶 255。HTNK 由原 Atomic 的 24 校为 15 leptons/帧。单测基础值与全程到达时间分开 |
| 传送 | `src/teleport.cpp:126–189,263–349,395–445` | 选点、清场、移动分开。普通计时因子 48、下限 16，采集者有零计时路径。用预设配置差异 |
| 悬浮 | `src/hover.cpp:88–127,193–298` | 地面通行与高度回复分离。核对 HoverHeight 120、HoverDampen 40%、HoverBob .04，验证断电下沉、复电、坡面与稳定高度。纯装饰起伏不改占格 |
| 固定翼与 Jumpjet | `src/fly.cpp:615–629,660–789,1162–1165`、`src/jumpjet.cpp:88–98,829–940` | 固定翼有速度比例变化。HIND/SCHP 的巡航输入 40/30，爬升 50/10、转向 12/6、高度 500。核对障碍前瞻、桥高、转弯和下降。不能套普通 Speed 15/12 |
| 武器与火箭 | `src/weapon.cpp:176–179,386–393`、`src/ccini.cpp:209–215`、`src/combat.cpp:673–675`、`src/rocket.cpp:148–247` | 区分固定速度、按距离及重力求速、各段推力。对照首帧、最高点、俯冲、拦截及命中帧 |

## B · 跨层接触与结算

| 反例 | 判据 | 源码 |
|---|---|---|
| B1 满桥、桥下空位 | 下降依次查真实支承、通行、占位。上层满也不能穿桥，原在桥下的对象不会上吸。断桥后重查支承，指定失效面不可替换。抢末位仅一人成功 | `src/jumpjet.cpp:581–626,895–914`、`src/aircraft.cpp:1011–1029` |
| B2 Ctrl 强攻 | 可见可拾取的实体优先，透明像素继续穿查，无实体才用最前可见面及实际 XY。断桥使未发射的指定命令失效，同帧修复不复活。已发弹体继续飞，回放消费原命令 | `src/techno.cpp:3810–3812`、`src/cell.cpp:4002–4019` |
| B3 穿面与同帧终止 | 双向扫描取最早接触，区分触碰与从面上离开，桥下平行鱼雷可过。接触、到达、超时或失效合计至多终止一次。预算耗尽保留前态，同桶关桥和预约结果与事件名无关 | `src/bullet.cpp:208–235,446–456,493–506`、`src/missile.cpp:51–112`、`src/rocket.cpp:101–119`、`src/map.cpp:10538–10590` |
| B4 接缝溅射 | 原版爆点恰在高度中点选下层。Atomic 保存实际接触面，延迟效果不从移动后的目标倒推。相邻共享边等高、连接启用且零延时才跨面 | `src/combat.cpp:148–215,277–288`、`include/cell.h:257` |

`examples/crossings.amap` 的 (18,12) 桥面和 (19,12) 岸路共享高度 4，互爆可伤对侧。断口、独立平行桥、隧道、同 XY 桥下和绕远相连的岸路均隔离。先按面过滤再截取 MaxTargets，多格目标只计一次。

## C · 原句柄部署、双载和归因

**C1 SCHP**。`src/unit.cpp:1519–1584,2636–2639,5421–5427,5467–5469`、`src/jumpjet.cpp:163–191,207–212,581–665`、`src/techno.cpp:3142–3148`。请求方向 2，触地占位后展开，收起后复飞，过渡期禁射。原句柄保留生命、军衔和归属。反向播放 SCHPDEPL 时沿用影帧、Rate 100，炮口 (0,0,50)/(200,0,250)，音效 SeigeChopperDeploy、SeigeChopperAttackDeployed。空中普通/精英为 35 SA、40 SSA，射程 6、ROF 40。地面 160mm/160mmE 为 90、射程 12、ROF 100、SCHOPWH、抛物线，精英两发。

**C2 HIND**。`src/airctype.cpp:171`、`src/aircraft.cpp:1007–1174,1515–1522`、`src/unit.cpp:762–778`。原版禁造，苏军四国双载为扩展。内舱 10 人、单体尺寸 ≤2，另可吊一辆载人的 FV/BFRT，装载顺序不限。两条父边均须有效，拒绝重复父级、过深和环。点自身先放车再卸步兵，车无落点则两类都留，步兵落点不足则余员留舱。延迟卸货只对原装载关系生效。

**C3 嵌套射击**。`src/techno.cpp:590–630,1524,3180–3189,3847–3848,10009–10030`、`src/infantry.cpp:4070–4078`。直接载车 FireFromHost 与所有外层载位同时允许，才可从直接载车射击孔发射。母机机炮独立。内舱、外吊车体及 IFV 换装炮不会自动获得射击权。射手、直接宿主、命令所有者、观察对象分开记录。按母机姿态、挂点、车体和五个 AlternateFLH 合成真实三维炮口，闪光消费实际发射点。射程 +2 和伤害 ×1.2 各只应用一次。轮射时钟归直接载车，费用、冷却归射手。同玩家仅继承母机明确指定的合法命令。脱挂重挂、易主、换孔后重新验权，失效射击不扣费、不轮换、不撤母机命令。

**C4 归因**。`src/techno.cpp:5159–5192,6605–6615`、`src/bullet.cpp:700–709,1015–1019`、`src/rocket.cpp:350–372`。按最终救援后的实际敌方损失逐个计奖。满载母机 1 + 内舱 10 + 外吊 BFRT 1 + 车内 5 共 17 份造价，已放车时 11 份。可晋升的直接载车优先，其次为合格射手，不可训练的导弹子机再查有效平台。

造价 50 的射手发射飞行 4 帧的旧弹，目标价值 200。命中按射手当前归属判断敌我，敌对加 200，友军加 0。死亡或复用槽位不向新实体发奖。直击与合法溅射均保留发射时火力，基础 20、发射时双倍，命中前增益消失仍应造成 40。强加 `Source=Source` 会重读火力并在射手死亡时丢失伤害。

## D · 舰载机、反潜与分段导弹

### D1 扫射

`src/aircraft.cpp:523–526,836–854,1594–1658,1683–1730,1808–1938,2178–2186,2954–2970`。原版从主弹体推扫射并有延迟扣弹。Atomic 以显式攻击航路与实际成功发射为准。HORNET/ASW 的速度字段 12、弹药 1、ROF 3、射程 5/3。末次投放后的调度等待按 (射程格数 + 4) × 256 整除 30，分别推得 76 和 59 帧。该量不等于回舰时长。

完整扫射给五次投放机会，首枚成功提交时库存 1→0。此前取消、失效或预算失败均保留 1 枚。此后首发被拦或目标消失不退款。库存 0 不单独中断已付款操作。ORCA/BEAG 与普通连发保持逐发费用。

### D2 回收、换主与公平性

`src/techno.cpp:3194–3200,3757–3769,4754–4817`、`src/spawnmanager.cpp:139–165,171–252,281–343,347–405`、`src/kamikaze.cpp:59–97`。原版调度间隔 10 帧，放行间隔由平台 MissileSpawn 分 9/20，普通平台为 20。CARRIER 三架 HORNET、DEST 一架 ASW，其他槽重建时仍可放行。原机入库离图，维护 150 帧回满生命和弹药并保留军衔。[后续服务槽重构](m10-ability-acceptance.md#机位补充与空位仲裁)将战损等待拆为 `Service.VacancyDelay` 和 `TriggerMode=Vacancy` 技能，付费与工位按配置独立控制。这里的 600/400 帧仍指战损等待。

- 第 1000 帧航母换主，一槽在库、一槽在外、第三槽原定 1100 补机。前两槽最早 1600，第三槽仍 1100。1050 再换主或同帧换回不重置重建计时。驱逐舰对应 1400。普通在外机坠毁，独立导弹继续飞行。
- `tests/production/production_reward.rs` 的饥饿反例中，前 17 厂各有 4095 真条件和一个不满足条件，末厂费用 10、初值 10000、工时 500。不入账时第 2 帧下单，旧基线第 2–300 帧各入账 1 时末厂始终空闲。重复唤醒合并，未检查后缀优先于前缀复查。

### D3 探测与失锁

`src/techno.cpp:457–533,1506–1514,1609–1631,2919–2933,3218–3233,5341–5350,6493–6504`、`src/foot.cpp:1669–1702,3798–3857`、`src/bullet.cpp:398–415,689–708`。观察、新命令、武器资格、在途续追分别判权。原版范围探测用平方距离严格小于半径平方。

| 对象 | 订单与搜索 | 验收 |
|---|---|---|
| CARRIER | 发令射程 25，禁止原版所禁的自主获敌 | 合法命令出动三机。无人下令不自行发起扫射 |
| DEST | 对水下目标选 ASWLauncher。原版 Range=-2 在该发令判断没有距离上限 | 友军授权的远目标可以出动，舰体不因投弹射程追近，全图主动索敌禁止。ASW 仍要进 3 格投弹。对合法水面/地面目标保留 155mm |
| SUB/BSUB | 视野 4/8，传感器 7/8，DEST 为 7/8 | 区分水、滩、桥面与空中目标。两艇鱼雷都不主动显形。SUB 普通/精英 1/2 发，BSUB 2/4 发。两者普通弹速字段均为 25、精英 18，射程 7、ROF 120 |

发射时所属方当前仍获准探测即可续追，下潜或仅失去普通视野不自动失锁。实际失探时清除实体关联，冻结上一次获准的定点位置、高度与散布。禁止读取失探帧新坐标、自动重锁或按旧句柄直接命中。真实路径碰撞和合法溅射仍有效。查询超预算只延期。测两局失探后潜艇向不同方向转弯，排除真实碰撞前，鱼雷轨迹与原观察者的可见反馈应相同。续追权不授予雷达、音画或新攻击权。

### D4 雷鸣双槽

`src/spawnmanager.cpp:242–258,368–395,474–483`、`src/rocket.cpp:148–247,350–396`、`src/unit.cpp:649–653`。BSUB 对陆 8–20 格，一次齐射至多两枚。CMISL 各等待 20 帧，再按每帧 1 lepton 抬升 100 帧。每枚实际离架的提交帧 R 才解除平台依赖，所属槽最早 R+80 可用。原版整组齐备后的 DMISL 20+60 帧和无畏放行间隔不参与这项计时。

两枚分别在 100、120 帧离架，179、180、199、200 帧可用槽数依次为 0、1、1、2。首槽在 180 帧复用不影响第二槽。第二枚延至 123 帧离架，仅第二槽顺延到 203。中途失主，已离架弹体独立飞行，未离架弹体失效，原槽的新代际不继承补弹。

<a id="support"></a>

## E · 三种空中支援

本节为选点与投放判据。[实际授权和出动结果](m10-ability-acceptance.md#air-support)在后续技能专题核对。测试组使用真实 [support.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/support.ini)。

| 原版来源 | 授权与任务 | 必测 |
|---|---|---|
| AMRADR → AmericanParaDropSpecial | 美国伞兵，8 名 GI | 与中立机场伞兵可同时充能 |
| NARADR → SpyPlaneSpecial | 苏军侦察机 SPYP | 无地面落点也可侦察 |
| CAAIRP → ParaDropSpecial | 占领后按获得方派盟军 6 GI、苏军 9 E2、尤里 6 INIT | 换主后资格重算，已出动编队不跟随易主 |

- **授权**。`src/house.cpp:427–428,7395–7525`、`src/super.cpp:170–217,249–297`、`src/suprtype.cpp:220,252–254`、`rulesmd.ini:241–251,30952–30980,30999–31013`。E1 对应 GI。[YRFacilityGrant](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/support.ini) 按所属方合并来源，每项 4 分钟即 3600 帧，低电不停，无全局倒计时。最后来源失效撤销待选与就绪权。
- **选点**。`src/super.cpp:782–787,834–839`。只按己方已知地形和公开通行资格判断。附近全为已知无效地形才拒绝，保留充能并提示“附近没有可供伞兵降落的地形”。未知候选仍可选，预算不足只延期。相同探索记录改变隐藏占格或未知桥况，不应改变光标、提示和消费。
- **整队出动**。`src/super.cpp:777–872`、`src/reinf.cpp:478–525,588–621`。`cell-placement-ability-diagnostic.ini` 的普通放置请求两次、MaxExisting=2、费用 1，可用格 2/1/0 对应生成 2/1/0、付 1/1/0。美国伞兵则须同时容纳飞机和 8 人，只余 8 位时整队拒绝。出动后遭拦截不退款。
- **侦察**。`src/aircraft.cpp:648–693`、`src/techno.cpp:7762–7792`、`src/map.cpp:888–922`。SPYP 视野 0，在距目标 20 格范围内按机位揭雾半径 6，接近调度 16、近至 3 格进入直飞、飞越调度 3。边界刷新额外 3 格不计入揭雾。自然离场撤去视野与机内成员，无击杀、经验或撞击。
- **投放**。`src/aircraft.cpp:148,698–740,785–822`、`src/cargo.cpp:45–94`、`src/object.cpp:194–212`。按 1024 leptons 即 4 格投放区，接近和飞越调度间隔分别核对 3、5，左右按余量奇偶错开半格。五次限制按进区航次，成功放一人重置为五次。失败保留队首、数量和关系，无残留表面。核对有伞/无伞下降参数 -3/-100 的单位与方向。原乘员句柄从机内转为下降，触地后方可地面操作。`src/foot.cpp:3883–3919` 区分开始坠毁、清理机内成员和撞击。已离机者不随母机消失，实体池满也须清舱，击杀与触地效果各至多一次。

<a id="acceptance"></a>

## F · 默认包验收边界

下表为换算前的输入。HIND 为扩展准入，当前生产状态见[实战名录](../reference/skirmish-roster.md#playable-roster)。

| 对象 | 准入 | 造价 / 生命 / 护甲 | 视野 / Speed / ROT | 不可退化项 |
|---|---|---|---|---|
| HIND | 苏俄、古巴、利比亚、伊拉克的 NAWEAP | 1000 / 300 / light | 7 / 15 / 10 | Jumpjet 40、机炮、双载。SHAD 仍为五人运兵 |
| SCHP | NAWEAP + TECH | 1100 / 300 / light | 7 / 12 / 5 | Jumpjet 30、两形态、正逆播 |
| DEST | GAYARD | 1000 / 600 / heavy | 7 / 6 / 5 | 主炮与一架 ASW |
| CARRIER | GAYARD + TECH | 2000 / 800 / heavy | 7 / 4 / 1 | 三机出动、回收与替补 |
| SUB | NAYARD | 1000 / 600 / heavy | 4 / 4 / 2 | 探测、隐形、鱼雷 |
| BSUB | YAYARD + RADAR | 2000 / 1200 / heavy | 8 / 5 / 2 | 两种目标域、两个 CMISL 槽 |

ASW、HORNET、CMISL、SPYP、PDPLANE 只走相应任务或平台。CMISL 的 BSUBMISL、HIND 的 HINDICON 和体素须区分文件头检查与完整解码。CAAIRP 的地图导入、可占领和出动分别判定。

| 场景 | 逐帧检查 |
|---|---|
| SCHP 正反部署、HIND 双载与卸载 | 真实高度、主体与影子、挂点和五个射口，动画起止与可开火帧，车辆落地后再出步兵 |
| 移动母舰、三机扫射、潜艇鱼雷和巡航导弹 | 机体转向、编队出动、尾烟、离架所属色与遮挡、入库隐藏、舰体转弯时回收，失探后无追踪泄露 |
| 侦察、伞降、拦截及坠毁 | 按机位揭雾、逐人下降、伞和影子不穿桥、坠落与触地两段声音无重复 |
| 桥上下同屏强攻 | 实体/透明像素/空表面/断桥后光标、命令、落点、受害者一致 |

## G · 回归索引

| 步骤 | 可直接打开的用例 | 组合边界 |
|---|---|---|
| A | [原生字段校验](../../crates/engine-schema/tests/motion_rules/m10_3_a2_motion_semantics.rs)、[控制权](../../crates/engine-sim/tests/flight_operations/m10_3_a3_control.rs)、[调速](../../crates/engine-sim/tests/flight_operations/m10_3_a4_calibration.rs) | 原键负例、三组轨迹、状态覆写与落地 |
| B | [分层目标](../../crates/engine-sim/tests/projectiles/b2_surface_targets.rs)、[弹体接触](../../crates/engine-sim/tests/projectiles/b3_projectile_collision.rs)、[范围与接缝](../../crates/engine-sim/tests/projectiles/b4_contact_area.rs) | 配合客户端拾取、命令编解码与回放 |
| C | [SCHP](../../crates/engine-client/tests/pack_operations/m10_3_c1_pack.rs)、[HIND](../../crates/engine-client/tests/pack_operations/m10_3_c2_pack.rs)、[借射权限](../../crates/engine-sim/tests/m10_3_c3_permissions.rs)、[归因](../../crates/engine-sim/tests/flight_operations/m10_3_c4_attribution.rs) | 跨形态迁移、双载、击落和晋升 |
| D | [扫射](../../crates/engine-client/tests/pack_operations/m10_3_d1_pack.rs)、[回收](../../crates/engine-client/tests/pack_operations/m10_3_d2_pack.rs)、[潜艇](../../crates/engine-client/tests/pack_operations/m10_3_d3_pack.rs)、[分段导弹](../../crates/engine-client/tests/m10_3_d4_pack.rs) | 失探、平台失效、V3 与无畏对照 |
| E | [科技机场与支援](../../crates/engine-client/tests/yr_core_equivalence/support.rs) | 持有资格、地图入场、侦察和着陆 |
| F | [三路装配](../../crates/engine-client/tests/yr_core_equivalence.rs) · [统一门禁](../reference/testing-and-replays.md#test-flow) | 逐帧等价、局部压力、素材与授权视图 |

本页不证明 32 玩家、20,000 实体的远端 Windows/Linux 规模结果，也不代替[真人复测](../reference/testing-and-replays.md#playtest)。手测重点为桥区水域、三阵营伞兵、苏军双载、移动母舰与潜艇。
