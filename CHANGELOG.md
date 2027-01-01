# 更新日志

每次有用户可感知的变化都记在这里；涉及签名变更时会单独说明。

## 0.9.0

- 版本号：桌面端 0.9.0；Android 0.9.0（versionCode 13）。签名参数未变，可覆盖安装。
- **全新 3D 轮盘（幸运轮盘）**：类「小决定」的决策转盘，桌面端与 Android 端均可通过右上角「数字格 / 轮盘」分段切换条进入；两种舞台各自保留状态，切换不丢进行中的抽取或轮盘旋转。
  - 规则：最多 12 个选项，扇区一律等分（权重只改变命中概率，权重 3 的选项与权重 1 大小相同）；权重 1–20，标签最多 12 字；「不重复」在轮盘上表现为已抽扇区变暗、落定后计入本轮，全部抽完后下一抽自动开始新一轮；「还原」清空本轮。
  - 桌面端：`src/wheel.rs` 纯数学（扇区跨度、扇区命中、权重抽取、着落旋转、旋转缓动曲线、六色板、变暗混色）+ 13 项新单元测试。`main.rs` 新增 `Mode::{Board,Wheel}`、`WheelPhysics::{Idle,Spinning}`、`WheelTurn` 手势（按住圆盘 1:1 转动、甩动带惯性进入旋转、轻点开始 / 旋转中轻点跳到最终窗口揭晓、长按空格 0.18 秒自动开始）、轮盘专用相机限制（俯仰下限 0.46、静止俯仰 0.86、缩放下限 0.45）、结果卡按扇区配色并带落定弹跳、落定后高亮保持 2.4 秒、指针样式（渐变 / 锥形）持久化到配置 `pointer_style`（0 渐变 / 1 锥形）、轮盘编辑器（改名 / 权重步进 / 删除 / 添加，带草稿文本框焦点）、窗口事件处理抽成 `handle_window_event` 以便事件级测试。新增 9 项无头测试覆盖轻点与长按开始、转动跟随与甩动、甩动偏移、相机限制与复位、鼠标 / 触摸事件通路、桌面轮盘布局不出界、结果卡扇区配色、轮盘编辑器与数字编辑器布局。
  - Android 端：新增 `Wheel.kt`（与桌面同规则的权重抽取、扇区几何、着落旋转、旋转曲线、一指转动 / 甩动 / 捕获手势，`WheelState` 持有选项、历史、已抽、指针样式、视图度量）、`WheelCanvas.kt`（与桌面同一透视相机模型的软件渲染：圆形底座 + 倒角侧壁、等分扇区与径向着色、深色外圈 / 轮毂、盘面内排布的标签与图标圆片、渐变指针与沿边圆珠、落定脉冲、旋转轮毂环、尘粒；单指在盘上转动、盘外拖动环绕、双指捏合缩放与平移）、`WheelScreen.kt`（头部与两段切换条、结果卡、选项卡与选项色片、本轮状态行与偏好入口、主操作行、最近抽中条、底部编辑面板 `ModalBottomSheet`）、`LuckyScreen.kt` 拆为舞台宿主 + `BoardScreen`，`MainActivity` 把轮盘选项 / 历史 / 指针样式 / 当前舞台写入 SharedPreferences 并在启动时恢复。新增 12 项 `WheelTest` 单元测试（扇区命中、着落目标、权重分布、曲线、连抽不重复、轻点与捕获、转动与甩动、慢速转动不触发、选项增删与归一化、还原、持久化编解码、色板），Android 共 39 项通过。
  - 设计文档：`DESIGN.md` §9 新增 Wheel（轮盘）舞台条目，§12 补充轮盘标签对比度与指针样式朗读要求；README 新增 0.9.0 段落。
