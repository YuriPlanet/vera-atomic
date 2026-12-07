# yr-sandbox 局内手测

仓库提供原创地图 [yrsandbox.map](../crates/engine-client/scenarios/yr-sandbox/yrsandbox.map) 和 [场景配置](../crates/engine-client/scenarios/yr-sandbox/scene.ini)。窗口客户端需要用户自备的《尤里的复仇》素材；仓库不分发商业素材。从仓库根目录运行：

```powershell
$env:VERA_ASSET_ROOT = '<本机 YR 素材目录>'
./scripts/play.ps1
```

脚本使用 `yr-sandbox`，也可用 `-Assets <目录>` 覆盖素材目录、用 `-Scenario <名称或目录>` 指定其他场景，或用 `-Scene <INI>` 覆盖场景配置。相对场景、场景文件及录像路径以仓库根目录为基准。客户端读取场景目录的配置；直接运行客户端时可用 `--map`、`--scene`、`--rules`、`--sidebar`、`--visuals`、`--audio`、`--strings`、`--ai` 和 `--ui-layout` 覆盖相应文件。

```powershell
./scripts/play.ps1 -Record
# 可选：-Frames 2000 -RecordingPath 'target/my-play.vareplay'
```

录像从第一条玩家指令开始计帧；至少下达一条指令，再正常关闭窗口以保存并自动启动无头逐帧校验。默认最多录制 1,000 帧，生成的录像留在 `target/manual-recordings/`。指定 `-RecordingPath` 时父目录须已存在；脚本拒绝覆盖已有文件。校验沿用同一个场景、素材目录与 `-Scene` 覆盖；之后手动复验也必须使用相同的地图投影和规则。如果热重载改变规则或 AI 内容，对局及录像会重新开始，校验时须使用最终配置。

复验会读取当前场景文件以装配会话和投影地图，也会核对地图与规则指纹。真正用于录像重放的阵营、场景初始状态和出生输入来自录像本身，而非当前文件中的出生配置。因此复验通过不能证明修改后的出生配置会产生相同对局。当前场景若无法装配，复验仍会报错。

## 场景区域与可选 AI

场景配置将样本分为寻路、战斗、基地、经济、视觉和侧栏几个区域。主要锚点为寻路坦克 `(82,54)`、基地车 `(84,52)`、战斗坦克 `(120,58)`、建造场 `(154,56)`、南部矿场 `(123,112)`、矿车 `(127,114)` 和视觉样本坦克 `(92,118)`；测试矿格位于 `(129..131,114..115)`。地图数据当前没有非零高度或坡面，旧合成网格的人造屏障、水域和高度不自动等同于新地图地形；这些坐标也不代表已完成窗口手感或各地形通行实测。

默认沙盒不启用指挥官；要观察可选的生产指挥官，可直接运行：

```powershell
cargo run --locked -p engine-client --bin vera-client -- --scenario yr-sandbox --assets $env:VERA_ASSET_ROOT --ai crates/engine-client/scenarios/yr-sandbox/ai-production.ini
```

[AI 配置](../crates/engine-client/scenarios/yr-sandbox/ai-production.ini)使用既有兵营与工厂提交有限的生产请求，具备资金和数量条件；观察侧栏、资金和出厂单位，并以实际执行日志为准。它不是完整对局 AI 的验收声明。

纯无头测试已核对 House 0 的兵营和工厂生产、数量上限及费用。该测试不覆盖窗口操作。

## 无素材无头投影

无头入口可使用仓库内的合成 `NEWURBAN` 地砖头信息解析当前沙盒地图，不需要商业像素。头信息表只覆盖已纳入的地砖。编辑地图并引入未知地砖后，无素材投影可能拒绝加载，需要补充对应头信息或使用真实素材。地图包含地形对象、建筑记录或非空覆盖物时，需要提供素材目录进行投影。合成投影不验证真实素材的显示效果。

本次已验证真实素材窗口启动并推进三帧，也运行了 13 项仅启用 `app` 的沙盒行为测试。它们不证明 F5 的实际按键操作、窗口手感、设备音频或 GPU 性能。

## 控制与热键

- `F3`：切换只读因果检查；选择实体可查看相关状态与事件。
- `F5`：重新校验配置。仅表现配置改变时保留当前帧；规则或 AI 有效内容改变时从初始场景重新开始。校验失败保留当前对局。场景地图或出生配置改变后应重启客户端。
- `F6` / `F7`：降低 / 提高客户端播放速度；调速不改变仿真规则时钟。
- `Esc`：取消当前操作或打开局内暂停覆盖层。其他选择、移动和编队操作见[局内操控](rts-controls.md)。

## 自动测试入口

`pwsh -File ./.github/scripts/test.ps1 -Tier ci` 运行工作区门禁及无头回放；`gpu` 需要离屏 GPU；`retail` 需要将 `VERA_ASSET_ROOT` 设为现存素材目录的绝对路径，并需要 GPU。`gpu` 或 `retail` 可选 `-IncludeFont` 运行字体测试（需要已安装的 Windows 中文字体）。`scale` 还需提供 `-Binary` 和 `-OutputDirectory`，可选 `-Suite default|objects`；默认套件还运行满世界变形测试，正式双平台 32 玩家 × 20,000 实体验收使用规模工作流。各档结果以执行日志及 CI 为准，窗口手感与设备音频仍需实机验证。

可设置 `VERA_TEST_ARTIFACT_DIR` 收集 `gpu` / `retail` 测试产物，脚本按运行及测试程序创建子目录；`ci` 运行时暂时屏蔽该变量以保持无头。

## 参考与验收范围

只读核对 `vera-mod-base` 的 `src/map/theater.rs` 与 `src/app/loading/init_helpers.rs`：`NEWURBAN` 地形和单位分别使用 `isoubn.pal`、`unitubn.pal`；`src/headless_scenario.rs` 与 `src/map/resolved_terrain/build.rs` 展开地图范围并叠加地图中显式记录。此处仅为地图与素材路径的静态对照，不等于 Atomic 的窗口渲染、拾取或 GPU 性能验收。
