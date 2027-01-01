# 幸运抽号 · Lucky Grid 3D

用 Rust + wgpu 渲染的 3D 抽号盘：一块立体底板上紧密排列着许多**直角、较高的数字方块**，
每个方块上有一个数字。抽取范围可自由编辑（2–32768 个号码，数值 1–32768，最大 182×181 网格），
棋盘布局、底板尺寸与相机距离都会随号码数量自动调整。
每次抽取随机选出一个号码——被抽中的方块会**原地向上生长变高并亮起金色**，抽取过程中只需高亮某个方块（青色）即可。

**0.9.0 新增**：
- **全新 3D 轮盘（幸运轮盘）**：类「小决定」的决策转盘，桌面端与 Android 端均可在右上角「数字格 / 轮盘」分段切换条中切换：
  - **等分扇区、权重定概率**：最多 12 个选项，扇区一律等分（权重 3 的选项看起来和权重 1 一样大，只是命中概率是 3 倍）；选项卡内「编辑选项」面板可改名、调权重（1–20）、删行、添加新行。
  - **3D 质感**：圆形底座 + 倒角侧壁、深色外圈与轮毂盖、六个饱和扇区色（琥珀 / 天蓝 / 薄荷 / 紫罗兰 / 玫瑰 / 青），扇区文字与图标圆片贴合盘面透视并随盘旋转，固定指针（渐变楔形 + 沿边圆珠）、落定脉冲环、旋转中的轮毂环与尘粒。
  - **手势**：按住圆盘转动 1:1 跟随手指 / 鼠标；快速甩动带惯性进入旋转并落在随机扇区；轻点开始旋转（旋转中轻点立即跳到最终窗口揭晓）；在盘外拖动 / 双指捏合和平移仍可环绕、缩放相机（轮盘有独立的俯仰下限与缩放下限）。
  - **桌面端**：按住空格 / 轻点开始，长按 0.18 秒自动开始；选中的扇区保持高亮 2.4 秒；「还原」清空本轮已抽扇区；指针样式（渐变 / 锥形）可切换并写入配置。
  - **Android 端**：新增 `Wheel.kt`（与桌面同规则的权重、扇区几何与着落计算 + 旋转 / 甩动 / 捕获手势）与 `WheelCanvas.kt`（透视相机软件渲染，读写共享相机状态，支持单指转动与双指捏合 / 平移）；`WheelScreen.kt` 复用同一套 DESIGN.md 令牌（头部切换条、结果卡、选项卡与色片、本轮状态与偏好入口、主按钮 / 还原 / 复位、最近抽中条、底部编辑面板）；轮盘选项、历史、指针样式与当前舞台写入 SharedPreferences（`wheel_options` / `wheel_history` / `pointer_style` / `mode`），重启后恢复。
- **界面完整移植 prism_ui（FlClash 的设计系统，非模仿复刻）**：以 <https://github.com/chen08209/prism_ui> 为蓝本，按它的真实令牌与源码逐项移植到桌面端（Linux / Windows 共用代码）与 Android 端，源码与许可证说明见 `NOTICE.md` 与 `android/licenses/`（GPL-3.0）：
  - **HCT 配色**：`src/hct.rs`（桌面）与 `PrismColor.kt`（Android）逐行转录 prism_ui 内置的 Material color-utilities HCT 求解器（CAM16 hue / chroma + CIE L* tone），数值与 Dart 原版一致。
  - **`seededColorScheme`**：`src/prism.rs` / `PrismColor.kt` 移植 `seededColorScheme(seed, dark, style)`：`ColorStyle` 四种风格（vivid 鲜明 / tinted 着色 / soft 柔和 / monochrome 单色），Content / TonalSpot / Monochrome 调色板与角色音阶；深色 primary 取「种子 tone + 3 夹在 50..75」，浅色取 35..60 区间重解，`onPrimary` 在 60 分界处换墨；`SurfaceLevel`（page / card / block / inset）四级表面与 `floatingOf` / `chromeSurface`；`toPureBlack` 纯黑模式（仅深色）；成功 / 警告状态色、modalScrim 0.48 / 0.20、divider、glassCard / glassRaised / glassSheet / glassBorder 等角色。
  - **令牌**：`AppCorner`（none 0 / xs 4 / sm 8 / md 16 / lg 20 / xl 24 / xxl 28 / listGroup 26 / alert 34 / full 1000）驱动自绘的 `RoundedSuperellipseShape`（`AppShape` 的连续超椭圆圆角，指数 5）用于 `Shapes` extraSmall…extraLarge、卡片、弹层；`AppText` 字阶；`Space` 4 / 8 / 12 / 16 / 24 / 32；`Motion` 使用 prism_ui 的 `dropletSpring`（165, 0.8）与 `popupOpenSpring`（400, 0.754）。
  - **强调色预设**：默认预设 0 即 FlClash 的种子色 `#F44847`（FlClash 默认 `ColorStyle.vivid`），其余预设的色片显示「该种子在当前明暗下经 `seededColorScheme` 解出的 primary」；关闭强调色时回到经典暖琥珀种子 `#F4B45F`。
  - **Liquid Glass**：`src/glass.rs` + `src/shaders/prism_glass.wgsl`（桌面，wgpu）与 `Glass.kt`（Android，Compose `GraphicsLayer` 捕获 + `RenderEffect` 模糊 / 饱和度亮度矩阵 + 超椭圆裁剪 + 发丝描边）移植 prism_ui 的 `LiquidGlassStyle.regular / menu / tinted`（暗色玻璃底色 = card 表面 +7 tone，亮色 `0x8AFDFDFD`；menu 模糊 32、饱和度 1.75 / 2、亮度 1.8 / 1.1、无边光；tinted 用强调色 α 0.82），`standard` / `ultra` 两档（标准档去掉边缘 rim 模糊）与 `none` 关闭。桌面端片元着色器按 Dart 原版排列的 191 个 float `_look` 与 227 个 uniform 打包，带背景捕获图集与每帧模糊。
  - **偏好面板**：桌面右侧滑入面板与 Android 偏好面板都新增「色彩风格 · ColorStyle」与「液态玻璃 · Liquid Glass」分段条、「纯黑 · Pure black」开关（浅色时不可用）并与主题模式、强调色、色片并列；桌面配置新增 `theme_mode` / `color_style` / `pure_black` / `liquid_glass`，Android 写入同名 SharedPreferences 键。
