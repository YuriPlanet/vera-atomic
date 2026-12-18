# VERA Atomic 与 VERA 20K 表现差异审查（七）：鼠标输入与光标专题复核

> **持续审查文档・第七册**
>
> 复核日期：2026-12-18。固定基线：`vera-atomic` `main` @ `23ee3fc0`，只读参考 `vera-mod-base` @ `2b49b6823`。
>
> 本册只做两仓源码、场景 INI 与仓内文档的静态只读核对，**未运行实机，也没有截图或逐帧画面对照**。凡涉及真实窗口焦点、硬件光标、输入延迟、手感与帧预算的结论，均只表示源码路径成立，仍需手测确认。本册对[第一册](vera20k-ui-mouse-differences.md) §5、§7 的鼠标与光标首轮摘要做二次深挖和纠偏；小地图内部交互以[第六册](vera20k-minimap-differences.md)为准，本册只补它与通用鼠标捕获的衔接。

## 0. 一眼结论

| 级别 | 主题 | Atomic 当前状态 | Base（VERA 20K）参考 | 归类 |
| --- | --- | --- | --- | --- |
| P1 | 光标平面与指针延迟 | 在帧内 HUD 末层绘制 `[Cursor:*]` 软件光标并隐藏 OS 光标；空闲 `CursorMoved` 只改坐标，等下一次帧重绘；低帧或表现降级回退系统箭头；无指针锁定 / `ClipCursor` | 正常桌面用 OS 硬件光标平面绘制当前游戏光标形状（位置不随渲染帧率卡住）；readback、触控、缩放边界或相对指针模式下回退软件绘制；Windows `ClipCursor` 可锁定到客户区（Ctrl+Alt+L），失焦释放、点击重锁 | 设计差异 + 可选增强缺口 |
| P1 | 单点拾取与框选模型 | 单点按 sprite 不透明像素与 GPU 同序深度拾取；框选按锚点、但**会框到己方建筑**；只接受本地玩家对象；空框（非 Shift）清空选择 | 单点按原生椭圆 `dx²+0.5·dy²<200` + 重叠次序，失败回退点击格地面列表头；黑雾格 / 雾冻建筑阻断；框选预检“框内画出了任何对象”（含敌方、建筑、黑雾下已注册移动对象），合格候选默认**排除建筑**（Ares `MassSelectable` 例外）；空框非 Shift 不保持，而是**回落为释放点普通点击** | 核心语义差异 |
| P1 | 非本地对象与 Shift 点按 | 点击敌 / 友 / 中立只用于世界下令判定，不能进入选择；Shift+点敌方无任何效果 | 单点可选中可见敌方 / 盟友用于检视（命令权限另判）；Shift+点敌人在己方军队选中时进入 toggle 分支，敌方 `Select` 会清空己方军队并只留下该敌人（被选择门拒绝时保留原选择） | 核心语义差异 |
| P1 | 右键拖动、边缘滚动与滚轮 | 右键拖动 5px 后 1:1 增量挪镜头；边缘滚只在战术区 12px 边带、恒速 480px/s；战术区滚轮按 `1.2^amount` 光标锚点连续缩放；槽格上只滚格且按幅度四舍五入；中键完全无动作 | 右键拖动是锚点虚拟摇杆（含边缘 ×4 加速、受 `ScrollRate` 影响、左键按住时冻结）；边缘滚按整窗 1px 边带、九分区、16ms 斜坡 / 衰减表、右侧降速道；默认滚轮在整屏任意处滚侧栏一行，`MouseWheelZoom` 开启才离散四档中心锚点缩放（带 .35 平滑），中键复位视野 | 设计差异（手感与默认方案） |
| P1 | 侧栏 / cameo 按下与释放 | 所有按钮、标签页、cameo、滚动按钮都在**按下捕获、抬起原位且 <5px** 时激活并重新校验资格；拖出后 pressed 高亮仍保持，抬起取消；生产格支持 Shift 批量（默认开、最多 5）、右键 Hold/Cancel 切换，无 Ctrl 无限 / Alt 前插 / 队列状态细分 | cameo 在**按下边沿立即执行**、不捕获；chrome 按钮按下静默捕获、抬起在按钮内才触发，拖出实时弹起、拖回恢复；生产格按 Running/Paused/Done/Queued/Started 与建造类型走完整原生分支；ShiftBatch、Ctrl 无限、Alt 前插、Shift 右键全取消均受 `VERA.INI [VERA] ShiftQueue` 控制（默认关）；按下时有 `GUIBuildSound` 与 EVA | 核心交互差异 |
| P1 | 编队线与编队锁定 | `F/O`；拖拽编队线经过 HUD 时**暂停采样**；预览先约束到可走合法唯一格再 Hungarian 匹配（33ms 节流）；只下普通 `Command::Move`；锁定只对单一平地 `Command::Move` 生效（AttackMove 不保持队形）；锁存当前帧格；侧栏反馈 | `F/O`；拖拽线夹到战术视口并**继续延伸**；显示原始点；按 `order_mode` 在攻击移动模式同样下发 AttackMove；锁定对 Move / AttackMove（地面）/ Shift / Alt 地面移动生效；锁存“当前或正在前往的格”；走消息列表 | 核心语义差异 |
| P2 | 双击、类型选择与模式取消 | 双击仅在右键下令模式、同一己方 handle、固定 400ms、屏内同模板；不支持按住 `T` 点 / 框；右键 / Esc 一次清空全部已武装模式 | 双击使用 OS `GetDoubleClickTime` 与系统拖拽矩形尺寸，基于同一窗口物理点，只对普通选择点击生效；按住 `T` 可点 / 框；右键取消“一次剥一层”已武装模式 | 交互语义差异 |
| P2 | 输入基础设施 | winit 全局 `ModifiersChanged` 维护修饰键；退出确认 / 外交 / 热键编辑三个输入态直接吞掉全部鼠标键与滚轮；无触控 | 自维护键盘边沿修饰键状态；菜单 / 对话框 / 键盘页可鼠标操作；触控会合成左键 / 右键 / 双指平移输入 | 设计差异 / 体验缺口 |

**一句话判断**：鼠标层不是“Atomic 少几个按钮”这么简单。Atomic 已有一套自洽的现代事件驱动模型（软件光标、槽格释放重校验、像素拾取、光标锚点连续缩放、1:1 拖屏、有限持久化反馈），与 Base 的原生/VERA 模型在**指针时序、按压捕获语义、选择准入、镜头控制曲线和编队规则**上有成体系的差别。真正需要补齐的不是复刻 `gamemd` 的底层实现，而是把可观察语义补成可配置、可测试的现代接口。

---

## 1. 对照范围与第一册纠偏

本轮复核的源码与配置范围：

* **Atomic**：`crates/engine-client/src/window/loop_events.rs`、`loop_events/redraw.rs`、`window/mod.rs`、`window/visuals/pointer.rs`、`window/controls/{mod.rs,selection.rs,feedback.rs,feedback/pointer.rs,keyboard.rs,groups.rs,overlay.rs,movement.rs,tactical.rs,hotkeys.rs}`、`window/formation_line/{mod.rs,assignment.rs,placement.rs}`、`window/formation_lock.rs`、`window/hud/{input.rs,state.rs,draw.rs,frame.rs,motion.rs}`、`window/sidebar/{canvas.rs,layout/hits.rs,layout/grid.rs,mod.rs}`、`window/display.rs`、`window/hover.rs`、`sprite.rs`、`sidebar/` 与场景包 `ui/*.ini` / `visuals/hud/cursors.ini`。
* **Base**：`vera-mod-base:src/app/handler.rs`、`src/app/input/{dispatch.rs,dispatch/selection.rs,dispatch/sidebar.rs,dispatch/control_groups.rs,dispatch/hotkey_dispatch.rs,entity_pick.rs,gadget_input.rs,command_bar_input.rs,camera.rs,hardware_cursor.rs,cursor.rs,touch.rs,tooltips.rs}`、`src/app/input/context_order/{action.rs,queue.rs,formation.rs}`、`src/app/input/{formation_line.rs,formation_lock.rs,sidebar_eva.rs,build_repeat.rs}`、`src/ui/gadget/{button.rs,tick.rs,focus.rs,list.rs}`、`src/sim/selection.rs`、`src/app/input/radar.rs`、`docs/formation-line.md` 等。

### 第一册需要补充 / 纠偏的口径

