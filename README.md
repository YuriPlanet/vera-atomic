# VERA Atomic

VERA Atomic 是一个用 Rust 开发的 INI 驱动 RTS 引擎。Mod 作者可以用标签、计数器、条件和效果组合玩法。规则在加载时编译，仿真运行编译后的规则。原版 RA2/YR 遭遇战是计划中的首套兼容预设。

单局设计上限为 32 个玩家槽和 20,000 个同时存活实体。

项目的模块边界、原语接口和各阶段验收进度见 [架构图纸](docs/architecture.md)、[原语接口规范](docs/primitive-contracts.md) 与 [路线图](docs/roadmap.md)。

VERA Atomic 工作区代码采用 `GPL-3.0-only`。移植自 VERA20K 的资产解码器保留上游版权、许可与来源声明。[许可证](LICENSE) · [资产来源](crates/engine-assets/NOTICE.md)

## 首个工程里程碑

完成最小的 INI 编译、确定性仿真核心与 1,000 帧离线回放验证。当前工作区处于原型阶段，使用合成规则测试核心能力。

## 首个玩法里程碑

用无界面的测试场景，从 INI 加载并运行一条完整的生产奖励规则。雷达在场时，同一阵营每完成 10 个动员兵，就由一座符合条件的重工免费排产 1 辆犀牛。

- 多座雷达或重工同时在场时，每达到一次门槛只发一份奖励。
- 同帧完成的单位全部计入，跨过门槛的余量保留到下一轮。
- 只改 INI 即可更换门槛、前置建筑和奖励单位。
- 同样的初始状态和输入回放得到一致的逐帧状态哈希。

生产奖励行为是下一个玩法里程碑，尚未完成。

当最后一座雷达消失时，阵营已积累的进度保留，但雷达不在场期间不继续累积。没有符合条件的重工，或重工队列已满时，待发奖励保留；雷达和可用重工重新出现后自动发放。

## 规则静态编译

`compile_ini` 和 `compile_layers` 共享分层加载、预设展开和类型检查，输出同一种 `Rules`。预设及 `Primary`、`Shield.*` 的兼容映射由 INI 声明。六份合成场景验证静态编译，护盾、生产奖励和主武器简写另有与手写原子表的字节级等价测试。

仿真直接执行其中已支持的规则。当前生产奖励夹具仅静态编译按出厂事件更新 House 计数的片段；单次原子扣除门槛、选择一座有容量的工厂、保留余量及待发奖励仍按上面的玩法里程碑验收。[规则编译器说明](docs/rule-compiler.md)

## 工作区与验证

工作区划分为 `engine-math`、`engine-schema`、`engine-sim`、`engine-net`、`engine-assets`、`engine-map`、`engine-render-proto` 和 `engine-client`。`engine-map` 从原版地图与剧场数据导入高度和 GroundTrack 静态通行网格。`engine-net` 提供离线回放和有版本的录制文件。[地图导入来源与验证](crates/engine-map/NOTICE.md)

资源解析器源自 VERA20K 的只读资产代码，包含 MIX、SHP、VXL、HVA、TMP、PAL、CSF 的解析或解码。合成测试覆盖各格式；本地只读检查还验证了加密 MIX 及部分 CSF、VXL、HVA、PAL 数据，不能代表所有游戏资源均已验证。来源、许可、适用范围和已知解析行为见 [资产来源与说明](crates/engine-assets/NOTICE.md)；仓库不包含游戏素材。

`engine_assets::ArchiveSource` 按逻辑名称和调用方给定的字节上限读取资源。目录和 MIX 使用同一入口，返回的共享字节可直接交给格式解析器。目录支持以 `/` 分隔的子路径，MIX 按单个文件名查找。[合成资产回归](crates/engine-assets/tests/archive_source.rs)

使用安装了 Rust、rustfmt 和 clippy 的环境，在仓库根目录执行：

