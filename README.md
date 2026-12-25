# Pulso Cívico — Simulador Político y Legislativo en Tiempo Real

Videojuego móvil de simulación política construido con **Rust 1.101.0**, **Lua 5.5.1** y **Godot 4.8** (GDScript para la interfaz móvil). Incluye mapa político mundial con estados/provincias reales (Natural Earth, dominio público), 3 países jugables de Latinoamérica (**México**, **Argentina** y **Colombia**), creación/reforma realista de leyes con votación nominal parlamentaria, presidencia, IA de partidos rivales en Lua, retratos SVG procedurales con nombres aleatorios y selección entre **Vulkan 1.1** y **OpenGL ES 3.0**.

## Stack y versiones

| Componente | Versión | Rol |
| --- | --- | --- |
| **Godot Engine** | `4.8` (stable) | UI móvil en GDScript, mapa interactivo, rasterización SVG y render Vulkan 1.1 / GLES 3.0 |
| **Rust** | `1.101.0` (edition 2024) | Núcleo de simulación en tiempo real, D'Hondt, generador SVG/nombres y GDExtension |
| **Lua** | `5.5.1` (`mlua 0.12.3` vendored) | Reglas de ideologías, impacto económico/fiscal de leyes, IA CPU y eventos |
| **godot-rust (gdext)** | `0.5.6` (`api-4-7`) | Enlace nativo GDExtension para Android `arm64-v8a` y `armeabi-v7a` (compatible con Godot 4.8) |
| **Python** | `3.11+` | Script `tools/build_world_map.py` para optimizar los GeoJSON mundiales |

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
│       ├── svg_portrait.rs        # Ensamblador procedural de retratos SVG
│       └── tests.rs               # Pruebas unitarias
├── godot_project/                 # Proyecto Godot 4.8
│   ├── project.godot              # Vulkan 1.1 ("mobile") + compatibilidad OpenGL ES 3.0
│   ├── pulso_civico.gdextension   # Mapeo .so Android 32/64 bits, Linux y Windows
│   ├── export_presets.cfg         # Preset APK universal (armeabi-v7a + arm64-v8a)
│   ├── lua_scripts/               # Scripts Lua 5.5.1 (ideologías, leyes, IA, eventos)
│   ├── data/map/                  # Generado bajo demanda (.glb 3D + JSONs de países)
│   ├── assets/svg_parts/          # Piezas SVG modulares de referencia
│   ├── scenes/                    # Escena shell + 8 pantallas separadas
│   └── scripts/                   # Autoloads, visor 3D .glb, hemiciclo y controladores
├── tools/
│   ├── requirements.txt           # Dependencias Python (numpy, shapely, trimesh, mapbox-earcut)
│   ├── build_world_map.py         # Simplifica GeoJSON de Natural Earth a JSON compacto
│   ├── build_world_glb.py         # Extruye 1 malla 3D nombrada por país/estado (.glb)
│   ├── generate_map_assets.py     # Script maestro: descarga y genera todos los .json y el .glb
│   └── clean_heavy_assets.py      # Script de limpieza para dejar el repo ligero en móvil
├── .github/workflows/
│   └── build_and_test.yml         # Pruebas Rust + generación .glb + APK Android 32/64 bits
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
   - Exportación del archivo `pulso_civico_universal.apk` listo para descargar e instalar o publicar en Uptodown.

## Renderizado: Vulkan 1.1 vs OpenGL ES 3.0

Desde **Ajustes / Gráficos** puedes elegir entre:
- **Vulkan 1.1 (`mobile`)**: recomendado en teléfonos modernos (Android 10+).
- **OpenGL ES 3.0 (`gl_compatibility`)**: máxima compatibilidad en dispositivos de gama baja o antiguos.

La preferencia se guarda en `user://graphics_settings.cfg` y `user://override.cfg` para aplicarse en el siguiente arranque (y con reinicio automático en escritorio).

## Entorno Web

Por solicitud expresa, la aplicación web en `src/App.tsx` muestra únicamente `Hello World` para compilar limpiamente en el entorno de vista previa web.