- 桌面端 `cargo test` 68 项通过；Android `testDebugUnitTest` 66 项通过（轮盘 12 项、prism_ui 配色 23 项、其余 31 项）。

**0.7.3 新增**：
- **Windows 正式版不再弹出终端窗口**：release 构造改为纯 GUI 子系统（`windows_subsystem = "windows"`），日志不再显示在黑色控制台里；调试构造与测试仍保留控制台。
- **方块数字恢复满尺寸、更好辨认**：数字字集字号由 `cell * 0.82` 改回 `cell / 0.556`（约 460 px，占单元格高度约 90%，与 Android 一致），并修正字形在单元格内的居中。新增回归测试 `digit_atlas_fills_its_cells`；`cargo test` 41 项通过。
- **高亮方块数字改用深色 `on_accent` 墨色**：抽中赢家与滚动候选上的数字不再是白色，与 Android 端 `onPrimary` / `onTertiary` 一致；方块自发光跳过数字像素，辉光公告板改为环形（中心挖空），光晕只包围方块不再打到数字上。在强光 / 高饱和强调色下数字仍清晰（实测对比度 ≥ 4.5:1）。

**0.7.2 新增**：
- **去掉全部界面投影**（桌面端 + Android 端）：Material 3 用色调表面表达层级，界面不再绘制任何阴影（`DESIGN.md` §6 改为「仅色调，无投影」）。结果卡片、偏好设置面板、主按钮悬停辉光、步进器按压阴影全部移除；Android 端结果卡片与编辑范围对话框的 `shadowElevation` 同步清零。
- 修复阴影着色器在预扩展四边形边界处 alpha 未归零导致的硬边矩形色块（结果卡片周围的深色方框、主按钮悬停时的棕色方框光晕）。
- 新增回归测试 `desktop_ui_draws_no_shadow_quads`；`cargo test` 40 项、Android `testDebugUnitTest` 27 项通过。

**0.7.1 新增**：
- **桌面端控制台重排为居中单列**（`draw_ui_core`）：
  - 抽取范围卡片在上，其下依次是最近抽中条、状态行（本轮剩余胶囊 + 「偏好设置」胶囊）、操作行（主按钮胶囊 + 还原本轮 / 复位视角 / 退出）。每一行的左右边界都对齐到卡片内边距，圆角之间留出等距空隙。
  - 抽取范围卡片内宽由最宽一行内容决定并限制在窗口边距内：窄窗口下先收缩数值框宽度，再收紧标签间距；预设色片自动换行，不再溢出卡片。
  - 「本轮剩余」胶囊按内容宽度居中排布，去掉叠在胶囊上的灰色次要文字，背景不再偏移。
  - 去掉操作行上方的「左键拖动 / 拖动平台退出收放」提示行（与按钮文字重叠）；结果卡片去掉一条多余的横向分隔线。
  - 新增 7 项无头 UI 布局测试（`TextSystem::headless`，无需 GPU）：dock 单列与等内边距、圆点状态胶囊文字居中、无提示行、无分隔线、任意文字不重叠、窄窗口换行不溢出、缩放无关。
- **Android 端 Material 3 审计修复**（详见下）：
  - 清掉 6 个未使用导入；开关行改用 `toggleable(role = Switch)` 语义并补充 `stateDescription`。
  - 范围步进器的减 / 加按钮与数值框、预设色片、偏好设置入口补齐 Material 3 48 dp 最小触摸目标（视觉尺寸不变）；结果卡片合并语义并朗读当前状态；历史记录条、抽取范围数字框、强调色色片补充朗读标签；输入对话框的「最大」字段 IME 动作改为「完成」，空值时显示占位符。
  - 首次使用的手势提示移到舞台左上角并放进独立的色调胶囊，首次抽取后自动收起；启动窗口背景由 `#0E1116` 改为 `#0F0E0F`，与 `Surface.lowest` 令牌一致。
  - Android `testDebugUnitTest` 27 项通过；桌面端 `cargo test` 39 项通过。

