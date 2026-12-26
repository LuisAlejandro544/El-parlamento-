"""
Generador del mapa político mundial 3D en formato glTF binario (.glb).

Propósito y lógica del archivo:
- Utiliza dependencias reales con licencias permisivas:
  * shapely (BSD-3-Clause): validación geométrica, reparación de polígonos (buffer 0)
    y manejo seguro de Polygon/MultiPolygon con huecos.
  * mapbox-earcut (ISC) + trimesh (MIT) + numpy (BSD-3-Clause): extrusión 3D real
    con tapas trianguladas y normales limpias hacia afuera.
- Crea **una malla 3D independiente y nombrada** por cada:
  * País del mundo: `COUNTRY_<ISO3>` (para los 174 países no-jugables, o todos los
    de base continental; México, Argentina y Colombia se descomponen en sus estados).
  * Estado/provincia jugable: `STATE_<ID_CANONICO>` (32 de México, 24 de Argentina,
    33 de Colombia), ligeramente más elevados en relieve para destacar e interactuar.
  * Base oceánica: `OCEAN_BASE`.
- Opcionalmente incluye las divisiones administrativas mundiales ligeras como relieve
  suave o líneas integradas (por defecto incluye mallas de estados de los 3 países
  jugables + 177 países base para mantener buen FPS en Android 32/64 bits).
- Exporta `assets/data/map/world_political_map.glb` compatible con el renderizador
  3D en Rust (`gltf` + `glam` + `glow`) sobre OpenGL ES 3.0.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Dict, List, Optional, Tuple

import numpy as np
import trimesh
from shapely.geometry import MultiPolygon, Polygon
from shapely.validation import make_valid

ROOT = Path(__file__).resolve().parent.parent
MAP_DIR = ROOT / "assets" / "data" / "map"
COUNTRIES_JSON = MAP_DIR / "world_countries.json"
STATES_LITE_JSON = MAP_DIR / "world_states_lite.json"
PLAYABLE_DIR = MAP_DIR / "playable"
OUT_GLB = MAP_DIR / "world_political_map.glb"

# Escala cartográfica para el mundo 3D en Godot (unidades en metros/unidades virtuales).
# X = longitud * SCALE, Z = -latitud * SCALE (norte apunta hacia -Z en Godot), Y = altura relieve.
MAP_SCALE = 0.50
BASE_COUNTRY_HEIGHT = 0.42
PLAYABLE_STATE_HEIGHT = 0.85
WORLD_STATE_RELIEF = 0.14
MIN_POLY_AREA_DEG2 = 0.015


def flat_ring_to_2d(flat: List[float]) -> List[Tuple[float, float]]:
    """Convierte [lon, lat, lon, lat, ...] en puntos 2D proyectados (X, -lat)."""
    pts: List[Tuple[float, float]] = []
    n = len(flat) // 2
    for i in range(n):
        lon = float(flat[i * 2])
        lat = float(flat[i * 2 + 1])
        # Coordenadas planas en XY para extrusión (luego rotamos XY -> XZ en espacio Godot)
        pts.append((lon * MAP_SCALE, lat * MAP_SCALE))
    return pts


def hex_to_rgba(hex_color: str, alpha: int = 255) -> np.ndarray:
    h = hex_color.lstrip("#")
    return np.array([int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), alpha], dtype=np.uint8)


def extrude_rings_to_mesh(
    rings: List[List[float]],
    height: float,
    y_offset: float,
    color_hex: str,
    min_area: float = 0.002,
    max_polys: int = 6,
) -> Optional[trimesh.Trimesh]:
    """Extruye una lista de anillos 2D en una sola malla 3D orientada para Godot (Y arriba)."""
    polys: List[Polygon] = []
    for flat in rings[:max_polys]:
        pts = flat_ring_to_2d(flat)
        if len(pts) < 3:
            continue
        poly = Polygon(pts)
        if not poly.is_valid:
            poly = make_valid(poly)
        candidates: List[Polygon] = []
        if isinstance(poly, Polygon):
            candidates = [poly]
        elif isinstance(poly, MultiPolygon):
            candidates = list(poly.geoms)
        elif hasattr(poly, "geoms"):
            candidates = [g for g in poly.geoms if isinstance(g, Polygon)]

        for cand in candidates:
            if cand.area >= min_area:
                tol = 0.0 if min_area < 0.0005 else 0.012
                clean = cand if tol == 0.0 else cand.simplify(tol, preserve_topology=True)
                if isinstance(clean, Polygon) and clean.area >= min_area:
                    polys.append(clean)
                elif isinstance(clean, MultiPolygon):
                    for g in clean.geoms:
                        if g.area >= min_area:
                            polys.append(g)

    if not polys:
        return None

    parts: List[trimesh.Trimesh] = []
    for p in polys:
        try:
            m = trimesh.creation.extrude_polygon(p, height=height, engine="earcut")
            if m is None or len(m.faces) == 0:
                continue
            parts.append(m)
        except Exception:
            # Si earcut rechaza un polígono minúsculo con auto-intersección, aplica buffer(0)
            try:
                fixed = p.buffer(0)
                if isinstance(fixed, Polygon) and fixed.area >= min_area:
                    m = trimesh.creation.extrude_polygon(fixed, height=height, engine="earcut")
                    if m is not None and len(m.faces) > 0:
                        parts.append(m)
            except Exception:
                continue

    if not parts:
        return None

    combined = parts[0] if len(parts) == 1 else trimesh.util.concatenate(parts)

    # Mapeo de coordenadas a Godot 4.8 (sistema derecho con +Y arriba, Norte en -Z):
    #   (x_lon, y_lat, z_extrude) -> (x_lon, y_offset + z_extrude, -y_lat)
    verts = combined.vertices.copy()
    new_verts = np.empty_like(verts)
    new_verts[:, 0] = verts[:, 0]
    new_verts[:, 1] = verts[:, 2] + y_offset
    new_verts[:, 2] = -verts[:, 1]
    combined.vertices = new_verts
    # El mapeo (x, y, z) -> (x, z, -y) tiene determinante +1 (rotación pura de +90° en X),
    # por lo que las caras extruidas ya conservan orientación y normales hacia afuera.
    # Se evita fix_normals() para no requerir scipy como dependencia pesada.

    rgba = hex_to_rgba(color_hex)
    vertex_colors = np.tile(rgba, (len(combined.vertices), 1))
    combined.visual = trimesh.visual.ColorVisuals(mesh=combined, vertex_colors=vertex_colors)
    return combined


def build_ocean_base() -> trimesh.Trimesh:
    """Crea la placa oceánica institucional bajo todos los continentes."""
    width = 360.0 * MAP_SCALE
    depth = 175.0 * MAP_SCALE
    box = trimesh.creation.box(extents=[width, 0.40, depth])
    box.apply_translation([0.0, -0.22, -2.5 * MAP_SCALE])
    rgba = hex_to_rgba("#C2D4E2")
    vertex_colors = np.tile(rgba, (len(box.vertices), 1))
    box.visual = trimesh.visual.ColorVisuals(mesh=box, vertex_colors=vertex_colors)
    return box


def build_glb(include_world_states: bool = True) -> Path:
    if not COUNTRIES_JSON.is_file():
        raise FileNotFoundError(
            f"Falta {COUNTRIES_JSON}. Ejecuta primero: python3 tools/generate_map_assets.py"
        )

    countries_data = json.load(open(COUNTRIES_JSON, "r", encoding="utf-8"))
    playable_codes = ["MEX", "ARG", "COL"]
    scene = trimesh.Scene()

    # 1. Placa oceánica
    scene.add_geometry(build_ocean_base(), node_name="OCEAN_BASE", geom_name="OCEAN_BASE")

    # 2. Una malla por cada país del mundo
    country_palette: Dict[str, str] = {
        "Americas": "#DCD8CC",
        "South America": "#D8D4C7",
        "North America": "#E0DCD0",
        "Europe": "#DEDACE",
        "Asia": "#D9D4C8",
        "Africa": "#DFD9CA",
        "Oceania": "#D8DDD6",
        "Antarctica": "#E8ECEE",
    }

    countries_built = 0
    for c in countries_data.get("countries", []):
        cid = str(c.get("id", "UNK"))
        # Los países jugables se construyen en alta precisión usando sus estados individuales
        if cid in playable_codes:
            continue
        rings = c.get("rings", [])
        if not rings:
            continue
        color = country_palette.get(str(c.get("continent", "")), "#DDD8CC")
        mesh = extrude_rings_to_mesh(
            rings=rings,
            height=BASE_COUNTRY_HEIGHT,
            y_offset=0.0,
            color_hex=color,
            min_area=MIN_POLY_AREA_DEG2 * (MAP_SCALE ** 2),
            max_polys=5,
        )
        if mesh is not None:
            node_name = f"COUNTRY_{cid}"
            scene.add_geometry(mesh, node_name=node_name, geom_name=node_name)
            countries_built += 1

    # 3. Una malla por cada estado/provincia mundial (capa ligera en relieve)
    world_states_built = 0
    used_ws_names = set()
    if include_world_states and STATES_LITE_JSON.is_file():
        lite_data = json.load(open(STATES_LITE_JSON, "r", encoding="utf-8"))
        states_by_country = lite_data.get("states_by_country", {})
        for cid, st_list in states_by_country.items():
            if cid in playable_codes:
                continue
            for idx, st in enumerate(st_list):
                raw_sid = str(st.get("id", "")).replace(" ", "_").strip()
                rings = st.get("rings", [])
                if not rings or not raw_sid:
                    continue
                node_name = f"WORLDSTATE_{raw_sid}"
                if node_name in used_ws_names:
                    node_name = f"WORLDSTATE_{cid}_{raw_sid}_{idx}"
                used_ws_names.add(node_name)
                mesh = extrude_rings_to_mesh(
                    rings=rings,
                    height=WORLD_STATE_RELIEF,
                    y_offset=BASE_COUNTRY_HEIGHT - 0.02,
                    color_hex="#E5E1D6",
                    min_area=0.03 * (MAP_SCALE ** 2),
                    max_polys=1,
                )
                if mesh is not None:
                    scene.add_geometry(mesh, node_name=node_name, geom_name=node_name)
                    world_states_built += 1

    # 4. Una malla 3D detallada por cada estado/provincia de México, Argentina y Colombia
    playable_states_built = 0
    playable_base_colors = {
        "MEX": "#C3D4C8",
        "ARG": "#C5D2DF",
        "COL": "#DBD0BC",
    }
    for code in playable_codes:
        p_path = PLAYABLE_DIR / f"{code}.json"
        if not p_path.is_file():
            continue
        p_data = json.load(open(p_path, "r", encoding="utf-8"))
        st_color = playable_base_colors.get(code, "#CBD5CD")
        for st in p_data.get("states", []):
            sid = str(st.get("id", "")).strip()
            rings = st.get("rings", [])
            if not sid or not rings:
                continue
            mesh = extrude_rings_to_mesh(
                rings=rings,
                height=PLAYABLE_STATE_HEIGHT,
                y_offset=0.0,
                color_hex=st_color,
                min_area=0.00001,
                max_polys=4,
            )
            if mesh is None:
                # Isla minúscula colapsada en simplificación (ej. San Andrés CO-SAP):
                # crea un prisma hexagonal limpio en sus coordenadas reales para mantenerla clicable.
                center = st.get("center", [0.0, 0.0])
                cx = float(center[0]) * MAP_SCALE
                cz = -float(center[1]) * MAP_SCALE
                prism = trimesh.creation.cylinder(radius=0.22, height=PLAYABLE_STATE_HEIGHT, sections=6)
                prism.apply_translation([cx, PLAYABLE_STATE_HEIGHT * 0.5, cz])
                rgba = hex_to_rgba(st_color)
                prism.visual = trimesh.visual.ColorVisuals(
                    mesh=prism, vertex_colors=np.tile(rgba, (len(prism.vertices), 1))
                )
                mesh = prism
            if mesh is not None:
                node_name = f"STATE_{sid}"
                scene.add_geometry(mesh, node_name=node_name, geom_name=node_name)
                playable_states_built += 1

    OUT_GLB.parent.mkdir(parents=True, exist_ok=True)
    glb_bytes = scene.export(file_type="glb")
    OUT_GLB.write_bytes(glb_bytes)

    size_kb = len(glb_bytes) / 1024.0
    print(f"GLB generado: {OUT_GLB}")
    print(f"  Tamaño: {size_kb:.1f} KB ({size_kb / 1024.0:.2f} MB)")
    print(f"  Mallas COUNTRY_*: {countries_built}")
    print(f"  Mallas WORLDSTATE_*: {world_states_built}")
    print(f"  Mallas STATE_* (MEX/ARG/COL): {playable_states_built}")
    print(f"  Total nodos 3D: {len(scene.geometry)}")
    return OUT_GLB


if __name__ == "__main__":
    skip_ws = "--no-world-states" in sys.argv
    build_glb(include_world_states=not skip_ws)
