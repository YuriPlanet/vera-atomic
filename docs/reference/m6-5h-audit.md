# M6-5h · 盟苏遭遇战行为核对

[路线图](../roadmap.md#m6-5h) · [遭遇战原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/rules.ini) · [参数对照](skirmish-pack-yr-parity.md) · [手测流程](cncnet-and-testing.md#playtest)

## 核对方法

以 YR 词典确认字段含义，按本地 `rulesmd.ini`、`artmd.ini`、`soundmd.ini` 核实注册、数值与资源，再查 `vera-mod-base` 的 `2b49b6823` 调用路径。下列源码路径相对该参考库。Atomic 只读外部资产，原版 INI 仅用于开发核对与离线转换。表中明确区分原有能力、本批实现与仍有差异的部分。

| 机制与参考位置 | 核对值和本批处理 | 边界与证据 |
| --- | --- | --- |
| 建造 · `src/sim/production/production_placement.rs` | 原先自由落位。按目标足迹外接矩形向外查找 `Adjacent+1` 格，普通建筑与两种高级防御取 2，GAPILL/NALASR 取 4，围墙取 8。只认己方存活提供者的实际占格。 | 围墙、防御不扩基地。待放不揭雾、不供电、不启雷达。初始建筑与 MCV 变形有独立入口。[落位测试](../../crates/engine-sim/src/world/topology/tests/additional.rs) |
| 维修 · `src/sim/production/production_repair.rs` | 原先一次点击扣 2。按 `RepairStep=8`、`RepairRate=.016` 分钟、`RepairPercent=15%`，每 14 帧一拍。单价取标准造价除以满血步数后乘 15%，两次整除向下取整，至少 1。 | 点击技能切换状态。固定技能费用无法表达逐建筑报价，周期事件按同一前态检查并扣原 Money 计数器，余额不足时同时关停。实际治疗与受伤驱动发电量。维修中使用状态着色，扳手另排。 |
| 工程师 · `src/app/input/context_order/entry.rs`、`src/app/input/context_order_retail_engineer_tests.rs` | 单选后直接点己方受损建筑或可占领对象。空闲时光标和下令共用筛选，移至足迹邻格后复验。 | 沿用所有权交易、油井首次 1000 和每 100 帧 20 的收益，己方修复恢复满血，墙不可修，防御不可占。未加入多工程师削血模式。 |
| 强攻 · `src/app/input/context_order/{action,queue,orders,tests}.rs` | `Ctrl` 强攻地格或可见对象。`Ctrl+Shift` 攻移、`Ctrl+Alt` 警戒优先。原先关系过滤拒绝友军，直击没有地格落点。现共用既有命令和武器冷却。 | 直击主武器用半格内最近的一个合法对象模拟点命中，空地也开火。炮弹仍按落点结算。编组剔除被点射手。迷雾与明确关系过滤仍生效。[引擎约束](../../crates/engine-sim/tests/combat/force_attack.rs) |
| 晋升 · `src/sim/combat/{veterancy,record_kill}.rs`、`src/sim/movement/bump_crush.rs`、`src/rules/object_type/reader.rs` | 原先固定杀敌数。按 `VeteranRatio=3.0` 和敌方造价累计，3 倍老兵，6 倍精英。GI 变形保留经验，击杀可跨级。碾压走成功接触移除，武器走致死伤害，分开记一次。 | 不给友军误伤、装饰、树木计分。建筑、CMIN 和工程师不晋升。未引入零售全部精英武器替换。射手已销毁时弹体仍结算伤害，无存活射手可领奖。 |
| 资源 · `src/sim/ore_growth.rs` | 既有混采保留。Riparius 价值 25，生长与扩散均为 6%，独立间隔 660 / 2200 帧，候选限额分别钳到 5–50 / 5–25。Cruentus 价值 50，不再生。 | 对稀疏格按帧、资源与操作确定性抽样，不复刻旧程序随机流及浮点差一帧。[独立时钟回归](../../crates/engine-sim/tests/production/tile_resources.rs) |
| 采运 · `src/sim/miner/{miner_system,miner_dock,ore_scan,refinery_dock}.rs`、`src/sim/world/{cmin_dock_cycle_tests,harvest_field_cycle_tests}.rs` | CMIN / HARV 均速度 4、ROT 5，容量 20 / 40。原先都走地面。CMIN 在 50 格内占位成功后才能传送，超距驶近。HARV 照常行驶。 | 采集 19 帧、续采距离 6、入口相对格 (4,1)、卸货 29 帧沿用包内节拍。传送序号阻止插值横穿，卸货沿用倒车与矿厂动画。泊位忙时重选，无严格先到先服务。不复制仓储经济。 |
| 机场 · `src/sim/aircraft/{airfield,idle_entry,dock_cycle_tests}.rs`、`src/sim/docking/airfield_reload.rs` | GAAIRC 从只供雷达扩为四槽。3×2 占地，`DockingOffset` 的前两分量为 (0,±128)、(256,±128)，转为相对格 (1,0)、(1,1)、(2,0)、(2,1)。停靠高度按直升机坪接触基准取 0，停机方向取宿主朝向。[现场复验](m6-5h-field.md)。 | 排队、出击共同占容量。弹药 1，`ReloadRate=.3` 转为 270 帧，每个停靠对象独立检查电力，低电跳过该拍。基地失效时停机对象损失，空中优先改降，没位置直接移除。[预约与改降](../../crates/engine-sim/tests/production/service.rs) |
| 国家与战机 · `rulesmd.ini` 的 ORCA、BEAG、Maverick、Maverick2、ORCAAP | 美国、法国、德国、英国用 ORCA，韩国编号 1 用 BEAG。造价均为 1200，标准工时 756 帧，轻甲，生命 150 / 200，速度 14，转向 3，视野 8。对地伤害 150 / 200，间隔 10，混凝土 75%。 | 每帧最多转 3/256 圈，巡航高度 1500/256。保留受控飞行，不复刻固定翼盘旋和坠毁动画。美国共用 GAAIRC，原版独立 AMRADR 及伞兵另排。 |
| 美术与声音 · `src/app/presentation/instances/{foot_depth,helpers}.rs`、`src/app/presentation/{ammo_pip_tests,ui_overlays}.rs`、`src/app/match_runtime/sound_dispatch.rs` | 对照 `artmd.ini` 的 FALC、BEAG、GAAIRC 以及 `soundmd.ini` 对应语音和开火声。绑定 VXL、HVA、Cameo、阴影及 `pips2.shp` 第 13 帧。 | 使用原有计数器 Pip 空格。离屏采用真实素材和合成四机位置，核对屋顶、四个独立拾取对象与投影阴影实例。不能据此判断真人操作手感。 |

## 原语与状态所有权

1. 维修、供电、晋升、弹药、强攻命中均复用状态、计数器、条件、区域和效果。YR 数值、国家表与名称留在包内。`Adjacent`、生产计价和军衔继承由预设展开。
2. 落位事务需要访问实际占格，治疗回调需要提交后的有效增量，跨形态继承需要销毁前保存指定计数。单独组合事件无法可靠推断这些提交边界，故在原事务中处理。趋近沿用技能会话和地面寻路，不另建工程师订单。
3. 稀疏资源调度可表达矿脉、再生补给和地表扩散。路线传送沿用占格事务。队列出口预约适用于巡逻、运输、补给等受控飞行。服务端只持有通用宿主句柄、槽号、阶段和到期帧，待产占用由原订单推得。
4. 核对尺寸、费用、事件顺序、代际失效与预算的[遭遇战机制回归](../../crates/engine-client/src/app/skirmish/yr_sandbox_behavior/skirmish_pack_tests/mechanics.rs)和[整局生产回归](../../crates/engine-sim/tests/skirmish_pack_runtime.rs)直接编译原稿。多势力 AI 和 CnCNet 自动开局另排。

## 验收范围

以下规模与耗时记录属于首轮构建。后续手测发现的问题及验证口径见[五项现场复验](m6-5h-field.md)。

- Rules V46 / State Hash V60 / Replay V60 / `.vrules` V3 / VAMAP V2。规则记录包含新的落位、服务、资源时钟和效果字段，仿真记录新增会话与租约状态。按发布前合同原地更新规则指纹与原场景黄金流。500 帧末值分别为 `32265c7d0eba294e` 和 `a63fdb791edbee4e`。
- [独立输入](../../crates/engine-client/tests/yr_core_equivalence.rs)逐帧核对明文、挂载预设和直接运行包。[离线编译](../../crates/engine-client/tests/yr_compiler/mod.rs)另验克隆计价和国家限制。
- [首轮规模产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48982221599)在旧摘要检查处停止。下载后逐字节核对两平台每端 20 条 500 帧流、6 份黄金录像与对象录像，满世界变形值均为 `ef420d208a3e0866`。更新[固定摘要](../../.github/baselines/scale-hashes.json)后复跑比较脚本通过。32 玩家、20,000 实体、单 worker 关观察的混战 P95 分别为 Linux 22.90 ms、Windows 21.19 ms。此为托管机样本，不作为同机提速结论。
- RTX 5060 Vulkan、1920×1080 离屏，20,000 精灵、8 束光、4 次冲击、8 条拖尾共 6 次绘制，两次各 60 帧 P95 为 24.75 / 24.51 ms。测量从提交至完成，排除场景构建与读回。
- 真人门禁单独记录在 PR。使用 CnCNet `-SPAWN` 的《The Alamo》，普通盟军、韩国、苏军各至少两分钟。核对首建与预览、工程师及维修、强攻与经验、矿车返程、飞机起降与拦截。异常导出 F9 现场包。
