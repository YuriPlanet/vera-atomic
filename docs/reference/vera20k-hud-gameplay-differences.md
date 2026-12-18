# VERA Atomic 与 VERA 20K 表现差异审查（三）：终局呈现、战绩与对局管理

> **持续审查文档・第三册**
> 查证日期：2026-12-18。基线同
>
> [第一册](vera20k-ui-mouse-differences.md)
>
> ：
>
> `vera-atomic`
>
>
>
> `main`
>
>  @
>
> `23ee3fc0`
>
> ，只读参考
>
> `vera-mod-base`
>
>  @
>
> `2b49b6823`
>
> 。前两册已覆盖局内 UI / 鼠标（见第一册）与世界渲染 / 音视频（见
>
> [第二册](vera20k-world-presentation-differences.md)
>
> ）；本册只补
>
> **对局结束、战绩账本、终局流程、存档 / 读档 / 回放入口**
>
> ，以及首册尚未展开的 HUD 辅助显示细节，不重复既有结论。

## 0. 方法与口径



* 与上两册相同，结论来自源码、INI 与仓内文档的静态只读比对，**未新跑实机、离屏或双进程对照**。涉及真实退出流程、输入封锁与观感的项目标为 “待运行时确认”。

* 本文件只写仓内相对路径；Base 路径写作 `vera-mod-base:<仓库内路径>`。

### 一眼结论



| 级别     | 结论                           | 分类                  | Atomic 现状                                                                                                           | VERA 20K 参考                                                                                                       |
| ------ | ---------------------------- | ------------------- | ------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| **P1** | **对局结束只有一条文字横幅，没有原版胜负卡与结算页** | 核心缺口                | 仅在画面顶部 26px 处画 `VICTORY` / `DEFEAT` 文字条，与 `PAUSED` / `RECORDING` 共用同一画法                                             | 胜负先出 `GRFXTXT.SHP`/`PAL` 居中卡（或自定义卡），停留后进入终局计分对话框 `0x108`：耗时、玩家、Kills、Losses、Built、Score 表与 `Continue` 按钮          |
| **P1** | **缺少可供结算读取的战绩账本**            | 核心缺口 / 仿真前置         | `engine-sim` 的 `House` 只有标签与计数器；未发现 `MatchStatistics`、击杀 / 损失 / 建造统计或 `House::score` 账本                             | `HouseState` 持有 `MatchStatistics`（单位 / 建筑击杀、损失与成功生产计数）与 `economy.score`（矿款入库、击杀、占领计分）；结算读取所有参战方                   |
| **P1** | **终局流程没有闭环：横幅出现后无结果页、无自动收尾** | 核心缺口 / 待运行确认        | 未见以结局为条件自动停帧、封锁玩家输入或弹出结算；玩家需自行 `Esc` 打开现有设置浮层再 `Exit`                                                               | 胜负卡停留后自动切入结算页；结算页唯一 `Continue` 结束后走场景退出，回到壳层 / 外部启动器；本机暂停菜单另有完整退出与中止确认                                            |
| **P2** | **没有存档 / 读档 / 客户端回放入口**      | 后续里程碑（M11-2 / M12）  | 无 `Save Game` / `Load Game` / `Delete Game`，无对局回放播放器；仅 `--record PATH` 导出 `.vareplay` 与 `F9` 现场包 `session.vareplay` | 暂停菜单提供 Load/Save/Delete（按模式启用）；Base 有回放播放状态、失败 / 结束提示与战役重试确认；VERA 的中止对局也会进入结算页                                    |
| **P2** | **没有阵营胜负美术、结算背景与终局主题音乐**     | Base 扩展 / M11-4     | 结算相关仅有文字与既有胜负 EVA 音效；播放列表保持不变，无终局切歌                                                                                 | 原版有 `GRFXTXT` 与 `SCORE` 主题；Ares `[Side]` 可配胜负文字图与结算背景 / 主题；VERA `[EndGameScreens]` 按国家配胜负卡、结算背景与主题音乐，并支持分页与指挥官片等待 |
| **P2** | **HUD 辅助显示仍未对齐**             | Base 扩展示意 / 部分待 M10 | 无超武 / 停电计时队列、无 `ConvenienceHelp` 维修 / 装填倒计时、无 `RelationColors` 关系色切换、无 `HealthBars=1/2` 模式                          | 原生右下角 Scenario/Super/Blackout 计时与 VERA 建筑上计时；便捷帮助行；`Alt+A` 关系色；血条显示模式                                             |
| **—**  | **已经存在的结果反馈**                | 非缺口                 | 已有权威 `HouseOutcome`、胜负 EVA 一次边沿、`PAUSED`/`RECORDING` 提示、`F9` 诊断留存；对局内资金 / 电力 / 生产时钟 / 就绪闪烁已有                        | 见 “对等与易误报”                                                                                                        |



