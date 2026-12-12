# 遭遇战包局内表现差异排查

[文档目录](../README.md) · [单位外观](../manual/06-visuals-audio-ui.md) · [阵营布局](../manual/interface.md#阵营布局) · [数值对照](skirmish-pack-yr-parity.md)

## 当前实现与验证

下文第 1 至 5 节保留修改前的对照读数。当前行为以 [视觉预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)、[宿主绑定](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 和 [HUD 布局](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini) 为准。

| 项目 | 当前行为 | 验证边界 |
|---|---|---|
| 雷达与建筑 | NARADR 的活动层有独立影帧，生命值不高于 50% 时切到 46–90，缺电暂停。地基层随主体切帧，建造厂按工位切换吊车，工厂出口按生产状态显示。矿场按空闲、回程、抵达显示灯光 | 六战区读取天线完好与受损的首帧、末帧、回绕影帧并断言非空。SHP 和 VPL 的共享解码上限从 16 MiB 调到 160 MiB，本包观测峰值 19,932,929 个像素或表字节。出口和灯光分别是生产与交货提示，未模拟逐门机械行程或每座矿场的四档库存 |
| 步兵 | 共享八向行走表，每帧保持 3 拍。工程师覆盖三处起帧。GI 收展通过替换动画和有向起身段表现。可见受伤触发卧倒、匍匐与恢复，站定后播放交替闲置动作 | 八向逐拍回归覆盖 GI、E2、ENGINEER。受伤表现仅依赖连续可见观测，未赋予减伤或减速 |
| 战车 | HTK 和 HARV 显式炮塔位移。发射原点先沿车身偏移，再按目标方向计算 FLH。火光优先取同次弹体出生位置。FV 首两发横向偏移为 +48 和 −48。另接入八向枪火、受损烟雾和多种销毁图像 | [弹体用例](../../crates/engine-client/tests/skirmish_pack_projectiles.rs)覆盖自动开火、移动目标、地形与连射。HARV 为即击。战机预设通过临时模板编译，未向对战科技树增兵 |
| 灰熊和犀牛 | 平地 5 格由 20 帧降至 14 帧，峰值由 352 降至回归要求的 185–210 lepton 范围。可选地面提前量按朝向、速度修饰和当前加速比例估计 | 不预测转向、未来路径或地表变化。4 格射程下 1–3 级孤立脊可越过，4、8 级陡坎会拦截。测试另含高差目标 |
| 迷雾边缘 | 八邻域去掉已被边覆盖的角，再选单边、复合边或角帧。上传完整菱形时扩展上沿两侧，保留自定义透明区 | 256 种邻域选帧对照通过。合成全暗菱形在 1 倍下格内有 30 个漏亮像素，修复后 1 倍、1.25 倍均为 0。未将所有地图白线都归因于此 |

### 地形判定

对照 Base 的 `src/sim/combat/line_of_fire.rs::cell_blocks_line_of_fire` 和 `src/sim/world/projectile_collision.rs` 的邻格跨级、发射地高度、地表深度与目标格条件。YR 的 Cannon 开启 SubjectToCliffs，FlakTProj 关闭该键。Atomic 的 YRCannon 采用统一的低脊容差。`TerrainStep=4` 比较相邻格上升量及发射高度，陡坎仍按实际轨迹与顶面相交判定，其余地表提供四级的穿入容差。未引入原版的隐式近目标提前引爆。原生移动器省略该键时仍按地表扫掠。

### HUD 与遮罩

- Base 的 `src/app/sidebar_projection.rs::advance_credits` 逐次追随余额，`src/ui/sidebar/power_bar_anim.rs` 维护分段与闪烁，`src/app/presentation/sidebar_gadgets.rs` 和 `src/ui/sidebar/gadget_flash.rs` 按就绪面板驱动标签。Atomic 的 `window/hud/frame.rs` 消费现有可放置列表，`motion.rs` 和 `draw.rs` 只插值显示值。两阵营都配置资金与电力 8 拍过渡，缺电 5 拍、就绪页签 10 拍切换。重复绘制同一帧不增加进度，切换阵营或倒退重播时重置。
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

## 修改前的对照基线

2026-12-12，Atomic `833f9623`（与探针运行时的 `653205b7` 文件树一致），对照只读的 `vera-mod-base`（下称 Base）`2b49b6823`。范围为 [skirmish-pack](../../crates/engine-client/scenarios/skirmish-pack/) 已接入单位与建筑。单位注册名、数值和其他取舍见[规则对照](skirmish-pack-yr-parity.md)。

| 现象 | 定位 | 最小处理范围 |
|---|---|---|
| 苏军雷达只有底座附近一点影子 | 天线动画独立控制阴影，还缺受损片段 | 表现 INI |
| 步兵横着走，部分动作像没播 | 八向行走帧全在，方向表和步进时钟不同，部分动作没有触发入口 | 方向和节拍可先改表现 INI，动作切换另验 |
| 灰熊、犀牛像在抛石 | 两者共用最低初速的自动弧线，飞行时间偏长 | 运动参数和仿真，需要复验命中 |
| HTK 炮塔靠前 | 车身坐标系内的转轴位移缺失，HARV 也有同类问题 | 模型层可先独立验证，炮口与弹体出生点还要单独对齐 |

## 依据及验证范围

- 只读核对本地《单位属性 rules 词典》《art 词典》《全局代码解释》《武器系统代码词典》的 `NoShadow`、`Sequence`、`ActiveAnim`、`TurretOffset`、`FireFLH`、`Gravity`、`Arcing` 和 `Lobber`。用正版 YR 安装中 `expandmd01.mix` 的 `rulesmd.ini` 和 `ra2md.mix` 内 `localmd.mix` 的 `artmd.ini` 核对实际注册与分段。词典说明字段含义，方向和时序按 Base 源码核实。
- Atomic 的入口是包根 `rules.ini` 引入的 `yr-core/library.ini` 和 `rules/rules.ini`，外加 [visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)。下文客户端路径相对 `crates/engine-client/src/`，仿真路径相对 `crates/engine-sim/src/`，Base 路径相对其仓库根目录。
- **本机实测**使用本工作树已有构建缓存、临时探针及正版只读素材。分别调用 `Sim`、`VisualConfig` 和 `VisualAssets`。对照配置只在内存中展开。阴影数字是合成前单张帧的非透明像素数，不能相加推算屏幕面积。未跑 Base 对局、最终 GPU 合成或真人手测。本段读数采自修复前。

## 1. 苏军雷达 NARADR

**缺的是转动天线的投影。** 建造时的 `BuildUp`、完好底座和受损底座各自有 `Shadow=yes`。完工后新增的 `[Layer:NARADR:Activity]` 没有这项，客户端对每层默认取 `no`。即使底座有影子，也不会替天线取影帧。受损时 `DamagedBody` 只替换底座，天线仍循环完好片段。

| 状态 | YR / Base | Atomic 当前包 |
|---|---|---|
| 完好 | `NARADR_A`，主体帧 0–44，阴影 92–136 | 主体 0–44，无天线阴影 |
| 生命降到 50% 或以下 | `NARADR_AD` 复用同图，主体 46–90，阴影 138–182 | 底座切第 1 帧，天线仍用 0–44 |
| 缺电、复电 | `Powered=true`，活动槽默认随电力暂停和继续 | 已配置 `PowerSupply < PowerDemand` 暂停，恢复时继续。切换受损片段时也要保留这一条件 |
| 转动 | `Rate=200` 基础延迟为整数除法 900/200 即 4，`Normalized=yes` 还受速度选项影响 | 每张 4 个逻辑帧，45 张一圈共 180 帧。不同速度档的墙钟观感待验 |

**六战区逐帧探针。** `ngradr_a.shp` 共 184 帧，阴影从 92 开始。两段的 `LoopEnd` 分别为 45、91，正向普通循环到边界就回绕，不要把间隔帧拼入下一段。当前包底座首帧 167 个阴影像素，天线层没有返回阴影。临时用 `When.HealthAbove=50` 和 `When.HealthAtMost=50` 分两层，分别从 0、46 开始，均为 45 张并开启阴影。温带、雪地、城市、新城市、沙漠、月球各逐层解析 45 张并检查回绕，完好首帧 1,604，区间 1,536–1,656，受损首帧 1,039，区间 933–1,199。测试直接取各层，血量和电力切换按源码核对。

- Base 的 `src/rules/art_data.rs` → `src/sim/building_art.rs`、`src/sim/building_art_power.rs` → `src/sim/anim_class/ai.rs` 管理片段和时钟。`src/app/presentation/instances/shp.rs` 的 `emit_building_anims` 调用同目录 `anim_draw.rs` 的 `anim_draw_pieces`，普通动画按当前帧加原始帧数的一半取影。
- Atomic 的 `visuals.ini` 1079、1169、1406、1964 行分别是底座、天线、受损底座与建造层。`visuals/config/parse/definition.rs` 解析开关，`window/visuals/building.rs` 选择替换层、维护暂停时钟，`visuals/assets/resolve.rs` 的 `resolve_shadow` 取影，`window/visuals/scene_update.rs` 逐层调用 `shadow::append`。现有 `ATESLA:Active` 与 `ActiveDamaged` 已展示按血量分层的写法。雷达缺电时应保留冻结画面。

### 同类建筑

以下各层当前都没有返回阴影。仅在内存打开相应层的 `Shadow` 后，六战区正常加载。表中为完好首帧。

| 建筑 | 漏配层 | 返回的阴影像素 | 其他差异 |
|---|---|---:|---|
| 盟军空指部 GAAIRC | ActivityA / B / C，Bib | 0 / 18 / 611，22 | 底座仅 4。A 的完好影帧全空，主要缺在 C。受损循环起点应分别核对 4、6、8 |
| 盟军兵营 GAPILE | Activity | 118 | `GAPILE_AD` 起于 16，当前仅播完好段 |
| 盟军战车厂 GAWEAP | Bib | 118 | 温带底座只有 25。还需核对出厂门和受损动画 |
| 苏军战车厂 NAWEAP | Bib | 雪地 126，其余 164 | 缺 `NAWEAP_A` 和门层组合 |
| 盟军矿场 GAREFN | Bib | 150 | 三组灯始终一起播 |
| 苏军矿场 NAREFN | Bib | 29 | 缺四档矿量活动层 |

Base 的 `shp.rs::emit_building_bib` 单独调用 `embedded_shp_shadow_piece`。Atomic 的 Bib 为地面层，还要检查受损地基帧、底座覆盖和出厂车辆遮挡。不能依据 SHP 偶数帧数给所有动画开影，需分别核对 ART 标志和影帧内容。

## 2. GI、动员兵和工程师

YR 的 `E1 → GI → GISequence`、`E2 → CONS → ConSequence` 和工程师的 `ENGINEER → EngineerSequence` 都用 `Walk=8,6,6`。三份 SHP 各 48 张行走帧均非空。Atomic 在平地图上分别下达八个方向的移动命令，24 组都连续移动。再用实际朝向和移动时长调用客户端选帧，与同素材逐帧 RGBA 比对，当前每张重复两次，六张都能取到。

| 地图位移 | 屏幕方向 | Atomic 首帧 | Base 对应首帧 |
|---|---|---:|---:|
| +X | 右下 | 8 | 38 |
| +X +Y | 下 | 14 | 32 |
| +Y | 左下 | 20 | 26 |
| −X +Y | 左 | 26 | 20 |
| −X | 左上 | 32 | 14 |
| −X −Y | 上 | 38 | 8 |
| −Y | 右上 | 44 | 50 |
| +X −Y | 右 | 50 | 44 |

**方向。** Atomic 的 `motion/movement/straight.rs` 以 +X 为 0，`session/snapshot.rs` 原样传递朝向。`visuals/config/infantry.rs` 已加四分之一圈再量化为 32 向。包中四组序列的 `FacingMap` 与 `FacingOffset=64512` 合起来又变成按 Atomic 原始朝向顺序分八组。`visuals/tests/infantry.rs` 现有边界测试验证与旧 `FrameLayout` 一致，无法证明和素材方向一致。

Base 的 `src/util/direction_tables/native_angle.rs` 以 −Y 为 0，`src/app/presentation/frame.rs` → `src/app/presentation/instances/shp.rs` → `src/sim/animation.rs::resolve_shp_frame` 按 32 项方向表选组。行走首帧为 8 加 6 乘组号。内存试验把偏移归零，按 Base 的方向表映射，八向组号依次为 5、4、3、2、1、0、7、6，三套素材都得到表中右列。只补固定角度不能修正旋转顺序。站立、开火、卧倒和部署姿态也要一起检查。

**节拍与切换。** Base 的 `src/rules/infantry_sequence.rs` 动作 3 的 `frame_delay` 为 3，`src/sim/movement/infantry_action.rs` 维护 Doing 和 Stage。Atomic 的 `Action.Walk.Ticks=2` 令一圈为 12 帧，试配 3 后为 18 帧。`window/visuals/animation.rs` 通过连续观测位移维护 `moving_since`，`visuals/config.rs::pose_on_surface` 优先开火，再走动，再站立。位移中断会重起步态，短走停和交火切换仍需逐帧观察。

**确有缺少的动作。** 包里有 Down、Crawl、Up 等帧定义，当前三种步兵缺相应状态驱动。站立闲置变化、GI 的 `Deploy=300,15,0` 和 `Undeploy=276,2,2` 过渡也未接入。已部署站姿 292 和射击 315 有配置。Base 的 `src/sim/combat/world_fire.rs::infantry_fire_frame` 另读开火时点，ART 中 GI 为 2、CONS 为 6。Atomic 从 `WeaponFired` 开始播放，动作与出火同步需另外验收。

## 3. 灰熊与犀牛的高弧线

YR `[MTNK] Image=GTNK` 对应包内 `GTNK`。应查 ART 的 `[GTNK]`，两车均为 `150,0,100`。两种主武器都引用 `Cannon`，`Arcing=true`，没有开启 `Lobber`。炮口、重力 6 和 `120MM` 图像均有对应。

**实测。** 沿用 `crates/engine-client/tests/skirmish_pack_projectiles.rs` 的场景构造，平地、静止 AMCV，改变中心间距，记录首次 `ProjectileLaunched` 至 `ProjectileArrived` 的帧差和最高 Z。两车各自读数相同。每格 256 lepton，炮口高 100。

| 中心间距 | Atomic 飞行帧 | Atomic 最高 Z | 高出炮口 |
|---|---:|---:|---:|
| 2 格 | 12 | 163.3 | 63.3 |
| 3 格 | 15 | 222 | 122 |
| 4 格 | 18 | 295.6 | 195.6 |
| 5 格 | 20 | 352 | 252 |

- Atomic 的 `rules/combat.ini` → `yr-core/motion.ini` 的 `YRCannon` → `combat/projectile.rs::launch_projectile_to` → `motion/vector_motion.rs::ballistic_flight_time`。没有指定飞行时间时，用三维距离和重力求最低初速轨迹的时长，向上取整，再按每步先减重力的规则求初速度。5 格时全程约 1.33 个标称秒，最高点高出炮口约 36 个原始投影像素。
- Base 的 `src/sim/combat/world_fire.rs::fireat_launch_aim` → `src/sim/projectile/launch.rs::weapon_launch_speed` → `src/util/native_ballistics.rs`。此类 `ROT=0` 的弹体按炮口至目标的水平距离、重力和 1.2 系数求速，不能直接套武器的 `Speed=40`。普通平地由 `high_arc_root` 和 `fireat_arc_pitch` 选低弧。以同样 5 格、炮口前伸 150、高 100、落点高 0 作连续曲线估算，水平距离 1,130，初速约 90，约 13.5 帧到达，最高 Z 约 191。该估算未模拟 Base 的查表、离散更新和碰撞。
- 另有移动目标差异。Base `src/sim/combat/aim_coord.rs` 对满足条件的移动载具提前瞄准。Atomic 的非追踪炮弹瞄准发射时的位置。HTK 对地也复用同类高弧解，5 格实测 21 帧、最高 Z 449.7，另缺 `FlakTProj` 的散布。

应先验证现有显式飞行时间能否覆盖近远距离。若需要按距离选低弧，让通用运动器接受可配置的求解参数，由预设给值。单独压低绘制高度会让弹体、落点、越障与实际伤害脱节。缩短飞行也可能改变移动目标命中和越岭结果，需单独做确定性与回放验收。

## 4. HTK、HARV 的转轴和出火位置

| 单位 | YR 车体前向偏移 | ART 炮口 FLH | 临时模型层试值 |
|---|---:|---|---|
| HTK 防空履带车 | −80 lepton | 主副均为 65,0,220 | TUR 与 BARL 均 −13 |
| HARV 武装采矿车 | +50 lepton | 75,0,150 | TUR 为 +8 |

Base 的 `src/app/presentation/instances/units.rs` → `src/render/vxl_raster.rs` 在车身坐标系内平移转轴，再旋转炮塔。按 `turret_offset_units` 的比例约 0.165728，分别约 −13.26、+8.29 个模型单位。Atomic 的 `visuals/config/discovery.rs` 会自动找 TUR、BARL，克隆主体设置并跳过同图显式层。`visuals/voxel/pose.rs::model_point` 对接收设置的模型应用位移。直接在主体填原始 lepton 值会连车身一起移，量纲也错。

**温带单层光栅化对照。** 保留自动发现，用同图显式层给出上表整数近似值。车身和炮塔朝向均为 0 时，HTK 车身像素重心保持 (−4.6, −8.7)，炮塔从 (1.3, −22.8) 到 (−7.9, −27.4)，炮管从 (6.3, −15.0) 到 (−2.8, −19.6)。单独转车身 90° 后，平移随车身转动。HARV 炮塔从 (0.2, −21.8) 到 (5.9, −19.0)。这是相对实体锚点的像素重心，用于验证位移方向，不代表最终贴合精度。

**还要对齐两个位置。** Base `src/sim/combat/fire_coord.rs::fire_coordinate` → `src/util/flh_transform.rs` 先沿车身移转轴，再沿炮塔叠加 FLH。Atomic 的 `visuals/config.rs::muzzle_facing` 按一个方向算火光，`combat/projectile.rs::projectile_origin` 另按目标方向算弹体起点，均未叠加车身偏移。横射时两条轴不同，不能把 −80 直接加到 65 上。模型试值只验证转轴。实际改变弹体出生点须按仿真语义处理。

## 5. 其他已定位差异

| 现象 | YR 与 Base 依据 | Atomic 状态 |
|---|---|---|
| FV 连射不换边 | `Weapon1FLH=64,48,180`，`src/util/flh_transform.rs::flh_lateral_for_burst` 按连射序号翻转横向量 | 平地朝 −X 射击，首两发在第 1、5 帧，实测相对坐标均为 (−64,+48)。`MissileShot` 只有一组偏移 |
| 枪口闪光 | `M60`、`Para`、`Vulcan`、`Vulcan2` 指定八向 MGUN，`src/sim/combat/fire_coord.rs::muzzle_anim_name` 按方向选择 | GI 两形态、GAPILL、NALASR 未绑定八向序列。HTK 对地有 Gunfire，对空未绑定。未绑定时仍可能走 `window/visuals/cue_effects.rs` 通用闪光 |
| 命中特效 | `src/sim/combat/detonation_anim.rs` 在普通陆地按伤害分档，另有水面分支 | 两车固定 S_CLSN22，普通陆地基础伤害 65、90 本来也选这一档。FV 的 HE 已有 IFVImpact 绑定 xgrysml2.shp，另验水面和低伤害 |
| 建筑受损仍播放完好动画 | `ActiveAnimDamaged` 等变体由 `src/sim/building_art.rs` 管理 | 除雷达、兵营和空指部，GACNST、GAPOWR、NAPOWR 的受损活动段分别从 3、8、19 起，当前未切段。两座建造厂还缺生产时的 B 动画 |
| 矿场灯与库存脱节 | `src/sim/building_art_storage.rs` 依据可用库存档选择活动槽，YR 两座矿场都有四个槽 | 应先核对当前经济规则有没有相应库存读数，不能把全局现金当成建筑储量 |
| 受损烟火与摧毁表现重复 | YR 雷达有 `DamageSmokeOffset=220,390,150` 和多种损伤粒子，另有爆炸候选 | 包中专用受损烟雾只见 HTNK、NACNST、GAWEAP、NAWEAP。雷达配置了摧毁碎片，多种建筑和车辆共用 S_CLSN58 |

## 复验清单（基线排查时制定）

1. 先做纯表现。雷达从建造到完工，依次经过 51%、50%、49%、修复、断电与复电。检查底座、天线和影帧同步，并覆盖阴影落在地基边缘与相邻单位处的遮挡。步兵按表走八向，再转弯、短停、开火、部署。HTK 与 HARV 固定炮塔转车身，反向再做一次，上坡复验。
2. 补自动化断言。现有 `visuals/tests/discovery.rs` 的正版测试只对部分单位检查阴影，建议补附加层非空、切段和回绕。`visuals/tests/infantry.rs` 增加地图方向到真实帧组的断言。纯表现改动保持格式和回放哈希不变。
3. 单独验证运动语义。用同组距离复测飞行帧和峰值，覆盖贴身、横移、高差、低脊、高崖、FV 双发和横向出火。`skirmish_pack_projectiles.rs` 已检查炮口、越障和命中，但只要求峰值高于炮口，拦不住过高的弧线。合入前按[五档门禁](cncnet-and-testing.md#playtest)记录正式验收。
