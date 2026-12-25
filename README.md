# Pulso Cívico — Simulador Político y Legislativo en Tiempo Real

Videojuego móvil de simulación política en **formato horizontal (`1280×720`, `sensor_landscape`)** construido con **Rust 1.101.0**, **Lua 5.5.1** y **Godot 4.8** (GDScript para la interfaz móvil). Incluye menú principal clásico (**Nueva Partida**, **Cargar Partida próximamente** y **Opciones**), mapa político mundial 3D interactivo con acceso rápido a los 3 países jugables (**México**, **Argentina** y **Colombia**), partidos con **1 o 2 ideologías**, **relaciones diplomáticas dinámicas basadas en ideologías** que afectan votaciones, coaliciones, vetos y segunda vuelta, logotipos vectoriales de siluetas de **3 personas** por partido, elección de miembro existente o creación personalizada del **Secretario General**, creación/reforma realista de leyes por categoría con votación nominal parlamentaria, presidencia, IA de partidos rivales en Lua, retratos/bustos SVG procedurales con nombres aleatorios y selección entre **Vulkan 1.1** y **OpenGL ES 3.0**.

## Stack y versiones

| Componente | Versión | Rol |
| --- | --- | --- |
| **Godot Engine** | `4.8` (stable) | UI móvil horizontal en GDScript, mapa interactivo 3D, rasterización SVG y render Vulkan 1.1 / GLES 3.0 |
| **Rust** | `1.101.0` (edition 2024) | Núcleo de simulación en tiempo real, D'Hondt, generador SVG/logos/nombres y GDExtension |
| **Lua** | `5.5.1` (`mlua 0.12.3` vendored) | Reglas de ideologías, impacto económico/fiscal de leyes, IA CPU y eventos |
| **godot-rust (gdext)** | `0.5.6` (`api-4-8`) | Enlace nativo GDExtension para Android `arm64-v8a` y `armeabi-v7a` (Godot 4.8) |
| **Python** | `3.11+` | Script `tools/build_world_glb.py` / `tools/build_world_map.py` para optimizar los GeoJSON mundiales |

## Decisión de UI: GDScript vs C#

Se eligió **GDScript** para la interfaz y navegación porque en Android (APK para Uptodown/tiendas de terceros) evita el peso del runtime .NET, no produce pausas del recolector de basura junto al núcleo Rust, compila de forma directa en **32 bits (`armeabi-v7a`)** y **64 bits (`arm64-v8a`)**, y mantiene una separación limpia:
- **Rust 1.101.0**: simulación numérica, concurrencia, SVG y cálculo electoral.
- **Lua 5.5.1**: reglas políticas, IA de partidos y leyes modificables.
- **GDScript**: pantallas móviles, mapa táctil y hemiciclo parlamentario.

## Estructura del proyecto

