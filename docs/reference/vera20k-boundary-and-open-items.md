# VERA Atomic 与 VERA 20K 表现差异审查（四）：外部适配、边界复核与未闭环清单

> **持续审查文档・第四册**
> 查证日期：2026-12-18。基线同[第一册](vera20k-ui-mouse-differences.md)：`vera-atomic` `main` @ `23ee3fc0`，只读参考 `vera-mod-base` @ `2b49b6823`。本册收口外部启动/退出契约、观察席与 CnCNet `-SPAWN` 边界，并把前七册中“源码已确认缺口 / 仅待运行时验证 / 刻意边界”集中成可追踪清单。UI/鼠标见[第一册](vera20k-ui-mouse-differences.md)，渲染与音视频见[第二册](vera20k-world-presentation-differences.md)，终局与对局管理见[第三册](vera20k-hud-gameplay-differences.md)，文字本地化与辅助指示见[第五册](vera20k-text-and-world-indicators.md)，小地图/战术雷达见[第六册](vera20k-minimap-differences.md)，鼠标输入与光标专题见[第七册](vera20k-mouse-input-differences.md)。

## 0. 方法与口径

* 本册仍为源码、INI、仓内文档的静态只读比对，**未新跑实机、CnCNet 客户端、双进程或音频/截图捕获**；对外部启动器的真实行为结论以 `docs/reference/cncnet-and-testing.md`、两侧解析源码和现有测试为依据，标为“待运行时确认”的项不计已验收。

* 本文件只写仓内相对路径；Base 路径写作 `vera-mod-base:<仓库内路径>`。

### 一眼结论

| 级别 | 结论 | 分类 | Atomic 现状 | VERA 20K 参考 |
| --- | --- | --- | --- | --- |
| **P1（M12）** | **没有联机/观察席 `-SPAWN` 入口** | 后续里程碑 / 外部边界 | `spawn.ini` 只接受 `PlayerCount=1` 的本地人类加电脑槽；`PlayerCount>1`、`Tunnel`/`Relay`/`OtherN`、`IsSpectator`、`ForceMultiplayer`、`LoadSaveGame`、`Ra2Mode`、战役与期望版本键均显式报错 | Base 的 CnCNet 适配接收单机、战役、多人（含 `PlayerCount>1`/`[Relay]`）、房间团队、重连游标与网络观察者；多观察者/观战条与联机协议归 M12 |
| **P2** | **观察者侧栏只在夹具中存在** | 核心缺口 / 待 M12 | `window/hud/readout_tests.rs` 有 `#[ignore]` 的观察席底板/旗帜/耗时夹具，正常 `-SPAWN` 无法进入观察席 | `app/presentation/observer_strip.rs` 用各玩家名称、击杀、存活单位、资金替换建设侧栏，失败方行灰化，观察步显示耗时；原生最多 8 行，VERA 多观察者房间排除所有观察者 House |
| **—** | **`spawn.ini`/`RA2MD.INI` 解析并非“只有空壳”** | 对等 / 边界 | 已支持场景同目录加载、1 本地人类 + 0–31 AI、Side/Color、`HouseHandicaps`/`HouseCountries`/`HouseColors`/`SpawnLocations`/`HouseTeams`/联盟、Seed、Credits、UnitCount、GameSpeed 与 11 项对战开关；仅消费 `RA2MD.INI` 的窗口尺寸与三路音量，其余键列诊断 | Base 的 `frontend/cncnet_spawn.rs` 覆盖完整 CnCNet Spawner 契约（模式表、网络传输、战役、观察者、Ares 国家索引与可选身份）；Base 明确不加载原生存档与扩展 DLL |
| **—** | **`-SPAWN` 退出回外部启动器是产品边界** | 刻意边界 | 客户端无大厅/选图/主菜单壳；设置浮层 `Exit` 确认后退出进程，由 CnCNet 客户端收回控制；终局没有自动退出（见第三册） | Base 自带主菜单与场景退出目标：终局结算后回自己的壳层；Base 的退出还会淡出主题、清理雷达影片/指挥官片/超时空画面状态 |
| **—** | **启动画面、壳层与菜单不迁入** | 刻意边界 | 启动后直接进入局内窗口；无载入插画/进度条（见第二册）；窗口尺寸来自 `RA2MD.INI` | Base 有 `loading_screen_chrome`、主菜单、战役/遭遇战/LAN/互联网壳、指挥官片与设置页；这些按工程合同归外部启动器或 M11-4/M14 选配 |
| **待办** | **全系列运行时/手测尚未闭环** | 验证状态 | 四项缺口修复前无法运行时对照；当前不少“观感差异”只到源码可确认级 | 需按 §4 清单做一次正式离屏/双进程/实录验收，才能声称“100% 查清” |