**0.7.0 新增**：
- **设计系统**：新增 `DESIGN.md`（色调表面 / 单一强调色 / 圆角与间距阶梯 / 字体阶梯 / 五种材质 / 组件规范 / 动效与无障碍），桌面端（`src/design.rs`、`src/icons/`、Noto Sans 内置字体）与 Android 端（`Theme.kt` 的 `DesignTokens`）共用同一套令牌；参照 Dux Modular Shell 与 Material 3 Expressive 的视觉语言，为抽号盘独立定义。
- **修复 3D 方块数字镜像/倒置**：顶面纹理坐标与相机方向相反导致数字颠倒，现按相机方向采样，并有回归测试。
- **修复桌面端关闭窗口时的段错误**：退出前先释放 wgpu 表面。

**0.6.0 新增**：
- **已抽号码只降高、不缩小**：开启不重复后，抽过的号码保持完整占地（不再缩小），只把高度降低（约 0.32）并变暗；桌面与 Android 一致，数字保持原尺寸。放回（还原本轮）时平滑弹回原高度。
- **棋盘加高**：方块高度 0.42 → 0.46，底板厚 0.34 → 0.46，边框 0.42 → 0.46，棋盘整体更厚实，比例保持协调。
- **偏好聚合面板（FLClash / Prism 风格）**：
  - 桌面端：底部新增「偏好设置」胶囊按钮与状态标签，点击打开右侧滑入面板；面板内为三枚大号胶囊开关（不重复抽取 / 减弱动效 / 强调色 · Material You）和一个分组卡片 + 强调色种子色片。开关滑块带缓动与按压回弹，背景变暗且下方界面不透传点击。
  - Android 端：标题栏新增设置按钮，打开 FLClash / Prism 风格的 `ModalBottomSheet` 底部面板；三枚大号 `Switch` 行 + 一排强调色圆形色片（自动/Monet 为渐变色片）。「不重复抽取」从抽取范围卡片移入面板，范围卡片仍显示本轮状态。
- **强调色 · Material You（Monet 种子取色）**：
  - 由一个种子色经 HSL 推导强调色（保留色相并微移、饱和度收敛到 0.42–0.72、亮度提到 0.62–0.85），同时驱动 UI 强调色、桌面着色器的赢家/滚动/背景氛围、光晕与尘埃，以及 Android Material 主题色板。
  - 预设：琥珀、湛蓝、翠绿、紫罗兰、玫瑰、自动 / Monet。桌面端「自动」优先读取 Linux GNOME `accent-color` 偏好，否则按分钟轮换；Android 端「自动」在 12+ 跟随壁纸动态取色，旧版本按预设种子回退。
  - 关闭强调色回到经典暖琥珀。
  - 配置新增键：`accent_on`（布尔）、`accent_seed`（`0xRRGGBB` 或 `auto`）、`accent_preset`（0–5）；Android 端保存为 `accent_on` / `accent_preset`。选任一种子会自动开启强调色。
- **减弱动效**：偏好面板内的独立大号开关；桌面端 `reduced_motion` 配置与 `LUCKY_REDUCED_MOTION` 环境变量仍有效；Android 端系统「移除动画」仍会强制减弱。

**0.5.0 新增**：
- **配置文件**：桌面端（Windows / Linux）把全部偏好写入系统标准用户配置目录
  - Linux：`$XDG_CONFIG_HOME/lucky-grid-3d/config.toml`（默认 `~/.config/lucky-grid-3d/config.toml`）
  - Windows：`%APPDATA%\lucky-grid-3d\config.toml`
  - 可用环境变量 `LUCKY_GRID_CONFIG` 指定其他路径；启动时读取，偏好变化时自动写回（原子写入）。
  - 内容：`min` / `max`（抽取范围）、`no_repeat`（是否不重复抽取）、`reduced_motion`（减弱动效，仍可被 `LUCKY_REDUCED_MOTION` 环境变量强制开启）、`history`（最近抽中记录）。格式为简单的 `key = value` 文本，可手工编辑。
  - Android 端偏好存于应用私有 `SharedPreferences`（`lucky`），卸载后清除是 Android 的自然行为；新增 `no_repeat` 项。
- **不重复抽取开关**：三端都新增开关，可随时自由决定是否启用不重复抽取。关闭时所有号码都可重复抽中、已下沉方块立即弹回，剩余计数隐藏。
- **还原本轮按钮**：Android 主操作行新增「还原本轮」（桌面端原有的「新一轮」改为「还原本轮」）——无需抽完即可把所有已抽号码复位，方块弹回，最近抽中记录保留。
- **Android 渲染修复与提速**：
  - 近裁剪面裁剪：所有多边形与方块顶面在裁切空间做 Sutherland–Hodgman 近平面裁剪，相机贴近棋盘边角或被方块遮挡时不再出现巨大的拉伸/错位多边形；
  - 批量网格只提交视锥内（按屏幕四角射线求与棋盘的可见区间）且在屏幕范围内的方块，不再每帧绘制全部 3 万块；
  - 顶面数字与动态方块只在可见区间内遍历；静止数字在不可读时直接跳过；背景渐变与光晕资源缓存，不再每帧分配；
  - 下沉动画版本号驱动批量顶点重建，不再每帧全表扫描 `drawn` 数组。