```text
/
├── rust_core/                     # Núcleo nativo Rust 1.101.0 + Lua 5.5.1 (GDExtension)
│   ├── Cargo.toml
│   ├── rust-toolchain.toml
│   └── src/
│       ├── lib.rs                 # Clase PoliticalEngine expuesta a Godot 4.8
│       ├── models.rs              # Estructuras de datos (país, partido, ley, voto, persona)
│       ├── simulation.rs          # Reloj en tiempo real, campañas, discursos, leyes y elecciones
│       ├── electoral.rs           # Normalización estatal y reparto D'Hondt
│       ├── lua_bridge.rs          # VM Lua 5.5.1 sandboxed (mlua 0.12.3 vendored)
│       ├── name_gen.rs            # Generador determinista de nombres latinoamericanos
│       ├── svg_portrait.rs        # Generador SVG: retratos, bustos compactos y logos de 3 personas
│       └── tests.rs               # Pruebas unitarias
├── godot_project/                 # Proyecto Godot 4.8
│   ├── project.godot              # Horizontal 1280x720 (sensor_landscape), Vulkan 1.1 / GLES 3.0
│   ├── pulso_civico.gdextension   # Mapeo .so Android 32/64 bits, Linux y Windows
│   ├── export_presets.cfg         # 2 presets APK horizontales separados (arm64-v8a y armeabi-v7a)
│   ├── lua_scripts/               # Scripts Lua 5.5.1 (ideologías, leyes, IA, eventos)
│   ├── data/map/                  # Generado bajo demanda (.glb 3D + JSONs de países)
│   ├── assets/svg_parts/          # Piezas SVG modulares de referencia
│   ├── scenes/                    # Escena shell + 9 pantallas separadas (incl. new_game_screen)
│   └── scripts/                   # Autoloads, visor 3D .glb, hemiciclo y controladores horizontales
├── tools/
│   ├── requirements.txt           # Dependencias Python (numpy, shapely, trimesh, mapbox-earcut)
│   ├── build_world_map.py         # Simplifica GeoJSON de Natural Earth a JSON compacto
│   ├── build_world_glb.py         # Extruye 1 malla 3D nombrada por país/estado (.glb)
│   ├── generate_map_assets.py     # Script maestro: descarga y genera todos los .json y el .glb
│   └── clean_heavy_assets.py      # Script de limpieza para dejar el repo ligero en móvil
├── .github/workflows/
│   └── build_and_test.yml         # Pruebas Rust + generación .glb + 2 APKs (64 bits y 32 bits)
└── src/                           # Entorno web mínimo ("Hello World")
```

## Mapa 3D `.glb` y repositorio ultraligero

Para que puedas descargar y editar el código desde el teléfono sin bajar archivos pesados, los `.glb` y `.json` generados de países/estados **no se guardan en el repositorio** (están en `.gitignore`).

- **Generar desde cero** (países JSON + `world_political_map.glb` con 1 malla por país/estado):
  ```bash
  python3 -m pip install -r tools/requirements.txt
  python3 tools/generate_map_assets.py
  ```
- **Limpiar los archivos pesados** (`.glb`, `.json` de países/estados y cachés temporales):
  ```bash
  python3 tools/clean_heavy_assets.py
  ```
  *(Puedes añadir `--dry-run` para ver cuánto espacio liberaría sin borrar nada).*

En **GitHub Actions**, si `world_political_map.glb` o los `.json` de países no existen en el repo, el flujo instala `tools/requirements.txt` y los genera automáticamente desde cero antes de exportar el APK.

## Cómo compilar desde el teléfono (GitHub Actions)

1. Sube este repositorio a GitHub.
2. Abre la pestaña **Actions** y ejecuta **Compilar y Testear Pulso Cívico**.
3. El flujo ejecuta automáticamente:
   - `cargo check --no-default-features --all-targets`
   - `cargo test --no-default-features -- --nocapture`
   - `cargo clean`
   - Compilación cruzada Android **64 bits (`arm64-v8a`)** y **32 bits (`armeabi-v7a`)** con Lua 5.5.1 incluido estáticamente.
   - Exportación de **2 APKs separados** listos para descargar e instalar o publicar en Uptodown:
     - `pulso_civico_arm64-v8a.apk` (64 bits)
     - `pulso_civico_armeabi-v7a.apk` (32 bits)

## Renderizado: Vulkan 1.1 vs OpenGL ES 3.0

Desde **Ajustes / Gráficos** puedes elegir entre:
- **Vulkan 1.1 (`mobile`)**: recomendado en teléfonos modernos (Android 10+).
- **OpenGL ES 3.0 (`gl_compatibility`)**: máxima compatibilidad en dispositivos de gama baja o antiguos.

La preferencia se guarda en `user://graphics_settings.cfg` y `user://override.cfg` para aplicarse en el siguiente arranque (y con reinicio automático en escritorio).

## Novedades de diseño, jugabilidad y estabilidad