---

## 1. CnCNet `-SPAWN` 与 `spawn.ini` 契约对照

### 1.1 Atomic 已实现且应认可的 L1 适配

`crates/engine-client/src/app/cncnet/mod.rs` 的 `parse()` 与 `docs/reference/cncnet-and-testing.md` 显示，Atomic 的本地启动不是简单占位：

* **边界与诊断**：从同目录 `spawn.ini` 读取 `[Settings] Scenario`（缺省 `spawnmap.ini`），拒绝带路径分隔符、盘符或流名的 Scenario，要求文件就在 `spawn.ini` 旁；`spawn.ini` 只接受单人类（`PlayerCount=1`），凡含 `Tunnel`/`Relay` 或 `Other*` 键即以“network launches require CnCNet L2”拒绝。`CampaignID`、带战役难度的 `IsSinglePlayer` 组合均明确报“campaign launches are not supported by this skirmish entry”。

* **已支持的对战输入**：本地人类 `Side`/`Color`；`AIPlayers=0..31` 与 `[HouseHandicaps]`/`[HouseCountries]`/`[HouseColors]`/`[SpawnLocations]` 的 `MultiN` 槽位；`[HouseTeams]` 与旧式 `[MultiN_Alliances]` 互斥；`Seed`（覆盖完整 32 位范围）、`Credits`、`UnitCount=0..20000`、`GameSpeed=0..6`（映射客户端 60/30/20/15/12/10 TPS，显式 `--tps` 优先）；11 项开关 `ShortGame`、`Bases`、`BridgeDestroy`、`Superweapons`、`BuildOffAllies`、`Crates`、`MCVRedeploy`、`FogOfWar`、`MultiEngineer`、`HarvesterTruce`、`AlliesAllowed` 原样读为开关。

* **显式拒绝而非静默忽略**：`ForceMultiplayer`、`LoadSaveGame`、`IsSpectator`、`Ra2Mode` 打开即报错；`[IsSpectator] MultiN=True` 报“spectator launches are unsupported”；`ExpectedVersion`、`ExpectedRulesDigest`、`ExpectedMapDigest`、`ReadMissionSection` 报不支持；未消费的 `[Settings]`/联盟/节与 `RA2MD.INI` 键进入 `unconsumed` 列表，随启动诊断可见，而不是默默当没看到。

* **`RA2MD.INI`**：只消费 `[Video] ScreenWidth/ScreenHeight`（默认 1280×800，范围 320×200..16384×16384）与 `[Audio] SoundVolume/VoiceVolume/ScoreVolume`（0..=1 有限值）；其余偏好项不读，留给外部客户端或后续选项系统。音量在 `AudioOutput` 中初始化 FX/EVA/Music 三通道，与第二册的固定 playlist 配合，无原生 `Theme`/`RA2MD` 主题键。

* **素材/规则入口**：`-SPAWN` 优先 `--pack`、`VERA_PACK`、可执行文件同目录与当前目录的 `atomic-pack/`，均不存在时退回内置极简规则；`VERA_ASSET_ROOT` 指向正版 YR 素材。地图由外部客户端生成，转换与未映射对象诊断由启动入口/离线转换承担；这条“局外选图、局内规则与表现”的分界符合产品合同。

* **判断**：L1 的输入面是完整且可诊断的，不应写成“`spawn.ini` 没接”或“不支持 AI 遭遇战”。真正未接的是**多人/联机/观察者/读档/战役**，它们本来就是 M12 或产品边界。

### 1.2 Base 的完整 CnCNet 适配边界

