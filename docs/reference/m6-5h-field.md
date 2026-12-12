# M6-5h · 出击与地表现场复验

## 原输入

修正前构建 `47f502a7` 的 F9 包在本机逐帧复验 17,690 帧，末帧 `9ca963d622016e77`。保留原始包，不发布个人信息、地图或素材。新规则使用同一命令流做行为差分，不将旧规则的完整哈希作为新规则的期望值。

| 时间 | 修正前的观测 | 复验目标 |
|---|---|---|
| 4013、4107 | 部署态连续强攻不同地格，实体朝向保持 0 | 表现层按真实瞄准向量播放完整片段 |
| 13500、13531 | 强攻地面，31 帧后发射 | 对齐机头、射程及弹药再发射 |
| 15386 | 四机同令，两机长时间盘旋 | 四机均抵达、返回各自机位 |
| 17339 至 17691 | 目标消失后末弹至少残留 352 帧 | 丢失代际目标后结束，禁止转移到复用槽 |
| 地图投影 | 308 格矿与 59 格宝石均为 12 | 有密度数据时保留各格 1–12 档 |
| 阴影 | 地面与空中使用不同的深度偏置 | 单帧无法证实闪烁，另用连续帧验收 |

## 只读参考

VERA `2b49b6823` 的 `src/sim/aircraft/{attack_mission,landing_base,airfield,enter_mission}.rs`、`src/sim/projectile/homing.rs`、`src/sim/tiberium/mod.rs`、`src/rules/overlay_types.rs`、`src/app/presentation/instances/{overlays,units}.rs` 与 `src/render/vxl_shadow.rs`。原版规则、美术和音效词典仅供离线核对。自动化夹具使用实战包与平坦合成地图，保留关键命令关系，隔离地形与其他交战事件。

## 首轮同输入差分（`1c7e4a17`）

保持旧录像的地图快照、初始资源和命令，换用本批编译的运行规则，在本机完成 17,690 帧。13556 帧发射，机头与初始弹道的水平朝向均为 18940。15386 帧改令后四架分别在 15560、15563、15563、15571 帧复位，高度与机场一致。目标机于 17281 帧损失，末弹在 17282 帧清除。状态不同后事件帧和代际分配会变化。此检查不验证重新导入的矿量、客户端连续帧或真人手感。

对照 `src/sim/combat/projectile_delivery.rs`、`src/sim/projectile.rs` 与 `src/sim/combat/in_range.rs`，近炸按相对运动取 0.25 格容差、2 格掠过半径，对地延迟 2 帧，对空无延迟。FV 最小距离 1，实体射程地 6、空 10。按 ROT 60 和 100 限制每帧转角，不引入随机转速。目标代际失效按超时移除，避免伤及复用该槽的对象。51 和 25 帧分别为实战包按两倍交战航程向上取整的保护上限。它们是本包参数，并非零售固定寿命。

部署开火参考 `src/sim/combat/combat_weapon.rs` 与 `src/sim/combat/combat_tests/fire_path_tests.rs`。以观察方可见的已提交瞄准点确定朝向，八方向各 6 帧，开火后保留上一次有效朝向。部署、收起使用变形事件的替换层时钟。

## 地表与连续帧

- 零售场景显式设置 `DensityLevels=12`。保留密度字节 0 对应的一份资源，缺数据才用初始量。普通矿平地 12 图、四种坡向各 2 图，宝石平地 12 图。选图与密度帧正交，不修改每份货值。见[导入与快照](../../crates/engine-client/src/app/session/retail_scene/tests.rs)和[合成图组](../../crates/engine-client/src/visuals/tests/resource.rs)。
- [零售资源像素](../../crates/engine-client/src/window/visuals/retail_resource_depth_tests.rs)比较相同镜头下空底和真实 TMP。旧配置在 1 倍样本损失 512/512 个非黑矿石像素。对齐地表并加一行偏置后，1.25 倍仍差 1/810，加至两行无效。现在使用一行偏置，颜色、透明度和深度按同一整数纹素读取。普通矿与宝石满格在 1、0.9244、1.25 倍均无差异。另测各密度下车辆遮挡与拾取。
- VXL 遮罩按覆盖行中心加一行，深度只读。坡面沿连续格边计算支撑，空中投影在插值后的坐标采样地表。复用既有遮罩缓存和坡面查询。[坡面像素](../../crates/engine-client/src/window/visuals/retail_depth_tests.rs)覆盖停镜、平移、缩放、亚格移动和高地接缝。对照只在测试中移近遮罩，保持相机、地形和混合不变。还用[四机坪](../../crates/engine-client/src/window/visuals/skirmish_tests/render/canvas_world/pads.rs)检查共存、拾取及固定水平位置五个升降样本的投影恒定。
- 上述采样无法证明全部地图和镜头消除了闪烁。零售多层桥面接收依赖后续拓扑。真人复验需使用现场地图与《The Alamo》，记录构建哈希、普通盟军、韩国和苏军的结果。

