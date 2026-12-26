# Pulso Cívico

Simulador político y legislativo horizontal para Android (32 y 64 bits) construido con **arquitectura nativa a medida sin Godot y sin WebView**: núcleo de simulación, mapa mundial 3D y **sala parlamentaria 3D** `.glb` en **Rust 1.101.0 + Lua 5.5.1** con doble backend **OpenGL ES 3.0 (`glow`)** y **Vulkan 1.1 (`ash 0.38`)**, interfaz **RmlUi 6.2 (C++ / `.rml` + `.rcss`)**, **Khronos Vulkan Validation Layers** (`Apache-2.0`, API 26+), **Consola de Logs** integrada, pantalla de **recuperación ante errores** y contenedor mínimo en **Kotlin + Android Gradle** (`minSdk = 24`, `targetSdk = 36`).

## Por qué este stack

- **Sin motor comercial pesado:** reemplaza ~70 MB del binario `libgodot_android.so` por un binario nativo ajustado a las necesidades del juego.
- **Doble backend gráfico real:**
  - **OpenGL ES 3.0** (`glow` + `RmlRenderGLES3`) como opción universal para equipos de 32 y 64 bits.
  - **Vulkan 1.1** (`ash 0.38` + `VulkanContext` + `RmlRenderVK11` con shaders GLSL 450 compilados a SPIR-V en build-time por NDK `glslc`).
- **Calidad y diagnóstico integrados:**
  - **Khronos Vulkan Validation Layers** (`VK_LAYER_KHRONOS_validation`, `Apache-2.0`) descargadas automáticamente en CI y activables desde Ajustes en Android 8.0+ (API 26+).
  - **Consola de Logs (`console_screen.rml`):** muestra en vivo errores, warnings, info, debug y mensajes de Vulkan/Khronos desde Rust (incluidos pánicos), Lua, RmlUi, C++ y Kotlin, con filtros y botón para copiar todo al portapapeles.
  - **Pantalla de error (`CrashReportActivity`):** ante cualquier fallo fatal Java/Kotlin, señal nativa (`SIGSEGV`/`SIGABRT`/`SIGBUS`/`SIGFPE`) o congelamiento detectado por `FreezeWatchdog`, muestra el error exacto seleccionable en un proceso aislado (`:crash`) con botones para copiar, reiniciar o volver a OpenGL ES 3.0 en un toque.
- **Caché nativa regenerable en `<cacheDir>`:** acelera el arranque sin inflar datos de usuario ni perderse al limpiar caché de Android:
  - **Vulkan `VkPipelineCache`** (`vulkan/vulkan_pipeline_cache.bin`, validada por `vendorID`/`deviceID`/`pipelineCacheUUID`).
  - **Mapa 3D y polígonos en binario de Rust** (`map_cache/*.bin`, invalidados por hash FNV-1a 64-bit del origen).
  - **Binarios de shaders GLES 3.0** (`gles_shaders/*.bin`, vía `glProgramBinary` cuando el driver reporta formatos soportados).