* `vera-mod-base:src/app/frontend/cncnet_spawn.rs` 文件头写明：它适配 CnCNet `yrpp-spawner` 与 `xna-cncnet-client` 的启动契约；允许 `PlayerCount=1` 的任意行本地人类、stock YR `MPModesMD.ini` 模式与战役，且 `PlayerCount>1` 或存在 `[Relay]` 时进入多人会话（`SpawnTransport::Direct`/`Relay`/`Tunnel`），包含 `Relay` 的 `GatewayUrl`、`Ticket`（观察票）、`AdmissionTimeout`、`ResumePings`/`ResumeCursor` 等重连参数。

* 对 `[IsSpectator]` 的规则是**按模式/网络条件**：`parse_with_modes` 的单机/离线路径拒绝 `IsSpectator=Yes`，但多人网络解析路径支持网络观察者（`cncnet_spawn_tests.rs` 的 `parse_network` 测试助手覆盖：可坐在 `MultiN` 槽观看人类或 AI 对战；`GameMode` 的策略必须允许 observers，观察者不能占队伍或起点）；`LoadSaveGame`、`ForceMultiplayer` 单机、`Ra2Mode` 等同样显式拒绝；`GameMode` 读取模式行并校验组队/观察者/人数限制；Ares 开关决定是否允许超出原生国家索引的自定义 Country 身份。

* **差异归因**：Base 的这套复杂度来自它同时是“完整游戏壳 + 联机客户端侧适配”；Atomic 当前把大厅、房间、观战协议、网络时钟都留给外部 CnCNet + M12 的 L2 适配。因此对比结论是：**Atomic L1 可正常单机自选图开战；与 Base 的差距集中在 M12 的联机/观察者会话，而不是 `spawn.ini` 基础解析**。

**依据**：`crates/engine-client/src/app/cncnet/mod.rs`、`crates/engine-client/src/app/cncnet/tests.rs`、`crates/engine-client/src/window/launch.rs`、`docs/reference/cncnet-and-testing.md`、`docs/roadmap.md#m12-1`；`vera-mod-base:src/app/frontend/cncnet_spawn.rs`、`vera-mod-base:src/app/frontend/cncnet_spawn_tests.rs`、`vera-mod-base:docs/spawn.md`。

---

## 2. 观察席与局内观察呈现

* **Atomic**：`-SPAWN` 对 `[Settings] IsSpectator=Yes` 与 `[IsSpectator] MultiN=Yes` 均报错；`window/hud/readout_tests.rs::retail_observer_strip_fixture_is_display_only` 带 `#[ignore = "requires retail observer art"]`，只验证 13 国旗帜条、观察席底板与 `02:05` 类耗时绘制，注释写明不开放观察席启动。窗口层有 `frame.observer` 选择、迷雾/输入门控、切观察者清活动脉冲与光束等机制，供测试、回放或后续联机观察使用，但没有玩家可进入的观察者启动路径。

* **Base**：`app/presentation/observer_strip.rs` 实现了观察者侧栏：
  * 显示条件为本地 House 是观察者，或本进程处于 watcher 的 observer step；`observer_houses()` 在联机/LAN 下按 House 数组顺序收集非 passive、非观察者的人类 House，最多 8 个，VERA 多观察者房间排除所有观察者 House。
  * 每一行包含玩家名（按玩家色显示，战败灰化）、Kills（来自 `MatchStatistics`）、存活单位数（`HouseTracking::observer_units`）与 Money；`observer_entries` 把这些值转成图标/文本行绘制在原来 cameo 区域。
  * 观察者 step 还显示对局耗时（第二册/第一册提到的观察席计时夹具即对应这类信息），并允许在玩家与观察者步骤之间切换视角。

* **判断**：Atomic 的观察视角在表现层已经有帧级隔离与清场规则，但**观察者侧栏数据、游戏入口和切换交互**未接通，且依赖第三册缺失的 Kills 统计与联机观察者权限（M12）。目前只做“观战条”而不先做观战会话/权限，会变成无法到达的 UI；应按 M12-1 一次性接通“观察者准入 → observer 视角与权限 → 侧栏行/耗时”，不要提前在单人遭遇战暴露假观察席。

**依据**：`crates/engine-client/src/app/cncnet/mod.rs`、`crates/engine-client/src/window/hud/readout_tests.rs`、`crates/engine-client/src/window/display.rs`、`crates/engine-client/src/window/minimap/fog.rs`、`crates/engine-client/src/window/visuals/beam_tests.rs`；`vera-mod-base:src/app/presentation/observer_strip.rs`、`vera-mod-base:src/ui/sidebar/mod.rs`、`vera-mod-base:src/sim/house_state.rs`、`vera-mod-base:src/app/frontend/cncnet_spawn.rs`。

