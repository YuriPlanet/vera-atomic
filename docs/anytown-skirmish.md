# Anytown 双阵营遭遇战

> **历史记录**：本文有关 Anytown / Classic 场景的命令和配置路径对应已退役场景，仅作为旧版本验收证据，不是当前运行入口。当前入口见[沙盒手测](manual-testing.md)。

这一局从基地车和矿车开局。对方拥有已部署的建造场、步兵和坦克，使用普通自动武器守卫。部署、解锁、排队、采矿入账、交战和胜负均由 INI 组合。两个阵营共用单位规则，以颜色区分。素材和地图由已有《尤里的复仇》安装提供。[场景设置](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/scene.ini) · [玩法规则](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/rules.ini) · [侧栏](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/sidebar.ini) · [视觉](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/visuals.ini)

## 启动

在仓库根目录将环境变量 `VERA_ASSET_ROOT` 指向已有零售安装目录。以下命令复用工作区的构建缓存。

```powershell
$scene = './crates/engine-client/scenarios/anytown'
cargo run --locked -p engine-client --bin vera-client -- $env:VERA_ASSET_ROOT multimd.mix XMP03T4.MAP --scene "$scene/scene.ini" --rules "$scene/rules.ini" --sidebar "$scene/sidebar.ini" --visuals "$scene/visuals.ini" --strings "$scene/strings.ini" --audio "$scene/audio.ini"
```

1. 左键选基地车，按 `D` 展开。选中建造场，按 `Q` 打开 Build 页。先造电厂，再造矿场、兵营和重工。
2. 每次建造完成后切到 Place 页，选择对应蓝图。预览显示每个占地格，绿色可用，红色受阻。整栋建筑以所选格的中心为锚点，任一占地格受阻都会拒绝放置并保留蓝图。保持建造区周围有出口。确认放置后，重新选建造场继续建造。
3. 矿车会自动寻找并采集资源，装满或矿格耗尽后驶向己方矿场相邻格卸货，再返回矿区。也可选中矿车并右键矿格，指定采集位置；默认左键命令模式同样支持这一操作。矿石画面与库存由瓦片资源驱动。
4. 选兵营按 `E` 训练步兵，选重工按 `R` 生产坦克。选中工厂再点地面可改集结点。初始 450 点资金刚好够四座建筑，矿石到账后即可造兵。
5. 左拖框选部队，点敌军攻击，或按住 `Ctrl+Shift` 点地攻移。摧毁红色建造场后出现 `VICTORY`。蓝色基地失守时显示 `DEFEAT`。[操控与可重绑键位](rts-controls.md)

建筑使用零售 `Foundation` 的格数。建造场为 4×4，电厂为 2×2，矿场为 4×3，兵营为 3×2，重工为 5×3。主体使用 `DepthMode=Building`，按 `Footprint` 和可选的 `ZShapePointMove` 对齐零售 `BUILDNGZ.SHA`。同为 `Building` 的门和常驻动画共用主体的深度形状，可用 `DepthOffset` 微调相对深度。超出形状的像素沿用主体基准深度，保留画面轮廓。矿场与重工的地基使用 `DepthMode=Ground`，按地面投影逐行写深度。绘制与拾取采样同一份像素深度。

灰熊的车体、炮塔和炮管按像素深度合成。带 `Facing=Turret` 的部件跟随表现层的瞄准朝向，炮管通过后坐配置响应开火提示。`VPL=voxels.vpl` 以平面朝向和法线选择零售调色阶，再应用 House 颜色。步兵的声明式 `Sequence` 用当前移动和开火观察选择动画，死亡时用最后的位姿播放 `InfDeath`。命中提示可产生有时限的粒子和地面残痕。绘制与拾取共享像素深度。[本局视觉原稿](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/visuals.ini)

主 SHP 视觉可用 `DeathWarhead.弹头名=序列名` 为已编译的具名弹头选择该序列中的 `InfDeath`。弹头没有映射时回退主视觉的默认 `InfDeath`；普通销毁不携带弹头。此映射属于表现配置，不修改仿真规则或状态哈希。静态编译与素材帧选择的无头用例见 [视觉测试原稿](../crates/engine-client/src/visuals/tests.rs)，致死命中与普通销毁的运行时观察见 [仿真提交测试](../crates/engine-sim/tests/autonomy_and_ui/presentation_commits.rs)。