- **完整移植 prism_ui（FlClash 设计系统）**：以 chen08209/prism_ui 源码为蓝本逐项移植，不是复刻外观。桌面端新增 `src/hct.rs`（HCT 求解器）、`src/prism.rs`（`seededColorScheme` 与 vivid / tinted / soft / monochrome 四种 `ColorStyle`、`SurfaceLevel` 四级表面、`toPureBlack`、状态色、`AppCorner` 超椭圆圆角、`AppText` 字阶、间距与 `dropletSpring` / `popupOpenSpring`）、`src/glass.rs` + `src/shaders/prism_glass.wgsl`（`LiquidGlassStyle.regular / menu / tinted`、`standard` / `ultra` 两档、191 float `_look` 与 227 uniform 按 Dart 原版打包、背景捕获与模糊）；Android 端新增 `PrismColor.kt`、`Glass.kt`（Compose `GraphicsLayer` 捕获 + `RenderEffect` 磨砂着色 + 超椭圆裁剪 + 发丝边）并重写 `Theme.kt` 接线。默认强调色种子改为 FlClash 默认 `#F44847`（`ColorStyle.vivid`），关闭强调色时回到暖琥珀 `#F4B45F`；色片显示种子在 `seededColorScheme` 下解出的 primary。桌面偏好面板新增「色彩风格 · ColorStyle」「液态玻璃 · Liquid Glass」分段条与「纯黑 · Pure black」开关，配置新增 `theme_mode` / `color_style` / `pure_black` / `liquid_glass`；Android 偏好面板同步并写入同名 SharedPreferences。新增 `PrismColorTest.kt`（23 项 HCT / 配色测试）与 `ModelTest` 的预设 / 液态玻璃 / 矩阵测试（31 项），Android 共 66 项；桌面 `cargo test` 68 项通过。新增 `NOTICE.md` 与 `android/licenses/prism_ui-GPL-3.0.txt` / `prism_ui-NOTICE.txt` 说明 GPL-3.0 来源。
- **修复界面文字不显示**：`src/shaders/ui.wgsl` 改写了图集采样约定后，普通字形（mode 0）在片段着色器里只采样图集一个角点（且 `rot_local` 在未旋转四边形上把 `params.w = 0` 当作 0.01 的压缩比），导致所有文字不可见、只有圆角面板可见。现在所有图集四边形（字形、旋转字形 / 图标、指针贴图）统一为 `uv = (u0, v0, du, dv)`，由片段着色器按（反向旋转 / 去压缩后的）局部 0..1 位置采样；`src/text.rs` 在生成字形 / 图标四边形时把角点 UV 归一化为「起点 + 跨度」。`src/gfx.rs` 补全了 `LUCKY_DUMP_FRAME` 无头帧转储（离屏 sRGB 目标 + 与窗口路径同一套上传与 UI 绘制），用于离线核验真实像素；新增 `src/style.rs`（颜色工具）、清理 16 处编译警告，轮盘相机 / 几何常量收拢到 `src/wheel.rs`。
- **修复 Windows 测试崩溃**：事件级测试里的 `fake_event_loop()` 用全零内存冒充 `ActiveEventLoop`，在 Windows 测试进程里触发 panic / STATUS_STACK_BUFFER_OVERRUN。窗口事件分发改走 `ExitLoop` 钩子（真实事件循环用 `ActiveEventLoop::exit`，测试用 `RecordingExit` 记录退出请求），假事件循环改为永不调用的非空悬垂引用；`main()` 不参与测试构建。
- **字体换成谷歌思源黑体**：桌面端内置 `assets/SourceHanSansCN-Regular.otf` / `SourceHanSansCN-Bold.otf`（OFL，附 `SourceHanSans-OFL.txt`），全界面（中文 + 拉丁）统一思源黑体；3D 方块数字仍用 Liberation Sans Bold，系统 CJK 字体仅作缺字兜底。Android 端同步内置 `res/font/source_han_sans_cn_*.otf` 并挂到 `luckyFontFamily()`，所有 Material 文字角色改用同一字族。

## 0.7.3

