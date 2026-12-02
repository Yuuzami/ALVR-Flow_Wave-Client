# ALVR Flow – Wave client for the HTC Vive Flow

An **unofficial** [ALVR](https://github.com/alvr-org/ALVR) client for the **HTC Vive Flow**, built on the VIVE Wave Native SDK instead of OpenXR. It lets you stream PC VR (SteamVR) to the Flow over Wi-Fi.

> [!IMPORTANT]
> **This is not an official ALVR port and is not created by, endorsed by, or associated with the ALVR project or its maintainers.** It is a community project that reuses ALVR's open-source client core. Do not report issues with this client to the ALVR project. Likewise, it is not affiliated with HTC or VIVE.

> [!NOTE]
> This project was largely written with the help of AI (Claude). It works well in practice, but expect rough edges. Only a **debug** build is currently available; no optimised release build is set up yet.

## Features

- Stereo video rendering on the Vive Flow (Wave Native SDK, hardware decoding)
- Headset audio to the headset speakers
- Microphone streaming from the headset to the PC
- Hand tracking (skeleton and hand interaction) sent to SteamVR
- Built on ALVR **v20.14.1** `client_core`; the streamer must be **v20.14.1**

## Requirements

- HTC Vive Flow
- A PC running **ALVR streamer v20.14.1** (the same version as the vendored client core) and SteamVR
- Wi-Fi network (5 GHz recommended)
- [`adb`](https://developer.android.com/tools/releases/platform-tools) on your PC to sideload the APK, with USB debugging enabled on the Flow

## Install the prebuilt debug APK

Download `ALVR-Flow-Wave-Client-v0.1.0-debug.apk` from the [Releases](../../releases) page, then:

```powershell
adb devices -l
adb install --streaming -r .\ALVR-Flow-Wave-Client-v0.1.0-debug.apk
```

The app is signed with the standard Android **debug** key (`CN=Android Debug`). Installing it for the first time works as normal. If you previously installed a build of this app (package `life.flow.alvr`) that was signed with a *different* debug key, `adb` fails with `INSTALL_FAILED_UPDATE_INCOMPATIBLE`; uninstall the old one first (this removes its app data):

```powershell
adb uninstall life.flow.alvr
```

## Usage

1. Start the ALVR v20.14.1 streamer on your PC.
2. In the streamer settings, enable **Controllers**, **Tracked**, **Hand skeleton** and **Hand tracking interaction**, and disable **Only touch for button emulation**. SteamVR input 2.0 can stay enabled. Restart SteamVR after changing settings that require it.
3. Launch **ALVR Flow** on the headset, accept the microphone permission prompt, and connect to the streamer from the ALVR dashboard.

To use the headset wired, add a 'Custom' Wired client type with the value `life.flow.alvr`.

### Microphone: streamer refuses to connect

If the streamer **refuses the connection while microphone audio is enabled**, the problem is most likely on the **streamer side**, not in this client. The ALVR streamer rejects the connection if it cannot find a virtual audio cable (for example VB-CABLE) on the PC. Install a virtual audio cable and select it in the ALVR audio settings, or disable the microphone option. See [alvr-org/ALVR#2900](https://github.com/alvr-org/ALVR/issues/2900) for details.

## Build from source

Full instructions, diagnostics and notes on debug vs. release are in [BUILD.md](BUILD.md). Summary (Windows):

**Prerequisites**

- Rust via rustup, plus `rustup target add aarch64-linux-android` and `cargo install cargo-ndk --locked`
- Android SDK with platform 33 and NDK **23.1.7779620**
- LLVM/Clang (`libclang.dll`) for bindgen
- JDK **11** (Gradle 7.5.1 is provided by the wrapper)
- The **HTC VIVE Wave Native SDK 5.2.0**, which is not distributed with this repository. Download it and place it in `third_party/` as described in [third_party/README.md](third_party/README.md).

**Build**

```powershell
$env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
$env:ANDROID_NDK_HOME = "$env:ANDROID_HOME\ndk\23.1.7779620"
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
$env:JAVA_HOME = "C:\Program Files\Eclipse Adoptium\YOUR-JDK-11-DIRECTORY"
$env:PATH = "$env:JAVA_HOME\bin;$env:ANDROID_HOME\platform-tools;$env:PATH"

.\android\gradlew.bat -p .\android :app:assembleDebug
```

The APK is written to `android/app/build/outputs/apk/debug/app-debug.apk`. Install it with `adb install --streaming -r <apk>`. Gradle runs the Rust build (`cargo ndk`) automatically.

## Repository layout

| Path | Contents |
| --- | --- |
| `src/` | Rust client (rendering, video, hands, pose, streaming) |
| `android/` | Android/Gradle project and the Java `WaveActivity` host |
| `alvr-upstream/` | Vendored ALVR v20.14.1 source (client core, packets, etc.) |
| `third_party/` | **Not included**: place the HTC VIVE Wave Native SDK 5.2.0 here to build (see [third_party/README.md](third_party/README.md)) |

## Credits

- Originally created by [Juspertinry](https://github.com/Juspertinry), who has consented to this MIT-licensed release.
- [ALVR](https://github.com/alvr-org/ALVR) by alvr-org and contributors (MIT).

## Third-party components

- **`alvr-upstream/`**: ALVR, © polygraphene and alvr-org, MIT licensed (see [alvr-upstream/LICENSE](alvr-upstream/LICENSE)).
- **HTC VIVE Wave SDK 5.2.0**: proprietary to HTC and subject to HTC's license terms. It is **not** included in this repository and is **not** covered by this project's MIT license; you must download it yourself to build from source. The prebuilt APK in Releases links against and bundles HTC's Wave runtime libraries.

## License

The original code in this repository is released under the [MIT License](LICENSE). Third-party components retain their own licenses as listed above.
