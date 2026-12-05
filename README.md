# VERA Atomic

**License:** `GPL-3.0-only` · **Language:** Rust (`Edition 2024`) · **Scale Target:** `32 Players / 20,000 Entities` · **Platforms:** `Windows / Linux`

VERA Atomic 是一个用 Rust 从零构建、**服务于喜欢红色警戒的 Mod 创作者**的 **原子化 INI 驱动局内 RTS 引擎**。它保留红警经典的格网微操手感，直接复用现有 `MIX / SHP / VXL / HVA / TMP / PAL / .map` 资源与外部 CnCNet 启动器（**本仓库严格只负责局内引擎，不实现局外大厅、房间或主菜单壳 UI**）；Mod 作者无需编写任何编程语言，也不再受限于 C++ 补丁钩子，即可通过泛对象、泛技能、通用向量运动器与双层预设自由拼装玩法，而不追逐 1:1 复刻 `gamemd.exe` 或历史冷门包袱。

生产是技能的真子集：队列分配和产物放置、出厂是生产特化，共享技能的可用性与操作账本；队列也可执行无产物的研发效果。[技能](docs/abilities.md) · [生产](docs/production.md)

> [!NOTE]
> **当前阶段**：已交付 **M0–M4b 与 Locomotor V2**（`PR #56–#58`，历史基线 **Rules V25 / State Hash V34 / Replay V32**；M4c-1 双平台规模回放通过）。#61、纯 INI HUD 画布 #62 及[零升版修补 #63](https://github.com/YuriPlanet/vera-atomic/pull/63) 已合并，其基线为 **Rules V26 / State Hash V35 / Replay V33**。#64 合并操作账本与实体位姿来源，代码格式为 **Rules V26 / State Hash V36 / Replay V34**；四项本地门禁和双平台规模回放已通过，详见 [#64 验收](https://github.com/YuriPlanet/vera-atomic/pull/64)。用户指出手感与参考有差距，窗口手感仍待复验；本批已进行[无头混战测量](docs/roadmap.md#技能生命周期混战测量)。[画布配置](docs/ui-layout.md) · [文档总索引](docs/README.md) · [路线图](docs/roadmap.md)

