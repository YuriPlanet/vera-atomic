# KratosPP 能力对照与后期演进备忘

> **文档性质**：本文为**后期规划与演进备忘**（非当前已实现规格），记录 VERA Atomic 与上游 `ra2diy/KratosPP` 的系统性对照结论、正交拆解边界及后期分批落地建议。
>
> **对照基线**：
> - **VERA Atomic**：最初基于 PR #80 核对并同步仓库路径，现已随主干推进至 **Rules V43 / State Hash V56 / Replay V56 / `.vrules` V2**（`M5-P` 表现层与 `S3-1a/1b` 特效已部分落地下文第 5 项），涉及 [typed.rs](../../crates/engine-schema/src/rule_compiler/typed.rs)、[status.rs](../../crates/engine-sim/src/combat/status.rs)、[contact.rs](../../crates/engine-sim/src/motion/movement/contact.rs)、[arbitration.rs](../../crates/engine-sim/src/events/events/writes/arbitration.rs)、[effects.rs](../../crates/engine-client/src/visuals/config/effects.rs)、[extended.rs](../../crates/engine-client/src/visuals/config/extended.rs)、[state_tint.rs](../../crates/engine-client/src/visuals/config/state_tint.rs)、[gauges.rs](../../crates/engine-client/src/window/visuals/gauges.rs)、[ui_canvas/model.rs](../../crates/engine-client/src/ui_canvas/model.rs) 与 [selection.rs](../../crates/engine-client/src/window/controls/selection.rs)。
> - **KratosPP**：上游 `ra2diy/KratosPP` 主干（v0.2.4p2，含 PR #52 `DamageControl`、PR #55–#56 `Vector`）及 3 个开放设计切片（PR #59 技能系统与 `CommandSet` UI Self 切片、PR #58 碾压等级系统、PR #57 `Springy` 渲染缩放效果器）。
>
> **证据边界声明**：本文仅汇总架构对照结果与后期候选需求，尚未对文中候选条目实施任何源码改动或功能验收；后续各项落地时须严格遵循 [工程约束合同](../../AGENTS.md)，区分**静态编译**、**无头确定性回放**与**窗口手感 / 性能实测**三类证据边界。

相关现行规格参考：[总规格书](../atomic-engine-spec.md) · [状态与预设](../manual/04-combat-and-status.md) · [移动与弹道](../manual/03-movement-and-map.md) · [泛技能](../manual/05-abilities-and-econ.md) · [UI 与表现](../manual/06-visuals-audio-ui.md) · [@Preset 手册](../manual/07-presets-cookbook.md)

---

## 一、VERA Atomic 已在底盘上领先与已覆盖的能力

### 1.1 底盘结构优势

相比依赖原有二进制进程逆向 Hook 的 KratosPP，VERA Atomic 在三大统一支柱上已经具备天然代差：

1. **零二进制 Hook 历史包袱**：不存在旧碾压回调内执行致死伤害导致崩溃、补丁顺序冲突或局部内存劫持限制，伤害、碾压、抛射体与移动均可直接在确定性仿真主循环内正交组合。
2. **泛对象化与稀疏组件**：建筑、步兵、载具、战机、抛射体、围墙、可燃树木与工具箱统一走 `EntityHandle(slot, gen)` 与稀疏组件，20,000 实体 × 32 玩家已跑通双平台无头规模验收，详见[路线图](../roadmap.md)。
3. **完整泛技能生命周期**：支持有地图/无地图多段选点、`Scope=House|Entity` 账本、充能冷却、暂停/取消退款与多会话并发操作，覆盖主动技能、武器槽位、生产队列与科技研发。
4. **统一自由空间运动器**：飞行器与抛射体收拢进单一 `VectorBody` 与三维冲量原语 `Eff_ApplyImpulse`，在客户端已落地纯 INI 布局驱动的 `UiCanvas` 画布引擎。

### 1.2 KratosPP 已有原语即可直接覆盖的高频模块

下列 KratosPP 模块**无需向 `engine-sim` 新增业务代码**，已可由 VERA Atomic 现有原子原语直接组合实现；目前缺的仅是更丰富的面向 Mod 作者的 `@Preset` 语法糖封装：

