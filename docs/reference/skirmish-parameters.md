# 遭遇战包参数与行为核对

[文档目录](../README.md) · [YR-Core 用法](../manual/09-presets-and-examples.md#yr-core) · [画面与 HUD 验证](../milestones/m06-skirmish-acceptance.md)

本页保留数值换算、源码出处与回归入口。当前准入查[三阵营名录](skirmish-roster.md)，未闭环的行为查[实战差异总表](skirmish-behavior-audit.md)。单位注册名见[单位与工时](#单位建筑与工时)，阵营操作见[局内表现与验收范围](#局内表现与验收范围)。

本页描述已有包与各次实测输入。M10 收尾的默认目标以[标准化主表和正式扩展](../milestones/m10-skirmish-acceptance.md#sources)为准。[六个优先场景](../milestones/m10-skirmish-acceptance.md#first-six)记录原有差异，对照[首批实测](../milestones/m10-skirmish-acceptance.md#a1-evidence)查看生效结果。

| 要核对的行为 | 参数、来源与验证入口 |
| --- | --- |
| 开局、生产与收入 | [国家与设施](#facilities) · [工时与别名](#单位建筑与工时) · [采集和电力](#resources) · [实验室与机群](#实验室与机群) |
| 运动、装卸和海战 | [运动与命中面](#m10-3-ab) · [武装直升机](#m10-3-c1) · [运输与吊挂](#m10-3-c2) · [舰载机与潜艇](#m10-3-d) |
| 武器和战场状态 | [防御塔与战损](#defenses) · [伪装与识破](#identity) · [武器与弹头](#武器与弹头) · [辐射与核爆](#辐射光束部署与核爆残留) · [战略技能与在场控制](#战略技能与在场控制) |
| 操控与反馈 | [建筑与地表](#建筑地表和节拍核对) · [三方播报](#eva) · [战术操作](#tactical) · [侧栏与手测](#局内表现与验收范围) |

原版行为以 `ra2-decomp`、词典和 YR 1.001 原始 INI 为核对依据。下文保留早期 `vera-mod-base` 的相对路径，供追溯当时的实现对照。涉及未提交的核爆时序，按[本地复核记录](../milestones/m10-ability-acceptance.md#nuke-timing)区分工作区和合入基线。

**[M6-5h 原版行为核对与测试](../milestones/m06-skirmish-acceptance.md#m65h)**。空指部有四个在图机位，生产入侵者（ORCA，FALC 模型）或韩国黑鹰（BEAG）。两型造价 1200，生命 150 / 200，轻甲，速度 14，ROT 3，视野 8，载弹 1。两者共用飞行与补给原语。

**M6-8a 规则策略**。`YRBuildStructure` 明确按 `BuildSpeed` 计时并使用队列出口。采集路线显式开 `MixResources` 和共享限容。`YRGroundTravel` 将制动下限设为 `0.3`，只在启用终点减速时生效。这些设置属于 Atomic 的预设选择。多人规模与真人对局验收分开记录。

## 建筑、地表和节拍核对

只读对照 `vera-mod-base` 的 `2b49b6823`、原版词典、`artmd.ini` 和 `rulesmd.ini`。以下路径相对参考仓库。素材从本机安装读取。

| 可观察行为 | 对照路径 | Atomic 实现和验收边界 |
| --- | --- | --- |
| 建造场吊臂与常驻灯光 | `src/sim/production/production_placement.rs` → `src/sim/radio/receive.rs` | 蓝图成功落位后原建造场动作播放一次，连续落位重新起播，常驻灯光独立循环。 |
| 兵营、战车厂出厂 | `src/sim/production/production_spawn.rs`、`src/sim/door.rs`、`src/app/presentation/instances/shp.rs` | 兵营从实际出口偏移衔接 6 帧。三阵营车厂 `DeployTime=.044` 分钟，按完整逻辑帧取 39。完工后等待开门，成功放行才有产品实体，出门显示过渡与关门各 39 帧。地面使用 `_1`、`_2`，空中使用 `_3`、`_4` 并按阵营调整层次。已付清产品随厂交接，堵门持续占用本单。 |
| 哨戒炮、油井、苏军精炼厂 | `src/app/presentation/instances/shp.rs` 的建筑绘制点、附属层与炮塔提交 | 炮塔在主体绘制点下移 10 像素，单独处理深度。油井补充抽油机及旗帜。按原图修正精炼厂和苏军车厂深度蒙版位置，主体与附属层在同高度地面上保留可见像素。斜坡、高台遮挡和出厂过渡仍需实机观察。 |
| 矿石、宝石与阵营色 | `src/render/overlay_atlas.rs` → `src/map/theater.rs`、`src/rules/color_scheme.rs` → `src/rules/house_colors.rs` | 按地块素材预设指定资源色板，矿层测试场景深度并在移动实体之前绘制。八组 16 色队色按 HSV 明度和饱和度分级，保留地图照明。测试覆盖色板、队色和单位重叠处的绘制与拾取。 |
| 同号地形变化 | `src/map/theater.rs` → `src/map/tile_variant_selector.rs` | 在地图装配时按连续字母后缀查找同尺寸 TMP，按模板原点和编号稳定选图，雷达与地形同索引。变体与必需图共享预算，优先保留必需图。图案不要求与原版随机序列逐格相同。 |
| 动画与生产计时 | `src/rules/art_data.rs` → `src/sim/game_options.rs`、`src/sim/animation.rs`、`src/app/match_runtime/frame_pacer.rs`、`src/sim/production/factory.rs` | 建筑常驻及工作层按原图 Rate 和 Normalized 换算档位延迟。客户端 0、1 档统一以 60 TPS 为上限，短时落后时在重绘前补逻辑帧。下表为满电单工厂配置帧数，实际墙钟耗时受客户端负载影响。 |

<a id="facilities"></a>

## 阵营、覆盖设施与服务

[十国开局与测试侧](skirmish-roster.md#summary)由 [skirmish.ini](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini) 声明。下表按 [盟军建筑与预置模板](../../crates/engine-client/scenarios/skirmish-pack/rules/buildings.ini)、[尤里设施](../../crates/engine-client/scenarios/skirmish-pack/rules/production/yuri.ini)及[战略与供电规则](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini)核对。四者均为木甲，预置模板不进入待放蓝图状态。

| 注册名 | 造价 / 生命 | 电力 / 视野 | 占地 | 当前入口与效果 |
| --- | --- | --- | --- | --- |
| GATECH | 2000 / 500 | −100 / 6 | 3×2 | 盟军主建筑队列 1242 帧，要求建造厂、战车厂和雷达。可维修、出售及占领。与另两方作战实验室一样，可独立充能力场护盾。 |
| GAGAP | 1000 / 600 | −100 / 5 | 1×1 | 盟军防御队列 594 帧，要求建造厂与实验室。不可占领。落位通电后，`Structure_GapCoverage` 每 15 帧维护 10 格持续遮蔽并重盖敌方探索。 |
| NAPSIS | 1000 / 750 | −50 / 10 | 2×2 | 尤里主建筑队列 594 帧，地图另有 `NAPSIS_OnMap`。供电后提供雷达、反隐及[区域识破](#identity)。普通视野 10 格。反隐和识破都需要已有视野。另以 15 格接收获准的[行动终点与落点预警](../milestones/m10-skirmish-acceptance.md#batch-g)，不授予索敌或目标句柄。主动揭幕单独充能。 |
| NAPSYB | 1000 / 750 | −100 / 10 | 2×2 | 地图预置、用电和环境音。登记个人识破资格，无正探测半径，不提供区域识破或范围圈。 |

裂缝产生器失电后撤销持续遮蔽，不自动恢复已清除的探索。建筑原稿中另有 120 帧定义，实际 `Events` 只挂 `Structure_GapCoverage` 和 `Structure_GapSilence`。参考实现 `src/rules/effect_asset_catalog.rs` 与零售素材中未找到可用的 `GAGAP_A`，包内没有添加替代循环层。

## YR-Core 规则来源

[宿主规则](../../crates/engine-client/scenarios/skirmish-pack/rules/rules.ini)给出每个模板的参数，[yr-core](../manual/09-presets-and-examples.md#yr-core)负责展开。原版词典中的部署、供电、工厂、仓储、周期收益、晋升和围墙概念仅用于核对职责。延续原包的 15 TPS 工时、低电分档，返厂方式按路线声明，晋升按目标价值计算，未引入零售 INI 运行时读取。载具弧线及炮口位置见[运动预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini)。

[三路回归](../../crates/engine-client/tests/yr_core_equivalence.rs)在同一提交上对照明文、挂载库和运行规则包。

<a id="defenses"></a>

## 防御塔、武器与战损表现

下表列出本包直接使用的零售规则与 Atomic 表现选择。施工层与武器效果使用本包的原生配置，不在运行时读取零售规则、音效或美术 INI。原版素材的帧数与名称从本机持有的二进制资产只读核对；实际画面、构建与开火结果以对应自动化验收为准。

| 对象 | YR 规则或素材 | Atomic 包中的行为及边界 |
| --- | --- | --- |
| 光棱塔 `ATESLA` | `Image=GAPRIS`、600 生命、钢甲、1500 费用、−75 电力；`PrismShot` 伤害 120、射程 8、ROF 45、`InvisibleHigh`、`PrismWarhead` | 建造技能走独立 `QueueManager_DefenseQueue`（可与主建筑 `QueueManager_BuildingQueue` 并行），需电厂和雷达资格；放置后只有电力充足才自动攻击。开启 `Remap=House` 与受创换帧；伤害和 11 类护甲倍率照原值，直接效果对应无形弹体；支援来源在实际提交后冷却，支援光线单独绑定。 |
| 磁暴线圈 `TESLA` | `Image=NATSLA`、600 生命、钢甲、1500 费用、−75 电力；`CoilBolt` 伤害 200、射程 7、ROF 80、`Invisible`、`Electric` | 建造技能走独立 `QueueManager_DefenseQueue`，需电厂与雷达；有电或至少两名合格来源时可用。开启 `Remap=House` 与受创换帧；伤害与护甲倍率照原值，电弧为表现层；一名来源可在有电时强化，缺电时需要三名。 |
| 两座塔的启动动画 | GAPRIS / NATSLA 的 `SpecialAnim` 对应 `DelayedFireDelay=28` | `ChargeTime=28` 驱动蓄能。提交前复验目标和供电或有效协作，实际发射才产生开火反馈。 |
| 飞弹与防空弹 | `AAHeatSeeker2` 使用 `DRAGON`；地面 `FlakTProj` 使用 `120MM`，对空 `FlakProj` 为 `Image=none` / `Inviso=yes` | IFV 和两种战机按 `DRAGON` 的 `LineTrailColor=216,216,255` 与 `LineTrailColorDecrement=16` 使用单像素线尾，按逻辑帧采样，未附加 SHP 烟尾。履带车、防空步兵、多功能步兵车和海蝎的地面弹显示无影的 `120MM`，命中播放 `HTRKPUFF`。`FlakProj` 与 `QuadShell` 用 `HiddenBody` 声明显式隐藏，命中分别播放 `SMKPUFF` 和 `PIFFPIFF`。零售主炮的 `Bright=yes` 与本包已移除的着弹橙色点光不是同一机制。 |
| 建筑碎片与残迹 | DebrisAnims 与 MetallicDebris 共 20 种零售 SHP | M6-6c 首批 16 种建筑使用各自的候选表与数量范围。分格爆破和焦痕仍由客户端绘制。M10 将会造成伤害的碎片交给[向量实体和真实接触](../milestones/m10-skirmish-acceptance.md#batch-e)，纯视觉碎片不参与结算。 |
| 步兵死亡 | SA、SSA、HARVWH 为 1，HE 为 2，AP、ORCAAP、FlakWH、FlakTWH 为 3，Electric、PrismWarhead 为 5 | 前两档用步兵自身片段，后两档分别使用 S_BANG34 和 ELECTRO。FLAMEGUY 单独验收。 |
| 建筑受损与维修 | DamageFireOffset、FIRE01/02/03、WRENCH | 普通建筑半血起火，修复超过半血后停止。可维修建筑按友方维修状态显示扳手。 |
| 建筑施工与出售 | `*MK` 主体与影帧，BuildupTime=.06 | 蓝图落地、基地车展开播放施工层。M6-6c 首批 16 种建筑变卖按原片段逆播。收车和战损不触发逆播。缺少战区图时沿用温带回退。 |

原版两塔的音效名分别为 `PrismTowerAttack` 和 `TeslaCoilAttack`。见[原生防御规则](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini)和[音频入口](../../crates/engine-client/scenarios/skirmish-pack/audio.ini)。

通过 CnCNet `-SPAWN` 启动时，`Side=0..4` 使用盟军，`5..8` 使用苏军，`9` 使用尤里。`10` 单列为全科技测试侧。 [规则入口](../../crates/engine-client/scenarios/skirmish-pack/rules.ini) · [开局与地图绑定](../../crates/engine-client/scenarios/skirmish-pack/skirmish.ini)

只读核对 Steam 安装内 YR 1.001 的 `expandmd01.mix` 中 `rulesmd.ini`、`soundmd.ini`，以及 `ra2md.mix/localmd.mix` 中 `artmd.ini`、`evamd.ini`。对照 `vera-mod-base` `2b49b6823` 的国家选择、规则换算和资产投影。遭遇战包运行时读取本包 INI；零售档案用于解析二进制资产和地图的既有外围适配。

<a id="m10-3-ab"></a>

## M10-3 A、B 批运动与命中面

本轮用 YR 1.001 `rulesmd.ini` 与词典的 Jumpjet、Hover、Chrono 和 CellSpread 条目核对参数。行为依据为 `ra2-decomp` 的 `f5139faf`。以下区分参考行为、Atomic 的配置选择与本地实测。批次顺序见[执行计划](../milestones/m10-03-movement-and-payload-design.md)。

| 专题 | 参考调用位置 | Atomic 约束与验证 |
| --- | --- | --- |
| 悬浮 | `src/hover.cpp:88–127,590–629` | `YRHoverTravel` 的净高为 120 leptons，阻尼 40%，直行系数 1.5。相对当前支承面恢复高度，速度倍率归零时下沉，装饰起伏独立。LCRF 在 7 号桥面移动和停车后保持净高。ROBO 断电停止并下沉，复电回升 |
| 传送 | `src/teleport.cpp:395–445,546` | `YRTimedDisplacement` 在提交后才计时，2 格和 9 格分别等待 16 和 48 帧。CMIN 返厂仍用无等待的 `Motion_ReturnShift`，轨迹第 509 帧完成传送 |
| 升空与通行 | `src/jumpjet.cpp:829–940`、`src/fly.cpp:660–789` | `YRVerticalFlight` 采用前瞻一格、达到一半升空高度后平移的包内策略。SHAD 测桥面净空，ORCA 测穿过航点后继续飞行。主动降落、冲量和改降共用支承面选择，先判物理高度，再判通行和占位，满桥不可穿透 |
| 目标与弹道 | `src/techno.cpp:3810–3812`、`src/cell.cpp:4002–4019`、`src/bullet.cpp:446–456` | Ctrl 按当前可见像素优先拾取实体，再选可见表面。保留精确位置与表面编号，未授权目标不能替换已有命令。显式断桥目标作废，已发弹体独立飞行 |
| 局部溅射 | `src/combat.cpp:148–215` | 包内采用连续地形隔离。犀牛炮可命中平地与桥面，桥下同格目标受保护。桥段控制对象显式声明 `Collider.LinkedSurface`，破坏、维修、再破坏均可触发。地空两用弹采用分层筛选，AEGIS、FV 打击空中目标不误伤正下方坦克 |

实战包定向测试 `crates/engine-sim/tests/traversal/pack_surface_orders.rs` 使用明文包和受控地图，计时传送另叠加最小 INI。同一组强攻、悬浮和越桥命令在明文、挂载预设和直接加载运行包三条路径上执行 250 帧，挂载路径开启表现采集，逐帧状态哈希一致。另用 [YR-Core 行为回归](../../crates/engine-client/tests/yr_core_equivalence/field.rs)验证供电切换。运动体与弹体共享帧预算，延期不增加运动年龄。局部溅射按实际触及的表面查找，不分配全图标记表。

A4 留存轨迹与修正结果逐行对比，去除哈希字段后 11 组中 10 组一致。`flak_air_direct` 首差在第 98 帧，跨格预测保留飞行目标高度，弹体初始垂直速度由向下变为向上。第 104 帧仍在同格命中，目标生命由 53 降至 22。V3 首枚发射、最高点、抵达分别在第 63、179、217 帧，无畏首对分别在第 83/92、164/173、195/204 帧。重复运行比较完整记录。A、B 批当时的两套 500 帧黄金回放沿用既有文件，末帧分别为 `26f1b3a6eaed27a9` 与 `e2dc481079c41cf5`。

零售离屏用 `examples/crossings.amap` 和新城市参考图复核。前者校速后第 54 帧 FV 仍在洞外，进入洞口后亮度系数为 0.18。测试按实际位置检查进出洞阴影，到达后才返程，双向共隐藏 60 帧。[新城市参考图](../milestones/m09-map-and-naval-acceptance.md)实测两条隧道路段各隐藏 40 帧，高桥、低桥的在桥读数分别为 87、292 帧。入口轮廓、出口轮廓和正面墙体均做连续像素差分。以上帧数只描述本次命令流。

本轮只验证 A、B 及已有对象。吊运放车、伞降和新增平台的联动留给后续批次。真人手测与远端规模验证另行记录。

<a id="m10-3-c1"></a>

## M10-3 C1 SCHP 空地同一实体

对照 YR 1.001 `src/unit.cpp:1519–1584,2636–2639,5421–5427,5467–5469`、`src/jumpjet.cpp:163–191,207–212,581–665`、`src/techno.cpp:3142–3148`，以及本地 `rulesmd.ini`、`artmd.ini`、`soundmd.ini` 的 SCHP 条目。以下区分规则配置、仿真约束与本次实测。

- **同一实体与形态**。空中 `SCHP` 通过 `SCHP_Deploy` 施加 `State_SCHPDescent` 覆盖运动器，以 2 号方向为请求逐帧旋转到落点，抵达触地占位后由 `OnLanded` 以 `Inherit=InPlace|HealthRatio` 变为 `SCHP_FormDeployed`，保留实体代际、归属、生命比例与 `Rank_Experience`；`SCHP_Undeploy` 变回 `SCHP`。`LandingRadius=0` 禁止落点被占时自动漂移。过渡期间射击被禁，改令可取消下降并复飞。
- **火控与伤害**。`SCHP_Primary`/`SCHP_PrimaryElite` 为 35 SA / 40 SSA、射程 6、ROF 40，`HIND` 共用空中机炮；部署 `160mm`/`160mmE` 为 90 伤害、射程 12、ROF 100、`SCHOPWH`、抛物线弹道，精英两发。空中机炮用 `Muzzle.FireFLH=0,0,50`。部署炮只在 `Motion_Shell160mm` 的弹道上设置前向 210、高 290 leptons，避免再次叠加机身偏移。见[两发实测](../../crates/engine-sim/tests/m10_3_c1_schp.rs)。
- **动画与音频**。`schpdepl.shp` 的 22 帧由 11 帧主体和 11 帧配对影帧组成，`[Layer:SCHP_FormDeployed:Layer_Deploy]` 使用 `YRDeployStripStyle`、主体 0–10 帧、固定 1 帧节拍、`ReplaceBody`、`OnceThenHide`、`When.Replaces=SCHP`、`Shadow=yes`。`State_ChangeStance` 在展开与收起各锁定武器 11 帧，`Weapon_Packing` 标签控制 `Playback=Reverse`。逆播结束后由到期事件原位复飞，出生事件清理标签。机体和影帧随动参考 `src/app/presentation/instances/shp.rs` 的替换层采样。部署和收起使用 `SeigeChopperDeploy`。空中、部署后接收攻击命令的应答分别用 `SeigeChopperAttackAir`、`SeigeChopperAttackLand`。空中机枪与 `SHAD`、`HIND` 共用 `BlackOpsAttack` 的实际开火声，部署后炮击用 `SeigeChopperAttackDeployed`。
- **边界与验证**。`crates/engine-sim/tests/m10_3_c1_schp.rs` 的 7 项纯 INI 集成测试覆盖身份/朝向/生命/军衔、过渡禁射与改令复飞、空中与地面伤害及 ROF、落点被抢重试、封闭地形与展开中销毁、展开中途易主、重复点击与同帧完工交接。`vector_override_transitions` 另固定状态刷新不重置飞行年龄以及地面覆盖在落地同帧到期只交接一次。`crates/engine-client` 的视觉、音频与配置测试验证影条、逆播能力、炮口和音效绑定；`m10_3_c1_pack` 验证包内身份字段与炮口配置。未在本次进行零售窗口像素手测。

<a id="m10-3-c2"></a>

## M10-3 C2 HIND 内载与外吊

对照 YR 1.001 `src/airctype.cpp:171`、`src/aircraft.cpp:1007–1174,1515–1522`、`src/unit.cpp:762–778`，以及包内 `rules/passengers.ini`、`rules/units/soviet.ini`、`sidebar/commands.ini`。以下区分规则配置、仿真约束与本次实测。

- **双载与带载起降**。`HIND` 内舱容量 10、单体尺寸上限 2，外吊容量 1、尺寸上限 6、范围 2 且要求 `Transport_VehiclePassenger`，两套名额独立计数。`Ability_PickUpSling` 通过 `Context=yes` 选定目标、`Approach=Adjacent` 接近复验后执行 `Eff_AttachEntity`；飞行中的 HIND 先飞至目标邻近格并落地再挂接。带内载或外吊的 HIND 可起飞与降落，挂载子级的位置和朝向由母机实际姿态与挂点派生，允许被吊车辆保留车内乘员。挂接期间不保留旧地面占格与视野，且拒绝独立移动、主动技能和独立火控选择。
- **拓扑与延迟关系**。新增 `Cond_Contains(host, child)` 并用于 `[Event:Transport_Disembark]` 条件，延迟卸货只退出仍在原宿主中的乘员；同槽新成员不会因旧计时被误卸。Attach 保存原朝向、Detach 后恢复；预检拒绝重复父级、已有外吊子级的宿主再次被吊、过深或成环以及同桶内宿主/子级争用，宿主销毁时递归清理全链。新 Move 指令只取消尚未完成的接近，已完成挂载随母机保留。
- **独立入口与验收**。`Ability_ExitCarrier` 在同一指令中先立即放车，再延迟 1 帧卸本机步兵；`Ability_ExitSling` 只放车，`Ability_ExitPassengers` 只卸兵。车无落点或空间不足时两类载荷保留，步兵无足够格时余员留舱，车内乘员不变；车辆放下成功后恢复朝向、占格与独立移动。`crates/engine-sim/tests/flight_operations/m10_3_c2_hind.rs`（4 项）、`m10_3_c2_topology.rs`（6 项）覆盖双载顺序、满舱吊车、吊车后装人、载荷组合、阻挡与有限空间、独立入口、延迟关系、槽位复用、环/深度、同桶争用与接近取消；`crates/engine-client` 的 `m10_3_c2_pack` 与侧栏 `c2` 测试验证规则字段、视觉、四个 Orders 按钮与仅 `Ability_ExitCarrier` 绑定 `Deploy`。未在本次进行零售窗口手测。

<a id="m10-3-c3"></a>

## M10-3 C3 嵌套射击与命令权限

对照 YR 1.001 `src/techno.cpp:590–630,1524,3180–3189,3847–3848,10009–10030`、`src/infantry.cpp:4070–4078`，以及包内 `rules/passengers.ini`、`rules/garrisons.ini`、`yr-core/rules/combat.ini`、`sidebar/commands.ini`。以下区分规则配置、仿真约束与本次实测。

- **授权边界**。只有直接载车 `Container.FireFromHost=yes` 且所有外层载位同时允许，乘客才能从直接载车射击孔开火；母机机炮独立，内舱、外吊车体与 IFV 换装炮不自动获得射击权。射手、直接宿主、命令所有者与观察对象分开记录；盟友不继承母机命令，普通攻击不会被升格为强攻。乘客的地面与防空炮独立选敌与冷却，冷却耗尽或候选失效时不轮换、不扣费、不撤销母机命令。
- **炮口与增益**。按母机姿态、挂点、车体和五个 `AlternateFLH` 合成真实三维炮口，`Muzzle.FireFLH` 与轮射时钟归直接载车；射程 +2 与伤害 ×1.2 各只应用一次。`WeaponTrigger` 保存 `origin/port` 并在执行前复验；宿主带子级、容器或外吊时 `fire_port` 拒绝借孔发射。非立即武器施法在执行时快照火力倍率，开放载位蓄力嵌套射击使用同一 ×1.2 规则。
- **失效事务**。炮口锁定、脱挂、宿主损失或失效会取消在途蓄力并退还预付费，同时保留母机原命令；蓄力宿主射击被锁定时不产生伤害或扣费。`Condition`/`collector` 清理了重复的 `MobileFire`/`JoinMobile` 打包入口，测试夹具全部使用当前 Atomic 原生配置。
- **验收**。`crates/engine-sim/tests/m10_3_c3_permissions.rs`（6 项）覆盖母机命令优先级、冷却耗尽与攻击范围，地空射手独立开火，火锁取消蓄力并退款且保留母机命令，脱挂/失主取消在途蓄力并退款，载位排序索引变化复验原授权并退款，以及盟友乘客在开放载位内不得借宿主孔位开火；`m10_3_c3_hostfire.rs`（3 项）覆盖直接载车唯一授权与增益单次应用、嵌套 HIND 外吊内的合法 E1 与直接乘客/车体拒绝，以及五孔随八方向与高度变化。C2 的 HIND 定向、外吊与拓扑回归一并复验。未在本次进行零售窗口手测。

<a id="m10-3-c4"></a>

## M10-3 C4 失主、击落与经验

对照 YR 1.001 `src/techno.cpp:5159–5192,6605–6615`、`src/bullet.cpp:700–709,1015–1019`、`src/rocket.cpp:350–372`，以及包内 `yr-core/rules/veterancy.ini`、`rules/veterancy.ini`、`rules/passengers.ini`。以下区分规则配置、仿真约束与本次实测。

- **共享销毁集合与逐层归因**。`topology_subtree` 沿容器与外吊子边生成稳定排序的销毁闭包，退役清理与经验归因共用同一集合；`Phase::Death` 先提交 `Transport_RescueContents` 等救援结果，再对仍存活的真实损失逐个补一次归因。每个损失只触发一次 `Phase::PostDeal` 到既有晋升逻辑，不伪造二次伤害、不重复触发弹头，也不以清舱数替代损失数。
- **收件优先级**。先验证来源/代际/宿主存活、敌我与可计价值；开放载位中可晋升的直接载车优先于合格射手，无晋升响应的导弹子机沿 `VectorBody.launcher.source` 或拓扑宿主回退到有效可晋升平台。宿主与乘客逐层校验敌我：敌方母机内的盟友乘客不加分，敌方乘客仍独立计分。经验归因不通过 `Source=Source` 重读当前火力；不存在的旧伤害保持丢弃语义。
- **在途弹体与发射快照**。弹体在发射时保存 `LauncherContext` 的射手代际、制导归属与火力倍率；命中时使用该快照来源和火力，即使射手被击落、移除或槽位复用也不取消在途伤害，不向新实体发奖。易主/夺回按命中时的当前归属判定敌我。基础伤害 20、发射时双倍增益在命中前消失仍造成 40 点伤害。
- **验收**。`crates/engine-sim/tests/flight_operations/m10_3_c4_attribution.rs`（4 项）覆盖真实包内 HIND+BFRT+15 名 E1 的 17 份造价（1000+2000+15×200=6000）与安全放车后的 11 份（3000），开放地形 `Transport_RescueContents` 幸存者不入账，母机易主/盟友宿主与敌方乘客逐层拒绝，BFRT 可晋升直接载车优先与无晋升载车回退 E1，以及不可晋升导弹子机回退可晋升平台；`m10_3_c4_projectiles.rs`（4 项）覆盖 4 帧旧弹直击与合法范围伤害各记 200 并晋升造价 50 射手，命中前移除双倍增益或击落射手仍造成 40，移除与槽位复用不取消旧弹且新实体不加分，以及开火后丙接管时敌对加 200、友军击杀加 0，以及夺回后的当前归属判定。`m10_3_a1_gap_repros` 保留一车两人原复现基线并断言 40 XP。未在本次进行零售窗口手测。

<a id="m10-3-d"></a>

## M10-3 D 舰载机与潜艇

行为对照为 `ra2-decomp` 的 `f5139faf`、YR 1.001 的 `rulesmd.ini` 和词典的 `DecloakToFire`、`SensorsSight` 等条目。下表按模拟行为列证据。机位时间、可见性和伤害的断言不替代真人画面验收。

| 专题 | 实现边界 | 回归入口 |
| --- | --- | --- |
| D1 扫射 | `YRStrafingRun` 用普通连发与 `CostScope=Operation` 组合五次投放，首发提交扣一份载弹。取消、暂停与失去目标复用技能生命周期。ORCA、BEAG 继续逐发计费，出发时就对准航路 | `engine-sim/tests/flight_operations/m10_3_d1_operation_cost.rs`、`engine-sim/tests/flight_operations/m10_3_d1_strafe.rs` |
| D2 机位 | `src/spawnmanager.cpp:171–252` 按宿主判断放行间距。航母三槽、驱逐舰一槽，10 帧调度、20 帧间隔。入库移出空间索引，150 帧服务事件补弹和治疗。损失后分别等 600、400 帧，换主重算实际损失，不接受手工生产补机 | `engine-sim/tests/m10_3_d2_service.rs`、`engine-client/tests/pack_operations/m10_3_d2_pack.rs` |
| D3 探测 | `src/techno.cpp:457–533` 与 `src/bullet.cpp:398–415`。视野和传感半径分别计算，传感器严格小于半径。保持授权的鱼雷可续追，失探后冻结最后合法坐标，不借此获取新视野。驱逐舰可响应友方探测，航母需要 25 格内显式指令 | `engine-sim/tests/flight_operations/m10_3_d3_underwater.rs`、`engine-client/tests/pack_operations/m10_3_d3_pack.rs` |
| D4 巡航导弹 | `src/rocket.cpp:148–247` 与 `src/spawnmanager.cpp:368–395`。雷鸣对陆 8–20 格，每枚先等 20 帧再抬升 100 帧，每帧 1 lepton。离架提交帧 R 起独立计算 R+80 补弹。这个起点是本项目明确选择。已离架弹保留目标格 | `engine-client/tests/m10_3_d4_pack.rs`、`engine-client/tests/m10_3_d4_pack/lifecycle.rs` |

`src/weapon.cpp:88,158` 将 `DecloakToFire` 缺省置真，`src/techno.cpp:3282` 与 `src/unit.cpp:649–653` 处理显形。鱼雷显式关闭，`CruiseLauncher` 沿用缺省。实战包在发射提交时撤下隐蔽标签，保留水下目标类别。`CloakDelay=.02` 换算为 18 帧，武器恢复为 50 帧，状态按较长的 50 帧重置。这是重隐窗口的近似，未模拟原版逐阶段淡入淡出和持续锁敌时的全部重隐条件。

`BurstDelay` 是武器两次提交的间距。现有无畏 9 帧、雷鸣 1 帧属于预设的齐射节奏，不能解释为原版普通平台的 20 帧管理器计时。可回收机位由 `Service.Dispatch` 和 `Service.Release` 调度，一次性导弹由 `LaunchLink` 保留槽位，物理离架和重装按各自运动与提交时间计算。未对一次性导弹宣称完整复刻原版子机调度。

<a id="m10-3-cd-check"></a>

### C、D 批的本地证据与边界

| 检查 | 本轮结果 |
| --- | --- |
| 仿真与实战包 | 名称以 `m10_3_c`、`m10_3_d` 开头的测试目标共 83 项通过。另由[三路运行](../../crates/engine-client/tests/yr_core_equivalence/motion.rs)对比明文、挂载预设和已编译运行包的逐帧状态 |
| 真实素材 | `hind.hva` 仅一帧，图标使用 `hindicon.shp`。部署态 `schd.vxl` 使用自身的阴影部件。零售测试首轮 62 项通过，修正素材和登记数后复跑失败的 14 项及未运行的 2 项，全部通过 |
| 统一战区 | [外观预设编译](../../crates/engine-client/src/visuals/tests/discovery.rs)分别核对包内零售素材，另用[混排离屏回归](../../crates/engine-client/src/window/visuals/mixed_tests.rs)验证多集合共用地图、区域外观、拾取与残影 |
| 确定性 | [固定场景与首差说明](testing-and-replays.md#test-flow)记录当前格式的黄金录像与两条本地规模摘要。没有执行远端双平台组合或真人窗口复测 |

**五维自审**。扫射复用技能费用，机位维护复用周期效果，调度受工作预算限制。降落朝向、失探和机位维护由原生规则组合。原版行为对照保留潜射重隐和齐射间隔的近似说明。去除重复维护路径和开发格式版本字段。玩家卸载操作及作者侧的服务、扫射预设按各自用例验证，视觉手感留给真人复测。

## 单位、建筑与工时

费用、血量、护甲和视野来自注册段，建筑尺寸来自 `artmd.ini` 的 `Foundation`。灰熊和美国大兵沿用原版登记 ID，图像名分别见 `[MTNK] Image=GTNK` 和 `[E1] Image=GI`，苏联工程师对照 `[SENGINEER] Image=ENGINEER`。原生字段 `SpeedPerTick`、`TurnSpeed` 直接填写每帧格数和每帧圈数；遭遇战 `YRGroundTravel`/`YRHoverTravel` 的 `Speed` 按原版 0–100 限幅后乘 256 整除 100 并封顶 255，写入 lepton/帧（256 leptons/格），`TurnRate` 除以 256 写入 `TurnSpeed`。步兵、舰船、悬浮、Jumpjet 与固定翼的共享运动器直填校准后的 `SpeedPerTick`；武器与分段发射预设按每帧 1/64 格换算并封顶 63.75（255 leptons/帧）。 [移动器刻度](../manual/03-movement-and-pathfinding.md#locomotor-scales)

**M10-3 A4 速度与悬浮**。地面基础值经 `Calc` 写入 `YRGroundTravel`/`YRHoverTravel`；HTNK 为 15、MTNK 17、履带车 10、海蝎/驱逐舰/光棱等共享直填运动器均按零售速度。Jumpjet 按单位 `JumpjetSpeed`/`JumpjetClimb`/`JumpjetTurnRate`/`JumpjetHeight` 区分：JUMPJET/SHAD/SCHP 巡航 30 leptons/帧、ZEP 5、DISK 16；HIND 已接入，`SpeedPerTick=0.15625`、`LiftRate=0.1953125`、`PreferredHeight=1.953125`，对应 40/50/500 leptons。固定翼 `Motion_StrikeFlight` 巡航 35 leptons/帧（原 14 点换算），`MinSpeedPerTick` 与 `Thrust` 为 3.5 leptons/帧。武器 AEGIS 76.5 超过预设上限，按 63.75 即 255 leptons/帧封顶，其余预设弹速（V3 38、无畏 46 等）保持零售换算值。传送恢复、悬浮与飞行净空见[实战包回归](#m10-3-ab)。

工时以 15 TPS 的逻辑时钟取整。原版基础系数为 `[General] BuildSpeed=.7` × 900 帧/分钟 ÷ 1000，应用显式类型倍率与围墙倍率 3。对照 `vera-mod-base/src/sim/production/factory.rs` 的 `type_base_build_time` 和 `time_to_build`；按 `build_step_rate` 将总帧数除以 54，向下取整后限制在 1 到 255，再乘 54 写入包内工时。Atomic 队列仍按完整逻辑帧计时。

| 单位（Atomic / YR） | 费用 | 血量 | 护甲 | 视野 | Speed / ROT | 基础工时（帧） |
| --- | ---: | ---: | --- | ---: | --- | ---: |
| E1 | 200 | 125 | None | 5 | 4 / — | 108 |
| E2 | 100 | 125 | Flak | 5 | 4 / — | 54 |
| ENGINEER / ENGINEER、SENGINEER | 500 | 75 | None | 4 | 4 / — | 270 |
| MTNK | 700 | 300 | Heavy | 8 | 7 / 5 | 648 |
| HTNK | 900 | 400 | Heavy | 8 | 6 / 5 | 702 |
| FV | 600 | 200 | Light | 8 | 10 / 5 | 378 |
| HTK | 500 | 180 | Heavy | 8 | 8 / 5 | 270 |
| CMIN、HARV | 1400 | 1000 | Medium | 4 | 4 / 5 | 864 |
| AMCV、SMCV | 3000 | 1000 | Heavy | 6 | 4 / 5 | 1890 |

| 建筑 | 费用 | 血量 | 护甲 | 视野 | 电力 | 占地 | 基础工时（帧） |
| --- | ---: | ---: | --- | ---: | ---: | --- | ---: |
| GACNST、NACNST | 3000 | 1000 | Concrete | 8 | 0 | 4×4 | 基地车部署 |
| GAPOWR | 800 | 750 | Wood | 4 | +200 | 2×2 | 486 |
| NAPOWR | 600 | 750 | Wood | 4 | +150 | 3×2 | 378 |
| GAREFN、NAREFN | 2000 | 1000 | Wood | 6 | −50 | 4×3 | 1242 |
| GAPILE | 500 | 500 | Steel | 5 | −10 | 3×2 | 270 |
| NAHAND | 500 | 500 | Steel | 6 | −10 | 2×2 | 270 |
| GAWEAP、NAWEAP | 2000 | 1000 | Wood | 4 | −25 | 5×3 | 1242 |
| GAAIRC / AMRADR | 1000 | 600 | Steel | 5 | −50 | 3×2 | 594 |
| GADEPT | 800 | 1200 | Wood | 5 | −25 | 3×3 | 486 |
| NADEPT | 800 | 1200 | Wood | 5 | −20 | 4×3 | 486 |
| NATECH | 2000 | 500 | Wood | 6 | −100 | 3×3 | 1242 |
| NANRCT | 1000 | 1000 | Concrete | 5 | +2000 | 4×4 | 594 |
| NARADR | 1000 | 1000 | Wood | 10 | −50 | 2×2 | 594 |
| GAPILL、NALASR | 500 | 400 | Steel | 7 | 0 | 1×1 | 270 |
| GAWALL、NAWALL | 100 | 300 | Concrete | 1 | 0 | 1×1 | 162 |
| CAOILD | — | 1000 | Steel | 6 | 0 | 2×2 | 地图放置 |

<a id="resources"></a>

### 矿业、入账与供电

盟军矿车容量 20，苏军矿车容量 40。普通矿每份 25，宝石每份 50，两种货物共用车容量。矿厂放置后免费出对应矿车。中立油井首次占领奖励 1000，之后每 100 逻辑帧收入 20。占领收入参考 `src/sim/credit_income.rs`。

尤里矿场由 `YAREFN` 与 `SMIN` 共用五名矿工。每人可携带 4 份，交矿后等待 25 帧，战损补员间隔 500 帧。收放时保留从属关系。详见[尤里矿业原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/economy/mining.ini)。以下泊位和卸矿车型专指盟苏矿车。

- **采集**。对照 `src/sim/miner/miner_system.rs` 的采集阶段，抵达目标矿格后每 19 逻辑帧采一份。路过矿格不采。地图每格初始最多 12 份。采完一格，半载车在曼哈顿距离 6 格内继续找矿，满载或找不到余矿便返厂。搜索从近到远，同格优先当前矿种。出生与交货后允许自动找宝石。普通矿每 660 帧尝试生长、2200 帧尝试扩散，候选率 6%，宝石关闭两项。
- **泊位**。对照 `src/sim/miner/miner_dock.rs`、`src/sim/miner/refinery_dock.rs` 和 `src/app/input/context_order_retail_entry_tests.rs`。CMIN 离入口 50 格以内尝试占位传送，超距先驶近。HARV 地面驶回。选中有货的矿车，指向己方可接收矿厂会显示进入光标，可以提前交货。自动调度使用同一入口的占格与重试，未实现严格先到先服务。入口在矿厂锚点偏移 `(4,1)`，车头朝外，车身用 10 帧倒至 `(3,1)`，逻辑占格留在入口，卸货后向前驶出让出泊位。
- **卸矿**。对照 `src/app/presentation/instances/foot_depth.rs` 的卸货车型替换、`src/sim/world/building_anim.rs` 的特殊动画与 `src/app/presentation/instances/shp.rs` 的绘制。倒车结束后以 `cmon` / `horv` 替换车身，矿厂播放 `ggrefnor` / `ngrefnor`。为了播完 19 帧图，卸货时间取 19 逻辑帧，较参考的 15 帧等待多 4 帧。入口停稳并对正后，含倒车合计 29 帧。对正按 `GroundTravel.TurnRate` 逐帧推进，转向耗时另计。占格保留在入口，倒车位移只影响画面。货物在结算时直接转为资金。
- **仓灯**。`src/sim/building_art_storage.rs` 按实际库存选择四档灯图。普通模式没有留存在矿厂的库存，故使用 L1 空仓灯。载货量显示在矿车上，停靠和玩家资金不会点亮满仓灯。可选 [Storage](../milestones/m10-02-economy-and-garrisons-acceptance.md) 按每厂 200 份累计，盟军最高 L3，苏军最高 L4。
- **装甲驻防**。`NATBNK` 占 2×2，造价 400，限一车，伤害与攻击速度倍率 1.3，射程增加 2 格。入位期间禁射。详见[进驻演示和验证边界](../milestones/m10-02-economy-and-garrisons-acceptance.md)。
- **验收**。纯 INI 测试覆盖混装容量、跨格采集、提前交货、泊位竞争、空场离开、阵营隔离和到账时点。三路规则对照在工程师进场后核对 40 单位满载交货，再验证兵营拒绝手动断电、雷达断电与恢复改变电力需求。倒车位移与朝向有客户端测试，实际地图上的坡地、遮挡和转向衔接仍需窗口手测。

工时每 15 帧采样一次。满电倍率为 1，低电按有效供需比限制在 0.5 至 0.8，强制停电取下限。默认工厂按标准包限制手动开关。[可切换工厂覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/switchable-factories.ini)中的手动断电会立即停工。同一所属方按建造厂、兵营、车厂、船厂分组，每多一座已落位且接通的同组设施，剩余工时乘 0.8。已完成工时和已付出厂的开门计时保持不变。雷达要求电力和已放置的空指部或雷达站。机枪碉堡可在低电时射击，哨戒炮虽为零耗电，仍依原版 `Powered=yes` 停火。

## 战斗规则、老兵晋升与局内玩法原语

- **高地与斜坡**：本包不再配置虚构的高差伤害、射程倍率或统一上下坡倍率。零售高差射程是仅对指定抛射体生效、带上限的射程增量；Atomic 的全局倍率表无法准确表达。原版下坡处理还受移动器与速度上限影响，本包现未作等价实现。
- **载具受创与树木**：本包有 11 个实体模板显式挂载 `State_VehicleDamagedSpeed`，在 50% 血量时移速 ×0.75；原版参考实现将该倍率用于 Drive/Ship 的受损移动器（`src/sim/pathfinding/terrain_speed.rs`）。Atomic 的状态覆盖范围与原版各移动器尚未逐项验证。[M9-2 地图对象](../milestones/m09-map-and-naval-acceptance.md#m9-2)中 36 种树及 24 种其他可毁地形沿用 200 生命和木甲，无自动引燃。3 种矿柱单独配置产矿，无生命组件。四组 `HTNK`、`NACNST`、`GAWEAP`、`NAWEAP` 烟雾点粒子仅按零售偏移近似；其他对象也可能有原版烟雾，尚未逐项还原。
- **三阶老兵晋升与 FFA 胜负结算**。受训对象击败合格敌方资产时，以其标准造价乘新兵、老兵、精英各自的 1、2、3 倍累计 `Rank_Experience`。自身标准造价的 3 倍与 6 倍为晋级线。见[经验与武器切换](../../crates/engine-client/tests/yr_core_equivalence/armament.rs)。允许跨级，E1 部署与收起继承经验。友军、树木与中立装饰不给分。可训练的碾压者按接触结算一次，塔、工程师及超时空矿车不挂晋升。开局、同盟和胜负按[两种模式](../milestones/m10-skirmish-acceptance.md#modes)核验，`Economy_NeutralHouse` 不参与。
- **并行生产与集结点**。建筑与防御分别使用 `QueueManager_BuildingQueue` 和 `QueueManager_DefenseQueue`。工厂按默认出口或重设的集结点派发产品。按钮排序由 `SortWeight` 配置。当前生产范围见[名录](skirmish-roster.md#playable-roster)。

<a id="identity"></a>
## 伪装、幻影与识破

M10 收尾 B5 的配置取自[标准化主表及正式扩展](../milestones/m10-skirmish-acceptance.md#sources)。下表源码路径相对 `ra2-decomp`，实战配置见 [YR-Core 身份预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/identity.ini)和[伪装规则](../../crates/engine-client/scenarios/skirmish-pack/rules/identity.ini)。外观只改变观察结果和索敌许可，原实体保留所有权、占位、生命与控制权。

| 行为 | 标准化 INI 与源码 | 实战口径 |
| --- | --- | --- |
| 间谍换装 | `AlliedDisguise`、`SovietDisguise`、`ThirdDisguise`、`MakeupKit`、`Snapshot`。见 `src/techno.cpp:711–721`、`src/bullet.cpp:1004–1007`、`src/infantry.cpp:3789–3836` | 十国间谍按所属阵营默认显示 E1、E2 或 INIT。成功复制可见敌方步兵当时的外观与所属色，目标已有伪装时复制那层外观。立即生效，不造成伤害，冷却 100 帧。目标离场或槽位复用不改变已复制的外观。 |
| 心控与换装 | `SPY` 未声明心控免疫。见 `src/infatype.cpp:159`、`src/techno.cpp:3302`、`src/capturemanager.cpp:146–175` | 间谍保留 `Control_Susceptible` 资格。换装无法阻止具有识破能力的射手在有效距离内施加心控。实战包用 `OnOwnerChanged` 按当前所属方重发默认制服，覆盖接管和归还。 |
| 识破与下令 | `DetectDisguise`、`AttackCursorOnDisguise`。见 `src/techno.cpp:1869–1876,4336–4391`、`src/unit.cpp:5284–5295` | 敌人伪装为友军或无主树木时，普通射手不会主动索敌，仍可手动指定合法目标。第三方眼中的敌对制服仍可引起攻击。ADOG、DOG、YADOG、YDOG、PTROOP、YURI、YAPSYT、NAPSYB 持有 `Disguise_Identify`，仅用于自身已有技能的目标判定，不向其他射手共享，不授予反潜或武器。 |
| 范围侦测 | `NAPSIS` 的 `SensorArray` 与 `SensorsSight` 对应反隐，`DetectDisguise` 与 `DetectDisguiseRange` 对应识破。见 `src/building.cpp:3324–3329,8120–8139,8163–8181`。移动传感器见 `src/foot.cpp:1662–1673,3798–3849` | `NAPSIS` 和 `NAPSIS_OnMap` 在落位、接通且供电正常时分别以 `Vision.Sensors` 和 `Vision.IdentityRadius` 查询。两者均从建筑中心格按距离严格小于 15 格计算。视野仍为 10 格。失电或关机停止探测，重叠区保留其他有效来源。主动技能 `PsychicRevealSpecial` 另行选点，不周期免费揭雾。意图信号独立使用 15 格三维含边界判断，见[行动线与落点](../../crates/engine-client/tests/yr_core_equivalence/identity/signals.rs)。 |
| 幻影坦克 | `DefaultMirageDisguises`、`InfantryBlinkDisguiseTime`、`DisguiseFakeBlinkTime`。见 `src/unit.cpp:3829–3831,5316–5358`、`src/techno.cpp:4986–4991,9401–9418` | 静止时从 TREE01–04 等权选树，移动时显示真身。普通和精英武器开火分别闪现 15 和 5 帧，闪现本身不开放自动索敌。同一表面相邻的敌方地面步兵使其暴露，最后一次接触后维持 20 帧。非致死命中按实际损血量的两倍计暴露帧数，邻接与受伤复用一只可重置计时器，恢复时重抽树形。 |

[武器原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/allied.ini)中，`MirageGun` 和 `MirageGunE` 的基础伤害为 100 / 150，射程 7 / 9，基础间隔 70 / 80 帧。两者都使用 `MirageWH`，按 `InvisibleLow` 直接结算地面命中。普通、老兵和精英对 PCV 实测单发损血 100、110、165，连续两发间隔 70、70、48 帧。精英间隔已计入 `VeteranROF=0.6`。晋升换武器沿用同一个冷却键，击杀当帧仍按实际发射的武器闪现。

**验收边界。** [身份用例](../../crates/engine-client/tests/yr_core_equivalence/identity.rs)、[幻影武器用例](../../crates/engine-client/tests/yr_core_equivalence/mirage.rs)和[潜艇探测用例](../../crates/engine-client/tests/yr_core_equivalence/naval.rs)按观察方检查授权、换装、战斗与舰船跨格识别。行为用例逐帧比较明文、挂载预设、运行包三路哈希。资格清单和剥离后的技能、音效与炮口另做静态绑定检查。伪装光标取 `extenginerules.ini` 的 `Disguise` 首帧 199，`src/mouse.cpp:179–187,572` 中速率为零时停在首帧。换装成功才触发 `soundmd.ini` 的 `SpyAttack`。本批不以这些测试代替窗口手测。己方及同盟稳定显示真身，不复刻原有周期闪烁和个别跳帧检查。幻影武器的上述伤害和射程证据仅覆盖平地，未据此认定高差与遮挡等价。

## 武器与弹头

| 原版武器 | 使用者 | 伤害 | ROF（帧） | 射程（格） | 弹头 | 原版弹体 / Speed |
| --- | --- | ---: | ---: | ---: | --- | --- |
| M60 | E1 | 15 | 20 | 4 | SA | InvisibleLow / 100 |
| Para | E1 部署 | 25 | 15 | 5 | SSA | InvisibleLow / 100 |
| M1Carbine | E2 | 15 | 25 | 4 | SA | InvisibleLow / 100 |
| 105mm | MTNK | 65 | 60 | 5 | AP | Cannon / 40 |
| 120mm | HTNK | 90 | 65 | 5.75 | AP | Cannon / 40 |
| HoverMissile | FV | 25×2 | 50 | 地 6、空 10，最小 1 | HE | AAHeatSeeker2 / 40 |
| FlakTrackGun | HTK 对地 | 25 | 25 | 5 | FlakTWH | FlakTProj / 50 |
| FlakTrackAAGun | HTK 对空 | 35 | 25 | 10 | FlakWH | FlakProj / 100 |
| Vulcan2 | GAPILL | 50 | 26 | 5.5 | SA | InvisibleLow / 100 |
| Vulcan | NALASR | 50 | 26 | 5.5 | SA | InvisibleLow / 100 |
| 20mmRapid | HARV | 30 | 20 | 5.5 | HARVWH | InvisibleLow / 100 |

`Verses` 各列均为百分比，顺序为 None、Flak、Plate、Light、Medium、Heavy、Wood、Steel、Concrete、Special1、Special2。

| 弹头 | None | Flak | Plate | Light | Medium | Heavy | Wood | Steel | Concrete | Special1 | Special2 | 半径（格） | 外沿倍率 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| SA | 100 | 80 | 80 | 50 | 25 | 25 | 75 | 50 | 25 | 100 | 100 | — | — |
| SSA | 100 | 100 | 100 | 60 | 40 | 40 | 75 | 50 | 25 | 100 | 100 | — | — |
| HARVWH | 100 | 80 | 70 | 50 | 20 | 20 | 20 | 15 | 10 | 400 | 100 | — | — |
| AP | 25 | 25 | 15 | 75 | 100 | 100 | 65 | 45 | 60 | 60 | 100 | 0.3 | 0.5 |
| HE | 100 | 100 | 100 | 70 | 70 | 35 | 75 | 40 | 20 | 80 | 100 | 0.5 | 0.5 |
| FlakTWH | 150 | 125 | 100 | 60 | 10 | 10 | 30 | 20 | 10 | 100 | 100 | 1 | 1 |
| FlakWH | 150 | 80 | 50 | 100 | 100 | 20 | 0 | 0 | 0 | 100 | 100 | 1 | 0.1 |

灰熊、犀牛的零售 `Cannon` 和防空履带车对地的 `FlakTProj` 都启用 `Arcing`。两种坦克的 `PrimaryFireFLH` 为 `170,0,100`（标准表 `artmd.ini:826,899`），防空履带车的两套 FLH 为 `65,0,220`，IFV 基础导弹用 `Weapon1FLH=64,48,180`。Atomic 按 256 leptons/格换算并以瞄准方向旋转炮口偏移。原版 `Gravity=6` 换算为每帧每格 `0.0234375`；地面炮弹用距离求解定点弧线，沿用地形碰撞和范围衰减。坦克炮弹以本体 SHP 遮罩绘制地面阴影，对地防空炮沿用原版 `Shadow=no`。导弹使用制导运动，透明的对空防空弹保持直线，M60 和 Vulcan 等即击武器沿用固定 ROF。

发射坐标按 `ra2-decomp` 的 `src/techno.cpp:590–636`、`src/building.cpp:161–164,7452–7475` 核对。固定挂点用 [YRFixedMuzzle](../../crates/engine-client/scenarios/skirmish-pack/yr-core/rules/movement.ini) 换算，只有炮管偏移随瞄准方向旋转。Atomic 的自动弧线支持飞行时间倍率、移动目标提前量和陡坎容差。HTK 两套发射点先沿车身移动 −80 lepton，再按瞄准方向叠加 FLH。FV 两发横向交替。散布与地形阻挡采用可调的近似。详见[实测与边界](../milestones/m06-skirmish-acceptance.md)。

<a id="eva"></a>

## 音乐和三方播报

[EVA 事件路由](../../crates/engine-client/scenarios/skirmish-pack/audio/eva.ini)按本地观察方的 `Side` 选择录音。尤里样本另见[服务音效](../../crates/engine-client/scenarios/skirmish-pack/audio/services.ini)。下表列出六种常用事件，未匹配的编号使用各事件的默认 `Sound`。

| 局内提示 | 盟军 0–4 | 苏军 5–8 | 尤里 9 |
| --- | --- | --- | --- |
| Building 开始建造 | ceva052 | csof052 | cyur052 |
| Ready 建筑完成 | ceva048 | csof048 | cyur048 |
| Ready 单位就绪 | ceva062 | csof062 | cyur062 |
| Funds 资金不足 | ceva050 | csof050 | cyur050 |
| LowPower 电力不足 | ceva053 | csof053 | cyur053 |
| BaseUnderAttack 基地遇袭 | ceva054 | csof054 | cyur054 |

只读比对 `theme.ini`、`thememd.ini` 后选用四首战场音乐，循环顺序为 Grinder → Drok → BrainFre → HM2。Grinder 和 HM2 来自 `theme.mix`，其余来自 `thememd.mix`。逐项通过客户端无设备解码，语音来自 `audiomd.mix`。原版 INI 仅供开发核对。声像沿用投影视口与默认 10 格衰减范围，远侧声道限幅是 Atomic 的混音选择。参考调用路径见[路线图](../roadmap.md#m6-7b)。

<a id="tactical"></a>

## 战术操作与绘制对照

| 项目 | 零售素材与参考实现 | 遭遇战包实际接入 |
| --- | --- | --- |
| 光标 | `mouse.sha` 配 `mousepal.pal`。选择 18，移动 31，攻击 53，采集 58，部署 110，八向滚屏 2–9 | [光标配置](../../crates/engine-client/scenarios/skirmish-pack/visuals/hud/cursors.ini)声明 44 个片段，独立绑定工程师维修 150–169、按钮修理 170–189、变卖 129–138。修理和变卖每帧 64 ms。允许或禁止切换供电分别用静态 339、384。 |
| 单栋供电 | `Power`、`Powered`、`TogglePower` 与 Ares 命令 | 按 `B` 后点选本方可控建筑，再次操作恢复。已付订单暂停并保留，易主恢复接电，新旧两方各结算一次。图标颜色和权限见 [E23](../milestones/m08-combat-acceptance.md#m8-e23-tools)。 |
| 军衔 | `pips.shp` 的 14 / 15 帧，配 `palette.pal`。参考实现按实体类型定位 | `Badge_Veteran` / `Badge_Elite` 分别绑定公开标签 `Rank_Veteran` / `Rank_Elite`，车体中心偏移 `(10,6)`，步兵中心偏移 `(5,2)`。迷雾遮挡时不展示。 |
| 矿车载荷 | `pips2.shp` 的 0 / 2 / 5 帧分别为空格、矿石、宝石，配 `palette.pal` | `CMIN` 和 `HARV` 复用采集循环已编译的计数器。以车体中心偏移 `(-15,10)` 为首格，选中或悬停己方及可见盟友时显示五格，间距 4 像素，宝石优先。 |
| 集结点 | 本方选中工厂显示所属方颜色虚线 | 兵营和战车厂显示默认出口目标，重设后取最新目标。取消选择、目标不可见或工厂销毁即撤下。旗标尺寸与线型在 `[RallyLine]` 中声明。 |

默认左键选择及下令，右键退出当前工具或取消选择。右拖按偏移持续滚屏，回到按下点或松开即停。选择与下令、取消和滚屏分别改绑。参考源码路径、离屏测试和手测记录见[路线图](../roadmap.md#m6-7a)。

## 局内表现与验收范围

- 侧栏使用四个常驻生产页（基础建筑与防御分别走 `QueueManager_BuildingQueue` 与 `QueueManager_DefenseQueue` 并行队列），生产按钮显示就绪后再进入建筑放置（放置中启用光标实时建筑幽灵预览并屏蔽原始占位符）。生产图标优先使用零售 `Cameo`。包内 `ui-layout.ini` 组织阵营资金牌、顶部外交图标（查看关系）和选项按钮（`Options` -> `ToggleOverlay(Widget_SettingsOverlay)`）、上条雷达框、维修变卖和页签的中板、生产轨道、随整行排布的尾板与滚动箭头、竖向电力表。生产进度、取消与暂停继续使用现有队列观测与命令。Esc 菜单保留设置和选中对象的技能入口。包内 `hotkeys.ini` 显式配置默认快捷键、滚屏与缩放偏好；`audio.ini` 按建筑与单位区分三方 EVA 完成语音、`BaseUnderAttack` 警报、EVA 去重/冷却及防御与油井/围墙摧毁音效。安装素材可用时从对应阵营档案读取图像，图像按钮缺少素材时显示文字。 [布局原稿](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini) · [热键配置](../../crates/engine-client/scenarios/skirmish-pack/hotkeys.ini)
- 局内参考核对：`vera-mod-base/src/app/input/gadget_input.rs` → `src/app/input/dispatch/sidebar.rs` 中外交按钮请求外交界面；`src/sim/combat/projectile_delivery.rs` → `src/app/match_runtime/sim_tick.rs` 创建导弹线性拖尾；`src/sim/particles/spawn.rs` 按对象和受损状态维护烟雾；`src/app/match_runtime/eva_producers.rs` → `src/app/match_runtime/sound_dispatch.rs` 派发 EVA。只读核查零售规则和美术数据确认 `DRAGON` 拖尾色及步兵 Die2 帧，自动化覆盖双方画布配置、命中、表现配置与正版素材解码，不等同真人操作或音频设备播放验收。
- SHP 参考 `vera-mod-base/src/render/sprite_atlas.rs`，VXL 部件和姿态参考 `src/render/unit_atlas.rs` 与 `src/map/voxel_pose.rs`，声音触发参考 `src/app/match_runtime/sound_dispatch.rs`。素材绑定依据零售注册、序列及实际档案，配置沿用 Atomic 自有锚点、深度、阴影和音频 cue。
- 基地车由本方战车厂重造，盟苏需要对应维修厂，尤里需要回收站。盟苏维修厂已接通[实际入坪、按次维修与盟友付费](../../crates/engine-client/tests/yr_core_equivalence/repairs.rs)。美国 `AMRADR` 与其他盟军 `GAAIRC` 均有四个机位，美国另有伞降支援。车厂训练工时以外另有 39 帧放行等待。建造需邻接有效基地，待放蓝图不揭雾。维修按步计费，工程师可点击目标自动接近。IFV 使用[真实乘员与共享冷却](../milestones/m10-01-architecture-acceptance.md#crew)。有基地的短局按 `Match_BaseAsset` 判定，长局和无基地局按 `Match_Asset` 判定。墙及油井不计入存活资产。最终仅剩一个活跃同盟时该组共同获胜。电脑槽位自主建设沿用当前 CnCNet L1 的能力范围，基础包尚未提供 AI 建设脚本。
- [M6-6c 实战绑定、夹具和验收范围](../milestones/m06-skirmish-acceptance.md#m66c)单列记录。[M6-6d 离屏核对](../milestones/m06-skirmish-acceptance.md#m66d)覆盖四组八向机枪、单图火光、双发偏移、碎片落地与死亡动画。[实战对象接线表](../milestones/m06-skirmish-acceptance.md#live-bindings)列出按弹头选取的瞄准点动画、`TIRE`、电厂专用爆炸、战机语音和矿厂储量档位的边界。三种工程师共享服务预设，招募和语音按国家区分；正版音频包中缺少的 IFV 选中变体 `vifvseg` 由同组可用变体覆盖。
- 人工窗口验收使用 `(2) The Alamo`、`GameSpeed=2`，两分钟内检查开局、基地车部署、建造放置、上电、开矿、步坦生产和雷达。出现异常使用 `F9` 记录。 [手测清单](testing-and-replays.md#playtest)

### `vera20k` 侧栏调用链复核

- 在 `vera20k` 主分支 `41076a0f` 与 `vera-mod-base` `2b49b6823` 核对本地阵营到布局的选择路径。`sidebar_layout_spec` 先选阵营主题和构件尺寸，再应用 `veraui.ini` 与玩家列数。一个阵营可以选择自己的边缘、命令栏位置与额外生产网格。 [主题与布局选择](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/app/presentation/sidebar_render.rs#L244) · [阵营布局示例](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/docs/examples/veraui.ini)
- `sidebar_chrome` 解析阵营档案中的雷达、页签和框体纹理。`sidebar_build` 组装生产槽背景、图标、表盘和电力条，输入分派独立处理页签、生产和滚动。上游实验六页还要求选项打开、匹配的美术与横向页签。本遭遇战包的验收范围为四个基础生产分类。 [阵营素材查找](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/render/sidebar_chrome.rs#L133) · [侧栏绘制](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/app/presentation/sidebar_build.rs#L48) · [侧栏输入](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/app/input/dispatch/sidebar.rs#L872)
- 早期验收记录的六槽底栏已被标准包 `uimd.ini:31–38` 替代。[当前配置](../../crates/engine-client/scenarios/skirmish-pack/ui/command-bar.ini)依次是编队一至三、空位、警戒、部署、攻击移动、停止、空位、规划、空位、同类选择、欢呼。规划保留禁用提示，多人布局末尾另加信标。单机信标可按 J。信标上限和操作证据见 [F 批](../milestones/m10-skirmish-acceptance.md#batch-f)。
- `-SPAWN` 自动发现包内画布，按 CnCNet 国家编号选盟军、苏联或尤里主题。底栏展开时从左端收起，收起后从右端展开。常驻右栏和底栏只显示对应的局内命令，顶栏外交图标打开关系面板，设置按钮打开 Atomic 设置；Atomic 专有单位技能从 `Esc` 菜单进入。手测同时检查页签选中、低电雷达、生产进度、滚动与点击位置。 [启动入口](../../crates/engine-client/src/window/launch.rs) · [画布配置说明](../manual/08-interface-and-controls.md#阵营布局)
- 生产项的科技前置条件决定入栏时机。失去前置后，普通已接单项目仍可暂停、取消或完成。配置了 [AbandonWhen](../manual/05-abilities-production-and-economy.md#order-revoke) 的项目在最后一条有效授权消失后撤销未放行订单，退回实付金额。已放行蓝图仍可放置。新下单按当前前置重新检查，资金不足的已接单项目保留进度。离线雷达徽记使用完整外框，在线地图的绘制与拖动使用同一个缩进后的内容区。 [生产项目成员规则](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/sim/production/construction_options_tests.rs) · [生产视图](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/ui/sidebar/sidebar_view.rs)
- 生产槽按可用窗口高度排满整行。整数缩放下，`640 × 480`、`1160 × 620` 和 `1920 × 1080` 分别可见 `4`、`7` 和 `16` 行。空生产页签保持原位并禁用；当项目出现或仍关联订单、待放蓝图时可切换进入。 [窗口布局源码](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/ui/sidebar/mod.rs) · [生产页签来源](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/ui/sidebar/sidebar_view.rs)
- 根据 `src/ui/sidebar/layout_spec.rs` 与 `src/app/presentation/sidebar_build.rs` 核对右栏的 168 逻辑像素宽度及生产槽后的页脚顺序。Atomic 三个阵营的右栏在整数 1 倍时均占 168 屏幕像素，底栏连接到右栏外缘。资金和电力直接读取本地玩家计数器，放置与选目标提示显示在战术区左下。页脚左按钮翻到后续行，右按钮返回前序行，当前方向没有可滚动行时显示禁用并拒绝输入。 [右栏尺寸](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/ui/sidebar/layout_spec.rs) · [页脚绘制与按钮状态](https://github.com/YuriPlanet/vera20k/blob/41076a0f5a5878a3ad69d18cbacad4d7757187fb/src/app/presentation/sidebar_build.rs#L234)
- 同图截图核对采用零售 `(2) The Alamo`、苏军俄罗斯、`1160 × 620` 和逻辑第 90 帧，分别采集基地车部署后命令栏的展开与收起画面。Atomic 离屏图使用观察者的迷雾。两套程序的启动条件、镜头和局内状态各有差异，像素统计使用固定的 HUD 区域。 [零售截图测试](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_capture.rs)

### M8 瞄准、协作、步兵与视野

伏地组合见[模板挂载清单](skirmish-roster.md#维护与核对)。恐惧不足 100 时受击置 100，否则按剩余生命分档追加 12、25 或 50，上限 300。移动时仍每帧减 1，至少 50 且导航空闲时开始卧倒，低于 50 起身。匍匐移速系数 0.666667。部署 E1 不挂此组合。`ProneDamage` 显式覆盖 18 项，其余沿用 100%。`C` 发出欢呼信号，最短间隔 300 帧，动作逐个核对 `Cheer`，本方一次播放 `ucheer`。

瞄准轴共用实际 `ROT` 和可配置开火容差。西向静止目标的实战夹具中，灰熊在第 24、84 帧各发射一次。冷却期间保持对有效目标的瞄准，失去目标后才允许回正。两塔均在 28 帧蓄能成功后结算，光棱基础值 120，最多 8 个唯一来源各增加 180，支援冷却 45 帧。[支援连线](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)持续 15 帧，接收点高度为 420 leptons。磁暴正常供电时 1 人强化，缺电时 2 人维持基础输出、3 人强化。实战以 1.5 格方形按实际子格位置判定充能范围。见[D 批次核对记录](../milestones/m08-combat-acceptance.md#m8-d)。

实体目标的受害方在射手中心尚不可见时获得 3 格、1 帧临时视野，保留探索。纯地格不指定受害方。`AWP`、`Virusgun`、`MirageGun` 的 `RevealOnFire=no` 在当前包由使用这些武器的三个模板声明。此选择不赋予隐形，也不替代授权探测。见[战斗手册](../manual/04-combat-and-events.md)。

## M9-5 补充核对

生产准入与可用状态见[逐项名录](skirmish-roster.md)，目录约定见[实战包维护指南](../../crates/engine-client/scenarios/skirmish-pack/README.md)。以下按 `rulesmd.ini` 的实际前置和弹体取值核对。

| 对象 | 对照与实现边界 |
| --- | --- |
| YAYARD、YHVR | 尤里建造厂、电厂和矿厂解锁船厂，造价 1000，工时 594。运输船容量 12，单体上限 6。三座船厂有独立的运转与交付图层。 |
| AEGIS | `GAYARD,RADAR`，雷达组设施满足前置。Medusa 对空制导。[拦截回归](../../crates/engine-client/tests/yr_core_equivalence/naval.rs)覆盖无畏导弹离架前后的资格变化，不扩展到所有普通弹体。 |
| DRED、V3 | 分别由苏军船厂加实验室、战车厂加雷达解锁。每发基础伤害 300、200，半径 1.5、1，边缘保留 25%。[待发、脱离、补充、拦截](../milestones/m10-01-architecture-acceptance.md#launch)已接。 |
| IVAN | 苏军兵营加雷达解锁。实际目标挂载一次性状态，450 帧结算，标记不依赖目标注册名。工程师可拆弹。伊文与超时空伊文本人死亡时，[有无外加炸弹](../../crates/engine-client/tests/yr_core_equivalence/field/engagement.rs)都只结算一次死亡爆炸。 |

[参考调用链与验证范围](../milestones/m09-map-and-naval-acceptance.md#m9-5)记录表现近似和真人待验项。

## 辐射光束、部署与核爆残留

实战入口为 `rules/weapons/radiation.ini`、`weapons.ini` 与 `yr-core/rules/combat.ini` 的 YRTerminalField。改变场强、刷新条件、免疫或倍率只改规则包。受害者每次采样合计场强，友军同样受伤。环境脉冲不携带攻击者或击杀归属，不触发遇袭播报。直接爆炸仍走战斗链。

| 对象 | 已接行为 | 参考与边界 |
|---|---|---|
| DESO | 普通和精英光束基础伤害 125 / 200，射程 6 / 8，间隔 50。部署时尝试施加 500/10，之后每 60 帧检查足下同心场剩余等级小于 166 才补发。每次实际放场只播一次 `DesolatorDeploy` 和一次 `DeployedFire`。首次部署过渡结束后接发射动作，强场中重复部署不触发放场声 | 变形保留生命比例及经验。普通与精英共用 RadBeamWarhead 和通用军衔修正。场免疫和直击过滤覆盖 DESO 两形态、CMIN、HARV、SMIN、ROBO |
| DTRUCK | 自爆或提前死亡只结算一次，在本格施加 100/8 | 同一目标若跨过不同数量的 16 帧边界，累计环境伤害可以不同 |
| NANRCT | 4×4 地基中心落场 500/10。战损 NUKE 爆炸按 600 × 0.5，半径 10，边缘约 2%，独立于场强；同时无条件清除半径 10 内已放置的己方围墙（对应原版 NUKE 的 `WallAbsoluteDestroyer`，经 `Warhead=Super` 的绝对伤害生效） | 卖出不爆，不附带超武全局光效，不发 `Superweapon_NukeBurst`/`Superweapon_NuclearFlash`/`Superweapon_NuclearMushroom`（原版直调 `Detonate` 不闪）。单次搜索受配置的 256 个目标限制 |
| NAMISL | 实际发射井上升，从发射台偏移 (+375,+375) leptons 出弹（`PrimaryFirePixelOffset=0,44`），目标格上空投放下落弹；下落初速 1、每帧 +1、上限 25 leptons/tick（对应零售 `Speed=10` 经 `Get_MPHType`/`_Scale_To_256` 换算），约 812 帧落地。落地同帧生成 `NUKEBALL`（`nukeball.shp`，20 帧）与 `Superweapon_NuclearFlash`（对齐 `bullet.cpp:602`）；`NUKEBALL` 结束后由 `Superweapon_NukeBurstStart` 统一结算：伤害 600、半径 10、边缘 2%，辐射 500/10，无条件清除半径 10 内已放置的围墙（`GAWALL`/`NAWALL`/`GAFWLL`），并生成 `Superweapon_NuclearMushroom` 播完整 `nukeanim.shp`（39 帧×2 tick=78 tick），其 `Emitted` 触发 2×2 永久 `SmudgeVisual_Crater` 大弹坑。命中同帧播 `NukeIntro`（`snukintr`），`NUKEBALL` 结束进入爆点时播 `NukeExplosion`（`snukexpl`）。核闪 30 帧淡入 + 15 帧淡出（`When.Ramp=30,15`，`Superweapon_NukeFlashPhase` 1..45）。发射时在目标格触发 `Superweapon_NukeTargetSiren`（`NukeSiren`/`snuksire`），命中时经 `LocateEvent=Superweapon_NukeBall` 登记授权观察方的事件定位，无默认雷达脉冲；就绪与发射播 `EVA_NuclearMissileReady`/`EVA_NuclearMissileLaunched`（三方语音 `ceva/csof/cyur` 003/002） | 侧栏 Defense 页全局核弹 cameo 下令（无需选中发射井），每座井持有实体级 `NAMISL_Charge`/`Event_NukeReady`/`Superweapon_NAMISLReady` 独立充能与出弹，一座发射不重置另一座；这是对零售 House 级 `SuperClass` 的有意差异。核闪覆盖天色并已 30+15 渐变；对象调色板闪白仍待复测。敌方发射井成功落位时由 `Discovered:NAMISL` 播报 `EVA_NuclearSiloDetected`，友军建井只定位。获授权的心灵探测器显示独立 `PSIWARN.SHP` 圆环（`anim.pal`，0–14 帧循环，每帧 1 tick），按用户选择覆盖标准包 `Image=MOUSE`。无建筑单次投射单独验证。原版 `Tiberium=yes` 在零售规则下无 `ChainReaction` 矿 overlay 可作用，且 `Wood=yes` 对墙被绝对破坏覆盖，未额外实现 |

**核对依据**。YR 1.001 规则中的 Radiation、RadEruptionWeapon、RadEruptionWarhead、RadBeamWeapon/E、RadSite、Demobomb、NukePayload 和 NUKE。美术按 DesoSequence 和 NUKEDIE，声音按 DesolatorAttack 与 DesolatorDeploy。VERA `2b49b6823` 的相对路径如下。

- `src/sim/radiation.rs`、`src/sim/world/techno_ai/mission_handlers.rs`、`src/sim/combat/combat_tests/radiation_tests.rs` 提供场源、重新施加与衰减参照。半径 10 的平地，中心为 500，偏移 (3,4) 为 261，偏移 (10,0) 为 23，角格 (10,10) 为 0。年龄 0、90、180、270、360、450 帧中心分别为 500、400、300、200、100、0。单次施加到 500 帧移除。持续部署在第 360 帧检查时余量 140，加 500 后为 640，格采样仍封顶 500。
- `src/sim/combat/world_receiver.rs`、`src/sim/combat/receiver_call.rs`、`src/sim/movement/air_movement.rs`、`src/sim/combat/techno_death.rs` 和 `src/sim/movement/ground_pose.rs` 用于核对采样相位、相对高度、免疫及爆心。每 16 帧采样，离承托面达到 208 leptons 时排除。
- `src/sim/combat/radiation_beam.rs`、`src/render/radiation_beam.rs`、`src/app/presentation/radiation_beams.rs` 与 `src/sim/world/infantry_death.rs` 用于核对 15 帧绿束、40 leptons 振幅和融化死亡。NUKEDIE.SHP 画布 60×60，共 60 帧。

**L3 边界**。按整数帧与定点数实现，保留原版可观察的补发门槛和脉冲相位。未模拟历史浮点截断、雪地颜色溢出和删除后残值。通用伤害管线仍按定点数截断，例如 100 经 10% 倍率可能为 9。显色使用现有场景光照，颜色和强度可调。

**验证入口**。仿真 `tests/status_and_events/cell_fields.rs` 覆盖场值、叠加、清理、预算与 20,000 实体补发。客户端 `tests/yr_core_equivalence/fields.rs` 用三种输入逐帧比较 1,003 帧。另以明文规则记录 510 帧，文件读回后用运行包逐帧复验，包含解除部署与消退。开关规则追踪的 502 帧哈希一致。用《The Alamo》实战包离屏实测普通攻击和部署，同帧撤掉已授权的场数据时绿色消失，恢复后整帧像素一致。以上不代替真人手测。CnCNet 待验部署切换、友军避让、光束与融化动画、两类爆心和迷雾边界。

**本地专项测量**。Release 模式下 `over_dispatch_budget_retries_and_skips_reused_generations` 在 142×141 平地布置 4 个半径 51 的场源和 19,996 个目标。第 16 帧包含首批事件分发的整步墙钟耗时三次分别为 3.569、3.287、3.184 ms，中位数 3.287 ms。预算不足的派发在后续帧处理。替换一个排队目标后，到第 31 帧其余 19,995 个目标各收到一次脉冲，新代际没有承接旧脉冲。这是本机单场景测试，不代表全量混战 P95 或双平台规模验收。

## 战略技能与在场控制

原始定位、时序与验证范围统一查[分项记录](../milestones/m10-ability-acceptance.md)。[控制原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/weapons/control.ini)通过 `YRTemporaryControl` 配置替换、容量与获取半径。获取后距离不作为解除条件。两种震波按原弹头护甲表分别处理，普通版对载具无效。[战略设施](../../crates/engine-client/scenarios/skirmish-pack/rules/superweapons.ini)共享供电，六座超武建筑（`NAIRON`/`GACSPH`/`YAGNTC`/`YAPPET`/`GAWEAT`/`NAMISL`）经 `YRUnitUnlock` 各自持有实体级充能计数器、计时器与就绪标签，独立充能、各自暂停并在发射时只重置自身；空援设施（`AMRADR`/`NARADR`/`CAAIRP`）的库存与 3600 帧冷却仍为 House 级共享。11 个支援/超武 cameo 统一挂在侧栏 Defense 页（`sidebar/support.ini`），有在线设施即显示、未就绪/低电/全局忙时置灰，超武点击由侧栏自动选择已就绪建筑，空援点击从己方对应设施派发；`ui/support.ini` 的浮动控件保留不挂。启用战略房间规则仍须满足正常科技、放置和供电条件。风暴的预告、活动和余云清理分开。控制器先结算伤害，再对核心区仍合法的目标永久交接。发射井与无源投射分别验证，发射后不依赖建筑继续存活。

## 实验室与机群

原版 `rulesmd.ini` 的 `SecretInfantry`、`SecretUnits`、`SecretBuildings` 三组依次为 SNIPE、TERROR、DESO、YURI / TNKD、TTNK、DTRUCK / GTGCAN。对照 `src/scenario.cpp` 3440–3469 和 `src/building.cpp` 9388 起，固定步兵、载具、建筑优先于随机结果。原程序同时有删除候选与用随机下标直接查表的行为，不能据此承诺不放回。实战每座生成时独立等权抽取，允许同奖多来源，换主不重抽。固定奖励用单项预设直接指定。授权与生产限制分开判断，参见 `src/house.cpp` 的生产资格和限额路径。

[地标授权](../../crates/engine-client/tests/yr_core_equivalence/econ_entry/landmarks.rs)复用房主持有条件和同一生产队列。五角大楼四个分区均授权海豹部队，克里姆林宫授权尤里复制人。史密森尼博物馆在场景已指定所属方时授权超时空军团兵，中立时不授予，不能靠派兵进入取得。驻军最后一人退出会撤回该处授权，其他来源仍独立有效。国别、工厂、实付退款与两种供电状态见 [G 批](../milestones/m10-skirmish-acceptance.md#batch-g)。

普通 / 精英鲍里斯标定建筑分别派出 2 / 4 架。只在自身机群检查为空时启动 100 / 50 帧恢复，检查节拍与恢复时间分开。目标染色和标定线分别取色，按两端实际可见的有效关联撤销，见[连续帧和遮罩对照](../milestones/m10-skirmish-acceptance.md#batch-f)。前哨站要求预约、驶入并到位，邻近不付费。实测犀牛每次恢复 8、付费 2，余款 1 时不成交。飞碟吸取按 `src/techno.cpp` 2456–2475 的全局 30 帧相位，单次不超过 30，余额 7 只转 7。
