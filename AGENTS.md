# Guía para Agentes de Código — Pulso Cívico

Reglas obligatorias al modificar este repositorio.

## 1. Arquitectura y tecnologías
- **Mantener el stack nativo:** Rust (`rust_core/`), Lua 5.5.1 (`assets/lua_scripts/`), RmlUi 6.2 en C++ (`native_ui/` + `assets/ui/`), doble backend **OpenGL ES 3.0 / Vulkan 1.1** (`glow` + `ash 0.38`) y Kotlin mínimo (`android/`).
- **No reintroducir Godot ni WebView:** tampoco usar Tauri ni frameworks que disparen el consumo térmico en teléfonos.
- **Sin fallbacks falsos en Kotlin:** si una función pertenece a Rust o C++, implementarla en Rust o C++ y exponerla por C ABI / JNI.
- **Dependencias reales y licencias seguras:** no añadir librerías con licencias copyleft que obliguen a abrir el código (evitar GPL/AGPL; FreeType se usa bajo FTL; Khronos Vulkan Validation Layers es Apache-2.0).

## 2. Diseño de UI y experiencia móvil
- **No rediseñar ni cambiar iconos/paleta sin petición explícita:** respetar `assets/ui/rcss/theme.rcss` y la estructura de pantallas separadas (9 del juego + `console_screen.rml` de logs).
- **Evitar minimalismo extremo y pantallas únicas mezcladas:** cada módulo mantiene su pantalla `.rml` y su botón de navegación.
- **Respetar `minSdk = 24`:** proteger APIs recientes en runtime (p. ej. `android_get_device_api_level() >= 26` para `libVkLayer_khronos_validation.so` y `Build.VERSION_CODES.P` para `Application.getProcessName()`). Usar corrutinas (`Dispatchers.IO`) en Kotlin para E/S y no bloquear el hilo principal ni los hilos gráficos.
- **Compatibilidad 32 y 64 bits:** todo cambio en Rust, shaders, CMake o Gradle debe compilar para `arm64-v8a` y `armeabi-v7a` en dos APKs separados (para Uptodown / APK de terceros).

## 3. Código, modularidad y diagnóstico
- **Explicación clara en cada archivo:** incluir comentarios breves al inicio describiendo propósito y lógica de cada módulo.
- **Cambios quirúrgicos:** no tocar lógica, diseño ni archivos que no sean necesarios para la tarea solicitada.
- **Sincronía FFI y JNI:** al cambiar `rust_core/src/ffi.rs`, actualizar `native_ui/include/pulso_ffi.h`; al cambiar `native_ui/src/jni_bridge.cpp`, actualizar `NativeBridge.kt`.
- **Vulkan 1.1 limpio para Khronos:** mantener push constants <= 128 B, `VkRenderPass` estable entre recreaciones de swapchain y sincronización correcta al liberar recursos.
- **Logs y errores visibles:** encaminar errores, warnings y pánicos hacia `LogManager` (`console_screen.rml`) y nunca ocultar fallos fatales (usar `ReportFatalError` / `CrashGuard` / `CrashReportActivity`).
- **Protección de nombres:** evitar nombrar archivos con marcas registradas protegidas por derechos de autor.
- **Idioma:** si existe `commit_message.txt`, mantenerlo en español y no modificarlo salvo petición expresa del usuario.

## 4. Flujo sin PC y pruebas
- **El usuario trabaja desde el teléfono:** mantener el repositorio ligero (no subir `.glb`, JSON de mapas pesados, `libVkLayer_khronos_validation.so` ni `target/`/`jniLibs/`).
- **Pruebas en Rust:** usar siempre `cargo check`, `cargo test` y `cargo clean` (sin dejar `target/` persistente). Si las herramientas nativas no están disponibles localmente, validar mediante GitHub Actions (`.github/workflows/build_and_test.yml`).
- **Validación local mínima disponible sin toolchain nativo:**
  - `python3 -m py_compile tools/*.py`
  - Validación XML (`xml.etree.ElementTree`) de `assets/ui/shell.rml` y `assets/ui/screens/*.rml`.
  - Verificación de correspondencia 1:1 entre `ffi.rs` <-> `pulso_ffi.h` y `NativeBridge.kt` <-> `jni_bridge.cpp`.
- **Honestidad de verificación:** indicar siempre con claridad qué se probó localmente y qué depende de la compilación real en GitHub Actions.