| KratosPP 模块 | VERA Atomic 现有等价原语组合 |
| :--- | :--- |
| `GiftBox`（礼盒随机变形/开出单位） | `Eff_ChooseWeighted` + `Eff_TransformEntity` / `Eff_SpawnEntity` |
| `Vampire`（按实际伤害百分比吸血） | `OnPostDealDamage` 读取 `DamageContext.Final` + `Eff_Heal`（已有 `LifeSteal` 预设） |
| `Revenge`（死亡复仇武器/效果） | `OnDeath` + `Eff_SearchArea` / `Eff_DealDamage` / `Eff_EnqueueAbility` |
| `Pump`（气泵击飞/抛飞） | `Eff_ApplyImpulse`（支持三维向量、径向冲量与临时切换自由空间运动器） |
| `BroadcastAE` / `Interceptor` / `AutoWeapon` | `Status.Period` / `Pulse` + `Eff_SearchArea`（配合 `IndexTag` 交互标签分桶，已有 `PointDefense` 预设） |
| `Teleport`（传送） | `Eff_Relocate` |
| `Transform`（变形及血量比例继承） | `Eff_TransformEntity(..., Inherit=HealthRatio)` |
| 基础 `Paintball` / 多层状态染色 | [extended.rs](../../crates/engine-client/src/visuals/config/extended.rs) 的 `Tint.Tag` 及 [state_tint.rs](../../crates/engine-client/src/visuals/config/state_tint.rs) 的可组合 `[StateTint:*]`（支持标签/状态/房主计数器与脉冲，已于 `M5-P4` 交付） |
| 基础护盾 / 闪避 / 锁血免死 | `OnPreTakeDamage` / `OnPreArmorDamage` / `OnPreFatalDamage` + `Order` + `Eff_SetDamage` + `Eff_PreventDeath` + `Cond_Chance` |

---

## 二、KratosPP 近期设计与开放切片逐项对照

| KratosPP 条目 | KratosPP 设计要点 | VERA Atomic 源码现状 | 差距归属与正交落地思路 |
| :--- | :--- | :--- | :--- |
| **PR #59 [Open]**<br>技能系统与 `CommandSet` UI（Self 切片） | 按节名自动注册 `Skill`/`CommandButton`/`CommandSet`；实体绑定与 `Slot1..32` + `Combine`、子面板导航；**混编多选按类型分组 + `Tab` 切子组**；`xN` 叠层角标与 Tooltip | 逻辑层已领先（泛技能、多步选点、并发队列已齐备）。操控层有缺口：[selection.rs](../../crates/engine-client/src/window/controls/selection.rs) 尚无 `Tab` 切子组；[ui_canvas/model.rs](../../crates/engine-client/src/ui_canvas/model.rs) 的 `SwitchPanel` 无导航历史栈，缺实体上下文槽位合并与 Tooltip 卡片 | **纯客户端补齐（零升版）**：在 `engine-client` 补充混编选集子组索引与 `Tab` 切换、`PushPanel`/`PopPanel` 导航栈、实体上下文槽位合并、数量角标与悬停 Tooltip |
| **PR #58 [Open]**<br>碾压等级系统 | 用数值比较 **`CrushLevel > CrushableLevel`** 替代布尔碾压（含老兵/精英/部署变体），支持 AE 动态加减等级，可选碾压伤害走伤害事件 | 当前用标签、`PassageRules` 和 `OnContact` 组合接触与效果；可配置 `Eff_DealDamage`，但通行规则尚无等级比较条件 | 数值等级比较尚未验证能否用现有通用原语表达；先评估筛选和事件组合，再判断底层缺口，避免预设专用等级字段 |
| **PR #57 [Open]**<br>`Springy` 渲染缩放效果器 | 纯表现层按正弦波独立缩放 VXL / SHP / 依附动画的宽高，多条效果按轴相乘叠加，不改逻辑体积与射程 | `M5-P3/P4` 与 `S3-1b` 已补齐独立 SHP 动画、`Debris.Scale`、多层 `[StateTint:*]`、`Flash.*` 与 `Trail.*`，尚无周期性正弦 `ScaleWave` 渲染缩放波形通道 | **纯客户端补齐（零升版）**：在渲染实例管线按需追加数据驱动的 `ScaleWave` 变换，按实体状态标签或动画触发驱动 |
| **PR #52 [Merged]**<br>`DamageControl` 伤害控制管线 | 三阶段优先级管线：闪避 → 比较改写（支持负伤转治疗）/ 固定加减 → 免死锁 1 HP；带弹头黑白名单、穿透开关、同帧触发上限 | 已有三阶段同步伤害钩子、`Order`、`Eff_SetDamage`、`Eff_PreventDeath` 与 `Cond_Chance`；但 [arbitration.rs](../../crates/engine-sim/src/events/events/writes/arbitration.rs) 拒绝 `Eff_SetDamage < 0`，且条件缺乏对当前伤害 `Warhead`/穿透标签的直接判定与同帧限流原子 | **`engine-sim` 微调 + `@Preset`**：补齐伤害上下文 `Warhead`/标签条件、同帧限流及负伤害转治疗语义后，通过 `@Preset` 提供简洁的 `DamageControl` 声明式封装 |
| **PR #55–#56 [Merged]**<br>`Vector` 运动器升级 | 通用矢量运动（盘旋、螺旋、基于宿主实时高度的动态圆周、钻地/地下标签） | 已具备统一 `VectorBody`、`CirclingRadius` 盘旋与 `Eff_ApplyImpulse`；但 `Attachment` 尚未扩展为带集结点同步的完整替身（`Stand`），`AreaLayer::Subterranean` 尚无对应钻地运动器 | **中长期扩展**：先补宿主局部跟随与子机集结同步，后随地下层级规划补齐潜地运动语义 |

