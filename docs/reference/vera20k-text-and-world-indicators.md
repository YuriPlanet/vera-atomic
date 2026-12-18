# VERA Atomic 与 VERA 20K 表现差异审查（五）：文字字体、本地化与战场辅助指示

> **持续审查文档・第五册**
> 查证日期：2026-12-18。基线同
>
> [第一册](vera20k-ui-mouse-differences.md)
>
> ：
>
> `vera-atomic`
>
>
>
> `main`
>
>  @
>
> `23ee3fc0`
>
> ，只读参考
>
> `vera-mod-base`
>
>  @
>
> `2b49b6823`
>
> 。本册补查前四册没有展开的文字排版、多语言本地化、战场范围 / 感应指示圈、选中建筑状态标签与特殊连线，并复核几项容易误报为缺口的现有实现。UI / 鼠标见
>
> [第一册](vera20k-ui-mouse-differences.md)
>
> ，渲染与音视频见
>
> [第二册](vera20k-world-presentation-differences.md)
>
> ，终局与对局管理见
>
> [第三册](vera20k-hud-gameplay-differences.md)
>
> ，外部适配与边界见
>
> [第四册](vera20k-boundary-and-open-items.md)
>
> 。

## 0. 方法与口径



* 全部结论来自两仓源码、INI 与仓内文档的静态只读比对，**未新跑实机、离屏截图或双进程对照**；需要运行确认的项统一列在 §6。

* 本文件只写仓内相对路径；Base 路径写作 `vera-mod-base:<仓库内路径>`。

* 本册先复核后下结论：§7 的 “对等 / 易误报” 项**不要**再登记为缺口。

### 一眼结论