| 第一册原有口径 | 本轮复核后的准确表述 |
| --- | --- |
| “Base 框选候选过滤：被奴役、离线、掩体连接、无线电对接的对象在框选中被跳过” | 这些之外，`selection_dynamic_prefix` 默认还排除 **`Structure` 建筑**（仅 Ares `MassSelectable=` 或对应 band 可选项覆盖）；Atomic 的 `select_drag` 没有建筑排除，己方建筑锚点落入框内就会被框入。 |
| “空框无绘制对象时返回 `None`，保留选择” | 准确说是“不产生选择变更快照”，但释放动作已先由 `SelectAction::BoxSelect` 改写成 `SelectAction::Click(release_point)` 继续执行普通点击：经典 / 左键下令方案下，选中可动单位向释放点拖空框会走 `try_queue_context_order` 下达地面移动；Shift 空框才是完全无动作并返回。 |
| “Shift 点按敌方对象：Base 原生规则处理 additive” | 需要说明具体后果：己方选择首位是本地可命令对象时，Shift+点敌人会进入 `action 8` 分支，随后敌方对象的 `Select` 清空己方全部选择，最终只选敌人；若选择门拒绝该敌人则保留原军队。Atomic 则是过滤掉非本地句柄，Shift+点敌人静默无动作。 |
| “Base 原生右键取消” | Base `handle_tactical_right_click` 的 `cancel_armed_pointer_mode` 每次只取消**一层**已武装指针模式，然后重新判定右键下令 / 取消选择；Atomic `release_right` 在 `tool_armed()` 时直接调用 `key(Escape)`，一次清空 `canvas_cast`、巡逻折线、`target_mode`、`tactical_mode`、`sidebar.preview` 与侧栏反馈。 |
| “Base 点选受雾 / 隐形门控” | 还需要记录 `pick_object_at_point` 在点击格被黑雾覆盖，或该格建筑处于冻结雾时**直接返回无命中**，不会退到同格其他对象；Atomic 的像素 / 对象拾取没有对应的黑雾冻结建筑遮挡规则。 |
| “两仓框选都只看锚点，不看精灵包围盒” | 仍成立；但 Base 的锚点是 `screen_position(entity)`，同一套“未按 shroud 过滤”的绘制对象预检也按锚点是否落入矩形判断，所以预检和正式候选的几何一致。 |

---

## 2. 输入入口、焦点与光标平面

### 2.1 OS 硬件光标 vs 帧内软件光标

* **Atomic**：`redraw.rs` 在 `focused && cursor_inside && config.cursors.clips` 非空时，用当前 `pointer_state` 取 `[Cursor:<state>]` clip，由 `window/visuals/pointer.rs::append_pointer` 把帧按 `hotspot` 变换进 HUD 末层，帧序号来自挂钟 `clip.frame(now - start)`；随后 `gpu.window.set_cursor_visible(!software_pointer || gpu.presentation_degraded())`。也就是说正常游玩时 **OS 光标是隐藏的**，玩家看到的是随帧重绘搬动的 HUD 像素；一帧没画完或 GPU 表现降级（如读回 / 呈现失败标志）就露出系统箭头。`pointer_state` 为空、失焦、`cursor_inside=false` 或没有配置 clip 时都回退系统光标。源码里没有自定义系统光标形状 API（只调用 `set_cursor_visible` 显隐），没有指针锁定。

* **Base**：`hardware_cursor.rs::HardwareCursor` 在 Windows / macOS / Linux 非触控桌面通过 OS 光标平面显示当前游戏光标形状（`WINDOW_SYSTEM_DRAWS_CURSORS`），因此指针位置随 OS 光标事件走，不受每帧渲染耗时卡顿；`takes_cursor(state, id, frame)` 在 readback 帧、触控输入、失败状态、指针不在逻辑光标像素（`pointer_is_on_cursor`，允许 `scale+0.5` 余量）、缩放边界或锁定相对指针留下光标 sprite 等情况下拒绝接管，回退到帧内软件绘制；`show()` 在 draw 后把 offered/arrow/hidden 同步给系统。另有 `mac_pointer::MacCursor` 处理 macOS 自绘。

* **判断**：Atomic 的优点是光标完全由同一份 `CursorState`、同一套 SHP 帧与 UI 缩放绘制，跨平台表现一致、也容易资产化；代价是**低帧率时指针本体与热点也会跟着帧率走**，而且“指针可见性”依赖重绘循环。Base 的硬件光标平面不是“更真”，而是把“指针移动”和“形状更新”从帧循环中解耦。Atomic 需要决策的是是否增加可选硬件指针路径，以及是否至少把 `CursorMoved` 的空闲移动改为立即请求重绘（当前只改坐标，等下一帧）。

### 2.2 焦点丢失、光标离开窗口与指针约束

* **Atomic**（`loop_events.rs`）：

  * `Focused(false)`：`focused=false`、显示系统光标、`clear_pointer_capture()`（清 `world_pressed` / `right_pressed` / `right_dragged` / `pan` / `dragging_minimap` / `formation_key` / 画布 `capture` 等）、把 Shift / Ctrl / Alt 全置 false；`Focused(true)` 只恢复 focused。
  * `CursorLeft`：`cursor_inside=false` 并把系统光标设为可见，**不清捕获状态**（如果拖拽中离开窗口，指针捕获仍留在世界状态）；`CursorEntered` 恢复 `cursor_inside=true`。
  * `Resized` / `ScaleFactorChanged`：清 `display_camera` 与指针捕获、失效 presented 布局，等待下一次重建。
  * 没有 `ClipCursor`、没有把光标锁进客户区 / 窗口中心的选项；窗口最大化、跨显示器拖动、贴边边缘滚都可能让指针离开客户区。光标离开时边缘滚动立即停止（`cursor_inside` 门控）。

* **Base**（`app/handler.rs`、`input/cursor.rs`、`input/hardware_cursor.rs`）：

  * `Focused(false)`：`give_back_arrow()`（把系统光标交还系统箭头）、`release_cursor_confinement()`、`release_in_game_pointer_state()`（丢弃战术捕获、pan、band box 等）；`Focused(true)` 重新刷新指针并重申 confinement。
  * `CursorEntered` / `CursorLeft` 维护 `pointer_in_client`；离开窗口时默认不再绘制 `mouse.shp`，在 `hold_pointer_in_window`（mac 或缩放锁定模式）下则尝试拉回指针。
  * `CursorMoved` 的 `set_cursor_from_window` + 路由；鼠标按键按下时如 `lock_cursor` 选项开启且曾用 Ctrl+Alt+L 释放过锁定，会 `relock_cursor_on_click`。
  * `apply_cursor_confinement` / `reassert_cursor_confinement` 在 Windows 用 `ClipCursor` 把指针限制在客户区，每帧只在 focused 时重申；快捷键 `LockCursor`（Ctrl+Alt+L）切换，失焦释放。

* **判断**：Base 的锁定光标是**可选项**，不是默认强制；Atomic 没有这一项也符合“不搞桌面魔法”的简化路径，但对多显示器、边滚、拖框时指针滑出窗口的手感影响明显，且与 Base “按住 Shift 等修饰键拖动时指针不会跑出窗口”的稳定性有差。Atomic 失焦清修饰键比 Base 依赖自维护边沿状态更保守，能避免“失焦后 Alt 卡住”，这是现代实现的优点。

### 2.3 指针状态与形状覆盖

* **Atomic**：`visuals/config/cursor.rs` 固定 42 个 `CursorState` + `Bound(u16)`，含 6 个 Mini 态、`AttackFar`、`FogMove`；`feedback/pointer.rs` 的优先级为：模态画布 → `Default`；边缘滚动方向（若镜头被边界夹住则给 `Blocked*`，否则 `Scroll*`）；非世界区域且未拖小地图时，若命中 Minimap 则用临时 `radar_camera` 做实体拾取后套用同一 `context_cursor`；世界区域按 `context_cursor` + 画布施法 / 放置预览 / 战术工具解析 `CursorKind`；最后叠加 Mini 映射（要配置了对应 clip 才生效，否则回退完整尺寸状态）、`FogMove`（Move 且格非 Visible）与 `AttackFar`（仅在单选、当前状态为 Attack/ForceAttack、模板能力 `SearchArea` 最大半径小于目标格心距离时）。模态打开固定 `Default`。

* **Base**：`input/cursor.rs` + `CursorFeedbackKind` 的状态面大幅更宽（见第一册 §7.1：维修 / 出售 /  demolish / 空袭 / 伊文 / 超武目标 / 放置信标 / 拖拽 / Shroud 等）；`hardware_cursor::takes_cursor` 决定本次是硬件光标还是帧内软件光标，同一形状在两套平面上切换；小地图与 shroud 光标也在同一优先级链内（第六册已列）。

* **判断**：Atomic 的光标状态机是完整的，尤其是 `FogMove`、`AttackFar` 与 Mini 映射都有源码实现，不能记成“没有”；差距在**状态覆盖与硬件呈现**：`AttackFar` 只看单选与模板最大范围，`FogMove` 只看 Move 基础态，Mini 只有 6 态且缺 clip 时会露出大光标，边缘滚动光标只看边界预算而非原生滚动锁定态。应在对应玩法、Mini 完整光标和硬件指针路径落地时一起补，不要继续往 `pointer_state` 里堆只服务某一玩法的特判。

---

## 3. 左键状态机、按钮互斥与模式取消

### 3.1 Atomic 的按下 / 释放状态机

