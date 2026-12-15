# KratosPP 能力对照与后期演进备忘

> **文档性质**：本文为**后期规划与演进备忘**（非当前已实现规格），记录 VERA Atomic 与上游 `ra2diy/KratosPP` 的系统性对照结论、正交拆解边界及后期分批落地建议。
>
> **对照基线**：
> - **VERA Atomic**：当前 `main` 主干（`dd6bd1cb`，已合入 PR #121 / M6-3），格式版本 **Rules V46 / State Hash V59 / Replay V59 / `.vrules` V3 / `VAMAP` V2**。已完成 `M5-P`、`M6-3`（三大支柱去重、编译期 `Calc(...)`、`PresetCompat` 命名空间隔离与单一 `QueueManager.Concurrency`）及 `M6-6`/`M6-7`（地表/战斗特效、战术光标、军衔/矿货/集结线、多曲目 BGM/声像/阵营 EVA）交付，并锁定**路线 A**（外部独立 Modder 编译前端 + `yr-core` 基础真预设库）。涉及核心路径：[typed.rs](../../crates/engine-schema/src/rule_compiler/typed.rs)、[status.rs](../../crates/engine-sim/src/combat/status.rs)、[contact.rs](../../crates/engine-sim/src/motion/movement/contact.rs)、[arbitration.rs](../../crates/engine-sim/src/events/events/writes/arbitration.rs)、[effects.rs](../../crates/engine-client/src/visuals/config/effects.rs)、[extended.rs](../../crates/engine-client/src/visuals/config/extended.rs)、[state_tint.rs](../../crates/engine-client/src/visuals/config/state_tint.rs)、[gauges.rs](../../crates/engine-client/src/window/visuals/gauges.rs)、[ui_canvas/model.rs](../../crates/engine-client/src/ui_canvas/model.rs) 与 [selection.rs](../../crates/engine-client/src/window/controls/selection.rs)。
> - **KratosPP**：上游 `ra2diy/KratosPP` `main`（`38e0726`，2026-12-07，基于 `v0.2.4` 并已合并 PR #48 `CountTrigger.TriggerNumTimes`、PR #50 `Copy`/`Trace`、PR #52 `DamageControl`、PR #53 `Broadcast` 关系过滤、PR #54 `AttachToOwnerOnExplode`、PR #55–#56 `Vector`、PR #57 `Springy`、PR #58 碾压等级系统及提交 `7e80372` `GiftBox` 重构）以及活跃开放切片 **PR #62 `[Open]`**（2026-12-12，`Skill UI: clean port onto current upstream`，取代已关闭的 PR #59/#60/#61）。
>
> **证据边界声明**：本文仅汇总架构对照结果与后期候选需求，尚未对文中候选条目实施任何源码改动或功能验收；后续各项落地时须严格遵循 [工程约束合同](../../AGENTS.md)，区分**静态编译**、**无头确定性回放**与**窗口手感 / 性能实测**三类证据边界。

相关现行规格参考：[总规格书](../atomic-engine-spec.md) · [状态与预设](../manual/04-combat-and-status.md) · [移动与弹道](../manual/03-movement-and-map.md) · [泛技能](../manual/05-abilities-and-econ.md) · [UI 与表现](../manual/06-visuals-audio-ui.md) · [@Preset 手册](../manual/07-presets-cookbook.md)

---

## 一、VERA Atomic 已在底盘上领先与已覆盖的能力

### 1.1 底盘结构优势

相比依赖原有二进制进程逆向 Hook 的 KratosPP，VERA Atomic 在三大统一支柱上已经具备天然代差：

1. **零二进制 Hook 历史包袱**：不存在旧碾压回调内执行致死伤害导致 `EIP=0` 崩溃（KratosPP PR #58 被迫禁用碾压致死伤害，导致 `realtime=no` 的死亡复仇无法触发）、补丁顺序冲突或局部内存劫持限制，伤害、碾压、抛射体与移动均可直接在确定性仿真主循环内正交组合。
2. **泛对象化与稀疏组件**：建筑、步兵、载具、战机、抛射体、围墙、可燃树木与工具箱统一走 `EntityHandle(slot, gen)` 与稀疏组件，20,000 实体 × 32 玩家已跑通双平台无头规模验收，详见[路线图](../roadmap.md)。
3. **完整泛技能生命周期与编译前端分工**：支持有地图/无地图多段选点、`Scope=House|Entity` 账本、单一 `Concurrency` 并发队列、充能冷却、暂停/取消退款与多会话并发操作，覆盖主动技能、武器槽位、生产队列与科技研发；同时已在 M6-3 落地编译期 Q32.32 定点 `Calc(...)`，并锁定**路线 A**，由独立编译前端面向 `yr-core` 基础真预设库转换规则，运行时保持零旧 INI 包袱。
4. **统一自由空间运动器**：飞行器与抛射体收拢进单一 `VectorBody` 与三维冲量原语 `Eff_ApplyImpulse`，在客户端已落地纯 INI 布局驱动的 `UiCanvas` 画布引擎。

