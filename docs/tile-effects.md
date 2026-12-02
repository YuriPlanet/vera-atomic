# 通用地格效果基线

运行时验收直接编译 [tile-effects.ini](../crates/engine-sim/tests/fixtures/tile-effects.ini) 和护盾叠层 [tile-shield-overlay.ini](../crates/engine-sim/tests/fixtures/tile-shield-overlay.ini)，行为见 [地格测试](../crates/engine-sim/tests/tile_effects.rs) 与 [录像测试](../crates/engine-net/tests/tile_effects_replay.rs)。它们验证通用持续地格伤害，不宣称原版辐射兼容。

`[TileEffect:X]` 声明正整数帧 `Duration`、`Interval` 和具名 `Signal`。到期向当前占用实体派发 `OnCustomSignal`，由 INI 配置条件、弹头和效果。`Eff_ApplyTileEffect(Self|Source|Target,X)` 向所选实体当前格提交调度。仿真初始化检查地图、选择器和信号订阅。

## 元逻辑准入

1. 辐射用地格到期信号、免疫标签条件和伤害效果组合。修理区使用同一信号和负伤害，检查点使用标签和计数器效果，测试覆盖这三种组合。
2. 地格调度字段只声明期限、间隔和信号，免疫条件及数值参数使用既有 INI 规则。
3. 三种组合复用同一份稀疏到期索引和占用查询，替换信号接收规则即可切换玩法。
4. 新增的底层能力是跨占用者、跨来源生命周期的地格到期作用域。实体计时器随实体销毁清理，地格调度保留其占用及到期语义。地图与调度查询按组件执行，到期且有占用时才派发规则。

同一格同一类型只保留一份状态。正常刷新延长到较晚的到期帧，沿用原有节拍。过期后刷新时从当帧启动新周期，并记录新的来源。活动效果遇到多个来源时，由是否捕获 House、House ID、是否捕获来源及来源代际句柄稳定裁决，`Source` 和 `CasterHouse` 成对保存。来源死亡后地格仍继续到期，实体来源因代际失效而跳过，阵营归属仍保留。存活来源继续参与伤害倍率、护甲和事件流程。[刷新与来源快照](../crates/engine-sim/src/tile_effects.rs)

若 `f` 帧施加、`Duration=d`，调度在 `[f,f+d)` 生效，首次到期为 `f+Interval`。间隔大于或等于持续时间时无脉冲。每次到期在移动后通过共享 `SpatialIndex` 查询精确地面格，并按实体实际定点坐标确定所属格；查询复用与武器和范围伤害相同的地图边界裁剪。占用实体绑定为主体和 `Target`，存活且代际有效的来源绑定为 `Source`。地格信号产生的命中先于实体计时器结算。

状态以按需页保存，仅活动格和类型含记录。每条记录有一个可直接重排的期限节点，刷新立即更新堆，最后一条移除后释放该页。每帧最多处理 4,096 个到期节点，超额通过 `tile_effect_diagnostic()` 报告并按期限、格索引和类型 ID 继续排队。到了处理机会时，已过期的记录直接移除，有效的记录至多触发一次并从实际处理帧开始下一间隔。积压期间，`active_tile_effects()` 包含等待移除的记录。地格候选另有每帧 65,536 次工作预算，格访问和候选访问均计入；预算不足时不派发该节点的部分候选，保留该节点供下一帧重试。

每帧最多接收 16,384 次地格应用处理，同时保留至多 65,536 个格与类型组合。超出应用预算或组合容量时，分别记录 `TilePlacementLimit` 或 `TileCapacityLimit`，舍弃违例桶的全部写入。容量计算将同格同类型的新申请合并，已存在的地格状态仍可刷新。上述数值是工作和存量上限。

到期帧、下次脉冲帧、堆唤醒帧、来源快照和类型按规范顺序计入状态哈希。帧内在移动和弹丸推进之后、挂起命中结算之前处理地格信号。普通实体信号和状态脉冲依次在自动武器结算之后执行。[帧内阶段](primitive-contracts.md#公共编译和执行边界) · [当前录像版本](../README.md#工作区与验证)

## 500 帧战斗录像

[战斗原稿](../crates/engine-client/tests/fixtures/m2-combat-500.ini) 以 INI 配置自动即时武器、抛物线投射物、护盾吸收及延迟恢复、地格脉冲和免疫实体。[执行与录像验收](../crates/engine-client/src/bin/support/m2_combat.rs) 直接编译该原稿，检查源于 INI 的意外事件诊断时定位到节和行。

```powershell
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- record-synthetic m2-combat-500 combat.vareplay
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- verify-synthetic m2-combat-500 combat.vareplay
```

即时武器使目标生命从 100 降到 75。投射物飞行时另一目标仍有 100 点生命。到达后，串联阶段依次结算命中、释放投射物、用原事件的 `Source` 标记发射者，目标剩 55 点生命。护盾实体初始生命 250、地格脉冲后为 230，录像第 200 帧再次命中后生命 200 且护盾为 0。500 帧时护盾恢复至 150，免疫实体保持 300 点生命，两个地格效果按期消失。新进程逐帧比较 [500 个哈希](../crates/engine-client/tests/fixtures/m2-combat-500-hashes.txt)。回归把第 200 帧的计数增量改为 0，要求前 199 帧一致，第 200 帧首次分歧。

历史 V17 验收末帧为 `add58332fdad51b6`。当前 V19 战斗录像使用规则 V14 与状态 V21，末帧为 `214baa6765d56674`。Windows 与 Linux CI 均在独立进程录制和读回这一场景。新版战斗预设另由纯 INI 测试覆盖。[历史 V17 CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/46696391221) · [V19 PR](https://github.com/YuriPlanet/vera-atomic/pull/33) · [状态与战斗预设](status.md)