***

## 1. 终局呈现逐项对照（P1）

### 1.1 Atomic：只有顶部文字条

`crates/engine-client/src/window/outcome.rs` 是当前唯一的终局 / 暂停 / 录像画面绘制者：



* `label()` 把 `HouseOutcome::Victorious` 映射为 `"VICTORY"`、`Defeated` 映射为 `"DEFEAT"`；`Active` 或 `None` 不显示。`paused` 和 `recording` 在没有结局时分别显示 `"PAUSED"` / `"RECORDING"`，并且暂停优先于录像。

* `draws()` 用 `SidebarDraw::Rect` 画一块深色底，再用 `SidebarDraw::Text` 画文字；`top = 26.0_f32.min(...)`，宽度按文字长度和 1–3 倍字体缩放计算后居中。胜利为浅绿文字、失败为浅红文字，没有 SHP 美术、没有阵营色、没有居中战场大卡。

* `loop_events/redraw.rs` 只在每帧把 `outcome::append(...)` 追加到几何层；`window/audio.rs` 把 `Active → Victorious/Defeated` 的边沿映射为 `AudioEvent::Victory` / `Defeat`。除此之外未发现终局专用流程：没有结果模型、没有计时停留、没有 `Continue`、没有结束后关闭 / 切换对局的行为。

* **输入与仿真**：AI 在 `session/ai.rs` 中只在 `house_outcome == Active` 时下令；`visuals/animation/gestures.rs` 等也以 `Active` 为条件停止新欢呼。但窗口侧的命令分发与主循环未发现按 `LOCAL_HOUSE` 结局阻断玩家操作或停止步进的代码。因此败局 / 胜局后很可能仍停留在可操作、仍在推进的战场上，只有顶部文字和 EVA——**需要运行时确认**，但无论如何都缺少 “对局已结束并进入结算” 的明确收尾。

### 1.2 Base：胜负卡 + 终局计分页 + 退出



* **原版胜负卡**：`vera-mod-base:src/app/presentation/outcome_banner.rs` 读取 `GRFXTXT.SHP` / `GRFXTXT.PAL`（`STOCK_IMAGE`/`STOCK_PALETTE`），按原版槽位在战术视口居中显示，侧栏与雷达不被盖住；`AppState` 通过 `LocalOutcome` 决定胜 / 负帧。Ares `[Side]` 的 `GraphicalText.Image=`/`Palette=` 可分别替换图片与色板，解析失败时各自回退原版素材。

* **停留与过渡**：`app/match_runtime/sim_tick.rs` 在本地结局确定后先启动 `ScenarioExitCascade::start_holding_banner(...)`，让胜负卡停留 `BANNER_HOLD_MS`，然后把目标切到结算页。`OutcomeBannerPresentation` 用 `last_presented` 记录最后一帧战场上的结局，配合 `hold_on_exit` 决定退出前是否还需要再保持卡面。

* **终局计分页**：`vera-mod-base:src/ui/score_shell.rs` 明确实现原版 `ScoreDialog__Run`（对话框族 `0x108`）：


  * 表头为 **Player / Kills / Losses / Built / Score**，上方有对局耗时行（原生上限 `99:59:59`），行内按玩家着色，Kills/Losses/Built/Score 单元格以 kind-1 逐项显现；

  * 右侧是 `Continue` 按钮（`GUI:Continue`，提示键 `STT:MPScoreButtonContinue`），没有键盘快捷键直接关闭对话框，只能通过该按钮确认；

  * 背景由本地阵营的计分美术（`Side` 的 `MultiplayerScore.*` 或 `[EndGameScreens]` 的 `Score*Art`/`Palette`）提供；进入时启动计分主题（原版 `SCORE` 或配置的 `ScoreVictoryMusic`/`ScoreDefeatMusic`）；

  * VERA 在 `build_score_screen_model` 中把全部参战方行交给分页模型处理，超过原生 8 个槽位也能翻页（`RowPage`），不截断到 8 行。