---

## 3. 启动、退出与壳层边界复核

* **启动首帧**：Atomic `-SPAWN` 解析 `spawn.ini`/`RA2MD.INI`、装配规则与地图、预加载 HUD/视觉/音频后直接进入窗口；没有 Base 的 loading screen、主菜单、地图预览与进度条（第二册已记录）。窗口尺寸只由 `RA2MD.INI` 决定；`--pack`、`--assets`、`--map` 等参数为开发/验收入口。外部 CnCNet 负责选图、房间和启动参数，Atomic 负责进入后第一帧战场——这是明确的局内边界，不把缺少主菜单当作未完成。

* **退出**：Atomic 的暂停浮层只有 `Exit`（`LEAVE MATCH?` 确认），确认后退出进程，没有 Base 的 `start_quit_cascade`（先停主题 1000ms 淡出、retire 雷达通信/指挥官通信/超时空画面再退出）。由于 Atomic 没有自有主题/视频/超时空画面，也没有自有主菜单，退进程本身符合外部启动器约定；第三册提出的终局结算页应在进程退出前于局内显示，而不是依赖外部壳。若未来接入 Bink/主题音乐，退出前是否做淡出应作为表现选配，不阻塞单机闭环。

* **Base 侧壳与局内内容的分界**：Base 的 `app/in_game.rs`、`app/frame.rs`、`frontend/*` 把主菜单、设置、存档、战役、联机房间、计分、退出壳都放在同一进程；Atomic 按 AGENTS 合同只保留 `vera-client` 局内窗口和 `vera-headless` 无头入口，外部 CnCNet 承担大厅/房间/选图。**因此 Base 中下列内容明确不属于 Atomic 局内缺口**：外部大厅/账号/房间列表/选图菜单、战役菜单与过场壳、Mod 管理器、主菜单音乐主题过渡、`veraui` 局外主题编辑器、跨平台壳与更新器。它们若要保留体验差异，只能作为外部启动器的功能或 M11-4/M14 的明确选配。

**依据**：`crates/engine-client/src/window/launch.rs`、`crates/engine-client/src/window/loop_events/redraw.rs`、`docs/reference/cncnet-and-testing.md`、`AGENTS.md`；`vera-mod-base:src/app/in_game.rs`、`vera-mod-base:src/app/frame.rs`、`vera-mod-base:src/render/loading_screen_chrome.rs`、`vera-mod-base:src/app/frontend/cncnet_spawn.rs`、`vera-mod-base:docs/ini-end-game-screens.md`。

---

## 4. 前七册汇总：缺口、待验证与边界

### 4.1 源码已确认的普通对局缺口（按建议顺序）

