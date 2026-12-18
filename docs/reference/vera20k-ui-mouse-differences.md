# VERA Atomic 与 VERA 20K 表现差异审查（一）：UI 与鼠标操作

> **持续审查文档・第一册**
> 首轮查证日期：2026-12-18。本册只覆盖局内 UI、侧栏、菜单、鼠标与键鼠交互；世界渲染、战场视效、音频内容、玩法数值与离线迁移留待后续分册。

## 0. 基线、方法与分类



* **审查对象**


  * `vera-atomic`：`main` 分支，提交 `23ee3fc0`，审查时工作树干净。

  * `vera-mod-base`（VERA 20K / `Base-for-modders`）：提交 `2b49b6823`。它是 YR 1.001 原生行为、Ares 3.0 与 `[VERA]` 扩展的只读参考端。

* **证据来源与边界**


  * 全部结论来自两仓源码、INI 与已有文档的静态只读比对，**尚未在本册中进行实机、截图或运行时手测**。

  * “源码可确认” 只表示调用路径、配置或状态机在代码中成立；涉及实际渲染顺序、真实窗口焦点、输入法、硬件光标、手感与帧预算的结论，统一标为 “待运行时 / 手测确认”。

  * 本文件写入仓内相对路径：Atomic 路径相对仓库根目录，Base 路径写作 `vera-mod-base:<仓库内路径>`。不写入本机绝对路径。

* **分类口径**


  * **核心缺口**：普通对局中直接影响操作、信息获取或沟通的可见缺口，建议优先排期。

  * **设计差异**：Atomic 有明确的现代化选择，不等同于缺陷；但可能改变红警老玩家的肌肉记忆，需要产品决策。

  * **Base 扩展示意**：来自 Ares 或 `[VERA]` 的可选增强，不是原版基线；同列为后续取舍项。

  * **边界外 / 待后续里程碑**：局外大厅、多人房间壳等产品边界外内容；或 Roadmap 已明确挂到 M10/M11/M12 的内容，不算漏项。

* **优先级含义**：`P0` 核心体验缺口，`P1` 显著体验或可发现性缺口，`P2` 打磨项；仅代表建议处理顺序，不是已拍板排期。

### 一眼结论



