# YR 1.001 兵种、建筑与能力接入全景文档（当前基线）

> **基线范围**：对照当前 `HEAD` `eff108c5`（2026-12-15）复核。覆盖 `ef7f70be` 之后已提交的 M8 收口链——`40146665`（三阵营接入与战斗时序）→ `92d9fc8d` / `63f5bbd9`（飞行/屋顶深度、迷雾边缘、光照遮罩）→ `626985d5`（E21 枪口/命中/碎片粒子）→ `b6061c00`（E22 水面/矿闪）→ `c7660a75`（E23 音频）→ `eff108c5`（状态行/选中框/侧栏反馈对齐）；含独立瞄准轴 `Aim.*`、`Relay.*`/`Assist.*` 协同供电网络、`@Preset=YRBay()` 三方车厂 39 帧放行交接、`@Preset=YRCrawl()` 卧倒匍匐与 `C` 欢呼、`CovertFire` 开火隐蔽、`Side=9` 尤里开局与五人采矿及 `Side=10` 全预览门控。
>
> **真相来源**：静态原版参数核对自 [原版登记表](m8-roster.csv)、[逐项开放矩阵](m8-access.csv) 与 [附属与派生形态表](m8-forms.csv)；实战接入以 [遭遇战规则包](../../crates/engine-client/scenarios/skirmish-pack/rules.ini)、[侧栏配置](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini) 与引擎源码为准（不含任何本机绝对路径）。
>
> **相对静态 CSV 的现行口径校正**：[开放矩阵](m8-access.csv) 中 `MTNK`（`GTNK`）与 `HTNK` 的说明仍写作“独立转向轴待接”；但在当前 `HEAD` 的 [combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L129-L152) 中，两者均已挂载 `Turret.ROT=5`（经 [field.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/field.ini#L202-L224) 的 `YRTracker` 映射为 `Aim.TurnRate=5`）并配合 `VoxelParts=yes` 与 `[Layer:*:Barrel]`。

相关文档：[文档目录](../README.md) · [M8 本地验收记录](m8-acceptance.md) · [遭遇战数值核对](skirmish-pack-yr-parity.md) · [表现核对](skirmish-pack-visual-audit.md) · [开发路线图](../roadmap.md#m8-tech)

---

<a id="summary"></a>

## 一、阵营与品类总览

### 1.1 原版可生产名录（TechLevel 1–10，共 125 项）

| 阵营（`Side`） | 品类 | 基础可用 | 前置可用 | 待开放（`Locked*` 只读预览） | 小计 |
| --- | --- | ---: | ---: | ---: | ---: |
| **盟军**（`0..=4`） | 建筑 | 13 | 2 | 5 | 20 |
| | 步兵 | 8 | 0 | 3 | 11 |
| | 载具与舰船 | 10 | 0 | 5 | 15 |
| | 飞机 | 2 | 0 | 0 | 2 |
| | **盟军小计** | **33** | **2** | **13** | **48** |
| **苏联**（`5..=8`） | 建筑 | 10 | 2 | 5 | 17 |
| | 步兵 | 8 | 0 | 2 | 10 |
| | 载具与舰船 | 9 | 0 | 7 | 16 |
| | **苏联小计** | **27** | **2** | **14** | **43** |
| **尤里**（`9`） | 建筑 | 7 | 2 | 6 | 15 |
| | 步兵 | 6 | 0 | 3 | 9 |
| | 载具与舰船 | 5 | 0 | 5 | 10 |
| | **尤里小计** | **18** | **2** | **14** | **34** |
| **全表总计** | **52 建筑 / 30 步兵 / 41 载具与舰船 / 2 飞机** | **78** | **6** | **41** | **125** |

### 1.2 附属形态、中立建筑与国家开局规则

- **生产声明与预览口径**：`84` 项已挂载生产按钮（`78` 基础可用 + `6` 前置可用：`GADEPT`、`NADEPT`、`GATECH`、`NATECH`、`YAGRND`、`YATECH`）；`41` 项为 `Locked*` 只读预览卡（`OpenDesigns` 仅在 `Side=10` 测试方全量显示卡片，常规对局按前置显隐，不可扣款制造）。
- **24 条附属与派生形态**：见 [第四节 §4.2](#derived-forms)，包含三座基地车部署的建造厂（`GACNST`、`NACNST`、`YACNST`）、部署步兵形态（`GI_Deployed`、`GGI_Deployed`）、奴隶（`SLAV`）、卸货矿车（`CMON`/`HORV`）等已接入对象，及 `HORNET`/`V3ROCKET`/`ASW`/`DMISL`/`CMISL`/`SCHD` 等未接派生体。
- **中立与地图构筑物**：实战包当前仅接入 `CAOILD`（科技油井）完整占领产钱；`NAPSIS`（雷达预置 `MapNAPSIS`）、`NAPSYB`（声音/用电信标）和墙体/树木用于地图预置；`CAPOWR`、`CAHOSP`、`CAMACH`、`CAOUTP`、`CAAIRP`、`CASLAB`、`CABHUT` 尚未接入实战开局包。
- **十国开局与分流**（见 [skirmish.ini](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini#L5-L45)）：
  - `0..=4`（盟军：`AMCV` + `GTNK,GI`）：`Side=0` 美国独占 `AMRADR`；`Side=1` 韩国独占 `BEAG`、`Side=0,2,3,4` 建造 `ORCA`；`Side=2` 法国独占 `GTGCAN`；`Side=3` 德国独占 `TNKD`；`Side=4` 英国独占 `SNIPE`。
  - `5..=8`（苏联：`SMCV` + `HTNK,E2`）：`Side=5` 利比亚独占 `DTRUCK`；`Side=6` 伊拉克独占 `DESO`；`Side=7` 古巴独占 `TERROR`；`Side=8` 苏俄独占 `TTNK`。
  - `9`（尤里：`PCV` + `LTNK,INIT`）：在占领盟军/苏军兵营时分别开放训练 `YADOG` / `YDOG`，三国工程师按各自 `BeforeFifthIndex`/`SovietNation`/`YuriNation` 门控在对应兵营独立招募。
  - `10`（全预览测试侧 `OpenDesigns`）：开局带 `AMCV,SMCV,PCV` 与基础六兵种，用于开放检查全部 `Locked*` 预览卡片。

---

<a id="playable-roster"></a>

## 二、已开放接入清单（84 项：78 基础可用 + 6 前置可用）

> 下表数值取自 [m8-roster.csv](m8-roster.csv) 与实战包 INI：`工时` 为 15 TPS 完整逻辑帧（`Train.*`/`Build.*`/`ServiceTrain.*`，车厂另有 `YRBay()` 39 帧放行开门周期）；`速度·ROT` 中 `—` 表示原版步兵/固定建筑未配转向或移速；`限` 为在场+在建正限额（`ProductionLimit`）。

<a id="allies-live"></a>

### 2.1 盟军已开放条目（35 项：15 建筑 / 8 步兵 / 10 载具 / 2 空军）

| ID (别名) | 类 | TL | 费 / 帧 | 血 / 甲 / 视 / 速·ROT / 电 / 占 | 前置与国家 | 状态与已接能力 | 未接特性 / 缺口说明 | 规则入口 |
| --- | --- | -: | ---: | --- | --- | --- | --- | --- |
| `GAPOWR` | 建 | 1 | 800 / 486 | 750 / Wood / 4 / — / +200 / 2×2 | `GACNST` | **基础可用**：供电（随受损下降）、维修与变卖 | 活动层 `Shadow=yes` 已随 `YRBuildingLayer` 预设补齐（`92d9fc8d`） | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L104-L112) |
| `GAREFN` | 建 | 1 | 2000 / 1242 | 1000 / Wood / 6 / — / -50 / 4×3 | `POWER`、`GACNST` | **基础可用**：附赠 `CMIN`、传送/泊位交矿结算 | 无 200 份仓储容量与 L1–L4 动态满仓灯 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L121-L129) |
| `GAPILE` | 建 | 2 | 500 / 270 | 500 / Steel / 5 / — / -10 / 3×2 | `POWER`、`GACNST` | **基础可用**：训练步兵、集结点与低电减速 | `CCOMAND`/`CLEG`/`SPY` 尚未开放 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L139-L155) |
| `GAWEAP` | 建 | 2 | 2000 / 1242 | 1000 / Wood / 4 / — / -25 / 5×3 | `PROC`、`GAPILE`、`GACNST` | **基础可用**：`YRBay` 39 帧开门、空中/地面双门、易主交接 | 多厂 `0.8` 累乘待补 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L173-L189) |
| `GAAIRC` | 建 | 3 | 1000 / 594 | 600 / Steel / 5 / — / -50 / 3×2 | `GAREFN`、`GACNST`；非美国 | **基础可用**：供电开启雷达 + 4 个在图机位预约与补弹 | — | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L207-L215) |
| `AMRADR` | 建 | 3 | 1000 / 594 | 600 / Steel / 5 / — / -50 / 3×2 | `GAREFN`、`GACNST`；美国独占 | **基础可用**：同 `GAAIRC` 雷达与 4 机位 | 缺美国免费伞兵超武（`PDPLANE` / HUD 超武倒计时） | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L216-L224) |
| `GADEPT` | 建 | 6 | 800 / 486 | 1200 / Wood / 5 / — / -25 / 3×3 | `GAWEAP`、`GACNST` | **前置可用**：`AMCV` 重造前置；可维修、出售、占领 | **车辆开上停机坪修理与扣费**尚未接线 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L323-L332) |
| `GATECH` | 建 | 8 | 2000 / 1242 | 500 / Wood / 6 / — / -100 / 3×2 | `GAWEAP`、`RADAR`、`GACNST` | **前置可用**：解锁高阶兵种与设施；可被占领 | 原版伴生力场护盾（`ForceShield`）等超武待 M10 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L285-L294) |
| `GAROBO` | 建 | 10 | 600 / 378 | 600 / Wood / 6 / — / -100 / 2×2 | `GAWEAP`、`GACNST` | **基础可用**：解锁与驱动 `ROBO` 供电在线 | — | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L59-L79) |
| `GAWALL` | 建 | 1 | 100 / 162 | 300 / Concrete / 1 / — / 0 / 1×1 | `GAPILE` | **基础可用**：阻挡通行、防御队列建造、出售 | 墙体自建连通图与破损阶梯帧待 M9-2 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L252-L255) |
| `GAPILL` | 建 | 1 | 500 / 270 | 400 / Steel / 7 / —·10 / 0 / 1×1 | `BARRACKS`、`GACNST` | **基础可用**：`Vulcan2`（50 伤/5.5 格/26 帧），无电仍开火 | — | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L233-L241) |
| `NASAM` | 建 | 4 | 1000 / 594 | 900 / Steel / 10 / —·8 / -50 / 1×1 | `BARRACKS`、`GACNST` | **基础可用**：对空追踪导弹 `RedEye2`（75 伤/12 格）、带 `Aim.*` 与供电检查 | 停电 `POWEROFF` 标等客户端表现细节 | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L6-L31) |
| `ATESLA` | 建 | 6 | 1500 / 918 | 600 / Steel / 8 / — / -75 / 1×1 | `POWER`、`RADAR`、`GACNST` | **基础可用**：28 帧蓄能光棱炮（基础 120 伤），`Relay.*` 最多 8 座友塔协作每座 +180 伤 | 友塔对主塔充能连线光束与高阶光线表现归 M10/E 批 | [s3-1b-defense.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/s3-1b-defense.ini#L37-L69) |
| `GTGCAN` | 建 | 7 | 2000 / 1242 | 900 / Steel / 10 / —·1 / -100 / 2×2 | `RADAR`、`GACNST`；法国独占 | **基础可用**：法国巨炮（3–15 格盲区过滤、150 溅射抛物弹）、带 `Aim.TurnRate=1` | — | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L33-L57) |
| `GAGAP` | 建 | 7 | 1000 / 594 | 600 / Wood / 5 / — / -100 / 1×1 | `GATECH`、`GACNST` | **基础可用**：落位通电后按 120 帧周期对敌 `Eff_ShroudArea(10)` 重盖探索；带提示圈 | 对已入雾单位与建筑的高阶持续遮蔽联动待 M10 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L296-L304) |
| `E1` (`GI`) | 步 | 1 | 200 / 108 | 125 / None / 5 / 4 / — | `GAPILE` | **基础可用**：部署切换 `GI_Deployed`（继承 `CombatXP`）、未部署带 `YRCrawl` 伏地 | `C` 键欢呼动作已测框架，部分表现细节另验 | [combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L94-L115) |
| `ENGINEER` | 步 | 1 | 500 / 270 | 75 / None / 4 / 4 / — | `Barracks`；盟军 5 国 | **基础可用**：占领敌方/中立设施、瞬间修满友方建筑、`YRCrawl`、`YRPassenger` | 缺工程师修桥（`CABHUT` 归 M9-3）及拆炸弹（`IVAN` 归 M10） | [economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L63-L95) |
| `ADOG` | 步 | 2 | 200 / 108 | 100 / None / 9 / 8 / — | `Barracks`；盟军 5 国 | **基础可用**：反步兵秒杀近战（30 伤 `ParasiteDog`） | **缺伪装探测（`SPY`/`MGTK`）**，且当前未配 `DetectorArea` | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L81-L105) |
| `GGI` | 步 | 2 | 400 / 216 | 100 / None / 6 / 3 / — | `GAPILE` | **基础可用**：可部署 `GGI_Deployed` 对地对空反装甲飞弹（保留经验）、常态带 `YRCrawl` | — | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L107-L153) |
| `JUMPJET` | 步 | 3 | 600 / 378 | 125 / None / 8 / 9 / — | `GAPILE`、`RADAR` | **基础可用**：空中飞行、地空机炮（25 伤 / 5 格 / `AirTarget`） | 当前用 `Mode=Flight`+`HoverClamp`，**缺 7 态 `Jumpjet` 垂直起降/悬停** | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L155-L183) |
| `SNIPE` | 步 | 1 | 600 / 378 | 125 / None / 8 / 4 / — | `GAPILE`、`RADAR`；英国独占 | **基础可用**：14 格反步兵狙击（125 伤）、`YRCrawl`、已接 `CovertFire`（开火不破己雾） | 命中激光/特定狙击动画微调 | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L212-L232) |
| `GHOST` | 步 | 9 | 1000 / 594 | 125 / Flak / 8 / 5 / — | `GAPILE`、`RADAR` | **基础可用**：MP5 远距秒步兵（125 伤 / 6 格）、`YRCrawl` | **未接 C4 炸建筑与水下游泳** | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L190-L210) |
| `TANY` | 步 | 9 | 1500 / 918 | 200 / Flak / 8 / 6 / —（限 1） | `GAPILE`、`GATECH` | **基础可用**：双枪秒步兵、`ProductionLimit=1`、`YRCrawl` | **未接 C4 炸建筑/炸载具、游泳与非老兵常驻自愈** | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L234-L259) |
| `CMIN` | 车 | 1 | 1400 / 864 | 1000 / Medium / 4 / 4·5 / — | `GAWEAP`、`PROC` | **基础可用**：混仓 20 份采集、50 格内 `Teleport` 传回矿厂卸矿、`VehicleDamagedSpeed` | 泊位倒车姿态细节待 M9 | [economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L21-L39) |
| `MTNK` (`GTNK`) | 车 | 2 | 700 / 648 | 300 / Heavy / 8 / 7·5 / — | `GAWEAP` | **基础可用**：105mm 抛射主炮、碾压给分、`Turret.ROT=5`（`Aim.*`）与炮管后坐 | — | [combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L129-L140) |
| `TNKD` | 车 | 2 | 900 / 540 | 400 / Heavy / 8 / 5·5 / — | `GAWEAP`、`RADAR`；德国独占 | **基础可用**：`SABOT` 高穿甲直击对装甲 100% 伤害（`UltraAP`） | — | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L261-L289) |
| `ROBO` | 车 | 2 | 600 / 486 | 180 / Heavy / 6 / 10·5 / — | `GAWEAP`、`GAROBO` | **基础可用**：依赖己方 `GAROBO` 且满电方能移动/开火（断电瘫痪 `CarrierLost`）、带 `Turret.ROT=5` | **涉水/过海移动**待 M9 接通水陆 `Hover` | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L396-L419) |
| `FV` | 车 | 3 | 600 / 378 | 200 / Light / 8 / 10·5 / — | `GAWEAP` | **基础可用**：仅挂载默认 `HoverMissile`（对空 10 格/对地 6 格）、带 `Turret.ROT=5` | **未开乘员舱，无步兵进驻换装 17 种武器与炮塔变形** | [combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L152-L164) |
| `SHAD` | 车 | 7 | 1000 / 594 | 175 / Light / 7 / 14·5 / — | `GAWEAP` | **基础可用**：5 格人员运输（`Container.Capacity=5`）、空中机枪、`Flight` 飞行 | **当前仅地面上下客，无空中悬停空降释放** | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L371-L400) |
| `SREF` | 车 | 8 | 1200 / 756 | 150 / Light / 8 / 4·5 / — | `GAWEAP`、`GATECH` | **基础可用**：10 格 100 伤单束激光直击、带 `Turret.ROT=5` | **未接命中后多路折射分束与二次分支激光视觉** | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L315-L344) |
| `MGTK` | 车 | 9 | 1000 / 594 | 200 / Light / 9 / 7·5 / — | `GAWEAP`、`GATECH` | **基础可用**：100 伤高穿轻重甲直击、已接 `CovertFire`（开火不破雾） | **未接静止拟态伪装树木（`TREE*` 外皮与敌方自动豁免）** | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L291-L313) |
| `BFRT` | 车 | 10 | 2000 / 1242 | 600 / Heavy / 6 / 4·5 / — | `GAWEAP`、`GATECH` | **基础可用**：重装甲碾压（含辗压坦克标签待细化，现仅步兵）、机枪、`Container.Capacity=5` | **`OpenTopped` 舱内 5 名乘员向车外开火完全未通** | [allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L346-L369) |
| `AMCV` | 车 | 10 | 3000 / 1890 | 1000 / Heavy / 6 / 4·5 / — | `GAWEAP`、`GADEPT` | **基础可用**：部署变为 `GACNST` / 收起变回 `AMCV`、需修理厂重造 | — | [yards.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yards.ini#L3-L66) |
| `ORCA` | 空 | 3 | 1200 / 756 | 150 / Light / 8 / 14·3 / — | `RADAR`；韩国外盟军 | **基础可用**：四机位预约起飞、攻击出击、返回降落与补弹（1 弹） | 飞机转向滚转与受击坠毁螺旋表现待后续完善 | [air.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini#L88-L129) |
| `BEAG` | 空 | 3 | 1200 / 756 | 200 / Light / 8 / 14·3 / — | `RADAR`；韩国独占 | **基础可用**：同 `ORCA` 出击补弹，高血高伤 | 同 `ORCA` | [air.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini#L130-L170) |

<a id="soviet-live"></a>

### 2.2 苏联已开放条目（29 项：12 建筑 / 8 步兵 / 9 载具）

| ID | 类 | TL | 费 / 帧 | 血 / 甲 / 视 / 速·ROT / 电 / 占 | 前置与国家 | 状态与已接能力 | 未接特性 / 缺口说明 | 规则入口 |
| --- | --- | -: | ---: | --- | --- | --- | --- | --- |
| `NAPOWR` | 建 | 1 | 600 / 378 | 750 / Wood / 4 / — / +150 / 3×2 | `NACNST` | **基础可用**：供电、维修与变卖 | 活动层 `Shadow=yes` 已随 `YRBuildingLayer` 预设补齐（`92d9fc8d`） | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L113-L120) |
| `NAREFN` | 建 | 1 | 2000 / 1242 | 1000 / Wood / 6 / — / -50 / 4×3 | `POWER`、`NACNST` | **基础可用**：附赠 `HARV`、地面倒车进泊位卸矿 | 200 份仓储经济与 L1–L4 动态满仓灯 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L130-L138) |
| `NAHAND` | 建 | 2 | 500 / 270 | 500 / Steel / 6 / — / -10 / 2×2 | `POWER`、`NACNST` | **基础可用**：训练苏联/尤里借场步兵 | `IVAN`/`CIVAN` 尚未开放 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L156-L172) |
| `NAWEAP` | 建 | 2 | 2000 / 1242 | 1000 / Wood / 4 / — / -25 / 5×3 | `PROC`、`NAHAND`、`NACNST` | **基础可用**：`YRBay` 39 帧开门、空中/地面双门、易主交接 | 多厂 `0.8` 累乘待补 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L190-L206) |
| `NARADR` | 建 | 3 | 1000 / 594 | 1000 / Wood / 10 / — / -50 / 2×2 | `NAREFN`、`NACNST` | **基础可用**：供电开小地图雷达、支持雷达报警与占领 | — | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L225-L232) |
| `NADEPT` | 建 | 6 | 800 / 486 | 1200 / Wood / 5 / — / -20 / 4×3 | `NAWEAP`、`NACNST` | **前置可用**：`SMCV` 重造前置；可修可卖可占领 | **车辆开上停机坪修理与扣费**尚未接线 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L334-L343) |
| `NATECH` | 建 | 7 | 2000 / 1242 | 500 / Wood / 6 / — / -100 / 3×3 | `NAWEAP`、`RADAR`、`NACNST` | **前置可用**：高级苏联单位与核电站前置；可占领 | 无原版伴生力场护盾等超武 | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L345-L354) |
| `NANRCT` | 建 | 9 | 1000 / 594 | 1000 / Concrete / 5 / — / +2000 / 4×4 | `HasSovietLab` | **基础可用**：提供 2000 电力（随受损降电力，出售/毁坏撤电） | **摧毁时的核爆炸（`YRFinale` + 辐射 `TileEffect`）待接线** | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L356-L363) |
| `NAWALL` | 建 | 1 | 100 / 162 | 300 / Concrete / 1 / — / 0 / 1×1 | `NAHAND` | **基础可用**：阻挡、建造、出售 | 同 `GAWALL` | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L256-L259) |
| `NALASR` | 建 | 1 | 500 / 270 | 400 / Steel / 7 / —·10 / 0 / 1×1 | `BARRACKS`、`NACNST` | **基础可用**：`Vulcan`（50 伤/5.5 格/26 帧），无电停火（依原版 `Powered=yes`）与 `Aim.*` | — | [buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L242-L254) |
| `NAFLAK` | 建 | 4 | 1000 / 594 | 900 / Steel / 5 / —·8 / -50 / 1×1 | `BARRACKS`、`NACNST` | **基础可用**：对空高炮弹片溅射（40→衰变/12 格）、带 `Aim.*` 与供电校验 | — | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L6-L30) |
| `TESLA` | 建 | 5 | 1500 / 918 | 600 / Steel / 8 / — / -75 / 1×1 | `POWER`、`RADAR`、`NACNST` | **基础可用**：28 帧蓄能；有电受 1 名 `SHK` 充能增至 300 伤与 8 格射程；断电受 2/3 名 `SHK` 维持/强化（`Relay.Shape=Square`） | 极精细连电弧视觉与音效细节待后续补强 | [s3-1b-defense.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/s3-1b-defense.ini#L70-L86) |
| `E2` | 步 | 1 | 100 / 54 | 125 / Flak / 5 / 4 / — | `NAHAND` | **基础可用**：动员兵常规射击、`YRCrawl` 伏地 | 同 `GI` | [combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L116-L128) |
| `SENGINEER` | 步 | 1 | 500 / 270 | 75 / None / 4 / 4 / — | `Barracks`；苏联 4 国 | **基础可用**：占领、修建筑、`YRCrawl`、`YRPassenger` | 缺修桥与拆炸弹 | [economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L96-L99) |
| `FLAKT` | 步 | 1 | 300 / 162 | 100 / None / 5 / 4 / — | `NAHAND`、`NARADR` | **基础可用**：地（20 伤 5 格抛射）/ 空（20→衰变 8 格）双武器自动切换 | 原版不伏地 (`YRCrawl` 未挂，保持原意) | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L53-L73) |
| `DOG` | 步 | 2 | 200 / 108 | 100 / None / 9 / 8 / — | `Barracks`；苏联 4 国 | **基础可用**：反步兵秒杀近战 | **缺伪装探测**（未配 `DetectorArea`） | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L32-L51) |
| `SHK` | 步 | 5 | 500 / 270 | 130 / Plate / 6 / 4 / — | `NAHAND` | **基础可用**：电弧（50 伤/3 格）、可被碾压免疫需核、现已接给 1.5 格方形内 `TESLA` 充能、`YRCrawl` | — | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L75-L93) |
| `TERROR` | 步 | 5 | 200 / 108 | 75 / Flak / 9 / 6 / — | `NAHAND`、`NARADR`；古巴独占 | **基础可用**：主动技能 `CommitAtContact` 贴近引爆与死亡自爆（225 伤 2 格溅射） | — | [special.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/special.ini#L6-L28) |
| `DESO` | 步 | 8 | 600 / 378 | 150 / Plate / 6 / 4 / — | `NAHAND`、`RADAR`；伊拉克独占 | **基础可用**：直击辐射光束（125 伤 / 6 格 `RadBeamWarhead`） | **未接部署蹲下放持续地面辐射池（`TileEffect`）** | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L95-L114) |
| `BORIS` | 步 | 9 | 1500 / 918 | 200 / Flak / 9 / 5 / —（限 1） | `HasSovietLab` | **基础可用**：AKM 连射反步兵/轻甲、`ProductionLimit=1`（按原版 `Fearless` 未挂 `YRCrawl`） | **未接激光照射呼叫米格轰炸建筑与常驻非老兵自愈** | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L116-L136) |
| `HARV` | 车 | 1 | 1400 / 864 | 1000 / Medium / 4 / 4·5 / — | `NAWEAP`、`PROC` | **基础可用**：混仓 40 份采矿、30 伤自卫机枪、带 `Turret.ROT=5`、老兵晋升 | 泊位姿态细化待 M9 | [economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L40-L57) |
| `HTNK` | 车 | 2 | 900 / 702 | 400 / Heavy / 8 / 6·5 / — | `NAWEAP` | **基础可用**：120mm 主炮、`Turret.ROT=5`（`Aim.*`）与炮管后坐 | — | [combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L140-L151) |
| `HTK` | 车 | 3 | 500 / 270 | 180 / Heavy / 8 / 8·5 / — | `NAWEAP` | **基础可用**：地空双炮（抛射防空步坦）与 `Turret.ROT=5`、炮塔+炮管双层 | **未开 `Container.Capacity=5` 运兵能力** | [combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L165-L176) |
| `APOC` | 车 | 7 | 1750 / 1080 | 800 / Heavy / 6 / 4·5 / — | `HasSovietLab` | **基础可用**：双联 120mm 主炮 + 对空飞弹（`MirrorBurst` 双管轮射）、带 `Turret.ROT=5` | **常驻非老兵自动回血（`SelfHealing`）未接** | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L138-L161) |
| `SCHP` | 车 | 7 | 1100 / 648 | 300 / Light / 7 / 12·5 / — | `AdvancedTechnology` | **基础可用**：悬停机炮（35 伤 / 地空 / 6 格）、带 `Turret.ROT=5, Tolerance=128` | **未接落地部署变身 160mm 重炮阵地** | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L216-L247) |
| `TTNK` | 车 | 10 | 1200 / 864 | 300 / Heavy / 8 / 6·5 / — | `HasSovietRadar`；苏俄独占 | **基础可用**：135 伤近距磁能电弧（4 格）、带 `Turret.ROT=5` | （原版无主动加速，注：`Ability` 仅作常规攻击） | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L163-L186) |
| `ZEP` | 车 | 10 | 2000 / 1242 | 2000 / Medium / 8 / 5·10 / — | `HasSovietLab` | **基础可用**：高空飞艇投高爆炸弹（250 伤/2 格溅射/不炸己方误伤控） | **常驻自愈与备注“紧急加速”未接** | [soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L188-L217) |
| `DTRUCK` | 车 | 10 | 1500 / 918 | 150 / Light / 5 / 5·5 / — | `NAWEAP`、`RADAR`；利比亚独占 | **基础可用**：主动冲撞自爆与被击毁核爆（300 伤 / 8 格大范围溅射） | **爆炸后地面留存持续辐射池（`TileEffect`）未接** | [special.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/special.ini#L30-L53) |
| `SMCV` | 车 | 10 | 3000 / 1890 | 1000 / Heavy / 6 / 4·5 / — | `NAWEAP`、`NADEPT` | **基础可用**：部署为 `NACNST` / 收起变回 `SMCV`、需修理厂重造 | — | [yards.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yards.ini#L13-L78) |

> 注：经核对当前 `HEAD` 实战规则，直接挂载 `@Preset=YRCrawl()` 的为 9 项：[combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L93-L128)（`GI`、`E2`）、[allied.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied.ini#L86-L259)（`GGI`、`GHOST`、`SNIPE`、`TANY`）、[soviet.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet.ini#L75-L93)（`SHK`）、[mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L68-L88)（`VIRUS`）与 [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L122-L147)（`INIT`）；三工程师（`ENGINEER`/`SENGINEER`/`YENGINEER`，[economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L92-L103)）未写 `YRCrawl()`，而是经 `YRFieldService` 复用同一组 `YFearMeter,YFearEvents` 绑定。`BORIS`、`TERROR`、`FLAKT`、`BRUTE` 与警犬未挂伏地。

<a id="yuri-live"></a>

### 2.3 尤里已开放条目（20 项：9 建筑 / 6 步兵 / 5 载具）

| ID | 类 | TL | 费 / 帧 | 血 / 甲 / 视 / 速·ROT / 电 / 占 | 前置与国家 | 状态与已接能力 | 未接特性 / 缺口说明 | 规则入口 |
| --- | --- | -: | ---: | --- | --- | --- | --- | --- |
| `YAPOWR` | 建 | 1 | 600 / 378 | 700 / Wood / 4 / — / +150 / 2×2 | `YACNST` | **基础可用**：基础发电 +150、维修与变卖 | **未接进驻 5 名步兵提升发电量** | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L47-L55) |
| `YAREFN` | 建 | 1 | 1750 / 1242 | 2000 / Medium / 6 / — / 0 / 2×2 | `POWER`、`YACNST` | **基础可用**：展开后生成并管辖 5 名 `SLAV` 采矿交货、可打包回 `SMIN` 并迁矿、带 `Emplacement.ROT=128` 机枪 | — | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L430-L480) |
| `YABRCK` | 建 | 2 | 500 / 270 | 500 / Steel / 5 / — / -10 / 2×3 | `POWER`、`YACNST` | **基础可用**：尤里 `MindInfantry` 队列训练、集结点 | `YURI`/`YURIPR` 尚未开放 | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L56-L73) |
| `YAWEAP` | 建 | 2 | 2000 / 1242 | 1000 / Wood / 4 / — / -25 / 5×3 | `PROC`、`YABRCK`、`YACNST` | **基础可用**：`YRBay` 39 帧双门、出厂集结、易主交接 | 多厂加速待 M10 | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L74-L91) |
| `NAPSIS` | 建 | 3 | 1000 / 594 | 750 / Wood / 10 / — / -50 / 2×2 | `ResourceTechnology` | **基础可用**：开放尤里可建，提供雷达与范围圈（含地图版 `MapNAPSIS`） | **未接探测敌方攻击意图线与反隐侦测/心灵探测脉冲** | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L113-L120) |
| `YAGRND` | 建 | 9 | 600 / 378 | 900 / Wood / 6 / — / -50 / 3×3 | `MindFactory` | **前置可用**：`PCV` 重造前置；可维修变卖 | **未接单位进厂碾碎回收变现 100% 资金** | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L92-L101) |
| `YATECH` | 建 | 8 | 2000 / 1242 | 500 / Wood / 6 / — / -100 / 3×2 | `MindFactory`、`RadarExists` | **前置可用**：`DISK` 等高阶单位前置；可占领 | 伴生科技超武未接 | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L102-L112) |
| `GAFWLL` | 建 | 2 | 100 / 162 | 300 / Concrete / 1 / — / 0 / 1×1 | `MindBarracks` | **基础可用**：尤里围墙（建造与阻挡） | 连通自建墙损毁阶梯待 M9-2 | [mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L146-L160) |
| `YAGGUN` | 建 | 4 | 1000 / 594 | 810 / Steel / 10 / —·10 / -50 / 1×1 | `HasBarracks` | **基础可用**：对地（6 格）/ 对空（12 格）双管两连发机炮、带 `Aim.*` 转向 | **仅第 1 档射速（`Delay=16`），未接预热升速与连续枪口动态加快** | [mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L119-L144) |
| `INIT` | 步 | 1 | 200 / 108 | 100 / None / 9 / 4 / — | `YABRCK` | **基础可用**：近距心灵燃烧直击（25 伤/4.5 格 `SAFlame`）、`YRCrawl` | — | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L122-L163) |
| `YENGINEER` | 步 | 1 | 500 / 270 | 75 / None / 4 / 4 / — | `Barracks`；尤里 | **基础可用**：占领、修满建筑、`YRCrawl`、`YRPassenger` | 缺修桥与拆弹 | [economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L100-L103) |
| `VIRUS` | 步 | 1 | 700 / 432 | 100 / None / 9 / 4 / — | `YABRCK`、`RADAR` | **基础可用**：10 格远程高伤狙击（125 伤）、`YRCrawl`、已接 `CovertFire`（开火不破雾） | 击杀普通步兵后可见三团绿云，非人形犬类一团。持续范围伤害待 M10 | [mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L68-L88) |
| `YADOG` | 步 | 2 | 200 / 108 | 100 / None / 9 / 8 / — | 占领 `GAPILE`；尤里 | **基础可用**：近战撕咬步兵（30 伤） | **缺伪装探测**（未配 `DetectorArea`） | [mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L6-L25) |
| `YDOG` | 步 | 2 | 200 / 108 | 100 / None / 9 / 8 / — | 占领 `NAHAND`；尤里 | **基础可用**：近战撕咬步兵（30 伤） | **缺伪装探测**（未配 `DetectorArea`） | [mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L27-L46) |
| `BRUTE` | 步 | 5 | 500 / 270 | 200 / Plate / 8 / 6 / — | `YABRCK` | **基础可用**：区分步兵（`Battering` 100）与载具（`Smashing` 100）双近战武器 | （注意：原版不可碾压与免疫心控标签需统一核对） | [mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L48-L66) |
| `SMIN` | 车 | 1 | 1750 / 864 | 2000 / Medium / 4 / 3·5 / — | `YAWEAP` | **基础可用**：全自动寻矿行驶→到着陆就绪点自动变身 `YAREFN` 放奴隶采矿、带 `Turret.ROT=5` | — | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L413-L480) |
| `LTNK` | 车 | 2 | 700 / 648 | 300 / Heavy / 8 / 7·5 / — | `YAWEAP` | **基础可用**：主炮抛射与碾压、`Turret.ROT=5`（`Aim.*`） | — | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L135-L178) |
| `YTNK` | 车 | 4 | 600 / 378 | 210 / Light / 10 / 6·10 / — | `YAWEAP` | **基础可用**：对地（6 格）/ 对空（8 格）双连发、带 `Turret.ROT=10` 独立旋转 | **仅第 1 档射速，未接 2/3 档预热加速** | [mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L90-L117) |
| `DISK` | 车 | 2 | 1750 / 1080 | 600 / Light / 9 / 15·100 / — | `MindLab` | **基础可用**：高机动悬空飞盘（地空 90 伤激光直击） | **未接停靠吸干敌建筑电力、禁用防御/超武与吸血偷钱（`DiskDrain`）** | [mind.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/mind.ini#L159-L188) |
| `PCV` | 车 | 10 | 3000 / 1890 | 1000 / Heavy / 8 / 4·5 / — | `MindGrinder` | **基础可用**：展开变为 `YACNST` / 收起变为 `PCV`、重造需 `YAGRND` | — | [yuri.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri.ini#L23-L45) |

---

<a id="locked-roster"></a>

## 三、未开放接入条目（41 项 `Locked*` 只读预览）

以下 41 项全部仅在 [previews.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/previews.ini) 与 [sidebar.ini](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini#L902-L1269) 中注册了 `Action=Unavailable` 预览按钮，未挂载任何生产队列或实体模板。

### 3.1 海军产线与舰船（15 项：`3` 船厂 + `12` 战舰）

| ID | 阵营 | 类 | TL | 原版费 / 血 / 甲 / 电 / 占 | 原版武器（主 / 副） | `sidebar.ini` 禁用备注 & 阻塞原因 |
| --- | --- | --- | -: | --- | --- | --- |
| `GAYARD` | 盟 | 建 | 4 | 1000 / 1500 / Concrete / -25 / 4×4 | — | `Water placement and exits unavailable`（水岸建筑落位、出海端口与水道寻路归 M9-5） |
| `NAYARD` | 苏 | 建 | 2 | 1000 / 1500 / Concrete / -20 / 4×4 | — | 同上 |
| `YAYARD` | 尤 | 建 | 4 | 1000 / 1500 / Concrete / -25 / 4×4 | — | 同上 |
| `LCRF` | 盟 | 车 | 4 | 900 / 300 / Light / — | — | `Naval production unavailable`（缺 `Hover` 气垫水陆装卸） |
| `SAPC` | 苏 | 车 | 2 | 900 / 300 / Heavy / — | — | 同上 |
| `YHVR` | 尤 | 车 | 2 | 900 / 300 / Heavy / — | — | 同上 |
| `DEST` | 盟 | 车 | 4 | 1000 / 600 / Heavy / — | `155mm` / `ASWLauncher` | `Naval production unavailable`（驱逐舰主炮 + 释放反潜机 `ASW`） |
| `AEGIS` | 盟 | 车 | 7 | 1200 / 800 / Light / — | `Medusa` | `Naval production and specialist roles unavailable`（防空连射） |
| `CARRIER` | 盟 | 车 | 7 | 2000 / 800 / Heavy / — | `HornetLauncher` | 同上（母舰停机坪管理 3 架 `HORNET` 起降、护盾与补弹） |
| `DLPH` | 盟 | 车 | 5 | 500 / 200 / Light / — | `SonicZap` | 同上（海豚声波、克制巨乌贼触手解缠） |
| `HYD` | 苏 | 车 | 6 | 600 / 400 / Heavy / — | `FlakTrackGun` / `FlakWeapon` | `Naval production unavailable`（海上对地对空双高射） |
| `SUB` | 苏 | 车 | 2 | 1000 / 600 / Heavy / — | `SubTorpedo` | `Naval production and specialist roles unavailable`（水下潜航与声呐探测） |
| `DRED` | 苏 | 车 | 6 | 2000 / 800 / Heavy / — | `DredLauncher` | 同上（无畏舰远程齐射可击落 `DMISL` 导弹） |
| `SQD` | 苏 | 车 | 9 | 1000 / 200 / Light / — | `SquidGrab` / `SquidPunch` | 同上（触手寄生缠绕并持续压碎舰船） |
| `BSUB` | 尤 | 车 | 2 | 2000 / 1200 / Heavy / — | `BoomerTorpedo` / `CruiseLauncher` | 同上（水下潜行鱼雷 + 上浮巡航弹 `CMISL`） |

### 3.2 超武设施与专属侦测/经济增益建筑（9 项）

| ID | 阵营 | 类 | TL | 原版费 / 血 / 甲 / 电 / 占 / 限 | 原版能力 | `sidebar.ini` 禁用备注 & 当前缺口 |
| --- | --- | --- | -: | --- | --- | --- |
| `GACSPH` | 盟 | 建 | 10 | 2500 / 750 / Concrete / -200 / 4×3 / 1 | 超时空传送仪（全选一批部队瞬移） | `Superweapon activation unavailable`（缺批量选目标跨步传送、水上沉没及超武 HUD/自动充能） |
| `GAWEAT` | 盟 | 建 | 10 | 5000 / 1000 / Concrete / -200 / 3×3 / 1 | 闪电风暴控制器 | `Superweapon activation unavailable`（缺超武 HUD/自动充能、全图暗化天色与持续随机落雷） |
| `NAIRON` | 苏 | 建 | 10 | 2500 / 750 / Concrete / -200 / 3×3 / 1 | 铁幕装置（载具无敌/步兵秒杀） | `Superweapon activation unavailable`（仿真无敌原语已有，缺超武 HUD/自动充能与光效） |
| `NAMISL` | 苏 | 建 | 10 | 5000 / 1000 / Concrete / -200 / 3×3 / 1 | 核弹发射井（高伤 + 核爆天色 + 辐射） | `Superweapon activation unavailable`（缺核弹升空转折表现与超武 HUD/自动充能） |
| `YAGNTC` | 尤 | 建 | 10 | 2500 / 1000 / Concrete / -200 / 3×3 / 1 | 基因突变器（范围步兵转己方 `BRUTE`） | `Superweapon activation unavailable`（转化原语已有，缺超武 HUD/自动充能与天色光效） |
| `YAPPET` | 尤 | 建 | 10 | 5000 / 1000 / Concrete / -200 / 3×3 / 1 | 心灵控制器（心控+冲击波震伤） | `Superweapon activation unavailable`（缺超武 HUD/自动充能与范围心控表现） |
| `GASPYSAT` | 盟 | 建 | 9 | 1500 / 1000 / Wood / -100 / 2×2 | 间谍卫星（永久揭开全图视野） | `Global map reveal unavailable`（[fog.rs](../../crates/engine-sim/src/world/fog.rs#L12) 硬上限 `MAX_RADIUS=64`，无全局永久揭雾） |
| `GAOREP` | 盟 | 建 | 10 | 2500 / 900 / Wood / -200 / 3×3 / 1 | 矿石精炼器（矿石变现率 +25%） | `Ore conversion bonus unavailable`（无全局经济倍率修饰器，或需在矿车交矿事件中分支） |
| `NAINDP` | 苏 | 建 | 10 | 2500 / 1000 / Wood / -200 / 3×3 / 1 | 工业工厂（载具造价 ×0.75） | `Production discounts unavailable`（`ModifierKind` 无 `BuildCost` 动态价格折扣修饰器） |

### 3.3 驻军防御建筑与克隆辅助建筑（3 项）

| ID | 阵营 | 类 | TL | 原版费 / 血 / 甲 / 电 / 占 / 限 | 原版能力 | `sidebar.ini` 禁用备注 & 当前缺口 |
| --- | --- | --- | -: | --- | --- | --- |
| `NABNKR` | 苏 | 建 | 1 | 500 / 600 / Steel / 0 / 2×2 | 战斗碉堡（进驻 6 名步兵对外开火） | `Garrison combat unavailable`（[commit.rs](../../crates/engine-sim/src/world/topology/commit.rs#L329-L330) 冻结入舱单位一切行动，无 `OpenTopped` 开火） |
| `NATBNK` | 尤 | 建 | 3 | 400 / 1000 / Steel / 0 / 2×2 | 坦克碉堡（进驻 1 辆地面坦克对外开火） | `Vehicle garrison unavailable`（同上，缺少 `Container` 对内往外开火支持） |
| `NACLON` | 尤 | 建 | 9 | 2500 / 1000 / Wood / -200 / 2×2 / 1 | 复制中心（买 1 送 1 + 步兵进门变现退钱） | `Cloning unavailable`（`Eff_SpawnEntity` 缺按产线源模板泛型复制，且缺进门回收交互） |

### 3.4 特种作战、心控、寄生、时间抹除与偷科技单位（14 项）

| ID | 阵营 | 类 | TL | 原版费 / 血 / 甲 / 速·ROT / 限 | 原版武器与核心机制 | `sidebar.ini` 禁用备注 & 当前卡点 |
| --- | --- | --- | -: | --- | --- | --- |
| `YURI` | 尤 | 步 | 10 | 800 / 100 / None / 4·— | `MindControl`（单控 1）+ `PsiWave`（部署震波杀步兵） | `Mind control unavailable`（缺 1:N 控制权自动顶替追踪、心灵连线与 AI 反制） |
| `YURIPR` | 尤 | 步 | 10 | 1500 / 150 / Flak / 6·— / 1 | `SuperMindControl`（可心控建筑与跨界单位）+ 强化震波 | 同上，外加建筑心控与免疫表体系未完善 |
| `YAPSYT` | 尤 | 建 | 7 | 1500 / 455 / Steel / — / 1×1（占） | `MultipleMindControlTower`（同时最多心控 3 目标） | 同上（[validation.rs](../../crates/engine-sim/src/abilities/production/validation.rs#L130) 限 `DataLink` 仅能跟 `ProduceEntity` 同用，无法接多槽被动控制链） |
| `MIND` | 尤 | 车 | 2 | 1750 / 500 / Heavy / 4·5 | `MultipleMindControlTank`（3 槽稳控，超载逐帧掉血自伤） | 同上，外加过载计数器与连线视效 |
| `CAOS` | 尤 | 车 | 4 | 1000 / 130 / Light / 8·40 | `ChaosAttack`（毒气致范围单位狂暴互相残杀） | `Area confusion unavailable`（缺“不改变所有者却使敌我通吃打友军”的 `Berserk` 索敌过滤态） |
| `TELE` | 尤 | 车 | 2 | 1000 / 150 / Light / 5·5 | `MagneticBeam` / `MagneShake`（远程吸起敌车拖移摔伤、拆建筑） | `Magnetic lift unavailable`（底层仅有瞬时冲量，无持续光束抓举悬浮拖移与落地地形伤害） |
| `IVAN` | 苏 | 步 | 5 | 600 / 125 / None / 4·— | `IvanBomber`（给任意单位/建筑挂倒计时炸弹 `BOMBCURS`） | `Timed charges unavailable`（[preflight.rs](../../crates/engine-sim/src/world/topology/preflight.rs#L260) 拒绝在宿主移动 `in_transit` 时 `AttachEntity`） |
| `DRON` | 苏 | 车 | 4 | 500 / 100 / Special1 / 10·40 | `DroneJump`（钻入载具持续撕碎、宿主死后弹出、仅修厂剔除） | `Parasitic entry unavailable`（`Attach` 拒移动宿主且宿主死 `despawn_topology_children` 会销毁钻入子体；`Enter` 会冻结子体无法咬宿主） |
| `V3` | 苏 | 车 | 3 | 800 / 150 / Light / 4·5 | `V3Launcher`（射出独立可击落 `V3ROCKET` 弹体 + 重装读条） | `Linked missile control unavailable`（缺空中独立可打击飞弹重装闭环与高抛弹体追踪表现） |
| `CLEG` | 盟 | 步 | 10 | 1500 / 125 / None / 5·— | `NeutronRifle`（时间定身抹除）+ 超时空瞬移后硬直 | `Temporal removal unavailable`（虽有 `Mode=Teleport`，但完全缺少“全冻结+免疫他伤+抹除读条归零静默移除”的 `Temporal` 状态机） |
| `SPY` | 盟 | 步 | 5 | 1000 / 100 / Flak / 4·— | `MakeupKit`（敌方单位伪装 + 渗透敌厂 6 分支：偷钱/断电/停超武/出厂升星/开图/偷科技） | `Infiltration unavailable`（偷钱/断电原语已有，**外观伪装绘制、不被自动开火的假身份及全套渗透分支**未接） |
| `CCOMAND` | 盟 | 步 | 9 | 2000 / 100 / None / 5·— | `ChronoMP5` + `FakeC4`（间谍渗透盟军实验室解锁：瞬移+MP5+C4） | `Stolen technology unavailable`（依赖间谍偷科技分支 + C4 爆破） |
| `CIVAN` | 苏 | 步 | 9 | 1750 / 100 / None / 6·— | `IvanBomber`（间谍渗透苏联实验室解锁：瞬移+伊文炸弹） | `Stolen technology unavailable`（依赖间谍偷科技分支 + `IVAN` 炸弹） |
| `PTROOP` | 尤 | 步 | 9 | 1000 / 100 / None / 5·— | `MindControl`（间谍渗透尤里实验室解锁：基础心控） | `Stolen technology unavailable`（依赖间谍偷科技分支 + `MindControl`） |

---

<a id="neutral-and-forms"></a>

## 四、中立科技建筑、地图预置对象与 24 条附属/派生形态

### 4.1 中立科技与地图构筑物现状

| 对象 ID | 来源 / 角色 | 当前接入现状 |
| --- | --- | --- |
| **`CAOILD`** | 科技油井（中立地图构筑物） | **已完整接入**：[economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L104-L113) 与 [skirmish.ini](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini#L63-L64)，首占 +1000、每 100 帧 +20、带抽油机与占领旗图层、专属死亡事件 |
| `MapNAPSIS` / `NAPSYB` | 地图预置心灵信标与增幅器 | **地图预置可用**：[buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L306-L321) 与 [skirmish.ini](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini#L129-L133)，供电雷达/环境音与展示圈 |
| `TREE01..36`、路灯、路牌、交通灯、电杆、墓碑和扬声器 | 60 种单格地形 | **地图预置**。独占、可毁，不因受击自动起火。战区可用性见[素材表](m9-map-art.csv) |
| `TIBTRE01..03` | 3 种矿柱 | **地图预置**。周期触发，邻格为空才产矿 |
| `MapGAWALL` 等 8 种墙及 `MapCRATE`、`MapWCRATE` | 实体覆盖物 | **地图预置**。四向连接和损伤分段，非排他工具箱只结算基础资金。详见[M9-2](m9-plan.md#m9-2) |
| **`CAPOWR`** | 秘密发电厂（+200 电力） | **未接入开局包**：原语完全齐全，同 `GAPOWR` 加 `Capturable` 即可接 |
| **`CAHOSP` / `CATHOSP`** | 科技医院（占领使己方步兵持续自动回血） | **未接入开局包**：可用 `Cond_OwnerHasEntityWithTag` + 步兵周期回血 `Status` 纯 INI 接入 |
| **`CAMACH`** | 科技机械商店（占领使己方载具持续自动回血） | **未接入开局包**：同 `CAHOSP` 挂载到载具即可纯 INI 接入 |
| **`CAOUTP`** | 科技前哨站（防空武器 + 周围修车） | **未接入开局包**：防空与区域自愈原语已有，专用修理坪入坪进出交互同 `GADEPT` |
| **`CAAIRP`** | 科技机场（占领提供地图空降增援） | **未接入开局包**：涉及空降飞越投伞兵表现及超武主动按钮交互（归 M10） |
| **`CASLAB`** | 秘密实验室（局前分配或占领随机赠送一项隐藏单位科技） | **未接入开局包**：需随机授技与偷科技条件池（归 M10-11） |
| **`CABHUT`** | 桥头维修小屋（工程师进驻修复相邻断桥） | **未接入**：需 M9-3 桥梁与桥面投影通断支持 |

<a id="derived-forms"></a>

### 4.2 附属对象与派生形态对照（共 24 条，见 [m8-forms.csv](m8-forms.csv)）

| 宿主 (`Kind ID`) | 关系 (`Relation`) | 衍生对象 / 形态 (`Reference`) | 类型 | 当前包接入状态 | 说明 |
| --- | --- | --- | --- | --- | --- |
| `Building GAREFN` | `FreeUnit` | `CMIN` | 载具 | **已接入** | 矿厂落成触发 `FreeCMIN` |
| `Building NAREFN` | `FreeUnit` | `HARV` | 载具 | **已接入** | 矿厂落成触发 `FreeHARV` |
| `Building YAREFN` | `UndeploysInto` | `SMIN` | 载具 | **已接入** | `PackHub` 打包切换回移动车，保留奴隶关联 |
| `Building YAREFN` | `Enslaves` | `SLAV` | 步兵 | **已接入** | `StaffHub` 维持最多 5 名矿奴，采矿交货回所属矿厂 |
| `Vehicle AMCV` | `DeploysInto` | `GACNST` | 建筑 | **已接入** | `Deploy` 变身为 4×4 建造厂（可 `RepackAllied`） |
| `Vehicle SMCV` | `DeploysInto` | `NACNST` | 建筑 | **已接入** | `DeploySoviet` 变身为 4×4 建造厂（可 `RepackSoviet`） |
| `Vehicle PCV` | `DeploysInto` | `YACNST` | 建筑 | **已接入** | `DeployYard` 变身为 4×4 建造厂（可 `RepackYard`） |
| `Vehicle SMIN` | `DeploysInto` | `YAREFN` | 建筑 | **已接入** | `UnpackHub` / 抵矿触发展开为矿厂 |
| `Vehicle SMIN` | `Enslaves` | `SLAV` | 步兵 | **已接入** | `SMIN` 与 `YAREFN` 共用奴隶关联 (`FollowTransform`) |
| `Infantry E1` (`GI`) | `DeployFire` | `GI`（包内 `GI_Deployed`） | 模式 | **已接入** | `GIDeploy`/`GIUndeploy` 沙袋形态，继承 `CombatXP` |
| `Infantry GGI` | `DeployFire` | `GGI`（包内 `GGI_Deployed`） | 模式 | **已接入** | `GGIDeploy`/`GGIUndeploy` 防空飞弹炮台，继承 `CombatXP` |
| `Vehicle CMIN` | `UnloadingClass` | `CMON` | 载具 | **已接入（表现层切换）** | 卸矿阶段替换车身 `CMON` |
| `Vehicle HARV` | `UnloadingClass` | `HORV` | 载具 | **已接入（表现层切换）** | 卸矿阶段替换车身 `HORV` |
| `Infantry DESO` | `DeployFire` | `DESO` | 模式 | **未接** | 缺部署放持续 `TileEffect` 辐射池切换 |
| `Infantry YURI` | `DeployFire` | `YURI` | 模式 | **未接** | `YURI` 尚未开放（缺部署 `PsiWave`） |
| `Infantry YURIPR` | `DeployFire` | `YURIPR` | 模式 | **未接** | `YURIPR` 尚未开放（缺部署强化 `SuperPsiWave`） |
| `Vehicle CAOS` | `DeployFire` | `CAOS` | 模式 | **未接** | `CAOS` 尚未开放（部署喷放混乱毒气） |
| `Vehicle SCHP` | `UnloadingClass` / `DeployFire` | `SCHD` / `SCHP` | 载具 / 模式 | **未接** | 着陆部署 160mm 重炮形态与折叠图像 |
| `Vehicle CARRIER` | `Spawns` | `HORNET` | 飞机 | **未接** | 母舰未开放，缺移动平台 3 子机循环起降返航 |
| `Vehicle DEST` | `Spawns` | `ASW` | 飞机 | **未接** | 驱逐舰未开放，缺反潜机投放与返航 |
| `Vehicle V3` | `Spawns` | `V3ROCKET` | 飞机 | **未接** | V3 未开放，缺可击落独立火箭弹体与再装填 |
| `Vehicle DRED` | `Spawns` | `DMISL` | 飞机 | **未接** | 无畏舰未开放，缺双联高爆导弹实体齐射与重装 |
| `Vehicle BSUB` | `Spawns` | `CMISL` | 飞机 | **未接** | 雷鸣潜艇未开放，缺潜射巡航弹实体 |

---

<a id="readiness"></a>

## 五、按引擎原语就绪度重分类（可直接接 INI vs 缺口定位）

| 就绪度分层 | 涉及兵种 / 能力 | 引擎内已有关键原语证据 | 实际剩余工程动作 |
| --- | --- | --- | --- |
| **一档：底层原语基本齐全，可直接用纯 INI 接线** | `NANRCT` 爆炸、`YAPOWR` 步兵增电、`YAGRND` 回收返钱、`DESO` 辐射池、`VIRUS`/`DTRUCK` 毒云污染、`YTNK`/`YAGGUN` 阶梯加速、`APOC`/`TANY`/`BORIS`/`ZEP` 常驻自愈、`SCHP` 着陆部署炮台、`TANY`/`GHOST` C4、`ADOG`/`DOG`/`YADOG`/`YDOG` 反隐（不含破伪装）、`CAPOWR`/`CAHOSP`/`CAMACH` 中立建筑、`GAOREP` 分支提成近似 | `YRFinale`（[field.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/field.ini#L158-L170)）、`TileEffect`（[tile_effects.rs](../../crates/engine-sim/src/world/tile_effects.rs#L1-L60)）、`OnEnterContainer`（[ownership_topology.rs](../../crates/engine-sim/tests/topology_and_objects/ownership_topology.rs#L288-L322)）、`Eff_TransferCounterScaled`（[ops.rs](../../crates/engine-schema/src/rule_compiler/ops.rs#L344-L365)）、`AttackSpeed` 缩放冷却（[operations.rs](../../crates/engine-sim/src/combat/weapons/operations.rs#L399-L407)）、`LandToGrid`（[landing.rs](../../crates/engine-sim/src/motion/airborne/landing.rs#L64)）、`HiddenTag`/`DetectorArea` | 主要是在 `skirmish-pack/rules/` 和 `visuals*.ini` 里补规则、过滤器、动画及音效绑定（其中 `SCHP` 缺变形过渡图、`SREF` 若顺手配分支光束则欠多岔线视效） |
| **二档：已有核心仿真原语，但卡在 1–2 个内核/HUD 缺口** | 心控（`YURI`/`YURIPR`/`MIND`/`YAPSYT`）、附着与寄生（`IVAN`/`CIVAN`/`DRON`）、超武与空投（`NAMISL`/`NAIRON`/`GACSPH`/`GAWEAT`/`YAGNTC`/`YAPPET`/`AMRADR`/`GASPYSAT`/`BORIS`/`GATECH`/`NATECH` 护盾）、`SREF` 分束视觉、`FV` 多变体切换、`SPY`/`MGTK`/偷科技（`CCOMAND`/`CIVAN`/`PTROOP`）、`CAOS`、`NAINDP`、`NACLON`、`GADEPT`/`NADEPT` 修坪、`V3`/`CARRIER`/`DRED` | 已有 `RecordOwner`/`TransferOwner`/`RestoreOwner`、`AttachEntity`、`Relocate`、`OnPreTakeDamage`+`SetDamage(0)`、`TransformEntity`、`QueueManager`+`ChargeTime`+`CastSteps` | 分别卡在：`DataLink` 绑定 `ProduceEntity`（[validation.rs](../../crates/engine-sim/src/abilities/production/validation.rs#L130-L134)）、`AttachEntity` 禁止移动宿主 `in_transit`（[preflight.rs](../../crates/engine-sim/src/world/topology/preflight.rs#L260)）与宿主死毁子体（[commit.rs](../../crates/engine-sim/src/world/topology/commit.rs#L233-L253)）、`MAX_RADIUS=64`（[fog.rs](../../crates/engine-sim/src/world/fog.rs#L12)）、`Eff_EnqueueAbility` 拒手动目标（[queue_target_admission.rs](../../crates/engine-sim/tests/queue_target_admission.rs#L37-L74)）、缺 `BuildCost` 修饰器 / 伪装视觉 / 狂暴不改主索敌 / HUD 超武倒计时及已就绪选点流（[ui-yr-classic.ini](../../crates/engine-client/src/window/hud/ui-yr-classic.ini) / [grid.rs](../../crates/engine-client/src/sidebar/layout/grid.rs#L378-L398) / [canvas_cast.rs](../../crates/engine-client/src/window/canvas_cast.rs#L29-L33)） |
| **三档：底层大系统或运动器缺失，须等 M9 / M10 建设** | 全套海军（3 船厂 + 12 舰 + `GHOST`/`TANY`/`ROBO` 水上实战）、真 `Hover` 与真 7 态 `Jumpjet`、`OpenTopped` 舱内开火（`BFRT`/`NABNKR`/`NATBNK`/中立驻军）、`CLEG` 时间抹除（`Temporal`）、`TELE` 磁力悬浮牵引与摔伤、`CABHUT` 断桥修复与隧道、多厂 `0.8` 累乘 / 负限额 / 200 份仓储经济、`CASLAB`/`CAAIRP` | 目前地形校验虽允许 `Surfaces=Water` 与 `Ground|Water`，`ProductionLimit` 已支持正限额（[quota.rs](../../crates/engine-sim/src/abilities/production/quota.rs#L72-L76)） | 需先在引擎与地图层补齐：海域建造出口与水下潜航/声呐/缠绕、`Hover`/`Jumpjet` 物理、`Container` 舱内开火权限（当前在 [commit.rs](../../crates/engine-sim/src/world/topology/commit.rs#L329-L330) 被显式挂起）、`Temporal` 状态机、`MagneBeam` 持续牵引及 `wall_or_bridge` 桥面投影 |