| 优先级 | 缺口 | 所在册 | 归属/前置 | 关键路径 |
| --- | --- | --- | --- | --- |
| P0 | 局内聊天与输入行缺失 | 第一册 | M12 / 消息底座 | `window/controls`、`window/hud` 无聊天输入；Base `ui/messages.rs`、`app/input/chat.rs` |
| P0 | 外交面板只读 | 第一册 | 需受控同盟命令入口 | `window/controls`、`inspector`；Base `app/input/diplomacy.rs` |
| P0 | 规划模式只有临时折线、`Planning` 槽不可用 | 第一册 | 玩法/技能管线收敛 | `window/controls/tactical.rs`；Base `app/input/planning_mode.rs` |
| P1 | 地图预置 `[Smudge]` 不显示（官方图 1,885 条） | 第二册 | `engine-map` 保留 + 表现贴花 | `bin/vera-yr/maps/audit.rs`、`window/visuals/effects.rs`；Base `sim/smudge_grid.rs`、`render/smudge.rs` |
| P1 | 对局结束只有文字横幅、无计分页/战绩账本/终局收尾 | 第三册 | 先定统计口径，M10 后收口 | `window/outcome.rs`、`engine-sim/src/core/storage.rs`；Base `ui/score_shell.rs`、`sim/house_state.rs`、`app/presentation/outcome_banner.rs` |
| P1 | 伪装/原生隐形/特殊状态标记未对齐 | 第二册 | M10-5 | `window/visuals/cloak.rs`、场景包 `sidebar/allied.ini`；Base `sim/cloak_disguise.rs`、`render/draw_state.rs` |
| P1 | 伊文炸弹只有静态帧，无时钟与侧栏计时 | 第二册 | 与 M10-5 炸弹一起 | `visuals/soviet/roster.ini`；Base `ui_overlays.rs::HudBomb`、`sidebar_render.rs` |
| P1 | 普通音效无优先级抢占、无 `FShift`/`VShift`/`Delay` | 第二册 | 纯表现/音频配置 | `presentation/audio.rs`、`ini/audio.rs`；Base `audio/arbiter.rs`、`audio/sfx.rs` |
| P1 | EVA 单队列、无 `EvaType` 多类语义 | 第二册 | 纯表现/音频配置 | `presentation/audio.rs`、`session/audio_output.rs`；Base `audio/vox.rs`、`rules/sound_ini.rs` |
| P1 | 音乐固定四首播放列表，无随机/主题/曲库 | 第二册 | 表现层 + 主题/曲库配置 | `session/audio_output/score.rs`；Base `audio/theme.rs`、`audio/custom_music.rs` |
| P1 | 点选不能查看敌/友单个对象、无按住 `T` 类型点选、空框清空选择 | 第一册 | UI 手感，可直接改 | `window/controls/selection.rs`、`sidebar.rs`；Base `entity_pick.rs`、`dispatch/selection.rs` |
| P1 | 观察者侧栏/旁白数据只在夹具、无观察者入口 | 第四册 | M12-1 | `window/hud/readout_tests.rs`；Base `presentation/observer_strip.rs` |
| P1 | 文字引擎无完整整形/Bidi/换行缩字与跨平台内置字库 | 第五册 | 表现层文本基础设施；与多语言入口同批 | `sidebar_render.rs`、`sidebar_render/font.rs`；Base `render/text_engine/`、`render/bit_font.rs`、`render/fonts/` |
| P1/P2 | 无径向范围/感应/建筑放置/超武瞄准指示圈 | 第五册 | 先做通用范围圈绘制；超武/移动探测随 M10-5 | `window/visuals/blueprint_preview.rs`、`controls/feedback/pointer.rs`；Base `presentation/radial_indicators.rs`、`render/radial_indicator.rs` |
| P2 | 选中建筑无世界状态文字（Primary/Power/Fake/资金）与已揭示产物 cameo | 第五册 | 依赖主工厂标记与间谍产物揭示 | `window/visuals/`；Base `presentation/ui_overlays.rs::build_building_status_instances` |
| P2 | 无独立多语言目录、占位/复数、RTL、语言切换与语言级字幕/cameo 名 | 第五册 | 产品化；随文本引擎接入 | `sidebar/strings.rs`；Base `i18n/`、`render/text_engine/` |
| P2 | 音效与 EVA 没有屏上文字、无 `DetailedEvaText` 字幕 | 第二册 | 第一册消息底座 | `window/hud`、`presentation/audio.rs`；Base `ui/messages.rs`、`docs/convenience-help.md` |
| P2 | 地图弹痕 512 格上限与单格盖章形态 | 第二册 | 预置弹痕接入后统一 | `window/visuals/effects.rs`；Base `sim/smudge_grid.rs` |
| P2 | 无独立截图热键、无载入画面、无 Bink 视频/字幕 | 第二册 | 边界 / M14-2 | `window/bug_report.rs`、`engine-assets/src/error.rs`；Base `render/screenshot.rs`、`render/bink_movie.rs`、`render/loading_screen_chrome.rs` |
| P2 | 捕获/心控牵引线与 Ares 赏金飘字未接 | 第五册 | 随 M10-5/M10-12 对应玩法 | `window/visuals/`；Base `presentation/control_links.rs`、`presentation/flying_credits.rs` |
| P2 | 心控过载/舰载机槽/吸收仓 Pip 语义缺失 | 第五册 | 随 M10-5/M10-12 仿真状态 | `visuals/config/insignia.rs`；Base `ui_overlays.rs`、`mind_control_pip_tests.rs`、`spawn_pip_tests.rs`、`absorber_pip_tests.rs` |
| P1 | 雷达底图无 overlay / 矿石 / 墙 / 桥 / 地形对象颜色且运行中不更新；无原生 radar geometry 与 dirty cell | 第六册 | 表现层只读雷达地表投影 + 资产/规则驱动 | `window/minimap/{mod.rs,terrain.rs}`；Base `render/radar/{current_cell.rs,projection.rs,terrain_updates.rs,geometry.rs}` |
| P1 | 无保留对象 tracker：缺发现状态、规则隐藏位、传感器/伪装/老兵隐形、菱形建筑 brush 与像素级排序 | 第六册 | 只读表现投影（不改 `state_hash`）；伪装/传感器随 M10-5 | `window/minimap/mod.rs`；Base `render/radar/{tracker.rs,visibility.rs}` |
| P1 | 只有通用脉冲 + 8 点环，无 17 类雷达事件类型、按类去重/时限、三色菱形 outline 与传感器 EVA 闸门 | 第六册 | 先建 INI 事件表与通用 outline；未接玩法不出请求 | `window/minimap/mod.rs`、`window/display.rs`、`controls/feedback.rs`；Base `render/radar/events.rs`、`sim/radar.rs`、`rules/radar_event_config.rs` |
| P1 | 小地图点击继承全部战场上下文而非原生动作白名单；无 tracker 对象命中/四段夹取；Mini 光标仅 6 态 | 第六册 | 可配置雷达动作集/完整 Mini 光标；保留按下拖动为选项 | `window/controls/{radar.rs,feedback/pointer.rs}`；Base `app/input/radar.rs`、`render/radar/interaction.rs` |
| P2 | 雷达无 `RadarOn/Off` 提示音、无 `MovieOn/Off` 与通信 Bink 影片；无 `FreeRadar`/宕机/SpySat/干扰器 | 第六册 | 音频事件先补；影片随 M14-2，玩法随 M10-5/M12 | `presentation/audio.rs`、`session/snapshot.rs`；Base `app/radar_movie.rs`、`render/radar/anim.rs`、`sim/radar_jammer.rs` |
| P1 | 框选会把己方建筑框入；空拖框直接清空选择；非本地敌友不可只读选中、Shift+点敌人无效，选择顺序不保留 | 第七册 | 选择输入层与只读表现；先加结构排除/空框保留与选择顺序，再放开敌友只读选中 | `window/controls/selection.rs`、`window/controls/mod.rs`；Base `app/input/entity_pick.rs`、`app/input/dispatch.rs` |
| P1 | 编队线在目标模式武装时不能进入且永远只下 Move；编队锁定不作用于 AttackMove，锁存格与 Base 行进目标格不同 | 第七册 | 编队输入与上下文命令组合；配纯 INI/回放回归 | `window/formation_line/mod.rs`、`window/formation_lock.rs`、`window/controls/movement.rs`；Base `app/input/formation_line.rs`、`app/input/formation_lock.rs`、`app/input/context_order/queue.rs` |
| P1 | 帧内软件光标 + 空闲移动不立即重绘、无硬件光标平面/光标锁定；右键拖屏、边滚、滚轮为单一硬编码现代方案 | 第七册 | 表现层窗口能力与输入选项注册表；先补立即重绘与锁定 / 手感选项 | `window/loop_events.rs`、`window/loop_events/redraw.rs`、`window/visuals/pointer.rs`、`window/mod.rs`；Base `app/input/hardware_cursor.rs`、`app/input/cursor.rs`、`app/input/camera.rs` |
| P1 | 生产格缺少队列状态细分（Suspend/Abandon/Place/Queued/Started）与 ShiftQueue 选项族、Ctrl 无限、Alt 前置、GUI 音/EVA/消息 | 第七册 | 先暴露生产队列状态为数据规则；音频随第一册音效/消息底座 | `window/hud/input.rs`、`window/sidebar/canvas.rs`、`sidebar/layout/hits.rs`；Base `app/input/dispatch/sidebar.rs`、`app/input/sidebar_eva.rs`、`app/input/build_repeat.rs` |
| P2 | 退出确认/外交/热键编辑输入态吞全部鼠标；普通 HUD 按钮无拖出弹起与 GUI 音；双击固定 400ms/同 handle；无按住 T 点框；无中键与触控 | 第七册 | Canvas 输入态可点击化、双击阈值配置、TypeSelect 统一种子与平台适配 | `window/controls/{mod.rs,feedback.rs,keyboard.rs}`、`window/hud/{input.rs,draw.rs}`；Base `app/input/dispatch.rs`、`src/ui/gadget/button.rs`、`app/input/touch.rs` |
| P2 | 无 Base/VERA 画面与 HUD 选配（xBR 侧栏、HdRadar、ColorVision、RelationColors、HealthBars 模式、ConvenienceHelp、终局自定义卡等） | 第一至三、六至七册 | M11-4 明确最后再做 | 见各册详表 |