| 级别               | 结论                                              | 分类               | Atomic 现状                                                                                                                                                                                                                                                             | VERA 20K 参考                                                                                                                                                                                                                                           |
| ---------------- | ----------------------------------------------- | ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **P1（字体 / 本地化）** | **文字引擎只有位图字与单字符 TTF 回退，没有成形、Bidi、换行、缩字与内置多语字库** | 表现基础设施           | `sidebar_render.rs` 按字符独立输出：ASCII / 有字形的走 6×8 位图或 `Font=` 指定的 TTF，非 ASCII 在 Windows 尝试系统 `msyh.ttc`/`simsun.ttc`，Linux 无 `Font=` 即回退方框；`Strings` 单行上限 128 字符、拒绝控制字符（含换行）；长文本靠 `ClippedText` 裁剪；无阿拉伯 / 泰文等连写整形、无 RTL/Bidi、无自动换行 / 压缩拟合                                 | `render/bit_font.rs` + `render/text_engine/` 用 `parley` 做整形、Bidi、断行、回退字体，GAME.FNT 字形按原像素格补齐缺字，后接随仓 Noto 多语字体（Latin/Greek/Cyrillic、Arabic、Hebrew、Thai、全部主要印度文字、CJK）；有 `Fit` 三档压缩拟合与 `shell_text` 对齐 / 换行 / 裁切                                          |
| **P2（本地化）**      | **没有语言目录、占位 / 复数规则与语言切换，跨平台字体依赖系统**             | 产品化 / 可访问性       | 只有可选 `strings.ini` 的 `[Strings]` UTF-8 覆盖层叠在 CSF 上，供场景 / Mod 替换单个标签；无随仓翻译、无语言选择、无 `{name}` 参数替换与 CLDR 复数、无 RTL、无语言级 CSF / 字幕 / 图标名覆盖；Windows 以外依赖手动 `Font=`，中文字体从系统取                                                                                                  | `i18n/` 自带 11 套语言（`ar/de/en/es/pt-BR/ru/sv/th/tr/vi/zh-CN`），支持 `{name}` 占位、CLDR 复数形式、英语兜底、按系统语言自动选择或 `[VERA] Language=` 切换、设置目录热重载、伪语言漏译 / 溢出检查、`--check-language`、语言自带的 `.subtitles.txt`/`.cameos` 图标名翻译，以及用 `GUI:`/`NAME:` 项覆盖所选语言的原版 CSF           |
| **P1/P2（范围圈）**   | **没有径向范围 / 感应 / 超武指示圈**                         | 世界反馈缺口           | 放置建筑只有蓝图半透明虚影（合法白、非法红）和格位合法性高亮；`AttackFar` 只用攻击范围决定光标状态；未发现建筑 / 单位感应范围圈、建筑放置范围圈、已挂载超武范围圈与 `LineMultiplier` 同心圈                                                                                                                                                        | `app/presentation/radial_indicators.rs` + `render/radial_indicator.rs`：选中建筑按传感器范围画本阵营色脉动椭圆圈（可带射线 / 同心扩散），选中可动单位按移动径向范围画圈；放置建筑时按待放对象的感应 / 武器范围画脉动圈并替换超武圈；已选中超武按 `Range` 与 `LineMultiplier` 画多圈（上限 64 圈的外部脉冲）；受 `UnitActionLines` 开关控制                  |
| **P2（建筑状态）**     | **选中建筑时无世界状态文字与 “已揭示产物” 图标**                    | 世界反馈缺口 / 依赖生产与间谍 | 未发现主工厂 / 已揭示产物状态，也未发现在选中建筑上方绘制 `Primary`/`Power`/`Fake`/ 资金等状态文字或产物 cameo；现有的是血条、血条边角括号、维修 / 断电 Badge 和生产格                                                                                                                                                            | `app/presentation/ui_overlays.rs::build_building_status_instances`：选中工厂且已揭示当前产物时在建筑投影点画产物 cameo（间谍揭示可画敌方替代 cameo），否则画状态文字：原版的 `TXT_PRI`/`TXT_PRIMARY` 或 `TXT_POWER_DRAIN2`（“Power/Drain” 双行），Ares 下的 `TXT_FAKE` 与储藏建筑资金文字；共用电条 / 维修等覆盖层，颜色取本阵营色并带黑底描边 |
| **P2（连线 / 飘字）**  | **无心灵控制 / 捕获牵引线与 Ares 赏金飘字**                    | 依赖未接玩法           | 无 `capture_manager`/`MindControlLink` 与 `BountyText` 仿真状态或表现；心控、生物反应炉 / 奴役 / 战斗要塞等捕获链与赏金玩法尚未接，因此无对应线 / 飘字                                                                                                                                                             | `control_links.rs` 为捕获管理器到每个被捕获对象画 32 段折线、3×3 端点方块与中点抬升弧，颜色按阵营色向白脉动；`flying_credits.rs` 为 Ares 赏金 / 资金显示画 `+$N` 绿 / `-$N` 红飘字，75 个合成帧内逐帧上移 1px、受可见性门控                                                                                                 |
| **—**            | **电条、血条括号、弹药 / 载荷 Pip 与震屏并非缺失**                 | 对等 / 易误报         | 侧栏 `CounterBar` 已有 `PulseTicks=3`、`FlashFrame=4`、`FlashSteps=10`、3px 竖格、Supply/Demand/Reserve/Demand 帧；血条支持按模板配 `BracketLevels` 边角括号；`Pips` 通用支持 Counter 与 Passengers，实战包已用 `YRResourceRow`/`YRAmmoRow`/`PassengerFrame`；炮击震屏由 `Impact.ShakeX/Y` + `ViewportShake` 实现 | Base `PowerBarAnimState` 同样是分段电条（绿 / 黄 / 红三段、10 次闪、滑动计时），但分段切换 / 闪烁计时为原生 16ms 桶语义；选中建筑括号为原生 10+11 角标线段；`PipScale=Ammo/Passengers/MindControl/Spawn` 与 Ares 乘客 / 吸收仓 Pip 更细。两边是机制与边界差异，不应写成 “没有电条 / 括号 / Pip / 震屏”                                     |



***

## 1. 文字引擎与字体（P1）

### 1.1 Atomic：位图为主，单字符 TTF 补非 ASCII



