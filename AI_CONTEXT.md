# Contexto Técnico para IA — Pulso Cívico

Referencia rápida de arquitectura, ABI, doble backend gráfico (**OpenGL ES 3.0 / Vulkan 1.1**), validación Khronos, logs y manejo de errores.

## Arquitectura de 3 capas

```text
Kotlin (PulsoApplication / MainActivity / FreezeWatchdog / CrashReportActivity / NativeBridge)
  │  Según graphics_settings.json ("gles3" | "vulkan"):
  │    - GLSurfaceView (EGL 3.0) o SurfaceView + PulsoVulkanThread (Vulkan 1.1)
  │  ScaleGestureDetector, IME, ClipboardManager, corrutinas Dispatchers.IO, fontScale = 1.0f fijo
  │  CrashReportActivity aislada en proceso :crash ante fallos JVM, nativos o congelamientos
  ▼
C++ nativo (native_ui/ -> libpulso_native_ui.so)
  │  RmlUi 6.2 + LunaSVG 3.2.1 + FreeType 2.13.3 + nlohmann/json 3.11.3
  │  VulkanContext (Vulkan 1.1 + VkPipelineCache + VK_LAYER_KHRONOS_validation opcional en API 26+)
  │  RmlRenderGLES3 (con caché binaria GLES 3.0 PCGB) / RmlRenderVK11 (SPIR-V vía glslc)
  │  LogManager (buffer circular 600 entradas) + CrashGuard (sigaction async-signal-safe)
  │  Cola thread-safe JNI -> hilo gráfico; snapshot lock-free para FreezeWatchdog; prioriza <filesDir>/mods/ui/
  ▼  C ABI (`native_ui/include/pulso_ffi.h` <-> `rust_core/src/ffi/`)
Rust 1.101.0 (rust_core/ -> libpulso_civico_core.so)
     Simulación política (`simulation/`) + Lua 5.5.1 (mlua vendored) + SVG generators
     Caché binaria `map_cache.rs` (PCGM/PCGP/PCGB) sobre `<cacheDir>`
     Renderizador 3D .glb dual:
       - `map_renderer.rs`: `glow` (OpenGL ES 3.0 + binarios de shaders)
       - `map_renderer_vk.rs`: `ash 0.38` (Vulkan 1.1, handles y `VkPipelineCache` prestados)
     Callback `pulso_set_log_callback` + `panic::set_hook` -> LogManager
     Features por defecto: `gles_renderer`, `vulkan_renderer`
```

## Contratos críticos que deben mantenerse sincronizados

1. **C ABI:** toda función exportada `pulso_*` en `rust_core/src/ffi/*.rs` debe coincidir en firma y tipos con `native_ui/include/pulso_ffi.h`. Toda cadena `char*` devuelta por Rust debe liberarse con `pulso_free_string()`.
2. **JNI:** `NativeBridge.kt` debe coincidir 1:1 con `native_ui/src/jni_bridge.cpp` (incluidos `nativeInit(assetManager, filesDir, cacheDir)`, `nativeGetDiagnosticSnapshot` sin bloqueo y los callbacks `onKeyboardVisibilityChanged`, `onFpsLimitChanged`, `onCopyTextRequested`, `onRendererRestartRequested` y `onFatalError`).
3. **Push constants Vulkan 1.1 (límite mínimo garantizado 128 B):**
   - `map_glb.{vert,frag}` <-> `VkPushConstants` (`map_renderer_vk.rs`): **96 bytes** (`mvp` 64 B + `color` 16 B + `light_dir` 16 B).
   - `rml_ui.{vert,tex.frag,col.frag}` <-> `UiPushConstants` (`rml_render_vk11.cpp`): **72 bytes** (`transform` 64 B + `translate` 8 B).
4. **Símbolos SPIR-V (`generated_spv.h`):** `CMakeLists.txt` compila los 5 shaders con `--target-env=vulkan1.1` y genera `kSpvMapGlbVert`, `kSpvMapGlbFrag`, `kSpvRmlUiVert`, `kSpvRmlUiTexFrag` y `kSpvRmlUiColFrag` (con `*_Size`).
5. **RenderPass estable en swapchain:** `VulkanContext::DestroySwapchainResources()` conserva `m_render_pass` entre recreaciones de swapchain (solo se destruye en `VulkanContext::Destroy()`) para no invalidar pipelines de `RmlRenderVK11` ni `GlbMapVulkanRenderer`.
6. **IDs RML <-> C++:** los atributos `id="..."` de `assets/ui/shell.rml` y las 10 pantallas en `assets/ui/screens/*.rml` están enlazados en los módulos del controlador (`app_controller.cpp`, `app_fonts_storage.cpp`, `app_screens_lobby.cpp`, `app_screens_game.cpp`).
7. **Capas del mapa político:** `map_renderer.rs` y `map_renderer_vk.rs` esperan `"leader"`, `"political"` o `"player_heatmap"`.
8. **Región 3D interactiva:** `new_game` y `world_map` contienen `<div id="map-viewport-slot" class="map-canvas-slot"/>`.
   - GLES3 convierte a origen inferior-izquierdo (`gl_y = m_height - r.y - r.h`).
   - Vulkan 1.1 usa origen superior-izquierdo directo (`r.x, r.y, r.w, r.h`) y matriz `perspective_rh_zo` con `proj.y_axis.y *= -1.0`.
