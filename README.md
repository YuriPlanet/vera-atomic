# VERA Atomic

**License:** `GPL-3.0-only` · **Language:** Rust (`Edition 2024`) · **Scale Target:** `32 Players / 20,000 Entities` · **Platforms:** `Windows / Linux`

VERA Atomic 是用 Rust 构建的 **Atomic 原生 INI 驱动局内 RTS 引擎**，服务喜欢红色警戒的 Mod 创作者。Mod 作者通过高级 INI 标签和预设组合玩法，引擎开发者维护 `@Preset` / `PresetCompat`。引擎保留经典格网微操、二进制原版素材解码和外部 CnCNet 薄协议。现有零售外围读取在迁出前冻结。[路线 A](docs/roadmap.md#m6-8a) 计划由独立编译前端转换原版 INI，再由全量离线工具覆盖旧地图等输入。

> [M0–M9 里程碑](docs/roadmap.md#里程碑总览) · [M6-3a 操作结算与类型校验](docs/roadmap.md#m6-3a)

> **规则与回放格式** · **Rules V46 / State Hash V60 / Replay V60 / .vrules V3 / VAMAP V2** · [M6-7b 局内音频](docs/roadmap.md#m6-7b) · [M6-7a 战术光标与集结反馈](docs/roadmap.md#m6-7a) · [M6-6b 画面、HUD 与战斗特效](docs/roadmap.md#m6-6b) · [M6-6a 地表与地图视觉](docs/roadmap.md#m6-6a) · [M6-5g 盟苏基础遭遇战](docs/roadmap.md#m6-5g) · [移动器刻度](docs/manual/03-movement-and-map.md#locomotor-scales) · [开发路线图](docs/roadmap.md) · [INI 完整说明书](docs/manual/01-quickstart.md)

旧版 Atomic 产物用生成时的构建复验，新内容按当前原生 INI、接口和格式开发。 [当前版本合同](AGENTS.md#仿真与确定性)

---

## 当前能力一览

| 模块方向 | 已实现并验证 | 规划与开发中 |
| :--- | :--- | :--- |
| **规则与编译** | 分层 INI 与 `[#include]`、`@Preset`/`PresetCompat` 跨节展开、`AutoNameTag`、静态环检查、`ValueExpr`、`Pathfinding`、编译期 `Calc` 与 7 项常用、21 项进阶寻路配置、`SurfaceSpan`/`SurfaceLink`/`PassageRules`/`NavClearance`、`FogOfWar`、版本化数值编码（V46）与 `.vrules` 双载荷导出/加载 | [Modder 编译前端](docs/roadmap.md#m6-8a)（`rulesmd` / `artmd` / `soundmd` → `yr-core` 预设调用与 Atomic 包 / `.vrules`）与[全量离线迁移工具](docs/roadmap.md#offline-migration) |
| **仿真与确定性** | Q32.32 定点数、`EntityStore`、`Sequence` 阶段屏障、三阶段同步伤害钩子、统一 `QueueManager`（`Concurrency` 唯一决定并发数）、`DataLink`（`Keep`/`Detach`/`Transfer`）、多段选点技能、采集 `RouteCycle`、3D `VectorBody` 与冲量、`SurfaceId` 桥隧、4×4 威胁、`PassageRules`、两段式地面寻路、编队聚拢、载具弧线与起停控制、32 玩家增量视野、可显式并行的只读寻路与自动索敌 | 单机规范态确定性快照（存读档 / 录像快进）与（延后）断线重连 |
| **地图与资产** | 冻结中的零售 `.map` 外围导入、`ArchiveSource`（目录 / `.mix`）、MIX/SHP/VXL/HVA/TMP/PAL/CSF 及 WAV/BAG/IDX 只读解码、`yrsandbox.map` 合成无头投影与零售一致校验 | 离线批处理迁出零售 INI 读取、`.vpak` 容器及内容指纹（延后） |
| **客户端与联机** | `RenderFramePacket` / `UiBindingPacket`、观察方过滤与快照复用、15 TPS 与亚帧插值、SHP/VXL 深度渲染与坡脚遮挡、世界精灵实例化、水体循环与 SHP 痕迹、地图灯光与覆盖物、`Electric`/`Laser`/`Radiation` 光束、战术闪光/震屏/轨迹、原生像素 HUD 与待放蓝图光标预览、SHP 动画光标、军衔、矿车载荷格、工厂集结线、建筑残影与小地图、[多曲目 BGM、独立音乐音量、屏幕声像与距离衰减、按阵营选择 EVA](docs/roadmap.md#m6-7b)、F3/F4/F5/F9 与 CnCNet `-SPAWN` | [SHP 死亡、建筑动画与烟雾尾迹](docs/roadmap.md#client-feedback)、[指令线、编队号、悬停提示、战术消息、资金滚数、待放标记与载客/弹药 Pip](docs/roadmap.md#m6-7c)、强 AI、CnCNet L2 锁步联机（延后） |

---

## 快速导航

### 1. 面向 Mod 创作者（纯 INI 说明书）

- **[01 · 上手、沙盒与规则分层](docs/manual/01-quickstart.md)** — 沙盒与 CnCNet 双轨启动、`[#include]`、局内调试与两分钟手测
- **[02 · 泛对象、组件、作用域与地图](docs/manual/02-entities-and-world.md)** — `[Entity]`、`[Tag]`、`[Counter]`、容器挂点、蓝图、`TileResource` 与 `scene.ini`
- **[03 · 移动器、寻路、桥梁与飞行](docs/manual/03-movement-and-map.md)** — `[Locomotor]`、`[Pathfinding]`、`Entity.SubCellSlots`、`[SurfaceSpan]`/`[SurfaceLink]`、威胁与三维飞行
- **[04 · 战斗、伤害、状态与 ECA 全表](docs/manual/04-combat-and-status.md)** — `[Armor]`/`[Warhead]`、8 步伤害、`[ValueExpr]`、`[Status]` 与全量 `Event`/`Condition`/`Effect` 操作表
- **[05 · 泛技能、生产队列、经济与 AI](docs/manual/05-abilities-and-econ.md)** — `[Ability]`、`[CastStep]`、`[QueueManager]`、`[DataLink]`、`RouteCycle` 与 `[Commander]` AI
- **[06 · 视觉、音频 EVA、UI 画布与操控](docs/manual/06-visuals-audio-ui.md)** — `visuals.ini`、`audio.ini`、纯 INI `UiCanvas`、`sidebar.ini` 与键位热键
- **[07 · `@Preset` 宏与成品配方手册](docs/manual/07-presets-cookbook.md)** — 内置预设与开箱机制拼装示例

### 2. 面向引擎开发者与贡献者

- **[文档总索引](docs/README.md)** · **[总规格书与长期蓝图](docs/atomic-engine-spec.md)** · **[开发路线图](docs/roadmap.md)**
- **[架构图纸与 8-Crate 拓扑](docs/reference/architecture.md)** · **[原语契约与数值编码](docs/reference/primitive-contracts.md)**
- **[CnCNet 接入与五档测试指南](docs/reference/cncnet-and-testing.md)** · **[遭遇战包数值与机制对照](docs/reference/skirmish-pack-yr-parity.md)** · **[KratosPP 演进对照备忘](docs/reference/kratospp-gap-analysis.md)** · **[历史归档](docs/archive/release-history.md)**

---

## 快速启动与验证

### 1. 标准 CI 门禁（纯无头，无需商业素材）

```powershell
pwsh -File ./.github/scripts/test.ps1 -Tier ci
```

其他自动化档位（`-Tier gpu`、`-Tier retail`、`-Tier scale`）和真人 `playtest` 的验收职责见 [五档测试指南](docs/reference/cncnet-and-testing.md)。

### 2. 沙盒机制实验和 CnCNet 遭遇战（需本机正版 YR 素材）

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
# 录制对局并在退出后自动启动无头逐帧校验
./scripts/play.ps1 -Record
# 将 Release 客户端和示例包同步到外部启动器，再从 CnCNet 选图进入局内
./scripts/sync-cncnet.ps1 -TargetDir '<CnCNet 客户端目录>'
```

沙盒脚本默认使用 Release，传 `-Debug` 可切回。真人遭遇战使用 CnCNet `-SPAWN` 入口，`F4` 查看路径与占格，`F9` 保存现场包。 [两分钟手测](docs/manual/01-quickstart.md#cncnet-自选图手测)

### 3. 32 玩家 × 20,000 活实体规模压测

```powershell
cargo build --release --locked -p engine-client --no-default-features --features app --bin vera-headless
./.github/scripts/run-m2-scale.ps1 -Binary ./target/release/vera-headless.exe -OutputDirectory ./target/m2-scale-local
./.github/scripts/run-m2-scale.ps1 -Binary ./target/release/vera-headless.exe -OutputDirectory ./target/m2-objects-local -Suite objects
```

---

## 工作区结构（8-Crate 单向 DAG）

| Crate | 职责 |
| :--- | :--- |
| `engine-math` | 确定性 Q32.32 定点算术与溢出检查 |
| `engine-schema` | 分层 INI 解析、数据驱动 `@Preset` 展开、静态环检测、强类型 `Rules` 编译与数值编码 |
| `engine-assets` | `ArchiveSource` 抽象（目录 / `.mix`）及只读资产解码（MIX / SHP / VXL / HVA / TMP / PAL / CSF / BAG / IDX） |
| `engine-map` | 静态地形网格、`SurfaceSpan`/`SurfaceLink` 表面、1 B/格净空与原版 `.map` 导入 |
| `engine-sim` | 唯一权威仿真内核，源码按七领域组织（`#![forbid(unsafe_code)]`，禁用 `String`、`BTreeMap`/`BTreeSet`、`HashMap`/`HashSet`、浮点与墙钟） |
| `engine-net` | 版本化输入录像、逐帧 `state_hash` 离线校验（及后续锁步联机与 CnCNet L2 传输） |
| `engine-render-proto` | 跨线程只读表现协议（`RenderFramePacket` / `TerrainPacket` / `UiBindingPacket`） |
| `engine-client` | `app` 共享宿主与 `window` 原生渲染/音频客户端（`vera-client` 强制 YR 素材，`vera-headless` 仅启用 `app`） |

---

## 参与贡献与许可

提交 PR 前请遵守 [AGENTS.md](AGENTS.md)：纯 INI 优先与回归测试覆盖、严守单文件 800/1,000 行上限与 8-Crate 无环拓扑、新增/重构 `.rs` 文件保留 `GPL-3.0-only` 文件头、合并前通过 `pwsh -File ./.github/scripts/check.ps1`，严禁提交商业素材或本机绝对路径。

- **引擎源码许可**：[`GPL-3.0-only`](LICENSE)（Mod 数据与美术/音频资产归原作者所有）；资产解码上游来源详见 [crates/engine-assets/NOTICE.md](crates/engine-assets/NOTICE.md) 与 [crates/engine-map/NOTICE.md](crates/engine-map/NOTICE.md)。