* `crates/engine-client/src/sidebar_render.rs`：


  * `measure_scaled_text()` 与 `append_sidebar_impl()` 按 `text.chars()` 逐字符累加宽度、逐字符生成矩形字形；没有整段文本的整形、Bidi 重排或跨字符排版步骤。

  * 字形来自 `sidebar_render/font.rs` 的位图 / 本地字体：ASCII 或当前字形表能处理的走 6×8 位图（支持 1×/2×）；非 ASCII 才进入 TTF 分支；无字形时绘制 “可见方框” 而非消失。

  * `SidebarDraw::Text` 与 `SidebarDraw::ClippedText` 是最终 DTO；后者只做矩形裁剪，不做按框换行或压缩字宽。

* `crates/engine-client/src/sidebar_render/font.rs`：


  * 仅 `ab_glyph` 取单个 char 的轮廓并栅格化到固定约 12×11×scale 单元；`scale` 只接受 1 或 2 做缓存键；

  * 自选字体来自 `[Sidebar] Font=` 指向场景内文件；未配置时仅在 Windows 查 `WINDIR/Fonts/msyh.ttc`、`simsun.ttc`；Linux 注释明确要求通过 `Font=` 提供；

  * 因此拉丁 / 数字 / 基础中文在 Windows 可读，但阿拉伯文连写与 RTL、泰文上下标记组合、印度文字形变形、混合脚本 Bidi 不成立；非 Windows 不配字体时基本只有方框。

* `crates/engine-client/src/sidebar/strings.rs`：


  * `StringTable` 为 CSF 之上叠一层 `[Strings]` UTF-8 文本；键大写归一，值 trim；

  * 单条查询若为空、超过 `MAX_UI_CHARACTERS=128` 或含任意控制字符（含 `\n`/`\t`）则跳过该来源回退下一层；所以翻译串不能靠换行排版，长翻译会直接被裁剪；

  * 没有占位符替换函数、复数分类、语言列表或切换状态。

### 1.2 Base：统一整形文本引擎 + 多语字库



* `vera-mod-base:src/render/bit_font.rs`、`vera-mod-base:src/render/text_engine/mod.rs`：


  * `parley` 负责整形、Bidi 排序、断行与回退字体，布局以 800×600 原生像素为基准，与绘制缩放解耦并缓存；同一布局可服务不同缩放；

  * GAME.FNT 以 “像素方块轮廓字体” 进入同一字体栈，GAME.FNT 缺掉的字母由 `fnt_fill` 按其风格补画；其后依次回退到随仓 Noto 字体；

  * `text_engine/fonts.rs` 与 `render/fonts/README.md` 列明随仓字体：`NotoSans-VF`、ArabicUI、Armenian、Bengali、Devanagari、Ethiopic、Georgian、Gujarati、Gurmukhi、Hebrew、Kannada、Khmer、Lao、Malayalam、Myanmar、Oriya、Sinhala、Tamil、Telugu、Thai、`NotoSansCJKsc` 与 `Unifont-CJK-15.bin`，全部按 SIL OFL 保留许可证；

  * 所有字形（包括 GAME.FNT 与缩放后的）按原生网格逐像素（硬像素）栅格化到共享图集，保持原版点阵观感；

  * 对超长文本提供 `Fit` 三档压缩字宽（100%、72/82%、62.5/82%）后才裁剪；`render/shell_text.rs` 处理位标志对齐、逐行水平对齐、垂直居中、换行、scissor 和 `max_height` 截断。

* `vera-mod-base:src/render/text_engine/web_fonts.rs` 另说明浏览器版按需拉取字体，桌面安装版从语言目录读取其余字体；与 Atomic 依赖系统字体形成对比。

**判断**：这不是 “原子没有中文”——Windows 有系统字体回退且有 CJK 单字测试（`#[ignore]`）。真正的 P1 是**跨平台字形、复杂脚本、Bidi 与长文本自适应排版能力**缺失；对纯英文 / 中文固定短标签的当前实战包，日常观感影响较小，但任何 Mod 多语言翻译或长名称都会暴露裁剪与方框。



***

## 2. 多语言目录与本地化（P2）



