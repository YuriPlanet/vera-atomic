# VERA Atomic

[INI 说明书](docs/manual/README.md) · [按键名查找](docs/manual/README.md#索引) · [文档目录](docs/README.md) · [路线图](docs/roadmap.md)

VERA Atomic 是面向红警 Mod 作者的局内 RTS 引擎。用 INI 定义单位、技能、生产、AI 和界面，使用本机的《尤里的复仇》二进制素材。在外部 CnCNet 客户端中选图并启动遭遇战。

**Rust 2024** · Windows / Linux · [GPL-3.0-only](LICENSE) · 设计上限 32 个玩家槽、20,000 个同时存活的实体

> **规则与回放格式** · **Rules V46 / State Hash V60 / Replay V60 / `.vrules` V3 / `VAMAP` V2**

**本地进展** · [M8 本地自动化验收](docs/reference/m8-acceptance.md#m8-f)通过。十国可开局，[125 个原版登记项](docs/reference/m8-access.csv)中 84 项基础可用、6 项提供前置、35 项仅预览。三阵营经济、[战斗时序](docs/reference/m8-acceptance.md#m8-d)、[世界画面](docs/reference/m8-acceptance.md#m8-e)与[建筑操作](docs/reference/m8-acceptance.md#m8-e23-tools)已接入。动态车体、部件和阴影支持 [GPU 绘制与缓存](docs/reference/m8-acceptance.md#m8-vxl-gpu)。真人复测和远端规模测试待验。

**地图转换** · [M9-1](docs/reference/m9-plan.md#m9-1) 已接入选图后的自动转换和本地缓存。[逐图普查](docs/reference/m9-map-audit.csv)中 270 条记录有 266 条通过单人开局装配，4 条因占格或起点问题被拒绝。[M9-1b](docs/reference/m9-plan.md#m9-1b) 已支持六战区与自定义地块同图混排。可直接使用[纯 INI 样图](crates/engine-client/scenarios/skirmish-pack/examples/mixed.amap)或为旧图添加独立地图层。[M9-2 地图生态](docs/reference/m9-plan.md#m9-2)接入可毁障碍、矿柱复产、围墙和预置箱，附[遭遇战样图](crates/engine-client/scenarios/skirmish-pack/examples/ecology.amap)。[桥隧示例](crates/engine-client/scenarios/skirmish-pack/examples/crossings.amap)展示分层交会、断桥维修和双向通道，范围见 [M9-3](docs/reference/m9-plan.md#m9-3)。[M9-4](docs/reference/m9-plan.md#m9-4) 接入长途分段、出口前瞻、跨层让格及矿车入站对正。[M9-5](docs/reference/m9-plan.md#m9-5) 接入[三阵营临岸船厂](crates/engine-client/scenarios/skirmish-pack/README.md)、水域出港、两栖运输按尺寸装卸及航迹和沉没表现。

[三大支柱交叉回归](docs/reference/m9-plan.md#shared-admission)覆盖显式目标权限、武器提交复验、载员过洞、分层卸客、夜鹰起降、服务出口和生产交接。

[M7 局内 HUD、操控与音频](docs/roadmap.md#m7-client) 已接入分格血条、事件轮巡、语音调度、快捷键编辑及实际收入提示。[自动化与待复测范围](docs/reference/m7-acceptance.md) · [现有基线总差异](docs/reference/vera-base-differences.md) · [三阵营科技树差异](docs/reference/vera-base-differences.md#tech-gaps) · [任务归属](docs/roadmap.md#gap-routing) · [旧编号对照](docs/roadmap.md#renumber)

[M6-6d 画面对照](docs/reference/skirmish-pack-visual-audit.md#m66d) 已修正命中动画、导弹线尾和爆炸淡出。碎片运动可独立配置，战术名称可复用生产按钮文字。离屏测试覆盖原版素材取帧、碎片落地、建筑损伤与变卖，真人验收留待集中复测。

[M6-7c 战术反馈](docs/manual/06-visuals-audio-ui.md#tactical-feedback) 已接入本地明文遭遇战包。Shift 点空地追加移动，绿线显示剩余路径点，红线显示攻击目标。悬停可见单位一秒显示名称，单位编队号在血条左上方，建筑编队号在立体选框左下方。待原版表现集中手测。

[M6-6c 战斗与建筑动画](docs/reference/skirmish-pack-visual-audit.md#m66c) 已接入明文遭遇战包。蓝图落地后原建造厂播放吊臂动作，维修、变卖与战斗摧毁分别显示扳手、逆向收起与金属碎片。盟苏实机复测待完成。

[M6-5h 遭遇战](docs/reference/m6-5h-audit.md)加入建造邻接、持续维修、工程师趋近、按造价晋升、矿石再生、超时空返厂和四槽机场。按住 `Ctrl` 点击地面或友军可强制攻击。

[M6-5h 现场复验](docs/reference/m6-5h-field.md) 核对出击返航、部署开火、追踪目标失效、矿格密度、移动阴影与兵营和战车厂出厂显示。旧录像输入差分与重新导图验收分开记录。

**持续区域效果**。遭遇战包已用[地格场](docs/manual/02-entities-and-world.md)接通辐射工兵部署、自爆卡车与核电站战损残留。核弹发射井仍仅预览。

[M10-2 经济与载员](docs/reference/m10-2-acceptance.md)接入驻军、随车射击、可见坦克车位与房间工具箱。默认交矿直接入账。通过同步脚本的 `-Profile` 选择仓储、驾驶员、栅栏或 IFV 扩展。

[M10-1 实战与验收](docs/reference/m10-1-acceptance.md)涵盖多功能步兵车换装、悬浮载具失电，以及 V3 和无畏舰的分段发射、拦截与补充。使用遭遇战包，当前仅有本机自动化证据。

[M10-3 运动器接口](docs/manual/03-movement-and-map.md#速度和转向)用格/帧、圈/帧与比例声明参数，`Drive.*`、`Hover.*` 等作者简写由预设换算。A、B 批接入支承面相对悬浮、传送恢复、飞行净空和从强攻拾取到命中结算的表面身份。见[遭遇战回归](docs/reference/skirmish-pack-yr-parity.md#m10-3-ab)及[后续计划](docs/reference/m10-3-plan.md)。

## 开始使用

直接编辑 `skirmish-pack` 即可修改日常对局。使用 YR 风格 INI 时，先用[离线编译前端](docs/manual/yr-compiler.md)生成 Atomic 包。[技能与生产](docs/manual/05-abilities-and-econ.md)可以独立选择工时倍率、产物出口与混采策略。[运动器](docs/manual/03-movement-and-map.md)可设置制动下限、航点引导和落位搜索范围。

### 启动遭遇战

窗口客户端需要本机正版 YR 素材。从源码运行需要 Rust 工具链和 PowerShell 7。在仓库根目录执行以下命令，首次启动会构建 Release 客户端。

[三阵营遭遇战包](crates/engine-client/scenarios/skirmish-pack/) 包含可编辑的单位、经济、建造、作战和表现配置。按[启动器设置](docs/reference/cncnet-and-testing.md#cncnet-客户端配置文件设置)配置 CnCNet 后，将客户端与示例包同步到目标目录。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/sync-cncnet.ps1 -TargetDir '<CnCNet 客户端目录>'
```

默认同步仓库里的明文包。要安装自己生成的包，给同步命令加上 `-Pack '<生成包目录>'`。在 CnCNet 中选择地图进入遭遇战。当前支持 `-SPAWN` 启动。局外大厅、选图和房间由外部客户端提供，锁步联机列入 [M12](docs/roadmap.md#cncnet-l2)。

### 在沙盒中试验

`yr-sandbox` 用于隔离验证单项机制和自动回归。

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

进入局内后，尝试[修改初始资金](docs/manual/01-quickstart.md#在沙盒中修改初始资金)。按 `Alt+F3` 查看事件，`Shift+F4` 显示路径和占格，`F5` 重新加载配置，`F9` 保存问题现场。可用 `./scripts/play.ps1 -Record` 录制并在退出后校验对局。

## 修改 Mod

| 要做的事 | 从这里开始 |
| --- | --- |
| 修改现有单位或建筑 | [对象属性](docs/manual/02-entities-and-world.md#对象属性) · [移动与寻路](docs/manual/03-movement-and-map.md) |
| 编写新的玩法 | [事件与效果](docs/manual/04-combat-and-status.md#事件条件与效果) · [生产与费用](docs/manual/05-abilities-and-econ.md#生产队列) |
| 调整矿车和精炼厂 | [采矿和卸货](docs/manual/05-abilities-and-econ.md#采矿和卸货) · [遭遇战包行为对照](docs/reference/skirmish-pack-yr-parity.md) |
| 复用红警风格的设置 | [YR-Core 规则库](docs/manual/07-presets-cookbook.md#yr-core) · [视觉预设](docs/manual/06-visuals-audio-ui.md#视觉预设) |
| 调整界面与音效 | [阵营布局](docs/manual/interface.md#阵营布局) · [音效与 EVA](docs/manual/audio.md) |
| 打包和分发 | [导出规则包](docs/manual/01-quickstart.md#导出规则包) · [Atomic Pack](docs/reference/cncnet-and-testing.md#atomic-pack) |

只想调整几项造价、速度或增加同类单位时，使用 [YR 风格 INI 编译器](docs/manual/yr-compiler.md)。[用 CnCNet 测试生成包](docs/manual/yr-compiler.md#在-cncnet-中测试)时给同步脚本加上 `-Pack`。`vera-yr` 将差异编译为独立明文包或保留公开绑定的 `runtime.vrules` 与配套配置。

## 开发和测试

[架构图与模块职责](docs/reference/architecture.md) · [引擎规格](docs/atomic-engine-spec.md) · [仿真与编码](docs/reference/primitive-contracts.md) · [贡献约定](AGENTS.md)

无头 CI 无需商业素材。它会检查工作区依赖、文档和 INI 示例，执行格式检查、Clippy、测试与回放验证。

```powershell
pwsh -File ./.github/scripts/test.ps1 -Tier ci
```

渲染、正版素材、远端规模与两分钟实机手测各有独立的[验证范围](docs/reference/cncnet-and-testing.md#test-flow)。引擎按 15 逻辑帧每秒计算，仿真使用定点数，画面与声音只读取仿真状态。

## 许可与素材

引擎源码采用 [GPL-3.0-only](LICENSE)。Mod 数据、美术和音频资产的权利归各自作者所有。请勿提交商业素材或本机路径。详见[资产解码来源](crates/engine-assets/NOTICE.md)、[法律声明](crates/engine-assets/LEGAL.md)和[地图代码来源](crates/engine-map/NOTICE.md)。
