# VERA Atomic 路线图

> **规则与回放格式** · **Rules V43 / State Hash V56 / Replay V56 / .vrules V2 / VAMAP V2** · 更新于 2026 年 12 月 10 日。

阶段迁移按当前格式集中收口。复验旧版规则包、地图快照或回放时使用其生成时的构建。 [当前版本合同](../AGENTS.md#仿真与确定性)

## S3-1b 画面、HUD 与战斗特效

- 以 `883f94b1` 的《The Alamo》第 90 逻辑帧作为像素对照基线。只读核对 `vera-mod-base` 的 `2b49b6823`。`src/render/palette_light.rs` 与同目录 shader 提供色板编码空间调色，`src/render/shroud_buffer.rs` 提供地图羽化、遮罩与合成顺序，`src/app/input/camera.rs` 以可玩区与战术视口限制镜头。
- `src/sim/building_art.rs`、`src/app/presentation/building_anim.rs` 与 `src/sim/building_construction.rs` 提供建筑主体施工阶段和独立附件的衔接。`src/ui/sidebar/layout_spec.rs`、`src/app/presentation/sidebar_render.rs` 与 `src/render/sidebar_chrome.rs` 提供侧栏资产位置、按钮状态与滚动边界。
- HUD 和世界 SHP 共用色板解码。HUD 像素对比按原始截图 RGB 统计，分别报告完全相同、最大通道差不超过 4 与至少为 16 的占比。
- `src/render/electric_bolt.rs` 及 `src/app/presentation/electric_bolts.rs` 提供多股折线和寿命；`src/render/laser.rs` 及 `src/app/presentation/lasers.rs` 提供光芯、外晕和分段淡出；`src/render/radiation_beam.rs` 及 `src/app/presentation/radiation_beams.rs` 提供波束的分段与衰减。Atomic 的染色仅投射到客户端地表，不参与辐射伤害。
- `src/render/terrain_ion_blast.rs` 提供战术区调色，`src/app/presentation/screen_shake.rs`、`src/app/presentation/combat_lights.rs`、`src/app/presentation/line_trails.rs` 提供相机偏移、短时光源、轨迹与退出清理。Atomic 接入规则已输出的表现事件，特效参数和绑定由原生 `visuals.ini` 声明。
- 基地车展开在 `Eff_TransformEntity` 中声明 `Offset=-1,-1`，收车声明反向偏移。地面占格事务统一校验偏移后的格点和足迹。建筑源图保持原锚点，展开表现由成功提交的变形事件起播。规则、状态哈希与录像集中升为 V43、V56、V56，规则包和地图容器仍为 V2。 [实体变形](manual/02-entities-and-world.md)
- Windows 无头本地验收录制并验证两套各 500 帧的 V56 黄金录像，1、4、8 worker 的录像字节一致，移动与战斗末帧分别为 `c8bc54df69e0bf9c` 与 `8acf42d86207ac8f`。V56 的 32 玩家、20,000 实体、500 帧混战和迷雾样本末帧分别为 `ceaef9667103b270` 与 `d5dab4769a006c21`。
- 对照 `src/render/native_z.rs`、`src/render/zsprite_shader.wgsl` 和 `src/render/foot_depth.rs` 的底边行梯度、附着基准与低处崖脚条件。Atomic 将移动精灵的局部深度与体素内部光栅化分开，世界绘制与点选共用深度顺序。 [地形遮挡配置](manual/06-visuals-audio-ui.md#移动精灵与地形遮挡)
- 零售离屏验收覆盖 HTNK 与 AMCV 在坡底、坡中、坡顶和接缝的完整轮廓，高崖与建筑对 HTNK 的遮挡，以及两种矿石共 48 组单位与生长阶段组合的遮挡与拾取顺序。

## S3-1a 地表与地图视觉

- 只读核对 `vera-mod-base` 的 `2b49b6823`。`src/map/lat.rs` 按 Rough、Sand、Green、Pave 顺序选过渡瓦片，使用 N/E/S/W 邻格掩码、战区豁免和两遍坡角修整。Atomic 在构建静态地图后独立修正视觉索引，验收逐格比较高度、坡码、阻挡和地面类型。
- `src/render/palette_textures.rs` 与 `src/render/terrain_draw.rs` 提供地形色板与批次绘制参考。`src/render/pixel_fx_sparkles.rs` 是独立的水面像素闪光。Atomic 的 `240..=246` 色位循环采用原生表现配置，验收对比动画与静态像素、地形批次数和客户端耗时。
- `src/render/smudge.rs` 在本格地表绘制后处理弹坑或焦痕的覆盖范围。`src/map/lighting.rs` 提供零售场景基础环境色与高度项。`src/render/overlay_atlas.rs` 及 `src/app/presentation/instances/overlays.rs` 提供覆盖物素材、地面深度和遮挡参考。验收分别检查贴坡与实体遮挡、发光与地表色温，以及只读覆盖物映射。
- 正版素材离屏回归验证六个战区的两阶段弹坑和焦痕。`The Alamo` 验证 `CAFNCP` 与地图环境光，`Anytown` 验证 `CAFNCB`、`CAFNCW` 和 `CAKRMW` 的实际使用帧。另有像素回归覆盖水色循环、未探索锚点和地表遮挡。
- Intel Arc 140T / Vulkan、1920×1080 的同机离屏 A/B 每组取 60 帧。20,000 个实体全部入镜，地形保持 1 个绘制调用，128 处同材质痕迹增加 1 个透明绘制调用。25% 水面的关闭与开启 P95 分别为 16.99–18.12 和 17.37–18.59 ms。全水压力场景分别为 16.48–16.58 和 18.39–20.27 ms。测量覆盖绘制提交与 GPU 完成等待，使用调试构建的合成场景。

## S3-0h 遭遇战功能待排期

- 建造邻接与蓝图视野，`OnPostHeal`、并行防御队列与持续开关维修。
- 多格混仓续挖、矿石再生与超时空返厂，工程师右键趋近施法，胜方结算与基础遭遇战 AI。 [基础遭遇战现状](reference/skirmish-pack-yr-parity.md#局内表现与验收范围)

## S3-0g 盟苏基础遭遇战

- `skirmish-pack` 扩充为盟苏双阵营基础建造和步坦生产树。使用原生 INI 接入蓝图放置、战争迷雾、电力、雷达、矿厂附带矿车和中立油井。侧栏按主建筑、防御、步兵、载具组织生产。 [原版数值核对与手测范围](reference/skirmish-pack-yr-parity.md)
- 内容包沿用 Rules V42、State Hash V55、Replay V55、`.vrules` V2 和 VAMAP V2。`yr-sandbox` 继续承担原语回归与黄金录像，规模场景继续承担 32 玩家与 20,000 实体的确定性验收。

## 通用向量运动器收口

- 各模式 `Speed` 与向量 `MinSpeed` 在编译期按每 64 点对应每逻辑帧 1 格换算。`GroundContact` 明确选择触地策略；未声明时的兼容默认值在编译期确定。`Flight` 未配置 `Lifetime` 时不超时，`Ballistic` 缺省 3600 帧；显式配置必须为正整数。 [移动器配置](manual/03-movement-and-map.md#locomotor-scales)
- 状态覆写协调地面与空中起降，显式冲量先完成落地，再按仍生效的状态起飞。固定翼保留起飞朝向和最小水平速度；无基础移动器的实体可从临时飞行安全落地，无地图入口拒绝 `Flight` 覆写。挂起的运动事件根先于运动器重新启动，沿用既有帧预算和熔断语义。 [INI 原稿](../crates/engine-sim/tests/fixtures/vector-override.ini) · [跨层回归](../crates/engine-sim/tests/vector_override_transitions.rs)
- 桥面冲量和状态飞行使用当前表面高度及占位，落地时按高度和租约判断可用表面；上层关闭或被占可落到底层，底层不可落时派发一次阻塞事件，不会从下方拉到桥面。惯性或返回地面的运动器继续尝试，受控航点飞行无可用抬升时等待规则介入。回归覆盖桥面移动、叠层落点与逐帧哈希。 [桥面 INI 原稿](../crates/engine-sim/tests/fixtures/vector-surface-bridge.ini)
- Rules、State Hash 和 Replay 分别升至 V42、V55、V55，`.vrules` 容器升至 V2，VAMAP 保持 V2。旧版本录像和运行规则包需使用录制或导出时的构建复验。
- 提交 `af0ba2b3` 的 Windows 与 Linux 规模产物分别运行混战和迷雾场景，每场景为 32 玩家、20,000 实体、500 帧；两平台的 worker、观察开关、串行对照和 `RuntimeRules` 共 52 条哈希流按场景逐帧一致，末帧为 `248b23db65a6e79b` 和 `ce88205ea41e161b`。两套 500 帧黄金在 1、4、8 worker 和两平台共 12 份录像逐字节一致，末帧为 `0439742eb0e25a5e` 和 `4212046075e80d52`。这是该提交的规模与确定性验收，不代表性能对照或最终提交 CI 结果。 [双平台规模产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48273755418)

## S3-0f 地面寻路收尾

- `DrivePhase` 收拢行进方式、预占租约与回退，暂停原因独立表示。主推进与帧尾余量共用步进几何、弧线候选、坡面高度和租约交接，保持各阶段的预算、准入与提交顺序。地面层仍直接索引格数组。
- `skirmish-pack` 用原生 INI 为 AMCV、HTNK、GTNK 启用敌方 GI 的接触碾压。示例包集成测试覆盖 AMCV 在相邻格转向时敌军 GI 提前侧移，三个车种对无路可退的敌军 GI 派发接触并销毁目标，以及同 House 和跨 House 同盟的 GI 存活。预散给出先移动的机会，能否避开接触取决于帧内时序和可用余量。 [示例包规则](../crates/engine-client/scenarios/skirmish-pack/rules.ini) · [集成回归](../crates/engine-sim/tests/skirmish_pack_crush.rs)
- 本批沿用 Rules V41、State Hash V54、Replay V54 和 VAMAP V2。黄金录像末帧固定为 `6168e97dc47f9265`、`b7255a96c1fe1f12`，规模混战和迷雾的固定末帧为 `1e66db45e4c2c028`、`5c43a5a1016e5e8d`。地面寻路结构验收到此收口，接续 S3-1 地形与渲染专题。

## S3-0e 地面寻路与驾驶

- CnCNet `GameSpeed=2` 以 30 TPS 推进客户端墙钟。地面 `Speed=6` 的基准速度为 0.09375 格/逻辑帧，平地巡航约为 2.81 格/秒。VXL 阴影与 SHP 地面遮罩使用同样的深度偏置。
- 路线平滑受统一预算限制。斜向直角可折成两条正交步，局部绕远可在逐步验证后直连。编队正常移动的同盟友军不附加默认步价，静止、拥堵和重规划分别使用 INI 的明确权重。靠后的车辆可申领先前车辆在本帧已离开的格。
- `WriteOnce` 默认在首次发现时确定来路，`Exact` 保留松弛。多格建筑封闭峡谷时，两种策略都可在高层结构连通性检查后拒绝目标，格级 A* 展开为零。移除建筑后恢复可达。最高拥堵等级的 `WriteOnce` 绕行额度由 `RouteAroundSearchBudget` 配置。
- 进行中的格内弧线可接收新目标并完成当前曲线。正常转向和短时堵塞按 `Deceleration` 消耗上一帧的速度比例。遭遇战示例以 INI 为主战坦克配置即时响应，为重型车保留加减速，并为步兵配置三个子槽。
- 双拐与连续 S 弯验证同表面弧线可在当帧剩余路程内接续。宽松角模式的共享子格直连检查侧格并保持已租用的帧末位置。闲置友军可按配置连锁让格，显式移除、冲量及可判定致死的接触可提前触发避让。车身微晃和炮塔归位仅由客户端采样，测试对照了仿真哈希。
- 纯 INI 纵队的五辆车各行驶 12 格，末车含命令帧在第 52 帧抵达。旧双格租约在相同固定格速与槽位顺序下的理论最短用时为 60 帧。步坦混编和 S 弯中改令各有独立回归。
- 地面在连续坡面上逐步采样定点高度，静态地形槽仍为 8 字节。格内与双格弧线都验证了坡面高度。客户端用当前位置处的坡面法线驱动车身、炮塔和投影阴影。向量飞行的碰撞扫描仍按格内平面判定，最终地面落位采样坡面。纯 INI 覆盖、坡码快照和录像一起验证。
- 两套 500 帧 Replay V54 黄金录像末帧为 `6168e97dc47f9265`（`movement-lifecycle`）与 `b7255a96c1fe1f12`（`combat`）。
- 规模门禁在 Windows 与 Linux 各跑 32 玩家 × 20,000 实体 × 500 帧的混战与迷雾。按场景逐帧比较 1、4、8 worker、观察开关、串行对照与 `RuntimeRules` 的 52 组哈希流，固定末帧为 `1e66db45e4c2c028` 和 `5c43a5a1016e5e8d`。同时逐字节校验双平台、三种 worker 配置的 12 份黄金录像。 [双平台规模验收](https://github.com/YuriPlanet/vera-atomic/pull/110)
- 0.78125 格/帧的等速混战对照中，S3-0d 展开约 750 万节点。S3-0e 初版展开约 4,154 万节点，其中 96.1% 来自未产出路径的最高紧迫度预算耗尽请求。只启用 `WriteOnce` 约为 3,612 万节点，步进 P95 仍约为 36 ms。八分之一的绕行额度未通过持续堵路回归，默认四分之一通过。终版原生同一混战用例展开约 512 万节点、检查约 4,214 万次格代价、4,064 次穿门。 [等速 A/B 和双平台结果](https://github.com/YuriPlanet/vera-atomic/pull/110)
- 只读参考 `vera-mod-base` 的 `src/sim/pathfinding/path_smooth.rs`、`src/sim/movement/track_speed.rs` 与 `src/sim/movement/locomotor_owner.rs` 确认路线压缩、驾驶速度和占位边界。`src/util/lepton.rs` 和 `src/map/corner_heights.rs` 提供坡度采样与角高参考。`src/app/presentation/instances/units.rs`、`src/render/vxl_shadow.rs` 和 `src/render/draw_state.rs` 提供姿态与地面遮罩的表现参考。Atomic 使用解析定点几何计算地表高度，以同一坡面梯度驱动车体和阴影。 [驾驶与坡度配置](manual/03-movement-and-map.md) · [实机检查](manual/01-quickstart.md#cncnet-自选图手测)
- 追加部分只读核对 `vera-mod-base` 的 `src/sim/pathfinding/core.rs` 首访记录、`src/sim/movement/track_process.rs` 与 `src/sim/movement/track_host.rs` 的弯道预算，以及 `src/sim/movement/scatter.rs` 和 `src/sim/movement/scatter_cell.rs` 的让道行为。车身与炮塔表现核对 `src/app/presentation/render_pose.rs`、`src/render/vxl_raster.rs` 和 `src/sim/movement/turret.rs`，Atomic 用客户端配置实现摇摆与空闲归位。 [地面寻路参数](manual/03-movement-and-map.md#2-全局寻路配置-pathfinding) · [车身表现参数](manual/06-visuals-audio-ui.md)

## S3-0d 地面载具位移与朝向

- 地面整格路径推进先选实际位移目标，再用当前位置至该目标的定点方向转向。偏离格心且 `MoveWhileTurningAngle=0` 的载具必须对准后才能推进。格内弧线只算一次，入弧与子格门户各自沿用原有占位和交接流程。
- 回归通过移动命令建立原格占位和目标格预约，再注入 F9 描述的格心偏移。旧版在车头为 `49152` 时就斜移。修复后车头先转至 `45056` 且位置保持不动，朝向 `40960` 后每个推进步的两个位移分量同为负数且等长，最终停在目标格心。
- 两套 500 帧 Replay V53 黄金的末帧为 `20423842fa511992`（`movement-lifecycle`）和 `f9fbb745a182a432`（`combat`）。默认、1、4、8 worker 与独立进程的录制结果逐字节相同。
- Windows 和 Linux 的混战与迷雾场景分别运行 32 玩家 × 20,000 实体 × 500 帧，52 组哈希流按场景逐帧一致，末帧分别为 `534ee5880df66e9d` 和 `41c3493acb1f9879`；12 份黄金录像也与各自的固定值一致。 [规模回放产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48063035052)
- 只读对照 `vera-mod-base` 的 `2b49b6823`。`src/sim/movement/track_process.rs` 的 `PaidSample::transform` 同时产出坐标与车身朝向，`src/sim/movement/track_host.rs` 提交位置，`src/app/presentation/render_pose.rs` 读取地面单位的车身朝向。Atomic 用当前位置和直线目标独立计算方向。验收覆盖偏离格心的推进、格心起步和连续弯道。 [沙盒驾驶手测](manual/03-movement-and-map.md#s3-0-sandbox)

## S3-0c 移动器速度与地面转向刻度

- `Speed` 和 `MinSpeed` 按每 100 点对应每逻辑帧 1 格换算。地面和瞬移 `TurnRate` 按每点对应每帧 1/256 圈换算，默认 128。飞行和弹道的 `TurnRate` 继续使用 0 至 1 的系数。转换在 Rules 编译阶段进行，运行时沿用 V40 / V52 / V52。 [移动器刻度与迁移](manual/03-movement-and-map.md#locomotor-scales)
- `skirmish-pack` 的履带车使用 `Speed=6`、`TurnRate=7`，步兵使用 `Speed=4.5`。履带车在同一直线路径的最后一格用 56 个逻辑步，54 步的帧前速度比例在制动下限。代表性的 45° 活动弧同档最长 3 帧。既有黄金用例按精确比例迁移。
- `yr-sandbox` 和混战、迷雾规模场景的三份 `RuntimeRules` 编译包逐字节匹配 S3-0b。沙盒的 10 帧录像以及 `movement-lifecycle`、`combat` 各 500 帧的黄金录像也逐字节匹配，新构建可直接验证三份旧录像。

## S3-0b 载具行驶、朝向与接地

- `skirmish-pack` 履带车使用 `CellArc` 与 `CornerArcRadius=0.38`。格内弧线的直向与斜向腿使用相同世界距离。斜向以 Q32.32 的 `1/√2` 将半径换算为每轴偏移。连续弯道沿前一条弧线的切线接回直行段。
- 进入 1.75 格减速区后，逐帧扣除 INI 配置的 `Deceleration=0.035`，制动下限为 30%。区内低速起步按 `Acceleration` 加速至下限，最后一步精确夹到目标。Rules V40 编码新半径字段，状态哈希域与录像同步升至 V52。
- VXL 按配置方向数就近取档，半档进位并环回 0°。32 档的方向间隔为 11.25°。示例的 AMCV、HTNK、GTNK、GI 启用阴影。GI 的配对帧为空时使用显式配置的独立阴影素材，深度冲突另在 S3-1 处理。
- 纯仿真用例中，代表性的 45° 活动弧段在同一 32 档朝向最多停留 3 帧，旋转、镜像与斜直腿互换的 16 组走廊均不超过 4 帧。从 `(0,1)` 格中心直驶至 `(6,1)`，最后一格用 57 个逻辑步，其中 55 步的帧前速度比例在 30% 制动下限，25% 驻留为 0。指定的制动配置仍有慢尾。
- Linux 与 Windows 的混战和迷雾规模场景各运行 32 玩家 × 20,000 实体 × 500 帧。1、4、8 worker、观察开关、串行对照和 `RuntimeRules` 共 52 组哈希流按场景逐帧一致，末帧分别为 `4ca42107f0fd9d86` 和 `c6cfd1f1ba7a297e`。两套 500 帧黄金各以三个 worker 配置在双平台复现，末帧为 `69beef661dc20981` 与 `062cde97173382af`。 [规模产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48056725974)
- 只读对照 `vera-mod-base` 的 `2b49b6823`。`src/sim/movement/track_speed.rs` 调用 `src/sim/movement/drive_locomotion.rs`，从当前速度比例逐帧制动并使用 30% 下限。Atomic 直接使用 INI 定点步长。`src/app/presentation/render_pose.rs` 读取车身朝向，`src/app/presentation/instances/units.rs` 将其用于体素绘制，`src/render/vxl_raster.rs` 用最近的 32 档构造绘制方向，`src/app/presentation/render/terrain_ground_gpu_tests.rs` 体现载具和阴影的接地顺序。Atomic 验收覆盖定点轨迹、朝向分档与阴影素材，真人驾驶交由自选图复测。 [驾驶配置](manual/03-movement-and-map.md) · [两分钟手测](manual/01-quickstart.md#cncnet-自选图手测)

## S3-T CnCNet 自选图与局内诊断

- 单人 `-SPAWN` 从 Atomic Pack 装配初始阵营、资金和部队，复用 `RetailPlan` 投影已配置的零售地图对象。窗口根据地图战区选择 `AssetProfile`，从本地出生点开始。规则、状态哈希和录像沿用 V39 / V50 / V50。
- `F4` 在局内查看当前选中单位路径、驾驶弧线、目标格和附近占格。`F9` 保存画面、编译规则与可供无头复验的现场录像。真人手测走 CnCNet 自选图，`yr-sandbox` 保留为原语回归与单点实验。 [五档测试与现场包复现](reference/cncnet-and-testing.md)
- 本地无头使用官方 CnCNet 生成的 Anytown 输入，验证明文与运行规则包得到相同的地图和规则指纹。`movement-lifecycle` 与 `combat` 各重录 500 帧，1、4、8 worker 的文件逐字节匹配 S3-0 对应基线。离屏与正版素材门禁单独执行，真人窗口自选图按清单交接验收。 [两分钟手测](manual/01-quickstart.md#cncnet-自选图手测)
- 表现参考以 `vera-mod-base` 为准。`src/app/frontend/cncnet_spawn.rs` 读取 `Scenario` 和存储速度，`src/sim/game_options.rs` 保留 `0` 最快的索引顺序。Atomic 把索引映射到窗口 Pacer。`src/app/presentation/render/build_instances.rs` 调用 `src/app/diagnostics/debug_overlays.rs`，仅画选中对象的剩余路径和目标格，Atomic 复用既有世界叠层几何并增加弧线与占格标记。`src/assets/asset_manager.rs` 按战区激活资产，`src/asset_tools/palette_production.rs` 区分六战区单位色板。验收分别检查启动装配、色板选择和局内诊断，实际手感以真人 `playtest` 为准。

## S3-0 地面寻路与驾驶

- `Euclidean` 按格距给出几何优先级。`Octile` 按正交和对角步价估算剩余成本。默认步价对斜向格给予较低成本，因此欧氏估计可能超过低价斜线的实际费用。方向平局和转向费用以整数处理，非零转向费用区分到达同格时的入射方向。跨面搜索遇可能缩短几何距离的对角链接时使用切比雪夫下界。
- `Octile` 修整先折叠可走的直角段，再将单调段整理为直线与斜线。输出仍按相邻格取地形倍率，跨面链接的入射格边保留。`DirectRay` 允许直接射线，整段受阻时可缩短到已验证的路径前缀。
- `Gather` 通过质心方向在目标周边分配格，优先利用共享子格，受阻目标在编队预算内扩展候选。`PreserveOffset` 保留旧式偏移编队。动态车流与静态阻挡采用各自的重规划策略。
- 地面排他占格驾驶可配置 `CellArc` 或 `TwoCellArc`，以定点位移和曲线切向朝向驱动局内表现。`Acceleration`、`Deceleration` 和 `SlowdownDistance` 控制速度比例，终点减速保留 25% 爬行比例，位置精确收在目标。状态哈希覆盖驾驶状态。
- 对照仓库 `vera-mod-base` 的 `2b49b6823`。`src/sim/pathfinding/core.rs` 与 `src/sim/movement/path_finishing.rs` → `src/sim/pathfinding/path_smooth.rs` 提供欧氏择路和两段修整的行为参考。`src/sim/world/command_schedule.rs` → `src/sim/movement/group_destination.rs` 提供质心、方向探格与同区选址参考。`src/sim/movement/track_fresh.rs` → `src/sim/movement/track_host.rs`、`track_process.rs`、`track_speed.rs`、`drive_track.rs` 提供转向路径窗口、过弯姿态和速度交接参考，`scatter.rs` 提供静止让格的动作门槛。`src/app/presentation/render_pose.rs` 读取当前车身朝向；Atomic 沙盒在默认逐帧模式中同样直接消费仿真朝向。
- Windows 无头验收录制并校验 `movement-lifecycle` 与 `combat` 各 500 帧。1、4、8 个 worker 分别产生逐字节一致的 Replay V50 文件，末帧哈希为 `d5f15ae277d67944` 和 `5478057131dd7636`。新驾驶用例另逐帧比较定点曲线、加减速和八个并行移动命令；规模耗时与实机手感单独记录。 [S3-0 配置与手测](manual/03-movement-and-map.md#s3-0-sandbox)
- 32 玩家 × 20,000 实体的混战与迷雾各采集 500 帧。两个平台的 1、4、8 worker、观察开关、串行对照及 RuntimePack 共 52 组哈希按场景逐字节一致，末帧分别为 `dbeba71d3d672a2a` 与 `dcbd10f02db45fd0`。默认 4 worker 的无观察混战步进 P95，在 Linux 由 21.75 ms 变为 20.88 ms，在 Windows 由 22.31 ms 变为 19.03 ms。Windows 8 worker 混战平均帧耗由 12.40 ms 变为 13.81 ms。这些是两次工作流的样本。 [S3-0 首轮规模产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48036815990) · [V1-2 对照产物](https://github.com/YuriPlanet/vera-atomic/actions/runs/48020931329)
> **相关入口**：[文档总索引](README.md) · [总规格书](atomic-engine-spec.md) · [INI 说明书](manual/01-quickstart.md) · [历史版本与规模归档](archive/release-history.md)

应用外壳按 `engine-client/src/app/` 与 `src/window/` 分层：`app` 负责共享场景、回放、零售素材和 CnCNet 装配，`window` 只在同时启用 `app` 与 `window` 时编译；`vera-headless` 提供 `run`、`record`、`verify`、`export`、`bench`、`spawn` 命令。无头和离屏门禁验证逻辑与渲染输出，真人窗口手感、设备音频和实机表现列入 [CnCNet 手测](manual/01-quickstart.md#cncnet-自选图手测)。

---

## 当前基线与阶段总览

| 阶段 | 状态 | 核心定位与已验证范围 |
| :--- | :--- | :--- |
| **M0 – M3** | ✅ 已闭环 | 8-Crate 与门禁、6 套黄金 INI、`EntityStore`/ECA/伤害/状态、容器挂点、双模队列与数据链 |
| **M4a – M4b** | ✅ 代码闭环 | 硬件深度 SHP/VXL/TMP、F3/F5 热重载、15 TPS+插值、`cpal` 音频、双 AI 无头闭环（实机手感待补） |
| **Locomotor V2** | ✅ 已交付 | 地面 `LandType`/8 向/坡度、`VectorBody` 统一运动体、三维冲量与活体抛射、空军、扫掠与碾压 |
| **M4c** | ⚙️ 主体完成 | 泛技能化管道、`OperationStore` 单一账本、`UiCanvas` 纯 INI 画布、泛对象收口、仓库四档整理（混战火焰图收口待做） |
| **M5-1 & M5-2** | ✅ 已闭环 | 2 万稀疏回归 + **M5-2A/B/C**（`gamemd` 默认对齐 `[Pathfinding]` INI 开放、`SurfaceId` 桥隧、`NavClearance`、4×4 威胁、通用 `PassageRules`）；Linux 混战 Ground 降至 **3.47–3.82 ms** |
| **M5-P** | ✅ 已完成 | P1–P4 原生 INI 表现层对齐，含沙盒固定机位回归和 20,000 实体同屏离屏测量 |
| **M5-3** | ✅ 已完成 | 32 玩家增量视野、原生 INI 雷达条件及观察方过滤，GPU 迷雾与黑幕、建筑残影及雷达小地图 |
| **M5-4** | ✅ 已完成 | 只读索敌的双平台 1、4、8 线程确定性、观察方快照复用和精灵实例化；Intel Arc 140T / Vulkan 下 20,000 实例离屏绘制 P50 降至 **3.483 / 3.447 ms** |
| **V1 收口与 `.vrules`** | ⚙️ V1-2 双载荷 | V1-1A 清理历史 Schema 残余；V1-1B 合流武器技能与跨节预设，V1-2 增加 `.vrules` 双载荷 |
| **单机精磨与闭环** | 📋 已规划 | 红警味程序特效/动态光标/Pip/活水/BGM 空间音频、强声明式 AI、离线批处理迁移工具（迁出零售 INI 读取）与单机规范态存档/读档 |
| **联机与生态（延后）** | 📋 延后规划 | CnCNet L2 锁步联机与断线重连（原 M5-5 联机部分）、32 玩家 × 20,000 实体 1,200 帧跨平台联机验收、`.vpak`/`.fingerprints`/LSP 与混装管理器 |
| **V2** | 📋 长期演进 | 自由角点高度网格（铲除预制斜坡）、立体多层桥梁寻路、战役触发器迁移与可选隔离极客扩展口 |

### 当前格式与历史基线

- **V49 录像与规模**：提交 `f895ba65` 本地 `ci`、`gpu`、`retail` 与 app-only 门禁通过；`movement-lifecycle` 与 `combat` 各录制并校验 500 帧，1/4/8 线程录像逐字节一致，末帧分别为 `2cc7b492cff080bb` 和 `c25b211870db0686`。同一提交的 Windows/Linux 32 玩家 × 20,000 实体混战与迷雾各 500 帧，在 1/4/8 线程、观察开关和串行对照下逐帧一致，末帧分别为 `872f9be1e52ef423` 与 `c1ee326cc98ad139`。 [双平台探针](https://github.com/YuriPlanet/vera-atomic/actions/runs/48007432409)
- **同机性能对照**：上述探针在同一工作机分别构建 V1-1A `04dd17e` 和 `f895ba65`，每平台对混战、迷雾及 1/4/8 线程各预热后交替测量三对。配对帧均值的中位变化为 **-3.85% 至 +1.98%**，P95 的中位变化为 **-6.77% 至 +10.13%**；Windows 混战 4 线程的三对 P95 分别为 **-1.56%、+10.13%、+10.41%**，属于该次记录中的尾延迟波动，尚不能据此断定所有配置无回退。混战工作量中即时射击由 26,276 次变为 26,216 次，蓄力射击由 26,034 次变为 26,046 次，总伤害下降约 0.092%；移动、研发、技能、产物与花费计数相同。比较范围是上述场景和工作机，并非所有玩法的性能结论。 [采样与工作量](https://github.com/YuriPlanet/vera-atomic/actions/runs/48007432409)
- **黄金回放与门禁**：V1-1A 本地重录并验证 `movement-lifecycle` 与 `combat` 各 500 帧，1/4/8 线程录像逐字节一致，V48 末帧分别为 `c7fb131ab41f6b10` 和 `0caa25d34d4ac1e7`。历史 V47 对应末帧为 `6ba369ade5fe84d4` 和 `f815a4a20cc9a373`。M5-4A/B 在历史基线上验证 32 玩家 × 20,000 实体混战（末帧 `eccee8551e4f2b71`）与迷雾（末帧 `af6be5f50e465b1d`）在 Windows/Linux 及 1/4/8 线程下逐帧一致，并将 Intel Arc 140T / Vulkan 下 20,000 实例同屏离屏绘制 P50 压至 **3.483 / 3.447 ms**（低于 4 ms 目标）；这些结果属于 V47 基线。 [历史哈希与规模数据](archive/release-history.md)
- **V48 规模探针**：提交 `64dd9bc` 在 Windows/Linux 的 32 玩家 × 20,000 实体混战及迷雾场景中，1/4/8 线程、观察开关和串行对照的 500 帧哈希一致，末帧分别为 `95cc4d02a8692e59` 与 `6a4ae670d6352334`。这次探针与历史基线使用的机器不同，不据耗时比较性能回退。 [双平台探针](https://github.com/YuriPlanet/vera-atomic/actions/runs/47993175015)
- **代码与测试结构**：工作区维持八个 crate 的单向依赖和 Rust 行数门禁。`vera-client` 使用本机正版 YR 素材，`vera-headless` 可以通过合成 `NEWURBAN` 头表无素材投影 `yrsandbox.map`。 [四档测试指南](reference/cncnet-and-testing.md)

---

## 已完成里程碑（M0 – M4c 主体）

### M0 – M3 · 规则、实体、ECA 战斗与泛技能底座
- [x] **M0**：8-Crate 单向 DAG、工作区依赖/禁令/行数门禁、分层 INI 与 `@Preset` 展开、静态环检测、6 套黄金 INI 静态编译、MIX/SHP/VXL/HVA/TMP/PAL/CSF 只读解码与 `ArchiveSource`。
- [x] **M1**：代际 `EntityStore`、Q32.32 定点算术、5 级标签与 4 级计数器、真实 `.map` 导入、`RenderFramePacket` 与硬件深度地形/拾取、1,000 实体框选巡逻录像回放。
- [x] **M2**：事件分桶广度优先派生与预算熔断、同步三阶段可改写伤害管线、`ValueExpr`、`SearchArea` 分块索引（`Cone`/`Line`/`IndexTag`）、`Status`、稀疏 `TileEffect` 地格信号、`Sequence` 阶段屏障与 CnCNet L1 本地 `-SPAWN`。
- [x] **M3**：有地图多段选点主动技能、`Container` 容器与 `Attachment` 旋转挂点、变形继承与归属转移、双模 `QueueManager`、`DataLink`（`Keep`/`Detach`/`Transfer`）与黄金 06 生产里程碑验收。

### M4a – M4b & Locomotor V2 · 客户端垂直切片与运动核心
- [x] **M4a–M4b**：统一 60×30 / 15px 投影、`UiBindingPacket`、`BUILDNGZ.SHA` 深度遮罩（已通过 `wrapping_sub(65)` 与原版字节偏置等值对齐）、F3 因果检查与 F5 热重载、`cpal` 音频/EVA、`RouteCycle` 采集、散开/还击、隐形探测与双 AI 无头对局。
- [ ] **待实测**：由创作者与玩家在 `yr-sandbox` 真实窗口体验并核对操控、音频与 GPU 手感。[手测入口](manual/01-quickstart.md)
- [x] **Locomotor V2**：地形材料 `SpeedByLand`、上下坡倍率、8 向地面手感与 `F`/`O` 客户端拖线/锁阵编队、统一 `VectorBody`、三维冲量与活体抛射、可控 `Flight`、地表扫掠碰撞与碾压。

### M4c · 泛技能化大一统与泛对象收口
- [x] **M4c-1 / M4c-2（PR #61–#64）**：泛技能生命周期合流（主动/队列共享 `CastStep` 与研发）、`DataLink` `Transfer` 筛选与防环、`PriorityTemplates`/`PriorityTags` 排序、纯 INI `UiCanvas` 通用画布与 `OperationStore` 单一操作账本。
- [x] **泛对象与沙盒统一（PR #73–#88）**：`AutoNameTag`、结构化初始场景（墙/树/矿柱/矿田/油井/非排他箱子）与 512×512 2 万实体资源规模验收；全仓统一为 `yr-sandbox`（`yrsandbox.map`）与 7 域仿真结构/8 域集成测试。
- [ ] 区域进出监听（`OnEnterArea`）与 `M4c-3` **2 万实体混战火焰图剖析**（量化实体标签堆分配、`EffectiveModifiers` 与热路径开销后复验哈希）。
- [ ] **生态待延后**：IDE 补全 / LSP 与外部模板工程导出留待 Schema 稳定后跟进。

---

## M5 多核、表现对齐、迷雾、桥梁与锁步联机

### M5-1 规模基线
- [x] 建立 20,000 实体的稀疏状态回归，覆盖实际挂载数据的存储与哈希一致性。[规模回归](../crates/engine-sim/src/core/tests.rs)

### M5-2 寻路原生手感对齐、`SurfaceId` 桥梁表面与 `Clearance` 净空图
> 分三批合入：**M5-2A**（[PR #89](https://github.com/YuriPlanet/vera-atomic/pull/89) / V33/V45/V44）、**M5-2B**（[PR #90](https://github.com/YuriPlanet/vera-atomic/pull/90) / V34/V46/V45）、**M5-2C**（[PR #91](https://github.com/YuriPlanet/vera-atomic/pull/91) / V35/V46/V46）；详细规模对比见[版本与规模归档](archive/release-history.md)。

- [x] **A. 核心寻路数值与行为对齐**：`[Pathfinding]` 全部参数开放纯 INI 配置（默认正交/对角 `1000/1004`、`TargetCellCost=true`、`BlockedGoal=Adjacent`、`UnreachableGoal=Stop`、`CornerMode=Loose`、`PathDelay=8`；附加费用按正交基底倍数 `idle_ally=8×`、`enemy_occupied=20×`、`crushable=60×` 统一量纲）；升级为 90° 折角消除 + 严格空闲直段重写；`yr-sandbox` 步兵采用 `SubCellSlots=3`；2 万混战 Linux Ground 均值由 7.932 ms 降至 **3.473 ms**，各 House 穿门升至 88–114。
- [x] **B. 通用 `SurfaceId` 桥梁表面、隧道与 `Clearance` 净空图**：`[SurfaceSpan]` / `[SurfaceLink]` 多层表面与限向连接、同坐标分层独立占位与 `Eff_SetSurfaceSpan` 8×8 局部修补；`1 B/格` 静态 `NavClearance` 宽窄航道与 `Footprint.Surfaces` 海陆混合占地；基面 `SurfaceId(0)` 保持直接数组快路径。
- [x] **C. 可选增量项**：4×4 惰性威胁图（`ThreatAvoidanceCoefficient=0` 时零分配跳过）与 AI 小队 `AvoidThreats`；泛对象动态通行规则表 `PassageRules`（零硬编码兵种分支，支持 `Cost`/`Block`/`Prospective` 与 `OnContact` 开门）；`OutsidePlayableTag` 外域移动；请求内局部走廊摘链 `CorridorRetry` 与 worker 私有表前车轨迹加权 `FollowingTrailMultiplier`。
- [x] **M5-2 搜索底座**：保留直线 probe、8×8 局部修补、每搜索代价缓存、4 worker 只读并行与槽序仲裁、编队二部图和 100,000 搜索预算。S3-0 增加可选的整数距离估算与方向状态。

### M5-P 贴近 YR 表现层对齐（纯表现层，零格式升版）
> **架构红线**：本专题所有改动限制在 `engine-client`（必要时在 `engine-render-proto` 补充只读表现提示字段），**严禁污染 `engine-sim` 状态或改变 `state_hash` / 录像格式**；玩法伤害、状态和死亡判定仍严格由仿真原语驱动。
> **配置入口**：P1–P4 使用 Atomic 原生严格 `visuals.ini` / `audio.ini`。素材发现、动作序列和动画均由作者显式声明。原版规则、美术、音频、AI、战区 INI 与旧地图内联规则由外部离线批处理工具迁移。既有零售外围读取在迁出前冻结。 [迁移计划](#offline-migration)
> **已核确认**：`BUILDNGZ.SHA` 的非零像素 `wrapping_sub(65)` 与 8 位无符号加 `+191` 完全等价，建筑深度基线已对齐（仅补充核对地基宽 > 7 时忽略 `ZShape` 的边界）；**不复刻** 2×2 粗像素 VXL 深度、256×256 单字节索引离屏面、8 位查表伪半透明、内存不足清空全部缓存与软件环形 `A-buffer`。

- [x] **P1 · 光照系统与全对象目标压暗阴影**：
  - 从 Atomic `visuals.ini` 的 `[Lighting]` 配置环境光、RGB、地面与高程光阶，配合模板格网光源、附加光与空中高度步长，在 `engine-client` 分离强度与色调。由同一原生配置声明地形阴影映射；
  - 阴影渲染统一改为 **GPU 目标像素压暗（Multiply/Darken）** 而非叠半透明黑遮罩；
  - 实现 **VXL 压扁模型阴影**（复制 HVA 帧 0 矩阵并乘压扁/地面斜坡矩阵，航空单位按 0.5 缩放，消费 `Shadow_Point` 离地高度与 `NoShadow`/`ShadowIndex` 开关）、**步兵独立 `INFSHDW.SHP`**、**弹体独立阴影**（剩余高度 > 0 且启用阴影，区别于主体深度）与**地形瓦片/覆层/悬崖阴影**；
  - 现有 8,192 帧 / 128 MB 解码与阴影缓存升级为**有界 LRU 驱逐**（消除超限硬报错）。
  - 原生配置版本本地通过 `ci`、23 项合成离屏 `gpu` 与 15 项 `retail`。两份 500 帧黄金录像与 `927987e` 基线逐字节一致，末帧为 `c54e55dd277b4da1` / `59d120e862f23042`。弹体离屏用例以合成余高验证接收像素和主体遮挡，正式场景从会话读取余高。 [参考源码路径与验收范围](archive/shp-vxl-render-comparison.md#m5-p1-实施前核对)
- [x] **P2 · 原生素材发现链、步兵 `Sequence` 与建筑五件套组合**：
  - 在 `visuals.ini` 声明战区扩展名表、次字符替换、缺失回退及 VXL 四件套发现（主模型 / `%sTUR` / `%sBARL` / 替代体素 `%sWO`）；
  - 在 `visuals.ini` 用强类型结构定义 **42 条步兵动作序列及 32 向帧组跨度映射**（含 `Stride < Frames` 重叠帧组、水域自动切换涉水动作与 8 向/32 向相位映射）；
  - 扩展建筑 SHP 组合能力：主体帧半区钳制（防止越界进后半阴影区）、`Bib` 地基动画、屋顶与地面双门（按黄血切换）、建造/部署/变卖替换动画，以及突破每模板 8 层限制的**状态驱动多动画槽**（支持受损火焰、停电切换与驻军动画）。
  - 本地通过 `ci`、23 项离屏 `gpu` 和 15 项 `retail`。两份 500 帧黄金录像与 `927987e` 基线逐字节一致，末帧 `c54e55dd277b4da1` / `59d120e862f23042`。沙盒零售档覆盖重型坦克自动部件、干地步兵和低电建筑标记，涉水、双门及替换体采用合成验收。 [参考源码与验收范围](archive/shp-vxl-render-comparison.md#m5-p2-实施前核对)
- [x] **P3 · 独立 SHP 动画池、层排序微调、持续粒子与弹体姿态**：
  - 原生 `visuals.ini` 的独立瞬时与附着 SHP 动画池覆盖炮口、弹体到达、受击、已观测弹头的致死动画和建筑多格延时爆炸。支持 `AnimList`、25/50/75% 不透明度、`Flat` / `Tiled`、`ZAdjust` / `YSortAdjust` 以及原生 `audio.ini` 起止音效；
  - 实现**持续跟随粒子发射器**（受损载具持续冒烟与指向目标火流，配合粒子亚帧插值）；
  - 补齐体素弹体按速度矢量自动旋转（水平 + 俯仰）、炮管三段枢轴链、VXL 相邻朝向四元数 Slerp 插值与 `FirersPalette`；
  - 合成离屏用例验证动画透明与摆放、排序和弹体旋转。沙盒验证低血量烟雾与主动瞄准粒子。无头验收维持 Rules V35、State Hash V46 与 Replay V46。 [参考源码与验收范围](archive/shp-vxl-render-comparison.md#m5-p3-实施前核对)
- [x] **P4 · 状态合成染色、体素残骸与视觉对照验收**：
  - 原生 `[StateTint:模板:名称]` 组合标签、状态、房主计数器、RGB、强度和闪烁。体素光照增加 17 级漫反射和 Blinn–Phong 高光；
  - 体素碎片有滚转、落地和定时退场。同帧匹配的 `ProjectileArrived`、`DamageApplied` 和 `EntityDestroyed` 合并内置闪光。沙盒配置真实 SHP 命中爆炸；
  - `yr-sandbox` 以固定相机、朝向和光照做像素对照，记录 20,000 实体同屏的实际准入、绘制批次和离屏耗时。两份 500 帧黄金回放保持一致。 [对照路径及离屏实测](archive/shp-vxl-render-comparison.md#m5-p4-实施前核对)

### M5-3 32 玩家战争迷雾与雷达权限
- [x] **M5-3A**。每格维护 32 位探索和实时视野位图，使用引用计数增量更新。规则提供 `[FogOfWar]`、`Vision.Radius`、限时揭幕、重盖和房主雷达条件。按观察方过滤快照与瞬态提示。 [原生规则入口](manual/02-entities-and-world.md#5-战争迷雾和雷达条件)
- [x] **M5-3B**。观察方格网接入 GPU 黑幕、迷雾边缘和单位渐隐，支持可选的 `SHROUD.SHP` / `FOG.SHP` 遮罩。客户端保存静态建筑残影，在线小地图按格显示，雷达休眠时停止实时标记和交互。延续 V36 / V47 / V47。 [沙盒演示与视觉字段](manual/06-visuals-audio-ui.md#战争迷雾建筑残影与雷达)
- 本机 RTX 5060 / Vulkan 在 1920×1080 离屏提交 20,000 个完全入镜的实例。雾图稳定时 P50/P95 为 6.440 / 7.676 ms，每帧重传雾图时为 5.852 / 7.391 ms。 [场景、测量方法和边界](archive/shp-vxl-render-comparison.md#m5-3b-离屏像素与规模验收)

### M5-4 实证只读并行化与渲染性能收口
- [x] **M5-4A**。按阶段实测选定 `SearchArea` 自动索敌，使用同一只读视图并行计算候选，再按既有游标顺序扣减预算并复核提交。显式配置 1、4、8 个工作线程。混战、迷雾和两份 V47 黄金录像在 Windows 与 Linux 上逐帧一致。 [前后剖析与同程序对照](archive/release-history.md#5-m5-4a-只读武器索敌)
- [x] **M5-4B**。复用观察方快照缓冲，跳过未配置的场景扫描，以硬件实例化绘制世界精灵。20,000 个实例完全入镜且零遗漏，每帧世界精灵上传从约 7.68 MB 降至 1.44 MB，固定离屏画面 RGBA 逐字节一致。 [同机分段剖析与像素对照](archive/shp-vxl-render-comparison.md#m5-4b-同机离屏对照)
- [x] 步兵同格多子位（`SubCellSlots=1|3|5`）已由 PR #83 交付并通过 20,000 实体双平台规模验收（`yr-sandbox` 对齐原版配置 `3`）。

---

## 单机优先主线（M5-4 后）

> 在维持双平台 + 多线程确定性 CI 门禁的前提下，先把单机内核、`.vrules` 分发格式、红警味表现与强 AI 打磨成型，再统一接入 CnCNet L2 联机与 `.vpak` 分发。

<a name="v1-schema"></a>

### 阶段 1 · V1 Schema 极简收口

此项拆为 V1-1A 与 V1-1B 两个顺序批次，V38 / V49 / V49 为 V1 Schema 稳定编码基线。规模、录像及性能对照各自的验证范围见上方记录。

- [x] 补齐 `Eff_SearchArea` 按落点坐标中心搜索能力，将 `Warhead` 溅射几何迁至通用 `SearchArea` 效果器包，内核保留 `Verses` 护甲倍率表与 `WarheadId` 标识。
- [x] 清理历史 Schema 残余：`Locomotor.CrushTags` / `CrushFilter` 并入 `PassageRules`、`[WeaponSlot]` 收归 `[Ability]`（合并连发与自动槽序）、移出 `Appearance.Alpha` / `Component::Appearance` / `UiSlot.Color` / 空壳 `UiPanel` 等纯表现字段、移除 `GroundTrack` / `GroundWheel` / `Infantry` 别名、消除冗余强制 `Components=` 声明，并移除 `NativeFields=yes` 历史入口。
- [x] 扩展 `@Preset` / `PresetCompat` 支持非实体节（如 `Ability` / `Effect` / `Locomotor`）挂载，夯实“引擎开发者维护预设、Mod 作者使用成品高级标签”分工。

### 阶段 2 · `.vrules` 二进制规则导出与加载

- [x] 在定型 V1 Schema 上实现 `.vrules` 离线编译导出、校验与运行时直接加载：`PresetPack` 支持 Mod 纯 INI 挂载预设，`RuntimeRules` 支持直接启动（容器头包含版本、载荷类型、指纹、长度及覆盖头部与载荷的 `SHA-256` 校验）。
- [x] 默认剥离源码路径、行号、注释、`@Preset` 定义及内部 `Event` / `Effect` / `ValueExpr` / `Filter` / `SearchArea` 节名；外部表现、场景和 AI 按名称引用的允许类型需在对应节声明 `@PublicBinding=yes`，其中 `Condition` 可供 UI 与 AI 使用。公开的 Ensure Tag/UiSlot 按预设声明保留；`--strip-all` 完全去符号，需要名称绑定的场景应使用默认模式。
- [x] 规模回归门禁：Windows/Linux 的 32 玩家、20,000 实体 mixed/fog 验收按 1/4/8 工作线程比较规则包与原生输入的 500 帧哈希；具体运行结果见对应 PR 的验收记录。

### 阶段 3 · 单机“红警味”表现与操控精磨（纯客户端表现层，零格式升版）

- [ ] 补齐红警标志性程序特效与地表细节：磁暴多段折线电弧、光棱双芯激光与折射、辐射场地面绿雾染色、核爆/气象全屏调色闪屏、活水/矿石动态效果与 SHP 弹坑贴图。
- [ ] 补齐经典局内操控反馈与装饰件：多状态 SHP 动画光标（移动/攻击/禁行/部署/进驻/维修/变卖/超武）、Pip 载客/弹药格、星级晋升徽章、建筑集结点虚线与点击落点瞬时反馈。
- [ ] 补齐音频完整度：BGM 背景音乐播放器（曲目轮播/切歌/淡入淡出，接入 `ScoreVolume`）、屏幕空间声像 Pan 与距离衰减、单位语音节流；完成真机高刷窗口全链路手测。

<a name="offline-migration"></a>

### 阶段 4 · 单机完整可玩闭环（强 AI + 离线迁移工具 + 单机存档）

- [ ] 演进现有 `AiPlan` 为高强度声明式/效用对战 AI（不复刻 YR 四层套娃）：按敌方 `Tag` 观测动态调权反制、可读多步小队战术剧本（集结/登船/绕后/卸货/定向打击/残血回修）、基地应急与经济管理，并对接 M5-3 观察方视野提供公平迷雾/难度开关。
- [ ] 交付外部离线批处理工具，将原版 RA2/YR、Ares、Phobos 的 `rulesmd.ini`、`artmd.ini`、`soundmd.ini`、`aimd.ini`、战区 INI 和旧 `.map` 内联规则统一转换为 Atomic V1 原生配置。覆盖无前导零小数、大小写不敏感与无前缀节名，输出未覆盖差异报告，迁出既有零售外围读取，并持续沉淀高频 `@Preset` 配方。引擎保留二进制资产解码与 CnCNet 薄协议。
- [ ] 根据实机手测评估长途行军是否需要前瞻重检。若实施，通过原生 INI 配置前瞻格数，并验证寻路行为与回放确定性。
- [ ] 实现规范态确定性快照序列化，支持单机存档/读档与录像快进（读档续跑与连续运行 `state_hash` 逐帧一致）。

---

## 延后阶段 · 联机与生态分发

<a name="cncnet-l2"></a>

### 联机 · CnCNet L2 锁步与 2 万实体联机终验收（原 M5-5 联机部分）

- [ ] 在单机打磨完成后接入锁步命令流、规则摘要握手（`rules_fingerprint`）、基于规范态快照的断线重连、断线检测与 `engine-net` UDP / Tunnel 适配（仅连接使用本引擎的两端）。
- [ ] 在 32 玩家槽、20,000 活实体混合场景完成 1 / 8 线程与跨平台 1,200 帧哈希一致及同引擎双端 CnCNet Tunnel 联机验收（目标保持仿真帧均值 < 15 ms、客户端渲染 < 4 ms，验收记录硬件与运行配置）。

### 分发 · `.vpak`、LSP 与工具生态（原 M6 分发部分）

- [ ] 实现 `.vpak` 打包与 `ArchiveSource` 后端（包头署名、`SHA-256` 校验、可选 Ed25519 签名、外部启动器模组面板规范展示与离线 `.fingerprints` 内容比对；不承诺防逆向 DRM，永久禁止 `.dll`/Wasm 解密插件）。
- [ ] 在 Schema 稳定后跟进 IDE 补全 / LSP 与外部可视化构筑工具（如模板打包工程）的词典及模块导出契约，并交付轻量 Mod 混装管理器（自动重命名、引用补正，不以混装零冲突为目标）。

## V2 长期演进

- [ ] 在 V2 实现自由角点高度网格（彻底铲除预制斜坡）、立体多层桥梁地图与寻路、原版战役 `TEvent`/`TAction` 触发器迁移，以及可选的隔离极客扩展口（保持纯 INI 终端零编程生态主线）。
