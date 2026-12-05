# RTS 操控、落位与胜负

窗口沿用 Vera20k 风格的左键下令，也可用 `--right-click-orders` 切换。左拖框选，右拖平移，滚轮缩放。方向键平移，按住 `Shift` 加速。小地图可点击或拖动跳转，镜头定位使用侧栏左侧战术视口的中心。[VERA20K](https://github.com/YuriPlanet/vera20k)

| 操作 | 默认输入 |
| --- | --- |
| 停止、就地警戒 | `S`、`G`，就地警戒保留各单位当前落脚格或已经预留的下一格 |
| 散开 | `X` 给受控地面单位选择附近合法空格 |
| 采集 | 选中采集单位并右键点有库存的资源格，单位按声明往返采集和卸货 |
| 普通攻击 | 选中武装单位并点击敌方实体 |
| 攻移、指定警戒区 | `Ctrl+Shift` 加左键、`Ctrl+Alt` 加左键 |
| 强攻地格或实体、强移 | `Ctrl` 加左键、`Alt` 加左键 |
| 工厂集结 | 选中工厂并点击地图地面 |
| 部署、维修、变卖 | `D` 对所选单位部署，`K` 或 `L` 切换模式后点击目标 |
| 同类选择 | 双击自有单位选择战术视口内的同类单位。`T` 从当前选区选择屏内同类，再按一次扩展到全图 |
| 视口定位 | `H` 回到自有基地，`Space` 跳到最近交战或本方生产完成的位置 |
| 自点部署 | 单击已选中的自有单位，执行该单位已配置且当前可用的部署能力 |
| 建筑、防御、步兵、载具页签 | `Q`、`W`、`E`、`R`，取决于场景配置 |
| 本机编组 | `Ctrl` 加数字 1–0 保存，数字召回，`Shift` 加数字追加选择，`Alt` 加数字或双按同一数字居中 |
| 编队线与方阵 | 按住 `F` 后左键拖画战线，松开左键提交；按下左键时同时按 `Shift` 从起点铺方阵，两种下令模式均使用左键。手势捕获后提前松开 `F` 不取消 |
| 锁定队形 | `O` 为当前选中成员锁定或解锁相对位置；普通移动保持锁定队形 |
| 巡逻草稿 | `Z` 打开，用当前下令键点地打点，再按 `Z` 或 `Enter` 提交，`Shift+Enter` 追加，`Esc` 取消 |
| 游戏速度 | `F6` 降一档、`F7` 升一档，启动时用 `--tps 15\|20\|30\|60` 任选一档。默认 15，每 15 个逻辑帧对应一秒标准速度 |

攻移与警戒复用武器的索敌条件和预算。攻移交战后继续原路线，警戒追击受警戒点附近的武器搜索范围约束，失去目标后返回。停止会让单位走完已预留的一格并清空移动订单。强攻实体保留显式实体筛选，允许覆盖缺省敌对关系。强攻地格校验地层、表面、射程和选择条件，`TargetFilter` 与交互标签索引用于实体候选。地格可发射弹体或触发正半径溅射，受害者按弹头命中规则处理。只具备直接命中能力的空槽会让出选择，实际提交的射击才开始冷却。[移动回归](../crates/engine-sim/tests/movement/combat_movement.rs) · [强攻回归](../crates/engine-sim/tests/combat/force_attack.rs)

窗口可用 `--hotkeys INI` 读取局部键位覆盖。`[Hotkeys]` 支持 `Stop`、`Guard`、`Scatter`、`Deploy`、`Repair`、`Sell`、`Route`、`Structure`、`Defense`、`Infantry`、`Unit`、`SelectType`、`Home` 和 `Event`。每个值为一枚 ASCII 字母或 `Space`，最终绑定需各自唯一。`FormationLine` 与 `FormationLock` 可覆盖编队热键；已有显式绑定与新默认冲突时，新默认保持未绑定。`EdgeScroll=yes` 开启贴边滚屏。编组数字、鼠标组合与 `Esc`、`Enter` 使用表中的固定行为。[键位配置与回归](../crates/engine-client/src/window/controls/hotkeys.rs)

悬停战术地图时，光标反映当前下令方式及可用性，单位和建筑显示生命条。编队拖动显示绿色落点预览；视口内落点超过 4,096 时按固定顺序均匀抽样绘制，实际提交仍使用全部已分配落点。成功生成本地移动、攻击或编队指令时，目标地面显示收拢并淡出的波纹，移动为绿色、攻击为红色。波纹表示本地已提交，具体执行仍由仿真按实际状态校验。失焦或界面遮罩会清除编队手势。侧栏上悬停能看到名称、费用和当前状态，`Shift` 加左键按可用队列和余额提交最多五次。建筑就绪时可点击建造条目进入占地预览，也可从原放置页进入。小地图地形按场景缓存，上层显示阵营、当前战术视口和事件标记，阵营取视觉配置 `[House:N]` 的代表色，缺省使用 32 色表。[侧栏回归](../crates/engine-client/src/window/sidebar/tests.rs) · [小地图配色回归](../crates/engine-client/src/window/minimap/mod.rs)

侧栏按钮可选 `Cameo` 指定只读资产源中的 SHP 逻辑名，使用同一资产源的 `cameo.pal`。缺失或无效时保留文字按钮。`[Sidebar]` 的可选 `Font` 相对于侧栏配置文件指定本机字体，也可通过 `VERA_UI_FONT` 或本机可用的 Windows 中文字体提供。没有可用字形时显示占位框。预设随仓库提供配置和素材名称。合成回归覆盖配色、透明、裁剪及缺图回退。已从本机零售素材解码九个 60×48 Cameo，并在离屏画面绘出。中文采用本机字库做了不同字形的无头验证，窗口规模性能另行实测。[侧栏资源回归](../crates/engine-client/src/sidebar/tests.rs) · [叠层裁剪回归](../crates/engine-client/src/sidebar_render/tests.rs)

渲染在连续逻辑快照间插值实体和弹体的 XY、高度和最短方向弧；传送、快照缺帧和句柄更换当帧直接显示新姿态。VXL 车体缺省每逻辑帧最多转 `4096` 个十六位转角单位，其相邻帧素材按最短弧采样；SHP（包括默认步兵素材）缺省即时朝向。在主 `[Visual:模板名]` 将 `BodyTurnPerTick=0` 也可显式让 VXL 即时朝向，0 不触发素材亚帧转向采样。在重型弹体的主视觉声明中设置 `ImpactShake=1` 到 `4` 可开启短促视口微震，数值是最大像素位移。侧栏继续使用固定像素位置。摄像机节奏独立于录制步数。[插值回归](../crates/engine-client/src/presentation/timing.rs)

`SetRallyPoint` 为有生产能力且在图的自有工厂保存绝对格坐标，同时适用于 `Scope=Entity` 和 `Scope=House`。生产能力配置 `EjectEffect=Eff_MoveTo(Child,RallyPoint)` 时，实际负责出厂的工厂提供集结点。未设置命令集结点时使用 `RallyOffset`。易主或销毁会清除该工厂的集结点。[生产和集结回归](../crates/engine-sim/tests/topology_and_objects/eject_effects.rs)

带 `Input=Cell` 的能力可执行 `Eff_PlaceBlueprintAt(Self,TargetCell)`。侧栏的 `Action=PreviewBlueprint` 可选绑定该能力。客户端用同一套占位判定绘制红绿格，仿真按实际提交时的地形和占位再次校验。目标被占时，原选点会话等待重试。成功提交时，落格、占位和蓝图状态一次生效。[目标格运行回归](../crates/engine-sim/tests/topology_and_objects/blueprint_place_at.rs)

部署、维修和变卖使用现有主动能力。侧栏可用 `TacticalAction=Deploy|Repair|Sell` 绑定按键语义，用 `TacticalTab=Structure|Defense|Infantry|Unit` 绑定生产页签。示例在 INI 中定义基地车变形、按有效恢复扣费及变卖返款与销毁，并从落位、生命与余额验证结果。[可运行的规则原稿](../crates/engine-client/tests/fixtures/rts-controls.ini) · [侧栏原稿](../crates/engine-client/tests/fixtures/rts-controls.ui.ini) · [录像回归](../crates/engine-client/tests/rts_controls.rs)

`Eff_DefeatHouse(OwnerHouse)` 和 `Eff_VictoryHouse(OwnerHouse)` 写入 House 的终态。`Eff_VictoryHouse(Global)` 将同一写入应用到结算时仍处于 Active 的 House。同一事件桶同时提出胜败时，整桶返回 `ConflictingHouseOutcomeWrites`。首次败局提交会派发 `OnHouseDefeated`，可在配置里继续执行规则。同一 House 的 `OnHouseTagLost(标签)` 在帧结算时检测该标签的实体从存在变为不存在，帧内补回时取消通知。预算用完时按原入队顺序保留待发通知。Anytown 在 `OnHouseDefeated` 扣减参战数并安排一次下帧结算，只有剩余一个参战方时才授予胜利。这次结算沿用自定义信号的熔断规则，到期帧熔断可丢弃该信号。[通用胜负回归](../crates/engine-sim/tests/autonomy_and_ui/house_tag_loss.rs) · [Anytown 规则](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/rules.ini)
