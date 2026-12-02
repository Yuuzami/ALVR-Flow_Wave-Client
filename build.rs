// Generates Rust FFI bindings for the Wave Native C API and links libwvr_api.so.
// Headers and the arm64-v8a .so come from the wvr_client AAR, extracted
// once to WAVE_SDK_DIR (see BUILD.md).

use std::{env, path::PathBuf};

fn main() {
    let sdk = env::var("WAVE_SDK_DIR")
        .unwrap_or_else(|_| "third_party/wave-sdk-5.2.0/extracted/wvr_client".to_string());
    let sdk = PathBuf::from(sdk);
    let include = sdk.join("include");

    println!("cargo:rustc-link-search=native={}", sdk.join("jni/arm64-v8a").display());
    println!("cargo:rustc-link-lib=dylib=wvr_api");
    // GLES3 + EGL for the render loop and decoded-buffer import.
    println!("cargo:rustc-link-lib=dylib=GLESv3");
    println!("cargo:rustc-link-lib=dylib=EGL");
    println!("cargo:rerun-if-changed=wrapper.h");
    println!("cargo:rerun-if-env-changed=WAVE_SDK_DIR");

    // bindgen's clang needs the NDK sysroot for system headers.
    let ndk = env::var("ANDROID_NDK_HOME")
        .or_else(|_| env::var("ANDROID_NDK_ROOT"))
        .expect("set ANDROID_NDK_HOME (cargo-ndk usually does)");
    let prebuilt = PathBuf::from(&ndk).join("toolchains/llvm/prebuilt");
    let host = std::fs::read_dir(&prebuilt)
        .expect("NDK llvm prebuilt dir missing")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.is_dir())
        .expect("no NDK prebuilt host toolchain");
    let sysroot = host.join("sysroot");

    // NDK's clang builtin headers; libc++'s include_next needs these and LLVM's
    // libclang doesn't supply them for this target.
    let builtin_include = std::fs::read_dir(host.join("lib64/clang"))
        .expect("NDK clang lib dir missing")
        .filter_map(|e| e.ok())
        .map(|e| e.path().join("include"))
        .find(|p| p.is_dir())
        .expect("no NDK clang builtin include dir");

    let bindings = bindgen::Builder::default()
        .header("wrapper.h")
        .clang_arg(format!("-I{}", include.display()))
        // Wave headers use C++ features but the API is extern "C".
        .clang_arg("-x")
        .clang_arg("c++")
        .clang_arg("-target")
        .clang_arg("aarch64-linux-android")
        .clang_arg(format!("--sysroot={}", sysroot.display()))
        .clang_arg(format!("-isystem{}", builtin_include.display()))
        .allowlist_function("WVR_.*")
        .allowlist_type("WVR_.*")
        .allowlist_var("WVR_.*")
        .derive_default(true)
        // Flat consts named exactly as the C enumerators.
        .default_enum_style(bindgen::EnumVariation::Consts)
        .prepend_enum_name(false)
        .generate()
        .expect("failed to generate Wave FFI bindings");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    bindings
        .write_to_file(out.join("wvr_bindings.rs"))
        .expect("failed to write bindings");
}
