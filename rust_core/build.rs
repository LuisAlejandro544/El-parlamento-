// Configura DT_SONAME en libpulso_civico_core.so solo al compilar cdylib para Android.
//
// Propósito y lógica:
// - Evita que `ld.lld` grabe la ruta absoluta de compilación en `DT_NEEDED` cuando CMake
//   enlaza `libpulso_native_ui.so` contra `libpulso_civico_core.so` en arm64-v8a o armeabi-v7a.
// - No afecta compilaciones ni pruebas unitarias en escritorio (Linux/Windows).
fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "android" {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libpulso_civico_core.so");
    }
}