* **中止与提前退出**：`app/input/pause_menu.rs` 与 `ui/pause_menu.rs` 的暂停菜单按对局模式提供 `Resume`、`Load Game`、`Save Game`、`Delete Game`、`Game Controls`、`Abort Mission`（二段确认，包含离开 / 毁坏后离开 / 重启 / 观战等分支，具体按钮随模式启用）。VERA 在本地遭遇战主动中止时也会构建 `build_aborted_score_screen_model`，先给 “你离开了战斗” 结算页再到退出目的地（这是 VERA 行为，不是原版必需）。

* **结论**：Atomic 的 `outcome.rs` 只是**状态横幅**，不是 Base 原版终局体验的等价物。即使暂不做 VERA 的自定义结算页，原版 Skirmish 的 “胜负卡停留 → 五列计分表 + Continue → 退出对局” 仍属普通对局闭环的一部分，建议列为 P1。

**依据**：`crates/engine-client/src/window/outcome.rs`、`crates/engine-client/src/window/loop_events/redraw.rs`、`crates/engine-client/src/window/audio.rs`、`crates/engine-client/src/window/display.rs`、`crates/engine-client/src/session/ai.rs`；`vera-mod-base:src/app/presentation/outcome_banner.rs`、`vera-mod-base:src/ui/score_shell.rs`、`vera-mod-base:src/app/match_runtime/sim_tick.rs`、`vera-mod-base:src/app/in_game.rs`、`vera-mod-base:src/app/input/pause_menu.rs`、`vera-mod-base:src/ui/pause_menu.rs`、`vera-mod-base:docs/ini-end-game-screens.md`。



***

## 2. 战绩与分数账本缺失（P1）



* **Base 真实持有结算所需数据**：


  * `vera-mod-base:src/sim/house_state.rs` 的 `MatchStatistics` 保存 `units_killed`、`buildings_killed`、`units_lost`、`buildings_lost` 与 `built`（成功落位建筑与交付单位的累计，`DontScore=` 类型除外）；`HouseState::stats()`/`stats_mut()` 是唯一所有者，建造、摧毁等提交在仿真内更新它。

  * `vera-mod-base:src/sim/economy.rs` 的 wallet 另有 `score: i32`，注释明确 “refinery deposits, kills and captures add to it, and the score screen reads it”；`add_score` 只在仿真内写入，和现金余额分开。

  * 结算构建 `sim_tick::build_score_screen_model` 遍历所有 House 的 stats、队控 / 归属与 elapsed clock，生成包含所有玩家（含 AI）的 `ScoreRow`；因此观战 / 敌方行不是靠客户端可见事件拼出来的，而是权威统计。

* **Atomic 没有对应账本**：`crates/engine-sim/src/core/storage.rs` 的 `House` 仅含 `tags`、`counters`、`changed_counters`；`crates/engine-sim/src/world/house_outcome.rs` 只保存 `HouseOutcome` 三态；全仓未发现 `MatchStatistics`、`House::score`、击杀 / 损失 / 建造累计字段。规则作者目前最多用自定义效果在特定事件上自建计数器，但这不等于内建的、按所有实体死亡 / 建筑完成 / 矿款入库自动归属的结算统计。

* **后果**：只补一张结算界面并不能填出 Base 等价的五列。需先决定产品口径：

1. 若结算页要显示**全部玩家行**（Base 默认），就必须在仿真侧增加只读战绩账本，随快照 / 回放一起保存，且不能改变任何战斗结算；或定义可重算的确定性派生状态。

2. 若只显示**本玩家行**，可由客户端根据已获授权的提交事件累计，但敌方行的 Kills/Losses/Built/Score 与 “全局面貌” 将不存在，且不能偷读未见敌人信息；这是与 Base 不同的产品定义，需要明说。

