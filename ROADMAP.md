# Hoja de Ruta — Pulso Cívico

Plan evolutivo posterior a la migración completa desde Godot hacia **Rust 1.101 + Lua 5.5.1 + RmlUi 6.2 (C++) + OpenGL ES 3.0 / Vulkan 1.1**.

## Fase 1 — Consolidación del nuevo motor nativo y diagnóstico (Actual)
- [x] Eliminar `godot_project/` y dependencia `gdext`.
- [x] Migrar el renderizador `.glb` a Rust (`gltf` + `glam` + `glow` en OpenGL ES 3.0) con raycast/picking de países y estados.
- [x] Activar backend **Vulkan 1.1** real seleccionable desde Ajustes (`VulkanContext` + `RmlRenderVK11` + Rust `ash 0.38` + shaders GLSL 450 compilados a SPIR-V con `glslc`).
- [x] Integrar **Khronos Vulkan Validation Layers** (`Apache-2.0`, API 26+) con descarga en CI y switch en Ajustes.
- [x] Añadir **Consola de Logs** en la app (`console_screen.rml` + `LogManager`) recibiendo eventos de Rust (incluidos pánicos), Lua, RmlUi, C++, Vulkan/Khronos y Kotlin.
- [x] Añadir pantalla aislada de **recuperación ante fallos** (`CrashReportActivity` + `PulsoApplication` + `CrashGuard`) con error copiable y cambio de 1 toque a OpenGL ES 3.0.
- [x] Detectar congelamientos del hilo gráfico (`FreezeWatchdog` + snapshot diagnóstico sin lock) y fijar la escala tipográfica (`fontScale = 1.0f`) con selector en Ajustes (*Pequeño / Mediano / Grande*).
- [x] Implementar caché nativa regenerable en `<cacheDir>`: `VkPipelineCache` validada por GPU/UUID, caché binaria en Rust de mallas `.glb` y polígonos de picking (`PCGM`/`PCGP`) y binarios de shaders GLES 3.0 (`PCGB` vía `glProgramBinary`).
- [x] Portar las 9 pantallas horizontales + Consola y `ThemePalette` a `.rml`/`.rcss` en RmlUi 6.2 sin WebView.
- [x] Integrar CMake (`RmlUi`, `FreeType`, `LunaSVG`, `nlohmann/json`, `glslc` SPIR-V) y `cargo-ndk` en Gradle para APKs separados `arm64-v8a` y `armeabi-v7a`.
- [ ] Validar en la primera corrida real de GitHub Actions y corregir posibles avisos de `clang++`/NDK/Rust 1.101/`ash 0.38`.
- [ ] Verificar en dispositivo físico Android (arm64 y arm32) ambos backends (GLES 3.0 y Vulkan 1.1), capas Khronos, persistencia de cachés en `<cacheDir>`, respuesta táctil, teclado IME, zoom por pellizco y rendimiento térmico.

## Fase 2 — Experiencia de usuario y persistencia avanzada
- [ ] Múltiples ranuras de guardado con miniatura de fecha, país y partido (`saves/slot_1.json` ... `slot_5.json`).
- [ ] Diálogo de confirmación dentro de la interfaz RmlUi antes de sobrescribir partida o volver al menú principal.
- [ ] Ajuste fino del recorte y densidad DP (`dp_ratio`) en pantallas ultrapanorámicas (20:9 / 21:9) y tablets horizontales.
- [ ] Caché LRU de texturas SVG en GPU en `RmlRenderGLES3` y `RmlRenderVK11` (y liberar geometrías Vulkan en diferido por frame en lugar de `vkDeviceWaitIdle`).

## Fase 3 — Motor gráfico y mapa político
- [ ] Exportar e inspeccionar reportes de validación Khronos desde archivo en `<filesDir>/logs/` para sesiones largas.
- [ ] Capa mundial de divisiones administrativas (`WORLDSTATE_*`) opcional según gama del dispositivo.
- [ ] Etiquetas de países/estados proyectadas en pantalla y bordes fronterizos suavizados con anti-aliasing por shader.
- [ ] Animación suave de cámara al enfocar países y estados seleccionados.

## Fase 4 — Expansión de contenido y comunidad (Mods)
- [ ] Añadir más países jugables de Latinoamérica (Chile, Perú, Brasil, Uruguay) mediante nuevos JSON en `assets/data/map/playable/`.
- [ ] Empaquetado e importación de mods `.zip` desde el almacenamiento de la app hacia `mods/ui/` y `mods/lua_scripts/`.
- [ ] Documentación y plantilla de ejemplo para creadores de temas `.rcss` y eventos `.lua`.
- [ ] Eventos electorales dinámicos: debates en vivo, balotaje / segunda vuelta y crisis económicas configurables en Lua.