资源格从每逻辑帧的只读快照读取类型、当前数量、容量与地形高度，用 12 档点阵表达数量；耗尽时隐藏，再生后重新显示。点阵按类型循环使用八种颜色，是占位表现，不代表零售矿石素材。插值共享资源快照，地面点阵不会被选为实体。无头回归覆盖多类型、耗尽与再生；窗口视觉效果和规模性能尚未实测。[资源状态测试](../crates/engine-sim/tests/production/tile_resources.rs) · [表现测试](../crates/engine-client/src/window/visuals/runtime_tests.rs)

## 场景与录像

`--scene` 接受连续的 `[House:0]`、`[House:1]` 等阵营节，设置 `Side` 和 `Alliance`。在 `[Spawn:名称]` 中填写 `Template`、`House` 和 `Cell=x,y`。模板在编译后的规则中解析，出生声明顺序决定初始生成顺序。启动时校验引用、地图通行和实体占位。[场景读取与静态回归](../crates/engine-client/src/app/scenario/scene.rs)

给窗口命令加 `--record "./target/anytown-play.vareplay" --frames 6000` 可从首条玩家输入开始录像，关闭窗口时保存。用相同地图和规则在独立进程逐帧核验。

```powershell
cargo run --locked -p engine-client --bin vera-headless -- verify $env:VERA_ASSET_ROOT multimd.mix XMP03T4.MAP ./target/anytown-play.vareplay --rules "$scene/rules.ini"
```

录像包含初始 House 和出生命令，校验时从录像恢复。编辑玩法后需使用录制时的规则复验。侧栏、视觉和键位文件由客户端读取，可独立调整。[完整对局运行回归](../crates/engine-client/src/window/visuals/skirmish_tests.rs)

## 创作者试写

复制 INI 到试验目录，并用启动参数指向副本。可以沿单位节、武器槽、目标筛选和效果链新增单位，或用主动技能、格选点和区域效果做超武。`--hotkeys` 可指向另外一份本机键位 INI。[主动技能与选点](abilities.md) · [规则编译与诊断](rule-compiler.md)

- **F3** 打开或关闭因果检查器。选中实体后可看实时标签、实体计数器、当前有效状态和修饰器倍率。清除选区后可以查看全局及阵营事件，包括胜负结算。用 Page Up / Page Down 翻看近期记录。`F` 标记帧，`B` 标记帧内事件桶。同桶规则、改写阶段和拒绝诊断可用这两个编号对应到同一次结算。面板用节名和 INI 文件行号定位规则，每帧最多保留 2,048 条追踪，超限计入 `dropped`。
- **F5** 校验启动时配置的玩法、侧栏、视觉、键位、字符串和音频。只修改客户端配置时保留当前帧和录像。玩法规则或节名映射变化时，从启动时的地图与场景初始配置重新开始，`--record` 从新局开始录制。仅修改注释或空白时会更新源码位置。任何候选校验失败都会显示诊断并保留当前对局，修好后按 F5 重试，Esc 可关闭提示。

可选参数 `--csf PATH` 读取一份本机字符串表，须通过整表边界、计数和 UTF-16 校验。`--strings` 指定 UTF-8 `[Strings]` 覆盖，侧栏可用 `LabelKey` 取值，以现有 `Label` 或键名回退。窗口布局保留 UTF-8，当前位图字库覆盖 ASCII。音频使用逻辑提示触发，可从窗口结束时的 `audio_started` 和 `audio_dropped` 核对设备无关的调度结果。[字符串原稿](https://github.com/YuriPlanet/vera-atomic/blob/5521ec6/crates/engine-client/scenarios/anytown/strings.ini) · [音频调度](presentation-audio.md)

沙盒重新开始时会丢弃旧局尚未写盘的录制，已保存的录像仍可用录制时的规则独立校验。`scene.ini` 是启动输入，修改后需要重启窗口。F3 和 F5 用于本地沙盒启动。[录像复验](#场景与录像)

## 性能采样

`retail_anytown_complete_match_with_gpu_profile` 驱动与窗口相同的会话和侧栏，验证从 450 点资金、部署、四栋建筑和矿石转账，一直到部队出厂、敌方失去基地和胜负。它逐项验证蓝图局部相交时整栋拒绝、地基前沿的 GPU 像素、三件式灰熊和三类载具的 VPL 像素差分，再在蓝图预览、交战与胜利三张快照上记录绘制批次。每张快照预热后重复提交 30 次。采样时间包含动态上传、编码、提交和 GPU 完成等待，设备创建、画面准备、最终像素读回和窗口呈现各自独立于该数据。[离屏验收](../crates/engine-client/src/window/visuals/skirmish_tests/render.rs)

![合成素材上的蓝图确认效果图](media/m4a-anytown.png)