* **输入入口**（`window/loop_events.rs`）：先判 `input_dialog()`，是则 `clear_pointer_capture()` 后直接吞掉所有 `MouseInput`；否则 `canvas_pointer` 返回 true 即吞掉，否则进 `click`。`click` 用 `exclusive_pointer` 串行化左右键：**右键按下时左键按下 / 释放均忽略；左键按下时右键按下忽略；左键按住期间只允许右键释放通过**。左右拖动都使用同一欧氏阈值 `>= 5.0px`（`selection::is_drag` / `click` 判定），但阈值仅用于抬起时区分点击与拖动，不阻止按下时捕获。

* **经典模式 vs 右键下令模式**（`controls/mod.rs`）：

  * `right_click_orders=false`（默认）：左键按下按优先级记录 `WorldPress`：`Target(step)`（画布施法目标）> `Tactical(role)`（维修 / 出售等工具）> `Control(mode)`（AttackMove/Guard 等 `target_mode`）> `Formation{...}`（编队线）> `Chord(mode)/ForceMove`（仅无预览且经典模式，Ctrl/Shift/Alt 组合）> `Select(start)`。**所有左键下令与选择都在抬起时结算**；`Click` 小于 5px 时先走 `ordinary_click`：选中的可动单位点地面 → `Context` 下令；Shift+地面 → `Move`（append）；Shift+实体 → 选选择路径（己方 toggle，敌方被过滤）。空拖框（>=5px）直接进 `select_drag`，未命中己方对象时非 Shift 清空选择。右键无拖动释放时 `right_action`：拖动过 → 无动作结束 pan；`tool_armed()` → `CancelTool`；经典模式无 armed → `Deselect`。

  * `right_click_orders=true`（现代）：左键默认只记录 `WorldPress::Select` 做选择 / 框选，右键释放走 `issue_context_click(right=true)`，`ordinary_click` 在 `right_button == right_orders` 且非 Shift / 非巡逻时返回 `Context` 下令；右键无拖动且 armed → 先取消 armed 模式；双击同类选择仅在此模式下的左键普通点击触发。左键按下时的 `Target/Tactical/Control/Formation` 等优先级不受模式影响。

* **按下即记住模式、抬起校验**：`WorldPress::Tactical(role)` 在抬起时要求 `tactical_mode == Some(role)` 且 `target` 为空且无预览才执行；`WorldPress::Target(step)` 要求当前 `canvas_cast` 刷新后的 step 与按下时完全相同；`WorldPress::Control(mode)` 要求 `target_mode == Some(mode)` 才下令并退出模式。若鼠标按住期间按 Esc / 右键切换 / 预览打开导致状态变化，抬起只吞掉这一下，不误下旧命令。这是比“抬起时重新解析当前模式”更保守可靠的现代状态机，应保留。

### 3.2 Base 的按下 / 释放与捕获

* Base 左键在 `dispatch.rs` 中由 `tactical_mouse.begin_left_press` 记锚点并进入 `SelectionState::Pending`；`SelectionState` 在 5px 欧氏阈值处转 `BandBoxActive`，释放时为 `Click` 或 `BoxSelect`。阈值与 Atomic 一致（原生截断距离 `>4`），但 Base 的 `SelectAction::None`（按下未武装或被其他模式吞掉）在 `BandBox_LeftUp` 里会回落成 `Click(release_point)`，不是空操作。

* Base `TacticalMouseState` 左右共享同一个 `captured` 字节：`press_may_arm = !captured`，右键拖动状态有 `right_anchor / right_held`，左键有 `left_held`；`right_drag_owns_frame = captured && right_held && !left_held`，左键按住会冻结右键 pan；`end_left_press` 只要存在 captured 就清掉它，不论抢占的是哪个键；右键释放只返回“是否在捕获中 / 是否越过阈值”。Base 的阈值用每轴 `abs(delta) > 2 * 系统拖拽度量`（物理像素），不是 Atomic 的欧氏 5px。

* Base 右键按下本身不产生游戏动作（只记录 anchor 与捕获）；`handle_tactical_right_click` 在右键释放且非拖动时：`cancel_armed_pointer_mode` 取消一层已武装模式；否则按 `RightClickOrders` 走上下文下令（拒绝也消耗点击、不落入选择）；否则 `unselect_all`。与 Atomic 的“一次 Escape 全清”不同。

* **判断**：两者都把“下令 / 选择”压在释放上（Base 按钮 cameo 例外，见 §6.3），并且都有模式优先级；差别主要在**右键取消粒度、按钮并发状态模型、释放点回落**。Atomic 的按下记模式 + 抬起校验更利于防误触；Base 的 `SelectAction::None → Click` 与右键逐层取消更贴近红警原生肌肉记忆。建议 Atomic 把“右键取消全部 vs 逐个取消”做成可配置或至少明确一个文档化热键（如 Shift+右键取消全部），不要只留一种不可预期的行为。

---

## 4. 单点拾取、框选与选择语义

### 4.1 单点拾取：像素深度 vs 原生椭圆

* **Atomic**（`sprite.rs::pick`）：对每个候选 sprite 把光标反投影到世界并按 `frame.offset` / 尺寸取像素，忽略 `pick_through`、`opacity<=0`、非有限坐标和 Alpha 为 0 的像素；不透明（不透明混合且写深度）按 `(depth, 排序调整, 提交顺序)` 取最上；半透明 / 不写深度的候选以静态不透明深度为阈值后按 band、anchor 深度排序、朝向、索引取最上；命中非 `pickable` 的装饰像素时，只有同实体的 `pickable` 项也覆盖光标才返回该实体，否则返回无命中。无 sprite 时 `lib.rs::select` 回退 12px 内最近投影锚点。命中后最终只保留 `house == LOCAL_HOUSE` 的实体，因此即使 `pick` 拾到敌方，也不会进入选择，只用于上下文（例如攻击光标 / 下令目标）。

* **Base**（`entity_pick.rs::pick_object_at_point`）：先把窗口点转世界点与格；若点击格被本地观察者的 shroud 覆盖，或该格首个建筑处于冻结雾，直接无命中。否则在已注册对象中按 `ftol(dx² + 0.5·dy²) < 200`（水平约 ±14px、垂直约 ±20px 的椭圆）取最近，同分取 `encounter_order` 最先；还要过 `pick_admits_object`（存活、非 limbo、不被完全隐形且未被本地传感器发现等）。椭圆无命中则取该格地面列表头（整块 foundation 内任意格都命中的建筑、椭圆外的小单位、Terrain 对象；不查桥面列表；头项若不合格就“不向后找”）。然后 `ProcessClickCoords` 再对被选中的非本地对象套 `TypeInvisible` 等门控。

* **判断**：这是两种完全不同的命中哲学。Atomic 与现代等距游戏一致：**所见即所点**，透明像素穿透、遮挡按 GPU 深度、建筑必须在可见像素上点击；代价是极细长 / 斜放的 SHP 可能很难点，且大建筑的透明边角点到地面会下令而不是选中建筑。Base 原生椭圆 + 地面列表头则是“锚点附近加整格 / 整地基兜底”，大建筑与堆叠单位更好点，但会出现“点建筑透明角落仍选中建筑”和“椭圆优先级与视觉遮挡不一致”。不建议把 Atomic 退回椭圆；若要照顾红警手感，可加一个配置化的“辅助拾取半径 / 地基兜底”而不是换掉像素拾取。

### 4.2 框选：候选、空框与落点回落

* **Atomic**（`selection.rs::select_drag`）：拖框起止点先经 `clipped_drag` 夹入 `layout.tactical`；只检查 `frame.entities` 的**投影锚点**是否落在矩形内且在视口内，不使用 sprite 包围盒 / 像素；有 sprite 时还要在 `selectable_sprites` 中（`primary && pickable && !pick_through`），并排除 `hidden_entities`；不按层 / 类别过滤，因此**己方建筑也会被框入**。提交时再遍历 `found` 过滤 `house == LOCAL_HOUSE`；`!shift` 先 `selected.clear()`，所以空框、只框到敌友、只框到不可选对象都会清空原选择。Shift 框选只追加（`shift && click` 只有在单击路径才 toggle，框选路径无 remove）。

* **Base**：`SelectionState::BoxSelect` 先看 `!shift` 分支是否 `band_caught_drawn_object`。预检遍历绘制对象表：存活且非 limbo，其 `screen_position` 锚点在矩形内；建筑不检查雾与 shroud（只排除 `InvisibleInGame`），移动对象排除半透雾隐藏但不受黑雾过滤——所以框里只有黑雾下敌兵、敌方建筑或不可选对象也算“有东西”。有东西则走 `compute_box_selection_snapshot`：候选先过 `screen_position` 矩形、`is_local_band_candidate`（本地命令权限）与 `selection_dynamic_prefix`（**默认排除 `Structure`**，除非 Ares `MassSelectable`；排除被奴役、离线断电、掩体连接、与建筑无线电对接且站在建筑上的对象）；有对象但无合格候选则清空；Shift 框只新增未选中者，没有可加就保持不动。**预检无对象（非 Shift）时不进入框选清空，而是把动作改写成释放点 `Click`**，随后在普通点击 / 上下文下令路径处理。

