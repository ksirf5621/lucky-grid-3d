# 幸运抽号 · Lucky Grid 3D

用 Rust + wgpu 渲染的 3D 抽号盘：一块立体底板上紧密排列着许多**直角、较高的数字方块**，
每个方块上有一个数字。抽取范围可自由编辑（2–144 个号码，数值 1–999），
棋盘布局、底板尺寸与相机距离都会随号码数量自动调整。
每次抽取随机选出一个号码——被抽中的方块会**原地向上生长变高并亮起金色**，抽取过程中只需高亮某个方块（青色）即可。

![idle](screenshots/idle.png)

| 抽取中（青色高亮 + 轻微增高） | 抽中结果（金色高亮 + 原地增高突出） |
| --- | --- |
| ![rolling](screenshots/rolling.png) | ![selected](screenshots/selected.png) |

范围 1–144 时自动切换为 12×12 网格，模型随范围缩放：

![range 1-144](screenshots/range144.png)

## 运行

```bash
cargo run --release
```

需要可用的图形环境：Wayland 或 X11 桌面（Vulkan 优先，自动回退到 OpenGL）。
Linux 下如缺少编译依赖，通常需要 `libwayland-dev`、`libxkbcommon-dev`、`libx11-dev` 等（由 `winit` 使用）。

Windows 版 `.exe` 由 GitHub Actions 自动构建（`.github/workflows/windows.yml`）：推送到 `main` 后，
在 Actions 的 `lucky-grid-3d-windows-x64` 产物中下载 `lucky-grid-3d.exe`；打 `v*` 标签时会自动附加到 Release。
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

本地构建：`packaging/linux/build-appimage.sh`（首次会自动下载 `appimagetool` 到 `target/appimage-tools/`，
产物输出到 `dist/`）。CI（`.github/workflows/linux.yml`）在 `ubuntu-22.04` 上构建（glibc 2.35，可运行于 Ubuntu 22.04+、Debian 12+ 等），
产物名 `lucky-grid-3d-linux-x86_64`；打 `v*` 标签时自动附加到 Release。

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

- `MaterialExpressiveTheme`：自定义圆角形状 + 弹性运动方案；`ButtonGroup` 里的「开始抽取 / 复位」在按下时会按 Expressive 按钮组的方式伸缩，`ToggleButton` 预设（`1–9` … `1–144`）按下时形状在圆角与胶囊之间形变，`LoadingIndicator` 用作抽取中的不确定进度指示，标题右侧的数量徽章使用 `MaterialShapes.Cookie12Sided` 花边形。
- 3D 棋盘在 Compose `Canvas` 上做软件透视投影（与桌面版相同的相机、方块比例、弹簧与橡皮筋模型），方块配色全部取自当前 Material 配色角色：普通方块 = `surfaceContainerHighest` 与主/次/第三色微混，抽中 = `primary` + `onPrimary`，滚动候选 = `tertiary` + `onTertiary`；高亮方块底部在底板上投出一圈加色光晕，顶部带柔光，数字按透视贴合在顶面上。
- 全部操作单指可达：点按棋盘或按钮开始抽取（抽取中再点一次立即揭晓）；单指拖动环绕（松手带甩动惯性、越界橡皮筋回弹）；双指捏合缩放；`−` / `+` 步进器；点按数字框弹出输入对话框（1–999、2–144 个号码，超出自动调整）；「复位」弹簧复位视角；底部显示最近 8 次抽中记录。
- 抽取范围与历史记录保存在 `SharedPreferences`；系统开启“移除动画”时自动切换为减弱动态模式（短抽取、无闪烁、无光晕呼吸）。
- 抽中结果通过触觉反馈（`HapticFeedbackType.Confirm`）提示。

**构建**

```bash
cd android
./gradlew assembleRelease        # 需要 JDK 17 与 Android SDK 35
# 产物：android/app/build/outputs/apk/release/app-release.apk
./gradlew test                   # 17 个 JVM 单元测试
```

GitHub Actions（`.github/workflows/android.yml`）会在推送到 `main` 时运行测试并构建 APK，
产物名 `lucky-grid-3d-android`；打 `v*` 标签时自动附加到 Release。

## 操作

**所有功能都可以只用鼠标完成**（键盘快捷键只是额外补充）：

| 界面控件 / 操作 | 作用 |
| --- | --- |
| 底部「开始抽取」按钮 / 点击任意方块 / `空格` / `回车` | 开始抽取（约 2.2 秒滚动后停在结果上） |
| 抽取中再次点击按钮或方块 / `空格` / `回车` | 立即停止滚动，直接落到结果（按下即响应） |
| 顶部「抽取范围」的 `−` / `+` | 调整最小 / 最大号码（按住可连续调整） |
| 点击范围数字框直接输入 | 输入新的最小 / 最大值，`回车` 或点击别处生效，`Esc` 取消，`Tab` 切换 |
| 预设按钮 `1–9` `1–36` `1–49` `1–100` `1–144` | 一键切换常用范围 |
| 底部「复位视角」按钮 / `R` | 视角以弹簧动画复位 |
| 底部「退出」按钮 / `Esc` / `Q` | 退出 |
| 按住左键拖动 | 1:1 环绕旋转视角，快速甩动后带惯性滑行，超出角度范围有橡皮筋回弹 |
| 滚轮 | 缩放（弹簧平滑，超出范围会柔和回弹） |