- 版本号：桌面端 0.7.3；Android 0.7.3（versionCode 12）。签名参数未变，可覆盖安装。
- Windows 正式版不再弹出黑色终端窗口输出日志：给 `main.rs` 加 `#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]`，release 构造成纯 GUI 程序（无控制台），调试构造与测试仍保留控制台便于 `cargo run` / `cargo test` 查看日志。日志写入失败时 env_logger 会静默忽略，不会崩溃。
- 修复新版 3D 方块数字过小、辨识度差：0.7.0 重写数字图集时把字号改成了 `cell * 0.82`（约 210 px），数字墨迹只占单元格高度约 45%（Android 端一直是满尺寸约 90%）。现改回 `px = cell / 0.556`（约 460 px，与 Android 字集一致），墨迹约占单元格高度 90%，并修正字形在单元格内的居中（原先按墨迹左边 / 底边偏移导致整体偏左偏下 1 px 且可能侵入相邻单元格）。新增回归测试 `digit_atlas_fills_its_cells`：逐格校验 10 个数字非空、墨迹留在格内不越界、居中误差 ≤ 3 px、墨迹高度 ≥ 80% 格高、宽度 ≥ 72% 格宽。`cargo test` 41 项通过。
- 修复部分强调色加强光环境下方块上的白色数字被白光冲淡看不清（桌面端）：
  - 高亮方块（抽中赢家 = 强调色实体，滚动候选 = 强调色浅洗）的数字改用深色 `on_accent` 墨色 `[0.110, 0.082, 0.045]`，与 Android 端 `onPrimary` / `onTertiary` 及界面主按钮文字一致；普通方块仍为暖白墨色。
  - 删除数字上的自发光项，方块高亮自发光（`gold` / `flash`）只作用于方块表面，按数字覆盖度 `ink_cov` 排除数字像素；同时去掉未再使用的滚动态数字变暗死代码。
  - 高亮辉光公告板（additive bloom）改为「环形」：`GlowInstance.params.y` 作为内部挖空半径（0 = 实心圆盘），`fs_glow` 用 `smoothstep` 挖掉核心；抽中赢家 / 滚动候选的辉光由实心圆盘（0.16 / 0.12，中心最亮）改为环形：内半径 0.34 处挖空、向外到 0.66 渐显，强度 0.18。光晕仍贴住方块边缘，但核心区域不再叠加在数字上。
  - 实测对比度（WCAG，线性亮度，截图中心数字区域）：琥珀 9.5:1、玫红 6.8:1、蓝 7.0:1，均 ≥ 4.5:1；修改前玫红 / 蓝仅约 3.4–3.5:1。
  - 设计文档同步：`DESIGN.md` §9 新增「Board tiles」条目（暗 / 亮方块墨色规则与字集规格），§12 补充方块数字对比度要求。

## 0.7.2

- 版本号：桌面端 0.7.2；Android 0.7.2（versionCode 11）。签名参数未变，可覆盖安装。
- 去掉全部界面投影（桌面端 + Android 端），深度改由色调表面与遮罩表达（DESIGN.md §1 原则 2、§6、§9）：
  - 桌面端移除 `ui.wgsl` 的柔和阴影模式（第 3 模式）及 `TextSystem::soft_shadow` / `DrawUi::shadow` / `text_shadowed`；结果卡片（激活时）、偏好设置面板、主按钮悬停 / 按压的强调色辉光与接触阴影、步进器按压阴影全部不再绘制。
  - 结果卡片的大号号码去掉 3 px 偏移的深色副本；标题改为普通带字距文本（不再叠 2 px 偏移的黑色副本）。
  - 修复：原阴影着色器在预扩展四边形边界处 alpha 仍约为 0.83（`smoothstep(-0.35·blur, blur, d)` 在 d = 0 处未归零），阴影 / 辉光因此呈现为硬边矩形色块（结果卡片周围的深色方框、主按钮悬停时的棕色方框光晕）；圆角半径增量（0.35·blur）也与模糊半径不匹配。
  - 桌面端新增回归测试 `desktop_ui_draws_no_shadow_quads`：在结果激活、偏好面板打开、主按钮悬停 / 按压四种状态下断言不产生任何阴影图元（模式 3）；`cargo test` 40 项通过。
  - Android 端：结果卡片去掉 `shadowElevation = 24.dp` 与 `ambientShadowColor` / `spotShadowColor`，改用 `clip(ShapeLg)`；编辑范围对话框的 `Surface` 去掉 `shadowElevation = 30.dp`。与桌面端一致：仅用色调容器（`surfaceContainerHigh` 等）+ 遮罩表达层级。
  - 设计文档同步：`DESIGN.md` §6 由「两级阴影」改为「仅色调，无投影」，移除 `[24.0, 10.0, 0.45]` / `[30.0, 12.0, 0.55]` 锁定值及 `src/design.rs` 中对应常量与校验；§1 原则 2、§9 组件描述同步更新；`README` 的界面描述去掉阴影。
  - 同时修正 0.7.1 条目中 Android 单元测试数量的笔误（实际 27 项）。

## 0.7.1