- **相机平滑**：
  - 三端去掉静止时的自动摆动（sway），视角真正停稳；拖拽时先按住当前视角再开始，松开/双指切换不再跳变；
  - 双指扭转改为逐事件累计角度（±π 处连续），扭过半圈也不会突然反向；Android 双指新增与桌面一致的「捏合 + 平移 + 扭转」锚定手势；
  - 俯仰接近正上方时上方向向量平滑过渡到「远离相机」方向并限制最大俯仰，任何角度都不会翻滚/翻转；平移/缩放加入软化边界与平滑过渡，棋盘边角不再sudden偏转；
  - 大棋盘抽中后飞向赢家时始终围绕赢家自身缩放，靠近边角的赢家不会被「拉」向棋盘中心。
- **桌面端空闲时不再持续渲染**：事件等待模式 + 仅在动画进行时请求下一帧，静止时 CPU / GPU 占用大幅下降。

**0.4.0 新增**：
- **Android 发布签名完全可自定义**（密钥文件、库口令、别名、密钥口令；环境变量 / Gradle `-P` 属性 / 属性文件 / base64，CI 支持 Secrets 或同名 Variables），默认仍使用原发布密钥，可直接覆盖升级。
- CI 与文档完善；新增 `CHANGELOG.md`。

**0.3.0 新增**：
- **触控适配**（Windows / Linux，特指 Windows 触控一体机与希沃白板）：winit 在 Windows 上把触摸（`WM_TOUCH` / `WM_POINTER`）以 `WindowEvent::Touch` 送给应用，之前只处理鼠标事件，所以触控完全没反应。现在新增触摸状态机：点按按钮 / 棋盘、单指 1:1 拖动环绕（越过 slop 后从按下点起算，无跳变）、双指捏合缩放 + 平移 + 旋转，并忽略触屏合成的鼠标事件，触控时自动放大控件与命中区域（含 7px 外扩）。
- **不重复抽取**：一轮中已抽过的数字不会再次被抽到；已抽过的方块**整体变暗并缩小、下沉**，正常方块更亮更高；抽完最后一个号码后停顿 1.6 秒自动开始新一轮，也可随时点击新增的「新一轮 / New round」按钮。
- **UI 统一重做**：去掉蓝色调霓虹配色，改为中性炭黑表面 + 单一暖琥珀强调色（主按钮、当前结果、最近抽中）；桌面端方板也改为中性灰。
- **全平台 x64 / ARM64**：Windows（`x86_64-pc-windows-msvc` 与 `aarch64-pc-windows-msvc`）、Linux（`x86_64` 与 `aarch64` AppImage）、Android（`arm64-v8a` 与 `x86_64` APK）都由 CI 矩阵分别构建。
- **Android 流畅度**：去掉了按号码缓存的染色位图（相机飞向大棋盘赢家时会瞬间创建/绘制上百张位图造成卡顿），改为直接用 5×2 数字字集贴图 + 4 支按颜色过滤的画笔逐位拼出数字，零位图分配；批量渲染仍保留 `drawVertices` 路径。

**0.2.0 新增**：范围上限扩大到 32768（数字改为 10 个字形的静态数字字集，在着色器里拼出 1–5 位号码，缩小时按屏幕像素大小自动淡出）；
相机更自由（360° 自由环绕、更大的俯仰范围、随棋盘大小自适应的缩放、平移、动态近远裁剪面）；
大棋盘（>400 块）改用平滑颜色波浪与按需上传的实例缓冲；抽中时若方块在屏幕上太小，相机会自动飞近赢家；Android 版同步到 32768。

![idle](screenshots/idle.png)

| 抽取中（青色高亮 + 轻微增高） | 抽中结果（金色高亮 + 原地增高突出） |
| --- | --- |
| ![rolling](screenshots/rolling.png) | ![selected](screenshots/selected.png) |

范围 1–144 时自动切换为 12×12 网格（0.1.0 截图），模型随范围缩放：

![range 1-144](screenshots/range144.png)

## 运行

```bash
cargo run --release
```

需要可用的图形环境：Wayland 或 X11 桌面（Vulkan 优先，自动回退到 OpenGL）。
Linux 下如缺少编译依赖，通常需要 `libwayland-dev`、`libxkbcommon-dev`、`libx11-dev` 等（由 `winit` 使用）。

Windows 版 `.exe` 由 GitHub Actions 自动构建（`.github/workflows/windows.yml`）：推送到 `main` 后，
在 Actions 的 `lucky-grid-3d-windows-x64` / `lucky-grid-3d-windows-arm64` 产物中下载 `lucky-grid-3d-windows-x64.exe` / `lucky-grid-3d-windows-arm64.exe`；打 `v*` 标签时会自动附加到 Release。
（x64 在 `windows-latest` 上构建并跑测试，ARM64 在 `windows-11-arm` 上构建。）