* **判断**：第一册已经指出 Atomic 空框清空是手感缺口；本轮补上更关键的两点：

  1. **建筑框选差异**：红警习惯是“拖框选部队，不框建筑”，Base 默认遵守，只有 Ares `MassSelectable=` 的类型才允许框入；Atomic 会把基地建筑一起框选，容易导致“本来想框一队兵，结果把兵营 / 电厂都选上”。建议至少提供“框选排除建筑”配置或按 `Selectable` / 模板标签区分。
  2. **空框回落 vs 清空**：Base 非 Shift 空框释放等价于在释放点单击，可能因上下文对这队可动单位下移动令，也可能因无选中 / 无候选清空；Atomic 空框始终清空且不下令。两种都有误操作面，但 Atomic 的空框直接丢选择对新手更刺眼，建议先改成“空框保持选择”，再做可配置的“拖空框置零 / 释放点下令”。

### 4.3 非本地对象、Shift 点按与选择顺序

* **Atomic**：单点和框选最终都过滤 `LOCAL_HOUSE`，敌 / 友 / 中立不能成为选中对象；选择容器是 `BTreeSet<Handle>`，按句柄排序，不保留点击顺序；`queue_selection_voice()` 在变化时播放，`selected.first()` 取排序最小句柄作为“首个选择”的语音；状态栏 / 标题只显示 `count`。Shift+点己方实体 toggle；Shift+点敌方或地面实体：`ordinary_click` 对实体返回 `Select`，最终 `found` 中的非本地句柄被过滤，若没有其他命中且 `shift` 为真，选择保持不变。

* **Base**：`compute_click_selection_snapshot_with_playfield` 在 `additive` 且当前选择首位是本地可命令对象时进入 toggle 分支：点击已在选中的对象 → 取消该对象；否则尝试 `Select` 新对象。点击非本地对象是否可被加入由 `static_selection_gate` / `ControlProjection::can_select` 等决定，但只要它通过门控，非本地对象的 `Select` 会先 `Unselect_All_With_Mode_Reset` 清空己方军队，所以结果是“Shift+点敌人 → 只留下敌人用于查看”。若 `!additive` 或当前选择为空或首位非本地控制对象，则清空并只选该点击对象。选择顺序由 `selection_order` 与 authority ledger 维护，语音策略有 `FirstAdded` / `FirstAttempted` / `EveryAdded` / `Suppressed` 等，HUD 会按顺序展示。

* **判断**：第一册已把“放开可见敌友只读选中”列为 P1 产品决策，本轮补足 Shift+点敌人的具体后果与选择顺序差别。Atomic 的 `BTreeSet` 顺序使录音语音稳定但**与实际点击顺序无关**，在混合兵种选择时语音播报的可能不是玩家刚点的第一只；Base 的 ordered ledger 对多选语音 / 展示顺序更忠实。如果放开非本地只读选择，建议同时引入显式选择顺序列表或至少“最近点击优先”的语音策略，不要只改过滤条件。

### 4.4 双击与按住 T

* **Atomic**（`controls/mod.rs`、`feedback.rs`、`keyboard.rs`）：只在 `right_click_orders=true`、非 Shift/Ctrl/Alt、非巡逻、同一本地实体 handle 时比较 `last_click`，间隔 `<= 400ms` 触发第二次即清空 `last_click`，并重置导航与 `last_type`，调用 `select_same_type(camera, handle, whole_map=false)`：按 `display_frame.entities` 中**模板 id 完全相等**、本地、未 hidden、投影锚点在 `layout.tactical` 内的对象全选，不包含部署形态；不发生全图扩展。按 `T` 是 `Action::SelectType` 的一次性按键：首次选屏内同模板；若 `last_type == Some(template)` 且屏内集合非空且已全在选中，则扩到全图同模板。不能按住 `T` 点 / 框。

* **Base**：普通选择点击（`!T`、无 Shift/Ctrl/Alt、`queued_order_mode == Move`、现代 `right_click_orders` 开启）记录窗口物理点（经 `tactical_zoom.source_to_window` 还原）；双击判定用 `vera20k_gui::shell::list::is_double_click` + `host_double_click_limits()`：Windows 取 `GetDoubleClickTime()` 与 `GetSystemMetrics(36/37)` 的拖拽矩形宽高，非 Windows 为 500ms / 4×4。修饰键、T、被拒绝或非普通选择点击会清空双击链；匹配后 `compute_double_click_type_select` 只选屏内本地同类型，不允许全图兜底；它使用和 `T` 相同的 TypeSelect 种子逻辑（含规则允许的部署 / 回收形态与 Ares 类型选择键）。按住 `T` 时点击和框选都进入类型选择：点目标按类型批量、拖框按框内出现过的类型做屏内 / 全图匹配，结果写回消息区；快速按放则走屏内→全图 tap 回退。

* **判断**：Atomic 已经具备现代双击同类，不能再记成缺失；差异在触发条件（固定 400ms + 同一对象 vs OS 时间 / 物理点 + 同一窗口点）、形态覆盖（只看模板 id vs 部署形态种子）与 T 的可按住批量。建议把双击时间 / 距离阈值纳入配置以适配 OS 设置，并让 `select_same_type` 复用同一套类型种子定义，避免 T、双击、后续编队各自复制模板匹配逻辑。

### 4.5 框选线、选择语音与落点反馈

* **Atomic**：框选线是 1px 白线、由 `redraw` 用 HUD 矩形裁剪；拖框期间无“原生选择动作线”计时；移动 / 攻击命令成功后有约 500ms 的落点彩色扩散环（`controls/overlay.rs`，默认 `ClickMs=500`），选择变化会触发选择语音与战术确认。
* **Base**：`band_release` 在释放时先启动 action line 计时（即使空框也会触发旧选择的动作线闪现，注释提到这是原生顺序）；普通选择点击也启动 action line；单位移动 / 攻击有 `push_move_flash` 与消息 / 语音反馈；空框回落点击时同样可能触发地面移动的命令确认。两者视觉形式不同，不在本册重复展开（行动线归第二册 / 第一册）。

---

## 5. 右键拖屏、边缘滚动、滚轮与中键

### 5.1 右键拖动平移

* **Atomic**（`loop_events.rs`）：右键按下记录 `right_pressed=Some(cursor)`、`right_dragged=false`；移动时若距离按下点首次 `>=5.0px`（欧氏），置 `right_dragged=true` 且 `pan=Some(start)`；此后每次移动执行 `camera.center -= (next - old) / zoom`，`old=next`。也就是说跨过阈值的那次移动会把从按下点起的全部位移一次补上，镜头与指针保持 **1:1 抓取平移**（低 zoom / 高 zoom 均按世界坐标换算），无速度上限、无加速度、无惯性。`CursorMoved` 只要 `right_pressed` 或 `pan` 存在就立即处理，所以拖动中指针移到侧栏 / HUD 上方 pan 仍继续；若在 HUD 上释放且 `right_dragged` 为真，`hud/input.rs` 让出事件给 `click(Right, Released)` 正常结束 pan 并走 `release_right(Pan)`。右键拖动期间 `exclusive_pointer` 会屏蔽左键按下 / 释放。

* **Base**（`input/camera.rs`）：右键按下开始 `TacticalMouseState` 右键捕获并记录 render-target 像素锚点（先经缩放比例换算）；是否越过拖动阈值按每轴 `abs(delta) > 2 * 系统拖拽度量` 判定。越过阈值后不是 1:1 抓取，而是**锚点虚拟摇杆**：`right_drag_pan_step` 取从按下 anchor 到当前指针的位移（不是增量），乘以速度并除以 4，另有 `RIGHT_DRAG_RATE_BIAS=1`；当 anchor 与当前位移满足“锚点在距屏幕边 10px 内侧且朝该边推”时，该轴位移先提升到至少 5px 再 `<<2`（×4 边缘加速）。`ScrollRate`（`ScrollMultiplier` 默认 .07）影响滚屏；`right_drag_owns_frame = captured && right_held && !left_held`，左键按住会冻结右键 pan；`right_drag_pan_cursor_state` 给 Pan 光标。右键拖动期间 `scroll_input_locked` 同时禁用边缘滚动与 minimap press。

* **判断**：Atomic 的 1:1 拖屏是现代 RTS / 地图应用直觉，比 Base 的摇杆“越推越快、松手即停”更可预测；但 Base 的右键拖屏与 `ScrollRate`、边缘加速、左键冻结共享一套原生输入状态，且不会在拖框时误触左键。建议 Atomic 至少把右键拖动速度 / 是否 1:1 做成配置；另外记录 Atomic 的“左键按住时右键释放可通过”的互斥表，与 Base 共享 `captured` 的行为并不等价，手感测试要专门覆盖左右键交替按下的情况。

### 5.2 边缘滚动