| 维度        | Atomic                                                                            | Base                                                                                                        |
| --------- | --------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| 字符串来源     | 可选 CSF 根底 + 场景 `strings.ini` 覆盖；`MAX_STRING_INI_BYTES=1MiB`、最多 8,192 条；注释仅为 `;` 行 | `i18n/vera20k.<tag>.ini` 编译内嵌（安装版可按目录拆出）+ 设置目录同名文件覆盖 / 新增；UTF-8；`[Language] Name=` 与 `[Strings]`；`;` 仅行首为注释 |
| 语言与切换     | 无语言列表、无选择入口；同一场景固定用当前 `strings.ini` 与 CSF 语言                                      | 随仓 11 套语言；玩家可选，未选时跟随系统首选语言；`[VERA] Language=` 持久化；设置目录改动可触发目录重载                                             |
| 动态文本      | 无通用占位 / 复数 API；占位与拼接由各控件自行 `format!` 组装，切换语言后语序不能由翻译者调整                           | `{name}` 等占位可任意调序；带计数的文本按 CLDR `zero/one/two/few/many/other` 选行；英语永远作为缺项兜底                                  |
| 漏译 / 溢出检查 | 无；空 / 超长 / 控制字符项静默回退                                                              | 伪语言把所有可见文本替换成带重音的探针串，用于发现未走目录的硬编码和放不下的翻译；提供 `--check-language <file>` 列出未翻译键                                |
| 词典覆盖      | 只能覆盖自身 UI 查询；是否映射原版 CSF 由场景自己决定                                                   | 语言文件的 `GUI:`/`NAME:` 等键可在 `apply()` 中替换游戏字符串表，让所选语言统一覆盖原版界面和单位名                                             |
| 随语言附带表现   | 无                                                                                 | `.subtitles.txt` 影片字幕、`.cameos` cameo 名称表随语言文件加载                                                            |
| RTL       | 无；无 Bidi 重排                                                                       | 依据文本是否以 RTL 字母为主自动切换右对齐阅读，但保留原版布局不镜像，文字留在原框一侧；字体栈负责 Arabic/Hebrew 连写                                        |

**判断**：Base 的本地化是完整产品功能，Atomic 目前只有 “Mod 可覆盖标签” 的底层入口。若 Atomic 的定位是面向外部启动器 / 多语玩家的局内引擎，至少需要把**语言文件格式、占位 / 复数规则、语言级字体与 RTL 策略、基础 UI 标签外部化**做成通用 INI 机制；不建议为了抄语言表而引入运行时读原版规则文件（与原生 INI 合同冲突）。这项工作应与 §1 的文本引擎升级同批做，单独换字体无法解决长翻译与复数。



***

## 3. 径向范围 / 感应 / 超武指示圈（P1/P2）

### 3.1 Base 的完整能力

`vera-mod-base:src/app/presentation/radial_indicators.rs` 与 `src/render/radial_indicator.rs` 分四类：



1. **选中建筑**：对每个选中且在线的人类玩家建筑，若模板带径向指示且传感器 / 武器范围 `GetSensorRange > 0`，以建筑投影点为中心画阵营色椭圆圈；普通建筑画带射线 / 淡出，同心型建筑画外圈明暗脉动 + 向内扩散内圈（`time_ms >> 1 & 0x3ff`）；与是否开启 `UnitActionLines` 无关。

2. **选中可动单位**：对拥有 `mobile_radial_range` 的人类玩家单位画同款范围圈，用来显示 Ares 等来源的移动径向范围（如移动探测 / 干扰）。

3. **建筑放置**：`armed_building` + 光标格存在时，按待放对象的传感器 / 武器范围画放置圈，使用持续 `RangePulse`（相位 0..100，每次合成步进 ±10，端点反弹）与 `LineMultiplier`；此时替换超武圈。

4. **超武瞄准**：`armed_super_weapon` 且 `Range > 0` 时画超武范围圈；`LineMultiplier > 1` 时以 `Range / Multiplier` 为步长画同心内圈，总圈数超 64 时整组省略而外层脉冲继续推进；受 `UnitActionLines` 开关门控。

另外 `vera-mod-base:src/render/radial_indicator.rs::radius_pixels` 把世界半径换算为屏幕像素并做截断 / 溢出保护；椭圆线走共享 `surface_line` 深度 / 混合管线，受战术视口裁剪。

### 3.2 Atomic 现状与差距



