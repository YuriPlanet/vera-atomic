# 原语契约、数值编码与内部运行机制

本文面向引擎开发者，汇总十类原子原语的所有权、帧内阶段顺序、空间索引 ADR 契约、Q32.32 数值编码演化及数据交接面。面向对象 INI 写法见 [INI 说明书](../manual/01-quickstart.md)。

字段权威定义见 [compile.rs](../../crates/engine-schema/src/rule_compiler/compile.rs)、[typed.rs](../../crates/engine-schema/src/rule_compiler/typed.rs)、[ops.rs](../../crates/engine-schema/src/rule_compiler/ops.rs) 与 [engine-schema 公共类型](../../crates/engine-schema/src/lib.rs)。

---

## 1. 编译、初始化门控与帧内阶段

- **编译边界**：`compile_ini` 与 `compile_layers` 共用同一编译流程，产出不可变强类型 `Rules` 与独立 `Symbols`。同类别按名称分配 ID；实体模板同名标签始终注册并检查显式 `[Tag:X]` 冲突；同步组合条件/效果通过静态环检查列出完整构环成员。
- **预设展开**：`@Preset` / `PresetCompat` 可按声明的宿主类型用于实体、技能、效果与移动器等节；实体继续支持原有预设写法。跨层覆盖、宿主检查及展开后环检查的静态回归见 [preset_cross_section.rs](../../crates/engine-schema/tests/preset_cross_section.rs)。
- **初始化门控**：`Sim::try_new` 与有地图入口通过 `RuntimeUnsupported::{Entity, Event, Counter, Status}` 报告运行器不支持的编译定义，可通过 `Symbols` 定位源文件与行号。
- **帧内阶段顺序（`Sim::step`）**：
  1. 提交外部输入命令（`Move`/`Patrol` 按发令 House 校验），复核本帧到期 `Status` 验证器；
  2. 按顺序处理命令事件根及其广度优先派生队列，`Sequence` 阶段等待本阶段含派生命中在内的全部结算；新挂载状态在桶提交后激活/验证；
  3. 推进地面移动（每帧最多冻结 32 个路径请求，只读并行后按槽序仲裁）、向量实体（`Body`）、挂点随动、`TileEffect` 脉冲与 `TileResource` 再生、向量弹体（`Projectile`）及待结算命中；
  4. 按只读前态评估自动武器并提交开火，随后依次派发普通到期计时器、状态周期脉冲与各自分支产生的命中与死亡；
  5. 帧末检测 `OnHouseTagLost`，按规范顺序计算 `state_hash`。

---

## 2. 空间索引、`Sequence` 与具名叶决策契约

- **分块空间索引**：[spatial.rs](../../crates/engine-sim/src/world/spatial.rs) 按 8×8 格分块维护生命分链、空中分链及按 `IndexTag` 分桶的稀疏标签分链（例如 `Interceptable` 导弹点防御仅遍历该标签分桶，跳过普通实体）。坐标在整数格边界向负无穷取整归入正方向下一格。
- **三锚点角色透传**：具名叶效果、`Eff_SearchArea` 与 `Sequence` 阶段均保留 `(Caster/Self, Source, Target)` 三锚点上下文，按实体代际句柄校验有效性。
- **确定性预算上界**：
  - 派生事件深度 ≤ **16**、每根派生 ≤ **256**、每帧派生 ≤ **4,096**、全帧效果工作预算 **65,536**、具名效果路径 ≤ **4,096**；
  - 碰撞扫掠全帧共用 **65,536** 预算；自动武器的选靶和提交复验各有全帧 **65,536**、每射手 **2,048** 的独立工作预算。遥测 `weapon_budget_units` 是两阶段工作总量，`weapon_recheck_units` 是其中提交复验的分量；拓扑与归属预检共用 **65,536**（每桶最多 **4,096**）；数据链转接/条件重算 **65,536**；采集循环 **16,384**；地格效果每帧处理 ≤ **4,096** 节点（最多保留 **65,536** 个格-类型组合，单帧申请 ≤ **16,384**）。超限只丢弃违例桶或顺延待办，记录类型化诊断。