### 4.2 仅待运行时/手测验证（源码未发现新缺口）

* 第一册：3840×2160 / 1920×1080 / 1280×800 / 1024×600 下侧栏裁剪、提示翻转、焦点丢失光标、空框/Shift 框、按住 `T`、经典/现代右键、滚轮位置、边缘滚动、批量队列与拒绝文案。

* 第二册：真实地图 `[Smudge]` 接入后画面；隐形 0.35 与 Base 选择器/影子隐藏的观感差异；高倍 1×/2×/4×/8× 重采样锯齿 vs Base `WorldZoomPass`；`FogOpacity=0.5` 与 Base 默认迷雾；Audio 抢占、EVA 连播、`FShift`/`Delay`、空间衰减与声像；`CloakFade` 与阴影层是否一起变淡；多观察者视角下雾/光束清场。

* 第三册：当前版本灭国/全灭后是否仍可框选命令、AI 是否完全停下、EVA 是否只播一次、进程退出后 CnCNet 是否正常回房；`--record PATH` + `--frames N` 的 `.vareplay` 与 F9 包一致性；暂停菜单焦点/退出确认；补结算页后的 1/2/8+ 玩家行、`SkipScore`、平局/中止与长对局耗时。

* 第四册：官方 CnCNet 客户端按 `ClientDefinitions.ini` 配置拉起 `vera-client.exe -SPAWN` 的首帧、`spawn.ini` 各类键的拒绝/诊断显示、窗口尺寸与三路音量写入是否即时生效、退出码与回房行为；素材目录 `VERA_ASSET_ROOT` 缺失时的诊断与内置极简规则回退。

