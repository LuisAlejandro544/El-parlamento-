# README_AI — Arranque rápido para asistentes de IA

Lee este archivo primero si acabas de entrar al repositorio **Pulso Cívico**.

## Qué es el proyecto
Simulador político y legislativo horizontal para Android (`arm64-v8a` y `armeabi-v7a`) con mapa mundial 3D interactivo (México, Argentina y Colombia jugables), partidos configurables, Secretario General con **retratos SVG enriquecidos**, **calendario electoral con discursos en medios** (radio, TV y redes sociales), **Parlamento 3D** que inicia disuelto y se disuelve automáticamente el día de inicio electoral parlamentario, **selección manual o automática de candidatos a diputados**, **elecciones presidenciales con Presidente y Vicepresidente**, **leyes normales/constitucionales con 7 umbrales de votación**, editor legislativo en Lua 5.5.1, soporte de mods en caliente, **Consola de Logs** en vivo y **pantalla aislada de errores** (`CrashReportActivity`).

## Estado actual de arquitectura
- **Godot 4.8 fue eliminado por completo** (no buscar `godot_project/` ni `gdext`).
- **UI:** RmlUi 6.2 en C++ (`native_ui/` + `assets/ui/`, 17 pantallas `.rml` incluyendo `laws_screen.rml`, `custom_law_screen.rml`, `law_drafts_screen.rml`, `law_discussion_screen.rml`, `calendar_screen.rml`, `candidates_screen.rml`, `presidential_ticket_screen.rml`, `loading_screen.rml` y `console_screen.rml`). Sin WebView. Cambio instantáneo entre pestañas en partida (sin pantalla de carga).
- **Doble backend gráfico real:**
  - **OpenGL ES 3.0:** Rust `glow` + C++ `RmlRenderGLES3`.
  - **Vulkan 1.1:** Rust `ash 0.38` + C++ `VulkanContext` / `RmlRenderVK11` (shaders GLSL 450 compilados a SPIR-V por NDK `glslc`).
- **Calidad Vulkan:** **Khronos Vulkan Validation Layers** (`Apache-2.0`, API 26+) descargadas en CI y activables desde Ajustes.
- **Logs y recuperación ante fallos:** `LogManager` + `console_screen.rml` + `CrashGuard` (POSIX) + `FreezeWatchdog` (congelamientos / snapshot sin lock) + `PulsoApplication` + `CrashReportActivity` (`:crash`).
- **Caché regenerable (`<cacheDir>`):** `VkPipelineCache` (`vulkan/`), binarios de shaders GLES 3.0 (`gles_shaders/`) y mallas `.glb` / polígonos de picking en binario de Rust (`map_cache/`).
- **App Android:** Kotlin + Gradle en `android/` (`minSdk = 24`, `targetSdk = 36`, 2 APKs separados, `fontScale = 1.0f` fijo con selector en Ajustes).
- **Vista previa web (`src/`):** solo un stub `"Hello World"` del entorno de desarrollo; no lo confundas con la app Android.

## Qué archivos leer según tu tarea

| Si necesitas cambiar... | Lee primero... |
| --- | --- |
| Pantallas, botones, colores o Consola UI | `assets/ui/shell.rml`, `assets/ui/rcss/theme.rcss`, `assets/ui/screens/*.rml` y `native_ui/src/app_{controller,fonts_storage,screens_lobby,screens_game}.cpp` |
| Lógica de juego, leyes, partidos o elecciones | `rust_core/src/simulation/`, `rust_core/src/electoral.rs`, `rust_core/src/models.rs` |
| Scripts Lua o modding de reglas | `assets/lua_scripts/*.lua` y `rust_core/src/lua_bridge.rs` |
| Renderizado 3D `.glb` del mapa (GLES3 / Vulkan 1.1) y cachés | `rust_core/src/map_renderer.rs`, `rust_core/src/map_renderer_vk.rs`, `rust_core/src/map_cache.rs`, `native_ui/shaders/*` |
| Parlamento 3D y muñecos low-poly (salas/piezas Python, escaños, asistencia) | `tools/build_parliament_glb.py`, `tools/build_deputy_glb.py`, `rust_core/src/chamber_{common,renderer,renderer_vk}.rs`, `rust_core/src/ffi/chamber.rs`, `assets/ui/screens/parliament_screen.rml` |
| Calendario y discursos en medios | `rust_core/src/simulation/speeches.rs`, `assets/ui/screens/calendar_screen.rml`, `native_ui/src/app_screens_game.cpp` |
| Candidatos a diputados y fórmula presidencial (Pres. + VP) | `rust_core/src/simulation/elections.rs`, `assets/ui/screens/candidates_screen.rml`, `assets/ui/screens/presidential_ticket_screen.rml`, `native_ui/src/app_screens_game.cpp` |
| Leyes reales (30), leyes personalizadas con sacrificio, índice de felicidad, redacción, comisiones y debate `.txt` | `rust_core/src/simulation/{law_catalog,custom_laws,drafting,dialogues}.rs`, `assets/data/dialogues/*.txt` (11 archivos), `assets/ui/screens/{laws,custom_law,law_drafts,law_discussion}_screen.rml` |
| Paquetes comprimidos Zstandard (`.tar.zst` / `.glb.zst`) | `rust_core/src/asset_pack.rs`, `rust_core/src/ffi/assets.rs`, `native_ui/src/app_fonts_storage.cpp`, `tools/pack_assets.py`, `android/app/build.gradle.kts` |
| Leyes normales/constitucionales y umbrales de votación | `rust_core/src/models.rs` (`LawType`, `VotingThreshold`), `rust_core/src/simulation/legislation.rs` |
| Contexto Vulkan 1.1, `VkPipelineCache`, Khronos y RmlUi VK | `native_ui/src/vulkan_context.cpp`, `native_ui/src/rml_render_vk11.cpp`, `native_ui/CMakeLists.txt` |
| Apariencia compartida 2D/3D, retratos SVG enriquecidos y logos | `rust_core/src/character_appearance.rs`, `rust_core/src/svg_portrait.rs`, `rml_render_gles3.cpp`, `rml_render_vk11.cpp` |
| Logs, congelamientos y pantalla de error / crash | `native_ui/src/log_manager.cpp`, `native_ui/src/crash_guard.cpp`, `FreezeWatchdog.kt`, `PulsoApplication.kt`, `CrashReportActivity.kt` |
| Puente Rust <-> C++ y JNI | `rust_core/src/ffi/`, `native_ui/include/pulso_ffi.h`, `jni_bridge.cpp`, `NativeBridge.kt` |
| Compilación en la nube / APKs / Khronos / packs `.zst` | `.github/workflows/build_and_test.yml` |

## Reglas esenciales
1. No cambies el diseño visual ni los colores existentes sin que el usuario lo pida.
2. El usuario no tiene PC (solo teléfono): no agregues archivos pesados al repo ni asumas compilación local si faltan `cargo`/`cmake`/`glslc`/`android-sdk`.
3. Mantén compatibilidad `arm64-v8a` (64 bits) y `armeabi-v7a` (32 bits) en 2 APKs separados.
4. No introduzcas librerías copyleft ni WebView ni Godot.
5. Lee `AI_CONTEXT.md` para detalles de ABI/Vulkan/Khronos/mods y `AGENTS.md` para todas las reglas de trabajo.