---

## 3. 十类原语所有权与状态边界

| 原语 | `Rules` 静态归属 | `engine-sim` 运行归属 | 关键不变量 |
| :--- | :--- | :--- | :--- |
| 1. 统一实体 | `EntityDef` / `TemplateId` | `EntityStore` 代际槽位与世界姿态 | 上限 **32 玩家 / 20,000 活实体**，外部仅暴露不透明 `EntityId` |
| 2. 稀疏组件 | 实体的实际配置字段 | 按需挂载的稀疏表与位集 | 禁用 `HashMap`/`HashSet`/`BTreeMap`/`BTreeSet`、浮点与墙钟 |
| 3. 作用域标签 | `TagId` 与默认标签表 | 5 级分页位集（Entity/House/Ally/Side/Global） | 同桶同时增删以**清除优先** |
| 4. 作用域计数器 | `CounterDef`（4 级作用域与范围） | 稀疏/作用域计数器表 | 同桶增量先**合并后限幅**，仅实变时派发事件 |
| 5. 条件验证器 | `ConditionDef` / 数值表达式字节码 | 无状态只读求值 + 有界工作计费 | 单条件展开及表达式指令 ≤ 4,096（`ValueExpr` 深度 16、指令 64） |
| 6. 目标筛选器 | `FilterDef` / `SearchAreaDef` | 基于分块空间索引的无指针筛选 | 同一候选池可按多种 `SortMode` 截取前 `MaxTargets` |
| 7. 事件与状态 | `EventDef` / `EffectDef` / `StatusDef` / `TileEffectDef` | `EventBus`、BFS 队列、到期堆与三阶段伤害钩子 | 同桶共享前态，`OnPostDealDamage` 读取实损，延迟信号锁定 `CasterHouse` |
| 8. 技能与生产 | `AbilityDef` / `CastStepDef` / `QueueManagerDef` / `DataLinkDef` | 统一 `OperationStore` 账本与充能时钟 | 实体通过有序 `Abilities` 列表挂载；生产为技能真子集；取消/销毁/易主统一退款原账户 |
| 9. 移动与导航 | `LocomotorDef` / `PathfindingDef` / `SurfaceSpanDef` / `SurfaceLinkDef` | 地面 8×8 局部块、表面图、`NavClearance`、`VectorMotion`、`VectorBody` | 并行只读寻路（4 worker + 槽序仲裁），绝不写全局标志位 |
| 10. UI 与表现协议 | `UiBindingDef` / `UiSlotDef` / `UiButtonDef` | 只读 `RenderFramePacket` 与 `UiBindingPacket` 导出，颜色与布局归客户端配置 | 观察开关严格零哈希差异；`z` 按每地形级 **13/32 世界格**统一换算 |

---

### 可选格网视野

视野打开时，每格保存两个 `u32` 掩码和每 House 一个 `u16` 引用计数。地图上限为 512×512，在 32 个 House 时，这三组数组共占 18 MiB。视野来源的出生、死亡、跨格位置、归属和在图状态变更增量更新计数。实际观测通过本方或当前盟友掩码求交集。关闭迷雾时跳过视野缓冲区、圆盘更新和到期调度。

正时长揭幕进入到期调度，最多保留 32,768 条限时来源。每条按圆盘外接方形预留回收工作，所有未到期来源合计上限 262,144 个格位。计数或工作预算超限时，按现有事件桶事务整体拒绝写入。到期从确认的逻辑帧开始回收。录像逐帧哈希覆盖视野和限时来源的规范顺序。

## 4. 数值编码格式历史（Rules V46）

`rules.to_bytes()` 输出小端序二进制规则表。V46 魔数头为 `56 41 00 2e`，可选字段使用单字节存在标记，枚举写入显式判别值。