* **Atomic**（`window/mod.rs::edge_scroll_direction`、`display::tactical_edge`、`timing::edge_direction`、`tick_camera`）：需要 `!canvas.modal`、无 `input_dialog`、热键 `edge_scroll()` 允许（实战包打开）、focused、`cursor_inside`、`pan.is_none()`，且指针在 `layout.tactical` 内、不命中任何 UI 控件。12px 边带：`<12` 或 `>= size-12` 为 −1 / +1（边界外 0）；返回两轴方向，对角线两轴都满速（不归一化）。每帧 `elapsed.min(0.1) * 480.0 / zoom` 移动，经 `PlayableView` 把可玩格（含高台投影）的 min/max 夹入战术矩形；地图小于视口时居中。无加速度、无衰减、无 `ScrollRate`、无“卡边界降速道”、无松手后的滑行。`pointer_state` 在边缘方向存在但镜头被夹住时显示 `Blocked*` 光标；右键拖动 / 指针按住世界 / 画布捕获都会阻止新的边滚，但已经 `pan` 时直接 `pan.is_none()` 停用。

* **Base**（`input/camera.rs`、`input/state.rs`）：`edge_scroll_intent` 在整窗 `view_w/view_h` 判定，`x<=0 || y<=0 || x>=w-1 || y>=h-1` 即触发 1px 边带（包含右侧栏最右列、窗口最下边），按 `0.16W / 0.21H` 等参考分割为 9 区，八方向不归一化；窗口速度表 `EDGE_SCROLL_SPEED_TABLE=[448,384,320,256,192,128,64,32,16]`，受 `ScrollRate` 0..6 截顶与 `ScrollMultiplier` 影响；每 16ms 通过 `CoastLevel` 递增 / 衰减（`EDGE_SCROLL_STEP_US` 等时间累加，带 catch-up），离开边带仍按衰减表滑行；按住右侧边缘有降速 lane `clamp(index+1,4,8)`；`scroll_input_locked` 在战术鼠标捕获、minimap 按住、触控时返回 0，同时锁住右键 pan；`camera_scroll_direction_allowed` 用移动预算判断边界，撞边时不升 ramp 但仍衰减；每步位移除以世界 zoom。

* **判断**：Atomic 的边滚“干净、无惯性、边界即停”对新手更可控，Base 的原生 9 区 + 惯性明显更“老红警”。差异不只在数值：Atomic 边带只服务战术区且会被 HUD 命中阻止，Base 整窗 1px 边带会包含侧栏最外侧，且 `scroll_input_locked` 统一管理鼠标捕获。建议把边带宽度、速度、是否惯性、是否整窗纳边做成 INI / 选项；至少不要把 12px 硬编码成唯一方案。Atomic 当前对“地图小于视口 / 高台投影夹取”的纯只读 `PlayableView` 做法是优点，应保留。

### 5.3 滚轮与中键

* **Atomic**（`loop_events.rs`）：`LineDelta.y` 原样作为 `amount`，`PixelDelta.y / 60.0`；若 `input_dialog` 或 HUD 预算超限直接返回。若 `presented_hit(cursor)` 存在且节点未 disabled、当前 eligible，且 sidebar 存在，就调用 `sidebar.canvas_grid_scroll(id, (-amount).round() as i32)`；只有可滚动的 `SlotGrid` 真正滚多行，普通按钮 / 不可滚格 / 禁用格直接无动作，**不会回退到世界缩放**。否则若未开模态遮罩、光标在 `layout.tactical` 内，则 `camera.zoom_at(cursor, 1.2_f32.powf(amount))` 以光标为锚点连续缩放（`Camera::zoom_at` 夹在 `0.05..=8.0`），不依赖修饰键或选项；无档位、无平滑动画、无中键分支（中键在 HUD 命中时被吞，在世界中 `click` 忽略）。

* **Base**（`app/handler.rs`、`screen_wheel`、`dispatch::wheel_notch`、`camera.rs`）：`LineDelta.y` 进 `wheel_notch`；`PixelDelta.y / 30.0` 后 `clamp(-3,3)`。超武倒计时面板悬停有优先滚轮路由；若 `options_profile.mouse_wheel_zoom` 开启且光标在战场，则走四档视野层级的离散循环缩放（参考视口约 0.8/1.0/1.25/1.5，锚点是战术中心而非鼠标，带约 0.35 的平滑 easing）；否则无论光标在战场还是侧栏，滚轮都滚当前 active strip 一行（按符号不按幅度；新增额外网格时先看悬停网格）；`mouse_wheel_zoom` 默认关闭。中键仅在选项开启且指针在战场时复位 `ViewDistanceTier::Default`，其余忽略。

* **判断**：Atomic 把滚轮默认绑定为“光标处连续缩放”，并让槽格滚轮有独立高优先级，属于清晰的现代方案；Base 默认把滚轮留给侧栏，缩放只在可选项里且是离散档位。两者不能互记缺陷，真正应补的是**配置与反馈**：是否允许 `MouseWheelZoom` 等价位；光标在不可滚控件上滚轮是否回退世界缩放 / 侧栏滚动；是否提供中键重置缩放；以及 `PixelDelta` 的单位换算是否需要与平台 / 设备灵敏度归一化（当前 Atomic 为 /60 且不夹取，Base 为 /30 夹 ±3，触控板体验可能明显不同，需实机确认）。

---

## 6. 侧栏、命令栏、菜单与 UI 捕获

### 6.1 UI 命中层、捕获与按压视觉

* **Atomic**（`hud/input.rs::canvas_pointer`）：`presented_budget_exceeded` 时释放清空所有捕获；否则先算 `hit=presented_hit(cursor)`、`blocked = !layout 存在 || outside tactical || hit.is_some()`。已有 `canvas.capture` 时：任何非捕获按钮 / 任何按键边沿都被吞掉；只有同按钮释放才清 `capture`，若 `dragging_minimap` 直接结束拖动返回；否则仅当释放命中原节点、节点未 disabled、当前 `eligible_now_with_frame` 仍成立、且是 Slider 或按下 / 释放距离 `<5px` 时激活。普通按钮、cameo、滚动按钮、标签页都在**释放**才执行；拖出按钮释放不激活。视觉上 `hud/frame.rs` 把 `pressed = state.capture.map(|c| c.node)` 传给绘制，`draw.rs` 的 Button 只要 `pressed == node.id || active` 就画 pressed_frame，因此**拖出按钮后按下高亮不会弹起**，直到松开捕获清除。无捕获时：释放事件若在 `blocked` 区域且之前有左键 / 右键世界按下，按“是否拖过 5px”决定让给世界完成拖框 / pan，还是吞掉取消点击；未拖过的右键在 UI 上释放直接清掉右键状态。按下若命中有效节点则建立 `Capture{node, slot, button, caster, hit, panel, start}`；`Minimap` 在 `radar_pan_on_press(right)` 时按下立刻进入 `dragging_minimap` 并调用 `pan_minimap`；Slider 左键按下立刻 `canvas_slider`，之后移动持续更新；其余都等释放。

* **Base**（`gadget_input.rs`、`ui/gadget/{tick.rs,button.rs,focus.rs}`）：每帧 / 每次输入先同步 chrome 按钮、cameo 与两个隐形 sticky `ClickRegion`（战术区、minimap 区），按 `chrome → tactical → minimap → cameos` 命中顺序（半开矩形、跳过 disabled），并带 sticky 焦点持有者。`GadgetBehavior::Cameo` 的 `cameo_action` 去掉 `LEFTUP` 后只要看到左 / 右**按下位**就转发 `id|0x8000[|0x4000]` 并消费，**按下即触发**、不捕获。普通 `Button` 的 `toggle_action`（G22 七行表）：按下静默捕获并置 `is_pressed=true`；光标移出按钮区域时通过 sticky 重派发把 `is_pressed=false`（弹起），移回则恢复；释放时以**实时光标位置**检查是否在按钮内并 toggle；若拖出时发生了抬起但中间没有任何 idle / 移动重派发，原生表在特定行仍会触发（源码注释明确记录了这个边界）。`hold-repeat` 完全靠 mask 位在每次 tick 重派发，没有独立计时器。Atomic 的按下高亮不随拖出取消，Base 会实时弹起再恢复；但 Base 的无事件间隔边界又可能“拖出后仍触发”，Atomic 的“释放节点必须等于捕获节点”在确定性上更好。

### 6.2 按钮、标签页、滚动与滑块

* **Atomic**：`canvas_activate` 的 Button 左键支持 Unavailable / ToggleOverlay / SwitchPanel / ScrollSlotGrid / Continue / CommandAction / RequestAbility；RequestAbility 还会验证按下时记录的 `caster` 在当前选择里仍有效；右击只在 `CommandAction` 解析成 `WindowKey::Group(group)` 时清空编组，其余按钮右键无动作。`PanelTabs` 左键在释放时重新计算同一标签矩形、仍 selectable 且当前可选才切换。`Slider` 左键按下即更新，移动继续，释放不要求 5px 距离。`ScrollSlotGrid` 按钮每次点击滚固定 delta，无按住连发、无滚动音 / 斥责音；`Tooltip` 与按钮 / 标签 / 滚轮都没有 GUI 音（第一册已记录）。

