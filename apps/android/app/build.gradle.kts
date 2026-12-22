plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val repoRoot: File = rootDir.resolve("../..")
val sdkNdk = "27.1.12297006"
// Phones are arm64; pass -PbeatseamAbi=x86_64 for an emulator.
val abi = (project.findProperty("beatseamAbi") as String?) ?: "arm64-v8a"
val rustTarget = mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android").getValue(abi)
val jniLibsDir = layout.buildDirectory.dir("rust/jniLibs")
val bindingsDir = layout.buildDirectory.dir("rust/kotlin")

android {
    namespace = "tf.went.beatseam.compose"
    compileSdk = 36
    ndkVersion = sdkNdk

    defaultConfig {
        // Its own id, so it installs beside the React Native app (release and .debug) until it reaches parity.
        applicationId = "tf.went.beatseam.rust"
        minSdk = 26
        targetSdk = 36
        versionCode = 1
        versionName = "0.0.0"
        ndk { abiFilters += abi }
    }

    buildFeatures { compose = true }
}

// The Rust core is always built optimised: a debug build of the decoder can't keep up with playback.
val cargoBuild by tasks.registering(Exec::class) {
    workingDir = repoRoot
    environment("ANDROID_NDK_HOME", androidComponents.sdkComponents.sdkDirectory.get().dir("ndk/$sdkNdk").asFile.absolutePath)
    commandLine("cargo", "ndk", "-t", abi, "-P", "26", "-o", jniLibsDir.get().asFile.absolutePath, "build", "--release", "-p", "beatseam-ffi")
}

val uniffiBindgen by tasks.registering(Exec::class) {
    dependsOn(cargoBuild)
    workingDir = repoRoot
    commandLine(
        "cargo", "run", "--quiet", "-p", "beatseam-ffi", "--features", "bindgen", "--bin", "uniffi-bindgen", "--",
        "generate", "--library", "target/$rustTarget/release/libbeatseam_ffi.so",
        "--language", "kotlin", "--no-format", "--out-dir", bindingsDir.get().asFile.absolutePath,
    )
}

androidComponents {
    onVariants { variant ->
        variant.sources.java?.addStaticSourceDirectory(bindingsDir.get().asFile.apply { mkdirs() }.absolutePath)
        variant.sources.jniLibs?.addStaticSourceDirectory(jniLibsDir.get().asFile.apply { mkdirs() }.absolutePath)
    }
}

tasks.named("preBuild") { dependsOn(uniffiBindgen) }

dependencies {
    // UniFFI's generated Kotlin uses JNA to call the Rust library.
    implementation("net.java.dev.jna:jna:5.17.0@aar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")

    implementation(platform("androidx.compose:compose-bom:2025.09.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.activity:activity-compose:1.11.0")
}
