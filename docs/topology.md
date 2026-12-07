# 容器、挂点与建筑占位

## 容器和挂点

`Container.Capacity` 声明离图容器容量。`Eff_EnterContainer(成员,宿主)` 释放成员的地面占位与移动预留，将成员从地图候选和帧快照移出。`Eff_ExitContainer(成员)` 预检宿主占地周边的合法空格。出口被占用时，成员保留在容器内。成功进出后分别派发 `OnEnterContainer` 和 `OnExitContainer`，`Self` 与 `Target` 绑定成员，`Source` 绑定宿主。

`Attachment.Offset=Offset3(x,y,z)` 声明相对宿主的局部定点偏移。`Eff_AttachEntity(部件,宿主)` 释放部件的独立地面占位。部件随宿主的八向朝向旋转，保留实体 ID、生命和独立的空间查询资格。若移动后部件会离开地图，宿主保留原位。用 `Eff_DetachEntity(部件)` 可在合法空格释放部件。当前组合限制为一层父子关系。移除宿主会清理其直接成员与部件，退款和失效使用各自生命周期的统一入口。[运行回归](../crates/engine-sim/tests/topology_and_objects/ownership_topology.rs)

## 蓝图、变形与归属

`Blueprint=yes` 保留可见锚点。`Footprint=Offset(0,0),Offset(1,0)` 可声明覆盖锚点与邻格的陆地静态建筑。黄金 05 挂载主动技能，通过 `Eff_PlaceBlueprint(Self)` 确认落位。任何格失效或被占用时，蓝图保留并可以重新确认。通过预检时整组占位一并提交。相同占地检查也用于生产出口。每帧最多预留 65,536 格检查，额度不足时保留队头和到期次序。[黄金 05](../crates/engine-schema/tests/fixtures/rule_compiler/05_factory.ini) · [运行回归](../crates/engine-sim/tests/production/factory_data_link.rs)

`Eff_TransformEntity(Self,新模板,Inherit=HealthRatio)` 可在地面表面 0 上用新代际实体替换现有单位。通过占位预检后，新实体保留归属，地图中以原实体当前所在格的中心对齐并占用目标足迹，按配置继承生命比例并重新执行出生结算；预检失败时保留原实体及其移动状态。通过依次提交 `Eff_RecordOwner`、`Eff_TransferOwner` 和 `Eff_RestoreOwner` 可以记录归属、临时交给另一个 House、再恢复原归属。同桶对同一实体提出不兼容的拓扑或归属操作时，整桶回滚。变形会释放原实体挂载的未完成订单，归属变化将待处理订单和技能退给原付款方。[运行回归](../crates/engine-sim/tests/topology_and_objects/ownership_topology.rs)

挂载子实体随宿主旋转偏移，即使偏移超出地图也继续更新位置；空间查询仅索引地图内的部分，回到地图后重新加入索引。若坐标或高度超出 Q32.32 可表示范围，则拒绝该步移动。表现层按实体模板的 `Appearance.Alpha`（0 到 1）绘制，无配置时待落位蓝图默认 50%，其他实体（包括已落位蓝图）默认完全不透明。显式透明度在落位后仍生效。选择判定不受透明度影响。[客户端运行回归](../crates/engine-client/src/app/session/mod.rs) · [几何与拾取回归](../crates/engine-client/src/geometry.rs)

拓扑与归属预检共用每帧 65,536 次工作。每桶拓扑操作最多 4,096 条，另外按排序、宿主容量、出口和足迹格数扣账。超限记录 `TopologyWorkLimit`，保持原实体、占位和费用。预检成功的占位结果直接用于提交。
