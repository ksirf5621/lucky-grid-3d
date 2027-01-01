# 更新日志

每次有用户可感知的变化都记在这里；涉及签名变更时会单独说明。

## 0.7.1

- 版本号：桌面端 0.7.1；Android 0.7.1（versionCode 10）。签名参数未变，可覆盖安装。
- 桌面端控制台（Linux / Windows）重排为居中单列，修正 0.7.0 的几处重叠与错位：
  - 去掉操作行上方的「左键拖动 / 拖动平台退出收放」提示行——它与「还原本轮 / 复位视角 / 退出」等按钮文字重叠，信息价值低。
  - 抽取范围卡片内宽改为由最宽内容行决定（步进行 / 换行后的预设色片），左右内边距对称；窄窗口优先收缩数值框，第二个步进器不再凸出卡片。
  - 「本轮剩余」胶囊按内容宽度居中，去掉叠在胶囊上的灰色次要文字；胶囊背景不再偏移。
  - 结果卡片去掉一条多余的横向分隔线（右上角数字框内的黑线）。
  - 布局改为自底向上的居中列：范围卡片 → 最近抽中条 → 状态行（本轮剩余 + 偏好设置）→ 操作行（主按钮胶囊 + 次按钮），各行左右边界对齐卡片内边距。
  - 新增无头文本系统 `TextSystem::headless` 与 7 项布局回归测试：dock 单列与等内边距、圆点状态胶囊文字居中、无提示行、无分隔线、任意文字不重叠、窄窗口 560/480/420 换行不溢出、缩放无关（942×1012@1 与 1884×2024@2）。
- Android 端 Material 3 审计修复：
  - 清理 `LuckyScreen.kt` 中 6 个未使用导入。
  - `PrefSwitchRow` 由 `clickable(role = Switch)` 改为 `toggleable(value, role = Switch)`，补 `stateDescription`（已开启 / 已关闭）。
  - 范围步进器的减 / 加按钮与数值框、预设色片、偏好设置入口补齐 Material 3 48 dp 最小触摸目标（`minimumInteractiveComponentSize`，视觉尺寸不变）。
  - 结果卡片合并为单个语义节点并朗读状态（「本次抽中 N」）；本轮状态胶囊、历史记录胶囊、抽取范围数值框、强调色色片补充 `contentDescription` / `stateDescription`；次级按钮上的装饰性图标不再重复朗读。
  - 输入对话框「最大」字段的 IME 动作为「完成」并可直接确认；空值时显示占位符「0」；两个字段都有朗读标签。
  - 首次使用的手势提示移到舞台左上角、放入不透明色调胶囊，首次抽取后自动收起（不挡「点击下方按钮开始」与按钮）。
  - `colors.xml` 的 `window_bg` 由 `#0E1116` 改为 `#0F0E0F`，与 `Surface.lowest` 令牌一致，冷启动不再闪色。
- 测试：桌面端 `cargo test` 39 项通过；Android `testDebugUnitTest` 49 项通过；Android `assembleRelease` 生成 0.7.1 APK。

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
