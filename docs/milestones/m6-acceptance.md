# M6 · 遭遇战与画面验收记录

[文档目录](../README.md) · [里程碑](../roadmap.md#m6) · [当前差异](../reference/vera-base-differences.md) · [现行参数](../reference/skirmish-pack-yr-parity.md)

本页保留 M6 的参考位置、现场输入、修前修后读数和当时的验收边界。下方数字仅适用于记录中的包与构建。后续已使用[统一战区](m9-plan.md#m9-1b)，文中的多组零售素材指当时的取样范围。历史录像与目前的规则指纹分开，后续变更见[回放首差](m10-foundations-plan.md#verification)。

| 从 M6 查起 | 后续改变 |
|---|---|
| [建造、经济与机场](#m65h) | [三阵营科技树与真实出厂](m8-acceptance.md#m8-d) · [仓储扩展](m10-2-acceptance.md#storage) · [空援](m10-ability-acceptance.md#air-support) |
| [飞行与地表现场](#field) | [四机同停](m8-acceptance.md#m8-airfield-depth) · [动态 VXL 和阴影缓存](m8-acceptance.md#m8-vxl-gpu) · [速度与表面校准](../reference/skirmish-pack-yr-parity.md#m10-3-ab) |
| [战斗与建筑动画](#m66c) · [枪火与碎片](#m66d) · [实战绑定](#live-bindings) | [M8 战损表现](m8-acceptance.md#m8-e21) · [后续粒子与碎片范围](../roadmap.md#m10-12) |
| [指令及 HUD](#m67c) · [客户端对照](#client) | [M7 交互与音频](m7-acceptance.md) · [统一维修、出售、供电](m8-acceptance.md#m8-e23-tools) |

<a id="m65h"></a>

## M6-5h · 建造、经济与机场

### 核对方法

以 YR 词典确认字段含义，按本地 `rulesmd.ini`、`artmd.ini`、`soundmd.ini` 核实注册、数值与资源，再查 `vera-mod-base` 的 `2b49b6823` 调用路径。下列源码路径相对该参考库。Atomic 只读外部资产，原版 INI 仅用于开发核对与离线转换。表中明确区分原有能力、本批实现与仍有差异的部分。

| 机制与参考位置 | 核对值和本批处理 | 边界与证据 |
| --- | --- | --- |
| 建造 · `src/sim/production/production_placement.rs` | 原先自由落位。按目标足迹外接矩形向外查找 `Adjacent+1` 格，普通建筑与两种高级防御取 2，GAPILL/NALASR 取 4，围墙取 8。只认己方存活提供者的实际占格。 | 围墙、防御不扩基地。待放不揭雾、不供电、不启雷达。初始建筑与 MCV 变形有独立入口。[落位测试](../../crates/engine-sim/src/world/topology/tests/additional.rs) |
| 维修 · `src/sim/production/production_repair.rs` | 原先一次点击扣 2。按 `RepairStep=8`、`RepairRate=.016` 分钟、`RepairPercent=15%`，每 14 帧一拍。单价取标准造价除以满血步数后乘 15%，两次整除向下取整，至少 1。 | 点击技能切换状态。固定技能费用无法表达逐建筑报价，周期事件按同一前态检查并扣原 Money 计数器，余额不足时同时关停。实际治疗与受伤驱动发电量。维修中使用状态着色，扳手另排。 |
| 工程师 · `src/app/input/context_order/entry.rs`、`src/app/input/context_order_retail_engineer_tests.rs` | 单选后直接点己方受损建筑或可占领对象。空闲时光标和下令共用筛选，移至足迹邻格后复验。 | 沿用所有权交易、油井首次 1000 和每 100 帧 20 的收益，己方修复恢复满血，墙不可修，防御不可占。未加入多工程师削血模式。 |
| 强攻 · `src/app/input/context_order/{action,queue,orders,tests}.rs` | `Ctrl` 强攻地格或可见对象。`Ctrl+Shift` 攻移、`Ctrl+Alt` 警戒优先。原先关系过滤拒绝友军，直击没有地格落点。现共用既有命令和武器冷却。 | 直击主武器用半格内最近的一个合法对象模拟点命中，空地也开火。炮弹仍按落点结算。编组剔除被点射手。迷雾与明确关系过滤仍生效。[引擎约束](../../crates/engine-sim/tests/combat/force_attack.rs) |
| 晋升 · `src/sim/combat/{veterancy,record_kill}.rs`、`src/sim/movement/bump_crush.rs`、`src/rules/object_type/reader.rs` | 原先固定杀敌数。按 `VeteranRatio=3.0` 和敌方造价累计，3 倍老兵，6 倍精英。GI 变形保留经验，击杀可跨级。碾压走成功接触移除，武器走致死伤害，分开记一次。 | 不给友军误伤、装饰、树木计分。建筑、CMIN 和工程师不晋升。未引入零售全部精英武器替换。射手已销毁时弹体仍结算伤害，无存活射手可领奖。 |
| 资源 · `src/sim/ore_growth.rs` | 既有混采保留。Riparius 价值 25，生长与扩散均为 6%，独立间隔 660 / 2200 帧，候选限额分别钳到 5–50 / 5–25。Cruentus 价值 50，不再生。 | 对稀疏格按帧、资源与操作确定性抽样，不复刻旧程序随机流及浮点差一帧。[独立时钟回归](../../crates/engine-sim/tests/production/tile_resources.rs) |
| 采运 · `src/sim/miner/{miner_system,miner_dock,ore_scan,refinery_dock}.rs`、`src/sim/world/{cmin_dock_cycle_tests,harvest_field_cycle_tests}.rs` | CMIN / HARV 均速度 4、ROT 5，容量 20 / 40。原先都走地面。CMIN 在 50 格内占位成功后才能传送，超距驶近。HARV 照常行驶。 | 采集 19 帧、续采距离 6、入口相对格 (4,1)、卸货 29 帧沿用包内节拍。传送序号阻止插值横穿，卸货沿用倒车与矿厂动画。泊位忙时重选，无严格先到先服务。本轮只测直接入账。库存另见 [Storage 预设](m10-2-acceptance.md#storage)。 |
| 机场 · `src/sim/aircraft/{airfield,idle_entry,dock_cycle_tests}.rs`、`src/sim/docking/airfield_reload.rs` | GAAIRC 从只供雷达扩为四槽。3×2 占地，`DockingOffset` 的前两分量为 (0,±128)、(256,±128)，转为相对格 (1,0)、(1,1)、(2,0)、(2,1)。停靠高度按直升机坪接触基准取 0，停机方向取宿主朝向。[现场复验](#field)。 | 排队、出击共同占容量。弹药 1，`ReloadRate=.3` 转为 270 帧，每个停靠对象独立检查电力，低电跳过该拍。基地失效时停机对象损失，空中优先改降，没位置直接移除。[预约与改降](../../crates/engine-sim/tests/production/service.rs) |
| 国家与战机 · `rulesmd.ini` 的 ORCA、BEAG、Maverick、Maverick2、ORCAAP | 美国、法国、德国、英国用 ORCA，韩国编号 1 用 BEAG。造价均为 1200，标准工时 756 帧，轻甲，生命 150 / 200，速度 14，转向 3，视野 8。对地伤害 150 / 200，间隔 10，混凝土 75%。 | 每帧最多转 3/256 圈，巡航高度 1500/256。保留受控飞行，不复刻固定翼盘旋和坠毁动画。M6 美国共用 GAAIRC。后续按国家分流，AMRADR 提供[美国伞兵](m10-ability-acceptance.md#air-support)。 |
| 美术与声音 · `src/app/presentation/instances/{foot_depth,helpers}.rs`、`src/app/presentation/{ammo_pip_tests,ui_overlays}.rs`、`src/app/match_runtime/sound_dispatch.rs` | 对照 `artmd.ini` 的 FALC、BEAG、GAAIRC 以及 `soundmd.ini` 对应语音和开火声。绑定 VXL、HVA、Cameo、阴影及 `pips2.shp` 第 13 帧。 | 使用原有计数器 Pip 空格。离屏采用真实素材和合成四机位置，核对屋顶、四个独立拾取对象与投影阴影实例。不能据此判断真人操作手感。 |

### 原语与状态所有权

1. 维修、供电、晋升、弹药、强攻命中均复用状态、计数器、条件、区域和效果。YR 数值、国家表与名称留在包内。`Adjacent`、生产计价和军衔继承由预设展开。
2. 落位事务需要访问实际占格，治疗回调需要提交后的有效增量，跨形态继承需要销毁前保存指定计数。单独组合事件无法可靠推断这些提交边界，故在原事务中处理。趋近沿用技能会话和地面寻路，不另建工程师订单。
3. 稀疏资源调度可表达矿脉、再生补给和地表扩散。路线传送沿用占格事务。队列出口预约适用于巡逻、运输、补给等受控飞行。服务端只持有通用宿主句柄、槽号、阶段和到期帧，待产占用由原订单推得。
4. 核对尺寸、费用、事件顺序、代际失效与预算的[遭遇战机制回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/mechanics.rs)和[整局生产回归](../../crates/engine-sim/tests/skirmish_pack_runtime.rs)直接编译原稿。多势力 AI 和 CnCNet 自动开局另排。

### 验收范围

以下规模与耗时记录属于首轮构建。后续手测发现的问题及验证口径见[五项现场复验](#field)。

- 规则记录包含新的落位、服务、资源时钟和效果字段，仿真记录新增会话与租约状态。按发布前合同原地更新规则指纹与原场景黄金流。500 帧末值分别为 `32265c7d0eba294e` 和 `a63fdb791edbee4e`。
- [独立输入](../../crates/engine-client/tests/yr_core_equivalence.rs)逐帧核对明文、挂载预设和直接运行包。[离线编译](../../crates/engine-client/tests/yr_compiler/mod.rs)另验克隆计价和国家限制。
- [首轮规模产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48982221599)在旧摘要检查处停止。下载后逐字节核对两平台每端 20 条 500 帧流、6 份黄金录像与对象录像，满世界变形值均为 `ef420d208a3e0866`。更新[固定摘要](../../.github/baselines/scale-hashes.json)后复跑比较脚本通过。32 玩家、20,000 实体、单 worker 关观察的混战 P95 分别为 Linux 22.90 ms、Windows 21.19 ms。此为托管机样本，不作为同机提速结论。
- RTX 5060 Vulkan、1920×1080 离屏，20,000 精灵、8 束光、4 次冲击、8 条拖尾共 6 次绘制，两次各 60 帧 P95 为 24.75 / 24.51 ms。测量从提交至完成，排除场景构建与读回。
- 下列是真人手测范围，结果需查对应 PR 的独立记录。使用 CnCNet `-SPAWN` 的《The Alamo》，普通盟军、韩国、苏军各至少两分钟。核对首建与预览、工程师及维修、强攻与经验、矿车返程、飞机起降与拦截。异常导出 F9 现场包。

<a id="field"></a>

## M6-5h · 飞行与地表现场

修正前构建 `47f502a7` 的 F9 包在本机逐帧复验 17,690 帧，末帧 `9ca963d622016e77`。保留原始包，不发布个人信息、地图或素材。新规则使用同一命令流做行为差分，不将旧规则的完整哈希作为新规则的期望值。

| 时间 | 修正前的观测 | 复验目标 |
|---|---|---|
| 4013、4107 | 部署态连续强攻不同地格，实体朝向保持 0 | 表现层按真实瞄准向量播放完整片段 |
| 13500、13531 | 强攻地面，31 帧后发射 | 对齐机头、射程及弹药再发射 |
| 15386 | 四机同令，两机长时间盘旋 | 四机均抵达、返回各自机位 |
| 17339 至 17691 | 目标消失后末弹至少残留 352 帧 | 丢失代际目标后结束，禁止转移到复用槽 |
| 地图投影 | 308 格矿与 59 格宝石均为 12 | 有密度数据时保留各格 1–12 档 |
| 阴影 | 地面与空中使用不同的深度偏置 | 单帧无法证实闪烁，另用连续帧验收 |
### 只读参考

VERA `2b49b6823` 的 `src/sim/aircraft/{attack_mission,landing_base,airfield,enter_mission}.rs`、`src/sim/projectile/homing.rs`、`src/sim/tiberium/mod.rs`、`src/rules/overlay_types.rs`、`src/app/presentation/instances/{overlays,units}.rs` 与 `src/render/vxl_shadow.rs`。原版规则、美术和音效词典仅供离线核对。自动化夹具使用实战包与平坦合成地图，保留关键命令关系，隔离地形与其他交战事件。

### 首轮同输入差分（`1c7e4a17`）

保持旧录像的地图快照、初始资源和命令，换用本批编译的运行规则，在本机完成 17,690 帧。13556 帧发射，机头与初始弹道的水平朝向均为 18940。15386 帧改令后四架分别在 15560、15563、15563、15571 帧复位，高度与机场一致。目标机于 17281 帧损失，末弹在 17282 帧清除。状态不同后事件帧和代际分配会变化。此检查不验证重新导入的矿量、客户端连续帧或真人手感。

对照 `src/sim/combat/projectile_delivery.rs`、`src/sim/projectile.rs` 与 `src/sim/combat/in_range.rs`，近炸按相对运动取 0.25 格容差、2 格掠过半径，对地延迟 2 帧，对空无延迟。FV 最小距离 1，实体射程地 6、空 10。按 ROT 60 和 100 限制每帧转角，不引入随机转速。目标代际失效按超时移除，避免伤及复用该槽的对象。51 和 25 帧分别为实战包按两倍交战航程向上取整的保护上限。它们是本包参数，并非零售固定寿命。

部署开火参考 `src/sim/combat/combat_weapon.rs` 与 `src/sim/combat/combat_tests/fire_path_tests.rs`。以观察方可见的已提交瞄准点确定朝向，八方向各 6 帧，开火后保留上一次有效朝向。部署、收起使用变形事件的替换层时钟。
### 地表与连续帧

- 零售场景显式设置 `DensityLevels=12`。保留密度字节 0 对应的一份资源，缺数据才用初始量。普通矿平地 12 图、四种坡向各 2 图，宝石平地 12 图。选图与密度帧正交，不修改每份货值。见[导入与快照](../../crates/engine-client/src/app/session/retail_scene/tests.rs)和[合成图组](../../crates/engine-client/src/visuals/tests/resource.rs)。
- [零售资源像素](../../crates/engine-client/src/window/visuals/retail_resource_depth_tests.rs)比较相同镜头下空底和真实 TMP。旧配置在 1 倍样本损失 512/512 个非黑矿石像素。对齐地表并加一行偏置后，1.25 倍仍差 1/810，加至两行无效。现在使用一行偏置，颜色、透明度和深度按同一整数纹素读取。普通矿与宝石满格在 1、0.9244、1.25 倍均无差异。另测各密度下车辆遮挡与拾取。
- VXL 遮罩按覆盖行中心加一行，深度只读。坡面沿连续格边计算支撑，空中投影在插值后的坐标采样地表。复用既有遮罩缓存和坡面查询。[坡面像素](../../crates/engine-client/src/window/visuals/retail_depth_tests.rs)覆盖停镜、平移、缩放、亚格移动和高地接缝。对照只在测试中移近遮罩，保持相机、地形和混合不变。还用[四机坪](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_world/pads.rs)检查共存、拾取及固定水平位置五个升降样本的投影恒定。
### 第二轮现场与复测

`1c7e4a17` 同局相邻三份 F9 均由原构建无头复验。最长一份有 6,918 个输入帧，末帧哈希 `58e2aa87b97d57cd`。下述帧号按画面帧计。差分使用相同地图快照、初始实体和命令，重新编译遭遇战规则。原包、摄影片段及地图均不入库。
#### 入场、改令与返航

从 VERA `2b49b6823` 的 `src/sim/aircraft/{move_mission,idle_entry,enter_mission,attack_mission}.rs` 沿 `src/sim/world/{aircraft_attack,aircraft_fire_location,fly_process,fly_landing}.rs` 核对到 `src/sim/movement/{air_movement,fly_height}.rs`。参考行为包括升至半高才允许水平飞行、近场减速、半格内低速转降落、降落时收正。对照原版 ORCA、BEAG 的 Speed 14、ROT 3。

- 原现场第 5,581、5,639、5,703、5,749 帧改令移动，第 5,871、5,928 帧强攻同一地格。旧版要求坐标完全相等，第 6,919 帧距机位约 0.032 格，仍在 7.484 格高度转圈。现按每帧 20/256 格爬升，水平加速度为顶速的十分之一，Course 进场用半格容差。进入捕获范围后继续扫掠至原机位，末段横移与机头回正独立。
- 复跑中第 5,880 帧发射，第 5,921 帧回到位。第二次显式指令等待补弹，第 6,231 帧再次发射，第 6,272 帧回到原坐标和朝向，高度 1.625。另一架于第 6,861 帧归位。[相对指令与转向回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/field.rs)覆盖连续改令、释放时机、补弹与持续停稳。
- 同时复跑首轮 17,690 帧输入。第 13,523 帧发射时机头与弹体水平方向相差约 10°，在配置的余弦阈值 0.98 内。四机同令后分别于第 15,620、15,625、15,627、15,631 帧复位。目标损失与末弹清除仍为第 17,281 和 17,282 帧。
- Atomic 沿用统一向量控制器，以定点制动距离限制返程速度，爬升与下降共用 `LiftRate`。参考实现有分段减速、随高度变化的下降率和独立攻击选点。这些回归验证返航、瞄准与命令生命周期，不保证两套引擎的每帧飞行坐标相同。

#### 阴影、开门与步兵

- 按 `src/render/vxl_shadow.rs`、`src/app/presentation/instances/units.rs` 核对遮罩投影及接收面。用现场矿车朝向、海拔、步长与 1.8 倍缩放，在零售平地 TMP 上以 12 个连续位置对照仅供测试的前移遮罩。修前有 10,725 个颜色通道样本不同，修后为零。阴影按地形的世界像素行取深度，只过滤覆盖率。相邻帧的遮罩重心位移与预期水平位移相差小于 0.2 屏幕像素。此项为[离屏控制实验](../../crates/engine-client/src/window/visuals/retail_resource_depth_tests.rs)，不依靠单张 F9 截图判断闪烁。
- 核对 `src/sim/world/techno_ai/building_missions.rs`、`src/sim/door.rs`、`src/rules/object_type/reader.rs` 和 `src/app/presentation/instances/shp.rs`。原版两座战车厂 `DeployTime=.044` 折合单程 39 帧，卸载期间切换 `DeployingAnim` 与 `UnderDoorAnim`。参考在开门后释放车辆。M6 未延迟仿真生产，己方可见队列末段预开 39 帧，车辆显示衔接 39 帧，关门再留 39 帧。未获队列信息时由可见出厂事件启动。 [M8 的工厂放行](m8-acceptance.md#m8-d)已将这段等待放在完工后，旧预开方案仅作现场对照。
- 核对 `src/sim/production/production_spawn.rs` 的内缩格和 `ExitCoord`，以及 `src/app/presentation/instances/{foot_depth,shp}.rs` 的步兵深度项。步兵选用 Vertical 与 12 像素前移，兵营另按出门锚点至足迹前缘的纵深差补偿 30 / 15 像素并在 6 帧内归零。仅加步兵偏置时两座兵营首帧可拾取 20/254、127/343 个单位像素。[两方实战包测试](../../crates/engine-client/src/window/visuals/building_event_tests.rs)核对首帧 GPU 可见性、前 12 帧拾取、建筑背面遮挡及车厂门时钟。

<a id="m66c"></a>

## M6-6c · 战斗与建筑动画

本节记录明文遭遇战包的表现配置。参考 VERA `2b49b6823` 的调用路径、YR 1.001 的规则与美术声明，并用本机零售档案核对图像。原生入口见 [SHP 生命周期](../manual/06-visuals-audio-ui.md#shp-lifecycle)。本轮不做离线前端生成包适配，待版本稳定再验。

| 项目与参考源码 | 可观察行为与本包边界 |
|---|---|
| 步兵死亡 · `src/sim/world/infantry_death.rs`、`src/sim/anim_class/ai.rs`、`src/sim/anim_class/flaming_guy.rs` | GI 两形态、E2、ENGINEER 共用死亡映射。InfDeath 1、2 留在各自的 Die1、Die2。3 使用 13 帧 S_BANG34，5 使用 15 帧 ELECTRO，先将前 3 帧播放 5 次再收尾。4 的 FLAMEGUY 共 216 帧，前半为主体，仅在独立夹具验证八方向跑动和结束片段，不给实战弹头添加烧死效果。 |
| 火点与扳手 · `src/sim/anim_class/damage_fire.rs`、`src/app/presentation/ui_overlays.rs`、`src/render/selection_overlay.rs` | 依据 `src/sim/movement/ground_pose.rs` 的建筑投影，火点与扳手统一锚定西北起点格的北角，比格心高 15 像素。采用 ART 的 DamageFireOffset，跳过终止标记，无点位的 GAPILL 不补点。普通建筑生命不高于 50% 时轮换 FIRE01/02/03（30、64、30 帧）。可驻军建筑的 25% 口径仅作分段测试。16 种可维修建筑使用 MOUSEPAL 下 55×43 的 7 帧 WRENCH，以友方可见的维修状态驱动。 |
| 金属碎片 · `src/sim/combat/techno_death.rs`、`src/sim/voxel_anim.rs`、`src/sim/anim_class/bounce.rs` | 使用逐建筑 MinDebris、MaxDebris 和 DebrisAnims，缺省列表取 MetallicDebris。大、小各十种，序号十的拼写为 DBRS10LG、DBRS10SM。后者原图 30 帧，其他 15 帧，按 ART 只播前 15 帧。大、小落地分别用 TWLT036、TWLT026，仅 DBRIS1LG、DBRIS5LG、DBRIS8LG 带 SMOKEY2。客户端用初速与重力近似落地过程，不结算伤害。 |
| 变卖 · `src/rules/buildup_asset_catalog.rs`、`src/sim/building_construction.rs` | 直接销毁提交的技能命中 SellBuilding 后，按最后可见姿态反播所在战区的建造主体和对应影帧。普通摧毁效果、损失提示和销毁音效分别由各自的来源过滤器关闭。BuildupTime=.06 分钟按 15 TPS 折为 54 帧，用主体图数整除求每图驻留，最少 1 帧。逆播只留图像，退款、占格和拾取随逻辑实体移除。 |
| 生产吊臂 · `src/sim/production/production_placement.rs` → `src/sim/radio/receive.rs` → `src/sim/building_art.rs` | 成功放置后只触发原生产者，生产完成、等待选址、取消都不触发。GACNST 完好 0–19、受损 20–39，NACNST 完好 0–20、受损 22–41。Rate=200，按播放速率换算节拍，结束恢复闲置。 |
| 飞行尾迹 · `src/sim/projectile.rs` | 夹具在连续可见的逻辑帧按间隔从前一位置释放 SHP，后续独立播放。实战三种 DRAGON 弹体 IFVMissile、MaverickRound、Maverick2Round 仍只用 D8D8FF 线尾。 |

### 本地验收口径

- 自动化按可见性、来源代际、生命边界、动画取帧、池回收及当时六个来源的零售素材解码分别检查。素材解码不能证明每个火点在实战中的遮挡都正确。
- 20,000 实体同屏固定场景，单独运行 `gpu_twenty_thousand_water_and_smudges_gpu_ab`。独立显卡（Vulkan），1920×1080，每组离屏采样 60 帧。关闭动画时 P50 / P95 为 13.704 / 15.485 ms，地形与不透明精灵各 1 批。开启 128 个合成片段后为 13.154 / 15.943 ms，地形 1 批、不透明精灵 2 批。峰值实例数 20,000 / 20,128，丢弃均为零。按 CPU 墙钟计到 GPU 完成本帧提交，不含仿真、动画采集、场景构建及回读。单轮 P95 增加 0.458 ms（约 3.0%），不作整场性能承诺。
- 2026 年 12 月 13 日本地通过 CI 2,664 项、GPU 53 项、零售 32 项。对最终火点与扳手锚点、烧死与尾迹原稿以及盟苏画布另做定向复验。剥离绑定通过，明文、挂载预设和加载运行规则三路逐帧相同。两套 500 帧黄金录像末帧仍为 `32265c7d0eba294e`、`a63fdb791edbee4e`。
- 远端双平台与真人手测待验。用《The Alamo》盟苏各至少两分钟，复查建造厂与防御并行落位、半血起火与维修恢复、出售与战损互斥、步兵死亡和碎片落地，异常保留 F9 现场。

<a id="m66d"></a>

## M6-6d · 枪火、线尾与碎片的逐帧核对

先查本地词典中 `Anim`、`Burst`、FLH、`Rate`、`DamageFireOffset`、`TrailerAnim` 和线尾递减字段，再比对 YR 1.001 的 `rulesmd.ini`、`artmd.ini`、零售 SHP 及 VERA `2b49b6823` 的实际调用顺序。下表的画面读数来自 Atomic 明文包与本机正版素材的[离屏回归](../../crates/engine-client/src/window/visuals/parity_tests.rs)。参考端按源码和原始配置复核，未做 VERA 双进程同帧截图比对。

| 核对项 | VERA 源码与原始声明 | Atomic 观察与处理 |
|---|---|---|
| 八向闪光 | `src/sim/combat/world_fire.rs` → `src/sim/combat/fire_coord.rs` → `src/util/direction_tables/quantize.rs`。M60、Para、Vulcan、Vulcan2 的 `Anim` 各有八个方向 | GI 两形态、碉堡、哨戒炮已有绑定。每向 MGUN 有 6 帧，亮帧为 0、2、4。原配置只取前 3 帧，且固定碉堡的火点不随枪口转动。改为六帧完整播放，按瞄准方向同时选图和旋转偏移。512×512 夹具第 5 拍上方 280 行的非黑像素由 0 增至 375，第 6 拍回到 0。HTK 两个武器仍用单图 GUNFIRE。M1Carbine 只声明驻军专用 OccupantAnim。野外 E2、FV、ORCA 和 BEAG 无独立枪口动画，关闭多余的通用色块，保留单位自身开火帧。 |
| 连射与线尾 | `src/util/flh_transform.rs`、`src/sim/combat/projectile_delivery.rs` → `src/app/match_runtime/sim_tick.rs` → `src/app/presentation/line_trails.rs`、`src/render/line_trail.rs` | FV 向地图 +X 发射，测试第 2、6 帧两弹从 (10.75, 10.3125, 0.703125) 和 (10.75, 10.6875, 0.703125) 出生，已按 ±48 lepton 换边。保留发射逻辑，去掉多余的黄色菱形。DRAGON 三条 D8D8FF 线尾按每拍减 16 调整，首段 239/255，末段 15/255。以逻辑帧计，未复刻显示刷新率差异。SHP 烟尾仅在[独立夹具](../../crates/engine-client/src/window/visuals/animation_pool/tests/smoke.ini)启用。 |
| 分段淡出 | `src/sim/anim_class.rs`、`src/rules/art_data.rs`、`src/app/presentation/instances/overlays.rs`。`Translucent=yes` 优先于 `Translucency=50` | 旧版的步兵爆炸及防空烟团固定半透明，多处命中与摧毁动画保持全亮。统一用当前 SHP 图号和有效帧数计算四档不透明度。12 种命中、死亡与碎片落地片段各取四个阶段，验证 1、0.75、0.5、0.25。ELECTRO 仍沿用原有循环。 |
| 碎片与节拍 | `src/sim/anim_class/ai.rs`、`src/sim/anim_class/bounce.rs`、`src/sim/game_options.rs`。SMOKEY2 与 FIRE01 至 FIRE03 未开启 `Normalized`，TWLT026 与 TWLT036 开启 | 三种带烟碎片按绝对帧号间隔放烟，悬空碎片与落地闪光共用取帧和淡出。没有地表采样时，以触发位置的高度作为落地面，起抛的 10 lepton 偏移只作用于空中轨迹。火点每图固定 2 拍。落地爆炸在 60 TPS 每图 2 拍，其余五档 1 拍。同一电厂摧毁样本发出 4 枚碎片，第 85 拍碎片和动画池均为空。另用三块 VXL 验证空中翻滚和触地静止，实战建筑继续使用金属 SHP。 |
| 保持原行为 | `src/sim/building_art.rs`、`src/sim/anim_class/damage_fire.rs`、`src/app/presentation/ui_overlays.rs`、`src/sim/building_construction.rs` | GACNST、GAPOWR、NAPOWR 半血活动段分别从 3、8、19 开始。GAPOWR 在 51% 无火，50%、26%、25% 各两处，恢复后消失。30 TPS 核对维修扳手七帧。该建筑展开第 0、24、49 拍分别与变卖第 49、24、0 拍离屏 RGBA 相同，变卖第 50 拍无残影。 |

M6-6d 初次验收时，Windows 本地 `ci` 通过 2676 项，`gpu` 通过 54 项，`retail` 通过 38 项，含本次新增的 6 项正版素材回归。各零售预设的视觉绑定、精简规则包、三路逐帧等价与无头依赖隔离通过。两套 500 帧录像复验末帧仍为 `32265c7d0eba294e` 和 `a63fdb791edbee4e`。客户端和无头程序均已完成 Release 构建。

测试按真实开火事件、受控提示与固定镜头分项验证。未覆盖全部地图遮挡、全场景叠色或真人观感。M6-6c、M6-6d 和 M6-7c 共用[集中复测清单](../reference/cncnet-and-testing.md#playtest)。离线生成包未纳入本轮。

<a id="live-bindings"></a>

### 实战对象接线复核

范围为明文 `skirmish-pack`。对照 VERA `2b49b6823`、词典与 YR 1.001 的规则、美术、音频和 CSF。下表中的数量来自本包静态声明，不能推导出真人观感。

| 范围 | 参考源码与接入结果 |
|---|---|
| 对象与 HUD | `src/app/input/tooltips.rs`、`src/app/presentation/sidebar_render.rs`。65 个模板中，40 个常规视觉与 24 个可选视觉覆盖除开局自移除标记外的全部对象。35 个战术名称逐项核对 `UIName`，29 个生产按钮核对 `Cameo`。未指定战术名称时，启动和重载复用已本地化的生产标签。资金、四个页签、部署和维修保留英文回退。载荷与弹药沿用四组 Pip，M6 当时没有载客模板。 |
| 变卖与时钟 | `src/sim/production/production_sell.rs`、`src/sim/game_options.rs`、`src/sim/anim_class/ai.rs`。按提交技能分别筛选战损特效、提示和音频，移除逆播层不会解禁死亡播报。蓝图与生产者落位事件使用相同的起播逻辑，完好与受损片段从同一帧计时。切速时保存片段当前进度，烟尾按间隔序号轮换，覆盖重复绘制与间隔、候选数均为 2 的情形。 |
| 命中 | `src/sim/combat/detonation_anim.rs`、`src/sim/projectile.rs`。SA、SSA、HARVWH 的六个开火源在瞄准点播 PIFFPIFF，磁暴攻击播 TSTIMPCT。两种空射弹在抵达时播 S_CLSN58 并使用弹坑配置。三种 DRAGON 继续保留淡蓝线尾，无额外烟雾。未给没有火焰弹头的单位安排烧死动画。 |
| 破坏与烟雾 | `src/sim/combat/techno_death.rs`、`src/sim/particles/spawn.rs`、`src/rules/object_type/reader.rs`。战机、围墙和地图墙补上爆炸，电厂各增加一个候选。24 个受损烟雾发射器中新增两种基地车、超时空矿车、两种战机和磁暴线圈。移动对象的小灰烟采用 10 帧间隔、80 帧寿命和垂直初速 9。点发射器只近似烟雾，未模拟粒子系统的风和加速度。 |
| 碎片 | `src/sim/voxel_anim.rs`、`src/sim/anim_class/bounce.rs`。16 种原有建筑之外，油井使用自身列表，两种基地车、灰熊及战机使用金属组，两种矿车使用 TIRE。独立体素组与 SHP 组共用运动采样，轮胎未复刻弹性碰撞。原参考读取区分 `Maxdebris` 与 `MaxDebris`，犀牛、IFV 和防空履带车不强开碎片。移除仅用于显示的占位实体后，实战包规则指纹改变，使用二进制包时需要重新导出。仿真格式与黄金场景保持原值。 |
| 声音 | `src/sim/world/crash.rs` 与原版 `Report`、`DieSound`、`CrashingSound`。11 个动画音效按实际播放的片段触发，建筑无专用损毁声时不再固定叠放一次 Explosion14。电厂使用 PowerPlantDie，战机在移除时播放各自坠毁声。两机型补齐选中、移动及攻击的语音候选和黑鹰第二个发射音。M6 音频事件不区分坠落和触地，也未模拟电台前后缀、循环飞行声、采矿口令和传送专用声。两种矿车保留移动语音，不再借用其他车辆的起步声。电台和循环声见 [M7](m7-acceptance.md)。 |
| 蓄能动画 | `src/sim/world/techno_ai/building_missions.rs` 将两座塔的 SpecialAnim 和充能报告绑定在延迟开火的开始。M6 只有活动层与开火效果，后续 [M8 战斗时序](m8-acceptance.md#m8-d)接入实际 28 帧前摇与中断。 |
| 矿厂 | `src/sim/building_art_storage.rs`、`src/rules/effect_asset_catalog.rs`。按建筑库存选择 L1 至 L4 互斥层，分界为容量的 25%、50%、75%。盟军第四档有声明，零售素材中未找到。M6 交矿直接入账，矿厂没有独立库存，维持最低档与单独卸货动作，不按玩家资金或矿车载荷冒充建筑库存。[M10-2 仓储](m10-2-acceptance.md#storage)另测按实际库存显示。 |

**核对证据**

- 静态对照 189 项。35 个名称键、29 个图标、9 个侧栏文字键、42 组命令语音候选、15 组开火音效候选、11 个动画音效名、24 组碎片上下限与来源一致。语音只比对语音候选集合，不含电台前后缀、音量和随机频率。
- Windows 本地 `ci` 通过 2685 项。精简绑定与三路逐帧测试通过，两套 500 帧录像末帧仍为 `32265c7d0eba294e`、`a63fdb791edbee4e`。Release 客户端和无头程序构建通过。Release 无头程序分别从明文及挂载预设导出的规则包 SHA-256 同为 `58bb716cb6709b674bf38316fdc7433b3986e3747e128365613e355686387715`。
- `gpu` 通过 54 项。RTX 5060、Vulkan、1920×1080 的两万实体合成动画夹具，关闭及开启 128 个独立片段的 P50 分别为 14.803 和 14.639 ms，P95 分别为 16.154 和 16.297 ms。地形均 1 批，不透明精灵由 1 批变为 2 批，峰值实例 20000 和 20128，均无丢弃。此次并行运行本地门禁，数值仅描述这次采样，不代表实战帧率。
- `retail` 通过 38 项，覆盖零售素材预设解析、独立轮胎体素实际出图与音频解码。《The Alamo》第 90 帧盟苏命令栏展开与折叠共四张整图与本地 M6-6d 基线逐字节一致。这里比较的是同机前后版本，真人复测与远端双平台门禁待验。
- 对照本地 M6-6d 的 38 张同名离屏图，37 张逐字节一致。动员兵瞄准点新增 9 个像素，未增加枪口火光。七帧枪口独立截图不变。另存的首帧合成图在 32 个瞄准点共新增 288 个像素。

<a id="m67c"></a>

## M6-7c · 指令与 HUD 反馈

只读核对 VERA `2b49b6823`、YR 1.001 原版 `rulesmd.ini`、`artmd.ini` 与单位、全局词典。下表区分原版可观察行为与 Atomic 选择。运行时仅用[原生配置](../manual/06-visuals-audio-ui.md#tactical-feedback)与已有素材读取通道。

| 对照路径 | 核对结果和接入边界 |
| --- | --- |
| `src/app/input/context_order/orders.rs`、`src/app/input/dispatch/selection.rs`、`src/app/presentation/target_lines.rs`、`src/app/presentation/render/build_instances.rs` | 选中与下令启动 25 逻辑帧计时。普通确认线为实线，两端带 3×3 标记。Atomic 用一像素宽和可配 RGB，攻击优先读取当前观察帧的瞄准意图，移动折线只读剩余命令点。Shift 通过已有 `append` 位追加移动。 |
| `src/app/presentation/ui_overlays.rs` | VERA 按选中或悬停状态显示编队，步兵与建筑使用不同投影偏移。M6 以实际血条左上角统一定位，用现有字体绘制 1–9，避开右侧军衔和下方货格。后续按[选区与编队复验](m8-acceptance.md#m8-e23)补齐第十组 0。 |
| `src/app/input/tooltips.rs`、`src/ui/tooltips.rs` | 战术拾取后再次检查可见性，延迟 1000 毫秒，显示 10000 毫秒。明文包为 35 个模板配置名称，GI 两形态、灰熊和黑鹰分别对应 `Name:E1`、`Name:MTNK`、`Name:BEAGLE`。不向隐藏蓝图、已离开视野或隐形的实体提供名称。 |
| `src/app/input/messages.rs`、`src/ui/messages.rs` | 原版 `MessageDelay=.6`，VERA 用 16 毫秒时间单位换算为 8640 毫秒，左侧内缩 3 像素，行距 19，通常最多展示 6 行。Atomic 选用本方出厂、落位、损失及命令被拒四类通知。只保留有限行数，不新增聊天协议。 |
| `src/rules/ini_value.rs`、`src/rules/object_type/queries.rs`、`src/app/presentation/ui_overlays.rs` | `PipScale=Ammo` 对应移动单位 `PIPS2` 第 13 帧（零基），空弹不留轮廓。两种战机均为一发。矿车维持五格。原版 FV、HTK 可分别载 1、5 名，E1/E2 的白色及工程师的蓝色对应帧 3、5。M6 明文包未挂载这些容器，载客格用实际容器进出机制中的入舱夹具验证。按尺寸计量见 [M9 运输](m9-plan.md#m9-5)，FV 实际换装见 [M10-1](m10-1-acceptance.md#crew)。 |

本地自动化验证覆盖各零售素材预设的配置、精简规则绑定、代际句柄、目标消失、迷雾、跨帧倒计时、容器与计数器、离屏线条和文字裁剪。三路规则等价及两套 500 帧黄金回放沿用原基准。本地 `ci` 通过 2672 项，`gpu` 通过 54 项，`retail` 通过 32 项。未改动离线生成包。与 M6-6c、M6-6d 一同留待集中手测，验收清单见[集中复测](../roadmap.md#playtest-batch)。

<a id="client"></a>

## M6 客户端验证范围

下表和后面的专项对照均保留 M6 的取样范围。当前行为以 [视觉预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)、[宿主绑定](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 和 [HUD 布局](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini) 为准。

| 项目 | 当时的观察 | 验证边界 |
|---|---|---|
| 雷达与建筑 | NARADR 的活动层有独立影帧，生命值不高于 50% 时切到 46–90，缺电暂停。地基层随主体切帧，建造厂按所属蓝图成功落位触发吊臂，工厂出口按生产状态显示。矿场按空闲、回程、抵达显示灯光 | 在当时取样的六组素材中读取天线完好与受损的首帧、末帧、回绕影帧并断言非空。单一素材预设下 SHP 和 VPL 的共享解码上限从 16 MiB 调到 160 MiB，[统一战区解码预算另列](m10-ability-acceptance.md#统一战区素材预算与本地门禁)。本阶段观测峰值 19,932,929 个像素或表字节。出口和灯光分别是生产与交货提示，未模拟逐门机械行程或每座矿场的四档库存 |
| 步兵 | 共享八向行走表，每帧保持 3 拍。工程师覆盖三处起帧。GI 收展通过替换动画和有向起身段表现。可见受伤触发卧倒、匍匐与恢复，站定后播放交替闲置动作 | 八向逐拍回归覆盖 GI、E2、ENGINEER。M6 受伤仅有可见表现，后续规则影响见 [M8 步兵姿态](m8-acceptance.md#m8-d) |
| 战车 | HTK 和 HARV 显式炮塔位移。发射原点先沿车身偏移，再按目标方向计算 FLH。火光优先取同次弹体出生位置。FV 首两发横向偏移为 +48 和 −48。另接入八向枪火、受损烟雾和多种销毁图像 | [弹体用例](../../crates/engine-client/tests/skirmish_pack_projectiles.rs)覆盖自动开火、移动目标、地形与连射。HARV 为即击。ORCA 和 BEAG 已接入明文遭遇战包，弹体沿用独立线尾 |
| 灰熊和犀牛 | 平地 5 格由 20 帧降至 14 帧，峰值由 352 降至回归要求的 185–210 lepton 范围。可选地面提前量按朝向、速度修饰和当前加速比例估计 | 不预测转向、未来路径或地表变化。4 格射程下 1–3 级孤立脊可越过，4、8 级陡坎会拦截。测试另含高差目标 |
| 迷雾边缘 | 八邻域去掉已被边覆盖的角，再选单边、复合边或角帧。上传完整菱形时扩展上沿两侧，保留自定义透明区 | 256 种邻域选帧对照通过。合成全暗菱形在 1 倍下格内有 30 个漏亮像素，修复后 1 倍、1.25 倍均为 0。未将所有地图白线都归因于此 |

### 地形判定

对照 Base 的 `src/sim/combat/line_of_fire.rs::cell_blocks_line_of_fire` 和 `src/sim/world/projectile_collision.rs` 的邻格跨级、发射地高度、地表深度与目标格条件。YR 的 Cannon 开启 SubjectToCliffs，FlakTProj 关闭该键。Atomic 的 YRCannon 采用统一的低脊容差。`TerrainStep=4` 比较相邻格上升量及发射高度，陡坎仍按实际轨迹与顶面相交判定，其余地表提供四级的穿入容差。未引入原版的隐式近目标提前引爆。原生移动器省略该键时仍按地表扫掠。

### HUD 与遮罩

- Base 的 `src/app/sidebar_projection.rs::advance_credits` 逐次追随余额，`src/ui/sidebar/power_bar_anim.rs` 维护分段与闪烁，`src/app/presentation/sidebar_gadgets.rs` 和 `src/ui/sidebar/gadget_flash.rs` 按就绪面板驱动标签。M6 的 `window/hud/frame.rs` 消费现有可放置列表，`motion.rs` 和 `draw.rs` 只插值显示值。两阵营都配置资金与电力 8 拍过渡，缺电 5 拍、就绪页签 10 拍切换。重复绘制同一帧不增加进度，切换阵营或倒退重播时重置。后续改为按差额跳字与时间桶更新，见 [M7](m7-acceptance.md)。
- Base 的 `src/app/presentation/sidebar_render.rs` → `src/render/radar/anim.rs` 在 0–32 帧间开合。Atomic 用 32 个逻辑拍，方向变化从当前帧折返。初次观察直接显示已知状态，地图权限由实际雷达读数控制。零售画布用例覆盖盟苏离线、开机起点、中段与终点。没有复刻原版墙钟计时或逐次滚数音效。
- Base 的 `src/sim/vision/mod.rs::shroud_edge_mask_8bit` → `src/sim/vision/cell_reveal.rs` → `src/render/shroud_buffer.rs::cell_fill` → `src/render/shroud_compose.wgsl` 以 0xFE 表示透明。实测正版 SHROUD、FOG 均为 60×30、96 帧，边缘样本中半数像素为透明。Atomic 在 `gpu/fog/edge.rs` 仅处理精确匹配完整菱形的帧。`gpu/fog.rs` 保留未探索格遮挡，未更改地形深度、拾取或可见性逻辑。覆盖见 [离屏像素用例](../../crates/engine-client/src/gpu/offscreen/fog_tests.rs)。

## 其他客户端对照

### 热重载与检查器

窗口输入配置对照：`vera-mod-base` 的 `src/app/input/keyboard.rs` 调用 `src/app/persistence/keyboard.rs` 重新读取用户键位；本批验收规则来源读取、重载失败保留现有会话，以及场景和视觉绑定解析。

检查器对照：`vera-mod-base` 的 `src/app/debug_tools.rs` 控制局内事件记录，`src/app/telemetry_capture.rs` 读取选中对象的类型与近期事件。Atomic 验收公开绑定按类型、名称和 ID 显示；已剥离的内部名称仅显示类型和 ID，没有来源位置时不显示虚构文件或行号。

### 建筑占地与地图绘制

油井占地与捕获收入可由 Atomic INI 显式配置。只读参考 `vera-mod-base: src/rules/art_data.rs` 的 Foundation 解析、`src/app/input/entity_pick.rs` 的建筑占地拾取与 `src/app/presentation/instances/units.rs` 的占地相关深度处理。自动回归检查 2×2 占地、捕获收入、旧地图字段不覆盖规则以及回放。

表现对照了 `vera-mod-base` 的 `src/map/lighting.rs`、`src/render/overlay_atlas.rs`、`src/app/presentation/instances/overlays.rs`：普通灯光的默认值、按高度变化和 RGB 分离，普通覆盖物的逐格数据帧与世界深度。Atomic 使用自己的连续浮点表现计算；未声明复刻零售整数舍入、桥梁特殊绘制、矿石贴图选择或动态照明效果。静态测试覆盖地图指纹不变、帧选择及动态实体去重；可选 GPU 测试验证前景遮挡，可选零售测试验证 Alamo 的 CAFNCP 数据帧与素材可读取。

### 开火与侧栏

局内武器表现对照：只读核对 `vera-mod-base: src/sim/combat/combat_weapon.rs` 的武器选择与 FLH 关联、`src/sim/combat/world_fire.rs` 调用 `src/sim/combat/fire_coord.rs` 生成发射坐标，以及 `src/app/presentation/fire_effects.rs` 消费武器波形。参考路径显示一次开火的弹体、炮口动画与声音使用相关开火位置；Atomic 的验收范围是按同一 Ability 绑定 FLH、光束、动画和声音，验证朝向、目标及多技能绑定隔离。

只读参考 `vera-mod-base: src/app/presentation/sidebar_render.rs`、`src/ui/sidebar/sidebar_view.rs`、`src/app/presentation/layout_parts.rs`、`src/app/presentation/sidebar_gadgets.rs`、`src/ui/sidebar/frame.rs` 和 `src/render/batch.rs`：侧栏坐标用于绘制与命中，实例 alpha 控制不透明度；页签、滚动、网格与交互由表现层组织。Atomic 自动回归检查分组、具名网格、页签切换、缺失名称诊断和重载后的选中面板。

雷达离线图像对照 `src/render/sidebar_chrome.rs`、`src/render/radar/anim.rs` 和 `src/app/presentation/render/build_instances.rs`。第 0 帧为离线端点，第 32 帧为在线端点。过渡行为见[HUD 与遮罩](#hud-与遮罩)。