* `crates/engine-client/src/window/visuals/blueprint_preview.rs`：建筑放置只有锚点处的半透明（0.5）虚影，合法白色、非法红色，`ignore_fog`、不可拾取；`window/sidebar/mod.rs::footprint()`、`sidebar_render.rs` 和 `loop_events/redraw.rs` 负责合法格位的侧栏 / 高亮预览。

* `window/controls/feedback/pointer.rs`：唯一和范围相关的是 `AttackFar` 光标 —— 取选中对象所有 `SearchArea.Radius` 最大值，与光标格中心距离比较，超出则切换光标；它**不画任何圈**。

* 全仓未发现 `LineMultiplier`、`sensor_range`/`radial` 绘制或对应显示配置键；选中的感应建筑、带移动探测的单位、待放建筑的探测 / 攻击范围、超武瞄准范围都没有世界内范围反馈。`window/controls/overlay.rs` 只有点击下令后的 500ms 落点扩散环，不是持续范围圈。

**判断**：选中传感器 / 雷达建筑或超武时看不到圈会影响规划，但超武、心灵感应、移动探测多数属于 M10-5 后续玩法，必须先保证仿真侧可读取对应范围，再由表现层统一生成径向指示。**建议做一个通用的世界范围圈数据源与绘制器**（半径、颜色、淡出 / 射线、同心线数、脉冲相位），由模板 / 能力 / 放置 / 瞄准状态产出，而不是给每个玩法写特例。



***

## 4. 选中建筑状态标签与产物揭示（P2）

### 4.1 Base：选中建筑的第二种信息通道

`vera-mod-base:src/app/presentation/ui_overlays.rs::build_building_status_instances`：



* **已揭示产物 cameo 优先**：选中建筑且其当前产物对观察者已揭示（含间谍渗透获得的 `RevealProduction`）时，在建筑投影锚点画产物 cameo（60×48 PCX 或 SHP 居中裁剪）；若本阵营对该产物显示替代 cameo，则用替代图。此时不画状态文字。

* **状态文字**（选中且无 cameo）：


  * 无 Ares 的原生分支：本方且建筑是主工厂 → `TXT_PRI`（1 格基底）或 `TXT_PRIMARY`；否则若建筑带动电且不是主工厂 → `TXT_POWER_DRAIN2`（“Power = 输出 / Drain = 消耗” 双行）；非本方不显示。

  * Ares 分支叠加：`Fake=` 假建筑显示 `TXT_FAKE`；有 `Storage=` 且是间谍 / 观察者视角显示 `TXT_MONEY_FORMAT_1`（当前可用资金）；主工厂阵营显示 `TXT_PRIMARY`。

  * 字体颜色取建筑所属阵营色（经原版 RGB565 量化），黑底矩形 + 1px 阵营色描边；文字整体按战术视口裁剪并做粗范围剔除；同帧该建筑还可叠加超武计时行与便利帮助行，按行高向下排。

* 依赖状态：主工厂身份（`is_primary_factory`）、已揭示产物、`spy_reveals_production`、存活资金与阵营电收支，均从仿真只读快照取用，不写仿真。

### 4.2 Atomic：没有世界状态文字与产物模型



* `crates/engine-sim/src/` 中未发现 `primary_factory`/`is_primary_factory`、`RevealProduction`、建筑产物揭示或主工厂切换状态；生产由通用 `[Ability:*]` + 队列处理，没有 “主工厂标记” 概念。

* `crates/engine-client/src/window/visuals/` 只有血条、徽章（`Badge:Veteran/Elite/TimedCharge`、维修 / 断电图标）与选择括号，没有选中建筑上方状态文字或 cameo 的绘制路径；`scenarios/skirmish-pack/visuals/` 也未配置 `Primary`/ 产物状态 Badge。

* 现有生产实际进度 / 备注在侧栏 cameo、提示框与只读 `inspector` 中，不能替代 “选中哪座建筑 / 哪座是主工厂 / 这座建筑在造什么” 的世界内就地提示。

