# M10-1 · 七领域审计与实战验收

[文档目录](../README.md) · [乘员模式](#crew) · [分段导弹](#launch) · [支撑与属性](#support) · [本地验收](#checks) · [后续经济与载员](m10-2-acceptance.md)

本页保留从 `8a4dd03e` 起的试验与对照，数字只适用于当时构建。查现行行为时，乘员扩展见 [M10-2](m10-2-acceptance.md#profiles)，悬浮、舰载和潜射见 [M10-3](../reference/skirmish-pack-yr-parity.md#m10-3-ab)，工时、计费和回放首差见[后续核查](m10-foundations-plan.md#evidence)。

## 对照组

改动前使用 Debug 无头入口与默认 worker 配置录制及复验。`movement-lifecycle` 和 `combat` 各 500 帧，末帧分别为 `32265c7d0eba294e`、`a63fdb791edbee4e`。`yr_core_equivalence` 42 项通过、1 项忽略。录像留在本机，[后续基准](m10-foundations-plan.md#verification)另列。

20,000 实体的 `gpu_twenty_thousand_visible_entities_gpu_profile` 各三轮，60 样本，CPU 等待提交完成，不含场景构造及回读。依次为纯不透明、九成不透明、载荷和满血条，P95 中位数为 6.919、14.982、13.218、8.418 ms。

## 七领域检查

|职责|权威数据与入口|失效、回归及处置|
|---|---|---|
|条件与预设|schema 的 CompareValue，展开与匿名包解析|迁移计数器比较，删除专属拼法，原录像字节对比|
|格查询与出生|cell_query 的事件前态，placement 的提交预约|共用候选遍历，保留两个预算与租约边界，cell_query、cell_placement|
|到期调度|timers 的信号载荷，status/queue 的状态截止，slot_deadline 的单槽索引|只合并等价堆操作，取消、改期、复用|
|属性与状态|effective_modifiers 按直接来源、关联、状态合成|低电、手动断电、独立撤销与失效，禁止影子倍率|
|技能与乘员|operation_store、admission 和真实容器|退出、易主、中断、重装及争抢|
|支撑与运动|地面导航、当前表面、占格事务|跨岸、断电、桥面及运输|
|关联与弹体|发射提交、向量步进、终止和补充|发射前后失去来源、拦截与代际复用|

## 现场对照清单

此阶段以 `vera-mod-base` 的 `2b49b6823` 及原版词典和 INI 为参考。表中是改动前观察及目标。实际通过范围见[行为与编译](#行为与编译)。

|最小场景|参考与原版数据|原行为与检查点|
|---|---|---|
|低电工厂切换|rulesmd 的 Power，实战包 yr-core/power.ini|每 15 帧低电更新与手动关机叠加，当时查固定中档，现按[动态倍率](m10-foundations-plan.md#evidence)验证|
|两个限时来源|Atomic 状态和延迟信号|同 ID 刷新，检查各来源撤销而不串写|
|单座车换乘|rulesmd 的 FV、IFVMode，artmd 的 WeaponN，src/sim/passenger.rs 与 game_entity/gunner.rs|区分载车与乘客，四种炮塔共用一个实际座位|
|跨岸失电|rulesmd 的 Hover 参数，src/sim/movement/hover.rs、powered_unit.rs|已可过水，查水陆支撑与控制失效|
|单发及双发|rulesmd 的 V3、DRED，src/sim/spawn_manager.rs、movement/rocket_movement.rs|炮弹近似，查离架、逐槽再生和拦截|

<a id="crew"></a>

## 乘员与真实挂点

基于原版 `rulesmd.ini` 的 FV 武器顺序和步兵 IFVMode、`artmd.ini` 的 WeaponN FLH、`soundmd.ini`，以及参考实现的 `src/sim/passenger/departure.rs`、`src/sim/passenger/gunner_tests.rs`。表内为注册槽号，从 0 开始，不等于容器索引。容器只有一个座位。

| 模式 | 乘员或限制 | 车载用途 |
|---|---|---|
|0|空车及默认合法乘员|HoverMissile，普通和精英按条件互斥|
|1|ENGINEER、SENGINEER、YENGINEER|自动维修受损友方地面机械，半径 1.8，恢复 50，间隔 80|
|2|GI、E2|CRM60|
|3|FLAKT|CRFlak 对地|
|4|GHOST、TANY、BORIS|CRMP5|
|5|SNIPE|AWPE|
|6|SHK|电击|
|7|IVAN|CRNuke，自毁与辐射场|
| 8 | 心控乘员未接车载模式 | CRMindControl |
|9|DESO|CRRadBeam|
| 10 | CLEG 车载抹除未接 | CRNeutron |
|11|TERROR|CRTerrorBomb，自毁|
| 12 | 默认包无该来源，[IFV 扩展](m10-2-acceptance.md#profiles)使用 PRES | CowShot |
|13|INIT|CRPsychicJab|
|14|VIRUS|CRVirusGun|
| 15 | [IFV 扩展](m10-2-acceptance.md#profiles)使用 YURIPR | CRSuperMindBlast |
|16|GGI|CRMissileLauncher 双发|

[装卸和武器原稿](../../crates/engine-client/scenarios/skirmish-pack/rules/passengers.ini)按实际座位标签选择模式。装卸请求本身不能换装。选敌和启动同时受条件约束，冷却指向同一技能键。四个 VXL 在同一挂点择一显示，无观察授权时不读取敌方载员。[乘员回归](../../crates/engine-client/tests/yr_core_equivalence/gunners.rs)用三路输入测 17 个乘员逐个进出、恢复基础模式及维修实效。逐乘员每个精英变体、参考端逐帧射速差和全部音效尚未逐个实测。 后续[普通心控](m10-ability-acceptance.md#strategic-cases)和[合力抹除](m10-foundations-plan.md#special-ops)验证了独立单位，未据此标记车载模式 8、10 已实现。

<a id="launch"></a>

## 待发、脱离与补充

对照 `src/sim/spawn_manager.rs`、`src/sim/movement/rocket_movement.rs`、`src/sim/world/rocket_flight.rs`、`src/sim/combat/fire_coord.rs`、`src/rules/missile_spawn.rs` 和 `src/app/presentation/instances/units.rs`。实际飞弹使用 Air、Special2 和 50 生命。待发时不可被防空选择，离架时移除来源关联并启动该槽的复用延时。此后平台损失不撤销飞行。使用既有飞弹命中和终止管线，致死拦截不再结算落点爆炸。

|平台|INI 参数与节拍|三路持续强攻的弹体创建帧|
|---|---|---|
|V3|一槽，俯仰 0.21 到 0.5，60 帧后脱离，再过 400 帧可用|2、462、922|
|DRED|两槽，横向偏移正负 43 leptons，先等待 20 帧，再用 60 帧起竖，脱离后 80 帧补充|2/11、162/171、322/331|

帧号来自 [naval.rs](../../crates/engine-client/tests/yr_core_equivalence/naval.rs)，第 1 帧生成平台。两种平台均以离架事件启动喷焰和尾迹，空槽使用 WO 外观。运动器用确定性爬升、巡航、俯冲逼近目标，没有逐点复刻参考曲线。精英伤害还受已有军衔倍率影响。

### 离架方向与所属色复核

参考实现的 `spawn_manager.rs` 初始化朝向，`movement/rocket_movement.rs` 在起竖和爬升后转向。挂点在来源坐标系内随动。起竖只改变俯仰，脱离后保留离架航向直至爬升结束或进入俯冲。侧向攻击的[三路测试](../../crates/engine-client/tests/yr_core_equivalence/naval/waves.rs)逐帧检查首枚偏移、两枚朝向、离架后前十帧位移及后续转向。

`src/app/presentation/instances/units.rs` 的 VXL 使用所属色。独立弹体在 `YRStagedBody` 统一使用 `Remap=House`，空架层也继承本方色。两种平台均关闭提交瞬间的默认闪光。首枚在架而第二枚还未启动时，船体仍使用原装载模型，未另造半装载素材。

[离屏场景](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/showcase/stages.rs)使用实战包与 `XMP03T4.MAP` 温带地形，清场后按脚本生成对象。15 TPS，从 0 编号。无畏舰第 8 帧接令，第 68 帧检查 620×280 画面中的两枚弹头。以 x=60–106、y=174–204 为采样区，问题录像有 46 个红色像素、0 个黄色像素，修正后为 0 和 30。只对这个固定镜头使用像素断言。主体、空架与飞行阶段保持同一所属方，白色壳体不整体染色。

普通 VXL 的地面排序按 x+y 比较。远侧挂点 30−43 小于零，导致弹身被甲板遮掉。分段弹体在正离地高度使用已存在的空中绘制带，实战预设 AirBands=0,500。相同采样区中 RGB 三通道均大于 190 的白色像素，第 17 帧从 135 增至 235，第 68 帧从 152 增至 193。

参考端巡航会直接设置方位。Atomic 对水平和三维两种转角都限制角速度，仍用向量步进。仅在偏航未对准且转弯空间不足时，按水平距离与半转角正弦约束步长，防止近距绕圈。向量回归覆盖两组速度和转率、32 个发射方位、7 种距离，共 448 条固定平面目标轨迹。每条逐步检查角度变化上限和最终抵达，包含运动器独立压力用例，不等于允许在最小射程内下单。

<a id="support"></a>

## 支撑、属性与到期

- 对照 `src/sim/movement/hover.rs`、`src/sim/movement/hover_process.rs`、`src/sim/powered_unit.rs` 与原版 Hover 参数。本阶段的 `YRHover` 复用格网运动，0.02 与 0.03 分钟按 15 TPS 换算为 18 和 27 帧，视觉浮高 120 leptons、振幅 2、周期 36 帧。画面高度不改变航路、受击层或占格。后续已按[当前支承面校准悬浮](../reference/skirmish-pack-yr-parity.md#m10-3-ab)，两轮数据分开比较。
- `Cond_OnLand` 使用当前表面。实测水上控制失效、陆地停机、桥面与桥下隔离，以及 LCRF、SAPC、YHVR 不继承控制依赖。三路测试让 12 艘 YHVR 分别携带乘员跨岸、返航和卸载。供电恢复与易主另由控制中心测试覆盖。
- `low_power_and_manual_switch_revoke_only_their_own_factor` 验证手动关机只撤销本来源，该阶段使用固定中档 0.65，[现行预设](../../crates/engine-client/scenarios/skirmish-pack/yr-core/power.ini)已改用供需比、停电与同组厂数。延时信号和状态到期共享索引实现，各自保留载荷与提交顺序。两个固定来源的限时属性通过来源键和撤销信号分开，到期或失效独立清理。相同状态 ID 依然刷新同一实例，未增加任意多来源状态栈。重搜区域撤销不能保证撤销已移出范围的对象。
- 在 12 个双槽来源与防空单位的并发用例中，峰值至少 24 枚，每个平台两轮共离架四枚，未触发武器预算诊断。这个回归不代表 20,000 实体仿真吞吐。

<a id="checks"></a>

## 本地验收

### 连续帧证据

Release 离屏测试程序 SHA-256 前缀 `0316B158B5B085EA`，包括甲板遮挡与水平限速修正。录制后补了弹身白色像素断言。每次记录前后比较仿真哈希。FV-complete 沿用前一轮同一换乘逻辑的录像，测试程序哈希前缀 F97DFA99F02161C9。按 7、6、7 厘秒循环编码，逐帧回读 GIF 帧延迟。录像仅留在本机，不分发地图或零售素材。

|录像|连续帧|实测范围|
|---|---:|---|
|FV-complete|0–95|GI、工程师和 GGI 先后进入和离开，同一辆车四种外观|
|DRED-arc|0–184|首轮待发、起竖和双发离架|
|DRED-turn|0–377|两轮齐射共四枚抵达，目标区失去视野后仍对地格开火|
|V3-turn|0–689|两轮单发，包含独立补充等待|
|V3-turn-intercept|0–148|第 57 帧离架，随后移除平台，第 130 帧击毁弹体，未到达目标|

### 行为与编译

`cargo test --locked -p engine-client --test yr_core_equivalence` 在本次逻辑上通过 55 项，1 项零售专项单列。明文、挂载预设包、直接读运行包分别装配。部分用例只验证单一输入，三路对照以实际调用 `inputs()` 并逐帧比较的用例为准。对照组的三份原场景重录后逐字节一致，未改黄金摘要。新配置改变实战包指纹，不承诺旧开发包兼容。

### 工程与性能

本地运行 `test.ps1 -Tier ci,gpu,retail -IncludeFont`。GPU 主测试 60 项、侧栏 1 项、零售主测试 74 项及独立零售 2 项通过，包含字体。完整套件启动后又修改了导弹角速度和空中绘制带，最终代码另跑完整 ci、全量仿真、三路等价、四项 `retail_staged_`、严格 Clippy、Release 客户端与无头构建。四项零售测试覆盖新增弹身与弹头检查。两轮录像相比仅修正离架朝向的中间版本，最后一次抵达分别晚 6 帧和 7 帧，补充间隔不变。

同机 NVIDIA GeForce RTX 5060、Vulkan、1920×1080，Debug，各三次、每次 60 个样本。表中为 P95 的中位数，单位 ms。各次请求 20,000 个实体，均无遗漏。绘制批次数与对照相同。下列数字只覆盖等价画面的离屏提交，不是整局帧率，也不用于估算大量飞弹的仿真成本。

|画面|对照|本次三轮|中位数|变化|不透明 / 透明 / 纹理批次|
|---|---:|---|---:|---:|---|
|全不透明|6.919|7.187、7.404、6.331|7.187|+3.87%|1 / 0 / 0|
|九成不透明|14.982|16.147、15.708、15.094|15.708|+4.85%|1 / 1 / 0|
|载荷|13.218|13.744、13.842、13.206|13.744|+3.98%|1 / 0 / 2|
|满血条|8.418|8.391、8.780、8.431|8.431|+0.15%|1 / 0 / 1|

四组中位数均变慢，未超过 5% 排查线。混合透明场景最接近边界，后续复测保留同口径。三轮结果不能证明差值都来自本次修改。

### 五维自审

1. **职责与规模**。共用候选遍历、按期堆、费用和关联释放，座位按索引读，未为换装或火箭另建逐帧实体扫描。并发回归检查预算，规模仿真另验。
2. **项目初心**。`Cond_ContentTag`、`Cond_OnLand`、冷却身份与分段发射由原生强类型字段驱动。内核不依赖阵营、乘员或发射器注册名。仅授权观察者可查载员条件。
3. **原版行为**。复核起竖轴、横向挂点、可拦截阶段、落点和再生时机。旧程序的浮点积分与随机抖动不属于验收目标。
4. **历史包袱**。计数器比较迁至通用值表达式，清除两个平台的普通炮弹近似。损坏的冷却引用和挂载组合须拒绝，未保留兼容读取。
5. **操作与封装**。`YRGunner`、`YRHover`、`YRStagedLaunch` 的裸键、显式预设与底层展开做等价检查。乘员离舱不清空已提交的冷却，空槽换外观。听感、操作手感与跨阵营辨识仍需真人确认。

### 外部验收

本阶段未执行 Windows/Linux 规模回放和真人复测。[CnCNet 手测](../reference/cncnet-and-testing.md#playtest)需分别在陆地与水域图复核至少两分钟，异常用 F9 留档。
