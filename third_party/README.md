# third_party

This folder holds the **HTC VIVE Wave Native SDK 5.2.0**, which is proprietary to HTC and **cannot be redistributed**. Its contents are therefore excluded from this repository (see `.gitignore`). You must obtain it yourself before building.

1. Download the **Native Wave SDK 5.2.0** from the [VIVE developer site](https://developer.vive.com/resources/vive-wave/download/archive/) (an older release, so check the archive section) and accept HTC's license terms.
2. Place the following under `third_party/wave-sdk-5.2.0/`:

```text
third_party/wave-sdk-5.2.0/
  repo/                      Maven repository from the SDK (com/htc/vr/wvr_client/5.2.0/*.aar,
                             wvr.common.utils, vr.client.abi, wvr_permission_client, wvr_ime_client)
  extracted/wvr_client/      wvr_client-5.2.0.aar unzipped (an .aar is a zip file); must contain
                             include/wvr/*.h and jni/arm64-v8a/libwvr_api.so
```

`android/build.gradle` uses `repo/` as a local Maven repository, and `build.rs` reads the headers and `libwvr_api.so` from `extracted/wvr_client/` (override the location with the `WAVE_SDK_DIR` environment variable).