* **Base**：chrome 控件按钮与滚动按钮走 gadget `Button` 机器（释放内触发、拖出弹起、根据 mask 可能连发）；标签页切换有 `GUITabSound`，滚动条 / 不可滚时 `ScoldSound` 等声音；disabled 控件在 `hit_test` 直接跳过（点击会落到底层 / 区域而不是被 disabled 吞掉），Atomic 在 `presented_disabled` 时 `canvas_pointer` 返回 true 吞掉。Base 对话框 / 暂停菜单 / 选项页 / 键盘页由 `dialog_page`、shell 控件与滑块鼠标处理，有按钮音和鼠标导航；Keyboard 页还支持鼠标点选分类 / 列表 / 取消与滚轮。

* **判断**：Atomic 的“按下捕获、抬起重校验同一节点与当前资格”非常适合成本 / 选择 / 面板中的动态侧栏（避免按下后生产完成、选择切换、成本变化时错下命令），应保留，不要为了像 Base 改成按下即执行。需要补的是**按压反馈与其语义**：拖出按钮时是否让 pressed 高亮复位（仅视觉层可改，不影响确定性）、禁用状态是否应阻断世界点击或提示原因、以及按钮 / 标签 / 滚轮的 GUI 音与提示（第一册 P1/P2 已列）。

### 6.3 生产格（cameo）的鼠标语义

* **Atomic**（`hud/input.rs`、`sidebar/canvas.rs`、`sidebar/layout/hits.rs`）：左键 / 右键按下在 `SlotGrid` 上记录 `Capture{slot, hit}`，`presented_grid_hit(point, right)` 左键返回普通 identity（Panel / RequestAbility / ProductionHold / CastHold / PreviewBlueprint 等），右键只查 cast / production hit。释放时 `same_grid_press` 要求命中同一 `SidebarHit` 与同一 slot，`conflicts_with_cast` 通过后调用 `fresh_grid_click`：再次比较当前 `presented_grid_hit` 等于 `expected`、UI enabled、选择 / presented 未变、operation 状态与 `button_at`、成本 / 上限等，才执行。右键 `production_action` 是“当前 `held=false` → `ProductionHold{held:true}`（暂停）；`held=true` → `ProductionCancel`”，cast 同理 `CastHold` / `CastCancel`；左键按 `Action::RequestAbility` 或预览 / 放置 / 技能进入队列。Shift+左键在 `batch_command` 里把命令复制至多 `min(queue.capacity - orders.len(), 5)` 次（仅 `shift && !right`）；未看到 Ctrl / Alt 专用分支。没有 `GUIBuildSound` / EVA / 拒绝声（第一册已记音频缺口）。生产格详情是即时悬停 tooltip，内容含名称、价格、`Note` 与拒绝诊断，宽度 210。

* **Base**（`dispatch/sidebar.rs::sidebar_cameo_press`、`sidebar_eva.rs`、`build_repeat.rs`）：cameo 在**按下边沿**就调用 `sidebar_cameo_press`，没有 capture，因此按下瞬间的工厂 / 队列 / 上限状态决定一切。`sidebar_eva::cameo_click_with_queue` 按 `CameoPress::{Left, Right{shift}}`、当前队列、own factory 状态、`BuildingProductionQueue` 等得出 `CameoOrder`：

  * 左键：Done → `Place`（建筑进入 ManualPlace，并有 builder 检查 / 无 builder 则 ABANDON + `EVA_UnableToComply`；移动单位直接发 PLACE）；Paused → `Produce`（继续，不查 build limit）；其余满足条件 → `Produce`（开始 EVA）或 `EVA_UnableToComply` / 达到 build limit 无操作；busy 且结构条且未开 `Building Production Queue` 时拒绝。
  * 右键：own factory Running → `Suspend`（并可 `then_abandon`），Paused / Done / Queued / 无 factory 但队列有该类型 → `Abandon`（`shift` 决定 `all`）；无 factory 且 request Started 时先 Suspend 再 Abandon；右键任一 cameo 且存在 own factory 时先 `clear_building_placement`（再播声音 / 下命令）。
  * 每次成功判定后播放 `GUIBuildSound`、EVA 行、事件记录并写消息（如按类型命名的 EVA）；Shift+右键运行中取消（需 `[VERA] ShiftQueue=`）；开启选项后 Shift+左键对可批量移动类型重复 `ShiftQueueCount` 次（Ares 自动 5 次且不看选项；结构条不批量）；Alt+左键把等待队列中其他类型先 ABANDON 再插入新副本后重新排队（front-of-queue，仅开启选项且非结构条、非 Paused/Done）；Ctrl+左键切换该移动类型无限补造（保持队列 2 份，暂停时不补，每 45 tick 重试被拒；换世界清空）。
  * `ShiftQueue` 默认 **关闭**；关闭时零售行为是一次点击一单。声音 / EVA 每点击播报一次，批量不重复播放。

* **判断**：第一册已指出 Atomic 的 Shift 批量默认开是更现代的默认，Base 是选项；本轮补足“按下时机”的深层差距：Base 在按下瞬间执行，Atomic 在抬起重校验，谁更适合网络延迟 / 价格波动 / 工厂切换是明显不同的产品取向；Atomic 的重校验更安全但会让“按下后立刻切换选择”等操作取消建造，Base 让快速连点 / 按住有原生即时反馈。Atomic 缺少的不是某个单点快捷键，而是整套**队列状态与点击语义的类型化映射**（Running / Paused / Done / Queued / Started）及配套声音 / EVA / 消息。建议先把 `CameoPress` 状态表做成 INI 可配置的纯数据规则，再把 Ctrl / Alt / Shift 增强作为同一规则集的选项；不要继续在 `fresh_grid_click` 里堆分支。

### 6.4 编组按钮与命令栏

* **Atomic**：`group_button_action` 右键 → Clear；否则空组 → Assign；组内成员全在当前选择 → Center；其他 → Recall，语义与 Base `command_bar_team_press_action` 一致。差异在 `apply_group_action`：按钮按下的 Center 因为 `button && action == Center` 不调用 `groups.apply`，**不改变选择**，只按组内实体均值 `center_tactical`；键盘 Alt / 双击 Center 才调用 `groups.apply`（会按 `selected.first()` 是否在组 / 是否 movable 决定是否清空并重选）。任何非 Assign / Clear 动作只清 `tactical_mode`，不会清 `target_mode` / `canvas_cast` / `patrol`；Assign / Clear 连 `tactical_mode` 也不清。双击判定 800ms 且要求当前选择恰好等于该组（`group_matches_selection`）；右键清组不改变选择。按钮左键同样走 Canvas 捕获释放逻辑，无提示 / GUI 音。

* **Base**：命令栏 Team 按钮左键释放走 `dispatch_command_bar` → `handle_control_group_command(state, group, GroupPress::CommandBar)`，右键同样清组且不改选择；Center 通过 `team_selection` / `center_team_deselects` 处理：当前选择首位不是非建筑（即建筑）或不在组内时可能先清空选择，Ctrl / Shift / Alt 修饰键要求精确单修饰匹配（双修饰无绑定）；非 Assign 动作会清掉已武装的超武 / 维修 / 出售 / 信标等指针与地图模式。键盘双击同样 800ms、严格等于组才 Center，且只由普通 Recall 盖章。

* **判断**：两边在“组按钮三态”上已基本对等，不能写成 Atomic 编组缺失；差异在**Center 是否改变选择、是否统一清 armed 模式、双击 / 修饰键冲突策略**。Atomic 按钮 Center 保持选择的取向对现代玩家更友好，但 `tactical_mode` 清理条件不一致（Assign / Clear 不清除、Center 清一半）属于实现细节而非设计意图，应在统一输入状态模型时理顺。

---

## 7. 编队线与编队锁定

### 7.1 编队线

* **Atomic**（`formation_line/mod.rs`、`formation_lock.rs`、`loop_events.rs`、`controls/mod.rs`）：默认 `FormationLine='F'`，按住且无 Ctrl / Alt、非预览、非巡逻、选中可动单位 ≥2 时左键按下进入 `WorldPress::Formation`；Shift 在按下时决定 `block`。拖拽节点按 `NODE_SPACING=4.0` 才追加，`MAX_NODES=4096` 时用当前端点覆盖尾节点，`MAX_MEMBERS=20000`；线的最小总长为 `HALF_WIDTH=30`，block 只要存在节点即算命令。`CursorMoved` 里若 `formation_pointer` 返回 `Cancel`（模态）则清捕获；若返回 `Pause`（光标命中 HUD 或不在 tactical）则**不采样**，只更新 `formation_point`；回到世界后继续从原点追加。释放时 `path.push(camera.world(cursor))`，`release()` 在模态 / 预览 / 目标激活时 Cancel，否则 `is_order` 则 `issue_formation_path`，否则回落普通选择点击。预览 `formation_preview` 先把 `path.points(count)` 逐点经 `pick_cell` / 等距公式转为格，再用 `unique_cells` 重定位为合法且唯一的格（air-only 允许地图内任意格），按 33ms 节流；释放时 `queue_formation_cells` 用 `assign`（分块 Hungarian，预算 16M，块 16..128）匹配到**只属于 `Movable` 的单位**，逐单位压入 `Command::Move{append: self.shift}`。编队线永远下普通 Move，不读 `target_mode`/AttackMove；由于 `WorldPress` 优先级里 `Control` 高于 `Formation`，只要 AttackMove 等目标模式处于武装中，按 F 左键不会启动编队线。