* 第五册：中/英/阿/泰/俄/长德文在 1920×1080 与 1280×800 下的换行/缩字/裁剪与无系统字体环境；`strings.ini` 超 128 字符或含换行/控制字符的回退；范围圈在暂停/变速下的相位与 `LineMultiplier` 预算；选中主工厂/储电/假建筑/已揭示产物时标签与 cameo；电条分段/闪烁、选中括号与合成层级震屏的双仓截图对照。

* 第六册：带桥/矿/围墙/高台官方图下雷达底图与建毁桥、采集、墙毁后的更新；长方形/高台图与 2×/3× UI 缩放、四角点击回中及超大地图降采样黑点；fog/gap/shroud 高度边界与雾中敌建筑残影；同像素对象、建筑 brush、迷彩/隐形/雷达隐形规则；17 类事件配色/去重/Space 环与 1600ms 重置；雷达外壳 0..32 过渡与 Yuri 美术；经典/现代小地图动作与拖动释放冲突。

* 第七册：不同帧率下帧内软件光标与硬件光标跟手性、失焦/多显示器/跨屏时指针与修饰键、大建筑透明角与黑雾下点击/框选、空框与框到敌方/己方建筑、Shift 点敌人及选择顺序、按钮拖出/拖回/状态变化时抬起、按住不放重复与 Shift 批量上限、经典/现代右键拖屏与左右键交替、边滚四角/高台与地图小于视口、滚轮不同区域与触控板、编队线经过 HUD 与 AttackMove 武装/锁定/混合队形、输入对话框鼠标拦截、提示清除、macOS 修饰键/触控。

### 4.3 刻意不复刻 / 产品边界

* 局外大厅、账号、房间列表、选图/战役壳、房间禁选与聊天翻译、Mod 管理器、WASM/Android 移植壳（由外部 CnCNet 启动器或跨仓承担）。

* `gamemd.exe` 历史实现怪癖：负伤害清寄生、负伤害 8 leptons 截断、隐式 `ROF` 随机抖动、`Verses=2%` 魔数、2×2 粗像素 VXL 深度、256×256 索引离屏面、软件 A-buffer 等。

