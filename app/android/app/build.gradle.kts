import java.util.Properties

plugins {
    id("com.android.application")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

// Release signing (karar 0040): android/key.properties points to the keystore that
// android-sign.sh creates on the owner's own computer. Neither file goes into git.
val keyProps = Properties().apply {
    val f = rootProject.file("key.properties")
    if (f.exists()) f.inputStream().use { load(it) }
}

android {
    namespace = "com.magnup.app"
    compileSdk = 37
    ndkVersion = "27.0.12077973"

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        isCoreLibraryDesugaringEnabled = true
    }

    defaultConfig {
        applicationId = "com.magnup.app"
        minSdk = 26
        targetSdk = 36
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    signingConfigs {
        if (keyProps.getProperty("storeFile") != null) {
            create("release") {
                storeFile = file(keyProps.getProperty("storeFile"))
                storePassword = keyProps.getProperty("storePassword")
                keyAlias = keyProps.getProperty("keyAlias")
                keyPassword = keyProps.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            // Without key.properties the build is signed with the debug key: fine for
            // trying it out, not for Google Play or the download on magnup.com.
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
            isMinifyEnabled = false
            isShrinkResources = false
        }
    }

    packaging {
        jniLibs {
            // libmagnup_ffi.so comes from cargo-ndk (build-android.sh) and is already stripped.
            keepDebugSymbols += "**/libmagnup_ffi.so"
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

// flutter_secure_storage brings tink-android, the UnifiedPush connector brings tink (the
// full Java build, newer); one copy is enough and tink covers what tink-android has.
configurations.all {
    exclude(group = "com.google.crypto.tink", module = "tink-android")
}

dependencies {
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.5")
    // ScreenAudio.kt hooks into flutter_webrtc's audio processing, whose classes extend
    // WebRTC's own; only for compiling (flutter_webrtc brings it at run time). Keep the
    // version in step with flutter_webrtc's android/build.gradle.
    compileOnly("io.github.webrtc-sdk:android:150.7871.10")
}

flutter {
    source = "../.."
}