9. **Khronos Vulkan Validation Layers:** `libVkLayer_khronos_validation.so` requiere **Android API 26+**. `VulkanContext::CreateInstance` verifica `android_get_device_api_level() >= 26` y `vkEnumerateInstanceLayerProperties` antes de activarla.
10. **Persistencia del usuario (`<filesDir>`):**
    - `<filesDir>/saves/autosave.json` (estado completo Rust JSON)
    - `<filesDir>/graphics_settings.json` (`renderer`: `"gles3"|"vulkan"`, `vulkan_validation`: `bool`, `fps_limit`: `30|60|120`, `font_size`: `"small"|"medium"|"large"`)
    - `<filesDir>/last_crash.log` (escrito por `CrashGuard`/`FreezeWatchdog`/`PulsoApplication` y consumido al reabrir)
    - `<filesDir>/mods/lua_scripts/` y `<filesDir>/mods/ui/`

## Caché regenerable en `<cacheDir>`

Android puede limpiar `<cacheDir>` en cualquier momento sin afectar partidas ni ajustes; los 3 subsistemas la reconstruyen automáticamente con escritura atómica (`.tmp` -> `rename`):

1. **Vulkan `VkPipelineCache`** (`<cacheDir>/vulkan/vulkan_pipeline_cache.bin`):
   - Cabecera `PCVK` v1 validada por `vendorID`, `deviceID` y `pipelineCacheUUID` del dispositivo (tope 16 MB).
   - Compartida entre `RmlRenderVK11` y `GlbMapVulkanRenderer` (`pulso_map_init_vk(..., pipeline_cache_raw)`).
2. **Mapa 3D y polígonos de picking en Rust** (`<cacheDir>/map_cache/`):
   - `glb_meshes_v1.bin` (`PCGM`) y `world_countries_v1.bin` / `playable_{MEX,ARG,COL}_v1.bin` (`PCGP`).
   - Formato little-endian propio (`std`), invalidado por hash FNV-1a 64-bit y longitud del origen.
3. **Binarios de shaders GLES 3.0** (`<cacheDir>/gles_shaders/`):
   - `rml_tex_v1.bin`, `rml_col_v1.bin` (`RmlRenderGLES3`) y `map_glb_v1.bin` (`map_renderer.rs`).
   - Contenedor `PCGB` comprobando `GL_NUM_PROGRAM_BINARY_FORMATS > 0`, llave sobre fuentes GLSL + `GL_RENDERER` + `GL_VERSION` y fallback automático a compilación GLSL si el driver rechaza el binario.

## Restricciones de entorno y plataforma

- **Android:** `minSdk = 24`, `targetSdk = 36`, `compileSdk = 36`, orientación fija `sensorLandscape`.
- **Distribución:** 2 APKs release separados (`arm64-v8a` y `armeabi-v7a`) para Uptodown/tiendas de terceros.
- **Sin Godot ni WebView:** prohibido reintroducir `gdext`, `godot_project/` o controles `WebView`/`Tauri`.
- **Entorno de edición:** cuando no haya `cargo`, `cmake`, `clang++`, `glslc` ni Android SDK instalados localmente, toda compilación nativa se ejecuta en GitHub Actions. No afirmar que Rust/C++/Vulkan/APK compilaron localmente si no se ejecutaron esas herramientas.
- **Vista previa web (`src/`):** es solo un stub mínimo `"Hello World"` del contenedor de desarrollo; no forma parte del APK Android.

## Licencias relevantes

- MIT / Apache-2.0 / BSD-3 / ISC en todas las librerías principales (`RmlUi`, `LunaSVG`, `nlohmann/json`, `mlua`, `glam`, `gltf`, `glow`, `ash`, `Khronos Vulkan-ValidationLayers`).
- FreeType (`VER-2-13-3`) tiene licencia dual **FTL / GPLv2**; se distribuye y enlaza bajo **FTL** (no copyleft).
- Fuentes del sistema Android (`/system/fonts/Roboto-*.ttf`) usadas como fallback.