3. 计分规则（矿款入库、击杀、占领得分）和 `Built` 的分类（步兵 / 载具 / 飞机 / 建筑）应集中定义，不散落成 UI 特判；若多数 Mod 使用原生统计，可做成通用引擎能力而非特定兵种字段。

**依据**：`crates/engine-sim/src/core/storage.rs`、`crates/engine-sim/src/world/house_outcome.rs`、`crates/engine-sim/src/lib.rs`；`vera-mod-base:src/sim/house_state.rs`、`vera-mod-base:src/sim/economy.rs`、`vera-mod-base:src/ui/score_shell.rs`、`vera-mod-base:src/app/match_runtime/sim_tick.rs`。



***

## 3. 终局输入、暂停与退出流程（P1 / 待运行确认）



* **Atomic**：`SettingsOverlay` 中 `Exit` 只有 `LEAVE MATCH?` 文字确认，确认后退出进程（见第一册 §3.2）。对局结局不会自动弹结算，也不接管鼠标 / 键盘；`outcome.rs` 的 `VICTORY`/`DEFEAT` 与 `PAUSED`/`RECORDING` 共用顶部条，暂停菜单仍可叠加在战场上。由于这是外部 CnCNet `-SPAWN` 拉起的局内客户端，**退出回外部启动器 / 大厅**本身属于产品边界，不应要求在 Atomic 内建大厅；但 “终局后在自己进程里展示结算并让玩家确认再退出” 仍是局内可以负责的部分。

* **Base**：结局 / 主动中止都经 `ScenarioExitCascade` 先保留战场画面与卡 / 音，完成后交给场景退出目标：本地遭遇战到结算页，战役到战役结算 / 重试确认，联机上报给 Match 结束流程。暂停菜单负责 `AbortConfirm`；`InGameMenuState` 还包含 `Keyboard`、`Sound` 子页。重载、退出和计时器在 `scenario_exit.rs` / `frame_pacer.rs` 有专门的挂起与收尾，避免终局瞬间出现半帧或跳过胜负音。

* **判断**：Atomic 需要补的是**终局状态机**：结局确认 → 保持若干逻辑 / 墙钟时间与胜负音 → 结果页（Continue）→ 明确退出或交给外部启动器；同时决定终局后是否冻结仿真与禁用玩家命令。不要在 UI 层单画一个按钮绕过对局状态；输入封锁与仿真推进属同一对局生命周期决策。当前 “只有文字、没有收尾且可能继续操作” 的行为会直接削弱胜利 / 失败的结束感。



***

## 4. 存档、读档与回放入口（P2，后续里程碑）



| 维度         | Atomic                                                                                                                                                                          | Base                                                                                                          | 判断                                                                       |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| 对局内存档 / 读档 | 未见 `Save Game` / `Load Game` / `Delete Game` 按钮或热键；快照与存档格式按 `docs/roadmap.md#m11-2` 尚未实施                                                                                        | 暂停菜单有 `Load Game` / `Save Game` / `Delete Game`（按当前模式、联机与战役状态启用）；Base 有完整原生存档 UI 与重载路径                        | 属 M11-2 前置，不单列为 UI 漏做；接口就绪后再补菜单与槽位                                       |
| 录像 / 回放    | 启动参数 `--record PATH` 导出 `.vareplay`（等待首个命令后才开始，零帧会报错）；默认启动 `start_persistent_recording()` 供 `F9` 现场包保存 `session.vareplay`；显式录制时画面顶部显示 `RECORDING`；客户端未见回放查看器 / 播放控制，回放验证主要走无头入口 | `sim/replay.rs` 有回放播放状态；暂停 / 结束 / 失败在消息区显示 `Replay` / `Replay ended` 等通知；战役退出有 “是否重玩任务” 确认；VERA 诊断记录可校验回放末帧哈希 | 回放 “录制” 已可用且具备确定性校验，“查看 / 载入 / 暂停 / 倍速回放” 的玩家界面未做，归 M12 联机 / 回放终验或独立回放工具 |
| 主动中止       | `SettingsOverlay → Exit` 的 `LEAVE MATCH?` 确认，随后退出进程                                                                                                                             | `Abort Mission` 二段确认，按模式可离开、重启场景或转入观战；VERA 还会先本地结算                                                            | 产品边界不同：Atomic 退进程符合 CnCNet 拉起模型；若保留 External launcher，结算页可先展示再退出         |
| 录制提示与状态    | 仅显式 `--record` 时 `recording=true` 显示顶部文字；后台持久录像不提示；暂停优先于录像文字                                                                                                                    | 回放模式有消息区提示，录制 / 诊断由调试入口与回放状态管理；正常游戏不挂常驻录像条                                                                    | 不算核心缺口；注意以后补回放时别把 `RECORDING` 与 `PAUSED`/`VICTORY` 继续挤在同一个文字条里           |