- **Tipografía fija y configurable:** ignora la escala de fuente del sistema (`fontScale = 1.0f`) y permite elegir tamaño *Pequeño / Mediano / Grande* desde Ajustes.
- **Parlamento 3D por tipo de gobierno con diputados low-poly:** modela todos los escaños reales (`lower_house_seats` / `upper_house_seats`) con asistencia diaria (`presentes/total`, p. ej. `68/70` muestra 2 sillas vacías), voto nominal y **muñecos 3D low-poly sentados** generados con `tools/build_deputy_glb.py` que coinciden 1:1 con el retrato `.svg` enriquecido de cada legislador en 4 salas (`semicircle`, `benches`, `tiered_rows`, `council`).
- **Calendario y discursos en medios:** pantalla dedicada (`calendar_screen.rml`) con discursos programables en radio, TV y redes sociales según inclinación de audiencia (izquierda, centro, derecha), botón rápido en la fecha superior para pausar/reanudar el tiempo y marcado visual del día de **disolución/inicio de elecciones parlamentarias**, votación parlamentaria y votación presidencial.
- **Elección parlamentaria de candidatos:** el juego inicia con el **Parlamento disuelto** (elección en 30 días); además, al llegar el día de inicio de elecciones parlamentarias en el calendario, el Parlamento se disuelve automáticamente y abre la pantalla dedicada (`candidates_screen.rml`) para elegir diputados manualmente o en modo automático.
- **Elecciones presidenciales con Presidente y Vicepresidente:** pantalla dedicada (`presidential_ticket_screen.rml`) accesible desde Presidencia, Candidatos o Calendario para elegir manualmente o de forma automática la fórmula completa (cuando el país contempla Vicepresidencia vía `has_vice_president`).
- **Leyes reales en 10 categorías con iconos propios e indicadores macro:** incorpora indicadores reales de la nación (PIB, PIB per cápita, ingresos anuales, gasto público, presupuesto, inflación, robo, homicidios, migración neta, representación democrática e **índice de felicidad ciudadana** informativo) y un catálogo de **30 leyes reales** (3 por cada categoría: Robo, Asesinato, PIB, Inmigración, Representación democrática, Inflación, Impuestos, **Justicia y Anticorrupción**, **Trabajo y Pensiones** y **Educación**), cada una con icono SVG procedural (`svg://cat/{id}/{size}`) y efectos fiscales/económicos reales.
- **Paquetes comprimidos Zstandard (`.tar.zst` / `.glb.zst`):** los `.txt` y `.json` permanecen legibles en `assets/data/` para editarlos desde el teléfono, y al compilar el APK se empaquetan en `assets/packs/` (`data.tar.zst` con JSON minificado, `world_political_map.glb.zst` y `parliament_models.tar.zst`), descomprimidos en memoria con Rust puro (`ruzstd` + `tar`) y compatibles con exploradores como ZArchiver, MT Manager o 7-Zip.
- **Leyes personalizadas con sacrificio obligatorio:** pantalla dedicada (`custom_law_screen.rml`) donde el jugador elige categoría, título, beneficios y **sacrificios obligatorios** compatibles; el motor impide leyes "todo positivo" (`sacrificios >= beneficios`) y las envía a la redacción y debate parlamentario reales.
- **Partidos CPU vivos en el país:** la IA local ejecuta cada 5 días campañas variadas (puerta a puerta, mitin, foro, TV y giras), discursos en medios alineados a su inclinación editorial, diplomacia orgánica entre bancadas e iniciativas legislativas propias que recorren el trámite parlamentario; además, el balance presupuestario se actualiza mensualmente.
- **Cambio instantáneo entre apartados:** durante la partida, cambiar entre pestañas inferiores (Mapa, Partido, Calendario, Parlamento, Leyes, Presidencia, Ajustes) ya no muestra la pantalla de carga.
- **Redacción progresiva, comisiones y debate parlamentario con archivos `.txt`:** las leyes no se crean al instante; se asignan a un miembro del partido para redactarlas durante días o meses según complejidad y tipo (`normal` / `constitutional`). Al terminar quedan en la biblioteca (`law_drafts_screen.rml`) para agendarlas con un diputado ponente (bono si preside la comisión competente). El día agendado se pausa el reloj y abre `law_discussion_screen.rml` con diálogos leídos de archivos `.txt` editables (`assets/data/dialogues/*.txt`), posturas realistas (`approve`, `reject`, `abstain`, `free_vote`) y prórroga opcional al día siguiente solo cuando la votación está cerrada o indecisa.
- **Sin WebView:** la interfaz `.rml`/`.rcss` se dibuja directamente en GPU con RmlUi 6.2 + LunaSVG + FreeType, evitando el consumo térmico y de batería de Chromium/WebView en móviles.
- **Modding nativo sin recompilar el APK:**
  - **Interfaz:** `<filesDir>/mods/ui/` sobrescribe cualquier `.rml`, `.rcss` o fuente base.
  - **Diálogos parlamentarios:** `<filesDir>/mods/dialogues/` sobrescribe cualquier archivo `.txt` de debate por categoría.
  - **Reglas e IA:** `<filesDir>/mods/lua_scripts/` recarga scripts Lua 5.5.1 en caliente.

