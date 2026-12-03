# Extended：工具箱、燃烧树与表现

经典场景的可复制规则原稿位于 [extended.ini](../crates/engine-client/scenarios/classic-ai/rules/extended.ini)，由 [rules.ini](../crates/engine-client/scenarios/classic-ai/rules.ini) 包含。规则编译和行为验收见 [classic_extended.rs](../crates/engine-client/tests/classic_extended.rs)。这些是通用原子组合，尚未经过原版兼容性实测。

`Crate` 是占用一格的普通实体。挂载 `CrateSmallPickup` 和 `CrateLargePickup` 的拾取者进入新格时，按半径 1.5 格寻找最近的箱子；箱子被销毁，同时给拾取者的 House 随机发放 100 或 300 Money。两个结果使用同一确定性随机条件及其否定，确保每次成功领取只有一个结果。`CratesCollected`、`CrateSmallWins`、`CrateLargeWins` 按 House 记录数量。采矿单位显式挂载事件；空闲单位和其他模板不执行箱子搜索。箱子按相邻范围领取，与零售覆盖物的同格拾取和再生规则不同。

`Tree` 受实际伤害后获得 `TreeBurning` 标签，启动有期限的 `TreeFire` 状态，并在所在格放置 `TreeEmbers`。状态脉冲持续扣除树的生命并刷新余烬；状态到期后设置 `TreeScorched` 并清除燃烧标签。余烬每 5 帧伤害当前格上的实体，树退出后依然按余烬期限消失。该行为由已有状态、事件和地格效果组成；它没有实现原版森林火灾的完整传播规则。

经典场景的[视觉原稿](../crates/engine-client/scenarios/classic-ai/visuals.ini)通过 `[VisualEffects:Tree]` 把 `TreeBurning` 标签绑定到 `Tint.Tag`、`Tint.Color`、`Tint.Strength`。该绑定也适用于没有专属图像的程序占位实体，颜色乘到观察者可见实体的精灵，不改变命中或拾取。`Light.Trigger`、`Light.Radius`、`Light.Ticks`、`Light.Color` 定义短时局部彩色光斑；半径使用 leptons，256 为一格。光斑透明度从中心向边缘渐变，并随时间减弱；它使用透明叠层，不计算对周边对象的真实光照。

`Debris.Trigger`、`Debris.Visual`、`Debris.Count`、`Debris.Ticks`、`Debris.Speed` 绑定提示与视觉碎片。`Debris.Visual` 必须引用 `Remap=None` 的 VXL 主视觉；示例复用已有零售素材源中的炮管 VXL/HVA，不额外分发资产。碎片仅存在于表现层，旋转、移动、到期并使用原有精灵深度；最多同时保留 256 个，并与其他瞬时效果共享 2,048 个的总上限，超限计入表现丢弃量。状态颜色、光斑和碎片的配置及边界由客户端测试覆盖，硬件性能和原版效果尚未实测。