- 版本号：桌面端 0.7.1；Android 0.7.1（versionCode 10）。签名参数未变，可覆盖安装。
- 桌面端控制台（Linux / Windows）重排为居中单列，修正 0.7.0 的几处重叠与错位：
  - 去掉操作行上方的「左键拖动 / 拖动平台退出收放」提示行——它与「还原本轮 / 复位视角 / 退出」等按钮文字重叠，信息价值低。
  - 抽取范围卡片内宽改为由最宽内容行决定（步进行 / 换行后的预设色片），左右内边距对称；窄窗口优先收缩数值框，第二个步进器不再凸出卡片。
  - 「本轮剩余」胶囊按内容宽度居中，去掉叠在胶囊上的灰色次要文字；胶囊背景不再偏移。
  - 结果卡片去掉一条多余的横向分隔线（右上角数字框内的黑线）。
  - 布局改为自底向上的居中列：范围卡片 → 最近抽中条 → 状态行（本轮剩余 + 偏好设置）→ 操作行（主按钮胶囊 + 次按钮），各行左右边界对齐卡片内边距。
  - 新增无头文本系统 `TextSystem::headless` 与 7 项布局回归测试：dock 单列与等内边距、圆点状态胶囊文字居中、无提示行、无分隔线、任意文字不重叠、窄窗口换行不溢出、缩放无关（942×1012@1 与 1884×2024@2）。
  - 窄窗口自适应（420–900 px）：列宽固定为范围卡片宽度，操作行宽于列时次按钮换到主按钮下方并三等分；步进器数值框先收缩、再收紧标签与「至」的间距；状态行放不下长标签时改用短标签（「剩余 N / M」+ 仅图标的偏好设置入口）；极窄窗口页边距缩到 16 px；很矮的窗口整列按溢出量上移并在滚轮滚动与缩放间切换。
  - 增强窄窗口回归测试覆盖 900/880/760/700/640/560/480/420 宽与 600 高窗口；状态行保持单行且两枚胶囊左右对齐卡片边缘。
- Android 端 Material 3 审计修复：
  - 清理 `LuckyScreen.kt` 中 6 个未使用导入。
  - `PrefSwitchRow` 由 `clickable(role = Switch)` 改为 `toggleable(value, role = Switch)`，补 `stateDescription`（已开启 / 已关闭）。
  - 范围步进器的减 / 加按钮与数值框、预设色片、偏好设置入口补齐 Material 3 48 dp 最小触摸目标（`minimumInteractiveComponentSize`，视觉尺寸不变）。
  - 结果卡片合并为单个语义节点并朗读状态（「本次抽中 N」）；本轮状态胶囊、历史记录胶囊、抽取范围数值框、强调色色片补充 `contentDescription` / `stateDescription`；次级按钮上的装饰性图标不再重复朗读。
  - 输入对话框「最大」字段的 IME 动作为「完成」并可直接确认；空值时显示占位符「0」；两个字段都有朗读标签。
  - 首次使用的手势提示移到舞台左上角、放入不透明色调胶囊，首次抽取后自动收起（不挡「点击下方按钮开始」与按钮）。
  - `colors.xml` 的 `window_bg` 由 `#0E1116` 改为 `#0F0E0F`，与 `Surface.lowest` 令牌一致，冷启动不再闪色。
- 测试：桌面端 `cargo test` 39 项通过；Android `testDebugUnitTest` 27 项通过；Android `assembleRelease` 生成 0.7.1 APK。

## 0.7.0