* **Base**（`formation_line.rs`、`dispatch.rs`、`context_order/queue.rs`、`docs/formation-line.md`）：默认 `FormationLine='F'`（此时 Follow 移到 V；若在 Keyboard 页把 Follow 改回 F，Formation Line 自动清空，阻止同一键冲突）；`begin_formation_line` 只要键 held 且选中数 ≥2 就进入路径，Shift 按下时决定 block；`handle_cursor_moved_in_game` 把光标端点 `clamp_tactical_drag_endpoint` 到 tactical 矩形后**持续 `extend`**，即使指针在侧栏上也沿视口边继续加线点，不暂停；`dots()` 直接返回路径每成员世界点（block 从按下即显示，线至少两个点才显示；落在世界地面、会被建筑 / 单位 / 树遮挡，source 注释即如此）。释放 `formation.finish()` 得路径，`is_order()` 后 `queue_formation_line`：把 `Path.points(units.len())` 经 `world_point_to_cell` 与 `clamped_click_cell` 转成格，按当前 `order_mode` 用 `move_click_command` 下单——**攻击移动模式下编队线会下 AttackMove**；Planning Mode 下返回 false 不执行；否则回落 `band_box_left_up` 普通框选 / 点击。建筑不占点；求解使用分块 Hungarian（>128 分块，预算同量级）。

* **判断**：两仓的几何基础高度同源（4px 节点、30px 最小线、8 方向 block、Hungarian 分块），Atomic 的改进在于**预览先合法化唯一格 + 节流**，代价是“经过 HUD 暂停不补点”与 Base“贴战术边继续走”不同；语义差距是**攻击移动模式**：Base 文档明确编队线在 AttackMove 模式发 AttackMove，Atomic 编队线始终发普通 Move 且在靶模式激活时根本不会进入编队线。如果玩家 Armed AttackMove 后按 F 期望排线攻击，Atomic 当前会变成给当前目标下 AttackMove，这是明确的可观察差异，应修。

### 7.2 编队锁定

* **Atomic**（`formation_lock.rs`、`controls/movement.rs`）：默认 `FormationLock='O'`；`toggle` 要求选中 ≥2 可动单位；若所有选中都属于同一锁定组则解锁，否则为整批建立新组，并把每个单位当前 `frame.entities` 的格 `(x>>32, y>>32)` 存为相对偏移基准；`retain` 在每次同步时移除已不在场的句柄。`seeds(units, target)` 要求所有选中都已锁定，按组内相对当前组中心的均值和总中心差算出每个目标格，以保持多个锁定组之间的相互站位；`formation_cells` 先试 `pick_cell(camera, screen(seed))`，否则用等距公式反算格，再 `unique_cells` 重定位到合法唯一格（air-only 允许非可走地图格，混合陆空不允许）。`issue_move` 只有在 `movement_target_commands` 恰好产生单个 `Command::Move` 且 `entities == selected_capability(capability)` 时才调用 `issue_locked_formation`，并直接为每个单位压入 `Command::Move{append:self.shift}`；因此**右键 / 经典左键的普通地面 Move、Shift 追加移动、Alt 强制移动（走 `issue_move`）会保持队形**；AttackMove 走 `issue_target` 直接构造 `Command::AttackMove`，**不会保持队形**；地块 / 表面混合、空中与地面混合、`MoveOnSurface` 多命令时也不应用。反馈走侧栏 `Feedback::FormationLocked/Unlocked` 而非消息行；`FormationLine` 与 `FormationLock` 均在合成键事件中被过滤，避免按住键期间的重复触发。

* **Base**（`formation_lock.rs`、`context_order/queue.rs`、`docs/formation-line.md`）：默认 `FormationLock='O'`；`FormationLocks` 为每个单位保存 `(formation id, offset)`，锁定时的单元位置取“当前所在格；若正在移动则取它正在前往的目标格”（`heading_cell` 逻辑见文档与调用方）；`move_cells` 要求选中 ≥2 且全部锁定，按组中心与目标点击格重算每个成员格，多个编队一起下令时还保留彼此站位，部分成员下令时保留其局部形状；只要选中里混入一个未锁定对象就退回普通点击。在 `context_order/queue.rs` 中，非 Planning、非点击敌方对象 / 物体目标、非 `force_move_object` 的普通地面点击会算 `locked_cells`；`order_mode` 为 `Move` 或 **`AttackMove`** 时都把对应成员的目的格替换成锁定格（文档明确：移动 / 攻击移动、Shift 排队、Alt 强制移动都保持形状）；点击敌人对象走攻击 / 特殊动作时不套用。锁定结果走消息列表告知锁定数量。

* **判断**：两边锁定目标的**语法**已对齐（F/O、相对站位、多个编队保持相对位置、混合未锁定回退普通），差距集中在三条可观察规则：**AttackMove 是否保持队形（Atomic 否、Base 是）**、**锁定时的单元格快照取当前位置还是行进目标格（Atomic 当前帧 vs Base heading）**、**反馈走侧栏还是消息列表**。另外 Atomic 的 `seeds` 用当前帧格重新计算相对中心，移动中锁定得到的形状会随当前站位偏移（与 Base 取行进目标格的稳定形状不同），在“部队行进中按 O 再下令”场景会产生不同结果，应作为后续回归场景。

---

## 8. 其他鼠标相关输入细节

* **修饰键来源**：Atomic 完全依赖 winit `WindowEvent::ModifiersChanged` 更新 Shift / Ctrl / Alt，失焦时全清；Base 的 `handler.rs` 明确不靠 `ModifiersChanged` 更新对局输入，而由键盘按下 / 抬起边沿维护 `HeldModifierKeys`（注释指出 macOS 下修饰键事件会丢失 Ctrl），窗口失焦单独清理。在 Windows 正常键盘上两者应等价；macOS 或输入法 / 远程桌面下是否出现“按住 Ctrl 点击被识别成普通点击”的差异需实机确认。Source 层面 Base 的做法更抗平台事件丢失，Atomic 可以保留 winit 状态但增加按键边沿校准。

* **模态输入拦截**：Atomic 的 `input_dialog()`（`controls.confirm_exit`、`controls.diplomacy`、热键编辑 `hotkeys.edit_key` 等）打开时，`MouseInput` 先清捕获并直接返回，`MouseWheel` 也直接返回，`CursorMoved` 只记坐标；这意味着退出确认、外交只读页、热键编辑器都不能用鼠标点击按钮 / 翻页 / 选择条目，只能键盘操作（Esc / Enter / Tab / 字母）。Base 的暂停菜单、Options、Keyboard 页、Saved Game 页等都有专门的 `dialog_page` / shell 鼠标路径（滑杆可拖、列表可点、按钮有音效）。Atomic 的 Canvas `SettingsOverlay` 是鼠标可用的，但只要 `input_dialog()` 为真就全部被拦截，这是可复现的鼠标盲区。

* **提示清除**：Base `tooltips::on_button_event` 在任意鼠标键按下 / 抬起时清除提示与计时器；cameo 悬停进入把延迟覆盖为 0（G7），`gadget_input` 每个 tick 调 cameo 悬停 tooltip。Atomic 的 `Hover` 以指针所在像素 / 悬停对象变化重置延时（默认 1s / 10s 窗口），`MouseInput` 没有专门的“任意鼠标键清提示”逻辑；生产格详情是即时 tooltip，普通按钮回退标签。具体差异可观察为：按住 / 点击后 Base 提示消失，而 Atomic 若指针不动且同对象悬停窗口未过，提示可能继续显示——这需要运行时确认，但源码上确实没有对应的按键边沿清除。

* **滚轮在错误区域的回退**：Atomic 在 HUD 命中但不可滚（普通按钮 / 禁用格 / 不可滚格）时吞掉滚轮且不缩放世界、不滚侧栏；Base 非 zoom 模式下滚轮几乎总落在当前侧栏条（除超武面板 / 悬停新网格），会让“滚轮在侧栏空白处无反应”与“滚轮跨到战场仍滚侧栏”形成明显手感差。已在 §5.3 记录，应在选项层明确默认。

* **触控与手写板**：Base `input/touch.rs` 把触控合成同一套 `CursorMoved` / `MouseInput`：单指点按合成左键、拖过阈值转左键拖框 / 滑杆、长按静止触发右键、双指按质心位移平移镜头（`pan` 为 1:1 抓取，注释对比右键摇杆）；Atomic 的 `WindowEvent` 匹配没有 `Touch` 分支，也不做合成。此差异属于平台输入支持，不是普通桌面鼠标缺口，但若后续要上触屏 / Steam Deck 需要单列。

---

