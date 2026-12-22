# Beatseam for Android (Rust)

The Compose UI over the shared Rust core (`crates/beatseam-ffi`, `crates/beatseam-host`). It installs next to the
React Native app as `tf.went.beatseam.rust`.

## Building

Needs the Android SDK (path in `local.properties`, `sdk.dir=...`, or `ANDROID_HOME`), NDK 27.1.12297006, and:

```sh
rustup target add aarch64-linux-android
cargo install cargo-ndk
```

```sh
./gradlew assembleDebug                    # arm64-v8a
./gradlew assembleDebug -PbeatseamAbi=x86_64   # emulator (needs the x86_64-linux-android target)
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb shell appops set tf.went.beatseam.rust MANAGE_EXTERNAL_STORAGE allow
```

Gradle builds the native library (always in release mode) and generates the Kotlin bindings itself.

Rust panics go to logcat under the `beatseam` tag.
