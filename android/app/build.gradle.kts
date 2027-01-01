import java.io.File
import java.util.Base64
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// ---------------------------------------------------------------------------
// Release signing: every credential can be overridden locally or in CI.
//
// Precedence (highest first, csv = "storePassword,keyAlias,keyPassword"):
//   1. environment variables (CI secrets):
//        ANDROID_KEYSTORE_PATH            path to the .jks / .keystore file
//        ANDROID_KEYSTORE_PASSWORD        store password
//        ANDROID_KEY_ALIAS                key alias
//        ANDROID_KEY_PASSWORD             key password
//        ANDROID_KEYSTORE_PROPERTIES      path to a properties file (any of the above)
//        ANDROID_KEYSTORE_BASE64          base64 of the keystore bytes (written to
//                                         a temp file automatically - handy for CI)
//   2. -P<name>=value Gradle properties, e.g.
//        ./gradlew assembleRelease -PandroidKeystorePath=/path/to/key.jks \
//            -PandroidKeyStorePassword=... -PandroidKeyAlias=... \
//            -PandroidKeyPassword=...
//        or the same keys in ~/.gradle/gradle.properties / local gradle.properties
//   3. ~/.android/lucky-grid-3d-release.properties, whose keys may be either
//        storeFile / storePassword / keyAlias / keyPassword      (legacy names)
//        androidKeystorePath / androidKeyStorePassword / androidKeyAlias /
//        androidKeyPassword
//      (storeFile may be relative to the file's directory or absolute; a
//      default next to it is ~/.android/lucky-grid-3d-release.keystore)
//   4. Anything still unset falls back to Gradle's plain names
//        ANDROID_KEYSTORE_PATH / ANDROID_KEYSTORE_PASSWORD / ANDROID_KEY_ALIAS /
//        ANDROID_KEY_PASSWORD
//   finally, if no keystore is found at all, the debug config is used.
//
// Signature scheme toggles (all optional, default AGP behaviour = v1+v2+v3 on):
//   ANDROID_V1_SIGNING / ANDROID_V2_SIGNING / ANDROID_V3_SIGNING / ANDROID_V4_SIGNING
//   or -PandroidV1Signing=true ... (true/false).
//
// Keystores and password files must never be committed; add per-machine
// overrides in ~/.gradle/gradle.properties or the environment instead.
// ---------------------------------------------------------------------------

val defaultPropsFile = File(System.getProperty("user.home"), ".android/lucky-grid-3d-release.properties")
val propsFile = System.getenv("ANDROID_KEYSTORE_PROPERTIES")
    ?.takeIf { it.isNotBlank() }?.let(::File)
    ?: defaultPropsFile
val signingProps = Properties().apply {
    if (propsFile.isFile) propsFile.inputStream().use { load(it) }
}
fun signingValue(env: String, prop: String, legacy: String? = null): String? {
    // 1. environment
    System.getenv(env)?.takeIf { it.isNotBlank() }?.let { return it.trim() }
    // 2. Gradle properties
    (project.findProperty(prop) as String?)?.takeIf { it.isNotBlank() }?.let { return it.trim() }
    // 3. properties file
    listOfNotNull(legacy, prop).forEach { key ->
        signingProps.getProperty(key)?.takeIf { it.isNotBlank() }?.let { return it.trim() }
    }
    return null
}

// Resolve the keystore file: explicit path first, then default next to props.
val keystorePath = signingValue("ANDROID_KEYSTORE_PATH", "androidKeystorePath", "storeFile")
val legacyDefaultKeystore = File(System.getProperty("user.home"), ".android/lucky-grid-3d-release.keystore")
val explicitKeystore: File? = keystorePath?.let {
    val f = File(it)
    if (f.isAbsolute) f else File(propsFile.parentFile, it)
}
// ANDROID_KEYSTORE_BASE64 is a CI convenience: decode it into a temp file once.
val decodedKeystore: File? = System.getenv("ANDROID_KEYSTORE_BASE64")
    ?.takeIf { it.isNotBlank() && explicitKeystore?.isFile != true }
    ?.let { b64 ->
        val f = File(System.getProperty("java.io.tmpdir"), "lucky-grid-3d-signing.jks")
        f.outputStream().use { it.write(Base64.getDecoder().decode(b64.trim())) }
        f
    }
val releaseKeystore: File? = (explicitKeystore?.takeIf { it.isFile }
    ?: decodedKeystore
    ?: legacyDefaultKeystore.takeIf { it.isFile })

val signStorePass = signingValue("ANDROID_KEYSTORE_PASSWORD", "androidKeyStorePassword", "storePassword")
val signKeyAlias = signingValue("ANDROID_KEY_ALIAS", "androidKeyAlias", "keyAlias")
val signKeyPass = signingValue("ANDROID_KEY_PASSWORD", "androidKeyPassword", "keyPassword")
fun signingFlag(env: String, prop: String): Boolean? =
    signingValue(env, prop)?.lowercase()?.let {
        when (it) {
            "true", "1", "yes", "on" -> true
            "false", "0", "no", "off" -> false
            else -> null
        }
    }
val v1Signing = signingFlag("ANDROID_V1_SIGNING", "androidV1Signing")
val v2Signing = signingFlag("ANDROID_V2_SIGNING", "androidV2Signing")
val v3Signing = signingFlag("ANDROID_V3_SIGNING", "androidV3Signing")
val v4Signing = signingFlag("ANDROID_V4_SIGNING", "androidV4Signing")

// Which ABI this build targets: "arm64" (default) or "x64" (x86_64 emulators).
// The Gradle property `-Pabi=x64` or the env var LUCKY_ABI selects it.
val abi: String = (project.findProperty("abi") as String?)
    ?: System.getenv("LUCKY_ABI")
    ?: "arm64"

android {
    namespace = "com.ksirf.luckygrid"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.ksirf.luckygrid"
        minSdk = 26
        targetSdk = 35
        versionCode = 12
        versionName = "0.7.3"
        ndk {
            abiFilters += when (abi) {
                "x64" -> listOf("x86_64")
                else -> listOf("arm64-v8a")
            }
        }
    }

    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = releaseKeystore
                storePassword = signStorePass
                keyAlias = signKeyAlias
                keyPassword = signKeyPass
                v1Signing?.let { enableV1Signing = it }
                v2Signing?.let { enableV2Signing = it }
                v3Signing?.let { enableV3Signing = it }
                v4Signing?.let { enableV4Signing = it }
            }
        }
    }

    buildTypes {
        release {
            // Side-loadable release build signed with the fixed key; no shrinking
            // so the APK stays a single self-contained artifact.
            isMinifyEnabled = false
            signingConfig = signingConfigs.findByName("release")
                ?: signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    buildFeatures {
        compose = true
    }
    packaging {
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
        jniLibs.useLegacyPackaging = false
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2025.06.01")
    implementation(composeBom)
    // Material 3 Expressive (Material You dynamic color + expressive components).
    implementation("androidx.compose.material3:material3:1.4.0-alpha18")
    implementation("androidx.compose.material:material-icons-core")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.animation:animation")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")

    testImplementation("junit:junit:4.13.2")
}
