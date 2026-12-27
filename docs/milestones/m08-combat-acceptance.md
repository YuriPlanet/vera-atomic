# M8 · 科技树、战斗时序与战场画面验收记录

[M8 路线图](../roadmap.md#m8-world) · [差异总表](../reference/skirmish-behavior-audit.md) · [回归范围](#m8-f) · [当前开放矩阵](../reference/production-access.csv)

帧数、哈希和耗时仅适用于表中批次。历史参考为 VERA `2b49b6823`（下文均为相对路径）、词典、YR 1.001 的 `rulesmd.ini`、`artmd.ini`、`soundmd.ini`、`keyboardmd.ini` 和零售素材。原始规则与参考库同名文件 SHA-256 一致。后续基准见 [M10 回放](m10-04-11-combat-and-production-audit.md#verification)。

| 要查的结果 | 起点或阶段 | 证据 |
| --- | --- | --- |
| 生产准入、科技前置与尤里经济 | `925b9925` 起步，`82a17632` 后补验 | [科技树盘点](#m8-tech) · [前序基线](#m8-baseline) · [生产与交货](#m8-admission) |
| 战斗时序、步兵、工厂与观察权限 | `df23b01f` 起 | [D 集成验证](#m8-d) |
| 迷雾、深度、战损、地表、HUD 与音频 | `9d1f9eb6` 至 `4a9acd1b` | [E19–20](#m8-e) · [E21](#m8-e21) · [E22](#m8-e22) · [E23](#m8-e23) · [F 门禁与性能](#m8-f) |
| 后续现场复验 | 四机停靠与 F9 卡顿 | [机场和建筑遮挡](#m8-airfield-depth) · [VXL 与阴影缓存](#m8-vxl-gpu) |

<a id="m8-tech"></a>

## 科技树盘点

[登记表](../reference/unit-registry.csv)、[开放矩阵](../reference/production-access.csv)和[附属形态](../reference/unit-forms.csv)随实战包更新。下表按当期口径比较，声明生产不保证前置可达或特殊能力完整。现状见[名录](../reference/skirmish-roster.md#summary)。

| 样本 | 登记 | 声明生产 | 仅预览 | 统计范围 |
| --- | ---: | ---: | ---: | --- |
| M8 收口 | 125 | 90 | 35 | 原版 1–10 级，84 项基础可用、6 项前置可用 |
| [M9-5](m09-map-and-naval-acceptance.md#m9-5) | 125 | 96 | 29 | 同一分母，加入两座船厂和四种舰船 |
| [M10 实战包](m10-04-11-combat-and-production-audit.md#entry-checks) | 126 | 126 | 0 | 另计苏军扩展 `HIND`，120 项基础可用、6 项前置可用 |

[离线审计](../../scripts/check-yr-roster.py)按类别和原名匹配，大小写不同仅接受唯一候选，如步兵 `VIRUS` 与弹头 `Virus` 分开。原版 TechLevel 1–10 有 52 建筑、30 步兵、41 载具及舰船、2 飞机。另验 24 条附属关系、六个前置组、替代载具、国家及前置引用。原表 12 个正限额均为 1，M8 为 `TANY`、`BORIS` 声明 `ProductionLimit=1`。

| 证据 | 范围 | 限制 |
| --- | --- | --- |

| 费用与工时 | 84 项声明全部匹配，按原版造价、基础速率、工时倍率与围墙倍率，用有理数复算 54 个阶段 | 工厂出口等待另计。多厂加速、低电及实扣资金另验 |
| 参考引用 | 88 个武器节、60 个弹头、29 个弹体、23 组步兵序列、75 组活动动画、274 组音效列表可解析 | 仅核对主副项、活动及损伤动画、选择/移动/攻击/死亡/移动音/创建声的声明，未验全部实体素材 |
| 零售素材 | `retail_roster_cameos_decode` 解码 125 项 Cameo | 不代表全部本体、动画及语音可用 |
| 空指部 | 美方 AMRADR 与其余盟军 GAAIRC 互斥，共用四槽，韩国使用 BEAG | 伞兵接入见 [M10 空援](m10-ability-acceptance.md#air-support) |
| 科技前置 | GADEPT、NADEPT 控制基地车重造，NATECH 控制 NANRCT。核电站满血供电 2000，出售、摧毁撤销 | M8 维修厂只作前置。[核电站战损爆炸](m10-ability-acceptance.md#nuke-timing)由后续阶段补齐 |
| 工程师 | 三种招募条件在本国及异阵营兵营验证，共享 YRFieldService | 生产资格和战场技能分别验证 |

## 调用链与范围

- `src/ui/tooltips.rs`、`src/app/presentation/sidebar_build.rs`、`src/audio/arbiter.rs`。经典生产卡显示名称和价格。专用血条排除通用选框，回退条复用血量阈值。
- `src/sim/production/production_queue_tests.rs`、`src/sim/world/techno_ai/building_missions.rs`。国家与设施分别判定。[出口等待](../manual/05-abilities-production-and-economy.md)保留原订单和工位，截止帧计入哈希，暂停保留余量。堵门未落位时没有产品实体。
- `src/render/vxl_shadow.rs`。地面与空中两帧合成夹具验证主体和影子共用姿态与 HVA 时钟。未覆盖全部零售活动影帧。
- `src/sim/movement/slope_transition.rs`、`src/app/presentation/instances/units.rs` 和 `src/app/presentation/instances/unit_body_draw_tests.rs`。接触半径 0.25 格为包内视觉选择。两型战机速度 14、PitchSpeed 1.1、PitchAngle 0，巡航平飞，超过 15.4 按转向取默认 30 度横滚。
- `src/sim/infantry.rs`、`src/rules/warhead_type.rs`。12 个模板按授权标签伏地，退出视野后重见不补播，部署 GI 除外。
- `src/sim/combat/world_fire.rs`、`src/sim/vision/cell_reveal.rs`。`OnFire` 取提交时目标归属，区域绑定优先，已可见中心不额外揭雾。6 格和 4 格仅为边界刷新。
- `src/sim/slave_manager.rs`。五人采矿和 `Side=9` 发展链见[生产与交货](#m8-admission)。

<a id="m8-d"></a>

## D 批次 · 战斗与出厂

字段对照见[瞄准、协作、步兵与视野](../reference/skirmish-parameters.md#m8-瞄准协作步兵与视野)。

| 实战行为 | VERA 相对调用路径与边界 | 本地行为证据 |
| --- | --- | --- |
| D14 独立瞄准与蓄能 | `src/sim/movement/turret.rs`、`src/sim/combat/fire_error.rs`、`src/sim/world/techno_ai/building_missions.rs`、`src/app/presentation/instances/units.rs`。瞄准按帧推进。蓄能就绪不保证发射 | [瞄准轴](../../crates/engine-sim/src/combat/weapons/tests/axis.rs)验证共用转角预算、冷却跟踪、代际失效与回正。[并行采集](../../crates/engine-sim/src/combat/weapons/targeting_determinism_tests.rs)对比 1、4、8 个工作线程的预算、游标、诊断及逐帧哈希。实战[弹体发射](../../crates/engine-client/tests/pack_rules/skirmish_pack_projectiles.rs)按发射轴校验偏移。[两塔动作](../../crates/engine-client/src/window/visuals/building_event_tests/charge.rs)从真实工作量取帧，打断无发射 |
| D15 共享协作 | `src/sim/tesla_charging.rs`、`src/sim/world/techno_ai/ares_prism_forwarding.rs` 与上述建筑任务。实战单层，夹具验证多级。按确定性顺序选唯一来源，不复刻旧遍历顺序 | [协作原语](../../crates/engine-sim/src/combat/weapons/tests/cooperation.rs)验证防环、占用、门槛、断链、代际与 256 个接收方争用 256 个来源的预算续查。[实战边界](../../crates/engine-client/tests/yr_core_equivalence/networks.rs)验证相邻警戒可用、远处子格排除和供电切换 |
| D16 姿态与欢呼 | `src/sim/infantry.rs`、`src/sim/movement/infantry_action.rs`、`src/rules/warhead_type.rs`、`src/app/input/commands.rs`、`src/sim/world/world_commands/records.rs`。受击姿态影响玩法，欢呼仅影响表现 | [姿态与受击](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/technology.rs)核对资格、恐惧衰减和弹头。行动、易主或失去视野中止旧欢呼。[八向片段、复按和观测开关](../../crates/engine-client/src/window/visuals/animation/gestures/tests.rs)含逐帧哈希比较。游泳只验动作，水陆资格归 M9 |
| D17 出厂与易主 | `src/sim/production/production_queue.rs`、`production_spawn.rs`、`src/sim/door.rs`、`src/sim/world/techno_ai/factory_unload_tests.rs`、`src/app/presentation/instances/shp.rs`。等待期沿用同一已结清订单 | [易主与堵塞](../../crates/engine-sim/tests/production/production_during_charge/handoff.rs)核验期限、撤单、限额、重入和资金。[三厂六条出口](../../crates/engine-client/src/window/visuals/building_event_tests/handoff.rs)验地面门和顶棚互斥。[兵营](../../crates/engine-client/src/window/visuals/building_event_tests.rs)按三阵营分别比对出门像素与拾取 |
| D18 开火与信息权限 | `src/sim/combat/world_fire.rs`、`src/sim/vision/mod.rs`。按实体目标归属与房间授权提供短暂视野。裸地格没有受害方，边界刷新不扩大半径 | [授权边界](../../crates/engine-sim/tests/observation/fog_targets.rs)验连续射击、隐形、重盖、射手消失和共享切换。[观察方快照](../../crates/engine-client/src/session/snapshot/tests_fog.rs)过滤隐藏端点、未公开意图与失效句柄。[三路实战](../../crates/engine-client/tests/yr_core_equivalence/battle.rs)比对开火、隐蔽射击、断电后重蓄能与出厂期间的归属转移 |

### D 批次回归与录像基准

本地 CI 2,793 项通过，另列 96 项专项。Release 客户端和无头程序构建成功。下表为本页所称的 M8 黄金基准。

| 场景 | 复验帧数 | 末帧哈希 | 完整录像 SHA-256 |
| --- | ---: | --- | --- |
| `movement-lifecycle` | 500 | `32265c7d0eba294e` | `bbe15d6da3ed30e27c2c00a506631b965d96a9e8aa99c4f7f67a14d9dd871959` |
| `combat` | 500 | `a63fdb791edbee4e` | `bed117ddb83ce5dce872ee3129928e78c30053832304583d9d0e8cda982118ac` |

Release 无头程序按 1、4、8 个工作线程录制和复验，两场景均与当时基准相同。[明文、挂载预设、独立导出的运行包](../../crates/engine-client/tests/yr_core_equivalence.rs)三路逐帧一致，观察开关不改变哈希。

GPU 54、字体 1、零售 40（38 + 1 + 1）项通过。`GAPILE → GI`、`NAHAND → E2`、`YABRCK → INIT` 各验出场连续 12 帧非透明像素拾取。三方首帧门前步兵被遮挡像素均为 0，建筑仍遮住身后步兵。

集成显卡，Vulkan，1920 × 1080。[战斗效果开关对照](../../crates/engine-client/src/window/visuals/fx_scale_capture.rs)采用同一构建、20,000 个精灵、8 道光束、4 处冲击和 8 条拖尾，每段 60 次采样。P95 为 CPU 提交至 GPU 完成的墙钟时间，不含场景更新、光照网格、几何生成或读回。四段均无精灵漏绘。

| 顺序 | 关闭 A1 | 开启 B1 | 开启 B2 | 关闭 A2 |
| --- | ---: | ---: | ---: | ---: |
| 绘制批次 | 3 | 6 | 6 | 3 |
| P95（ms） | 39.818 | 38.253 | 39.358 | 38.209 |

上述对照仅测效果开关。跨提交对照见[本地收口](#m8-f)。

- 协作超限后从首个未完成的接收者续查。交接时接收方满队列仍保留两件已结清产物。迷雾用例覆盖两端可见、中间隐形及待执行命令仅所属方可见。
- 灰熊连续向西射击，修正冷却中提前回正后，第二发从第 102 帧提前到第 84 帧，首发第 24 帧。[无独立轴的挂件](../../crates/engine-client/src/window/visuals/runtime_tests/aim.rs)当帧取提交方向，下一帧跟随可见命令。
- `YRCrawl`、`YRBay`、`YREmplacement` 收拢重复参数。六种固定阵位把四个轴参数收为一项，前后运行包均为 84,736 字节，逐字节一致。

<a id="m8-e"></a>

## E19–E20 · 迷雾、遮挡和受击姿态

逐项限制见[差异总表](../reference/skirmish-behavior-audit.md#m8-audit)。

| 专项 | 参考和本地自动化证据 |
|---|---|
| 雾边 | `src/sim/vision/cell_reveal.rs`、`src/render/shroud_buffer.rs`、`src/render/shroud_compose.wgsl`。地形和世界层共用逐像素权重。检查未探索区的斜边与临时迷雾交界，覆盖亮缝、透明像素、HUD 不染色和重新揭雾。独立配置验证方向发光遮罩只作用于获准的画面。 |
| 建筑记忆 | `src/sim/vision/fog_objects.rs`、`src/app/presentation/instances/fogged.rs`。[记忆缓存](../../crates/engine-client/src/window/visuals/fog_memory.rs)按观察方保存最后可见的主体、损伤、门、地基、影帧与调色。上限 8,192 栋、64 MiB，另限 65,536 个资源格。实战夹具冻结期间逐像素对照，重见空格后清除。 |
| 建筑与矿物 | `src/render/{building_zshape,overlay_zshape,zshape_skips}.rs`。保持 `BUILDNGZ.SHA` 有符号深度，实测建造厂左裁切。当时分组检查的 `SLOP01Z..04Z` 为压缩资源，矿格依实际 TMP 地表落地。《Anytown》四向坡、三档缩放核对遮挡。核查 196 组建筑附层，雪地素材中 172 组有非空配对影帧，其他五组素材各有 171 组。 |
| 飞行和拾取 | `src/sim/world/{display_registry,display_layers}.rs`、`src/render/{vxl_shadow,aircraft_shadow}.rs`。主体、部件与影子共用 HVA 帧及姿态。运输机飞越建造厂[连续 30 帧](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/motion.rs)共检查 58,168 个不透明像素，GPU 遮挡错误和拾取遗漏均为 0。地面反例仍有 601 像素被建筑遮挡。 |
| 动作 | `src/sim/combat/area_rocker.rs`、`src/sim/rocking/impulse.rs`、`src/app/presentation/screen_shake.rs`。同表面可见命中按来源方向、距离和重量驱动倾斜，车身跟随实际射向，坡面、转向与后坐共用姿态。双轴震屏独立配置，不改变拾取和 HUD 坐标。 |

<a id="m8-e21"></a>

## E21 · 真实触发与战损

《The Alamo》实战包与零售离屏夹具，帧号从各夹具起点算。规则基准 15 TPS，`GameSpeed=2` 播放 30 TPS。

| 侧重 | 只读参考及实测结果 |
|---|---|
| 光棱 | `src/sim/combat/fire_coord.rs`、`src/util/pixel_conversion.rs` 和 `src/sim/world/techno_ai/building_missions.rs`。塔身原点、`PrimaryFirePixelOffset=0,-4` 及高度 378 合成，参考坐标 (3200,3200,0) 对应 (3038,3038,378)。支援瞄准接收方发射点。按 `src/sim/combat/laser.rs` 与 `src/render/laser.rs` 取普通宽度 3、加强宽度 5。支援实测第 28 帧目标 400 → 100。 |
| 电流 | `src/sim/movement/infantry_action.rs`、`src/sim/combat/world_fire.rs`、`src/app/presentation/electric_bolts.rs`、`src/render/electric_bolt.rs`。原版 `ConSequence` 六幅开火，`FireUp=2`。遭遇战包 `SHKPrimary` 使用既有 `ChargeTime=2`，改变该包实际提交时机。实测第 6–11 帧动作，8–24 帧电流，目标 400 → 350。充能支援见第 14 帧，塔在第 28 帧提交。接触点使用 14 帧 `TSTIMPCT` 和 3–5 颗火花。 |
| 车身与弹着 | `src/sim/game_entity/voxel_recoil.rs`、`src/rules/recoil.rs`。犀牛原版未开启炮塔回缩，实战包按需求增强车身与炮管回弹，向后射击时反转倾角。转速保持 5，接受帧量化细差。`src/sim/combat/detonation_anim.rs` 普通地面按基础伤害选片，爆点不因老兵倍率动态换片。犀牛第 5 帧开火，第 19 帧击中，目标 1000 → 910。零售 `S_CLSN22` 13 幅均可见，逐幅撤片对照变化 2,289 至 6,672 像素。按 `src/app/presentation/combat_lights.rs`、`src/render/combat_light.rs` 对齐十拍光斑，报告音为 `Explosion14`。 |
| 毒云 | `src/sim/world/infantry_death.rs`、`src/sim/anim_class/ai.rs`、`src/sim/particles/{virus_tests,gas,mod}.rs`。人形死亡 `VIRUSD` 共 35 幅，第 17 号图生成三个 `TXGASG` 云团，犬类直接一个。每团使用 20 幅、每幅 4 拍，贴地漂移，独立到期并续播收尾。实战人形夹具在第 5 帧死亡、第 22 帧生成，三个抽样帧差 1,877、6,904、6,189 像素。每 15 拍复查，至第 2,040 帧全部释放。仅验表现，区域伤害见 [M10-12](../roadmap.md#m10-12)。 |
| 碎片和烟火 | `src/sim/particles/{spawn,smoke,spark_spawn}.rs`、`src/sim/{bounce,voxel_anim}.rs`、`src/app/presentation/instances/particles.rs`。常驻火点、伤损烟迹与过阈受击分开触发。原版全局 `OnFire` 为空，过阈触发只测夹具。弹痕最多保留 512 格。 |
| 独立视觉验证 | `src/sim/wave.rs`、`src/render/wave_geometry.rs`、`src/sim/particles/{railgun,fire,gas}.rs`。实战包上替换表现验证背景折射、轨迹螺旋、火流和云片。单次螺旋峰值 128 个彩点，实测像素差 681。未给实战对象添加不存在的能力。 |

20,000 个主体与相位更新的 20,000 道阴影共同提交。20,000 个并发发射请求接纳 2,048，拒绝 17,952，最终 42,048 个精灵在 GPU 无漏画。帧缓存 6 项共 6,160 字节，主批 1、透明 24，1920×1080 Debug 离屏完成提交 60 样本 P95 55.785 ms。此为故意饱和的组合场景，不能与仅主体耗时直接相比。

详见[实战攻击测试](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/impacts.rs)、[光束与充能测试](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/beams.rs)和[组合压力测试](../../crates/engine-client/src/window/visuals/particle_scale_capture.rs)。

<a id="m8-e22"></a>

## E22 · 水面、矿区微光与岸波

- 对照 VERA `src/sim/ore_twinkle.rs`、`src/render/pixel_fx_sparkles.rs`、`src/app/presentation/render/build_instances.rs` 和零售 `OreTwinkle=TWNK1`、`OreTwinkleChance=30`。开局按原始矿格抽样，显示时只消费获准的资源快照。零售 `TWNK1` 共 6 帧，实战包每帧持续 2 个逻辑帧，重播等待 120–300 帧。分格微光独立走展示时钟。
- [遭遇战包离屏对照](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/surfaces.rs)在《The Alamo》第 140 帧的矿格 (104, 52) 采到全部 6 个阶段。按帧比较像素微光开关，矿区 18 帧累计 111 个像素变化，`XMP03T4` 水岸 10 帧累计 62 个。另验水色轮转、雾边遮罩、缺图和等待间隔，定向共 7 项通过。
- `XMP20T6` 的 `Spawn` 索引 201、地格 (99, 139) 曾报 `InvalidFootprint`。[M9-1](m09-map-and-naval-acceptance.md#m9-1) 已复验落位，水岸观感另验。
- 零售 `Wake=WAKE1` 用于水上移动。核查 `src/render/tile_atlas.rs`、`src/app/presentation/render/build_instances.rs` 与 `draw_passes.rs` 后未找到静态岸线自动起浪的原版依据。实战包另启用 Atomic 岸波（2000 ms、10 像素、峰值 28%），保持地形单批次。水岸遮罩按混合瓦片和本图开阔水的色位估计，透明填充不作为岸线。
- 合成 GPU 校验水侧增亮、陆地不变。实战包直接读入 `XMP03T4`，岸波开关在四个采样相位各改变 2889、6394、11053、13854 个像素。60 帧 PNG 与接入前同参数的独立叠加样例逐字节相同。参照 `src/app/presentation/instances/overlays.rs`，在《The Alamo》同高矿格输入 12→0→12 的受控观察量。两种矿图均随量换帧，采空无残留。该夹具不更改开采或宝石再生规则。
- 零售档案未找到 `ALPHATST.SHP`。探照灯与扩展投影见 [M10-12](../roadmap.md#m10-12)。

<a id="m8-e23"></a>

## E23 · 声源权限与界面复测

- `src/audio/{sfx,vox,voice_queue,arbiter}.rs`、`src/app/match_audio.rs`、`src/app/match_runtime/sound_dispatch.rs`、`src/sim/vision/mod.rs`、`src/render/radar/{tracker,events,minimap}.rs` 与 `src/app/presentation/render/build_instances.rs`。位置音可再限当前可见或已探索。`PsychicAmplifierLoop` 在未探索区域静音，不影响授权应答。
- 本地音频 50 项通过。覆盖循环声起止与移动、暂停移镜、销毁、迷雾、切换观察方、满通道撤销、重入及无声卡解码。三阵营核对 022、023、057、058、079 的胜、败、维修、出售和晋升。出售失去视野不补播。隐形探测仅用合成 INI 验证可见性和雷达条件。
- `src/ui/sidebar/{layout_spec,sidebar_view,gadget_flash}.rs`、`src/ui/tooltips.rs`、`src/app/input/{gadget_input,commands,cursor}.rs`、`src/app/presentation/{sidebar_gadgets,sidebar_build,sidebar_render}.rs` 和 `src/sim/production/factory.rs`。三阵营验单侧栏、整行裁剪及生产、暂停、恢复、完成。普通提示等待 1000 ms，生产图标即时，10000 ms 到期。
- `src/app/presentation/{ui_overlays,selection_brackets}.rs`、`src/app/presentation/render/{build_instances,draw_plan_lowering}.rs`、`src/rules/ruleset/lookup.rs`、`src/render/bit_font.rs` 和 `tools/procedural_drawing_oracle/{control_group_status,unit_health,building_brackets}.json`。原生尺寸下车辆血条边框 36×4，步兵 18×4，仅选中时绘制。以车辆中心 (80,80) 的对照记录核验编队 0，左上角 (63,56)，11×13 内 78 黄、65 黑，逐点掩码一致。高倍缩放同步放大血条、编队号、军衔及载荷。
- `retail_skirmish_unit_group_rank_and_cargo` 在《The Alamo》实测 1×、1.5×、2× 悬停和选中、重装大兵两形态与狂兽人的上移、矿货与载员行、两种战机弹药。立体选框按占地和 ART 高度投影，后侧 10 段测深，前侧 11 段叠绘。建造厂、电厂与两座不同遮挡条件的线圈验证屋顶、地基和左下角编队标签。

<a id="m8-e23-tools"></a>

### E23 · 维修、出售与单建筑供电

- `src/app/input/{power_mode,hotkeys,commands,cursor}.rs`、`src/render/{cursor_atlas,selection_overlay}.rs`、`src/app/presentation/ui_overlays.rs`、`src/app/presentation/render/object_extras.rs`、`src/rules/object_type/queries.rs`、`src/sim/building_power.rs`、`src/sim/world/world_orders.rs`、`src/sim/production/{factory_lifecycle,can_build}.rs`、`src/sim/docking/{building_dock,airfield_reload}.rs`，以及词典、`rulesmd.ini` 和 Ares 3.0p1 的 `new/buildings/togglepower`、`MouseCursors`。
- [实战工具](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini)共用 `PickSelf`。按钮、热键、指针、点击与提交共用准入，被点对象发起主动技能，工程师仍按目标技能执行。
- 原版默认关闭单栋供电。M8 绑定 `B`，无独立按钮，挂载 23 个模板含两种地图入口。控制用电、生产、武器与支援、雷达、控制中心和区域重盖。维修与出售仍可用，飞机补弹按所属方供电判断。
- [纯 INI 回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/switch.rs) 覆盖准入、停产与恢复、拒绝新订单、雷达并存、解除支援、战损、变卖和易主。自定义热键、拒绝图案和观察权限分别有负例。三路断电回归见[收口记录](#m8-f)。
- [零售离屏回归](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/tools.rs) 核对按钮 170–189、工程师 150–169，每帧 64 ms，禁止维修 190。供电开关使用静态 339 和 384。扳手与断电图标各 7 帧，单独出现居中，同时出现时偏移 (−7,−7) 和 (18,18)。15 TPS 连续 60 帧核对雷达、位置、断电红圈及恢复。前 8 帧仅主人可见断电标，盟友扳手居中。恢复后 8 帧两方截图逐像素相同。
- VERA 与 Ares 共用 `mousepal.pal`，`poweroff.shp` 的 53 号索引在 YR 色板解为灰蓝。M8 单独配色，保留红圈与金色至灰蓝脉冲。状态图标不叠加地图光照或建筑染色。

<a id="m8-f"></a>

## M8-8 · 本地收口

E 批次改变包指纹，两套黄金场景未用到相关配置。Windows 本地 CI、GPU 58、字体 1、零售 60 项通过。`02753d8d` 补两条并发用例后复跑 CI，常规 2,832 项通过，120 项专项中 1 项远端规模未执行。

- `02753d8d` 的 Release 客户端、无头程序 SHA-256 前缀分别为 `83145D4E51548D43`、`8F06BA915F537E62`。无头程序使用 `--no-default-features --features app`。
- Release 按 1、4、8 个工作线程录制并验证，完整文件均与 [M8 黄金基准](#m8-d)相同。移动与生命周期为 6,421 字节，战斗为 6,258 字节。

### 实战包与专项回归

- 按[登记表](#m8-tech)分组验证素材、图标、音频、状态层及实际下单。35 项仅预览均不能下单。[统一战区](m10-ability-acceptance.md#统一战区素材预算与本地门禁)另验。
- [三路输入](../../crates/engine-client/tests/yr_core_equivalence.rs)逐帧核对 1,302 帧，末帧 `23a97a1b567ddc13`。第 1,301、1,302 帧断电、复电。仅挂载预设一路开表现采集，仅运行包一路预检，结果相同。
- [并发关联测试](../../crates/engine-client/tests/yr_core_equivalence/links.rs)使用真实包和合成矿区。12 座矿场的搜索区相交，60 名矿工只向所属矿场返货。825 帧逐帧核对实际清仓量和资金差额，普通矿每份 25、宝石每份 50。每座同时损失一人，第 499 帧共 48 人，第 500 帧恢复至 60 人。另验 12 对线圈争用 36 名充能者，每组 3 人只计一次，接收方消失后转给另一座。两项均不提高仿真预算。
- 零售画面 16 项复测，851 张图中 771 张像素相同，80 张差异集中在协作放电、步兵直击和运输机受控飞越。三段均重新导出。动画按 15 TPS 审阅，颜色、深度与遮挡以原始离屏帧和断言为准。

### 20,000 实体离屏对照

[同一离屏夹具](../../crates/engine-client/src/window/visuals/scale_capture.rs)采用 Intel Arc 140T、Vulkan、Debug、1920×1080。每组各跑三轮，每轮 60 样本，使用最近秩 P95，取三轮中位数。计时从 CPU 提交准备到 GPU 完成，不含场景构造与像素回读。表中单位为 ms，批次顺序为不透明、透明、界面贴图。

| 场景 | E 前 | E 首测 | 优化后三轮 | 最终中位数 | 相对 E 前 | 批次 |
|---|---:|---:|---|---:|---:|---|
| 不透明 | 9.320 | 9.275 | 7.982 / 7.757 / 6.880 | 7.757 | −16.77% | 1 / 0 / 0 |
| 九成不透明 | 18.952 | 20.593 | 15.934 / 16.988 / 14.066 | 15.934 | −15.92% | 1 / 1 / 0 |
| 五格载荷 | 15.989 | 16.368 | 14.880 / 15.877 / 14.010 | 14.880 | −6.94% | 1 / 0 / 2 |
| 17 格满血条 | 11.690 | 11.285 | 9.333 / 8.836 / 10.691 | 9.333 | −20.16% | 1 / 0 / 1 |

混合场景首测增加 8.66%，超过 5% 门槛。分段计时定位到精灵准备。先按实例计算排序前缀，保留地表、深度写入、显示层、深度值和同深度提交顺序。单次诊断中混合场景准备耗时中位数由 17.586 降至 13.894 ms。仅改排序时两组 HUD 的三轮中位数仍超线。再将透明度、染色和光照的逐分量限幅移至[顶点着色器](../../crates/engine-client/src/gpu/sprite.rs)，四项均通过。

所有对照保留 20,000 个主体，GPU 遗漏 0。E 首测与优化完成后 12 张原始画面逐字节相同。与 E 前相比，纯主体两组相同，载荷与血条因图标锚点修正有像素变化。[跨坐标轴回归](../../crates/engine-client/src/window/visuals/gauges/insignia.rs)逐条检查 20,000 组血条的首格中心。Pip 与血条两组计入本批有意的定位改动。

额外压力项单独计时，不纳入上述等价画面的百分比。

- [混合迷雾](../../crates/engine-client/src/window/visuals/fog_scale_capture.rs)在 16,384 格地图中绘制 20,000 个主体，地形、不透明、透明各一批。暖缓存 P95 17.193 ms，交替改动一格并整图上传为 17.849 ms。仅提交雾图上传的 P95 为 0.392 ms。
- [动态影和粒子](../../crates/engine-client/src/window/visuals/particle_scale_capture.rs)按 [E21 饱和场景](#m8-e21)复测 P95 38.660 ms。峰值 42,048 个精灵无遗漏，拒绝 17,952 次请求，缓存和批次不变。

### M8 未验范围

M8 未覆盖 CnCNet 安装目录、真人复测、Windows 和 Linux 的 `standard`、`full` 规模流或发布。十国开局、密集战斗、音频、供电、视野、高刷移动、连续开火与跨坡拾取见[集中清单](../roadmap.md#playtest-batch)。

<a id="m8-airfield-depth"></a>

## M8 复验 · 空指部四机同停

- `src/sim/world/display_registry.rs`、`src/app/presentation/instances/{units,foot_depth}.rs` 和 `src/render/{native_z,building_zshape}.rs`。固定翼接地归地面层，离地归高空层。美国空指部共用 `GAAIRC` 美术，`DockingOffset` 决定机位，`ZShapePointMove` 只调整深度图原点。
- [实战包](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)两座空指部单改 `ZShapePointMove=60,30`，原测试 0 号位由 188 增至 307 像素。温带两机场、完好与半血、两机型、四机位、32 朝向下，机场深度最多领先 10 行。两机型全部姿态取 `DepthBias=11` 留一行余量。
- [四机坪离屏测试](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_world/pads.rs)在《The Alamo》地形上只移除机场作参照。完好 `GAAIRC` 四机位保留 532、666、581、803 个像素。半血 `AMRADR` 对调机型、取零基朝向 28 后保留 751、587、809、595 个。颜色与拾取均与参照相同，0 号位达到同机型 2 号位的 90% 以上。六组零售素材均验配置，未验真人起降。

### 建筑深度图偏移复查

- 原始 `artmd.ini` 与参考库同名文件 SHA-256 一致。[注册表核对](../../scripts/check-yr-roster.py)按 `Image` 检查 44 个建筑主视觉。三方车厂、矿厂均为 `30,15`，两空指部与 `GADEPT` 为 `60,30`，`NADEPT` 为 `65,35`，其余 34 项为零。`NATBNK` 已注释，`CASANF09`、`YADEPT` 无实战模板。
- `src/rules/art_data.rs`、`src/app/presentation/instances/{shp,building_sale_draw_tests}.rs` 与 `src/render/native_z.rs`。正常和受损主体使用 ART 偏移，建造与变卖期间归零。[YR-Core](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)在建造和部署预设显式复位。
- [合成用例](../../crates/engine-client/src/visuals/tests/building_depth.rs)验证同图替换的深度和受损继承。[零售预设绑定检查](../../crates/engine-client/src/visuals/tests/discovery.rs)覆盖主体、建造和附着层。[零售素材加载回归](../../crates/engine-client/src/visuals/tests/discovery/retail.rs)核对地表、建造与受损帧。GPU 遮挡、拾取、兵营出厂、变卖、悬崖和四机同停通过，未验真人遮挡。

### 建筑主体与附着图层深度复查

- `src/rules/art_data.rs`、`src/sim/building_art.rs`、`src/sim/anim_class/object.rs`、`src/sim/movement/ground_pose.rs`、`src/app/presentation/instances/{shp,helpers}.rs` 与 `src/render/native_z.rs`。[离线核对](../../scripts/check-yr-roster.py)覆盖 44 个建筑主视觉，`NormalZAdjust` 均为零。原版 `GAFSDF=-10` 不在实战包内。
- 125 个图层含 91 个 SHP 槽位，`DepthBias = 2 − 槽位 ZAdjust`，零也覆盖动画值。`YSortAdjust` 按 `(槽位 YSort − 256) × 15 / 256` 四舍至投影行。7 个 VXL 部件取 `−TurretAnimZAdjust`，原点前移 32 leptons（−13 行），光棱塔和磁暴线圈不套用 −100。12 个开门替换层的门体、顶盖取 20、40。15 个地面层的地基、门下地板取 3、2，苏军车厂不套用 `UnderDoorAnimZAdjust=-45`。
- [附着层](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)只测试深度，按独立排序键绘制和拾取。世界深度越大越靠前，建筑附着件从底边向上每三行增加一级，SHP、VXL 均以宿主表面为下限。
- `src/render/locomotor_visual.rs`、`src/app/presentation/instances/{shp,units}.rs`。VXL 锚点取 `(-TurretAnimX,15-TurretAnimY)`，巨炮两件共用 `-3,-13`，炮管按 `FrontArc=28,12` 调序。底座配对影帧归地面投影批次，避免压暗炮塔。
- [实战包离屏回归](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/mounts.rs)在《The Alamo》地形验 32 朝向，每四向切换底座阴影。首向 824×360、2 倍缩放下，11,404 个部件采样中被压暗的由 56 个降至 0，地面仍有阴影。未验矿场炮塔与个别烟囱遮挡。
- `retail_building_mounts_gallery` 同步改变六座炮塔朝向，地基不转。32 张全景、六组分图检查相邻朝向的遮挡和锚点。每朝向 100 毫秒仅供预览。六组零售素材、建筑与坡面遮挡、GPU 拾取、机场四槽及回放通过。
- `YAGGUN` 没有覆盖 `FireAngle`，`TurretAnimX/Y=0/15` 与建筑抬升相抵。`src/render/unit_atlas_tests.rs` 将整个模型归入 C0，`src/rules/object_type/reader.rs`、`src/sim/world/lifecycle/reveal.rs` 与 `src/sim/game_entity.rs` 给出初始水平姿态和缺省目标仰角 8/256 圈。`src/app/presentation/instances/shp.rs` 经 `src/render/vxl_raster.rs` 将俯仰作用于整个 C0。包内用 `BarrelPitch=2048` 固定上仰 11.25°，未模拟落位过渡。保留两帧 HVA、锚点和深度。仅此建筑 32 朝向有变化，其余 160 张 PNG 逐字节相同。
- 范围限于已绑定图层。`src/sim/building_art_storage.rs` 根据实际库存选矿厂灯组，不把另外三组灯同时挂上。维修厂服务阶段动画、无可用素材的 `GAGAP_A` 未当作常驻层补入。

<a id="m8-vxl-gpu"></a>

## M8 复验 · 动态 VXL 与阴影缓存

多车连续转向时，旧路径每个新姿态都在 CPU 生成完整主体与投影再上传。复验改为复用模型，保留颠簸、后坐、回缩、贴坡与 HVA 动画。

- `src/app/presentation/instances/units.rs`、`src/map/voxel_pose.rs`、`src/map/voxel_slope.rs`、`src/sim/game_entity/voxel_recoil.rs`、`src/sim/rocking/rocking_system.rs`。核对车身和部件朝向、局部枢轴、坡面、后坐和摇摆的合成顺序。
- `src/render/unit_pose_cache.rs`、`src/render/voxel_gpu.rs`、`src/render/voxel_image_cache.rs`、`src/render/vxl_raster.rs`、`src/render/vxl_shadow.rs`。核对模型、占用列、深度、 `NoShadow`、`ShadowIndex`、`TurretOffset`、`TurretRecoil` 和炮管行程。动态阴影取当前 HVA 帧。

[投影准备](../../crates/engine-client/src/visuals/voxel/plan.rs)校验部件、变换、画幅和工作量。阴影缓存区分模型、HVA、部件、帧、姿态、偏移、空地比例及承影面，跨色板共享。仅平面坐标不受体素高度影响时使用非空列。

[计算通道](../../crates/engine-client/src/gpu/sprite/voxel.rs)每设备各 8 MiB 模型和临时输出。每批限 512 个部件、32,768 个工作组、1,048,576 个含行对齐的输出像素。全命中免计算，新材质与精灵同次提交，无逐帧回读。局部深度以 1/4096 像素分档，稳定排序处理共面。世界深度取底边扫描线，阴影贴承影面。

[CPU 采样](../../crates/engine-client/src/sprite/pixels.rs)按需提供拾取透明度、坡面支撑、离线读取和计算回退，结果按帧共享。缓存预计潜在像素与支撑行，模型缓冲区只在批次间回收。

### F9 整帧耗时

同一全科技遭遇战 F9，固定末帧镜头、约 3.11 倍缩放、光标及选中组（6 车、4 步兵）。另以同脚本平移缩放。原包未录逐帧镜头、鼠标和耗时，离屏复现无法定位真人当时慢帧。

Windows、Intel Arc 140T、Vulkan、3200×1859，基线 `6251b172` 与本次客户端采用相同优化选项。每个逻辑帧重绘一次，计入仿真、观察、视觉更新、世界与 HUD、提交及 GPU 完成等待。计时不含资源和设备初始化、逐帧哈希核验、像素回读、窗口呈现、声卡输出或限速等待。固定镜头新旧交替各三轮，P95 按最近秩逐轮计算后取中位数。移动段对照 60 Hz 的 16.67 ms 帧预算。

| 固定镜头区间 | 帧数 | 原 P50 → 新 P50（ms） | 原 P95 → 新 P95（ms） | 每轮超过 16.67 ms 的帧数（原 → 新） |
|---|---:|---:|---:|---|
| 全程 2–1414 | 1,413 | 6.723 → 6.564 | 33.594 → 9.899 | 336 / 320 / 319 → 1 / 3 / 1 |
| 移动指令前 2–680 | 679 | 5.706 → 5.673 | 7.847 → 7.221 | 1 / 1 / 0 → 1 / 1 / 1 |
| 首次移动 681–897 | 217 | 7.338 → 6.861 | 24.203 → 8.880 | 33 / 31 / 31 → 0 / 1 / 0 |
| 连续移动 898–1414 | 517 | 18.347 → 8.081 | 38.072 → 10.600 | 302 / 288 / 288 → 0 / 1 / 0 |
| 转向 930–965 | 36 | 30.087 → 8.114 | 43.952 → 10.871 | 34 / 34 / 33 → 0 / 0 / 0 |
| 最后一次移动指令至导出 1394–1414 | 21 | 30.618 → 8.617 | 37.406 → 11.046 | 21 / 21 / 21 → 0 / 1 / 0 |

连续移动整帧 P95 降 72.2%，视觉更新 P95 为 28.238 → 1.014 ms。第 942 帧改令，9 个对象车身或瞄准方向变化，该帧中位数 54.016 → 9.656 ms。平移缩放脚本另测连续移动 P95 为 37.047 → 9.768 ms，超预算 280 → 0 次。

第二轮第 1406 帧超预算，22.462 ms 中场景更新 0.202、精灵准备 6.136、提交 4.066、提交后等待 10.380 ms。其余两轮未超。CPU 等待时间不能单独推断着色器开销。

### 正确性与回归

- Release 无头逐帧复验 1,413 帧，末帧 `7a45064bf0f6cfc0`。同卡 Vulkan 和 DirectX 12 各读回 2,812 张主体与部件图、1,051 张阴影图，GPU 与 CPU 的颜色、世界深度零差异。仅选中组的精灵输入共 361,493,896 字节与基线一致。
- 无回读计数中有 441 帧生成 GPU 材质，CPU 按需生成 347 张图。两者是不同口径，同一姿态可先显示再用于拾取。额外以 47 个零售模型各 96 组姿态核对主体和阴影。对照样本不能证明其他显卡驱动的浮点结果完全相同。
- [纯 INI 及拾取](../../crates/engine-client/src/visuals/tests/voxel/cache.rs)与[离屏测试](../../crates/engine-client/src/gpu/sprite/voxel/tests.rs)覆盖跨色板共享、不同坡面和姿态分离、透明边界、重叠部件、VPL 透明索引、组合画面、缓存复用、预算耗尽与无计算能力回退。
- 另固定 60 Hz 表现时钟和亚帧采样点，检查开局、生产、首次移动、转向（935–960）和导出前（1393–1414）等 76 帧。Vulkan 3200×1859 离屏 BGRA 共 1,808,435,200 字节逐字节相同。自由计时的光标相位不固定。
- 本地 CI 2,834、GPU 60、零售 61、字体 1 项通过。Release 客户端和无头构建、三路逐帧等价通过，两套录像沿用 M8 黄金基准。
- 仅启用 `app` 的无窗口客户端另验 CPU 取帧和透明度，库测试 449、零售外观预设加载 1 项通过。

### 20,000 实体回归

复用[同屏离屏场景](../../crates/engine-client/src/window/visuals/scale_capture.rs)，基线和本次代码用相同测试编译参数和依赖，1920×1080、Vulkan、每组预热后采 60 次，计时至 GPU 完成。四组测试检查通用精灵和 HUD 批次。动态 VXL 的负载另由 F9 覆盖。

| 场景 | 每帧绘制调用 | 旧版 P95 中位数（ms） | 新版 P95 中位数（ms） | 变化 |
|---|---:|---:|---:|---:|
| 全不透明 | 1 | 7.786 | 7.810 | +0.30% |
| 九成不透明、一成透明 | 2 | 17.018 | 16.759 | −1.52% |
| 载荷 Pip | 3 | 15.094 | 15.228 | +0.89% |
| 17 格血条 | 2 | 10.399 | 10.666 | +2.56% |

首组三轮全不透明场景从 8.168 ms 上升至 8.723 ms（+6.79%），触发排查。保留原三轮并对调新旧执行顺序各追加三轮，上表为全部六轮的中位数。所有轮次的画面摘要、绘制批次及实例数一致，遗漏为 0。

另用相同交替顺序加上准备、编码、提交和等待分段计时，单独跑六轮。四组 P95 中位数的变化按上表顺序为 +3.64%、+2.94%、−0.74%、+0.91%。全不透明场景准备阶段的中位数为 4.685 → 4.750 ms，提交后等待为 0.898 → 0.944 ms。两组六轮对照中均未复现超过 5% 的退化。

<a id="m8-baseline"></a>

## 前序基线验收

本地 CI、GPU 54、字体 1、零售 40（38 + 1 + 1）项及 Release 客户端、无头构建通过。客户端库 806 项通过。覆盖三路逐帧等价、`fog_targets` 的 8 个用例、`exit_delay_is_owned_by_one_completed_order_through_hold_block_and_cancel`、步兵连续受击与恢复。静态表拒绝费用或工时不符、缺项、重复、缺失音效、失效附属对象与多义大小写引用。

两套 500 帧录像末帧同 [M8 黄金基准](#m8-d)。出口延迟仅影响显式声明的命令，在途状态计入哈希，黄金场景未用该参数。

<a id="m8-admission"></a>

## 生产与交货来源增量验证

增量基线 `82a17632`，参考 `src/sim/production/can_build.rs`、`src/sim/slave_manager.rs` 和 `src/sim/slave_deposit.rs`。

- [生产限额](../../crates/engine-sim/tests/production/product_limit.rs)覆盖跨厂竞争、同桶不同技能、连发中断、主动技能与队列互斥、易主、变形、取消、槽位复用和剥离包往返。只给有限额的模板分配索引，订单与施法共用预留。待放禁派工由工厂预设控制。
- [侧栏](../../crates/engine-client/src/sidebar/tests/canvas_grid.rs)覆盖禁用原因、无技能条目的显隐与点击。参考 `src/app/presentation/sidebar_build.rs` 和 `src/ui/tooltips.rs`。仅说明项不发命令。
- [绑定交货](../../crates/engine-sim/tests/production/gather/linked_depot.rs)覆盖两组各五名成员分别返回各自来源、手动拒绝错误交货点、宿主销毁及原位重建时保货、错误引用与剥离往返。`DataLink` 只查一个来源，失效不得全场择优。`OnSourceLost=FollowTransform` 只接受同一变形事务的替代来源。返程收起宿主后 30 帧库存和资金不变，展开后按载荷入账，普通重建不接管。命令派工夹具未测自动补员、迁矿或经济开局。`YRDispatch` 一并绑定产物与交货来源，[三写法](../../crates/engine-client/tests/yr_core_equivalence.rs)规则字节相同。

本地 CI、GPU 54、零售 40、字体 1 项通过。`b482f88c` 修正变形配对和单厂侧栏后复跑 CI，含生产 139 项和三路等价。两份录像末帧同 M8 黄金基准，客户端和无头 Release 构建通过。末次侧栏筛选另过常规 63 项、离屏等专项 7 项，覆盖经典双图标画布、小数缩放裁剪、图标及不同国家截图，未重跑其余忽略项。

### 与 `82a17632` 同机对照

`gpu_twenty_thousand_visible_entities_gpu_profile`，集成显卡、Vulkan、Debug、1920×1080。每轮 60 次提交，表内均为三轮 P95 的中位数，单位 ms。前后均请求 20,000 个精灵，遗漏 0，批次数相同。末列按不透明、透明、纹理批次计数。

| 场景 | 基线 | 首测 | 首测变化 | 独立复测 | 复测变化 | 批次 |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| 不透明 | 9.886 | 10.989 | +11.16% | 10.140 | +2.57% | 1/0/0 |
| 九成不透明 | 20.902 | 20.827 | −0.36% | 20.884 | −0.09% | 1/1/0 |
| 载荷格 | 18.712 | 18.585 | −0.68% | 18.381 | −1.77% | 1/0/2 |
| 满血条 | 12.129 | 12.569 | +3.63% | 12.499 | +3.05% | 1/0/1 |

不透明首测 11.085、10.989、9.722，超过 5% 门槛。无并行构建下复测四项，不透明为 10.213、9.246、10.140。未改实现、数量或效果，超线未复现，原因未定。四项不测准入、采集、协作或世界特效成本。

<a id="m8-render-recheck"></a>

## 起始姿态改动的离屏复测

基线 `925b9925` 与本轮姿态改动，均为集成显卡、Vulkan、Debug、1920×1080。运行 `gpu_twenty_thousand_visible_entities_gpu_profile` 各三轮，每轮 60 个样本，取各轮 P95 的中位数。计时从提交至完成，不含场景构建、读回或仿真。12 对 PPM 用 SHA-256 对比，全部相同。各例均请求 20,000 个精灵，遗漏 0。

| 场景 | 基线三轮 P95（ms） | 改动后三轮 P95（ms） | 中位数变化（ms） | 幅度 | 绘制批次 |
| --- | --- | --- | --- | --- | --- |
| 不透明 | 10.431 / 9.737 / 10.095 | 10.376 / 10.548 / 10.464 | 10.095 → 10.464 | +3.66% | 精灵 1 |
| 九成不透明 | 20.929 / 20.584 / 19.991 | 20.948 / 20.353 / 21.399 | 20.584 → 20.948 | +1.77% | 精灵 2 |
| 载荷 Pip | 17.495 / 17.135 / 17.040 | 16.665 / 16.738 / 19.041 | 17.135 → 16.738 | −2.32% | 精灵 1、纹理 2 |
| 17 格血条 | 12.356 / 12.104 / 12.058 | 11.596 / 11.236 / 12.182 | 12.104 → 11.596 | −4.20% | 精灵 1、纹理 1 |

四项均未触发 5% 阻断线。该组未测粒子、动态影、逐像素雾或协作网络，后续专项见[本地收口](#m8-f)。
