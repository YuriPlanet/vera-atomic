# M6 · 遭遇战与画面验收记录

[文档目录](../README.md) · [里程碑](../roadmap.md#m6) · [当前差异](../reference/skirmish-behavior-audit.md) · [现行参数](../reference/skirmish-parameters.md)

M6 的读数仅适用于当时的包与构建。历史参考为 `vera-mod-base`（VERA `2b49b6823`，下文均用相对路径）、YR 1.001 词典、规则、美术、声音和本机零售素材。多组素材指[统一战区](m09-map-and-naval-acceptance.md#m9-1b)以前的取样，后续指纹变化见[回放首差](m10-04-11-combat-and-production-audit.md#verification)。

[建造与经济](#m65h) · [飞行与地表](#field) · [建筑动画](#m66c) · [枪火与碎片](#m66d) · [实战绑定](#live-bindings) · [指令及 HUD](#m67c) · [客户端对照](#client)

<a id="m65h"></a>

## M6-5h · 建造、经济与机场

| 机制与参考位置 | M6 核对值 | 边界与证据 |
| --- | --- | --- |
| 建造 · `src/sim/production/production_placement.rs` | 按目标足迹外接矩形向外找 `Adjacent+1` 格，只认己方存活提供者的实占格。普通建筑和两种高级防御取 2，GAPILL/NALASR 取 4，墙取 8。 | 墙、防御不扩基地。待放不揭雾、不供电、不启雷达。初始建筑与 MCV 变形独立。[落位测试](../../crates/engine-sim/src/world/topology/tests/additional.rs) |
| 维修 · `src/sim/production/production_repair.rs` | `RepairStep=8`、`RepairRate=.016` 分钟、`RepairPercent=15%`，每 14 帧一拍。标准造价除以满血步数再乘 15%，两次整除向下取整，至少 1。 | 点击切换维修。周期事件按同一前态扣 Money，不足时同时关停。实际治疗与受伤改变发电量。 |
| 工程师 · `src/app/input/context_order/entry.rs`、`src/app/input/context_order_retail_engineer_tests.rs` | 单选点击己方受损建筑或可占领目标，光标与发令共用筛选，抵达足迹邻格复验。 | 油井首次 1000，每 100 帧 20。己方修满，墙不可修，防御不可占。未接入多工程师削血。 |
| 强攻 · `src/app/input/context_order/{action,queue,orders,tests}.rs` | `Ctrl` 强攻地格或可见对象，`Ctrl+Shift` 攻移、`Ctrl+Alt` 警戒优先。 | 直击取半格内最近合法对象，空地也开火。炮弹按落点结算。编组排除被点射手，保留迷雾和关系过滤。[引擎约束](../../crates/engine-sim/tests/combat/force_attack.rs) |
| 晋升 · `src/sim/combat/{veterancy,record_kill}.rs`、`src/sim/movement/bump_crush.rs`、`src/rules/object_type/reader.rs` | `VeteranRatio=3.0`，敌方造价累计 3 倍老兵、6 倍精英，可跨级。GI 变形保留经验，碾压接触移除和武器致死分别记一次。 | 友军误伤、装饰、树木不计。建筑、CMIN 和工程师不晋升。未覆盖全部精英武器替换。射手已销毁时弹体仍结算，无人领奖。 |
| 资源 · `src/sim/ore_growth.rs` | Riparius 价值 25，生长与扩散均为 6%，独立间隔 660 / 2200 帧，候选限额分别钳到 5–50 / 5–25。Cruentus 价值 50，不再生。 | 稀疏格按帧、资源与操作确定性抽样。[独立时钟回归](../../crates/engine-sim/tests/production/tile_resources.rs) |
| 采运 · `src/sim/miner/{miner_system,miner_dock,ore_scan,refinery_dock}.rs`、`src/sim/world/{cmin_dock_cycle_tests,harvest_field_cycle_tests}.rs` | CMIN / HARV 速度 4、ROT 5，容量 20 / 40。CMIN 在 50 格内占位后传送，超距驶近，传送序号阻止插值横穿。HARV 正常行驶。 | 采集 19 帧、续采距离 6、入口 (4,1)、倒车卸货 29 帧。泊位忙时重选，无严格先到先服务。仅测直接入账。[后续仓储](m10-02-economy-and-garrisons-acceptance.md#storage) |
| 机场 · `src/sim/aircraft/{airfield,idle_entry,dock_cycle_tests}.rs`、`src/sim/docking/airfield_reload.rs` | GAAIRC 占地 3×2，`DockingOffset` 的 (0,±128)、(256,±128) 对应 (1,0)、(1,1)、(2,0)、(2,1)。停靠高度 0，方向随宿主。[四机复验](m08-combat-acceptance.md#m8-airfield-depth) | 排队、出击均占容量。弹药 1，`ReloadRate=.3` 即 270 帧，逐机检查电力，低电跳过该拍。基地失效时停机对象损失，空中无空位改降则移除。[预约与改降](../../crates/engine-sim/tests/production/service.rs) |
| 国家与战机 · `rulesmd.ini` 的 ORCA、BEAG、Maverick、Maverick2、ORCAAP | 美国、法国、德国、英国用 ORCA，韩国编号 1 用 BEAG。造价均为 1200，标准工时 756 帧，轻甲，生命 150 / 200，速度 14，转向 3，视野 8。对地伤害 150 / 200，间隔 10，混凝土 75%。 | 每帧最多转 3/256 圈，巡航高度 1500/256。M6 未模拟固定翼盘旋与坠毁动画。美国由共用 GAAIRC 改为 AMRADR，见[美国伞兵](m10-ability-acceptance.md#air-support)。 |
| 美术与声音 · `src/app/presentation/instances/{foot_depth,helpers}.rs`、`src/app/presentation/{ammo_pip_tests,ui_overlays}.rs`、`src/app/match_runtime/sound_dispatch.rs` | FALC、BEAG、GAAIRC 及语音、开火声核对 VXL、HVA、Cameo、阴影与 `pips2.shp` 第 13 帧。 | 真实素材配合成机位，离屏核对屋顶、四机独立拾取和投影阴影。 |

落位读取实际占格，治疗以提交后的有效增量为准，跨形态继承在销毁前保存指定计数。服务记录宿主句柄、槽号、阶段及到期帧，待产占用由订单推得。[机制回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/mechanics.rs)与[整局生产回归](../../crates/engine-sim/tests/skirmish_runtime/skirmish_pack_runtime.rs)直接编译原稿。

### 首轮回放与规模

- 落位、服务、资源时钟和效果字段，以及会话与租约状态改变了指纹与黄金流。重录原场景后，两套 500 帧录像末帧为 `32265c7d0eba294e` 和 `a63fdb791edbee4e`。下文同基准均指此组。
- [独立输入](../../crates/engine-client/tests/yr_core_equivalence.rs)逐帧核对明文、挂载预设和直接运行包。[离线编译](../../crates/engine-client/tests/yr_compiler/mod.rs)另验克隆计价和国家限制。
- [首轮规模产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48982221599)在旧摘要检查处停止。逐字节核对两平台每端 20 条 500 帧流、6 份黄金录像与对象录像，满世界变形值均为 `ef420d208a3e0866`。更新[固定摘要](../../.github/baselines/scale-hashes.json)后复验通过。32 玩家、20,000 实体、单 worker 关观察的混战 P95 分别为 Linux 22.90 ms、Windows 21.19 ms。此为托管机样本，不作为同机提速结论。
- RTX 5060 Vulkan、1920×1080 离屏，20,000 精灵、8 束光、4 次冲击、8 条拖尾共 6 次绘制，两次各 60 帧 P95 为 24.75 / 24.51 ms。测量从提交至完成，排除场景构建与读回。
- 《The Alamo》普通盟军、韩国、苏军的建造、维修、强攻、采运与起降手测须查对应 PR，自动化结果不计入真人验收。

<a id="field"></a>

## M6-5h · 飞行与地表现场

修正前构建 `47f502a7` 的 F9 包本机逐帧复验 17,690 帧，末帧 `9ca963d622016e77`。新规则沿用命令流做行为差分，不要求旧哈希相同。

| 时间 | 修正前的观测 | 复验目标 |
|---|---|---|
| 4013、4107 | 部署态连续强攻不同地格，实体朝向保持 0 | 表现层按真实瞄准向量播放完整片段 |
| 13500、13531 | 强攻地面，31 帧后发射 | 对齐机头、射程及弹药再发射 |
| 15386 | 四机同令，两机长时间盘旋 | 四机均抵达、返回各自机位 |
| 17339 至 17691 | 目标消失后末弹至少残留 352 帧 | 丢失代际目标后结束，禁止转移到复用槽 |
| 地图投影 | 308 格矿与 59 格宝石均为 12 | 有密度数据时保留各格 1–12 档 |
| 阴影 | 地面与空中使用不同的深度偏置 | 单帧无法证实闪烁，另用连续帧验收 |

### 只读参考

`src/sim/aircraft/{attack_mission,landing_base,airfield,enter_mission}.rs`、`src/sim/projectile/homing.rs`、`src/sim/tiberium/mod.rs`、`src/rules/overlay_types.rs`、`src/app/presentation/instances/{overlays,units}.rs` 与 `src/render/vxl_shadow.rs`。自动化夹具另用实战包与平坦合成地图隔离地形和其他交战事件。

### 首轮同输入差分（`1c7e4a17`）

沿用地图快照、初始资源和命令更换运行规则，复跑 17,690 帧。13556 帧发射，机头与弹道水平朝向均为 18940。15386 帧改令后四机分别于 15560、15563、15563、15571 帧复位，高度与机场一致。目标机于 17281 帧损失，末弹在 17282 帧清除。未测矿量重新导入、客户端连续帧或真人手感。

对照 `src/sim/combat/projectile_delivery.rs`、`src/sim/projectile.rs` 与 `src/sim/combat/in_range.rs`，近炸按相对运动取 0.25 格容差、2 格掠过半径，对地延迟 2 帧，对空无延迟。FV 最小距离 1，实体射程地 6、空 10。ROT 60 和 100 限制每帧转角。代际失效按超时移除。51 和 25 帧为本包按两倍交战航程向上取整的保护上限。

部署开火参考 `src/sim/combat/combat_weapon.rs` 与 `src/sim/combat/combat_tests/fire_path_tests.rs`。以观察方可见的已提交瞄准点确定朝向，八方向各 6 帧，开火后保留上一次有效朝向。部署、收起使用变形事件的替换层时钟。

### 地表与连续帧

- 零售场景显式设置 `DensityLevels=12`。保留密度字节 0 对应的一份资源，缺数据才用初始量。普通矿平地 12 图、四种坡向各 2 图，宝石平地 12 图。选图与密度帧正交，不修改每份货值。见[导入与快照](../../crates/engine-client/src/app/session/retail_scene/tests.rs)和[合成图组](../../crates/engine-client/src/visuals/tests/resource.rs)。
- [零售资源像素](../../crates/engine-client/src/window/visuals/retail_resource_depth_tests.rs)对照空底与真实 TMP。旧配置 1 倍损失 512/512 个非黑矿石像素，偏置一行后 1.25 倍仍差 1/810，两行无效。改为一行偏置，颜色、透明度和深度同取整数纹素，普通矿与宝石满格在 1、0.9244、1.25 倍均无差异。另验各密度车辆遮挡与拾取。
- VXL 遮罩按覆盖行中心加一行，深度只读。坡面沿连续格边计算支撑，空中投影在插值后的坐标采样地表。[坡面像素](../../crates/engine-client/src/window/visuals/retail_depth_tests.rs)覆盖停镜、平移、缩放、亚格移动和高地接缝。对照只在测试中移近遮罩，保持相机、地形和混合不变。[四机坪](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_world/pads.rs)验证共存、拾取及五个升降样本的投影恒定。后续见[动态 VXL 与阴影缓存](m08-combat-acceptance.md#m8-vxl-gpu)。

### 第二轮现场与复测

`1c7e4a17` 同局三份 F9 均通过原构建无头复验，最长 6,918 个输入帧，末帧 `58e2aa87b97d57cd`。下文按画面帧计，保持地图快照、初始实体和命令，重编规则。

#### 入场、改令与返航

从 `src/sim/aircraft/{move_mission,idle_entry,enter_mission,attack_mission}.rs` 沿 `src/sim/world/{aircraft_attack,aircraft_fire_location,fly_process,fly_landing}.rs` 核对到 `src/sim/movement/{air_movement,fly_height}.rs`。参考升至半高才允许水平飞行、近场减速、半格内低速转降落、降落时收正。

- 原现场第 5,581、5,639、5,703、5,749 帧移动改令，5,871、5,928 帧强攻同一地格。旧版要求坐标完全相等，6,919 帧距机位约 0.032 格，仍在高度 7.484 转圈。改为每帧爬升 20/256 格，水平加速度为顶速的十分之一，半格容差进场后扫掠至机位，横移与回正独立。
- 复跑中第 5,880 帧发射，第 5,921 帧回到位。第二次显式指令等待补弹，第 6,231 帧再次发射，第 6,272 帧回到原坐标和朝向，高度 1.625。另一架于第 6,861 帧归位。[相对指令与转向回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/field.rs)覆盖连续改令、释放时机、补弹与持续停稳。
- 同时复跑首轮 17,690 帧输入。第 13,523 帧发射时机头与弹体水平方向相差约 10°，在配置的余弦阈值 0.98 内。四机同令后分别于第 15,620、15,625、15,627、15,631 帧复位。目标损失与末弹清除仍为第 17,281 和 17,282 帧。
- 定点制动距离限制返程速度，升降共用 `LiftRate`。参考实现采用分段减速、随高度变化的下降率与独立攻击选点。仅验命令、返航和瞄准，未比对每帧坐标。

#### 阴影、开门与步兵

- `src/render/vxl_shadow.rs`、`src/app/presentation/instances/units.rs`。按矿车现场朝向、海拔、步长和 1.8 倍缩放，[零售平地 TMP 对照](../../crates/engine-client/src/window/visuals/retail_resource_depth_tests.rs)连续 12 个位置与前移遮罩。阴影按地形世界像素行取深度，只过滤覆盖率，不同颜色通道样本由 10,725 降至零。相邻帧遮罩重心与预期水平位移相差小于 0.2 屏幕像素。
- 核对 `src/sim/world/techno_ai/building_missions.rs`、`src/sim/door.rs`、`src/rules/object_type/reader.rs` 和 `src/app/presentation/instances/shp.rs`。原版两座战车厂 `DeployTime=.044` 折合单程 39 帧，卸载期间切换 `DeployingAnim` 与 `UnderDoorAnim`。M6 以可见队列或出厂事件驱动 39 帧预开、衔接与关门。[M8 工厂放行](m08-combat-acceptance.md#m8-d)改为完工后等待开门再放车。
- `src/sim/production/production_spawn.rs` 的 `ExitCoord` 与 `src/app/presentation/instances/{foot_depth,shp}.rs`。仅用 Vertical 与 12 像素前移时，兵营首帧可拾取 20/254、127/343 个步兵像素。按锚点至足迹前缘另补 30 / 15 像素，6 帧归零。[两方实战包测试](../../crates/engine-client/src/window/visuals/building_event_tests.rs)核对首帧 GPU 可见性、前 12 帧拾取、建筑背面遮挡及车厂门时钟。

<a id="m66c"></a>

## M6-6c · 战斗与建筑动画

明文包和零售图像的对照，原生入口见 [SHP 生命周期](../manual/06-battlefield-visuals.md#shp-lifecycle)。

| 项目与参考源码 | 可观察行为与本包边界 |
|---|---|
| 步兵死亡 · `src/sim/world/infantry_death.rs`、`src/sim/anim_class/ai.rs`、`src/sim/anim_class/flaming_guy.rs` | GI 两形态、E2、ENGINEER 共用映射。InfDeath 1、2 用 Die1、Die2，3 用 13 帧 S_BANG34，5 用 15 帧 ELECTRO，前 3 帧播 5 次。4 的 FLAMEGUY 共 216 帧，前半为主体，仅夹具验证八向跑动和收尾。 |
| 火点与扳手 · `src/sim/anim_class/damage_fire.rs`、`src/app/presentation/ui_overlays.rs`、`src/render/selection_overlay.rs` | 按 `src/sim/movement/ground_pose.rs` 锚定西北起点格北角，高于格心 15 像素。DamageFireOffset 跳过终止标记，GAPILL 不补点。普通建筑 ≤50% 轮换 FIRE01/02/03（30、64、30 帧），驻军 25% 只验分段。16 种建筑按友方可见维修状态画 MOUSEPAL 55×43 的 7 帧 WRENCH。 |
| 金属碎片 · `src/sim/combat/techno_death.rs`、`src/sim/voxel_anim.rs`、`src/sim/anim_class/bounce.rs` | 按 MinDebris、MaxDebris、DebrisAnims，缺省用 MetallicDebris。大小各十种，第十为 DBRS10LG、DBRS10SM。后者 30 帧、其余 15 帧，均播前 15 帧。落地分别用 TWLT036、TWLT026，仅 DBRIS1LG、DBRIS5LG、DBRIS8LG 带 SMOKEY2。按初速与重力近似，不结算伤害。 |
| 变卖 · `src/rules/buildup_asset_catalog.rs`、`src/sim/building_construction.rs` | SellBuilding 直接销毁按最后可见姿态反播建造主体和影帧，过滤摧毁特效、损失提示与声音。BuildupTime=.06 分钟折为 54 帧，整除主体图数，每图至少 1 帧。退款、占格、拾取随实体移除。 |
| 生产吊臂 · `src/sim/production/production_placement.rs` → `src/sim/radio/receive.rs` → `src/sim/building_art.rs` | 成功放置后只触发原生产者，生产完成、等待选址、取消都不触发。GACNST 完好 0–19、受损 20–39，NACNST 完好 0–20、受损 22–41。Rate=200，按播放速率换算节拍，结束恢复闲置。 |
| 飞行尾迹 · `src/sim/projectile.rs` | 仅夹具按连续可见帧的前一位置释放 SHP。实战 IFVMissile、MaverickRound、Maverick2Round 只用 D8D8FF 线尾。 |

### 本地验收口径

- 六组零售素材核对解码，另验可见性、来源代际、生命边界、取帧及池回收。未覆盖所有火点遮挡。
- 20,000 实体同屏固定场景，单独运行 `gpu_twenty_thousand_water_and_smudges_gpu_ab`。独立显卡（Vulkan），1920×1080，每组离屏采样 60 帧。关闭动画时 P50 / P95 为 13.704 / 15.485 ms，地形与不透明精灵各 1 批。开启 128 个合成片段后为 13.154 / 15.943 ms，地形 1 批、不透明精灵 2 批。峰值实例数 20,000 / 20,128，丢弃均为零。计提交至 GPU 完成，排除仿真、动画采集、构建与回读。单轮 P95 增加 0.458 ms（约 3.0%）。
- 2026 年 12 月 13 日，本地 CI 2,664、GPU 53、零售 32 项通过。另验火点、扳手、烧死、尾迹及盟苏画布。剥离绑定和三路逐帧等价通过，黄金流同基准。
- 当批未验双平台和《The Alamo》盟苏真人场景，包括并行落位、半血起火与维修、出售与战损互斥、步兵死亡和碎片落地。

<a id="m66d"></a>

## M6-6d · 枪火、线尾与碎片的逐帧核对

读数来自明文包与正版素材的[离屏回归](../../crates/engine-client/src/window/visuals/parity_tests.rs)。参考端仅核对源码和原始配置，未做双进程同帧截图比较。

| 核对项 | VERA 源码与原始声明 | Atomic 观察与处理 |
|---|---|---|
| 八向闪光 | `src/sim/combat/world_fire.rs` → `src/sim/combat/fire_coord.rs` → `src/util/direction_tables/quantize.rs`。M60、Para、Vulcan、Vulcan2 的 `Anim` 各有八个方向 | GI 两形态、碉堡、哨戒炮按瞄准方向选图并旋转偏移。MGUN 由 3 帧恢复 6 帧，亮帧 0、2、4。512×512 夹具第 5 拍上方 280 行非黑像素由 0 增至 375，第 6 拍归零。HTK 双武器用 GUNFIRE。M1Carbine 仅声明驻军 OccupantAnim。野外 E2、FV、ORCA、BEAG 只留自身开火帧。 |
| 连射与线尾 | `src/util/flh_transform.rs`、`src/sim/combat/projectile_delivery.rs` → `src/app/match_runtime/sim_tick.rs` → `src/app/presentation/line_trails.rs`、`src/render/line_trail.rs` | FV 向 +X 发射，第 2、6 帧两弹从 (10.75, 10.3125, 0.703125) 和 (10.75, 10.6875, 0.703125) 出生，按 ±48 lepton 换边。三条 DRAGON 线尾每逻辑拍减 16，首段 239/255、末段 15/255。SHP 烟尾仅验[夹具](../../crates/engine-client/src/window/visuals/animation_pool/tests/smoke.ini)。 |
| 分段淡出 | `src/sim/anim_class.rs`、`src/rules/art_data.rs`、`src/app/presentation/instances/overlays.rs`。`Translucent=yes` 优先于 `Translucency=50` | 按 SHP 图号和有效帧数分档。12 种命中、死亡与碎片落地片段逐段验证 1、0.75、0.5、0.25。ELECTRO 保留循环。 |
| 碎片与节拍 | `src/sim/anim_class/ai.rs`、`src/sim/anim_class/bounce.rs`、`src/sim/game_options.rs`。SMOKEY2 与 FIRE01 至 FIRE03 未开启 `Normalized`，TWLT026 与 TWLT036 开启 | 三种碎片按绝对帧号间隔放烟。无地表采样时按触发高度落地，10 lepton 偏移只用于空中。火点每图 2 拍，落地爆炸 60 TPS 每图 2 拍、其余五档 1 拍。电厂样本 4 枚碎片，第 85 拍碎片和动画池均空。三块 VXL 夹具另验翻滚与触地静止，实战建筑用金属 SHP。 |
| 保持原行为 | `src/sim/building_art.rs`、`src/sim/anim_class/damage_fire.rs`、`src/app/presentation/ui_overlays.rs`、`src/sim/building_construction.rs` | GACNST、GAPOWR、NAPOWR 半血活动段分别从 3、8、19 开始。GAPOWR 在 51% 无火，50%、26%、25% 各两处，恢复后消失。30 TPS 核对维修扳手七帧。该建筑展开第 0、24、49 拍分别与变卖第 49、24、0 拍离屏 RGBA 相同，变卖第 50 拍无残影。 |

Windows 本地 CI 2,676、GPU 54、零售 38 项通过，含 6 项新增素材回归。覆盖视觉绑定、精简规则包、三路逐帧等价与无头依赖隔离。黄金流同基准，客户端和无头程序均完成 Release 构建。

M6-6c、M6-6d、M6-7c 未覆盖离线生成包、全部地图遮挡、叠色或真人观感，见[集中复测](../reference/testing-and-replays.md#playtest)。

<a id="live-bindings"></a>

### 实战对象接线复核

以下计数取自当时明文 `skirmish-pack` 的静态声明。

| 范围 | 参考源码与接入结果 |
|---|---|
| 对象与 HUD | `src/app/input/tooltips.rs`、`src/app/presentation/sidebar_render.rs`。65 模板含 40 个常规视觉、24 个可选视觉和一个自移除标记。核对 35 个 `UIName`、29 个 `Cameo`。缺名回退本地化生产标签。资金、四页签、部署和维修留英文回退。四组 Pip 无实战载客模板。 |
| 变卖与时钟 | `src/sim/production/production_sell.rs`、`src/sim/game_options.rs`、`src/sim/anim_class/ai.rs`。按技能过滤战损反馈，移除逆播层仍抑制死亡播报。蓝图和生产者落位共用起播逻辑，完好和受损同步，变速保留进度。烟尾按间隔轮换，覆盖重复绘制与间隔、候选数均为 2。 |
| 命中 | `src/sim/combat/detonation_anim.rs`、`src/sim/projectile.rs`。SA、SSA、HARVWH 的六个开火源在瞄准点播 PIFFPIFF，磁暴播 TSTIMPCT。两种空射弹到达时播 S_CLSN58 并使用弹坑配置。 |
| 破坏与烟雾 | `src/sim/combat/techno_death.rs`、`src/sim/particles/spawn.rs`、`src/rules/object_type/reader.rs`。战机、围墙和地图墙有爆炸，电厂各加一个候选。24 个受损烟雾源含两种基地车、超时空矿车、两种战机及磁暴线圈。移动灰烟间隔 10 帧、寿命 80 帧、垂直初速 9，未模拟风和加速度。 |
| 碎片 | `src/sim/voxel_anim.rs`、`src/sim/anim_class/bounce.rs`。16 种原有建筑之外，油井使用自身列表，两种基地车、灰熊及战机使用金属组，两种矿车使用 TIRE。独立体素组与 SHP 组共用运动采样，轮胎未复刻弹性碰撞。原参考读取区分 `Maxdebris` 与 `MaxDebris`，犀牛、IFV 和防空履带车不强开碎片。移除显示占位实体改变包指纹，仿真格式与黄金场景不变。 |
| 声音 | `src/sim/world/crash.rs` 和 `Report`、`DieSound`、`CrashingSound`。11 个音效按片段播放。电厂用 PowerPlantDie，建筑不强加 Explosion14。战机有选中、移动、攻击语音和移除时的坠毁声，黑鹰有第二发射音。未分坠落和触地，矿车仅留移动语音。电台和循环声见 [M7](m07-interface-acceptance.md)。 |
| 蓄能动画 | `src/sim/world/techno_ai/building_missions.rs` 将两座塔的 SpecialAnim 和充能报告绑定在延迟开火的开始。M6 只有活动层与开火效果，后续 [M8 战斗时序](m08-combat-acceptance.md#m8-d)接入实际 28 帧前摇与中断。 |
| 矿厂 | `src/sim/building_art_storage.rs`、`src/rules/effect_asset_catalog.rs`。L1–L4 按 25%、50%、75% 分档，盟军第四档未找到素材。M6 直接入账，只显示最低档与卸货。[M10-2](m10-02-economy-and-garrisons-acceptance.md#storage)另验实际库存。 |

**核对证据**

- 静态对照 189 项。35 个名称键、29 个图标、9 个侧栏文字键、42 组命令语音候选、15 组开火音效候选、11 个动画音效名、24 组碎片上下限与来源一致。语音只比对语音候选集合，不含电台前后缀、音量和随机频率。
- Windows 本地 CI 2,685 项、精简绑定与三路逐帧测试通过，黄金流同基准。客户端和无头程序均完成 Release 构建。无头程序从明文及挂载预设导出的规则包 SHA-256 同为 `58bb716cb6709b674bf38316fdc7433b3986e3747e128365613e355686387715`。
- `gpu` 通过 54 项。RTX 5060、Vulkan、1920×1080 的两万实体合成动画夹具，关闭及开启 128 个独立片段的 P50 分别为 14.803 和 14.639 ms，P95 分别为 16.154 和 16.297 ms。地形均 1 批，不透明精灵由 1 批变为 2 批，峰值实例 20000 和 20128，均无丢弃。此次并行运行本地门禁，数值仅描述这次采样，不代表实战帧率。
- `retail` 通过 38 项，覆盖零售素材预设解析、独立轮胎体素实际出图与音频解码。《The Alamo》第 90 帧盟苏命令栏展开与折叠共四张整图与本地 M6-6d 基线逐字节一致。这里比较的是同机前后版本，真人复测与远端双平台门禁待验。
- 对照本地 M6-6d 的 38 张同名离屏图，37 张逐字节一致。动员兵瞄准点新增 9 个像素，未增加枪口火光。七帧枪口独立截图不变。另存的首帧合成图在 32 个瞄准点共新增 288 个像素。

<a id="m67c"></a>

## M6-7c · 指令与 HUD 反馈

原生入口见[战术反馈配置](../manual/06-battlefield-visuals.md#tactical-feedback)。

| 对照路径 | 核对结果和接入边界 |
| --- | --- |
| `src/app/input/context_order/orders.rs`、`src/app/input/dispatch/selection.rs`、`src/app/presentation/target_lines.rs`、`src/app/presentation/render/build_instances.rs` | 选中与下令启动 25 逻辑帧计时。普通确认线为实线，两端带 3×3 标记。Atomic 用一像素宽和可配 RGB，攻击优先读取当前观察帧的瞄准意图，移动折线只读剩余命令点。Shift 通过已有 `append` 位追加移动。 |
| `src/app/presentation/ui_overlays.rs` | VERA 按选中或悬停状态显示编队，步兵与建筑使用不同投影偏移。M6 以实际血条左上角统一定位，用现有字体绘制 1–9，避开右侧军衔和下方货格。后续按[选区与编队复验](m08-combat-acceptance.md#m8-e23)补齐第十组 0。 |
| `src/app/input/tooltips.rs`、`src/ui/tooltips.rs` | 战术拾取后再次检查可见性，延迟 1000 毫秒，显示 10000 毫秒。明文包为 35 个模板配置名称，GI 两形态、灰熊和黑鹰分别对应 `Name:E1`、`Name:MTNK`、`Name:BEAGLE`。不向隐藏蓝图、已离开视野或隐形的实体提供名称。 |
| `src/app/input/messages.rs`、`src/ui/messages.rs` | 原版 `MessageDelay=.6`，VERA 用 16 毫秒时间单位换算为 8640 毫秒，左侧内缩 3 像素，行距 19，通常最多展示 6 行。Atomic 选用本方出厂、落位、损失及命令被拒四类通知。只保留有限行数，不新增聊天协议。 |
| `src/rules/ini_value.rs`、`src/rules/object_type/queries.rs`、`src/app/presentation/ui_overlays.rs` | `PipScale=Ammo` 对应移动单位 `PIPS2` 第 13 帧（零基），空弹不留轮廓。两种战机均为一发。矿车维持五格。原版 FV、HTK 可分别载 1、5 名，E1/E2 的白色及工程师的蓝色对应帧 3、5。M6 明文包未挂载这些容器，载客格用实际容器进出机制中的入舱夹具验证。按尺寸计量见 [M9 运输](m09-map-and-naval-acceptance.md#m9-5)，FV 实际换装见 [M10-1](m10-01-architecture-acceptance.md#crew)。 |

本地 CI 2,672、GPU 54、零售 32 项通过。覆盖精简绑定、句柄失效、迷雾、倒计时、容器、计数器、离屏线条和文字裁剪。三路等价通过，黄金流同基准。

<a id="client"></a>

## M6 客户端验证范围

现行配置见 [视觉预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)、[宿主绑定](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 和 [HUD 布局](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini)。

| 项目 | 当时的观察 | 验证边界 |
|---|---|---|
| 雷达与建筑 | M6 的 NARADR 在生命值 ≤50% 时切到 46–90，缺电暂停，独立影帧。[M10.5](m10-5-in-game.md#building-art) 补齐两档末帧，受损段现为 46–91。矿场按空闲、回程、抵达显示灯光。 | 六组素材核对天线完好和受损的首末帧与回绕影帧。SHP 和 VPL 共享上限 16 → 160 MiB，峰值 19,932,929 个像素或表字节。[统一战区预算](m10-ability-acceptance.md#统一战区素材预算与本地门禁) |
| 步兵 | 八向行走每帧 3 拍，工程师三处起帧，GI 有向收展。可见受伤触发卧倒、匍匐与恢复。 | GI、E2、ENGINEER 逐拍验证，规则影响见 [M8](m08-combat-acceptance.md#m8-d)。 |
| 战车 | HTK、HARV 显式炮塔位移。先偏移车身，再按目标算 FLH。火光优先取同次弹体出生位置。 | [弹体用例](../../crates/engine-client/tests/pack_rules/skirmish_pack_projectiles.rs)覆盖自动开火、移动目标、地形与连射。HARV 为即击。 |
| 灰熊和犀牛 | 平地 5 格由 20 帧降至 14 帧，峰值由 352 降至回归要求的 185–210 lepton 范围。可选地面提前量按朝向、速度修饰和当前加速比例估计 | 不预测转向、未来路径或地表变化。4 格射程下 1–3 级孤立脊可越过，4、8 级陡坎会拦截。测试另含高差目标 |
| 迷雾边缘 | 八邻域去掉已被边覆盖的角，再选单边、复合边或角帧。上传完整菱形时扩展上沿两侧，保留自定义透明区 | 256 种邻域选帧对照通过。合成全暗菱形在 1 倍下格内有 30 个漏亮像素，修复后 1 倍、1.25 倍均为 0。未将所有地图白线都归因于此 |

### 地形判定

`src/sim/combat/line_of_fire.rs::cell_blocks_line_of_fire`、`src/sim/world/projectile_collision.rs`。YR 的 Cannon 开启 SubjectToCliffs，FlakTProj 关闭。YRCannon 的 `TerrainStep=4` 比较邻格上升量及发射高度，陡坎按实际轨迹与顶面相交判定，其余地表允许穿入四级。不提前引爆。省略该键时按地表扫掠。

### HUD 与遮罩

- `src/app/sidebar_projection.rs::advance_credits`、`src/ui/sidebar/power_bar_anim.rs`、`src/app/presentation/sidebar_gadgets.rs`、`src/ui/sidebar/gadget_flash.rs`。盟苏资金与电力过渡 8 拍，缺电 5 拍、就绪页签 10 拍切换。同帧重绘不推进，换阵营或倒退重置。[M7](m07-interface-acceptance.md)改按差额和时间桶更新。
- `src/app/presentation/sidebar_render.rs` → `src/render/radar/anim.rs`，另查 `src/render/sidebar_chrome.rs`、`src/app/presentation/render/build_instances.rs`。雷达 0 帧离线、32 帧在线，切换从当前帧折返，首次直显已知状态，权限取实际读数。盟苏画布覆盖离线、起点、中段与终点。
- `src/sim/vision/mod.rs::shroud_edge_mask_8bit` → `src/sim/vision/cell_reveal.rs` → `src/render/shroud_buffer.rs::cell_fill` → `src/render/shroud_compose.wgsl` 以 0xFE 表示透明。正版 SHROUD、FOG 均为 60×30、96 帧，边缘样本一半透明。只修完整菱形，保留未探索遮挡。[离屏像素](../../crates/engine-client/src/gpu/offscreen/fog_tests.rs)

### 其他客户端对照

| 参考路径 | M6 覆盖范围 |
| --- | --- |
| `src/app/input/keyboard.rs` → `src/app/persistence/keyboard.rs` | 规则来源、场景与视觉解析，重载失败保留会话。 |
| `src/app/debug_tools.rs`、`src/app/telemetry_capture.rs` | 公开绑定显示类型、名称、ID，剥离名称仅显示类型与 ID，无来源时不显示文件行号。 |
| `src/rules/art_data.rs`、`src/app/input/entity_pick.rs`、`src/app/presentation/instances/units.rs` | 油井 2×2 占地、捕获收入和回放，旧地图不覆盖规则。 |
| `src/map/lighting.rs`、`src/render/overlay_atlas.rs`、`src/app/presentation/instances/overlays.rs` | 灯光默认值、高度、RGB 分离，覆盖物数据帧及深度。静态验地图指纹、选帧及去重，GPU 另验遮挡，零售另验 Alamo 的 CAFNCP。未验整数舍入、桥梁特绘、矿石选图及动态照明。 |
| `src/sim/combat/combat_weapon.rs`、`src/sim/combat/world_fire.rs` → `src/sim/combat/fire_coord.rs`、`src/app/presentation/fire_effects.rs` | 同一 Ability 绑定 FLH、光束、动画与声音，验证朝向、目标和多技能隔离。 |
| `src/app/presentation/sidebar_render.rs`、`src/ui/sidebar/sidebar_view.rs`、`src/app/presentation/layout_parts.rs`、`src/app/presentation/sidebar_gadgets.rs`、`src/ui/sidebar/frame.rs`、`src/render/batch.rs` | 侧栏绘制与命中共用坐标。验证分组、具名网格、页签、缺名诊断和重载后的选中面板。 |