| 级别     | 结论                                 | 分类         | Atomic 现状                                                                                          | VERA 20K 参考                                                                             |
| ------ | ---------------------------------- | ---------- | -------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------- |
| **P0** | **局内聊天与输入行完全缺失**                   | 核心缺口       | `TacticalFeedback` 只有 4 类系统文案；无聊天输入行、收件框、发送通道、IME 或信标标签编辑                                          | `MessageListClass` 文本列表 + 可编辑输入行；Enter 听众、Backspace/Home 盟友、End/`\` 全员；支持 IME、信标标签      |
| **P0** | **外交面板只读**                         | 核心缺口       | `Tab` 或侧栏按钮只打开只读行列表，不能操作                                                                           | 原生外交对话框：可切同盟复选框、聊天框、冻结对局；同盟变换写入仿真并产生反馈                                                  |
| **P0** | **规划模式只有简化折线**                     | 核心缺口       | `Z` 进入临时巡逻点列，Enter 提交为 `Patrol`，Esc 取消；侧栏 `Planning` 为 `Unavailable`                               | `PlanningMode` 原生节点图：按节点编号显示、悬停 / 右键高亮、追加选中部队、删除节点、进入 / 退出消息与音效、检查与拒绝反馈                 |
| **P1** | **点选不能查看敌方或盟友单个对象**                | 核心缺口       | 单点、框选最终都只保留 `house == LOCAL_HOUSE`                                                                 | 可见的敌方 / 盟友对象可单点选中并查看；框选候选另有本地门控与动态前缀过滤                                                  |
| **P1** | **按住&#x20;**`T`**&#x20;批量按类型点选缺失** | 核心缺口       | 只有 `T` 一次按模板切屏内 / 全图，无按住 `T` 再点 / 框选                                                               | `TypeSelect` 按住期间可按类型点击 / 框选；快速按放走屏内→全图 tap 回退，并在消息区报结果                                 |
| **P1** | **空拖框会清空选择**                       | 核心缺口       | 空框或只框到不可选对象都会在释放时清空旧选择（非 Shift）                                                                    | 先判 “框内是否画出了任何对象”；空框保持原选择，框内画有对象但无合格成员才清空                                                |
| **P1** | **局内设置体系很薄**                       | 核心缺口       | `SettingsOverlay` 仅继续 / 速度 / 音量 / 开发者 / 热键 / 退出；右键下令仅命令行 `--right-click-orders`，无界面开关或持久化；无完整选项页   | 原生局内菜单 + 完整 Options 分类页、Keyboard 页、Sound 子页；`VERA.INI` 持久化右键方案、滚轮缩放、批量队列、血条、小地图信标、便捷提示等 |
| **P1** | **无游戏内布局编辑**                       | 核心缺口       | 布局可由 `ui_canvas` INI 重排，但无拖拽编辑、Save/Reset 或玩家覆盖文件                                                  | `veraui.ini` 可改四边 / 浮层 / 命令栏 / 额外网格 / 自定义控件；局内 Layout Edit 可拖动部件并保存玩家布局                 |
| **P1** | **工具提示覆盖范围窄**                      | 核心缺口       | 生产格提示即时且含名称 / 价格 /`Note`/ 拒绝原因；普通控件回退为标签，电条 `demand / supply`；世界仅 1s 实体名                           | 统一 1s/10s 定时器覆盖战术实体、地形、电条双行、四标签页、维修 / 出售、滚动、雷达顶栏、全部 cameo 与命令栏；高亮 cameo 立即显示，任何鼠标键取消    |
| **P1** | **消息区无颜色、前缀与逐字显示**                 | 核心缺口       | 普通纯文本队列，最多 6 行、111 字符，默认 8640ms                                                                    | 14 槽列表、可见 6 行；带发送者前缀、颜色、逐字 reveal 与插入音效、系统 / EVA / 聊天 / 暂停 / 回放 / 重连通知                  |
| **P1** | **滚轮与边缘滚动的默认手感不同**                 | 设计差异       | 战术区滚轮始终缩放（1.2 倍率、光标锚点、0.05–8.0）；在槽格上滚轮只滚槽格；边缘滚动 12px、恒速 480px/s，无加速与惯性                             | 原版默认滚轮在任意位置滚动侧栏一行，`MouseWheelZoom` 默认关；开启后四档视野层级、中键复位；边缘滚动有加速度 / 衰减与 `ScrollRate` 档位    |
| **P2** | **命令栏规划入口不可用**                     | 核心缺口       | 实战包六槽含禁用的 `Planning`；规划能力见 P0                                                                      | 原版默认也是六槽，但 `PlanningMode` 是功能完整的切换键，有按下态、提示与帮助                                          |
| **P2** | **Cursor 语义覆盖不足**                  | 核心缺口 / 待玩法 | 42 个固定状态 + 能力绑定 `Bound`，已映射维修 / 出售 / 供电 / 工程师修复；缺大量上下文与 Ares 光标表                                   | 覆盖工程师进入、拆除、伊文炸弹、排弹、空袭、卖单位、超武目标、信标放置、各模式光标，并支持 `[MouseCursors]` 覆盖表                      |
| **P2** | **没有 UI 点击 / 建造音效**                | 核心缺口       | 音频事件为选中 / 移动 / 攻击 / 建造 / 就绪 / 资金 / EVA 等；未发现 `GUIClick`、`GUIBuild`、`GUITab`、`GUIMainButton` 或斥责音通路 | 标签页、维修、出售、命令栏、cameo 按下 / 拒绝、菜单按钮均接 GUI 音与 `ScoldSound`                                  |
| **P2** | **开发态常驻信息外露**                      | 设计差异       | 视口顶部无条件绘制两条快捷键黑条；窗口标题常驻版本哈希、帧、TPS、选中数、操作提示；标题在规划中显示点数与提示                                           | 无对应常驻覆盖条与调试标题                                                                           |
| **—**  | **对等或 Atomic 更现代的部分**              | 非缺口        | 声明式 `ui_canvas`、精确像素 Alpha / 深度拾取、0–9 编组、编队线 / 锁、集路线、事件轮巡、选中 / 悬停血条与 Pip、Fit/Integer/Fixed 缩放      | 见正文 “对等与易误报”                                                                            |



***

## 1. UI 架构：静态表达能力不是主要差距



| 维度    | VERA Atomic                                                                                                                                                                           | VERA 20K / Base                                                                 | 判断                                         |
| ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- | ------------------------------------------ |
| 布局描述  | `ui_canvas` 原生声明式节点：`UiRegion`/`UiWidget`，支持 `Dock`（None/Left/Right/Top/Bottom/Fill）、`Anchor`、`Flow`（Row/Column/Grid）、`Clip`、`Floating`、`Z`、`AfterGrid`、`ScaleMode=Fit/Integer/Fixed` | `veraui.ini` 的布局部件与偏移、四边侧栏、浮层、命令栏移动 / 隐藏、额外构筑网格、自定义按钮与文字；另有原生 UIMD `ButtonList` | Atomic 的静态布局框架本身足够通用，并非只能固定右侧栏             |
| 控件类型  | `Image`、`Button`、`SlotGrid`、`CounterText`、`CounterBar`、`PanelTabs`、`Slider`、`SidebarReadout`、`Minimap`、`Overlay`                                                                      | 原生 Sidebar、cameo、命令栏、Shell/Field 布局部件与 VERA 自定义拓展部件                             | Atomic 面向数据驱动的通用控件更系统；Base 的原生表现细节与玩家覆盖层更厚 |
| 动作模型  | 按钮 / 网格经 `CommandAction`、`RequestAbility`、`SwitchPanel`、`ToggleOverlay`、`ScrollSlotGrid`、`Unavailable` 等接入同一操作管线；槽格为同一 `Ability` 管线视图                                                 | Gadget 列表的 `LatchOn`/`Flip`/`Plain` 保持按下、悬停、禁用态，再落到原生或 VERA 动作                  | 两者都非硬编码按钮列表；Atomic 的槽格与泛技能统一得更彻底           |
| 实战包布局 | `ui-layout.ini` 组合三阵营侧栏、雷达、命令栏、设置 / 外交菜单；单侧栏 168 宽、两列生产格                                                                                                                              | `veraui.ini` 默认保持原版；可整侧移动、换边、加列、加网格                                             | 无 “Atomic 不能布局” 的结论；本文不把静态布局能力列为缺口         |

**依据**：`crates/engine-client/src/ui_canvas/config/geometry.rs`、`crates/engine-client/src/ui_canvas/layout.rs`、`crates/engine-client/src/ui_canvas/config/widgets.rs`、`crates/engine-client/scenarios/skirmish-pack/ui-layout.ini`、`crates/engine-client/scenarios/skirmish-pack/ui/allied.ini`、`docs/manual/interface.md`；`vera-mod-base:src/ui/sidebar/`、`vera-mod-base:docs/interface-layout.md`。



***

## 2. 局内聊天与消息区

### 2.1 聊天输入行（P0，核心缺口）



* **Atomic**：`window/controls/tactical.rs::Feedback` 只是最多 4 类配置文案（`Ready`、`Placed`、`Lost`、`Rejected`）的 `VecDeque<(Instant, String)>`；`observe` 只识别本方的 `UnitProduced`、`BlueprintPlaced`、`EntityDestroyed`。源码中没有聊天输入、发送、收件、听众选择、IME 或信标标签编辑。默认最多 6 行、111 字符，`MessageDurationMs` 默认 8640ms。

* **Base**：`ui/messages.rs` 是 14 槽文本列表模型，含 161 字符槽上限、111 字符行拟合上限、`EditLine`、逐字 reveal、溢出拆行；`app/input/chat.rs` 实现 Enter/Backspace 盟友、End/`\` 全员、右键结束编辑、IME 提交与选中信标时的隐藏标签编辑。`app/input/messages.rs` 还有系统、EVA 文本、玩家名、聊天、电影字幕、网络 / 暂停 / 回放通知等入口。

* **影响**：在联机或本地遭遇战中，Atomic 当前无法在局内发消息、看到可追溯的发送者前缀，也无法显示完整的系统通知。这不是小样式差异，而是信息沟通通道缺失。

* **边界说明**：服务器中继、战网聊天命令属于外部网络 / 后端边界；但**输入行、消息呈现、盟友 / 全员频道与本地系统行**是局内 UI 核心能力。

### 2.2 消息呈现与反馈（P1）



* Atomic 的消息为同色纯文本，没有发送者前缀着色、逐字揭示、插入音效，也没有 “选中导航结果 / 按住 T 批量选择结果 / 规划帮助 / 同盟变更” 这类行；`P/Y/U`、`M/N` 导航只改选择并切入语音，不向消息区解释当前分类。

* Base 消息行支持前缀、RGB、超时、永久行、静默行；`post_type_select_feedback`、`post_selection_navigation_text`、`post_planning_message`、`post_hud_message(Alliance)` 等把交互结果送到同一消息区。状态通知在持续 1 秒后进入消息列表，按网络 / 暂停 / 回放三类槽替换显示。

* Base 的消息区依赖 14 槽和文字绘制模型；Atomic 若要补齐，建议直接定义自己的消息行模型与输入控件，而不是复制原生消息槽实现。

**依据**：`crates/engine-client/src/window/controls/tactical.rs`、`crates/engine-client/src/window/controls/feedback.rs`、`crates/engine-client/src/sidebar/layout/grid.rs`；`vera-mod-base:src/ui/messages.rs`、`vera-mod-base:src/app/input/messages.rs`、`vera-mod-base:src/app/input/chat.rs`、`vera-mod-base:src/app/input/selection_navigation.rs`。



***

## 3. 外交、暂停菜单、设置与键盘

### 3.1 外交对话框（P0）



* Atomic：`Tab` 或侧栏 `Diplomacy` 只把 `Diplomacy` 标志置位；`redraw.rs` 用 `inspector::append_lines` 输出 `DIPLOMACY   Tab / Esc` 与每行 `Player n / Side / Local|Ally|Opponent`。没有可点击控件，也没有向仿真提交同盟变换的入口。

* Base：`app/input/diplomacy.rs` 是完整的局内模态：按玩家行显示同盟复选框与聊天框，支持 `ally()` 写入同盟变换、`toggle_taunts_box()`、不可操作 / 固定同盟 / 已退出状态的禁用与提示；打开时冻结对局，并生成 `TXT_HAS_ALLIED` / `TXT_AT_WAR` 等反馈。

* **判断**：这是 P0 的局内 UI 缺口，但补齐不仅是画框，还依赖 Atomic 的常规玩家命令边界（当前 `SetAlliance` 属可信场景 / 回放 / 仿真控制入口）；应作为 “UI + 受控命令提交” 的完整能力设计，不在 UI 层绕过权限。

### 3.2 暂停与设置菜单（P1）



| 功能         | Atomic                                                                                                                                                             | Base                                                                                                                                                                                                    |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 暂停 / 退出    | `SettingsOverlay`：`Continue`、`Game`（Pause/Slower/Faster/Orders）、`Audio`（FX/EVA/Music 音量与静音）、`Developer`（Inspector/Reload）、`Hotkeys`、`Exit`；退出有 `LEAVE MATCH?` 文字确认 | 原生暂停菜单页，按对局模式开放 Resume/Options/Load/Save/Delete/Abort（含二次确认）/Keyboard/Sound，并保留多人相关项                                                                                                                    |
| 选项存储       | 可见的玩家设置落盘入口只有 `APPDATA%/VERA-Atomic/hotkeys.ini`；未发现独立的音量 / 镜头 / 操作选项文件                                                                                            | `options_profile.rs` 读写 `VERA.INI`：`RightClickOrders`、`MouseWheelZoom`、`ScrollRate`、`ShiftQueue`、`ShiftQueueCount`、`HealthBars`、`RelationColors`、`ConvenienceHelp`、`DetailedEvaText`、`MinimapBeacons` 等 |
| 右键下令       | 仅 `window/launch.rs` 命令行 `--right-click-orders`；界面无开关，重启后需再次传参                                                                                                     | 选项页开关并持久化；当前默认与 Atomic 相同为 `false`                                                                                                                                                                      |
| 操作说明 / 键盘页 | `Hotkeys` 编辑器是文字列表，上下选择动作、字母 / Space 绑定、Backspace 恢复默认、Enter 保存、Esc 取消                                                                                             | 独立 Keyboard 对话框：分类列表、滚轮 / 方向键导航、修饰键捕获、清空、冲突与错误提示、鼠标操作，并可从暂停菜单 / 选项进入                                                                                                                                    |

**判断**：Atomic 的设置浮层是开发 / 调试导向的最小集合；普通玩家需要的操作偏好（右键方案、滚轮用途、边缘滚动、批量队列、显示辅助）没有 UI 入口或持久化。Sound/Keyboard 完整页以及 Save/Load/Abort 的部分模式能力可能牵涉 Roadmap 的后续里程碑或外部产品边界，但**局内设置注册表、右键方案开关、滚轮 / 镜头偏好**属于可直接改善的首批项。

### 3.3 游戏内布局编辑（P1）



* Base：`docs/interface-layout.md` 与 `app/input/layout_edit.rs` 提供 `LayoutEdit` 模式：开启后所有可移动部件显示轮廓和名字，左键抓取拖动，`Save` 写入玩家 `veraui.ini`，`Reset` 还原；`Esc` 或再按热键放弃未保存改动；开启时取消当前框选 / 按钮捕获，鼠标只作用于布局编辑。

* Atomic：`LocalAction` 只有 `Diplomacy`、`EditKeys`、`Continue`、`TogglePause`、`ToggleFxMute`、`ToggleEvaMute`、`Slower`、`Faster`、`Inspector`、`Reload`、`Help`、`Exit`、`PreviousPanel`、`NextPanel`，没有布局编辑状态；布局只能通过改 INI / 重载配置。

* **判断**：属于明显的玩家自定义体验差异。若 Atomic 后续加入，应复用 `ui_canvas` 的节点几何与玩家覆盖文件，不照搬 Base 的部件机制。

### 3.4 热键系统（P1，能力边界差异）



* Atomic：`Hotkeys` 的 `ACTIONS` 为 22 项 + 任意 `Tool.<Name>`；仅接受**单个 ASCII 字母或 Space**，不支持修饰键组合与显式空白解绑；同一按键冲突报错；`hotkeys.ini` 可随规则包提供，用户编辑器只写覆盖文件。`resolve` 用物理键定位数字 1–0、Esc、Enter、方向键、Space，其余按逻辑字符映射到单字母。

* Base：`hotkeys/catalog.rs` 定义 87 个零售命令 + 4 个相机命令 + 13 个 VERA 全屏 / 统计 / 锁鼠标 / 布局 / 编队 / 信标等快捷命令；支持精确修饰键匹配、解绑、按触发分类的 Keyboard 页与鼠标 / 滚轮操作。

* **判断**：Atomic 缺的不只是若干快捷键，而是**可扩展的按键编码与修饰键模型**以及玩家可发现的键盘配置界面。当前 `F1–F4` 书签等是否绑定不在本表争论 —— 重点是系统宽度差异。

**依据**：`crates/engine-client/src/window/controls/hotkeys.rs`、`crates/engine-client/src/window/controls/hotkeys_editor.rs`、`crates/engine-client/src/window/overlay/mod.rs`、`crates/engine-client/src/window/hud/state.rs`、`crates/engine-client/scenarios/skirmish-pack/ui/menus.ini`、`crates/engine-client/src/window/launch.rs`；`vera-mod-base:src/app/input/diplomacy.rs`、`vera-mod-base:src/app/input/pause_menu.rs`、`vera-mod-base:src/app/persistence/options_profile.rs`、`vera-mod-base:src/app/input/layout_edit.rs`、`vera-mod-base:src/app/input/hotkeys/catalog.rs`、`vera-mod-base:src/app/input/keyboard.rs`、`vera-mod-base:docs/interface-layout.md`。



***

## 4. 命令栏与侧栏鼠标操作

### 4.1 命令栏（P2；规划模式本体见首节与 §10）

**先校正一个容易误报的点**：Base 定义的 `COMMAND_NAMES` 有 11 个原生命令身份，但零售 `UIMD.INI [AdvancedCommandBar] ButtonList` 默认只列 6 个槽：`Team01, Team02, TypeSelect, Deploy, Guard, PlanningMode`。所以 Base 默认界面**不是 11 个按钮**；不能把 “Base 定义 11 种身份” 写成 “Base 默认显示 11 个按钮”。



| 项目    | Atomic 实战包                                                                                                                | Base 零售默认                                                                                        |
| ----- | ------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ |
| 默认槽位  | `Group1`、`Group2`、`SelectType`、`Deploy`、`Guard`、`Planning`（禁用）                                                            | `Team01`、`Team02`、`TypeSelect`、`Deploy`、`Guard`、`PlanningMode`（可用切换）                             |
| 折叠    | `CommandOpen`/`CommandToggle` 两个箭头按钮 `ToggleOverlay(CommandStrip)`                                                        | 左端拇指帽 F0/F1 开合，闭合时隐藏命令按钮并显示 `Tip:ThumbClosed`                                                    |
| 提示    | 按钮标签回退 / 通用提示，无原生命令名提示                                                                                                    | 每个已放置按钮有 `Tip:Team01`…`Tip:PlanningMode` 与 `Tip:ThumbOpen/Closed`                                |
| 扩展身份  | `command_named` 能解析现有 `Action`（含 `AttackMove`、`Stop`、`Cheer`），可经 INI 加入按钮；`Team03`、`Beacon` 没有对应动作；无 UIMD `ButtonList` 解析 | 11 个身份均可由 UIMD `ButtonList` 重排到任意槽（`Team03`、`AttackMove`、`Beacon`、`Stop`、`PlanningMode`、`Cheer`） |
| 开关与音效 | 画布 `Button` 管按下帧、捕获释放；无命令栏专用点击音                                                                                           | Gadget 保留按下 / 移开取消 / 移回恢复；菜单 / 标签 / 拒绝走 GUI 音与 `ScoldSound`                                      |



* 真正需要优先处理的是 `Planning` 槽当前 `Action=Unavailable` 与 `Label=Planning unavailable`，而不是默认槽位数。

* Atomic 若要支持 Team03 / 信标，应新增原生动作并保持自己的 `ui_canvas` 配置体系；不应为了兼容零售 UIMD 表而在运行时加入原版规则 / 界面文件读取（符合 Atomic 原生 INI 合同）。

### 4.2 生产侧栏与队列鼠标语义（设计差异）



| 操作            | Atomic                                                             | Base                                                                          |
| ------------- | ------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
| 左键普通点击        | 请求一次生产 / 施法；就绪蓝图优先预览 / 放置，队列中条目可保持 / 取消                            | 零售默认忽略左键修饰键，一次生产                                                              |
| Shift + 左键    | **默认批量**：`batch_limit` 取队列容量且不超过 5，提交等价 `RequestAbility` 若干次       | 零售默认仍一次；`[VERA] ShiftQueue=` 默认 **关闭**，开启后才批量 `ShiftQueueCount` 次             |
| Ctrl / Alt 修饰 | 未见生产格专用分支                                                          | `[VERA]` 提供 Ctrl + 左键持续补造、Alt + 左键前置等增强（受 `ShiftQueue` 选项控制）                  |
| 右键进行中订单       | 第一下 `ProductionHold`（保持 / 暂停），再按 `ProductionCancel` 取消             | 原生右键取消；`ShiftQueue` 开启后另有 Shift + 右键批量取消等语义                                   |
| 槽格提示          | 悬停立即显示：名称、价格行、可选 `Note`、诊断拒绝原因；`details` 限制宽度 210，宽不足时翻到侧栏左侧并按视口夹取 | 统一 1000ms/10000ms 提示；高亮 cameo 立即显示；名称 / 价格按 CSF 格式，空格换行，禁用标签带 `(Disabled)` 后缀 |
| 队列视觉          | 槽位显示图标、价格 / 数量、进度时钟、暂停 / 就绪状态等；两列布局可滚动                             | Cameo 条带、队列徽标、时钟、Ready/Hold、空槽闪烁、标签页就绪脉冲、宽屏重排                                 |

**判断**：Atomic 把 “Shift 批量” 设为默认便利，而 Base 默认保持零售单次并通过 `[VERA] ShiftQueue` 显式开启；这是**默认策略差异，不是 Atomic 缺功能**。若未来统一，建议做成可持久化选项，保留 Atomic 当前默认的可用性，同时兼容 Base 老玩家习惯。

**依据**：`crates/engine-client/scenarios/skirmish-pack/ui/commands.ini`、`crates/engine-client/scenarios/skirmish-pack/ui/commands-soviet.ini`、`crates/engine-client/src/window/controls/hotkeys.rs`、`crates/engine-client/src/sidebar/layout/grid.rs`、`crates/engine-client/src/sidebar/layout/interaction.rs`、`crates/engine-client/src/window/sidebar/actions.rs`、`crates/engine-client/src/window/sidebar/canvas.rs`；`vera-mod-base:src/ui/sidebar/command_bar.rs`、`vera-mod-base:src/app/input/command_bar_input.rs`、`vera-mod-base:src/app/input/gadget_input.rs`、`vera-mod-base:src/app/input/build_repeat.rs`、`vera-mod-base:src/app/persistence/options_profile.rs`、`vera-mod-base:src/app/input/tooltips.rs`。



***

## 5. 鼠标选择与指令

> 二次只读追查见
>
> [第七册：鼠标输入与光标专题复核](vera20k-mouse-input-differences.md)
>
> 。下面保留首轮选择、修饰键与镜头摘要；指针平面 / 焦点 / 锁定、左右键按下与释放状态机、建筑框选与空框回落、敌友 Shift 点按、双击 / 按住 T、右键拖屏、边缘滚、滚轮、UI 捕获、生产格按下时机与编队线 / 锁定的完整细节与纠偏以第七册为准。

### 5.1 单点拾取（设计差异 + 选择范围缺口）



* **Atomic**：`sprite.rs::pick` 按绘制像素的 Alpha 与 GPU 同序深度选最上层实体；无图形资源时 `lib.rs::select` 回退为锚点 12px 内最近对象。命中后只接受 `house == LOCAL_HOUSE`，所以可见敌方 / 盟友对象不能成为选中对象；`Shift + 点按` 对己方实体 toggle。

* **Base**：`entity_pick.rs::pick_object_at_point` 按屏幕投影锚点的椭圆距离 `dx² + 0.5·dy² < 200` 取最近，失败再回退到点击格地面列表（整栋建筑占用、远处小单位、地形对象），并做 shroud / 雾、`TypeInvisible`、隐形 / 探测检查。单点路径允许可见的非本地对象进入选择，命令权限另按归属判定。

* **判断**：Atomic 的像素 Alpha 点击是明确的现代优势 —— 透明像素可穿透、层次与渲染一致；不应为了 “像原版” 降回椭圆框。需要产品决策的是**是否允许选中并查看敌方 / 盟友对象**（影响观察、侦察与信息反馈，P1）：可保留像素拾取，只放开非本地对象的只读选中与信息显示，命令仍只作用本方。

**依据**：`crates/engine-client/src/sprite.rs`、`crates/engine-client/src/lib.rs`、`crates/engine-client/src/window/visuals/mod.rs`、`crates/engine-client/src/window/controls/mod.rs`；`vera-mod-base:src/app/input/entity_pick.rs`、`vera-mod-base:src/app/input/dispatch/selection.rs`。

### 5.2 框选与修饰键（P1）



| 情形            | Atomic                                                                | Base                                                                                                                                               |
| ------------- | --------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| 几何判定          | 实体投影锚点落入战术视口裁剪后的矩形；同时要求 `selectable_sprites` 允许且不在 hidden/blueprint 中 | 同样按投影 `screen_position` 是否落入矩形，**不是完整 sprite 包围盒**；另有可见性与动态前缀过滤                                                                                    |
| 候选归属          | 最终统一过滤为 `house == LOCAL_HOUSE`                                        | 框选候选先过 `is_local_band_candidate`，再过 `selection_dynamic_prefix`：被奴役、离线、掩体连接、与建筑无线电对接的对象在框选中被跳过，但单点仍可选中（例如卸矿中的矿车）                                    |
| 空框 / 只框到不可选对象 | 释放时若 `!shift` 直接 `selected.clear()`，因此空框清空选择                          | 先执行 `band_rect_contains_drawn_object`（未按 shroud 过滤，覆盖敌人、建筑与待命对象）：框内无任何绘制对象时返回 `None`，**保留选择**；框内画有对象但无合格候选时返回空快照并清空；Shift 框选只追加，没有 toggle/deselect |
| Shift 点按      | 己方对象 toggle                                                           | 选择消费者按原生规则处理 additive；至少框选路径是纯追加                                                                                                                   |
| 类型选择 `T`      | 空格 `SelectType` 动作：按模板选择；首次屏内，若上一轮屏内同类集合已全在选中则扩到全图；不能按住 `T` 直接点 / 框目标 | `TypeSelect` 按住期间可按类型点击 / 框选（带提示和可操作状态）；快速按放走屏内→全图 tap 回退，并由 `post_type_select_feedback` 在消息区报结果                                                   |



* **判断**：空框清空是 Atomic 明显偏离原版手感的点，也是误操作来源（拖框没框准时丢掉整支队伍）；建议改为 “框内无合格候选且没有框到任何对象时保留选择”，或至少区分 “空框” 和 “框到敌人 / 不可选物”。按住 `T` 批量选择是值得补齐的直接操作方式。

### 5.3 左右键模型与修饰键 Chord（基本对等）



* 两仓均支持：`Ctrl` 强制攻击、`Alt` 强制移动、`Ctrl+Shift` 攻击移动、`Ctrl+Alt` 区域警戒；Atomic `click_chord` 与 Base `resolve_order_modifiers` 语义对齐。

* Atomic 默认 `right_click_orders = false`（经典）：左键选择 / 下令，右键按下开始拖屏，未拖动释放时取消当前模式 / 清空选择 / 下令；开启 `--right-click-orders` 后左右功能及小地图主按钮功能交换，`double_click` 同类选择仅在右键下令模式下生效，400ms 内同一己方 handle 触发。

* Atomic 左右键互斥 `exclusive_pointer`，5px 拖动阈值（`is_drag` 与 `click` 判定分开）；Base 同样区分按下 / 抬起并自行处理拖动阈值。

* Atomic 的常驻维修 / 出售 / 供电使用 `TacticalAbility::PickSelf` + `Tool.*` 统一工具模式：点击按钮或按对应热键进入，目标全部失效时自动退出（`deliver_cues`），按钮 / 热键 / 右键取消共用同一入口；Base 以各自原生模式与 Cursor 状态实现。两者目标光标在包内都已绑定（`RepairBuilding`→Repair、`SellBuilding`→Sell、`TogglePower`→Ability.Power、`EngineerRepair/RestorePassage`→Ability.EngineerRepair）。

* Base 的原生上下文顺序矩阵更宽（进入运输 / 驻军、工程师修桥 / 占建筑、C4、伊文炸弹、维修 / 变卖悬停动作等）；Atomic 只有单选中时 `context_cast` 解析规则到 `CursorKind::Skill`，以及 `Patrol/Skill/Attack/Deploy/Gather/Rally/Move/Blocked` 上下文分类。缺的具体入口多与 M10 尚未接入的玩法绑定，应先补玩法原语，再补对应 Cursor / 点击行为，不单独堆 UI 特判。

### 5.4 镜头与键盘平移（P1 设计差异）



* Atomic：`Camera` 缩放限 `0.05..=8.0`，滚轮按 `1.2^delta` 并以光标为锚点连续缩放；方向键只在按下边沿移动 `80`（Shift 为 `160`）除以 zoom，长按不连续（`!event.repeat`）；`F1–F4` 视角书签、`V` 跟随、`H` 回基地、`Space` 事件轮巡 8 项（1600ms 重置）。边缘滚在 `EdgeScroll=yes`（实战包打开）、地图聚焦且指针在战术区时按 12px 边缘带、480px/s 恒定速度移动。

* Base：默认按键为按住连续滚动（`queue_keyboard_scroll` 读取 held 集合，支持可重绑的 Camera 命令），并有 `ScrollRate` 0–6 档、原生九分区速度与 16ms 斜坡 / 惯性；`MouseWheelZoom` 默认关，开启后用四档离散视野（0.8/1.0/1.25/1.5 参考视口），中键在战场内复位视野。默认滚轮在任意位置滚动当前建设条一行（按符号，不看倍率）。

* **判断**：Atomic 的滚轮连续缩放、光标锚点与高倍范围是现代化强项；但 “滚轮默认缩战术区”“方向键每次按下只移动固定一步、不连续” 会明显改变习惯。建议将 “滚轮模式”“方向键连续滚动 / 边沿 step”“边缘滚动速度 / 惯性” 配置化并持久化，而不是二选一砍掉。

**依据**：`crates/engine-client/src/window/controls/mod.rs`、`crates/engine-client/src/window/controls/selection.rs`、`crates/engine-client/src/window/controls/keyboard.rs`、`crates/engine-client/src/window/controls/radar.rs`、`crates/engine-client/src/window/controls/groups.rs`、`crates/engine-client/src/window/controls/feedback/pointer.rs`、`crates/engine-client/src/window/sidebar/mod.rs`、`crates/engine-client/src/window/loop_events.rs`、`crates/engine-client/scenarios/skirmish-pack/ui/commands.ini`、`crates/engine-client/scenarios/skirmish-pack/visuals/hud/cursors.ini`；`vera-mod-base:src/app/input/entity_pick.rs`、`vera-mod-base:src/app/input/dispatch/selection.rs`、`vera-mod-base:src/app/input/context_order/action.rs`、`vera-mod-base:src/app/input/camera.rs`、`vera-mod-base:src/app/input/keyboard.rs`、`vera-mod-base:src/app/input/dispatch/control_groups.rs`、`vera-mod-base:src/app/input/build_repeat.rs`。



***

## 6. 小地图

> 二次只读追查见
>
> [第六册：小地图 / 战术雷达专题复核](vera20k-minimap-differences.md)
>
> 。下表保留首轮交互摘要；雷达底图与 overlay 动态格、原生几何、对象 tracker、17 类雷达事件、外壳音画、动作白名单、Mini 光标与
>
> `HdRadar`
>
> / 干扰器等细节以第六册为准。



| 情形      | Atomic                                                                       | Base                                                                              |
| ------- | ---------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| 默认左键    | 经典模式：选中可行动单位时左键下令，否则定位；`--right-click-orders` 后与右键交换                         | 左键按上下文执行 `What_Action`（下令或定位）；`RightClickOrders=true` 时右键用于下令 / 上下文，左键用于选择 / 矩形框选 |
| 默认右键    | 经典模式：定位镜头；现代模式：下令                                                            | `RightClickOrders=false` 时右键定位；开启后用于下令                                            |
| 按下拖动    | `radar_pan_on_press`：在非下令按钮、非工具 / 控制和没有可执行上下文时，按下即进入 `dragging_minimap` 拖动平移 | 未发现对等 “按下拖动小地图” 路径；`VERA MinimapBeacons` 开启且处于放置信标模式、无选中时，雷达左键可放信标                |
| 放大 / 附加 | 小地图内可经 `radar_camera` 临时镜头按同一套地图拾取 / 命令规则解析；建筑投影、受击闪、事件轮巡                    | 原生 radar 保留表、追踪器与右键重定位；VERA 提供信标放置                                                |



* **判断**：拖动小地图平移是 Atomic 的便利差异，需手测确认不会和 “点小地图下令 / 定位” 冲突；Base 的信标相关能力依赖 Atomic 后续玩法，不作为纯 UI 缺口。

**依据**：`crates/engine-client/src/window/controls/radar.rs`、`crates/engine-client/src/window/controls/feedback/pointer.rs`；`vera-mod-base:src/app/input/radar.rs`、`vera-mod-base:src/app/input/dispatch.rs`、`vera-mod-base:src/app/persistence/options_profile.rs`、`vera-mod-base:docs/minimap-beacons.md`。



***

## 7. 光标、世界悬停与工具提示

> 光标平面（OS 硬件光标 vs 帧内软件光标）、焦点 / 指针锁定、提示清除时机与输入对话框鼠标拦截的二次复核见
>
> [第七册 §2、§8](vera20k-mouse-input-differences.md)
>
> 。

### 7.1 光标状态与 Ares 覆盖表（P2，部分依赖后续玩法）



* Atomic `visuals/config/cursor.rs` 的 `CursorState` 有 42 个固定状态（`Default`、`Select`、`Move`、`NoMove`、`Attack`、`ForceAttack`、`AttackMove`、`Guard`、`Deploy`、`NoDeploy`、`Enter`、`Capture`、`Repair`、`NoRepair`、`Sell`、`NoSell`、`Gather`、`Rally`、八向 `Scroll`/`Blocked`、六个 `Mini`、`AttackFar`、`FogMove`）加 `Bound(u16)` 能力绑定；`[Cursor:<state>]` 或 `[Cursor:Ability.<label>]` 支持 `Abilities`/`DeniedAbilities` 映射，软件指针在 HUD 最后绘制，并在聚焦丢失或呈现失败时回退系统光标。实战包已为 `RepairBuilding`、`SellBuilding`、`TogglePower`、`EngineerRepair/RestorePassage`、`CaptureBuilding`、`IVAN` 等绑定专用光标。

* Base `CursorFeedbackKind` 及 `input/cursor.rs` 包含更完整的情境：`NoEnter`、`Grind`、`RepairAction`、`RepairMode/SellMode`、`SellUnit`、`Demolish`、`WeaponDemolish`、`AirStrike`、`IvanBomb/NoIvanBomb`、`DisarmBomb`、`SuperWeaponTarget(CursorId)`、`PlaceBeacon`、`TogglePower`、滚动 / 拖拽 / 小地图 / 建造型渐进优先级，以及 `move_to_shroud`/ 迷雾格分支；另有 Ares `[MouseCursors]` 86 行数据表与 `Cursor.*` 覆写链路。

* **判断**：Atomic 的光标框架是可配置的，不是硬编码死表；缺的是业务状态覆盖面与 Ares 兼容表。许多状态（工程师进入、伊文炸弹、超级武器目标等）在 Atomic 还没有对应玩法，不能仅凭 “缺 Cursor 状态” 当独立封包缺陷；但应在玩法落地时同步补 Cursor 与点击反馈。

### 7.2 世界悬停提示（P1）



* Atomic：`controls/tactical.rs::append_text` 只对 `disclosed` 实体显示模板名称，采用 `Hover` 的 `delay..delay+duration` 窗口（默认 1s/10s）；镜头与指针静止时不会续期；无地形、格名、炮塔 / 乘员、护甲或 “不可见对象” 等提示。

* Base：`tooltips.rs` 有统一战术实体 / 地形提示：地形格 `TXT_SHADOW` 或坐标；实体名按阵营 / 本地化显示，必要时 `TXT_TECHNICIAN` 回退；IFV / 炮塔有成员 / 炮塔名；Ares `EnemyUIName` 可给非盟友显示外观名；同时受雾、隐形、伪装、已发现状态门控。

### 7.3 侧栏提示（P1）



* Atomic：生产格详情是即时的，内容为名称、价格行、配置 `Note`、拒绝诊断；普通 `Button` 只回退标签；`CounterBar` 显示 `demand / supply`；提示宽度上限 210，按视口向侧栏左侧翻转并夹取。它也支持 `1000ms/10000ms` 的通用悬停提示模型，因此不应写成 “Atomic 完全没有延迟提示”。

* Base：统一 `TooltipService`（1000ms 显示延迟、10000ms 自动隐藏、单计时器）覆盖：战术提示、电条双行 `Power = %d\nDrain = %d`、四标签页、维修、出售、上下滚动、雷达顶部外交 / 选项、全部 cameo（`TXT_MONEY_FORMAT_2` 名称 / 价格，空格换行，超武费用例外）、命令栏全部按钮与闭合拇指帽；禁用标签页 / 滚动带 `%s\n(%s)` 后缀；鼠标按键立即取消提示；提示框按屏幕边界翻边。

* **判断**：Atomic 的生产格即时详情在开发诊断上甚至更直接；缺口主要是**非槽格控件、禁用原因说明、本地化 / 键位提示、命令栏与电条的语义提示**。

**依据**：`crates/engine-client/src/visuals/config/cursor.rs`、`crates/engine-client/src/window/visuals/pointer.rs`、`crates/engine-client/src/window/controls/tactical.rs`、`crates/engine-client/src/window/hover.rs`、`crates/engine-client/src/sidebar/layout/interaction.rs`、`crates/engine-client/src/sidebar/layout/grid.rs`；`vera-mod-base:src/app/types.rs`、`vera-mod-base:src/app/input/cursor.rs`、`vera-mod-base:src/app/input/tooltips.rs`、`vera-mod-base:src/ui/tooltips.rs`、`vera-mod-base:docs/ares-cursors.md`。



***

## 8. 选中 / 悬停 HUD 与状态反馈



| 项目                | Atomic                                                                                                        | Base                                                                                                                                  | 分类                          |
| ----------------- | ------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- | --------------------------- |
| 选中 / 悬停血条与 Pip    | `visuals/gauges.rs`：选中 / 悬停血条、`PIPBRD` 框、建筑格、编队号、徽章 / 军衔 / 载荷 / 弹药 / 乘员（按配置）；有 `disclosed` 与 fog/blueprint 判定 | `ui_overlays.rs` 与 `render/selection_overlay.rs`：原生选中 / 悬停状态、维修 / 装填计时（`ConvenienceHelp`）、感应范围、超武建筑计时、Ares 自定义军衔 / 徽章、`HealthBars` 模式 | 对等；扩展选项另列                   |
| 选中单位当前行动 / 目标线    | 有指令落点扩散环（默认 500ms）、编队线预览、集路线、巡逻折线；**未见**为每个选中单位画持续到当前目标 / 攻击对象的行动线                                            | `target_lines.rs` 的 selected action lines（25 tick 计时）、 psychic detection 虚线、rally/control links，按当前仿真状态重算                             | P2 可观察反馈差                   |
| 全显血条 / 关系色 / 便捷帮助 | 未见 `[VERA] HealthBars`、`RelationColors`（Alt+A）、`ConvenienceHelp` 开关                                           | `options_profile.rs` + `presentation/ui_overlays.rs` 提供                                                                               | Base 扩展示意；Atomic 现有文档已列 M11 |
| 超武 / 停电倒计时队列      | 无右下角 Scenario/Super/Blackout 行，无 Compact/Grouped 折叠与滚轮切换；仅能由控件绘制 3px 黄条 / 计时进度                                | `presentation/super_timers.rs` 有视口右下角倒计时队列与建筑上充能行                                                                                     | 待 M10 玩法与后续 HUD             |
| 观察者条与计时           | 侧栏底板、旗帜条、对局耗时夹具仅在测试中存在；`-SPAWN` 的 `[IsSpectator]` 当前被拒绝                                                       | `observer_strip` 等观察者 UI、对局耗时与观察状态                                                                                                    | 待 M12 / 外部启动器边界             |
| 常驻快捷键提示与标题调试信息    | `redraw.rs` 无条件 `append_shortcuts` 在视口顶部绘制快捷键黑条；`display.rs::title()` 常驻哈希、帧、TPS、选中数、操作提示，并在规划中显示点数           | 无对应常驻覆盖条；操作提示走消息 / 工具提示与菜单                                                                                                            | P2 体验清理项                    |

**依据**：`crates/engine-client/src/window/visuals/gauges.rs`、`crates/engine-client/src/window/visuals/gauges/insignia.rs`、`crates/engine-client/src/window/controls/overlay.rs`、`crates/engine-client/src/window/controls/rally.rs`、`crates/engine-client/src/window/loop_events/redraw.rs`、`crates/engine-client/src/window/display.rs`、`crates/engine-client/src/window/hud/readout_tests.rs`、`crates/engine-client/src/app/cncnet/mod.rs`；`vera-mod-base:src/app/presentation/ui_overlays.rs`、`vera-mod-base:src/render/selection_overlay.rs`、`vera-mod-base:src/app/presentation/target_lines.rs`、`vera-mod-base:src/app/presentation/super_timers.rs`、`vera-mod-base:src/app/persistence/options_profile.rs`。



***

## 9. 对等能力、设计差异与易误报清单

以下项目容易在后续审查中被误写成 “Atomic 缺失”，先固定结论：



1. **Base 默认命令栏同为 6 槽**；11 是 `COMMAND_NAMES` 身份集，不是默认按钮数。Atomic 与 Base 的槽位差异核心在 `PlanningMode` 不可用及 `Team03/Beacon` 无对应动作，而非 “少五个按钮”。

2. **框选两仓都按投影锚点，不是整张 sprite 包围盒**。Atomic 的差别在于空框清空、只收本地候选、没有 “框内有绘制对象” 的预检；不要写成 “Atomic 只看锚点而 Base 按图形包围盒”。

3. **Base 默认&#x20;**`ShiftQueue=false`。Atomic 默认 Shift 批量最多 5 件，是更现代的默认值；不是 “Base 原本就有 Shift 批量而 Atomic 缺失”。

4. **Base 默认&#x20;**`MouseWheelZoom=false`，原版现场滚轮是侧栏滚动。Atomic 的滚轮缩放是现代化选择，不应记作缺陷；需记的是默认手感互换和缺少可配置开关。

5. **Atomic 已有维修 / 出售 / 供电 / 工程师修复 / 捕获光标映射**（经 `Abilities`/`DeniedAbilities` 与 `Bound`），不能写成 “光标只有默认箭头” 或 “没有维修模式光标”。缺的是完整上下文状态与 Ares 覆盖表。

6. **Atomic 的生产格提示是即时的且含名称 / 价格 / Note / 拒绝原因**；缺的是一般按钮、标签页、电条、维修 / 出售、滚动箭头、雷达顶部按钮、命令栏等提示，以及原生双行 / 禁用后缀 / 自动隐藏语义。

7. **Atomic 已对等或更强的能力**：0–9 十组编组（Ctrl 分配、Shift 追加、Alt / 双击 800ms 居中、按钮右键清除）、`M/N/P/Y/U` 选择导航、`F/O` 编队线与编队锁定、`V` 跟随、集路线（虚线旗杆 / 旗子）、事件轮巡、框选 1px 白线、选中 / 悬停血条、军衔 / 载荷 / 弹药 Pip、建筑放置预览 `PlaceImage`、精确像素拾取、`Fit/Integer/Fixed` 画布缩放与高倍视野。不要重复登记为缺口。

8. **超武倒计时队列、观察者条、**`HealthBars`**/**`RelationColors`**/**`ConvenienceHelp`**、Ares 光标表**：前三类部分属于 Base/VERA 扩展或已挂后续里程碑（M10/M11/M12），Ares 光标表按既有合同属于离线前端 / 后续接入；本册只记录 “玩家可见处尚不一致”，不把它们混称普通缺陷。

9. **边界外**：外部 CnCNet 大厅、联机房间、账号、主菜单壳、服务器中继、战役 / Mod 管理器不是本仓库要补的局内 UI；与这些壳相接的外部状态提示可以后续作为薄适配层记录。

10. **第七册纠偏补充**：Base 框选默认排除 `Structure` 建筑（Ares `MassSelectable` 例外）而 Atomic 会框入己方建筑；Base 非 Shift 空框释放会回落为释放点普通点击（选中地面单位时可能下令移动），不是单纯 “保留选择”；Base Shift + 点敌人会清空己方军队只留敌人（拒绝时保留原选择）；Base 右键取消一次剥一层模式、Atomic 一次清空全部已武装模式。详见[第七册](vera20k-mouse-input-differences.md)。



***

## 10. 建议的后续行动（按收益排序）



1. **消息与聊天底座（P0）**：定义 Atomic 原生消息行模型（前缀、颜色、时限、永久行）与局内输入行，接入本地系统行、聊天发送回执与 IME；不复制原生 14 槽实现。先支持本地 / 盟友 / 全员文本与系统反馈，再决定多人传输适配。

2. **外交对话框（P0）**：把现有只读列表升级为可操作面板；经受控的局内命令入口提交同盟改变，确认 / 失败都写入消息区，不与场景控制入口混权。

3. **规划模式收敛（P0）**：明确 `Route`/`Planning` 的统一模型：要么把现有临时巡逻折线升级为可编辑、可成员归属的规划图；要么明确降级为 “路线快捷方式” 并把命令栏槽位改名，避免 `Planning unavailable` 长期暴露。按合同应优先复用技能 / 效果管线，不自造互斥孤岛。

4. **选择语义决策（P1）**：放开可见敌方 / 盟友对象的只读单点选择（保留精确像素拾取）、支持按住 `T` 类型点选与结果消息、空框保留旧选择；三项都建议与真人手感复验绑定。

5. **局内设置注册表（P1）**：为右键方案、滚轮模式、方向键连续滚动、边缘滚动速率 / 惯性、Shift 批量、提示开关、显示辅助提供统一持久化与 UI；移除 `--right-click-orders` 只能在启动时存在的割裂。

6. **游戏内布局编辑与热键模型（P1）**：若排期允许，复用 `ui_canvas` 增加拖动编辑与 Save/Reset 覆盖；热键升级为带修饰键 / 解绑 / 分类的模型与图形键盘页。

7. **反馈打磨（P2）**：补齐命令栏 / 电条 / 标签页 / 维修出售 / 滚动 / 雷达按钮提示；为生产 / 标签 / 菜单接入 GUI 音与 `ScoldSound` 等价物；清理视口常驻快捷键条和调试窗口标题，改为可切换的帮助 / 调试信息。

8. **运行时验证清单（尚未执行）**：3840×2160、1920×1080、1280×800、1024×600 下侧栏裁剪与提示翻转；焦点丢失 / 恢复后系统光标与按下态；空框 / Shift 框 / 框到敌人；按住 `T` 与 tap 回退；经典 / 现代右键方案下战场与小地图；滚轮位于战术区、槽格、菜单时；边缘滚动到地图四角与高台；批量队列上限与拒绝；规划进出 / 删除 / 拒绝消息。



***

## 11. 后续分册

本册完成后，下一轮继续只读核对并另起主题文档（不把新结论堆回本表）：



* **第二册（已建立）：**[战场表现、渲染与音视频](vera20k-world-presentation-differences.md) —— 地图预置弹痕、特殊状态标记、动画 / 光束 / 粒子、光照 / 迷雾、缩放、音频仲裁、EVA 队列、音乐、字幕与 Bink 资产。

* **第三册（已建立）：**[终局呈现、战绩与对局管理](vera20k-hud-gameplay-differences.md)—— 胜负卡 / 计分页、战绩账本、终局输入与退出流程、存档 / 回放与辅助 HUD。

* **第四册（已建立）：**[外部适配、边界复核与未闭环清单](vera20k-boundary-and-open-items.md)——CnCNet `-SPAWN`、`spawn.ini`、观察席与局内边界复验，以及分册缺口 / 待验证 / 边界总表。

* **第五册（已建立）：**[文字字体、本地化与战场辅助指示](vera20k-text-and-world-indicators.md)—— 文字整形 / 字体回退与多语言目录、径向范围圈、选中建筑状态与产物图标、控制连线 / 飘字及电条 / 括号 / Pip 复核。

* **第六册（已建立）：**[小地图 / 战术雷达专题复核](vera20k-minimap-differences.md)—— 雷达底图 /overlay 动态格、原生几何与 shroud 高度、对象 tracker / 可见性、17 类雷达事件与 Space 环、外壳开合与音画、点击 / 动作白名单 / Mini 光标 / 信标及 HdRadar / 干扰器。

* **第七册（已建立）：**[鼠标输入与光标专题复核](vera20k-mouse-input-differences.md)——OS 硬件光标 / 帧内软件光标、焦点与锁定、左右键状态机、单点与框选、敌友 Shift 点按、双击与按住 T、右键拖屏、边滚、滚轮、中键、UI 捕获与生产格按下时机、编组按钮、编队线与编队锁定及输入基础设施。

## 修订记录



* 2026-12-18：建立首册；固定 Atomic `23ee3fc0` / Base `2b49b6823` 基线，完成 UI、菜单、命令栏、选择 / 拾取、小地图、镜头、提示、光标、消息与 HUD 的只读源码首轮审查。续建[第二册](vera20k-world-presentation-differences.md)（并修正首轮中伊文炸弹图标、断电图标、航迹 / 沉没与半透迷雾的过时表述）、[第三册](vera20k-hud-gameplay-differences.md)、[第四册](vera20k-boundary-and-open-items.md)、[第五册](vera20k-text-and-world-indicators.md)与[第六册](vera20k-minimap-differences.md)。

* 2026-12-18：追加[第七册](vera20k-mouse-input-differences.md)（鼠标输入与光标专题复核），在 §5 / §7 添加导引并在 §9 补充建筑框选、空框回落、Shift 点敌人与右键取消粒度纠偏；未执行实机验证。