**触控（Windows 白板 / 触屏）**：应用处理 `WindowEvent::Touch`，在一体机和希沃白板上的手指触控与鼠标并列可用：
- 点按（位移小于 `TOUCH_SLOP = 10px`）按钮或棋盘等同左键单击；按住步进器会连续调整；
- 单指拖动 1:1 环绕（`drag_from_anchor`，越过 slop 才启动，从按下点起算无跳变，松手带甩动惯性）；
- 双指：捏合缩放、质心平移、绕两指连线旋转（`CameraState::gesture_to`），手指增减不跳变；
- 触屏合成的鼠标事件在触摸期间及松手后被忽略；一旦检测到触摸，界面控件放大并扩大命中区。
Windows 与 Linux 同样使用内置的思源黑体（Source Han Sans CN），不依赖系统字体；只有内置子集缺字时才回退到系统 CJK 字体（Windows 微软雅黑 / Linux Noto Sans CJK）。

### Linux 单文件 AppImage

Linux 版以 AppImage 分发（`lucky-grid-3d-x86_64.AppImage`，约 5 MB），下载后 `chmod +x` 直接运行，无需安装。
二进制只动态链接 glibc / libm / libgcc_s，Wayland、X11、Vulkan、OpenGL 都在运行时从系统加载，
所以 AppImage 里只打包可执行文件、`.desktop` 与图标，不捆绑任何驱动或系统库：

```bash
chmod +x lucky-grid-3d-x86_64.AppImage
./lucky-grid-3d-x86_64.AppImage
# 系统缺少 libfuse2 时可改用：./lucky-grid-3d-x86_64.AppImage --appimage-extract-and-run
```

本地构建：`packaging/linux/build-appimage.sh`（可设 `TARGET=aarch64-unknown-linux-gnu ARCH=aarch64` 交叉/原生构建 arm64）（首次会自动下载 `appimagetool` 到 `target/appimage-tools/`，
产物输出到 `dist/`）。CI（`.github/workflows/linux.yml`）在 `ubuntu-22.04` 上构建（glibc 2.35，可运行于 Ubuntu 22.04+、Debian 12+ 等），
产物名 `lucky-grid-3d-linux-x86_64` / `lucky-grid-3d-linux-aarch64`（ARM64 在 `ubuntu-22.04-arm` 上原生构建）；打 `v*` 标签时自动附加到 Release。

## Android 版（原生 Material 3 Expressive / Material You）

`android/` 目录是同一玩法的原生 Android 应用（Kotlin + Jetpack Compose，minSdk 26 / targetSdk 35），
界面使用 **Material 3 Expressive** 组件与动效（`MaterialExpressiveTheme` + `MotionScheme.expressive()`），
配色、形状（超椭圆圆角）、字阶、间距与动效令牌全部移植自 **prism_ui**（FlClash 的设计系统），默认强调色为 FlClash 的种子色 `#F44847`；偏好面板可选 ColorStyle 四种风格、纯黑模式、Liquid Glass 三档（关闭 / 标准 / 极致）与主题模式，写入 SharedPreferences（`theme_mode` / `color_style` / `pure_black` / `liquid_glass`）。

| 空闲 | 抽取中（第三色高亮） |
| --- | --- |
| ![android idle](screenshots/android-idle.png) | ![android rolling](screenshots/android-rolling.png) |

| 抽中结果（主色高亮 + 原地增高 + 底板光晕） | 范围 1–144（12×12） |
| --- | --- |
| ![android selected](screenshots/android-selected.png) | ![android range 144](screenshots/android-range144.png) |

**界面与动效**

- `MaterialExpressiveTheme`：自定义圆角形状 + 弹性运动方案；「开始抽取 / 复位」按钮按下即响应，`ToggleButton` 预设（`1–9` … `1–32768`、`2–32768`）按下时形状在圆角与胶囊之间形变，`LoadingIndicator` 用作抽取中的不确定进度指示，标题右侧的数量徽章使用 `MaterialShapes.Cookie12Sided` 花边形。
- 3D 棋盘在 Compose `Canvas` 上做透视投影（与桌面版相同的相机、方块比例、弹簧与橡皮筋模型），方块配色全部取自当前 Material 配色角色：普通方块 = `surfaceContainerHighest` 与主/次/第三色微混，抽中 = `primary` + `onPrimary`，滚动候选 = `tertiary` + `onTertiary`；高亮方块底部在底板上投出一圈加色光晕，顶部带柔光，数字按透视贴合在顶面上。数字来自一张 5×2 的数字字集位图（着色时按号码预着色并缓存），支持 1–5 位号码，方块顶面太小时自动隐藏；`≤400` 块的小棋盘逐块深度排序绘制完整立体面，更大的棋盘（最大 182×181）把所有静止方块顶面批量提交为带索引的 `drawVertices` 网格（相机不动时复用投影缓存），只对高亮 / 动画中的少数方块单独绘制，并以整板淡入代替逐块开场生长。
- 全部操作单指可达：点按棋盘或按钮开始抽取（抽取中再点一次立即揭晓）；单指拖动自由 360° 环绕（松手带甩动惯性、俯仰越界橡皮筋回弹）；双指捏合缩放、双指平移（1:1 跟随手指，限制在棋盘内）；`−` / `+` 步进器；点按数字框弹出输入对话框（1–32768、2–32768 个号码，超出自动调整）；「复位」弹簧复位视角；底部显示最近 8 次抽中记录。
- 大棋盘在总览缩放下方块只有几个像素，抽中时相机会自动飞近赢家并把它的号码放大到可读，复位视角则回到全板总览并保留放大的金色信标光晕。
- 抽取范围与历史记录保存在 `SharedPreferences`；系统开启“移除动画”时自动切换为减弱动态模式（短抽取、无闪烁、无光晕呼吸）。
- 抽中结果通过触觉反馈（`HapticFeedbackType.Confirm`）提示。

