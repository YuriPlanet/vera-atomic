# M7 局内反馈验收与差异

[路线图](../roadmap.md#m7-client) · [显示配置](../manual/06-visuals-audio-ui.md#m7-feedback) · [声音](../manual/audio.md) · [操作](../manual/interface.md) · [建筑核对](skirmish-pack-yr-parity.md)

比较起点为 `576a25a7`。本批在本地开发，沿用 Rules V46 / State Hash V60 / Replay V60 / `.vrules` V3 / VAMAP V2。四栋建筑改变实战包内容与指纹。原场景的黄金录像没有重录。以下证据只涵盖本机自动化，不代表 CnCNet 真人验收或双平台跑分。

## 如何核对

只读对照 VERA `2b49b6823`、YR 1.001 词典、`rulesmd.ini`、`artmd.ini`、`soundmd.ini`、`keyboardmd.ini` 和 Ares 3.0p1 说明。下表为参考仓库相对路径。客户端继续读取原生包和合法安装的二进制素材。

| 玩家看到或听到的结果 | 对照路径 | 实现与验收边界 |
| --- | --- | --- |
| 选中、悬停、受损 | `src/app/presentation/ui_overlays.rs`、`src/render/selection_overlay.rs` | 移动对象底板 1 / 0，分格 16、17、18。建筑 1、2、4，空格 0。阈值含边界，存活至少一格。按模板设置偏移和括号，未开放额外原版键。 |
| 雷达和事件轮巡 | `src/sim/radar.rs`、`src/render/radar/events.rs`、`tracker.rs`、`terrain.rs` | 先按本方、观察者与可见位置筛选，再向相机、雷达、文字和语音分发。相同类别只在距离、时限内抑制。显示时长与抑制时长独立。离线雷达清掉活动脉冲。 |
| 语音与战机 | `src/audio/vox.rs`、`voice_queue.rs`、`arbiter.rs`、`sfx.rs`、`src/app/match_audio.rs` | 实机路径按混音采样回执释放 EVA。半秒间隔独立于模拟速度。两方 037、054、064 分别对应矿车、基地遇袭和损失。飞行七个素材按 3 / 3 / 1 分段，电台语音两端各七个候选。飞行循环用连续可见位置变化触发，没有虚构坠落与触地事件。 |
| 字体、侧栏、观察席 | `src/render/bit_font.rs`、`sidebar_cameo_atlas.rs`、`sidebar_chrome.rs`、`sidebar_chrome_observer.rs`、`src/app/presentation/sidebar_build.rs`、`src/app/sidebar_projection.rs` | 受检 FNT、PCX，现代色板，缺字回退。时钟从 stage + 1 取帧。独立夹具读取观察席底板、旗帜并显示 02:05，不开放观察席启动。 |
| 数值动画和提示 | `src/ui/sidebar/power_bar_anim.rs`、`gadget_flash.rs`、`src/ui/tooltips.rs` | 资金步长取差额绝对值的八分之一，限制 1–143。分段柱 16 ms 一格。普通提示等待 1 秒，显示 10 秒；生产图标即时。默认主题采用两方共用的战术样式。 |
| 指令与菜单 | `src/ui/sidebar/command_bar.rs`、`src/app/input/hotkeys.rs`、`selection_navigation.rs`、`cursor.rs`、`ares_cursor.rs`、`diplomacy.rs`、`src/ui/pause_menu.rs` | 六槽默认布局，规划位置禁用。P 从当前视口扩至全图。Y、U 首次选取当前选区或视口内候选，连续按键按动态类别轮换，跳过空类别。按键草稿和用户文件与包隔离。暂停、显式录制和胜负共用提示位置，未增加交互式回放播放器。 |
| 范围与金额 | `src/app/presentation/ui_overlays.rs`、`src/rules/effect_asset_catalog.rs`、Ares 的 DisplayCredits 说明 | 只对本方可观察来源画圈及金额。半径由原生配置提供，投影复用地表采样。卸货和油井显式开启，绿色收入、红色支出。无可靠归因就略过，不从余额差猜来源。 |

## 17 类雷达事件去向

| 对照事件 | 当前处理 |
| --- | --- |
| Combat、BaseUnderAttack、HarvesterUnderAttack | 本方开火或受击，按通用组件识别基地和采集者。雷达绘制缩圈、旋转与受击闪动，基地与采集者有独立播报。 |
| UnitReady、UnitLost | 出厂和销毁进入消息及语音。实战主题不再额外绘制通用雷达圈。出售按各自的移除过滤器处理。 |
| ConstructionComplete | 生产完成与建筑实际落位分开，待放蓝图不提供战场坐标。 |
| Noncombat、Dropzone、ImpactSilent | 当前没有独立的目标事件分类，普通命令反馈和命中特效不伪装成告警。 |
| EnemyObjectSensed、UnitRepaired、SpyInfiltration、BuildingCaptured、StructureAbandoned | 留给 M10 的探测、维修完成、渗透及归属事件。瞬时可见性变化和生命增长不足以判定这些语义。 |
| BridgeRepaired | M9 桥梁事务生效后再接。 |
| BeaconPlaced、AllyUnderAttack | M12 真实共享命令与授权视野到位后接入。 |

17 项是对照清单。已接入事件共用可配置的脉冲样式和抑制窗口，未复制逐类别色表。雷达取已公开建筑足迹，自定义雷达轮廓与实际占地不同的情况另验。探测器没有隐藏意图或反隐权限。手动关闭单栋建筑电源尚无对应状态，不用全局缺电冒充。停电图案、无限生产、连造标志及高级科技反馈仍受各自真实状态约束。

## 回归证据

本地 `test.ps1 -Tier ci` 通过 2,702 项，包含工作区依赖与许可、格式、严格 Clippy、无头依赖隔离及回放复验。`-Tier gpu -IncludeFont` 通过 55 项（含中文字体），`-Tier retail` 通过 39 项。Release 客户端和无头程序均构建成功。图层预设收拢后重跑了 `ci` 和包含零售测试的 `skirmish_pack_` 专项，专项 37 项通过，与全仓及素材测试有重叠，不累加。

- 规则包分别从明文、挂载预设和运行包进入 `yr_core_skirmish_three_independent_inputs_match_frame_by_frame`。剥离绑定由 `skirmish_pack_runtime_rules_retain_presentation_bindings` 覆盖。
- [实战包夹具](../../crates/engine-client/src/app/skirmish/yr_sandbox_behavior/skirmish_pack_tests/feedback.rs)验证落位、供电、实时视野优先、预置设施和雷达。混仓 14 份普通矿与 6 份宝石实际入账 650，采集开关两次运行 150 帧逐帧同哈希。油井占领奖励未被误记为周期收入，接近上限时只报告到账的 7。
- [提示夹具](../../crates/engine-client/src/window/visuals/tactical_tests/feedback.rs)覆盖合并、负数、75 帧过期、迷雾清理、移动单位瞄准与建筑选中和预览。图层阴影不重复计作金额。按键与播报用本地输入、可控音频采样验证，未代替真人试听。
- [菜单夹具](../../crates/engine-client/src/window/visuals/skirmish_tests/render/menu.rs)逐页检查设置入口、按钮、滑块命中与 Esc 返回。六战区素材和两方画布关注能否解析、绘制与操作，不宣称所有分辨率逐像素一致。
- 无头 `movement-lifecycle`、`combat` 分别复验 500 帧，末帧 `32265c7d0eba294e`、`a63fdb791edbee4e`。新增包的规则指纹不能代替原场景的回归判据。

## 同机离屏对照

集成显卡，Vulkan，1920×1080，本地测试构建，单独运行 `gpu_twenty_thousand_visible_entities_gpu_profile`。每项 60 个样本，计 CPU 提交到 GPU 完成的墙钟耗时，排除场景构造和读回。20,000 个同屏合成精灵，均未丢弃。两列来自独立运行，无并行零售测试负载。

| 场景 | 基线 P95 ms | M7 P95 ms | M7 绘制批次 |
| --- | ---: | ---: | --- |
| 不透明 | 17.489 | 16.766 | 主体 1 |
| 九成不透明 | 26.109 | 26.402 | 主体 1、透明 1 |
| 载荷 Pip | 36.839 | 37.127 | 主体 1、贴图 2 |
| 17 格满血条 | 未设此项 | 21.231 | 主体 1、贴图 1 |

新增血条场景最初逐格提交 340,000 个四边形，P95 为 88.047 ms。相同横排片段预合成后只提交 20,000 个，预合成缓存上限为 262,144 像素。斜排和超预算组合回到逐格路径。载荷夹具另断言 100,000 个格子合成两批。以上未计入完整真人对局、全选文字与世界特效同时出现时的开销。

### M7 后续本地性能复测

以本地 `3fe6903b` 重新采样，采用上节相同的设备、分辨率和测试构建。前后各独立运行三轮，每轮每场景 60 帧，表内为三次 P95 的中位数。此处只比较同轮实验的两组数据，不能推算 Release 对局帧率。

| 20,000 实体 | 改前 ms | 改后 ms | 降幅 |
| --- | ---: | ---: | ---: |
| 不透明 | 17.633 | 9.730 | 44.8% |
| 九成不透明 | 28.212 | 19.561 | 30.7% |
| 载荷 Pip | 43.301 | 17.136 | 60.4% |
| 17 格满血条 | 26.638 | 11.624 | 56.4% |

世界精灵复用排序存储、跳过连续相同材质的重复查询，以原始序号裁决同深度次序。HUD 直接沿用绘制区间确定材质，移除逐格材质编号副本。对照 VERA `src/app/presentation/ui_overlays.rs` 与 `src/render/selection_overlay.rs` 保持可见条件、分格和图层顺序。四场景各留取一对最终画面，PPM 文件 SHA-256 全部一致，批次数不变，实例丢弃为零。

多帧对照夹具在每条测试内复用 GPU 设备与队列。场景、目标纹理、材质和像素读回仍独立创建，性能基准每次重新申请设备。矿石遮挡专项覆盖两种车体、两种资源各 12 档密度，含拾取验证。保留全部原有测试。

## 五维自审与剩余复测

1. **屎山审查**。按代际句柄维护语音、事件与选区，动画、音频、雷达不维护第二份战斗或资金账本。共用地表采样留在窗口层。确认缓存、事件历史与声道容量有界。
2. **项目初心**。无新增玩法指令或仿真字段进入哈希。建筑通过已有预设与事件组合，收入通过只读采集，观察权限先于显示。
3. **原版行为**。按动作、素材和实际触发顺序复核，不复刻色彩截断、旧指针和浮点例外。
4. **历史清理**。去掉单条事件、单位固定节流、旧键位兼容路径与经典主题重复进度条。无旧格式分支。
5. **UX 与预设封装**。将 21 个受损层、20 个建造与变卖层、14 个供电活动层收进 `YRDamagedBody`、`YRBuildUp`、`YRPoweredActivity`。对收拢前后的 55 个图层展开并按键比对，字段和值全部一致。受损层只需指定图片，建造触发条件仍由宿主选择。复用 YRMobileBar、YRStructureBar、YRMapService、现有生产与建筑服务预设，保持底层字段独立可用。真实地图待核对十组编号、资金跳音、密集告警、不同倍率、两种鼠标模式、菜单焦点、两方与韩国的语音及四栋设施。

远端双平台、真人测试和发布另行安排。M11-4 保留现代化显示选项。离线生成包未随本轮改造。
