# Extended：工具箱、燃烧树与表现

历史经典场景的规则原稿位于 [extended.ini](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules/extended.ini)，由历史 [rules.ini](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules.ini) 包含。相关历史规则编译和行为验收见 [classic_extended.rs](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/tests/classic_extended.rs)。这些是通用原子组合，尚未经过原版兼容性实测。

`Crate` 配置 `OccupiesCell=no` 并订阅 `OnCellContact`；移动体进入同一格时，箱子作为 `Self`、进入单位作为 `Target`，`CasterHouse` 指向进入者所属方。一个事件桶以 `Eff_DestroyEntity(Self)` 消耗箱子，并使用 `Eff_ChooseWeighted` 在具名效果中选择奖励，确保领取和奖励作为同一事务提交。全局定时事件调用 `Eff_PlaceEntity`，配置 `CellPlacement` 的表面、候选预算、计数标签、数量上限和随机种子；将 `MaxExisting` 设置为 0 可关闭该组再生。零售场景分别配置陆箱和水箱，具有独立生成上限。其可复制 INI 原稿与无头回归见上方链接；具体运行和录像验收范围以本批结果为准。

`[RetailCrate:CRATE]` 和 `[RetailCrate:WCRATE]` 分别选择地图记录、模板及 `Surface=Land|Water`。被选中的单条记录只能生成一个实体，不能同时映射墙或矿；地图中独立来源的矿格可与箱子同格。素材使用原版 `CRATE.TEM` / `WCRATE.TEM` 第 0 帧与剧场调色板，无法加载可选素材时回退占位标记。默认箱子使用垂直深度并配置 `DepthBias=-1`；在回归所覆盖的共同不透明像素上，绘制深度依次为矿格、箱子、单位。深度相同时按提交顺序决定前后；不同素材、锚点或深度配置会改变局部结果。`Pickable=no`、`PickThrough=yes` 使箱子点选穿透、框选忽略该实体，矿格同样不参与实体拾取；这只影响表现。参考实现核对了 `src/sim/crates/pickup.rs`、`src/sim/crates/runtime.rs`、`src/render/overlay_atlas.rs` 与 `src/rules/overlay_types.rs`。以上配置采用 L3 行为，未声称复刻原版随机权重或再生时序。
`Tree` 受实际伤害后获得 `TreeBurning` 标签，启动有期限的 `TreeFire` 状态，并在所在格放置 `TreeEmbers`。状态脉冲持续扣除树的生命并刷新余烬；状态到期后设置 `TreeScorched` 并清除燃烧标签。余烬每 5 帧伤害当前格上的实体，树退出后依然按余烬期限消失。该行为由已有状态、事件和地格效果组成；它没有实现原版森林火灾的完整传播规则。

经典场景的[视觉原稿](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/visuals.ini)通过 `[VisualEffects:Tree]` 把 `TreeBurning` 标签绑定到 `Tint.Tag`、`Tint.Color`、`Tint.Strength`。该绑定也适用于没有专属图像的程序占位实体，颜色乘到观察者可见实体的精灵，不改变命中或拾取。`Light.Trigger`、`Light.Radius`、`Light.Ticks`、`Light.Color` 定义短时局部彩色光斑；半径使用 leptons，256 为一格。光斑透明度从中心向边缘渐变，并随时间减弱；它使用透明叠层，不计算对周边对象的真实光照。

`Debris.Trigger`、`Debris.Visual`、`Debris.Count`、`Debris.Ticks`、`Debris.Speed` 绑定提示与视觉碎片。`Debris.Visual` 必须引用 `Remap=None` 的 VXL 主视觉；示例复用已有零售素材源中的炮管 VXL/HVA，不额外分发资产。碎片仅存在于表现层，旋转、移动、到期并使用原有精灵深度；最多同时保留 256 个，并与其他瞬时效果共享 2,048 个的总上限，超限计入表现丢弃量。状态颜色、光斑和碎片的配置及边界由客户端测试覆盖，硬件性能和原版效果尚未实测。
