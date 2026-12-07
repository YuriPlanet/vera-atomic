# 战术自治与观察者表现

M4b 将采集、散开和生产暂停接到标准玩家命令。Rules V23、State Hash V32、Replay V30 一次升版。Windows 与 Linux 使用同一套录像指令。

## 共享采集路线

`RouteCycle.Resources` 与 `RouteCycle.Counters` 按位置配对。`DepotFilter` 选择同 House 的有效停靠实体，`Signal` 引用到站结算事件。`AutoStart=yes` 的采集单位出生后搜索附近资源。指定目标格的 `Gather` 优先去该格，传入资源种类且省略目标格时由相同调度器寻矿。右键可直接点矿格，AI 的 `Kind=Gather` 使用相同命令。[纯 INI 采集回归](../crates/engine-sim/tests/production/gather.rs) · [经典预设原稿](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/classic-ai/rules/base.ini)

采集单位在有库存的格驻留，满载或矿格枯竭后寻找最近的卸货格。寻路停滞时按稳定顺序尝试其他候选。到达后每次派发结算信号前再次校验停靠实体的生存、阵营、模板和占地。已有 `TileResource.Pulse` 负责采集转移，`Eff_TransferCounterScaled` 负责卸货和折价。库存与账户限幅沿用事件写入仲裁。队伍在等待释放容量时保留货物，卸完后返回原矿或切到可用矿格。

每帧最多处理 256 个到期任务和 16,384 次工作。平常每任务分配 128 次。初始化会核查 `DepotFilter` 的最坏求值工作，最多 8,192 次。复杂筛选可以获得完成一次原子求值所需的份额，并计入同一帧总预算。分批扫描按到期顺序延续。显式移动、生效的战术指令及实体退场会清理旧采集路线。当前库存直接来自瓦片资源快照，窗口将该值按 12 档绘制，耗尽时隐藏，再生时恢复。[路线运行器](../crates/engine-sim/src/world/gather.rs)

## 战术操作

- `X` 给受控地面单位安排稳定的相邻合法空格，按槽位仲裁同批落点。移动、地形边和占位继续使用同一套规则。
- 武装单位受敌方实际伤害时，空闲或警戒状态可按现有武器筛选和活动范围还击。正在执行显式移动的单位保留订单。[纯 INI 移动回归](../crates/engine-sim/tests/combat/tactical_ground.rs)
- 允许通行的上坡边上，履带保留当前定点速度，步兵使用四分之三，轮式使用二分之一。地面平路和下坡沿用各自的 `Speed`。
- 侧栏对进行中的生产首次右键暂停，再右键取消退款，左键恢复。手动暂停保留队列顺序和付款记录，资金不足使用既有自动等钱流程。[生产回归](production.md)
- 自动武器从明确命中效果取得弹头，跳过最终护甲倍率为零的候选。手动强攻仍可提交。地面多格目标的自动索敌、开火及追击停步按离射手最近的实际占用格中心计算射程。球形射程使用该中心的 XY 和实体高度。溅射从爆点计算最近占用格，同一实体只结算一次，继续使用原有帧预算和整次查询取消规则。[免疫索敌回归](../crates/engine-sim/tests/combat/automatic_verses.rs) · [多格射程回归](../crates/engine-sim/tests/combat/footprint_weapon_range.rs) · [多格溅射回归](../crates/engine-sim/src/combat/splash.rs)

## 隐形与表现提示

以标签、状态、`OnFire` 和延时信号组合可见、渐隐、隐形和显形。`Visibility.HiddenTag` 使隐形标签生效，`Visibility.DetectorTag` 指定探测器类别。探测者通过 `Visibility.DetectorArea` 指定查找范围，支持 `Cylinder` 和 `Sphere`。同盟分享当前范围中的探测结果。观察者只读快照、普通 AI 目标选择和自动武器使用相同可见性查询。[四态及探测 INI 原稿](../crates/engine-sim/tests/fixtures/observer-visibility.ini) · [运行回归](../crates/engine-sim/tests/autonomy_and_ui/observer_visibility.rs)

主视觉节可用 `CloakFade` 引用渐隐标签、显形标签和持续帧数。音频配置可用具名 `Cloak` 或 `Decloak` 事件监听标签上升沿。致死伤害附带实际弹头，`DeathWarhead.弹头名` 可选择替代步兵死亡序列。观察者从未见过的隐身实体不会通过受击或死亡提示暴露。[音频配置](presentation-audio.md) · [弹头提示回归](../crates/engine-sim/tests/autonomy_and_ui/presentation_commits.rs)

## 元逻辑检视

- 状态、周期、筛选和效果能表达采集转移、容量限制及卸货。运行器补的是跨帧寻路、靠泊、失效重试和一条玩家命令的生命周期，适用于资源采集、补给和受限载货转移。具体载量、仓库、价格及信号在 INI 中声明。
- 散开沿用通用移动和占位逻辑，补足多单位显式命令的相邻格仲裁。还击是受击后复用警戒、武器筛选与目标绑定的组合。
- 手动暂停属于标准操作生命周期。它复用工时和费用结算，可作用于单工厂、共享和并发队列。按帧规则负责改变运行速率。
- 渐隐与显形由状态和标签表达。内核补足按观察者和关系解析空间探测的能力，可用于潜行、区域侦测和暂时屏蔽。表现定时、颜色与音频映射由客户端配置。
