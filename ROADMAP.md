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
- [x] Implementar **sala parlamentaria 3D** con Python (`numpy` + `trimesh`, 4 layouts por tipo de gobierno), todos los escaños reales, asistencia (`presentes/total`), voto nominal y picking táctil en GLES 3.0 y Vulkan 1.1.
- [x] Crear **muñecos 3D low-poly** procedurales (`tools/build_deputy_glb.py` + `character_appearance.rs`) sentados en el Parlamento 3D y sincronizados 1:1 con los **retratos `.svg` enriquecidos** (LunaSVG 3.2.1).
- [x] Añadir **selección manual o automática de candidatos a diputados** (`simulation/elections.rs` + `candidates_screen.rml`) cuyos elegidos asumen curules reales con la misma apariencia 3D.
- [x] Incorporar **calendario interactivo y discursos en medios** (`calendar_screen.rml` + `simulation/speeches.rs`: radio/TV/redes por inclinación ideológica), inicio con **Parlamento disuelto** y **día automático de disolución** al iniciar elecciones parlamentarias.
- [x] Añadir **elecciones presidenciales con fórmula Presidente y Vicepresidente** (`presidential_ticket_screen.rml` + `PresidentialTicket` + `CountryMeta.has_vice_president`).
- [x] Implementar **leyes normales y constitucionales** (`LawType`) junto con **7 reglas de votación** (`VotingThreshold`: mayoría simple, 50%+1, 3/5, 2/3, supermayoría, unanimidad y pluralidad) preparadas para otros países.
- [x] Añadir **indicadores macro reales** (PIB, PIB per cápita, ingresos, gasto, presupuesto, robo, homicidios, migración y democracia) y **30 leyes reales en 10 categorías con iconos SVG propios** (`simulation/law_catalog.rs` + `svg://cat/{id}/{size}`), sumando **Justicia y Anticorrupción**, **Trabajo y Pensiones** y **Educación**.
- [x] Añadir **leyes personalizadas con sacrificio obligatorio** (`simulation/custom_laws.rs` + `custom_law_screen.rml`), impidiendo leyes "todo positivo" e integrándolas en redacción, comisiones y debate.
- [x] Activar **IA viva de partidos CPU dentro del país** (`simulation/campaigns.rs`): campañas variadas, discursos en medios, diplomacia ideológica, proyectos legislativos propios y balance fiscal mensual.
- [x] Eliminar la pantalla de carga al cambiar entre pestañas durante la partida y corregir los errores/warnings reportados en GitHub Actions (`E0433`, `E0609`, `E0624`, IDs y estados `snake_case`).
- [x] Añadir el **índice de felicidad ciudadana** (`happiness_index` / `happiness_delta`) como indicador informativo modificado por leyes reales y personalizadas.
- [x] Empaquetar `.txt`, `.json` (minificados) y `.glb` en paquetes **Zstandard** estándar (`data.tar.zst`, `world_political_map.glb.zst`, `parliament_models.tar.zst`) con decodificador en Rust puro (`ruzstd` + `tar`), `noCompress` para `.zst` y staging en Gradle sin duplicados.
- [x] Implementar **redacción progresiva no instantánea, puestos en 6 comisiones y debate parlamentario el mismo día con archivos `.txt` editables** (`simulation/drafting.rs`, `simulation/dialogues.rs`, `assets/data/dialogues/*.txt`, `law_drafts_screen.rml` y `law_discussion_screen.rml`).
- [x] Corregir inversión del gesto de **pellizco para zoom** y permitir pausar/reanudar el tiempo tocando la fecha superior.
- [x] Portar las 17 pantallas horizontales (`loading_screen.rml` + 15 del juego + Consola) y `ThemePalette` a `.rml`/`.rcss` en RmlUi 6.2 sin WebView.
- [x] Integrar CMake (`RmlUi`, `FreeType`, `LunaSVG`, `nlohmann/json`, `glslc` SPIR-V) y `cargo-ndk` en Gradle para APKs separados `arm64-v8a` y `armeabi-v7a`.
- [ ] Validar en la primera corrida real de GitHub Actions (incluyendo `parliament_*.glb`, `deputy_parts.glb` y paquetes `assets/packs/*.zst`) y corregir posibles avisos de `clang++`/NDK/Rust 1.101/`ash 0.38`/`ruzstd`.
- [ ] Verificar en dispositivo físico Android (arm64 y arm32) ambos backends (GLES 3.0 y Vulkan 1.1), capas Khronos, carga desde `.tar.zst`/`.glb.zst`, persistencia de cachés en `<cacheDir>`, respuesta táctil, teclado IME, zoom por pellizco y rendimiento térmico.

## Fase 2 — Experiencia de usuario y persistencia avanzada
- [ ] Múltiples ranuras de guardado con miniatura de fecha, país y partido (`saves/slot_1.json` ... `slot_5.json`).
- [ ] Diálogo de confirmación dentro de la interfaz RmlUi antes de sobrescribir partida o volver al menú principal.
- [ ] Ajuste fino del recorte y densidad DP (`dp_ratio`) en pantallas ultrapanorámicas (20:9 / 21:9) y tablets horizontales.
- [ ] Caché LRU de texturas SVG en GPU en `RmlRenderGLES3` y `RmlRenderVK11` (y liberar geometrías Vulkan en diferido por frame en lugar de `vkDeviceWaitIdle`).

## Fase 3 — Motor gráfico y mapa político
- [ ] Exportar e inspeccionar reportes de validación Khronos desde archivo en `<filesDir>/logs/` para sesiones largas.
- [ ] Capa mundial de divisiones administrativas (`WORLDSTATE_*`) opcional según gama del dispositivo.
- [ ] Etiquetas de países/estados proyectadas en pantalla y bordes fronterizos suavizados con anti-aliasing por shader.
- [ ] Animación suave de cámara al enfocar países, estados y curules parlamentarias seleccionadas.
- [ ] Añadir expresiones faciales/animación sutil de debate y votación en los muñecos 3D low-poly del Parlamento.

## Fase 4 — Expansión de contenido y comunidad (Mods)
- [ ] Añadir más países jugables de Latinoamérica (Chile, Perú, Brasil, Uruguay) mediante nuevos JSON en `assets/data/map/playable/`.
- [ ] Empaquetado e importación de mods `.zip` desde el almacenamiento de la app hacia `mods/ui/` y `mods/lua_scripts/`.
- [ ] Documentación y plantilla de ejemplo para creadores de temas `.rcss` y eventos `.lua`.
- [ ] Eventos electorales dinámicos: debates en vivo, balotaje / segunda vuelta y crisis económicas configurables en Lua.