### 1.2 KratosPP 已有原语即可直接覆盖的高频模块

下列 KratosPP 模块**无需向 `engine-sim` 新增业务代码**，已可由 VERA Atomic 现有原子原语直接组合实现；目前缺的仅是面向 Mod 作者的高层 `@Preset` 封装及部分迁移辅助：

| KratosPP 模块 | VERA Atomic 现有等价原语组合 |
| :--- | :--- |
| `GiftBox`（礼盒随机变形/开出单位） | `Eff_ChooseWeighted` + `Eff_TransformEntity` / `Eff_SpawnEntity`（提交 `7e80372` 新增的建筑放置偏移已支持 `Eff_TransformEntity(..., Offset=...)`，乘客继承仍待补充声明式迁移选项） |
| `Vampire`（按实际伤害百分比吸血） | `OnPostDealDamage` 读取 `DamageContext.Final` + `Eff_Heal`（已有 `LifeSteal` 预设） |
| `Revenge`（死亡复仇武器/效果） | `OnDeath` + `Eff_SearchArea` / `Eff_DealDamage` / `Eff_EnqueueAbility` |
| `Pump`（气泵击飞/抛飞） | `Eff_ApplyImpulse`（支持三维向量、径向冲量与临时切换自由空间运动器） |
| `BroadcastAE` / `Interceptor` / `AutoWeapon` | `Status.Period` / `Pulse` + `Eff_SearchArea`（配合 `IndexTag` 交互标签分桶，已有 `PointDefense` 预设） |
| `Teleport`（传送） | `Eff_Relocate` |
| `Transform`（变形及血量比例继承） | `Eff_TransformEntity(..., Inherit=HealthRatio)` |
| 基础 `Paintball` / 多层状态染色与局内操控音频 | [extended.rs](../../crates/engine-client/src/visuals/config/extended.rs) 的 `Tint.Tag`、[state_tint.rs](../../crates/engine-client/src/visuals/config/state_tint.rs) 的可组合 `[StateTint:*]`（`M5-P4` 交付），以及 `M6-7a/b` 已交付的战术光标、军衔/矿货载荷格、集结线与声像/阵营 EVA |
| 基础护盾 / 闪避 / 锁血免死 | `OnPreTakeDamage` / `OnPreArmorDamage` / `OnPreFatalDamage` + `Order` + `Eff_SetDamage` + `Eff_PreventDeath` + `Cond_Chance` |

---

## 二、KratosPP 近期已合并特性与开放切片逐项对照