**依据**：`crates/engine-client/src/window/launch.rs`、`crates/engine-client/src/window/outcome.rs`、`crates/engine-client/src/window/bug_report.rs`、`crates/engine-client/src/session.rs`、`docs/roadmap.md#m11-2`、`docs/roadmap.md#m12-1`；`vera-mod-base:src/ui/pause_menu.rs`、`vera-mod-base:src/app/input/pause_menu.rs`、`vera-mod-base:src/ui/messages.rs`、`vera-mod-base:src/app/match_diagnostics.rs`、`vera-mod-base:src/sim/replay.rs`、`vera-mod-base:src/app/in_game.rs`。



***

## 5. 首册 HUD 辅助显示补记（P2 / Base 扩展）

以下四项在第一册 §8 与易误报清单中已点过名称，此处只补核对到的可观察规格，避免后续重复排期：



1. **超武 / 停电计时队列**（M10-5）：Base `app/presentation/super_timers.rs` 在战术视口右下角按原版 `TacticalClass::DrawTimer` 画三类行 ——`Scenario` 行、每个可计时超武行（按类型 `UIName`，支持 Ares `SW.TimerVisibility`）、每个 House 的 `Blackout`（停电遮罩）行；`mm:ss`/`h:mm:ss` 字体格式、就绪闪烁、Ares 下仅显示获准行。VERA 另加 `CompactSuperTimers` / `GroupedSuperTimers` 与建筑上 `SuperweaponBuildingTimers`（`*` 标记正在自充能的建筑、迷雾与可见性过滤）。Atomic 目前只有通用控件 `Timer` 的 3px 黄条 / 文字进度（`window/hud/draw.rs`、`sidebar/`），无三类队列、无格式与分组 / 折叠；待超武规则落地时一起做，不要先画空行。

2. `ConvenienceHelp`**&#x20;便捷帮助**：Base `docs/convenience-help.md` 明确定位为纯信息增强，当前包含**维修中友方单位 / 建筑的出耗尽时间**与**装填中建筑的再次开火时间**两行，只对本方与盟友对象显示，避免透露敌方情报；开关在 Options→Interface 与 `Ctrl+Alt+H`，持久化在 `VERA.INI`。Atomic 未发现对应行；当前选中 / 悬停血条与维修搬运图标已有，不混淆为 “没有维修反馈”。

3. `RelationColors`**&#x20;关系色**：Base `docs/relation-colours.md` 默认 `Alt+A` 循环关系色，把单位 / 建筑、放建筑时的轮廓、弹体、雷达点和编队标记改成敌红友绿等（中立方保留原色），但**侧栏、结算页、消息区、旗帜与菜单保留真实颜色**（`MatchPresentationState::rebuild_relation_color_map`，`RELATION_*` 在 `rules/house_colors.rs`）。Atomic 仅按 House / 观察者 remap，无关系色模式与 `Alt+A` 入口。

4. **血条显示模式**：Base `docs/health-bars.md` 的 `[VERA] HealthBars=` 支持 `0` 仅选中 / 悬停、`1` 可见对象全显、`2` 仅受损可见对象全显；`0` 是原版行为。Atomic 已有专用 `[HealthBar:*]` 与部分通用 Fallback（未配置模板受损时仍会画通用条），但没有模式 1/2 开关与选项页持久化；这不是 “Atomic 没有血条”。

