# 通用地格效果基线

运行时验收直接编译 [tile-effects.ini](../crates/engine-sim/tests/fixtures/tile-effects.ini) 和护盾叠层 [tile-shield-overlay.ini](../crates/engine-sim/tests/fixtures/tile-shield-overlay.ini)，行为见 [地格测试](../crates/engine-sim/tests/tile_effects.rs) 与 [录像测试](../crates/engine-net/tests/tile_effects_replay.rs)。它们验证通用持续地格伤害，不宣称原版辐射兼容。

`[TileEffect:X]` 声明正整数帧 `Duration`、`Interval` 和具名 `Signal`。到期向当前占用实体派发 `OnCustomSignal`，由 INI 配置条件、弹头和效果。`Eff_ApplyTileEffect(Self|Source|Target,X)` 向所选实体当前格提交调度。仿真初始化检查地图、选择器和信号订阅。

## 元逻辑准入

1. 辐射用地格到期信号、免疫标签条件和伤害效果组合。修理区使用同一信号和负伤害，检查点使用标签和计数器效果，测试覆盖这三种组合。
2. 地格调度字段只声明期限、间隔和信号，免疫条件及数值参数使用既有 INI 规则。
3. 三种组合复用同一份稀疏到期索引和占用查询，替换信号接收规则即可切换玩法。
4. 新增的底层能力是跨占用者、跨来源生命周期的地格到期作用域。实体计时器随实体销毁清理，地格调度保留其占用及到期语义。地图与调度查询按组件执行，到期且有占用时才派发规则。

同一格同一类型只保留一份状态。正常刷新延长到较晚的到期帧且不重置原有节拍；旧效果在到期帧或之后刷新时作为新周期，从该帧起重新计算。原有多个来源按代际句柄的稳定最小值选取；过期后的新周期重新选源。效果不随来源死亡而消失；每次结算时若来源句柄已失效，则以无来源伤害结算，绝不绑定复用槽中的新实体。存活来源仍进入现有伤害倍率、护甲和事件流程。

若 `f` 帧施加、`Duration=d`，调度在 `[f,f+d)` 生效，首次到期为 `f+Interval`。间隔大于或等于持续时间时无脉冲。每次到期在移动后查询格子占用，并用实体实际定点坐标复核。占用实体绑定为主体和 `Target`，存活且代际有效的来源绑定为 `Source`。地格信号产生的命中先于实体计时器结算。

状态以按需页保存，仅活动格和类型含记录；每条记录在最小堆中恰有一个期限节点，反复刷新不积累旧节点，最后一条移除后释放该页。每帧最多处理 4096 个到期节点；超额会暴露 `tile_effect_diagnostic()` 并按期限、格索引和类型 ID 继续排队。延迟的记录在下次处理时若已到期则直接移除，不追补已错过的伤害；未到期时至多结算一次并以实际处理帧开始下一间隔。在预算积压期间，`active_tile_effects()` 包含等待移除的已到期记录。数值是处理上限，不是 2 万实体的性能实测。

已记录的到期帧、下一 tick、堆唤醒帧、来源句柄和类型按规范顺序计入状态哈希。该分支预留规则编码 V9、仿真状态 V10、录像 V8；与前序武器和弹丸运行器合并后须重新生成并验证共同回放基准。集成时将 `advance_tile_effects()` 保持在移动与弹丸到达之后、伤害结算之前，并使实体到期事件仍在伤害之后执行。

## 500 帧战斗录像

[战斗原稿](../crates/engine-client/tests/fixtures/m2-combat-500.ini) 通过纯 INI 事件配置初始命中、护盾吸收及延迟恢复、地格脉冲和免疫实体；[执行与录像验收](../crates/engine-client/src/bin/support/m2_combat.rs) 直接编译该原稿。当前是 PR4/PR7 的脚本化冲击基线，自动武器和物理弹丸将在相关分支集成后扩展，不能以此宣称二者已经验收。

```powershell
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- record-synthetic m2-combat-500 combat.vreplay
cargo run -p engine-client --no-default-features --features app --bin vera-headless --locked -- verify-synthetic m2-combat-500 combat.vreplay
```

录制检查初始生命 250、脉冲后生命 230、护盾先恢复到 10 再恢复到 20、录像第 200 帧再次命中后生命 200 且护盾 0、500 帧时护盾 150，免疫实体保持生命 300，两个地格效果按期消失。独立重放逐帧比较 [500 个哈希](../crates/engine-client/tests/fixtures/m2-combat-500-hashes.txt)；回归测试将录像第 200 帧的计数增量改为 0，断言首次差异恰为第 200 帧。该基准对应本分支版本，合并其他状态或编码变更后应在同一场景重新生成并复验。
