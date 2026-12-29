# 遭遇战生产名录

[文档目录](../README.md) · [十国开局](#summary) · [盟军](#allies-live) · [苏联](#soviet-live) · [尤里](#yuri-live) · [海军](#naval-live) · [跨阵营专题](#special-roster) · [地图设施](#neutral-and-forms) · [派生形态](#derived-forms)

用游戏中的中文名或原版 ID 查找对象。点击名称进入实体声明文件，点击费用进入生产技能文件。若要改规则，先读[实战包目录](../../crates/engine-client/scenarios/skirmish-pack/README.md)。行为与原版的差别见[参数对照](skirmish-parameters.md)和[差异总表](skirmish-behavior-audit.md#tech-gaps)。

<a id="summary"></a>

## 生产范围与开局

[原版登记表](unit-registry.csv)中科技等级 1–10 共 125 项。实战包另开放一项扩展 `HIND`，按原登记类型归入载具。下表按阵营汇总，包含后文单列的海军、情报、寄生和特种作战对象。地图预置物与派生形态不计入生产数。

| 阵营（`Side`） | 品类 | 基础可用 | 前置可用 | 待开放 | 小计 |
| --- | --- | ---: | ---: | ---: | ---: |
| **盟军**（`0..=4`） | 建筑 | 18 | 2 | 0 | 20 |
| | 步兵 | 11 | 0 | 0 | 11 |
| | 载具与舰船 | 15 | 0 | 0 | 15 |
| | 飞机 | 2 | 0 | 0 | 2 |
| | **盟军小计** | **46** | **2** | **0** | **48** |
| **苏联**（`5..=8`） | 建筑 | 15 | 2 | 0 | 17 |
| | 步兵 | 10 | 0 | 0 | 10 |
| | 载具与舰船 | 17 | 0 | 0 | 17 |
| | **苏联小计** | **42** | **2** | **0** | **44** |
| **尤里**（`9`） | 建筑 | 13 | 2 | 0 | 15 |
| | 步兵 | 9 | 0 | 0 | 9 |
| | 载具与舰船 | 10 | 0 | 0 | 10 |
| | **尤里小计** | **32** | **2** | **0** | **34** |
| **全表总计** | **52 建筑 / 30 步兵 / 42 载具与舰船 / 2 飞机** | **120** | **6** | **0** | **126** |

[开放矩阵](production-access.csv)按对象的主要用途分类。**基础可用**表示有独立实战用途。**前置可用**表示该对象承担科技前置，并可提供表中列出的其他服务。两类均有生产入口，是否开放给某位玩家还取决于国家、科技等级、工厂、房间开关和当前授权。

### 国家与工厂

[开局配置](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini)中的 `Base` 与 `Units` 定义基地车和初始单位候选。以下为常规解锁路径，额外的[秘密实验室授权](../manual/09-presets-and-examples.md#lab-grant)可改变部分科技的可用性。

| Side | 初始配置 | 常规分流 |
| --- | --- | --- |
| 0–4 盟军 | `AMCV`，`MTNK` / `E1` | 0 美国空指部，1 韩国黑鹰，2 法国巨炮，3 德国坦克杀手，4 英国狙击手。美国以外用普通空指部，韩国以外使用入侵者 |
| 5–8 苏联 | `SMCV`，`HTNK` / `E2` | 5 利比亚自爆卡车，6 伊拉克辐射工兵，7 古巴恐怖分子，8 苏俄磁能坦克 |
| 9 尤里 | `PCV`，`LTNK` / `INIT` | 持有盟军或苏军兵营时分别可训练 `YADOG` 或 `YDOG`。三方工程师按国家与生产设施筛选 |
| 10 测试侧 | 三种基地车与上述六种单位 | `Technology_OpenDesigns` 提供测试授权，仍需实际工厂。启用方法见[选包与测试阵营](testing-and-replays.md#pack-options) |

<a id="playable-roster"></a>

## 已开放对象

- **名称和参数**以[登记表](unit-registry.csv)的 ID、类别和科技等级为索引，Atomic 模板沿用登记 ID。中文名供检索。属性按生命、护甲、视野、移动速度与转速排列。建筑另列电力与占地。空项写作 `—`。
- **费用 / 工时**取自生产技能，单位为资金和逻辑帧，15 帧为标称 1 秒。开工折扣、多厂倍率、低电及 [YRDockingBay 的门与移动时序](exit-track.md)会影响实际费用或出厂时间。
- **准入**列出主要设施和条件。`POWER`、`PROC`、`BARRACKS`、`RADAR`、`FACTORY`、`TECH` 是前置组，`SMIN` 也能满足 `PROC`。完整条件查看费用链接所指的 `TechnologyGate.Requires`、`StartCondition` 和生产者挂载。
- **限额**按当前实体的 `ProductionLimit` 标注。原版 12 项正限额中，实战包给 6 座战略设施、3 名英雄和复制中心设置了上限。矿石精炼器与工业工厂允许叠加。三方作战实验室均可独立充能力场护盾。

<a id="allies-live"></a>

### 盟军陆空与设施（39 项）

| 原版 ID、名称、类型与等级 | 费用 / 工时 | 原版生命 / 甲 / 视 / 速·转 / 电 / 占地 | 主要准入 | 包内能力 | 边界与备注 |
| --- | ---: | --- | --- | --- | --- |
| `GAPOWR` [盟军发电厂](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建1 | [800 / 486](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 750 / wood / 4 / — / +200 / 2×2 | `GACNST` | **基础可用** 供电、维修与变卖 | 受损后出力下降 |
| `GAREFN` [盟军矿石精炼厂](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建1 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / wood / 6 / — / -50 / 4×3 | `POWER`、`GACNST` | **基础可用** 附送 `CMIN`，接收矿石和宝石 | 默认直接入账。`Storage` 预设另测仓储与溢出 |
| `GAPILE` [盟军兵营](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建2 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 500 / steel / 5 / — / -10 / 3×2 | `POWER`、`GACNST` | **基础可用** 训练步兵、设置集结点，低电时减速 | 情报单位另需授权 |
| `GAWEAP` [盟军战车工厂](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建2 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / wood / 4 / — / -25 / 5×3 | `PROC`、`GAPILE`、`GACNST` | **基础可用** 地面与空中出口，完工后开门放行 | 同线可工作的工厂参与工时计算 |
| `GAAIRC` [空指部](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建3 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 600 / steel / 5 / — / -50 / 3×2 | `GAREFN`、`GACNST`，非美国 | **基础可用** 供电雷达，四个机位可预约、返航和补弹 | — |
| `AMRADR` [美国空指部](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建3 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 600 / steel / 5 / — / -50 / 3×2 | `GAREFN`、`GACNST`，美国 | **基础可用** 雷达、四个机位与美国伞降 | 美国伞降投送 8 名美国大兵 |
| `GADEPT` [盟军维修厂](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建6 | [800 / 486](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1200 / wood / 5 / — / -25 / 3×3 | `GAWEAP`、`GACNST` | **前置可用** 基地车重造前置，可维修、出售和占领 | 车辆按预约入坪，到位后由车主付费 |
| `GACSPH` [超时空传送仪](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) 建10 | [2500 / 1566](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) | 750 / concrete / 5 / — / -200 / 4×3 | `GACNST`、`GATECH`、房间开启，限 1 | **基础可用** 充能 6300 帧，分两步选择传送区域 | 按确认时的九格成员分别落位 |
| `GAWEAT` [天气控制机](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) 建10 | [5000 / 3132](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) | 1000 / concrete / 5 / — / -200 / 3×3 | GACNST、GATECH、房间开启，限 1 | **基础可用** 中心及散布落雷，干扰敌方雷达 | [战略演出](../milestones/m10-ability-acceptance.md#strategic-cases)含 250 帧预告 |
| `GATECH` [盟军作战实验室](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建8 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 500 / wood / 6 / — / -100 / 3×2 | `GAWEAP`、`RADAR`、`GACNST` | **前置可用** 高级科技、力场护盾和可渗透的技术情报 | 护盾另受供电和房间开关限制 |
| `GAROBO` [控制中心](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 建10 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 600 / wood / 6 / — / -100 / 2×2 | `GAWEAP`、`GACNST` | **基础可用** 通电后支持遥控坦克 | — |
| `GAWALL` [盟军围墙](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建1 | [100 / 162](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 300 / concrete / 1 / — / 0 / 1×1 | `GAPILE` | **基础可用** 阻挡、建造和出售 | 四向连接，三段损伤 |
| `GAPILL` [机枪碉堡](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建1 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 400 / steel / 7 / —·10 / 0 / 1×1 | `BARRACKS`、`GACNST` | **基础可用** `Vulcan2`（50 伤/5.5 格/26 帧），无电仍开火 | — |
| `NASAM` [爱国者飞弹](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 建4 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 900 / steel / 10 / —·8 / -50 / 1×1 | `BARRACKS`、`GACNST` | **基础可用** `RedEye2` 对空追踪，伤害 75，射程 12 格 | 断电停火 |
| `ATESLA` [光棱塔](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini) 建6 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini) | 600 / steel / 8 / — / -75 / 1×1 | `POWER`、`RADAR`、`GACNST` | **基础可用** 28 帧蓄能，基础 120 伤害，可接受友塔支援 | 协作上限 8 座，每座额外贡献 180 伤害 |
| `GTGCAN` [巨炮](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 建7 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 900 / steel / 10 / —·1 / -100 / 2×2 | `RADAR`、`GACNST`，法国 | **基础可用** 射程 3–15 格，150 伤害抛物弹，炮塔独立旋转 | — |
| `GAGAP` [裂缝产生器](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建7 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 600 / wood / 5 / — / -100 / 1×1 | `GATECH`、`GACNST` | **基础可用** 通电每 15 帧维护 10 格遮蔽，并重盖敌方探索 | 失电移除持续遮蔽，已擦除的探索记忆不会主动恢复 |
| `GAOREP` [矿石精炼器](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建10 | [2500 / 1566](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 900 / wood / 5 / — / -200 / 3×3 | `GATECH`、`GAREFN`、`GACNST` | **基础可用** 每座落位后给矿车交矿增加 25% 收益 | 分矿种结转余数，易主或变卖后调整归属 |
| `GASPYSAT` [间谍卫星](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建9 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / wood / 5 / — / -100 / 2×2 | `GATECH`、`GACNST` | **基础可用** 每 15 帧核对供电，开启全图探索、视野与雷达 | 断电撤销持续视野，保留探索记忆 |
| `E1` [美国大兵](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini) 步1 | [200 / 108](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 125 / none / 5 / 4·— | `GAPILE` | **基础可用** 步枪、部署与收起、驻军 | 部署前后保留经验，伏地与欢呼用于未部署形态 |
| `ENGINEER` [盟军工程师](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) 步1 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 75 / none / 4 / 4·— | `Barracks`，盟军 5 国 | **基础可用** 占领、修满建筑、修桥与拆弹 | 己方目标优先拆弹，成功后工程师保留 |
| `ADOG` [盟军警犬](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 步2 | [200 / 108](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 100 / none / 9 / 8·— | `Barracks`，盟军 5 国 | **基础可用** 对步兵近战 | 自行识破伪装，不向周围射手共享 |
| `GGI` [重装大兵](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 步2 | [400 / 216](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 100 / none / 6 / 3·— | `GAPILE` | **基础可用** 部署后发射反装甲和防空飞弹，保留经验 | — |
| `JUMPJET` [火箭飞行兵](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 步3 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 125 / none / 8 / 9·— | `GAPILE`、`RADAR` | **基础可用** 空中飞行，地空机炮 25 伤害，射程 5 格 | 现用通用悬停，未逐项复现原版起降状态 |
| `SNIPE` [狙击手](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 步1 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 125 / none / 8 / 4·— | `GAPILE`、`RADAR`，英国 | **基础可用** 反步兵狙击 125 伤害，射程 14 格 | 隐蔽开火，命中演出待手测 |
| `GHOST` [海豹部队](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 步9 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 125 / flak / 8 / 5·— | `GAPILE`、`RADAR` | **基础可用** MP5 与精英 MP5E 射程 6 格，站立第 3 帧开火 | 支持游泳、接近舰艇爆破和独立的建筑 C4。气垫船和已识别的海洋生物仍用主武器 |
| `TANY` [谭雅](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 步9 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 200 / flak / 8 / 6·— | `GAPILE`、`GATECH`，限 1 | **基础可用** 双枪反步兵与建筑爆破 | 常驻自愈。反载具趋近爆破与双枪共用射击间隔 |
| `CMIN` [超时空采矿车](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) 车1 | [1400 / 864](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / medium / 4 / 4·5 | `GAWEAP`、`PROC` | **基础可用** 混仓 20 份，50 格内预约泊位并传送返厂 | [靠泊与手测范围](../milestones/m09-map-and-naval-acceptance.md#m9-4) |
| `MTNK` [灰熊坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini) 车2 | [700 / 648](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 300 / heavy / 8 / 7·5 | `GAWEAP` | **基础可用** 105 mm 主炮、碾压与独立炮塔 | — |
| `TNKD` [坦克杀手](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 车2 | [900 / 540](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 400 / heavy / 8 / 5·5 | `GAWEAP`、`RADAR`，德国 | **基础可用** `SABOT` 高穿甲直击对装甲 100% 伤害（`UltraAP`） | — |
| `ROBO` [遥控坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 车2 | [600 / 486](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 180 / heavy / 6 / 10·5 | `GAWEAP`、`GAROBO` | **基础可用** 依赖己方机器人控制中心和电力 | 水陆通行，断电后按支撑面判断沉没 |
| `FV` [多功能步兵车](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini) 车3 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 200 / light / 8 / 10·5 | `GAWEAP` | **基础可用** 单人换装，空车对地 6 格、对空 10 格 | 四种炮塔，含心灵脉冲和[持续抹除](../../crates/engine-client/tests/yr_core_equivalence/gunners.rs) |
| `SHAD` [夜鹰直升机](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 车7 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 175 / light / 7 / 14·5 | `GAWEAP` | **基础可用** 载人容量 5，可空中射击、降落卸载 | [两轮载客起降与地面卸载回归](../../crates/engine-client/tests/yr_core_equivalence/naval.rs)，无悬停空投 |
| `SREF` [光棱坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 车8 | [1200 / 756](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 150 / light / 8 / 4·5 | `GAWEAP`、`GATECH` | **基础可用** 射程 10 格，主束普通 100、精英 150 伤害，各分 5 束 | 精英次级有效命中可再各分 3 束 |
| `MGTK` [幻影坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 车9 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 200 / light / 9 / 7·5 | `GAWEAP`、`GATECH` | **基础可用** 100 伤害直击，隐蔽开火 | 静止拟态为树，开火闪现，受伤或敌方步兵邻接可暴露。精英主炮 150 伤害 |
| `BFRT` [战斗要塞](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) 车10 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/units/allied.ini) | 600 / heavy / 6 / 4·5 | `GAWEAP`、`GATECH` | **基础可用** 机枪与五孔轮射，乘员射程加 2、伤害乘 1.2 | 乘员射击依授权，碾压限合格目标 |
| `AMCV` [盟军基地车](../../crates/engine-client/scenarios/skirmish-pack/rules/yards.ini) 车10 | [3000 / 1890](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / heavy / 6 / 4·5 | `GAWEAP`、`GADEPT` | **基础可用** 展开或收回建造厂，维修厂解锁重造 | — |
| `ORCA` [入侵者战机](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini) 机3 | [1200 / 756](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini) | 150 / light / 8 / 14·3 | `RADAR`，非韩国盟军 | **基础可用** 单发出击、返航、降落与补弹 | 机位占用与行进中改令见[机场验收](skirmish-parameters.md) |
| `BEAG` [黑鹰战机](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini) 机3 | [1200 / 756](../../crates/engine-client/scenarios/skirmish-pack/rules/air.ini) | 200 / light / 8 / 14·3 | `RADAR`，韩国 | **基础可用** 同一机位管线，生命和攻击力更高 | 与入侵者共用飞行和停靠流程 |

<a id="soviet-live"></a>

### 苏联陆空与设施（36 项）

| 原版 ID、名称、类型与等级 | 费用 / 工时 | 原版生命 / 甲 / 视 / 速·转 / 电 / 占地 | 主要准入 | 包内能力 | 边界与备注 |
| --- | ---: | --- | --- | --- | --- |
| `NAPOWR` [磁能反应炉](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建1 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 750 / wood / 4 / — / +150 / 3×2 | `NACNST` | **基础可用** 供电、维修与变卖 | 随生命折算出力 |
| `NAREFN` [苏军矿石精炼厂](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建1 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / wood / 6 / — / -50 / 4×3 | `POWER`、`NACNST` | **基础可用** 附送 `HARV`，地面倒车入泊卸矿 | 默认直接入账。`Storage` 预设另测仓储与溢出 |
| `NAHAND` [苏军兵营](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建2 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 500 / steel / 6 / — / -10 / 2×2 | `POWER`、`NACNST` | **基础可用** 训练苏军步兵，尤里可借场生产 | 超时空伊文另需情报授权 |
| `NAWEAP` [苏军战车工厂](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建2 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / wood / 4 / — / -25 / 5×3 | `PROC`、`NAHAND`、`NACNST` | **基础可用** 地面与空中出口，完工后开门放行 | 同线已落位且工作的工厂参与工时计算 |
| `NARADR` [雷达](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建3 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / wood / 10 / — / -50 / 2×2 | `NAREFN`、`NACNST` | **基础可用** 供电开小地图雷达、支持侦察机、雷达报警与占领 | — |
| `NADEPT` [苏军维修厂](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建6 | [800 / 486](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1200 / wood / 5 / — / -20 / 4×3 | `NAWEAP`、`NACNST` | **前置可用** 基地车重造前置，可维修、出售和占领 | 车辆按预约入坪，到位后由车主付费 |
| `NAIRON` [铁幕装置](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) 建10 | [2500 / 1566](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) | 750 / concrete / 4 / — / -200 / 3×3 | `NACNST`、`NATECH`、房间开启，限 1 | **基础可用** 各自充能 4500 帧，作用于地面九格 | 保护 750 帧，受电力和房间开关约束 |
| `NAMISL` [核弹发射井](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) 建10 | [5000 / 3132](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) | 1000 / concrete / 4 / — / -200 / 3×3 | NACNST、NATECH、房间开启，限 1 | **基础可用** 各井独立充能 9000 帧，实弹投射及辐射 | [发射与落点时序](../milestones/m10-ability-acceptance.md#nuke-timing) |
| `NATECH` [苏军作战实验室](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建7 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 500 / wood / 6 / — / -100 / 3×3 | `NAWEAP`、`RADAR`、`NACNST` | **前置可用** 高级科技、核电站前置、力场护盾和技术情报 | 护盾另受供电和房间开关限制 |
| `NAINDP` [工业工厂](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建10 | [2500 / 1566](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / wood / 4 / — / -200 / 3×3 | `NATECH`、`NAREFN`、`NACNST` | **基础可用** 载具与舰船新订单按 0.75 的设施数次方折扣 | 正工时订单开工锁价，回收按当前倍率另算 |
| `NANRCT` [核子反应炉](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建9 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / concrete / 5 / — / +2000 / 4×4 | `Technology_HasSovietLab` | **基础可用** 满血供电 2000，受损降额，战损爆炸并留辐射场 | 主动出售撤电，不触发战损爆炸 |
| `NAWALL` [苏军围墙](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建1 | [100 / 162](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 300 / concrete / 1 / — / 0 / 1×1 | `NAHAND` | **基础可用** 阻挡、建造、出售 | 同 `GAWALL` |
| `NABNKR` [战斗碉堡](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini) 建1 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini) | 600 / steel / 6 / — / 0 / 2×2 | `NACNST` | **基础可用** 可驻 5 名步兵，轮射，射程加 1 | 仅允许单体尺寸 1 |
| `NALASR` [哨戒炮](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini) 建1 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 400 / steel / 7 / —·10 / 0 / 1×1 | `BARRACKS`、`NACNST` | **基础可用** `Vulcan`（50 伤/5.5 格/26 帧），无电停火（依原版 `Powered=yes`）与 `Aim.*` | — |
| `NAFLAK` [防空炮](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 建4 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 900 / steel / 5 / —·8 / -50 / 1×1 | `BARRACKS`、`NACNST` | **基础可用** 对空高炮弹片溅射（40→衰变/12 格）、带 `Aim.*` 与供电校验 | — |
| `TESLA` [磁暴线圈](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini) 建5 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini) | 600 / steel / 8 / — / -75 / 1×1 | `POWER`、`RADAR`、`NACNST` | **基础可用** 28 帧蓄能，通电时 1 名磁暴步兵即可强化至 300 伤害、8 格 | 断电需 2 名充能者维持，3 名可强化 |
| `E2` [动员兵](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini) 步1 | [100 / 54](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 125 / flak / 5 / 4·— | `NAHAND` | **基础可用** 普通射击和受击伏地 | 可驻军和欢呼 |
| `SENGINEER` [苏军工程师](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) 步1 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 75 / none / 4 / 4·— | `Barracks`，苏联 4 国 | **基础可用** 占领、修满建筑、修桥与拆弹 | 己方目标优先拆弹，成功后工程师保留 |
| `FLAKT` [防空步兵](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 步1 | [300 / 162](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 100 / none / 5 / 4·— | `NAHAND`、`NARADR` | **基础可用** 对地 5 格抛射，对空 8 格溅射 | 按实战配置使用站立武器，无伏地预设 |
| `DOG` [苏军警犬](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 步2 | [200 / 108](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 100 / none / 9 / 8·— | `Barracks`，苏联 4 国 | **基础可用** 对步兵近战 | 自行识破伪装，不向周围射手共享 |
| `SHK` [磁暴步兵](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 步5 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 130 / Plate / 6 / 4·— | `NAHAND` | **基础可用** 普通 3 格、精英 5 格分两道电弧，近距给同主线圈充能 | 没有 `Combat_Crushable` 标签 |
| `TERROR` [恐怖分子](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/demolition.ini) 步5 | [200 / 108](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/demolition.ini) | 75 / flak / 9 / 6·— | `NAHAND`、`NARADR`，古巴 | **基础可用** 贴近引爆，225 伤害，半径 2 格 | 主动引爆与战损共用一次结算 |
| `DESO` [辐射工兵](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 步8 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 150 / plate / 6 / 4·— | `NAHAND`、`RADAR`，伊拉克 | **基础可用** 普通光束 125/6，精英 200/8，间隔 50。部署维持 500/10，收起保留军衔 | 按共享护甲、等级修正及场强结算 |
| `BORIS` [鲍里斯](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 步9 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 200 / flak / 9 / 5·— | `Technology_HasSovietLab`，限 1 | **基础可用** AKM 连射、自愈和标定建筑空袭 | 普通 2 架、精英 4 架，按标定者独立恢复 |
| `IVAN` [疯狂伊文](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 步5 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 125 / none / 6 / 4·— | `NAHAND`、`NARADR` | **基础可用** 定时炸弹 450 帧 | 工程师可拆弹。伊文战死只结算一次自带爆炸 |
| `V3` [V3火箭发射车](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 车3 | [800 / 486](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 150 / light / 7 / 4·5 | `NAWEAP`、`NARADR` | **基础可用** 200 伤害，射程 5–18 | 单槽待发 60 帧，离架后 400 帧补充，可拦截 |
| `HARV` [武装采矿车](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) 车1 | [1400 / 864](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / medium / 4 / 4·5 | `NAWEAP`、`PROC` | **基础可用** 混仓 40 份，自卫机枪与晋升 | [倒车入场](../milestones/m09-map-and-naval-acceptance.md#m9-4) |
| `HTNK` [犀牛坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini) 车2 | [900 / 702](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 400 / heavy / 8 / 6·5 | `NAWEAP` | **基础可用** 120 mm 主炮、独立炮塔与后坐 | — |
| `HTK` [防空履带车](../../crates/engine-client/scenarios/skirmish-pack/rules/combat.ini) 车3 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 180 / heavy / 8 / 8·5 | `NAWEAP` | **基础可用** 地空双武器，载员容量 5 | 可卸载，载员单体上限 2 |
| `HIND` [雌鹿直升机](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 车（扩展） | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 300 / light / 7 / 15·10 | NAWEAP（扩展） | **基础可用** 悬停机炮，内载 10 人、外吊 1 辆车 | 先放车再卸兵，嵌套射击需双层授权 |
| `APOC` [天启坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 车7 | [1750 / 1080](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 800 / heavy / 6 / 4·5 | `Technology_HasSovietLab` | **基础可用** 双联 120 mm 主炮与对空导弹 | 挂载 `State_Regenerating`，不要求先晋升 |
| `SCHP` [武装直升机](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 车7 | [1100 / 648](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 300 / light / 7 / 12·5 | `Technology_AdvancedTechnology` | **基础可用** 悬停机炮（35 伤 / 地空 / 6 格）+ 部署为 160mm 重炮阵地（90 伤 / 12 格 / 100 帧，精英两发），可收起复飞 | 过渡期禁射，部署期间保留同一代际、生命与军衔 |
| `TTNK` [磁能坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 车10 | [1200 / 864](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 300 / heavy / 8 / 6·5 | `Technology_HasSovietRadar`，苏俄 | **基础可用** 电弧普通 135 伤害、4 格，精英 150 伤害 | 精英射程 6 格，分 2 道 |
| `ZEP` [基洛夫空艇](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) 车10 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/units/soviet.ini) | 2000 / medium / 8 / 5·10 | `Technology_HasSovietLab` | **基础可用** 高空投弹，250 伤害、半径 2 格 | 常驻自愈。按标准表悬停运动，未另配主动加速命令 |
| `DTRUCK` [自爆卡车](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/demolition.ini) 车10 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/demolition.ini) | 150 / light / 5 / 5·5 | `NAWEAP`、`RADAR`，利比亚 | **基础可用** 主动自爆和被击毁共用一次死亡结算，300 伤害、半径 8，另留 100/8 的场 | 直接伤害与环境伤害分账 |
| `SMCV` [苏军基地车](../../crates/engine-client/scenarios/skirmish-pack/rules/yards.ini) 车10 | [3000 / 1890](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 1000 / heavy / 6 / 4·5 | `NAWEAP`、`NADEPT` | **基础可用** 展开或收回建造厂，维修厂解锁重造 | — |

<a id="yuri-live"></a>

### 尤里陆空与设施（27 项）

| 原版 ID、名称、类型与等级 | 费用 / 工时 | 原版生命 / 甲 / 视 / 速·转 / 电 / 占地 | 主要准入 | 包内能力 | 边界与备注 |
| --- | ---: | --- | --- | --- | --- |
| `YAPOWR` [生化反应炉](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 建1 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 700 / wood / 4 / — / +150 / 2×2 | `YACNST` | **基础可用** 基础供电 150，最多 5 名步兵各加 100 | 电力按当前生命比例折算 |
| `YAREFN` [奴隶矿场](../../crates/engine-client/scenarios/skirmish-pack/rules/economy/mining.ini) 建1 | [1750 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 2000 / medium / 6 / — / 0 / 2×2 | `POWER`、`YACNST` | **基础可用** 管辖 5 名矿工，收放时维持所属关系，可迁矿 | — |
| `YABRCK` [尤里兵营](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 建2 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 500 / steel / 5 / — / -10 / 2×3 | `POWER`、`YACNST` | **基础可用** 尤里 `QueueManager_YuriInfantry` 队列训练、集结点 | 限额见各单位 |
| `YAWEAP` [尤里战车工厂](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 建2 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 1000 / wood / 4 / — / -25 / 5×3 | `PROC`、`YABRCK`、`YACNST` | **基础可用** 双门放行、出厂集结与易主交接 | 同线有效工厂参与工时计算 |
| `NAPSIS` [心灵探测器](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 建3 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 750 / wood / 10 / — / -50 / 2×2 | YACNST、PROC | **基础可用** 供电雷达、15 格反隐、识破、意图探测和主动揭幕 | 反隐与识破按半径分别判断。授权的行动线和落点警示受供电控制 |
| `YAGRND` [部队回收站](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 建9 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 900 / wood / 6 / — / -50 / 3×3 | YACNST、YAWEAP | **前置可用** 基地车重造前置，回收己方步兵和车辆，结转折算余数 | 复制由 `NACLON` 负责，被控或寄生时的组合需单验 |
| `YAGNTC` [基因突变器](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) 建10 | [2500 / 1566](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) | 1000 / concrete / 5 / — / -200 / 3×3 | `YACNST`、`YATECH`、房间开启，限 1 | **基础可用** 充能 4500 帧，半径 5 格，合格目标致死后延迟生成狂兽人 | 按弹头与目标资格结算 |
| `YAPSYT` [心灵控制塔](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) 建7 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) | 455 / steel / 5 / — / -100 / 1×1 | NAPSIS | **基础可用** 同时维持最多 3 条控制关系 | 失电释放 |
| `YAPPET` [心灵控制器](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) 建10 | [5000 / 3132](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini) | 1000 / concrete / 5 / — / -200 / 3×3 | YACNST、YATECH、房间开启，限 1 | **基础可用** 先范围伤害再永久接管 | 仅地面合格目标 |
| `YATECH` [尤里作战实验室](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 建8 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 500 / wood / 6 / — / -100 / 3×2 | `Technology_YuriFactory`、`Match_RadarExists` | **前置可用** 高级科技、力场护盾和技术情报 | 护盾另受供电和房间开关限制 |
| `GAFWLL` [尤里围墙](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 建2 | [100 / 162](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 300 / concrete / 1 / — / 0 / 1×1 | `Technology_YuriBarracks` | **基础可用** 尤里围墙（建造与阻挡） | 四向连接，三段损伤 |
| `NATBNK` [坦克碉堡](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini) 建3 | [400 / 216](../../crates/engine-client/scenarios/skirmish-pack/rules/garrisons.ini) | 1000 / steel / 6 / — / 0 / 2×2 | `YACNST` | **基础可用** 进驻 1 辆车，射程加 2 | 就位期间禁止开火 |
| `YAGGUN` [盖特机炮](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 建4 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 810 / steel / 10 / —·10 / -50 / 1×1 | `Technology_HasBarracks` | **基础可用** 地空独立冷却，三档盖特机炮，普通阈值 200/400/600，精英减半 | 失去目标或断电逐帧降档 |
| `INIT` [尤里新兵](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 步1 | [200 / 108](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 100 / none / 9 / 4·— | `YABRCK` | **基础可用** 近距心灵燃烧直击（25 伤/4.5 格 `SAFlame`）、`YRProneInfantry` | — |
| `YURIPR` [尤里改](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) 步10 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) | 150 / flak / 9 / 6·— | YABRCK、YATECH，限 1 | **基础可用** 单控含合法建筑，五格震波 | 限额一名 |
| `YURI` [尤里复制人](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) 步10 | [800 / 486](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) | 100 / none / 12 / 4·— | YABRCK、NAPSIS | **基础可用** 单控与三格震波 | 可用秘密实验室临时授权 |
| `YENGINEER` [尤里工程师](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) 步1 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/production.ini) | 75 / none / 4 / 4·— | `Barracks`，尤里 | **基础可用** 占领、修满建筑、修桥与拆弹 | 己方目标优先拆弹，成功后工程师保留 |
| `VIRUS` [病毒狙击手](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 步1 | [700 / 432](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 100 / none / 9 / 4·— | `YABRCK`、`RADAR` | **基础可用** 射程 10 格，125 伤害，隐蔽开火 | 毒云接触按实际支承面与同格目标结算 |
| `YADOG` [盟军警犬](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 步2 | [200 / 108](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 100 / none / 9 / 8·— | 占领 `GAPILE`，尤里 | **基础可用** 近战撕咬步兵（30 伤） | 自行识破伪装，不向周围射手共享 |
| `YDOG` [苏军警犬](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 步2 | [200 / 108](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 100 / none / 9 / 8·— | 占领 `NAHAND`，尤里 | **基础可用** 近战撕咬步兵（30 伤） | 自行识破伪装，不向周围射手共享 |
| `BRUTE` [狂兽人](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 步5 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 200 / plate / 8 / 6·— | `YABRCK` | **基础可用** 步兵与载具分别使用两种近战武器 | 有自愈，未挂 `Combat_Crushable` 和 `Control_Susceptible` |
| `SMIN` [机动奴隶矿场](../../crates/engine-client/scenarios/skirmish-pack/rules/economy/mining.ini) 车1 | [1750 / 864](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 2000 / medium / 4 / 3·5 | `YAWEAP` | **基础可用** 寻矿、抵达后展开并派出矿工 | — |
| `LTNK` [狂风坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 车2 | [700 / 648](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 300 / heavy / 8 / 7·5 | `YAWEAP` | **基础可用** 抛射主炮、独立炮塔与碾压 | — |
| `MIND` [精神控制车](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) 车2 | [1750 / 1080](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini) | 500 / heavy / 9 / 4·5 | YAWEAP、YATECH | **基础可用** 维持多目标控制，超过 3 个后按档过载 | 过载及上限详见[协作与心控验收](../milestones/m10-ability-acceptance.md) |
| `YTNK` [盖特机炮坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 车4 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 210 / light / 10 / 6·10 | `YAWEAP` | **基础可用** 三档盖特，地空分键，对地 6 格、对空 8 格 | 瞄准、连发间隔与装填期间继续升档 |
| `DISK` [镭射幽浮](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 车2 | [1750 / 1080](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 600 / light / 9 / 15·100 | YAWEAP、YATECH | **基础可用** 地空激光、近距干扰与按余额吸取 | 旋转和蓄能接入实战。干扰、吸取及多目标边界见[联合核查](../milestones/m10-skirmish-acceptance.md#batch-d)；与 `ra2-decomp` 的左键吸取/激光选择、追击、铁幕、吸电反馈、碉堡穿透与音画表现差异见[DISK 专项核查](skirmish-parameters.md#disk)（已排除右键） |
| `PCV` [尤里基地车](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 车10 | [3000 / 1890](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 1000 / heavy / 8 / 4·5 | YAWEAP、YAGRND | **基础可用** 展开或收回建造厂，回收站解锁重造 | — |

<a id="naval-live"></a>

### 船厂、舰船与两栖运输（13 项）

此处列 3 座船厂和 10 种产品。海豚和巨型乌贼另列在[寄生与解缠](#parasites)，均有生产入口。 三座船厂均有一个独立付费维修位，[预约与生产出口回归](../../crates/engine-client/tests/yr_core_equivalence/repairs.rs)分别核对来船、费用和交付。

| 原版 ID、名称、类型与等级 | 费用 / 工时 | 原版生命 / 甲 / 视 / 速·转 / 电 / 占地 | 主要准入 | 包内能力 | 边界与备注 |
| --- | ---: | --- | --- | --- | --- |
| `GAYARD` [盟军船厂](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 建4 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 1500 / concrete / 10 / — / -25 / 4×4 | `GACNST`、电厂、矿厂 | **基础可用** 生产 `DEST` / `CARRIER` / `LCRF` / `AEGIS` / `DLPH` | 临岸落位，出口受阻时等待 |
| `NAYARD` [苏军船厂](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 建2 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 1500 / concrete / 10 / — / -20 / 4×4 | `NACNST`、电厂、矿厂 | **基础可用** 生产 `HYD` / `SAPC` / `SUB` / `DRED` / `SQD` | 易主与损毁沿用生产队列规则 |
| `DEST` [驱逐舰](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车4 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 600 / heavy / 7 / 6·5 | GAYARD | **基础可用** 155 mm 主炮，8 格声呐，单槽反潜机支持友军授权 | — |
| `CARRIER` [航空母舰](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车7 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 800 / heavy / 7 / 4·1 | GAYARD，等级 7 | **基础可用** 三机分批出击、返航维护、战损补机，需明确发令 | — |
| `SUB` [台风潜艇](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车2 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 600 / heavy / 4 / 4·2 | `NAYARD` | **基础可用** 潜航，7 格声呐与鱼雷，普通单发、精英双发 | — |
| `BSUB` [雷鸣潜艇](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车2 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 1200 / heavy / 8 / 5·2 | `YAYARD`、`RADAR` | **基础可用** 潜航、8 格声呐、7 格鱼雷，对陆导弹射程 8–20 格 | 双槽分别计时，离架后各用 80 帧补充 |
| `HYD` [海蝎](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车6 | [600 / 378](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 400 / heavy / 8 / 8·6 | `NAYARD`、苏军雷达 | **基础可用** 对地 `FlakTrackGun`（25 / 25 帧 / 5 格）与对空 `FlakWeapon`（40 / 20 帧 / 12 格） 双高射，水面航行、每 8 帧航迹 | `Weight=2` 低于沉没阈值，不触发沉没水线 |
| `LCRF` [气垫运输船](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车4 | [900 / 540](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 300 / light / 6 / 6·5 | `GAYARD` | **基础可用** 气垫水陆通行（Hover 地表倍率）、容量 12、单体上限 6，靠岸逐格登陆、按尺寸显示 Pip、入水水花与每 10 帧航迹 | 无独立零售水陆替换图时复用同车体，`Weight=1` 不触发沉没水线 |
| `SAPC` [装甲运输船](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车2 | [900 / 540](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 300 / heavy / 6 / 6·5 | `NAYARD` | **基础可用** 气垫水陆通行（Hover 地表倍率）、可碾压步兵、容量 12、单体上限 6，按尺寸装卸与显示 Pip、入水水花与每 10 帧航迹 | 同 `LCRF`，`Weight=1` 不触发沉没水线 |
| `YAYARD` [尤里船厂](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 建4 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 1500 / concrete / 10 / — / -25 / 4×4 | `YACNST`、电厂、矿厂 | **基础可用** 临岸落位，生产 `YHVR` / `BSUB` | 单一维修位与生产出口独立 |
| `YHVR` [尤里运输船](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车2 | [900 / 540](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 300 / heavy / 6 / 6·5 | `YAYARD` | **基础可用** 两栖运输，容量 12、单体上限 6 | — |
| `AEGIS` [神盾巡洋舰](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车7 | [1200 / 756](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 800 / light / 8 / 4·1 | `GAYARD`、`RADAR` | **基础可用** 防空导弹 | 可拦截已经离架的无畏导弹。精英延长射程并连发两枚 |
| `DRED` [无畏级战舰](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车6 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 800 / heavy / 7 / 4·1 | `NAYARD`、`NATECH` | **基础可用** 双发 300 伤害，射程 8–25 | 两发间隔 9 帧，各待发 80 帧，离架后各用 80 帧补充，可拦截 |

<a id="special-roster"></a>

### 情报与克隆（5 项）

| 原版 ID、名称、类型与等级 | 费用 / 工时 | 原版生命 / 甲 / 视 / 速·转 / 电 / 占地 | 主要准入 | 包内能力 | 边界与备注 |
| --- | ---: | --- | --- | --- | --- |
| `NACLON` [复制中心](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) 建9 | [2500 / 1566](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini) | 1000 / wood / 5 / — / -200 / 2×2 | YACNST、YATECH，限 1 | **基础可用** 克隆同家实际出厂步兵 | 出口阻塞不补发 |
| `SPY` [间谍](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) 步5 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) | 100 / flak / 9 / 4·— | GAPILE、GATECH | **基础可用** 趋近渗透 | 开局按阵营伪装，可复制可见敌方步兵的外观与所属色 |
| `CCOMAND` [超时空突击队](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) 步9 | [2000 / 1242](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) | 100 / none / 8 / 5·— | 盟军实验室情报 | **基础可用** 瞬移、MP5 和建筑爆破 | 与超时空军团兵共用传送恢复，最短 16 帧 |
| `CIVAN` [超时空伊文](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) 步9 | [1750 / 1080](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) | 100 / none / 8 / 6·— | 苏联实验室情报 | **基础可用** 瞬移与伊文炸弹 | 不参与晋升 |
| `PTROOP` [心灵突击队](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) 步9 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) | 100 / none / 8 / 5·— | 尤里实验室情报 | **基础可用** 心控与建筑爆破 | 自行识破伪装，实战为陆地步兵 |

<a id="parasites"></a>

### 寄生与解缠（3 项）

| 原版 ID、名称、类型与等级 | 费用 / 工时 | 原版生命 / 甲 / 视 / 速·转 / 电 / 占地 | 主要准入 | 包内能力 | 边界与备注 |
| --- | ---: | --- | --- | --- | --- |
| `DLPH` [海豚](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车5 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 200 / light / 4 / 8·6 | GAYARD、GATECH | **基础可用** 声波直接伤害和主动解缠 | 声波逐帧向前扫过，到达瞄准点停止。失去目标后进度不转移 |
| `SQD` [巨型乌贼](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车9 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 200 / light / 5 / 8·40 | NAYARD、NATECH | **基础可用** 缠绕压碎和近战 | 精英与红黄血处决已有三路回归，连续表现待验 |
| `DRON` [恐怖机器人](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) 车4 | [500 / 270](../../crates/engine-client/scenarios/skirmish-pack/rules/units/fleet.ini) | 100 / special_1 / 4 / 10·40 | NAWEAP | **基础可用** 寄生和近战 | 首次实际付费修复才清除寄生 |

<a id="special-operations"></a>

### 特种作战（3 项）

| 原版 ID、名称、类型与等级 | 费用 / 工时 | 原版生命 / 甲 / 视 / 速·转 / 电 / 占地 | 主要准入 | 包内能力 | 边界与备注 |
| --- | ---: | --- | --- | --- | --- |
| `CLEG` [超时空军团兵](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) 步10 | [1500 / 918](../../crates/engine-client/scenarios/skirmish-pack/rules/intelligence.ini) | 125 / none / 8 / 5·— | GAPILE、TECH | **基础可用** 传送恢复、每帧合力抹除 | 与同类及相应载员协作，最后一个来源中断时解除 |
| `CAOS` [神经突击车](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 车4 | [1000 / 648](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 130 / light / 6 / 8·40 | YAWEAP | **基础可用** 部署喷放半径 3 的混乱，影响自动索敌 | 显式阵营过滤仍有效 |
| `TELE` [磁电坦克](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) 车2 | [1000 / 594](../../crates/engine-client/scenarios/skirmish-pack/rules/units/yuri.ini) | 150 / light / 10 / 5·5 | YAWEAP、NAPSIS | **基础可用** 手动牵引车辆、震击建筑 | 持续牵引可主动中断，松手按落点与阻挡结算 |

<a id="locked-roster"></a>

## 待开放对象

当前 126 项均有生产入口，没有只读预览卡。单项仍缺少的能力见各表末列。查找未出现的按钮时，先检查生产者、科技前置、房间条件与国家授权，再检查[侧栏配置](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini)。

<a id="neutral-and-forms"></a>

## 地图设施与派生关系

### 中立设施、地形与覆盖物

[零售地图映射](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini)决定对象进入实战时使用的模板。[可驻军建筑](garrison-buildings.csv)和[地图素材](map-assets.csv)另有逐项记录。

| 注册名或模板 | 对象 | 进入地图后的行为 |
| --- | --- | --- |
| `CAOILD` | 科技油井 | 首占 +1000，每 100 帧 +20。详见[经济规则](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) |
| `NAPSIS_OnMap`、`NAPSYB` | 心灵探测器、心灵信标 | 前者有供电雷达、探测与主动揭幕，后者有预置、供电与环境表现，无有效半径时不绘制范围圈 |
| `TREE01..36`、路灯、路牌、交通灯、电杆、墓碑、扬声器 | 60 种单格地形 | 占格、可破坏，受击不会自动起火 |
| `TIBTRE01..03` | 3 种矿柱 | 周期挑选有产矿空间的邻格 |
| `GAWALL_OnMap` 等 8 种墙，`CRATE`、`WCRATE` | 实体覆盖物 | [墙体连接与损伤](../milestones/m09-map-and-naval-acceptance.md#m9-2)和[箱子与奖励](../milestones/m10-02-economy-and-garrisons-acceptance.md)分别验收 |
| **`CAPOWR`** | 秘密发电厂（+200 电力） | `support.ini` 供电 200，占领转手/售出/摧毁同步 `Power_Supply`，并登记 `RetailStructure` 与视觉 |
| **`CAHOSP` / `CATHOSP`** | 科技医院（占领使己方步兵持续自动回血） | 共享 `Support_TechHospital` 来源标签与 `Support_InfantryTechAccess`，50 帧脉冲治疗 20，失去最后医院撤销，保留 `RetailStructure` 与视觉 |
| **`CAMACH`** | 科技机械商店（占领使己方载具持续自动回血） | `Support_TechMachineShop` 来源授予 `Support_MachineTechAccess`，75 帧脉冲治疗 5，视觉与地图登记已接 |
| **`CAOUTP`** | 科技前哨站（防空武器 + 入坪修车） | 占领后接敌，来车预约、入坪，到位后按实际维修扣费 |
| **`CAAIRP`** | 科技机场（占领提供地图空降增援） | 多来源共享伞降充能，最后一座丢失撤权，三方分别投送 6 / 9 / 6 人 |
| **`CASLAB`** | 秘密实验室（生成时绑定一项奖励） | 夺回不重抽。八种奖励及固定配置见[授予规则](../manual/09-presets-and-examples.md#lab-grant)，不改变渗透取得的永久科技 |
| `CABHUT` | 桥头维修小屋 | 三方工程师可使用 [Engineer_RestoreBridge](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) 修复关联通道 |

<a id="derived-forms"></a>

### 24 条附属与派生关系

下表与[附属关系表](unit-forms.csv)逐行对应。前两列保留原版名称，末列说明 Atomic 使用实体变形、同一实体的状态切换还是表现层替换。多条关系可以指向同一个对象。

| 原版宿主 | 原版关系 → 对象 | 类型 | 实战包处理 |
| --- | --- | --- | --- |
| `Building GAREFN` | `FreeUnit` → `CMIN` | 载具 | 矿厂落成触发 `Ability_FreeCMIN` |
| `Building NAREFN` | `FreeUnit` → `HARV` | 载具 | 矿厂落成触发 `Ability_FreeHARV` |
| `Building YAREFN` | `UndeploysInto` → `SMIN` | 载具 | `Ability_PackHub` 打包切换回移动车，保留奴隶关联 |
| `Building YAREFN` | `Enslaves` → `SLAV` | 步兵 | `Ability_StaffHub` 维持最多 5 名矿奴，采矿交货回所属矿厂 |
| `Infantry DESO` | `DeployFire` → `DESO` | 模式 | 变为 `DESO_FormDeployed` 并维持辐射场，收起后已有场继续衰减 |
| `Infantry E1` | `DeployFire` → `E1` | 模式 | `E1_Deploy`/`E1_Undeploy` 沙袋形态，继承 `Rank_Experience` |
| `Infantry GGI` | `DeployFire` → `GGI` | 模式 | `GGI_Deploy`/`GGI_Undeploy` 防空飞弹炮台，继承 `Rank_Experience` |
| `Infantry YURI` | `DeployFire` → `YURI` | 模式 | 使用主动技能释放震波 |
| `Infantry YURIPR` | `DeployFire` → `YURIPR` | 模式 | 使用主动技能释放震波 |
| `Vehicle AMCV` | `DeploysInto` → `GACNST` | 建筑 | `AMCV_Deploy` 变身为 4×4 建造厂（可 `GACNST_Repack`） |
| `Vehicle BSUB` | `Spawns` → `CMISL` | 飞机 | `CMISL_Projectile` 和精英变体，见[发射配置](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/missiles.ini) |
| `Vehicle CAOS` | `DeployFire` → `CAOS` | 模式 | 部署主动喷放混乱毒气 |
| `Vehicle CARRIER` | `Spawns` → `HORNET` | 飞机 | 三槽服务机位、单次扫射支付、分次放行、返航维护与 600 帧战损替补 |
| `Vehicle CMIN` | `UnloadingClass` → `CMON` | 载具 | 卸矿时仅替换车身图像 |
| `Vehicle DEST` | `Spawns` → `ASW` | 飞机 | 单槽服务机位、反潜投弹与 400 帧战损替补 |
| `Vehicle DRED` | `Spawns` → `DMISL` | 飞机 | `DredLauncher_Projectile` 和精英变体，见[发射配置](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/missiles.ini) |
| `Vehicle HARV` | `UnloadingClass` → `HORV` | 载具 | 卸矿时仅替换车身图像 |
| `Vehicle PCV` | `DeploysInto` → `YACNST` | 建筑 | `PCV_Deploy` 变身为 4×4 建造厂（可 `YACNST_Repack`） |
| `Vehicle SCHP` | `UnloadingClass` → `SCHD` | 载具 | 降落后切换 `SCHD`，折叠动画可正逆播 |
| `Vehicle SCHP` | `DeployFire` → `SCHP` | 模式 | 同一实体展开为 160 mm 重炮，收起后复飞 |
| `Vehicle SMCV` | `DeploysInto` → `NACNST` | 建筑 | `SMCV_Deploy` 变身为 4×4 建造厂（可 `NACNST_Repack`） |
| `Vehicle SMIN` | `DeploysInto` → `YAREFN` | 建筑 | `Ability_UnpackHub` / 抵矿触发展开为矿厂 |
| `Vehicle SMIN` | `Enslaves` → `SLAV` | 步兵 | `SMIN` 与 `YAREFN` 共用奴隶关联 (`FollowTransform`) |
| `Vehicle V3` | `Spawns` → `V3ROCKET` | 飞机 | `V3Launcher_Projectile` 和精英变体，见[发射配置](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/missiles.ini) |

### 维护与核对

- [生产清单测试](../../crates/engine-client/tests/yr_core_equivalence/pack_layout.rs)对照编译后的生产宿主、按钮、开放状态和总数。保留 `playable-roster`、`locked-roster` 和 `neutral-and-forms` 三个分区以及首列原版 ID。
- [静态登记脚本](../../scripts/check-yr-roster.py)检查登记、附属关系和素材来源。生产入口、素材解码、真实操作分别验收，不能由其中一项推出其他项。
- 明文模板中直接挂载 `YRProneInfantry()` 的有 `GGI`、`GHOST`、`SNIPE`、`TANY`、`E1`、`E2`、`SPY`、`CCOMAND`、`CIVAN`、`PTROOP`、`CLEG`、`SHK`、`INIT`、`VIRUS`。其他预设也可组合伏地行为，素材帧覆盖须单独核验。