## 9. 对等能力、易误报与优先级

### 9.1 不要重复登记为缺口

1. **Atomic 不是没有光标配置**：`[Cursor:*]` 42 态 + `Bound(u16)` 能力映射、`Abilities/DeniedAbilities`、6 个 Mini 状态、`FogMove`、`AttackFar` 都由配置驱动；只是 OS 呈现方式、Mini 完整度、边缘预算和部分状态覆盖不同。

2. **Atomic 不是没有选择 / 下令反馈**：已有选中 / 悬停血条、选择语音、500ms 落点扩散环、编队线 / 锁定、攻击移动 / 强制攻击 / 区域警戒 chord、经典 / 现代右键切换、双击同类、Shift 框追加、双击 800ms 编组居中、`M/N/P/Y/U` 选择导航、`V` 跟随等；不要写成“只有最基础点击”。

3. **两仓框选都按投影锚点**，不是矩形覆盖 sprite 像素；Atomic 的建筑框选问题来自“不排除 Structure”，不是“看包围盒”。Base 建筑排除也是可被 Ares `MassSelectable` 覆盖的规则项，不是绝对。

4. **Base 默认滚轮不是缩放**：`MouseWheelZoom` 默认关；Atomic 默认滚轮缩放是现代化选择，不是缺陷；需要补的是可配置与反馈一致性。

5. **Base 默认 Shift 批量也不是开**：`[VERA] ShiftQueue=` 默认关闭；Ares 在游戏时移动单位自动 5 连是兼容扩展，不是 VERA 选项默认。Atomic 默认最多 5 件批量是更现代的默认，但不能把 Base 开启后的全部能力（Ctrl 无限、Alt 前置、Shift 右键全取消）记成 Atomic 已有。

6. **Atomic 的按下捕获、释放重校验并不是“卡手”缺陷**：它避免按下后状态变化导致的错单，是安全优势；需要改的只是视觉上拖出按钮是否复位，以及部分禁用态是否吞掉世界点击的体验取舍。

7. **Base 的右键拖屏 / 边滚惯性 / 取消一层 等属于原生手感取向**，不应全部归为“Atomic 缺功能”；建议通过选项兼容红警肌肉记忆，同时保留 Atomic 现代默认。

### 9.2 本轮新增的源码确认差距（按建议优先级）

| 优先级 | 差距 | 所在节 | 建议前置 |
| --- | --- | --- | --- |
| P1 | 框选会把己方建筑一起选中，且空拖框直接清空选择 | §4.2 | 纯选择层：加 Structure 排除 / 可选项与空框保留；不影响仿真 |
| P1 | 不能只读选中敌 / 友对象；Shift+点敌人无任何反应；选择顺序丢失导致语音 / 展示不按点击顺序 | §4.3 | 表现 / 输入只读状态；命令权限仍按归属 |
| P1 | 编队线在目标模式武装时无法进入且永远只下 Move；编队锁定不作用于 AttackMove，锁定格取当前而非行进目标 | §7 | 编队输入层与上下文命令组合；需纯 INI / 回放回归 |
| P1 | 光标是帧内软件绘制且空闲移动不立即重绘；无硬件光标平面与光标锁定选项 | §2.1、§2.2 | 表现层窗口能力，可选配置；先做立即重绘 / 锁定开关再评估硬件光标 |
| P1 | 右键拖动 / 边缘滚 / 滚轮全部硬编码为单一现代方案，缺少 Base 那套可配置曲线与中键复位 | §5 | 输入选项注册表与 `VERA.INI` 等价持久化；不改变仿真 |
| P1 | 侧栏 cameo 缺少队列状态细分（Suspend/Abandon/Place/Queued/Started）与 ShiftQueue 选项族、Ctrl 无限、Alt 前置、完整声音 / EVA / 队列消息 | §6.3 | 需先把生产队列事件 / 状态暴露成可配置数据规则；音频反馈随第一册消息与音效项 |
| P2 | 退出确认 / 外交 / 热键编辑输入态全部吞鼠标；普通 HUD 按钮 / 标签页无按压弹起语义与 GUI 音 | §6.1–6.2、§8 | Canvas 输入层加可点击焦点与按键清除提示；音效事件表 |
| P2 | 双击固定 400ms 且同 handle、仅模板 id，不含部署形态；不支持按住 T 点 / 框 | §4.4 | TypeSelect 统一种子与双击阈值配置 |
| P2 | 中键无动作；右键取消一次性清全部模式；滚轮在不可滚 HUD 上吞掉不回退；触控未接入 | §3.2、§5.3、§8 | 输入选项与平台适配 |

### 9.3 需要产品决策而非直接修的事项

* **像素拾取 vs 椭圆 / 地基兜底**：保留 Atomic 像素拾取，可选增加“锚点附近 / 建筑地基兜底”的辅助拾取半径，而不是切换回 Base 椭圆。
* **1:1 拖屏 vs 摇杆拖屏、连续缩放 vs 四档缩放、边滚恒速 vs 惯性**：两者都有充分理由；建议每个轴提供默认策略 + 可持久化选项，默认值可按 L3 现代直觉选择。
* **是否允许选中敌友做只读查看**：是 P1 的产品体验需求（查看血条 / 信息 / 观察敌人），不是复制原生；放开后需定义选择顺序、语音与命令拒绝对话。

---

## 10. 未执行验证清单（源码之外）

以下项目影响“100% 观感确认”，必须在实机 / 截图阶段验证，不能仅凭本册源码结论宣称：

1. **光标延迟与帧率**：在 30 / 60 / 144Hz 或 GPU 降级时拖动光标、拖框、右键拖屏，比较 Atomic 帧内软件光标与系统光标的跟手性；验证 `CursorMoved` 空闲不立即重绘是否产生可见迟滞。
2. **窗口焦点 / 多显示器**：Alt+Tab、点击其他窗口、最小化恢复、跨显示器拖出窗口、任务栏遮挡、最大化贴边；检查光标显隐、修饰键是否卡住、拖框 / pan 越界释放、边缘滚停止与恢复。
3. **拾取与框选边界**：大建筑透明角、细长 SHP、重叠单位、黑雾 / 半透雾中的敌建筑与单位、Shift 点敌人、空框 / 框到敌人 / 框到己方建筑、Shift 框已有选择；验证是否符合本册源码推断。
4. **按钮与 cameo 时序**：按下后拖出按钮 / 拖回、按下后选择变化 / 生产完成 / 成本不足 / 面板切换再抬起、按住不放的重复、右键暂停 / 取消与右键拖屏离开、Shift 批量上限与容量不足、禁用控件点击是否穿透或吞掉。
5. **镜头输入**：经典 / 现代右键方案下拖屏、左右键交替按下、边滚四角与高台、地图小于视口、窗口缩放下的 12px 边带；滚轮位于战术区 / 生产格 / 非滚控件 / 模态遮罩；中键；触控板 `PixelDelta` 灵敏度。
6. **编队线与锁定**：F / Shift+F 经过侧栏、HUD、战术边缘；目标模式 / 巡逻 / AttackMove 武装中按 F；锁定状态下的普通移动、Shift 追加、Alt 强移、AttackMove、混合陆空、多个锁定组、选中部分成员、解锁与成员死亡；验证是否与上述源码规则一致。
7. **输入对话框**：退出确认、外交页、热键编辑器打开时点击底层或按钮；注意当前源码预期鼠标完全无效，确认是否有可点击替代入口。
8. **跨平台 / 输入法**：macOS 修饰键丢失场景、Touch / 触控板、InputMethod 打开时的修饰键与鼠标点击；对比 Base 自维护 `HeldModifierKeys` 与 Atomic winit `ModifiersChanged`。
9. **工具提示**：按住 / 点击鼠标后 Base 清除与 Atomic 保留的差异；不同分辨率下生产格即时 tooltip 与 Base 延迟 tooltip 的遮挡 / 翻转。

---

## 11. 分册关系与修订记录

本册是 [第一册](vera20k-ui-mouse-differences.md) 中鼠标与光标专题的第二次只读追查；小地图内部交互以[第六册](vera20k-minimap-differences.md)为准，世界表现 / 音视频见[第二册](vera20k-world-presentation-differences.md)，终局与对局管理见[第三册](vera20k-hud-gameplay-differences.md)，外部边界与总表见[第四册](vera20k-boundary-and-open-items.md)，文字与辅助指示见[第五册](vera20k-text-and-world-indicators.md)。

* 2026-12-18：建立第七册；固定 Atomic `23ee3fc0` / Base `2b49b6823` 基线，只读追查鼠标输入、光标平面、焦点 / 锁定、左右键状态机、单点与框选选择、Shift 与敌友选择、双击 / T、右键拖屏 / 边滚 / 滚轮 / 中键、UI 捕获与生产格按下时机、侧栏 / 编组按钮、编队线与编队锁定、修饰键 / 模态 / 提示 / 触控等路径；补正第一册关于建筑框选、空框回落、Shift 点敌人与右键取消的细节，并记录运行时验证清单；未执行实机验证。