| KratosPP 条目 | KratosPP 设计要点 | VERA Atomic 源码现状 | 差距归属与正交落地思路 |
| :--- | :--- | :--- | :--- |
| **PR #62 `[Open]`**（2026-12-12，取代 #59/#60/#61）<br>完整技能系统、`CommandSet` UI 与 `AE: Skill` 效果器 | 完整配置体系涵盖 `UI.IsGlobal` 全局/本地多面板、`UI.FocusKey` 面板循环、`UI.Group`/`UI.Priority`/`UI.StackMode=Replace\|Add`/`UI.Combine`、`UI.Slot1..32` 候选降级与原生侧栏集成；技能侧支持费用/冷却/多层充能（`Charges`/`MaxCharges`）、多阶段施法、范围/落点预览、接续链与施法队列、自动施法、`Skill.Type=Production\|Factory`（`SpawnCell`/`ExitFLH`/`MoveTime`）；新增 **`AE: Skill` 效果器**（按 `SET`/`ADD`/`SUB` 改写冷却与充能、动态授予/移除技能与面板、打断引导、强制施法），附 `AmmoTrigger`/`Ammo` 存档与 `GiftBox` 修复 | 逻辑主干（多步选点、单一 `Concurrency` 生产/研发、充能退款）已统一。**客户端缺口**：[selection.rs](../../crates/engine-client/src/window/controls/selection.rs) 缺混编选集 `Tab` 切子组；[ui_canvas/model.rs](../../crates/engine-client/src/ui_canvas/model.rs) 缺全局/本地多面板循环键、`PushPanel`/`PopPanel` 导航栈、槽位候选合并、施法预览、数量角标与 Tooltip。**仿真缺口**：尚无运行时通过效果/状态动态授予或撤销技能、改写冷却/充能、打断引导与自动施法开关 | **双轨补齐**：先在 `engine-client` **零升版**补齐 `Tab` 切子组、多面板循环与导航栈、槽位合并、施法预览、角标与 Tooltip；仿真侧在二期按需补齐动态授技/撤技、改写冷却与充能及打断引导原语 |
| **PR #58 `[Merged]`**（`38e0726`，2026-12-07）<br>碾压等级系统、`Overlay` 级门槛与可选碾压伤害 | 已合并至上游主干；严格大于 `CrushLevel > CrushableLevel`（含老兵/精英/部署变体）+ `Status.CrushLevel`/`CrushableLevel` 动态加减；新增 `Overlay` 级 `CrushableLevel`（如 `[GAWALL]`）与 `WallCrushableLevel`；新增可选 `CrushDealsDamage=yes` / `CrushKillWarhead=`（受 `CrushCell` 限制仅非致死伤害） | 当前用标签、`PassageRules` 与 [contact.rs](../../crates/engine-sim/src/motion/movement/contact.rs) 组合接触与效果（且围墙已泛对象化为统一实体，可直接造成真实致死伤害）；但 `PassageRules`/`Filter` 尚无基于动态计数器/可修饰属性的数值比较条件 | 后续以通用数值比较条件补齐 `PassageRules`/`Filter` 的动态等级比较能力，不预设专用碾压等级硬编码字段 |
| **PR #57 `[Merged]`**（`cefadfa`，2026-12-07）<br>`Springy` 渲染缩放、2D 剪切与振幅渐变 | 已合并至上游主干并大幅扩展：除 VXL/SHP/依附动画正弦宽高缩放（`STATIC`/`WAVE` + `TransitionFrames` 渐入 + `AnimPivot=ANIM\|OWNER` + `AffectWho=MASTER\|STAND\|ALL`）外，新增 **2D 剪切推拉（`ShearX`/`ShearY`，`PX`/`PERCENT`，绕地面线枢轴，主体/炮塔/炮管/动画共用斜率）**、**振幅渐变（`Increment`/`ShearIncrement`/`IncreaseRate`）**与 **VXL/SHP 影子同步缩放**（建筑本体受原版缓存图层限制） | `M5-P3/P4` 与 `M6-6b` 已补齐独立 SHP 动画、`Debris.Scale`、多层 `[StateTint:*]`、`Flash.*` 与 `Trail.*`，尚无周期性缩放/剪切变形通道 | **纯客户端补齐（零升版）**：在 Atomic 的 GPU 实例化渲染管线中补充数据驱动的 `Scale`/`Shear` 波形与振幅渐变变换，本体与影子矩阵天然同步，无 256×256 临时表面或 RLE 重编码限制 |
| **Commit `7e80372` `[Merged]`**（2026-12-06）<br>`GiftBox` 建筑放置重构与乘客继承 | 引入 `PlacementManager` 处理大占地建筑（面积 > 2）与 MCV 对齐左上偏移、控制建造动画与静默清除占位建筑，并支持变形/开盒时的**乘客继承** | `Eff_TransformEntity` 已支持 `Offset=-1,-1` 占格事务偏移与 `Inherit=HealthRatio`，但容器乘客在变形时的声明式迁移尚未闭环 | **`engine-sim` + `engine-schema`**：在 `Eff_TransformEntity` 补充声明式乘客继承（如 `Inherit=Passengers`），并与 `Container`/`DataLink` 迁移语义对齐 |
| **PR #50 `[Merged]`**（2026-09-09）<br>`Copy` 与 `Trace` 状态复制/来源追溯族 | 读取宿主或来源身上按白/黑名单与 `Mark` 过滤的 AE 列表，执行批量复制、剪切（`Cut`）、按原来源反弹（`Return`）或追溯来源后追加 AE | [status.rs](../../crates/engine-sim/src/combat/status.rs) 尚未持久化记录每条激活 `Status` 的施放来源，也缺乏按标记遍历、复制与回写原语 | **`engine-sim` + `engine-schema`**：随 `Status` 叠层改造一并记录来源句柄，补充 `Eff_CopyStatuses` 与按来源追溯/回写原语 |
| **PR #52 `[Merged]`**（2026-10-11）<br>`DamageControl` 伤害控制管线 | 三阶段优先级管线：闪避 → 比较改写（支持负伤转治疗）/ 固定加减 → 免死锁 1 HP；带弹头黑白名单、穿透开关、同帧触发上限 | 已有三阶段同步伤害钩子、`Order`、`Eff_SetDamage`、`Eff_PreventDeath` 与 `Cond_Chance`；但 [arbitration.rs](../../crates/engine-sim/src/events/events/writes/arbitration.rs) 拒绝 `Eff_SetDamage < 0`，且条件缺乏对当前伤害 `Warhead`/穿透标签的直接判定与同帧限流原子 | **`engine-sim` 微调 + `@Preset`**：补齐伤害上下文 `Warhead`/标签条件、同帧限流及负伤害转治疗语义后，通过 `@Preset` 提供简洁的 `DamageControl` 声明式封装 |
| **PR #53 / #54 / #48 `[Merged]`**<br>`Broadcast` 关系过滤、`AttachToOwnerOnExplode` 与按计数循环 | `OnlyAffectMyBullet`/`OnlyAffectBulletShooter`/`OnlyAffectSpawnOwner` 精确归属过滤、弹体爆炸/消失时反向给发射者挂状态、`CountTrigger.TriggerNumTimes` 按计数执行 N 次 | 已有通用 `Filter`/`SearchArea` 与 `OnDeath`/`OnProjectileArrived` 事件；但精确发射者-弹体/母体-子机双向归属绑定及有界按计数循环执行尚缺标准原语表达 | **`engine-sim` + `engine-schema`**：在 `Filter`/`SearchArea` 补精确归属过滤、稳定抛射体销毁时对发射者（`Caster`/`Source`）回指，并评估有界计数循环原语 |
| **PR #55–#56 `[Merged]`**<br>`Vector` 运动器升级 | 通用矢量运动（盘旋、螺旋、基于宿主实时高度的动态圆周、钻地/地下标签） | 已具备统一 `VectorBody`、`CirclingRadius` 盘旋与 `Eff_ApplyImpulse`；但 `Attachment` 尚未扩展为带集结点同步的完整替身（`Stand`），`AreaLayer::Subterranean` 尚无对应钻地运动器 | **中长期扩展**：先补宿主局部跟随与子机集结同步，后随地下层级规划补齐潜地运动语义 |

