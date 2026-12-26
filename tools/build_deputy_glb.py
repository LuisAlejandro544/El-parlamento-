"""
Generador de piezas modulares 3D low-poly de diputados (.glb) para Pulso Cívico.

Propósito y lógica del archivo:
- Utiliza las dependencias con licencias permisivas ya presentes en `tools/requirements.txt`:
  * numpy (BSD-3-Clause): transformaciones vectoriales y vértices.
  * trimesh (MIT): creación de primitivas low-poly limpias, normales hacia afuera y
    exportación glTF binario (`.glb`).
- Emite `assets/data/parliament/deputy_parts.glb` con piezas reutilizables `DEPUTY_*`
  centradas en el origen de una curul sentada (`+Z` mira hacia el pupitre/estrado):
    - `DEPUTY_TORSO`, `DEPUTY_SHIRT`, `DEPUTY_TIE`, `DEPUTY_ARM_L`, `DEPUTY_ARM_R`
    - `DEPUTY_HAND_L`, `DEPUTY_HAND_R`, `DEPUTY_NECK`, `DEPUTY_HEAD`
    - `DEPUTY_HAIR_SHORT`, `DEPUTY_HAIR_PARTED`, `DEPUTY_HAIR_LONG`, `DEPUTY_HAIR_BOB`,
      `DEPUTY_HAIR_BUN`, `DEPUTY_HAIR_SIDES`
    - `DEPUTY_BEARD_FULL`, `DEPUTY_BEARD_GOATEE`, `DEPUTY_GLASSES`
- Rust (`chamber_common.rs`) carga estas mallas base, las escala por asiento y las tiñe por
  lotes según el `CharacterAppearance` exacto de cada diputado (1:1 con su retrato `.svg`),
  manteniendo pocos draw calls en móviles de 32 y 64 bits.
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path
from typing import Dict, Tuple

import numpy as np
import trimesh

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "assets" / "data" / "parliament"
OUT_GLB = OUT_DIR / "deputy_parts.glb"
OUT_JSON = OUT_DIR / "deputy_parts.json"


def paint_neutral(mesh: trimesh.Trimesh, rgba: Tuple[int, int, int, int] = (230, 230, 230, 255)) -> trimesh.Trimesh:
    col = np.array(rgba, dtype=np.uint8)
    mesh.visual = trimesh.visual.ColorVisuals(
        mesh=mesh,
        vertex_colors=np.tile(col, (len(mesh.vertices), 1)),
    )
    return mesh


def make_box(
    size: Tuple[float, float, float],
    center: Tuple[float, float, float],
    rot_x: float = 0.0,
    rot_y: float = 0.0,
) -> trimesh.Trimesh:
    mesh = trimesh.creation.box(extents=size)
    if abs(rot_x) > 1e-6:
        mesh.apply_transform(trimesh.transformations.rotation_matrix(rot_x, [1.0, 0.0, 0.0]))
    if abs(rot_y) > 1e-6:
        mesh.apply_transform(trimesh.transformations.rotation_matrix(rot_y, [0.0, 1.0, 0.0]))
    mesh.apply_translation(center)
    return paint_neutral(mesh)


def make_ellipsoid(
    radii: Tuple[float, float, float],
    center: Tuple[float, float, float],
    subdivisions: int = 1,
) -> trimesh.Trimesh:
    mesh = trimesh.creation.icosphere(subdivisions=subdivisions, radius=1.0)
    mesh.apply_scale(list(radii))
    mesh.apply_translation(center)
    return paint_neutral(mesh)


def make_cylinder_y(
    radius: float,
    height: float,
    center: Tuple[float, float, float],
    sections: int = 10,
) -> trimesh.Trimesh:
    mesh = trimesh.creation.cylinder(radius=radius, height=height, sections=sections)
    mesh.apply_transform(trimesh.transformations.rotation_matrix(-math.pi / 2.0, [1.0, 0.0, 0.0]))
    mesh.apply_translation(center)
    return paint_neutral(mesh)


def combine_parts(*parts: trimesh.Trimesh) -> trimesh.Trimesh:
    # Las primitivas de trimesh.creation ya tienen winding hacia afuera y las
    # transformaciones aplicadas preservan su orientación; evitar fix_normals()
    # sobre mallas multibody impide que trimesh intente importar scipy.
    merged = trimesh.util.concatenate(list(parts))
    return paint_neutral(merged)


def build_parts() -> Dict[str, trimesh.Trimesh]:
    # Referencia: el asiento está en z ~ -0.14 y el pupitre frontal en z ~ +0.34.
    # Altura del asiento ~ 0.44; busto y cabeza deben sobresalir claramente sobre el pupitre (0.71).
    torso = make_box((0.46, 0.46, 0.25), (0.0, 0.69, -0.12))
    shirt = make_box((0.16, 0.26, 0.06), (0.0, 0.78, -0.005))
    tie = combine_parts(
        make_box((0.06, 0.20, 0.03), (0.0, 0.74, 0.025)),
        make_box((0.08, 0.06, 0.035), (0.0, 0.85, 0.025)),
    )
    arm_l = make_box((0.11, 0.30, 0.14), (-0.26, 0.69, -0.04), rot_x=-0.55)
    arm_r = make_box((0.11, 0.30, 0.14), (0.26, 0.69, -0.04), rot_x=-0.55)
    hand_l = make_box((0.09, 0.06, 0.10), (-0.20, 0.72, 0.16))
    hand_r = make_box((0.09, 0.06, 0.10), (0.20, 0.72, 0.16))
    neck = make_cylinder_y(0.065, 0.11, (0.0, 0.96, -0.11), sections=8)
    head = make_ellipsoid((0.155, 0.185, 0.16), (0.0, 1.15, -0.10), subdivisions=1)

    # 6 variantes de cabello low-poly sincronizadas con `HairMeshKind` de Rust.
    hair_short = combine_parts(
        make_box((0.31, 0.11, 0.30), (0.0, 1.29, -0.11)),
        make_box((0.31, 0.14, 0.12), (0.0, 1.20, -0.22)),
    )
    hair_parted = combine_parts(
        make_box((0.32, 0.12, 0.31), (0.01, 1.29, -0.10), rot_y=0.08),
        make_box((0.30, 0.15, 0.12), (0.0, 1.20, -0.22)),
        make_box((0.16, 0.06, 0.10), (0.08, 1.29, 0.01)),
    )
    hair_long = combine_parts(
        make_box((0.33, 0.12, 0.32), (0.0, 1.29, -0.11)),
        make_box((0.34, 0.42, 0.13), (0.0, 1.07, -0.23)),
        make_box((0.08, 0.30, 0.14), (-0.16, 1.09, -0.13)),
        make_box((0.08, 0.30, 0.14), (0.16, 1.09, -0.13)),
    )
    hair_bob = combine_parts(
        make_box((0.33, 0.12, 0.32), (0.0, 1.29, -0.11)),
        make_box((0.34, 0.25, 0.14), (0.0, 1.15, -0.22)),
        make_box((0.08, 0.19, 0.15), (-0.16, 1.14, -0.12)),
        make_box((0.08, 0.19, 0.15), (0.16, 1.14, -0.12)),
    )
    hair_bun = combine_parts(
        make_box((0.31, 0.12, 0.29), (0.0, 1.28, -0.11)),
        make_ellipsoid((0.09, 0.085, 0.09), (0.0, 1.32, -0.27), subdivisions=1),
    )
    hair_sides = combine_parts(
        make_box((0.08, 0.12, 0.18), (-0.14, 1.17, -0.13)),
        make_box((0.08, 0.12, 0.18), (0.14, 1.17, -0.13)),
        make_box((0.28, 0.12, 0.10), (0.0, 1.16, -0.23)),
    )

    beard_full = make_box((0.25, 0.13, 0.12), (0.0, 1.04, 0.005))
    beard_goatee = make_box((0.12, 0.09, 0.09), (0.0, 1.02, 0.025))
    glasses = combine_parts(
        make_box((0.10, 0.055, 0.03), (-0.065, 1.16, 0.055)),
        make_box((0.10, 0.055, 0.03), (0.065, 1.16, 0.055)),
        make_box((0.05, 0.02, 0.025), (0.0, 1.165, 0.055)),
    )

    return {
        "DEPUTY_TORSO": torso,
        "DEPUTY_SHIRT": shirt,
        "DEPUTY_TIE": tie,
        "DEPUTY_ARM_L": arm_l,
        "DEPUTY_ARM_R": arm_r,
        "DEPUTY_HAND_L": hand_l,
        "DEPUTY_HAND_R": hand_r,
        "DEPUTY_NECK": neck,
        "DEPUTY_HEAD": head,
        "DEPUTY_HAIR_SHORT": hair_short,
        "DEPUTY_HAIR_PARTED": hair_parted,
        "DEPUTY_HAIR_LONG": hair_long,
        "DEPUTY_HAIR_BOB": hair_bob,
        "DEPUTY_HAIR_BUN": hair_bun,
        "DEPUTY_HAIR_SIDES": hair_sides,
        "DEPUTY_BEARD_FULL": beard_full,
        "DEPUTY_BEARD_GOATEE": beard_goatee,
        "DEPUTY_GLASSES": glasses,
    }


def build_all() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    parts = build_parts()
    scene = trimesh.Scene()
    meta: Dict[str, dict] = {}
    for name, mesh in parts.items():
        scene.add_geometry(mesh, node_name=name, geom_name=name)
        meta[name] = {
            "vertices": int(len(mesh.vertices)),
            "triangles": int(len(mesh.faces)),
        }

    data = scene.export(file_type="glb")
    OUT_GLB.write_bytes(data)
    OUT_JSON.write_text(
        json.dumps({"version": 1, "size_bytes": len(data), "parts": meta}, indent=2, ensure_ascii=False),
        encoding="utf-8",
    )
    print(f"OK GLB: {OUT_GLB.relative_to(ROOT)} ({len(data) / 1024:.1f} KB, {len(parts)} piezas)")
    print(f"OK Metadata: {OUT_JSON.relative_to(ROOT)}")


if __name__ == "__main__":
    if "--help" in sys.argv or "-h" in sys.argv:
        print("Uso: python3 tools/build_deputy_glb.py")
        sys.exit(0)
    build_all()