- **Interfaz horizontal móvil (`1280×720`)**: todas las pantallas (`title`, `new_game`, `party_setup`, `world_map`, `party`, `parliament`, `laws`, `presidency` y `settings`) están organizadas en diseños horizontales de 2 columnas con barras superior e inferior compactas y panel inspector acoplado a la derecha en el mapa.
- **Menú principal y selección de país en mapa 3D (`new_game_screen`)**: la pantalla de inicio ahora ofrece **Nueva Partida**, **Cargar Partida (Próximamente)** y **Opciones**. Al entrar en **Nueva Partida** se abre el mapa mundial 3D interactivo con un panel lateral de acceso rápido a México, Argentina y Colombia para enfocarlos o seleccionarlos directamente en el mapa.
- **Relaciones diplomáticas por ideología**:
  - Cada par de partidos mantiene una relación simétrica (`-100%` a `+100%`) clasificada en **Aliado**, **Amistoso**, **Neutral**, **Tenso** o **Rival**, calculada a partir de sus vectores ideológicos y etiquetas (1 o 2 ideologías).
  - Las relaciones afectan directamente la jugabilidad: **votaciones nominales en el Congreso** (Lua pondera la relación con mayor peso y penaliza la hostilidad), **negociación de coaliciones** (rivales rechazan pactar o exigen `$150k` para abrir diálogo; socios con relación `< -15%` pueden **romper la coalición**), **discursos y promulgación/veto de leyes** (mueven las relaciones según afinidad) y **apoyo en segunda vuelta electoral**.
  - Visibles con barras y etiquetas de color en `party_setup_screen`, `party_screen` (**Relaciones por Ideología**) y `parliament_screen` (**Alianzas y Bancadas**).
  - Compatibilidad retroactiva: las partidas antiguas sin el campo `relations` recalculan automáticamente la matriz al cargar.
- **Logotipos de partido de 3 personas y bustos compactos**: cada partido muestra una silueta grupal de 3 personas en su color hexadecimal (también en las barras de votación **A favor / Abstención / En contra** del Parlamento y coaliciones), y las personas se representan con iconos planos de busto SVG.
- **1 o 2 ideologías por partido**: catálogo de 12 ideologías predefinidas. Al elegir dos, el motor mezcla sus ejes con ponderación `62% / 38%`.
- **Selección de miembro o Secretario General personalizado**: al elegir un partido puedes jugar con un integrante existente o crear una persona personalizada indicando **nombre**, **edad**, **oficio/trabajo**, **sueldo mensual** y **1 o 2 ideologías**, quien asume automáticamente el cargo de **Secretario General**.
- **Corrección de cierre inesperado al elegir partido**:
  - Transición diferida de pantallas (`call_deferred`) con `remove_child()` antes de `queue_free()` en `main_shell.gd` y desconexión de señales `state_updated` en `_exit_tree()` en cada pantalla.
  - Carga segura del mapa 3D con `FileAccess.get_file_as_bytes()` y `GLTFState` nuevo en `append_from_buffer()`, colisiones `BoxShape3D` ligeras para `COUNTRY_*`, trimesh solo en `STATE_*` con validación de superficies, `SubViewport.UPDATE_WHEN_VISIBLE`, guardas nulas en raycast y zoom con pellizco (`InputEventMagnifyGesture`).
  - Métodos GDExtension basados en JSON (`select_party_with_member_json`, `found_custom_party_json`, `get_party_relations_json`) para mayor seguridad de ABI en Android de 32 bits (`armeabi-v7a`).
- **Leyes y votación**: selector explícito de categoría al redactar una nueva ley en `laws_screen.gd` y muestreo nominal de legisladores distintos por partido en `run_parliament_roll_call()`.

## Entorno Web

Por solicitud expresa, la aplicación web en `src/App.tsx` muestra únicamente `Hello World` para compilar limpiamente en el entorno de vista previa web.
