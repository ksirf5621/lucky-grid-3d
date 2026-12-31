# 更新日志

每次有用户可感知的变化都记在这里；涉及签名变更时会单独说明。

## 未发布（fe67b15）

**Android 发布签名参数可自定义（含密钥）**
- 密钥文件、库口令、密钥别名、密钥口令均可覆盖，优先级：环境变量 → Gradle `-P` 属性 → 属性文件 → 默认密钥 → 调试密钥。
  - 环境变量：`ANDROID_KEYSTORE_PATH`、`ANDROID_KEYSTORE_PASSWORD`、`ANDROID_KEY_ALIAS`、`ANDROID_KEY_PASSWORD`；另有 `ANDROID_KEYSTORE_PROPERTIES`（指定属性文件路径）与 `ANDROID_KEYSTORE_BASE64`（密钥文件 base64，CI 用）。
  - Gradle 属性：`-PandroidKeystorePath=... -PandroidKeyStorePassword=... -PandroidKeyAlias=... -PandroidKeyPassword=...`；另有 `androidV1Signing`～`androidV4Signing` 开关签名方案。
  - 属性文件：默认 `~/.android/lucky-grid-3d-release.properties`，键名 `storeFile` / `storePassword` / `keyAlias` / `keyPassword`（或 `android*` 形式）。
- CI 改为 Secrets 优先、同名 Variables 兜底。
- **签名变更说明**：
  - 不提供任何覆盖时，签名与 0.3.0 完全相同（默认发布密钥 `CN=Lucky Grid 3D, OU=Android, O=ksirf, C=CN`），可直接覆盖升级。
  - 一旦改用自定义密钥（或其他自定义口令/别名），APK 签名即与原版不同；Android 不允许不同签名的包覆盖安装，用户需先卸载旧版。换用新密钥后，后续版本必须一直用同一把密钥，否则又要卸载。
  - 同一密钥下只改 v1～v4 开关不会改变证书指纹，但可能影响旧系统或较新系统的安装校验。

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
