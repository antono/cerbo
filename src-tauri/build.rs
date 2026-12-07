include!("../build-support/version.rs");

fn main() {
    // Android 15 and newer can use 16 KB memory pages, and a library aligned
    // to 4 KB pages makes the system warn on every start. NDK r27 still links
    // with 4 KB alignment by default.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-z,max-page-size=16384");
    }
    emit_version();
    tauri_build::build()
}
