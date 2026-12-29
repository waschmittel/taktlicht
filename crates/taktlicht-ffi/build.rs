fn main() {
    println!("cargo::rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        // Rust cdylibs do not emit DT_SONAME by default; without it, CMake's IMPORTED
        // link embeds the build host's full path into libtaktlicht_jni.so's DT_NEEDED,
        // causing an immediate UnsatisfiedLinkError at runtime on Android.
        println!("cargo::rustc-cdylib-link-arg=-Wl,-soname,libtaktlicht_ffi.so");
        // Align ELF LOAD segments to 16 KB for Android 15+ 16 KB page-size devices.
        println!("cargo::rustc-cdylib-link-arg=-Wl,-z,max-page-size=16384");
    }
}
