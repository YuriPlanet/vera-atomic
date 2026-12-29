# Atomic 实战差异总表

[文档目录](../README.md) · [开发顺序](../roadmap.md#开发顺序) · [原版参数与证据](skirmish-parameters.md) · [逐对象名录](skirmish-roster.md) · [测试入口](testing-and-replays.md#test-flow)

本表集中回答玩家能观察到什么差异、哪些已经有证据、下一次该怎样复验。对照范围包括局内 UI、操作、世界表现、音视频、战绩与对局管理、外部接入、字体、雷达和玩法。相同现象只在一个主题维护。计划优先级见路线图，详细参数与回归记录按链接查阅。

**M10.5 实战复核。** [31 项差异](#priority-checks)记录规则、表现和操作反馈各自的证据与边界。另见[框选、显示、武器和弹窗](../milestones/m10-5-in-game.md)，以及[M10 冻结前的定向回归](#freeze-evidence)。

<a id="progress"></a>

## 如何读表

| 标记 | 含义 | 判定依据 |
| --- | --- | --- |
| 已验 | 指定范围内有自动化或现场记录 | 只覆盖对应场景，不代表所有地图和操作 |
| 部分 | 已接通主路径，还有明确差异 | 分开说明已支持与未支持的条件 |
| 静态 | 生效配置与执行分支存在可核实差异 | 还需用当前构建验证玩家可见的后果 |
| 待验 | 旧审查提出的观察或源码推断 | 在当前构建复现后才能定为缺陷 |
| 待做 | 需要补足实际能力 | 查对应里程碑和依赖 |
| 取舍 | 有意选择的产品边界或规则 | 不作为缺陷计数 |
| 口径 | 不同来源对同一对象给出不同设置 | 说明实际生效的来源，单列原始零售值 |

**M10 复核。** [身份与识别](skirmish-parameters.md#identity)区分真实与可见身份。工程师实际进入占地后才交接，前哨站按入坪服务扣款，邻近等待不收费。实验室的[授权与撤单](../milestones/m10-04-11-combat-and-production-audit.md#closeout)按持有来源结算，[占领提示与语音](../milestones/m10-skirmish-acceptance.md#batch-f)只在新主人获准观察到真实易主时触发。桥头事件、终止与实际放行见 [C 批](../milestones/m10-skirmish-acceptance.md#watch-evidence)，载位、冷却与受控基地车见 [D 批](../milestones/m10-skirmish-acceptance.md#batch-d)。

**这轮玩家能看到的差异。** [武器与接触](../milestones/m10-skirmish-acceptance.md#batch-e)分开实际触地和表现。雷鸣潜艇逐发换挂点，毒云与金属碎片的伤害独立于画面。玩家步兵保留手动部署。无威胁建筑不主动吸引射击，可手动点攻。鲍里斯照射线与目标建筑染色分别验证，取消或失去观察权都要清除。维修按钮沿用手测确认的普通扳手，工程师沿用带箭头扳手，覆盖正式扩展第 357–358 行的相反配置。缺失的独立支援栏底图使用回退，素材缺口和实测范围见 [F 批](../milestones/m10-skirmish-acceptance.md#batch-f)。

**历史口径。** 旧 M7 总表采样于 `925b9925`，七份专题审查采样于 `23ee3fc0`，表现参照为 `vera-mod-base` 的 `2b49b6823`。M10-3 以 `f5139faf`、当时的零售表和包内测试核查。静态记录不能当作当前行为。本表的 `src/` 路径相对所注明的参考库。

**后续判定。** 默认实战包采用[标准化 YR INI 主表及全部正式扩展](../milestones/m10-skirmish-acceptance.md#sources)。先核对声明、继承和启用条件，玩法和表现的源码行为只核对 `ra2-decomp`。下列 Base 源码路径仅供追溯旧观察，扩展查对应说明，词典辅助定位。保留旧表与当前包的对照，不把配置差异直接标成已复现缺陷。先验[六个高影响场景](../milestones/m10-skirmish-acceptance.md#first-six)，再逐对象复核。

**本地实现进度。** [首批规则及素材回归](../milestones/m10-skirmish-acceptance.md#a1-evidence)覆盖铁幕保留、基础电厂资格、矿厂收放、手动断电、多工程师与磁暴支援。默认包按有效规则确定资格，测试用工厂开关单独加载。已验证的规则行为与尚待复测的音画分开记录。命令行和自动化使用同一份 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/)，换表现 MIX 不应改变地图依赖与回放。

| 我要查 | 入口 |
| --- | --- |
| M10.5 验证了什么 | [差异和复测范围](#priority-checks) · [冻结前已改项](#freeze-evidence) |
| 操作不一致、按钮不可用 | [鼠标与键盘](#input) · [侧栏和文字](#hud-ui) · [小地图](#radar) |
| 看不清、听不到、对象显示错误 | [场景与指示](#visuals-world) · [声音与音乐](#audio) |
| 科技和战斗表现不同 | [生产与经济](#tech-gaps) · [运动、战斗与信息权限](#sim-map-physics) |
| 房间、观察、胜负与存档 | [对局边界](#session) |
| 原版依据和有意保留的差别 | [来源与取舍](#origin-classification) · [验证顺序](#gap-priority) |

<a id="priority-checks"></a>

## M10.5 实战差异复核

下表跟踪 [G20 冻结](../milestones/m10-skirmish-acceptance.md#g20)时列出的 31 项差异，保留原优先级和排列，便于逐项回查。P0 六项，P1 二十项，P2 五项。**逻辑**涉及仿真结算，**交叉**串联命令、权限和声画，**表现**涉及显示或声音。采用[表头定义](#progress)的证据等级。「已验」只覆盖注明的条件，实窗操作和听感单列。默认场景是 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/)。

`rules/`、`yr-core/`、`audio/`、`visuals/` 相对实战包，`window/` 相对 [engine-client/src](../../crates/engine-client/src/)，`sim/` 相对 [engine-sim/src](../../crates/engine-sim/src/)。`src/` 相对 `ra2-decomp`。标准表与正式扩展按[来源约定](../milestones/m10-skirmish-acceptance.md#sources)叠加。

### P0 · 单位生死、资金结算与观察权限

| 状态与类别 | 标准、源码与修前差异 | 实测结果及剩余复核 |
| --- | --- | --- |
| 已验 · 逻辑 | **铁幕期内犀牛不能碾死敌兵。** `extenginerules.ini` 的 `IronCurtain.EffectOnOrganics` 允许有机目标无敌。`src/object.cpp` 与 `src/unit.cpp` 在移除前判断保护。原先直接移除，测试第 39 帧误杀。 | `curtain_preserves_life_lease_and_credit_until_a_fresh_contact` 逐帧核对保护期内生命不变、犀牛未入格、经验为零。到期后再次接触才移除并入格，获 200 经验。另验隐蔽和同槽复用不泄露来源。待实窗复测保护到期声画。 |
| 已验 · 逻辑 | **战斗要塞可受令碾过敌车，静置不追碾。** `rulesmd.ini` 区分全碾压和免疫，`extenginerules.ini` 关闭主动碾压。`src/object.cpp` 判断碾压资格，`src/unit.cpp` 区分主动接近与实际接触。原先仅普通碾压，至第 110 帧犀牛仍存活。 | `fortress_crosses_an_enemy_tank_only_on_a_move_order` 验证静置不动，受令后移除敌车一次并获 900 经验。另验友军、铁幕、免疫基地车、另一要塞和桥面上下同坐标均不误杀。已验俯仰和音效绑定，待实窗复测混音。 |
| 已验 · 交叉 | **伊文炸弹的倒计时与拆弹提示共用探测权限。** `rulesmd.ini:3804,4455,5051` 规定三方工程师 `BombSight=4`。按 `src/techno.cpp:1119–1124,1382,1436`、`src/bomb.cpp:251–271` 及 `src/infantry.cpp:2245–2247`，须先看见并识别目标。布设方可见炸弹，其他方须有本方探测器与目标的三维距离严格小于 4 格。此前仅凭目标身份就能读倒计时，远处工程师也会得到拆弹指令。 | [`defuse_requires_a_current_detector_not_just_an_owned_target`](../../crates/engine-client/tests/yr_core_equivalence/ordnance/visibility.rs) 已在两种迷雾和三种装配下验证同盟不共享探测、第三方看到炸弹也不能代拆、探测器离场即取消接近。[距离回归](../../crates/engine-sim/tests/observation/status_visibility.rs) 覆盖高差及恰好 4 格。另验三方工程师拆弹优先于维修。待实机切换观察方，对照倒计时、指针与断视野时的消失帧。 |
| 已验 · 交叉 | **进厂当帧才移除单位并付款。** `src/infantry.cpp:652–675`、`src/unit.cpp:1608–1666` 要求进入建筑占地。研磨厂曾复用相邻登车动作，犀牛在门外就被回收并入账 900。研磨声及 `YAGRND_B/BD` 门动画见 `rulesmd.ini:738`、`soundmd.ini:5405–5406`、`artmd.ini:2501–2503,2538–2564,2593–2618`。 | `grinder_does_not_pay_for_a_unit_outside_or_after_interruption` 已验门外停止或厂房消失均保人、不付款。实际入厂只发一次研磨声，正常门动画持续 96 个逻辑帧后复位，普通载具仍可相邻登车。待现场对照受损厂门与声音同步。 |
| 已验 · 逻辑 | **按各对象的归属计价，款项归厂主。** `rulesmd.ini:31,13527–13557`、`src/building.cpp:477–487`、`src/unit.cpp:1629–1650`、`src/parasite.cpp:436–494`。原先误拒受控者、漏退乘员款，敌方寄生者还会套用车主折扣。 | `grinder_pays_for_the_host_and_suppressed_land_parasite_once` 三路逐帧核对 `CMIN` 携带敌方 `DRON`，无工业工厂、仅车主有厂及仅寄生者有厂，分别入账 1900、1550、1775，无重复或逃逸。另验盟友嵌套交付与控制链清理。手动关机拒车、己方步兵可进，普通亏电不拒车。待复测海上寄生。 |
| 部分 · 逻辑 | **超时空传送遇占用留在原位，空闲落点海陆错位才致死。** `rulesmd.ini` 与 `extenginerules.ini` 定义施放入口。`src/super.cpp` 选取单位，`src/teleport.cpp` 处理落地。原先空水面也被跳过。 | `tank_on_open_water_and_ship_on_dry_ground_receive_one_hostile_lethal_hit` 验证坦克入水、舰船上岸各致死一次。另验桥梁通断、悬浮供电、乘员、隐蔽目标、施放方归属与单次扣费。当前立即结算，未模拟逐帧下沉。待实窗复核落点声画。 |

### P1 · 进驻、维修、供电与战斗资格

| 状态与类别 | 标准、源码与修前差异 | 实测结果及剩余复核 |
| --- | --- | --- |
| 已验 · 交叉 | **战斗要塞内按乘员资格换武器。** 过去沿用步行武器，普通美国大兵在 7 格处不开火，狂兽人仍能出拳。见 `rulesmd.ini:879–880,3697,3843,5237,22797–22805,23161–23166,23951,23962,25195,25208,25356–25364,25526–25531`、`src/infantry.cpp:3436–3437`、`src/techno.cpp:395–396,3180–3189`。 | `mobile_ports_replace_foot_weapons_and_forbid_melee` 已验普通与精英机枪射程 7、8 格，重装大兵 10 格地空导弹、尤里改心灵波、四种拳法禁用和下车复原。待现场核对移动射孔火光及弹道。 |
| 已验 · 逻辑 | **坦克碉堡分别检查入堡与开火资格。** `rulesmd.ini:8656,8786,8831,6682–6684,7654–7655`、`src/techtype.cpp:286,738`、`src/techno.cpp:9746–9766`。原先误收禁入的 `CAOS` 和无炮塔的 `MIND`，有载位的合格车辆即使空车也不能开火。 | `bunker_checks_real_turret_and_uses_the_platform_weapon_only` 已验两车均被拒收。空 `FV` 发射自身武器，载美国大兵时换装。载人 `HTK` 只发射车载武器。内层乘员未独立开火。`retail_staged_emplacement_and_passenger_fire` 核对 `HTNK` 入驻 `NATBNK`、开火和撤出。第 34 帧扣除乘车图层后 3,824 个像素改变，第 85 帧已能独立看到撤出的车体。其他换装组合待复测。 |
| 已验 · 逻辑 | **生化反应炉按人数计位与供电。** `rulesmd.ini:5122,13183,13187–13189` 规定狂兽人尺寸 2，反应炉单体尺寸上限 15，可收五名步兵。`src/building.cpp:476–486,5634–5638` 按人数结算。以前将单体上限设为 1，首名狂兽人即被拒绝。 | `reactor_counts_heads_and_rejects_a_vehicle_or_sixth_guest` 三路核对狂兽人和四名普通步兵依次入内，满血供电从 150 每人增加 100 至 650，第六人、坦克和火箭飞行兵均不获准。全部退出后恢复 150。待复测逐人退出、受损、卖出、控制中的尤里及乘员条变化。 |
| 已验 · 交叉 | **工程师可修复友方及空置的中立可驻军建筑。** `rulesmd.ini:3807,4458,5054,21244–21246`、`src/infantry.cpp:746–755,2249–2274`。原先强制同一所有者，又漏掉民用驻军建筑。到达时须复查同盟关系和血量，维修不改变建筑归属。 | `engineers_recheck_the_alliance_and_repair_vacant_civilian_buildings` 已验盟友建造场与中立 `CAARMY01` 军帐修满并各消耗一人，敌方目标仍走占领。中途断盟保留工程师，两人并赴同一目标时只消耗先修好的一人。待现场核对绿箭头、满血取消及驻军变化时的指针。 |
| 已验 · 交叉 | **遥控坦克只在最后一路控制失效时停机。** 修前只停驶，仍能选中并保留旧目标。按 `rulesmd.ini:7448,7454–7455` 和 `src/techno.cpp:3028–3035,7114–7117,9789–9804`，`rules/power.ini` 用 `ClearOrdersOnActivate` 清旧令，`BlockOrders` 拒新令。失联即移出选区，不能用编组召回，恢复后需重新下令。 | [双中心与声音](../../crates/engine-client/src/window/controls/continuous/missions.rs)逐一断开控制中心，核对停机、误选停机单位、恢复三种应答与 `soundmd.ini:5445–5456,5644–5646`。[三路逐帧回归](../../crates/engine-client/tests/yr_core_equivalence/field.rs) `field_orders_and_producer_choice_match_all_three_inputs_each_frame` 核对本行断复电、下行点攻和主厂集结点。实际扬声器播放与实窗操作待验。 |
| 已验 · 交叉 | **神经突击车能主动点攻，也能原地部署。** 修前指向有效敌兵显示禁止。`rules/units/yuri.ini` 让同一武器同时接受两种命令。3 格外先接近，范围内以自身为中心释放，友军不受影响。按 `rulesmd.ini:8777–8779,8828–8831,23734–23744,27241` 和 `src/techno.cpp:3805–3809,4377–4391,7192–7200`，不自行寻敌或还击。 | [点攻回归](../../crates/engine-client/src/window/controls/continuous/missions.rs)用 `manual-area.scene.ini` 验证攻击光标、远追、近处前后两名敌兵同时受影响，两种命令共用 45 帧冷却。途中失去目标不空放、不消耗冷却。另保留[部署用例](../../crates/engine-client/tests/yr_core_equivalence/nations.rs)。实窗连续改点和追击手感待验。 |
| 已验 · 逻辑 | **犀牛地对地弧线炮每高 4 层增加 2 格射程，最多增加 2 格。** `rulesmd.ini` 规定 `Cannon` 受高差加成，`src/techno.cpp` 的 `Elevation_Distance` 区分着地与弹道。原先高 4 层仍按 5.75 格追击。 | `rhino_activation_and_automatic_fire_share_steps_and_cap` 验证相距 7 格时高 3 层不可射，高 4、8 层均可射，高 8 层仍打不到 8 格。另验点地预览、手动停步、直射斜距、最小射程和对空隔离。待实图复测崖边追击。 |
| 已验 · 逻辑 | **履带和轮式载具下坡按平地的 1.2 倍推进，上坡保持平地速度。** `rulesmd.ini` 与 `extenginerules.ini` 分别规定坡速和受损速度。`src/drive.cpp` 和 `src/ship.cpp` 区分高差与损伤。原先实战包缺下坡系数，平地和下坡单步位移相同。 | `downhill_drive_is_independent_of_the_half_health_modifier` 对比犀牛、多功能步兵车满血和半血的定点位移。半血基础速度为满血的 0.8，下坡仍按受损平地速度乘 1.2。待实测连续坡道与编队限速。 |
| 已验 · 交叉 | **狂兽人两种拳法到阶才命中。** `artmd.ini:205–208,14301–14302` 指定从 116、196 起播。`src/infatype.cpp:351–354`、`src/infantry.cpp:3073–3107` 要求出手时复查目标。旧包只播主拳，首击立即扣血。 | `strike_primary_and_secondary_do_not_land_before_their_stage` 三路逐帧核对，打 `E2`、`HTNK` 分别到第 6、7 阶才扣血并开始 60 帧冷却。撤令、目标离开或消失均取消。精英两拳的实机音画待验。 |
| 已验 · 交叉 | **步兵按起手姿态确定出手阶。** `artmd.ini:140,195,282,292,302,311`、`src/infantry.cpp:1421–1427,3059–3105` 先出手再结束动作。旧包多数站射和卧射都立即提交。 | `strike_stage_depends_on_stance_and_rank_keeps_the_same_window` 验证动员兵第 6 阶、美国大兵及沙袋形态和重装大兵第 2 阶、两种狙击手第 5 阶，卧射缺省 0。`repeated_attack_keeps_the_paid_cast_and_changing_target_restarts_it` 验证同令同目标连点不重置前摇，换目标重新起手。[海豹部队](../milestones/m10-5-in-game.md#integration)的站射前摇为 3 阶，普通与精英射击、接近舰艇时升阶与撤单分别验证。部署中升阶待验。 |
| 已验 · 交叉 | **再次左击已选中的另一座同类工厂可指定主厂。** 修前只会重复选择。现显示主厂标记，取消选中后仍按生产类别优先接新单，不转移在制订单，重复点击现任主厂不撤销。依据 `src/building.cpp:2429–2433,2511–2521,3835–3860`、`src/event.cpp:531–536` 和 `src/objtype.cpp:255–280`。 | [双兵营回放](../../crates/engine-client/src/window/sidebar/tests/production_visibility/primary.rs)从侧栏下单，核对实际出厂、抵达各自集结点、易主、摧毁重建与逐帧哈希。手动断复电用 `testing/switchable-factories.ini` 单验。[语音回归](../../crates/engine-client/src/window/controls/continuous/missions.rs)区分指定成功的 055 与有效出厂集结点的 100，建造场和无效落点不报 100。海陆混合生产仍需实窗复测。 |
| 已验 · 逻辑 | **分段火箭按军衔选伤害，不叠加平台火力。** `rulesmd.ini` 分列 `VeteranCombat` 与三型导弹伤害。`src/rocket.cpp` 选弹头，`src/combat.cpp` 结算。原先精英 V3 对重甲扣 307。 | `rocket_damage_ignores_an_independent_platform_boost_and_clips_to_remaining_hp` 等实测每发伤害。普通与精英 V3 扣 139、279，无畏为 239、479，雷鸣为 159、199。无畏打剩余 800 血扣 479、321。其他装甲待验。 |

### P1 · 情报与操作反馈

| 状态与类别 | 标准、源码与修前差异 | 实测结果及剩余复核 |
| --- | --- | --- |
| 已验 · 交叉 | **部署后的奴隶矿场受击应报矿车遇袭。** `artmd.ini:1800`、`rulesmd.ini:13318,13322` 指明 `YAREFN` 占 2×2 格，可收起为 `SMIN`，并有采矿属性。`src/builtype.cpp:1892`、`src/building.cpp:2259`、`src/house.cpp:1375` 将其归为矿车。此前按采集路线判断，展开宿主没有路线，容易误报基地并吞掉附近的另一条警报。 | [`nearby_collector_and_base_hits_share_a_frame_but_not_their_suppression_window`](../../crates/engine-client/src/window/audio/alerts_tests/intelligence.rs) 对实战包中已部署的矿场与建造场注入同帧受击事件，验证按 `CollectorAlerts` 配置区分受击对象，两类警报分别去重，语音各触发一次，Space 可轮换到两个位置。相同事件再次送入时均被抑制，验证只到触发器和声样编号。待实机分别攻击屏内外的矿场、工人和 `HARV`，核对雷达标记与实际听感。 |
| 已验 · 交叉 | **渗透结果应分别通知攻守双方。** 按 `src/building.cpp:8574–8655`、`src/revent.cpp:70–88,405–445` 和 `evamd.ini:1165–1195,1283–1338`，成功进入后按实际结果播报，事件可定位，显示期为零。此前实战包已能结算停电、窃款、科技和雷达重盖，双方缺少可区分的结果反馈。 | [`submitted_entry_and_transfer_only_notify_the_two_participants_on_success`](../../crates/engine-client/src/window/audio/alerts_tests/intelligence.rs) 已让间谍进入电厂、矿厂、雷达和科技中心，验证双方各收到一次相应提示、Space 指向目标，第三方无消息。间谍接近目标时仍保持静默，结算下一帧不重复播报。中途取消无通知，卫星有效时只留位置，不误报雷达重盖。待实机试听三阵营语音及同帧多处渗透时的播放次序。 |
| 已验 · 交叉 | **反潜警报只在新发现时登记。** `src/techno.cpp:8515–8546,8753–8761`、`src/revent.cpp:70–88,405–445` 要求已探测、非盟友且未被迷雾遮住的隐蔽目标以青色提示。`rulesmd.ini:473–475` 规定 6 格抑制。此前持续接触也会重复触发。`extenginerules.ini:37–38` 只规定语音间隔，零售 `evamd.ini` 没有对应录音，默认不新增语音。 | [`destroyer_sonar_distinguishes_new_contacts_from_continuous_observation`](../../crates/engine-client/src/window/audio/alerts_tests/intelligence.rs) 已验驱逐舰初次探测敌潜艇、持续观察、失联重获、雷达停用及切换观察方的定位记录，并核对雷达标记颜色、半径和静音配置。连续观察同一目标只登记首次发现，失联后再次探测才重新登记。待实机检查多艘潜艇相距恰好 6 格时的抑制边界及 Space 定位。 |
| 已验 · 交叉 | **最后一座卫星离场时按原主现有视野重建黑幕。** `rulesmd.ini:12216,12226` 规定 `GASPYSAT` 需要供电。`src/house.cpp:6656–6686`、`src/map.cpp:5745–5772` 在最后一处来源消失时清除探索并重建可见区。此前按 [D15](../milestones/m10-04-11-combat-and-production-audit.md#evidence) 保留远处地形，卖掉最后一座仍能看到远格。手动断电或全局亏电应保留探索记忆。 | [`last_satellite_rebuilds_shroud_from_physical_sight_for_the_former_owner`](../../crates/engine-client/tests/yr_core_equivalence/support/satellite.rs) 在经典黑幕和动态迷雾下三路验证逐座卖出、移除及工程师接管，近处仍可见，远格回黑。另验断电、恢复和雷达渗透。停电后远格在经典模式仍可见，在动态模式变雾。卫星在线时渗透雷达不会重盖。毁损用直接移除模拟，待实机以武器摧毁并核对多方视野。 |
| 已验 · 交叉 | **科技设施失守和普通建筑易主都应通知相关玩家。** `src/building.cpp:3890–3907` 区分需工程师的科技设施由谁失去、由谁取得，普通建筑登记占领事件。`evamd.ini:1165–1195,1409–1414` 给出相应语音。此前只对科技设施的新主人提示，原主人失守及普通建筑接管缺少通告。 | [`submitted_entry_and_transfer_only_notify_the_two_participants_on_success`](../../crates/engine-client/src/window/audio/alerts_tests/intelligence.rs) 已让工程师接管秘密实验室和间谍卫星，核对成功前静默、双方消息、声样及 Space 定位，第三方不获通知。实验室取得与失守使用不同声样，普通建筑按占领事件分别定位。保留[秘密实验室验收](../milestones/m10-skirmish-acceptance.md#batch-f)。待实机复测临时心控、归还中立或恢复视野时是否误报易主。 |
| 已验 · 表现 | **单位损失只报本方真实伤亡。** `rulesmd.ini:10669,10717`、`evamd.ini:1109–1115`、`src/foot.cpp:2072–2078`、`src/building.cpp:5306–5312` 区分子机离场、建筑受击与作战单位阵亡。此前混合移除把一次真实损失报了六次。 | `mixed_removals_report_only_a_real_local_loss` 已验同帧含敌车、建筑、舰载子机、工程师消耗和研磨，只有本方阵亡单位收到一次 064。实战入厂只派发一次 `bgrinda`，卖出有独立反馈。待现场听验视野外损失及同帧高优先级播报的打断顺序。 |
| 已验 · 表现 | **按实际队首变化播报生产进度。** `src/sidebar.cpp:2371–2499`、`src/house.cpp:1220–1224`、`rulesmd.ini:781`、`evamd.ini:989–1025,1053–1059,1095–1101,1123–1129`。过去首训误用建造语音，未分清追加、暂停、撤单及开工后停付。 | `radio_follows_the_active_order_for_each_side` 已验三阵营首训 066、暂停 056、恢复 066、撤单 051、造车 052、完成 062，追加和取消队尾静默。有生产设施时余额 100 不报、99 提醒，间隔 1800 帧，补款续工不重复报开工。待现场听验快速连点下的排队顺序。 |
| 已验 · 交叉 | **扣款才开修，欠款留站，修满离站。** 原先漏报，曾误将支付失败当作离站。见 `rulesmd.ini:33–36,2999`、`src/building.cpp:4951–5075,6864–6900`、`src/techno.cpp:1014–1046,4736–4748`、`src/infantry.cpp:717–725`、`src/house.cpp:1233–1247`、`evamd.ini:982–988,1032–1038,1060–1066,1081–1094,1151`、`soundmd.ini:3062–3064,5357–5361`。 | `service_arrival_and_final_paid_heal_are_separate_from_denial` 覆盖余额 0、2、3、6。站主收开修、复工及修满通知，途中用尽资金只通知付款方一次。补足后下一次扣款加 8 点并清除恐怖机器人。手动开关不叠播缺电，低电须有建造场，恢复后再报。待实机核对易主、`urepair` 声像及修桥定位。 |

### P2 · 动作、音效与遮挡

| 状态与类别 | 标准、源码与修前差异 | 实测结果及剩余复核 |
| --- | --- | --- |
| 已验 · 表现 | **飞行兵和谭雅按姿态、武器选帧。** `artmd.ini:14111–14114,14643–14645` 指定空中开火从 370 起，副武器站卧从 458 起，各 6 帧。`src/infantry.cpp:3035–3107` 与 `extenginerules.ini:157` 允许水上副动作。旧包漏选空中和副动作。 | `retail_animation_air_and_secondary_strips_follow_real_orders` 实测悬停、空中开火、复位及谭雅双枪与接近车辆后的副动作。同帧生灭的未授权目标不外泄。卧射和涉水已验选帧，涉水实击待验。 |
| 已验 · 表现 | **飞机飞越可见高桥时，桥面承影。** `extenginerules.ini` 的 `HeightShadowScaling` 控制缩放，`src/aircraft.cpp` 结合高度和桥跨选面。原先整帧、插帧都取桥下水面。 | `air_shadow_uses_pack_aircraft_scale_over_the_switchable_water_span` 用 ORCA、BEAG 核对断桥、复通时的阴影高度与缩放，查询前后状态哈希相同。另验桥头插帧、桥下低飞不吸附、不可见断桥不改变阴影。`retail_skirmish_flying_shadows_over_visible_broken_and_restored_bridge` 用近侧车道避开前景桥栏，在 1.25、1.375、1.5、1.75 倍分别取样。`SHAD` 低飞投在桥下，`ORCA` 跨过破口后重新投到下一段，工程师修复后 `BEAG` 投在桥面。相同视角只去掉该机阴影重画，八组在错误高度均无差异。连续手动缩放待复测。 |
| 已验 · 表现 | **发射轴随连射交替侧偏。** `artmd.ini:217,868–879,929,989–990`、`src/techno.cpp:627–629` 指定辐射工兵横移 25、盖特坦克前移 140，曾错用 −25、160。`rulesmd.ini:24017–24019`、`soundmd.ini:972–973` 要求部署实际放射时发声，关闭径向波。 | 八向核对上述枪口及光棱、夜鹰、盖特机炮。`pack_deployed_field_reports_every_real_discharge_once_and_stops_on_release` 验证第 0、360、840 帧各触发一次，原地重新部署不误响。[交火联验](../milestones/m10-5-in-game.md#integration)分开对地弹、对空弹、直击和有飞行时间的机枪弹。远近对位和听感待验。 |
| 已验 · 表现 | **巨炮独立后坐和转动声。** `rulesmd.ini:12419–12425`、`soundmd.ini:2202–2206` 指定炮塔行程 0、炮管 8。`src/building.cpp:1027–1041`、`src/techno.cpp:2426–2440,9328–9369` 分管绘制、旋转声与后坐。旧包缺后坐与旋转声。 | `retail_animation_grand_cannon_tracks_and_resets_between_actual_shots` 实测追踪移动目标，两发均按 3、3、40 帧压缩、保持、复位。已验转动声独立启停。跨遮挡投影、距离与实际听感待验。 |
| 部分 · 表现 | **狂兽人击杀普通步兵触发地面特殊死亡。** `rulesmd.ini:571,27553`、`artmd.ini:15534–15537`、`src/infantry.cpp:320–417` 指定 `BRUTDIE` 和 `InfantryPsyCrush`。`src/anim.cpp:1051–1054`、`src/smudtype.cpp:241–279,324–354` 约束焦痕。旧包漏接焦痕，重绘还会重复死亡。 | `retail_battering_plays_one_ground_death_for_one_actual_kill` 实击 `E2` 只播一条 60 帧地面死亡，音效起止各一次，第 30 帧留痕。按原生地表筛选，未复现旧瓦片标记与随机图池。再用计数器设置精英攻击者，在原格击杀 `ENGINEER` 保留已有焦痕，矿地击杀不留痕。`ADOG` 走自身的 `Die1`。尚未覆盖所有变形条件。 |

<a id="freeze-evidence"></a>

### M10 冻结前已改项及复测范围

本地 `G20-permits4` 定向回归 22 项通过，覆盖下列权限、传送、海战与分段导弹用例。[无设备音频验收](../milestones/m10-skirmish-acceptance.md#g20)与[事件触发用例](../../crates/engine-client/src/window/audio/alerts_tests.rs)分别检查解码和收听权限。以下 21 行记录冻结前已改的部分，右栏列出已测边界和需延伸的组合。

| 状态与类别 | 已修订范围 | 仍需核对 |
| --- | --- | --- |
| 已验 · 逻辑 | **心灵控制器已分离群体接收和点选权限。** `src/ion.cpp:744–766`、`src/cell.cpp:434–458` 检查地面占用，排除建筑、心灵免疫、铁幕、`BalloonHover` 和空中对象。`rules/superweapons.ini::Filter_DominatorCandidates` 改查 `Superweapon_StaysAloft` 与实际层，`rules/units/fleet.ini` 已给海豚 `Control_Susceptible`。 | [接收阶段用例](../../crates/engine-client/tests/yr_core_equivalence/authority.rs)已验未探测的 `SUB/BSUB/DLPH` 与落地 `SHAD/HIND` 易主，`SQD/JUMPJET` 保持原主。`HIND` 为扩展样本。[完整充能与内外圈](../../crates/engine-client/tests/yr_core_equivalence/support/strategic.rs)另测基地车。待验旧控制解除和永久标记。 |
| 已验 · 交叉 | **雷鸣潜艇显形后的普通点攻已改按隐形状态判断。** `rulesmd.ini:22759,22822–22831` 的鱼雷保持隐身，巡航弹沿用 `src/weapon.cpp:88,158` 显形缺省。`src/techno.cpp:490–507,3218–3228` 的 `NavalTargeting=0` 在目标仍隐形时拒绝。`rules/combat.ini::Filter_GroundCombatants` 和 `rules/weapons/control.ini::Filter_UnboundUnit` 已改查 `Unit_SilentRunning`。 | [岸边点攻预览](../../crates/engine-client/tests/yr_core_equivalence/authority.rs)已验犀牛在发射前拒绝、巡航弹提交后获准、55 帧后再次拒绝。另验尤里、自动索敌和只有声呐识别的潜艇。保留[既有 50 帧重隐窗口](skirmish-parameters.md#m10-3-d)。 |
| 已验 · 逻辑 | **超时空步兵可随传送移动。** `rulesmd.ini:4118,4187,4686` 和 `src/super.cpp:630–669` 区分可传送与其他有机体。`rules/superweapons.ini` 用 `Superweapon_PhaseTraveler`、`Superweapon_VulnerableToShift` 与 `Superweapon_SurvivesShift` 分流，保留有机身份。[传送回归](../../crates/engine-client/tests/yr_core_equivalence/support.rs)已验证 `CLEG/CCOMAND/CIVAN` 到达，普通 `E2` 死亡。 | 另测铁幕、同格多人、目标失效及突变资格。空水面与占格阻塞见上方 P0。 |
| 已验 · 逻辑 | **两种保护已共用操作准入。** `src/super.cpp:759–765`、`src/techno.cpp:9064–9072` 让两种保护共用铁幕计时。`src/capturemanager.cpp:166` 和 `src/temporal.cpp:392` 拒绝受保护目标。`rules/superweapons.ini::Superweapon_ProtectedTarget` 已合并铁幕和力场护盾，`rules/weapons/control.ini::Control_CanTake`、`rules/intelligence.ini::Filter_Warpable` 都检查 `Superweapon_Unshielded`。 | [准入用例](../../crates/engine-client/tests/yr_core_equivalence/authority.rs)已验 `GAWEAP` 上 750 帧铁幕与 500 帧力场互相替换、心控与抹除的预览拒绝及到期恢复。另测持续引导中途加盾。 |
| 已验 · 交叉 | **工程师、间谍和 C4 已加保护检查。** `src/infantry.cpp:894–915,1528–1544` 在进入和安放时检查铁幕。`rules/economy.ini::Filter_CaptureTargets`、`rules/intelligence.ini::Filter_EnemyFacility` 与 `Filter_SabotageSite` 已检查 `Superweapon_Unshielded`。`Ability_PlantC4` 仍按邻格提交。 | [保护回归](../../crates/engine-client/tests/yr_core_equivalence/authority.rs)已验三种上下文指令随保护失效恢复。另测最后一格加盾、进门后才保护，以及 `rulesmd.ini:829` 已放置 C4 的 27 帧倒计时。 |
| 已验 · 逻辑 | **间谍卫星已接工程师占领入口。** `rulesmd.ini:12227` 的 `GASPYSAT` 明确 `Economy_Capturable=true`，见 `src/builtype.cpp:1096`、`src/infantry.cpp:757,2256,2458`。`rules/buildings.ini::Structure_LabOwnership` 已挂在卫星上，落位后授予 `rules/economy.ini::Filter_CaptureTargets` 要求的 `Economy_Capturable`。 | [卫星占领回归](../../crates/engine-client/tests/yr_core_equivalence/authority.rs)已验工程师入内、建筑易主及工程师消费。另测多工程师模式、裂缝与联盟视野交接及途中目标被毁。 |
| 已验 · 逻辑 | **已移除四座免疫建筑的尤里改点攻资格。** `src/builtype.cpp:407` 给建筑默认心控免疫，`src/techtype.cpp:921` 保留未改写的值，`src/capturemanager.cpp:150–155` 排除免疫目标。`rulesmd.ini:11970,12208,12797,13559` 的 `GAOREP/GASPYSAT/NAINDP/NACLON` 沿用默认值，`rules/buildings.ini` 和 `rules/production/yuri.ini` 已撤下其 `Control_OpenSite`。 | [手动点攻预览](../../crates/engine-client/tests/yr_core_equivalence/authority.rs)已验四座设施拒绝并对照 `GAWEAP` 放行。实际车厂归还与订单归属见[心控用例](../../crates/engine-client/tests/yr_core_equivalence/control.rs)。 |
| 已验 · 交叉 | **六座战略设施按真实落位公开视野并发一次通知。** `rulesmd.ini:12297,12333,13058,13101,13814,13847` 与 `src/building.cpp:3337–3373` 规定 `RevealToAll`。`rules/superweapons.ini` 已配置 `Vision.Public`，`sim/world/fog.rs` 按来源分发，`sim/world/presentation.rs` 区分盟友与敌方。 | [逐设施回归](../../crates/engine-client/tests/yr_core_equivalence/authority.rs)已验蓝图不发、落位一帧、己方及无效观察方不发、移除后转雾。`audio/alerts.ini` 已绑定 `Discovered`。[核弹井三方用例](../../crates/engine-client/src/window/audio/alerts_tests.rs)已确认盟友可定位、敌人多一次发现播报、后续帧不重播。其余设施和切盟后的连续画面留待复测。公开计时仍只给进度。 |
| 已验 · 交叉 | **公开发动事件只随真实提交发出。** `rules/superweapons.ini` 六项配置 `PublicActivation`。[两次选点](../../crates/engine-client/tests/yr_core_equivalence/support.rs)与[核弹释放](../../crates/engine-client/tests/yr_core_equivalence/support/strategic.rs)已核对提交前无广播、成功一次，未授权观察方不收。`audio/alerts.ini` 和 `audio/eva.ini` 将本方就绪与公开发动分开。 | 逐项联验低电暂停、复电、撤销与重新进入视野。`src/super.cpp:331–364,593–594,673–721,897–901,969–971` 区分就绪和发动。零售 `evamd.ini::EVA_PsychicDominatorActivated` 三方均为 `Dummy`，此项保持静音。 |
| 部分 · 交叉 | **己方与盟友基地告警增加独立入口。** `src/house.cpp:1367–1390` 区分己方基地、矿车和非中立盟友基地。`engine-client/src/session/cues.rs` 已拆出盟友标志，`audio/alerts.ini` 绑定 `AlliedBaseUnderAttack` 与 `BaseAlarm`，参照 `rulesmd.ini:624`、`soundmd.ini:3016–3019`。 | 已按合成受击回执核对本方、盟友基地和矿场的选音，盟友普通单位与矿车静音。待按同一场攻击从多方实际收听，覆盖切盟、雾中、相邻抑制和 Space 定位。 |
| 部分 · 表现 | **卫星上下线与侦察机快门已绑定音效。** `rulesmd.ini:619–620,746–747` 和 `soundmd.ini:2258–2263,5511–5516` 指定 `bspyon/bspyof/vspysnap`。`rules/buildings.ini::Structure_SpySatWatch` 与 `rules/support.ini::Ability_Survey` 已处理视野，`audio/alerts.ini` 已绑定 `Specialist_SatelliteCoverage` 进出与 `Support_SurveySnapshot`。 | `Support_SurveySnapshot` 的触发用例已选到 `vspysnap`。继续按 `src/house.cpp:6656–6686` 核对本方首个有效来源上线、最后来源离线各播一次。按 `src/aircraft.cpp:648–693` 接近目标时每 16 帧检查拍摄，进入 3 帧掠过阶段只更新视野。检查尚未进入摄影范围、失去飞机与未授权观察者。 |
| 已验 · 交叉 | **武装直升机部署炮已去掉重复挂点。** 旧配置两发偏移均实测为 `399,−3,500`。`rules/units/soviet.ini` 的 `SCHP_FormDeployed` 移除实体偏移，`rules/weapons/soviet.ini::Motion_Shell160mm` 单独按 `artmd.ini:1008` 设 `210,0,290`。[升降与开火回归](../../crates/engine-sim/tests/m10_3_c1_schp.rs)七项通过，按朝向验证水平 210、高度 290。 | 另看车体与目标异向、近坡、桥头及空中机炮 `0,0,50` 的可见枪焰。其他弹体仍需核对 `sim/combat/weapons/origin.rs::weapon_muzzle_pose` 和 `sim/combat/projectile.rs` 是否叠加偏移。 |
| 已验 · 交叉 | **可见核爆已进入最近事件历史。** `visuals/hud/tactical.ini` 用 `LocateEvent=Superweapon_NukeBall` 单独配置。`window/display.rs` 先按观察者迷雾过滤，再分别提交历史记录和雷达脉冲。与 `src/bullet.cpp:598–604`、`src/revent.cpp:48–88,147–151,232–240,405–422` 的定位和绘圈分离相符。 | [历史与雷达分流用例](../../crates/engine-client/src/window/minimap/tests_fog.rs)通过了可见、遮蔽、断电及观察方切换。仍需实际核弹落地按 Space，核电站殉爆不得进入该历史。 |
| 部分 · 交叉 | **地面炮口、鱼雷和机载弹挂点已分开。** `rules/combat.ini`、`rules/weapons/allied.ini`、`rules/weapons/soviet.ini` 已按 `artmd.ini:826,847,899,19497` 调整坦克炮、天启副武器和巨炮。`rules/weapons/missiles.ini` 分开 `SUB/BSUB` 鱼雷和神盾双发轴，`rules/air.ini` 按 `artmd.ini:748,756,1128,1133` 分出 `Motion_EagleMissile/Motion_SortieMissile/Motion_DeckMissile`，`ORCA` 取 `FALC`，无定义的保留零偏移。 | [三路武器用例](../../crates/engine-client/tests/yr_core_equivalence/armament.rs)覆盖巨炮固定轴，[巡航弹用例](../../crates/engine-client/tests/yr_core_equivalence/launches.rs)覆盖两级双挂点。仍要对各机型、矿车、鱼雷、旋转炮塔逐发比朝向、发射坐标、枪焰与抵达帧。只读 `FireFLH` 无法验证实际弹体起点。 |
| 部分 · 表现 | **晋升动画和三方语音已绑定。** `extenginerules.ini:305,307` 两级均用 `Rank_Veteran`，`visuals/hud/tactical.ini` 绑定 `RankRise` 和精英闪烁 150 帧，`audio/announcements.ini` 按阵营播报。[逐帧回归](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/selection/marks.rs)覆盖晋升后跟随一次。 | 另核对本方的位置音效。`src/techno.cpp:2441–2454` 还调用 `rulesmd.ini:622–623`、`soundmd.ini:3000–3013` 的 `gupgrad1`，预延迟 400 毫秒、音量 50、同时限 1。初见高阶对象、敌方晋升和切观察方均不补播。 |
| 口径 · 交叉 | **双发导弹的齐射节奏是现有预设选择。** `src/spawnmanager.cpp:171–204` 按宿主的 `MissileSpawn` 决定管理器间隔，`rulesmd.ini:11389,11429,11472` 标在子弹体。`rules/weapons/missiles.ini` 的无畏、雷鸣分别间隔 9、1 帧提交，见[原有取舍](skirmish-parameters.md#m10-3-d)。 | 区分提交、离架、尾迹、补弹各自的时间。`extenginerules.ini:953–974` 的 `CMISL` 关闭自定义导引，起飞间隔 24、尾迹间隔 3 仍有效。`window/visuals/animation_pool/tests/launches.rs` 核对逐弹特效，离架后各自 80 帧补弹见[发射时钟](../milestones/m10-skirmish-acceptance.md#batch-e)。 |
| 部分 · 交叉 | **同帧订单反馈。** `window/loop_events.rs` 按序号取 `rejection`，`window/audio.rs::submitted` 只在该订单缺款时发 `Funds`。见 [回执隔离用例](../../crates/engine-client/src/window/audio/pack_tests.rs) `receipts_isolate_owner_feedback_from_same_frame_requests_and_installments`。 | 本方成功暂停、撤单或改集结点，同帧同方或敌方其他订单停付。比对实际暂停、退款、落点与 `ORDER REJECTED`、EVA。本方因满额被拒也不得误报缺款。 |
| 部分 · 逻辑 | **军衔属性与击杀奖励。** `rules/veterancy.ini` 已按五种基础能力分组，`yr-core/rules/veterancy.ini` 区分基础与追加状态，并按目标军衔计价。依据 `rulesmd.ini:21–27`、`src/techno.cpp:3463,3837,4866,5160–5190,8479–8486` 和 `src/foot.cpp:2683`。`ASW/HORNET` 的 `YRReplaceLosses` 已传入 50。 | `GI` 自老兵起、`HARV` 自精英起才享受射击间隔 ×0.6。分开验火力 ×1.1、速度 ×1.2、受伤 ÷1.5、无新增视野。[三路击杀用例](../../crates/engine-client/tests/yr_core_equivalence/armament.rs)已验普通、老兵和精英目标的击杀价值分别为造价的 1、2、3 倍。同盟为零，乘员、母舰、驻军和飞机不得重复领奖。 |
| 部分 · 逻辑 | **精英换装。** 实战包本轮已补 30 组精英分流。`rules/combat.ini`、`rules/economy/mining.ini` 区分 `20mmRapidE/Ability_FieldCannonElite` 与普通矿车机枪，`105mmE` 换弹头与连射，`rules/air.ini` 的 `MaverickE/Maverick2E` 分开投弹。参照 `rulesmd.ini:23194–23199,25018–25027,25234–25246,25432–25437`。 | [犀牛晋升用例](../../crates/engine-client/tests/yr_core_equivalence/armament.rs)已验换装保留原开火期限，精英双发间隔 4 帧。另验换装和倍率叠加。矿车普通 30 伤害、20 帧、5.5 格直击，精英基础 50、50 帧、5.75 格、有弹道。灰熊精英两发，飞机射程 6→9。`Crate_Trainable=no` 的 `IVAN/BPLN` 不因存在武器名获得晋升，狂兽人两级武器异名同参。 |
| 部分 · 逻辑 | **盖特与海豚的基础伤害。** `rules/weapons/yuri.ini` 已取消盖特二、三段对空精英误降为 25 的分支，按 `rulesmd.ini:22949,22975,24870,24896` 共用 30/40。`rules/weapons/naval-guns.ini` 的 `SonicZap/SonicZapE` 按扫掠伤害 10/15 分流，见[声波与神盾回归](../../crates/engine-client/tests/yr_core_equivalence/naval/sonar.rs)。 | 核对普通和精英的转速阈值、每发实际伤害及失去目标后的重置。声波按扫过目标逐帧核对，区分伤害基值、军衔加成和连续命中。 |
| 部分 · 交叉 | **奴隶矿场的自愈与转向。** `rulesmd.ini:9075,9078,13286,13319` 两形态均为 `ROT=5`、`SelfHealing=yes`。`rules/economy/mining.ini` 的 `SMIN` 初始挂 `State_Regenerating`，`YAREFN` 落位后施加同状态，`FixedTurret.ROT` 已改为 5。 | 普通受损矿场展开后无维修时每 14 帧恢复 1 点，满血封顶。收放、升精英及切换反向目标均要核对自愈次数、炮塔角与第一发。参照[经验继承](../../crates/engine-client/tests/yr_core_equivalence/links.rs)和[初始朝向](../../crates/engine-client/tests/yr_core_equivalence/field/acquisition.rs)。 |

<a id="input"></a>

## 鼠标、键盘与命令

M10.5 的经典操控依据 `ra2-decomp/src/scroll.cpp:405–411,476–503`、`src/display.cpp:1691–1711,1744–1778,1827–1868` 和 `src/tactical.cpp:2570–2594`。见 [controls](../../crates/engine-client/src/window/controls/) 和[界面手册](../manual/08-interface-and-controls.md)。下列回归用客户端实际输入处理和会话验证命令，未注入操作系统鼠标事件。

| 状态 | 对象 | 当前行为与差异 | 如何复验 |
| --- | --- | --- | --- |
| 已验 | 左右键与强攻 | 普通启动与本地 `-SPAWN` 默认左键选择和下令，右键轻点先取消目标模式，再取消选区。已移除旧的右键下令开关。Ctrl 强攻先取可见实体，再取指向的可见表面 | [改绑与命令](../../crates/engine-client/src/window/controls/continuous/devices.rs)验证侧键选择、改绑强攻、攻移和编组。仍要用桥面、桥下、雾中目标在同一像素复查拾取和实际伤害 |
| 部分 | 规划及路径点 | Shift 可追加命令。Z 开始编辑巡逻路径，再按 Z 或 Enter 提交，Esc 放弃草稿。底栏规划槽保持禁用，未提供完整的分步执行和撤销 | 分别检查移动、攻击、提交巡逻和取消目标模式后的实际任务，不能只看路径线 |
| 已验 | 单选、框选与同类选择 | 修前框选后立即点地，第二次按放偏移 5 像素可清空选区。现在无 Shift 且真正框空时按松手点下令，框到对象但筛选后无合格成员时不补发。双击不扩选同类，按住 T 可连选。`RangeVisibility=All` 可只读查看获准识别的非己方 `GAGAP/NAPSIS/NAPSIS_OnMap` 范围，不进入编组或触发选中声 | [首令回归](../../crates/engine-client/src/window/controls/continuous.rs) `box_then_first_ground_order_preserves_units_without_redraw` 覆盖 0、4、5、6 像素及斜向偏移，均保留两车且只发一次移动。另验折返、Shift、连续换队和 12 帧回放。实窗复测设施失去视野及身份变化后撤圈 |
| 部分 | 编队与命令线 | 十个数字编组支持保存、召回、追加与居中，可分别改绑。默认 F 拖编队线、O 锁定队形。停止、散开按下时记录执行成员 | `stop_and_scatter_snapshot_members_at_key_down` 与 `consecutive_orders_capture_the_current_team_then_replay_every_tick` 已验切队后不串令。仍需比较移动、攻击移动和中途改令的实际队形，复测目标模式下拖线与锁定落格 |
| 已验 | 主动滚屏、缩放和指针 | 指针停在屏幕边缘不再自动滚屏。右拖以按下点为原点，偏离后停住仍持续滚动，回原点、松手或失焦即停，拖动不会取消选区。可改用中键。滚轮默认平滑缩放，可改即时，缩放和滚屏速度独立。方向与热点参照 `src/scroll.cpp:547–576,636–735`、`src/mouse.cpp:596–604` 和 `extenginerules.ini:376–384` | `stationary_drag_scroll_is_clock_based_and_a_drag_never_cancels` 在 30、60、144 FPS 模拟两秒位移一致。`mid_zoom_box_and_first_ground_click_use_last_presented_geometry` 验证过渡中按已显示画面选取。另验四边四角静止、滚轮反向与热点。跨侧栏、雷达拖动和贴边放置仍需实窗复测 |
| 已验 | 快捷键与输入归属 | 原先 F1–F4 书签和 F6/F7 调速绕过改键表。参照 `src/init.cpp:3719–3941,4182–4190`、`src/options.cpp:489–526` 和 `src/mainloop.cpp:628–648`，四组视角的保存与调用可分别改绑，调速、暂停、静音、聊天、信标和 Tab 外交也共用动作表。游戏控制或 Ctrl+K 录入组合键、鼠标键与滚轮。Esc、诊断和系统组合保留 | `edit_is_staged_conflict_checked_and_round_trips` 已验冲突、解绑与读回。[弹窗切换](../../crates/engine-client/src/window/controls/continuous/devices/modal.rs)已验松开 Tab 不撤掉按钮。[书签与时钟用例](../../crates/engine-client/src/window/controls/continuous/devices/shortcuts.rs)已验按显示画面保存战术中心、重绑、锁帧与输入隔离。重启后的实窗按键和焦点恢复另验 |

<a id="hud-ui"></a>

## 侧栏、文本与局内提示

M10.5 沿用原版面板和按钮，重新安排局内弹窗。按 Esc 或点选项按钮后，可从“游戏控制”调节游戏速度、滚屏、缩放和提示，进入声音、键盘与鼠标、显示页。Esc 逐层返回，放弃对局须确认。参照 `ra2-decomp/src/goptions.cpp:65–90,205–221,319–343` 和 `src/gamedlg.cpp:97` 的窗口 181、3003、182。`retail_skirmish_pack_canvas_countries` 在 `XMP29U2.MAP` 离屏核对三阵营控件、原图和盟蓝、苏红、尤紫的按钮像素。见[菜单检查](../../crates/engine-client/src/window/visuals/skirmish_tests/render/menu.rs)、[UI 画布](../../crates/engine-client/src/ui_canvas/)、[M7 验收](../milestones/m07-interface-acceptance.md)和 [M8 操作回归](../milestones/m08-combat-acceptance.md#m8-e23-tools)。

| 状态 | 对象 | 现有能力 | 保留差异或复验条件 |
| --- | --- | --- | --- |
| 已验 | 生产图标 | 时钟、数量、暂停、READY、禁用原因与图标资源有单独检查 | 灰色预览不得生成订单或扣费。生产许可由技能准入决定 |
| 待验 | 队列手势 | 支持普通入队、取消和待放 | 按下与释放跨控件、暂停后撤销、Shift 批量、Ctrl 无限和 Alt 插队分别实测。无真实订单状态时不画无限符号 |
| 部分 | 电力、资金与操作模式 | 电力柱、资金跳字、维修、变卖和切换电源已有入口，断网时电力柱与低电 EVA 统一按有效供电计算 | 断电恢复、目标易主、按空地退出与失焦重入仍需核对光标和现场声音。见 [DISK D5](skirmish-parameters.md#disk-power) |
| 部分 | 提示和消息 | 有战场名称、价格、按键及有界消息队列 | 对照普通控件延时、文字溢出、队列原因和低分辨率遮挡。屏上旁白与聊天消息另需来源 |
| 部分 | 字体和本地化 | 原先英文、数字优先走点阵。现在按用途分别选字和回退，正文、快捷键默认用高清系统字体，资金和倒计时优先 `GAME.FNT`。原版加载见 `src/bittext.cpp:309`，用途分流与独立字号为 Atomic 扩展 | `font_roles_validate_independent_fallback_lists` 检查独立覆盖和非法引用，`font_cjk_font_rasterizes_distinct_characters` 验证汉字字形，`fractional_canvas_text_uses_matching_measurement_and_clipping` 验证非整数倍率下的测量与裁剪。Windows 与 Linux 仍需以中英混排、长昵称、9999→10000 和 02:37 比较测量与裁剪。复杂整形、双向排版和复数目录未覆盖 |
| 部分 | 窗口、布局与倍率 | 侧栏每行保留两枚生产图标，进度图随阵营，缺图用对应色细条。窗口可选分辨率，无边框跟随桌面，切换后 12 秒未确认自动恢复。按实际像素高度和 `WorldHeight=720` 计算战场基准，保留玩家缩放和战术中心。界面、字号、指针分别从自动值调整，热点跟随指针 | [视口回归](../../crates/engine-client/src/window/viewport.rs)验证高度与超宽适配、暂停时确认倒计时。[输入回归](../../crates/engine-client/src/window/controls/continuous/devices/modal.rs)模拟最小化、失焦、切到 1080p、4K、3440×1440 后旧松手无效。另验[三阵营 12 个页签](../../crates/engine-client/tests/presentations/skirmish_pack_canvas.rs)。真实跨屏 DPI、普通启动和本地 `-SPAWN` 中的反复切换仍待手测 |

<a id="radar"></a>

## 小地图与战术雷达

入口见 [minimap](../../crates/engine-client/src/window/minimap/) 和[雷达里程碑](../roadmap.md#m7-2)。Base 对照 `src/render/radar/terrain.rs`、`events.rs`、`tracker.rs`、`src/sim/radar.rs`。

| 状态 | 对象 | 差异与判定 |
| --- | --- | --- |
| 部分 | 地形投影 | 已有 TMP 双色底图、高度与迷雾。仍需对比非方形地图的有效区、边缘裁剪、同 XY 不同高度，以及矿物、墙、桥和地表覆盖物对底色的贡献 |
| 待验 | 对象追踪 | 地形探索记录、最后可见建筑和当前可见活动单位是三种不同权限。核对隐形、伪装、非矩形建筑与目标离开视野后是否保留错误像素 |
| 部分 | 事件与轮巡 | 已有事件去重、可见时间和最近八条记录，Space 间隔达到 1600 ms 后从最新项重启。对照 `src/revent.cpp:48–88,405–422` 的 17 类事件，按[实际触发源](#priority-checks)核对。普通战斗、基地与矿车受击取紫色，隐形探测取青色，超武侦测与信标取黄色。`window/minimap/mod.rs` 多类脉冲仍共用 `visuals/hud/tactical.ini` 的 `RadarColor` |
| 待验 | 点选、外壳和声音 | 比较小地图与主视口的可用动作、雾区提示、光标帧、拖动和摄像机边界。断电、恢复和换观察方时不得保留实时情报 |
| 取舍 | 扩展雷达 | 高清底图和可访问性选项归 [M16](../roadmap.md#m16)。额外显示不能绕过当前观察权限 |

<a id="visuals-world"></a>

## 战场画面与场景提示

查 [M6 表现验收](../milestones/m06-skirmish-acceptance.md#m66d)、[M8 连续帧](../milestones/m08-combat-acceptance.md#m8-e) 和 [M9 地图](../milestones/m09-map-and-naval-acceptance.md)。Base 对照 `src/render/selection_overlay.rs`、`src/app/presentation/ui_overlays.rs` 和 `src/app/presentation/instances/`。

| 状态 | 主题 | 目前能验证什么 | 仍需关注 |
| --- | --- | --- | --- |
| 已验 | 血条与选框 | 步兵 8 格、车机 17 格、建筑沿边排列。黄色和红色阈值含 50% 和 25% | 缩放时血条、编队号、军衔与载荷标记相对位置保持一致。敌方载荷不外泄 |
| 部分 | 世界标记 | 已接指令线、集结线、范围圈、修理与电力提示、实际入账飘字和[本方主厂标记](#priority-checks) | 生产内容文字、舰载槽和吸收仓 Pip 仍须核对各自的公开状态。赏金按启用配置单验。心控连线仅在两端可见时绘制，临时与永久标记分开。无正半径时不画圈 |
| 已验 | 心灵探测器 | `NAPSIS/NAPSIS_OnMap` 限获授权一方接收敌方最后目的地在探测范围内的行动线及核弹落点警示，不授予单位或地形视野。[行动线与授权](../../crates/engine-client/tests/yr_core_equivalence/identity/signals.rs)和[逐帧离屏用例](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/sensors.rs)分别核对命令与显示 | 复测 15 格边界、追加点移出、切换同盟、停电与拆除时的清除，核弹 `PSIWARN` 的新图案见下行。主动揭幕和范围反隐分别验收 |
| 口径 | 核弹预警图案 | **玩家指定默认使用独立的 `psiwarn.shp` 和 `anim.pal`，索引 0–14 每帧 1 个逻辑帧，循环 15 帧。** 这项显示选择覆盖标准 `artmd.ini:16292–16304` 的 `PSIWARN Image=MOUSE`。原始零售定义无 `Image` 改写，`src/animtype.cpp:225–245` 按节名取 SHP。标准表的 `mouse.shp` 第 78–87 帧与 `extenginerules.ini:349` 的 `DesolatorDeploy=78,10,4` 共用绿色辐射标志，普通指针仍取 `mouse.sha`，没有证据表明核弹预警调用第 191–198 帧的感叹号 | 旧十帧的对照只证明鼠标两份素材对应帧的索引与边框相同。`visuals/hud/tactical.ini:94` 已启用独立动画。`retail_intent_lines_need_power_and_the_impact_warning_loops_all_ring_frames` 通过，15 帧非空互异，第 16 帧回到首帧，切换观察方清空。图案选择不改变发送权限与落点。 |
| 已验 | 雾边与遮挡 | 有逐像素迷雾、建筑残影、VXL 主体与阴影时钟、坡面深度和桥隧遮挡回归 | 用连续帧观察阴影接缝和洞口换层。静态截图只证明该帧正确 |
| 部分 | 战损与地表 | 受击、建筑火点、碎片、运行期弹痕、矿图密度、岸波已有绑定 | 原地图预置 `[Smudge]` 与命中时生成的弹痕要分开查。复核覆盖物顺序、同格替换、容量和战区缺图 |
| 部分 | 特殊效果 | 有线尾、光束、粒子、瞬态光和炸弹标记 | [战略天色与核爆时序](../milestones/m10-ability-acceptance.md#nuke-timing)已有离屏样例。伪装已验证授权输出，仍需连续画面复验换装、伊文炸弹计时与隐形渐变。AlphaImage、探照灯和碎片已分别用实战或夹具验证，范围见 [M10-12](../roadmap.md#m10-12) |
| 已验 · 绑定与离屏 | 飞碟吸取与激光致死表现 | 吸取时挂接 DISKRAY，断开即撤。普通人类步兵按 DiskWH 播放 NUKEDIE | 见 [P1](skirmish-parameters.md#disk-infdeath)、[P2](skirmish-parameters.md#disk-beam-loop)。步兵特殊动作保留单独覆盖 |
| 已验 · 离屏 | 镭射幽浮空中坠毁与落地爆炸 | 可见残骸倾斜、自旋下落 50 帧，落地触发一次 EXPLOMED，中心 25、半径 2 格伤害不变 | 见 [P3](skirmish-parameters.md#disk-crash)、[P4](skirmish-parameters.md#disk-landing-fx)。采用固定倾角 |
| 已验 | 建筑图像与占格对位（含间谍卫星） | [六战区实载复验](skirmish-parameters.md#building-anchor)每区 223 个主体和 458 个图层按各自画布对齐。三家船厂和心灵探测设施按指定文件名加载主体与建造图。机场旗帜、超时空传送仪关门层独立取中心，苏军碉堡两种受损层均在 25% 切换 | 配置、素材与帧偏移已有回归。实窗仍需复核建造、选中、受损与开合连续画面 |
| 取舍 | 建筑占地 `Footprint` 与 `Foundation` | [219 个建筑的占地核查](skirmish-parameters.md#building-footprint)中，218 个和零售枚举占格一致，含可通行租约格。`CACITY02` 按标准表完整的 20 个自定义格保留 5×4 | 旧程序对未知枚举回退到 1×1，不复刻。图像对位不改碰撞 |
| 待验 | 局内辅助 | F9 提供故障现场 | 独立截图、载入画面、视频与通信窗口不由一次 F9 回放证明。战役呈现另排 |

<a id="audio"></a>

## 音效、语音与音乐

查[音频手册](../manual/07-audio-and-eva.md)和[播放端](../../crates/engine-client/src/window/audio.rs)。Base 对照 `src/audio/vox.rs`、`voice_queue.rs`、`arbiter.rs`、`sfx.rs` 与 `src/app/match_audio.rs`。

| 状态 | 范围 | 现有路径及复验 |
| --- | --- | --- |
| 部分 | 效果音 | 屏幕声像、距离衰减和移动声源已接。核查同帧多音抢占、随机音高与音量、延迟、UI 点击和建造反馈。无声卡或静音应继续运行 |
| 部分 | EVA 和单位语音 | 已有[三方语音路由](skirmish-parameters.md#eva)、实际结束回执、行间空隙、优先级和去重。仍需比对同级排队、可打断与关键插播，以及单位换主后旧语音清理 |
| 部分 | 背景音乐 | 包内顺序循环、缺曲跳过与独立音量可用。随机、按对局阶段切换主题及额外曲库是独立选择 |
| 待验 | 可见性 | 飞行循环、移动、摧毁和[真实探测提示](#priority-checks)按获准事件复验。不可用在途制导权补齐战争迷雾中的客户端音画 |
| 已验 · 解码与事件 | 镭射幽浮吸取与坠毁音效 | 吸取维持 FloatingDiscStealLoop，死亡播放 FloatingDiscDie，落地动画起音 Explosion12 | 见 [P2](skirmish-parameters.md#disk-beam-loop)、[P4](skirmish-parameters.md#disk-landing-fx)。设备听感待现场核对 |

<a id="tech-gaps"></a>

## 生产、阵营与经济

以[开放矩阵](production-access.csv)记录玩家能否下单，以[原始注册值](unit-registry.csv)记录原版值。逐单位查[名录](skirmish-roster.md)，部署、赠送与派生关系查[附属表](unit-forms.csv)。不能根据图标或注册名推定完整可用。

| 状态 | 范围 | 结论与验证入口 |
| --- | --- | --- |
| 部分 | 特种作战 | 实战包已验证混乱改变自动索敌、合力抹除及中断、受令抬升和震击建筑。[三路行为测试](../milestones/m10-04-11-combat-and-production-audit.md#special-ops)未覆盖原版持续悬吊、摔伤、抹除全冻结或心控联验 |
| 已验 | 名录 | YR 1.001 的 1–10 级共 125 项，另有 `TechLevel=-1` 的 HIND 扩展。126 项中 120 项有基础用途，6 项作为前置，已无只读预览卡。普通心控及战略效果的[分项证据](../milestones/m10-ability-acceptance.md)另列，名录不代表全链路通过。[检查脚本](../../scripts/check-yr-roster.py)比对原始注册与生产声明，实际可用性另验 |
| 部分 | 国家与工厂 | 十国开局、实际工厂、正限额、工业折扣与情报授权已有样例。[兼容工厂与前置失效](../milestones/m10-skirmish-acceptance.md#batch-g)已测七种国家特色订单的支付、退款和拒单。手测复核被占工厂、房间开关与满额反馈。详见[经济与情报验收](../milestones/m10-04-11-combat-and-production-audit.md#entry-checks)和[逐项准入](skirmish-roster.md#summary) |
| 部分 | 盟军 | 美国空指部提供伞降，韩国单独开放黑鹰。机场有机位与返航。裂缝同时维护持续遮蔽与探索重盖，见[覆盖设施](skirmish-parameters.md#facilities)。[伪装与识破](skirmish-parameters.md#identity)已分别验证个人和区域授权 |
| 部分 | 苏军 | 陆空武装直升机沿用同一实体，HIND 四国开放属于明确扩展。区分巡航导弹显形与鱼雷隐蔽，避免以武器分类推断整个平台 |
| 部分 | 尤里 | 五人矿业、收放与补员有独立回归。坦克碉堡和驻军复用载位。[心控验收](../milestones/m10-ability-acceptance.md)与[复制和回收证据](../milestones/m10-04-11-combat-and-production-audit.md#closeout)分别记录。回收时机及载位资格见[优先复测项](#priority-checks) |
| 部分 | 经济与地图 | 默认直接入账。仓储、满仓处理和组合扩展查 [M10-2](../milestones/m10-02-economy-and-garrisons-acceptance.md)。[官方图 145 种驻军建筑](garrison-buildings.csv)和补录三种均过进驻、易主和退出回归。三类地标授权按[持有条件](skirmish-parameters.md#实验室与机群)分别验证，不代表所有中立建筑可占领 |

<a id="sim-map-physics"></a>

## 地图、运动、命中与权限

| 状态 | 范围 | 当前实现或未决条件 | 证据 |
| --- | --- | --- | --- |
| 已验 | 统一战区 | 地块集、区域外观和逻辑通行独立。同图允许混排，旧图的 Theater 提供默认外观。零售预设数量不限定地块集数量 | [混排示例](../manual/02-entities-and-world.md#mixed-tiles) · [同屏验收](../milestones/m09-map-and-naval-acceptance.md#m9-1b) |
| 已验 | 地形与覆盖物 | 区分纯装饰、阻挡、可破坏实体、资源和多层通行。逐图出现次数不代表全部特殊行为可用 | [地图统计](map-inventory.csv) · [美术资源](map-assets.csv) |
| 部分 | 桥隧与海岸 | 已有桥面与桥下分层、断修、隧道、登陆和区域重搜。还需在实际地图上观察桥头接缝、洞口遮挡、岸边装卸和跨层碰撞 | [M9](../milestones/m09-map-and-naval-acceptance.md#m9-3) · [M10-3 A/B](skirmish-parameters.md#m10-3-ab) |
| 已验 | 旧图断口转换 | 原先把高桥裂面和断头当作禁行，真正缺图处又失去维修连接。`ra2-decomp` 的 `src/overlay.cpp:409–469`、`src/cell.cpp:1075–1223` 和 `src/map.cpp:1215–1346` 分开处理覆盖物、三道通行和整跨维修。[离线转换](../../crates/engine-client/src/bin/vera-yr/maps/crossings/legacy.rs)只在相向断头、地形和长度均通过检查时补记关闭桥节。整跨达到 30 节不推定缺口，原生 `Deck` 不受此限制 | `multi.mix`、`multimd.mix` 中含高桥损伤或低桥缺口的 28 条记录均通过转换及场景编解码。保留 80 节高桥裂面、过渡和断头，补记 183 节禁行缺口，4 处桥下岩石仍阻挡地面。2 个孤立断头只告警。253 节低桥缺口保留 759 条车道的复桥图。此项只验地图数据 |
| 已验 | 高桥裂纹与断头 | `rulesmd.ini:30121–30150`、`artmd.ini:13145,13148` 登记桥图。`src/cell.cpp:1470–1537,1655–1675` 只对基帧 0、9 按坐标选 4×4 变体，阴影仍取基帧。`src/map.cpp:4109–4382,5609–5714` 按邻节换图。沿 X 递增，受损三节为 5、6、4，断开后为 8、缺口、7。沿 Y 递增分别为 13、15、14 和 16、缺口、17 | [C3Y01MD 离屏回归](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/bridge_retail.rs)在 `Y=99` 核对 14 节本体、投影和三道落点。仅 `X=66..68` 断开。工程师进入 `56,97` 维修屋后整跨复通，重载画面一致，步兵从一岸走到另一岸。维修依据见 `rulesmd.ini:16564–16577`、`src/infantry.cpp:709–742`、`src/map.cpp:4384–4572` |
| 已验 | 低桥车道与固定桥头 | `rulesmd.ini:29594–30118`、`src/overlay.cpp:180–312`、`src/cell.cpp:1570–1584`、`src/map.cpp:7286–7530,8178–8398` 区分车道图号与覆盖物名称。`LOBRDG` 和 `LOBRDB` 的后缀 27、28 表示缺口。固定端部 19、21、23、25 受损各换下一编号，修复退回原型。旧转换只给中道留恢复图，漏掉侧道 | [XMP07T4 逐道回归](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/bridge_retail/low.rs)依次修复横桥和纵桥，第一座修好时另一座仍断开。温带 `LOBRDG24` 从 `65,103` 取第 2 帧，修复后 `LOBRDG23` 从 `64,103` 取第 1 帧。两幅都按桥轴 `64,103` 定位。逐道比对通行状态和素材像素 |
| 取舍 | 毁桥概率和复桥选图 | 原版普通毁桥判定从 1 到 `BridgeStrength=1500` 抽样，结果小于伤害才生效。实战包按桥节累计最终伤害，达到 1500 才关闭。低桥修复时原版从 01–04 或 10–13 随机挑一幅供三道共用，当前包对要补回的桥身固定选 01 或 10。两者均保留车道图号 | `rulesmd.ini:816,828,2963`、`src/combat.cpp:349–459`、`src/map.cpp:8178–8398,10538–10592` · [实战包规则](../../crates/engine-client/scenarios/skirmish-pack/rules/terrain.ini) · [桥面外观](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/ecology.ini) · [地图作者约定](../manual/03-movement-and-pathfinding.md#桥梁和隧道) |
| 已验 | 武装直升机 | 降落对准、占位和展开后才允许重炮，收起结束后复飞。过渡禁射。飞行与部署模型分别校验影帧与部件 | [C1](skirmish-parameters.md#m10-3-c1) |
| 部分 | 吊运与归因 | 内舱与吊位独立，先放车再卸员。嵌套开火受每层授权约束。损失按真实死亡归因，排除救回单位 | [C2](skirmish-parameters.md#m10-3-c2) · [C3](skirmish-parameters.md#m10-3-c3) · [C4](skirmish-parameters.md#m10-3-c4) |
| 部分 | 舰载机和潜艇 | 首次成功投放扣整轮弹药，服务槽单独调度。失去检测后鱼雷冻结最后获准位置。雷鸣巡航弹按各自离架帧开始补弹，重隐采用 50 帧近似，未复刻完整淡入淡出 | [D1–D4](skirmish-parameters.md#m10-3-d) |
| 部分 | 侦察与伞降 | 已有同类雷达共享充能、科技机场末来源撤权和飞行投送。仍须核对落点异常与现场反馈 | [M10-3 计划](../milestones/m10-03-movement-and-payload-design.md) |
| 已验 · 逻辑 | 镭射幽浮 DISK 吸取选择与追击 | 指定可吸取建筑时飞到实际占格，超距不改射激光。强攻地格按地面命中处理 | 见 [D1](skirmish-parameters.md#disk-select)、[D2](skirmish-parameters.md#disk-approach)。不绕过视野与身份限制 |
| 已验 · 逻辑 | 镭射幽浮 DISK 铁幕、多碟与脱离 | 铁幕与力场护盾不阻止吸取。每目标一个连接，停止可接替，变盟断吸 | 见 [D3](skirmish-parameters.md#disk-shield)、[D4](skirmish-parameters.md#disk-multi)、[D6](skirmish-parameters.md#disk-release)。采用 L3 快速释放 |
| 已验 · 逻辑与事件 | 镭射幽浮 DISK 吸电电网与低电反馈 | 断网期间有效供电为零，生产倍率 0.5。电力柱与低电 EVA 共用供需读数 | 见 [D5](skirmish-parameters.md#disk-power)。多电厂与限时停电分别解除 |
| 已验 · 逻辑 | 坦克碉堡乘员穿透（`DiskWH`） | 装车时仅 FV 受伤，空碉堡本体受伤，点目标和强攻地格均覆盖 | 见 [D7](skirmish-parameters.md#disk-bunker)。未穷举其他弹头 |

<a id="session"></a>

## 对局、联机与外部边界

局内弹窗的暂停与输入分开处理。本地时钟下，游戏选项、放弃确认和改键会暂停对局，外交名单不暂停。放弃确认仅退出本地对局，不向其他玩家发送投降。外交参照 `ra2-decomp/src/resources/gamemd.rc` 的窗口 115 与 `src/radar.cpp:2100–2184,2283–2304,2327–2362`。启动条件见[启动协议和复现流程](testing-and-replays.md)。

| 状态 | 对象 | 保留边界与验收方式 |
| --- | --- | --- |
| 已验 | 整局胜负与退出 | 原顶部英文提示改为在战术区居中显示 `GRFXTXT.SHP` 胜利帧 2、失败帧 3，缺图用文字。见 `src/house.cpp:2789,2817`、`src/tactical.cpp:1105–1126`。本方提前淘汰只提示一次，不结束全局。整局结束后关闭弹窗、停止接令，按 `rulesmd.ini:772` 的 `SavourDelay=.1` 等待 90 个逻辑帧，EVA 忙时最多再等两秒后自动退出。[终局回归](../../crates/engine-client/src/window/outcome.rs)覆盖中立方排除、同帧全灭、限帧及录制保护。不同速度下的实窗停留、设备发声和退出交接待验，局外结果页由启动器负责 |
| 部分 | 聊天、外交与信标 | 默认 Tab 或外交按钮打开只读弹窗，替换调试列表。按公开槽位列出参与者，本方在前，每页 8 行，不列空槽与中立方。无公开姓名显示槽号。阵营旗和房间玩家色分开，关系随可信同盟变更刷新，无击杀列或玩家改盟入口。[名单回归](../../crates/engine-client/src/window/popups.rs) `diplomacy_reads_trusted_changes_live_and_respects_locked_alliances` 验证禁盟和关系变化，另用合成 32 行核对滚动边界。[本地信标](../milestones/m10-skirmish-acceptance.md#batch-f)已验 J 放置、第四个替换最早者、雷达脉冲与输入权限。[两种模式](../milestones/m10-skirmish-acceptance.md#modes)判定同盟资格与胜负。真实房间、跨端请求、聊天、信标广播与接收授权归 [M13](../roadmap.md#m13) |
| 待做 | 观察席 | 显示夹具可验证旗帜、底板和时间。真实观察者准入、视野范围、输入限制和切换清理归 [M13](../roadmap.md#m13) |
| 部分 | 现场、存档和回放 | 读取、保存、删除在游戏选项中原位灰显，`Action=Unavailable` 不读写文件。原版入口见 `src/goptions.cpp:120–155` 和 `src/loaddlg.cpp`，实际存读档归 [M12](../roadmap.md#m12)。F9 导出命令、地图和规则供无头复验，自动退出需等已受理的现场包完成。`terminal_result_counts_logical_ticks_waits_for_audio_and_honors_explicit_capture` 检查等待条件。真实落盘与交互式回放另验，现场包不提供完整鼠标轨迹或帧耗时 |
| 取舍 | 外围 | 大厅、账号、房主选图、局外战役壳和联机房间均留在外部。只读启动协议、地图转换与回放不能算成已完成联机 |

<a id="origin-classification"></a>

## 来源与取舍

<a id="origin-yr"></a>

**原版行为。** 核对实际命令、时序、可见性和数值，按有效标准化配置判定声明，源码核对触发条件。画面与听感要靠像素、录音或真人验证。不能只凭某个键存在就宣称已经复刻。

<a id="origin-ares"></a>

**Ares 能力。** 以能否组合出相同行为为准。军衔图、围墙染色、水陆换图、炸弹提示、传感播报、粒子播放、雷达外形、工厂所有者和额外科技前置分别归到已有功能域。对外保留纯 INI 和 YR-Core，禁止引入第二套运行时规则解析。

<a id="origin-vera"></a>

**VERA 专有选配。** 缩放和编队线已有实现。智能指令、额外信息提示、色觉辅助、高清雷达、平滑滚动和字幕按 [M16](../roadmap.md#m16)评估。现有局内功能独立验收，多列侧栏不纳入。

<a id="extension-review"></a>

**KratosPP 对照。** 旧审查以 `dd6bd1cb` 为样本。保留六类需要验证的组合问题，插件内部名称不成为 Atomic 接口。

| 组合问题 | 优先复用 | 需要补证的边界 |
| --- | --- | --- |
| 多来源状态 | 状态、标签、来源关联 | 各来源独立过期、复制和清除 |
| 弹体干预 | 向量运动器、目标过滤、冲量 | 反射、改向后命中权限与归因 |
| 技能控制 | 统一费用、蓄能、中断、队列 | 动态授撤与共享冷却的写入顺序 |
| 实体操作 | 按钮条件、编队、上下文指令 | 混编子组选取和命令切换 |
| 视觉组合 | 图层、动画池、粒子与碎片 | 多层变换、阴影与预算 |
| 作者接口 | 预设、受检裸键、离线编译 | 诊断、命名冲突与规则包等价 |

<a id="non-goals"></a>

**有意不复刻。** 历史浮点截断、旧硬件降色、未授权的隐藏信息、旧开发格式兼容和运行期原版规则直读均不作为缺口。玩法算法遵守定点、预算及[原语合同](primitive-contracts.md)。

<a id="gap-priority"></a>

## 验证顺序

1. 先在默认遭遇战包复现，记录地图、阵营、触发操作、可见结果和参考路径。变体包与独立测试夹具单列。
2. 影响命令、扣款、命中、视野或失效清理的差异先做自动化。只改变画面时复验同帧状态，再看连续帧。
3. 将验收结果写回对应里程碑，更新本表状态与证据链接。尚未复现的旧结论保留为待验，不在路线图重复立项。

<a id="m8-audit"></a>

## 战场表现的源码与配置索引

历史 M8 记录当时对照 VERA `2b49b6823`、本地词典、YR 1.001 原版 INI 及 M8 明文实战包。路径相对各仓库根目录。自动化实测与保留边界见[M8 验收](../milestones/m08-combat-acceptance.md#m8-f)。

| M8 分项 | 差异核心结论（实态核实） | 原版词典 / INI 依据 | `vera-mod-base` 源码地址 | `vera-atomic` 源码与实战包地址 |
|---|---|---|---|---|
| **M8-1 光影与残影** | ① **跨雾与辉光**　地形、世界精灵与附着层共用 GPU 逐像素雾权重。`[AlphaImage:*]` 按方向和世界像素投影，未授权和已遮蔽部分不点亮。`TSTLAMP` 引用的 `ALPHATST.SHP` 在零售档案缺失，方向光用独立 INI 验证。<br>② **斜坡与左裁切深度**　`BUILDNGZ.SHA` 保留主体有符号深度。六套零售素材中的 `SLOP01Z..04Z` 均为压缩资源，矿物按实际 TMP 接收面落地。《Anytown》四向坡面、三档缩放和《The Alamo》建造厂左裁切通过像素对照。<br>③ **光照与聚光**　实战包已绑定 `Light.*` 弹着和开火光。实体常亮、地形自阴影、桥底暗化以及超武天气分别核对，不由普通光斑推断。[投影夹具](../milestones/m10-skirmish-acceptance.md#batch-f)另验实际支承面和断电。<br>④ **多帧 HVA 与投影**　主体和阴影共用当前帧和姿态，`SHAD`、`SCHP` 使用两帧与影段 2，`ZEP` 为单帧。[双层坡面夹具](../../crates/engine-client/src/window/visuals/voxel_pose/surface_tests.rs)已覆盖地面载具主体与影子使用各自所在层的坡度。固定翼跨高桥的承影另见[优先检查表](#priority-checks)。<br>⑤ **活动影与残影**　`YRBuildingLayerStyle` 缺省带影。按零售素材预设分别核查了正常和受损活动层的非空配对影帧，无影素材显式关闭。`fog_memory` 已冻结上次可见的整组精灵，包括地基、门层、损伤层和各自的影帧。 | 《art 词典 2024》：`Shadow=yes`、`AlphaImage=`；《全局代码解释 2024》：`AmbientChangeRate`；`rulesmd.ini` `[Lighting]` 与 `BUILDNGZ.SHA` / `SLOP01Z..04Z` | `src/sim/vision/cell_reveal.rs`、`src/render/shroud_buffer.rs`、`src/sim/world/alpha_shape.rs`、`src/rules/alpha_image_assets.rs`、`src/render/shroud_compose.wgsl`、`src/render/overlay_zshape.rs`、`src/render/building_zshape.rs`、`src/render/zshape_skips.rs`、`src/app/presentation/lighting.rs`、`src/render/combat_light.rs`、`src/sim/world/spotlight.rs`、`src/render/building_light.rs`、`src/sim/animation.rs`、`src/sim/combat/gattling.rs`、`src/render/vxl_shadow.rs`、`src/render/vxl_native.rs`、`src/render/aircraft_shadow.rs`、`src/sim/vision/fog_objects.rs`、`src/app/presentation/instances/fogged.rs` | [gpu/fog.rs](../../crates/engine-client/src/gpu/fog.rs)、[stamps.rs](../../crates/engine-client/src/gpu/fog/stamps.rs)、[depth_support.rs](../../crates/engine-client/src/window/visuals/depth_support.rs)、[lighting.rs](../../crates/engine-client/src/lighting.rs)、[illumination.rs](../../crates/engine-client/src/window/visuals/illumination.rs)、[terrain_shadows.rs](../../crates/engine-client/src/app/retail/terrain_shadows.rs)、[voxel/lighting.rs](../../crates/engine-client/src/visuals/voxel/lighting.rs)、[voxel/shadow.rs](../../crates/engine-client/src/visuals/voxel/shadow.rs)、[visuals/shadow.rs](../../crates/engine-client/src/window/visuals/shadow.rs)、[fog_memory.rs](../../crates/engine-client/src/window/visuals/fog_memory.rs)、[yr-core/visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)、[skirmish-pack/visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) |
| **M8-2 姿态与打击反馈** | ① **受击摇摆**　`YRImpactStyle` 对 `GrandCannonWH` 和 `BlimpHE` 的可见抵达事件分别取 0.06 和 0.10 弧度，按同表面 7×7 格、距离和车重衰减。中心命中方向取上个可见弹体位置，不反查射手。<br>② **连续贴坡**：Base 通过 `SlopeRenderPhase` 与 `slope_blend` 做跨格斜坡过渡插值；Atomic 的 `YRVehicleStyle` 已按 0.25 格接触半径在同表面连续边采样，悬崖截断，保留逻辑帧平滑。<br>③ **固定翼转向滚转**：Base `normal_fly_pose` 当空速大于 `PitchSpeed` 时按 `PitchAngle` 与转向 `RotationDirection` 施加 `RollAngle`；Atomic 按可见位置差与航向变化计算，使用速度门槛和可配角度。两架战机在常规巡航速度下不强制滚转。<br>④ **双轴震屏**　`Impact.ShakeX`、`Impact.ShakeY` 按可见事件设置幅度、节拍与衰减，拾取与 HUD 不动。原版 `IonCannonWH` 不在当前生产树，用独立 INI 测试，不给实战弹头添加无依据的震动。<br>⑤ **越过屋顶**　`AirBands` 按离地净高分配深度区间。运输机在 208 和 500 leptons 处依次进入空中及高空层，附件与拾取同步，地面投影独立。 | 《单位属性 rules 词典 2024》：`Weight=`、`IsTilter=`、`PitchSpeed=`、`PitchAngle=`、`RollAngle=`；《武器系统代码词典 2024》：`Rocker=`（强制 7×7 需非零 `CellSpread`）；《全局代码解释 2024》：`ShakeScreen=` | `src/sim/world/display_registry.rs`、`src/sim/world/display_layers.rs`、`src/sim/movement/air_movement.rs`、`src/app/presentation/render/draw_passes.rs`、`src/sim/combat/area_rocker.rs`、`src/sim/rocking/impulse.rs`、`src/sim/combat/world_receiver.rs`、`src/app/presentation/screen_shake.rs`、`src/sim/movement/slope_transition.rs`、`src/app/presentation/render_pose.rs`、`src/app/presentation/instances/units.rs` | [reaction.rs](../../crates/engine-client/src/window/visuals/reaction.rs)、[vehicle_motion.rs](../../crates/engine-client/src/window/visuals/vehicle_motion.rs)、[voxel/pose.rs](../../crates/engine-client/src/visuals/voxel/pose.rs)、[ground_pose.rs](../../crates/engine-client/src/window/visuals/ground_pose.rs)、[voxel_pose.rs](../../crates/engine-client/src/window/visuals/voxel_pose.rs)、[display.rs](../../crates/engine-client/src/window/display.rs)、[definition.rs](../../crates/engine-client/src/visuals/config/parse/definition.rs)、[yr-core/visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) |
| **M8-3 光束与粒子** | 实战电弧、支援、爆点光与线尾已接入。M8 只跟随可见死亡事件绘制毒云。[M10 接触结算](../milestones/m10-skirmish-acceptance.md#batch-e)已改由仿真持有漂移与脉冲，实际受害按支承面判定。SHP 发射器与彩点共用风、阻力、重力和弹跳，派生只到一层。`Smudge.Ticks=0` 保留至替换或容量淘汰。屏幕折射、轨道螺旋、火流、受击起火在独立夹具验收，原版全局 `OnFire` 未指定名单。 | 《武器系统代码词典 2024》：`IsLaser`、`IsElectricBolt`（3 股色）、`IsRadBeam`、`IsSonic`、`IsMagBeam`、`Sparky=`、`AttachedParticleSystem=`；《粒子系统说明书 20171213》：`BehavesLike=`、`StateAIAdvance=`、`Deacc=`；《污染物和 Voxel 碎片及杂项词典》：`[SmudgeType]` `Burn`/`Crater` | `src/sim/combat/electric_bolt.rs`、`src/render/electric_bolt.rs`、`src/sim/combat/radiation_beam.rs`、`src/render/radiation_beam.rs`、`src/sim/wave.rs`、`src/render/wave_geometry.rs`、`src/sim/particles/{system_ai.rs,ares_system.rs,spark.rs,smoke.rs,fire.rs,gas.rs,railgun.rs,wind.rs}`、`src/app/presentation/instances/particles.rs`、`src/sim/combat/building_hit_fire.rs`、`src/sim/terrain_fire.rs`、`src/sim/smudge_grid.rs`、`src/render/smudge.rs`、`src/app/presentation/line_trails.rs`、`src/render/line_trail.rs` | [发射器定义](../../crates/engine-client/src/visuals/config/emitter.rs) · [实战配置](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) · [验收与限制](../milestones/m08-combat-acceptance.md#m8-e21) |
| **M8-4 地表动效** | ① **水面与矿石闪烁**　`WaterGlint` 和 `ResourceGlint` 按显示时间采样，后者按开局矿格抽取 `TWNK1`，不派生伤害。② **矿量分级与岸波/探照灯**：实战包 **已配置** `[ResourceVisual:TileResource_OreField]` 12 档矿图（`tib01..12`）与斜坡矿图（`tib13..20`）（仅未配资产场景才退化为菱形块）。实战包启用 Atomic 岸波扩展，`YRHullStyle` 已绑定 `WAKE1`，由 [wake.rs](../../crates/engine-client/src/window/visuals/wake.rs) 按可见运动、水面与间隔生成，已有单元夹具覆盖停船、重现与句柄代际。`HasSpotlight` 对应的摆扫效果复用 [AlphaImage](../roadmap.md#m10-12)，通过独立夹具验收。 | 《单位属性 rules 词典 2024》：`HasSpotlight=`（TS 遗留，Ares 复原）；`artmd`/`rulesmd` `OreTwinkle` / `Tiberium` 12 级矿图；原生 `DrawPixelFXSparkles` | `src/render/pixel_fx_sparkles.rs`、`src/sim/ore_twinkle.rs`、`src/sim/world/spotlight.rs`、`src/render/building_light.rs`、`src/sim/building_art.rs` | [water_tests.rs](../../crates/engine-client/src/gpu/offscreen/water_tests.rs)、[skirmish-pack/visuals/world/environment.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/environment.ini)、[fog_memory.rs](../../crates/engine-client/src/window/visuals/fog_memory.rs) |
| **M8-5 瞄准与蓄能** | 仿真以 `Aim.*` 限制转速、发射角、保持与回正，客户端采样同一轴向。两塔的 28 帧蓄能驱动 `SpecialAnim` 和音效。光棱按来源计数增伤，磁暴按供电与贡献数选择工作和强化状态。共享有界广度优先搜索，允许配置多级转发，不追求旧引擎的遍历顺序。 | 《全局代码解释 2024》：`PrismType=`、`PrismSupportModifier=`、`PrismSupportMax=8`、`PrismSupportDelay=45`；《单位属性 rules 词典 2024》：`Overpowerable=`、`IsChargeTurret=`；《art 词典 2024》：`SpecialAnim=`；Ares `PrismForwarding.*` | `src/sim/movement/turret.rs`、`src/sim/world/techno_ai/building_missions.rs`、`src/sim/world/techno_ai/ares_prism_forwarding.rs`、`src/sim/tesla_charging.rs` | [瞄准](../../crates/engine-sim/src/combat/weapons/axis.rs) · [协作](../../crates/engine-sim/src/combat/weapons/network.rs) · [实战声明](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini) · [蓄能回归](../../crates/engine-client/src/window/visuals/building_event_tests/charge.rs) |
| **M8-6 步兵姿态与工厂出场** | 可卧倒模板用恐惧计数、导航状态和弹头护甲组合。`C` 对发令时可见且空闲的所属步兵播放欢呼。三方车厂完工后先在厂内生成，再开前门或顶棚，按地面步进或升空高度交接。详见[受控出厂](exit-track.md)。兵营三方均验出门遮挡和拾取。 | 《单位属性 rules 词典 2024》：`Fearless`、`Crawls=`；《武器系统代码词典 2024》：`ProneDamage=`；`artmd.ini` 车厂 `GAWEAP_1..4`/`NAWEAP_1..4`/`YAWEAP_1..4` 四层声明与 `[Sequence]` 42 动作表 | `src/sim/infantry.rs`、`src/sim/movement/infantry_action.rs`、`src/sim/door.rs`、`src/sim/world/techno_ai/building_missions.rs`、`src/app/presentation/instances/factory_door_tests.rs` | [恐惧](../../crates/engine-client/scenarios/skirmish-pack/rules/veterancy.ini) · [欢呼](../../crates/engine-client/src/window/visuals/animation/gestures/tests.rs) · [交接](../../crates/engine-sim/src/abilities/production/handoff.rs) · [地面与空中门层](../../crates/engine-client/src/window/visuals/building_event_tests/handoff.rs) |
| **M8-7 开火暴露与视野权限** | Base 实现武器 `RevealOnFire=yes`（`reveal_on_fire`）：非 `Cell` 目标开火时，向受害方人类玩家公开开火者所在位置 **半径 3 格视野** 并刷新 `6` 格/`4` 格视野边界，受“未发现/隐蔽迷雾/非己方战机”条件约束。Atomic 已把 `OnFire` 接到实际受击方，中心格尚不可见时提供 3 格、1 帧视野。强攻空地跳过，致死一击保留受益方。已验持续交火、隐形、重盖、观察切换和三种不开图的武器。视野授权不公开他方的未执行目标。 | 《武器系统代码词典 2024》：`RevealOnFire=`（默认 `yes`，攻击非空地目标时在黑幕中短暂揭露开火者）；《全局代码解释 2024》：`RevealByHeight=yes` | `src/sim/combat/world_fire.rs`（`reveal_on_fire`）、`src/sim/vision/cell_reveal.rs` | [受益方与期限](../../crates/engine-sim/tests/observation/fog_targets.rs) · [三路实战](../../crates/engine-client/tests/yr_core_equivalence/battle.rs) · [事件脱敏](../../crates/engine-client/src/session/snapshot/fog.rs) |
