# M10-1 架构与实战验收

## 对照组

本地 main 的 `8a4dd03e`，未改源码时用 debug 无头入口按默认工人配置 record 和 verify。三份录像保留在本机。movement-lifecycle 与 combat 各 500 帧，分别为 `32265c7d0eba294e`、`a63fdb791edbee4e`，yr-sandbox 10 帧为 `3ce4a0a1315e0a61`。yr_core_equivalence 42 通过、1 忽略。这里的读数是对照，不代表新增机制已通过。

20,000 实体的 gpu_twenty_thousand_visible_entities_gpu_profile 各三轮，60 样本，CPU 等待提交完成，不含场景构造及回读。依次为纯不透明、九成不透明、载荷和满血条，P95 中位数为 6.919、14.982、13.218、8.418 ms。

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

参考版本 `2b49b6823`。下表是静态定位与验收目标，尚未记录的帧号不得推断为实测。

|最小场景|参考与原版数据|原行为与检查点|
|---|---|---|
|低电工厂切换|rulesmd 的 Power，实战包 yr-core/power.ini|每 15 帧低电更新与手动关机叠加，查 0.65 → 0 → 0.65|
|两个限时来源|Atomic 状态和延迟信号|同 ID 刷新，检查各来源撤销而不串写|
|单座车换乘|rulesmd 的 FV、IFVMode，artmd 的 WeaponN，src/sim/passenger.rs 与 game_entity/gunner.rs|车只能作为乘客，要求四塔共用真实载员|
|跨岸失电|rulesmd 的 Hover 参数，src/sim/movement/hover.rs、powered_unit.rs|已可过水，查水陆支撑与控制失效|
|单发及双发|rulesmd 的 V3、DRED，src/sim/spawn_manager.rs、movement/rocket_movement.rs|炮弹近似，查离架、逐槽再生和拦截|
