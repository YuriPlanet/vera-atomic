# Atomic 实战差异总表

[文档目录](../README.md) · [开发顺序](../roadmap.md#开发顺序) · [原版参数与证据](skirmish-pack-yr-parity.md) · [逐对象名录](skirmish-pack-roster.md) · [测试入口](cncnet-and-testing.md#test-flow)

本表集中回答玩家能观察到什么差异、哪些已经有证据、下一次该怎样复验。对照范围包括局内 UI、操作、世界表现、音视频、战绩与对局管理、外部接入、字体、雷达和玩法。相同现象只在一个主题维护。计划优先级见路线图，详细参数与回归记录按链接查阅。

<a id="progress"></a>

## 如何读表

| 标记 | 含义 | 判定依据 |
| --- | --- | --- |
| 已验 | 指定范围内有自动化或现场记录 | 只覆盖对应场景，不代表所有地图和操作 |
| 部分 | 已接通主路径，还有明确差异 | 分开说明已支持与未支持的条件 |
| 待验 | 旧审查提出的观察或源码推断 | 在当前构建复现后才能定为缺陷 |
| 待做 | 需要补足实际能力 | 查对应里程碑和依赖 |
| 取舍 | 有意选择的产品边界或规则 | 不作为缺陷计数 |

**M10 复核。** [逐项清单](../milestones/m10-foundations-plan.md#closeout)区分生产入口、实战机制和画面证据。秘密实验室的持有授权与间谍渗透已分开验证。实验室占领专属语音、间谍伪装、幻影拟态与军犬识别尚未接通。前哨站的邻近维修不含驶入、驶出。

**比较口径。** 旧 M7 总表采样于 `925b9925`，七份专题审查采样于 `23ee3fc0`，表现参照为 `vera-mod-base` 的 `2b49b6823`。这些静态记录早于部分后续修复。当前玩法以 `ra2-decomp`、词典、YR 1.001 原始 INI 和包内测试复核，M10-3 核查使用 `f5139faf`。本表中 `src/` 路径相对所注明的参考库，其余链接指向本仓库。旧审查排序不代表开发承诺。

| 我要查 | 入口 |
| --- | --- |
| 操作不一致、按钮不可用 | [鼠标与键盘](#input) · [侧栏和文字](#hud-ui) · [小地图](#radar) |
| 看不清、听不到、对象显示错误 | [场景与指示](#visuals-world) · [声音与音乐](#audio) |
| 科技和战斗表现不同 | [生产与经济](#tech-gaps) · [运动、战斗与信息权限](#sim-map-physics) |
| 房间、观察、胜负与存档 | [对局边界](#session) |
| 原版依据和有意保留的差别 | [来源与取舍](#origin-classification) · [验证顺序](#gap-priority) |

<a id="input"></a>

## 鼠标、键盘与命令

实现入口见 [controls](../../crates/engine-client/src/window/controls/) 和[界面手册](../manual/interface.md)。表现参考见 Base `src/app/input/cursor.rs`、`hotkeys.rs`、`selection_navigation.rs` 和 `src/ui/sidebar/command_bar.rs`。

| 状态 | 对象 | 当前行为与差异 | 如何复验 |
| --- | --- | --- | --- |
| 已验 | 左右键与强攻 | 默认左键选择和下令，右键取消或拖屏。可切换右键下令。Ctrl 强攻先选可见实体，再取鼠标指向的可见表面 | 同一像素分别摆桥面、桥下和迷雾目标，换键模式复查拾取及伤害 |
| 部分 | 规划及路径点 | Shift 追加与 Z 折线编辑已有入口。完整规划、分步执行和撤销仍缺，底栏规划槽保持禁用 | 分别测试移动、攻击和目标模式取消。不能用仅绘制折线证明计划已提交 |
| 待验 | 单选、框选与类型选择 | 旧审查记录空框清空、建筑混选、不能只读点选友军或敌军。双击的同句柄和时间条件与按住 T 的连续类型选择需分开确认 | 选中混编队伍后空拖，Shift 点友军，再点不同朝向的同型对象。检查选择与控制权限 |
| 待验 | 编队与命令线 | 十组编号、F 编队线、O 锁定已有实现。待核武装目标模式下能否进入编队线、攻击移动能否保持队形，以及锁存格的选择 | 同队分别下移动、攻击移动和中途改令，对比实际落点与队形 |
| 待验 | 光标与滚屏 | 软件指针已有上下文、热点、动画和缺图回退。静止相机时的响应、焦点丢失、边界禁滚、滚轮捕获及中键行为需窗口复验 | 同时覆盖拖屏、跨入侧栏、窗口失焦、弹窗和缩放 |
| 部分 | 快捷键及设置 | M/N 前后选择、Tab 外交、视角书签与用户覆盖已接。绑定冲突、组合键、解除绑定、菜单吞键和焦点返回仍需交叉验收 | 保存后重启，恢复默认，再用 Esc 逐层退出。禁止改写包内配置 |

<a id="hud-ui"></a>

## 侧栏、文本与局内提示

查 [M7 验收](../milestones/m7-acceptance.md)、[M8 操作回归](../milestones/m8-acceptance.md#m8-e23-tools)和 [UI 画布](../../crates/engine-client/src/ui_canvas/)。参考 Base `src/render/bit_font.rs`、`src/app/presentation/sidebar_build.rs`、`src/ui/tooltips.rs`。

| 状态 | 对象 | 现有能力 | 保留差异或复验条件 |
| --- | --- | --- | --- |
| 已验 | 生产图标 | 时钟、数量、暂停、READY、禁用原因与图标资源有单独检查 | 灰色预览不得生成订单或扣费。生产许可由技能准入决定 |
| 待验 | 队列手势 | 支持普通入队、取消和待放 | 按下与释放跨控件、暂停后撤销、Shift 批量、Ctrl 无限和 Alt 插队分别实测。无真实订单状态时不画无限符号 |
| 部分 | 电力、资金与操作模式 | 电力柱、资金跳字、维修、变卖和切换电源已有入口 | 断电恢复、目标易主、按空地退出与失焦重入要核对实际光标和声音 |
| 部分 | 提示和消息 | 有战场名称、价格、按键及有界消息队列 | 对照普通控件延时、文字溢出、队列原因和低分辨率遮挡。屏上旁白与聊天消息另需来源 |
| 部分 | 字体和本地化 | 位图字体、中文回退、测量与裁剪可用 | 复杂字形整形、双向排版、断行缩字、占位符和复数语言目录仍待设计。Windows 和 Linux 要用相同样例比较 |
| 取舍 | 布局 | 实战保留经典布局 | 多列侧栏已从范围移除。自由拖动布局、高清辅助显示不作为原版缺口 |

<a id="radar"></a>

## 小地图与战术雷达

入口见 [minimap](../../crates/engine-client/src/window/minimap/) 和[雷达里程碑](../roadmap.md#m7-2)。Base 对照 `src/render/radar/terrain.rs`、`events.rs`、`tracker.rs`、`src/sim/radar.rs`。

| 状态 | 对象 | 差异与判定 |
| --- | --- | --- |
| 部分 | 地形投影 | 已有 TMP 双色底图、高度与迷雾。仍需对比非方形地图的有效区、边缘裁剪、同 XY 不同高度，以及矿物、墙、桥和地表覆盖物对底色的贡献 |
| 待验 | 对象追踪 | 地形探索记录、最后可见建筑和当前可见活动单位是三种不同权限。核对隐形、伪装、非矩形建筑与目标离开视野后是否保留错误像素 |
| 部分 | 事件与轮巡 | 已有事件去重、可见时间和最近八条记录，Space 间隔达到 1600 ms 后从最新项重启。17 类参考事件不等于 17 类均有生产者。修桥、渗透和信标按真实触发源验收 |
| 待验 | 点选、外壳和声音 | 比较小地图与主视口的可用动作、雾区提示、光标帧、拖动和摄像机边界。断电、恢复和换观察方时不得保留实时情报 |
| 取舍 | 扩展雷达 | 高清底图和可访问性选项归 [M11-4](../roadmap.md#m11-4)。额外显示不能绕过当前观察权限 |

<a id="visuals-world"></a>

## 战场画面与场景提示

查 [M6 表现验收](../milestones/m6-acceptance.md#m66d)、[M8 连续帧](../milestones/m8-acceptance.md#m8-e) 和 [M9 地图](../milestones/m9-plan.md)。Base 对照 `src/render/selection_overlay.rs`、`src/app/presentation/ui_overlays.rs` 和 `src/app/presentation/instances/`。

| 状态 | 主题 | 目前能验证什么 | 仍需关注 |
| --- | --- | --- | --- |
| 已验 | 血条与选框 | 步兵 8 格、车机 17 格、建筑沿边排列。黄色和红色阈值含 50% 和 25% | 缩放时血条、编队号、军衔与载荷标记相对位置保持一致。敌方载荷不外泄 |
| 部分 | 世界标记 | 已接指令线、集结线、范围圈、修理与电力提示、实际入账飘字 | 建筑主厂及生产内容文字、舰载槽和吸收仓 Pip、赏金仍须公开状态。心控连线仅在两端可见时绘制，临时与永久标记分开。无正半径时不画圈 |
| 已验 | 雾边与遮挡 | 有逐像素迷雾、建筑残影、VXL 主体与阴影时钟、坡面深度和桥隧遮挡回归 | 用连续帧观察阴影接缝和洞口换层。静态截图只证明该帧正确 |
| 部分 | 战损与地表 | 受击、建筑火点、碎片、运行期弹痕、矿图密度、岸波已有绑定 | 原地图预置 `[Smudge]` 与命中时生成的弹痕要分开查。复核覆盖物顺序、同格替换、容量和战区缺图 |
| 部分 | 特殊效果 | 有线尾、光束、粒子、瞬态光和炸弹标记 | 伊文炸弹计时、隐形渐变、伪装与超武环境变化仍需真实状态。扩展 AlphaImage、探照灯和碎片整理见 [M10-12](../roadmap.md#m10-12) |
| 待验 | 局内辅助 | F9 提供故障现场 | 独立截图、载入画面、视频与通信窗口不由一次 F9 回放证明。战役呈现另排 |

<a id="audio"></a>

## 音效、语音与音乐

查[音频手册](../manual/audio.md)和[播放端](../../crates/engine-client/src/window/audio.rs)。Base 对照 `src/audio/vox.rs`、`voice_queue.rs`、`arbiter.rs`、`sfx.rs` 与 `src/app/match_audio.rs`。

| 状态 | 范围 | 现有路径及复验 |
| --- | --- | --- |
| 部分 | 效果音 | 屏幕声像、距离衰减和移动声源已接。核查同帧多音抢占、随机音高与音量、延迟、UI 点击和建造反馈。无声卡或静音应继续运行 |
| 部分 | EVA 和单位语音 | 已有阵营路由、实际结束回执、行间空隙、优先级和去重。仍需比对同级排队、可打断与关键插播，以及单位换主后旧语音清理 |
| 部分 | 背景音乐 | 包内顺序循环、缺曲跳过与独立音量可用。随机、按对局阶段切换主题及额外曲库是独立选择 |
| 待验 | 可见性 | 飞行循环、移动、摧毁和真实探测提示按获准事件复验。不可用在途制导权补齐战争迷雾中的客户端音画 |

<a id="tech-gaps"></a>

## 生产、阵营与经济

以[开放矩阵](m8-access.csv)记录玩家能否下单，以[原始注册值](m8-roster.csv)记录原版值。逐单位查[名录](skirmish-pack-roster.md)，部署、赠送与派生关系查[附属表](m8-forms.csv)。不能根据图标或注册名推定完整可用。

| 状态 | 范围 | 结论与验证入口 |
| --- | --- | --- |
| 部分 | 特种作战 | 实战包已验证混乱改变自动索敌、合力抹除及中断、受令抬升和震击建筑 | [三路行为测试](../milestones/m10-foundations-plan.md#special-ops)未覆盖原版持续悬吊、摔伤、抹除全冻结或心控联验 |
| 已验 | 名录 | YR 1.001 的 1–10 级共 125 项，另有 `TechLevel=-1` 的 HIND 扩展。126 项中 120 项有基础用途，6 项作为前置，已无只读预览卡。普通心控及战略效果的[分项证据](../milestones/m10-ability-acceptance.md)另列，名录不代表全链路通过。[检查脚本](../../scripts/check-yr-roster.py)比对原始注册与生产声明，实际可用性另验 |
| 部分 | 国家与工厂 | 十国有启动配置。检查己方国家、实际工厂、基础前置、正限额和被占厂资格。满额、灰色、缺前置须分别验证显示及扣款。完整房间开关、折扣、负限额、偷科技和高级工厂策略见 [M10 科技](../roadmap.md#m10-tech) |
| 部分 | 盟军 | 美国机场与其他机场分流，韩国黑鹰单独准入。战机有服务机位和返航。裂缝重盖与持续遮蔽有区别。伪装、间谍和超武的额外能力按对象查表 |
| 部分 | 苏军 | 陆空武装直升机沿用同一实体，HIND 四国开放属于明确扩展。区分巡航导弹显形与鱼雷隐蔽，避免以武器分类推断整个平台 |
| 部分 | 尤里 | 五人矿业、宿主收放与重建有独立回归。坦克碉堡和驻军可组合载位。控制、复制、回收等专属链路尚需逐项验收 |
| 部分 | 经济与地图 | 默认直接入账。仓储、满仓处理和组合扩展查 [M10-2](../milestones/m10-2-acceptance.md)。官方图驻军有[对象清单](m10-2-garrisons.csv)。地图上出现的中立建筑不一定已开放其原版授予技能 |

<a id="sim-map-physics"></a>

## 地图、运动、命中与权限

| 状态 | 范围 | 当前实现或未决条件 | 证据 |
| --- | --- | --- | --- |
| 已验 | 统一战区 | 地块集、区域外观和逻辑通行独立。同图允许混排，旧图的 Theater 提供默认外观。零售预设数量不限定地块集数量 | [混排示例](../manual/02-entities-and-world.md#mixed-tiles) · [同屏验收](../milestones/m9-plan.md#m9-1b) |
| 已验 | 地形与覆盖物 | 区分纯装饰、阻挡、可破坏实体、资源和多层通行。逐图出现次数不代表全部特殊行为可用 | [地图统计](m9-map-audit.csv) · [美术资源](m9-map-art.csv) |
| 部分 | 桥隧与海岸 | 已有桥面与桥下分层、断修、隧道、登陆和区域重搜。还需在实际地图上观察桥头接缝、洞口遮挡、岸边装卸和跨层碰撞 | [M9](../milestones/m9-plan.md#m9-3) · [M10-3 A/B](skirmish-pack-yr-parity.md#m10-3-ab) |
| 已验 | 武装直升机 | 降落对准、占位和展开后才允许重炮，收起结束后复飞。过渡禁射。飞行与部署模型分别校验影帧与部件 | [C1](skirmish-pack-yr-parity.md#m10-3-c1) |
| 部分 | 吊运与归因 | 内舱与吊位独立，先放车再卸员。嵌套开火受每层授权约束。损失按真实死亡归因，排除救回单位 | [C2](skirmish-pack-yr-parity.md#m10-3-c2) · [C3](skirmish-pack-yr-parity.md#m10-3-c3) · [C4](skirmish-pack-yr-parity.md#m10-3-c4) |
| 部分 | 舰载机和潜艇 | 首次成功投放扣整轮弹药，服务槽单独调度。失去检测后鱼雷冻结最后获准位置。雷鸣巡航弹按各自离架帧开始补弹，重隐采用 50 帧近似，未复刻完整淡入淡出 | [D1–D4](skirmish-pack-yr-parity.md#m10-3-d) |
| 部分 | 侦察与伞降 | 已有同类雷达共享充能、科技机场末来源撤权和飞行投送。仍须核对落点异常与现场反馈 | [M10-3 计划](../milestones/m10-3-plan.md) |

<a id="session"></a>

## 对局、联机与外部边界

对照 Base `src/app/frontend/cncnet_spawn.rs`、`src/app/presentation/observer_strip.rs` 和 `src/app/input/diplomacy.rs`。当前启动条件以[启动协议和复现流程](cncnet-and-testing.md)为准。

| 状态 | 对象 | 保留边界与验收方式 |
| --- | --- | --- |
| 部分 | 终局 | 有胜负结算和局内通知。判定胜负、结束输入、播放提示、退出交接需分别复验。没有可靠战绩账本时不能推算击杀、损失与建造统计。局外结果页由启动器负责 |
| 待做 | 聊天、外交与信标 | 外交信息只读。发送消息、修改同盟、信标广播和接收授权需要受信任指令或通信通道，不能只增加可点击控件 |
| 待做 | 观察席 | 显示夹具可验证旗帜、底板和时间。真实观察者准入、视野范围、输入限制和切换清理归 [M12](../roadmap.md#m12) |
| 部分 | 现场、存档和回放 | F9 可导出命令、地图和规则供无头复验。缺少帧耗时和完整鼠标轨迹时无法据此证明卡顿原因。玩家存读档与交互式回放另验 |
| 取舍 | 外围 | 大厅、账号、房主选图、局外战役壳和联机房间均留在外部。只读启动协议、地图转换与回放不能算成已完成联机 |

<a id="origin-classification"></a>

## 来源与取舍

<a id="origin-yr"></a>

**原版行为。** 核对实际命令、时序、可见性和数值，词典解释字段，原始 INI 证明声明，源码证明触发条件。画面与听感要靠像素、录音或真人验证。不能只凭某个键存在就宣称已经复刻。

<a id="origin-ares"></a>

**Ares 能力。** 以能否组合出相同行为为准。军衔图、围墙染色、水陆换图、炸弹提示、传感播报、粒子播放、雷达外形、工厂所有者和额外科技前置分别归到已有功能域。对外保留纯 INI 和 YR-Core，禁止引入第二套运行时规则解析。

<a id="origin-vera"></a>

**VERA 专有选配。** 缩放和编队线已有实现。智能指令、额外信息提示、色觉辅助、高清雷达、平滑滚动和字幕按 [M11-4](../roadmap.md#m11-4)评估。现有局内功能独立验收，多列侧栏不纳入。

<a id="extension-review"></a>

**KratosPP 对照。** 旧审查以 `dd6bd1cb` 为样本。保留六类需要验证的组合问题，插件内部名称不成为 Atomic 接口。

| 组合问题 | 优先复用 | 需要补证的边界 |
| --- | --- | --- |
| 多来源状态 | 状态、标签、来源关联 | 各来源独立过期、复制和清除 |
| 弹体干预 | 向量运动器、目标过滤、冲量 | 反射、改向后命中权限与归因 |
| 技能控制 | 统一费用、蓄能、中断、队列 | 动态授撤与共享冷却的写入顺序 |
| 实体操作 | 按钮条件、编队、上下文指令 | 混编子组选取和命令切换 |
| 视觉组合 | 图层、动画池、粒子与碎片 | 多层变换、阴影与预算 |
| 作者接口 | 预设、受检裸键、离线编译 | 诊断、命名冲突与规则包等价 |

<a id="non-goals"></a>

**有意不复刻。** 历史浮点截断、旧硬件降色、未授权的隐藏信息、旧开发格式兼容和运行期原版规则直读均不作为缺口。玩法算法遵守定点、预算及[原语合同](primitive-contracts.md)。

<a id="gap-priority"></a>

## 验证顺序

1. 先在默认遭遇战包复现，记录地图、阵营、触发操作、可见结果和参考路径。变体包与独立测试夹具单列。
2. 影响命令、扣款、命中、视野或失效清理的差异先做自动化。只改变画面时复验同帧状态，再看连续帧。
3. 将验收结果写回对应里程碑，更新本表状态与证据链接。尚未复现的旧结论保留为待验，不在路线图重复立项。

<a id="m8-audit"></a>

## 战场表现的源码与配置索引

对照 VERA `2b49b6823`、本地词典、YR 1.001 原版 INI 及 M8 明文实战包。路径相对各仓库根目录。自动化实测与保留边界见[M8 验收](../milestones/m8-acceptance.md#m8-f)。

| M8 分项 | 差异核心结论（实态核实） | 原版词典 / INI 依据 | `vera-mod-base` 源码地址 | `vera-atomic` 源码与实战包地址 |
|---|---|---|---|---|
| **M8-1 光影与残影** | ① **跨雾与辉光**　地形、世界精灵与附着层共用 GPU 逐像素雾权重。`[AlphaImage:*]` 按方向和世界像素投影，未授权和已遮蔽部分不点亮。`TSTLAMP` 引用的 `ALPHATST.SHP` 在零售档案缺失，方向光用独立 INI 验证。<br>② **斜坡与左裁切深度**　`BUILDNGZ.SHA` 保留主体有符号深度。六套零售素材中的 `SLOP01Z..04Z` 均为压缩资源，矿物按实际 TMP 接收面落地。《Anytown》四向坡面、三档缩放和《The Alamo》建造厂左裁切通过像素对照。<br>③ **光照与聚光**　实战包已绑定 `Light.*` 弹着和开火光。实体常亮、地形自阴影、桥底暗化以及超武天气分别核对，不由普通光斑推断。探照灯归 [M10-12](../roadmap.md#m10-12)。<br>④ **多帧 HVA 与投影**　主体和阴影共用当前帧和姿态，`SHAD`、`SCHP` 使用两帧与影段 2，`ZEP` 为单帧。桥面承影留到 M9。<br>⑤ **活动影与残影**　`YRBuildingLayer` 缺省带影。按零售素材预设分别核查了正常和受损活动层的非空配对影帧，无影素材显式关闭。`fog_memory` 已冻结上次可见的整组精灵，包括地基、门层、损伤层和各自的影帧。 | 《art 词典 2024》：`Shadow=yes`、`AlphaImage=`；《全局代码解释 2024》：`AmbientChangeRate`；`rulesmd.ini` `[Lighting]` 与 `BUILDNGZ.SHA` / `SLOP01Z..04Z` | `src/sim/vision/cell_reveal.rs`、`src/render/shroud_buffer.rs`、`src/sim/world/alpha_shape.rs`、`src/rules/alpha_image_assets.rs`、`src/render/shroud_compose.wgsl`、`src/render/overlay_zshape.rs`、`src/render/building_zshape.rs`、`src/render/zshape_skips.rs`、`src/app/presentation/lighting.rs`、`src/render/combat_light.rs`、`src/sim/world/spotlight.rs`、`src/render/building_light.rs`、`src/sim/animation.rs`、`src/sim/combat/gattling.rs`、`src/render/vxl_shadow.rs`、`src/render/vxl_native.rs`、`src/render/aircraft_shadow.rs`、`src/sim/vision/fog_objects.rs`、`src/app/presentation/instances/fogged.rs` | [gpu/fog.rs](../../crates/engine-client/src/gpu/fog.rs)、[stamps.rs](../../crates/engine-client/src/gpu/fog/stamps.rs)、[depth_support.rs](../../crates/engine-client/src/window/visuals/depth_support.rs)、[lighting.rs](../../crates/engine-client/src/lighting.rs)、[illumination.rs](../../crates/engine-client/src/window/visuals/illumination.rs)、[terrain_shadows.rs](../../crates/engine-client/src/app/retail/terrain_shadows.rs)、[voxel/lighting.rs](../../crates/engine-client/src/visuals/voxel/lighting.rs)、[voxel/shadow.rs](../../crates/engine-client/src/visuals/voxel/shadow.rs)、[visuals/shadow.rs](../../crates/engine-client/src/window/visuals/shadow.rs)、[fog_memory.rs](../../crates/engine-client/src/window/visuals/fog_memory.rs)、[yr-core/visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini)、[skirmish-pack/visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals.ini) |
| **M8-2 姿态与打击反馈** | ① **受击摇摆**　`YRImpact` 对 `GrandCannonWH` 和 `BlimpHE` 的可见抵达事件分别取 0.06 和 0.10 弧度，按同表面 7×7 格、距离和车重衰减。中心命中方向取上个可见弹体位置，不反查射手。<br>② **连续贴坡**：Base 通过 `SlopeRenderPhase` 与 `slope_blend` 做跨格斜坡过渡插值；Atomic 的 `YRVehicle` 已按 0.25 格接触半径在同表面连续边采样，悬崖截断，保留逻辑帧平滑。<br>③ **固定翼转向滚转**：Base `normal_fly_pose` 当空速大于 `PitchSpeed` 时按 `PitchAngle` 与转向 `RotationDirection` 施加 `RollAngle`；Atomic 按可见位置差与航向变化计算，使用速度门槛和可配角度。两架战机在常规巡航速度下不强制滚转。<br>④ **双轴震屏**　`Impact.ShakeX`、`Impact.ShakeY` 按可见事件设置幅度、节拍与衰减，拾取与 HUD 不动。原版 `IonCannonWH` 不在当前生产树，用独立 INI 测试，不给实战弹头添加无依据的震动。<br>⑤ **越过屋顶**　`AirBands` 按离地净高分配深度区间。运输机在 208 和 500 leptons 处依次进入空中及高空层，附件与拾取同步，地面投影独立。 | 《单位属性 rules 词典 2024》：`Weight=`、`IsTilter=`、`PitchSpeed=`、`PitchAngle=`、`RollAngle=`；《武器系统代码词典 2024》：`Rocker=`（强制 7×7 需非零 `CellSpread`）；《全局代码解释 2024》：`ShakeScreen=` | `src/sim/world/display_registry.rs`、`src/sim/world/display_layers.rs`、`src/sim/movement/air_movement.rs`、`src/app/presentation/render/draw_passes.rs`、`src/sim/combat/area_rocker.rs`、`src/sim/rocking/impulse.rs`、`src/sim/combat/world_receiver.rs`、`src/app/presentation/screen_shake.rs`、`src/sim/movement/slope_transition.rs`、`src/app/presentation/render_pose.rs`、`src/app/presentation/instances/units.rs` | [reaction.rs](../../crates/engine-client/src/window/visuals/reaction.rs)、[vehicle_motion.rs](../../crates/engine-client/src/window/visuals/vehicle_motion.rs)、[voxel/pose.rs](../../crates/engine-client/src/visuals/voxel/pose.rs)、[ground_pose.rs](../../crates/engine-client/src/window/visuals/ground_pose.rs)、[voxel_pose.rs](../../crates/engine-client/src/window/visuals/voxel_pose.rs)、[display.rs](../../crates/engine-client/src/window/display.rs)、[definition.rs](../../crates/engine-client/src/visuals/config/parse/definition.rs)、[yr-core/visuals.ini](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) |
| **M8-3 光束与粒子** | 实战电弧、支援、爆点光与线尾已接入。毒云按可见死亡事件出生，未派生伤害。玩法判定和实时合成按[后续专题](../roadmap.md#m10-12)分开验收。SHP 发射器与彩点共用风、阻力、重力和弹跳，派生只到一层。`Smudge.Ticks=0` 保留至替换或容量淘汰。屏幕折射、轨道螺旋、火流、受击起火在独立夹具验收，原版全局 `OnFire` 未指定名单。 | 《武器系统代码词典 2024》：`IsLaser`、`IsElectricBolt`（3 股色）、`IsRadBeam`、`IsSonic`、`IsMagBeam`、`Sparky=`、`AttachedParticleSystem=`；《粒子系统说明书 20171213》：`BehavesLike=`、`StateAIAdvance=`、`Deacc=`；《污染物和 Voxel 碎片及杂项词典》：`[SmudgeType]` `Burn`/`Crater` | `src/sim/combat/electric_bolt.rs`、`src/render/electric_bolt.rs`、`src/sim/combat/radiation_beam.rs`、`src/render/radiation_beam.rs`、`src/sim/wave.rs`、`src/render/wave_geometry.rs`、`src/sim/particles/{system_ai.rs,ares_system.rs,spark.rs,smoke.rs,fire.rs,gas.rs,railgun.rs,wind.rs}`、`src/app/presentation/instances/particles.rs`、`src/sim/combat/building_hit_fire.rs`、`src/sim/terrain_fire.rs`、`src/sim/smudge_grid.rs`、`src/render/smudge.rs`、`src/app/presentation/line_trails.rs`、`src/render/line_trail.rs` | [发射器定义](../../crates/engine-client/src/visuals/config/emitter.rs) · [实战配置](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals.ini) · [验收与限制](../milestones/m8-acceptance.md#m8-e21) |
| **M8-4 地表动效** | ① **水面与矿石闪烁**　`WaterGlint` 和 `ResourceGlint` 按显示时间采样，后者按开局矿格抽取 `TWNK1`，不派生伤害。② **矿量分级与岸波/探照灯**：实战包 **已配置** `[ResourceVisual:OreField]` 12 档矿图（`tib01..12`）与斜坡矿图（`tib13..20`）（仅未配资产场景才退化为菱形块）。实战包启用 Atomic 岸波扩展，船只航迹随 M9 海军。`HasSpotlight` 效果留给 [M10-12](../roadmap.md#m10-12) 的 `AlphaImage` 预设。 | 《单位属性 rules 词典 2024》：`HasSpotlight=`（TS 遗留，Ares 复原）；`artmd`/`rulesmd` `OreTwinkle` / `Tiberium` 12 级矿图；原生 `DrawPixelFXSparkles` | `src/render/pixel_fx_sparkles.rs`、`src/sim/ore_twinkle.rs`、`src/sim/world/spotlight.rs`、`src/render/building_light.rs`、`src/sim/building_art.rs` | [water_tests.rs](../../crates/engine-client/src/gpu/offscreen/water_tests.rs)、[skirmish-pack/visuals/world/environment.ini](../../crates/engine-client/scenarios/skirmish-pack/visuals/world/environment.ini)、[fog_memory.rs](../../crates/engine-client/src/window/visuals/fog_memory.rs) |
| **M8-5 瞄准与蓄能** | 仿真以 `Aim.*` 限制转速、发射角、保持与回正，客户端采样同一轴向。两塔的 28 帧蓄能驱动 `SpecialAnim` 和音效。光棱按来源计数增伤，磁暴按供电与贡献数选择工作和强化状态。共享有界广度优先搜索，允许配置多级转发，不追求旧引擎的遍历顺序。 | 《全局代码解释 2024》：`PrismType=`、`PrismSupportModifier=`、`PrismSupportMax=8`、`PrismSupportDelay=45`；《单位属性 rules 词典 2024》：`Overpowerable=`、`IsChargeTurret=`；《art 词典 2024》：`SpecialAnim=`；Ares `PrismForwarding.*` | `src/sim/movement/turret.rs`、`src/sim/world/techno_ai/building_missions.rs`、`src/sim/world/techno_ai/ares_prism_forwarding.rs`、`src/sim/tesla_charging.rs` | [瞄准](../../crates/engine-sim/src/combat/weapons/axis.rs) · [协作](../../crates/engine-sim/src/combat/weapons/network.rs) · [实战声明](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini) · [蓄能回归](../../crates/engine-client/src/window/visuals/building_event_tests/charge.rs) |
| **M8-6 步兵姿态与工厂出场** | 可卧倒模板用恐惧计数、导航状态和弹头护甲组合。`C` 对发令时可见且空闲的所属步兵播放欢呼。三方车厂完工后等待 39 帧，再尝试真实落位。地面门与顶棚按产品模板选择，已付清产品可随工厂易主。兵营三方均验出门遮挡和拾取。 | 《单位属性 rules 词典 2024》：`Fearless`、`Crawls=`；《武器系统代码词典 2024》：`ProneDamage=`；`artmd.ini` 车厂 `GAWEAP_1..4`/`NAWEAP_1..4`/`YAWEAP_1..4` 四层声明与 `[Sequence]` 42 动作表 | `src/sim/infantry.rs`、`src/sim/movement/infantry_action.rs`、`src/sim/door.rs`、`src/sim/world/techno_ai/building_missions.rs`、`src/app/presentation/instances/factory_door_tests.rs` | [恐惧](../../crates/engine-client/scenarios/skirmish-pack/rules/veterancy.ini) · [欢呼](../../crates/engine-client/src/window/visuals/animation.rs#L17)（`gestures`） · [交接](../../crates/engine-sim/src/abilities/production.rs#L11)（`handoff`） · [地面与空中门层](../../crates/engine-client/src/window/visuals/building_event_tests.rs#L477)（`handoff`） |
| **M8-7 开火暴露与视野权限** | Base 实现武器 `RevealOnFire=yes`（`reveal_on_fire`）：非 `Cell` 目标开火时，向受害方人类玩家公开开火者所在位置 **半径 3 格视野** 并刷新 `6` 格/`4` 格视野边界，受“未发现/隐蔽迷雾/非己方战机”条件约束。Atomic 已把 `OnFire` 接到实际受击方，中心格尚不可见时提供 3 格、1 帧视野。强攻空地跳过，致死一击保留受益方。已验持续交火、隐形、重盖、观察切换和三种不开图的武器。视野授权不公开他方的未执行目标。 | 《武器系统代码词典 2024》：`RevealOnFire=`（默认 `yes`，攻击非空地目标时在黑幕中短暂揭露开火者）；《全局代码解释 2024》：`RevealByHeight=yes` | `src/sim/combat/world_fire.rs`（`reveal_on_fire`）、`src/sim/vision/cell_reveal.rs` | [受益方与期限](../../crates/engine-sim/tests/fog_targets.rs) · [三路实战](../../crates/engine-client/tests/yr_core_equivalence/skirmish.rs#L6)（`battle`） · [事件脱敏](../../crates/engine-client/src/session/snapshot/fog.rs) |
