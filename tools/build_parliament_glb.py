"""
Generador de salas parlamentarias 3D en formato glTF binario (.glb).

Propósito y lógica del archivo:
- Utiliza dependencias reales con licencias permisivas ya listadas en `tools/requirements.txt`:
  * numpy (BSD-3-Clause): generación vectorial de arcos, gradas y transformaciones.
  * trimesh (MIT): creación de primitivas 3D limpias, normales hacia afuera,
    colores por vértice (`ColorVisuals`) y exportación glTF binario (`.glb`).
- Produce 4 arquitecturas legislativas reutilizables según el tipo de gobierno del país:
  1) `parliament_semicircle.glb`: hemiciclo clásico (repúblicas presidenciales como MEX/ARG/COL).
  2) `parliament_benches.glb`: bancadas enfrentadas (sistemas parlamentarios / Westminster).
  3) `parliament_tiered_rows.glb`: filas/anfiteatro amplio (grandes asambleas unicamerales).
  4) `parliament_council.glb`: salón circular compacto (consejos ejecutivos o cámaras reducidas).
- Además exporta `assets/data/parliament/chamber_layouts.json` con metadatos de cámara,
  cotas de suelo y puntos de referencia sincronizados con `rust_core/src/chamber_common.rs`.
- Las mallas arquitectónicas se nombran con prefijo `CHAMBER_*` para que los renderizadores
  3D en Rust (`glow` GLES 3.0 y `ash 0.38` Vulkan 1.1) las carguen con el mismo shader de
  iluminación direccional (push constants de 96 B). Los asientos dinámicos (todos los escaños
  de la cámara, asistencia y votos) se generan en bloque desde Rust para minimizar draw calls.
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path
from typing import List, Tuple

import numpy as np
import trimesh

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "assets" / "data" / "parliament"
LAYOUTS_JSON = OUT_DIR / "chamber_layouts.json"

# Paleta institucional cálida (sincronizada con assets/ui/rcss/theme.rcss)
COL_FLOOR = "#E8E4DA"
COL_STEP_A = "#DDD7C9"
COL_STEP_B = "#D3CCBC"
COL_WALL = "#CBC4B5"
COL_WALL_TRIM = "#1F3448"
COL_DESK_DARK = "#2C4660"
COL_PODIUM_NAVY = "#1F3448"
COL_BRASS = "#B76E22"
COL_CARPET = "#D8D2C5"
COL_WELL = "#EFECE4"


def hex_to_rgba(hex_color: str, alpha: int = 255) -> np.ndarray:
    h = hex_color.lstrip("#")
    return np.array([int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), alpha], dtype=np.uint8)


def paint_mesh(mesh: trimesh.Trimesh, color_hex: str) -> trimesh.Trimesh:
    rgba = hex_to_rgba(color_hex)
    mesh.visual = trimesh.visual.ColorVisuals(
        mesh=mesh,
        vertex_colors=np.tile(rgba, (len(mesh.vertices), 1)),
    )
    return mesh


def make_box(
    size: Tuple[float, float, float],
    center: Tuple[float, float, float],
    color_hex: str,
    rot_y: float = 0.0,
) -> trimesh.Trimesh:
    mesh = trimesh.creation.box(extents=size)
    if abs(rot_y) > 1e-6:
        mesh.apply_transform(trimesh.transformations.rotation_matrix(rot_y, [0.0, 1.0, 0.0]))
    mesh.apply_translation(center)
    return paint_mesh(mesh, color_hex)


def make_cylinder_y(
    radius: float,
    height: float,
    center: Tuple[float, float, float],
    color_hex: str,
    sections: int = 40,
) -> trimesh.Trimesh:
    # trimesh crea cilindros alineados a +Z; rotamos -90° en X para dejar eje vertical +Y.
    mesh = trimesh.creation.cylinder(radius=radius, height=height, sections=sections)
    mesh.apply_transform(trimesh.transformations.rotation_matrix(-math.pi / 2.0, [1.0, 0.0, 0.0]))
    mesh.apply_translation(center)
    return paint_mesh(mesh, color_hex)


def make_arc_band(
    inner_r: float,
    outer_r: float,
    y_bottom: float,
    y_top: float,
    start_angle: float,
    end_angle: float,
    segments: int,
    color_hex: str,
) -> trimesh.Trimesh:
    """Construye un arco sólido extruido verticalmente en el plano XZ (Y arriba)."""
    angles = np.linspace(start_angle, end_angle, segments + 1)
    verts: List[List[float]] = []
    faces: List[List[int]] = []

    for a in angles:
        ca = math.cos(float(a))
        sa = -math.sin(float(a))  # Norte hacia -Z (convención OpenGL/Vulkan de la app)
        verts.append([inner_r * ca, y_bottom, inner_r * sa])
        verts.append([outer_r * ca, y_bottom, outer_r * sa])
        verts.append([inner_r * ca, y_top, inner_r * sa])
        verts.append([outer_r * ca, y_top, outer_r * sa])

    for i in range(segments):
        b0 = i * 4
        b1 = (i + 1) * 4
        # Cara superior
        faces.append([b0 + 2, b0 + 3, b1 + 3])
        faces.append([b0 + 2, b1 + 3, b1 + 2])
        # Cara inferior
        faces.append([b0 + 0, b1 + 1, b0 + 1])
        faces.append([b0 + 0, b1 + 0, b1 + 1])
        # Pared exterior
        faces.append([b0 + 1, b1 + 1, b1 + 3])
        faces.append([b0 + 1, b1 + 3, b0 + 3])
        # Pared interior
        faces.append([b0 + 0, b0 + 2, b1 + 2])
        faces.append([b0 + 0, b1 + 2, b1 + 0])

    # Tapas laterales en inicio y fin
    faces.append([0, 1, 3])
    faces.append([0, 3, 2])
    last = segments * 4
    faces.append([last + 0, last + 2, last + 3])
    faces.append([last + 0, last + 3, last + 1])

    mesh = trimesh.Trimesh(vertices=np.array(verts, dtype=np.float32), faces=np.array(faces, dtype=np.int32), process=True)
    trimesh.repair.fix_normals(mesh)
    return paint_mesh(mesh, color_hex)


def add_podium_group(scene: trimesh.Scene, z_pos: float, width: float = 4.6) -> None:
    """Agrega mesa directiva, tribuna central y detalle de latón institucional."""
    scene.add_geometry(
        make_box((width + 1.8, 0.24, 2.8), (0.0, 0.12, z_pos), COL_STEP_A),
        node_name="CHAMBER_DAIS",
        geom_name="CHAMBER_DAIS",
    )
    scene.add_geometry(
        make_box((width, 0.88, 1.05), (0.0, 0.68, z_pos - 0.15), COL_PODIUM_NAVY),
        node_name="CHAMBER_BOARD_DESK",
        geom_name="CHAMBER_BOARD_DESK",
    )
    scene.add_geometry(
        make_box((width + 0.16, 0.12, 1.18), (0.0, 1.14, z_pos - 0.15), COL_BRASS),
        node_name="CHAMBER_BOARD_TRIM",
        geom_name="CHAMBER_BOARD_TRIM",
    )
    scene.add_geometry(
        make_box((1.25, 0.96, 0.78), (0.0, 0.60, z_pos - 1.35), COL_DESK_DARK),
        node_name="CHAMBER_PODIUM",
        geom_name="CHAMBER_PODIUM",
    )
    scene.add_geometry(
        make_box((1.35, 0.08, 0.86), (0.0, 1.10, z_pos - 1.35), COL_BRASS),
        node_name="CHAMBER_PODIUM_TRIM",
        geom_name="CHAMBER_PODIUM_TRIM",
    )


def build_semicircle_scene() -> trimesh.Scene:
    scene = trimesh.Scene()
    scene.add_geometry(
        make_cylinder_y(24.0, 0.36, (0.0, -0.18, -3.5), COL_FLOOR, sections=56),
        node_name="CHAMBER_FLOOR",
        geom_name="CHAMBER_FLOOR",
    )
    scene.add_geometry(
        make_cylinder_y(5.4, 0.08, (0.0, 0.04, -1.6), COL_WELL, sections=44),
        node_name="CHAMBER_WELL",
        geom_name="CHAMBER_WELL",
    )
    # Gradas escalonadas concéntricas para hasta 10 anillos de hemiciclo.
    num_steps = 9
    for s in range(num_steps):
        inner_r = 5.4 + s * 1.48
        outer_r = inner_r + 1.52
        y_top = 0.08 + s * 0.24
        color = COL_STEP_A if s % 2 == 0 else COL_STEP_B
        band = make_arc_band(inner_r, outer_r, 0.0, y_top, 0.04 * math.pi, 0.96 * math.pi, 44, color)
        scene.add_geometry(band, node_name=f"CHAMBER_RISER_{s}", geom_name=f"CHAMBER_RISER_{s}")

    # Muro acústico curvo trasero con moldura azul marino.
    wall = make_arc_band(19.6, 20.5, 0.0, 4.4, 0.01 * math.pi, 0.99 * math.pi, 48, COL_WALL)
    trim = make_arc_band(19.55, 20.58, 4.4, 4.65, 0.01 * math.pi, 0.99 * math.pi, 48, COL_WALL_TRIM)
    rail = make_arc_band(5.32, 5.48, 0.06, 0.62, 0.05 * math.pi, 0.95 * math.pi, 40, COL_BRASS)
    scene.add_geometry(wall, node_name="CHAMBER_WALL", geom_name="CHAMBER_WALL")
    scene.add_geometry(trim, node_name="CHAMBER_WALL_TRIM", geom_name="CHAMBER_WALL_TRIM")
    scene.add_geometry(rail, node_name="CHAMBER_RAIL", geom_name="CHAMBER_RAIL")

    add_podium_group(scene, z_pos=2.2, width=4.8)
    return scene


def build_benches_scene() -> trimesh.Scene:
    """Estilo parlamentario (bancadas enfrentadas con pasillo y mesa central)."""
    scene = trimesh.Scene()
    scene.add_geometry(
        make_box((30.0, 0.36, 34.0), (0.0, -0.18, 0.0), COL_FLOOR),
        node_name="CHAMBER_FLOOR",
        geom_name="CHAMBER_FLOOR",
    )
    scene.add_geometry(
        make_box((5.2, 0.06, 24.0), (0.0, 0.03, 0.0), COL_CARPET),
        node_name="CHAMBER_AISLE",
        geom_name="CHAMBER_AISLE",
    )
    # Mesa central del secretario / despacho entre ambos lados.
    scene.add_geometry(
        make_box((2.1, 0.72, 4.6), (0.0, 0.36, 1.5), COL_DESK_DARK),
        node_name="CHAMBER_DISPATCH_TABLE",
        geom_name="CHAMBER_DISPATCH_TABLE",
    )
    scene.add_geometry(
        make_box((2.2, 0.08, 4.7), (0.0, 0.75, 1.5), COL_BRASS),
        node_name="CHAMBER_DISPATCH_TRIM",
        geom_name="CHAMBER_DISPATCH_TRIM",
    )

    # Gradas escalonadas izquierda (gobierno) y derecha (oposición).
    for s in range(6):
        x_abs = 4.2 + s * 1.45
        y_top = 0.14 + s * 0.24
        col = COL_STEP_A if s % 2 == 0 else COL_STEP_B
        scene.add_geometry(
            make_box((1.50, y_top, 23.0), (-x_abs, y_top * 0.5, 0.0), col),
            node_name=f"CHAMBER_RISER_L_{s}",
            geom_name=f"CHAMBER_RISER_L_{s}",
        )
        scene.add_geometry(
            make_box((1.50, y_top, 23.0), (x_abs, y_top * 0.5, 0.0), col),
            node_name=f"CHAMBER_RISER_R_{s}",
            geom_name=f"CHAMBER_RISER_R_{s}",
        )

    # Muros perimetrales traseros y podio de presidencia de la cámara al fondo (-Z).
    scene.add_geometry(
        make_box((27.0, 4.2, 0.8), (0.0, 2.1, -13.5), COL_WALL),
        node_name="CHAMBER_WALL_BACK",
        geom_name="CHAMBER_WALL_BACK",
    )
    scene.add_geometry(
        make_box((27.2, 0.26, 0.9), (0.0, 4.3, -13.5), COL_WALL_TRIM),
        node_name="CHAMBER_WALL_TRIM",
        geom_name="CHAMBER_WALL_TRIM",
    )
    scene.add_geometry(
        make_box((0.8, 3.6, 27.0), (-13.2, 1.8, 0.0), COL_WALL),
        node_name="CHAMBER_WALL_L",
        geom_name="CHAMBER_WALL_L",
    )
    scene.add_geometry(
        make_box((0.8, 3.6, 27.0), (13.2, 1.8, 0.0), COL_WALL),
        node_name="CHAMBER_WALL_R",
        geom_name="CHAMBER_WALL_R",
    )
    add_podium_group(scene, z_pos=-10.8, width=3.8)
    return scene


def build_tiered_rows_scene() -> trimesh.Scene:
    """Anfiteatro recto escalonado para grandes asambleas legislativas."""
    scene = trimesh.Scene()
    scene.add_geometry(
        make_box((36.0, 0.36, 32.0), (0.0, -0.18, -1.0), COL_FLOOR),
        node_name="CHAMBER_FLOOR",
        geom_name="CHAMBER_FLOOR",
    )
    for r in range(10):
        z_pos = -2.2 - r * 1.48
        y_top = 0.14 + r * 0.25
        col = COL_STEP_A if r % 2 == 0 else COL_STEP_B
        scene.add_geometry(
            make_box((28.0, y_top, 1.52), (0.0, y_top * 0.5, z_pos), col),
            node_name=f"CHAMBER_RISER_{r}",
            geom_name=f"CHAMBER_RISER_{r}",
        )
    scene.add_geometry(
        make_box((30.0, 4.6, 0.8), (0.0, 2.3, -17.2), COL_WALL),
        node_name="CHAMBER_WALL",
        geom_name="CHAMBER_WALL",
    )
    scene.add_geometry(
        make_box((30.2, 0.26, 0.9), (0.0, 4.7, -17.2), COL_WALL_TRIM),
        node_name="CHAMBER_WALL_TRIM",
        geom_name="CHAMBER_WALL_TRIM",
    )
    add_podium_group(scene, z_pos=2.2, width=7.2)
    return scene


def build_council_scene() -> trimesh.Scene:
    """Salón circular compacto para consejos de Estado o cámaras ejecutivas reducidas."""
    scene = trimesh.Scene()
    scene.add_geometry(
        make_cylinder_y(14.5, 0.36, (0.0, -0.18, 0.0), COL_FLOOR, sections=48),
        node_name="CHAMBER_FLOOR",
        geom_name="CHAMBER_FLOOR",
    )
    scene.add_geometry(
        make_cylinder_y(4.0, 0.10, (0.0, 0.05, 0.0), COL_CARPET, sections=40),
        node_name="CHAMBER_WELL",
        geom_name="CHAMBER_WELL",
    )
    ring_step = make_arc_band(4.2, 11.2, 0.0, 0.16, 0.0, 2.0 * math.pi, 48, COL_STEP_A)
    wall = make_arc_band(12.2, 13.0, 0.0, 3.8, 0.0, 2.0 * math.pi, 48, COL_WALL)
    trim = make_arc_band(12.15, 13.08, 3.8, 4.05, 0.0, 2.0 * math.pi, 48, COL_WALL_TRIM)
    scene.add_geometry(ring_step, node_name="CHAMBER_RISER_0", geom_name="CHAMBER_RISER_0")
    scene.add_geometry(wall, node_name="CHAMBER_WALL", geom_name="CHAMBER_WALL")
    scene.add_geometry(trim, node_name="CHAMBER_WALL_TRIM", geom_name="CHAMBER_WALL_TRIM")
    scene.add_geometry(
        make_cylinder_y(1.4, 0.92, (0.0, 0.46, 0.0), COL_PODIUM_NAVY, sections=24),
        node_name="CHAMBER_PODIUM",
        geom_name="CHAMBER_PODIUM",
    )
    scene.add_geometry(
        make_cylinder_y(1.48, 0.10, (0.0, 0.95, 0.0), COL_BRASS, sections=24),
        node_name="CHAMBER_PODIUM_TRIM",
        geom_name="CHAMBER_PODIUM_TRIM",
    )
    return scene


def export_scene(scene: trimesh.Scene, out_path: Path) -> int:
    data = scene.export(file_type="glb")
    out_path.write_bytes(data)
    return len(data)


def build_all() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    builders = {
        "semicircle": build_semicircle_scene,
        "benches": build_benches_scene,
        "tiered_rows": build_tiered_rows_scene,
        "council": build_council_scene,
    }
    metadata = {
        "version": 1,
        "layouts": {},
    }

    for key, builder in builders.items():
        scene = builder()
        out_path = OUT_DIR / f"parliament_{key}.glb"
        size_b = export_scene(scene, out_path)
        print(f"OK GLB: {out_path.relative_to(ROOT)} ({size_b / 1024:.1f} KB, {len(scene.geometry)} nodos)")
        metadata["layouts"][key] = {
            "glb": f"data/parliament/parliament_{key}.glb",
            "nodes": len(scene.geometry),
            "size_bytes": size_b,
        }

    LAYOUTS_JSON.write_text(json.dumps(metadata, indent=2, ensure_ascii=False), encoding="utf-8")
    print(f"OK Metadata: {LAYOUTS_JSON.relative_to(ROOT)}")


if __name__ == "__main__":
    if "--help" in sys.argv or "-h" in sys.argv:
        print("Uso: python3 tools/build_parliament_glb.py")
        sys.exit(0)
    build_all()