---

## 三、后期需补齐的 6 大核心能力缺口

以下条目按职责归属分类；凡进入 `engine-sim` 的新原语，实施前均须按 [工程约束合同](../../AGENTS.md) 通过四步“元逻辑不可再分检视”。

1. **状态多层叠加、来源追溯与复制（`Status Stack` / `Copy` / `Trace`）**（`engine-sim` + `engine-schema` 需升版）
   - [status.rs](../../crates/engine-sim/src/combat/status.rs) 目前同一 `(Entity, StatusId)` 最多挂载 1 份，需补充 `MaxStacks`、叠层续期策略、只读层数表达式、来源句柄追踪与 `Eff_CopyStatuses`（满足毒素/破甲叠层、叠满引爆、镜像继承与按来源反制）。
2. **抛射体在线干预与发射者归属原语（`ECM` / `Bounce` / `BlackHole` / 精确过滤与销毁回指）**（`engine-sim` + `engine-schema` 需升版）
   - 在已有 `VectorBody` 与 `Eff_ApplyImpulse` 之上补充 `Eff_Retarget` / `Eff_ClearTarget`、地形碰撞弹性反弹系数、引力叠加边界、精确发射者-弹体/母体-子机归属过滤，以及抛射体销毁/爆炸时反向作用发射者能力。
3. **泛技能运行时操控与战斗控制原子**（`engine-sim` + `engine-schema` 需升版）
   - 补齐动态授予/撤销技能、改写冷却与充能、打断引导、`Eff_TransformEntity` 声明式乘客继承、通用动态数值比较（用于通行与 `CrushLevel`/`CrushableLevel`）、在 `Status` 对称于 `OverrideLocomotor` 增加 `DisableWeapons` 与 `OverrideWeapon`、在效果器补充 `Eff_ForceAttack` 与 `Eff_Scatter`，以及伤害阶段 `Warhead` 上下文条件、同帧限流与负伤转治疗语义。
