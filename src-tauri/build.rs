include!("../build-support/version.rs");

fn main() {
    // Android 15 and newer can use 16 KB memory pages, and a library aligned
    // to 4 KB pages makes the system warn on every start. NDK r27 still links
    // with 4 KB alignment by default.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-z,max-page-size=16384");
    }
    emit_version();
    // Android 15+ phones may use 16 KB memory pages, and Android warns about
    // (and Google Play refuses) a native library whose LOAD segments are
    // aligned to 4 KB, the NDK r27 linker's default. A build script's link
    // argument reaches the linker whatever RUSTFLAGS the Tauri CLI sets.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-z,max-page-size=16384");
    }
    tauri_build::build()
}
