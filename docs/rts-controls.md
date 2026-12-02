# RTS 操控、落位与胜负

窗口用 `A` 选攻移目的地，`G` 设警戒区域，`F` 强攻实体或地格，`R` 给已选工厂设集结点。按 `S` 停止，按 `Esc` 取消选点。按住 `Shift` 可追加攻移，`Ctrl` 点选可强攻，`Alt` 加右键可强制移动。`Ctrl+1` 至 `Ctrl+9` 保存本机编组，数字键召回当前在图且仍归自己控制的成员。滚轮缩放，方向键或中键拖动平移。

攻移与警戒复用武器的索敌条件和预算。攻移交战后继续原路线，警戒追击受警戒点附近的武器搜索范围约束，失去目标后返回。停止会让单位走完已预留的一格并清空移动订单。强攻保留显式筛选和冷却，默认敌对关系允许用强攻指令覆盖。指定地格时可发射弹体或触发溅射，伤害按原弹头规则结算。[移动与强攻回归](../crates/engine-sim/tests/combat_movement.rs)

`SetRallyPoint` 为有生产能力且在图的自有工厂保存绝对格坐标，同时适用于 `Scope=Entity` 和 `Scope=House`。生产能力配置 `EjectEffect=Eff_MoveTo(Child,RallyPoint)` 时，实际负责出厂的工厂提供集结点。未设置命令集结点时使用 `RallyOffset`。易主或销毁会清除该工厂的集结点。[生产和集结回归](../crates/engine-sim/tests/eject_effects.rs)

带 `Input=Cell` 的能力可执行 `Eff_PlaceBlueprintAt(Self,TargetCell)`。侧栏的 `Action=PreviewBlueprint` 可选绑定该能力。客户端用同一套占位判定绘制红绿格，仿真按实际提交时的地形和占位再次校验。目标被占时，原选点会话等待重试。成功提交时，落格、占位和蓝图状态一次生效。[目标格运行回归](../crates/engine-sim/tests/blueprint_place_at.rs)

部署、维修和变卖使用现有主动能力。示例把基地车变形、按有效恢复扣费、变卖返款与销毁配在 INI 中，并从实际落位、生命与余额验证结果。[可运行的规则原稿](../crates/engine-client/tests/fixtures/rts-controls.ini) · [侧栏原稿](../crates/engine-client/tests/fixtures/rts-controls.ui.ini) · [录像回归](../crates/engine-client/tests/rts_controls.rs)

`Eff_DefeatHouse(OwnerHouse)` 和 `Eff_VictoryHouse(OwnerHouse)` 写入 House 的终态。同一事件桶同时提出胜败时，整桶返回 `ConflictingHouseOutcomeWrites`。首次败局提交会派发 `OnHouseDefeated`，可在配置里继续执行规则。同一 House 的 `OnHouseTagLost(标签)` 在帧结算时检测该标签的实体从存在变为不存在，帧内补回时取消通知。预算用完时按原入队顺序保留待发通知。短游戏可监听基地标签，全灭可监听所有参战实体共有的标签。获胜判据与剩余单位的处理由场景规则给出。[胜负配置与运行回归](../crates/engine-sim/tests/house_tag_loss.rs)