**构建**

```bash
cd android
./gradlew assembleRelease               # 默认 arm64-v8a；需要 JDK 17 与 Android SDK 35
LUCKY_ABI=x64 ./gradlew assembleRelease # 或 -Pabi=x64：x86_64 版本
# 产物：android/app/build/outputs/apk/release/app-release.apk
./gradlew test                          # 66 个 JVM 单元测试
```

GitHub Actions（`.github/workflows/android.yml`）会在推送到 `main` 时运行测试并构建两个 ABI 的 APK，
产物名 `lucky-grid-3d-android-arm64` 与 `lucky-grid-3d-android-x64`；打 `v*` 标签时自动附加到 Release。

**Android 渲染性能**：此前每个号码首次出现时都会分配一张 ARGB_8888 位图并缓存（相机飞向大棋盘赢家时一瞬间批量创建并绘制上百张位图 → 掉帧）。现在数字直接由共享的 5×2 数字字集位图用 4 支按颜色过滤的画笔逐位绘制（`drawBitmap(atlas, srcRect, dstRect, paint)`），零位图分配、无缓存膨胀；批量 `drawVertices` 路径保留，已抽方块的颜色/高度变化只触发少量静态重建。

**签名**：所有 APK 默认用同一把专用发布密钥签名（别名 `luckygrid`），本地与 CI 共用，因此新版可以直接覆盖升级旧版。
签名参数（密钥文件、库口令、别名、密钥口令）全部可自定义，优先级从高到低：

1. 环境变量：`ANDROID_KEYSTORE_PATH`、`ANDROID_KEYSTORE_PASSWORD`、`ANDROID_KEY_ALIAS`、`ANDROID_KEY_PASSWORD`；
   另有 `ANDROID_KEYSTORE_PROPERTIES`（指定属性文件路径）与 `ANDROID_KEYSTORE_BASE64`（密钥文件内容的 base64，自动解码到临时文件，适合 CI）。
2. Gradle 属性：`./gradlew assembleRelease -PandroidKeystorePath=... -PandroidKeyStorePassword=... -PandroidKeyAlias=... -PandroidKeyPassword=...`
   （也可写进 `~/.gradle/gradle.properties`；另可用 `androidV1Signing`…`androidV4Signing` 开关签名方案）。
3. 属性文件：默认 `~/.android/lucky-grid-3d-release.properties`，键名可用 `storeFile` / `storePassword` / `keyAlias` / `keyPassword`（`storeFile` 相对属性文件所在目录，默认同目录下的 `lucky-grid-3d-release.keystore`）。
4. 都没有时回退到调试密钥签名。

CI 在构建前从仓库 Secrets（`ANDROID_KEYSTORE_BASE64` 及上述三个变量）解码出密钥文件再签名；
若 Secrets 未设置，则读取同名仓库/环境 Variables 作为覆盖（如 fork 后用自备密钥构建）。
密钥与凭据文件不进 git，请自行备份（丢失后将无法覆盖升级已安装的版本）。
版本变化见 [CHANGELOG.md](CHANGELOG.md)。
0.1.0 使用调试密钥签名，与 0.2.0 起的发布密钥不同：已安装 0.1.0 的设备需先卸载一次，之后版本可互相覆盖升级。

## 操作

**所有功能都可以只用鼠标完成**（键盘快捷键只是额外补充）：

| 界面控件 / 操作 | 作用 |
| --- | --- |
| 底部「开始抽取」按钮 / 点击任意方块 / `空格` / `回车` | 开始抽取（约 2.2 秒滚动后停在结果上） |
| 抽取中再次点击按钮或方块 / `空格` / `回车` | 立即停止滚动，直接落到结果（按下即响应） |
| 顶部「抽取范围」的 `−` / `+` | 调整最小 / 最大号码（按住可连续调整） |
| 点击范围数字框直接输入 | 输入新的最小 / 最大值，`回车` 或点击别处生效，`Esc` 取消，`Tab` 切换 |
| 预设按钮 `1–9` `1–36` `1–49` `1–100` `1–144` `1–256` `1–1000` `1–4096` `1–16384` `1–32768` `2–32768` | 一键切换常用范围（窗口窄时自动换行） |
| 底部「还原本轮 / 新一轮」按钮（抽完最后一个号码后自动开始新一轮） | 释放本轮已抽记录，所有方块弹回原状；最近抽中记录保留（剩余号码不足一个循环时可用） |
| 底部「复位视角」按钮 / `R` | 视角以弹簧动画复位到默认总览（绕了多圈时走最短方向） |
| 底部「退出」按钮 / `Esc` / `Q` | 退出 |
| 按住左键拖动 | 1:1 自由环绕（偏航 360° 无限制，俯仰 0.10–1.50 rad，越界橡皮筋回弹），快速甩动后带惯性滑行 |
| 按住右键 / 中键拖动（或 `Shift` + 左键拖动） | 在地平面上 1:1 平移视角（限制在棋盘范围内，松手弹簧归位） |
| 滚轮 | 缩放（弹簧平滑；放大上限随棋盘大小自适应，最大可把 182×181 棋盘的单个方块放大到可读，缩小时柔和回弹） |
| 触控：点按 | 等同左键单击（抽取 / 按钮 / 输入框） |
| 触控：单指拖动 | 1:1 环绕（越过 10px slop 起算，松手带惯性） |
| 触控：双指 | 捏合缩放 + 平移 + 旋转 |