- 版本号：桌面端 0.7.0；Android 0.7.0（versionCode 9）。签名参数未变，可覆盖安装。
- 设计系统（新的 `DESIGN.md`，参照 Dux Modular Shell / Material 3 Expressive 的视觉语言，为抽号盘独立定义）：
  - 色调表面阶梯（lowest / low / container / high / highest）、墨色阶梯、单一强调色 + 强调色容器（accent 42% 混入 high）；桌面端常量集中在 `src/design.rs`，并由单元测试校验 DESIGN.md 中的锁定值。
  - 字体：内置 Noto Sans Regular / Bold（OFL，`assets/`），中文回退 Noto Sans CJK；3D 方块数字仍用 Liberation Sans Bold。
  - 圆角阶梯 8 / 12 / 20 / 28 / 34 / 全圆；间距 4 / 8 / 12 / 16 / 24 / 32 / 48；控件高度 48 / 40 / 30 / 32 / 58。
  - 组件：胶囊主按钮（强调色、Play 图标、空格键帽、悬停/按压辉光）、次要胶囊按钮（Undo / Refresh / Quit）、胶囊预设色片、分组卡片行（36 px 图标容器 + 58 px 行 + 不透明开关）、`[-] value [+]` 凹陷胶囊步进器、强调色种子色片（高亮光晕 + 深色勾选圆盘）、结果卡片（激活时 6% 强调色染色 + 一级阴影）、历史胶囊条、偏好面板（34 px 圆角、二级阴影、0.36 遮罩）。
  - 图标：统一的 24 网格 Material Rounded 图标集（`src/icons/`），启动时栅格化进 UI 字形图集。
  - 键盘：Tab / Shift+Tab 循环焦点（2 px 强调色焦点环，3 px 外扩），方向键步进范围，Enter / 空格激活，Esc 关闭面板；打开面板时焦点自动移到面板第一个控件。
  - Android 端同步同一套设计令牌（`DesignTokens`，`Theme.kt`）：色调表面阶梯、强调色容器公式、字号阶梯、圆角/控件高度；界面改用胶囊按钮、分组开关卡片（图标容器 + 行点击）、凹陷胶囊步进器、胶囊预设与强调色色片、结果卡片与历史胶囊条；减弱动效时切换为标准动效方案。
- 修复 3D 方块数字镜像 / 倒置：方块顶面的纹理坐标原先为 (x+0.5, z+0.5)，与相机从 +Z 看向 -Z 的方向相反，数字上下颠倒（看起来像镜像）。现改为 (x+0.5, 0.5−z)，并新增回归测试 `top_face_uv_puts_the_glyph_upright_for_the_board_camera` 校验四个角的对应关系。
- 修复桌面端窗口关闭时的段错误：关闭窗口时先释放 wgpu 表面再退出事件循环。
- 其它：结果卡片去掉多余的英文眉标；`LUCKY_REDUCED_MOTION`、配置文件与 Android 偏好键保持不变。

## 0.6.2

- 修复桌面端已抽取数字在下降动画结束后持续抽搐（无限上下抖动）：下沉弹簧结算时曾被重置回 0 高度而不是停在低一点的静止高度，导致每帧重新触发下沉弹簧。现在结算到折叠后的正确静止高度（`-DRAWN_SINK`），下沉一次后稳定停住；新增回归测试。
## 0.6.1

- UI 视觉改版（桌面端 + Android 端，参照 Material You / FLClash / Prism）：去掉所有“半透明填充 + 一圈描边”的控件，改用不透明的色调容器（surfaceContainer 分层）+ 无描边；选中/开启状态用强调色容器填充表达，而不是描边圈。
  - 桌面端：结果卡片、抽取范围步进器与数值框、预设胶囊、次要按钮、最近抽中历史胶囊、偏好面板与分组卡片、强调色色片全部改为不透明填充；键盘提示徽标改为实心色块；面板内开关轨道：关=不透明中性色，开=实心强调色，滑块不透明。
  - Android 端：结果徽章改为不透明 `surfaceContainerHigh` / `surfaceContainerHighest`（激活时），偏好面板分组卡片改为不透明 `surfaceContainerHighest`，强调色色片去掉 3dp 描边圈，选中改用内部圆点。
- 修复桌面端主页面“偏好设置”按钮旁的胶囊状态提醒与字体（历史条/提示）重叠：移除图标旁的状态小标签与摘要文本，改为按钮内部一个实心计数徽标（如 2/3），不再与任何文本重叠。
## 0.6.0

- 版本号：桌面端 0.6.0；Android 0.6.0（versionCode 6）。签名参数未变，可覆盖安装。
- 已抽号码的呈现（三端统一）：开启不重复后，已被抽中的号码仍保持完整占地（不再缩小），只降低高度（下沉约 0.32）并变暗；桌面端着色器不再缩放方块，Android 端本来就不缩放已抽方块，统一抬高下沉量，数字保持原尺寸。
- 棋盘整体加高、保持比例协调：方块高度 0.42 → 0.46，底板厚 0.34 → 0.46，边框 0.42 → 0.46（桌面与 Android 的棋盘常量一致）。
- 偏好聚合（聚合面板）：
  - 桌面端：底部加「偏好设置」胶囊按钮 + 当前状态小标签，点击打开右侧滑入式偏好面板，含三枚大号胶囊开关（不重复抽取 / 减弱动效 / 强调色 · Material You）与强调色种子选择（5 色 + 自动/Monet）；开关滑块有缓动、按压回弹，面板打开时背景变暗且下方 UI 不透传点击。
  - Android 端：标题栏新增设置按钮（Tune 图标），打开 FLClash / Prism 风格 `ModalBottomSheet` 底部面板，含三枚大号 `Switch` 行与一排强调色种子圆形色片（自动/Monet 为渐变色片）；「不重复抽取」从抽取范围卡片移入面板，状态摘要仍显示在范围卡片标题栏。
  - 桌面旧版底部直接摆放的两枚开关已并入面板，按钮更大（40px 胶囊、54×30 开关）。