环境变量 `LUCKY_REDUCED_MOTION=1` 开启减弱动态模式：方块直接就位（无开场生长）、抽取缩短为约 0.9 秒且高亮切换平缓不闪烁、无待机晃动与镜头惯性、结果不做弹跳放大。

## 功能与细节

- **3D 场景**：直角无倒角方块（程序化网格 `src/mesh.rs`，仅顶面 + 四个侧面，5 个四边形），方块尺寸 1.0、间距 1.035，紧凑排列；方块高度 0.42，带厚度的底板；渐变背景、焦点处柔光晕与漂浮尘埃粒子。
- **突出 = 增高**：方块底部始终贴着底板，被选中时只增加自身高度（`+0.52`），不会离开底板。滚动候选轻微增高（`+0.10`），最后 0.32 秒目标方块提前缓缓增高“预告”落点，开场时方块从底板里按对角线波浪依次长出。
- **自适应范围**：`Range::normalized` 把输入限制在 1–999 且 2–144 个号码；`grid_dims` 取最接近正方形的网格（36 → 6×6，20 → 5×4，10 → 4×3，144 → 12×12），最后一行不满时居中；底板尺寸按网格计算，相机自动距离按 `2.14 × (边长 + 1.1)` 平滑过渡，所以号码越多模型越小、越少越大。数字图集（12×12 格、2048²、170px 字格）在范围变化时按 `值 − 最小值` 重新生成，支持任意起始值（例如 100–199）。
- **数字**：`fontdue` 光栅化并打包成 R8 图集，着色器里用多方向采样做出浮雕效果（1 位、2 位、3 位数字分别用 126 / 108 / 78px 字号）。
- **随机抽取**：`rand::thread_rng()` 选取目标（不会与上一次结果立即重复）；滚动阶段快速切换候选（青色高亮 + 增高），减速后落到最终号码（金色高亮 + 增高 + 金色光晕）。滚动可随时打断：再次按下即从当前画面状态直接进入最后一段并落定。不依赖聚光灯 / 光束，只靠方块自发光与柔和光晕高亮。
- **流体交互**（参考 Apple *Designing Fluid Interfaces*）：所有按钮在按下瞬间即有反馈（下沉变亮），悬停时提亮并切换指针光标；范围输入框聚焦后显示闪烁光标；相机拖动 1:1 跟随，松手时把指针速度交给弹簧并向前投射落点，越界用橡皮筋阻尼；缩放、复位与结果数字弹跳均为弹簧驱动。
- **界面**（`src/shaders/ui.wgsl`，SDF 圆角矩形 / 描边 / 柔和阴影）：标题与副标题（显示当前范围与数量）、顶部范围编辑条（步进器 + 预设）、右上角结果卡片（大号号码 + 状态）、底部主按钮（抽取中变为“正在抽取… 点击立即揭晓”）、复位视角 / 退出按钮、左下角最近抽中记录、右下角操作提示。窄窗口时预设自动换到第二行。按字号分级设置字距（大号数字收紧、小号全大写标签放开），次级文字都带蓝色调并保证 4.5:1 以上对比度。
- **中英文**：内置 `LiberationSans-Bold.ttf` 渲染数字与英文；若系统装有 Noto Sans CJK（如 `/usr/share/fonts/noto-cjk/NotoSansCJK-*.ttc`）则自动加载中文界面，否则回退为英文界面。

## 项目结构

```
assets/              内置字体及许可证
packaging/linux/     AppImage 打包：AppRun、.desktop、图标、build-appimage.sh
screenshots/         运行截图
src/main.rs          应用状态、范围/网格布局、抽取逻辑、相机、动画、UI 布局、事件循环、单元测试
src/gfx.rs           wgpu 初始化、管线、缓冲与渲染流程（含数字图集按范围重建）
src/mesh.rs          程序化网格：直角方块（slab）
src/text.rs          字体加载、字形图集、数字图集（按范围生成）、UI 图元构建
src/shaders/scene.wgsl  背景、方块着色与数字浮雕、增高挤出、辉光
src/shaders/ui.wgsl     2D 界面（字形、圆角矩形、描边、阴影）
android/             Android 版（Kotlin + Jetpack Compose，Material 3 Expressive）
  app/src/main/java/com/ksirf/luckygrid/
    Model.kt          布局常量、范围归一化、网格/方块位置、弹簧、橡皮筋、相机
    LuckyState.kt     抽取状态机、方块动画通道、光晕、相机适配（Compose 快照状态）
    BoardCanvas.kt    软件 3D 棋盘渲染（透视投影、深度排序、顶面数字、加色光晕）
    Theme.kt          Material 3 Expressive 主题 + Material You 动态取色 + 棋盘配色
    LuckyScreen.kt    Compose 界面（按钮组、切换按钮、步进器、编辑对话框、手势）
    MainActivity.kt   边到边显示、状态持久化、减弱动态检测
  app/src/test/java/com/ksirf/luckygrid/ModelTest.kt   17 个 JVM 单元测试
```

## 测试

```bash
cargo test
```

包含 10 个单元测试：方块网格居中且编号有序、网格与相机距离随数量自适应（含末行居中）、范围归一化与步进器上下限、哈希范围、抽取流程（停在目标、避免连续重复、抽取中再次请求会立即落定、选中方块增高并发光、历史记录正确）、修改范围后重建棋盘并过滤历史（含输入框键入新范围）、弹簧临界阻尼与速度交接、橡皮筋越界阻尼、相机 1:1 拖动与甩动惯性、减弱动态模式下的短抽取。
