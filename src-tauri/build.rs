include!("../build-support/version.rs");

fn main() {
    emit_version();
    tauri_build::build()
}
