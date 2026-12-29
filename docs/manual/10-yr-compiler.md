# YR 风格 INI 编译器

[说明书](README.md) · [字段索引](#字段索引) · [遭遇战包](../reference/testing-and-replays.md#atomic-pack)

> **适用范围**　[标准化 YR 主表与正式扩展](../milestones/m10-skirmish-acceptance.md#sources)是默认包的核对依据。`aimd.ini` 使用独立的 [vera-yr ai 四表编译](../milestones/m11-ai.md#如何运行)，整包、地图脚本和扩展方言的[离线迁移](../roadmap.md#m14)安排在 M14。下文只列当前支持的输入。

`vera-yr` 离线编译少量 YR 风格的增量修改，输出客户端可直接加载的 Atomic 包。例如，苏军可通过新注册的单位生产灰熊坦克变种，未填写的属性沿用模板。

[遭遇战包](../../crates/engine-client/scenarios/skirmish-pack/)有三个阵营。本章只介绍[编译器映射表](../../crates/engine-client/src/bin/vera-yr/catalog.ini)覆盖的盟苏子集。表外单位和特殊行为请使用[原生配置](01-getting-started.md)。不要将整份原版 INI 放入输入目录。增量编译不处理 Ares、Phobos、AI、战区或地图内联规则。独立的 [`vera-yr ai`](../milestones/m11-ai.md#离线生成与命令流测试) 读取同源完整表。配置 `[Roster]` 后同时输出对照用的 `ai.ini` 和正常开局使用的 `roster.ini`，共享编制、脚本与战术库。地图地块的离线转换另见[统一地块](02-entities-and-world.md#mixed-tiles)。

## 安装与使用

从源码构建时，在仓库根目录执行以下命令。单独分发时，将 `skirmish-pack` 整个目录 放在可执行文件旁边，或使用 `--base`。

```powershell
cargo build --locked -p engine-client --no-default-features --features app --bin vera-yr
$yr = "./target/debug/vera-yr"
& $yr --version
& $yr check --input crates/engine-client/tests/fixtures/vera-yr
& $yr build --input crates/engine-client/tests/fixtures/vera-yr --output MyMod-Build
```

将上例中的输入路径换成自己的 `MyMod` 目录即可。下列文件均可省略。空目录会生成基础包。

```text
MyMod/
  rulesmd.ini
  artmd.ini
  soundmd.ini
  atomic/
    rules.ini
    visuals.ini
    audio.ini
    sidebar.ini
    ui-layout.ini
  assets/
```

- 文件使用 UTF-8，可带 BOM。YR 节名和键名不区分大小写，分号开始注释。布尔值接受 `yes/no`、`true/false`、`on/off` 和 `1/0`。
- `check` 完成编译与检查后删除临时文件。`build` 还需要指定 `--output DIR`。输出目录应独立于基础包、输入和正版素材目录。
- `--format ini` 是默认值。可直接编辑生成的明文包。`--format vrules` 将规则替换为保留公开绑定的 `runtime.vrules`，仍需分发同目录的表现文件、视觉预设和开局配置。
- `--strict` 遇到警告时停止出包。`--assets DIR` 从指定的本机正版安装中检查生产图标、音频样本和随包提供的零售素材预设。作者自行提供的散装素材放在 `assets/` 中，按引用的文件名和相对目录存放。不要放入 MIX 档案或游戏安装目录。

### 在 CnCNet 中测试

先完成[启动器配置](../reference/testing-and-replays.md#cncnet-客户端配置文件设置)，退出上一局。执行上文的 `build` 后，指定 `-Pack` 同步生成包。省略 `-Pack` 会[重新安装仓库自带的包](01-getting-started.md#cncnet-自选图手测)。

```powershell
$cnc = '<CnCNet 客户端目录>'
.\scripts\sync-cncnet.ps1 -TargetDir $cnc -Pack .\MyMod-Build
Start-Process -WorkingDirectory $cnc -FilePath (Join-Path $cnc 'YRLauncher.exe')
```

在 **Skirmish** 中选图，开启基地并添加一个敌方电脑槽。测试本文示例时选苏军，建造战车工厂后查找 **Heavy Grizzly**，造价应为 1200。再用盟军开一局，确认该按钮没有出现。

## 修改现有对象

- `MTNK` 是灰熊的 YR 注册名和包内实体名，`GTNK` 是原图名。修改速度时会生成单独的移动器。
- 下面的盟军发电厂在满血时提供 300 点电力，造价 1000，正常建造用时 594 逻辑帧，变卖返还 500。低电时的生产行为仍由基础包决定。

**在 [rulesmd.ini](../../crates/engine-client/tests/fixtures/vera-yr/rulesmd.ini) 中** · 静态编译与无头运行

<!-- ini:source ../../crates/engine-client/tests/fixtures/vera-yr/rulesmd.ini -->
```ini
[MTNK]
Strength=450
Cost=850
Sight=9
Speed=8

[GAPOWR]
Power=300
Cost=1000
```

## 新增单位

### 让苏军生产灰熊的变种

- 将新 ID 填入 `[VehicleTypes]` 或 `[InfantryTypes]`。可以使用数字键或重复使用 `+=`。同一数字键只有最后一项生效。`+=` 用于新单位，不能占用已有名称。
- 编译器在基础包的同类模板中查找图像文件名。省略扩展名即可。只有一个匹配时才复制。新单位继承生产队列、行动能力、美术、战斗配置和声音。修改原单位的差异不会传给同批新增单位。
- 以下新车只在苏军战车厂显示，使用自己的生产按钮。省略 `Owner` 则沿用盟军战车厂。

**在 [rulesmd.ini](../../crates/engine-client/tests/fixtures/vera-yr/rulesmd.ini) 中** · 无头运行

<!-- ini:source ../../crates/engine-client/tests/fixtures/vera-yr/rulesmd.ini -->
```ini
[VehicleTypes]
+=MYTNK

[MYTNK]
Name=Heavy Grizzly
Image=GTNK
Strength=600
Cost=1200
Speed=5
Owner=Russians,Arabs,Africans,Confederation
```

### 新增动员兵、工程师和可部署步兵

- `RECRUIT` 可由双方训练。此例同时使用下文的 `NewSelect` 声音。
- `TECH` 继承占领和维修命令。`GUARD` 展开为 `GUARD_FormDeployed`，收起时变回 `GUARD`。请为展开形态以及 `GUARD_Train`、`GUARD_Deploy`、`GUARD_Undeploy` 三个技能留出名称。

**在 [rulesmd.ini](../../crates/engine-client/tests/fixtures/vera-yr/rulesmd.ini) 中** · 无头运行

<!-- ini:source ../../crates/engine-client/tests/fixtures/vera-yr/rulesmd.ini -->
```ini
[InfantryTypes]
3=RECRUIT
+=TECH
+=GUARD

[RECRUIT]
Image=CONS
Cost=100
VoiceSelect=NewSelect
VoiceMove=GIMove
Owner=Americans,Russians

[TECH]
Owner=Americans,Russians
Image=ENGINEER
BuildTimeMultiplier=.5

[GUARD]
Image=GI
Armor=flak
Strength=160
```

| 注册表 | 基础包的 `Image` | 可复制的模板 |
| --- | --- | --- |
| `InfantryTypes` | `GI`、`CONS`、`ENGINEER` | 美国大兵、动员兵、工程师 |
| `VehicleTypes` | `GTNK`、`HTNK`、`FV`、`HTK` | 灰熊、犀牛、多功能步兵车、防空履带车 |

美国大兵的注册名和包内实体名都是 `E1`，原图名为 `GI`。动员兵使用 `E2` 和原图 `CONS`。此工具的 `SENGINEER` 是 `ENGINEER` 的别名，原生包中不同阵营的工程师仍有独立定义。矿车、基地车和建筑只能修改已有对象。首版不新增战机、舰船或其他特殊单位。具体别名、国家和倍率见[映射表](../../crates/engine-client/src/bin/vera-yr/catalog.ini)。

## 字段索引

### rulesmd.ini

| 键 | 类型与效果 |
| --- | --- |
| `Name`、`UIName` | 生产按钮文字和本地化键。找不到翻译时使用文字。 |
| `Image` | 已有单位的图像名。新增单位先用它推断模板，再用 `artmd.ini` 指定自制图像。 |
| `Strength`、`Armor`、`Sight` | 正整数生命值、包内已有护甲名、非负整数视野。部署步兵的两种形态同步修改。 |
| `Cost`、`BuildTimeMultiplier` | 有生产技能的对象使用正整数造价和正数工时倍率，可写 `.5`。标准工时按 54 段计算。每段帧数为 `造价 × 0.63 × 倍率 ÷ 54` 向下取整，限制在 1 到 255 帧。可在原生补丁中直接指定总帧数。工具按生产技能所属预设的 `Map.Product`、`Map.Cost` 和 `Map.Frames` 找到对应字段。灰熊、犀牛、围墙的默认倍率分别为 1.5、1.3、3，其余为 1。建筑退款为造价的一半，向下取整。 |
| `Speed`、`ROT` | 原版移动单位的速度和转向参数，每点分别按每帧 1/64 格与 1/256 圈换算为 `SpeedPerTick`、`TurnSpeed`。已有地面驾驶预设时沿用 `GroundTravel.Speed`、`GroundTravel.TurnRate` 简写。 |
| `Power` | 电厂使用正数，耗电建筑使用负数。填 0 可清零。按现有预设修改，不能用此键改变建筑的供需角色。 |
| `AircraftTypes` 的 `Owner`、`RequiredHouses`、`ForbiddenHouses` | ORCA 和 BEAG 只接受目录中核对过的国家集合。改变限制会报告差异，禁止退化为阵营通配。修改生产成本同步影响克隆体的经验门槛。 |
| `Owner` | 适用于可复制的步兵和车辆。逗号分隔的国家按阵营选择生产建筑，填写两方国家即可双阵营生产。 |
| `VoiceSelect`、`VoiceMove` | 选中和移动语音。引用包内声音或本次注册的声音。 |

盟军国家为 `Americans,Alliance,French,Germans,British`。苏军国家为 `Russians,Arabs,Africans,Confederation`。同一阵营共用工厂，填一个国家即可。

### artmd.ini

- 在对象节中设置 `Cameo`、`Image`、`Shadow` 或 `NoShadow`。`Voxel` 必须符合模板类型。建筑的 `Foundation` 采用 `宽x高`，改变的是实际占地。
- `Sequence` 引用步兵动作表。每项依次填写起始帧、单方向帧数和方向间隔。可用动作见 [YRWalkStyle](../../crates/engine-client/scenarios/skirmish-pack/yr-core/visuals/projectiles.ini)。只改某个单位时，给它指定独立的表名，其余动作沿用模板。

**在 [artmd.ini](../../crates/engine-client/tests/fixtures/vera-yr/artmd.ini) 中** · 静态编译

<!-- ini:source ../../crates/engine-client/tests/fixtures/vera-yr/artmd.ini -->
```ini
[RECRUIT]
Cameo=GIICON
Sequence=RecruitSequence
Shadow=yes

[RecruitSequence]
Walk=8,6,6
```

### soundmd.ini

- `Sounds` 使用空格或逗号分隔样本。`Control=random` 随机选择一个，`all` 使用整组。`Priority` 接受 `Lowest`、`Low`、`Normal`、`High` 和 `Critical`。`Limit` 范围为 1 至 256。
- 新声音的调度时长默认为 60 逻辑帧。需要调整时，在 `atomic/audio.ini` 的同名 `[Sound:NewSelect]` 节设置 `Duration`。

**在 [soundmd.ini](../../crates/engine-client/tests/fixtures/vera-yr/soundmd.ini) 中** · 静态编译与选中事件验证

<!-- ini:source ../../crates/engine-client/tests/fixtures/vera-yr/soundmd.ini -->
```ini
[SoundList]
+=NewSelect

[NewSelect]
Sounds=$igisea $igiseb
Control=random
Priority=High
Limit=2
```

## 原生补丁与差异报告

- 最后按节名和键名应用 `atomic/` 下的同名原生文件。请使用 [Atomic 语法](01-getting-started.md)，保留大小写。补丁不允许重复节、重复键或 `[#include]`。直接覆盖一个原生键时，相关键不会再次按 YR 规则推导。
- `report.md` 适合逐项核对，`report.json` 的 `entries` 包含来源文件、节、键、值、行号、处理结果和目标。`overridden` 表示后面的同名设置已取代这一行，`override` 表示覆盖已有值。
- `approximate` 表示已近似转换。例如修改建筑主体图像时，独立装饰层仍使用原图。`warning` 表示该项被跳过。模板缺失或存在多个候选时，检查注册表和基础包图像，避免两个可复制模板使用相同文件名。未知字段可移到相应的原生补丁中改写。
- 无法解码、非法数值、名称冲突、无效引用和原生编译错误会终止构建。请按终端提示修改输入。失败不会替换上次成功的包。
- 输出目录包含 `.vera-yr.json`，用于识别生成文件。直接修改过生成包时，换一个输出目录，或把手工修改整理到原生补丁后另行构建。

[← 预设与实例](09-presets-and-examples.md) · [说明书目录](README.md)