## Requisitos previos (CI / local)

| Herramienta | Versión |
| --- | --- |
| Rust + `cargo-ndk` | `1.101.0` (`aarch64-linux-android`, `armv7-linux-androideabi`) |
| Android NDK (con `glslc`) | `27.2.12479018` |
| CMake | `3.22.1+` |
| JDK | `17` (Temurin) |
| Gradle | `8.11.1` (AGP `8.9.1`, Kotlin `2.1.20`) |
| Python | `3.10+` (para generar `.glb`, JSONs y `generated_spv.h`) |

## Compilación rápida (sin PC: GitHub Actions)

El flujo `.github/workflows/build_and_test.yml` compila y prueba todo automáticamente al hacer push o ejecutar `workflow_dispatch`:

1. **`rust_unit_tests`:** `cargo check` -> `cargo test` -> validación Python (`tools/*.py`, incluido `compile_shaders_header.py`) y XML de todos los `.rml` -> `cargo clean`.
2. **`build_android_apk`:** verifica `glslc` del NDK, compila `libpulso_civico_core.so` (GLES3 + Vulkan 1.1) para `arm64-v8a` y `armeabi-v7a`, descarga `libVkLayer_khronos_validation.so` oficial (`KhronosGroup/Vulkan-ValidationLayers`), genera `assets/data/map/world_political_map.glb`, las 4 salas `assets/data/parliament/parliament_*.glb` y las piezas modulares `deputy_parts.glb` si faltan, empaqueta `assets/packs/*.zst` con `tools/pack_assets.py` (evitando duplicar archivos sueltos en el APK), compila shaders GLSL 450 -> SPIR-V -> C++ (`libpulso_native_ui.so`) y empaqueta dos APKs separados para Uptodown/tiendas de terceros:
   - `pulso_civico_arm64-v8a.apk` (64 bits)
   - `pulso_civico_armeabi-v7a.apk` (32 bits)

### Pasos manuales (si usas PC/Linux)

```bash
# 1. Validar Rust y limpiar target
cd rust_core && cargo check --no-default-features --all-targets && cargo test --no-default-features && cargo clean && cd ..

# 2. Compilar núcleo Rust (.so) para Android 64 y 32 bits (GLES3 + Vulkan 1.1)
cd rust_core
cargo ndk -t arm64-v8a -t armeabi-v7a --platform 24 build --release
mkdir -p ../android/app/src/main/jniLibs/arm64-v8a ../android/app/src/main/jniLibs/armeabi-v7a
cp target/aarch64-linux-android/release/libpulso_civico_core.so ../android/app/src/main/jniLibs/arm64-v8a/
cp target/armv7-linux-androideabi/release/libpulso_civico_core.so ../android/app/src/main/jniLibs/armeabi-v7a/
cargo clean && cd ..

# 3. Generar mapa 3D .glb, JSONs de países jugables (MEX, ARG, COL) y salas parlamentarias 3D .glb
python3 -m pip install -r tools/requirements.txt
python3 tools/generate_map_assets.py --skip-if-present --no-world-states
python3 tools/generate_parliament_assets.py --skip-if-present
python3 tools/pack_assets.py --level 12 --verify

# 4. (Opcional) Colocar libVkLayer_khronos_validation.so en android/app/src/main/jniLibs/{arm64-v8a,armeabi-v7a}/

# 5. Compilar ambos APKs release
cd android
gradle --no-daemon :app:assembleArm64Release :app:assembleArm32Release
```

## Secretos opcionales de firma en GitHub

