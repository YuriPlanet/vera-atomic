# RTS 操控、落位与胜负

窗口按 Vera20k 默认键表映射已有操作。左键选取或下达上下文命令，左拖框选，右键短点取消，右拖平移。方向键平移，滚轮缩放。习惯 Vera20k 可选右键下令模式时，可用 `--right-click-orders` 启动。

| 操作 | 默认输入 |
| --- | --- |
| 停止、就地警戒 | `S`、`G`，就地警戒保留各单位当前落脚格或已经预留的下一格 |
| 普通攻击 | 选中武装单位并点击敌方实体 |
| 攻移、指定警戒区 | `Ctrl+Shift` 加左键、`Ctrl+Alt` 加左键 |
| 强攻地格或实体、强移 | `Ctrl` 加左键、`Alt` 加左键 |
| 工厂集结 | 选中工厂并点击地图地面 |
| 部署、维修、变卖 | `D` 对所选单位部署，`K` 或 `L` 切换模式后点击目标 |
| 建筑、防御、步兵、载具页签 | `Q`、`W`、`E`、`R`，取决于场景配置 |
| 本机编组 | `Ctrl` 加数字 1–0 保存，数字召回，`Shift` 加数字追加选择，`Alt` 加数字或双按同一数字居中 |
| 巡逻草稿 | `Z` 打开，用当前下令键点地打点，再按 `Z` 或 `Enter` 提交，`Shift+Enter` 追加，`Esc` 取消 |

攻移与警戒复用武器的索敌条件和预算。攻移交战后继续原路线，警戒追击受警戒点附近的武器搜索范围约束，失去目标后返回。停止会让单位走完已预留的一格并清空移动订单。强攻实体保留显式实体筛选，允许覆盖缺省敌对关系。强攻地格校验地层、表面、射程和选择条件，`TargetFilter` 与交互标签索引用于实体候选。地格可发射弹体或触发正半径溅射，受害者按弹头命中规则处理。只具备直接命中能力的空槽会让出选择，实际提交的射击才开始冷却。[移动回归](../crates/engine-sim/tests/combat_movement.rs) · [强攻回归](../crates/engine-sim/tests/force_attack.rs)

窗口可用 `--hotkeys INI` 读取局部键位覆盖。`[Hotkeys]` 支持 `Stop`、`Guard`、`Deploy`、`Repair`、`Sell`、`Route`、`Structure`、`Defense`、`Infantry` 和 `Unit`。每个值是一枚 ASCII 字母，未填写的动作沿用默认键位，最终字母需各自唯一。编组数字、鼠标组合与 `Esc`、`Enter` 使用表中的固定行为。[键位配置与回归](../crates/engine-client/src/bin/support/window_controls/hotkeys.rs)

`SetRallyPoint` 为有生产能力且在图的自有工厂保存绝对格坐标，同时适用于 `Scope=Entity` 和 `Scope=House`。生产能力配置 `EjectEffect=Eff_MoveTo(Child,RallyPoint)` 时，实际负责出厂的工厂提供集结点。未设置命令集结点时使用 `RallyOffset`。易主或销毁会清除该工厂的集结点。[生产和集结回归](../crates/engine-sim/tests/eject_effects.rs)

带 `Input=Cell` 的能力可执行 `Eff_PlaceBlueprintAt(Self,TargetCell)`。侧栏的 `Action=PreviewBlueprint` 可选绑定该能力。客户端用同一套占位判定绘制红绿格，仿真按实际提交时的地形和占位再次校验。目标被占时，原选点会话等待重试。成功提交时，落格、占位和蓝图状态一次生效。[目标格运行回归](../crates/engine-sim/tests/blueprint_place_at.rs)

部署、维修和变卖使用现有主动能力。侧栏可用 `TacticalAction=Deploy|Repair|Sell` 绑定按键语义，用 `TacticalTab=Structure|Defense|Infantry|Unit` 绑定生产页签。示例在 INI 中定义基地车变形、按有效恢复扣费及变卖返款与销毁，并从落位、生命与余额验证结果。[可运行的规则原稿](../crates/engine-client/tests/fixtures/rts-controls.ini) · [侧栏原稿](../crates/engine-client/tests/fixtures/rts-controls.ui.ini) · [录像回归](../crates/engine-client/tests/rts_controls.rs)

`Eff_DefeatHouse(OwnerHouse)` 和 `Eff_VictoryHouse(OwnerHouse)` 写入 House 的终态。`Eff_VictoryHouse(Global)` 将同一写入应用到结算时仍处于 Active 的 House。同一事件桶同时提出胜败时，整桶返回 `ConflictingHouseOutcomeWrites`。首次败局提交会派发 `OnHouseDefeated`，可在配置里继续执行规则。同一 House 的 `OnHouseTagLost(标签)` 在帧结算时检测该标签的实体从存在变为不存在，帧内补回时取消通知。预算用完时按原入队顺序保留待发通知。Anytown 在 `OnHouseDefeated` 扣减参战数并安排一次下帧结算，只有剩余一个参战方时才授予胜利。这次结算沿用自定义信号的熔断规则，到期帧熔断可丢弃该信号。[通用胜负回归](../crates/engine-sim/tests/house_tag_loss.rs) · [Anytown 规则](../crates/engine-client/scenarios/anytown/rules.ini)