4. **实体级操控 UX、技能面板与世界空间信息浮标**（`engine-client` **零规则升版**）
   - 混编选集 `Tab` 切子组、全局/本地多面板与循环键、单位上下文面板与导航栈（`PushPanel` / `PopPanel`）、槽位候选合并、主动技能施法范围/落点预览、技能 `xN` 角标与 Tooltip、基于 [gauges.rs](../../crates/engine-client/src/window/visuals/gauges.rs) 扩展头顶 `DisplayInfo`（倒计时/叠层数字/伤害飘字）。
5. **表现层视觉特效生产力**（`engine-client` **零规则升版**）
   - `M5-P2`–`P4`、`M6-6b` 与 `M6-7a/b` **已交付**：多层可组合 `[StateTint:*]`、按致死弹头切换死亡动画（`DeathWarhead.*`）、建筑多格延时爆炸（`Footprint=yes`/`DelayStep`）、渐淡弹道/单位轨迹（`Trail.*`）、战术闪光与震屏（`Flash.*`/`ImpactShake`）、`Electric`/`Laser`/`Radiation` 光束、体素碎片、战术光标、军衔/载荷格、集结线及多曲目 BGM/声像/阵营 EVA。
   - **仍待按需补充**：GPU 管线 `Springy` 缩放 + 2D 剪切 + 振幅渐变 + 影子同步、开火挂载原点选择与持续 `Spin`。
6. **面向 Mod 作者的高层 `@Preset` 成品库与独立编译前端（路线 A）**（`engine-schema` 展开层 + 独立前端，**零内核膨胀**）
   - 结合 [路线图](../roadmap.md) 的 `M6-4` `yr-core` 基础真预设库与 [M11-3 离线前端扩展](../roadmap.md#offline-migration)（`rulesmd`/`artmd`/`soundmd` → Atomic 包 / `.vrules`），沉淀 `DamageControl`、`Vampire`、`Revenge`、`GiftBox`、`AttackBeacon`、`StackExplode`、`AutoDestroy`、`BroadcastStatus`、`CrushLevel` 等开箱预设配方。

---

## 四、明确不照搬的历史妥协

1. **禁止把业务玩法硬编码成几十个独立状态模块**：`NeedMoney`、`AutoDestroy`、`Revenge`、`Vampire`、`GiftBox` 等一律坚持 **通用原语组合 + `@Preset` 展开**。
2. **禁止照搬“AE 全局只留 1 个、后挂静默覆盖前一个”的局限**：通过显式 `Status` 叠层与多实例语义解决。
3. **禁止照搬原版补丁顺序与绕行 hack**：碾压与状态效果一律按确定性阶段顺序与统一仲裁提交。
4. **禁止照搬原版二进制 Hook 与解析妥协**：避免诸如 `CrushCell` 禁发致死伤害导致 `realtime=no` 复仇失效、`Springy` 受限于 256×256 临时表面与 RLE 重编码及建筑本体图层限制、冷却改写模式靠首字母 `S/A/U/D` 规避 `SUB` 误判等历史局限。

---

## 五、后期分批落地建议

1. **批次 A · 纯客户端操控与剩余扩展视效（零升版）**：`Tab` 切子组、全局/本地多面板与循环键、导航栈、槽位候选合并、施法预览与 Tooltip、`DisplayInfo` 浮标、GPU `Springy`（缩放/2D 剪切/振幅渐变/影子同步）与 `Spin` 等。
2. **批次 B · `engine-sim` 元逻辑补强（单次集中升版）**：`Status` 叠层/来源追踪/复制、动态授技与改写冷却充能、`Eff_TransformEntity` 乘客继承、通用数值等级比较与武器覆写/禁武、`ForceAttack`/`Scatter`、`Retarget`/`Bounce`/发射者归属过滤与伤害上下文条件。
3. **批次 C · 零内核膨胀 `@Preset` 成品配方库与路线 A 前端对接**：依托 `M6-4` `yr-core` 与 [M11-3 离线前端扩展](../roadmap.md#offline-migration)，沉淀高频标准 `@Preset` 与纯 INI 配方回归。