---

## 三、后期需补齐的 6 大核心能力缺口

以下条目按职责归属分类；凡进入 `engine-sim` 的新原语，实施前均须按 [工程约束合同](../../AGENTS.md) 通过四步“元逻辑不可再分检视”。

1. **状态多层叠加（`Status Stack`）与状态复制（`CopyStatuses`）**（`engine-sim` + `engine-schema` 需升版）
   - [status.rs](../../crates/engine-sim/src/combat/status.rs) 目前同一 `(Entity, StatusId)` 最多挂载 1 份，需补充 `MaxStacks`、叠层续期策略、只读层数表达式与 `Eff_CopyStatuses`（满足毒素/破甲叠层、叠满引爆与镜像继承）。
2. **抛射体在线干预原语（`ECM` 改导 / `Bounce` 跳弹 / `BlackHole` 引力）**（`engine-sim` + `engine-schema` 需升版）
   - 在已有 `VectorBody` 与 `Eff_ApplyImpulse` 之上补充 `Eff_Retarget` / `Eff_ClearTarget`、地形碰撞弹性反弹系数与引力叠加边界。
3. **战斗控制与武器覆写原子**（`engine-sim` + `engine-schema` 需升版）
   - 引入可被修饰的动态 `CrushLevel` / `CrushableLevel`、在 `Status` 对称于 `OverrideLocomotor` 增加 `DisableWeapons` 与 `OverrideWeapon`、在效果器补充 `Eff_ForceAttack` 与 `Eff_Scatter`，以及伤害阶段 `Warhead` 上下文条件与同帧限流。
4. **实体级操控 UX 与世界空间信息浮标**（`engine-client` **零规则升版**）
   - 混编选集 `Tab` 切子组、单位上下文面板与导航栈（`PushPanel` / `PopPanel`）、技能 `xN` 角标与 Tooltip、基于 [gauges.rs](../../crates/engine-client/src/window/visuals/gauges.rs) 扩展头顶 `DisplayInfo`（倒计时/叠层数字/伤害飘字）。
5. **表现层视觉特效生产力**（`engine-client` **零规则升版**）
   - `M5-P2`–`P4` 与 `S3-1b` **已交付**：多层可组合 `[StateTint:*]`、按致死弹头切换死亡动画（`DeathWarhead.*`）、建筑多格延时爆炸（`Footprint=yes`/`DelayStep`）、渐淡弹道/单位轨迹（`Trail.*`）、战术闪光与震屏（`Flash.*`/`ImpactShake`）、`Electric`/`Laser`/`Radiation` 光束与体素碎片。
   - **仍待按需补充**：`Springy` 渲染缩放波形、开火挂载原点选择与持续 `Spin`。
6. **面向 Mod 作者的高层 `@Preset` 成品配方库**（`engine-schema` 展开层，**零内核膨胀**）
   - 沉淀 `DamageControl`、`Vampire`、`Revenge`、`GiftBox`、`AttackBeacon`、`StackExplode`、`AutoDestroy`、`BroadcastStatus`、`CrushLevel` 等开箱 `@Preset`。

---

## 四、明确不照搬的历史妥协

1. **禁止把业务玩法硬编码成几十个独立状态模块**：`NeedMoney`、`AutoDestroy`、`Revenge`、`Vampire`、`GiftBox` 等一律坚持 **通用原语组合 + `@Preset` 展开**。
2. **禁止照搬“AE 全局只留 1 个、后挂静默覆盖前一个”的局限**：通过显式 `Status` 叠层与多实例语义解决。
3. **禁止照搬原版补丁顺序与绕行 hack**：碾压与状态效果一律按确定性阶段顺序与统一仲裁提交。

---

## 五、后期分批落地建议

1. **批次 A · 纯客户端操控与剩余扩展视效（零升版）**：`Tab` 切子组、面板导航栈、Tooltip、`DisplayInfo` 浮标、`Springy`、`Spin` 等。
2. **批次 B · `engine-sim` 元逻辑补强（单次集中升版）**：`Status` 叠层与复制、动态 `CrushLevel`、武器覆写/禁武、`ForceAttack`/`Scatter`、`Retarget`/`Bounce` 与伤害上下文条件。
3. **批次 C · 零内核膨胀 `@Preset` 成品配方库**：整理高频标准 `@Preset` 与面向终端 Modder 的配方回归。
