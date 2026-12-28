# M10 · 三大支柱与战略技能设计判据

[文档目录](../README.md) · [运动与载荷](m10-03-movement-and-payload-design.md) · [原生字段](../reference/native-fields.md) · [分批验收](m10-ability-acceptance.md) · [后续战斗与科技](m10-04-11-combat-and-production-audit.md)

这里保留 `f5c61ab3dfb6d918d4231764aa9720c4024897db` 调查时制定的参数和反例。下文的数值和场景是设计判据。实测覆盖以[分批结果](m10-ability-acceptance.md)为准，后续修改按[战斗与科技核查](m10-04-11-combat-and-production-audit.md#closeout)补充。

| 查阅目的 | 设计章节 | 配套证据 |
|---|---|---|
| 查字段、迁移与跨对象事务 | A | [原生字段清单](../reference/native-fields.md) · [对象反例](m10-ability-acceptance.md#对象层反例) |
| 查费用、触发者与补机 | B、C | [首效锁费](m10-ability-acceptance.md#费用冷却和重试) · [按槽补充](m10-ability-acceptance.md#机位补充与空位仲裁) |
| 查批量技能和界面反馈 | D | [多选、回执、刷新](m10-ability-acceptance.md#command-tests) |
| 查 13 项实战能力 | E–H | [空中任务](m10-ability-acceptance.md#air-support) · [逐项核验](m10-ability-acceptance.md#strategic-cases) |
| 查回归范围 | [回归索引](#regression) | [过载、接管与实拍](m10-ability-acceptance.md#gh-boundaries) · [后续回放首差](m10-04-11-combat-and-production-audit.md#verification) |

C++ 路径相对 `ra2-decomp` 的 `f5139fafbe6f56c69b475d41bef7ea81e6b7652d`。原版参数据 YR 1.001 INI，局内表现另核对 `vera-mod-base`。仿真路径相对 `crates/engine-sim/src/`。

## A · 对象事务与原语检视

1. 用状态、事件、计时器、区域搜索与效果链先写最小原稿。能表达就留在预设层。
2. 只改名字、单位或默认值的差异以 `@Preset`、`PresetCompat` 和编译期类型化 `Calc` 处理。禁止平行配置入口，同一宿主同一预设不得混用两种调用方式。
3. 对仍有缺口的操作列出至少三种不同用途、原有状态所有者及失败断言。例子可以用临时接管、岗位委派、短期服务绑定检验在场对象关联的普适性。
4. 只有现有组合无法保证正确性或原子性时才补底层能力。给出强类型、单位、默认、合法组合、静态冲突、运行期拒绝、预算、释放与哈希规则。附直接原语和预设两套等价 INI。静态非法报源节与键，运行器能力不足在有图、无图入口均以类型化 ID 拒绝。

| 事实 | 负责写入的位置 | 禁止另存或推断 |
| --- | --- | --- |
| 实体身份、所属、模板、有效关联 | EntityStore、拓扑和现有关系记录 | 用模板名判业务、裸槽跨帧、第二份所有者 |
| 发令者、主体、授权、可选执行者、物理原点 | 受信任输入和同一技能操作，授权索引可重建 | 假建筑、虚拟射手、把玩家队列当玩家能力 |
| 余额、实付与可退、冷却、库存、工时 | 计数器、OperationRecord、按键截止帧与到期调度 | UI 扣费、双计时、第二套生产账本 |
| 真实位置、表面、占格、出入与碰撞 | 运动器、空间与拓扑事务 | 技能复制位置或视效决定命中 |
| 选区、提示、连线、音效和动画 | 观察方获准读取的投影与客户端 | UI 反写玩法、隐藏目标泄露、音画改变逻辑帧 |

- **保留句柄换形态**。旧模板有正限额、新模板无，再交换方向。两个模板共享 IndexTag，跨格和跨区块迁移后易主、销毁并复用槽位。旧占用、视野和索引按旧位置撤，最终位置各加入一次，原冷却随句柄保留。
- **双矿场**。`world/data_link/transfer.rs` 的旧实现两次独立建表，按 20,000 槽各计两倍可达 80,000，超过 65,536 属静态推算。FollowTransform 须完整转移成员、货物和剩余补员时间，失败保留原状。普通 Transfer 失源时允许尽力转交。
- **速率**。`ChargeModifier` 缺省为 `RechargeSpeed`，生产预设显式选 `BuildSpeed`。两者用不同倍率交叉检查排队、即时、无产物和取消。

## B · 同一次操作只结算一次

<a id="b1"></a>

### B1　预检、产物、发射和通知

[产物与发射](../../crates/engine-sim/tests/b1_birth_emit.rs)沿 `abilities/production/birth.rs`、`events/events/operation.rs` 和 `events/events/writes/{arbitration,submission}.rs` 检查同一技能的弹体产物与效果发射。同源同队列余 1 位时不生成、不收费、不占位，余 2 位时恰好两枚，另对照分队列、火力倍率和来源。

同桶统一核对实体上限、正限额、生产位、发射位、服务位、地格、资源和派生预算。预览只读，清障请求只属于已受理订单，提交失败清理本次预约。`Exit(39,Transfer)` 保留原订单、已付款和剩余放行帧。验证堵门、撤单、同帧易主、断电、连造、最终步骤自毁、生产通知与 OnSpawn 各自恰好一次。普通可部分放置效果保留原语义。

<a id="b2"></a>

### B2　首次有效提交锁费

费用时点由 CostMode 决定，按发或整轮由 CostScope 决定。所有入口按同一个已仲裁结果锁费。纯选点、纯捕获、限幅后无变化、空写、整桶拒绝及预算延期不锁。费用本身不得证明成功。首个有效结果与本次到期余款同桶提交，已锁定部分此后不退、不重扣。预先收取但未生效的余额按原账户和限幅退一次。

[取消退款](../../crates/engine-sim/tests/abilities/operation_refunds.rs)从余额 100 开始，直接技能、实体队列、玩家队列各预付 20，再取消。0、1、3 项已生效时余额分别为 100、80、40，标记分别为 0、1、3。首桶成功后第二桶熔断、支付与奖励同账户、发射后失靶均以实际写入为准。

<a id="b3"></a>

### B3　多资源、储能、工时与接续

[共用支付点](../../crates/engine-sim/tests/b3_shared_payment.rs)对应 `core/operations.rs` 和 `events/events/operation.rs`。同一支付点按账户、计数器合并，检查总额与溢出。两笔各 60 共用余额 100 时均不扣。玩家资金和实体弹药任一不足均不能只扣一笔。预付、分期、提交付款分别核对等待、恢复、取消和退款。

用纯 INI 组合有界次数、消耗、满额停表、恢复和倍率变化。工时、就绪次数、工位容量和释放后冷却分开。自动触发只提供候选。先选点与先蓄力两条顺序、趋近、引导、前后接续、目标失效、停止、同帧玩家改令、队满和资金等待均由同一操作推进。只按声明的实际成功或完成阶段接续，静态环拒绝，动态深度和次数有界。即时单发不分配常驻会话。

<a id="b4"></a>

### B4　冷却、连发和未提交延期

[冷却与延期](../../crates/engine-sim/tests/b4_cooldown_retry.rs)覆盖 `abilities/cooldowns.rs` 和 `combat/weapons/operations.rs`。已写的截止帧按原键持续，同一实体中间形态没挂该键仍计时。由 YR-Core 显式共用 `CooldownKey`。有效中间发写短间隔，末发写完整冷却。中断只取消未发部分。新代际不继承。

| 无倍率用例 | 必须得到的结果 |
| --- | --- |
| SCHP 第 100 帧攻城炮，140 帧空中可射 | 共键最早 200。独立键可在 140 发，切回原炮仍等到 200 |
| IFV 第 100 帧首发，101 换乘员、改令或失靶 | 同键最早 104。若第 104 帧正常末发，下一轮最早 154 |
| 舰载机一轮五发，弹药 1 | 首枚有效投出扣 1，余四发不因余额变零而退出，零有效发时扣 0 |
| 单步预算临时不足 | 仅已受理、尚无本步写入且整步可复验的操作按原顺序延期。下一帧复验身份、授权、原命令、表面与关系 |
| 矿场自动到站真实受阻 | YR-Core 在 30 帧后重试一次，仍堵再找矿。预算延期不占重试，150 帧搜矿周期不能代替这次重试 |

整步超预算、非法环和事件熔断均拒绝并诊断。死亡、伤害或整条事件链不能重投。停止、易主、销毁和新命令可撤销旧意图。

## C · 主体、授权与补充

无建筑 House 可凭一次性授权和显式目标施法，再发拒绝。无执行实体时不能隐式读取实体库存、炮口、Self 位姿或移动。输入须匹配主体、操作、步骤和请求代次，拒绝伪造玩家、过期代际、重复首点、非法表面和取消后的旧请求。

时间线夹具中甲第 0 帧、乙第 100 帧获得同名 3600 帧能力，无暂停时分别在 3600、3700 就绪。第 3599 帧加入同类第二来源不加次数，失去其一保留进度，失去最后一座撤权并作废旧瞄准。重建不能继承旧就绪或已撤销请求。另测条件短暂禁用和永久撤权，不能混为同一动作。

`src/house.cpp:7395–7526`、`src/super.cpp:170–217,831–875,925–968`、`src/taction.cpp:1222–1243`。多座设施按声明稳定选一座，一份操作支付一次。发射前失效重验，提交后撤权不追溯已出动任务。玩家同名计时器互不覆盖，全局信号保留原重设语义。

当前[服务槽字段](../reference/native-fields.md#queue-manager)分开声明离图停放、满员维护、宿主依赖、空位等待和按需排队。`Service.VacancyDelay` 只计缺位延时，`TriggerMode=Vacancy` 只接受对应空位的到期申请。费用、条件和产物仍由同一技能管线处理。四机位机场、母舰回收和空位补充各自复验，详见[空位仲裁](m10-ability-acceptance.md#机位补充与空位仲裁)。

| 对照对象 | 释放或开始计时 | 通过条件 |
| --- | --- | --- |
| 航母、驱逐舰 | 初配按现有出生时点，战损分别 +600、+400 | 默认免费。航母三机、驱逐舰一机。初配及战损补机各产生真实新句柄，返航 150 帧维护恢复同一机体，不补第二架、不丢军衔 |
| 五人矿场 | 成员实际损失后名额等待与自动生产 | `Workforce.Delay=499` 加 1 帧生产为 500。收放不重置成员、库存与补员截止帧，交矿等待 25 帧独立 |
| 雷鸣双槽、无畏双槽与 V3 | 各枚真实离架，非选目标、发射准备或弹体死亡 | 雷鸣、无畏每槽 80，V3 为 400。仅释放名额，禁止因此额外生成弹体。离架前平台损失与离架后弹体分开 |

原版依据为 `src/spawnmanager.cpp:69–95,309–341,474–483`、`src/slavemanager.cpp:490–499` 与 `rulesmd.ini:7082–7085,7255–7258,7740–7743,8125–8128,8987–8990,9101`。对照 `yr-core/rules/production.ini`、`yr-core/rules/movement.ini`、`rules/air.ini`、`rules/economy/mining.ini` 和 `rules/weapons/missiles.ini`。

[服务槽](../../crates/engine-sim/tests/m10_3_d2_service.rs)与[缺位反例](../../crates/engine-sim/tests/m10_3_d2_service/vacancies.rs)用平台代际、服务组、槽号和本次缺位身份判重。等待期间不扣费、不占工位。换主保留原截止帧，撤销原主权限，未生效订单退原账户。旧主资金恢复不能唤醒新主任务。默认免费、独立付费和排队的实测见[缺位仲裁](m10-ability-acceptance.md#机位补充与空位仲裁)。

## D · 取样、派发与界面反馈

- **取样**。同 XY 桥上桥下各一车，甲离开、乙进入。冻结成员时仍选合法的甲，确认时重查则选乙。固定表面点、跟随实体和纯地格分别保存，不能用默认表面 0 掩盖信息丢失。
- **委托**。传递目标提示不额外派攻击命令，委托执行不转移付款或控制权。只在同一命令、步骤、接收者和动作内去重。最近选择须完整比较，预算不足延期。关联同步默认关闭，开启后只单跳派发授权的原生命令。
- **逐车付费**。三车各一弹，资金 150，每次 100 加一弹。即时且不等待时只有稳定胜者付款，余 50。自身就绪数与预计可发动数由 3/1 变为 2/0，再入账 150 变为 2/2。只派最近一车时预计最多 1，目标未定且无法可靠估计时省略。YR-Core 默认显示预计值。
- **回执**。原命令序号关联零至多个结果，区分未受理、等待、取消、首次生效和完成。暂停时仍能切页，资格使用已提交余额，悬停或高刷且同帧无变化时增量计算为零。切观察方清除旧摘要和瞄准。

## E–F · 空援与六座战略设施

[三项空援判据](m10-03-movement-and-payload-design.md#support)统一记录选点、整队出动、航路与伞降。CAAIRP 是地图预置的可占领建筑。`SuperWeapons` 关闭时，六种战略超武不能通过命令、已占领设施或全科技绕过限制，三项空援和普通心控仍可用。

| 原版设施 / 主技能 | 造价 | 充能帧 | 目标提示参数 |
| --- | --- | --- | --- |
| NAIRON / IronCurtainSpecial | 2500 | 4500 | 1.4 |
| GACSPH / ChronoSphereSpecial | 2500 | 6300 | 1.4，两次输入 |
| YAGNTC / GeneticConverterSpecial | 2500 | 4500 | 5 |
| NAMISL / NukeSpecial | 5000 | 9000 | 7 |
| GAWEAT / LightningStormSpecial | 5000 | 9000 | 7 |
| YAPPET / PsychicDominatorSpecial | 5000 | 9000 | 1.4 |

原版依据为 `rulesmd.ini:12255–12320,13011–13082,13760–13822,30803–31029`。各阵营建造厂和作战实验室前置，科技等级 10、耗电 200、正限额 1。六项主技能需电，公开计时，按 15 TPS 换算。上表为目标提示参数，命中几何由实际技能决定。

六座设施经 [YRUnitGrant](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/infiltration.ini) 各自充能，与 E 批的所属方共享空援分开。充能中失电暂停，满充失电保留就绪并拒绝发射。复电不自动释放旧目标。双来源用独立夹具验证，实战限额仍为 1。公共计时只暴露授权名称、颜色与时间。后续[渗透测试](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs)核对仅复位被渗透的设施。

| 能力 | 设计边界 | 来源 |
|---|---|---|
| 铁幕 | 按目标表面取九格，保护 750 帧。合法区域释放即使无人命中也消费就绪。普通空写、非法点、取消和预算延期不锁费 | `src/super.cpp:249–298,711–743`、`src/techno.cpp:9064–9073`、`src/infantry.cpp:3748–3752`、`src/foot.cpp:3867–3878`、`src/building.cpp:8813–8821` |
| 超时空 | 第一点只保留区域和表面，确认时重读九格成员及偏移。受阻者留原处，其他成员可成功。两点之间断电、撤权、断桥须重验 | `src/super.cpp:572–679` |
| 基因突变 | MutateExplosion 范围 5，只有符合条件的实际致死才申请一次生成。原始目标、归属、地点、延迟由逻辑保存，绘制结束不能触发出生 | `src/super.cpp:890–923`、`src/infantry.cpp:389–413`、`src/anim.cpp:875–907`、`rulesmd.ini:146,258,561,590,27246–27250`、`artmd.ini:15469–15474` |

## G · 普通心控与永久接管

临时接管在既有对象间保存可归还的所属关系。出生后关联来源的另一用法见 BORIS 的 [Eff_LinkEntities 支援任务](m10-04-11-combat-and-production-audit.md#evidence)。

`rulesmd.ini:5197,5246,8639,13685,24040–24108,27125–27133,27169–27183` 与 `src/capturemanager.cpp:146–208,246–268`。普通控制排除己方、免疫、铁幕、已有控制、碉堡内车辆及建造或拆除中的目标。获取与维持距离分别判定。

| 对象 | 前置 | 主武器间隔 / 射程 | 能力边界 |
| --- | --- | --- | --- |
| YURI 尤里复制人 | YABRCK、NAPSIS | 200 / 7 | 单控换目标，部署震波半径 3 |
| YURIPR 尤里 X | YABRCK、YATECH，限额 1 | 200 / 7 | 单控，能控制合法建筑。强化震波半径 5，对三类载具护甲倍率 50% |
| YAPSYT 心灵控制塔 | NAPSIS、YACNST | 100 / 7 | 同时 3 个，满额拒绝第四个。失电或摧毁释放全部，复电重新索敌 |
| MIND 精神控制车 | YAWEAP、YATECH | 10 / 6 | 前三个安全，可继续控制并过载，致死释放所有目标 |

- **震波与反馈**。普通和强化震波基准 250、间隔 50。控制链接数不送入伤害管线。`src/capturemanager.cpp:213–226,283–305` 规定获得控制后 20 帧和选中关联端的连线，隐藏端点仍需过滤。
- **过载**。`src/capturemanager.cpp:106–143`、`rulesmd.ini:848–853`。到期按有效关系数 0–3、4–6、7–10、11 以上分别取自伤 0、50、100、500，间隔参数 30、60、60、60。超过 50 仍按最高档。
- **建筑**。`src/builtype.cpp:407`、`src/techtype.cpp:921`、`src/building.cpp:3923–3950,4024–4029,5896–5901,7824–7859`、`src/techno.cpp:4593–4598,5008–5010`。默认建筑免疫，GACNST、GAWEAP 显式允许，六座战略设施均未解除免疫。`src/techno.cpp:4597` 禁止受控基地车展开。标准包 `extenginerules.ini:75–76` 明确覆盖该限制，展开后心控链接转给建造厂。`src/building.cpp:2474,2515` 对受控建造厂收车的限制仍适用。不得统一禁止所有部署。其他允许变形不清控制和冷却。
- **工厂**。`src/factory.cpp:213–245`。旧玩家共享队列、实体在产、结清待放行、待放蓝图和停靠对象分别判定。接管后立刻释放或再被摧毁时，付款、退款、名额和最终产物归属各有唯一依据。
- **心灵控制器**。`src/ion.cpp:666–788`、`rulesmd.ini:537–542,27567–27570,30982–30996`。先按伤害 1000、弹头范围 7 结算，再对存活的合法对象按控制参数 1 筛选。瞄准圈 1.4 独立。排除建筑、心灵免疫、铁幕、气球悬浮和空中对象的永久控制，伤害资格另算。转为永久控制时一次撤销临时关联和归还权，即使同一控制方也需释放名额。中途还原原主会重复改变订单和视野。

## H · 核弹、风暴和全局占用

- **核弹**。`src/super.cpp:925–968`、`src/building.cpp:5118–5164`、`src/bullet.cpp:1345–1363`、`rulesmd.ini:24017–24029,27226–27240,30803–30820`。常规从真实发射井执行，独立夹具用 House 一次授权从显式空中位置投射。目标提示 7、弹头范围 10、伤害 600、最远比例 2%、辐射等级 500。见[核闪与伤害时序](m10-ability-acceptance.md#nuke-timing)。
- **风暴**。`src/super.cpp:272–285`、`src/ion.cpp:327–396,441–479,494–587,785–788`、`rulesmd.ini:130–137`。预告 250，活动期参数 180，中心与散布间隔 10 和 5，伤害 250，散布 10，分离 3。总雷击数须看实际调度与候选穷尽。
- **占用**。风暴与控制器各有全局名额，同类竞争的输家保留就绪。异类可叠加，旧任务清理不可释放新名额。天色逐层恢复与公开信息分别核对 `src/ion.cpp:1200–1216`、`src/tactical.cpp:3332–3341`。

<a id="regression"></a>

## 回归索引

| 批次 | 检索目标与重点 |
|---|---|
| A | production、topology_and_objects、offset_transform_playability、m10_3_c1_schp、m10_3_c2_hind、m10_3_c2_topology、m10_3_c3_hostfire、m10_3_c3_permissions、m10_3_c4_attribution |
| B | abilities、ability_weapon_unified、production、combat、m10_3_d1_operation_cost、m10_3_d1_strafe、m10_3_c4_projectiles |
| C | abilities、production、queue_target_admission、m10_3_d2_service、m10_3_d3_underwater、vector_flight，另测矿场收放、两种导弹名额和玩家时钟 |
| D | autonomy_and_ui、b2_surface_targets、b3_projectile_collision、b4_contact_area、pack_surface_orders、movement、topology_and_objects，另测窗口实际命令、HUD、Net |
| E | m10_3_a1_gap_repros、vector_flight、vector_override_transitions、fog_runtime_acceptance、topology_and_objects，另测地图导入、CAAIRP 和空援实战 |
| F、G | status_and_events、combat、production、fog_targets、topology_and_objects、m10_3_c4_attribution，另测房间开关、四种临时控制、铁幕、超时空、基因突变和心灵控制器 |
| H | area_impact、m10_3_c4_projectiles、fog_events、frame_observer，另测闪电、核闪、控制器叠加及清理 |

[三路装配](../../crates/engine-client/tests/yr_core_equivalence.rs)分别以明文、移除明文预设库后挂载独立导出的 `yr-core.vrules`、直接加载独立导出的 `skirmish.vrules` 构建。核对剥离绑定、规则指纹、初态和每帧 `state_hash`。同一编译结果的克隆不能证明独立输入等价。

后续实战入口见[名录](../reference/skirmish-roster.md)。本表列检索目标，执行范围见[验收](m10-ability-acceptance.md)。远端 Windows/Linux 规模、[统一门禁](../reference/testing-and-replays.md#test-flow)和[真人手测](../reference/testing-and-replays.md#playtest)各自记录。
