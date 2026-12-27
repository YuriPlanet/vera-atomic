# M10-2 · 经济与载员验收

[文档目录](../README.md) · [仓储与支付](#storage) · [驻军与座位](#garrison) · [扩展组合](#profiles) · [房间互动](#pickups) · [三路与性能](#checks) · [后续运动与载荷](m10-03-movement-and-payload-design.md)

本页记录 `d08b7164` 修改前对照与 M10-2 收口时的分批结果。实战默认按货值直接入账。仓储、驾驶员、栅栏和 IFV 试用组合按需装配。后续生产锁价、余数、偷科技和设施入账见[战斗与科技核查](m10-04-11-combat-and-production-audit.md#evidence)。

## 官方地图与驻军需求

当时用本地正版档案执行 `vera-yr map --official`。对 270 份报告逐文件比较战区及可驻军建筑的注册名、坐标和归属，和 M9-3 的同名报告差异为零。原版 BuildingTypes 中 164 种可进驻且可开火，151 份报告命中 145 种民房。[按建筑类型和地图来源汇总](../reference/garrison-buildings.csv) 中 4,334 条界内记录的原归属为 none，另有 73 条 outside。每种 ART 的 MuzzleFlash 键数均不小于容量。这只证明地图需求与静态声明，未证明素材或实战进驻。

初扫退出码 1，包含 4 份失败报告。MP32MW、XMP32MW 的 TIBTRE01 在 (124,97)、ARENA33FOREVER 的 TREE03 在 (88,46) 未通过占地验证，RETURNTOFORESTFIRES 出生点不足。地图来源战区与[运行包统一战区](m09-map-and-naval-acceptance.md#m9-1)分开记录。

<a id="storage"></a>

## B · 仓储与支付

默认包仍按货值直接入账。独立 Storage 通过 `Reserve.Items` 绑定实体存货、单价和源载荷，`Reserve.Stores` 指定仓库标签。容量按总份数计算，空位不足时默认保留余货，`Reserve.Overflow=Discard` 仅丢弃合法交付的超额部分。支出先付现金，库存补差后找零。收起的移动矿场保有库存但不参与支付。出售时优先转存其他仓库。

参考 `src/sim/miner/refinery_dock.rs`、`src/sim/ares_tiberium_storage.rs` 和 `src/sim/building_art_storage.rs`。灯只向所属玩家显示。当时按原图来源核对的六组零售素材均通过解码，盟军第四组缺零售 SHP，按 `src/rules/effect_asset_catalog.rs` 的素材边界保持第三组，苏军四组，尤里没有声明。[仓储测试](../../crates/engine-client/tests/yr_core_equivalence/storage.rs)验证了混矿、满仓释放泊位与恢复、五人采矿与收放、出售、阈值、三路矿车交货。

<a id="garrison"></a>

## C · 驻军与可见座位

复核 VERA `2b49b6823` 的 `src/sim/passenger.rs`、`passenger/garrison_eject.rs`、`combat/fire_coord.rs`、`combat/combat_weapon.rs`、`combat/damage/attacker.rs`、`combat/rof.rs`，以及 `src/app/presentation/instances/shp.rs`。原版 `rulesmd.ini` 提供容量、资格、普通与精英武器，`artmd.ini` 提供射口。复用一套乘员、目标、技能和冷却，宿主只提供空间原点、命令和可选轮序。轮序随拓扑维护并进入哈希，不按显示帧推进。

- 五座战斗碉堡和地图民房允许 GI、E2、INIT。三者普通与精英基础伤害分别为 30/40、20/30、63/73，基础间隔分别为 15、20、15 帧。中立民房记录原属方，最后一人离开后归还，生命降至四分之一或以下尝试疏散。损毁时有位置的乘员可以离开，无法离开的仍随宿主清理。
- 重新挂载零售档案后映射 145 种民房。复扫 270 图中 269 图通过。地形对象与建筑同格时以建筑基础为准，跳过零生命废墟，超量地图生命按上限计算。初扫三图占地冲突已解除，`RETURNTOFORESTFIRES.MAP` 仍缺出生点。未逐栋真人检验全部射口、出入口和遮挡。
- 战斗要塞保留自己的武器及五名乘员独立开火。参考 `src/sim/combat/open_topped_fire_tests.rs`。用实战载具移动中开火、混编轮射、易主与强攻命令分别验证。
- 坦克碉堡参考 `src/sim/docking/bunker_link.rs`、`src/sim/docking/bunker_install.rs` 和 `src/app/presentation/instances/building_anim_tests.rs`。开口底板用 `ngtbnkbb.shp`，前后墙用 `ngtbnk_a.shp` 和 `ngtbnk_b.shp`。按实际先后顺序转向、入位、对正、升墙，再允许射击。原版写南向，预设将屏幕向下配置为 8192。朝向只改变车身，瞄准由武器保留。
- 进驻成功即转交占位。通过 `DrivingIn` 24 帧及墙体 10 帧图 × 2 逻辑帧组合，`SecuringSeat` 阻止前 44 帧开火与主动卸载。驶出使用 24 帧，保留底板深度直到车身离开。时长为本包可调近似，未复制原版逐步移动判定。交接途中不增加第二个可拾取单位。敌方不反推未见的入场起点，直接看已公开的驻防模型。
- `retail_staged_emplacement_and_passenger_fire` 在遭遇战包的 The Alamo 上分别采集三组 100 帧画面。犀牛场景采样第 6、15、18、21、34 帧，检查二维坐标连续朝堡心推进。第 34 帧同场关闭车身、炮塔与炮管后，变化 3,828 像素。第 85 帧检查驶出中的车身仍可见。该检查不等于原版逐像素对照。

<a id="profiles"></a>

## D · 扩展与退出

[装配方式](../reference/testing-and-replays.md#pack-options)与[扩展顺序](../../scripts/assemble-profile.ps1)见[同步脚本](../../scripts/sync-cncnet.ps1)。单项原稿为 [Storage](../../crates/engine-client/scenarios/skirmish-pack/rules/profiles/storage.ini)、[Drivers](../../crates/engine-client/scenarios/skirmish-pack/rules/profiles/drivers.ini)、[Fence](../../crates/engine-client/scenarios/skirmish-pack/rules/profiles/fence.ini)、[IFV](../../crates/engine-client/scenarios/skirmish-pack/rules/profiles/ifv.ini)，`Extended` 同时装配四项。

- Drivers 参考 `src/sim/vehicle_theft.rs` 和 `src/sim/vehicle_theft/driver_kill.rs`。三类工程师可接近移除 GTNK、HTNK、LTNK 驾驶员，唯一中立方接管。另一技能接近夺车并消耗工程师。无唯一接收方时转移失败。用现有技能示范，不给默认工程师新增能力。
- IFV 在 FV 生成后通过队列提供 PRES 与 YURIPR，仅供试用。12 模式用 CowShot，300 伤害、12 格、75 帧。15 模式距离 1 格触发，以车为中心半径 5 格，基础 250、间隔 50 帧，边缘倍率 0.85，筛除友方及配置的豁免标签。参考 `src/sim/combat/combat_aoe.rs`。[模式 8 心控和 10 抹除](m10-01-architecture-acceptance.md#crew)没有对应车载武器绑定，不能用独立单位的能力替代该项验收。

<a id="pickups"></a>

## E · 房间与地图互动

参考 `src/rules/rule_policy.rs`、`src/map/authored_overlay.rs`、`src/app/frontend/cncnet_spawn.rs`、`src/sim/crates.rs`、`src/sim/crates/runtime.rs`、`src/sim/crates/pickup.rs` 与 `src/sim/laser_fence.rs`。

- 标准房间忽略零售地图导入的预置箱，`Crates` 默认关。独立场景仍保留原图预置箱。原生地图显式声明的拾取物有独立标记，在房间中也保留。开启随机箱时按非 AI 玩家数初始化，至少一个。拾取或到期触发受限重投。房间种子与基地开关进入对局初态。装甲、火力、全军恢复、资金、揭图、速度、晋升、单位权重依次为 10、10、10、20、10、10、20、20。揭图只授予探索记忆。测试分别注入八种结果验证效果，另测真实接触、补箱与过期。
- 差异仍包括固定 2700 帧到期、单位奖励候选只取已接入对象、按已声明的机械标签判断持有量。资格不足时可按规则发钱。受限搜索最终无位置时不保证替代发钱或持续补投。
- Fence 在苏军建造厂提供节点。周期 3 帧，沿两轴各查最多 8 格。通电时区段占格并可截弹，断电撤除。重连时按标签处理段上对象。通过断电、重连、变卖与拦截对照验证。使用现有防御素材及红色线段作为示范，未提供独立原版栅栏美术。

<a id="checks"></a>

## 回放与专项负载

基线 `d08b7164`。以下两份无头录像各录制并逐帧复验 500 帧。[后续回放首差](m10-04-11-combat-and-production-audit.md#verification)另列。

|场景|帧数|末帧|录像 SHA-256|
|---|---:|---|---|
|movement-lifecycle|500|32265c7d0eba294e|BBE15D6DA3ED30E27C2C00A506631B965D96A9E8AA99C4F7F67A14D9DD871959|
|combat|500|a63fdb791edbee4e|BED117DDB83CE5DCE872EE3129928E78C30053832304583D9D0E8CDA982118AC|

`yr_core_equivalence` 通过 75 项，另 1 项归零售档。明文、挂载预设的宿主和独立运行包先比较编译结果，再比较运行帧。扩展组合只在一路采集表现。

| 配置 | 一致帧数 | 末帧 state_hash |
|---|---:|---|
| 默认 | 1,302 | `8f9b5223c1b9d918` |
| Storage | 1,302 | `531c68a488ce3a47` |
| Extended | 1,302 | `a7b3007ec0e301b5` |

遭遇战规则加入民房、载员、供给与射击配置，规则指纹从初态即参与哈希。实战包 AI 用例更新的是整个回放状态流的折叠摘要，从 `b3cba35b1fbfc8b7` 变为 `13360a71d665724a`。回放 2,774 个记录帧与本次模拟逐帧相同，玩家 1 在第 2,775 帧获胜。该用例不能证明两版规则下所有命令和行为都相同。基线的三个独立场景保留原值。

同机 Debug，单测试线程，记录一次观测。运行期间另有零售测试，这些墙钟值只用于说明负载规模。

| 场景 | 观察结果 | 耗时 |
|---|---|---:|
| 12 栋满员建筑、96 名射手 | 90 帧共 1,080 发，覆盖每个射口 | 24.8974 ms |
| 64 辆车同时向满仓卸货 | 保留货物，未重复入账 | 0.964 ms |
| 栅栏断开再接通 | 三种装配路径各重连 8 次 | 3.7438 / 4.0337 / 4.434 ms |

<a id="gpu-comparison"></a>

### 20,000 实体离屏对照

Debug、RTX 5060、1920×1080。每种画面三轮，每轮 60 样本，仅计提交到 GPU 完成的墙钟时间。旧版独立运行的 P95 中位数依下表顺序为 6.403、14.297、11.590、8.125 ms。首轮可能与地图普查重叠。不透明、载荷、满血条初测增加 6.62%、16.64%、6.36%，但 `gpu` 和 `scale_capture.rs` 无改动。同机重编旧版，按旧新、新旧、旧新交替复测，末列只比较交替组的中位数。

|画面|本次独立三轮 (ms)|交替旧版三轮 (ms)|交替新版三轮 (ms)|中位数变化|
|---|---|---|---|---:|
|不透明|6.827 / 6.176 / 7.302|7.026 / 6.957 / 7.514|7.426 / 7.129 / 7.290|+3.76%|
|九成不透明|14.520 / 13.974 / 15.665|16.297 / 15.327 / 15.754|15.186 / 15.641 / 15.698|−0.72%|
|载荷|14.153 / 13.295 / 13.518|13.671 / 13.057 / 13.548|13.189 / 14.249 / 13.248|−2.21%|
|满血条|8.708 / 8.642 / 8.508|8.628 / 8.859 / 8.900|8.361 / 8.693 / 8.392|−5.27%|

四组均提交 20,000 个实体，省略数为零。每组各一次不透明绘制，混合组另有一次透明绘制，载荷和血条分别另有两次和一次纹理绘制。交替对照未复现超过 5% 的增幅。该比较不覆盖实际地图加载、全局仿真成本及真人帧率。

<a id="gates"></a>

### 本地门禁

`97369f11` 的 CI 通过 2,974 项，另验 app-only 两项拾取物、Release 客户端和无头构建。三份独立录像重录后逐帧复验，SHA-256 与基线一致。GPU 60 项、字体 1 项通过。零售主程序首轮 74 项通过、2 项失败，修复后定向复跑混排地图、生态地图和仓储素材 3 项。加上油井素材和生成包启动，分批覆盖 78 项，未在修复后从头重跑零售档。

- 生态地图的原生拾取物一度在标准房间被过滤。用原生与导入箱共存的测试验证分类，再用 `examples/ecology.amap` 核对实际出图。
- `examples/mixed.amap` 混排测得源文件 138,033,444 字节，解码预算用量 208,532,611，分别超过原来的 128 MiB、160 MiB。当时额外外观预设共享 160 MiB 源文件和 224 MiB 解码总预算。当前共用解码预算见[表现手册](../manual/06-battlefield-visuals.md)。
- 默认、四种单项扩展、Extended 及其与全科技的组合均用临时目录验证。未执行远端双平台规模回放或[驻军、水陆交界真人复测](../reference/testing-and-replays.md#playtest)。