* 未实施的玩法依赖项不计入普通表现缺陷：超武计时队列与天气/环境光（M10-5）、GAGAP/NAPSIS/间谍渗透（M10）、完整存档/读档（M11-2）、联机/多观察者（M12）、战役/视频/高级扩展（M14）。它们一旦实现，本系列各册已列出对应表现验收点。

---

## 5. 距离“彻底 100% 查清”还缺什么

前七册已完成**两仓代码、INI 与仓内文档的静态只读全量主题审查**，并把可确认的差异、过时纠正、对等清单与边界项分开。仍不能宣称 100% 的原因不是还没翻到的核心模块，而是以下两类需实际运行才能定论：

1. **所有已确认缺口的修复后回归**：如地图 `[Smudge]`、终局计分页/战绩、音效抢占与随机变化、EVA 队列、音乐主题；在实现前只能写“源码确认”，不能写“观感实测”。

2. **纯运行时/硬件/听感项目**：双进程同帧截图、高倍缩放像素差、真实音频抢占/空间听感、焦点与输入法、CnCNet 客户端实际拉起、不同分辨率下 UI 裁切与字体；以及未映射旧图桥坡/洞顶、Mod 动画段链与 Bink 片源等存放在后续里程碑或离线迁移范围的样本。

因此本轮结论是：**源码层的固定基线审查已形成七册可复用的单一入口；下一步要么按 §4.1 的优先级进入实现与修复后复验，要么先按 §4.2 做一次正式手测把“待运行时”项清零。在完成这两类验证前，不把本系列标记为 100% 已查清。**

## 6. 后续分册

* **第五册（已建立）：[文字字体、本地化与战场辅助指示](vera20k-text-and-world-indicators.md)**—— 位图/TTF 文本引擎与多语字库、语言目录与 RTL/复数、径向范围圈、选中建筑状态文字与产物 cameo、捕获连线、赏金飘字及电条/括号/Pip 复核。

* **第六册（已建立）：[小地图 / 战术雷达专题复核](vera20k-minimap-differences.md)**—— 雷达底图与 overlay 动态格、原生几何/投影/shroud 高度、TMP 两半色、对象 tracker 与可见性、17 类雷达事件与 Space 环、外壳动画与音画、点击/动作白名单/Mini 光标/信标，以及 HdRadar/干扰器/FreeRadar。

* **第七册（已建立）：[鼠标输入与光标专题复核](vera20k-mouse-input-differences.md)**—— OS 硬件光标/帧内软件光标、焦点与指针锁定、左右键状态机、单点/框选/敌友选择、双击与按住 T、右键拖屏/边缘滚/滚轮/中键、UI 捕获与生产格按下时机、编队线与编队锁定及输入基础设施。

## 修订记录

* 2026-12-18：建立第四册；固定 Atomic `23ee3fc0` / Base `2b49b6823`；核对 CnCNet `-SPAWN`/`spawn.ini`/`RA2MD.INI` 解析与拒绝边界、观察者侧栏与观察入口、启动/退出与外部壳边界，并汇总四册“源码确认缺口 / 待运行时验证 / 刻意边界”总表与 100% 验证缺项。

* 2026-12-18：追加[第五册](vera20k-text-and-world-indicators.md)后同步总表为前五册；补入文字/本地化、径向范围圈、选中建筑状态与产物 cameo、捕获连线/赏金飘字及 Pip 语义条目，并补充第五册运行时验证项。

* 2026-12-18：追加[第六册](vera20k-minimap-differences.md)（小地图 / 战术雷达专题复核）后同步总表为前六册；补入雷达底图/动态格、原生几何、对象 tracker、类型化雷达事件、点击/动作白名单/Mini 光标与外壳音画条目，并补充第六册运行时验证项。

* 2026-12-18：追加[第七册](vera20k-mouse-input-differences.md)（鼠标输入与光标专题复核）后同步总表为前七册；补入建筑框选/空框回落、敌友只读选择与选择顺序、编队线与 AttackMove/锁定、光标平面与锁定、右键拖屏/边滚/滚轮选项、生产格状态语义与输入基础设施条目，并补充第七册运行时验证项。