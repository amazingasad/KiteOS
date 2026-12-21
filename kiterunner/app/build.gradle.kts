// Role: KiteRunner app module — Compose UI, CMake JNI shim, cargo-ndk build of the Rust engine, CI-friendly signing.
import java.io.File

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val kiteVersion: String = (findProperty("kiteVersion") as String?) ?: "1.0.0"
val kiteVersionCode: Int = ((findProperty("kiteVersionCode") as String?) ?: "1").toInt()

android {
    namespace = "dev.kiteos.runner"
    compileSdk = 35
    ndkVersion = "27.0.12077973"

    defaultConfig {
        applicationId = "dev.kiteos.runner"
        minSdk = 26
        targetSdk = 35
        versionCode = kiteVersionCode
        versionName = kiteVersion
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
        externalNativeBuild { cmake { arguments += listOf("-DANDROID_STL=none") } }
    }

    externalNativeBuild {
        cmake {
            path = file("src/main/cpp/CMakeLists.txt")
            version = "3.22.1"
        }
    }

    signingConfigs {
        // Release keystore comes from environment (CI decodes it from GitHub Secrets).
        val ks = System.getenv("KITE_KEYSTORE_FILE")
        if (!ks.isNullOrBlank() && File(ks).exists()) {
            create("release") {
                storeFile = File(ks)
                storePassword = System.getenv("KITE_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("KITE_KEY_ALIAS")
                keyPassword = System.getenv("KITE_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfigs.findByName("release")?.let { signingConfig = it }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }

    buildFeatures { compose = true }

    packaging {
        jniLibs { useLegacyPackaging = false }
        resources.excludes += "/META-INF/{AL2.0,LGPL2.1}"
    }
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.10.01")
    implementation(composeBom)
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.8.7")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
}

// ---- Build the Rust engine (kiteos/runner-lib) for every ABI with cargo-ndk, before Android packaging.
val repoRoot: File = rootProject.projectDir.parentFile
val cargoNdk = tasks.register<Exec>("cargoNdk") {
    group = "kiteos"
    description = "Builds libkiteos_native.so (Rust) for all Android ABIs"
    workingDir = repoRoot
    val out = file("src/main/jniLibs")
    inputs.files(fileTree(File(repoRoot, "kiteos/core")) { exclude("target/**") }, fileTree(File(repoRoot, "kiteos/runner-lib")) { exclude("target/**") }, fileTree(File(repoRoot, "kiteos/romtool/src")))
    outputs.dir(out)
    commandLine(
        "cargo", "ndk",
        "-t", "arm64-v8a", "-t", "armeabi-v7a", "-t", "x86_64",
        "-o", out.absolutePath,
        "build", "--release", "-p", "kiterunner-native"
    )
}
tasks.matching { it.name == "preBuild" }.configureEach { dependsOn(cargoNdk) }