**判断**：这是原版从第一局就可见的反馈，但 “已揭示产物 cameo” 依赖间谍渗透与间谍图标规则，“Primary” 依赖主工厂选择。建议先定一个通用接口：模板 / 状态 → 可选世界标签（文本键、参数、颜色）与可选揭示产物图标；先补原版基础的 “Primary / Power” 与产物 cameo，再把 Fake/Money 等 Ares 项挂到同一接口。不要在世界层硬编码阵营 / 单位名。



***

## 5. 特殊连线、飘字与 Pip 语义

### 5.1 控制 / 捕获连线

`vera-mod-base:src/app/presentation/control_links.rs` 与 `ui_overlays.rs` 的 `capture_links`：



* 每次合成对仍然存活且拥有 `capture_manager` 的对象，或作为其他对象控制者的单位，取其 `capture_links()` 坐标列表；按对象访问次序作图。

* 每条连线：3×3 不透明端点方块 + 32 段 1px 实线弦，中间抬升高度按 `512 * (1 - ((i - 16)/16)^2)` 做抛物线；颜色取控制器所有者的阵营 RGB 并随墙钟向白色插值闪烁。

* Atomic 的全仓没有 `capture_manager`/`MindControlLink` 仿真组件与画面连线；当前 M10-5 心控、生物反应炉 / 奴役 / 战斗要塞等捕获玩法尚未接入，因此该表现应作为这些玩法的验收项一起做，而不是单独画假线。

### 5.2 Ares 赏金 / 资金飘字



* Base `vera-mod-base:src/app/presentation/flying_credits.rs` 消费仿真给出的 `BountyText`（坐标、金额、对象 id），先按观察者可见 / 隐形 / 伪装与黑幕门控，再生成 `+$N`（绿色 `[0,255,0]`）或 `-$N`（红色 `[255,0,0]`）文本；寿命 75 个合成帧，每合成帧上移 1px，无淡出；`i32::MIN` 用 wrapping abs 防溢出。

* Atomic 未发现 `BountyText`、赏金伤害来源或浮字表现；属于 M10-12/Ares 选配，当前包未配置赏金，不计当前普通遭遇战缺陷。Base 的 `TalkBubble` 已在第二册列出，不重复。

### 5.3 Pip 体系复核（避免误报）



| Pip 语义                 | Atomic                                                                                                            | Base                                                                           |
| ---------------------- | ----------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------ |
| 资源 / 矿车 / 奴隶矿车         | `[Pips:CMIN/HARV/SLAV]` + `YRResourceRow`，按 Counter 分档填充，`Slots=3` 可调                                             | 对应 `PipScale=Passengers`/Cargo 绘制                                              |
| 弹药 / 装填                | `[Pips:ORCA/BEAG]` + `YRAmmoRow`，按弹药 Counter 分档，满 / 空 / 耗尽隐藏                                                      | `PipScale=Ammo`，按 `Ammo=` 逐发填充，空槽不画空框；弹尽与装填时钟在便利帮助行显示                          |
| 运输 / 驻军 / 乘客           | `Pips` 的 `PassengerFrame` + `PassengerFrame.<Template>`，读 `container_slots()`，容量来自 `Container.Capacity`，支持每类乘客不同帧 | `PipScale=Passengers`，按乘客占用格数与 `Passengers.BySize=` 填格，Ares 可递归嵌套与吸收仓          |
| 心控过载 / 航母舰载机 / 生物反应炉吸收 | 仿真尚无心控者计数、`spawn_manager` 舰载机队列或生物反应炉吸收关系，无对应 Pip 数据；`Pips` 只有 Counter 与 Passengers 两种来源                          | `PipScale=MindControl` 显示已捕获数与过载格；`PipScale=Spawn` 显示航母舰载机槽；Ares 吸收仓按驻留乘客画 Pip |

**判断**：不要写 “Atomic 没有血条 / Pip 或没有弹药 / 载荷 Pip”。弹药、资源、运输三类经通用 Counter/Passenger 机制已能覆盖当前包；真正缺的是随未接玩法绑定的心控过载、舰载机槽与吸收仓 Pip 语义。若实现这些玩法，应扩展同一 `Pips` 模型的只读事实来源，而不是为每个单位写渲染分支。



