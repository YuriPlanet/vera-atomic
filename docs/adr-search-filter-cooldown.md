# ADR：自动能力的空间查询、筛选与冷却

## 1. 拆解

自动选目标由自动能力、冷却期限、`SearchArea`、`TargetFilter` 和效果提交组成。[空间索引](../crates/engine-sim/src/world/spatial.rs)按 8×8 格分块，武器、区域效果、溅射和地格复用地图裁剪与实体姿态。生命值、交互标签和实际地面格用于不同查询的候选入口。每种交互标签有独立的稀疏分桶，不消耗其他标签查询的候选预算。标签写入和代际销毁一同更新派生索引，移动预留只影响寻路。普通无生命弹体不占用索敌候选。冷却仍使用已有到期堆。[目标筛选](../crates/engine-sim/src/rules_eval/target_filter.rs)

## 2. 参数别名

`[WeaponSlot:X]` 使用 `SearchArea=名称`。缺省形状为圆柱，按近到远选取目标。区域 `TargetFilter` 与武器槽和能力自己的检查取交集。`Interceptor.Range` 经 `PointDefense` 预设映射到 `SearchArea.Radius`，已验收规则等价与实际拦截。`SurfaceId` 支持精确筛选，当前生成使用表面 0，桥面和高度碰撞各有独立验收。[点防御运行回归](../crates/engine-sim/tests/status_and_events/status_presets.rs)

### SearchArea 运行契约

- `[SearchArea:X]` 的 `Radius` 使用 Q32.32 世界格，允许 0 至 64，边界包含在内。`Shape=Cylinder` 按 XY 检查，`Shape=Sphere` 使用绝对 XYZ。可用 `Layer`、`SurfaceId` 与 `TargetFilter` 约束范围内的候选。`IndexTag` 指定标签索引入口，可选取带该标签的无生命值实体。未给 `IndexTag` 时枚举生命值候选。
- `SortMode` 支持 `Nearest`、`Farthest`、`LowestHP` 和 `DeterministicRandom`，同分按实体槽位。随机排序使用帧、中心与候选代际句柄。生命值排序中无生命值的候选排在有生命值候选之后。`MaxTargets` 缺省 1，范围 1 至 256，在过滤和排序之后截取。自动武器每次取第一个可开火目标。
- `Eff_SearchArea(中心选择器,区域,具名效果)` 针对每个选中者绑定 `Target`，沿用原来的 `Self` 与 `Source`。具名效果可引用其他效果，包含嵌套区域，或使用 `Set` 声明多条同桶效果。条件筛选和写集从同一原桶前态取得。串联的每一阶段可使用区域；区域和 Set 的下级延迟或串联是后续能力。
- 事件区域额外共享每帧 65,536 次分块、候选、标签与筛选检查，展开的具名节点仍计入各自预算。整次查询完成才交付结果，超限产生事件诊断并放弃整个桶。溅射与地格沿用各自预算，溅射按分块和实际候选扣账。单个到期地格查询失败时沿用下一帧重试。

## 3. 跨玩法组合能力

相同区域查询可用于防空与投射物拦截、查找需修复的友军、周期侦测并标记实体，或将范围内的资源候选交给采集逻辑。运行原稿使用带 `Interceptable` 标签的无生命弹体和普通诱饵，拦截叶通过通用 `Eff_DestroyEntity(Target)` 清掉命中弹体。[拦截 INI 原稿](../crates/engine-sim/tests/fixtures/search-area-intercept.ini) [武器与拦截运行回归](../crates/engine-sim/tests/combat/area_weapons.rs)

## 4. 底层缺口与证据

分块索引、有界候选遍历及共享的条件求值是底层能力。不同玩法复用现有计时器、写集和伤害管线。测试覆盖空块实际探查次数、球体高度边界、排序、同桶前态、预算熔断与句柄复用。规模回放验证移动和实体生命周期的确定性。混战热点及渲染性能各有独立验收。[区域事件回归](../crates/engine-sim/tests/status_and_events/search_area_events.rs) [武器录像差分](../crates/engine-net/tests/weapons_replay.rs)

## 世界姿态接入

1. 地形跟随和弹道的逐帧位置更新先提交，事件查询和帧快照再读取同一坐标。周期触发与效果组合无法提供这份连续的空间状态。
2. 弹道 `Height` 仍是轨迹参数。世界高度来自已提交的实体姿态，本次无需新的 INI 字段或预设映射。
3. 地面移动按格对齐，弹道按发射与瞄准高程推进，索敌和地格复用姿态判定候选，绘制和选取共用同一高度。
4. `EntityStore` 是位置、层和表面的唯一数据所有者。索引由姿态派生。地格只查询实际所在格的 `Ground`、表面 0。圆柱按 XY 索敌，球体按 XYZ 索敌。[实体姿态与表现契约](primitive-contracts.md)
