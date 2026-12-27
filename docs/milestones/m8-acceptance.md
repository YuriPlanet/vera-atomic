# M8 · 科技树、战斗时序与战场画面验收记录

[M8 路线图](../roadmap.md#m8-world) · [差异总表](../reference/vera-base-differences.md) · [回归范围](#m8-f) · [当前开放矩阵](../reference/m8-access.csv)

本页按验收批次保留历史数据。各表的帧数、哈希、样本和耗时均对应当时的提交。开发期格式按当前实现原位更新，后续基准见 [M10 录制与复验](m10-foundations-plan.md#verification)。

| 要查的结果 | 起点或阶段 | 证据 |
| --- | --- | --- |
| 生产准入、科技前置与尤里经济 | `925b9925` 起步，`82a17632` 后补验 | [科技树盘点](#m8-tech) · [前序基线](#m8-baseline) · [生产与交货](#m8-admission) |
| 战斗时序、步兵、工厂与观察权限 | `df23b01f` 起 | [D 集成验证](#m8-d) |
| 迷雾、深度、战损、地表、HUD 与音频 | `9d1f9eb6` 至 `4a9acd1b` | [E19–20](#m8-e) · [E21](#m8-e21) · [E22](#m8-e22) · [E23](#m8-e23) · [F 门禁与性能](#m8-f) |
| 后续现场复验 | 四机停靠与 F9 卡顿 | [机场和建筑遮挡](#m8-airfield-depth) · [VXL 与阴影缓存](#m8-vxl-gpu) |

<a id="m8-tech"></a>

## 科技树盘点

[登记表](../reference/m8-roster.csv)和[开放矩阵](../reference/m8-access.csv)保留了最早的文件名，内容随实战包演进。比较生产入口数量时先对齐样本。

| 样本 | 登记 | 声明生产 | 仅预览 | 统计范围 |
| --- | ---: | ---: | ---: | --- |
| M8 收口 | 125 | 90 | 35 | 原版 1–10 级，84 项基础可用、6 项前置可用 |
| [M9-5](m9-plan.md#m9-5) | 125 | 96 | 29 | 同一分母，加入两座船厂和四种舰船 |
| [M10 实战包](m10-foundations-plan.md#entry-checks) | 126 | 126 | 0 | 另计苏军扩展 `HIND`，120 项基础可用、6 项前置可用 |

运行 [离线核对脚本](../../scripts/check-yr-roster.py)，将含有原版 rulesmd.ini、artmd.ini、soundmd.ini 的只读目录作为唯一位置参数。加 `--print-matrix` 可输出候选表供复核。另以 `--print-forms` 复查[附属对象与形态](../reference/m8-forms.csv)。24 条记录包含免费附赠、部署、收起、随从、生成、卸货及部署开火，同一目标可从多个宿主到达。该工具只做审计。客户端仍从原生包载入规则。

登记按类别和原名精确匹配，避免把步兵 `VIRUS` 当作弹头 `Virus`。原版 TechLevel 1–10 共 52 建筑、30 步兵、41 载具及舰船、2 飞机。`HIND` 另列在载具类别。派生形态单独统计。

`Access` 标注用途，`Scope` 列明可用部分和已知限制，`Declaration` 单独记录静态声明。脚本检查缺项、重复、空说明、公开绑定以及说明与声明是否相符。实际可达性还取决于国家、科技前置、工厂及限额，需用运行测试验证。声明生产不代表特殊能力全部开放。

### M8 当时验证了什么

离线脚本另验六个前置组的建筑成员、替代载具与各对象的国家及前置引用。原表中 12 个正限额对象均限制为 1。M8 为 `TANY` 和 `BORIS` 声明了 `ProductionLimit=1`。

| 证据 | 范围 | 限制 |
| --- | --- | --- |
| 静态审计 | 125 条参考记录，90 个声明生产入口，35 个仅预览，另核 24 条附属关系 | 不能由生产声明推断全部前置可达 |
| 费用与工时 | 84 项声明全部匹配，按原版造价、基础速率、工时倍率与围墙倍率，用有理数复算 54 个阶段 | 工厂出口等待另计。多厂加速、低电及实扣资金另验 |
| 参考引用 | 88 个武器节、60 个弹头、29 个弹体、23 组步兵序列、75 组活动动画、274 组音效列表可解析 | 仅核对主副项、活动及损伤动画、选择/移动/攻击/死亡/移动音/创建声的声明，未验全部实体素材 |
| 零售素材 | `retail_roster_cameos_decode` 解码 125 项 Cameo | 不代表全部本体、动画及语音可用 |
| 空指部 | 美方 AMRADR 与其余盟军 GAAIRC 互斥，共用四槽，韩国使用 BEAG | 伞兵接入见 [M10 空援](m10-ability-acceptance.md#air-support) |
| 科技前置 | GADEPT、NADEPT 控制基地车重造，NATECH 控制 NANRCT。核电站满血供电 2000，出售、摧毁撤销 | 维修厂仍只作前置。[核电站战损爆炸](m10-ability-acceptance.md#nuke-timing)由后续阶段补齐 |
| 工程师 | 三种招募条件在本国及异阵营兵营验证，共享 YRFieldService | 生产资格和战场技能分别验证 |
| 战斗与放行 | 已接独立瞄准、两塔蓄能和协作。三方车厂完工后开门 | 自动化与待验边界见 [D 批次](#m8-d) |

## 调用链与范围

只读参考 VERA `2b49b6823`、词典及 YR 1.001 的 rulesmd.ini、artmd.ini、soundmd.ini。原始规则与参考目录同名文件 SHA-256 一致。这里列出此次使用的相对路径。

- `src/ui/tooltips.rs`、`src/app/presentation/sidebar_build.rs` 与 `src/audio/arbiter.rs`。经典生产卡显示名称和价格，移除重复状态底板。专用血条的实体由窗口入口排除通用选框，未重复加过滤器。回退条复用血量阈值。
- `src/sim/production/production_queue_tests.rs` 和 `src/sim/world/techno_ai/building_missions.rs`。国家条件与设施条件分开。新增 [ProductPlacement](../manual/05-abilities-and-econ.md) 的出口等待参数，普通时间到达后由原施法会话占住订单和工位，等待后再尝试落位。阻塞、暂停与撤单由现有队列处理。此阶段尚无产品实体。
- `src/render/vxl_shadow.rs`。按现代渲染要求使用相同姿态和 HVA 采样时钟，覆盖地面和空中两帧合成夹具。未据此推断所有零售活动影帧均可用。
- `src/sim/movement/slope_transition.rs`、`src/app/presentation/instances/units.rs` 和 `src/app/presentation/instances/unit_body_draw_tests.rs`。沿用 Atomic 逻辑帧间姿态平滑，新增有限接触面，半径 0.25 格为本包的视觉选择。参考飞行采用严格速度阈值与转向符号。两型战机均为速度 14、PitchSpeed 1.1、PitchAngle 0，折算门槛 15.4，常规巡航保持平飞。高于门槛时采用默认 30 度横滚。
- `src/sim/infantry.rs`、`src/rules/warhead_type.rs`。12 个实战步兵模板复用计数器、计时状态与伤害钩子。伏地由授权标签驱动，退出视野后重新出现不补播旧动作。部署 GI 未挂该组合。
- `src/sim/combat/world_fire.rs`、`src/sim/vision/cell_reveal.rs`。提交后通过 `OnFire` 揭雾，目标房屋取提交时的值。已可见的中心不增加额外视野。6 格与 4 格边界刷新不作为揭雾半径。按逻辑房屋和共享权限处理，未引入按本机玩家身份影响仿真的分支。
- `src/sim/slave_manager.rs` 对应的五人采矿与 `Side=9` 发展链由前序批次提供。D 批次验证同一套规则可重复编译，沿用原生产和采集回归。

<a id="m8-d"></a>

## D 批次 · 战斗与出厂

只读核对 VERA `2b49b6823`、YR 1.001 的 `rulesmd.ini`、`artmd.ini`、`soundmd.ini`、`keyboardmd.ini`，并对照全局、单位、武器和 ART 词典。逐项字段见[原版对照](../reference/skirmish-pack-yr-parity.md#m8-瞄准协作步兵与视野)。新的命令和规则布局按发布前合同原位校验，未建立旧格式读取分支。

| 实战行为 | VERA 相对调用路径与边界 | 本地行为证据 |
| --- | --- | --- |
| D14 独立瞄准与蓄能 | `src/sim/movement/turret.rs`、`src/sim/combat/fire_error.rs`、`src/sim/world/techno_ai/building_missions.rs`、`src/app/presentation/instances/units.rs`。瞄准按帧推进。蓄能就绪不保证发射 | [瞄准轴](../../crates/engine-sim/src/combat/weapons/tests/axis.rs)验证共用转角预算、冷却跟踪、代际失效与回正。[并行采集](../../crates/engine-sim/src/combat/weapons/targeting_determinism_tests.rs)对比 1、4、8 个工作线程的预算、游标、诊断及逐帧哈希。实战[弹体发射](../../crates/engine-client/tests/skirmish_pack_projectiles.rs)按发射轴校验偏移。[两塔动作](../../crates/engine-client/src/window/visuals/building_event_tests/charge.rs)从真实工作量取帧，打断无发射 |
| D15 共享协作 | `src/sim/tesla_charging.rs`、`src/sim/world/techno_ai/ares_prism_forwarding.rs` 与上述建筑任务。实战单层，夹具验证多级。按确定性顺序选唯一来源，不复刻旧遍历顺序 | [协作原语](../../crates/engine-sim/src/combat/weapons/tests/cooperation.rs)验证防环、占用、门槛、断链、代际与 256 个接收方争用 256 个来源的预算续查。[实战边界](../../crates/engine-client/tests/yr_core_equivalence/networks.rs)验证相邻警戒可用、远处子格排除和供电切换 |
| D16 姿态与欢呼 | `src/sim/infantry.rs`、`src/sim/movement/infantry_action.rs`、`src/rules/warhead_type.rs`、`src/app/input/commands.rs`、`src/sim/world/world_commands/records.rs`。受击姿态影响玩法，欢呼仅影响表现 | [姿态与受击](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/technology.rs)核对资格、恐惧衰减和弹头。行动、易主或失去视野中止旧欢呼。[八向片段、复按和观测开关](../../crates/engine-client/src/window/visuals/animation.rs#L17)（`gestures::tests`）含逐帧哈希比较。游泳只验动作，水陆资格归 M9 |
| D17 出厂与易主 | `src/sim/production/production_queue.rs`、`production_spawn.rs`、`src/sim/door.rs`、`src/sim/world/techno_ai/factory_unload_tests.rs`、`src/app/presentation/instances/shp.rs`。等待期沿用同一已结清订单 | [易主与堵塞](../../crates/engine-sim/tests/production/production_during_charge.rs#L660)（`handoff`）核验期限、撤单、限额、重入和资金。[三厂六条出口](../../crates/engine-client/src/window/visuals/building_event_tests.rs#L477)（`handoff`）验地面门和顶棚互斥。[兵营](../../crates/engine-client/src/window/visuals/building_event_tests.rs)按三阵营分别比对出门像素与拾取 |
| D18 开火与信息权限 | `src/sim/combat/world_fire.rs`、`src/sim/vision/mod.rs`。按实体目标归属与房间授权提供短暂视野。裸地格没有受害方，边界刷新不扩大半径 | [授权边界](../../crates/engine-sim/tests/fog_targets.rs)验连续射击、隐形、重盖、射手消失和共享切换。[观察方快照](../../crates/engine-client/src/session/snapshot/tests_fog.rs)过滤隐藏端点、未公开意图与失效句柄。[三路实战](../../crates/engine-client/tests/yr_core_equivalence/skirmish.rs#L6)（`battle`）比对开火、隐蔽射击、断电后重蓄能与出厂期间的归属转移 |

### D 批次门禁与自审

本地 `test.ps1 -Tier ci` 通过。锁定依赖全仓测试共 2,793 项通过，另列 96 项专项。依赖边界、许可证、无头依赖隔离、格式、严格 Clippy、仿真禁用项、文档链接均通过。Release 客户端和无头程序已构建。从本批起点算起，120 个改动或新增的 Rust 文件均有许可头，最长 799 行。

| 场景 | 复验帧数 | 末帧哈希 | 完整录像 SHA-256 |
| --- | ---: | --- | --- |
| `movement-lifecycle` | 500 | `32265c7d0eba294e` | `bbe15d6da3ed30e27c2c00a506631b965d96a9e8aa99c4f7f67a14d9dd871959` |
| `combat` | 500 | `a63fdb791edbee4e` | `bed117ddb83ce5dce872ee3129928e78c30053832304583d9d0e8cda982118ac` |

Release 无头程序为每个场景分别以 1、4、8 个工作线程录制和复验，三份结果均与[原基准](../../.github/baselines/scale-hashes.json)一致，未刷新黄金文件。新瞄准与协作状态只挂在声明相应能力的模板上。[明文编译、挂载预设包后编译、加载另一进程独立导出的运行包](../../crates/engine-client/tests/yr_core_equivalence.rs)三路逐帧对比一致，另验观察开关不影响仿真哈希。注册核查覆盖 125 项及 24 条附属关系，其中有生产声明的 90 项与仅预览的 35 项分开统计。

本地完整执行 `pwsh -File ./.github/scripts/test.ps1 -Tier ci,gpu,retail -IncludeFont`，退出码 0。专项通过 GPU 54 项、字体 1 项、正版素材 40 项（38 + 1 + 1）。余下的 `scale` 留在远端执行。兵营出场使用正版素材逐帧检查 `GAPILE → GI`、`NAHAND → E2`、`YABRCK → INIT`，各检查出场起连续 12 帧的非透明像素拾取。首帧另做离屏图像差分，三方门前步兵被建筑遮掉的像素均为 0，同一建筑仍可遮住身后的步兵。

集成显卡，Vulkan，1920 × 1080。[战斗效果开关对照](../../crates/engine-client/src/window/visuals/fx_scale_capture.rs)采用同一构建、20,000 个精灵、8 道光束、4 处冲击和 8 条拖尾，每段 60 次采样。P95 为 CPU 提交至 GPU 完成的墙钟时间，不含场景更新、光照网格、几何生成或读回。四段均无精灵漏绘。

| 顺序 | 关闭 A1 | 开启 B1 | 开启 B2 | 关闭 A2 |
| --- | ---: | ---: | ---: | ---: |
| 绘制批次 | 3 | 6 | 6 | 3 |
| P95（ms） | 39.818 | 38.253 | 39.358 | 38.209 |

此项只比较效果开关。跨提交的三轮性能对照和新增世界画面专项见[本地收口](#m8-f)。

### D 批次五维自审

1. **屎山审查**。旧客户端在开火后 12 帧重复给可见对象排序。现在仅按当前实体目标收集坐标，地格命令和已提交的发射免查。协作来源复用空间索引和预算，超限时记录首个未完成的接收者，下一帧从该处继续。
2. **项目初心**。瞄准、贡献、导航空闲和完工交接均有原生 INI 回归。交接沿用原订单和支付结果，接收方队列已满仍保留两件已付清的产物。迷雾测试覆盖两端可见而中间对象隐形的情况，待执行命令仅向所属方公开。
3. **原版行为**。复核出厂、卧倒、蓄能、支援与揭雾的实际触发点。灰熊连续向西射击时，纠正了冷却中提前回正导致第二发延至第 102 帧的偏差。现于第 24、84 帧发射。[无独立轴的视觉挂件](../../crates/engine-client/src/window/visuals/runtime_tests/aim.rs)在发射当帧采用已提交方向，下一帧再跟随可见命令。
4. **历史包袱**。删除被取代的客户端转向推算、重复观察过滤与 `Train.Release` 配置。仅维护当前命令和规则编码。欢呼可随命令流重播，不增加仿真状态。
5. **UX 与预设**。用 `YRCrawl`、`YRBay` 和 `YREmplacement` 封装重复参数。六种固定阵位把四个轴参数收为一项，封装前后的运行规则包均为 84,736 字节，逐字节一致。三方兵营按真实出口检查首段画面和拾取。

真人复测及远端 Windows/Linux 规模流待验。E 批次的自动化结果见下文。

<a id="m8-e"></a>

## E19–E20 · 迷雾、遮挡和受击姿态

以 `9d1f9eb6` 为 E 批次起点。只读对照 VERA `2b49b6823`、本地词典、YR 1.001 原版 INI 和二进制素材。对应路径和逐项限制见[差异总表](../reference/vera-base-differences.md#m8-audit)。下文的参考源码路径均相对 VERA 仓库。

| 专项 | 参考和本地自动化证据 |
|---|---|
| 雾边 | `src/sim/vision/cell_reveal.rs`、`src/render/shroud_buffer.rs`、`src/render/shroud_compose.wgsl`。地形和世界层共用逐像素权重。检查未探索区的斜边与临时迷雾交界，覆盖亮缝、透明像素、HUD 不染色和重新揭雾。独立配置验证方向发光遮罩只作用于获准的画面。实战探照灯与扩展投影留给 M10-12。 |
| 建筑记忆 | `src/sim/vision/fog_objects.rs`、`src/app/presentation/instances/fogged.rs`。[记忆缓存](../../crates/engine-client/src/window/visuals/fog_memory.rs)按观察方保存最后可见的主体、损伤、门、地基、影帧与调色。上限 8,192 栋、64 MiB，另限 65,536 个资源格。实战夹具冻结期间逐像素对照，重见空格后清除。 |
| 建筑与矿物 | `src/render/{building_zshape,overlay_zshape,zshape_skips}.rs`。保持 `BUILDNGZ.SHA` 有符号深度，实测建造厂左裁切。当时分组检查的 `SLOP01Z..04Z` 为压缩资源，矿格依实际 TMP 地表落地。《Anytown》四向坡、三档缩放核对遮挡。核查 196 组建筑附层，雪地素材中 172 组有非空配对影帧，其他五组素材各有 171 组。 |
| 飞行和拾取 | `src/sim/world/{display_registry,display_layers}.rs`、`src/render/{vxl_shadow,aircraft_shadow}.rs`。主体、部件与影子共用 HVA 帧及姿态。运输机飞越建造厂[连续 30 帧](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/motion.rs)共检查 58,168 个不透明像素，GPU 遮挡错误和拾取遗漏均为 0。地面反例仍有 601 像素被建筑遮挡。 |
| 动作 | `src/sim/combat/area_rocker.rs`、`src/sim/rocking/impulse.rs`、`src/app/presentation/screen_shake.rs`。同表面可见命中按来源方向、距离和重量驱动倾斜，车身跟随实际射向，坡面、转向与后坐共用姿态。双轴震屏独立配置，不改变拾取和 HUD 坐标。 |


<a id="m8-e21"></a>
## E21 · 真实触发与战损

本地实战包及其零售离屏夹具使用《The Alamo》。下列帧号从各夹具起点算。规则基准 15 TPS，`GameSpeed=2` 播放 30 TPS。绝对帧间隔与客户端调速分开核对。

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
- 另试 `XMP20T6` 时，场景初始化在 `Spawn` 索引 201、地格 (99, 139) 返回 `InvalidFootprint`。[M9-1](m9-plan.md#m9-1) 已定位并修正预置落位，水岸画面仍待真人确认。
- 零售 `Wake=WAKE1` 用于水上移动。核查 `src/render/tile_atlas.rs`、`src/app/presentation/render/build_instances.rs` 与 `draw_passes.rs` 后未找到静态岸线自动起浪的原版依据。实战包另启用 Atomic 岸波（2000 ms、10 像素、峰值 28%），保持地形单批次。水岸遮罩按混合瓦片和本图开阔水的色位估计，透明填充不作为岸线。
- 合成 GPU 校验水侧增亮、陆地不变。实战包直接读入 `XMP03T4`，岸波开关在四个采样相位各改变 2889、6394、11053、13854 个像素。60 帧 PNG 与接入前同参数的独立叠加样例逐字节相同。参照 `src/app/presentation/instances/overlays.rs`，在《The Alamo》同高矿格输入 12→0→12 的受控观察量。两种矿图均随量换帧，采空无残留。该夹具不更改开采或宝石再生规则。
- 基础方向遮罩保留，零售档案未找到 `ALPHATST.SHP`。探照灯与扩展投影统一在 [M10-12](../roadmap.md#m10-12) 验收。本节不代表 M8 全量门禁或真人复测通过。

<a id="m8-e23"></a>

## E23 · 声源权限与界面复测

- 只读核对 VERA `src/audio/{sfx,vox,voice_queue,arbiter}.rs`、`src/app/match_audio.rs`、`src/app/match_runtime/sound_dispatch.rs`、`src/sim/vision/mod.rs`、`src/render/radar/{tracker,events,minimap}.rs` 与 `src/app/presentation/render/build_instances.rs`。在已有事件权限上，带位置的效果音可再限制为当前可见或已探索。按实际地表可视位核对 `soundmd.ini` 的 `PsychicAmplifierLoop`，未探索区域静音。静音不影响已授权的单位应答。
- 50 项本地音频测试通过。含循环声源开头、移动和收尾，暂停时相机移动，销毁、迷雾、观察方切换、消息通道已满时的撤销，重新进入观察和无声卡解码。实战三阵营分别核对 022、023、057、058、079 号胜、败、维修、出售和晋升语音。出售只用获准的移除事件，失去该格视野时不会越权补播。隐形探测在合成 INI 中使用真实可见性与雷达条件验证，未假造零售 EVA 或潜地事件。
- HUD 只读核对 VERA `src/ui/sidebar/{layout_spec,sidebar_view,gadget_flash}.rs`、`src/ui/tooltips.rs`、`src/app/input/{gadget_input,commands,cursor}.rs`、`src/app/presentation/{sidebar_gadgets,sidebar_build,sidebar_render}.rs` 和 `src/sim/production/factory.rs`。实战包三套阵营界面以同一布局入口验证单侧栏、整行裁剪、生产进度、暂停、恢复和完成。普通控件静止 1000 ms 后显示提示，生产图标即时显示，10000 ms 到期。
- 选中反馈只读核对 `src/app/presentation/{ui_overlays,selection_brackets}.rs`、`src/app/presentation/render/{build_instances,draw_plan_lowering}.rs`、`src/rules/ruleset/lookup.rs`、`src/render/bit_font.rs` 和 `tools/procedural_drawing_oracle/{control_group_status,unit_health,building_brackets}.json`。原生尺寸下车辆血条边框 36×4，步兵 18×4，仅选中时绘制。以车辆中心 (80,80) 的对照记录核验编队 0，左上角 (63,56)，11×13 内 78 黄、65 黑，逐点掩码一致。高倍缩放统一放大血条、编队号、军衔及载荷，舍弃参考程序单独固定血条尺寸的分歧。
- `retail_skirmish_unit_group_rank_and_cargo` 在《The Alamo》实测 1×、1.5×、2× 悬停和选中、重装大兵两形态与狂兽人的上移、矿货与载员行、两种战机弹药。立体选框按占地和 ART 高度投影，后侧 10 段测深，前侧 11 段叠绘。建造厂、电厂与两座不同遮挡条件的线圈验证屋顶、地基和左下角编队标签。

<a id="m8-e23-tools"></a>

### E23 · 维修、出售与单建筑供电

- 只读核对 VERA `src/app/input/{power_mode,hotkeys,commands,cursor}.rs`、`src/render/{cursor_atlas,selection_overlay}.rs`、`src/app/presentation/ui_overlays.rs`、`src/app/presentation/render/object_extras.rs`、`src/rules/object_type/queries.rs`、`src/sim/building_power.rs`、`src/sim/world/world_orders.rs`、`src/sim/production/{factory_lifecycle,can_build}.rs`、`src/sim/docking/{building_dock,airfield_reload}.rs`，以及词典、`rulesmd.ini` 和 Ares 3.0p1 的 `new/buildings/togglepower`、`MouseCursors`。
- [实战工具](../../crates/engine-client/scenarios/skirmish-pack/sidebar.ini) 共用 `PickSelf`。被点中的对象发起已有主动技能，按钮、热键、指针与点击共享规则准入。只读预检和命令提交共用判断，点击不改变费用或结算时机。工程师仍按目标技能执行。
- 单栋供电在原版默认关闭。实战包主动绑定 `B`，不增设侧栏按钮。按耗电或需电且允许关电的规则挂载 23 个模板，含两种地图入口。控制单栋用电、工厂推进、武器与支援、雷达、控制中心及区域重盖。维修与出售仍可用。飞机补弹沿用所属方供电条件，不额外推导机场断电会清空停机位。
- [纯 INI 回归](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/switch.rs) 覆盖准入、停产与恢复、拒绝新订单、雷达并存、解除支援、战损、变卖和易主。自定义热键、拒绝图案和观察权限分别有负例。盟友只能看到扳手，不能从位置偏移推断手动断电。 [三路规则回归](../../crates/engine-client/tests/yr_core_equivalence.rs)保留原先 1,300 帧经济场景，再执行切断和恢复供电。仅挂载预设的一路开启表现采集，仅运行包一路预检，两处均不影响逐帧状态哈希。
- [零售离屏回归](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/tools.rs) 核对按钮 170–189、工程师 150–169，每帧 64 ms，禁止维修 190。供电开关使用静态 339 和 384。扳手与断电图标各 7 帧，单独出现居中，同时出现时偏移 (−7,−7) 和 (18,18)。15 TPS 连续 60 帧核对雷达、位置、断电红圈及恢复。 另在同一对局逐帧比较建筑主人和盟友。前 8 帧仅主人可见断电标，恢复后 8 帧两个视角的截图逐像素相同。盟友看到的单个扳手始终居中。
- VERA 与 Ares 为两种图标共用 `mousepal.pal`。实查 `poweroff.shp` 的 53 号索引在 YR 色板解为灰蓝色。按图像中禁用圈、闪电的索引区间单独配色，保留红圈与金色至灰蓝的脉冲。状态图标不叠加地图光照或建筑染色，常规附层保留原行为。此项是可读性修正。真人手测待统一执行。

<a id="m8-f"></a>

## M8-8 · 本地收口

本节记录从 `9d1f9eb6` 到 `4a9acd1b` 的 E 批次实现及收口时的测试。A–D 的准入、经济和战斗时序沿用[已有实测](#m8-d)。E 批次新增和修正实战包配置，包指纹随之改变。两套原始黄金场景不含这些配置，继续对照同一份基准。

### 工程门禁和回放

- 在 Windows 本机执行 `pwsh -File ./.github/scripts/test.ps1 -Tier ci,gpu,retail -IncludeFont`，合并运行通过。专项通过 GPU 58 项、字体 1 项和正版素材 60 项。随后 `02753d8d` 只增加两条并发用例及其测试模块，重新执行 `ci`，常规测试 2,832 项通过、0 失败。120 个专项中剩余 1 个为远端规模用例。
- 八个 crate 的依赖、许可证、仿真禁用项、无头隔离、格式、严格 Clippy 和 Markdown 链接检查均通过。从 E 批次起点算起，233 个新增或改动后保留的 Rust 文件均有版权及 GPL 文件头，最长 799 行。
- `02753d8d` 的 Release 客户端和无头程序以锁定依赖构建，分别检查 `--version`。二进制 SHA-256 前缀为 `83145D4E51548D43`、`8F06BA915F537E62`。无头程序使用 `--no-default-features --features app`。
- Release 以 1、4、8 个工作线程分别录制并验证两套 500 帧场景。各线程数的完整文件逐字节相同，SHA-256 与[仓库原基准](../../.github/baselines/scale-hashes.json)一致。移动与生命周期为 6,421 字节，末帧 `32265c7d0eba294e`。战斗为 6,258 字节，末帧 `a63fdb791edbee4e`。未改写当时的基准或布局。

### 实战包与专项回归

- [原版登记审计](../../scripts/check-yr-roster.py)核对 125 项、24 条附属关系和 90 个声明生产入口。当时分组测试零售素材、图标、音频、状态层和实际下单。[统一战区](m10-ability-acceptance.md#统一战区素材预算与本地门禁)的后续结果另列。35 个仅预览项不能下单，不把素材可解码计为完整玩法。
- [三条输入路径](../../crates/engine-client/tests/yr_core_equivalence.rs)分别用明文、另行导出的预设库和剥离符号的运行规则包启动。相同输入逐帧核对 1,302 帧，末帧 `23a97a1b567ddc13`。第 1,301、1,302 帧检查手动断电和复电，表现采集开关及只读预检不改变结果。
- [并发关联测试](../../crates/engine-client/tests/yr_core_equivalence/links.rs)使用真实包和合成矿区。12 座矿场的搜索区相交，60 名矿工只向所属矿场返货。825 帧逐帧核对实际清仓量和资金差额，普通矿每份 25、宝石每份 50。每座同时损失一人，第 499 帧共 48 人，第 500 帧恢复至 60 人。另验 12 对线圈争用 36 名充能者，每组 3 人只计一次，接收方消失后转给另一座。两项均不提高仿真预算。
- 本地复跑 16 项实战包零售画面测试。与本批开发期间的原图对照，851 张对应图中 771 张像素相同，80 张差异集中在协作放电、步兵直击和运输机受控飞越。三段均按收口代码重新导出。动画审阅以 15 TPS 为基准，方向对照另标慢放。GIF 仅用于看动作，精确颜色、深度与遮挡以原始离屏帧及测试断言为准。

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
- [动态影和粒子](../../crates/engine-client/src/window/visuals/particle_scale_capture.rs)复测 P95 38.660 ms。20,000 道影子、20,000 个主体与 2,048 个粒子峰值共 42,048 个精灵。粒子池按预算拒绝 17,952 次请求。已接纳的精灵无遗漏，帧缓存 6 项共 6,160 字节，不透明 1 批、透明 24 批。

### 五维自审

1. **代码质量**。点选、热键和侧栏共用技能准入。检查状态图标配对、声音撤销、建筑记忆上限和排序。并发回归核对交货归属、限额与释放。
2. **项目初心**。技能、事件、颜色、观察范围和动画由原生 INI 声明。修理、出售、供电与地面指令保留在既有技能系统。只读观察不产生第二套账本。
3. **原版行为**。参考 VERA 调用路径、原版 INI 及实际零售图像。统一缩放，保留硬件深度和现代色板。岸波、车体回弹和断电标配色作为实战包体验调整单列。
4. **历史包袱**。去掉被替代的专用点选分支和重复判定。建筑动态影与主体共用时钟。没有旧格式读取分支、独立供电账本或多列侧栏。
5. **操作与封装**。三项建筑操作共用点选工具与现有热键绑定。维修光标和工程师不同。盟友可见的扳手居中，不因隐藏的断电标挪动。玩家可从提示区分未开放项目与生产限制。

### 本批未覆盖的验收

- 真人复测按[集中清单](../roadmap.md#playtest-batch)安排，覆盖十国与三阵营开局、操作习惯、密集战斗、音频、供电与视野切换。此次未覆盖 CnCNet 安装目录。
- Windows 和 Linux 的 `standard`、`full` 规模流及发布留待后续授权。局部并发测试和 GPU 压力数据不能替代远端仿真规模测试。
- `XMP20T6` 的预置落位已由 [M9-1](m9-plan.md#m9-1) 复验。毒云伤害、探照灯与扩展投影等范围见[路线图](../roadmap.md#m10-12)。独立展示片段不作为特殊玩法已开放的证据。

<a id="m8-airfield-depth"></a>

## M8 复验 · 空指部四机同停

- 只读核对 VERA `2b49b6823` 的 `src/sim/world/display_registry.rs`、`src/app/presentation/instances/{units,foot_depth}.rs` 和 `src/render/{native_z,building_zshape}.rs`。固定翼接地在地面层，离地进入高空层。矿车的停靠修正不适用于飞机。词典与 YR 1.001 的 `rulesmd.ini`、`artmd.ini` 确认美国空指部共用 `GAAIRC` 美术，`DockingOffset` 决定机位，`ZShapePointMove` 只调整深度图原点。
- [实战包](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini)为两座空指部补齐 `ZShapePointMove=60,30`。只改这一项，原测试中 0 号位从 188 提高到 307 像素。温带素材按两种机场、完好与半血、两种机型、四个机位和 32 个朝向检查，机场写入深度最多领先机身 10 行。两种战机以 `DepthBias=11` 留一行余量。这是 Atomic 的机身深度校准值，作用于机型全部姿态。坐标、投影、影子、天空分层和通用建筑公式保持不变。
- [四机坪离屏测试](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_world/pads.rs)在《The Alamo》的地形上构造四机停放画面。保留同一组飞机和地形，仅移除机场作为参照，逐像素验证机身颜色和拾取。完好 `GAAIRC` 四个机位分别保留 532、666、581、803 个像素，半血 `AMRADR` 对调机型并取第 28 个朝向（从 0 计）后分别保留 751、587、809、595 个像素。两组均与参照完全一致，0 号位都达到同机型 2 号位的 90% 以上。机翼互相遮挡仍会造成机位间数量不同。当次配置验证覆盖六组零售素材，真人起降复测待验。

### 建筑深度图偏移复查

- YR 1.001 原始 `artmd.ini` 与 VERA `2b49b6823` 的同名文件 SHA-256 一致。[注册表核对脚本](../../scripts/check-yr-roster.py)按 `rulesmd.ini` 的 `Image` 查 ART，覆盖实战包 44 个建筑主视觉（含可选和地图模板）。其中三方战车厂、三方矿厂均为 `30,15`，两座空指部与盟军维修厂 `GADEPT` 为 `60,30`，苏联维修厂 `NADEPT` 为 `65,35`。其余 34 项为零。此次补齐两座维修厂。原版 `NATBNK` 的条目已注释，`CASANF09` 和借用 `GADEPT` 美术的 `YADEPT` 没有实战建筑模板。
- 只读核对 ART 词典和 VERA 的 `src/rules/art_data.rs`、`src/app/presentation/instances/{shp,building_sale_draw_tests}.rs` 与 `src/render/native_z.rs`。正常和受损主体使用 ART 偏移，建造与变卖期间归零。[YR-Core](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)在建造和部署预设显式复位，保持原有图像位置、地基及深度种子。
- [合成用例](../../crates/engine-client/src/visuals/tests/building_depth.rs)验证同图替换时只改变深度采样，受损层仍继承主体。[零售预设绑定检查](../../crates/engine-client/src/visuals/tests/discovery.rs)覆盖主体、建造和附着层。[零售素材加载回归](../../crates/engine-client/src/visuals/tests/discovery/retail.rs)已通过，检查建筑主体不沉入地表，解析建造与受损图层的实际帧。另通过 GPU 深度与拾取、兵营出厂、变卖、悬崖遮挡和四机同停定向回归。真人遮挡复测待验。

### 建筑主体与附着图层深度复查

- 对照 YR 1.001 词典、`artmd.ini` 和 `rulesmd.ini`，核查 VERA `2b49b6823` 的 `src/rules/art_data.rs`、`src/sim/building_art.rs`、`src/sim/anim_class/object.rs`、`src/sim/movement/ground_pose.rs`、`src/app/presentation/instances/{shp,helpers}.rs` 与 `src/render/native_z.rs`。[离线核对](../../scripts/check-yr-roster.py)覆盖 44 个建筑主视觉，`NormalZAdjust` 均为零。原版 `GAFSDF=-10` 不在实战包内。建筑主体已有绘制偏移，不能重复加值。
- 按实际绘制分支核对 125 个图层绑定（含完好、受损及共用图层）。91 个 SHP 槽位取 `DepthBias = 2 − 槽位 ZAdjust`，槽位值为零也覆盖动画自身的值。`YSortAdjust` 单独取 `(槽位 YSort − 256) × 15 / 256` 四舍至投影行。7 个建筑 VXL 部件取 `−TurretAnimZAdjust`，排序原点额外前移 32 leptons，折合 −13 行。光棱塔、磁暴线圈没有走体素炮塔分支，不套用其 −100。12 个开门替换层按门体和顶盖分别取 20、40。其余 15 个地面层中，地基取 3，门下地板取 2，苏军车厂地板不套用 `UnderDoorAnimZAdjust=-45`。
- [附着层](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)只测试深度，按独立排序键绘制和拾取。Atomic 以更大的世界深度表示靠前，建筑附着件从底边向上每三行增加一级。SHP 和 VXL 均用宿主表面作下限，避免裁剪后的短帧沉入主体。这是对 Atomic 现有深度图的适配。移动单位维持原有共用底边和梯度。
- 对照 `src/render/locomotor_visual.rs`、`src/app/presentation/instances/{shp,units}.rs` 的建筑绘制点和部件顺序。VXL 锚点取 `(-TurretAnimX,15-TurretAnimY)`，巨炮两件共用 `-3,-13`，炮管按 `FrontArc=28,12` 切换前后。底座自带的 SHP 影帧原先可能晚于炮塔绘制，在迎面斜向出现暗线。建筑配对影帧改入已有地面投影批次，保留地形深度与迷雾过滤。
- [实战包离屏回归](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/mounts.rs)在《The Alamo》地形上构造 32 个朝向，检查部件顺序，并每隔四个朝向切换一次底座阴影。首个朝向在 824×360、2 倍缩放下，修复前 11,404 个不透明部件采样中 56 个被压暗，修复后为 0，地面仍有阴影。这里验证的是图层合成，未验收矿场炮塔与个别烟囱之间的局部遮挡。
- `retail_building_mounts_gallery` 同步改变六栋建筑的炮塔朝向，地基不转。设置 `VERA_TEST_ARTIFACT_DIR` 后从同一次离屏绘制保存 32 张全景和六组分图，检查相邻朝向有可见变化。预览统一每朝向 100 毫秒，仅用于检查遮挡和锚点，不测实战转速。当次六组零售素材加载、建筑与坡面遮挡、GPU 与拾取、机场四槽及回放校验通过。
- 盖特机炮的独立俯仰。YR 1.001 的 `YAGGUN` 没有覆盖 `FireAngle`，`TurretAnimX/Y=0/15` 与建筑抬升相抵。VERA 的 `src/render/unit_atlas_tests.rs` 将整个模型归入 C0，`src/rules/object_type/reader.rs`、`src/sim/world/lifecycle/reveal.rs` 与 `src/sim/game_entity.rs` 给出初始水平姿态和缺省目标仰角 8/256 圈。`src/app/presentation/instances/shp.rs` 经 `src/render/vxl_raster.rs` 将俯仰作用于整个 C0。实战包在 `YAGGUN` 附着层用 `BarrelPitch=2048` 表达稳定姿态（上仰 11.25°），未模拟落位时从水平转至目标角的短暂过渡。保留两帧 HVA、原锚点与深度，未改共享预设。六组同场离屏图中仅此建筑 32 个朝向发生变化，其余 160 张 PNG 逐字节相同。
- 范围限于已绑定图层。`src/sim/building_art_storage.rs` 根据实际库存选矿厂灯组，不把另外三组灯同时挂上。维修厂服务阶段动画、无可用素材的 `GAGAP_A` 未当作常驻层补入。

<a id="m8-vxl-gpu"></a>

## M8 复验 · 动态 VXL 与阴影缓存

### 核对与实现

复验针对多车同时移动、转向和摇摆时的帧耗时。原有精灵由 GPU 合成，但每种新姿态都先在 CPU 上展开体素、画出完整图像和投影，再上传像素。连续运动产生大量只出现一次的姿态。新路径复用模型，保留原来的颠簸、后坐、炮管回缩、贴坡和 HVA 动画。

只读核对 VERA `2b49b6823` 的以下调用链。

- `src/app/presentation/instances/units.rs`、`src/map/voxel_pose.rs`、`src/map/voxel_slope.rs`、`src/sim/game_entity/voxel_recoil.rs`、`src/sim/rocking/rocking_system.rs`。核对车身和部件朝向、局部枢轴、坡面、后坐和摇摆的合成顺序。
- `src/render/unit_pose_cache.rs`、`src/render/voxel_gpu.rs`、`src/render/voxel_image_cache.rs`、`src/render/vxl_raster.rs`、`src/render/vxl_shadow.rs`。核对常驻模型、动态姿态、占用列、阴影节和深度。另按词典与原版规则、美术定义检查 `NoShadow`、`ShadowIndex`、`TurretOffset`、`TurretRecoil` 和炮管行程。Atomic 的动态阴影继续取当前 HVA 帧。

[投影准备](../../crates/engine-client/src/visuals/voxel/plan.rs)验证部件、变换、画幅和工作量。阴影按模型、HVA、部件、帧、姿态、偏移、空地比例及实际承影面缓存，不依赖调色板。仅当变换后的平面坐标与体素高度无关时使用非空列。倾转或摇摆时保留体素高度。

[计算通道](../../crates/engine-client/src/gpu/sprite/voxel.rs)按设备保留 8 MiB 模型数据和 8 MiB 临时输出，另有姿态描述及任务索引。每批最多 512 个部件、32,768 个工作组和 1,048,576 个含行对齐的输出像素，并检查覆盖工作量。缓存全命中时不发计算任务。新材质在本帧世界绘制之前生成，与现有精灵共用一次提交，无逐帧回读。局部深度只决定体素遮挡，多部件共面时用 1/4096 像素的深度分档和稳定顺序消除微小插值差。世界深度仍取底边扫描线，阴影仍贴承影面。

[CPU 采样](../../crates/engine-client/src/sprite/pixels.rs)只在命中候选需要透明度、坡面需要支撑行、离线读取、设备能力不足或计算预算不足等情形生成。结果按帧共享，缓存预先计入潜在的像素和支撑行。已生成的 CPU 像素可直接上传，避免重复计算。模型缓冲区满时只在批次之间回收，排队中的部件地址保持有效。

### F9 对照方法

使用同一份全科技遭遇战 F9，固定末帧镜头、约 3.11 倍缩放和选中组的 10 个句柄（6 辆车、4 名步兵），光标固定。另用相同脚本平移与缩放镜头。原始包未保存每帧镜头、鼠标和墙钟耗时，以下为离屏复现，无法据此锁定真人当时的慢帧。

Windows、Intel Arc 140T、Vulkan、3200×1859，基线 `6251b172` 与本次客户端采用相同优化选项。每个逻辑帧重绘一次，计入仿真、观察、视觉更新、世界与 HUD、提交及 GPU 完成等待。计时不含资源和设备初始化、逐帧哈希核验、像素回读、窗口呈现、声卡输出或限速等待。固定镜头新旧交替各三轮，P95 按最近秩逐轮计算后取中位数。移动段对照 60 Hz 的 16.67 ms 帧预算。

### F9 整帧耗时

| 固定镜头区间 | 帧数 | 原 P50 → 新 P50（ms） | 原 P95 → 新 P95（ms） | 每轮超过 16.67 ms 的帧数（原 → 新） |
|---|---:|---:|---:|---|
| 全程 2–1414 | 1,413 | 6.723 → 6.564 | 33.594 → 9.899 | 336 / 320 / 319 → 1 / 3 / 1 |
| 移动指令前 2–680 | 679 | 5.706 → 5.673 | 7.847 → 7.221 | 1 / 1 / 0 → 1 / 1 / 1 |
| 首次移动 681–897 | 217 | 7.338 → 6.861 | 24.203 → 8.880 | 33 / 31 / 31 → 0 / 1 / 0 |
| 连续移动 898–1414 | 517 | 18.347 → 8.081 | 38.072 → 10.600 | 302 / 288 / 288 → 0 / 1 / 0 |
| 转向 930–965 | 36 | 30.087 → 8.114 | 43.952 → 10.871 | 34 / 34 / 33 → 0 / 0 / 0 |
| 最后一次移动指令至导出 1394–1414 | 21 | 30.618 → 8.617 | 37.406 → 11.046 | 21 / 21 / 21 → 0 / 1 / 0 |

连续移动段整帧 P95 降低 72.2%，其中视觉场景更新的 P95 从 28.238 ms 降至 1.014 ms。第 942 帧收到移动指令，选中组中 9 个对象的车身或瞄准方向变化，该帧耗时中位数从 54.016 ms 降至 9.656 ms。平移缩放脚本另跑一组，连续移动段 P95 从 37.047 ms 降至 9.768 ms，超过帧预算的次数从 280 降至 0。

连续移动段仍有一次超预算。第二轮第 1406 帧共 22.462 ms，其中场景更新 0.202 ms、世界精灵准备 6.136 ms、提交 4.066 ms、提交后等待 10.380 ms。其他两轮该帧均在预算内。这些分段是 CPU 墙钟计时，无法从等待时间单独推断着色器耗时。

### 正确性与回归

- Release 无头程序复验 F9 的 1,413 个记录帧，逐帧哈希一致，末帧 `7a45064bf0f6cfc0`。在同一显卡上另行用 Vulkan 和 DirectX 12 回读，各核对 2,812 张主体与部件图及 1,051 张阴影图，GPU 与 CPU 颜色和世界深度零差异。选中组的逐帧位置、尺寸、偏移、染色、光照、RGBA 和深度等共 361,493,896 字节与基线一致。该项比较仅覆盖选中组的精灵输入。
- 无回读计数中有 441 帧生成 GPU 材质，CPU 按需生成 347 张图。两者是不同口径，同一姿态可先显示再用于拾取。额外以 47 个零售模型各 96 组姿态核对主体和阴影。对照样本不能证明其他显卡驱动的浮点结果完全相同。
- [纯 INI 及拾取](../../crates/engine-client/src/visuals/tests/voxel/cache.rs)与[离屏测试](../../crates/engine-client/src/gpu/sprite/voxel/tests.rs)覆盖跨色板共享、不同坡面和姿态分离、透明边界、重叠部件、VPL 透明索引、组合画面、缓存复用、预算耗尽与无计算能力回退。
- 整帧检查固定相同的 60 Hz 表现时钟及亚帧采样点，覆盖开局、生产、首次移动、连续转向（第 935–960 帧）和导出前末段（第 1393–1414 帧）等 76 帧。新旧两版在 Vulkan 的 3200×1859 离屏 BGRA 输出共 1,808,435,200 字节逐字节相同。自由计时下光标等依赖真实时间的画面会处于不同相位，计时与整帧核对分开执行。
- 本地 `ci` 2,834 项常规测试、`gpu` 60 项、`retail` 61 项及字体 1 项通过。严格 Clippy、格式、文档、依赖隔离、许可证、仿真禁用项、Release 客户端与无头程序均通过。三路规则包逐帧等价，原有两套 500 帧黄金录像未重录，末帧 `32265c7d0eba294e` 和 `a63fdb791edbee4e`。
- 额外验证仅启用 `app` 的无窗口客户端。测试构建也编译动画取帧和透明度采样，使按零售素材预设逐一检查可直接在 CPU 上执行。库测试 449 项、零售外观预设加载专项 1 项通过。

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

### 五维自审

1. **复杂度与确定性**。共用投影计划、深度规则和材质缓存，检查有限工作量、资产身份与缓存失效。GPU 和 CPU 光栅器的数值边界由像素回归约束。
2. **项目初心**。复用原生视觉声明，绘制留在客户端，资产层只公开已校验的只读 VPL 表。不新增模板分支、运行时零售规则读取或仿真依赖。
3. **可观察行为**。保留部件枢轴、受击、后坐、贴坡与遮挡，不用固定影帧或降低姿态精度换取命中率。
4. **历史清理**。移除每次解析先绘满两张 CPU 图的路径，按需采样承担独立的拾取、支撑和回退职责。
5. **操作与封装**。无需作者新增开关或重写预设。真人高刷移动、连续开火和跨坡拾取留给集中复测。远端规模流仍待授权。

<a id="m8-baseline"></a>

## 前序基线验收

本地 `pwsh -File ./.github/scripts/test.ps1 -Tier ci,gpu,retail -IncludeFont` 退出码为 0。GPU 54 项、字体 1 项、零售 40 项（38 + 1 + 1）通过。依赖隔离、许可、格式、Clippy、锁定依赖全仓测试均通过，包括 `yr_core_skirmish_three_independent_inputs_match_frame_by_frame`、`fog_targets` 的 8 个用例、`exit_delay_is_owned_by_one_completed_order_through_hold_block_and_cancel`、步兵连续受击与恢复测试。客户端库 806 项常规测试通过。独立运行 Release 客户端及无头构建通过。静态表负例验证费用与工时不符、缺项、重复、音效引用缺失、失效从属对象与多义大小写引用均拒绝。

两个 500 帧无头场景末帧分别为 `32265c7d0eba294e`、`a63fdb791edbee4e`。出口延迟只影响显式声明的命令，在途状态计入哈希。原黄金场景未启用该参数，无需重录。实战包配置变化由三路编译对照单独检验。

上段保留起始基线的历史证据。国家准入、尤里开局和战斗时序见页首，世界画面见 [E 批次](#m8-e)。

<a id="m8-admission"></a>

## 生产与交货来源增量验证

以 `82a17632` 为本次增量基线。对照 `src/sim/production/can_build.rs` 与 `src/sim/slave_manager.rs`、`src/sim/slave_deposit.rs`，分别验证生产资格与工作成员的交货关系。现有场景和纯 INI 夹具分开计数。

- [生产限额](../../crates/engine-sim/tests/production/product_limit.rs)覆盖跨厂竞争、同桶不同技能、连发中断、主动技能与队列互斥、易主、变形、取消、槽位复用和剥离包往返。名额从现有实体及操作记录派生，订单与施法共享同一预留。待放时禁止派工由工厂预设显式启用，仍允许其他预设在待放时生产。
- [侧栏](../../crates/engine-client/src/sidebar/tests/canvas_grid.rs)覆盖禁用原因、无技能条目的显隐与点击。参考 `src/app/presentation/sidebar_build.rs` 和 `src/ui/tooltips.rs`。实战包补充两座维修厂与核电站说明，未将仅登记条目批量变为生产按钮。
- [绑定交货](../../crates/engine-sim/tests/production/gather/linked_depot.rs)覆盖两组各五名成员分别返回各自来源、手动拒绝错误交货点、宿主销毁及原位重建时保货、错误引用与剥离往返。筛选只能回答候选是否合格，关联身份复用产物现有 `DataLink`，绑定后只检查一个来源，可用于采集、补给和回收路线。无效关联不得退回全场择优。`OnSourceLost=FollowTransform` 只接受同一变形事务中的替代来源。夹具在返程时收起宿主，30 帧内库存、资金不变，展开后按原载荷精确入账。普通销毁重建不会接管。另一组夹具由命令派出两组成员，未覆盖自动补员、迁矿和经济开局。`YRDispatch` 将产物关联与交货来源一起绑定，[静态对照](../../crates/engine-client/tests/yr_core_equivalence.rs)验证裸键、显式预设、原语写法的规则字节相同。

### 增量门禁

本地全档运行通过 CI、54 项 GPU、40 项零售、1 项字体测试。随后加入变形配对和单厂侧栏修正，在 `b482f88c` 重跑 CI，含 139 项生产测试、三路独立编译逐帧等价、格式、严格 Clippy、依赖隔离和许可门禁。两份 500 帧回放复验末帧为 `32265c7d0eba294e`、`a63fdb791edbee4e`，未重录。Release 客户端与无头程序均构建成功。

末次修正后侧栏筛选通过 63 项常规测试，另跑 7 项离屏、字体和零售专项，包含经典画布、图标解码、小数缩放裁剪及不同国家的画布截图。经典侧栏保持固定宽度，每行两枚生产图标。未重新执行其余忽略项。真人及远端验收待后续安排。以上范围不代表 M8 整体验收通过。

### 增量自审

- 生产限额索引仅为有限额的模板分配。绑定交货检查单个代际句柄，变形配对只查看本次事务新增的转交项，复用转交的预算、同属校验和防环机制。
- 显式的来源延续策略可用于移动收货点、变形增益源和收放服务设施。普通筛选与标签无法证明新旧实体的身份对应。策略复用数据链，不依赖对象名或旧程序的槽位复用行为。
- 删除侧栏自行推断部分准入结果的路径。无技能的说明项不发命令。没有增加旧格式读取分支，沿用当时布局。
- 预设将派工与返程所需的两处关联收为一个参数。禁用提示与已有订单操作分别检查，实际使用体验仍待真人确认。

### 与 `82a17632` 同机对照

`gpu_twenty_thousand_visible_entities_gpu_profile`，集成显卡、Vulkan、Debug、1920×1080。每轮 60 次提交，表内均为三轮 P95 的中位数，单位 ms。前后均请求 20,000 个精灵，遗漏 0，批次数相同。末列按不透明、透明、纹理批次计数。

| 场景 | 基线 | 首测 | 首测变化 | 独立复测 | 复测变化 | 批次 |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| 不透明 | 9.886 | 10.989 | +11.16% | 10.140 | +2.57% | 1/0/0 |
| 九成不透明 | 20.902 | 20.827 | −0.36% | 20.884 | −0.09% | 1/1/0 |
| 载荷格 | 18.712 | 18.585 | −0.68% | 18.381 | −1.77% | 1/0/2 |
| 满血条 | 12.129 | 12.569 | +3.63% | 12.499 | +3.05% | 1/0/1 |

首测不透明场景超过 5% 门槛，三轮为 11.085、10.989、9.722。检查提交路径和渲染参数后，在无并行构建下完整复测四项，不透明场景为 10.213、9.246、10.140。未修改渲染实现、可见数量或效果，超线未复现，不能据此归因。这四项不测生产准入、从属采集、协作网络或新增世界特效的成本。

<a id="m8-render-recheck"></a>

## 起始姿态改动的离屏复测

基线 `925b9925` 与本轮姿态改动，均为集成显卡、Vulkan、Debug、1920×1080。运行 `gpu_twenty_thousand_visible_entities_gpu_profile` 各三轮，每轮 60 个样本，取各轮 P95 的中位数。计时从提交至完成，不含场景构建、读回或仿真。12 对 PPM 用 SHA-256 对比，全部相同。各例均请求 20,000 个精灵，遗漏 0。

| 场景 | 基线三轮 P95（ms） | 改动后三轮 P95（ms） | 中位数变化（ms） | 幅度 | 绘制批次 |
| --- | --- | --- | --- | --- | --- |
| 不透明 | 10.431 / 9.737 / 10.095 | 10.376 / 10.548 / 10.464 | 10.095 → 10.464 | +3.66% | 精灵 1 |
| 九成不透明 | 20.929 / 20.584 / 19.991 | 20.948 / 20.353 / 21.399 | 20.584 → 20.948 | +1.77% | 精灵 2 |
| 载荷 Pip | 17.495 / 17.135 / 17.040 | 16.665 / 16.738 / 19.041 | 17.135 → 16.738 | −2.32% | 精灵 1、纹理 2 |
| 17 格血条 | 12.356 / 12.104 / 12.058 | 11.596 / 11.236 / 12.182 | 12.104 → 11.596 | −4.20% | 精灵 1、纹理 1 |

上述四项均未触发 5% 阻断线。尚无大规模粒子、动态影、逐像素雾和协作网络的专项对照。不能据固定场景推断新增机制的帧耗时。

## 起始基线自审（历史记录）

1. **维护与确定性**。放行截止帧进入原队列的操作哈希，暂停保存余量，堵门沿用同一订单。目标归属保存在瞬时开火事件内，区域绑定优先。未引入独立计费或第二套战争迷雾。
2. **项目边界**。离线表使用类别和原始注册名，引用先精确匹配，仅在唯一候选时接受大小写差异。技能和视野无国家或对象字面量分支。客户端不读取原版规则。
3. **可观察行为**。按真实受击标签和完工帧触发，视觉倾转按速度阈值，保留现代插值。未把历史边界刷新当额外视野。
4. **清理**。移除提前开门、靠扣血时间猜伏地以及固定首帧阴影的动态路径。未另加旧规则加载器。
5. **使用体验**。基础用法封装在训练、步兵、工程师及载具预设内。登记表列出未开放原因。当时尚缺完整禁用原因、尤里独立界面和交互复测。前两项已在后续批次补齐，真人验收单列。