***

## 6. 建议行动与验证清单



1. **文本引擎升级（P1，独立 PR 可做）**：在 `sidebar_render` 和 `ui_canvas` 之上抽出统一文本布局层（整形 / 断行 / 对齐 / 压缩拟合 / 像素网格栅格化），随包放入开源多语覆盖字形或明确外部字体方案；保持 ASCII 与原版位图一致。验收：中文 / 英文 / 阿拉伯文 / 泰文样例，长翻译在固定框内先压缩后裁剪，混合 RTL/LTR 段落阅读方向正确，非 Windows 无系统字体也能显示。

2. **语言文件与标签外化（P2，与 1 配合）**：定义 Atomic 自己的语言文件约定（唯一 `[Strings]` 或 `[Language]` 节 + Atomic 键前缀），支持 `{name}` 占位与可选计数形式，提供随系统语言选择的环境变量 / 启动参数；把核心 UI 文案从代码与英文默认表抽出，但不新增运行时读取原版 `rulesmd.ini`/CSF 之外的旧规则入口；保留现有 `strings.ini` 作为场景覆盖。

3. **径向指示圈（P1/P2，随玩法分阶段）**：先做通用范围圈绘制（阵营色椭圆、淡出 / 射线、同心倍数、脉冲相位、世界到屏幕半径换算与裁剪）；优先接已存在范围数据的放置与选中建筑（若传感器数据可得），超武圈与移动探测圈随 M10-5 接入；增加 `UnitActionLines` 等价开关。

4. **选中建筑状态与产物图标（P2）**：先补生产主工厂标记与产物揭示（含间谍）仿真只读事实，再接统一世界标签绘制；复用现有 house 色 / 黑底边 / 文字裁剪，不再新增独立绘制系统。

5. **验证清单（尚未执行）**：

* 字体：1920×1080 与 1280×800 下，中文 / 英文 / 阿拉伯文 / 泰文 / 俄文 / 长德文标签在 256 宽侧栏与按钮上的换行 / 压缩 / 裁剪；无系统字体环境（Linux）运行；`strings.ini` 超 128 字符、含换行 / 控制字符的拒绝与回退。

* 范围圈：选中传感器建筑、选中移动探测单位、放置建筑（合法 / 非法格）、已装填超武；切换 `UnitActionLines`；暂停与变速（15/30/60 TPS）下脉冲相位是否只跟表现时钟；同心圈 `LineMultiplier=2/5/15` 与超 64 圈预算。

* 建筑状态：选中主工厂与普通电厂、选中正在造兵的工厂（普通视角 / 间谍揭示视角）、假建筑、储藏建筑；观察者 / 盟友 / 敌方可见性门控；叠加超武计时与维修行时的行距、裁剪和翻边。

* 控制连线与飘字：心控 / 奴役 / 要塞 / 生物反应炉接入后的端点位置、抬升抛物线、阵营色闪烁与黑幕下消隐；赏金正负飘字 75 帧寿命和观察者可见性。

* 回归复核：同一镜头下 Base 与 Atomic 的侧栏电条（3px 分段、闪烁 10 步、垂直方向）、选中建筑边角括号、炮击震屏（Base 合成后中央矩形平移 vs Atomic 世界镜头偏移）逐帧截图对比，确认差异属于预期设计而非缺陷。



***

## 7. 对等与易误报清单（复核以免重复排期）



1. **中文 / UTF-8 并非完全缺失**：Atomic 有 CSF + `strings.ini` UTF-8 覆盖、`[Sidebar] Font=` TTF 指定与 Windows 系统 CJK 回退；缺的是完整整形 / Bidi / 换行缩字、跨平台内置字库与语言目录，不要写成 “Atomic 不支持中文”。

2. **侧栏电条已存在**：实战包 `ui/allied.ini`、`ui/soviet.ini` 的 `AlliedPowerBar`/`SovietPowerBar` 是 `CounterBar`，有 `PulseTicks=3`、`FlashFrame=4`、`FlashSteps=10`、3px 段高、Supply/Demand/Reserve/Demand 帧；`sidebar/layout/power_meter.rs` 只是通用 `[PowerMeter]` 备用横条，不代表实战电条是静态的。与 Base `PowerBarAnimState` 的 16ms 桶 / 三色段迁移算法不同，需手测对照而非记为 “缺电条动画”。

