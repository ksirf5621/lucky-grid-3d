# 幸运抽号 · Lucky Grid 3D

用 Rust + wgpu 渲染的 3D 抽号盘：一块立体底板上紧密排列着许多**直角、较高的数字方块**，
每个方块上有一个数字。抽取范围可自由编辑（2–32768 个号码，数值 1–32768，最大 182×181 网格），
棋盘布局、底板尺寸与相机距离都会随号码数量自动调整。
每次抽取随机选出一个号码——被抽中的方块会**原地向上生长变高并亮起金色**，抽取过程中只需高亮某个方块（青色）即可。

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
Windows 下中文界面使用系统自带的微软雅黑（`C:\Windows\Fonts\msyh.ttc` / `msyhbd.ttc`）。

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
并在 Android 12+ 通过 **Material You 动态取色**跟随壁纸主题；低版本回退到同角色的深色配色。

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
./gradlew test                          # 22 个 JVM 单元测试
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
| 底部「新一轮」按钮 / 点按新一轮（抽完最后一个号码后自动开始） | 清空本轮已抽记录，所有方块恢复原状（剩余号码不足一个循环时可用） |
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
- **界面**（单一暖琥珀强调色 `ACCENT` + 中性炭黑 `SURFACE` + 中性墨色 `INK/INK_SOFT/INK_MUTED`；`src/shaders/ui.wgsl`，SDF 圆角矩形 / 描边 / 柔和阴影）：标题与副标题（显示当前范围与数量）、顶部范围编辑条（步进器 + 预设）、右上角结果卡片（大号号码 + 状态）、底部主按钮（抽取中变为“正在抽取… 点击立即揭晓”）、复位视角 / 退出按钮、左下角最近抽中记录、右下角操作提示。窄窗口时预设自动换到第二行。按字号分级设置字距（大号数字收紧、小号全大写标签放开），次级文字都带蓝色调并保证 4.5:1 以上对比度。
- **中英文**：内置 `LiberationSans-Bold.ttf` 渲染数字与英文；若系统装有 Noto Sans CJK（如 `/usr/share/fonts/noto-cjk/NotoSansCJK-*.ttc`）则自动加载中文界面，否则回退为英文界面。

## 项目结构

```
assets/              内置字体及许可证
packaging/linux/     AppImage 打包：AppRun、.desktop、图标、build-appimage.sh
screenshots/         运行截图
src/main.rs          应用状态、范围/网格布局、抽取逻辑、相机、动画、UI 布局、事件循环、单元测试
src/gfx.rs           wgpu 初始化、管线、缓冲与渲染流程（数字字集纹理 + mip 链、实例缓冲按需上传）
src/mesh.rs          程序化网格：直角方块（slab）
src/text.rs          字体加载、字形图集、数字字集（10 个数字）、UI 图元构建
src/shaders/scene.wgsl  背景、方块着色、1–5 位数字拼合与浮雕 / LOD 淡出、增高挤出、辉光与信标
src/shaders/ui.wgsl     2D 界面（字形、圆角矩形、描边、阴影）
android/             Android 版（Kotlin + Jetpack Compose，Material 3 Expressive）
  app/src/main/java/com/ksirf/luckygrid/
    Model.kt          布局常量、范围归一化、网格/方块位置、弹簧、橡皮筋、相机（自由偏航、平移、飞近赢家）
    LuckyState.kt     抽取状态机、方块动画通道、光晕、相机适配（Compose 快照状态）
    BoardCanvas.kt    混合 3D 棋盘渲染（小棋盘逐块深度排序；大棋盘批量 drawVertices + 数字字集位图缓存）
    Theme.kt          Material 3 Expressive 主题 + Material You 动态取色 + 棋盘配色
    LuckyScreen.kt    Compose 界面（按钮行、切换按钮、步进器、编辑对话框、单指 / 双指手势）
    MainActivity.kt   边到边显示、状态持久化、减弱动态检测
  app/src/test/java/com/ksirf/luckygrid/ModelTest.kt   19 个 JVM 单元测试
```

## 测试

```bash
cargo test
```

包含 12 个单元测试：方块网格居中且编号有序（含 1000 / 4096 / 16384 / 32767 / 32768 的大网格）、网格与相机距离随数量自适应（含末行居中）、范围归一化与步进器上下限（1–32768、2–32768）、1–5 位数字位数计算、抽取流程（停在目标、避免连续重复、抽取中再次请求会立即落定、选中方块增高并发光、历史记录正确）、修改范围后重建棋盘并过滤历史（含输入框键入新范围）、弹簧临界阻尼与速度交接、橡皮筋越界阻尼、相机 1:1 环绕拖动与甩动惯性、缩放上限随棋盘大小自适应 / 平移限制在棋盘内 / 飞近赢家、复位走最短方向、减弱动态模式下的短抽取。
