# Estructura del Proyecto — Pulso Cívico

Árbol completo de carpetas y módulos clave con doble motor **OpenGL ES 3.0 / Vulkan 1.1**, **Khronos Validation Layers**, **Consola de Logs** y **recuperación ante errores**.

```text
.
├── .github/
│   └── workflows/
│       └── build_and_test.yml       # CI/CD: pruebas Rust/Python/RML, Khronos layers y 2 APKs
├── android/                         # Proyecto Android Gradle (Kotlin DSL, sin Godot)
│   ├── build.gradle.kts             # Versiones de AGP 8.9.1 y Kotlin 2.1.20
│   ├── settings.gradle.kts          # Incluye :app
│   ├── gradle.properties            # AndroidX y memoria de compilación
│   └── app/
│       ├── build.gradle.kts         # minSdk 24, targetSdk 36, CMake, flavors arm64/arm32
│       └── src/main/
│           ├── AndroidManifest.xml  # sensorLandscape, GLES 3.0, Vulkan 1.1 opcional, :crash
│           ├── java/org/pulsocivico/simulador/
│           │   ├── PulsoApplication.kt    # Captura global de excepciones JVM -> CrashReportActivity
│           │   ├── CrashReportActivity.kt # Pantalla aislada (:crash) con error copiable y fallback GLES3
│           │   ├── FreezeWatchdog.kt      # Detecta congelamientos del hilo gráfico -> CrashReportActivity
│           │   ├── MainActivity.kt        # Host GLES3/VK11, fontScale fijo y creación de dirs en cacheDir
│           │   └── NativeBridge.kt        # Carga .so nativas y enlaza JNI (GLES3, Vulkan, cacheDir, logs, IME)
│           └── res/values/
│               ├── strings.xml      # Nombre de la app
│               └── themes.xml       # Tema horizontal sin ActionBar
├── assets/                          # Recursos empaquetados dentro del APK (vía sourceSets)
│   ├── data/
│   │   ├── dialogues/               # 11 archivos .txt editables para debate parlamentario por categoría
│   │   ├── map/                     # Regenerado en CI (.glb y JSONs ignorados por git)
│   │   │   └── playable/            # MEX.json, ARG.json, COL.json
│   │   └── parliament/              # Regenerado en CI (4 salas .glb, deputy_parts.glb y JSONs)
│   ├── packs/                       # Generado en CI e ignorado por git (data.tar.zst, world_political_map.glb.zst, parliament_models.tar.zst)
│   ├── lua_scripts/                 # Scripts Lua 5.5.1 embebidos y sobrescribibles por mods
│   │   ├── ai_strategy.lua
│   │   ├── events.lua
│   │   ├── ideologies.lua
│   │   └── law_effects.lua
│   ├── svg_parts/
│   │   └── README.md                # Guía de piezas vectoriales SVG
│   └── ui/                          # Interfaz RmlUi 6.2 (moddeable en <filesDir>/mods/ui/)
│       ├── shell.rml                # Barra superior, #content-host y barra inferior
│       ├── rcss/
│       │   └── theme.rcss           # Paleta exacta ThemePalette y clases horizontales
│       └── screens/                 # 17 pantallas separadas en .rml
│           ├── loading_screen.rml   # Pantalla de carga progresiva por etapas
│           ├── title_screen.rml
│           ├── new_game_screen.rml
│           ├── world_map_screen.rml
│           ├── party_setup_screen.rml
│           ├── party_screen.rml
│           ├── calendar_screen.rml  # Calendario electoral, discursos y presentaciones de ley
│           ├── parliament_screen.rml # Sala parlamentaria 3D con diputados low-poly y asistencia
│           ├── candidates_screen.rml # Selección manual o automática de candidatos a diputados
│           ├── presidential_ticket_screen.rml # Fórmula presidencial (Presidente y Vicepresidente)
│           ├── laws_screen.rml      # Indicadores reales, 10 categorías SVG y catálogo de 30 leyes reales
│           ├── custom_law_screen.rml # Constructor de leyes personalizadas con sacrificio obligatorio
│           ├── law_drafts_screen.rml # Redacción progresiva, 6 comisiones y agenda de presentación
│           ├── law_discussion_screen.rml # Debate parlamentario el mismo día con diálogos .txt
│           ├── presidency_screen.rml # Presidencia, Vicepresidencia, indicadores, despacho y boletines
│           ├── settings_screen.rml  # Selector GLES3/Vulkan 1.1, Khronos API 26+, FPS, mods
│           └── console_screen.rml   # Consola de logs en vivo con filtros y copiar
├── native_ui/                       # Capa nativa C++ que integra RmlUi 6.2 + Vulkan 1.1 + GLES 3.0
│   ├── CMakeLists.txt               # Compila shaders GLSL->SPIR-V (glslc), FetchContent y enlaces
│   ├── shaders/                     # Shaders GLSL 450 para Vulkan 1.1 (push constants <= 128 B)
│   │   ├── map_glb.vert             # Vértices mapa 3D (96 B push constants)
│   │   ├── map_glb.frag             # Sombreado direccional mapa 3D
│   │   ├── rml_ui.vert              # Vértices UI RmlUi (72 B push constants)
│   │   ├── rml_ui_tex.frag          # Fragmento texturizado (fuentes / SVG LunaSVG)
│   │   └── rml_ui_col.frag          # Fragmento color sólido
│   ├── include/
│   │   ├── pulso_ffi.h              # Cabecera C ABI sincronizada con rust_core/src/ffi/
│   │   ├── log_manager.h            # Buffer circular thread-safe de logs (600 entradas)
│   │   ├── crash_guard.h            # Captura de señales POSIX fatales hacia last_crash.log
│   │   ├── vulkan_context.h         # Instancia Vulkan 1.1, swapchain, depth y Khronos Validation
│   │   ├── rml_render_gles3.h       # RenderInterface GLES 3.0 + rasterización svg://
│   │   ├── rml_render_vk11.h        # RenderInterface Vulkan 1.1 + rasterización svg://
│   │   ├── rml_system_android.h     # SystemInterface (reloj, LogManager, callback IME)
│   │   ├── rml_file_android.h       # FileInterface (prioriza mods/ui/ sobre AAssetManager)
│   │   ├── app_controller.h         # Controlador dual GLES3/Vulkan, 17 pantallas y estado UI
│   │   └── app_internal.h           # Helpers inline compartidos (handles VK 32/64, E/S, JSON)
│   └── src/
│       ├── log_manager.cpp
│       ├── crash_guard.cpp
│       ├── vulkan_context.cpp       # Instancia VK 1.1, swapchain, Khronos y VkPipelineCache en cacheDir
│       ├── rml_render_gles3.cpp     # RmlUi GLES 3.0, svg:// y caché binaria de shaders (PCGB)
│       ├── rml_render_vk11.cpp      # RmlUi VK 1.1 usando VkPipelineCache compartida
│       ├── rml_system_android.cpp
│       ├── rml_file_android.cpp
│       ├── app_controller.cpp       # Ciclo de vida, backends GLES3/VK11, shell y diferimiento
│       ├── app_fonts_storage.cpp    # Fuentes PulsoSans/Roboto, carga .glb, guardado y helpers DOM
│       ├── app_screens_lobby.cpp    # Título, nuevo juego, setup de partido, ajustes y consola
│       ├── app_screens_game.cpp     # Mapa, partido, calendario, parlamento 3D, candidatos, fórmula pres., leyes y presidencia
│       └── jni_bridge.cpp           # Cola thread-safe UI <-> hilo gráfico y callbacks JVM
├── rust_core/                       # Motor de simulación y mapa 3D en Rust 1.101.0
│   ├── Cargo.toml                   # Sin gdext; mlua(lua55), glam, gltf, glow, ash 0.38, ruzstd, tar, serde, rand
│   ├── build.rs                     # Fija DT_SONAME (`libpulso_civico_core.so`) en Android
│   ├── rust-toolchain.toml          # Toolchain fijada en 1.101.0
│   └── src/
│       ├── lib.rs                   # Exportación de módulos públicos
│       ├── asset_pack.rs            # Decodificador Zstandard (.zst) y TAR (.tar.zst) en memoria
│       ├── ffi/                     # C ABI panic-safe (`pulso_*`) dividido por dominio
│       │   ├── mod.rs               # PulsoEngine, hook de pánicos/logs y helpers CString
│       │   ├── assets.rs            # Descompresión .glb.zst y lectura zero-copy de .tar.zst
│       │   ├── engine.rs            # Ciclo de vida, simulación, partidos, leyes y Lua 5.5.1
│       │   ├── svg.rs               # Retratos SVG, miniaturas, logos y nombres aleatorios
│       │   ├── map_gl.rs            # Mapa compartido (cámara/picking) y backend GLES 3.0
│       │   ├── map_vk.rs            # Backend mapa 3D Vulkan 1.1 (ash 0.38)
│       │   └── chamber.rs           # Sala parlamentaria 3D (GLES 3.0 + Vulkan 1.1 + picking)
│       ├── chamber_common.rs        # Escaños reales, 4 layouts, muñecos 3D low-poly y lotes cuantizados
│       ├── chamber_renderer.rs      # Backend GLES 3.0 (`glow`) del Parlamento 3D
│       ├── chamber_renderer_vk.rs   # Backend Vulkan 1.1 (`ash 0.38`) del Parlamento 3D
│       ├── map_cache.rs             # Caché binaria std (PCGM/PCGP/PCGB) de .glb, picking y shaders
│       ├── map_common.rs            # Cámara, raycast/picking, parser .glb y cálculo de overlays
│       ├── map_renderer.rs          # Backend GLES 3.0 (`glow`) + caché binaria de shaders y .glb
│       ├── map_renderer_vk.rs       # Backend Vulkan 1.1 (`ash 0.38`, VkPipelineCache y caché .glb)
│       ├── models.rs                # Entidades del simulador político (incluye government_type/chamber_layout)
│       ├── simulation/              # Motor de simulación modularizado por subsistema (12 módulos)
│       │   ├── mod.rs               # PoliticalSimulation, reloj en tiempo real, balance mensual y tick
│       │   ├── setup.rs             # Indicadores macro/fiscales/sociales, partidos, legisladores y leyes iniciales
│       │   ├── parties.rs           # Relaciones ideológicas, selección y fundación de partidos
│       │   ├── campaigns.rs         # IA CPU viva (campañas, discursos, diplomacia, leyes), coaliciones y elecciones
│       │   ├── legislation.rs       # Leyes normales/constitucionales, 7 umbrales, votación y veto
│       │   ├── law_catalog.rs       # Catálogo de 30 leyes reales en 10 categorías con impactos reales
│       │   ├── custom_laws.rs       # Leyes personalizadas con beneficios y sacrificios obligatorios
│       │   ├── drafting.rs          # Redacción no instantánea, 6 comisiones, agenda y debate el mismo día
│       │   ├── dialogues.rs         # Parser de diálogos .txt (assets/data/dialogues/ + mods en caliente)
│       │   ├── elections.rs         # Disolución, candidatos a diputados y fórmula presidencial
│       │   ├── speeches.rs          # Medios (radio/TV/redes) y discursos agendados en calendario
│       │   └── persistence.rs       # Serialización y carga JSON de partidas
│       ├── character_appearance.rs  # Apariencia determinista compartida entre SVG y diputados 3D
│       ├── electoral.rs             # Sistemas electorales MEX/ARG/COL
│       ├── lua_bridge.rs            # Puente mlua + carga desde assets/lua_scripts/ o mods
│       ├── name_gen.rs              # Generador de nombres realistas por país
│       ├── svg_portrait.rs          # Generador de logos, avatares mini y retratos SVG enriquecidos
│       └── tests.rs                 # Pruebas unitarias (paridad 2D/3D, disolución, umbrales y VP)
├── tools/                           # Utilidades Python para cartografía, parlamento 3D, shaders y limpieza
│   ├── compile_shaders_header.py    # Convierte .spv de glslc en cabecera C++ generated_spv.h
│   ├── generate_map_assets.py       # Descarga Natural Earth y orquesta JSON + GLB
│   ├── build_world_map.py           # Genera JSONs compactos en assets/data/map/
│   ├── build_world_glb.py           # Extruye mallas 3D en world_political_map.glb
│   ├── generate_parliament_assets.py # Orquesta generación de las 4 salas y deputy_parts.glb
│   ├── build_parliament_glb.py      # Construye mallas CHAMBER_* con numpy + trimesh
│   ├── build_deputy_glb.py          # Construye piezas modulares DEPUTY_* low-poly con numpy + trimesh
│   ├── pack_assets.py               # Genera assets/packs/*.zst (.tar.zst con JSON minificado y .glb.zst)
│   ├── clean_heavy_assets.py        # Borra artefactos pesados regenerables (mapa, parlamento y packs .zst)
│   └── requirements.txt             # shapely, trimesh, mapbox-earcut, numpy, zstandard
├── src/                             # Vista previa web mínima del entorno (no es la app Android)
├── README.md                        # Guía general, compilación y licencias
├── ROADMAP.md                       # Plan de hitos futuros
├── STRUCTURE.md                     # Este documento
├── AI_CONTEXT.md                    # Contexto técnico compacto para sesiones de IA
├── AGENTS.md                        # Reglas de trabajo para agentes de código
└── README_AI.md                     # Resumen rápido de arranque para asistentes IA
```
