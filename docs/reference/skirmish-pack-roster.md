# YR 1.001 兵种、建筑与能力接入全景文档（当前基线）

> **范围** · 原版 1–10 级科技共 125 项，另列实战包扩展 HIND。状态以编译后的实际生产技能和侧栏动作为准。基础可用只表示有独立用途，逐项缺口见下表。
>
> **真相来源**：静态原版参数核对自 [原版登记表](m8-roster.csv)、[逐项开放矩阵](m8-access.csv) 与 [附属与派生形态表](m8-forms.csv)；实战接入以 [遭遇战规则包](../../crates/engine-client/scenarios/skirmish-pack/rules.ini)、[侧栏配置](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini) 与引擎源码为准（不含任何本机绝对路径）。
>
> **维护入口** · [目录与配置职责](../../crates/engine-client/scenarios/skirmish-pack/README.md)。`pack_layout` 检查清单覆盖、生产宿主、只读预览和开放矩阵总计。

[文档目录](../README.md) · [阵营总览](#summary) · [已开放](#playable-roster) · [待开放](#locked-roster) · [地图与附属对象](#neutral-and-forms) · [差异总表](vera-base-differences.md)

---

<a id="summary"></a>

## 一、阵营与品类总览

### 1.1 实战包名录（125 项原版科技与 1 项扩展）

| 阵营（`Side`） | 品类 | 基础可用 | 前置可用 | 待开放（`Locked*` 只读预览） | 小计 |
| --- | --- | ---: | ---: | ---: | ---: |
| **盟军**（`0..=4`） | 建筑 | 16 | 2 | 2 | 20 |
| | 步兵 | 8 | 0 | 3 | 11 |
| | 载具与舰船 | 14 | 0 | 1 | 15 |
| | 飞机 | 2 | 0 | 0 | 2 |
| | **盟军小计** | **40** | **2** | **6** | **48** |
| **苏联**（`5..=8`） | 建筑 | 14 | 2 | 1 | 17 |
| | 步兵 | 9 | 0 | 1 | 10 |
| | 载具与舰船 | 15 | 0 | 2 | 17 |
| | **苏联小计** | **38** | **2** | **4** | **44** |
| **尤里**（`9`） | 建筑 | 12 | 2 | 1 | 15 |
| | 步兵 | 8 | 0 | 1 | 9 |
| | 载具与舰船 | 8 | 0 | 2 | 10 |
| | **尤里小计** | **28** | **2** | **4** | **34** |
| **全表总计** | **52 建筑 / 30 步兵 / 42 载具与舰船 / 2 飞机** | **106** | **6** | **14** | **126** |

### 1.2 附属形态、中立建筑与国家开局规则

- **生产声明与预览口径**：`112` 项已挂载生产按钮（`106` 基础可用 + `6` 前置可用）；`14` 项为 `Locked*` 只读预览卡（`OpenDesigns` 仅在 `Side=10` 测试方全量显示卡片，常规对局按前置显隐，不可扣款制造）。
- [24 条附属与派生关系](#derived-forms)单独登记，包括部署形态、矿工、服务子机与分段弹体。同一实体的状态切换不额外计算生产入口。
- [地图预置设施](#neutral-and-forms)包括科技油井、桥头维修屋、雷达与信标。官方图上的[驻军建筑](m10-2-garrisons.csv)按地图核对。
- **十国开局与分流**（见 [skirmish.ini](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini#L5-L45)）：
  - `0..=4`（盟军：`AMCV` + `GTNK,GI`）：`Side=0` 美国独占 `AMRADR`；`Side=1` 韩国独占 `BEAG`、`Side=0,2,3,4` 建造 `ORCA`；`Side=2` 法国独占 `GTGCAN`；`Side=3` 德国独占 `TNKD`；`Side=4` 英国独占 `SNIPE`。
  - `5..=8`（苏联：`SMCV` + `HTNK,E2`）：`Side=5` 利比亚独占 `DTRUCK`；`Side=6` 伊拉克独占 `DESO`；`Side=7` 古巴独占 `TERROR`；`Side=8` 苏俄独占 `TTNK`。
  - `9`（尤里：`PCV` + `LTNK,INIT`）：在占领盟军/苏军兵营时分别开放训练 `YADOG` / `YDOG`，三国工程师按各自 `AlliedNation`/`SovietNation`/`YuriNation` 门控在对应兵营独立招募。
  - `10`（全预览测试侧 `OpenDesigns`）：开局带 `AMCV,SMCV,PCV` 与基础六兵种，用于开放检查全部 `Locked*` 预览卡片。

---

<a id="playable-roster"></a>

## 二、已开放接入清单（112 项，含 6 项科技前置）

> 下表数值取自 [m8-roster.csv](m8-roster.csv) 与实战包 INI：`工时` 为 15 TPS 完整逻辑帧（`Train.*`/`Build.*`/`ServiceTrain.*`，车厂另有 `YRBay()` 39 帧放行开门周期）；`速度·ROT` 中 `—` 表示原版步兵/固定建筑未配转向或移速；`限` 为在场+在建正限额（`ProductionLimit`）。

<a id="allies-live"></a>

### 2.1 盟军已开放条目（36 项，含 16 建筑、8 步兵、10 载具、2 空军）

| ID (别名) | 类 | TL | 费 / 帧 | 血 / 甲 / 视 / 速·ROT / 电 / 占 | 前置与国家 | 状态与已接能力 | 未接特性 / 缺口说明 | 规则入口 |
| --- | --- | -: | ---: | --- | --- | --- | --- | --- |
| `GAPOWR` | 建 | 1 | 800 / 486 | 750 / Wood / 4 / — / +200 / 2×2 | `GACNST` | **基础可用**：供电（随受损下降）、维修与变卖 | 活动层 `Shadow=yes` 已随 `YRBuildingLayer` 预设补齐（`92d9fc8d`） | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L105) |
| `GAREFN` | 建 | 1 | 2000 / 1242 | 1000 / Wood / 6 / — / -50 / 4×3 | `POWER`、`GACNST` | **基础可用**：附赠 `CMIN`、传送/泊位交矿结算 | 无 200 份仓储容量与 L1–L4 动态满仓灯 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L122) |
| `GAPILE` | 建 | 2 | 500 / 270 | 500 / Steel / 5 / — / -10 / 3×2 | `POWER`、`GACNST` | **基础可用**：训练步兵、集结点与低电减速 | `CCOMAND`/`CLEG`/`SPY` 尚未开放 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L140) |
| `GAWEAP` | 建 | 2 | 2000 / 1242 | 1000 / Wood / 4 / — / -25 / 5×3 | `PROC`、`GAPILE`、`GACNST` | **基础可用**：`YRBay` 39 帧开门、空中/地面双门、易主交接 | 多厂 `0.8` 累乘待补 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L174) |
| `GAAIRC` | 建 | 3 | 1000 / 594 | 600 / Steel / 5 / — / -50 / 3×2 | `GAREFN`、`GACNST`；非美国 | **基础可用**：供电开启雷达 + 4 个在图机位预约与补弹 | — | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L208) |
| `AMRADR` | 建 | 3 | 1000 / 594 | 600 / Steel / 5 / — / -50 / 3×2 | `GAREFN`、`GACNST`；美国独占 | **基础可用**：同 `GAAIRC` 雷达与 4 机位 | 缺美国免费伞兵超武（`PDPLANE` / HUD 超武倒计时） | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L218) |
| `GADEPT` | 建 | 6 | 800 / 486 | 1200 / Wood / 5 / — / -25 / 3×3 | `GAWEAP`、`GACNST` | **前置可用**：`AMCV` 重造前置；可维修、出售、占领 | **车辆开上停机坪修理与扣费**尚未接线 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L327) |
| `GACSPH` | 建 | 10 | 2500 / 1566 | 750 / Concrete / 5 / — / -200 / 4×3 | `GACNST`、`GATECH`、房间开启 | **基础可用**，限 1 座，6300 帧充能，两次选点，按确认时的九格成员分别落位 | 现场联动及完整演出待验 | [rules/grid.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini) |
| `GAWEAT` | 建 | 10 | 5000 / 3132 | 1000 / Concrete / 5 / — / -200 / 3×3 | GATECH | **基础可用**，250 帧预告，中心与散布落雷，干扰非盟军雷达 | 天色与同步待验 | [规则](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini) |
| `GATECH` | 建 | 8 | 2000 / 1242 | 500 / Wood / 6 / — / -100 / 3×2 | `GAWEAP`、`RADAR`、`GACNST` | **前置可用**：解锁高阶兵种与设施；可被占领 | 原版伴生力场护盾（`ForceShield`）等超武待 M10 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L289) |
| `GAROBO` | 建 | 10 | 600 / 378 | 600 / Wood / 6 / — / -100 / 2×2 | `GAWEAP`、`GACNST` | **基础可用**：解锁与驱动 `ROBO` 供电在线 | — | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L53) |
| `GAWALL` | 建 | 1 | 100 / 162 | 300 / Concrete / 1 / — / 0 / 1×1 | `GAPILE` | **基础可用**：阻挡通行、防御队列建造、出售 | 四向连接，三段损伤 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L256) |
| `GAPILL` | 建 | 1 | 500 / 270 | 400 / Steel / 7 / —·10 / 0 / 1×1 | `BARRACKS`、`GACNST` | **基础可用**：`Vulcan2`（50 伤/5.5 格/26 帧），无电仍开火 | — | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L237) |
| `NASAM` | 建 | 4 | 1000 / 594 | 900 / Steel / 10 / —·8 / -50 / 1×1 | `BARRACKS`、`GACNST` | **基础可用**：对空追踪导弹 `RedEye2`（75 伤/12 格）、带 `Aim.*` 与供电检查 | 停电 `POWEROFF` 标等客户端表现细节 | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L4) |
| `ATESLA` | 建 | 6 | 1500 / 918 | 600 / Steel / 8 / — / -75 / 1×1 | `POWER`、`RADAR`、`GACNST` | **基础可用**：28 帧蓄能光棱炮（基础 120 伤），`Relay.*` 最多 8 座友塔协作每座 +180 伤 | 友塔对主塔充能连线光束与高阶光线表现归 M10/E 批 | [rules/defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini#L55) |
| `GTGCAN` | 建 | 7 | 2000 / 1242 | 900 / Steel / 10 / —·1 / -100 / 2×2 | `RADAR`、`GACNST`；法国独占 | **基础可用**：法国巨炮（3–15 格盲区过滤、150 溅射抛物弹）、带 `Aim.TurnRate=1` | — | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L29) |
| `GAGAP` | 建 | 7 | 1000 / 594 | 600 / Wood / 5 / — / -100 / 1×1 | `GATECH`、`GACNST` | **基础可用**：落位通电后按 120 帧周期对敌 `Eff_ShroudArea(10)` 重盖探索；带提示圈 | 对已入雾单位与建筑的高阶持续遮蔽联动待 M10 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L300) |
| `E1` (`GI`) | 步 | 1 | 200 / 108 | 125 / None / 5 / 4 / — | `GAPILE` | **基础可用**：部署切换 `GI_Deployed`（继承 `CombatXP`）、未部署带 `YRCrawl` 伏地 | `C` 键欢呼动作已测框架，部分表现细节另验 | [rules/combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L94) |
| `ENGINEER` | 步 | 1 | 500 / 270 | 75 / None / 4 / 4 / — | `Barracks`；盟军 5 国 | **基础可用**：占领敌方/中立设施、瞬间修满友方建筑、`YRCrawl`、`YRPassenger` | 可修桥，拆弹待接 | [rules/economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L94) |
| `ADOG` | 步 | 2 | 200 / 108 | 100 / None / 9 / 8 / — | `Barracks`；盟军 5 国 | **基础可用**：反步兵秒杀近战（30 伤 `ParasiteDog`） | **缺伪装探测（`SPY`/`MGTK`）**，且当前未配 `DetectorArea` | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L81) |
| `GGI` | 步 | 2 | 400 / 216 | 100 / None / 6 / 3 / — | `GAPILE` | **基础可用**：可部署 `GGI_Deployed` 对地对空反装甲飞弹（保留经验）、常态带 `YRCrawl` | — | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L129) |
| `JUMPJET` | 步 | 3 | 600 / 378 | 125 / None / 8 / 9 / — | `GAPILE`、`RADAR` | **基础可用**：空中飞行、地空机炮（25 伤 / 5 格 / `AirTarget`） | 当前用 `Mode=Flight`+`HoverClamp`，**缺 7 态 `Jumpjet` 垂直起降/悬停** | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L158) |
| `SNIPE` | 步 | 1 | 600 / 378 | 125 / None / 8 / 4 / — | `GAPILE`、`RADAR`；英国独占 | **基础可用**：14 格反步兵狙击（125 伤）、`YRCrawl`、已接 `CovertFire`（开火不破己雾） | 命中激光/特定狙击动画微调 | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L207) |
| `GHOST` | 步 | 9 | 1000 / 594 | 125 / Flak / 8 / 5 / — | `GAPILE`、`RADAR` | **基础可用**：MP5 远距秒步兵（125 伤 / 6 格）、`YRCrawl` | **未接 C4 炸建筑；已接 Swim 水面游泳** | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L185) |
| `TANY` | 步 | 9 | 1500 / 918 | 200 / Flak / 8 / 6 / —（限 1） | `GAPILE`、`GATECH` | **基础可用**：双枪秒步兵、`ProductionLimit=1`、`YRCrawl` | **未接 C4 炸建筑/炸载具与非老兵常驻自愈；已接 Swim 水面游泳** | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L234) |
| `CMIN` | 车 | 1 | 1400 / 864 | 1000 / Medium / 4 / 4·5 / — | `GAWEAP`、`PROC` | **基础可用**：混仓 20 份采集、50 格内 `Teleport` 传回矿厂卸矿、`VehicleDamagedSpeed` | [靠泊与手测范围](../milestones/m9-plan.md#m9-4) | [rules/economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L23) |
| `MTNK` (`GTNK`) | 车 | 2 | 700 / 648 | 300 / Heavy / 8 / 7·5 / — | `GAWEAP` | **基础可用**：105mm 抛射主炮、碾压给分、`Turret.ROT=5`（`Aim.*`）与炮管后坐 | — | [rules/combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L129) |
| `TNKD` | 车 | 2 | 900 / 540 | 400 / Heavy / 8 / 5·5 / — | `GAWEAP`、`RADAR`；德国独占 | **基础可用**：`SABOT` 高穿甲直击对装甲 100% 伤害（`UltraAP`） | — | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L262) |
| `ROBO` | 车 | 2 | 600 / 486 | 180 / Heavy / 6 / 10·5 / — | `GAWEAP`、`GAROBO` | **基础可用**：依赖己方 `GAROBO` 且满电方能移动/开火（断电瘫痪 `CarrierLost`）、带 `Turret.ROT=5` | 已接 `HoverWheels` 水陆通行（Hover 地表倍率）、入水水花及水面航迹。失电按真实支撑面判断沉没 | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L399) |
| `FV` | 车 | 3 | 600 / 378 | 200 / Light / 8 / 10·5 / — | `GAWEAP` | **基础可用**：一人舱，空车使用 `HoverMissile`（对空 10 格/对地 6 格）、带 `Turret.ROT=5` | 四种炮塔及[逐槽边界](../milestones/m10-1-acceptance.md#crew) | [rules/combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L155) |
| `SHAD` | 车 | 7 | 1000 / 594 | 175 / Light / 7 / 14·5 / — | `GAWEAP` | **基础可用**：5 格人员运输（`Container.Capacity=5`）、空中机枪、`Flight` 飞行 | [两轮载客起降与地面卸载回归](../../crates/engine-client/tests/yr_core_equivalence/naval.rs)，无悬停空投 | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L375) |
| `SREF` | 车 | 8 | 1200 / 756 | 150 / Light / 8 / 4·5 / — | `GAWEAP`、`GATECH` | **基础可用**：10 格 100 伤单束激光直击、带 `Turret.ROT=5` | **未接命中后多路折射分束与二次分支激光视觉** | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L316) |
| `MGTK` | 车 | 9 | 1000 / 594 | 200 / Light / 9 / 7·5 / — | `GAWEAP`、`GATECH` | **基础可用**：100 伤高穿轻重甲直击、已接 `CovertFire`（开火不破雾） | **未接静止拟态伪装树木（`TREE*` 外皮与敌方自动豁免）** | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L286) |
| `BFRT` | 车 | 10 | 2000 / 1242 | 600 / Heavy / 6 / 4·5 / — | `GAWEAP`、`GATECH` | **基础可用**：重装甲碾压（现仅步兵）、机枪、`Container.Capacity=5` 开放载位（`FireFromHost`、五孔轮射、射程 +2、伤害 ×1.2） | 重装甲碾压坦克标签细化与 F2 手测待收口 | [rules/allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini#L341) |
| `AMCV` | 车 | 10 | 3000 / 1890 | 1000 / Heavy / 6 / 4·5 / — | `GAWEAP`、`GADEPT` | **基础可用**：部署变为 `GACNST` / 收起变回 `AMCV`、需修理厂重造 | — | [rules/yards.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yards.ini#L3) |
| `ORCA` | 空 | 3 | 1200 / 756 | 150 / Light / 8 / 14·3 / — | `RADAR`；韩国外盟军 | **基础可用**：四机位预约起飞、攻击出击、返回降落与补弹（1 弹） | 飞机转向滚转与受击坠毁螺旋表现待后续完善 | [rules/air.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini#L79) |
| `BEAG` | 空 | 3 | 1200 / 756 | 200 / Light / 8 / 14·3 / — | `RADAR`；韩国独占 | **基础可用**：同 `ORCA` 出击补弹，高血高伤 | 同 `ORCA` | [rules/air.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini#L121) |

<a id="soviet-live"></a>

### 2.2 苏联已开放条目（34 项，含 14 建筑、9 步兵、11 载具）

| ID | 类 | TL | 费 / 帧 | 血 / 甲 / 视 / 速·ROT / 电 / 占 | 前置与国家 | 状态与已接能力 | 未接特性 / 缺口说明 | 规则入口 |
| --- | --- | -: | ---: | --- | --- | --- | --- | --- |
| `NAPOWR` | 建 | 1 | 600 / 378 | 750 / Wood / 4 / — / +150 / 3×2 | `NACNST` | **基础可用**：供电、维修与变卖 | 活动层 `Shadow=yes` 已随 `YRBuildingLayer` 预设补齐（`92d9fc8d`） | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L114) |
| `NAREFN` | 建 | 1 | 2000 / 1242 | 1000 / Wood / 6 / — / -50 / 4×3 | `POWER`、`NACNST` | **基础可用**：附赠 `HARV`、地面倒车进泊位卸矿 | 200 份仓储经济与 L1–L4 动态满仓灯 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L131) |
| `NAHAND` | 建 | 2 | 500 / 270 | 500 / Steel / 6 / — / -10 / 2×2 | `POWER`、`NACNST` | **基础可用**：训练苏联/尤里借场步兵 | `IVAN` 已接入，`CIVAN` 尚未开放 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L157) |
| `NAWEAP` | 建 | 2 | 2000 / 1242 | 1000 / Wood / 4 / — / -25 / 5×3 | `PROC`、`NAHAND`、`NACNST` | **基础可用**：`YRBay` 39 帧开门、空中/地面双门、易主交接 | 多厂 `0.8` 累乘待补 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L191) |
| `NARADR` | 建 | 3 | 1000 / 594 | 1000 / Wood / 10 / — / -50 / 2×2 | `NAREFN`、`NACNST` | **基础可用**：供电开小地图雷达、支持雷达报警与占领 | — | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L228) |
| `NADEPT` | 建 | 6 | 800 / 486 | 1200 / Wood / 5 / — / -20 / 4×3 | `NAWEAP`、`NACNST` | **前置可用**：`SMCV` 重造前置；可修可卖可占领 | **车辆开上停机坪修理与扣费**尚未接线 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L339) |
| `NAIRON` | 建 | 10 | 2500 / 1566 | 750 / Concrete / 4 / — / -200 / 3×3 | `NACNST`、`NATECH`、房间开启 | **基础可用**，限 1 座，4500 帧充能，九格地面作用，保护 750 帧 | 心控交互与完整演出待验 | [rules/grid.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini) |
| `NAMISL` | 建 | 10 | 5000 / 3132 | 1000 / Concrete / 4 / — / -200 / 3×3 | NATECH | **基础可用**，发射井实弹投射与辐射 | 选中发射井后发射 | [规则](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini) |
| `NATECH` | 建 | 7 | 2000 / 1242 | 500 / Wood / 6 / — / -100 / 3×3 | `NAWEAP`、`RADAR`、`NACNST` | **前置可用**：高级苏联单位与核电站前置；可占领 | 无原版伴生力场护盾等超武 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L351) |
| `NANRCT` | 建 | 9 | 1000 / 594 | 1000 / Concrete / 5 / — / +2000 / 4×4 | `HasSovietLab` | **基础可用**。供电 2000，随受损下降。战损按足迹中心爆炸并留 500/10 的场，出售安全撤电 | 不触发全局超武天色 | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L362) |
| `NAWALL` | 建 | 1 | 100 / 162 | 300 / Concrete / 1 / — / 0 / 1×1 | `NAHAND` | **基础可用**：阻挡、建造、出售 | 同 `GAWALL` | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L260) |
| `NABNKR` | 建 | 1 | 500 / 270 | 600 / Steel / 6 / — / 0 / 2×2 | `NACNST` | **基础可用**，可驻 5 名步兵，轮射，射程加 1 | 仅允许单体尺寸 1 | [rules/garrisons.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini#L39-L67) |
| `NALASR` | 建 | 1 | 500 / 270 | 400 / Steel / 7 / —·10 / 0 / 1×1 | `BARRACKS`、`NACNST` | **基础可用**：`Vulcan`（50 伤/5.5 格/26 帧），无电停火（依原版 `Powered=yes`）与 `Aim.*` | — | [rules/buildings.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini#L246) |
| `NAFLAK` | 建 | 4 | 1000 / 594 | 900 / Steel / 5 / —·8 / -50 / 1×1 | `BARRACKS`、`NACNST` | **基础可用**：对空高炮弹片溅射（40→衰变/12 格）、带 `Aim.*` 与供电校验 | — | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L4) |
| `TESLA` | 建 | 5 | 1500 / 918 | 600 / Steel / 8 / — / -75 / 1×1 | `POWER`、`RADAR`、`NACNST` | **基础可用**：28 帧蓄能；有电受 1 名 `SHK` 充能增至 300 伤与 8 格射程；断电受 2/3 名 `SHK` 维持/强化（`Relay.Shape=Square`） | 极精细连电弧视觉与音效细节待后续补强 | [rules/defenses.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini#L72) |
| `E2` | 步 | 1 | 100 / 54 | 125 / Flak / 5 / 4 / — | `NAHAND` | **基础可用**：动员兵常规射击、`YRCrawl` 伏地 | 同 `GI` | [rules/combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L117) |
| `SENGINEER` | 步 | 1 | 500 / 270 | 75 / None / 4 / 4 / — | `Barracks`；苏联 4 国 | **基础可用**：占领、修建筑、`YRCrawl`、`YRPassenger` | 可修桥，拆弹待接 | [rules/economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L98) |
| `FLAKT` | 步 | 1 | 300 / 162 | 100 / None / 5 / 4 / — | `NAHAND`、`NARADR` | **基础可用**：地（20 伤 5 格抛射）/ 空（20→衰变 8 格）双武器自动切换 | 原版不伏地 (`YRCrawl` 未挂，保持原意) | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L49) |
| `DOG` | 步 | 2 | 200 / 108 | 100 / None / 9 / 8 / — | `Barracks`；苏联 4 国 | **基础可用**：反步兵秒杀近战 | **缺伪装探测**（未配 `DetectorArea`） | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L28) |
| `SHK` | 步 | 5 | 500 / 270 | 130 / Plate / 6 / 4 / — | `NAHAND` | **基础可用**：电弧（50 伤/3 格）、可被碾压免疫需核、现已接给 1.5 格方形内 `TESLA` 充能、`YRCrawl` | — | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L71) |
| `TERROR` | 步 | 5 | 200 / 108 | 75 / Flak / 9 / 6 / — | `NAHAND`、`NARADR`；古巴独占 | **基础可用**：主动技能 `CommitAtContact` 贴近引爆与死亡自爆（225 伤 2 格溅射） | — | [rules/soviet/demolition-roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/demolition-roster.ini#L4) |
| `DESO` | 步 | 8 | 600 / 378 | 150 / Plate / 6 / 4 / — | `NAHAND`、`RADAR`；伊拉克独占 | **基础可用**。普通光束 125/6，精英 200/8，间隔 50。部署维持 500/10，收起保留军衔 | 按共享护甲、等级修正及场强结算 | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L91) |
| `BORIS` | 步 | 9 | 1500 / 918 | 200 / Flak / 9 / 5 / —（限 1） | `HasSovietLab` | **基础可用**：AKM 连射反步兵/轻甲、`ProductionLimit=1`（按原版 `Fearless` 未挂 `YRCrawl`） | **未接激光照射呼叫米格轰炸建筑与常驻非老兵自愈** | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L112) |
| `IVAN` | 步 | 5 | 600 / 378 | 125 / None / 6 / 4 | `NAHAND`、`NARADR` | **基础可用**，定时炸弹 450 帧 | 仅静态标记，拆弹和死亡爆炸未接 | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L272) |
| `V3` | 车 | 3 | 800 / 486 | 150 / Light / 7 / 4·5 | `NAWEAP`、`NARADR` | **基础可用**，200 伤害，射程 5–18 | 单槽待发 60 帧，离架后 400 帧补充，可拦截 | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L248) |
| `HARV` | 车 | 1 | 1400 / 864 | 1000 / Medium / 4 / 4·5 / — | `NAWEAP`、`PROC` | **基础可用**：混仓 40 份采矿、30 伤自卫机枪、带 `Turret.ROT=5`、老兵晋升 | [倒车入场](../milestones/m9-plan.md#m9-4) | [rules/economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L41) |
| `HTNK` | 车 | 2 | 900 / 702 | 400 / Heavy / 8 / 6·5 / — | `NAWEAP` | **基础可用**：120mm 主炮、`Turret.ROT=5`（`Aim.*`）与炮管后坐 | — | [rules/combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L142) |
| `HTK` | 车 | 3 | 500 / 270 | 180 / Heavy / 8 / 8·5 / — | `NAWEAP` | **基础可用**：地空双炮（抛射防空步坦）与 `Turret.ROT=5`、炮塔+炮管双层 | **未开 `Container.Capacity=5` 运兵能力** | [rules/combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L169) |
| `HIND` | 车 | −1（扩展） | 1000 / 594 | 300 / Light / 7 / 15·10 / — | `NAWEAP`；苏军 4 国 | **基础可用**：悬停机炮（35 伤 / 地空 / 6 格），内载 10 人、外吊 1 辆，嵌套射击受 `FireFromHost`/`NestedFire` 双层授权 | 双载组合、嵌套射击、独立放车/卸兵入口、拓扑约束与按钮配置已回归；F2 手测待收口 | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L258) |
| `APOC` | 车 | 7 | 1750 / 1080 | 800 / Heavy / 6 / 4·5 / — | `HasSovietLab` | **基础可用**：双联 120mm 主炮 + 对空飞弹（`MirrorBurst` 双管轮射）、带 `Turret.ROT=5` | **常驻非老兵自动回血（`SelfHealing`）未接** | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L134) |
| `SCHP` | 车 | 7 | 1100 / 648 | 300 / Light / 7 / 12·5 / — | `AdvancedTechnology` | **基础可用**：悬停机炮（35 伤 / 地空 / 6 格）+ 部署为 160mm 重炮阵地（90 伤 / 12 格 / 100 帧，精英两发），可收起复飞 | 过渡期禁射，部署期间保留同一代际、生命与军衔 | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L223) |
| `TTNK` | 车 | 10 | 1200 / 864 | 300 / Heavy / 8 / 6·5 / — | `HasSovietRadar`；苏俄独占 | **基础可用**：135 伤近距磁能电弧（4 格）、带 `Turret.ROT=5` | （原版无主动加速，注：`Ability` 仅作常规攻击） | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L159) |
| `ZEP` | 车 | 10 | 2000 / 1242 | 2000 / Medium / 8 / 5·10 / — | `HasSovietLab` | **基础可用**：高空飞艇投高爆炸弹（250 伤/2 格溅射/不炸己方误伤控） | **常驻自愈与备注“紧急加速”未接** | [rules/soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini#L192) |
| `DTRUCK` | 车 | 10 | 1500 / 918 | 150 / Light / 5 / 5·5 / — | `NAWEAP`、`RADAR`；利比亚独占 | **基础可用**。主动自爆和被击毁共用一次死亡结算，300 伤害、半径 8，另留 100/8 的场 | 直接伤害与环境伤害分账 | [rules/soviet/demolition-roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/demolition-roster.ini#L28) |
| `SMCV` | 车 | 10 | 3000 / 1890 | 1000 / Heavy / 6 / 4·5 / — | `NAWEAP`、`NADEPT` | **基础可用**：部署为 `NACNST` / 收起变回 `SMCV`、需修理厂重造 | — | [rules/yards.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yards.ini#L14) |

> 注：经核对当前 `HEAD` 实战规则，直接挂载 `@Preset=YRCrawl()` 的为 9 项：[combat.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini#L93-L128)（`GI`、`E2`）、[allied/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/allied/roster.ini)（`GGI`、`GHOST`、`SNIPE`、`TANY`）、[soviet/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/roster.ini)（`SHK`）、[yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini)（`VIRUS`）与 [yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini)（`INIT`）；三工程师（`ENGINEER`/`SENGINEER`/`YENGINEER`，[economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L92-L103)）未写 `YRCrawl()`，而是经 `YRFieldService` 复用同一组 `YFearMeter,YFearEvents` 绑定。`BORIS`、`TERROR`、`FLAKT`、`BRUTE` 与警犬未挂伏地。

<a id="yuri-live"></a>

### 2.3 尤里已开放条目（26 项，含 12 建筑、8 步兵、6 载具）

| ID | 类 | TL | 费 / 帧 | 血 / 甲 / 视 / 速·ROT / 电 / 占 | 前置与国家 | 状态与已接能力 | 未接特性 / 缺口说明 | 规则入口 |
| --- | --- | -: | ---: | --- | --- | --- | --- | --- |
| `YAPOWR` | 建 | 1 | 600 / 378 | 700 / Wood / 4 / — / +150 / 2×2 | `YACNST` | **基础可用**：基础发电 +150、维修与变卖 | **未接进驻 5 名步兵提升发电量** | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L31) |
| `YAREFN` | 建 | 1 | 1750 / 1242 | 2000 / Medium / 6 / — / 0 / 2×2 | `POWER`、`YACNST` | **基础可用**：展开后生成并管辖 5 名 `SLAV` 采矿交货、可打包回 `SMIN` 并迁矿、带 `Emplacement.ROT=128` 机枪 | — | [rules/yuri/mining.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/mining.ini#L102) |
| `YABRCK` | 建 | 2 | 500 / 270 | 500 / Steel / 5 / — / -10 / 2×3 | `POWER`、`YACNST` | **基础可用**：尤里 `YuriInfantry` 队列训练、集结点 | 限额见各单位 | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L40) |
| `YAWEAP` | 建 | 2 | 2000 / 1242 | 1000 / Wood / 4 / — / -25 / 5×3 | `PROC`、`YABRCK`、`YACNST` | **基础可用**：`YRBay` 39 帧双门、出厂集结、易主交接 | 多厂加速待 M10 | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L58) |
| `NAPSIS` | 建 | 3 | 1000 / 594 | 750 / Wood / 10 / — / -50 / 2×2 | `ResourceTechnology` | **基础可用**：开放尤里可建，提供雷达与范围圈（含地图版 `MapNAPSIS`） | **未接探测敌方攻击意图线与反隐侦测/心灵探测脉冲** | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L98) |
| `YAGRND` | 建 | 9 | 600 / 378 | 900 / Wood / 6 / — / -50 / 3×3 | `YuriFactory` | **前置可用**：`PCV` 重造前置；可维修变卖 | **未接单位进厂碾碎回收变现 100% 资金** | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L76) |
| `YAGNTC` | 建 | 10 | 2500 / 1566 | 1000 / Concrete / 5 / — / -200 / 3×3 | `YACNST`、`YATECH`、房间开启 | **基础可用**，限 1 座，4500 帧充能，半径 5 内按弹头结算，致死后延迟生成狂兽人 | 现场联动及完整演出待验 | [rules/grid.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini) |
| `YAPSYT` | 建 | 7 | 1500 / 918 | 455 / Steel / 5 / — / -100 / 1×1 | NAPSIS | **基础可用**，最多三条关系，失电释放 | 控制反馈待验 | [规则](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/control.ini) |
| `YAPPET` | 建 | 10 | 5000 / 3132 | 1000 / Concrete / 5 / — / -200 / 3×3 | YATECH | **基础可用**，先范围伤害再永久接管 | 仅地面合格目标 | [规则](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini) |
| `YATECH` | 建 | 8 | 2000 / 1242 | 500 / Wood / 6 / — / -100 / 3×2 | `YuriFactory`、`RadarExists` | **前置可用**：`DISK` 等高阶单位前置；可占领 | 伴生科技超武未接 | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L87) |
| `GAFWLL` | 建 | 2 | 100 / 162 | 300 / Concrete / 1 / — / 0 / 1×1 | `YuriBarracks` | **基础可用**：尤里围墙（建造与阻挡） | 四向连接，三段损伤 | [rules/yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini#L144) |
| `NATBNK` | 建 | 3 | 400 / 216 | 1000 / Steel / 6 / — / 0 / 2×2 | `YACNST` | **基础可用**，进驻 1 辆车，射程加 2 | 就位期间禁止开火 | [rules/garrisons.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini#L207-L235) |
| `YAGGUN` | 建 | 4 | 1000 / 594 | 810 / Steel / 10 / —·10 / -50 / 1×1 | `HasBarracks` | **基础可用**：对地（6 格）/ 对空（12 格）双管两连发机炮、带 `Aim.*` 转向 | **仅第 1 档射速（`Delay=16`），未接预热升速与连续枪口动态加快** | [rules/yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini#L119) |
| `INIT` | 步 | 1 | 200 / 108 | 100 / None / 9 / 4 / — | `YABRCK` | **基础可用**：近距心灵燃烧直击（25 伤/4.5 格 `SAFlame`）、`YRCrawl` | — | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L108) |
| `YURIPR` | 步 | 10 | 1500 / 918 | 150 / Flak / 9 / 6 | YABRCK、YATECH | **基础可用**，单控含合法建筑，五格震波 | 限额一名 | [规则](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/control.ini) |
| `YURI` | 步 | 10 | 800 / 486 | 100 / None / 12 / 4 | YABRCK、NAPSIS | **基础可用**，单控与三格震波 | 控制反馈待验 | [规则](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/control.ini) |
| `YENGINEER` | 步 | 1 | 500 / 270 | 75 / None / 4 / 4 / — | `Barracks`；尤里 | **基础可用**：占领、修满建筑、`YRCrawl`、`YRPassenger` | 可修桥，拆弹待接 | [rules/economy.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L102) |
| `VIRUS` | 步 | 1 | 700 / 432 | 100 / None / 9 / 4 / — | `YABRCK`、`RADAR` | **基础可用**：10 格远程高伤狙击（125 伤）、`YRCrawl`、已接 `CovertFire`（开火不破雾） | 击杀普通步兵后可见三团绿云，非人形犬类一团。持续范围伤害待 M10 | [rules/yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini#L68) |
| `YADOG` | 步 | 2 | 200 / 108 | 100 / None / 9 / 8 / — | 占领 `GAPILE`；尤里 | **基础可用**：近战撕咬步兵（30 伤） | **缺伪装探测**（未配 `DetectorArea`） | [rules/yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini#L5) |
| `YDOG` | 步 | 2 | 200 / 108 | 100 / None / 9 / 8 / — | 占领 `NAHAND`；尤里 | **基础可用**：近战撕咬步兵（30 伤） | **缺伪装探测**（未配 `DetectorArea`） | [rules/yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini#L26) |
| `BRUTE` | 步 | 5 | 500 / 270 | 200 / Plate / 8 / 6 / — | `YABRCK` | **基础可用**：区分步兵（`Battering` 100）与载具（`Smashing` 100）双近战武器 | （注意：原版不可碾压与免疫心控标签需统一核对） | [rules/yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini#L47) |
| `SMIN` | 车 | 1 | 1750 / 864 | 2000 / Medium / 4 / 3·5 / — | `YAWEAP` | **基础可用**：全自动寻矿行驶→到着陆就绪点自动变身 `YAREFN` 放奴隶采矿、带 `Turret.ROT=5` | — | [rules/yuri/mining.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/mining.ini#L85) |
| `LTNK` | 车 | 2 | 700 / 648 | 300 / Heavy / 8 / 7·5 / — | `YAWEAP` | **基础可用**：主炮抛射与碾压、`Turret.ROT=5`（`Aim.*`） | — | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L121) |
| `MIND` | 车 | 2 | 1750 / 1080 | 500 / Heavy / 9 / 4·5 | YAWEAP、YATECH | **基础可用**，超过三个目标后按档过载 | 控制反馈待验 | [规则](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/control.ini) |
| `YTNK` | 车 | 4 | 600 / 378 | 210 / Light / 10 / 6·10 / — | `YAWEAP` | **基础可用**：对地（6 格）/ 对空（8 格）双连发、带 `Turret.ROT=10` 独立旋转 | **仅第 1 档射速，未接 2/3 档预热加速** | [rules/yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini#L96) |
| `DISK` | 车 | 2 | 1750 / 1080 | 600 / Light / 9 / 15·100 / — | `YuriLab` | **基础可用**：高机动悬空飞盘（地空 90 伤激光直击） | **未接停靠吸干敌建筑电力、禁用防御/超武与吸血偷钱（`DiskDrain`）** | [rules/yuri/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/roster.ini#L168) |
| `PCV` | 车 | 10 | 3000 / 1890 | 1000 / Heavy / 8 / 4·5 / — | `YuriGrinder` | **基础可用**：展开变为 `YACNST` / 收起变为 `PCV`、重造需 `YAGRND` | — | [rules/yuri/base.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/yuri/base.ini#L6) |

<a id="naval-live"></a>

### 2.4 海军已开放条目（13 项，含 3 船厂、10 舰船与运输）

| ID | 类 | TL | 费 / 帧 | 血 / 甲 / 视 / 速·ROT / 电 / 占 | 前置 | 状态与已接能力 | 未接特性 / 缺口说明 | 规则入口 |
| --- | --- | -: | ---: | --- | --- | --- | --- | --- |
| `GAYARD` | 建 | 4 | 1000 / 594 | 1500 / Concrete / 10 / — / -25 / 4×4 | `GACNST`、电厂、矿厂 | **基础可用**：需临岸水域落位，基地邻接 12；`ShipyardQueue` 4 槽生产 `DEST`/`CARRIER`/`LCRF`，售卖退款 500，水域出口堵塞等待、取消退款、易主与厂毁暂停 | 海豚仅供预览 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L40) |
| `NAYARD` | 建 | 2 | 1000 / 594 | 1500 / Concrete / 10 / — / -20 / 4×4 | `NACNST`、电厂、矿厂 | **基础可用**：需临岸水域落位，基地邻接 12；生产 `HYD`/`SAPC`/`SUB`，售卖退款 500，共享同一水域出口与订单事务 | 海豚仅供预览 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L49) |
| `DEST` | 车 | 4 | 1000 / 594 | 600 / Heavy / 7 / 6·5 / — | `GAYARD` | **基础可用**：主炮 `155mm`（60 / 110 帧 / 8 格，`ARTYHE`）对水面/地面，声呐 8 格严格探测，单槽 `ASW` 反潜机可由友军远距授权出动且舰体不追近 | 无 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L100) |
| `CARRIER` | 车 | 7 | 2000 / 1242 | 800 / Heavy / 7 / 4·1 / — | `GAYARD` | **基础可用**：三槽 `HORNET` 管理、分次放行、成组攻击、返航维护与战损替补；射程 25 发令、禁止自主获敌，显式指令仍校验目标 | 无 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L118) |
| `SUB` | 车 | 2 | 1000 / 594 | 600 / Heavy / 4 / 4·2 / — | `NAYARD` | **基础可用**：潜航隐身、声呐 7 格探测、鱼雷 7 格 / ROF 120，普通与精英 1/2 发，开火不显形 | 无 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L255) |
| `BSUB` | 车 | 2 | 2000 / 1242 | 1200 / Heavy / 8 / 5·2 / — | `YAYARD`、`RADAR` | **基础可用**：潜航隐身、声呐 8 格探测、鱼雷 7 格 / ROF 120，普通与精英 2/4 发，开火不显形；对陆巡航导弹 8–20 格、双槽（基础 200 / 精英 250 伤害），每枚等待 20 帧后按 1 lepton/帧抬升 100 帧再推进，离架记 R 后 80 帧补弹 | — | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L279) |
| `HYD` | 车 | 6 | 600 / 378 | 400 / Heavy / 8 / 8·6 / — | `NAYARD`、苏军雷达 | **基础可用**：对地 `FlakTrackGun`（25 / 25 帧 / 5 格）与对空 `FlakWeapon`（40 / 20 帧 / 12 格） 双高射，水面航行、每 8 帧航迹 | `Weight=2` 低于沉没阈值，不触发沉没水线 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L114) |
| `LCRF` | 车 | 4 | 900 / 540 | 300 / Light / 6 / 6·5 / — | `GAYARD` | **基础可用**：气垫水陆通行（Hover 地表倍率）、容量 12、单体上限 6，靠岸逐格登陆、按尺寸显示 Pip、入水水花与每 10 帧航迹 | 无独立零售水陆替换图时复用同车体；`Weight=1` 不触发沉没水线 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L136) |
| `SAPC` | 车 | 2 | 900 / 540 | 300 / Heavy / 6 / 6·5 / — | `NAYARD` | **基础可用**：气垫水陆通行（Hover 地表倍率）、可碾压步兵、容量 12、单体上限 6，按尺寸装卸与显示 Pip、入水水花与每 10 帧航迹 | 同 `LCRF`；`Weight=1` 不触发沉没水线 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L158) |
| `YAYARD` | 建 | 4 | 1000 / 594 | 1500 / Concrete / 10 / — / -25 / 4×4 | `YACNST`、电厂、矿厂 | **基础可用**，临岸落位与生产 `YHVR`/`BSUB` | 舰船维修未接 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L210) |
| `YHVR` | 车 | 2 | 900 / 540 | 300 / Heavy / 6 / 6·5 | `YAYARD` | **基础可用**，两栖运输，容量 12、单体上限 6 | — | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L254) |
| `AEGIS` | 车 | 7 | 1200 / 756 | 800 / Light / 8 / 4·1 | `GAYARD`、`RADAR` | **基础可用**，防空导弹 | 未接导弹拦截 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L210) |
| `DRED` | 车 | 6 | 2000 / 1242 | 800 / Heavy / 7 / 4·1 | `NAYARD`、`NATECH` | **基础可用**，双发 300 伤害，射程 8–25 | 两发间隔 9 帧，各待发 80 帧，离架后各用 80 帧补充，可拦截 | [rules/naval/roster.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/roster.ini#L232) |

---

<a id="locked-roster"></a>

## 三、未开放接入条目（14 项 `Locked*` 只读预览）

以下 14 项全部仅在 [previews.ini](../../crates/engine-client/scenarios/skirmish-pack/rules/previews.ini) 与 [sidebar/previews.ini](../../crates/engine-client/scenarios/skirmish-pack/sidebar/previews.ini) 中注册了 `Action=Unavailable` 预览按钮，未挂载任何生产队列或实体模板。

### 3.1 舰船（2 项）

| ID | 阵营 | 类 | TL | 原版费 / 血 / 甲 / 电 / 占 | 原版武器（主 / 副） | `sidebar.ini` 禁用备注 & 阻塞原因 |
| --- | --- | --- | -: | --- | --- | --- |
| `DLPH` | 盟 | 车 | 5 | 500 / 200 / Light / — | `SonicZap` | 声波与解缠缺少完整结算 |
| `SQD` | 苏 | 车 | 9 | 1000 / 200 / Light / — | `SquidGrab` / `SquidPunch` | 触手附着及持续压碎尚未接通 |

### 3.2 专属侦测与经济增益建筑（3 项）

| ID | 阵营 | 类 | TL | 原版费 / 血 / 甲 / 电 / 占 / 限 | 原版能力 | `sidebar.ini` 禁用备注 & 当前缺口 |
| --- | --- | --- | -: | --- | --- | --- |
| `GASPYSAT` | 盟 | 建 | 9 | 1500 / 1000 / Wood / -100 / 2×2 | 间谍卫星（永久揭开全图视野） | `Global map reveal unavailable`（[fog.rs](../../crates/engine-sim/src/world/fog.rs#L12) 硬上限 `MAX_RADIUS=64`，无全局永久揭雾） |
| `GAOREP` | 盟 | 建 | 10 | 2500 / 900 / Wood / -200 / 3×3 / 1 | 矿石精炼器（矿石变现率 +25%） | `Ore conversion bonus unavailable`（无全局经济倍率修饰器，或需在矿车交矿事件中分支） |
| `NAINDP` | 苏 | 建 | 10 | 2500 / 1000 / Wood / -200 / 3×3 / 1 | 工业工厂（载具造价 ×0.75） | `Production discounts unavailable`（`ModifierKind` 无 `BuildCost` 动态价格折扣修饰器） |

### 3.3 克隆辅助建筑（1 项）

| ID | 阵营 | 类 | TL | 原版费 / 血 / 甲 / 电 / 占 / 限 | 原版能力 | `sidebar.ini` 禁用备注 & 当前缺口 |
| --- | --- | --- | -: | --- | --- | --- |
| `NACLON` | 尤 | 建 | 9 | 2500 / 1000 / Wood / -200 / 2×2 / 1 | 复制中心（买 1 送 1 + 步兵进门变现退钱） | `Cloning unavailable`（`Eff_SpawnEntity` 缺按产线源模板泛型复制，且缺进门回收交互） |

### 3.4 特种作战、寄生、时间抹除与偷科技单位（8 项）

| ID | 阵营 | 类 | TL | 原版费 / 血 / 甲 / 速·ROT / 限 | 原版武器与核心机制 | `sidebar.ini` 禁用备注 & 当前卡点 |
| --- | --- | --- | -: | --- | --- | --- |
| `CAOS` | 尤 | 车 | 4 | 1000 / 130 / Light / 8·40 | `ChaosAttack`（毒气致范围单位狂暴互相残杀） | `Area confusion unavailable`（缺“不改变所有者却使敌我通吃打友军”的 `Berserk` 索敌过滤态） |
| `TELE` | 尤 | 车 | 2 | 1000 / 150 / Light / 5·5 | `MagneticBeam` / `MagneShake`（远程吸起敌车拖移摔伤、拆建筑） | `Magnetic lift unavailable`（底层仅有瞬时冲量，无持续光束抓举悬浮拖移与落地地形伤害） |
| `DRON` | 苏 | 车 | 4 | 500 / 100 / Special1 / 10·40 | `DroneJump`（钻入载具持续撕碎、宿主死后弹出、仅修厂剔除） | `Parasitic entry unavailable`（`Attach` 拒移动宿主且宿主死 `despawn_topology_children` 会销毁钻入子体；`Enter` 会冻结子体无法咬宿主） |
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
| `TREE01..36`、路灯、路牌、交通灯、电杆、墓碑和扬声器 | 60 种单格地形 | **地图预置**。独占、可毁，不因受击自动起火。零售素材覆盖见[素材表](m9-map-art.csv) |
| `TIBTRE01..03` | 3 种矿柱 | **地图预置**。周期触发，邻格为空才产矿 |
| `MapGAWALL` 等 8 种墙及 `MapCRATE`、`MapWCRATE` | 实体覆盖物 | **地图预置**。四向连接和损伤分段，[随机箱与奖励](../milestones/m10-2-acceptance.md)另见专项验收。详见[M9-2](../milestones/m9-plan.md#m9-2) |
| **`CAPOWR`** | 秘密发电厂（+200 电力） | **未接入开局包**：原语完全齐全，同 `GAPOWR` 加 `Capturable` 即可接 |
| **`CAHOSP` / `CATHOSP`** | 科技医院（占领使己方步兵持续自动回血） | **未接入开局包**：可用 `Cond_OwnerHasEntityWithTag` + 步兵周期回血 `Status` 纯 INI 接入 |
| **`CAMACH`** | 科技机械商店（占领使己方载具持续自动回血） | **未接入开局包**：同 `CAHOSP` 挂载到载具即可纯 INI 接入 |
| **`CAOUTP`** | 科技前哨站（防空武器 + 周围修车） | **未接入开局包**：防空与区域自愈原语已有，专用修理坪入坪进出交互同 `GADEPT` |
| **`CAAIRP`** | 科技机场（占领提供地图空降增援） | **未接入开局包**：涉及空降飞越投伞兵表现及超武主动按钮交互（归 M10） |
| **`CASLAB`** | 秘密实验室（局前分配或占领随机赠送一项隐藏单位科技） | **未接入开局包**：需随机授技与偷科技条件池（归 M10-11） |
| `CABHUT` | 桥头维修小屋 | [预置映射](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini#L240-L241)关联桥段。三方工程师用 [RestorePassage](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini#L120-L134) 恢复已断的关联通道 |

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
| `Infantry DESO` | `DeployFire` | `DESO_Deployed` | 模式 | 已接 | 变形、维持与收起。解除后已有场继续衰减 |
| `Infantry YURI` | `DeployFire` | `YURI` | 模式 | **已接** | 使用主动技能释放震波 |
| `Infantry YURIPR` | `DeployFire` | `YURIPR` | 模式 | **已接** | 使用主动技能释放震波 |
| `Vehicle CAOS` | `DeployFire` | `CAOS` | 模式 | **未接** | `CAOS` 尚未开放（部署喷放混乱毒气） |
| `Vehicle SCHP` | `UnloadingClass` / `DeployFire` | `SCHD` / `SCHP` | 载具 / 模式 | **已接** | 降落占位后展开为 160mm 重炮，收起复飞；正逆播折叠影条与音效已绑定 |
| `Vehicle CARRIER` | `Spawns` | `HORNET` | 飞机 | **已接** | 三槽服务机位、单次扫射支付、分次放行、返航维护与 600 帧战损替补 |
| `Vehicle DEST` | `Spawns` | `ASW` | 飞机 | **已接** | 单槽服务机位、反潜投弹与 400 帧战损替补 |
| `Vehicle V3` | `Spawns` | `V3ROCKET` | 飞机 | **已接** | `RoundV3Primary` 和精英变体，见[发射配置](../../crates/engine-client/scenarios/skirmish-pack/rules/soviet/rockets.ini) |
| `Vehicle DRED` | `Spawns` | `DMISL` | 飞机 | **已接** | `RoundDREDPrimary` 和精英变体，见[发射配置](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/missiles.ini) |
| `Vehicle BSUB` | `Spawns` | `CMISL` | 飞机 | **已接** | `RoundCMISL` 和精英变体，见[发射配置](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/missiles.ini) |

---