```powershell
./.github/scripts/check-workspace.ps1
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

单独验证规则回放可运行 `cargo test -p engine-net --locked`。场景回放可运行 `cargo test -p engine-client --no-default-features --features app --bin vera-headless --locked`。

依赖边界检查脚本需要 PowerShell Core（`pwsh`）；Windows 和 Linux CI 使用同一脚本和同一回放基线。

## M1 本地场景

将 `$game` 设为本机 RA2/YR 资产目录。在 PowerShell 中运行下列命令。

```powershell
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- run $game multimd.mix XMP03T4.MAP 1000 1000
cargo run --locked -p engine-client --bin vera-client -- $game multimd.mix XMP03T4.MAP 1000
```

左键拖框选择，右键移动。按 `P` 后用右键设置巡逻点，`Enter` 提交，`Shift+Enter` 追加到现有命令，`Esc` 取消草稿。滚轮缩放，中键拖动或方向键平移。

窗口录像从首次发令开始计帧，默认录制 1,000 帧。选择一个新的录像文件名，日志和录像留在本机。

```powershell
New-Item -ItemType Directory -Force 'target/m1-review-logs' | Out-Null
$recording = 'target/m1-review-logs/anytown-manual-{0}.vareplay' -f (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
cargo run --locked -p engine-client --bin vera-client -- $game multimd.mix XMP03T4.MAP 1000 --record $recording
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify $game multimd.mix XMP03T4.MAP $recording
```

使用 `vera-headless record ASSET_ROOT ARCHIVE ENTRY OUTPUT [ENTITY_COUNT] [FRAMES]` 可直接录制脚本场景。校验器先比对规则和地图摘要，再逐帧比对状态哈希。

## M2 合成回放

用独立的无界面进程录制和验证同一份 500 帧合成场景。每次录制使用新的路径。

```powershell
$recording = 'target/m2-500-{0}.vareplay' -f (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- record-synthetic m2-500 $recording
cargo run --locked -p engine-client --no-default-features --features app --bin vera-headless -- verify-synthetic m2-500 $recording
```

默认 Windows 和 Linux CI 同时验证 M2 的 500 帧移动回放，以及原有 M0 规则和 M1 移动的两个 1,000 帧回归。

规模验收使用 Release 无界面入口。两个场景各跑 500 帧，均在每次帧提交后核对 32 个阵营各有 625 个存活实体。输出目录应为本次运行新建的目录。

```powershell
cargo build --release --locked -p engine-client --no-default-features --features app --bin vera-headless
./.github/scripts/run-m2-scale.ps1 -Binary ./target/release/vera-headless.exe -OutputDirectory ./target/m2-scale-local
```

Linux 使用无 `.exe` 后缀的入口。`M2 scale replay` 工作流在两平台运行同一组场景并逐帧比较哈希。报告保留步进延迟分位数、峰值工作集、寻路请求和候选检查量。

Anytown 窗口缓存验收沿用上一节的窗口启动命令，添加 `--frames 500`，使用新的录制路径。缩放与中键拖动后框选实体，在提交移动和追加巡逻前分别确认标题显示 `selected 1000`。退出日志应显示 `recorded_frames=500 terrain_builds=1 terrain_uploads=1`。无界面校验应输出 `verified_frames=500`，录制指令检查须确认两条命令使用同一组实体 ID。

## 离线回放基线

回放保存规则指纹、阵营数、初始化命令和有序的逐帧命令。初始化命令作为独立的一帧执行，返回的哈希仅对应随后记录的各帧。仿真先应用当帧命令，再按 FIFO 处理事件根。单链超限只终止该链，帧派生预算超限则同时停止当帧剩余事件根。两种情况均记录诊断，下一帧恢复事件处理。[原语接口规范](docs/primitive-contracts.md)

新录像使用 V2。实体引用采用不透明 ID，状态哈希包含外部注册表。V1 离线读取保留历史槽位引用与旧哈希编码，并通过同一个仿真内核校验。依赖旧版无界编队搜索等已变更行为的录像会报告首个分歧帧。

`engine-net` 的集成测试使用同一份 1,000 帧哈希基线检查确定性，并用修改过的有效输入检查首次分歧帧。只有在有意更改仿真语义、审查差异后才刷新基线。在 PowerShell 中运行：

```powershell
$env:UPDATE_REPLAY_FIXTURE = '1'
cargo test -p engine-net --test replay --locked -- --exact replay_baseline
Remove-Item Env:UPDATE_REPLAY_FIXTURE
cargo test -p engine-net --test replay --locked
```

提交前检查生成的基线变更，并在 Windows 和 Linux 上验证。不要仅因为测试失败而更新基线。