环境变量 `LUCKY_REDUCED_MOTION=1` 开启减弱动态模式：方块直接就位（无开场生长）、抽取缩短为约 0.9 秒且高亮切换平缓不闪烁、无待机晃动与镜头惯性、结果不做弹跳放大。

## 功能与细节

- **3D 场景**：直角无倒角方块（程序化网格 `src/mesh.rs`，仅顶面 + 四个侧面，5 个四边形），方块尺寸 1.0、间距 1.035，紧凑排列；方块高度 0.42，带厚度的底板；渐变背景、焦点处柔光晕与漂浮尘埃粒子。
- **突出 = 增高**：方块底部始终贴着底板，被选中时只增加自身高度（`+0.52`），不会离开底板。滚动候选轻微增高（`+0.10`），最后 0.32 秒目标方块提前缓缓增高“预告”落点，开场时方块从底板里按对角线波浪依次长出。
- **自适应范围**：`Range::normalized` 把输入限制在 1–32768 且 2–32768 个号码；`grid_dims` 取最接近正方形的网格（36 → 6×6，20 → 5×4，10 → 4×3，144 → 12×12，32768 → 182×181），最后一行不满时居中；底板尺寸按网格计算，相机自动距离按 `2.14 × (边长 + 1.1)` 平滑过渡，所以号码越多模型越小、越少越大。输入框支持 5 位数字（桌面 `edit_push_digit` / Android `sanitizeDigits` 只保留数字并截断到 5 位）。
- **数字**：`fontdue` 光栅化 10 个数字，打包成一张静态数字字集（5×2 格、1280×704 R8，含 CPU 盒式滤波生成的 mip 链）；每个实例只携带 `num = [值, 位数, 0, 0]`，着色器按位数取 0.36 / 0.27 / 0.20 / 0.165 / 0.14 的字宽比例在顶面拼出 1–5 位号码，用多方向采样做出浮雕效果，并按 `fwidth` 估计的屏幕像素大小淡出（太小就隐藏，避免摩尔纹），远处自动使用低 mip。
- **相机**：偏航 360° 自由环绕（无限制），俯仰 0.10–1.50 rad；缩放上限随棋盘大小自适应（`max(1.6, 边长 × 0.08)` 倍，下限 0.04），所以 182×181 的棋盘也能放大到单块可读；右键 / 中键 / `Shift`+左键拖动平移（限制在棋盘范围内）；近远裁剪面随缩放动态调整；复位走最短方向。大棋盘揭晓时，若方块在总览缩放下小于 34px，相机自动飞近到约 48px 的目标缩放。
- **大棋盘**：方块数超过 400 时，开场不再逐块生长，改用约 1.3 秒的平滑颜色波浪；总览时赢家光晕随棋盘尺寸放大（`beacon`）并在高处方块上方形成一道金色信标，复位视角后仍能看到赢家位置。实例缓冲只在场景变化或重新分配时上传。
- **不重复抽取**：`drawn: Vec<bool>` 记录本轮已抽中的方块；`request_draw` 只在未抽中的池子里随机（池空/仅剩上次赢家时先开新一轮），滚动候选也只从池中选；落定后 `round_done_at` 记时，1.6 秒后自动 `new_round()`。已抽方块 `drawn` 通道弹簧到 1：着色器里变暗（亮度 ×0.42、去饱和、无高光）、缩小 30%、下沉 0.17；落定赢家与滚动候选在 `is_drawn_tile` 中保持满高亮直到下一次抽取。
- **随机抽取**：`rand::thread_rng()` 选取目标（不会与上一次结果立即重复）；滚动阶段快速切换候选（青色高亮 + 增高），减速后落到最终号码（金色高亮 + 增高 + 金色光晕）。滚动可随时打断：再次按下即从当前画面状态直接进入最后一段并落定。不依赖聚光灯 / 光束，只靠方块自发光与柔和光晕高亮。
- **流体交互**（参考 Apple *Designing Fluid Interfaces*）：所有按钮在按下瞬间即有反馈（下沉变亮），悬停时提亮并切换指针光标；范围输入框聚焦后显示闪烁光标；相机拖动 1:1 跟随，松手时把指针速度交给弹簧并向前投射落点，越界用橡皮筋阻尼；缩放、复位与结果数字弹跳均为弹簧驱动。
- **界面**（单一暖琥珀强调色 `ACCENT` + 中性炭黑 `SURFACE` + 中性墨色 `INK/INK_SOFT/INK_MUTED`；`src/shaders/ui.wgsl`，SDF 圆角矩形 / 描边；0.7.2 起不再绘制阴影）：标题与副标题（显示当前范围与数量）、顶部范围编辑条（步进器 + 预设）、右上角结果卡片（大号号码 + 状态）、底部主按钮（抽取中变为“正在抽取… 点击立即揭晓”）、复位视角 / 退出按钮、左下角最近抽中记录、右下角操作提示。窄窗口时预设自动换到第二行。按字号分级设置字距（大号数字收紧、小号全大写标签放开），次级文字都带蓝色调并保证 4.5:1 以上对比度。
- **中英文**：界面统一使用谷歌思源黑体（Source Han Sans CN，常规 + 粗体，随应用内置 `assets/SourceHanSansCN-*.otf`，OFL），中文与拉丁字母同一字族；3D 方块上的数字仍用内置 `LiberationSans-Bold.ttf`。系统装有 Noto Sans CJK 时只作为少数缺字的兜底。