- 强调色 · Material You（Monet 种子取色）：
  - 实现与 FLClash / Prism 相同思路：由一个种子色经 HSL 推导强调色（保留色相并微移，饱和度收敛到 0.42–0.72，亮度提到 0.62–0.85 区间），推导结果同时作用于 UI 强调色、桌面着色器的赢家/滚动/背景氛围、光晕与尘埃颜色，以及 Android Material 主题色板。
  - 预设：琥珀（默认）、湛蓝、翠绿、紫罗兰、玫瑰、自动 / Monet。桌面端「自动」在 Linux 下尝试读取 GNOME `accent-color` 偏好，否则按分钟轮换；Android 端「自动」在 Android 12+ 沿用壁纸动态取色（Material You），旧版本按预设种子回退。
  - 关闭强调色时回到经典暖琥珀。
  - 配置新增键：`accent_on`（布尔）、`accent_seed`（`0xRRGGBB` 或 `auto`）、`accent_preset`（0–5）；Android 端保存为 `accent_on` / `accent_preset`。选任一种子会自动开启强调色。
- 减弱动效与不重复抽取的按钮尺寸/动效：桌面端开关改为更大号的胶囊，滑块位移/按压回弹有缓动；Android 端使用 Material3 `Switch` 并在面板中使用大号卡片行。
- 测试：新增 Monet 推导、强调色偏好持久化、已抽方块只降高不缩小并回弹、Android 端强调色/减弱动效偏好等测试；桌面端 `cargo test` 24 项、Android `testDebugUnitTest` 27 项全部通过。

## 0.5.0

- 版本号：Android 0.5.0（versionCode 5）；桌面端同步为 0.5.0。签名参数未变，可与 0.4.0 覆盖安装。
- 配置文件（所有偏好）：
  - 桌面端（Windows / Linux）写入系统标准用户配置目录：Linux `$XDG_CONFIG_HOME/lucky-grid-3d/config.toml`（默认 `~/.config/lucky-grid-3d/config.toml`），Windows `%APPDATA%\lucky-grid-3d\config.toml`；可用 `LUCKY_GRID_CONFIG` 覆盖路径。启动时读取，变更时原子写回，退出时强制落盘。
  - 配置项：`min`、`max`、`no_repeat`、`reduced_motion`、`history`（最近抽中 8 条）。`LUCKY_REDUCED_MOTION` 环境变量仍可强制开启减弱动效，但不会覆盖文件里用户自己的选择。
  - Android 端偏好仍在应用私有 `SharedPreferences`（`lucky`）中，新增 `no_repeat`、`reduced_motion`；卸载清除符合 Android 惯例。
- 不重复抽取开关：三端新增开关（桌面为底部开关胶囊，Android 为 Material3 `Switch`），关闭时号码可重复抽中、已抽方块恢复原状，开启后重新记录本轮。
- 还原本轮：Android 主操作行新增「还原本轮」按钮（与「复位」视角并列），任何时刻可把所有已抽号码复位为未抽，保留最近抽中记录；桌面端「新一轮」按钮改为「还原本轮」并保持同样的保留记录语义。窗口过窄时桌面端辅助按钮自动换行，不与记录条/提示重叠。
- Android 渲染：
  - 修复相机移到棋盘边角/贴近方块时的渲染错误：所有方块面、底板面、阴影在裁切空间做近平面裁剪后再投影，批量网格中对跨越近平面的方块改用裁剪路径绘制；
  - 大棋盘批量网格只包含视锥可见且屏幕内的方块（按四角射线反投影求可见区间），大幅降低边角/近距离视角的顶点与填充开销；
  - 缓存背景渐变与光晕 Paint 资源、去掉每帧临时数组分配；下沉动画改为版本号触发，不再每帧扫描全部方块；
  - 俯仰接近 1.5 时改用与桌面一致的平滑上方向向量，避免翻转。