3. **选中建筑边角括号已存在**：`visuals/config/insignia.rs` 的 `Slots=Edge`/`BracketLevels` 与 `window/visuals/gauges.rs`/`gauges/brackets.rs` 已支持按建筑模板配置 SHP 边角括号，实战包 `HealthBar` 为多座建筑设置了 `BracketLevels`；Base `selection_brackets.rs` 是原生 10+11 段短线绘制，两者外观不同但不是 “没有选中括号”。

4. **炮击震屏已存在**：Atomic `visuals/config/impact.rs` 的 `Impact.ShakeX/Y` + `Impact.Radians` 驱动 `window/display.rs::ViewportShake` 移动镜头，HUD 像素锚定不跟着抖（有测试 `shake_moves_world_but_keeps_pixel_anchored_hud_stable`）；Base 的 `screen_shake.rs` 在合成完整中央矩形后整体平移，叠加在战术区上的文字 / 光标也在其中。不要写 “Atomic 无震屏”；差异是合成层级，手测再决定是否统一。

5. **伤害 / 资源 / 运输 Pip 已覆盖**：见 §5.3；不要写 “无弹药 Pip / 无载荷 Pip”。只有心控过载、舰载机槽、吸收仓这类未接仿真状态没有数据源。

6. **维修 / 断电图标已有**：`YRRepairIcon`/`YRPowerIcon`、维修扳手 / 断电图标与定时炸弹静态帧已接入；§4 缺的是世界状态文字与已揭示产物 cameo，不是这些 Badge。

7. `TalkBubble`**、心控 / 捕获连线、Ares 赏金飘字、间谍图标、雷达 / 语音信标**：第二册已归类为依赖 M10/M12 的玩法；本册只补足源码定位与验收口径，不重复排期。

8. **Base 的聊天翻译（**`ui/chat_translation.rs`**，14 种聊天语言）**：依赖聊天系统，Atomic 尚无局内聊天（第一册 P0），不单独列为表现缺口，待聊天底座落地后再评估。



***

## 8. 后续分册

前七册已覆盖：局内 UI / 鼠标（第一册）、世界渲染 / 音视频（第二册）、终局 / 战绩 / 对局管理（第三册）、外部适配与总表（第四册）、文字本地化与战场辅助指示（第五册）、小地图 / 战术雷达专题（[第六册](vera20k-minimap-differences.md)）、鼠标输入与光标专题（[第七册](vera20k-mouse-input-differences.md)）。剩余可继续静态审查并后续追加的主题：



* **建筑 / 单位动画细节与投影顺序**：如 `voxel_pose`/`building_transform` 对照 Base `building_anim`/`vxl_native`/`voxel_image_cache` 的逐图差异，桥坡与高台建筑抬升；

* **地图工具与离线转换的用户可见报告**：地图审计、转换警告 / 未绑定对象在客户端的呈现与退出码；

* **Base 新增而非原版的表现**：`VERA.INI`/`verax.md` 中未覆盖的选配项与独立工具（不包含已归 M11-4 的 `SmoothSidebar`/`HdRadar`/`ColorVisionMode`/`RelationColors`/`HealthBars` 等已知项）。



***

## 修订记录



* 2026-12-18：建立第五册；固定 Atomic `23ee3fc0` / Base `2b49b6823`；新增文字引擎与字体栈、多语言目录 / RTL / 复数、径向范围与超武指示圈、选中建筑状态文字与产物 cameo、捕获牵引线与赏金飘字、Pip 语义复核；把侧栏电条、建筑边角括号、震屏、弹药 / 载荷 Pip 列入对等 / 易误报清单；未执行实机验证。

* 2026-12-18：追加[第六册](vera20k-minimap-differences.md)（小地图 / 战术雷达专题复核）后同步分册入口为前六册。

* 2026-12-18：同步[第七册](vera20k-mouse-input-differences.md)（鼠标输入与光标专题复核）分册入口为前七册。