* **判断**：四项均为 Base/VERA 选配或随 M10 倒计时落地，不列普通核心缺口；其中 `ConvenienceHelp` 与 `RelationColors` 只需表现层状态与配置入口，若要做 M11-4 收尾，成本低于超武计时队列。**依据**：`crates/engine-client/src/window/hud/draw.rs`、`crates/engine-client/src/window/visuals/gauges.rs`；`vera-mod-base:src/app/presentation/super_timers.rs`、`vera-mod-base:src/app/presentation/ui_overlays.rs`、`vera-mod-base:docs/convenience-help.md`、`vera-mod-base:docs/relation-colours.md`、`vera-mod-base:docs/health-bars.md`。



***

## 6. 对等与易误报清单



1. **Atomic 并非没有任何终局反馈**：`HouseOutcome` 已有权威三态，顶部文字横幅在暂停与终局时均显示，胜负 EVA 有边沿触发，`RECORDING` 也会显示。缺的是原版级胜负卡、计分页、数据账本与结束流程，不要写成 “完全看不到输赢”。

2. **Base 计分页并非战役专属**：原版 Skirmish 的胜 / 负同样进入 `ScoreDialog 0x108`；只有地图 `SkipScore`、战役 / 联机 / 合作等模式各自走不同目标。Atomic 不能把它归为 “战役壳层所以不做”。

3. **VERA 的中止结算与自定义&#x20;**`[EndGameScreens]`**&#x20;是扩展**：原版中止不保证出结算页；VERA 增加 “主动中止也先结算”、自定义国家胜负卡 / 背景 / 音乐、分页超过 8 行与指挥官片等待（`docs/ini-end-game-screens.md`）。这些是 M11-4 / 后置选配，不要与 “原版五列计分页” 混为同一个优先级。

4. `[Side]`**&#x20;计分美术 / 主题主题并非完全原创**：Base 的 Ares 兼容支持 `[Side] MultiplayerScore.Background/Bars/WinTheme/LoseTheme` 与 `GraphicalText.Image`，原版只带固定 `GRFXTXT` 与 `SCORE`；记录来源归属时不要把 Ares 键算成 VERA 新扩展。

5. **对局内已有读数不要误报**：Atomic 的资金数字 / 滚动跳字、电力柱闪烁、`demand/supply`、生产时钟、暂停 / 就绪、`CreditUp`/`CreditDown` 音效、选中 / 悬停血条与 Pip、建筑维修 / 断电图标均已在第一册验证；本册只指 “结算账本与终局流程” 和 VERA 辅助项，不要重复要求已有读数。

6. **存档、观察者、回放查看归后续里程碑或产品边界**：Atomic 的 `--record` / F9 已提供确定性 `.vareplay`；CncNet `-SPAWN` 下退出回外部启动器属于边界；存档 / 读档（M11-2）、观察者条（M12）、超武计时（M10-5）按既有排期推进，不因本册出现就单独催工。

7. **胜利 / 失败音乐主题**：第二册已核对 Atomic 只有固定 playlist、无 `THEME`/`SCORE` 生命周期；本册不重复展开，只指出终局场景下缺少对应的主题切换。



***

## 7. 建议的后续行动（按收益排序）



1. **确定终局产品口径并补对局结束状态机（P1）**：先拍板是否要原版级 “胜负卡停留 → 结算页 → Continue / 退出”，以及终局后是否冻结仿真、封锁命令、继续播放 EVA / 音乐；把暂停、录像提示、终局从同一个顶部文字条里拆出来，终局应有独立表现与流程。

2. **补通用战绩账本（P1）**：若采用 Base 式五列全玩家结算，先在仿真侧定义只读 `MatchStatistics` 等价账本（击杀 / 损失 / 各类建造数）与分数来源（矿款入库、击杀、占领），随快照 / 回放保存并写纯 INI 规则回归；不要为了 UI 偷读未见敌人或散落兵种特判。若只做本方行，也要在文档明确这是简化口径。

