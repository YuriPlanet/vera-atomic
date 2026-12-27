# M10-4 至 M10-11 · 战斗、生产与科技核查

[文档目录](../README.md) · [技能管线验收](m10-ability-acceptance.md) · [实战名录](../reference/skirmish-pack-roster.md) · [后续工作](../roadmap.md#pending)

本页对应 #134 合入的基础玩法（`f767a678`）。A–J 是本专题的依赖分组，和[泛技能化重构](m10-ability-plan.md)的 A–H 各自编号。开发期只有一套当前编码，历史摘要用于解释当次首差。

| 要查什么 | 入口 |
|---|---|
| 哪项功能有真实生产入口，在哪个测试复查 | [40 项核查](#closeout) · [14 项实战接入](#entry-checks) |
| 每项测到哪一步，哪些组合没有覆盖 | [机制与未验边界](#evidence) · [特种作战](#special-ops) |
| 多少测试通过，回放为什么变了 | [J38 本地门禁与首差](#verification) |
| 有哪些画面、性能数据和复测要求 | [J39 连帧与性能](#captures) · [J40 五维自审](#review) |

**尚缺的玩法**有间谍伪装、幻影拟态及犬类识破、磁电持续牵引与跌落伤害、完整冻结及工厂保护。实验室可授予科技、撤单退款，专属占领语音仍缺。真人、远端规模与同机退化对照各自记录。

## 批次依赖

| 批次 | 工作项及路线图归属 | 前置 | 共用结果 |
|---|---|---|---|
| A | 01–04 基线、M10-4 真实命中 | 既有技能与运动器 | 直达与飞行共享命中前态、表面、来源与终止 |
| B | 05–08 M10-4 完整弹道与武器分裂 | A | 接触查询、定向及补发、派生预算 |
| C | 09–12 M10-5 持续关系与特殊攻击 | A、B | 附着与释放、强制运动、持续协作、选敌状态 |
| D | 13–16 M10-6 房间输入，M10-5 观察与战略技能 | A、C | 房间条件、观察权限、停电与充能归属 |
| E | 17–20 M10-7 科技与 M10-8 限额 | D | 资格、实际工厂、来源授予、预约与历史累计 |
| F | 21–24 M10-8 生产与提交 | E | 锁价、工时、转移、成功出厂通知 |
| G | 25–28 M10-9 盟苏实战 | B–F | 海战、情报、经济与支援完整链 |
| H | 29–32 M10-10 尤里实战 | C–F、G 的共同服务 | 驻军发电、克隆、回收、吸取和分档武器 |
| I | 33–36 M10-11 中立与渗透 | D–H | 中立服务、秘密授权、渗透、被盗科技 |
| J | 37–40 全部阶段联验 | A–I | 名录差异、逐帧等价、性能记录和发布待验清单 |

D13 的房间选项约束 D14 施法。C09 和 G26 共用宿主关系。E19 的多来源授权支撑 I34，F24 的成功放行同时供 H30 克隆与 I36 训练消费。

<a id="closeout"></a>

## 40 项核查

每项给出一处可直接打开的复查入口。三路分别从明文、挂载 YR-Core 的 `PresetPack`、直接加载 `RuntimeRules` 启动。三轮跑相同断言和逐帧互比哈希是两种证据，下文仅在测试执行互比时标明逐帧一致。

| 项目 | 观察与边界 | 测试文件与过滤词 |
|---|---|---|
| A01 起点 | 本地 `a10109c4` 加当时工作区。实现见 `e3f59e43`，Clippy 修正见 `53eeda78` | [回放首差](#verification) |
| A02 名录 | 普通生产 126 项，另核附属形态。名录不等于全功能可用 | [`pack_layout.rs`](../../crates/engine-client/tests/yr_core_equivalence/pack_layout.rs) · `roster_matches_compiled_producers_and_sidebar_actions` |
| A03 命中前态 | 瞬发、飞行和强制攻击同格只命中一次 | [`a03_b05_projectile_facts.rs`](../../crates/engine-sim/tests/a03_b05_projectile_facts.rs) · `instant_projectile_and_forced_cell_all_hit_the_same_target_once` |
| A04 接触层 | 清空桥面后不穿透误中桥下船 | [`a04_contact_order.rs`](../../crates/engine-sim/tests/a04_contact_order.rs) · `emptied_bridge_deck_never_falls_through_to_a_boat_below` |
| B05 目标丢失 | 终止或保留固定落点，代际复用不重锁 | [`a03_b05_projectile_facts.rs`](../../crates/engine-sim/tests/a03_b05_projectile_facts.rs) · `target_loss_expires_or_freezes_without_hitting_a_reused_slot` |
| B06 反弹 | 次数、能量和寿命配置仅作扩展，默认实战关闭 | [`b06_bounce.rs`](../../crates/engine-sim/tests/b06_bounce.rs) |
| B07 分裂准入 | 空地和建筑分别显式选择，实战遵循命中资格 | [`distribution.rs`](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs) · `distribution_opt_in_empty_cell_and_building_are_independent` |
| B08 分裂结算 | 等级、目标不足补发与单次武器提交 | [`distribution.rs`](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs) · `distribution_matches_rank_and_reuses_one_weapon_commit` |
| C09 异主附着 | 独占挂点、目标失效与弹出。维修清除另验 | [`c09_parasite_relations.rs`](../../crates/engine-sim/tests/c09_parasite_relations.rs) |
| C10 海战解缠 | 跟随所属舰体，声波解除附着 | [`grip.rs`](../../crates/engine-client/tests/yr_core_equivalence/naval/grip.rs) · `attachment_weapons_follow_only_the_bound_hull_and_sonar_releases_it` |
| C11 持续交战 | 抹除贡献与中断、磁力手动牵引。完整冻结仍缺 | [`nations.rs`](../../crates/engine-client/tests/yr_core_equivalence/nations.rs) |
| C12 狂暴与爆破 | 转移索敌不转所有权。爆破、拆弹分开验证 | [`nations.rs`](../../crates/engine-client/tests/yr_core_equivalence/nations.rs) · `chaos_pulse_changes_automatic_acquisition_without_transferring_control` |
| D13 房间输入 | 房间科技与收车资格传入三条路径 | [`room.rs`](../../crates/engine-client/tests/yr_core_equivalence/room.rs) · `room_technology_and_repacking_apply_on_all_inputs` |
| D14 设施与力场 | 中心距离、关系、供电与所属方计时 | [`support.rs`](../../crates/engine-client/tests/yr_core_equivalence/support.rs) · `laboratory_force_shield_observes_centers_relations_and_independent_house_timer` |
| D15 探索与视野 | 停电后渗透只清除未被观察的记忆 | [`intelligence.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs) · `radar_infiltration_only_clears_unobserved_memory_after_satellite_power_loss` |
| D16 情报反馈 | 探测与战略权限分离。间谍、幻影、军犬伪装链未开放 | [`support.rs`](../../crates/engine-client/tests/yr_core_equivalence/support.rs) · `sensor_reveals_only_exploration_without_power_or_strategic_permission` |
| E17 生产资格 | 国家、占领工厂及全科技测试方共用准入 | [`nations.rs`](../../crates/engine-client/tests/yr_core_equivalence/nations.rs) · `national_orders_share_one_admission_with_captured_factories_and_the_test_side` |
| E18 换厂 | 四个工厂竞争同一已付款出口，不能多次放行 | [`handoff.rs`](../../crates/engine-client/tests/yr_core_equivalence/handoff.rs) · `four_contenders_cannot_duplicate_a_paid_release` |
| E19 授权 | 最后来源撤销。固定奖励、加权池及永久科技分开测试 | [`secret_lab.rs`](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/secret_lab.rs) · `skirmish_pack_secret_lab_multi_source_and_distinct_rewards_revoke_independently` |
| E20 生产限额 | 累计名额只计成功生产，未提交订单不消耗历史配额 | [`product_limit.rs`](../../crates/engine-sim/tests/production/product_limit.rs) · `cumulative_limit_only_spends_on_committed_production` |
| F21 开工锁价 | 首个正工作量锁定各费用项，缺钱不改变锁定结果 | [`opening_price.rs`](../../crates/engine-sim/tests/production/opening_price.rs) · `each_order_freezes_all_lines_at_first_positive_work_even_without_cash` |
| F22 工时与退款 | 同线已落位活跃厂参与，已付部分按原账退款 | [`opening_price.rs`](../../crates/engine-sim/tests/production/opening_price.rs) |
| F23 成交转账 | 同受益方、同渠道只对成交量结转余数 | [`economy_transfer.rs`](../../crates/engine-sim/tests/production/economy_transfer.rs) · `transfer_carries_only_completed_units_by_owner_and_channel` |
| F24 成功放行 | 克隆仅消费真实放行，直接生成不递归 | [`control.rs`](../../crates/engine-client/tests/yr_core_equivalence/control.rs) · `vat_copies_only_released_infantry_at_the_installed_house_site` |
| G25 经济设施 | 真实队列生产工业、精炼、卫星和间谍，卫星落位后检查远格 | [`econ_entry.rs`](../../crates/engine-client/tests/yr_core_equivalence/econ_entry.rs) · `economy_and_spy_entries_produce_from_real_queues_and_activate_satellite` |
| G26 舰船及服务 | 检查生产工厂、出口与单次计费，作战另见 C10 | [`grip.rs`](../../crates/engine-client/tests/yr_core_equivalence/naval/grip.rs) · `newly_opened_boarders_and_rescuer_use_their_own_factory_and_charge_once` |
| G27 支援任务 | 普通两机、精英四机，独立恢复 100 / 50 帧，失去指定目标不换靶 | [`field_ops.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/field_ops.rs) · `boris_multi_source_strike_recharges_only_for_its_own_lost_team` |
| G28 盟苏入口 | 三方真实工程师出厂后拆弹，保留上下文优先级 | [`intelligence.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs) · `each_army_trains_an_engineer_and_disarms_a_live_charge_before_detonation` |
| H29 发电与探测 | 驻军增容与生命比例结算，探测设施断电分测 | [`garrison_power.rs`](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/mechanics/garrison_power.rs) |
| H30 克隆与回收 | 真实出厂派生，按入厂时倍率结算。跨心控组合未穷举 | [`intelligence.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs) · `grinder_prices_follow_the_product_scale_only_at_intake` |
| H31 资金吸取 | 离开后停止，仅转移真实资金 | [`field_ops.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/field_ops.rs) · `drain_contact_stops_after_disengagement_and_transfers_only_real_cash` |
| H32 分档武器 | 地空、晋升上限、停火衰减与断电 | [`gattling.rs`](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/mechanics/gattling.rs) |
| I33 中立服务 | 前哨站每脉冲只修一辆可支付载具，医院与机修分测 | [`field_ops.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/field_ops.rs) · `captured_outpost_repairs_one_affordable_vehicle_per_pulse` |
| I34 秘密实验室 | 随机与固定按设施归属，三路逐帧验证生产与撤单。[占领语音在 F 批补验](m10-completion-plan.md#batch-f) | [`lab_production.rs`](../../crates/engine-client/tests/yr_core_equivalence/lab_production.rs) · `secret_lab_grant_cross_production_and_abandon_match_on_three_paths` |
| I35 渗透 | 只复位目标设施，断电约束保留 | [`intelligence.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs) · `infiltration_resets_only_the_chosen_silo_and_respects_shutdown` |
| I36 被盗科技 | 按渗透来源开放真实订单，只训练放行产物 | [`intelligence.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs) · `infiltration_authorizes_real_barracks_orders_and_trains_only_released_products` |
| J37 集成 | 核对十四项及实战名录，真实下单与直接布置分列。未穷举所有国家组合 | [`econ_entry.rs`](../../crates/engine-client/tests/yr_core_equivalence/econ_entry.rs) |
| J38 确定性 | 三路输入及回放差分。无版本兼容分支，远端规模待验 | [`yr_core_equivalence.rs`](../../crates/engine-client/tests/yr_core_equivalence.rs) · `yr_core_skirmish_three_independent_inputs_match_frame_by_frame` |
| J39 画面与性能 | 两组本地连帧，七组小场景采样。未覆盖全套同机退化对照 | [`lab_airstrike.rs`](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/lab_airstrike.rs) |
| J40 交接 | 五维自审与文档门禁，真人和远端独立保留 | [`check-docs.ps1`](../../.github/scripts/check-docs.ps1) |

<a id="entry-checks"></a>

### J37 · 从预览到真实入口

[实战名录](../reference/skirmish-pack-roster.md#summary)有 125 项原版科技和扩展 HIND，120 项基础可用、6 项前置可用。24 个关联形态另计。下表归纳原计划复查的 14 项，涵盖生产、授权和用途。直接生成验证用途，订单、扣费与放行由生产测试单独覆盖。

| 对象 | 关联步骤 | 实证与限制 |
|---|---|---|
| DLPH、SQD | C10、G26 | 出舰、缠绕、压碎与解缠分测。缺完整航程和声波沿途验证 |
| GASPYSAT、GAOREP、NAINDP | D15、F21–23、G25 | 真实下单，卫星落位后检查远格。精炼器余数和工业锁价独立复核 |
| NACLON | F24、H30 | 一次放行派生一次克隆，堵满出口不递归、不补发 |
| CAOS、TELE、DRON、CLEG | C09–12、G26–27、H32 | 可验证改变索敌、单次抬升、寄生、抹除。持续运动和完整冻结见[特种作战](#special-ops) |
| SPY、CCOMAND、CIVAN、PTROOP | D16、E17–19、I35–36 | 渗透和三条被盗科技产线有独立断言，伪装与识破未开放 |

### 责任边界

| 改动点 | 唯一权威 | 必须拒绝的实现 |
|---|---|---|
| 爆点和子武器 | 真实运动接触与事件写集 | 每种电弧、光束各一套伤害或发射器 |
| 关系与占位 | 现有实体关系和占位事务按职责协作 | 每种特殊单位持有独立全局扫描表 |
| 观察与伪装 | 仿真授权结果、客户端只读投影 | 由 HUD 查询隐藏路径、伪装真名或敌方库存 |
| 生产与出厂 | Ability 操作、队列、付款基准、出厂通知 | 折扣另开账本，克隆重下付费订单 |
| 收支与供电 | 现有资源写入、来源贡献和到期计时器 | 每种建筑一套经济倍率循环或全局布尔开关 |
| 内容与格式 | 原生受检规则和 YR-Core | 内核匹配模板名、旧格式兼容层或运行时读取原版规则 |

粒子、火流与毒云持续伤害、装饰与可伤害碎片、AlphaImage 扩展和探照灯归 [M10-12](../roadmap.md#m10-12)。本页保留当批编号与验收条件。[M10 收尾七批](m10-completion-plan.md#steps)另列复验顺序。局外大厅、AI 决策、离线前端不在本专题范围内。

<a id="evidence"></a>

## 机制与未验边界

以下记录各工作项的专题测试及原版依据。C++ 路径相对 `ra2-decomp`，表现参照路径相对 `vera-mod-base`。原版词典和 INI 只读核对，运行时用 [Atomic 遭遇战包](../../crates/engine-client/scenarios/skirmish-pack/README.md)。待补列区分缺少功能和缺少组合证据。

### A、B · 命中前态与子武器

[YRStrike 与 YRLaunch](../../crates/engine-client/scenarios/skirmish-pack/yr-core/combat.ini) 共用物理爆点和受击前态。目标被父伤害击杀时，分裂资格取命中瞬间的占用。连续表面约束直达、沿途和局部溅射。接触、越界、超时、拦截只能产生一次终止。

| 工作项 | 实现、样本与来源 | 未验或另测 |
|---|---|---|
| A01 | 两座独立充能设施与天色叠加。战术预设的核爆球为 20 帧，核闪渐亮 30 帧、回落 15 帧，恢复仍有效的天色。见 `retail_strategic_` 测试组。区分[合入时序和工作区时序](m10-ability-acceptance.md#nuke-timing) | 真人验收与远端规模回放 |
| A02 | `pack_layout::roster_matches_compiled_producers_and_sidebar_actions` 比对 126 项名录、生产者、按钮和逐项分类。`advanced_orders_follow_actual_factory_and_live_prerequisites` 验证最后三张只读卡已退役及生产资格变化 | 静态名录完整。十国逐项操作、特殊用途中断与地图设施仍需联验 |
| A03、B05 | 弹道真实命中与终止复用统一扫掠和目标前态。纯 INI 见 `crates/engine-sim/tests/a03_b05_projectile_facts.rs`，瞬发、短程飞行和强攻指定格各只命中一次。目标销毁后 `ExpireOnTargetLoss` 走超时终止，默认策略保持固定落点且不命中复用槽位的新对象 | 全量弹道平台名录复验归 J37。A03 的观察权限由 D15 的 `observer_permissions_separate_sight_identity_auto_attack_and_tracking` 交叉覆盖 |
| A04 | 桥面与桥下为独立表面身份，直射按表面接触顺序选择命中对象。纯 INI 见 `crates/engine-sim/tests/a04_contact_order.rs`，坦克在桥面时命中坦克，移走后强攻同一点只保留空桥表面，不落到桥下船。`b2_surface_targets.rs` 继续覆盖禁用表面和伪造点拒绝 | 多格建筑、坡坎与墙角组合仍由碰撞测试组回归 |
| B06 | 散布复用确定性 `Eff_ChooseWeighted`/散布预算，瞬发走有效路径扫掠。既有 `projectile/tests/guidance.rs`、`pose_tests.rs` 与 `b2_surface_targets.rs` 覆盖固定种子、固定目标和表面身份。新增 `Bounce.Count/Restitution/Loss/MinSpeed` 弹道配置。扫掠命中后按接触轴法向反射、扣损耗、检查最低速度与剩余次数，沿法向微移消除同面零距离重复接触，总 `Lifetime` 到期仍终止。未声明 `Bounce.Count` 时保持原到达行为。纯 INI 见 `crates/engine-sim/tests/b06_bounce.rs`（反射与速度衰减、总寿命到期、零反弹/速度不足不反射、非法配置编译拒绝）。`decode` 覆盖 locomotor 扩展字段往返 | 坡面连续接触与角落多面组合尚未单独压测。原版 `Bouncy` 不直接映射到连续反弹 |
| B07–08 | 以 `Eff_Distribute` 组合候选搜索、补发接触、子效果。参考 `src/bullet.cpp` 1124–1206 行，`rulesmd.ini` 的 Comet、SuperComet、Electricbounce 和 TeslaFragment。表现对照 `src/sim/combat/shrapnel.rs`、`laser.rs` 与 `electric_bolt.rs`。见 [实战包测试](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs) | 瞬发武器的分裂已接入。`Eff_EmitAt` 可按指定位置派生九枚有原射手归属的子弹，见 `airburst_fans_out_at_contact_retaining_shooter_and_single_flight_context`。飞行接触、散布反弹和跨层实拍仍单独验收 |

[分裂回归](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs)按同一爆点核对。普通 SREF 产生 5 道，只有两个合格目标时先定向两道，余下三道在 5×5 内随机补发，保留误伤。精英样本首层 5 道、各派生 3 道，共 20 道。SHK、TTNK 普通不分裂，精英各 2 道。默认每级空地和建筑均不触发后继，两种触发资格可单独打开。空爆覆盖中心和八邻格。预算和静态环约束仍适用于子发射。

**原版与扩展的边界**　原版 `rulesmd.ini` 中 `[Grenade]` 引用 `[Lobbed]`，未找到装备这把武器的实战单位。`src/bullettype.cpp` 读入 `Bouncy`，但 `src/bullet.cpp` 接触分支只在无 Payback 时变换速度，并在接触时置强制引爆。Electricbounce 使用 ShrapnelWeapon 和数量 2。遭遇战不启用多次弹跳。Atomic 的 `Bounce.*` 是可选运动参数，次数为零时不编码系数。反弹本身未引起基线刷新。随后技能编码变化的首差另见 J38。

### C · 附着、动作与特殊交战

宿主和子体通过代际句柄关联。挂接分别判断占位、可见性、技能资格、伤害和释放。纯 INI 样本的压碎数值与实战包分列。

| 工作项 | 实现、样本与来源 | 未验或另测 |
|---|---|---|
| C09 | 无外吊位宿主保留异主挂接资格，外吊位宿主可用 `Attachment.Foreign=yes` 放行异主子体。`Attachment.Exclusive=yes` 限制宿主仅一个挂点子体。挂接后子体保留所属、空间索引与受击资格，不能申请主动技能，宿主可移动并携带子体。宿主 `OnDeath` 通过 `Eff_VisitAttachments` 清除状态并 `Eff_DetachEntity` 弹出，无可用出口时随宿主销毁。纯 INI 见 `crates/engine-sim/tests/c09_parasite_relations.rs` 四项，涵盖独占拒绝、清除与重新挂接、宿主死亡弹出/槽位复用、无出口同亡与同帧双方死亡。`decode/tests.rs` 覆盖记录标签往返与伪造拒绝 | DRON 已在遭遇战接入，维修剔除和状态异常路径待补 |
| C10 | 独立夹具中，水面舰船通过 `Surfaces=Water` 与 `SpeedByLand=Water(1)` 限定活动面。乌贼附着复用 C09 他方挂接与独占挂点，`OnPeriodicTick`/状态脉冲按舰船标签分表结算有机 20、非有机 10 的周期压碎。海豚声波以目标格 `SearchArea` 选择敌方 `Squid` 标签，同桶先清 `Grappling` 状态再 `Eff_DetachEntity`，友方与自身不命中。释出后恢复移动，宿主沉没走 `OnDeath` 弹出。纯 INI 见 `crates/engine-sim/tests/c10_naval_grapple.rs`（多目标同表面解缠、有机/非有机差异、友方不减缠、沉没弹出与重新移动） | 实战压碎与处决见 C09、C10、G26 联验，桥下分层音爆及沿途折射待补 |
| C09、C10、G26 | [naval/grip.rs](../../crates/engine-client/tests/yr_core_equivalence/naval/grip.rs) 在三种输入下验证真实挂接、压碎、海豚解缠、普通和精英处决。对照 `src/parasite.cpp` 的 UpdateGrapple、UpdateSquid、ExitUnit 与 `src/wave.cpp`。抓取 30 帧，挤压每 40 帧，普通 25% 和精英 50% 触发处决。99 是武器间隔，主动解缠后恢复 297 帧。精英基础 40 仍受包内军衔倍率影响 | `newly_opened_boarders_and_rescuer_use_their_own_factory_and_charge_once` 另验生产资格、扣费和出口介质。未覆盖同一局连续从出厂到交战，沿途声波和维修剔除待补 |
| C11 | 瞬移运动器使用离散 `Mode=Teleport` 路线。可跨闭合地形，但目标格被占时不顶替原占用者，清空后整次落位在同一帧提交并推进 `teleport_seq`。纯 INI 见 `crates/engine-sim/tests/c11_teleport_landing.rs`，另有 `m10_3_a3_control.rs` 覆盖速度修饰、强制重定位授权与返回瞬移 | 实战抹除和牵引见[专项断言](#special-ops)，持续牵引和跨机制组合待验 |
| C12 | 工程师 `DefuseBomb` 复用 `IvanBomb` 状态和标签。己方单位被伊文炸弹挂接后，工程师在爆炸前瞄准并移除状态与标签，未拆除在第 450 帧引爆一次，实际伤害受装甲和距离影响。纯 INI 见 `ivan_defuse.rs`。`IVAN`、`IVANBomber` 与 450 基础伤害已在 soviet 规则中 | `CAOS` 狂暴索敌见[特种作战](#special-ops)。与 IFV 换员的组合未联验。C4 与 CIVAN 见下文 H30、I36 |

### D、E · 房间、观察权限与生产资格

`TechLevel` 范围为 1–10。房间布尔项区分缺省与显式关闭。主动揭幕、被动探测、识别和追踪各有权限。`NAPSIS` 的被动范围见 H29，主动技能独立于战略开关。实际生产从 `YRAdmission` 复查国家、六组前置（含 SMIN 替代 PROC）、实际工厂、费用及限额，持有设施和永久偷科技走不同授权。原版资格依据 `src/house.cpp` 844–1079 行，停机与失去资格见 `src/objtype.cpp` 244–279 行及 `src/house.cpp` 6740–6776 行。

| 工作项 | 实现、样本与来源 | 未验或另测 |
|---|---|---|
| D13、E17 | 房间等级、允许基地车收起和多工程师通过原生全局计数器传入。参考 `src/infantry.cpp` 760 行、`src/building.cpp` 2474 行。见 [房间用例](../../crates/engine-client/tests/yr_core_equivalence/room.rs) | 各国科技替代、特殊授权与工厂接管仍需联合回归 |
| D14 | `src/super.cpp` 745–776 行及 `src/house.cpp` 6607、7733 行。三方实验室按各自设施充能。以建筑占地中心严格小于 4 格筛选友方建筑，保护 500 帧，所属方有效供电归零 1000 帧。界面对照 `src/app/match_runtime/super_selection.rs` 和 `src/app/sidebar_projection.rs`。见 `laboratory_force_shield_observes_centers_relations_and_independent_house_timer` | 声音、渐变、连续覆盖、渗透与多来源停电尚需联合验收 |
| D15 | `Eff_SetMapSight(Actor,true\|false)` 与 `Eff_SetMapShroud(Actor,0..64,true\|false)` 提供持久全图视野源及局部遮蔽源计数。`FogState` 按来源维护位掩码并进入哈希，实体移除/易主清理或转移来源，联盟掩码随所属关系生效。`rules/buildings.ini` 的 `GASPYSAT`/`GAGAP` 改为 15 帧源维护并保留探索位。纯 INI 见 `d15_visibility.rs` 五项（多来源重叠、撤销保留探索、区域压制与解除、联盟变更重算遮蔽、半径编译诊断、观察权限分离）及 `economy_support.rs` 的卫星/裂缝/断电交叉测试 | 多设施长时间规模回放待补 |
| D16 | `NAPSIS` 与地图版共用一份主动揭幕，3600 帧充能，只写探索，不依赖供电或战略开关。对照 `src/super.cpp` 877–885 行和 `src/map.cpp` 的 `RevealArea2`。后者内部限到 10 格，实战采用 `rulesmd.ini` 的 15 格，遵循 L3 合同。界面参考 `src/app/match_runtime/super_selection.rs`、`src/render/sidebar_cameo_atlas.rs`。三条输入通过 `sensor_reveals_only_exploration_without_power_or_strategic_permission` | 被动探测、声音、伪装识别与意图线分开验收 |
| E18 | 沿用泛技能与 `handoff` 测试。`only_the_paid_exit_moves_between_two_house_queues`、`blocked_paid_release_survives_repeated_transfers_without_reopening_payment`、`unfinished_work_stays_with_the_surviving_factory`、`destruction_of_transferred_exit_does_not_refund_or_cancel_the_other_line` 与 `four_contenders_cannot_duplicate_a_paid_release` 覆盖换主、共享队列、已付待放行不重复扣费/退款与未完工接续。`field::low_power_and_manual_switch_revoke_only_their_own_factor` 覆盖主动暂停与供电恢复 | 出生标签与 `FactoryOwners`、海陆同类换厂、临时控制归还、国籍/特殊准入与工厂摧毁后的重新接续仍需专项联验 |
| E19 | `YRFacilityGrant` 在 `yr-core/support.ini` 以 House 访问标签和 `OnHouseTagChanged(Provider,Lost)` 表达来源授予。`support::tech_airport_changes_hands_and_only_last_loss_resets_charge`、`air_support_only_charges_from_placed_facilities_even_without_power`、`twin_radars_share_one_spy_plane_charge_and_cooldown` 验证多来源、转手、最后来源撤销与离线暂停 | 实验室按实例持有，见 I34。永久取得见 I35–36，定时有效、临时授权和按钮/热键/重派联验仍待补 |
| E20 | 参考 `src/house.cpp` 1003–1069、7548 行。复用产品名额，负数按实际生产累计。见 [配额测试](../../crates/engine-sim/tests/production/product_limit.rs) | 提队、特殊授权及战役例外不由负数配置自动提供 |

### F · 价格、工时、转账与放行

订单、付款、工作时钟和出厂通知共用技能管线。首笔扣费前能以正速推进才锁价，创建订单或零速时钟均不构成开工。锁价后暂停、缺钱、换厂及失去折扣不重新报价。退款上限是原已付金额。[预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/power.ini)将供需比限到 0.5–0.8，满电 1，限时停电取 0.5。主动暂停另判，各国与海陆组合另验。

| 工作项 | 实现、样本与来源 | 未验或另测 |
|---|---|---|
| F21 | `opening_price.rs` 逐订单验证正速开工时锁价。两笔 900 先后开工，第二笔按 75% 报价为 675，缺钱、零速、免费、多种费用及撤销分别断言 | 工业设施实造见 G25，价格提示仍需真人复验 |
| F22 | `src/techno.cpp` 842–875 行。同一工作时钟的纯 INI 测试验证工时 100、80、64 帧及第 20 帧变速。每多一座同类有效厂工时乘 0.8。带表达式的倍率和报价通过规则包往返 | 双厂接管后复查订单身份、付款人、剩余工作降速与已付出厂 39 帧。工时采用 15 帧采样，仍需验证各国独立工时修正和海陆并行。 |
| F23 | `Eff_TransferCounterScaled` 可选配置 `Scale`、`Remainder`，复用转账私有账本，按实际接收数量和收款方结转小数。四份单价 25 的货物按 1.25 倍分交和一次交均得 125。见 `transfer_carries_only_completed_units_by_owner_and_channel` | 仓储保留与丢弃两种策略已验，经济设施见 G25，多种矿物与成交飘字仍需组合验收 |
| F24 | `OnProducedFromFactory` 在成功放行时对产物、实际完工厂与付款方各触发一次。正常生产、直接生成不触发、OnSpawn 同帧死亡不触发、堵门待放行与 SetOperationHold 暂停后恢复只发一次，并绑定产物、工厂和付款方。见 `production.rs` 的 `spawn_settles_before_produced_and_source_and_payer_are_bound_once`、`a_unit_killed_by_on_spawn_never_fires_produced` 与 `b1_birth_emit.rs` 的 `produced_from_factory_fires_once_after_hold_and_blocked_exit_resume` | 熔断恢复与克隆/训练等派生消费者按 H30、I36 联验。未发现重复通知或直接生成误报 |

### G · 盟苏实战与支援

[生产用例](../../crates/engine-client/tests/yr_core_equivalence/econ_entry.rs)与[双来源空袭](../../crates/engine-client/tests/yr_core_equivalence/support/field_ops.rs)分别核对实际订单与已出场单位。BORIS 按 `src/airstrike.cpp` 的普通 2 架、精英 4 架分派。出生时传递 `Source`，`Eff_LinkEntities` 将机群系到各自来源，损失后分别按 100、50 帧恢复。跨机群误锁、失去目标与首次投射分开验证。

| 工作项 | 实现、样本与来源 | 未验或另测 |
|---|---|---|
| G25 | 对照 `src/unit.cpp` 2712–2715、`src/infantry.cpp` 3978–3995、`src/house.cpp` 7821–7833 及 `src/building.cpp` 3277、3988、4078。`NAINDP` 通过已落位 Active 标签与 `PowInt(0.75,OwnedCount)` 进入 `YRTrain` 的 `CostScale`，载具/舰船订单在开工锁价，变卖后恢复原价。`GAOREP` 每座已落位精炼器以 `HarvesterOreScale`/`HarvesterGemScale` 对实际交矿量按 1.25 倍确定性定点结算，矿石与宝石各自结转余数。`GASPYSAT` 受电时贡献持续地图视野并提供 `RadarReady`/手动停机。见 `economy_support.rs`、`rules/buildings.ini` 与 `yr-core/economy.ini` | 持续视野与遮蔽重叠、撤销、断电见 D15。三路真实队列见 G25、J37 |
| G26、G28 | 对照 `src/unit.cpp` 806、842、870 行，`src/techno.cpp` 2574、8084 行及 `RepairRate`。防空履带车载五人，第六人被拒。天生恢复与精英恢复共用 14 帧一次的单一状态。见 `service_limits.rs` 和控制过载回归 | 外部维修与其他载具服务分开验收 |
| G27、G28 | 原版 `src/infantry.cpp` 2245–2247、`src/display.cpp`、`src/mouse.cpp` 179、594，`DefuseKit`、`BombDisarm` 及词典。对照 VERA `src/app/input/context_order/queue.rs`、`src/app/input/cursor.rs` 和 `src/render/cursor_atlas.rs`。工程师先判拆弹再判维修，驾驶员扩展保留该顺序。鼠标表 369 起的 15 帧速率为零，实战只取首帧。三路 `each_army_trains_an_engineer_and_disarms_a_live_charge_before_detonation` 分三阵营建电厂与兵营、实付 500、实弹打伤电厂、绑弹拆弹，检验工程师生还、上下文恢复维修及过期无伤害 | 拆弹当前仅接受本人所属的其他对象。未声称自动警戒拆弹、敌方炸弹可见权限或逐帧射击音画完整。CLEG 见下方特种作战。BORIS 的双来源恢复与空袭画面见[连帧记录](#captures) |

### H · 尤里设施、回收与连续交战

飞碟吸取按 `src/techno.cpp` 2456–2475 行核对全局 30 帧节拍，每次最多转移 30，余额 7 只能转 7。断链即停收，避免清除其他来源的停电。回收与生产按各自提交时点计算折扣。

| 工作项 | 实现、样本与来源 | 未验或另测 |
|---|---|---|
| H29 | 对照 `src/techno.cpp` 2584–2605、`src/house.cpp` 8347–8369 及 `src/building.cpp` 215–229。`YAPOWR` 使用 `YRGarrisonPlant` 预设，按基础 150、每人 100（上限 5 人）与当前生命比例一起结算，满血满员 650，半血满员 325。占用通过容器进出事件复用 `OnEnterContainer`/`OnExitContainer`，易主与拆除沿用建筑供电总账。数值读取新增只读原语 `ContentsCount(选择器)`，可从容器读者、容量 UI、附着关系等独立复用。`NAPSIS`（及地图版）以 `OnPeriodicTick(15)`、`BuildingPlaced,Connected,HasPower` 与 `Eff_RevealArea(Self,15,15)` 持续探测 15 格内敌人，断电或售出后周期结束并退隐。见 `garrison_power.rs`、`value_expr.rs` 与 `economy_support.rs` | 被动范围探测已接入。伪装识别待实现，雷达波纹、声音情报提示与连续帧实战待核对 |
| H30 | `YAGRND` 使用现有乘客事件和所有权约束。`GrinderIntake` 负责移除，产物绑定的事件在同一桶按 H31 结算。非己方目标不能进入。克隆堵满两个候选环仍放行唯一付费产物，清障后不补发 | 心控、寄生和回收的交互待补 |
| C12、H30 | 对照 `src/infantry.cpp`、`src/building.cpp` 的破坏与步兵出厂分支。延时爆破共用状态。克隆按成功出厂事件遍历所属设施，以目标附近合法位置产生同模板副本。三路用例 `vat_copies_only_released_infantry_at_the_installed_house_site` 核对待放、出厂、变卖和无递归 | `delayed_demolition_survives_planter_loss_and_does_not_follow_a_reused_slot` 验证安放者离场、27 帧引爆和目标重建隔离。变形和召唤不产生出厂通知 |
| H31 | `src/techtype.cpp` 526–545 与 rulesmd 的 `Soylent`、`RefundPercent`。`YRTrain` 在入厂时按当前生产倍率结算。`grinder_prices_follow_the_product_scale_only_at_intake` 三路验证犀牛 900 → 675 → 900，GI 100、GGI 150、CIVAN 500。未声明基值的 800 造价夹具在 75% 工业倍率下实际入账 300 | 现有对象显式值按原价份额与上限表示。改动造价时应同步核对回收基值。多种倍率叠加仍需联验 |
| H32 | 对照 `src/techno.cpp` 8922–8991、`src/unit.cpp` 668、`src/building.cpp` 4649。`Cond_WeaponEngaged(角色)` 复用武器选择的同一有界候选扫描并忽略冷却，使瞄准、连射间隔和装填期间保持交战态。`YRGattlingMeter` 以纯 INI 预设提供普通 200/400/600、精英 100/200/300 的 RateUp=1/RateDown=50 计量与共享地/空冷却键。`YTNK` / `YAGGUN` 三档地空武器按原版面板伤害、射速、射程与弹头复位，断电、晋升与强制攻击排队路径已测。见 `gattling.rs`、`weapon_engagement.rs` 与 `yr-core/combat.ini` | CAOS、TELE、BRUTE、四种普通心控、三阵营超武、极限过载与 256 边界尚未合并联验 |

### I · 中立服务、秘密实验室与渗透

实验室的 8 种候选涵盖 4 种步兵、3 种载具和 1 种建筑。设施持有期间才授予生产资格。间谍偷取的科技归玩家。原版渗透顺序为雷达重盖、正发电设施停电、实验室偷科技、超武复位、储存设施 50% 可用现金、车辆工厂训练、兵营训练。测试区分已发射效果与独立设施计时器，停电保持暂停。

| 工作项 | 实现、样本与来源 | 未验或另测 |
|---|---|---|
| I33 | `CAHOSP`/`CATHOSP` 共享 `TechHospital` 来源并授予 `InfantryTechAccess`，`CAMACH` 授予 `MachineTechAccess`。步兵 50 帧回复 20、载具 75 帧回复 5 的脉冲只在有来源且未满血时生效，最后来源失去即撤销。`CAPOWR` 提供 200 电力并随易主/死亡/售出结算。见 `economy_support.rs` 的 `skirmish_pack_tech_services_share_hospital_access_and_grant_vehicle_shop` 与 `tech_services.rs` 的 `tech_hospital_pulse_heals_only_when_the_house_holds_access` | `CAOUTP` 单次可支付维修见[核查表](#closeout) I33。`HoverMissile`、`CAAIRP`/`CAOILD` 完整地图实拍及中立设施视觉细节仍需补验 |
| I34 | 对照 `src/scenario.cpp` 3440–3469、`src/building.cpp` 9388、`src/house.cpp` 856–861 及 `src/sidebar.cpp` 2180–2205。见[固定和加权预设](../manual/07-presets-cookbook.md#lab-grant)。出生效果把固定或加权结果写入设施标签，按当前持有者查询。同权多来源合并，收复不重抽。`secret_lab.rs` 与 `lab_production.rs` 验证初始场景顺序、同帧得失、代际复用、真实训练和最后来源失效撤单及按已付金额退款。`AbandonWhen` 覆盖已付待放行订单，重复求值不重复退款 | [收尾 F 批](m10-completion-plan.md#batch-f)已接新主人专属提示和语音。实验室替代常规准入分支，仍需适用工厂 |
| I35、I36 | 对照 `src/building.cpp` 8574–8650、`src/infantry.cpp` 和原版 Spyable、渗透停电及窃取比例。三路 `support/intelligence.rs` 覆盖两座独立设施只重置目标、断电保持、1000 帧电网中断、奇数现金折半、三种科技常驻授权、三种产物实际出厂与新兵训练资格。`commando_approaches_a_building_and_demolishes_without_a_charge` 验证超时空突击队瞬移后立即拆楼，`timed_charge_detonates_once_on_a_non_demo_target` 逐一验证 IVAN 和 CIVAN 单次引爆 | 间谍伪装、仓储扩展的库存份额、瞬移恢复和连续帧反馈待补 |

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

### 复查入口

下表是可单独运行的回归目标。固定采用[统一测试入口](../reference/cncnet-and-testing.md#test-flow)，三路组装与逐帧互比见[规则包门禁](../reference/cncnet-and-testing.md#rule-pack-tests)。历史计数仅对应下方的执行批次。

| 批次 | engine-sim 既有目标 | engine-client 既有目标 |
|---|---|---|
| A、B | b2_surface_targets、b3_projectile_collision、b4_contact_area、m10_3_c4_projectiles、m10_3_d3_underwater、combat | skirmish_pack_projectiles、m10_3_d3_pack |
| C | m10_3_c2_topology、m10_3_c3_hostfire、m10_3_c4_attribution、status_and_events、vector_override_transitions | m10_3_c2_pack、yr_core_equivalence |
| D | fog_events、fog_targets、fog_runtime_acceptance、status_and_events | skirmish_pack_canvas、yr_core_equivalence |
| E、F | queue_target_admission、production、b3_shared_payment、b4_cooldown_retry、m10_3_d1_operation_cost | vrules_equivalence、yr_core_equivalence |
| G、H、I | m10_3_d2_service、m10_3_d1_strafe、ability_weapon_unified、topology_and_objects、production | m10_3_d1_pack、m10_3_d2_pack、yr_core_equivalence |
| J | 全工作区与原始录像场景 | 统一战区实战包、GPU、零售素材和字体 |

<a id="verification"></a>

## J38 · 本地门禁与回放首差

本地 `main` 的 `a10109c4` 加工作区改动，`test.ps1 -Tier ci,gpu,retail -IncludeFont` 整轮退出码 0。普通测试 3,430 项、GPU 60 项、字体 1 项、零售 84 项，共 3,575 项通过。普通阶段列出的 146 个忽略用例中，145 个按上述专项另跑，剩余 1 个属远端 scale。`yr_core_equivalence` 常规 144 项，另 1 项以零售档执行，均已计入总数。Release 窗口客户端和仅 app 的无头程序构建通过，文档、依赖、许可、隔离、格式与严格 Clippy 通过。变更范围内 201 个新增或修改的 Rust 文件检查了版权、许可与行数，上限实测 796 行。没有触发远端工作流、安装到 CnCNet 或进行真人手测。

无头录制后复验移动与战斗各 500 帧。这里记录当时的本地输出，远端固定规模摘要和双平台比对需独立核验。

`AbilityDef` 的 `AbandonWhen` 即使缺省也写入选项标记，影响规则指纹。`engine-sim/src/core/hash.rs` 在状态哈希开头写入仿真规则指纹。两栖综合用例的旧程序与当前程序仅临时排除该字段编码的诊断构建，产生的 600 帧录像逐字节一致。恢复该字段后，地图、初始状态输入及命令字节相同，文件差异仅在规则指纹和逐帧哈希区。首帧 `c755a85353e4bc56` → `244857f0daba26af`，600 帧折叠摘要 `ddc3ad08af35590c` → `d1a0a704a2ec88ac`。同一场景保留抵达、击杀、地形碰撞、两方交货与回放逐帧断言。诊断构建的改动已撤回。

两份黄金夹具相对本轮起点各 500 个状态哈希变化，保留原场景和篡改第 200 帧指令的负例。两栖对照验证的是该场景的字段影响，不将该对照外推成全部场景的跨版本行为证明。

| 场景 | 首帧 | 末帧 |
|---|---|---|
| `movement-lifecycle` | `23c2108aa4e6f64d` → `3747f6aa42271e87` | `c35e51bd4d204445` → `4f569db827af42ef` |
| `combat` | `e4b503f664b66e15` → `2af394d07ad9f1c9` | `2f2c11dfa89c164b` → `1cc22281f0f3d31f` |

<a id="captures"></a>

## J39 · 连续帧与本机采样

使用统一战区遭遇战包与 The Alamo 零售地图，在普通玩家授权视图采集。画面序号从零开始，PNG 每逻辑帧一张，GIF 延时按 70、60、70 毫秒循环。录像以外的测试布场只用于控制场景。连续画面证明可见变化，经济读数以仿真断言为准。

- `retail_secret_lab_capture_grant_and_loss_capture_frames` 实拍 000–125。先从实际池选中一次狙击手授权，再让工程师接近。082 所有权变化后准入生效，094 下单，114 由夹具移除实验室。比较撤单前后余额并复查准入。移除不等同于战斗摧毁，侧栏显隐有独立测试。
- `retail_boris_airstrike_sortie_frames` 仿真 623 步。007 已有双机，连续取 470–622 共 153 帧，518 首次投射，621 最后有机，622 离场。分别去掉单架飞机主体重绘，像素发生变化才计为入镜，单有阴影不算。双来源恢复另由 `field_ops.rs` 验证。
- [核对脚本](../../scripts/check-yr-roster.py) 对照原始 INI 检查 126 项直产费用和工时、24 个关联形态、219 个建筑的深度字段（10 项偏移），以及 143 个动画、16 个地基、12 个门层、8 个体素与 8 个组合层。九组差异涉及 CAAIRP、CASLAB、YAPSYT、NAIRON、GACSPH、YAGNTC、YAPPET、GAWEAT、NAMISL。脚本补识别 SuperAnim 与包内图层校准分别处理。组合层只查相对顺序，不能据此推断每个自然场景的遮挡。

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

**尚缺的对照**。本机采样未覆盖等价构建三轮 P95 中位数的 5% 退化门槛，也未覆盖 Windows/Linux `standard` 与 `full` 的 32 玩家规模。光棱两级分裂、桥面隔离、解缠、磁电落地、伪装识破、力场、双设施复位及天色切换的联动画面须与上列两组实拍分开核验。

<a id="review"></a>

## J40 · 五维自审

1. **可维护性与确定性**　撤权先完成全部条件求值再按队列顺序退款。复用订单、计费与出口会话，不复制退款账本。修复已付待出口漏撤，保留撤单前失败和修后通过的同一用例。检查成本随活跃队列中的订单数增长，条件预算按单独立，规模开销留待远端验证。
2. **项目初心**　`AbandonWhen` 使用已有条件求值器，`Eff_LinkEntities` 使用原有 DataLink 的正反向索引和代际失效策略。派遣来源由出生事件传递，模板、奖励池和恢复时长归 INI。客户端不参与授权和付款。
3. **原版行为**　以原版授予资格、失去资格后的退款、机队离场和恢复为可观察结果。地图布场、工程师占领、实际队列和授权视图分开核验。实拍中有瞬时橙色菱形，尚未确认与原版的画面差异，保留原始帧复查。
4. **历史包袱**　设施标签是随机结果的唯一记录，取消旧的房主抽奖中转状态。实验室与永久渗透授权分离。无旧编码读取路径，历史验收记录只说明当时基线。
5. **UX 与封装**　固定、加权预设的两份 INI 原稿供回归和手册共用。侧栏按持有来源显示，正常国家资格不被误撤。伪装与反伪装链、占领实验室专属语音不列为已交付。
