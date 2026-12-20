# 遭遇战包局内表现差异排查

[文档目录](../README.md) · [单位外观](../manual/06-visuals-audio-ui.md) · [阵营布局](../manual/interface.md#阵营布局) · [数值对照](skirmish-pack-yr-parity.md)

<a id="m66d"></a>
## M6-6d · 枪火、线尾与碎片的逐帧核对

先查本地词典中 `Anim`、`Burst`、FLH、`Rate`、`DamageFireOffset`、`TrailerAnim` 和线尾递减字段，再比对 YR 1.001 的 `rulesmd.ini`、`artmd.ini`、零售 SHP 及 VERA `2b49b6823` 的实际调用顺序。下表的画面读数来自 Atomic 明文包与本机正版素材的[离屏回归](../../crates/engine-client/src/window/visuals/parity_tests.rs)。参考端按源码和原始配置复核，未做 VERA 双进程同帧截图比对。

| 核对项 | VERA 源码与原始声明 | Atomic 观察与处理 |
|---|---|---|
| 八向闪光 | `src/sim/combat/world_fire.rs` → `src/sim/combat/fire_coord.rs` → `src/util/direction_tables/quantize.rs`。M60、Para、Vulcan、Vulcan2 的 `Anim` 各有八个方向 | GI 两形态、碉堡、哨戒炮已有绑定。每向 MGUN 有 6 帧，亮帧为 0、2、4。原配置只取前 3 帧，且固定碉堡的火点不随枪口转动。改为六帧完整播放，按瞄准方向同时选图和旋转偏移。512×512 夹具第 5 拍上方 280 行的非黑像素由 0 增至 375，第 6 拍回到 0。HTK 两个武器仍用单图 GUNFIRE。M1Carbine 只声明驻军专用 OccupantAnim。野外 E2、FV、ORCA 和 BEAG 无独立枪口动画，关闭多余的通用色块，保留单位自身开火帧。 |
| 连射与线尾 | `src/util/flh_transform.rs`、`src/sim/combat/projectile_delivery.rs` → `src/app/match_runtime/sim_tick.rs` → `src/app/presentation/line_trails.rs`、`src/render/line_trail.rs` | FV 向地图 +X 发射，测试第 2、6 帧两弹从 (10.75, 10.3125, 0.703125) 和 (10.75, 10.6875, 0.703125) 出生，已按 ±48 lepton 换边。保留发射逻辑，去掉多余的黄色菱形。DRAGON 三条 D8D8FF 线尾按每拍减 16 调整，首段 239/255，末段 15/255。以逻辑帧计，未复刻显示刷新率差异。SHP 烟尾仅在[独立夹具](../../crates/engine-client/src/window/visuals/animation_pool/tests/smoke.ini)启用。 |
| 分段淡出 | `src/sim/anim_class.rs`、`src/rules/art_data.rs`、`src/app/presentation/instances/overlays.rs`。`Translucent=yes` 优先于 `Translucency=50` | 旧版的步兵爆炸及防空烟团固定半透明，多处命中与摧毁动画保持全亮。统一用当前 SHP 图号和有效帧数计算四档不透明度。12 种命中、死亡与碎片落地片段各取四个阶段，验证 1、0.75、0.5、0.25。ELECTRO 仍沿用原有循环。 |
| 碎片与节拍 | `src/sim/anim_class/ai.rs`、`src/sim/anim_class/bounce.rs`、`src/sim/game_options.rs`。SMOKEY2 与 FIRE01 至 FIRE03 未开启 `Normalized`，TWLT026 与 TWLT036 开启 | 三种带烟碎片按绝对帧号间隔放烟，悬空碎片与落地闪光共用取帧和淡出。没有地表采样时，以触发位置的高度作为落地面，起抛的 10 lepton 偏移只作用于空中轨迹。火点每图固定 2 拍。落地爆炸在 60 TPS 每图 2 拍，其余五档 1 拍。同一电厂摧毁样本发出 4 枚碎片，第 85 拍碎片和动画池均为空。另用沙盒的三块 VXL 验证空中翻滚和触地静止，实战建筑继续使用金属 SHP。 |
| 保持原行为 | `src/sim/building_art.rs`、`src/sim/anim_class/damage_fire.rs`、`src/app/presentation/ui_overlays.rs`、`src/sim/building_construction.rs` | GACNST、GAPOWR、NAPOWR 半血活动段分别从 3、8、19 开始。GAPOWR 在 51% 无火，50%、26%、25% 各两处，恢复后消失。30 TPS 核对维修扳手七帧。该建筑展开第 0、24、49 拍分别与变卖第 49、24、0 拍离屏 RGBA 相同，变卖第 50 拍无残影。 |

M6-6d 初次验收时，Windows 本地 `ci` 通过 2676 项，`gpu` 通过 54 项，`retail` 通过 38 项，含本次新增的 6 项正版素材回归。六战区视觉绑定、精简规则包、三路逐帧等价与无头依赖隔离通过。两套 500 帧录像复验末帧仍为 `32265c7d0eba294e` 和 `a63fdb791edbee4e`。客户端和无头程序均已完成 Release 构建。

测试按真实开火事件、受控提示与固定镜头分项验证。未覆盖全部地图遮挡、全场景叠色或真人观感。与 M6-6c、M6-7c 一起安排集中手测，离线生成包留到稳定版本。

<a id="live-bindings"></a>
### 实战对象接线复核

范围为明文 `skirmish-pack`。对照 VERA `2b49b6823`、词典与 YR 1.001 的规则、美术、音频和 CSF。下表中的数量来自本包静态声明，不能推导出真人观感。

| 范围 | 参考源码与接入结果 |
|---|---|
| 对象与 HUD | `src/app/input/tooltips.rs`、`src/app/presentation/sidebar_render.rs`。65 个模板中，40 个常规视觉与 24 个可选视觉覆盖除开局自移除标记外的全部对象。35 个战术名称逐项核对 `UIName`，29 个生产按钮核对 `Cameo`。未指定战术名称时，启动和重载复用已本地化的生产标签。资金、四个页签、部署和维修保留英文回退。载荷与弹药沿用四组 Pip，当前无载客模板。 |
| 变卖与时钟 | `src/sim/production/production_sell.rs`、`src/sim/game_options.rs`、`src/sim/anim_class/ai.rs`。按提交技能分别筛选战损特效、提示和音频，移除逆播层不会解禁死亡播报。蓝图与生产者落位事件使用相同的起播逻辑，完好与受损片段从同一帧计时。切速时保存片段当前进度，烟尾按间隔序号轮换，覆盖重复绘制与间隔、候选数均为 2 的情形。 |
| 命中 | `src/sim/combat/detonation_anim.rs`、`src/sim/projectile.rs`。SA、SSA、HARVWH 的六个开火源在瞄准点播 PIFFPIFF，磁暴攻击播 TSTIMPCT。两种空射弹在抵达时播 S_CLSN58 并使用弹坑配置。三种 DRAGON 继续保留淡蓝线尾，无额外烟雾。未给没有火焰弹头的单位安排烧死动画。 |
| 破坏与烟雾 | `src/sim/combat/techno_death.rs`、`src/sim/particles/spawn.rs`、`src/rules/object_type/reader.rs`。战机、围墙和地图墙补上爆炸，电厂各增加一个候选。24 个受损烟雾发射器中新增两种基地车、超时空矿车、两种战机和磁暴线圈。移动对象的小灰烟采用 10 帧间隔、80 帧寿命和垂直初速 9。点发射器只近似烟雾，未模拟粒子系统的风和加速度。 |
| 碎片 | `src/sim/voxel_anim.rs`、`src/sim/anim_class/bounce.rs`。16 种原有建筑之外，油井使用自身列表，两种基地车、灰熊及战机使用金属组，两种矿车使用 TIRE。独立体素组与 SHP 组共用运动采样，轮胎未复刻弹性碰撞。原参考读取区分 `Maxdebris` 与 `MaxDebris`，犀牛、IFV 和防空履带车不强开碎片。移除仅用于显示的占位实体后，实战包规则指纹改变，使用二进制包时需要重新导出。仿真格式与黄金场景保持原值。 |
| 声音 | `src/sim/world/crash.rs` 与原版 `Report`、`DieSound`、`CrashingSound`。11 个动画音效按实际播放的片段触发，建筑无专用损毁声时不再固定叠放一次 Explosion14。电厂使用 PowerPlantDie，战机在移除时播放各自坠毁声。两机型补齐选中、移动及攻击的语音候选和黑鹰第二个发射音。当前音频事件不区分坠落和触地，也未模拟电台前后缀、循环飞行声、采矿口令和传送专用声。两种矿车保留移动语音，不再借用其他车辆的起步声。 |
| 蓄能动画 | `src/sim/world/techno_ai/building_missions.rs` 将两座塔的 SpecialAnim 和充能报告绑定在延迟开火的开始。当前包没有这条前摇事件，保留活动层与实际开火效果，充能层留待 [M8-5](../roadmap.md#m8-world)，避免开火后倒播前摇。 |
| 矿厂 | `src/sim/building_art_storage.rs`、`src/rules/effect_asset_catalog.rs`。按建筑库存选择 L1 至 L4 互斥层，分界为容量的 25%、50%、75%。盟军第四档有声明，零售素材中未找到。Atomic 交矿直接入账，矿厂没有独立库存，维持最低档与单独卸货动作，不按玩家资金或矿车载荷冒充建筑库存。 |

**核对证据**

- 静态对照 189 项。35 个名称键、29 个图标、9 个侧栏文字键、42 组命令语音候选、15 组开火音效候选、11 个动画音效名、24 组碎片上下限与来源一致。语音只比对语音候选集合，不含电台前后缀、音量和随机频率。
- Windows 本地 `ci` 通过 2685 项。精简绑定与三路逐帧测试通过，两套 500 帧录像末帧仍为 `32265c7d0eba294e`、`a63fdb791edbee4e`。Release 客户端和无头程序构建通过。Release 无头程序分别从明文及挂载预设导出的规则包 SHA-256 同为 `58bb716cb6709b674bf38316fdc7433b3986e3747e128365613e355686387715`。
- `gpu` 通过 54 项。RTX 5060、Vulkan、1920×1080 的两万实体合成动画夹具，关闭及开启 128 个独立片段的 P50 分别为 14.803 和 14.639 ms，P95 分别为 16.154 和 16.297 ms。地形均 1 批，不透明精灵由 1 批变为 2 批，峰值实例 20000 和 20128，均无丢弃。此次并行运行本地门禁，数值仅描述这次采样，不代表实战帧率。
- `retail` 通过 38 项，覆盖六战区解析、独立轮胎体素实际出图与音频解码。《The Alamo》第 90 帧盟苏命令栏展开与折叠共四张整图与本地 M6-6d 基线逐字节一致。这里比较的是同机前后版本，真人复测与远端双平台门禁待验。
- 对照本地 M6-6d 的 38 张同名离屏图，37 张逐字节一致。动员兵瞄准点新增 9 个像素，未增加枪口火光。七帧枪口独立截图不变。另存的首帧合成图在 32 个瞄准点共新增 288 个像素。

<a id="m67c"></a>
## M6-7c · 指令与 HUD 反馈

只读核对 VERA `2b49b6823`、YR 1.001 原版 `rulesmd.ini`、`artmd.ini` 与单位、全局词典。下表区分原版可观察行为与 Atomic 选择。运行时仅用[原生配置](../manual/06-visuals-audio-ui.md#tactical-feedback)与已有素材读取通道。

| 对照路径 | 核对结果和接入边界 |
| --- | --- |
| `src/app/input/context_order/orders.rs`、`src/app/input/dispatch/selection.rs`、`src/app/presentation/target_lines.rs`、`src/app/presentation/render/build_instances.rs` | 选中与下令启动 25 逻辑帧计时。普通确认线为实线，两端带 3×3 标记。Atomic 用一像素宽和可配 RGB，攻击优先读取当前观察帧的瞄准意图，移动折线只读剩余命令点。Shift 通过已有 `append` 位追加移动。 |
| `src/app/presentation/ui_overlays.rs` | VERA 按选中或悬停状态显示编队，步兵与建筑使用不同投影偏移。Atomic 以实际血条左上角统一定位，用现有字体绘制 1–9，避开右侧军衔和下方货格。 |
| `src/app/input/tooltips.rs`、`src/ui/tooltips.rs` | 战术拾取后再次检查可见性，延迟 1000 毫秒，显示 10000 毫秒。明文包为 35 个模板配置名称，GI 两形态、灰熊和黑鹰分别对应 `Name:E1`、`Name:MTNK`、`Name:BEAGLE`。不向隐藏蓝图、已离开视野或隐形的实体提供名称。 |
| `src/app/input/messages.rs`、`src/ui/messages.rs` | 原版 `MessageDelay=.6`，VERA 用 16 毫秒时间单位换算为 8640 毫秒，左侧内缩 3 像素，行距 19，通常最多展示 6 行。Atomic 选用本方出厂、落位、损失及命令被拒四类通知。只保留有限行数，不新增聊天协议。 |
| `src/rules/ini_value.rs`、`src/rules/object_type/queries.rs`、`src/app/presentation/ui_overlays.rs` | `PipScale=Ammo` 对应移动单位 `PIPS2` 第 13 帧（零基），空弹不留轮廓。两种战机均为一发。矿车维持五格。原版 FV、HTK 可分别载 1、5 名，E1/E2 的白色及工程师的蓝色对应帧 3、5。Atomic 明文包尚未挂载这些容器，载客格用实际容器进出机制中的入舱夹具验证。没有引入按乘员尺寸折算容量的规则。 |

本地自动化验证覆盖六战区配置、精简规则绑定、代际句柄、目标消失、迷雾、跨帧倒计时、容器与计数器、离屏线条和文字裁剪。三路规则等价及两套 500 帧黄金回放沿用原基准。本地 `ci` 通过 2672 项，`gpu` 通过 54 项，`retail` 通过 32 项。未改动离线生成包。与 M6-6c、M6-6d 一同留待集中手测，验收清单见[集中复测](../roadmap.md#playtest-batch)。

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

- 自动化按可见性、来源代际、生命边界、动画取帧、池回收及六战区素材解码分别检查。素材解码不能证明每个火点在实战中的遮挡都正确。
- 20,000 实体同屏固定场景，单独运行 `gpu_twenty_thousand_water_and_smudges_gpu_ab`。独立显卡（Vulkan），1920×1080，每组离屏采样 60 帧。关闭动画时 P50 / P95 为 13.704 / 15.485 ms，地形与不透明精灵各 1 批。开启 128 个合成片段后为 13.154 / 15.943 ms，地形 1 批、不透明精灵 2 批。峰值实例数 20,000 / 20,128，丢弃均为零。按 CPU 墙钟计到 GPU 完成本帧提交，不含仿真、动画采集、场景构建及回读。单轮 P95 增加 0.458 ms（约 3.0%），不作整场性能承诺。
- 2026 年 12 月 13 日本地通过 CI 2,664 项、GPU 53 项、零售 32 项。对最终火点与扳手锚点、烧死与尾迹原稿以及盟苏画布另做定向复验。剥离绑定通过，明文、挂载预设和加载运行规则三路逐帧相同。两套 500 帧黄金录像末帧仍为 `32265c7d0eba294e`、`a63fdb791edbee4e`。
- 远端双平台与真人手测待验。用《The Alamo》盟苏各至少两分钟，复查建造厂与防御并行落位、半血起火与维修恢复、出售与战损互斥、步兵死亡和碎片落地，异常保留 F9 现场。

## 当前实现与验证

下文第 1 至 5 节保留修改前的对照读数。当前行为以 [视觉预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)、[宿主绑定](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) 和 [HUD 布局](../../crates/engine-client/scenarios/skirmish-pack/ui-layout.ini) 为准。

| 项目 | 当前行为 | 验证边界 |
|---|---|---|
| 雷达与建筑 | NARADR 的活动层有独立影帧，生命值不高于 50% 时切到 46–90，缺电暂停。地基层随主体切帧，建造厂按所属蓝图成功落位触发吊臂，工厂出口按生产状态显示。矿场按空闲、回程、抵达显示灯光 | 六战区读取天线完好与受损的首帧、末帧、回绕影帧并断言非空。单战区 SHP 和 VPL 的共享解码上限从 16 MiB 调到 160 MiB，[混排战区预算另列](m10-2-acceptance.md)。本阶段观测峰值 19,932,929 个像素或表字节。出口和灯光分别是生产与交货提示，未模拟逐门机械行程或每座矿场的四档库存 |
| 步兵 | 共享八向行走表，每帧保持 3 拍。工程师覆盖三处起帧。GI 收展通过替换动画和有向起身段表现。可见受伤触发卧倒、匍匐与恢复，站定后播放交替闲置动作 | 八向逐拍回归覆盖 GI、E2、ENGINEER。受伤表现仅依赖连续可见观测，未赋予减伤或减速 |
| 战车 | HTK 和 HARV 显式炮塔位移。发射原点先沿车身偏移，再按目标方向计算 FLH。火光优先取同次弹体出生位置。FV 首两发横向偏移为 +48 和 −48。另接入八向枪火、受损烟雾和多种销毁图像 | [弹体用例](../../crates/engine-client/tests/skirmish_pack_projectiles.rs)覆盖自动开火、移动目标、地形与连射。HARV 为即击。ORCA 和 BEAG 已接入明文遭遇战包，弹体沿用独立线尾 |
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

以下第 1 至 5 节为历史测量记录。复查当前版本请先看[M6-6d](#m66d)，避免将旧版本缺项重复写入场景。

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

以上为旧版的高弧线读数。现行预设已使用按距离求解的低弧，见[当前实现](#当前实现与验证)。单独压低绘制高度会让弹体、落点、越障与实际伤害脱节。缩短飞行也可能改变移动目标命中和越岭结果，需单独做确定性与回放验收。

## 4. HTK、HARV 的转轴和出火位置

| 单位 | YR 车体前向偏移 | ART 炮口 FLH | 临时模型层试值 |
|---|---:|---|---|
| HTK 防空履带车 | −80 lepton | 主副均为 65,0,220 | TUR 与 BARL 均 −13 |
| HARV 武装采矿车 | +50 lepton | 75,0,150 | TUR 为 +8 |

Base 的 `src/app/presentation/instances/units.rs` → `src/render/vxl_raster.rs` 在车身坐标系内平移转轴，再旋转炮塔。按 `turret_offset_units` 的比例约 0.165728，分别约 −13.26、+8.29 个模型单位。Atomic 的 `visuals/config/discovery.rs` 会自动找 TUR、BARL，克隆主体设置并跳过同图显式层。`visuals/voxel/pose.rs::model_point` 对接收设置的模型应用位移。直接在主体填原始 lepton 值会连车身一起移，量纲也错。

**温带单层光栅化对照。** 保留自动发现，用同图显式层给出上表整数近似值。车身和炮塔朝向均为 0 时，HTK 车身像素重心保持 (−4.6, −8.7)，炮塔从 (1.3, −22.8) 到 (−7.9, −27.4)，炮管从 (6.3, −15.0) 到 (−2.8, −19.6)。单独转车身 90° 后，平移随车身转动。HARV 炮塔从 (0.2, −21.8) 到 (5.9, −19.0)。这是相对实体锚点的像素重心，用于验证位移方向，不代表最终贴合精度。

**旧版的两个位置偏差。** Base `src/sim/combat/fire_coord.rs::fire_coordinate` → `src/util/flh_transform.rs` 先沿车身移转轴，再沿炮塔叠加 FLH。Atomic 的 `visuals/config.rs::muzzle_facing` 按一个方向算火光，`combat/projectile.rs::projectile_origin` 另按目标方向算弹体起点，均未叠加车身偏移。横射时两条轴不同，不能把 −80 直接加到 65 上。模型试值只验证转轴。当前实现已分离转轴与 FLH，存在同次弹体时直接采用已提交的出生点。

## 5. 其他已定位差异

| 现象 | YR 与 Base 依据 | Atomic 状态 |
|---|---|---|
| FV 连射偏移 | `Weapon1FLH=64,48,180`，`src/util/flh_transform.rs::flh_lateral_for_burst` 按连射序号翻转横向量 | 旧测两发横向相同。现行 `MirrorBurst` 已交替横向量，表现复用弹体起点 |
| 枪口闪光 | `M60`、`Para`、`Vulcan`、`Vulcan2` 指定八向 MGUN | 旧版缺绑定。当前四组均绑定，HTK 对地与对空均用单图 GUNFIRE |
| 命中特效 | `src/sim/combat/detonation_anim.rs` 在普通陆地按伤害分档，另有水面分支 | 两车固定 S_CLSN22，普通陆地基础伤害 65、90 本来也选这一档。FV 的 HE 已有 IFVImpact 绑定 xgrysml2.shp，另验水面和低伤害 |
| 建筑受损活动段 | `ActiveAnimDamaged` 等变体由 `src/sim/building_art.rs` 管理 | 现行 GACNST、GAPOWR、NAPOWR 已在半血切至 3、8、19 起帧。吊臂触发见 [M6-6c](#m66c) |
| 矿场灯与库存脱节 | `src/sim/building_art_storage.rs` 依据可用库存档选择活动槽，YR 两座矿场都有四个槽 | 应先核对当前经济规则有没有相应库存读数，不能把全局现金当成建筑储量 |
| 受损烟火与摧毁表现重复 | YR 雷达有 `DamageSmokeOffset=220,390,150` 和多种损伤粒子，另有爆炸候选 | 旧版只有四组专用受损烟雾。当前按建筑分别配置火点、烟雾、爆炸和碎片组，遮挡效果仍需真人验证 |

## 复验清单（基线排查时制定）

1. 先做纯表现。雷达从建造到完工，依次经过 51%、50%、49%、修复、断电与复电。检查底座、天线和影帧同步，并覆盖阴影落在地基边缘与相邻单位处的遮挡。步兵按表走八向，再转弯、短停、开火、部署。HTK 与 HARV 固定炮塔转车身，反向再做一次，上坡复验。
2. 补自动化断言。现有 `visuals/tests/discovery.rs` 的正版测试只对部分单位检查阴影，建议补附加层非空、切段和回绕。`visuals/tests/infantry.rs` 增加地图方向到真实帧组的断言。纯表现改动保持格式和回放哈希不变。
3. 单独验证运动语义。用同组距离复测飞行帧和峰值，覆盖贴身、横移、高差、低脊、高崖、FV 双发和横向出火。`skirmish_pack_projectiles.rs` 已检查炮口、越障和命中，但只要求峰值高于炮口，拦不住过高的弧线。合入前按[五档门禁](cncnet-and-testing.md#playtest)记录正式验收。
