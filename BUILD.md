# Building the client

The client is a Rust `cdylib` (`libalvr_client_wave.so`) loaded by the Java
`WaveActivity` host. It links the Wave Native `libwvr_api.so` and ALVR's
`client_core`.

This repository bundles `alvr-upstream/` (ALVR source, openvr headers
included). The HTC Wave SDK 5.2.0 is proprietary and is **not** included: download it
and place it in `third_party/wave-sdk-5.2.0/` as described in
[third_party/README.md](third_party/README.md) before building. No submodules to fetch.

## Prerequisites (Windows)

- Rust installed through rustup, with Cargo on `PATH`.
- Android SDK, including platform-tools, Android platform 33, and NDK
  **23.1.7779620**. Install these through Android Studio's SDK Manager.
- LLVM/Clang, including `libclang.dll`, for bindgen.
- JDK **11**. The project includes a Gradle **7.5.1** wrapper.
- Internet access for the first build to download Cargo and Gradle dependencies.

Run once in PowerShell:

```powershell
rustup target add aarch64-linux-android
cargo install cargo-ndk --locked
```

Set these variables in the terminal used to start the build; adjust paths to
match the installed tools:

```powershell
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:ANDROID_NDK_HOME = "$env:ANDROID_HOME\ndk\23.1.7779620"
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
$env:JAVA_HOME = "C:\Program Files\Eclipse Adoptium\YOUR-JDK-11-DIRECTORY"
$env:PATH = "$env:JAVA_HOME\bin;$env:ANDROID_HOME\platform-tools;$env:PATH"
```

The complete build has been verified in this workspace's path containing spaces.
A separate space-free copy is not required with the tested toolchain. If using a
copy anyway, copy the updated Rust sources, `alvr-upstream/`, and Android build
configuration together; a rebuild cannot pick up edits in a different copy.

## Build the debug APK

From the project root, run:

```powershell
.\android\gradlew.bat -p .\android :app:assembleDebug
```

Or, from the `android/` directory:

```powershell
.\gradlew.bat :app:assembleDebug
```

Gradle now performs all native build steps automatically:

1. `buildRust` runs `cargo ndk -t arm64-v8a -P 28 build` from the project root.
2. `stageRust` copies the newly built Wave library into generated JNI inputs.
3. Android's build tools package and sign the APK with the debug key, stripping
   native symbols as appropriate for packaging.

Cargo checks for Rust changes on every build and reuses unchanged compilation
outputs. Do **not** manually copy or strip the library into
`android/app/src/main/jniLibs/`; that directory is no longer a packaging input.
`libwvr_api.so` and the runtime bootstrap come from the Wave AAR in `third_party/`.

Output, relative to the project root:

```text
android/app/build/outputs/apk/debug/app-debug.apk
```

## Install and test

Enable USB debugging on the Flow, connect it, and accept its authorization prompt.
From the project root:

```powershell
adb devices -l
adb install --streaming -r .\android\app\build\outputs\apk\debug\app-debug.apk
```

Launch **ALVR Flow** on the headset, allow the microphone permission prompt to
resolve, and connect to the ALVR streamer. This client uses the vendored
**20.14.1** core. In the streamer, enable Controllers, Tracked, Hand skeleton, and
Hand tracking interaction; disable Only touch for button emulation. SteamVR input
2.0 can remain enabled for full skeletal hand devices. Restart SteamVR after
changing settings marked as requiring a restart.

For subsequent edits, repeat the Gradle build and streamed install. Keep the same
debug signing key to update the existing installation. A signature mismatch
requires the original key or an uninstall first; uninstalling removes app data.

## Logging and hand-input diagnostics

Keep the current diagnostics enabled while testing. Startup and negotiation logs
run once per initialization/connection; outgoing hand-state logs run only when
skeleton/controller-presence changes, not for every tracking packet. Tracking
flicker can produce additional state-change messages.

```powershell
adb logcat -s ALVR_WAVE
```

Expected messages include:

- `skeleton-only hand input revision 2`: identifies the updated native library.
- `Hand input negotiation: server=20.14.1, multimodal_protocol=true`.
- With both hands tracked: `skeletons: [true, true]` and
  `controller_motions: [false, false]` in the outgoing hand-input state.

The logger currently permits Info, Warn, and Error messages in both native build
profiles. Release compilation does not automatically remove these messages.
Existing decoded-frame and timewarp messages are periodic; they can be reduced
later if log volume becomes a concern. No logging cleanup is required to build
or use the fixed client.

## Debug versus release

Android's build type and Cargo's native build profile are separate choices:

| Area | Debug | Release |
| --- | --- | --- |
| Android debuggability | Enabled by default | Disabled by default |
| APK signing | Automatic local debug key | Requires an explicitly configured release key for an installable signed APK |
| Rust optimization with standard Cargo defaults | `cargo build`: unoptimized, debug information and debug assertions enabled | `cargo build --release`: optimized, debug information and debug assertions disabled by default |
| Native performance | Easier to debug; potentially more CPU overhead | Usually faster native processing; longer compilation |
| Logging | Governed by logger configuration | Info logs remain enabled here unless explicitly changed |
| Java shrinking/obfuscation | Not configured here | Not configured here either; release alone does not enable it |

**Current limitation:** the shared Gradle `buildRust` task always invokes
`cargo build` without `--release`. Therefore `:app:assembleRelease` currently
creates an Android release variant with a **debug-profile Rust library**, and no
release signing configuration is provided. It is not yet a production release
pipeline. Running `cargo build --release` separately does not change this, because
Gradle stages its own debug-profile output.

A proper release pipeline needs variant-specific Cargo tasks/output directories
and release signing. Keep using `assembleDebug` for the verified installable
build. An optimized native build may improve CPU-bound tracking/rendering work,
but it does not change the hand-input protocol or guarantee better Wi-Fi latency
or hardware-decoder throughput.

## Optional validation

From the project root:

```powershell
cargo ndk -t arm64-v8a -P 28 check
cargo test --manifest-path .\Cargo.toml -p alvr_packets --lib
```

The first command type-checks the Android client without producing an installable
APK. The second runs the host-side capability, negotiation, and skeleton-only
packet regression tests.
