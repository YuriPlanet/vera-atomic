# M10-4 至 M10-11 · 战斗、生产与科技核查

[文档目录](../README.md) · [技能管线验收](m10-ability-acceptance.md) · [实战名录](../reference/skirmish-roster.md) · [后续工作](../roadmap.md#pending)

本页对应 #134 合入的基础玩法（`f767a678`）。A–J 是本专题的验收分组，和[泛技能化重构](m10-ability-design.md)的 A–H 各自编号。开发期只有一套当前编码，历史摘要用于解释当次首差。

| 要查什么 | 入口 |
|---|---|
| 哪项功能有真实生产入口，在哪个测试复查 | [40 项核查](#closeout) · [14 项实战接入](#entry-checks) |
| 每项测到哪一步，哪些组合没有覆盖 | [机制与未验边界](#evidence) · [特种作战](#special-ops) |
| 多少测试通过，回放为什么变了 | [J38 本地门禁与首差](#verification) |
| 有哪些画面、性能数据和复测要求 | [J39 连帧与性能](#captures) · [J40 五维自审](#review) |

合入 #134 时尚缺间谍伪装、幻影拟态及犬类识破、磁电持续牵引与跌落伤害、完整冻结及工厂保护。秘密实验室的专属提示与语音见[后续 F 批](m10-skirmish-acceptance.md#batch-f)。粒子、火流与毒云持续伤害、装饰与可伤害碎片、AlphaImage 扩展和探照灯归 [M10-12](../roadmap.md#m10-12)。其他补验见[M10 收尾](m10-skirmish-acceptance.md#steps)。

<a id="closeout"></a>

## 40 项核查

每项给出一处可直接打开的复查入口。三路分别从明文、挂载 YR-Core 的 `PresetPack`、直接加载 `RuntimeRules` 启动。三轮跑相同断言和逐帧互比哈希是两种证据，下文仅在测试执行互比时标明逐帧一致。

| 项目 | 观察与边界 | 测试文件与过滤词 |
|---|---|---|
| A01 起点 | 本地 `a10109c4` 加当时工作区。实现见 `e3f59e43`，Clippy 修正见 `53eeda78` | [回放首差](#verification) |
| A02 名录 | 普通生产 126 项，另核附属形态。名录不等于全功能可用 | [`pack_layout.rs`](../../crates/engine-client/tests/yr_core_equivalence/pack_layout.rs) · `roster_matches_compiled_producers_and_sidebar_actions` |
| A03 命中前态 | 瞬发、飞行和强制攻击同格只命中一次 | [`a03_b05_projectile_facts.rs`](../../crates/engine-sim/tests/projectiles/a03_b05_projectile_facts.rs) · `instant_projectile_and_forced_cell_all_hit_the_same_target_once` |
| A04 接触层 | 清空桥面后不穿透误中桥下船 | [`a04_contact_order.rs`](../../crates/engine-sim/tests/projectiles/a04_contact_order.rs) · `emptied_bridge_deck_never_falls_through_to_a_boat_below` |
| B05 目标丢失 | 终止或保留固定落点，代际复用不重锁 | [`a03_b05_projectile_facts.rs`](../../crates/engine-sim/tests/projectiles/a03_b05_projectile_facts.rs) · `target_loss_expires_or_freezes_without_hitting_a_reused_slot` |
| B06 反弹 | 次数、能量和寿命配置仅作扩展，默认实战关闭 | [`b06_bounce.rs`](../../crates/engine-sim/tests/projectiles/b06_bounce.rs) |
| B07 分裂准入 | 空地和建筑分别显式选择，实战遵循命中资格 | [`distribution.rs`](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs) · `distribution_opt_in_empty_cell_and_building_are_independent` |
| B08 分裂结算 | 等级、目标不足补发与单次武器提交 | [`distribution.rs`](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs) · `distribution_matches_rank_and_reuses_one_weapon_commit` |
| C09 异主附着 | 独占挂点、目标失效与弹出。维修清除另验 | [`c09_parasite_relations.rs`](../../crates/engine-sim/tests/relations/c09_parasite_relations.rs) |
| C10 海战解缠 | 跟随所属舰体，声波解除附着 | [`grip.rs`](../../crates/engine-client/tests/yr_core_equivalence/naval/grip.rs) · `attachment_weapons_follow_only_the_bound_hull_and_sonar_releases_it` |
| C11 持续交战 | 抹除贡献与中断、磁力手动牵引。完整冻结仍缺 | [`nations.rs`](../../crates/engine-client/tests/yr_core_equivalence/nations.rs) |
| C12 狂暴与爆破 | 转移索敌不转所有权。爆破、拆弹分开验证 | [`nations.rs`](../../crates/engine-client/tests/yr_core_equivalence/nations.rs) · `chaos_pulse_changes_automatic_acquisition_without_transferring_control` |
| D13 房间输入 | 房间科技与收车资格传入三条路径 | [`room.rs`](../../crates/engine-client/tests/yr_core_equivalence/room.rs) · `room_technology_and_repacking_apply_on_all_inputs` |
| D14 设施与力场 | 中心距离、关系、供电与所属方计时 | [`support.rs`](../../crates/engine-client/tests/yr_core_equivalence/support.rs) · `laboratory_force_shield_observes_centers_relations_and_independent_house_timer` |
| D15 探索与视野 | 停电后渗透只清除未被观察的记忆 | [`intelligence.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs) · `radar_infiltration_only_clears_unobserved_memory_after_satellite_power_loss` |
| D16 情报反馈 | 探测与战略权限分离。间谍、幻影、军犬伪装链未开放 | [`support.rs`](../../crates/engine-client/tests/yr_core_equivalence/support.rs) · `sensor_reveals_only_exploration_without_power_or_strategic_permission` |
| E17 生产资格 | 国家、占领工厂及全科技测试方共用准入 | [`nations.rs`](../../crates/engine-client/tests/yr_core_equivalence/nations.rs) · `national_orders_share_one_admission_with_captured_factories_and_the_test_side` |
| E18 换厂 | 四方竞争同一已付款出口，不能多次放行 | [`handoff.rs`](../../crates/engine-client/tests/yr_core_equivalence/handoff.rs) · `four_contenders_cannot_duplicate_a_paid_release` |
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
| I34 秘密实验室 | 随机与固定按设施归属，三路逐帧验证生产与撤单。[占领语音在 F 批补验](m10-skirmish-acceptance.md#batch-f) | [`lab_production.rs`](../../crates/engine-client/tests/yr_core_equivalence/lab_production.rs) · `secret_lab_grant_cross_production_and_abandon_match_on_three_paths` |
| I35 渗透 | 只复位目标设施，断电约束保留 | [`intelligence.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs) · `infiltration_resets_only_the_chosen_silo_and_respects_shutdown` |
| I36 被盗科技 | 按渗透来源开放真实订单，只训练放行产物 | [`intelligence.rs`](../../crates/engine-client/tests/yr_core_equivalence/support/intelligence.rs) · `infiltration_authorizes_real_barracks_orders_and_trains_only_released_products` |
| J37 集成 | 核对十四项及实战名录，真实下单与直接布置分列。未穷举所有国家组合 | [`econ_entry.rs`](../../crates/engine-client/tests/yr_core_equivalence/econ_entry.rs) |
| J38 确定性 | 三路输入及回放差分。无版本兼容分支，远端规模待验 | [`yr_core_equivalence.rs`](../../crates/engine-client/tests/yr_core_equivalence.rs) · `yr_core_skirmish_three_independent_inputs_match_frame_by_frame` |
| J39 画面与性能 | 两组本地连帧，七组小场景采样。未覆盖全套同机退化对照 | [`lab_airstrike.rs`](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/lab_airstrike.rs) |
| J40 交接 | 五维自审与文档门禁，真人和远端独立保留 | [`check-docs.ps1`](../../.github/scripts/check-docs.ps1) |

<a id="entry-checks"></a>

### J37 · 从预览到真实入口

[实战名录](../reference/skirmish-roster.md#summary)有 125 项原版科技和扩展 HIND，120 项基础可用、6 项前置可用。24 个关联形态另计。下表归纳 14 项入口，涵盖生产、授权和用途。直接生成验证用途，订单、扣费与放行由生产测试单独覆盖。

| 对象 | 关联步骤 | 实证与限制 |
|---|---|---|
| DLPH、SQD | C10、G26 | 出舰、缠绕、压碎与解缠分测。缺完整航程和声波沿途验证 |
| GASPYSAT、GAOREP、NAINDP | D15、F21–23、G25 | 真实下单，卫星落位后检查远格。精炼器余数和工业锁价独立复核 |
| NACLON | F24、H30 | 一次放行派生一次克隆，堵满出口不递归、不补发 |
| CAOS、TELE、DRON、CLEG | C09–12、G26–27、H32 | 可验证改变索敌、单次抬升、寄生、抹除。持续运动和完整冻结见[特种作战](#special-ops) |
| SPY、CCOMAND、CIVAN、PTROOP | D16、E17–19、I35–36 | 渗透和三条被盗科技产线有独立断言，伪装与识破未开放 |

<a id="evidence"></a>

## 机制与未验边界

以下记录各工作项的专题测试及原版依据。C++ 路径相对 `ra2-decomp`，表现参照路径相对 `vera-mod-base`。原版词典和 INI 只读核对，运行时用 [Atomic 遭遇战包](../../crates/engine-client/scenarios/skirmish-pack/README.md)。

### A、B · 命中与子武器

[YRStrike 与 YRLaunch](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/combat.ini) 共用物理爆点和受击前态。目标被父伤害击杀时，分裂资格取命中瞬间的占用。连续表面约束直达、沿途和局部溅射。接触、越界、超时、拦截只能产生一次终止。`ExpireOnTargetLoss` 走超时终止，缺省冻结落点。分层命令另由 `b2_surface_targets.rs` 检验伪造点和失效面。两座设施充能与叠加天色见[核弹时序](m10-ability-acceptance.md#nuke-timing)。

**反弹扩展**。原版 `rulesmd.ini` 中 Grenade 引用 Lobbed，未找到装备它的实战单位。`src/bullettype.cpp` 读入 Bouncy，`src/bullet.cpp` 仅在无 Payback 时变速，接触时强制引爆。Electricbounce 用 ShrapnelWeapon 和数量 2。Atomic 的 `Bounce.Count/Restitution/Loss/MinSpeed` 控制法向反射、损耗与速度下限，沿法向微移避免重复接触，总 Lifetime 不重置。零次数不编码系数，默认包关闭。坡面连续接触和多面角落未单独压测。

**分裂**。`src/bullet.cpp:1124–1206`，Comet、SuperComet、Electricbounce、TeslaFragment。表现参照 `src/sim/combat/shrapnel.rs`、`laser.rs` 与 `electric_bolt.rs`。[分裂回归](../../crates/engine-client/tests/yr_core_equivalence/distribution.rs)按同一爆点核对。普通 SREF 产生 5 道，只有两个合格目标时先定向两道，余下三道在 5×5 内随机补发，保留误伤。精英样本首层 5 道、各派生 3 道，共 20 道。SHK、TTNK 普通不分裂，精英各 2 道。默认每级空地和建筑均不触发后继，两种触发资格可单独打开。`Eff_EmitAt` 在中心和八邻格派生九枚保留原射手的子弹。预算和静态环约束仍适用于子发射。飞行接触、散布反弹和跨层实拍另验。

### C · 附着与动作

- **异主挂接**。无外吊位宿主保留异主资格，有外吊位时由 `Attachment.Foreign` 放行，`Attachment.Exclusive` 限一个子体。子体保留所属、空间索引与受击资格，主动技能暂停。宿主死亡时经 `Eff_VisitAttachments` 清状态并弹出，无出口同亡。DRON 维修剔除与异常路径待验。
- **海战**。`c10_naval_grapple.rs` 独立夹具在水面按有机 20、非有机 10 周期压碎。声波先清敌方 Grappling 再解挂，沉没弹出。[实战三路](../../crates/engine-client/tests/yr_core_equivalence/naval/grip.rs)对照 `src/parasite.cpp` 的 UpdateGrapple、UpdateSquid、ExitUnit 和 `src/wave.cpp`。抓取 30 帧，每 40 帧挤压，普通 25%、精英 50% 触发处决。武器间隔 99，主动解缠后恢复 297，精英基础 40 另受军衔倍率影响。未联验出厂至交战、桥下分层和沿途折射。
- **瞬移与爆破**。`c11_teleport_landing.rs` 可跨闭合地形但不顶替占用者，清空后整次落位并推进 `teleport_seq`。`ivan_defuse.rs` 复用 IvanBomb 状态和标签，未拆时第 450 帧引爆一次，基础伤害 450。另测安放者离场后的 27 帧延时爆破及槽位复用隔离。与 IFV 换员未联验。

### D、E · 房间、视野与生产准入

- [房间输入](../../crates/engine-client/tests/yr_core_equivalence/room.rs)区分缺省和关闭，TechLevel 为 1–10，收车和多工程师参照 `src/infantry.cpp:760`、`src/building.cpp:2474`。YRAdmission 检查国家、六组前置（含 SMIN 替代 PROC）、工厂、费用和限额。见 `src/house.cpp:844–1079,6740–6776,7548`、`src/objtype.cpp:244–279`。[负数配额](../../crates/engine-sim/tests/production/product_limit.rs)按实际生产累计，提队和战役例外另验。
- **力场**。`src/super.cpp:745–776`、`src/house.cpp:6607,7733`。各实验室独立充能，按建筑中心严格小于 4 格筛选友方，保护 500 帧，所属方有效供电归零 1000 帧。界面参照 `src/app/match_runtime/super_selection.rs` 和 `src/app/sidebar_projection.rs`。声音、渐变、连续覆盖、渗透及多来源停电未联验。
- **视野**。`d15_visibility.rs` 验全图源、半径 0–64 遮蔽源、联盟、易主、撤销与探索保留。GASPYSAT 和 GAGAP 每 15 帧维护。NAPSIS 及地图版共享 3600 帧主动揭幕，只写探索，独立于电力和战略开关。`src/super.cpp:877–885`、`src/map.cpp` 的 RevealArea2 内限 10 格，实战按 rulesmd 的 15 格。界面另见 `src/render/sidebar_cameo_atlas.rs`。多设施长期规模、声音、意图线与识破未联验。
- **换厂与授予**。已付出口、未完工接续和重复接管见[争厂实测](m10-ability-acceptance.md#gh-boundaries)。`YRFacilityGrant` 以 House 标签和 `OnHouseTagChanged(Provider,Lost)` 处理来源撤权。出生标签与 FactoryOwners、海陆换厂、国籍与特殊授权、热键重派的组合仍待验。

### F、G · 经济与实战入口

- **锁价**。首笔正工作量冻结各费用行，零速不锁，暂停、缺款、换厂和失去折扣不重报价。两笔 900 先后开工，第二笔按 75% 为 675，退款限原实付额。[供电预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/power.ini)将不足时的供需比限到 0.5–0.8，满电 1，限时停电 0.5。价格提示待真人复验。
- **工时**。`src/techno.cpp:842–875`、`src/factory.cpp:201–209`。每多一座同类有效厂工时乘 0.8，纯 INI 对照 100、80、64 帧及第 20 帧变速。实战每 15 帧采样，GAOREP、NAINDP 为 1566 帧，GASPYSAT 为 918，CAOS 计入 1.1 倍为 648。已付出厂另需 39 帧。各国独立工时和海陆并行另验。
- **成交**。`Eff_TransferCounterScaled` 用 Scale 和 Remainder 按收款方与渠道结转，四份单价 25 的货按 1.25 倍分交、合交均得 125。[实战生产](../../crates/engine-client/tests/yr_core_equivalence/econ_entry.rs)对照 `src/unit.cpp:2712–2715`、`src/infantry.cpp:3978–3995`、`src/house.cpp:7821–7833`、`src/building.cpp:3277,3988,4078`。NAINDP 按 `PowInt(0.75,OwnedCount)` 进入载具和舰船报价。GAOREP 按实际交矿量每座乘 1.25，矿石和宝石分计余数。多矿物与成交飘字未联验。
- **放行**。`OnProducedFromFactory` 只在成功放行时绑定产物、完工厂和付款方。直接生成、变形、召唤、OnSpawn 同帧死亡不触发，堵门或 SetOperationHold 恢复后一次。见 `production.rs` 和 `b1_birth_emit.rs`，克隆和训练见 H30、I36。
- **服务**。`src/unit.cpp:806,842,870`、`src/techno.cpp:2574,8084` 及 RepairRate。防空履带车载五人，第六人拒绝。天生与精英恢复共享 14 帧一次的状态。外部维修另验。[双来源空袭](../../crates/engine-client/tests/yr_core_equivalence/support/field_ops.rs)按 `src/airstrike.cpp` 核对，出生传 Source，Eff_LinkEntities 关联各自机群。[空袭画面](#captures)另验。
- **拆弹**。`src/infantry.cpp:2245–2247`、`src/display.cpp`、`src/mouse.cpp:179,594`、DefuseKit、BombDisarm。表现参照 `src/app/input/context_order/queue.rs`、`src/app/input/cursor.rs` 和 `src/render/cursor_atlas.rs`。鼠标表 369 起 15 帧速率为零，只取首帧。三阵营实付 500 训练工程师，先拆弹后维修，过期无伤害。仅本人所属的其他对象可拆，自动警戒、敌方炸弹可见性与音画未验。

### H、I · 尤里设施、中立服务和渗透

- **驻军发电**。`src/techno.cpp:2584–2605`、`src/house.cpp:8347–8369`、`src/building.cpp:215–229`。YRGarrisonPlant 按基础 150、每人 100、上限 5 人及生命比例结算，满员满血 650，半血 325。只读 `ContentsCount` 复用容器记录。NAPSIS 落位、连通且有电时每 15 帧探测 15 格，断电或出售退隐。识破与声画未联验。
- **回收与克隆**。`src/techtype.cpp:526–545`、Soylent、RefundPercent。YAGRND 只收己方，入厂时按当前倍率结算。犀牛 900→675→900，GI 100、GGI 150、CIVAN 500，未声明基值的 800 夹具按 75% 工业倍率入账 300。NACLON 按 `src/infantry.cpp`、`src/building.cpp` 的出厂分支复核，堵满两圈只放行一份付费产物，清障不补发。多倍率、心控和寄生组合待验。
- **吸取与交战**。`src/techno.cpp:2456–2475` 全局 30 帧节拍，每次最多转 30，余额 7 仅转 7。断链不清其他来源停电。`src/techno.cpp:8922–8991`、`src/unit.cpp:668`、`src/building.cpp:4649`。Cond_WeaponEngaged 忽略冷却，YRGattlingMeter 普通 200/400/600、精英 100/200/300，RateUp=1、RateDown=50，地空共键。多种控制、超武、极限过载与 256 边界未联验。
- **中立设施**。CAHOSP、CATHOSP 共用 TechHospital，CAMACH 授予 MachineTechAccess。步兵每 50 帧回 20、载具每 75 帧回 5，满血停、最后来源失去即撤销。CAPOWR 供电 200，易主、死亡、出售均结算。HoverMissile、CAAIRP、CAOILD 的完整地图实拍待补。
- **秘密实验室**。`src/scenario.cpp:3440–3469`、`src/building.cpp:9388`、`src/house.cpp:856–861`、`src/sidebar.cpp:2180–2205`。[固定与加权预设](../manual/09-presets-and-examples.md#lab-grant)从 4 步兵、3 载具、1 建筑中授予资格，仍需适用工厂。结果写设施标签，收复不重抽，多来源合并。最后来源失效时 AbandonWhen 包含已付待放行订单，重复求值不重复退款。
- **渗透**。`src/building.cpp:8574–8650`、`src/infantry.cpp`、Spyable。原版顺序为雷达重盖、正发电设施停电、实验室偷科技、超武复位、储存设施 50% 可用现金、车厂训练、兵营训练。三路验证 1000 帧中断、奇数现金折半、双设施只复位目标、三种永久科技及实际出厂。另验超时空突击队瞬移拆楼和 IVAN、CIVAN 单次引爆。伪装、仓储份额、瞬移恢复和连续反馈待验。

<a id="special-ops"></a>

### 特种作战阶段复核

依据 `ra2-decomp` 的 `src/techno.cpp`、`src/temporal.cpp`、`src/teleport.cpp`、原版武器与全局词典、`rulesmd.ini`、`artmd.ini` 和 `soundmd.ini`。显示参考 `src/app/presentation/fire_effects.rs`、`src/app/presentation/instances/building_warp_draw_tests.rs`。以下测试位于 [nations.rs](../../crates/engine-client/tests/yr_core_equivalence/nations.rs)。前三项分别在明文、挂载预设和运行规则包上执行相同断言，没有在这些用例中逐帧互比哈希。

| 专题 | 已观察到的行为 | 仍需验证或完善 |
|---|---|---|
| 混乱 | `techno.cpp` 4934–4953、`PsychGasCreate`。超出控制资格的目标不转交所有权。`chaos_pulse_changes_automatic_acquisition_without_transferring_control` 验证付款出厂、免疫、己方排除、同阵营攻击与车辆 300 帧、步兵 600 帧的到期边界 | 二次喷放、强攻中断、心控并存与高密度索敌成本 |
| 抹除 | `temporal.cpp` 159、223、263、384–450。`temporal_contributors_stack_and_only_the_last_departure_releases_the_target` 观察 2 名普通射手每帧合计 16，撤掉 1 人后为 8，最后一人撤离后进度归零。再次施放达到最大生命 ×10 时移除 | 依赖 2 帧刷新状态，冷却 1 帧表示持续施法采样。缺完整动作冻结、工厂接触保护、精英和中断边界实测 |
| 磁力 | `techno.cpp` 9867–9946、`LocomotorBeam`、`MagneShakeWH`。`magnetic_orders_require_a_command_and_move_an_actual_hull` 使用己方强攻，测抬升、发射者离场后的拉近与回落，再测对建造厂的 80 点伤害 | 目前为一次带负径向分量的冲量。持续锁定、悬停、跨水陆跌落及二次伤害未完成。友军静置不构成敌方被动索敌的反例 |
| 生产 | `advanced_orders_follow_actual_factory_and_live_prerequisites` 验证缺少前置时没有扣款和订单，拥有前置后出厂、出售探测器后再次拒绝下单。测试方保留工厂要求 | 未做真人流程与逐帧音画确认 |

状态策略使用原有策略字节中的独立位，拒绝未知位。改变隐式敌我筛选时，显式关系和可见性仍走原过滤链。密集战斗下的友军候选检查、同帧高频播放与中断手感未测。

<a id="verification"></a>

## J38 · 本地门禁与回放首差

本地 `a10109c4` 加当时工作区，按[统一入口](../reference/testing-and-replays.md#test-flow)与[规则包门禁](../reference/testing-and-replays.md#rule-pack-tests)执行。普通测试 3,430 项、GPU 60 项、字体 1 项、零售 84 项，共 3,575 项通过。普通阶段列出的 146 个忽略用例中，145 个按上述专项另跑，剩余 1 个属远端 scale。`yr_core_equivalence` 常规 144 项，另 1 项以零售档执行，均已计入总数。Release 窗口客户端和仅 app 的无头程序构建通过，文档、依赖、许可、隔离、格式与严格 Clippy 通过。本轮未执行远端工作流、CnCNet 安装或真人手测。

`AbilityDef` 的 `AbandonWhen` 即使缺省也写入选项标记，影响规则指纹。`engine-sim/src/core/hash.rs` 在状态哈希开头写入仿真规则指纹。两栖综合用例的旧程序与当前程序仅临时排除该字段编码的诊断构建，产生的 600 帧录像逐字节一致。恢复该字段后，地图、初始状态输入及命令字节相同，文件差异仅在规则指纹和逐帧哈希区。首帧 `c755a85353e4bc56` → `244857f0daba26af`，600 帧折叠摘要 `ddc3ad08af35590c` → `d1a0a704a2ec88ac`。同一场景保留抵达、击杀、地形碰撞、两方交货与回放逐帧断言。诊断构建的改动已撤回。

两份黄金夹具相对本轮起点各 500 个状态哈希变化，保留原场景和篡改第 200 帧指令的负例。两栖对照验证的是该场景的字段影响，不将该对照外推成全部场景的跨版本行为证明。

| 场景 | 首帧 | 末帧 |
|---|---|---|
| `movement-lifecycle` | `23c2108aa4e6f64d` → `3747f6aa42271e87` | `c35e51bd4d204445` → `4f569db827af42ef` |
| `combat` | `e4b503f664b66e15` → `2af394d07ad9f1c9` | `2f2c11dfa89c164b` → `1cc22281f0f3d31f` |

<a id="captures"></a>

## J39 · 连续帧与本机采样

使用统一战区遭遇战包与 The Alamo 零售地图，在普通玩家授权视图采集。以下为 #134 历史导出，画面序号从零开始，PNG 每逻辑帧一张，GIF 延时按 70、60、70 毫秒循环。录像以外的测试布场只用于控制场景。连续画面证明可见变化，经济读数以仿真断言为准。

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

本机采样未覆盖等价构建三轮 P95 中位数的 5% 退化门槛，也未覆盖 Windows/Linux `standard` 与 `full` 的 32 玩家规模。光棱两级分裂、桥面隔离、解缠、磁电落地、伪装识破、力场、双设施复位及天色切换的联动画面须与上列两组实拍分开核验。

<a id="review"></a>

## J40 · 五维自审

1. **可维护性与确定性**　撤权先完成全部条件求值再按队列顺序退款。复用订单、计费与出口会话，不复制退款账本。修复已付待出口漏撤，保留撤单前失败和修后通过的同一用例。检查成本随活跃队列中的订单数增长，条件预算按单独立，规模开销留待远端验证。
2. **项目初心**　`AbandonWhen` 使用已有条件求值器，`Eff_LinkEntities` 使用原有 DataLink 的正反向索引和代际失效策略。派遣来源由出生事件传递，模板、奖励池和恢复时长归 INI。客户端不参与授权和付款。
3. **原版行为**　以原版授予资格、失去资格后的退款、机队离场和恢复为可观察结果。地图布场、工程师占领、实际队列和授权视图分开核验。实拍中有瞬时橙色菱形，尚未确认与原版的画面差异，保留原始帧复查。
4. **历史包袱**　设施标签是随机结果的唯一记录，取消旧的房主抽奖中转状态。实验室与永久渗透授权分离。无旧编码读取路径，历史验收记录只说明当时基线。
5. **UX 与封装**　固定、加权预设的两份 INI 原稿供回归和手册共用。侧栏按持有来源显示，正常国家资格不被误撤。本批未验伪装识破和实验室专属语音。