[PR #66](https://github.com/YuriPlanet/vera-atomic/pull/66) 将冲量、受控飞行和弹体统一到同一运动体及共享预算，格式为 Rules V26 / State Hash V37 / Replay V35。Windows 与 Linux 在六组 32 玩家、20,000 实体的 500 帧规模回放及满世界变形场景逐帧一致。[规模验证](https://github.com/YuriPlanet/vera-atomic/actions/runs/47273683904)

[PR #67](https://github.com/YuriPlanet/vera-atomic/pull/67) 将地面移动升至 Rules V27 / State Hash V38 / Replay V36，覆盖纯 INI 转弯与余量、绕障平滑、局部让格、编队及静态连通域预检。[双平台 CI](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278701085) 已通过；[双平台规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47278703387) 覆盖 32 玩家、20,000 存活实体的各配置 500 帧，并比较两平台哈希；该回放不等同于实际混战渲染性能或窗口手感实测。客户端已实现 `F` 拖线编队、`O` 锁阵、普通移动保持队形、地面波纹和最短弧朝向插值；客户端可执行程序无头测试 152 项通过、10 项忽略，两份既有 V36 录像各 500 帧逐帧一致，第 200 帧输入扰动产生分歧。格式保持 V27 / V38 / V36；实机窗口和 GPU 性能待测。[移动规则](docs/rule-compiler.md#地形材料与移动) · [纯 INI 场景](crates/engine-sim/tests/pathfinding_feel.rs)

当前子格批次采用 **Rules V32 / State Hash V44 / Replay V43**。地面实体可通过纯 INI 选择 1、3 或 5 个位置；仅同一 House 且布局相同的实体共享格，实体配置优先于其静态移动器，缺省为 1。临时移动器覆盖不改变普通实体的槽位布局，显式单格 footprint 可共享，多格和蓝图占整格。本机无头回归已验证占格事务、非中心直线和遇占用后回退寻路；[双平台规模回放](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769)已完成，常规 CI 结果见 [PR #83 检查记录](https://github.com/YuriPlanet/vera-atomic/pull/83/checks)。本批验收为无头，窗口手感待实测。[移动配置](docs/rule-compiler.md#地形材料与移动) · [逐案对照](crates/engine-sim/tests/fixtures/pathfinding_parity/README.md)

上一批寻路工作已合并：8×8 局部组件跟踪动态结构，静态地形断连可投影，动态封门不会虚报到达。路径请求冻结后按稳定顺序提交，长途粗走廊可在同一预算内回退完整搜索。[双平台无头规模对照](docs/roadmap.md#寻路专题无头规模对照)使用同一混战夹具，不能替代窗口或 GPU 验收。

---

## 当前能力一览

| 模块方向 | 已实现并验证 | 规划与开发中 |
| :--- | :--- | :--- |
| **规则与编译** | 分层 INI、`[#include]`、数据驱动 `@Preset` 宏与旧键兼容展开、可配置实体同名标签、循环组全量报错、V32 子格与寻路配置及数值编码与符号表分离 | 导出剥离 `symbols` 的发布态 `.vrules`（M6）、传统 RA2/Ares/Phobos 迁移脚本 |
| **仿真与确定性** | Q32.32 定点数、`EntityStore`、有界 `ValueExpr`、`Sequence`、`SearchArea`（含 `Cone`/`Line`）、自动武器与连射、分期停表生产、全玩家共享采集与稀疏瓦片资源、多段选点技能、容器与挂点、陆地蓝图占地、统一 3D 向量运动与三维冲量（含活体抛射），以及空军、地表扫掠碰撞与标签碾压、隐形/反隐与还击、RTS 操控与数据化胜负、Replay V43 和独立路径批次 | M5 32 玩家迷雾与桥梁表面、多格移动与飞行实体间连续碰撞 |
| **地图与资产** | 原版 `.map` 地形高度、`LandType` 地形材料与八向/直行拉直寻路、局部编队与友军让格、`ArchiveSource`（目录 / `.mix`）与 MIX/SHP/VXL/HVA/TMP/PAL/CSF 及 `.wav`/`audio.bag`/`audio.idx` 只读解码 | 通用 `SurfaceId` 单层桥梁、`Clearance` 净空图、`.vpak` 容器（署名清单与离线内容指纹） |
| **客户端与联机** | `RenderFramePacket`、`UiBindingPacket` 只读表现协议，15 TPS 基准+调速与亚帧插值，原生 `cpal` 音频/EVA，TMP/SHP/VXL 深度渲染与 SHP 阴影、Cameo 与中文侧栏、小地图、局内矢量 HUD、Esc 覆层及[纯 INI 声明式画布](docs/ui-layout.md)、[Anytown 完整对局](docs/anytown-skirmish.md)、[应用层遭遇战 AI](docs/skirmish-ai.md)、[CnCNet L1 本地场景启动](docs/cncnet-l1.md) | 用户窗口手感；M5 其他只读阶段并行、规范态快照与 CnCNet L2 锁步联机（外部 CnCNet 客户端承担局外大厅） |

---

## 文档导航

| 文档 | 内容说明 |
| :--- | :--- |
| [文档总索引](docs/README.md) | 全部 24 篇规格、原语契约、战斗/体验专题与 ADR 决策记录的分类导航 |
| [总规格书与长期蓝图](docs/atomic-engine-spec.md) | 10 个核心原子原语、12 条工程约束宪章、VERA20K 复用分层、CnCNet 接入规范、`.vrules`/`.vpak` 分发策略与 M0–M6 规划 |
| [开发路线图与验收状态](docs/roadmap.md) | M0–M6 可勾选项、实测数据记录与当前阶段退出门禁 |
| [架构图纸](docs/architecture.md) | 模块数据流图与 Workspace Crate 依赖矩阵 |
| [原语接口契约](docs/primitive-contracts.md) | 十类原语的运行能力、所有权、阶段顺序与坐标交接 |
| [规则静态编译器说明](docs/rule-compiler.md) | INI 层叠语法、数据驱动预设展开、数值编码格式与当前仿真可执行范围 |
| [主动技能](docs/abilities.md) | 有地图的多段选点、费用、捕获组和因果追踪 |
| [生产与经济](docs/production.md) · [容器、挂点与建筑](docs/topology.md) | 出厂和退款、工厂数据链、占地、变形与归属 |
| [数据驱动遭遇战 AI](docs/skirmish-ai.md) | 指挥官语法、旧脚本映射、双 AI 无头录像与窗口入口 |
| [区域与筛选](docs/adr-search-filter-cooldown.md) · [伤害与数值](docs/damage-primitives.md) · [状态与战斗预设](docs/status.md) | 战斗原语的配置、运行时序与纯 INI 回归入口 |

---

## 工作区结构（8-Crate 单向 DAG）

| Crate | 职责 |
| :--- | :--- |
| `engine-math` | 确定性 Q32.32 定点算术与溢出检查 |
| `engine-schema` | 分层 INI 解析、数据驱动 `@Preset` 展开、静态环检测、强类型 `Rules` 编译与数值编码 |
| `engine-assets` | `ArchiveSource` 抽象（目录 / `.mix`）及剥离自 VERA20K 的只读资产解码（MIX / SHP / VXL / HVA / TMP / PAL / CSF） |
| `engine-map` | 静态分块地形网格（`StaticMap`）、有界格坐标与原版 `.map` 导入 |
| `engine-sim` | 唯一权威仿真内核（`#![forbid(unsafe_code)]`，禁用 `String`、`BTreeMap`/`BTreeSet`、`HashMap`/`HashSet`、浮点与墙钟） |
| `engine-net` | 版本化输入录像、逐帧 `state_hash` 离线校验（及后续锁步联机与 CnCNet L2 传输） |
| `engine-render-proto` | 跨线程只读表现协议（`RenderFramePacket` / `TerrainPacket` / `UiBindingPacket`） |
| `engine-client` | 纯表现库与渲染入口（默认 `app` + `window` 启动 `vera-client`；`--no-default-features --features app` 启动无窗口 `vera-headless`） |

---

## M4c-2 局内体验

本次切片（#61）实现局内矢量 HUD、状态驱动的限时按钮、AI 具名条件及客户端计时和暂停。动态按钮以 `TimerStatus` 与 `Cond_HasStatus` 绑定状态与倒计时，暂停中的操作显示 `ON HOLD`；Esc 提供局内暂停与热键覆层。侧栏和游戏规则仍由 INI 配置。[侧栏配置](crates/engine-client/scenarios/classic-ai/sidebar.ini) · [状态与技能规则](crates/engine-client/scenarios/classic-ai/rules/extra.ini)

真实 Anytown 同机位 GPU 离屏读回确认 470/470 个资源格来自原始地图；离屏结果不能代替用户窗口操作和设备音量实测。#62 的[纯 INI 画布](docs/ui-layout.md)与零升版修补 #63 已合并；用户指出的实际手感差距仍需实机确认。M4c-3 的[无头混战测量](docs/roadmap.md#技能生命周期混战测量)已记录；这与[对象规模验收](docs/roadmap.md#泛对象与资源验收)是不同场景。

## 工作区与验证

### 环境要求
- Rust 工具链（含 `rustfmt`、`clippy`，Workspace 使用 `Edition 2024`）
- PowerShell Core（`pwsh`，Windows 与 Linux CI 共用依赖门禁和规模测试脚本）
- 可选：本机正版 RA2 / Yuri's Revenge 游戏目录（仅用于本地实图场景与资产抽样运行）

### 标准 CI 检查

在仓库根目录执行：

```powershell
pwsh -File ./.github/scripts/check.ps1
```

迭代时可按受影响范围运行定向验证，最终对同一份源码执行一次完整门禁。常规 PR 的 Windows 和 Linux CI 还会分别以独立进程录制并校验两种 500 帧无头回放。规模工作流继续手动独立运行。[CI 工作流](.github/workflows/ci.yml) · [规模工作流](.github/workflows/m2-scale.yml)

专项快速回归：
- 规则与离线回放回归：`cargo test -p engine-net --locked`
- 无界面场景回放回归：`cargo test -p engine-client --no-default-features --features app --bin vera-headless --locked`
- 合成资产源回归：`cargo test -p engine-assets --test archive_source --locked`（详情见 [资产来源与说明](crates/engine-assets/NOTICE.md)）

### 运行本地 RA2/YR 地图与窗口客户端

将 `$game` 设为本机 RA2/YR 游戏资源目录（本仓库不提供游戏素材）：

```powershell
# 无界面跑通 1,000 个实体在 Anytown 上模拟 1,000 帧
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- run $game multimd.mix XMP03T4.MAP 1000 1000

# 启动 wgpu 窗口客户端
cargo run --locked -p engine-client --bin vera-client -- $game multimd.mix XMP03T4.MAP 1000
```

窗口从本机 MIX 读取真实 TMP 地形与剧场调色板。图集在打开场景时构建并上传，窗口内的平移、缩放和地格拾取共用投影与地形像素。Anytown 零售回归覆盖一处真实坡面接缝和 GI 样本锚点。[地形回归](crates/engine-client/src/bin/support/retail_tests.rs)

窗口入口接受 `--visuals INI`。可将 [Scout 零售外观示例](crates/engine-client/tests/fixtures/retail-scout-visuals.ini) 传给示例场景，使用本机 MIX 的 GI 素材。`[Visual:模板名]` 绑定图像、调色板、锚点和朝向帧。VXL 另指定 HVA，`FireFLH.武器槽` 使用前、左、上三个 lepton 偏移，`FireBeam.武器槽=yes` 绘制即时光束。视觉文件由客户端加载，修改它不会改变已编译规则或录像。[视觉配置](crates/engine-client/src/visuals/config.rs)

真实 TMP 的局部深度参与绘制和地格拾取。不透明实体写入硬件深度，蓝图、计量条及瞬态光束通过透明层绘制。VXL/HVA 朝向帧使用有界体素光栅和 PAL 基色。[深度读回测试](crates/engine-client/src/gpu/offscreen.rs) · [零售同屏回归](crates/engine-client/src/window_visuals/retail_tests.rs)

#### YR 单位沙盒

从仓库根目录启动 100×100 网格沙盒；素材文件由使用者自行提供，也可以不指定素材目录，使用同一组 INI 与矢量标记：

初始镜头附近有原版样本：AMCV 位于 (4,2)，选中后再次点击它可部署，或选择载具标签点击 DEPLOY；HTNK 位于 (7,7)。两者与沙盒原有样本及电厂测试并存。坦克炮弹使用固定时间的弧线近似，尚未复刻原版弹速或地形碰撞；基地暂不提供建造功能。

```powershell
$sandbox = 'crates/engine-client/scenarios/yr-sandbox'
$layout = 'crates/engine-client/src/bin/support/ui-yr-classic.ini'
cargo run --locked -p engine-client --bin vera-client -- --grid --scene "$sandbox/scene.ini" --rules "$sandbox/rules.ini" --sidebar "$sandbox/sidebar.ini" --visuals "$sandbox/visuals.ini" --audio "$sandbox/audio.ini" --strings "$sandbox/strings.ini" --ui-layout $layout
# 如有本机游戏素材，在同一命令末尾追加：--assets $game

# 不加载素材或窗口，运行 100 帧
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- grid "$sandbox/scene.ini" "$sandbox/rules.ini" 100
```

Sandbox 页无需选择单位；`HIT PWR` 和 `FIX PWR` 可反复观察电厂受损与供电恢复。`5 INF` 将五名步兵加入队列，出厂后可选中小队并向同一格移动，观察其不同位置；此操作的仿真和快照 XY 已作无头验证，窗口操作待实测。Lab 页需先选中科技中心，研究完成后限时按钮才会显示。沙盒队列的出口受占格和容量约束，清靶每次最多处理 256 个敌方步兵。`F5` 在当前帧重载表现配置；规则或 AI 的有效内容发生变化时从初始场景重启，录制也从头开始。修改场景本身后重新启动客户端。用户已在窗口中加载零售模型并反馈体验良好；起始格部署及窄道敌军碾压、友军不受伤由无头回归验证，部署尚未完成实机验证。图形与音频的完整对照及 GPU 性能仍待验收。
#### 声明式侧栏示例

从仓库根目录运行 House 共享队列示例。将两个文件名中的 `sidebar-house` 换成 `sidebar-entity` 可运行按工厂独立排队的示例。

```powershell
$fixtures = 'crates/engine-client/tests/fixtures'
cargo run --locked -p engine-client --bin vera-client -- $game multimd.mix XMP03T4.MAP 1 --rules "$fixtures/sidebar-house.ini" --sidebar "$fixtures/sidebar-house.ui.ini"
```

点击 `Build` 入队，侧栏显示生产进度并在出厂后提示 `BLUEPRINT READY`。打开 `Preview` 页并点击 `Preview`，移动鼠标预览占地。预览页使用选中的待放置蓝图或自动选择一张可用蓝图。绿格可用，红格被占用或地基不符。

点击 `Mark Entity` 后点地图上可见的实体，提交目标时会短暂高亮。`Mark Area` 请选择步兵附近的格子。按 `Esc` 退出预览或取消技能选点。重放带额外规则层的窗口录像时，给 `vera-headless verify` 传入同一份 `--rules`。[House 原稿](crates/engine-client/tests/fixtures/sidebar-house.ini) · [侧栏布局原稿](crates/engine-client/tests/fixtures/sidebar-house.ui.ini)

默认左键选择或下令，右键取消，右拖平移。用 `--right-click-orders` 切换右键下令。`T` 或双击可选同类，`H` 回基地，`Space` 跳到最近战况。点建造页内的就绪建筑即可预览占地，原放置页也可使用。窗口默认 15 TPS，可用 `--tps` 或 `F6` / `F7` 切换档位。`--audio` 加载声音映射，`--mute` 静音。[键表与侧栏](docs/rts-controls.md) · [音频配置](docs/presentation-audio.md)

**窗口录制与无界面逐帧核验**（从首次下达指令开始计帧，默认录 1,000 帧）：

```powershell
New-Item -ItemType Directory -Force 'target/m1-review-logs' | Out-Null
$recording = 'target/m1-review-logs/anytown-manual-{0}.vareplay' -f (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
cargo run --locked -p engine-client --bin vera-client -- $game multimd.mix XMP03T4.MAP 1000 --record $recording
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify $game multimd.mix XMP03T4.MAP $recording
```

也可直接录制无界面脚本场景：`vera-headless record ASSET_ROOT ARCHIVE ENTRY OUTPUT [ENTITY_COUNT] [FRAMES]`。

Anytown 窗口缓存验收可加 `--frames 500`：缩放平移并框选 1,000 个实体后分别提交移动与追加巡逻，确认退出输出 `recorded_frames=500 terrain_builds=1 terrain_uploads=1`，且无界面校验输出 `verified_frames=500`。

### 合成回放、规模压测与基线维护

**500 帧战斗场景录制与跨进程校验**

```powershell
$recording = 'target/combat-{0}.vareplay' -f (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- record-synthetic combat $recording
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify-synthetic combat $recording
```

**32 玩家 × 20,000 活实体 Release 规模验收**

```powershell
cargo build --release --locked -p engine-client --no-default-features --features app --bin vera-headless
./.github/scripts/run-m2-scale.ps1 -Binary ./target/release/vera-headless.exe -OutputDirectory ./target/m2-scale-local
```

对象场景使用同一入口，并指定独立输出目录。

```powershell
./.github/scripts/run-m2-scale.ps1 -Binary ./target/release/vera-headless.exe -OutputDirectory ./target/m2-objects-local -Suite objects
```

Linux 下二进制无 `.exe` 后缀。[双平台规模运行](https://github.com/YuriPlanet/vera-atomic/actions/runs/47499597769)使用源码 `7a72d31`，九组各 500 帧在 Windows 和 Linux 逐帧一致。新增 `subcell` 档为 32 House、20,000 活体、4,000 个初始五槽满格，验证 64 个实际移动和 32 次精确回填，末帧 `905073c2b7739e05`。日志记录步进延迟、峰值工作集和各场景的候选或调度工作量；窗口与 GPU 表现不在该运行范围内。[对象验收记录](docs/roadmap.md#泛对象与资源验收) · [规模工作流](.github/workflows/m2-scale.yml) · [路线图](docs/roadmap.md)

混战剖析另用 `vera-headless bench m2-scale mixed-combat-off HASH_OUTPUT` 与 `mixed-combat-on HASH_OUTPUT`；场景和采样边界见[技能生命周期混战测量](docs/roadmap.md#技能生命周期混战测量)。

**回放格式与基线刷新原则**

此前 #63 合并基线的本机验收格式为录像 V33、状态哈希 V35、规则编码 V26。#64 账本与位姿专题为录像 V34、状态哈希 V36、规则编码 V26，两份 500 帧黄金回放及第 200 帧输入差分、独立进程录制与校验和双平台规模回放均已通过；用户窗口手感仍待验证。[#64 验收](https://github.com/YuriPlanet/vera-atomic/pull/64) · [战术自治](docs/tactical-autonomy.md) · [战斗验收](docs/tile-effects.md#500-帧战斗录像)

历史 V31 无头验收中，两份录像均由独立进程复验 500 帧：`movement-lifecycle` 末帧为 `c91b5e9bb00069c1`，`combat` 为 `811d3a9ebc7dfeb8`。Classic 与零售 Anytown 的完整对局分别录制并复验 1,194 帧和 856 帧；这不代表窗口手感或规模性能验收。[对局结果](docs/skirmish-ai.md#无头验收)

V32 本机独立进程复验中，`movement-lifecycle` 与 `combat` 各 500 帧，末帧分别为 `0cc69f6a2c4cab46` 与 `55a1230c99a72aba`；Classic 与实际 Anytown 分别复验 1,194 帧与 856 帧。多栖综合 INI 另完成 600 帧逐帧回读。[综合回归](crates/engine-net/tests/amphibious_composite.rs)

`CellSpread` 正范围的默认形状为圆。需要旧方形溅射的 INI 应声明 `SplashShape=Square`。[溅射迁移](docs/projectile-flight.md#弹头范围伤害)

```powershell
$env:UPDATE_MOVEMENT_REPLAY_FIXTURE = '1'
$env:UPDATE_COMBAT_REPLAY_FIXTURE = '1'
cargo test --locked -p engine-client --no-default-features --features app --bin vera-headless
Remove-Item Env:UPDATE_MOVEMENT_REPLAY_FIXTURE, Env:UPDATE_COMBAT_REPLAY_FIXTURE
cargo test --locked -p engine-client --no-default-features --features app --bin vera-headless
```

---

## 首个玩法里程碑

M3 的生产玩法门禁要求在无界面场景中完全通过 INI 跑通**生产里程碑奖励**。雷达在场时，同一阵营每真实完成生产 10 个动员兵，由一座符合条件且有队列容量的重工免费排产 1 辆犀牛坦克。

- 多座雷达或重工同时在场时，每达到一次门槛只发一份奖励；
- 同帧完成的单位全部计入，跨过门槛的余量保留到下一轮；
- 仅修改 INI 即可更换门槛数值、前置建筑与奖励单位；
- 最后一座雷达消失时保留已累计进度但不继续累积；重工不可用或队列满时保留待发额度并在条件恢复后自动补发；
- 相同初始状态与输入序列回放得到的逐帧 `state_hash` 100% 一致。

> 生产运行回归已覆盖扣费、出厂和退款。黄金 06 直接编译并运行雷达与重工奖励配置，黄金 02 用现有移动指令跑通采矿、固定路线和本 House 卸货。[生产与经济回归](docs/production.md)[规则编译器说明](docs/rule-compiler.md)

---

## 参与贡献

欢迎参与架构演进、原生原语实现与回归测试！提交 PR 前请遵守 [AGENTS.md](AGENTS.md) 中的工程契约：

1. **纯 INI 可组合优先**：玩法新机制通过数据配置暴露并附带纯 INI 用例，不接受硬编码业务耦合结构或动态库/暗桩补丁；
2. **严守 Crate 边界与规模门禁**：单 Rust 源文件不超过 1,000 行，`engine-sim` 保持 `#![forbid(unsafe_code)]` 与确定性禁令；
3. **统一源码许可头**：新增或重构的 `.rs` 文件顶部添加两行声明：
   ```rust
   // Copyright (c) 2026 VERA Atomic Contributors
   // SPDX-License-Identifier: GPL-3.0-only
   ```
4. **本地通过完整检查**：合并前须通过 `pwsh -File ./.github/scripts/check.ps1`。
5. **严禁提交商业素材与本机私人路径**：不要将游戏 `.mix`/`.map` 或本机绝对路径提交至 Git 历史。

---

## 许可证与致谢

- **引擎代码**：工作区全部 Crate 均采用 [`GPL-3.0-only`](LICENSE) 开源许可。
- **Mod 数据边界**：Mod 作者编写与分发的 INI、`.vrules` 与 `.vpak` 美术/音频资源属于引擎运行期读取的外部数据输入，版权与分发许可归原作者所有。
- **上游来源**：`engine-assets` 与 `engine-map` 中的部分二进制资产/地图块只读解码移植自 VERA20K，上游版权、许可与验证范围详见 [crates/engine-assets/NOTICE.md](crates/engine-assets/NOTICE.md) 与 [crates/engine-map/NOTICE.md](crates/engine-map/NOTICE.md)。
