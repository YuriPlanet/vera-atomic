# VERA Atomic 路线图

更新于 2026 年 12 月 1 日。阶段编号沿用[《原子化 INI 驱动 RTS 引擎》规格书](atomic-engine-spec.md)。打勾表示该项已有实现和验证，部分完成的工作拆成可单独验收的条目。

M0 已交付统一规则编译、原语接口规范及只读资产层。M1 已通过真实地图导入、地面移动、最小客户端、满 1,000 个实体的窗口追加巡逻及逐帧回放验收。M2 前置底座已通过仿真数据布局、表现缓存、模块职责及双平台规模验收。[架构图纸](architecture.md) · [工作区验证](../README.md#工作区与验证)

## M0 规则编译与资产底座

- [x] 建立八个 crate，CI 检查依赖白名单、单文件 1,000 行、仿真禁用类型与设施、格式和 Clippy。[工作区门禁](../.github/scripts/check-workspace.ps1)
- [x] 单份与多层 INI 共用加载器和强类型 `Rules`。内置预设、用户预设及兼容键映射使用 INI 定义。规则数值编码与源位置符号表分离，静态断链和组合环可以定位到文件、节和行。[规则编译器说明](rule-compiler.md)
- [x] 六套规格场景均通过静态编译并生成无字符串的数值表。主武器、护盾和生产奖励预设与手写原子规则通过等价校验。[六套黄金用例](../crates/engine-schema/tests/rule_compiler.rs)
- [x] 移植 MIX、SHP、VXL、HVA、TMP、PAL、CSF 只读解码。加密 MIX 和部分 CSF、VXL、HVA、PAL 用本机游戏数据抽样验证，SHP 与 TMP 通过合成用例。[资产来源与验证范围](../crates/engine-assets/NOTICE.md)
- [x] 冻结十原语的字段、状态所有权和读写约定，明确真实地图、移动和表现快照的 M1 交接面。[原语接口规范](primitive-contracts.md)
- [x] 通过 `ArchiveSource` 从目录和 `.mix` 读取资源，验证大小写、资源缺失、读取上限和损坏条目。`.vpak` 后端在 M6 接入。[合成测试](../crates/engine-assets/tests/archive_source.rs)
- [x] 工作区统一声明 `GPL-3.0-only`，保留解码器上游来源与许可。依赖门禁允许 `engine-map` 和 `engine-client` 在实际接入时单向依赖 `engine-assets`。[当前资产边界](architecture.md#当前-cargo-依赖) · [许可证](../LICENSE)

## M1 真实地图、移动与表现快照

- [x] 实现代际实体句柄、SoA 热数据、分页标签位集、稀疏计数器和按实体清理的反向索引。运行时支持实体与阵营级标签和计数器。[仿真存储](../crates/engine-sim/src/storage.rs)
- [x] 实现 Q32.32 检查算术、固定帧命令提交、内存离线回放和逐帧 `state_hash`。合成场景已有 Windows 与 Linux 共用的 1,000 帧回放基准。[定点数](../crates/engine-math/src/lib.rs) · [回放回归](../crates/engine-net/tests/replay.rs)
- [x] 接入 Ally、Side、Global 标签和 Ally、Global 计数器，验证联盟变更、类型化作用域以及无来源的全局事件。仿真入口执行 32 玩家槽和 20,000 活实体上限。[作用域与容量回归](../crates/engine-sim/tests/movement.rs)
- [x] 导入真实 `.map` 的地形高度与 GroundTrack 静态阻挡，建立 8×8 分块和四邻通行边。本机原版 Anytown 的最大连通分量可容纳 1,000 个实体。[地图来源与验证](../crates/engine-map/NOTICE.md)
- [x] 实现 GroundTrack 地面移动器、编队落点、动态占用和可排队、可循环的指令链。框选交互随客户端交付。[移动回归](../crates/engine-sim/tests/movement.rs)
- [x] 用 `RenderFramePacket` 连接仿真和 `wgpu` 客户端。窗口支持地形绘制、框选、移动和追加巡逻，独立无界面入口复用同一场景驱动。真实窗口手动验收单独记录。
- [x] 用真实 Anytown 执行 1,000 实体脚本场景并在新进程校验 1,000 帧。脚本运行有 864 个实体到达、472 个完成巡逻循环。Windows 和 Linux CI 共用合成地形的 1,000 帧基准，保留 M0 回归和输入变化的首个分歧帧检查。
- [x] 单 crate 增量验证低于 5 秒。Windows x64、16 逻辑核、Rust 1.99.0，预热后逐次触碰同一仿真文件并执行 `cargo test -p engine-sim --locked`，三次中位数为 1.532 秒。
- [x] 在原版 Anytown 上使用窗口客户端框选 1,000 个实体，第 1 帧提交移动，第 154 帧向同一组 1,000 个不同实体追加三个巡逻点。窗口结束时有 544 个实体到达、19 个完成巡逻回环。独立无界面进程逐帧校验录像前 1,000 帧，第 1,000 帧哈希为 `a4cbbc44cce16cd0`。原始录像因退出时多录一个无指令帧而共有 1,001 帧，完整录像也已通过逐帧校验。

## M2 事件、目标筛选与战斗

前置整改按 [AGENTS.md](../AGENTS.md) 执行并独立验收：

- [x] 静态地图和动态占用按有界格域直接索引。验证地图指纹、负坐标、稀疏空洞、移动预留及销毁释放。
- [x] A* 复用直接索引工作区。寻路按帧和句柄排队，每帧最多 32 个请求，每请求最多 100,000 次堆弹出。编队局部扩展每个目标最多检查 65,536 格。移动在单线程内按槽位顺序更新临时预留，最后提交位置与持久占用。独立移动意向和并行计算在 M5 验收。[移动实现](../crates/engine-sim/src/movement.rs)
- [x] 代码提交 `1c0a6cb` 在 Windows 与 Linux 各通过两种 500 帧规模场景，每帧 32 个阵营、20,000 个活实体，两平台哈希逐帧一致。常态场景完成 320 次实体替换，突发场景处理 16,000 个寻路请求。[规模验收](https://github.com/YuriPlanet/vera-atomic/actions/runs/46596213297)
- [x] 在 V9 战斗回放代码提交 `44711bc` 复跑同两种 Release 移动规模场景。Windows 与 Linux 的 500 帧逐帧一致，常态末帧为 `ee1a8d80ac6939b7`，突发末帧为 `ed90069dd859cc1e`。[V9 规模工作流](https://github.com/YuriPlanet/vera-atomic/actions/runs/46632356563)
- [x] 场景和快照装配移到可执行入口，`engine-net` 保留通用回放。调用方提供有序 `ArchiveSource`，默认 CI 验证不含窗口和 GPU 依赖的无界面入口，并新增 M2 500 帧回放。
- [x] 地形索引、拾取分块和静态顶点随地图创建，静态缓冲在窗口初始化时上传。相机与动态几何保留独立更新路径，测试覆盖原有遮挡、拾取与框选。
- [x] 在 Anytown 窗口验证缩放、拖动和框选。录像第 1 帧移动，第 143 帧向同一组 1,000 个实体追加三个巡逻点。地形构建、上传各一次，独立无界面进程校验全部 500 帧，末帧哈希为 `ab273dca8e8161e4`。
- [x] `EntityStore` 统一实体生命周期和反向索引。移动队列与路径按实际接单分配，作用域标签使用稀疏位集，仿真门禁禁止 `BTreeSet`。外部 `EntityId` 独立分配，回放从 V3 起维护单一命令编码。原始 Anytown V1 与 V2 录像可用历史提交 `93b0f5d` 及相同地图和规则校验。
- [x] 生成与计数变更按事件和实体模板分桶。计数变化绑定被修改的作用域。每桶基于同一事件前态求值，校验通过后批量提交并广度优先处理派生事件。深度上限为 16，每根与每帧派生预算分别为 256 和 4,096。超限记录诊断并舍弃整桶写集，下一帧重置帧预算。[事件回归](../crates/engine-sim/tests/simulation.rs)
- [x] 到期帧调度运行一次性信号、带条件的重排，以及实体和全局周期。验收同帧刷新、同一目标的同批前态、销毁与代际复用，以及计时器状态哈希。[计时器回归](../crates/engine-sim/tests/events.rs)
- [x] 运行具名条件并限制展开步数。到期计时器支持 `Reset`、`Cancel`、`AddDuration` 和 `TriggeredTimes`。复验同桶合并、延期、取消和代际复用。回放升至 V4。[运行回归](../crates/engine-sim/tests/events.rs)
- [x] 在 500 帧战斗验收入口将事件诊断映射到 INI 源位置，并用超预算规则验证定位。校验受击先于到期恢复，第 200 帧改动首次在第 200 帧分歧。[战斗回放](tile-effects.md#500-帧战斗录像)
- [ ] 提供开发态无头规则因果追踪，定位规则阻塞和失效原因。关闭时零分配，不影响状态哈希。
- [x] 自动武器按空间分块查候选，匹配阵营关系、标签、距离与具名条件。槽位按配置顺序选择，目标按距离和句柄裁决，射击与伤害共用 `Armor`/`Verses` 查表。已验收瞬时命中、冷却及索敌预算。[自动武器](automatic-weapons.md)
- [x] 事件和自动武器复用具名 `Op` 叶效果与多级引用，保留原事件角色；纯 INI 用例覆盖同桶、伤害钩子、定时恢复和引用工作预算。[具名效果叶检视](adr-named-effect-leaves.md)
- [x] 事件支持同帧 `Sequence` 串联提交。阶段派生的事件和伤害结算完成后，再以新前态执行下一阶段。纯 INI 验收覆盖事件改名、预算熔断和代际失效。[串联效果契约](effect-sequences.md)
- [x] 自动武器、方形溅射和精确地格共用空间索引。普通无生命值弹体跳过索敌索引，地面查询使用提交后的实际位置。通用 INI 区域操作、多格和空中接触各有后续验收。[空间查询契约](adr-search-filter-cooldown.md)
- [x] 实体持有绝对世界高度 `z`、`Layer` 和预留的 `surface_id=0`。地面按实际所在格对齐，五种飞行轨迹按发射与瞄准高程推进。空间索引读取实体姿态，客户端按同一高度绘制和选择。[弹道契约](projectile-flight.md) · [表现数据契约](primitive-contracts.md)
- [x] 录像 V13 的 500 帧战斗回放在 Windows 与 Linux 录制并校验，第 200 帧输入差分通过。两平台另各跑 32 玩家、20,000 活实体的常态和突发移动场景，各 500 帧哈希逐帧一致。规模场景覆盖移动、寻路和实体生命周期。[世界高度 PR](https://github.com/YuriPlanet/vera-atomic/pull/24) · [V13 规模工作流](https://github.com/YuriPlanet/vera-atomic/actions/runs/46650841231)
- [x] 隔离同帧 `Sequence` 的事件根，保留普通命中的帧阶段和入队顺序。即时直击与溅射共享命中预算，耗尽时整次取消且保留冷却状态。仿真与表现共用每级 13/32 格的高度标尺，规则编码 V9、状态哈希 V16、录像 V14。[事件根回归](effect-sequences.md) · [武器预算](automatic-weapons.md) · [V14 战斗回放](tile-effects.md#500-帧战斗录像)
- [ ] 执行保留事件角色的跨帧延迟续体，并验收固定帧连发。
- [x] 纯 INI 合成用例覆盖固定时间弧线、限转追踪、垂直下降与先升后巡航、散布复现、到达和生命周期清理、有限半径范围伤害及事件和查询预算；黄金用例 1 通过运行时选炮、发射与命中测试。[飞行契约](projectile-flight.md)
- [ ] 接入抑制者、指引者、承接 `MovementZone` 的地形表面检查，并验收 `Neutral` 关系与还击许可。
- [x] 实现基础伤害管线，从火力倍率、`Armor`/`Verses` 和受伤倍率进入拦截、致死拦截、生命结算、受击后事件和死亡事件。用黄金例 3 验证护盾溢出与同帧受击优先，验证 `PreventDeath` 和死亡后槽位复用。[伤害回归](../crates/engine-sim/tests/damage.rs)
- [ ] 将 `spatial.rs` 按交互类别拆分为独立稀疏分桶（战斗实体 / 带 `Interceptable` 等标签的抛射体 / 资源，不可交互实体不入战斗索敌索引），并偿清[搜索筛选 ADR](adr-search-filter-cooldown.md) 临时债务（以通用 `SearchArea` INI + `PresetCompat` 替代临时 `WeaponSlot.Range` 别名，泛化效果执行器以支持任意效果节点链）；补全 `SearchArea` 2D/3D、`SortMode` 与预留 `RequireVisibleToCaster`。
- [ ] 实现并验收完整同步可改写伤害管线。基础伤害 → 火力倍率 → `OnPreArmorDamage` 同步改写拦截（如护盾自身护甲/`Verses`、单次上限与穿透溢出控制）→ 本体 `Armor`/`Verses` → `OnPreTakeDamage` 同步改写拦截（本体减伤/反弹/转能）→ `OnPreFatalDamage` 与 `PreventDeath` → 扣血 → `OnPostTakeDamage` 处理解除隐形、反击和复仇 → `OnDeath`，接入有界定点 `ValueExpr` 与 `CasterHouse`/`CasterTemplate` 死后归属兜底快照。
- [x] 实现按来源存储、叠加与撤销数值修饰器。战斗和移动已读取火力、受伤、移速、攻速和射程倍率，回归覆盖运行结果与状态哈希。
- [x] 通过 INI 地格信号运行伤害区、医疗区和检查点。验证地格刷新、持续期、占用者换入换出、免疫标签和作用域来源，统一进入 500 帧战斗录像。[地格信号](tile-effects.md)
- [ ] 接入声明式 `Status`（聚合 `ModifierStack`、周期计时、`DamageResponse` 与 `DisableValidator`/`RemoveValidator`）、沿 `(Caster, Source, Target)` 透传的可嵌套效果链（`SearchArea`/`Set`/叶效果器），以及隐形、反隐、免疫、控制状态与正交微调开关等行为。
- [ ] 在数据定义的武器槽、条件选炮和抛射体基础上接入独立导引者（A 射 B 导）、`BurstDelay`、负伤害医疗和清除寄生。按原版机制验收即时命中、抛物线及距离缩放 `BallisticScatter`、`ROT` 追踪、垂直炸弹和 `CellSpread`/`PercentAtMax`。长尾玩法留待扩展，包括 `V3 子机巡航抬升`、`IsGattling`、`Airburst`/`Splits`。
- [ ] 按原版机制资料建立武器和技能运行用例。用纯 INI 运行黄金用例 1 和 3 及导弹拦截场景，验收条件双武器、炮弹、护盾自身护甲与改写拦截、恢复与受击顺序、导弹拦截底层原子组合与 `PresetCompat`（如 `Interceptor.Range` 映射到 `SearchArea.Radius`，按需扩展 `Preset` 参数类型 `Fixed`/`Bool`/`List`）等价运行、稀疏瓦片辐射，以及事件链和全帧预算熔断。
- [x] 接入 CnCNet L1 本地 Scout 场景。以官方 CnCNet YR 9.4.2 和 Steam 版原版资产启动 Anytown。窗口人工确认，独立无界面进程复查同一份启动文件和地图。[L1 实测](cncnet-l1.md#官方客户端实测)
- [ ] 继续接入本地遭遇战规则和战役启动配置。原版战役触发器与启动配置分别验收。

## M3 技能、容器挂点、生产与数据链

- [ ] 实现统一技能状态机，覆盖充能、施放、引导、冷却、取消、多段选点和三种付费模式。接入按位置参数调用的效果组合。
- [ ] 分离实现两个正交稀疏组件 `Container`（离散槽位/离图进出）与 `Attachment`（在图空间挂点，支持随 `heading` 旋转的局部三维偏移 `(local_x, local_y, local_z)` 挂载独立炮台、可毁部件与甲板起降点），通过 `OnEnterContainer`、`OnExitContainer` 和 `DataLink` 组合覆盖运兵、驻军、IFV 换炮塔、子机、停机位、奴隶池、寄生、建筑插件与替身。
- [ ] 实现 `TransformEntity(Inherit=...)`，验收按配置继承血量比例、经验、计数器、标签、归属和挂载态。
- [ ] 接入控制效果 `ForceMission`、`ClearTarget`、`TransferOwner`/`RecordOwner`/`RestoreOwner`、`SetLocomotorOverride` 与 `SetControlFlags`。死亡拦截随 M2 的 `PreventDeath` 验收。
- [ ] 实现通用工厂队列、出厂事件与建筑蓝图（含静态建筑多格占地、海陆混合占地、`Bib`、最近边缘测距及局部 `Crusher`/`Crushable` 碾压与出厂让路）。父子数据链使用代际句柄，按 `OnSourceLost` 显式配置的 `Keep`、`Detach` 或 `Transfer` 处理失联。
- [ ] 完成首个生产奖励玩法。普通订单成功入队时扣费。雷达在场时按阵营累计真实出厂的动员兵，每满 10 个原子扣除一个门槛，并由一座有容量的重工免费排产一辆犀牛。同帧进度全计、跨门槛留余量，多座雷达和重工在场也只发一份。保留雷达离场前的进度及工厂不可用时的待发额度，在条件恢复时补发。工厂销毁时取消已入队但未出厂的订单。[玩法里程碑](../README.md#首个玩法里程碑)
- [ ] 用纯 INI 运行黄金用例 2、4、5、6，验收矿车经济、超时空两段释放、工厂数据链与实际出厂的奖励单位。

## M4a 最小可玩垂直切片

- [ ] 使用硬件深度缓冲提交静态地形和不透明实体批次，保持地形遮挡、透明覆盖层绘制和拾取行为，接通单位/建筑核心 SHP/VXL/TMP 动画、朝向帧与 `FireFLH`/弹道渲染。在 M5 验收 20,000 个实体同屏的绘制调用数与渲染耗时。
- [ ] 实现 `UiBindingPacket` 与最小声明式界面，连接生命、护盾、经济与技能充能，打通最小侧边栏建造队列、面板切换、科技树显隐与动态按钮授予/回收。
- [ ] 接入核心标准 RTS 操控集（攻移/停/警戒/强攻/强移/部署/变卖/维修/集结点），用 1 张零售地图 × 2 阵营 × 少量核心单位与建筑纯 INI 打通从开基地到消灭对手的一局完整对局。

## M4b 完整遭遇战、生态工具与扩展表现

- [ ] 接入开发态客户端因果检查面板与沙盒规则热重载（关闭时零开销、不影响 `state_hash`）。
- [ ] 补齐完整声明式视觉层（步兵 `Sequence`/`InfDeath`、炮管后坐、粒子、`Smudge`），接入声明式音频/EVA 并发与冷却节流，以及 `.csf` 与 UTF-8 INI 字符串表。
- [ ] 实现遭遇战 AI（`AIBasePlanningSide`、`TaskForce`/`TeamType` + `AIScript`、`AITrigger`），并支持 `Tiberium` 生长扩散、可破坏 `Wall` 与 `[ElevationModel]` 高地伤害和射程修正。
- [ ] 交付原版 RA2/YR 遭遇战预设包，用纯 INI 跑通一局带 AI 对手的经典原版遭遇战（开基地 → 电力与科技树显隐 → 建兵营/重工/矿场 → 采矿与双经济 → 放超武 → 拆光对手获胜）。
- [ ] Extended（长尾不阻断主线）：`Paintball` 染色、点光源、`VoxelAnim` 碎片、`Crate`/`Powerups` 工具箱、可燃 `Terrain` 树木。

## M5 多核、锁步联机与规模验收

- [x] 建立 20,000 实体的稀疏状态回归，覆盖实际挂载数据的存储与哈希一致性。[规模回归](../crates/engine-sim/src/tests.rs)
- [ ] 在 M1／M5 规模测试中量化实体标签的堆分配。若模板默认标签的逐实体复制成为热点，从模板共享默认标签，并用紧凑存储表达实体级增删，复验槽位复用和状态哈希。
- [ ] 保留 YR 格网寻路手感（不做流场替代寻路），先以 2 万实体混战火焰图定热点，仅将实证高耗的只读阶段（如只读寻路、只读 `SearchArea` 索敌意向、表现快照打包）并行化，各阶段产出局部结果再按确定顺序仲裁提交。
- [ ] 实现每格 32 位玩家迷雾（建筑残影记忆留在客户端表现层，不进仿真）、通用稀疏 `SurfaceId(u16)` 表面图（`surface_id == 0` 保留扁平快速路径，兼容单层桥与 V2 多层立交桥），以及接入既有格网 A* 的 `1 B/格` 静态 `Clearance` 净空图（保留 YR 格网占位手感，支持巨舰走宽航道，不引入连续物理软排斥），并验证跨表面与宽航道可达性。
- [ ] 实现锁步命令流、规则摘要握手、规范态确定性快照序列化（存档/读档、录像快进、断线重连且与连续运行 `state_hash` 一致）、断线检测和 CnCNet L2。UDP 与 Tunnel 适配由 `engine-net` 负责，连接使用本引擎的两端。
- [ ] 在 32 玩家槽、20,000 个同时存活实体的混合场景测量仿真与渲染。1 线程、8 线程与跨平台 1,200 帧哈希须一致，同引擎双端须通过 CnCNet Tunnel 完成联机验证。目标为仿真帧平均耗时小于 15 ms、客户端渲染小于 4 ms。验收记录硬件与运行配置。

## M6 模组分发与 V2

- [ ] 提供原版、Ares、Phobos 的 INI 迁移工具，输出尚未覆盖的规则差异。
- [ ] 实现去符号 `.vrules` 的文件导出与加载，以及 `.vpak` 打包与 `ArchiveSource` 后端。支持署名、文件完整性校验、可选签名和离线 `.fingerprints` 内容比对。
- [ ] 交付 Mod 管理器与可视化预设模板，支持轻量重命名、引用补正和 INI 导出。
- [ ] 在 V2 实现自由角点高度网格、立体多层桥梁寻路和原版战役触发器迁移。评估可选的隔离扩展机制，保留纯 INI 创作路径。