## 项目结构

```
assets/              内置字体及许可证
packaging/linux/     AppImage 打包：AppRun、.desktop、图标、build-appimage.sh
screenshots/         运行截图
src/main.rs          应用状态、范围/网格布局、抽取逻辑、相机、动画、UI 布局、事件循环、单元测试
src/gfx.rs           wgpu 初始化、管线、缓冲与渲染流程（数字字集纹理 + mip 链、实例缓冲按需上传）
src/mesh.rs          程序化网格：直角方块（slab）
src/text.rs          字体加载、字形图集、数字字集（10 个数字）、UI 图元构建
src/design.rs        设计令牌（间距、圆角、字号、控件高度、材质、动效）与 DESIGN.md 锁定值校验
src/icons.rs         图标集（24 网格 Material Rounded 几何，栅格化进 UI 字形图集）
src/hct.rs           HCT 配色数学（移植自 prism_ui 内置的 material color-utilities）
src/prism.rs         prism_ui 设计令牌移植：seededColorScheme / ColorStyle / SurfaceLevel / AppCorner / 动效
src/glass.rs         prism_ui Liquid Glass 移植：LiquidGlassStyle 预设、uniform 打包、rim 参数
src/shaders/prism_glass.wgsl  Liquid Glass 片元着色器（WGSL 移植自 prism_ui/Flutter 的 liquid_glass.frag）
NOTICE.md            第三方许可证说明（prism_ui GPL-3.0、HCT、字体）
DESIGN.md            设计系统文档（视觉语言、令牌、组件、动效、无障碍）
src/shaders/scene.wgsl  背景、方块着色、1–5 位数字拼合与浮雕 / LOD 淡出、增高挤出、辉光与信标
src/shaders/ui.wgsl     2D 界面（字形、圆角矩形、描边）
android/             Android 版（Kotlin + Jetpack Compose，Material 3 Expressive）
  app/src/main/java/com/ksirf/luckygrid/
    Model.kt          布局常量、范围归一化、网格/方块位置、弹簧、橡皮筋、相机（自由偏航、平移、飞近赢家）
    LuckyState.kt     抽取状态机、方块动画通道、光晕、相机适配（Compose 快照状态）
    BoardCanvas.kt    混合 3D 棋盘渲染（小棋盘逐块深度排序；大棋盘批量 drawVertices + 数字字集位图缓存）
    Theme.kt          prism_ui 令牌与主题接线（ColorStyle / 纯黑 / Liquid Glass 模式、超椭圆 Shape、字阶、动效）
    PrismColor.kt     prism_ui 配色移植（HCT、seededColorScheme、SurfaceLevel、状态色、glass 角色）
    Glass.kt          prism_ui Liquid Glass 移植（LiquidGlassHost 捕获层、RenderEffect 磨砂 + 着色 + 发丝边、超椭圆）
    LuckyScreen.kt    Compose 界面（胶囊按钮行、分组开关卡片、胶囊步进器、编辑对话框、单指 / 双指手势）
    WheelScreen.kt    轮盘界面（开关板、结果卡、选项卡、编辑面板）
    UiIcons.kt        与桌面端一致的图标集（Material Rounded 路径）
    MainActivity.kt   边到边显示、状态持久化、减弱动态检测
  app/src/test/java/com/ksirf/luckygrid/ModelTest.kt   31 个 JVM 单元测试（含 prism_ui 预设 / Liquid Glass / 矩阵）
  app/src/test/java/com/ksirf/luckygrid/PrismColorTest.kt   23 个 HCT / seededColorScheme 单元测试
  app/src/test/java/com/ksirf/luckygrid/WheelTest.kt   12 个轮盘单元测试
  licenses/          第三方许可证（prism_ui GPL-3.0 与 NOTICE、JetBrains Mono OFL）
```

## 测试

```bash
cargo test
```

包含 12 个单元测试：方块网格居中且编号有序（含 1000 / 4096 / 16384 / 32767 / 32768 的大网格）、网格与相机距离随数量自适应（含末行居中）、范围归一化与步进器上下限（1–32768、2–32768）、1–5 位数字位数计算、抽取流程（停在目标、避免连续重复、抽取中再次请求会立即落定、选中方块增高并发光、历史记录正确）、修改范围后重建棋盘并过滤历史（含输入框键入新范围）、弹簧临界阻尼与速度交接、橡皮筋越界阻尼、相机 1:1 环绕拖动与甩动惯性、缩放上限随棋盘大小自适应 / 平移限制在棋盘内 / 飞近赢家、复位走最短方向、减弱动态模式下的短抽取。