- **V12–V20**：同步伤害来源、治疗、弹头溅射形状、表达式输入、`Order`、`CastStep`/重定位、`DataLink`（含 `Keep`/`Detach`/`Transfer`）与 `QueueManager`。
- **V21–V27**：蓝图目标格、胜负与标签消失、瓦片资源、高地倍率、连射、`RouteCycle`、立体飞行与 `Cone`/`Line`、自动能力及地面转弯/余量。
- **V28–V32**：`Active`/`Auto` 触发组合、`AutoSearchArea`、非排他占格、`CellQuery`/`CellPlacement`、`Pathfinding`/上下坡及 `SubCellSlots`。
- **V33–V35**：步长权重、目标格与角点策略、`PathDelay`、`SurfaceSpan`/`SurfaceLink`/`NavClearance`/`Footprint.Surfaces`、`Eff_SetSurfaceSpan`、4×4 威胁系数、`PassageRules`、`OutsidePlayableTag`、`FollowingTrailMultiplier` 与 `CorridorRetry`（启用新增可选字段外的默认配置与 V34 指纹语义兼容）。完整历代版本日志见[版本与验收归档](../archive/release-history.md)。
- **V36**：加入 `[FogOfWar]`、每模板 `Vision.Radius` 和带地格选择器的揭幕／重盖效果。State Hash 与 Replay 同批升至 V47。迷雾启用时，规范哈希覆盖逐格视野和限时来源。观察方截图、纹理和残影属于客户端表现数据。
- **V37**：V1-1A 收缩 `Warhead` 溅射几何并清理碾压、表现字段、运动别名和旧配置入口；State Hash 与 Replay 同批升至 V48。
- **V38**：武器索敌、选择条件与连发配置归入 `Ability`，实体只保留有序 `Abilities` 挂载；State Hash 与 Replay 同批升至 V49。跨平台规模与性能结果见[版本与验收归档](../archive/release-history.md)。
- **V39**：增加地面寻路几何、编队策略与驾驶参数。State Hash V50 加入定点曲线进度、速度比例与近距离让路状态，Replay 升至 V50。[S3-0 归档](../archive/release-history.md#四s3-0-寻路与驾驶专题历史记录pr-107111)
- **V40**：增加地面移动器的定点 `CornerArcRadius`（S3-0b/c），S3-0d 沿用 Rules V40 对准实际位移目标并升至 State Hash / Replay V53。[S3-0 归档](../archive/release-history.md#四s3-0-寻路与驾驶专题历史记录pr-107111)
- **V41**：更新地面速度刻度、路径成本缺省值、换手和坡面采样语义（S3-0e/f），State Hash 与 Replay 同步升至 V54，并使用 VAMAP V2 持久化坡码。[S3-0 归档](../archive/release-history.md#四s3-0-寻路与驾驶专题历史记录pr-107111)
- **V42** 将向量寿命和触地策略编码为显式规则字段，并统一移动器速度刻度。State Hash 与 Replay 升至 V55，`.vrules` 容器升至 V2，VAMAP 维持 V2。 [移动器配置](../manual/03-movement-and-map.md)
- **V43** 为 `Eff_TransformEntity` 编码两个有符号格坐标偏移。变形在同一租约事务中检查偏移后的地形与足迹。State Hash 与 Replay 升至 V56。`.vrules` 容器和 VAMAP 均保持 V2。 [变形配置](../manual/02-entities-and-world.md)
- **V44** 为 `SearchClosure` 增加显式枚举值 `ExpandOnce`，并更新地面移动语义。State Hash 与 Replay 升至 V57；`.vrules` 容器和 VAMAP 保持 V2。 [寻路配置](../manual/03-movement-and-map.md)
- **V45** 为抛射体移动器编码定点 `LaunchOffset`，并允许以距离和重力反解弹道。State Hash 与 Replay 升至 V58，`.vrules` 容器和 VAMAP 保持 V2。 [弹道配置](../manual/03-movement-and-map.md#完整向量运动字段表)
- **V46** 统一实体子格、布尔蓝图、队列并发、计费和初向，移除三项搜索内部参数。状态与录像 V59，规则包 V3，VAMAP V2。
- **M6-3a** 保持 Rules V46、规则包 V3 和 VAMAP V2。工位与施法会话统一按操作阶段推进，State Hash / Replay 更新为 V60，见[验收范围](../roadmap.md#m6-3a)。