3. **原版终局界面（P1）**：实现胜负卡资产槽（纯表现，支持缺图回退）、五列计分表 + 耗时 + Continue、结果退出路径；第一版可只做原版槽位，`[EndGameScreens]` / `[Side]` 自定义图与主题、分页与指挥官片留作 M11-4 选配，避免一步堆成巨型壳层。

4. **暂停菜单与存档 / 回放入口（P2，随 M11-2/M12）**：在快照 / 存档接口落地后补暂停菜单的 Load/Save/Delete 与中止确认；回放查看器与 `.vareplay` 播放控制等联机 / 回放格式稳定后统一做，不在当前阶段先造空按钮。

5. **VERA HUD 辅助项排期（P2，M11-4）**：把 `ConvenienceHelp`、`RelationColors` 与 `HealthBars=1/2` 归入同一批纯表现选配；超武 / 停电计时队列跟 M10-5 的超武规则一并实现，并复用现有 `Timer` 控件而非另造 HUD 管线。

6. **运行时验证清单（尚未执行）**：本地 1v1 灭掉敌方或己方全灭后，看顶部 `VICTORY`/`DEFEAT` 是否自动停帧、是否还能框选 / 下令、AI 是否完全停下、EVA 是否只播一次；按 `Esc→Exit` 的退出确认与外部 CnCNet 启动器返回是否正常；`--record PATH` + `--frames N` 生成 `.vareplay` 与 `F9` 现场包内容；匹配结束 / 中止时核对音乐是否持续与 UI 焦点；后续补结算页后对照 1/2/8+ 玩家行、长对局耗时、`SkipScore`、胜 / 负与平局 / 中止分支。



***

## 8. 后续分册

前七册已覆盖：局内 UI / 鼠标交互（[第一册](vera20k-ui-mouse-differences.md)）、世界渲染 / 战场视效 / 音视频（[第二册](vera20k-world-presentation-differences.md)）、终局 / 战绩 / 对局管理与辅助 HUD（本册）、外部适配与总表（[第四册](vera20k-boundary-and-open-items.md)）、文字本地化与战场辅助指示（[第五册](vera20k-text-and-world-indicators.md)）、小地图 / 战术雷达专题（[第六册](vera20k-minimap-differences.md)）、鼠标输入与光标专题（[第七册](vera20k-mouse-input-differences.md)）。下一轮继续只读核对并另起：



* **第四册（已建立）：**[外部适配、边界复核与未闭环清单](vera20k-boundary-and-open-items.md)—— CnCNet `-SPAWN`、`spawn.ini`、观察席与局内边界复验，分册缺口 / 待验证 / 刻意边界总表。

* **第五册（已建立）：**[文字字体、本地化与战场辅助指示](vera20k-text-and-world-indicators.md)—— 文字整形 / 字体回退与多语言目录、径向范围圈、选中建筑状态与产物图标、控制连线 / 飘字及电条 / 括号 / Pip 复核。

* **第六册（已建立）：**[小地图 / 战术雷达专题复核](vera20k-minimap-differences.md)—— 雷达底图与 overlay 动态格、原生几何 / shroud 高度、对象 tracker 与可见性、17 类雷达事件与 Space 环、外壳开合 / 音画、点击与 Mini 光标 / 信标，以及 HdRadar / 干扰器 / FreeRadar。

* **第七册（已建立）：**[鼠标输入与光标专题复核](vera20k-mouse-input-differences.md)—— OS 硬件光标/帧内软件光标、焦点与锁定、左右键状态机、选择与敌友点按、右键拖屏/边滚/滚轮/中键、UI 捕获与生产格时机、编队线与编队锁定。

## 修订记录



* 2026-12-18：建立第三册；固定 Atomic `23ee3fc0` / Base `2b49b6823`；确认 Atomic 终局只有顶部文字横幅且无 `MatchStatistics`/ 计分账本，补齐 Base 胜负卡、计分页、中止流程、存档 / 回放入口与四项 VERA HUD 辅助项的只读源码对照。续建[第四册](vera20k-boundary-and-open-items.md)、[第五册](vera20k-text-and-world-indicators.md)与[第六册](vera20k-minimap-differences.md)。

* 2026-12-18：同步[第七册](vera20k-mouse-input-differences.md)（鼠标输入与光标专题复核）分册入口。