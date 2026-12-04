# 局内 HUD 画布配置

画布由纯 INI 描述，只负责表现和输入映射；它不持有或修改仿真规则。默认预设为 [Atomic 矢量 HUD](../crates/engine-client/src/bin/support/ui-modern-default.ini)，可选 [经典资源预设](../crates/engine-client/src/bin/support/ui-yr-classic.ini) 从调用方提供的资源源读取素材。仓库不包含游戏素材。源素材尺寸和坐标用于布局，不代表窗口手感已经验收。

窗口使用 `--ui-layout <INI路径>` 选择画布；省略时使用内嵌的 Atomic 默认布局。F5 重新加载配置和资源，候选配置失败时保留当前界面。例如，在拥有原版素材的现有零售场景使用经典资源预设：

```powershell
$classic = './crates/engine-client/scenarios/classic-ai'
$anytown = './crates/engine-client/scenarios/anytown'
$layout = './crates/engine-client/src/bin/support/ui-yr-classic.ini'
$game = $env:VERA_ASSET_ROOT
cargo run --locked -p engine-client --bin vera-client -- $game multimd.mix XMP03T4.MAP --scene "$classic/retail-scene.ini" --rules "$classic/retail-rules.ini" --ai "$classic/ai.ini" --sidebar "$classic/sidebar.ini" --visuals "$classic/visuals.ini" --strings "$classic/strings.ini" --audio "$anytown/audio.ini" --ui-layout "$layout"
```

`[UiLayouts]` 的 `Default` 指定默认布局，`Side0`、`Side1`、`Side2` 可选择阵营布局；`ScaleMode=Fit|Integer|Fixed` 控制逻辑像素到屏幕的比例，`FixedScale` 用百分比。`[UiLayout:名字]` 的 `Roots` 列出根节点，`Width` 和 `Height` 给出基准尺寸。节点使用 `[UiRegion:名字]`、`[UiContainer:名字]`、`[UiWidget:名字]`，通过 `Children` 组合。`Type=Tactical` 的区域是战术地图。

通用几何字段有 `X`、`Y`、`W`、`H`、`Dock`、`Anchor`、`Flow`、`FlowColumns`、`Gap`、`Padding`、`Clip`、`Floating` 和 `Z`。宽高可为 `Fill`；停靠按声明顺序消耗可用矩形，浮动节点不占用。`AfterGrid=名字` 将节点放在对应槽位网格最后一个完整行后；固定高度的节点默认按 `Y+H` 为其预留空间，`H=Fill` 默认不预留空间并由父节点裁剪。可选 `AfterGridReserve=非负像素` 显式覆盖该节点的预留值，须与 `AfterGrid` 一起使用；网格取所有关联节点预留值的最大值。绘制与命中共用计算出的矩形和裁剪区域。

经典预设在固定 1× 尺寸保留 50 像素行距和三阵营素材的实际箭头大小。苏军与尤里的七行临界高度为 602 像素：此时箭头底部超出屏幕，绘制及命中共同使用父区域内的可见部分；盟军七行临界高度为 610 像素。

`Type=SlotGrid` 绑定 `Panel=Active` 或具名面板，使用 `Origin=x,y`、`CellSize=w,h`、`Columns`、`PitchX`、`PitchY` 和 `MaxSlots` 描述槽位；`RowChrome`、`ClockOverlay`、`HoldBadge` 可引用具名图像。`VisibleWhen=Condition(名称)` 与 `TimerStatus=状态名` 分别绑定条件和倒计时。画布条件在可信观察者 House 上求值；需要实体 `Self` 的条件在该上下文不适用，按关闭处理。`TimerStatus` 显示绑定的可信施法实体上的有限状态。按钮的 `Action` 可使用 `RequestAbility(名称)`、`SwitchPanel(名称)`、`ToggleOverlay(节点)`、`CommandAction(名称)` 或 `ScrollSlotGrid(网格,步数)`。规则名默认严格校验；显式 `Optional=yes` 时缺失绑定不会成为其他规则的隐式别名。

可选 `SwitchPanel` 的目标不在实际加载的侧栏中时，按钮显示为禁用状态。Shift 批量入队受当前队列空位限制，省略 `Scope` 时按 `Entity` 作用域计算。