| Variable / Secret | Obligatoria | Descripción |
| --- | --- | --- |
| `ANDROID_KEYSTORE_BASE64` | No | Archivo `.keystore`/`.jks` codificado en Base64. |
| `ANDROID_KEYALIAS_NAME` | No | Alias de la llave de firma. |
| `ANDROID_KEYSTORE_PASSWORD` | No | Contraseña del keystore y de la llave. |

## Estructura principal

```text
assets/
  data/dialogues/    # 11 archivos .txt editables para diálogos parlamentarios por categoría
  data/map/          # Mapas .glb y JSON regenerables (excluidos de git)
  data/parliament/   # Salas parlamentarias 3D + deputy_parts.glb regenerables (excluidos de git)
  packs/             # Paquetes .tar.zst y .glb.zst generados en CI (excluidos de git; sin duplicados en APK)
  lua_scripts/       # Scripts Lua 5.5.1 embebidos y moddeables
  svg_parts/         # Referencia de retratos SVG enriquecidos sincronizados 1:1 con diputados 3D
  ui/                # Shell, estilos RCSS y 17 pantallas RML (incluye Leyes reales, Crear Ley personalizada, Redacción, Debate, Calendario, Candidatos, Fórmula Pres., carga y Consola)
rust_core/           # Simulación política (12 módulos), Lua 5.5.1, SVG, lector .tar.zst/.zst, mapa y parlamento 3D
native_ui/           # RmlUi 6.2 (GLES3 + Vulkan 1.1), shaders GLSL 450, LogManager, CrashGuard y JNI
android/             # Contenedor Kotlin horizontal, PulsoApplication, FreezeWatchdog, CrashReportActivity y Gradle
tools/               # Generadores Python de mapa 3D, salas/diputados (.glb), pack_assets.py (.zst), SPIR-V y limpieza
.github/workflows/   # CI/CD en la nube para pruebas, Khronos Validation Layers, packs .zst y 2 APKs
```

Ver detalle completo en `STRUCTURE.md`, `ROADMAP.md`, `AI_CONTEXT.md`, `AGENTS.md` y `README_AI.md`.

## Dependencias y licencias

| Dependencia | Capa | Licencia |
| --- | --- | --- |
| `RmlUi` 6.2 | C++ UI | MIT |
| `LunaSVG` 3.2.1 | C++ SVG | MIT |
| `nlohmann/json` 3.11.3 | C++ JSON | MIT |
| `FreeType` 2.13.3 | C++ Fuentes | Dual **FTL** / GPLv2 (uso bajo **FTL**) |
| `mlua` 0.12.3 (`lua55` vendored) | Rust / Lua | MIT |
| `serde` / `serde_json` / `rand` | Rust | MIT / Apache-2.0 |
| `glam` 0.29 / `gltf` 1.4 / `glow` 0.14 | Rust 3D (GLES3) | MIT / Apache-2.0 |
| `ash` 0.38 | Rust 3D (Vulkan 1.1) | MIT / Apache-2.0 |
| `ruzstd` 0.8 / `tar` 0.4 | Rust (`.tar.zst` / `.glb.zst`) | MIT / Apache-2.0 |
| `Khronos Vulkan-ValidationLayers` | Diagnóstico Vulkan (API 26+) | Apache-2.0 |
| `androidx.*` / `kotlinx-coroutines` | Android Kotlin | Apache-2.0 |
| `shapely` / `trimesh` / `mapbox-earcut` / `numpy` / `zstandard` | Python (CI) | BSD-3 / MIT / ISC |

> Los datos cartográficos provienen de Natural Earth (dominio público). La fuente tipográfica base usa `/system/fonts/Roboto-*.ttf` de Android salvo que un mod provea `mods/ui/fonts/PulsoSans.ttf`.

## Pruebas

- En CI: `cargo check --no-default-features --all-targets`, `cargo test --no-default-features -- --nocapture`, `python3 -m py_compile tools/*.py` y validación XML de todos los `.rml`.
- Para limpiar archivos pesados regenerables localmente: `python3 tools/clean_heavy_assets.py`.
