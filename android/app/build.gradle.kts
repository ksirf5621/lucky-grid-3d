import java.io.File
import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// Dedicated release signing key shared by local and CI builds so every APK can
// upgrade the previous one. Credentials come from env vars
// (ANDROID_KEYSTORE_PATH / ANDROID_KEYSTORE_PASSWORD / ANDROID_KEY_ALIAS /
// ANDROID_KEY_PASSWORD) or from ~/.android/lucky-grid-3d-release.properties.
// CI decodes the keystore from the ANDROID_KEYSTORE_BASE64 secret into a file.
// Keep the keystore and the properties file backed up outside the repo.
val signingProps = Properties().apply {
    val file = File(System.getProperty("user.home"), ".android/lucky-grid-3d-release.properties")
    if (file.isFile) file.inputStream().use { load(it) }
}
fun signingValue(env: String, key: String): String? =
    System.getenv(env)?.takeIf { it.isNotBlank() }
        ?: signingProps.getProperty(key)?.takeIf { it.isNotBlank() }
val releaseKeystore: File? = (signingValue("ANDROID_KEYSTORE_PATH", "storeFile")?.let(::File)
    ?: File(System.getProperty("user.home"), ".android/lucky-grid-3d-release.keystore"))
    .takeIf { it.isFile }

android {
    namespace = "com.ksirf.luckygrid"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.ksirf.luckygrid"
        minSdk = 26
        targetSdk = 35
        versionCode = 2
        versionName = "0.2.0"
    }

    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = releaseKeystore
                storePassword = signingValue("ANDROID_KEYSTORE_PASSWORD", "storePassword")
                keyAlias = signingValue("ANDROID_KEY_ALIAS", "keyAlias")
                keyPassword = signingValue("ANDROID_KEY_PASSWORD", "keyPassword")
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