## 第二轮现场与复测

`1c7e4a17` 同局相邻三份 F9 均由原构建无头复验。最长一份有 6,918 个输入帧，末帧哈希 `58e2aa87b97d57cd`。下述帧号按画面帧计。差分使用相同地图快照、初始实体和命令，重新编译遭遇战规则。原包、摄影片段及地图均不入库。

### 入场、改令与返航

从 VERA `2b49b6823` 的 `src/sim/aircraft/{move_mission,idle_entry,enter_mission,attack_mission}.rs` 沿 `src/sim/world/{aircraft_attack,aircraft_fire_location,fly_process,fly_landing}.rs` 核对到 `src/sim/movement/{air_movement,fly_height}.rs`。参考行为包括升至半高才允许水平飞行、近场减速、半格内低速转降落、降落时收正。对照原版 ORCA、BEAG 的 Speed 14、ROT 3。

- 原现场第 5,581、5,639、5,703、5,749 帧改令移动，第 5,871、5,928 帧强攻同一地格。旧版要求坐标完全相等，第 6,919 帧距机位约 0.032 格，仍在 7.484 格高度转圈。现按每帧 20/256 格爬升，水平加速度为顶速的十分之一，Course 进场用半格容差。进入捕获范围后继续扫掠至原机位，末段横移与机头回正独立。
- 复跑中第 5,880 帧发射，第 5,921 帧回到位。第二次显式指令等待补弹，第 6,231 帧再次发射，第 6,272 帧回到原坐标和朝向，高度 1.625。另一架于第 6,861 帧归位。[相对指令与转向回归](../../crates/engine-client/src/app/skirmish/yr_sandbox_behavior/skirmish_pack_tests/field.rs)覆盖连续改令、释放时机、补弹与持续停稳。
- 同时复跑首轮 17,690 帧输入。第 13,523 帧发射时机头与弹体水平方向相差约 10°，在配置的余弦阈值 0.98 内。四机同令后分别于第 15,620、15,625、15,627、15,631 帧复位。目标损失与末弹清除仍为第 17,281 和 17,282 帧。
- Atomic 沿用统一向量控制器，以定点制动距离限制返程速度，爬升与下降共用 `LiftRate`。参考实现有分段减速、随高度变化的下降率和独立攻击选点。这些回归验证返航、瞄准与命令生命周期，不保证两套引擎的每帧飞行坐标相同。

### 阴影、开门与步兵

- 按 `src/render/vxl_shadow.rs`、`src/app/presentation/instances/units.rs` 核对遮罩投影及接收面。用现场矿车朝向、海拔、步长与 1.8 倍缩放，在零售平地 TMP 上以 12 个连续位置对照仅供测试的前移遮罩。修前有 10,725 个颜色通道样本不同，修后为零。阴影按地形的世界像素行取深度，只过滤覆盖率。相邻帧的遮罩重心位移与预期水平位移相差小于 0.2 屏幕像素。此项为[离屏控制实验](../../crates/engine-client/src/window/visuals/retail_resource_depth_tests.rs)，不依靠单张 F9 截图判断闪烁。
- 核对 `src/sim/world/techno_ai/building_missions.rs`、`src/sim/door.rs`、`src/rules/object_type/reader.rs` 和 `src/app/presentation/instances/shp.rs`。原版两座战车厂 `DeployTime=.044` 折合单程 39 帧，卸载期间切换 `DeployingAnim` 与 `UnderDoorAnim`。参考在开门后释放车辆。Atomic 不延迟仿真生产，己方可见队列末段预开 39 帧，车辆显示衔接 39 帧，关门再留 39 帧。未获队列信息时由可见出厂事件启动。
- 核对 `src/sim/production/production_spawn.rs` 的内缩格和 `ExitCoord`，以及 `src/app/presentation/instances/{foot_depth,shp}.rs` 的步兵深度项。步兵选用 Vertical 与 12 像素前移，兵营另按出门锚点至足迹前缘的纵深差补偿 30 / 15 像素并在 6 帧内归零。仅加步兵偏置时两座兵营首帧可拾取 20/254、127/343 个单位像素。[两方实战包测试](../../crates/engine-client/src/window/visuals/building_event_tests.rs)核对首帧 GPU 可见性、前 12 帧拾取、建筑背面遮挡及车厂门时钟。

以上为自动化证据。合入前仍需在现场地图及《The Alamo》以新构建复测。