- 相机（三端统一）：
  - 去掉静止自动摆动；拖拽/平移开始时先吸收当前惯性再跟随；
  - 双指扭转按事件增量累计，跨 ±π 连续不跳变；Android 端双指手势重写为锚定的捏合 + 平移 + 扭转，与桌面端同一套数学；单指/双指切换不再跳变；
  - 俯仰采用更小的橡皮筋余量并限制渲染最大仰角 1.52 rad，上方向平滑过渡；
  - 平移/缩放保持软边界，松开后弹簧平顺回正；大棋盘飞向赢家时以赢家为中心缩放，边角赢家不再被拉回棋盘中心。
- 桌面端空闲渲染：事件驱动重绘，仅动画期间连续出帧（不影响交互响应）。
- 测试：新增配置解析/读写、不重复开关、还原本轮、连续扭转角度等单元测试（未在本机执行构建，按计划待用户确认后再构建）。

## 0.4.0

- Android 版本号 0.4.0（versionCode 4）；桌面端同步为 0.3.0。
- Android 发布签名参数可自定义（含密钥）
  - 密钥文件、库口令、密钥别名、密钥口令均可覆盖，优先级：环境变量 → Gradle `-P` 属性 → 属性文件 → 默认密钥 → 调试密钥。
    - 环境变量：`ANDROID_KEYSTORE_PATH`、`ANDROID_KEYSTORE_PASSWORD`、`ANDROID_KEY_ALIAS`、`ANDROID_KEY_PASSWORD`；另有 `ANDROID_KEYSTORE_PROPERTIES`（指定属性文件路径）与 `ANDROID_KEYSTORE_BASE64`（密钥文件 base64，CI 用）。
    - Gradle 属性：`-PandroidKeystorePath=... -PandroidKeyStorePassword=... -PandroidKeyAlias=... -PandroidKeyPassword=...`；另有 `androidV1Signing`～`androidV4Signing` 开关签名方案。
    - 属性文件：默认 `~/.android/lucky-grid-3d-release.properties`，键名 `storeFile` / `storePassword` / `keyAlias` / `keyPassword`（或 `android*` 形式）。
  - CI 改为 Secrets 优先、同名 Variables 兜底。
  - **签名说明**：未提供任何覆盖时签名与 0.3.0 相同（默认发布密钥 `CN=Lucky Grid 3D, OU=Android, O=ksirf, C=CN`，SHA-256 `4B:97:3E:...:3B:08:75`），可直接覆盖升级；改用其他密钥签出的 APK 签名不同，设备需先卸载旧版。
- Waydroid 闪退复查：0.1.0 的闪退源于 Material3 `ButtonGroup` 测量策略抛 `IllegalArgumentException`，0.2.0 起已改为普通 `Row` 布局；0.4.0 未改动该处。

## 0.3.0（b9bb901）

- 桌面端（Windows / Linux）：
  - 触控支持：单指拖动旋转、双指缩放/平移/扭转、点击判定带 10px 容差，触控时忽略系统合成鼠标事件（适配希沃白板等触屏设备）。
  - 一轮内不重复抽取；已抽方块整体变暗、缩小并下沉，赢家与滚动高亮保持原尺寸。
  - 统一单强调色（暖琥珀）中性深色界面，去掉霓虹配色；新增"新一轮"按钮与剩余个数显示。
  - 构建 Windows / Linux 的 x64 与 arm64 版本。
- Android：
  - 同样的不重复抽取、已抽方块变暗下沉规则与单强调色 Material You 风格。
  - 渲染优化：数字改为直接从共享数字字集位图逐位绘制，去掉每个号码的位图缓存，消除相机飞向赢家时的批量分配卡顿。
  - 构建 arm64 与 x86_64 两个 ABI 的 APK。

## 0.2.0（4a57b57）

- 数字范围上限 32768，相机操作更自由，Android 渲染改为批量 `drawVertices`。
- Linux 打包为 AppImage。

## 0.1.0

- 首个版本：Rust + wgpu 桌面端、Kotlin + Compose Android 端。