`[UiImage:名字]` 可声明 `Archive`、`Image`、`Palette`、`Frame`、`Mode` 和 `FallbackColor=r,g,b,a`。`Image` 与 `Palette` 必须同时提供；纯色节点可只写 `FallbackColor`。`Archive` 是调用方解析的有序逻辑归档名列表，省略时使用调用方的默认来源；声明完整但资源缺失时使用指定回退色。`Mode=Image` 将整图居中等比缩放到容器内，`TileX` / `TileY` 按统一源像素比例平铺并裁掉末块，`NineSlice` 由 `Insets=左,上,右,下` 指定源像素边界，边角保留比例，中间区域平铺裁剪。`Tint=r,g,b,a` 逐通道乘以图像的颜色和透明度，可将按源索引透明的图像作为半透明暗色遮罩。按钮可引用 `ImageRef`，并用 `HoverFrame`、`PressedFrame`、`DisabledFrame` 指定状态帧；不存在时回退普通帧。`LabelMode=Fallback` 在真实纹理可用时隐藏可见标签，缺图时仍显示标签。素材在加载时解码并缓存，调用方可释放归档来源。

`CounterText` 使用 `Value=MatchTime` 或 `Value=Counter(名称)`、`Align` 和包含 `{value}` 的 `Format`。`CounterBar` 使用 `Supply`/`Demand` 或 `Counter`/`Max`，可选方向、分段数、`TileHeight` 和 `ImageRef`。`PanelTabs` 根据当前侧栏配置展示所有内容页，上一页/下一页命令可访问超出显示范围的页。`Minimap` 的 `DisabledWhen=Condition(名称)` 命中时隐藏地图与单位并禁用点击，显示不透明回退及可选 `Mask` 图像；恢复时按原矩形绘制和命中。`Overlay` 与 `Slider` 分别提供局内覆盖层和本地音量调节；滑块 `Target` 为 `FxVolume` 或 `EvaVolume`。这些配置不建立大厅或主菜单。

`Type=SidebarReadout` 按 `--sidebar` 配置展示资源、PowerMeter 和本地化状态，内容受节点高度和裁剪范围限制，并为电力及状态提示预留可用行；空间不足时不能保证所有资源同时显示。未指定侧栏时可通过 `FallbackMoney`、`FallbackSupply`、`FallbackDemand` 指定 House 计数器作为简明回退；指定侧栏时不对未使用的回退绑定做 House 上下文校验。静态规则名解析仍遵守 `Optional`：默认预设使用 `Optional=yes`，允许回退名称在规则中缺失。使用的计数器须为 House 作用域，非可选计数器须存在；非可选的具名面板须属于已加载的侧栏。加载诊断标出对应 INI 字段，F5 候选失败保留原界面。`Panel=Active` 切换页签时重置该网格滚动。

画布边界统一量化到物理像素，绘制、裁剪与命中使用相同边界，文字与画布比例一起缩放。单帧 HUD 共享有界图元预算；耗尽时裁掉后续输出并报告最先触发的源文件、节、行和节点，且对应已呈现帧阻断鼠标和滚轮输入，避免操作未显示的控件。滑块可到达声明的 `Min` 和 `Max`，中间按 `Step` 取最近值，即使区间不是步长的整数倍。

以下五个原稿由仓库测试直接静态编译并解析布局；引用规则的示例采用 `Optional=yes`，实际启用时需在规则中定义对应名称并进行玩法验收：

- [YR 经典资源画布](../crates/engine-client/src/bin/support/ui-yr-classic.ini)
- [将军式底部指令条](../crates/engine-client/tests/fixtures/ui-canvas/bottom-command.ini)
- [第二经济计数与条形显示](../crates/engine-client/tests/fixtures/ui-canvas/counter-and-bar.ini)
- [限时能力按钮](../crates/engine-client/tests/fixtures/ui-canvas/timed-ability.ini)
- [按钮打开局内子面板](../crates/engine-client/tests/fixtures/ui-canvas/settings-overlay.ini)

额外的 [阵营布局选择](../crates/engine-client/tests/fixtures/ui-canvas/side-layouts.ini) 和 [九宫格装饰](../crates/engine-client/tests/fixtures/ui-canvas/nine-slice.ini) 原稿也进入静态测试。

实时状态、输入事件、设备音频与本机零售素材的窗口效果须分别验收；静态编译和合成素材测试不代表这些交互或手感已通过。
