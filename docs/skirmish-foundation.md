# 遭遇战底座

该专题的历史验收使用 Rules V22、State Hash V31、Replay V29。两个 500 帧场景均检查实际结果和第 200 帧输入差分。历史录像以各自的源码提交校验；当前格式见[文档索引](README.md)。[回放运行方式](../README.md)

## 规则文件和占地

文件入口支持 `[#include]`。包含路径相对于声明该路径的文件，可用正常的子目录。每个文件先于其包含文件，按声明顺序深度优先展开，后出现的文件覆盖先前同名键。每个规范文件只读取一次，共享文件以展开序列中最后一次出现的位置确定优先级。诊断保留文件名和原始行号，包含环报告互相可达的整组引用。路径须位于入口规则目录内，支持最多 64 个文件、256 条包含、每文件 1 MiB 和总计 4 MiB 的源文本。F5 使用同一加载入口验证整组文件，规则变化时从场景初始配置重启。[包含回归](../crates/engine-schema/tests/rule_sources.rs)

以下是层次优先级静态回归的入口文件。[层次优先级用例](../crates/engine-schema/tests/rule_sources.rs)

```ini
[#include]
first=a.ini
second=b.ini
```

`Footprint=Rect(4,3)` 从锚点 `(0,0)` 按行展开 12 个占地偏移，编码等同于按此顺序写下的 `Offset` 列表。负偏移和不规则占地仍可用显式列表。地面载具和步兵都使用地图通行与格占位，`Flight` 由运行期初始化报告其实体和字段。[静态编译验收](../crates/engine-schema/tests/m4b_foundation.rs) · [运动验收](../crates/engine-sim/tests/combat/m4b_weapons.rs)

## 生产与瓦片资源

`CostMode=DuringCharge` 按累计生产进度从付款 House 扣费。缺钱时进度停在可支付的边界，资金增加后按当前 `BuildSpeed` 继续。取消订单或配套的实体队列工厂被毁时退回已扣金额。House 共享队列可在没有工厂时取消，也可保留支付进度等待补建。出口阻塞时保存已付清的成品进度，通行恢复后出厂。[纯 INI 运行验收](../crates/engine-sim/tests/production/production_during_charge.rs) · [规模场景](../crates/engine-client/src/app/suites/scale/production.rs)

在 `[TileResource:名称]` 中声明 `Capacity`、`Interval` 以及一组 `Cells=Cell(x,y,初始量)`。可选 `Growth` 每次到期补充库存，`Spread` 把部分库存转到一个合法的空邻格，邻格顺序固定。可选 `Pulse` 向实际所在格的地面实体发送已订阅的自定义信号。`Eff_TransferTileCounter(资源,目标,计数器,倍率[,上限])` 根据起始库存和目标可用容量原子转账。同桶请求共享库存与容量账本。到期顺序超预算会延期至下一帧。

`OnCellEntered` 在常规地面位移实际跨格后触发，可驱动停靠交互。Anytown 通过瓦片脉冲采集并筛选己方矿场卸货，账户满额时保留货物。围墙使用普通实体的占格、生命与武器伤害，摧毁即释放占位。[Anytown 原稿](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/rules.ini) · [资源与围墙运行验收](../crates/engine-sim/tests/production/tile_resources.rs)

## 战斗、状态与概率

- `[ElevationModel]` 按地形高度级差读取伤害和射程倍率。连射以 `Burst` 和 `BurstDelay` 配置，每发仍通过槽位自身的目标和效果验证。发射者有效时，成功出手后触发 `OnFire`。[武器契约与运行验收](automatic-weapons.md)
- `[Status:名称]` 的可选 `Duration=n` 从挂载帧起计时，再应用刷新到期期限。到期帧开始时移除状态并派发 `OnStatusExpired(名称)`。手动移除和实体销毁会取消期限。[状态纯 INI 回归](../crates/engine-sim/tests/fixtures/status-duration.ini)
- `Cond_Chance(50%,7)` 是 50% 的概率，第二个参数是可选的数字盐。相同逻辑帧、角色和盐可复现结果，事件节重命名与开启追踪保持采样一致。用不同盐表达同一帧内的独立采样。[状态和概率运行验收](../crates/engine-sim/tests/status_and_events/status_duration_chance.rs)
