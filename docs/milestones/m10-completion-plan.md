<!-- Copyright (c) 2026 VERA Atomic Contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-only -->

# M10 收尾计划 · 标准化 YR INI、实战与通用触发

[路线图](../roadmap.md#m10-remaining) · [配置依据](#sources) · [六个场景](#first-six) · [对象清单](#roster) · [七批 20 步](#steps) · [本地联验](#g20) · [完成条件](#acceptance)

**目标是用标准化 YR INI 主表和全部正式扩展，补齐标准遭遇战（`Battle`）与自由交战（`FreeForAll`）。** 两种模式共用 Atomic 原生规则。M10 先交付通用只读 MIX 挂载，再完成模式规则、身份权限、L3 通用触发、设施交互、战斗与音画联验。

> 本页分别记录静态核查、规则回归、素材解码和离屏画面。按批次查看 [A](#a1-evidence)、[B](#identity-evidence)、[C](#watch-evidence)、[D](#batch-d)、[E](#batch-e)、[F](#batch-f) 与 [G](#batch-g) 的证据。历史记录见 [M10-1 至 M10-11](../roadmap.md#m10)，本轮冻结到 G20。其余玩家可见差异由 [M10.5](../roadmap.md#m10-5-gap) 接续，在[差异总表](../reference/vera-base-differences.md#priority-checks)逐项留证。

<a id="sources"></a>

## 如何查到每项规则的依据

基线取 [PB_LAB/yrstandard-ini](https://gitee.com/PB_LAB/yrstandard-ini) 的提交 `6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1`。升级需单独给出新旧输入、受影响对象、对应行为差异与复验结果。标准化 INI 仅供离线核对和编译。运行时读取 Atomic 原生包，按原生声明只读访问二进制素材。

| 文件与用途 | M10 如何处理 |
| --- | --- |
| [rulesmd.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/rulesmd.ini) 与 [extenginerules.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/extenginerules.ini) | 以主表声明、显式包含、继承与字段默认值解释玩法。主表第 10–13 行引用扩展和测试文件。正式扩展默认生效，核对实际作用和结果 |
| [artmd.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/artmd.ini)、[extengineart.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/extengineart.ini)、[soundmd.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/soundmd.ini) | 按 Image、图层、序列、音效事件和资产依赖查到实际资源。核对自定义调色板、继承与缺失资源 |
| [uimd.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/uimd.ini) 与 [uiext.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/uiext.ini) | 核对局内按钮、命令、提示、矿车与电力读数。大厅、启动壳和局外设置仍由外部客户端负责 |
| [aimd.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/aimd.ini) | M10 保持注册和技能引用可解释。M11 离线编译、发令、战术适应与 AI 专用参数见[触发与 AI 设计](../reference/triggers-and-ai.md#aimd) |
| [test.ini](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/test.ini) 与附加选项 | `TestDeliverSpecial` 仅限独立测试环境。该技能直接交付三方基地和高级设施，常规开局与正常科技回归均须证明拿不到。未显式采用的补充包不混入默认规则 |

**证据怎么裁决。** 先追到实际节、键及其消费者，再按包含、追加、继承、覆盖、作用条件和默认值确定结果。玩法与表现的源码行为只查 `ra2-decomp`（本次基准 `f5139faf`），扩展语义查对应说明书，词典用于定位。**标准包的有效规定优先于原版逻辑。** 标准化主表及正式扩展明确改变行为时，实战包使用变更后的语义。源码用于追踪作用路径并补足表中未规定的行为。旧零售文件只作差异和离线迁移反例。遇到缺失、空值、显式关闭与相互覆盖，必须保留来源及判定依据。

**只维护一种默认玩法。** 由 YR-Core 把所需行为封装为可复用预设，仿真只接收强类型配置。保持 15 TPS、整数或定点、权限隔离。`HIND` 按已确认的 Atomic 扩展继续开放，注明标准表 `TechLevel=-1`。不依赖 Ares 或 Phobos 动态库，不在运行时加载外部规则，不改写原版文件或用户键位。

<a id="extensions"></a>

### 三份正式扩展的核查口径

| 输入 | 节头出现次数 | 赋值和追加行 | 单独检查 |
| --- | --- | --- | --- |
| `extenginerules.ini` | 85 | 620 | 其中 209 条 `+=`。分别保留三段 `AudioVisual`、三段 `ParaDropSpecial` 以及其他重复节的有效内容 |
| `extengineart.ini` | 24 | 11 | 另有 18 次继承声明，指向 17 个不同子节。`CHRONOBM` 出现两次，不能重复挂载 |
| `uiext.ini` | 5 | 65 | 分清局内设置、显示门槛、颜色与局外加载界面 |
| 合计 | 114 | 696 | 这是固定输入的静态行数。继承、条件生效与游戏行为另计 |

**复核办法。** 按源文件逐行去掉分号注释及空白，识别节头和继承，统计由字母、数字、下划线、点、连字符组成的键和 `+=` 追加行，显式空值保留。`extenginerules.ini` 第 524–527 行是说明，最后一行嵌有等号。四行均应列入源文件诊断，不计配置。此口径仅用于审计这批输入，不能放宽 Atomic 原生解析器。

**逐条追到使用方。** 每条声明至少记录文件、节、行、原值、有效条件、负责模块、对应预设和验证证据。分类为默认生效、条件生效、显式关闭或被覆盖、注册与资源依赖、明确的外部阶段职责。未知键或缺少可执行语义时标记为待解决，不能用静默忽略和空按钮过关。核对 696 行之后，还须逐项验收主表的实际效果。

### 复现配置审计

在仓库根目录执行以下命令，将 `<源目录>` 换成包含上述八份原始文件的目录。只需 Python 标准库。报告写入忽略目录 `target/m10-completion/yr-standard/`，原始配置及含原值的报告不提交。

```powershell
python -B scripts/diagnostics/test_yr_standard.py
python -B scripts/check-yr-standard.py <源目录> --annotations docs/reference/yr-standard-coverage.csv --require-resolved
```

[离线核对工具](../../scripts/check-yr-standard.py)按来源摘要校验输入，按节和类别记录登记、追加、继承及覆盖。`trace.csv` 可查原值和直接覆盖位置，`effective.csv` 为展开结果，`dependencies.csv` 是静态引用关系。`src/ini.cpp` 与 Ares 的 `new/misc/include.html` 分别用于判断原始拼写与文件加载顺序。`VIRUS` 和 `Virus` 属于不同类别，声音引用只有在对应类别唯一匹配时才能按大小写回退，并保留诊断。`test.ini` 仅验输入，不进入正式规则。

[逐行判定表](../reference/yr-standard-coverage.csv)按源文件和行号连接本地报告。正式扩展的 696 条赋值中，167 条默认、197 条有条件、33 条关闭、271 条依赖、28 条属外部阶段。另有 19 处继承（8 条有条件、11 条依赖）和 9 条被覆盖的主表声明。严格检查拒绝漏行和未决判定。已判定只说明适用范围，实际实现与验收层级须另查证据栏。

本机读取 2,817 条登记、126 个核对对象及 1,699 条依赖边。12 条非赋值诊断中，主规则文件含三处斜线注释和一处带前导冒号的键，扩展有四行说明，美术与声音文件另有四处异常文本。保留原行，禁止猜测缺失的等号或把说明当键。`UFO` 的未登记节、音效登记重名和空位也不能据此变成实战对象。

**个人设置边界。** [标准包使用说明](https://gitee.com/PB_LAB/yrstandard-ini/raw/6b2d0adcba5ccaba6eacec3f4b1da26f817ad5b1/README.md) 另列手动开关和自选键盘表。将局内相关的启用条件映射到包内默认设置和用户覆盖，核对数字显示、放置预览、选取优先级、超武栏门槛及提示。保留现有 `hotkeys.ini` 中的 `B` 切电与 `O` 锁定队形。可选键表里的冲突先提示，禁止覆盖用户绑定。

<a id="first-six"></a>

## 首批用六个场景校验规则解释

表中“迁移前”记录首次对照时的包行为。原始输入与有效声明分开核对，运行结果另见 [A 批实测](#a1-evidence)。

| 场景 | 迁移前与标准化配置的差异 | 必须看到的结果 |
| --- | --- | --- |
| 步兵与坦克同处铁幕 | `extenginerules.ini` 200–206 行指定有生单位无敌，力场护盾忽略有生单位。原 [供电与战略技能](../../crates/engine-client/scenarios/skirmish-pack/rules/grid.ini) 走 `IronLiving → IronFatal` | 目标按资格取得保护，期满恢复。对照力场、部署与收起，状态只继承剩余时间。检查普通伤害、死亡、经验和实际音画。保留其他武器独立的有机目标逻辑 |
| 只剩核电站 | 主表 495 行列入核电站，扩展第 14 行的 `POWER` 组只列三座基础电厂。原 [科技前置](../../crates/engine-client/scenarios/skirmish-pack/rules/requirements.ini) 把 `HasReactor` 放进 `PowerTechnology` | 有电仍可能缺建造前置。保留建造厂，移除最后一座普通电厂后验证新订单、按钮和直接指令。重建或占领后恢复。已开工订单按自身取消策略执行 |
| 奴隶矿场收起 | `PROC` 的建筑组与主表第 501 行的 `PrerequisiteProcAlternate=SMIN` 同时有效 | 收起仍能满足矿厂科技，部署不重复计入，最后一个供应者易主后撤销。不能用一次覆盖清掉所有替代前置 |
| 主动断电与全局低电 | 原先 `GAPILE` 可切换，标准主表禁用。现有[三路场景](../../crates/engine-client/tests/yr_core_equivalence/field.rs) 用它验证停产和多厂加速 | 禁切的工厂在光标、按钮与直接命令上一致拒绝。保留全局低电减速与双厂测试。另用合法设施或专用纯 INI 工厂验证手停、恢复、队列进度和供需。`TogglePowerDelay=45` 只约束 AI 检查间隔 |
| 多工程师破坏与占领 | 原 [经济与占领](../../crates/engine-client/scenarios/skirmish-pack/rules/economy.ini) 用 25% 和带限幅的 7/16。扩展 43–47 行指定两个 33% 与科技建筑例外 | 启用时最大生命 1000，329、330 直接占领，331 先扣 330。满血按 1000→670→340→10→占领验证。补非整除生命、模式关闭、原始中立科技建筑、易主和同帧竞争 |
| 磁能坦克向线圈充能 | `TTNK` 与 `SHK` 都有 `Secondary=AssaultBolt`。现有 [防御设施](../../crates/engine-client/scenarios/skirmish-pack/rules/defenses.ini) 只声明一种来源 | 先核实两种对象能否选中、接近并实际供能。用通用来源筛选和源技能绑定，检查混合来源的数量、距离、冷却、断电、易主及断链。不能仅凭 Secondary 断言已能充能 |

前置覆盖与替代项的语义见 Ares 3.0p1 `new/prerequisites.html`。手动断电资格见 `new/buildings/togglepower.html`。多工程师的等号、伤害基数和房间开关见 `restored/multiengineer.html` 与 `restored/multiengineercheckbox.html`。百分比边界用整数比值断言，非整除取整规则单列。

<a id="roster"></a>

## 逐对象核查清单

**125 项标准登记，126 项实战核查对象。** 标准化四类注册表中科技等级 1–10 的建筑 52、步兵 30、载具及舰船 41、战机 2。另计实战扩展 HIND。注册表编号变化不会自动给游戏新增可生产对象。按注册类别和原名定位，分别保留步兵 `VIRUS` 与弹头 `Virus`。

**优先复核 53 项。** 在 126 项对应的同名节里，标准化主表相对 YR 1.001 零售表有 44 项写法或值变化。扩展规则直接声明 15 项，其中 6 项与前者重叠。以下两张表只定位输入，未评估所有继承与全局作用。其余 73 项仍要复验全局规则、武器、图像、音频和附属形态。

| 主表差异分组 | 对象 | 复核内容 |
| --- | --- | --- |
| 10 项手动断电 | GAAIRC、GAPILE、GAWEAP、GAYARD、NAHAND、NAWEAP、NAYARD、YABRCK、YAWEAP、YAYARD | 均有 `TogglePower=no`。这十项是主表差异清单，完整资格须遍历所有建筑 |
| 4 项建造 | GAGAP、YAPSYT、GAPOWR、YAPOWR | 前两项的建造邻接资格，后两项的升级槽 |
| 3 项威胁 | GTGCAN、NAFLAK、NASAM | 分离自动索敌与 AI 的防御估值，AI 决策另归 M11 |
| 5 项设施与形态 | NACLON、YAGRND、NANRCT、YAREFN、SMIN | 受损粒子、辐射免疫默认值、矿场转速与自愈、收放前后的晋升 |
| 8 项步兵 | BORIS、BRUTE、CCOMAND、FLAKT、PTROOP、GGI、SPY、YENGINEER | 对海资格、普通与精英语音、自有名称、部署、创建及死亡声音 |
| 6 项飞行 | JUMPJET、SHAD、ZEP、HIND、DISK、SCHP | 删去局部加速和转向键后的默认值。另查悬停、部署及精英副武器声音 |
| 5 项武器与死亡 | APOC、CAOS、FV、MGTK、TTNK | 机会开火和爆炸、部署开火、缺省死亡武器、精英武器、充能副武器 |
| 3 项车辆声音 | BSUB、TELE、YTNK | 精英副武器与移动音效 |

| 扩展直接声明的 15 项 | 需要单独验证的联动 |
| --- | --- |
| AMCV、SMCV、PCV、SMIN、YAREFN | 同类选择、部署优先级、收放后的选择保持与矿场归组 |
| CMIN、HARV | 低框选优先级、矿车警戒与目标要求 |
| ORCA、BEAG、BFRT、NALASR | 驾驶员逃生、碾压主动性、用电依赖及受控失效。附属机 PDPLANE、BPLN、SPYP 另验 |
| DISK、SCHP、SHAD、ZEP | 越楼爬升、死亡武器与倍率、飞行速率字段和攻击移动追击。核实字段消费者后才确定作用 |

复核方法用 [原始登记表](../reference/m8-roster.csv) 的 125 个 ID 加 `HIND` 建立候选。比较同名节显式键值时去注释、忽略常规空白和大小写差别。正式审计保留声明顺序和重复项，展开 `+=`、包含与继承，按字段类型区分缺省、空值、显式关闭和资源引用。同步检查 `artmd.ini`、`soundmd.ini` 和扩展文件。每项记录源值、Atomic 绑定、预期、实测、差异原因与用例。

<a id="steps"></a>

## 七批实施顺序

沿用 [M10-1 至 M10-11 的证据](../roadmap.md#m10)。A–G 表示本次收尾的依赖顺序。M10-12 的效果随 E、F 批交付，M10-13 的触发系统在 C 批交付。这里的 `app/`、`session/`、`window/` 与 `bin/` 相对于 [engine-client/src](../../crates/engine-client/src/)，`rules/` 与 `yr-core/` 相对于[实战包](../../crates/engine-client/scenarios/skirmish-pack/)。

[A 素材与开局](#batch-a) → [B 身份](#batch-b) → [C 触发](#batch-c) → [D 交互](#batch-d) → [E 战果](#batch-e) → [F 反馈](#batch-f) → [G 联验](#batch-g)

<a id="batch-a"></a>

### A · 配置、只读素材、开局与胜负

**1.** 固定默认包的规则输入和素材来源，打通共用挂载路径并分别验证。核对正式扩展与主表的有效组合，检测同名、重复编号、无主对象、测试专用依赖和缺失素材。默认包明文、预设包编译、运行包加载三条路径均不得取得 `TestDeliverSpecial`，连同隐藏按钮、直接发令和间接授予一起检查。先跑六个场景，能用配置解决的在预设层收口。

<a id="mix"></a>

#### A 批第 1 步 · 通用只读 MIX 挂载

**当前接口。** 包作者在独立的 [assets.ini](../../crates/engine-client/scenarios/skirmish-pack/assets.ini) 中声明顺序。[用法与预算](../manual/06-visuals-audio-ui.md#mix)适用于世界动画、调色板、图标、字体、HUD 和音频。只读挂载只提供二进制表现素材。

**原版查找依据。** `ra2-decomp` 的 `src/init.cpp` 中 `Init_Bootstrap_Mixfiles` 由高到低登记扩展包，随后打开基础档案。`src/ccfile.cpp` 的只读打开优先散装文件。`src/startup.cpp`、`src/wpaudio/audio.cpp` 与 `src/cd.cpp` 分别处理语言、音频和主题。Atomic 采用作者声明的有序候选，不推断用户目录里的档案顺序。

**地图输入隔离。** [CnCNet 装配](../../crates/engine-client/src/app/cncnet/mod.rs) 与[离线转换器](../../crates/engine-client/src/bin/vera-yr/maps.rs)使用 `mount_map_assets` 打开地图依赖。[地图缓存](../../crates/engine-client/src/app/map_package/cache.rs)用 `skirmish.ini` 计算映射摘要并复核依赖。表现使用独立的 `mount_pack` 视图。仅换序表现 MIX 不改变地图输入或缓存资格。

| 设计项 | 当前约定 | 反例与验收 |
| --- | --- | --- |
| 包级声明 | 以独立的 `assets.ini` 表示有序挂载列表。每个来源只有逻辑名、根目录类别、相对档案名、必需或可选。没有清单的包不附加档案 | 不允许绝对路径、越界、重复来源名及符号链接逃逸。禁止遍历游戏目录后按文件名猜覆盖顺序 |
| 可用目录 | 只引用包内 `assets/` 或启动器已确定的安装素材根。档案本身从指定目录直接打开，不能由前一份挂载暗中替换 | 同名 MIX 在两个根各一份，按所声明的根读取。不执行档案内程序，不解释其中的旧 INI |
| 一般请求 | 先尊重控件或音频显式指定的本地输入。通用查找依次为包内散装、清单列出的 MIX、现有安装来源。列表首个命中者优先 | 同名资源分别放三层，交换两档案的顺序、移去上层再验证命中来源和实际像素或音频样本 |
| 显式指定 | 复用 HUD 的 `Archive=` 有序候选。指定来源时只查其声明范围。语言图标、语音与主题的内层查找复用同一档案缓存 | 指定列表外的同名资源不应擅自补位。检查名称大小写、空列表、嵌套缺项和档案别名冲突 |
| 失败与诊断 | 区分未命中、不可读、损坏和越界。可选来源失效应告警并按声明顺序继续。必需来源失效要给出可定位错误。无头核心不因表现包缺失而停摆 | 诊断列出逻辑名、声明位置、来源和回退结果。缺失图不让按钮失效。不能把损坏的必需项记成正常命中 |

**代码职责。** `engine-assets` 保留 `ArchiveSource`、`DirectorySource`、`MixArchive` 和 `SharedBytes` 的校验、解码与共享存储。`engine-client` 负责原生清单、加载范围、来源排序、缓存、诊断及生命周期。抽取 [HUD](../../crates/engine-client/src/window/hud/assets.rs) 的有序候选查找。[音频库](../../crates/engine-client/src/session/audio_bank.rs)和[素材来源](../../crates/engine-client/src/app/retail/mod.rs) 复用来源与档案打开逻辑。地图转换、包检查、实战启动和 F9 复验共用已有入口各自的权限，不给仿真增加资源依赖。

**音频成对读取。** `audio.idx` 与 `audio.bag` 必须来自同一个实际目录或同一层同一个档案。对聚合来源分别查两次可能拼出错误的组合。针对每个来源先验证成对完整，再进入现有解码。高优先级档案只有索引、下一档只有数据时，两者不能相拼。再放一套完整低优先级档案，应播放该套预期样本。普通 WAV 仍可单独覆盖。

**缓存与重载。** 以一次成功装配为界，档案按根、规范化名称和嵌套路径复用，同名资源的命中缓存要区别候选范围。每次读取继续执行调用方字节上限。限制挂载数量、嵌套深度、累计索引与常驻字节。重载先准备完整候选，成功后统一替换世界画面、HUD、字体与音频来源。失败保留上一套，重载或换包后过期的未命中记录不得复用。热绘制与混音回调不做文件 I/O。

<a id="a1-evidence"></a>

#### A 批实测与未验边界

以下为本地 Debug 测试，使用同一份 `skirmish-pack`。生产包、场景试验和额外规则覆盖有独立的输入清单。自动化不把测试单位、测试技能或控制台注册进默认规则。

| 范围 | 已有证据 | 边界 |
| --- | --- | --- |
| 场景与规则 | [独立录制](../../crates/engine-client/tests/yr_core_equivalence/scenario.rs)从明文、独立挂载预设库和直接加载规则包各录制并复验 40 帧。三方 11 个实体，三份录像逐字节一致。另有[实战经济与生产](../../crates/engine-client/tests/yr_core_equivalence.rs)的逐帧对照 | 专题覆盖层仅参加指定测试。无头场景不证明画面 |
| 保护与变形 | [实战回归](../../crates/engine-client/tests/yr_core_equivalence/standard.rs)验证步兵和坦克获得 750 帧铁幕。部署剩 745 帧，收起剩 734 帧，保护没有延期。原有机目标致死分支只保留在超时空迁移。力场排除有生目标 | [状态测试](../../crates/engine-sim/tests/status_and_events/status.rs)另验周期与原期限。[保护效果](#batch-f)另有光照与状态到期回归，设备听感待真人复测 |
| 前置与供电 | [三路规则](../../crates/engine-client/tests/yr_core_equivalence/standard.rs)验证核电站单独供电 2,000 仍不能解锁兵营。三种基础电厂分别经历落位、被夺、收回及出售。资格随实际控制权改变。`YAREFN` 收放成 `SMIN` 期间保留 `PROC` 资格 | 矿场在最后来源被移除时撤销资格。此例没有验证矿场易主 |
| 手动开关 | [服务与选择](../../crates/engine-client/src/app/skirmish/pack/skirmish_pack_tests/switch.rs)检查默认禁切、合法切换和手停恢复。可选的[工厂开关](../../crates/engine-client/scenarios/skirmish-pack/testing/switchable-factories.ini)显式授予 `YRPowerSwitch` | 全局低电与多厂加速仍走 [YRLowPower](../../crates/engine-client/scenarios/skirmish-pack/yr-core/power.ini)。断电标记随技能资格配置 |
| 多工程师 | [房间测试](../../crates/engine-client/tests/yr_core_equivalence/room.rs)验证受击前 33% 边界、非整除、保留至少 1 HP、关闭开关、原始中立例外、同帧连续处理和 1,000→670→340→10→占领 | `src/infantry.cpp` 2257 行给出基础调用，正式扩展 43–47 行决定有效比例 |
| 磁暴支援 | `src/foot.cpp` 693 行与 `src/bullet.cpp` 927 行限制有效来源。[混编对照](../../crates/engine-client/tests/yr_core_equivalence/standard.rs)中一辆 `TTNK` 加一名 `SHK` 只有一份贡献。再加入和移除一名步兵，计数为 2、1 | 不按武器名或单位注册名追加例外 |
| 素材 | [合成及真实档案](../../crates/engine-client/src/app/retail/mount_tests.rs)验证按序覆盖、缓存、受限查找与失败保留。[成对音频](../../crates/engine-client/src/session/audio_bank.rs)拒绝拼接跨档案索引和数据。附加档案可读到 `animts.pal`、`digits.shp` 和 `FLHAEANIM.SHP`。未安装可选扩展时能回退读取基础资源 | 实际读到 768 字节调色板、5×9 的 36 帧与 1025×1025 的 2 帧。解码不等于局内已经播放 |
| 隔离 | 使用相同地图和输入，分别以无附加档案、两份含同名干扰项的档案及其相反顺序验证预转换、首次转换和缓存命中。比较[场景与地图依赖](../../crates/engine-client/src/app/map_package/cache/tests.rs)、完整录像摘要和 64 帧哈希 | 只对测试覆盖的输入成立。真实对局与耗时仍按[素材验收](#asset-checks)补证 |

六组对照与逐行登记分开验收。两种模式的开局、胜负和授权见[实战回归](#modes)。真人与双平台规模验证单列。

<a id="modes"></a>

#### A 批第 2–3 步 · 两种模式的开局与胜负

**2. 开局。** `mpmodesmd.ini`、`mpbattlemd.ini`、`mpfreeforallmd.ini` 与 `mpteammd.ini` 分开规定模式。两种已接入模式共用标准地图资格。`TeamGame` 带有必须组队及锁定同盟的额外限制，不能冒充 `Battle`。仅在离线转换边界提取地图的模式元数据，原生场景与缓存保留资格。固定组队另随 M13 评估。

- `ra2-decomp` 的 `src/session.cpp`、`src/skirmish.cpp` 与 `src/rules.cpp` 区分房间选择、模式约束和默认值。主表 `[MultiplayerDialogSettings]` 给出 10,000 资金、10 份部队预算、10 级科技、开启基地、工具箱、短局和重新收起。模式对同盟资格的要求优先。参考单机入口固定关闭动态战争迷雾并允许断桥，启动器扩展选项需单独校验。
- `src/multiplayer.cpp` 的起始部队筛选和预算分配、`src/techtype.cpp` 的开局资格与 `src/scenario.cpp` 的 `Scan_Place_Object` 对应[编组](../../crates/engine-client/src/app/cncnet/pack/forces.rs)、[开局落位](../../crates/engine-client/src/app/session/pack/opening.rs)及[房间设置](../../crates/engine-client/src/app/session/pack/settings.rs)。合格产品按类型去重计算平均价，乘 `UnitCount`。各国在本国合格范围内抽选。允许最后一件用超余额，无法花出的正余额转入初始资金。只在开局生成普通命令，复验沿用录制输入。
- `src/display.cpp` 和 `src/builtype.cpp` 区分己方有效基地与可供盟友依附的建筑。`BuildOffAlly` 开启时实战包只给三方建造厂授予盟友资格。落位预览与提交共用[提供者筛选](../manual/02-entities-and-world.md#落位范围与可见性)。

**3. 胜负。** 对应 `src/house.cpp` 的失败检查、`MPlayer_Defeated`、`Blowup_All` 和同盟检查。参见[实战规则](../../crates/engine-client/scenarios/skirmish-pack/rules/common.ini)、[三路胜负回归](../../crates/engine-client/tests/yr_core_equivalence/room/outcomes.rs)与[开局回归](../../crates/engine-client/src/app/session/pack/opening_tests.rs)。

| 局面 | 自动化检查 |
| --- | --- |
| 最后一座基地收起、展开或易主 | 帧末才检查失去的资格。基地车计入基地。已落位电厂可续局，待放蓝图不计。被占领的建造厂归新主人 |
| 最后一座有效建筑被毁 | 有基地的短局按 `BaseAsset` 判败。长局和无基地局只看 `MatchAsset`。战败方的存活资产与蓝图由标签集合清理。300 辆坦克的回归还核对对手不受影响 |
| 剩余两名盟友、同帧全灭、中立方 | 只统计仍在对局的同盟。失败次帧只剩一组时整组获胜。全灭不产生胜者，中立标记不选出赢家，终态不反转 |
| 同盟变更 | 标准局不允许合并最后两个对立同盟。自由交战在开局和仿真两处拒绝绕过。先预览再解盟时，提交必须重验 |

战败清理使用当前持有者和显式标签。未由该回归证明的临时控制归属、特殊附属对象和对局收尾反馈继续在 D、E、F 批核对。

<a id="batch-b"></a>

### B · 身份、视野与可知信息

**4.** 在现有可见性查询上分别表示位置、可识别身份、可见外观、可索敌、可追踪。按观察方生成一次授权结果，显式区分当前可见、记忆和未知。锁定己方、同盟、未识破敌方、已识破敌方和观察者各能看到什么。

**5.** 接通间谍伪装、幻影拟态和具有识破资格的单位。核实侦测范围、受电要求、开火短暂显形和再伪装。`MGTK` 普通与精英主武器分别核对伤害 100/150、射程 7/9、间隔 70/80、伪装闪现参数 15/5。不得用同一数值替代心灵探测、反隐和识破三种范围。

**6.** 观察者只从授权结果构建画面、光标、拾取、编队标识、声音、雷达、战术告警与触发上下文。做双世界测试，仅改变看不见的敌人，要求指定玩家的输出与可下命令相同。进雾不等于死亡，失去一个侦测者不等于失去所有识别。核对槽位复用、变形、装卸、易主和断电。

<a id="identity-evidence"></a>

#### B 批本地证据

| 链路 | 可验证结果 | 仍需分开验证 |
|---|---|---|
| 外观与权限 | [纯 INI 身份回归](../../crates/engine-sim/tests/identity.rs)区分当时外观、真实归属、手动授权和自动索敌。复制后销毁原对象并复用槽位，快照不跟随。未识破时不能用选目标条件反查真实标签。[观察投影](../../crates/engine-client/src/session/snapshot/tests_identity.rs)检查同色替身及不应外泄的数据 | 玩家获得位置不等于知道身份或确认死亡。[跨帧识别](#watch-evidence)复用同一授权结果 |
| 探测与归还 | [三路实战](../reference/skirmish-pack-yr-parity.md#identity)验证换装、幻影开火、个人识破及供电。`src/building.cpp` 与 `src/foot.cpp` 两条传感路径都按中心格计算。2×2 探测站的 15 格半径内第 14 格命中、边界第 15 格排除。控制者死亡或设施失电后换回原主制服。[临时归属](../../crates/engine-sim/tests/g1_owner_links.rs)还验证战死、效果移除和主动释放都归还一次并退还预付费 | 心灵探测行动意图与普通视野、发现潜艇、识破伪装分别处理 |
| 进入建筑 | `src/infantry.cpp` 629–638、710–797、1528–1554 行在进入后处理占领、修复与回收。`Context=yes` 只表示可用鼠标选择，`Approach=Enter` 从可达邻格进入实际占地后才提交。[四面进入与取消](../../crates/engine-sim/tests/cast_entry.rs)验证中途停止或失去宿主时不消耗，普通邻格技能不进门。[油井](../../crates/engine-client/tests/skirmish_oil.rs)和[三路对照](../../crates/engine-client/tests/yr_core_equivalence.rs)逐帧检查门外无奖励及进门后交接 | 标准操作是左键下令，右键取消。见 `src/display.cpp` 的左键释放调用。`--right-click-orders` 是 Atomic 可选布局。实机观感待验 |

**A、B 批联合自动化。** 本地 `test.ps1 -Tier ci,gpu,retail -IncludeFont` 返回 0。61 项 GPU、84 项零售测试通过。无头复验实战包 10 帧末值 `2c3faeb166057c67`，移动与战斗两条原场景 500 帧末值分别为 `4f569db827af42ef`、`1cc22281f0f3d31f`。可选扩展档案不存在时按配置跳过，真实档案命中与合成回退分开验收。以上属于本机自动化，未执行远端规模和真人手测。

<a id="batch-c"></a>

### C · L3 通用触发系统

**7.** 复用 `EventDef`、条件、计数、效果、计时器和技能请求。按世界、House、实体代际、观察方与目标组合记录进度。补齐表面进出、观察变化、跨帧等待上下文、动作结果关联前，各自先给出纯 INI 无法表达的反例。底层候选的复用与开销另见[L3 设计与四步检视](../reference/triggers-and-ai.md#primitives)。

**8.** 首个闭环用桥头预警。敌人先在桥下经过，后在桥上被识别。第 100 帧起连续可识别，到第 144 帧末满 45 帧。第 145 帧复核后请求增援。断电、被遮蔽、目标失效、工厂堵塞与其他订单先完成都不能误领。所关联产物实际放行后，本方仅领一次。

**9.** 依次验证断电持续、经济阈值跨越、区域占领、护送途中失败、多人同帧达标、停用重启与任务胜负。瞬时事件保序，持续条件每帧末只对受影响键采样。继承同桶前态、广度优先派生与整桶预算。按地图块、依赖变化和到期帧调度，拒绝遍历全部玩家、对象和规则的乘积。

**10.** 原生 INI 将常见的首次发现、占点、守住、计次和延期封装为预设。每个动作能追溯受理、提交、放行、取消与失败。地图强制任务无需电脑控制器就能执行。M11 的 AI 只消费获准事实并提出意图，M14 才做传统地图语言的通用离线翻译。

<a id="watch-evidence"></a>

#### C 批触发回归

- [作者入口](../manual/04-combat-and-status.md#watch)直接链接当前可编译的 INI。四个事件预设不向普通遭遇战注册全局增援。原版地图触发和扩展语法继续走 [M14 离线迁移](../reference/triggers-and-ai.md#map-import)。
- [条件与授权](../../crates/engine-sim/tests/watch.rs)覆盖区域进入、传送端点、变形、蓝图、断电与恢复、资金迟滞、护送最后一人失去、观察者看到伪装与真实身份的差别。撤出对象和雾中战死均不得发出击毁回执。预算不足时，不将缺少的观察当成连续达标。
- [操作关联](../../crates/engine-sim/tests/watch_receipts.rs)检查付费、未受理重试、首次提交、取消退款、放行、同名竞争、易主和代际复用。开发追踪与表现采集同时启用后，16 帧状态哈希仍逐帧相同。
- [实战桥头](../../crates/engine-client/tests/yr_core_equivalence/watch.rs)使用独立[测试覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/bridge-watch.ini)。核对同格桥上桥下、识别起点、最后采样和执行前失效、满线与受阻出口。真实进度属于触发器与订单，显示提示不代替放行证据。
- 本地定向通过 17 个触发行为用例、13 个操作回执用例和 1 个预算耗尽用例。桥头 5 个场景（G 批补至 6 个）均从明文、挂载预设包和直接加载运行包独立运行。`yr-core/events.ini` 来自正式库，桥头规则仅由测试覆盖层安装。C 批另跑 `ci` 通过，10 帧启动验证与两条 500 帧回放分别复验到 `2c3faeb166057c67`、`4f569db827af42ef`、`1cc22281f0f3d31f`。

<a id="batch-d"></a>

### D · 单位、设施和经济联动

**11.** 复验多功能步兵车模式 8 和 10。乘员上车要改变有效技能、炮塔和目标资格。下车、换人、失去控制端、被吊运或宿主被毁均清理关联。核对心控上限、抹除中断、射击原键冷却和经验归属。

**12.** 检查持续牵引、冻结、寄生清理与维修入坪。`GADEPT`、`NADEPT`、`CAOUTP` 共用预约、行驶、服务、扣费和驶离。逐项验证断路、无钱、满血、出口受堵、取消、易主与建筑损失。陆地、桥上、桥下和水面按实际支承面结算。

**13.** 串联被盗科技、秘密实验室授权、工业折扣、回收、克隆、超级武器和生产接管。保留实际开工时锁价、已付金额仅返一次、独立充能只重置被渗透者等既定约束。区分建筑排队、单位耗电、脱离心控、自动部署、警戒、装卸与科技建筑回归中立。核对工具箱水陆候选、免费基地车的其他先决条件和 1499、1500、1501 三个余额值。

#### D 持续作用的四步检视

1. 现有计数器、状态及事件可表示冻结、累计和解除。单独把射击冷却改为 1 帧会重复支付、暴露和开火，换人后还可能重新索敌。挂在受体上的周期事件也无法验证同一次攻击的射手、根载体与当时的目标代际。
2. 持续期间的射程和筛选仍引用 `SearchArea`。强度、时限、免疫、清理和奖励仍由原生效果、条件与预设负责。没有新的武器分类，也不从炮塔图名推断模式。
3. 持续维修束、协作解构与牵引都需要在原动作中重复验证同一目标。多个来源共享同一执行键时，当前贡献者与首个仍有效的来源须区分。前者决定当次效果，后者使协作结算可以只归属一人。
4. 最小缺口是保持一次已提交操作的关系直到中断。复用 `OperationStore`、现有施法调度和武器校验，按需索引同一目标的持续者。索引从操作记录重建，无第二份冷却、付款或战果。验收覆盖普通武器不受影响、改令、换乘、失效、协作交接及同槽换代。`src/temporal.cpp`、`src/techno.cpp` 与 `src/unit.cpp` 是对应的行为核对入口。

#### D 操控与着陆来源的四步检视

1. `MoveSpeed(0)`、`AttackSpeed(0)` 和 `BuildSpeed(0)` 可以暂停相应时钟，不能拒绝收起、卸载或覆盖外力航线的玩家指令。修改实体所属方会改变盟友关系、供电和可见性。只隐藏按钮也挡不住回放中的命令。
2. `BlockOrders` 只管状态生效期间的新操控请求。现有修饰器仍负责原有工作的速度，脚本和既有技能效果仍可提交强制运动。目的地由 `Eff_SearchCells` 筛选，`Eff_MoveTo(Target,TargetCell)` 复用已有坐标解析、移动预检和实际占位。
3. 时间暂停、外力牵引及失控状态都可临时阻止改令。强制航路、护送与投送都可能在抵达时需要指令来源和落点所在的支承面。
4. 只为现有状态补一位命令权限。外部飞行指令的发布者归属既有向量体并保留至降落，复用代际句柄及现有向量通知。不得借用弹体发射上下文或把地形下层当作落点。原版核对入口为 `src/techno.cpp` 的 `ImbueLocomotor`、`ReleaseLocomotor` 和 `src/jumpjet.cpp` 的 `Process_Crashing`。

**直接复用与组合回归。** 对照 [空援配置](../../crates/engine-client/scenarios/skirmish-pack/rules/support.ini)，美国专属伞降已声明 8 名 GI，科技机场对应三阵营 6 名 GI、9 名 E2、6 名 INIT。标准化表的 E1 经注册映射后与 GI 对应。继续验证 5 帧投放间隔、投放完毕、失效与返还、预警及 EVA。重名节或别名不得让一支队伍被发放两次。

#### D 受阻出口与空位通知的四步检视

1. 现有容器出口可以在附近没有合法格时保留乘员，附着解除共用同一落格事务，却会把宿主上的治疗、解除限制及清理事件一起回滚。预查 `CellQuery` 也无法预测同桶实际占位、完整足迹与表面仲裁后的剩余候选。
2. 沿用现有 `Blocked=Stay` 和 `CellPlacement` 搜索，不新增找格器。普通出口仍以整桶拒绝为缺省。`PlacementNoLegalCell` 诊断不能直接作为规则信号。
3. 延迟卸下挂载、抛弃无处脱离的附着物、等待工位腾空都需要区分受阻与无效操作。落位失败后返还援军、掉落材料改入背包或召唤稍后重试可共用失败通知。
4. `Eff_DetachEntity` 的可选受阻参数与 `Eff_ExitContainer` 在同一预检分支处理。无合法落点时保留关系，由已提交效果决定后续重试或清理。无效代际、关系错误、工作预算不足仍拒绝。`CellPlacement.NoCellSignal` 绑定现有全局自定义信号。只有检查完所有合法候选仍无空格才按落位方投递，复用派生预算。同帧两次失败不合并。超出生上限、失效地段与搜索耗尽均不触发。

#### D 警戒后恢复工作的四步检视

1. `OnOrderAccepted` 只能看到指令受理，`Cond_NavigationIdle` 也会命中玩家刻意下达的停止。二者无法证明警戒已到岗、武器已完成索敌且没有合法目标。重做一套范围搜敌会产生两个资格判断和两笔搜索开销。
2. 现有 `RouteCycle.AutoStart` 负责出生自动工作。恢复工作是另一个启动条件，不引入矿车行为类别或第二份工作状态。
3. 地格采集、实体供货、按绑定宿主回交的派遣路线都可以在警戒解除后恢复。是否挂载武器仍由技能配置决定。
4. `RouteCycle.ResumeOnIdleGuard` 复用现有有效警戒目标、已到岗检查和武器观察结果，无武器者到岗即可恢复。武器预算耗尽不等同于没有目标。显式停止、其他指令和已有追击不受影响。`src/foot.cpp` 的 `Do_MISSION_GUARD_AREA` 给出默认回到工作任务的依据，标准化 `extenginerules.ini` 的 `Harvester.CanGuardArea.RequireTarget` 要求在有射击目标时保留警戒。

#### D 按拥有数量结算的四步检视

1. 用出生、死亡和易主事件可以绑定一般用电。静默移除、容器损失及变形替换并不都触发死亡，周期点名也无法在最后一个成员离开后撤销费用。
2. 复用现有 House 的有效标签计数和帧末通知，供需单位数、方向和上限都留在预设和计数器中。无须引入逐单位电力组件。
3. 移动发电、成员维护费和增减人口容量都只依赖每个玩家的实际持有人数净变化。未订阅时不产生待办。
4. 将最后一名持有者离开的订阅推广为 `OnHouseTagChanged(标签,Lost|Any)`。仍由同一帧末屏障按首次变更顺序交付，`TagDelta()` 是相对上次有效交付的净变化。补回、预算延期和首尾相等不重复结算。标准表开启 `UnitPowerDrain`，默认包不为未声明电力的单位增设耗电。用测试覆盖层核验。
#### D 自动攻击关系的四步检视

1. 静态的目标筛选可以限制一把武器，不能让所有采用默认敌我关系的武器在状态期间统一反转关系。临时易主会改变观察权限、费用及战果。
2. 替换旧的扩大选敌布尔值。状态改变隐含关系，显式筛选仍有自己的关系约束，拒绝新指令仍由 `BlockOrders` 负责。
3. 无差别攻击、同盟反目、短期训练对抗均可复用。若同时有多个有效状态，只许同盟比无差别更严格，与注册顺序无关。
4. 同一个关系计算用于自动搜索与发射复验。标准表 `extenginerules.ini` 的 `BerzerkTargeting=team` 对应己方和盟军；`src/foot.cpp` 两个 `Active_Click_With` 入口确认狂乱时不可改令。清除效果后恢复原关系，不更改玩家身份。
#### D 刚改变归属时自动获取的四步检视

1. 暂时移除可攻击标签会阻止所有人开火，包括第三方和玩家指定的强攻。按单位各自启动状态无法判断观察者与原所属方的联盟关系。
2. 临时接管已有原所属方和生效帧，变形时沿用原关联。只增加 `Diplomacy.AutoTargetLeaseDelay`，用既有关系与帧差判定，缺省 0。没有另一个倒计时或历史所属方列表。
3. 临时接管、租借和剧情倒戈可共享原同盟停止自动选敌的短暂窗口。普通永久占领不创建临时关系。
4. `extenginerules.ini:87` 的 15 帧仅作用于自动索敌与提交复验。伪装未识别时仍只查观察方可见的身份，获准识别之后才能应用真实关系。解除接管后立即回到正常选敌。

#### D 瞄准轴首次挂载的四步检视

1. 建筑贴图可以独立调朝向，但无法改变第一次转动到目标所需帧数。每帧事件改角会干扰跟踪、锁定和装填。
2. `Aim.InitialFacing` 是 `Aim` 挂载时的初值，计量同转速，每圈 256 等分，缺省 0。复用现有转轴、代际和朝向哈希，无第二个时钟或持久字段。
3. 固定炮位、车辆副炮、侦察转台都可声明初始角。炮座回正仍服从宿主的朝向和 `Aim.ReturnRate`。默认实战包在固定炮位预设统一声明屏幕正北，不改车辆和飞机。
4. 依据是标准扩展第 169、171 行以及原版 `src/builtype.cpp:219`、`src/building.cpp:4279,4439–4441`。标准北向沿两根地图轴的负向投影，Atomic 取 160/256 圈。六种实战炮位在三种编译路径检查首帧，额外切换角度验证首次出手。

#### D 自动搜索、追踪与行进命令的四步检视

1. 事件能改阵营或技能启用条件，无法仅取消空闲搜索并保留主动点名、已提交连发和射击口。把警戒改成强攻还会丢失后续行进路点。
2. `Targeting.Acquire` 管开始搜索的时机，`Targeting.TrackBody` 指定复用底盘转向的挂载，`AttackMove.Pursue` 决定接触离开射界后是否暂离原航线。既有 `AutoTargetExemptTag` 同时支持所见实体或所属玩家。无武装建筑、空碉堡、驻军和中立资格由规则与进出事件描述。
3. 机动火炮、护航机群与巡防单位共用原有技能、目标关系、姿态及通行预算。对无武器队员仍下达行进，未确认的伪装只使用外观身份的默认标签。
4. 地面继续使用原移动订单。受控飞行沿用航点并在本段记录攻击移动和临时接触，失效后继续行进。初次自动搜索用 `Diplomacy.InitialScanSpread`、代际句柄和到期索引分散在 0 到设定帧之间，强攻与点名不延迟。到期前的状态和飞行接触纳入哈希。可对照 `src/techno.cpp:1888–1895,6988–7004,7192–7262`、`src/foot.cpp:4092–4154`、`src/unit.cpp:638–646` 和 `extenginerules.ini:85,123–141,178`。保留可观察的筛选与转向，不复制老程序随机抖动。

#### D 交货重搜及暂失泊位的四步检视

1. 通用事件无法区分部分交货、等待与最后一批实际交完，也不能原子申请一个刚空出来的泊位。
2. `RouteCycle.RescanAfterUnload` 复用已有路线任务的搜索中心和排除格。搜矿范围与空载返航分为 `SearchRadius`、`ReturnEmpty`，近距续采另用 `ContinueRadius`。`Service.RetryDelay` 是空中失位后的重试间隔，区别于停靠服务周期。
3. 地格采集、实体供货和从属工人可复用前一组。补给、维修和护航服务共用后一组。
4. 路线不新增采矿专用状态。泊位用原有预约和代际到期索引，优先找己方空位，已生产与在造不得争抢同一位置。标准表 83、143–146、427–429 覆盖 `src/unit.cpp:2688–2695,2787–2806,2847–2854`、`src/foot.cpp:3307–3322`、`src/aircraft.cpp:1416–1451,2274,2515,3123` 的默认选择。现行确定性格距与原版搜矿枚举顺序未承诺逐格相同。

#### 第 11–13 步 · 命令、载位和设施实测

| 范围 | 依据及采用的行为 | 复验落点 |
| --- | --- | --- |
| 乘员换装 | 按标准包的模式 8 和 10 分别核对以宿主为中心的脉冲和持续抹除。载位提供技能，不复制一份乘员冷却。失去关联即撤回能力 | `yr_core_equivalence/gunners.rs`，含两个宿主、换座和原键冷却 |
| 施法、着陆、维修 | 牵引要求合法命令，降落按真实支承面和占用处理，维修按实付结算。`src/techno.cpp`、`src/foot.cpp` 和 `src/building.cpp` 只提供动作依据，服务规则归预设 | `yr_core_equivalence/repairs/`、`field/`，含可落步兵格、硬障碍、出口、维修资格和改属。`medical_pulses_read_live_alliances_and_each_staffed_provider_once` 验证实际联盟和多个在岗提供者 |
| 被控基地车 | 标准扩展 75 明确准许展开，优先于 `src/techno.cpp:4597`、`src/building.cpp:2474–2515` 的限制。租约移到实际新对象，控制解除前禁止折返。87 的 15 帧宽限针对原盟军，不随变形重启 | `all_yards_keep_the_lease_on_deploy_and_require_release_before_repack`、`lease_grace_is_for_former_allies_and_does_not_restart_at_deployment` |
| 电力及授权 | 扩展 59 按实有标签数量核算。`OnHouseTagChanged` 取代只处理最后一个来源消失的事件，`TagDelta()` 读取带符号变化。由原生事件驱动 `YRMobilePower`，没有耗电对象时不额外扫表 | 包内 `testing/mobile-power.ini`，`mobile_grid_changes_follow_counts_not_spawn_or_death_assumptions` 覆盖增删、转移及变形。工业、渗透、克隆和实验室继续走 `yr_core_equivalence` 的实际队列 |
| 连发与获取 | 扩展 63、85、123–125。中断后发次重算，已产生的短间隔仍按原键计时。对比 Phobos `New-or-Enhanced-Logics.md` 的重计数说明，未引入额外历史下限。无独立炮塔的对象按配置跟随已确认的目标。首次自动扫描分散到 15 帧，直接命令不等扫描 | `b4_cooldown_retry`、`field/acquisition.rs`。`AttackMove` 可为合法目标停步、追击、再恢复剩余路径。扩展 139 使无威胁建筑免于自动选敌，明确点攻仍可命中 |
| 部署、上船与警戒 | 扩展 79 对应 AI 决策（Phobos `Fixed-or-Improved-Logics.md` 的 `InfantryAutoDeploy`），`src/infantry.cpp:3329,3679` 无玩家受敌即强制变形要求。玩家保留手动部署。127–129 允许有对应资格的步兵在水中上下船 | `field/engagement.rs` 同时验玩家手动和 `testing/auto-deploy.ini` 可选策略，自动决策归 M11。海豹与谭雅逐船验证，陆地乘员在外海继续留舱。`m10_3_c3_hostfire` 和 `skirmish_pack_crush` 保留原断言 |
| 速度与重搜 | 扩展 83、89–93。交货完成才决定是否重搜；卧倒可爬和不可爬档分别取 0.8、1.5，受损档取 0.8，叠加军衔。满载、空载、矿源耗尽和暂失泊位区分处理 | 采集、泊位及 `drive_ship_and_prone_rates_follow_committed_health_and_stack_with_rank` 回归。`supply.rs` 保留余额 1499、1500、1501 及岸边候选 |
| 空中运动与服务 | 扩展 95–101、143–145、163–165、182。前探五格，按 `Roof.Levels` 和实际净空调整。飞碟按覆盖忽略建筑，空位重试每 4 帧、不附加等待伤害。伞兵每 5 帧放行 | `vertical_lift_reads_five_cells_ahead_and_can_ignore_roofs_on_all_three_paths`、`service_retry` 及 `support/airdrop.rs`，分别检查改属、竞争与盟军 6、美国 8、苏军 9、尤里 6 人和机组离场 |
| 初始朝向 | 扩展 169、171 的固定屏幕正北映射为 `Aim.InitialFacing=160`（一周 256）。只初始化瞄准轴，地基不转动 | `emplacements_mount_facing_screen_north_without_rotating_their_foundation` 逐项检查 NALASR、NASAM、GTGCAN、NAFLAK、YAREFN、YAGGUN；另测保持和归正为零 |

测试文件未写路径前缀时，实战集成用例位于 [engine-client/tests/yr_core_equivalence](../../crates/engine-client/tests/yr_core_equivalence)，仿真边界位于 [engine-sim/tests](../../crates/engine-sim/tests)。扩展行号指 `extenginerules.ini`。

<a id="batch-e"></a>

### E · 武器与有战果的效果

**14.** 追踪每项效果从发射、飞行到命中和死亡的真实来源。核对磁能支援、机会开火、伪装短暂暴露、部署时保护继承、死亡武器及倍率。复核装甲、桥头维修建筑、相邻围墙、超时空单位、伊文炸弹和狂暴目标。分别测强攻、地空目标、连续开火、目标失效和同帧死亡，防止状态或死亡效果重复结算。

**逐发发射点。** [潜射导弹](../../crates/engine-client/scenarios/skirmish-pack/rules/naval/missiles.ini) 的发次列表与[弹体发射](../../crates/engine-sim/src/combat/projectile.rs)共用。挂载、升起与离架全程按当发局部坐标转换，普通与精英未另声明时取同一偏移。参数和实测见下表。

**独立的发射时钟。** 按 V3、无畏、雷鸣分别验证静置、转向、点火、升起、离架、补弹、拦截及平台失效。`CMISL` 的 `Missile.Custom=false` 关闭自定义导引，起飞动画间隔 24 与尾迹间隔 3 仍要分别核对。雷鸣潜艇保留每枚实际离架后才开始 80 帧补弹的既定行为。逐帧记录相对宿主位置、朝向、碰撞、弹数和音画，禁止仅移动渲染原点。

**15.** 核对毒云、火流、轨道效果与碎片。确有伤害的接触或区域由仿真结合通用运动、筛选与弹头提交。烟雾、火花、命中画面、纯视觉碎片由表现池处理。无画面、正常画面和耗尽特效预算三种条件下，命中次数、生命、经验与逐帧哈希必须一致。


#### E 持续接触效果的四步检视

1. 死亡来源、延时生成、周期脉冲、受击筛选和结算可由现有事件与效果组合。可见粒子有独立的显示预算，无法为同格伤害或持续时间作证。单个固定格场也不能表示分头漂移、独立终止的多个来源。
2. 复用非排他实体、向量速度、定点推进、寿命到期和既有区域遍历。漂移只描述水平速度扰动，寿命上限只规定区间，同格检查只描述区域几何。原版参数、弹头、受害资格和末段表现保留在 INI。空中对象在周期脉冲时没有碰撞点，不能凭发射时的目标格选桥层。新增区域来源只把当前查询中心投影至其下方最近有效支承面，复用降落支承查询和原有连续地形遍历，适用于漂浮危害、空中探测、定点补给。
3. 漂移可用于气团、缓移场和浮标。格距区域可用于同格接触、方格占领和单格设施维修。寿命范围可用于信号标记、散布弹与短期光源。
4. 复用向量体的已提交速度、年龄及代际句柄派生确定性采样，不消耗共享随机序列。客户端仅按可见位置绘制。依据为 `src/infantry.cpp:300–337,378–386`、`src/anim.cpp:825,1044–1049`、`src/particle.cpp:117–123,210–277,494–522,575–585`、`src/partsys.cpp:267–294`、标准表 `rulesmd.ini:26438–26451,26468–26481,27223–27231` 与 `artmd.ini:15545–15550`。分派到气体行为后实际走贴地运动。按 15 TPS 归一化隔帧位移，保留同一时间内的漂移尺度。

#### E 多次抽取与初速离散的四步检视

1. 现有死亡事件、权重表、离体发射、命中表面和伤害链可以处理一次随机发射。重复写同一个效果会在同一前态取到相同结果。落点散布不能表达初速度变化，固定延时也推不出与高地或桥面的首次碰撞。
2. 对权重抽取声明包含两端的取样次数区间，在原有效果预算内有放回取样。初速以 `LaunchVelocity` 为中心按轴声明扰动上限，仅对发射时的自由向量生效。无新增随机状态、物理循环或碎片专属事件。
3. 多抽适用于掉落、随机增援和多段法术。初速扰动适用于散射弹、弹跳载荷和抛洒物。选项、次数、实际伤害与纯装饰的区分均留给 INI。
4. 同一抽取内按序号派生稳定样本，写集仍在同一桶内接受预算和引用检查。依据为 `src/techno.cpp:5027–5056`、`src/anim.cpp:246–255,619–643,700–720`、`src/bounce.cpp:142–186`、`src/vanim.cpp:286–297,353–374`、标准 `rulesmd.ini` 的 `MetallicDebris` 与各对象 `DebrisTypes`、`DebrisAnims`、`artmd.ini:15073–15515`。取样范围显式写出，拒绝旧程序的负数模数和零进展抽取循环。

**位置选择器。** 1. 占地中心已经由空间索引维护，碰撞面已经由向量扫掠提交。实体的锚点和空中层都不能表示这两个位置。2. 复用 `FootprintCenter` 作为 `Eff_EmitAt` 的发射点，复用 `TargetCell` 作为 `Cond_OnLand` 的地形输入。3. 同样适用于多格建筑发射、火山抛洒和基地烟花，地形判定可控制水花、布雷和上岸。4. 不保存第二份位置，落点优先读取真实的接触面，缺失落点时不成立。零弹性的木片缺少 `ExpireAnim`，轮胎未声明伤害，均保留在表现侧。普通金属碎片在水面不造成爆炸伤害。

#### E 有端点的直线查询

1. 现有 `SearchArea` 的直线有方向、宽度和固定射程，不能阻止靠近发射者的目标身后的对象同时吃到伤害。按半径套圆筛选也会漏掉端点两侧合法的对象。
2. 仅扩展直线的纵向边界。通过 `StopAtTarget=yes` 取目标终点与射程上界的交集。没有有效方向时取空集。目标资格、筛选、同一实体去重、伤害和演出继续用既有原语。
3. 相同几何可用于贯穿打击、两点间的友军治疗、走廊内的占位检查。
4. 使用查询快照的目标向量和有界整数点积。不为射线保存命中表或另建弹道执行器。依据为 `src/techno.cpp:8286–8368` 和 `src/rules.cpp:308,1332`。标准表未将 `LtRail`、`MechRailgun`、`FireballLauncher` 分配给当前实战单位，接触测试放在独立覆盖层。

#### E 逐发偏移、俯冲与碰撞探针的四步检视

1. 连发间隔、首发锚点、费用、冷却、弹架和补弹仍由现有技能与分段运动负责。镜像只能换横向正负，不能让第二发沿纵轴后移。拆成多条技能会拆散同一轮的费用与中断。
2. `FollowupOffsets` 只描述连发后续发次的局部三维坐标，采用绝对值。首发仍用 `LaunchOffset`，未列出的发次才回到既有镜像策略。`BlendDescent` 用入段时的剩余平距插值，不能同时指定 `DescentRatio`。`DescentProbe` 表达头部到轴心的距离，和攻击半径、弹架高度分开。
3. 多炮管、分离挂点和交错投送共用偏移。俯冲曲线和探针可用于制导弹药、无人载荷及下冲实体。原版的发次、速度和挂点换算放在预设。
4. 列表限 1–255 个后续发次，探针限 0–16 格。仿真复用已有向量阶段、首触和弹架事务，把影响后续行为的发次及俯冲参照距离纳入哈希。覆盖非法组合、截断、转离目标、普通与精英、离架和重新装填。

#### 第 14–15 步 · 武器和持续接触实测

| 依据 | 实现与证据 |
| --- | --- |
| `extenginerules.ini:65,210–218,789–792,821–822` 与 `src/techno.cpp:438,4934–4952,5058–5062,7216–7288,8636–8666`、`src/foot.cpp:693,1204,3883`、`src/bullet.cpp:927–930`、`src/bomb.cpp:95–126,283–297` | 狂乱按队友关系选敌，不转移归属。直接破坏围墙不连锁，CABHUT 保持桥头专用受击资格。核对死亡事件、倍率、保护、炸弹、部署与易主边界。见 `field/` 及 `control.rs` |
| `extengineart.ini:29,33–34`、`artmd.ini:707,709` 与 `src/techtype.cpp:614–620,842–844,1040–1059`、`src/techno.cpp:590–636` | TELE 主副武器共用炮塔偏移 −100 和挂点 (20,0,135)，验证旋转后的发射点。雷鸣首发 (0,0,−40)、次发 (−70,0,−40) 走 `YRStagedLaunch` 和 `YRSecondMount`。`alternate_mount_is_absolute_for_both_ranks_through_release_and_reload` 覆盖挂载、离架和两级武器 |
| `extenginerules.ini:911–953`、`src/spawnmanager.cpp:185–248`、`src/rocket.cpp:70–130,146–330,348–395` | V3 静置与转向 0+60 帧，无畏 20+60。自定义导引关闭的雷鸣保留巡航，离架才各计 80 帧。升起、离架特效按 `Phase` 分段，起飞和尾迹各自计时。`launches.rs` 与 `naval/` 验证平台失效、战损、拦截和普通、精英弹头。首段动画不决定拦截资格 |
| 上述持续接触检视与 `rules/yuri/clouds.ini` | 有延迟的播种体存留 17 帧。主体寿命 1,000–1,999 帧、每 30 帧一次脉冲，末段 50–99 帧、每 60 帧一次。按当前支承面同格占用计算，命中先取 5 点再套弹头。三路检查桥层、免疫、伤害与独立寿命。零售采样在第 1,830 帧仍有一个载体，第 1,935 帧为零 |
| `testing/contact-weapons.ini`，`src/techno.cpp:8286–8368` | 轨迹终止于实际瞄准点，多格去重，保留友伤。火流以 28/256 格每帧运动，存续 108 帧，伤害窗口 84 帧，每 3 帧一次。`field/contact.rs` 只验证独立覆盖层，默认遭遇战不凭空安装武器 |
| `yr-core/shatter.ini`、`rules/fragments.ini` 及上述多抽检视 | `YRShatter` 在实际死亡足迹中心发射。`YRThrownPiece` 走同一向量运动和表面碰撞。固体、桥面和水面按首触分流，`ProjectileArrived` 单列实际接触地类，保留真实位置以便命中与销毁去重。`field/fragments.rs` 验证独立轨迹及一次结算。零售陆地、水面各追踪 5 片、5 次接触、61 次烟迹，检查水花与爆炸互斥、表现池释放及预算耗尽 |

<a id="batch-f"></a>

### F · 战场反馈与操控

**16.** 方向光、投影和探照灯共用扩展后的 `AlphaImage`。用实战来源或明确标注的独立夹具，检查坡面、桥面、屋顶、迷雾、受电中断、销毁及缓存释放。逐帧核对弹道、折射、战略天色与声音，着重复测 `extengineart.ini` 里引入的 `animts.pal`。缺失时给出可操作的资产诊断。

**17.** 核对标准化 `uimd.ini` 单机栏的 10 个命令和 3 个占位，按实际模式与可用指令核对当前六槽，区分多人栏与单机信标热键。检查同类选择、低优先级矿车、部署与收起、采矿车数、电力差、生产进度、放置预览、提示及用户覆盖。常规生产栏继续保持单列。

**独立超武栏。** 标准化扩展共对 11 种技能开放显示资格，分别核查持有、国家、重要性、排序、位置键、移除及冷却。`SuperWeaponSidebar.Max=3` 限制最左列的图标数，不能据此截掉第 4 项。覆盖低分辨率、同时取得多项、重复设施、占领与失去授权、排列变化时按键命中。显示和点击共享一份经过授权的顺序，按钮仍提交已有技能。

**资源证据。** 本次只读核查的 `expandmd02.mix` 的明文索引命中 `animts.pal`、`digits.shp`、`FLHAEANIM.SHP` 和十国旗帜。索引命中仅证明存在，真实解码、条件挂载和离屏证据见[下表](#asset-checks)。`swside01*`、`swside02*` 的 10 个 PCX 文件名未在这份索引中命中。按完整资源栈复查，盟军使用 01，苏军与尤里均引用 02。缺图时保留命令、充能与可读提示，逐项记录缺口，不能把回退画面计为素材验收通过。

**18.** 对照 `soundmd.ini` 检查创建、二级武器、部署和移动语音。秘密实验室占领的提示和可用语音只在归属提交后触发。切观察方、暂停、关闭音频、素材不齐或局内重载都要撤销不再有效的显示与声音。只读核对 `ra2-decomp` 的实际调用链，保留相对路径与真实画面、声音证据。

<a id="asset-checks"></a>

#### 实战素材验收

**已有证据与复用入口。** [基础档案表](../../crates/engine-client/src/app/retail/config.rs)保留安装来源，[只读挂载](../../crates/engine-client/src/app/retail/catalog.rs)另按清单叠加。沿用 [HUD](../../crates/engine-client/src/window/hud/assets.rs)、[重载](../../crates/engine-client/src/window/reload/source_tests.rs)与[语言图标](../../crates/engine-client/src/app/retail/tests.rs)测试，以下各项独立取证。

| 验收 | 可观察的通过条件 |
| --- | --- |
| 无零售素材 | 使用纯 INI、合成 MIX 和小型测试素材。包内散装、两个档案、安装来源使用不同像素或样本。验证重名覆盖、显式候选顺序、档案内子资源和音频成对选择 |
| 档案异常 | 目录缺失、截断、越界、重复声明、名称冲突、预算耗尽都有可定位结果。可选项回退，必需项失败保留上一套已加载的资源 |
| 真实遭遇战 | 以同一原生包从命令行与 CnCNet 会话装配路径读取图像、色盘、字体、图标和音频。记录真实命中来源、解码结果、屏幕样本及无声卡结果。不在本阶段改动玩家安装目录 |
| 切换与重载 | 旧包缺图、新包补图时能读到新图。重新排序档案后内容随之改变。失败不产生半新半旧的界面或误播，关闭会话后释放索引和句柄 |
| 性能 | 同档案被多个消费者请求时检查实际打开次数。记录冷启动与重载时间、常驻字节和缓存命中。连续绘制、平移与音频播放期间不反复打开档案 |

**隔离反例。** 保持对局输入不变，依次启用、禁用、换序两份表现 MIX。档案内放入同名规则、旧地图、战区文本和地图转换依赖。分别从预转换场景、首次转换、缓存命中启动。对比场景数据与依赖回执、地图缓存键、规则指纹、命令序列和逐帧 `state_hash`。只改变表现时这些结果必须相同。无头入口不得要求安装表现 MIX。

**完成证据分开记。** 档案中找到名字、成功读取、解码成功、局内实际显示或播放、回退可用分别记录。缺素材可以验证安全退化，不能据此宣布真实资源验收完成。F 批分别验证实际挂载与缺图回退，G 批汇总三种规则包结果。真人复测单列。

#### 第 16 步 · 光照、投影、附着与标定线实证

以下扩展行号未另外注明时指标准包 `extenginerules.ini`。源码路径相对 `ra2-decomp`。标为“夹具”的情形只证明通用表现能力，不代表实战包额外开启了相应效果。

| 标准依据与源码入口 | 可观察结果及边界 | 本地定向回归 |
|---|---|---|
| `artmd.ini` 的 `AlphaImage`，`src/objtype.cpp:721–754`、`src/object.cpp:592–650`、`src/alphashp.cpp:73` | 通用投影夹具共用光照遮罩，随朝向、坡面、桥面和获准屋顶更新。断电、失去观察权限、移除后释放，不提高雾区亮度。独立摆扫和屋顶夹具不要求现役单位自带探照灯 | `a_projector_follows_turret_surface_roof_visibility_and_power`、`retail_projector_uses_authorized_roof_plane_and_does_not_leave_a_trail`、`gpu_fog_live_layer_matches_ground_edge_and_light_cannot_lift_fog` |
| 255、257，`src/aircraft.cpp:350–360`、`src/unit.cpp:2393–2400` | 战机与跳跃飞行分别按 0.8、0.6 参与高程光，不把独立点光也乘一次。增量刷新与全量对照一致 | `point_light_and_aircraft_keep_independent_channels`、`moving_and_removing_source_relights_and_air_uses_ground_relative_height`、`changed_regions_match_full_relight_without_touching_the_map` |
| 259、261，`src/techno.cpp:6201–6202,9064–9071` | 铁幕和力场护盾额外强度 0.5、0.3，随已观察到的保护状态清理。静态和周期色调共用有界叠加 | `stock_protection_curves_add_light_until_the_observed_status_expires`、`static_and_pulsing_tints_share_one_bounded_additive_correction` |
| 273–279，`src/aircraft.cpp:306–348`、`src/unit.cpp:2193–2237`、`src/techno.cpp:6239–6271` | 基准比例 0.7，开启高度缩影，最小比例 0.1，加入炮塔影。实测 ORCA 在 0、750、1500、3000、12000、15000 leptons 的影像素依次为 415、313、226、126、10、10。连续第 91–120 帧丢失和漏检均为零 | `retail_skirmish_air_height_and_turret_shadow_masks`、`retail_skirmish_flight_clock_and_impact`、`retail_skirmish_pack_canvas_countries` |
| 281–285，`src/combat.cpp:542`、`src/alphashp.cpp:73` | 弹头粒子遮罩归闪光，闪光和战斗光最低细节等级均为 1。关闭闪光保留粒子运动、普通面光。重叠脉冲共用一次合成，瞄准点红闪受迷雾裁切且到期消失 | `stock_flash_limits_filter_warhead_masks_but_preserve_particle_motion`、`light_detail_hides_pulses_without_changing_independent_area_lights`、`overlapping_flash_pulses_composite_in_cue_order_with_one_quad`、`skirmish_heat_ray_red_pulse_uses_aim_and_expires_under_fog` |
| 287 与 `extengineart.ini:4–26`，`src/parasite.cpp:185–220` | 舰体受缠绕时随已有状态只附着一份 `SQDG`，解脱后移除。78 个采样画面中 73 次变化。标准扩展的 `animts.pal` 已用于八向图及另九项实际表图验证。缺色盘时回退，损坏色盘不伪装为缺失 | `retail_visible_ship_plays_one_status_attachment_until_released`、`retail_extension_palette_resolves_seventeen_real_sheets_with_native_fallback`、`palette_fallback_only_applies_to_a_missing_palette_file` |
| 69、71，`src/building.cpp:1670–1681`、`src/infantry.cpp:1306`、`src/aircraft.cpp:439` | 标准表 6 帧优先于原程序 24 帧。实测三次中心和驻军口脉冲，仅获准且已占用的驻军口发光。对方仅见中心，状态结束残留为零 | `retail_displacement_pulses_center_and_only_authorized_occupied_ports` |
| 309，`src/tactical.cpp:994–1003`、`src/techno.cpp:5809–5830`、`src/airstrike.cpp:214–228,274` | 空袭线采用标准色 `255,25,25`，按真实发射点和获准的有效关联绘制。普通 BORIS 两架随行机只显示一条线，实测 293 个标定线与准星的红色差分像素，隐藏、停止后均为零。另一组从第 0 帧起显示，第 519 帧投弹，第 529 帧目标移除且线消失，第 623 帧机群离场。建筑本身另做无光束对照 | `retail_shared_aim_uses_live_muzzle_and_withdraws_on_stop`、`retail_shared_aim_tracks_committed_source_through_release`、`gpu_world_beam_is_clipped_per_fragment_by_shroud`、`bindings_retain_public_names_but_strip_internal_sources` |
| 311，`src/bullet.cpp:1058–1064`、`src/anim.cpp:190–192,426` | `WarheadAnimZAdjust=0` 表示不另加弹头偏置。读取片段深度，保留素材锚点与基础深度 | `impact_depth_uses_the_clip_value_without_an_extra_legacy_bias` |

**标定建筑。** `rulesmd.ini:636` 的 `LaserTargetColor=4` 指向 `HighRed`，与第 309 行的激光色分开。参照 `src/airstrike.cpp:226–241,272–284,320–336`、`src/building.cpp:800–828,926,6675–6680,8536–8538`、`src/techno.cpp:9077–9093,9136–9174,9253–9325`。`BeamVisual:StrikeDesignation` 以 `TargetMask=C00000` 保留建筑原有颜色并增强红色。6 帧渐亮、4 帧保持、20 帧回落，随后 128 帧循环。使用标称回落时长，去掉原版随机抖动。按目标代际和样式共用时钟，最后一个有效来源消失、停止指令、失去观察权或换观察方后清除。只作用于当前可见的建筑图层，影子和迷雾残影不带标记。

`retail_linked_target_brightness_uses_ticks_and_stops_without_a_tail` 连续检查 184 帧。关闭标定线单测建筑，两个着色图层共 9,001 个红位变化像素。保留标定线、关闭遮罩再比较，确保激光与染色各自可开关。包含两架随行机的释放、目标移除和改令复验。像素数限于该地图、视角和素材。

| 其他实战反馈 | 标准依据与观察范围 | 本地验证 |
| --- | --- | --- |
| 飞碟转动 | `rulesmd.ini:8713,24484–24500,24984–25000,27766–27771`、`artmd.ini` 的 `DISK`，`src/unit.cpp:510`、`src/face.h:42`、`src/DiskLaser.cpp:60–99,117–209`。可见部件每 32 帧一周，16 帧蓄能内 8 对光束向中心汇聚，随后 15 帧主束，保留真实武器的命中延迟 | `retail_skirmish_sweeping_laser_rotates_through_acquisition_charge_and_discharge` 连续 95 帧检查待机、蓄能和开火 |
| 选择与范围圈 | `src/tactical.cpp:3150–3192`、`src/building.cpp:6827–6890,8402–8444`。扩展 289 的可见范围优先于原版阵营限制，仅对已授权对象生效。失电关闭，选中、放置和附近同类共用足迹中心。按 `include/coord.h:20`、`include/point.h:38–48` 取整格距离，在直径内同时显示最近且等距的已启用同类。291 控制选中闪烁，用户开关可关闭 | `tactical_tests/feedback` 验证移动对象、失电、选中、放置、等距和迷雾排除。选看敌方不会授予控制权 |
| 军衔与状态 | `rulesmd.ini:758`、`artmd.ini:16380`、扩展 305、307、`src/techno.cpp:2441–2452,2665–2673,8506–8509`。首次观察与换代不补播，晋升才触发。`src/bomb.cpp:157–172` 的伊文炸弹按真实周期推进 | `pack_world/selection/marks.rs` 验证 E2 经验 300 和 600 的一次性动画。定时徽标检查 450 帧周期、6 个阶段及刷新边界 |
| 控制线、冻结 | 扩展 212、319–320，`src/capturemanager.cpp:203–226,283–305`、`src/techtype.cpp:1053–1057`、`src/techno.cpp:590–635,5709–5756`。发射点、阵营色和高度走原生绑定。冻结按有效状态附着主体和被占用端口 | 小队控制线断开、改属和重绘，`ActiveDisplacement` 只取可见端口 |
| 光标 | 扩展 327–404，`src/mouse.cpp:107–189,534–621`、`src/display.cpp:1525–1627`、`src/infantry.cpp:2252–2273,2356–2383`。手测确认的例外是第 357–358 行维修帧对调。按钮用普通扳手 170，工程师用带箭头扳手 150 | 主图和小地图分段，武器预览与下单共享实际资格。狂兽人、空袭、封锁、维修及未选中信标验证，预览不改目标和冷却 |
| 旋翼与高度 | `src/foot.cpp:2508–2528`、`src/unit.cpp:2010`，扩展 434。`AirborneMotion` 以离支承面高度驱动空中待机。`AirLevelScale` 对飞行高度应用亮度，`BrightnessOffset` 叠加当前着色 | SHAD 连续 30 帧移动、18 帧悬停和 18 帧落地。侦察机与伞兵机按各自速率播放 |
| 数字血量 | 扩展 898、901–904、907 及 Phobos `User-Interface.md:90–195,693–703`。`DigitalDisplay.Enable` 由用户选择，只对己方选中或悬停对象显示 | [素材普查](../../crates/engine-client/src/visuals/tests/discovery/retail.rs)按实战清单挂载，基础安装缺扩展时保留原血条。另一套安装中 `expandmd02.mix` 的字图与 [Phobos 示例](https://github.com/Phobos-developers/PhobosSupplementaries/tree/develop/DigitalDisplayFont) 逐字节一致（2,162 字节，5×9，36 帧）。3 组数字及分隔符共 33 个引用帧全部加载。125/125 的选中和悬停各增加 407 个像素，空闲和敌方均无增量。已挂载却缺帧仍报错 |

#### 第 17 步 · 局内侧栏、操作与授权反馈

**核查边界。** 标准包 `extenginerules.ini`、`uimd.ini`、`uiext.ini` 指定默认行为。原版排序、素材、公开时钟、选择与信标分别对照 `src/sidebar.cpp` 的 `SortsBefore`、`src/techtype.cpp`、`src/suprtype.cpp`、`src/super.cpp`、`src/tactical.cpp`、`src/display.cpp` 的 `Mouse_Left_Release` 与 `Place_Beacon_Mode_Control`、`src/beacon.cpp`。色阶对照 `src/scheme.cpp`、`src/hsv.cpp`。同类选择扩展、快捷键、支援栏、百分比、提示和读数按 Phobos `docs/User-Interface.md` 解释，主菜单快速退出按 Ares `ui-features/exit.html` 区分。运行时只消费 Atomic 原稿和已归一化的用户偏好。

**局内实测。** `retail_support_rail_real_capture` 在真实遭遇战会话由夹具供电、落位 GATECH、GAWEAT、GACSPH、AMRADR 并加入 CAAIRP，推进至支援计时阶段。侧栏沿用本方获准的五项支援，展开为 3+2，收起时按钮数为零。全局仅公示 Chronosphere 58% 与 Lightning Storm 41%。`rail_three_profiles_share_defense_art_and_timers_without_selecting_a_building` 另测三阵营。画面使用真实地形、单位和 UI 批次，设施由测试布置，未模拟完整生产过程。

**元逻辑检视。** 公开计时是现有技能重置项与库存的只读投影。标准包只在 `rules/grid.ini` 选择技能、重置序号、库存和可选供应标签。多个设施、玩家库存、受电力暂停的充能都复用同一读取逻辑。通用私有按钮投影无法授权向其他玩家公开数字，故单独约束公开数据形状，只给进度和状态，不给来源句柄、位置或订单。动态价格复用开工报价，查看侧栏不创建账单、不修改当前订单。新增选择、提示、信标与排序均留在客户端。

**标准表核对明细**

E 为 `extenginerules.ini`，U 为 `uiext.ini`。路径从 `skirmish-pack/` 起算。跨批行须分别核对，单批证据不代表整行通过。

| 标准表行 | 本地落点与证据 |
|---|---|
| E8、10 | `hotkeys.ini` 与 `sidebar/commands.ini`。支援栏开关、十个槽、屏内临时受控对象均可绑定，默认未绑。编辑器与按钮复用同一筛选，保留可见、本方、存活及控制类型约束。实测 YURI 控制和解除、永久控制排除、无权限与无目标。见 `named_screen_shortcuts_can_be_unbound_and_share_the_command_bar`、`rail_overrides_handle_partial_files_clear_and_keypad_conflict`、`screen_selectors_apply_visibility_control_type_and_live_ownership`、`permanent_control_is_unavailable_to_the_temporary_filter`。 |
| E29、81、828–853 | `sidebar/commands.ini`。不自动推导部署等价关系。显式关联三组基地车与矿场的收放，另声明 GI、GGI、DESO、SCHP 姿态，步兵自动部署 E79 由玩法项另验。FV 按十六个乘员条件细分，不读取炮塔图像。混选部署保留高优先级候选，单选仍可部署。见 `transport_classes_use_live_passenger_weapon_conditions_not_turret_art`、`priority_applies_to_the_new_drag_and_only_to_owned_objects`、`class_selection_includes_all_seeds_and_only_unseen_matches_on_the_second_tap`、`rejects_unknown_templates_modes_duplicate_group_and_invalid_deploy_eligibility`。 |
| E53、55、57 | `sidebar/panels.ini`、`sidebar/commands.ini`。建筑同类选择及实际订单的页签进度已验。普通格同权重再比较本国组、类别、等级、当前价格、英文原名、显示名与稳定按钮 ID，固定槽不动。NAINDP 生效和失效时 HTNK 的新报价为 900→675→900，看报价不改状态哈希，已开工账单不重定价。见 `ordinary_grid_orders_by_origin_class_level_price_then_name_without_moving_explicit_slots`、`industrial_price_tracks_real_sites_without_touching_the_bill_or_world`、`observing_a_new_order_is_bounded_owner_scoped_and_does_not_reprice_work_in_progress`。E53 另见 [G 批双厂共用建筑队列](#batch-g)的满额、扣款和撤单实测。 |
| E155、159、161 及 `uimd.ini` 31–38 | `ui/commands.ini`、`ui/themes.ini`。保持单机和对战排布的三个空位，规划禁用，对战多一个信标。单机可用 J，第四个信标替换最早者，仅本地实时对局允许输入，不模拟他人发言。实测 PBEACON 20 帧，RDRBEACN 8 帧。见 `chat_is_local_and_permissions_expire`、`marker_labels_are_bounded_and_newest_wins_overlap`、`beacon_halves_and_radar_pulse_period`、`skirmish_pack_group_buttons_compile_and_are_hittable`。 |
| E247、249、251、253 | `visuals/hud/tactical.ini`。使用建造末帧，预览和两种放置格均把 75% 透明度换算为 25% 不透明度。零售帧验证格网最大 alpha 为 64、预览穿透拾取，另验合法与非法预览、地形高度。见 `retail_support_rail_real_capture`、`append_blueprint_preview_draws_translucent_non_pickable_valid_and_invalid_ghost`、`blueprint_preview_sets_ignore_fog_and_uses_elevated_terrain_height`。 |
| E269、271 和 U27、29–30 | `visuals/hud/tactical.ini` 与 `sidebar/`。浮动提示不固定到侧栏，零宽度按可见区约束。底板不透明度 40%、模糊 0.80，GPU 只在提示区域且文字之前合成。额定电力增减与实际电力投影分离。见 `gpu_tooltip_composites_only_inside_the_box_and_before_foreground`、`extended_tips_resolve_queue_duration_and_match_all_rated_deltas`、`retail_support_rail_real_capture`。 |
| E293、445–521 和 U19–23 | `ui/support.ini`。不默认收录。11 项许可在包内对应 13 个按钮，普通伞兵按三方实现拆分。按本方真实技能、国家、优先级排序，力场取第二个重置项。左距 6、列间距 12、纵距 50、首列 3 个，第二列仍可点击。普通生产仍为单列。见 `rail_late_columns_and_reordered_hotkeys_use_presented_authority`、`capture_moves_timer_visibility_and_button_authority_to_the_new_owner`、`rail_rejects_invalid_data_before_first_draw`、`retail_rail_mounted_art_and_shared_cameos` 与上方离屏图。实际安装缺 `swside01*`、`swside02*` 两组共 10 个 PCX，使用各阵营配置的背景色及普通栏已解码的真实图标，不能宣称这些背景已解码。 |
| E301 | `sidebar/panels.ini`。零售 `XXICON.SHP` 60×48 有非透明像素。缺图复用缓存并保留失图诊断，正常图不替换。后备本身缺失才显示文字。见 `retail_missing_cameo_prefers_real_shared_art_and_preserves_diagnostics`、`cameo_uses_read_only_shp_palette_and_missing_art_falls_back`。 |
| E313 | `rules/grid.ini`、`visuals/hud/tactical.ini`。六个战略技能公示向下取整百分比。每玩家每项取运行优先、其后最近就绪，排除未放蓝图、已销毁和被动玩家，不暴露来源。文本与二进制均拒绝错误序号、主体、库存及提供者组合。见 `public_timer_checks_index_actor_charge_and_provider_in_text_and_bytes`、三路 `public_timer_follows_next_installed_source_and_hides_stale_receivers`、`public_clock_reports_progress_without_early_completion`。 |
| U3 | `external`。Ares `ui-features/exit.html` 限于主菜单 Exit Game 确认，不能取消局内退出确认，未验外部启动器。 |
| U7–9、11–13 | `ui/radar.ini`。实际工作矿车 / 总数按 ≤99% 黄、≤50% 红。只统计本方，宿主及其矿工按一处，未放蓝图排除。供电减用电按用量占比 >75% 黄、>100% 红，用户开关只影响可见性。见 `active_routes_count_own_assigned_miners_and_dedupe_hosts`、`linked_routes_count_a_working_hub_once_and_exclude_unplaced_plans`、`balance_thresholds_use_raw_house_values_and_user_preferences_only_hide`、`readout_band_comparisons_retain_subpercent_resolution`。 |
| U15、17 | `ui/menus.ini` 中设置层按 `Anchor=Center` 居中，未验零售暂停背景图。页签读取已开工订单，切页持续显示，排队未开工的不计。本机缺 `tab00pp.shp` 至 `tab03pp.shp`，按 `FallbackColor` 绘制进度。见 `production_progress_uses_observed_orders_and_survives_page_changes`。 |
| U37–79 | `visuals/world/environment.ini` 用标准包 14 个 ColorScheme 生成 0–13 号色阶，不改变 32 名玩家上限。`spawn_colors_follow_dense_house_order` 核对启动色序号，`retail_skirmish_pack_canvas_countries` 另验三阵营画布。房间 DisplayColor 和 Tooltip 由启动器消费，不作局内实测结论。 |
| E263、265、295 | 色表字段 LightGold、LightGrey 与百分比公示分开核销。E295 开启，但主表仅有八处 `DesignatorRange=0`，未见 `SW.Designators` 或 `SW.AnyDesignator` 授权，不能凭开关为所有单位画圈。该项只核对条件，不计入范围圈正例。 |

#### 第 18 步 · 应答、播报与可见性实证

[音频绑定和归属边沿](../manual/audio.md#ownership)说明作者配置。以实战包技能命令、载位、归属与观察结果驱动应答。命令获准和首个有效提交分开采集，关闭采集不改变状态哈希。

| 标准依据与源码入口 | 可观察结果及边界 | 本地定向回归 |
|---|---|---|
| `rulesmd.ini:3979–4182,4607,5261,8419,8733,11273`，`src/techtype.cpp:702–753`、`src/house.cpp:2279–2304` | 9 条生产完成声音覆盖 SPY、GHOST、TANY、CCOMAND、BORIS、YURIPR、DTRUCK、DISK、ZEP。逐项检查真实素材名和绑定，不在下单时发创建音 | `pack_creation_and_secondary_reports_keep_the_standard_samples` |
| `rulesmd.ini:726,4604–4605,5112–5113,8624–8625,8728–8729,8980–8981,10922–10923`，`src/techno.cpp:4215–4227,7079–7092,7147–7186` | 按获准武器区分 BORIS、BRUTE、TELE、DISK、BSUB、SCHP 的普通与精英副武应答，命令成立即应答，不等首次命中。IFV 维修另取维修命令音 | `pack_attack_voice_uses_the_accepted_weapon_before_contact_and_deploy_uses_the_old_caster`、`admitted_and_committed_are_observed_once_only_by_the_owner_without_hash_changes` |
| `rulesmd.ini:8574,8627`，`src/foot.cpp:2532–2552`、`src/infantry.cpp:2031–2036`、`src/unit.cpp:1495`、`src/building.cpp:4322` | 34 种移动起音、13 种移动循环、11 条变形结果音。攻击移动、采矿、交矿按实际任务选应答。3 帧内短停不重复起音，观察断裂立即清音。部署命令按旧形态，实际收放按结果形态 | `pack_motion_acknowledgements_distinguish_attack_move_harvesting_and_return`、`jumps_and_missing_ticks_neither_start_nor_resume_a_motion_loop` |
| `src/techno.cpp:10078`、`src/foot.cpp:3763`，`soundmd.ini:2655,5665` | FV 座位切换及 BFRT、HTK、LCRF、SAPC、YHVR、SHAD 登离依据真实载位变化。伞降校验实际离舱与可见双方。小水花用 `gexpwasa/gexpwasb`，飞碟蓄能在开始时只发一次 `vfloat1a`，音量 65% | `pack_vehicle_audio_follows_real_seats_on_enter_and_leave`、`airborne_audio_needs_an_actual_exit_and_two_visible_identities`、`pack_charge_reports_only_on_the_start_and_alerts_fall_back_to_attack` |
| `rulesmd.ini:3821,4472,5068,13931–14105`、`soundmd.ini:3720,3750,4480`、`evamd.ini:1576`，`src/infantry.cpp:2519–2523`、`src/foot.cpp:1387`、`src/building.cpp:3890–3907` | 工程师确认命令的应答与占领成功的 EVA 分离。8 个中立设施按实际归属变化播报，秘密实验室只向新所有者显示一次提示并选本方 137。要求连续可识别，首次看见、重新揭雾、代际复用、观察切换不补播 | `pack_order_and_capture_bindings_use_the_actual_template`、`pack_secret_lab_announces_actual_capture_once_in_the_new_owners_voice`、`capture_notices_require_an_identified_ownership_change_and_do_not_repeat`、`ownership_requires_a_continuously_identified_change_and_never_replays_after_fog` |
| `extenginerules.ini:37,39,303`，扩展说明 `New-or-Enhanced-Logics.md:2592–2625` | `CombatAlert` 只取战术视口外本方遭受的真实敌对命中，150 帧抑制重复，使用受击应答或本模板攻击音，不公布攻击者身份。友军误伤不报。隐形、地下探测的 900、270 帧独立间隔仅以 INI 夹具验证。实查缺少相应专用 EVA，默认包不借用其他语音 | `offscreen_hit_uses_the_tactical_viewport_and_one_independent_timer`、`pack_hostile_hits_authorize_only_the_victims_radio_and_friendly_fire_does_not`、`detected_voices_can_have_independent_repeat_delays_without_a_retail_substitute` |
| `extenginerules.ini:798,801,887,891,894` | 全局钻地音禁用，目标警报从 `NukeTargetSiren` 发 `snuksire`。通用伞兵充能首次变正播盟苏 150、尤里 151，美国伞兵保留 121，归零后才能再次触发。力场护盾与侦察机首次有效提交分别播 133、142 | `counter_prompts_are_house_bound_once_and_rearm_only_at_zero`、`admitted_and_committed_are_observed_once_only_by_the_owner_without_hash_changes`、`pack_routes_each_eva_prompt_and_template_for_all_sides` |
| 客户端观察与重载 | 暂停冻结世界采样位置，暂停期间仍可撤销声源。失去观察权限即停播。静音启动不打开输出设备，缺失素材可跳过，替换声音与文本保留当前只读采集 | `authorized_sources_follow_mix_and_stop_across_pause_and_lost_sight`、`paused_world_audio_keeps_sample_position_but_menu_plays_and_sources_can_be_revoked`、`playlist_skips_missing_asset_and_muted_startup_never_opens_a_device`、`replacing_strings_and_audio_keeps_the_active_capture` |

F 批当时的 `retail_skirmish_pack_audio_decodes_without_opening_a_device` 在只读零售来源挂载实战包，共 505 个声音定义、1,640 个可播变体，非音乐解码 87,668,226 字节，在包内 88 MiB 预算内。`cyur137`、`iensata`、`genter1a`、`gexit1a`、`vfloat1a`、`uplace`、`vsladepa` 的 PCM 绝对峰值依次为 32,585、32,655、32,715、32,767、32,768、32,768、31,240。此轮音频、权限及战术反馈定向 99 项通过，名称与原稿另过 `manual_examples_match_their_sources`。上述结果证明解码、选音和自动化触发范围，未验证真人听感、外放设备或跨平台一致性。

<a id="batch-g"></a>

### G · 联合验收与移交

**19.** 先按对象和场景验证行为，再对同一输入分别[编译明文、挂载预设包编译、直接加载运行包](../reference/cncnet-and-testing.md#rule-pack-tests)。核对合法命令、拒绝、实际扣费、生产结果、观察权限及逐帧 `state_hash`。纯表现保持原录像。仿真或编码确有改变时，先定位首差再重录受影响的原场景，不增加开发期版本号或旧版分支。

**20.** 本地按受影响范围跑 `ci`、`gpu`、`retail` 和无头隔离。依照[五档测试要求](../reference/cncnet-and-testing.md#test-flow)，独立记录远端 Windows/Linux 规模结果、32 槽与 2 万实体开销、活跃订阅、峰值、超预算丢弃和真人复测。用真实地图分别跑两种模式，关键操作至少两分钟，异常保留 F9 现场。仅有静态或离屏证据不得标为真人通过。

#### 第 19 步 · 三路输入和首差

[三路入口](../../crates/engine-client/tests/yr_core_equivalence.rs)分别加载明文、挂载导出的预设库后重新编译、直接读取运行包。共用地图和玩家输入。`Match::step` 在每次提交后比较三份状态哈希，独立检查输出与拒绝原因。部分测试仅做静态编译或单项规则验证，不用测试总数代替逐帧场景数。

| 用例 | 检查结果 |
| --- | --- |
| [桥面同时发现三名间谍](../../crates/engine-client/tests/yr_core_equivalence/watch.rs) | 第 100 帧同时识别，第 145 帧只派一单，第 886 帧实际放行，再观察 60 帧。仅消耗 900，受理、提交与放行各一次。三路状态及诊断逐帧相同。单帧峰值为 3 个活跃键、3 个到期项、6 次采样和 271 个工作量单位，超预算丢弃 0。使用独立桥头覆盖层，仅代表第 100–946 帧的这组用例 |
| [两座建造厂](../../crates/engine-client/tests/yr_core_equivalence/econ_entry.rs) | 扩展第 53 行由 [YRYard](../../crates/engine-client/scenarios/skirmish-pack/yr-core/yards.ini) 组合。两座建造厂同帧交替请求五座电厂，房主共用四个名额，只有队首计费。两个入口均报告满队。第 32 帧仍只支付首单的部分费用，取消全部订单并重复取消首单后，余额与四个名额恢复。另一场景实测兵营、建筑和防御三条线并行 |
| [驻军与地标授权](../../crates/engine-client/tests/yr_core_equivalence/econ_entry/landmarks.rs) | [官方地图清单](../reference/m10-2-garrisons.csv)的 145 种可驻军建筑，加上 `CAWA2A`、`CAWA2B`、`CARUS03` 共 148 种。逐一实际进驻、易主、撤离、恢复中立和空位。原有 81 种带碎片的建筑会漏掉驻军监听，现由 [YRShelter](../../crates/engine-client/scenarios/skirmish-pack/yr-core/structures.ini) 显式追加事件和操作。三路逐帧一致 |
| [地标与工厂分工](../../crates/engine-client/scenarios/skirmish-pack/rules/requirements.ini) | 主表 `rulesmd.ini:3997,4108,5184` 及 `src/house.cpp:844–858,966–1000`。科技等级 1 时，驻军五角大楼任一分区或克里姆林宫能分别授权海豹部队或尤里复制人。两区同时驻军时撤掉一处仍可继续，最后一处撤出才撤单并退回实付金额。史密森尼博物馆按已有归属授权超时空军团兵，未给中立博物馆增设占领入口。三种生产实际花费 1,000、800、1,500 |
| [国家与实际生产者](../../crates/engine-client/tests/yr_core_equivalence/nations.rs) | `src/techtype.cpp:501–506,875`、`src/objtype.cpp:244–284` 按所有者掩码选取兼容工厂，`src/house.cpp:862–877,966–996` 对房主另查国家及前置。七种特色订单均验证两套设施齐全时可跨厂下单，撤掉指定前置后退还实付、拒绝新单并保持余额。另验[实验室八种授权](../../crates/engine-client/tests/yr_core_equivalence/lab_production.rs)，有授权时允许绕过常规前置 |
| [供电与多厂](../../crates/engine-client/tests/yr_core_equivalence/field.rs) | 两座已接通兵营各为正常单厂速度的 1.25 倍。把总需求调至供给两倍后，两座兵营各为 5/8，建造厂为 1/2，恢复供电后分别回到 1.25 与 1。三路正式输入及单独的开关覆盖层均检查倍率 |
| [步兵与装载](../../crates/engine-client/tests/yr_core_equivalence/field/engagement.rs) | `src/infantry.cpp:3329,3679` 和 Phobos `docs/Fixed-or-Improved-Logics.md` 的自动部署条件指向 AI。玩家控制的 GI、GGI 不因交火擅自替换句柄。明确部署后再验部署武器和重新下令。自动部署能力由[单独覆盖层](../../crates/engine-client/scenarios/skirmish-pack/testing/auto-deploy.ini)验证 |
| [油井](../../crates/engine-client/tests/skirmish_oil.rs) | 工程师实际进入后消费。保留己方基地车以免失去最后一名作战成员导致战败回中立，继续按真实占领、收入和回放判定。另验[未落位蓝图与胜负](../../crates/engine-client/tests/yr_core_equivalence/room/outcomes.rs) |
| [落地与销毁](../../crates/engine-client/tests/yr_core_equivalence/field/fragments.rs) | 命中与死亡保留相同末姿态，表现层另取只读接触面地类，区分水面与桥面，避免同一落地被当作两次爆炸。特效预算耗尽不反写命中结果 |

**回放与规则字节。** [经典 AI 原场景](../../crates/engine-client/src/app/skirmish/ai_skirmish/tests.rs)中的[工具箱](../../crates/engine-client/tests/fixtures/classic-rules/extended.ini)使用一次加权抽取。新旧规则序列化长度为 10,478 和 10,482 字节。零起偏移 10,377 处插入两个小端 `u16`，即 `Draws(1,1)` 的 `01 00 01 00`。移除这四个字节仅用于离线对照，其余字节逐一相同。第 1 帧从 `b498bfb8cb94c1c5` 变为 `c29d157ab961b697`。2,774 个记录帧中，实体句柄、归属、模板、位置与生命投影逐帧相同，胜负帧不变。该夹具的末帧由 `64937ab7e0fb627d` 更新为 `345488c85d0b4b9f`，全流摘要由 `2b2fd2c30330b987` 更新为 `16cef3e09a94a3f9`。这项对照只解释该夹具，不推广到新规则已改变实际行为的其他场景。

**第 19 步无头对照。** 驻军事件合并、地标及生产前置改变了明文包的规则。规则指纹从 `dcaf0d76ab0ca6e2` 变为 `070c519ea0b2ddb6`，原录制按 `RulesMismatch` 拒绝。相同命令下第 1 帧从 `9aec70921b197b49` 变为 `c2d04ba7a30d1489`，10 帧入口从 `40d5752d545a3e89` 变为 `a468e9a3cc5065b5`，该中间构建已复验。独立 `movement-lifecycle` 与 `combat` 各 500 帧，末帧仍为 `4f569db827af42ef`、`1cc22281f0f3d31f`。没有为图形修正重录这两项。

#### G 批公开信息的四步检视

1. 作用域。`Eff_RevealArea` 按受益方临时授予，不能在实体移动、落位、失效和重叠时向所有玩家维护同一视野来源。`PublicTimer` 只授权计时进度，从进度跳变反推位置或开火会误报取消与充能重置。
2. 排除别名。`Vision.Public=yes` 只改变已有正半径视野的接收方，仍由迷雾格计数负责增减。`PublicActivation=yes` 只公开请求首次生效的技能 ID，不公开来源、目标、订单、计时或取消。两项独立选择，默认关闭。
3. 复用范围。视野供公开设施、移动信标、争夺区使用。首次生效通知可用于全局研发、公共支援、战略攻击。公开设施的落位通知来自原有提交记录，按观察方排除本人，盟友只报位置。
4. 最小接口。`src/building.cpp:3337–3374,1995`、`src/techno.cpp:1373,7762` 对应按在场期限共享的实际视野。`src/super.cpp:331–364,697–705,898,946` 区分本方就绪和实际发动。复用提交回执和在场视野，禁止扫描隐藏施法者、按名称分支、另建永久账本或用一帧标签模拟播报。

<a id="g20"></a>

#### 第 20 步 · 本地门禁与五维自审

**范围。** 本次冻结的是可回放的实战包和下列自动化证据。标准化主表及三份正式扩展的离线审计覆盖 125 项原始登记和 `HIND`，696 个扩展赋值及 19 条继承都已分类。已分类也包括关闭项、外部依赖和有条件生效项，不能由此推断所有玩法都已还原。

| 检查 | 可观察结果与依据 |
| --- | --- |
| [单目标保护](../../crates/engine-client/tests/yr_core_equivalence/authority.rs) | 同一座车厂先获铁幕 750 帧，经过 150 帧再加力场护盾，原保护立即结束，新保护持续 500 帧。反向施加同样只保留后者。保护期间拒绝占领、渗透、爆破、心控和抹除，过期即重新判断。来自 `src/super.cpp:759–765`、`src/techno.cpp:9064–9072`、`src/infantry.cpp:894–915,1528–1544`。各目标独立，两种技能的充能也独立。 |
| [公开设施和播报](../../crates/engine-client/src/window/audio/alerts_tests.rs) | 六座战略设施按实际落位授予公开视野。三方场景中，核弹井待放时无通知，落位后盟友和敌人都能定位，只有敌方收到一次发现语音。`src/house.cpp:1367–1390`、`src/super.cpp:673–721` 区分基地遇袭、盟友警报和实际发动。`evamd.ini` 指定为 `Dummy` 的心灵控制器发动语音保持静默。 |
| [行动终点](../../crates/engine-client/tests/yr_core_equivalence/identity/signals.rs)与[落点圆环](../../crates/engine-client/src/window/visuals/skirmish_tests/render/pack_world/sensors.rs) | `src/building.cpp:174–229,7061–7076`、`src/foot.cpp:3050–3110` 和 `src/tactical.cpp:971–985`。供电有效、终点进入 15 格范围才向接收方授权。行动线不暴露未识破的伪装，预警只给落点。按本项目明确选择，使用独立 `PSIWARN.SHP` 和 `anim.pal`，替代标准表 `artmd.ini:16292–16304` 的 `MOUSE` 片段。真实命令验证断电、复电和获准终点，独立注入定点落点检查圆环的 15 张不同画面，第 16 帧回到首帧。 |
| [计分、换装与炮座](../../crates/engine-client/tests/yr_core_equivalence/armament.rs) | `src/veteran.cpp:57–83`、`src/techno.cpp:5160–5190,590–636`、`src/building.cpp:7452–7475`。敌方资产按军衔取 1、2、3 倍价值，晋升换枪沿用原冷却期限，犀牛精英双发间隔 4 帧。巨炮固定挂点不随炮管旋转。武装直升机的[部署炮](../../crates/engine-sim/tests/m10_3_c1_schp.rs)只叠加一次 `210,0,290`。分段火箭继承平台倍率的口径另列 [M10.5](../reference/vera-base-differences.md#priority-checks)。 |
| [音频与位置](../../crates/engine-client/scenarios/skirmish-pack/audio/alerts.ini) | G 批加入基地、设施、卫星、侦察与资金通知。己方基地与盟友基地分别使用 `054` 和 `045`，四种采矿宿主用 `037`，外出矿工不算矿车。实战包无设备解码 570 个声音定义、1,708 个可播变体，非音乐 93,080,720 字节，低于 96 MiB 预算。此项不验证实际扬声器、混音响度或操作者听感。 |

**最终实战包首差。** 对照第 19 步的录制，两次启动的三方初始资金、11 个出生位置与归属相同。新增观察授权、固定炮座和实战武器及晋升配置改变规则字节，8 条出生指令的模板编号也随之变化。指纹 `070c519ea0b2ddb6` → `efc5429427940f1a`，旧输入按 `RulesMismatch` 拒绝。第 1 帧 `c2d04ba7a30d1489` → `3e83dc1db34e7aaf`。新录制 10 帧均复验通过，末帧 `d85a8e0a7ced48d7`。此项只覆盖开局。两套独立 500 帧黄金命令流沿用原基准。

**Release 三路录制。** 使用[相同的三种独立入口](../../crates/engine-client/tests/yr_core_equivalence/scenario.rs)，本地把每段从 40 帧延长至 500 帧。按 `yr-core/library.ini` 导出预设包，以 `rules/rules.ini` 单独挂载，再与完整目录独立导出的运行包比较。两份运行规则均为 285,008 字节，逐字节相同。明文、挂载和直接加载三路分别录制、复验，末帧均为 `813bbbbe0f5f31c9`，三份 6,400 字节的录像逐字节相同，SHA-256 均为 `18accc973d582325002774ecfec6549a9e786992405364094090e15ce854486e`。场景保留 11 个开局对象，未追加玩家命令。实战技能和命令拒绝另见[逐项回归](#batch-g)。

**本地回归。** 工作区 3,756 项、GPU 61 项和字体 1 项通过。锁定依赖的格式、严格 Clippy、无头依赖隔离和文档检查通过。原版安装与扩展 MIX 分别核对血条回退和数字显示。零售全套结果以本次 PR 的验收记录为准。

**2 万实体离屏抽样。** G20 本机 RTX 5060、Vulkan、Debug、1920×1080，每组 60 次。P95 计至 GPU 提交完成，不含场景生成和回读。这些是当前构建的单轮结果，不能推算整局帧率、32 玩家仿真开销或跨版本加速比。

| 场景 | P95（ms） | 绘制与预算 |
| --- | ---: | --- |
| 全不透明 / 九成不透明 | 7.038 / 15.929 | 分别 1、2 批精灵，遗漏 0 |
| 载荷 Pip / 血条 | 13.464 / 8.709 | 不透明精灵 1 批，另有纹理 2 / 1 批，遗漏 0 |
| [稳定雾 / 单格变化后上传整张雾图](../../crates/engine-client/src/window/visuals/fog_scale_capture.rs) | 15.879 / 16.286 | 18,000 个不透明、2,000 个透明精灵在 860 个地形锚点重叠。地形和两类精灵各一批，遗漏 0。雾开关和标记 RGB 共用一个四字节属性，精灵仍为 84 字节，单次上传 1,680,000 字节 |
| [动态影与粒子压力](../../crates/engine-client/src/window/visuals/particle_scale_capture.rs) | 40.729 | 2 万主体、2 万阴影和 2,048 个入池效果，峰值 42,048 个实例。按容量拒绝其余 17,952 项，已入池的效果无漏绘。1 批不透明与 2 批透明精灵，帧缓存 6 项、6,160 字节 |

**五维自审**

| 自审维度 | 核验结果 |
| --- | --- |
| 职责、确定性与成本 | 队列复用现有订单和费用，取消按操作代际处理。公开视野复用同一套按格增减和移动计数，通知不维护第二份设施列表。触发器按依赖和到期项处理，预算耗尽能定位到规则 |
| 初心与边界 | 正式包和独立测试覆盖层分开。触发、动作、状态和运动由原生 INI 组合。行动线与预警只读授权投影，公开发动不携带施法者或目标。标准表和扩展仅供离线核查 |
| 实际行为 | 逐项核对原程序与正式扩展，冲突见各批表格。维修按钮用普通扳手，工程师维修用带箭头扳手，保留手测决定。标定线与建筑染色分别做开关和取消对照 |
| 历史包袱 | 只保留 `skirmish-pack` 及其测试覆盖层。删除旧启动和测试路径。载员测试自行声明受检伤害，未恢复被淘汰的实战别名。规则指纹不匹配时拒绝旧录像，无旧版分支 |
| 操控与封装 | `YRIdentitySensor` 分开三类探测半径，`YRFixedMount` 封装固定炮轴换算，`YRRank` 分离首次加成和精英增量。失效命令、满额、缺图和切换观察方分别核验 |

**待验。** [真人清单](../roadmap.md#playtest-batch)中的两种模式、实际设备听感和连续操作尚待集中验证。远端 Windows/Linux `standard` 与 `full`、32 槽规模、触发器峰值订阅和全局超预算统计按候选提交另验。没有把本地离屏或地图转换测试标成远端或真人通过。

<a id="acceptance"></a>

## 完成条件

| 审查 | 关闭条件 |
| --- | --- |
| 可维护性 | 共用状态和事务，空闲无全量扫描，失败与取消可解释，证据能定位成本和首差 |
| 项目初心 | 每个新能力可由纯 INI 调用和回归。新增元逻辑有不可组合反例、别名排除、至少三类用途和最小接口 |
| 行为 | 两种模式中的每项适用规则有可观察正反例。明确标准化主表、正式扩展、Atomic 自选和历史差异 |
| 历史包袱 | 只保留当前配置与执行路径。旧输入的差异测试隔离在离线检查，不引入旧格式运行时 |
| UX 与封装 | 相同组合只定义一次。玩家能理解失败原因，作者能查到预设参数、源字段与验证场景 |

按 126 项名录、附属形态、地图预置、全局规则、武器、视觉和音频逐类核验。每行区分已登记、静态绑定、素材可用、实际行为、组合验证和真人状态。只有静态绑定的项目不能标成实际行为通过。剩余差异集中在[同一张表](../reference/vera-base-differences.md#priority-checks)，分别记录复现条件、判定依据和验证缺口。

**交接边界。** M10 在第 20 步冻结本地范围。[M10.5](../roadmap.md#m10-5-gap) 接续标准遭遇战与自由交战的其余差异，具体排期另定。AI 专属决策在 M11 结合 `aimd.ini` 验证。M12 验证任务与保存恢复，M13 验证联机权限与重连，M14 复用 M10 的原生素材清单，补齐整包依赖发现、离线转换和分发。
