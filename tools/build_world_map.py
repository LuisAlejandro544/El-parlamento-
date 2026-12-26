"""
Generador de mapas políticos mundiales y estatales optimizados para móvil.

Propósito y lógica del archivo:
- Lee los archivos GeoJSON de dominio público (Natural Earth) previamente
  descargados en tools/raw_geo/.
- Aplica simplificación de polilíneas Douglas-Peucker para reducir drásticamente
  los vértices manteniendo contornos reconocibles y buen rendimiento tanto en
  OpenGL ES 3.0 (Rust glow + RmlUi 6.2) y futuro backend Vulkan 1.1.
- Genera:
    1) assets/data/map/world_countries.json: todos los países del mundo.
    2) assets/data/map/world_states_lite.json: divisiones administrativas
       (estados/provincias) simplificadas de todo el planeta.
    3) assets/data/map/playable/{MEX,ARG,COL}.json: datos detallados de
       los 3 países jugables de Latinoamérica (población, electorado, escaños
       de cámara baja y senado, sesgo económico/social/ambiental inicial).
- No utiliza librerías con licencias copyleft; únicamente biblioteca estándar
  de Python 3.
"""

from __future__ import annotations

import json
import math
import os
from pathlib import Path
from typing import Any, Dict, List, Tuple

ROOT = Path(__file__).resolve().parent.parent
RAW_COUNTRIES = ROOT / "tools" / "raw_geo" / "ne_10m_admin_0_countries.geojson"
RAW_STATES = ROOT / "tools" / "raw_geo" / "ne_10m_admin_1_states_provinces.geojson"
OUT_DIR = ROOT / "assets" / "data" / "map"
PLAYABLE_DIR = OUT_DIR / "playable"


def point_line_distance(
    p: Tuple[float, float], a: Tuple[float, float], b: Tuple[float, float]
) -> float:
    """Calcula la distancia perpendicular entre un punto y un segmento."""
    dx = b[0] - a[0]
    dy = b[1] - a[1]
    if dx == 0.0 and dy == 0.0:
        return math.hypot(p[0] - a[0], p[1] - a[1])
    t = max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy)))
    proj_x = a[0] + t * dx
    proj_y = a[1] + t * dy
    return math.hypot(p[0] - proj_x, p[1] - proj_y)


def douglas_peucker(pts: List[Tuple[float, float]], eps: float) -> List[Tuple[float, float]]:
    """Simplifica un contorno poligonal usando el algoritmo recursivo/iterativo DP."""
    if len(pts) <= 4:
        return pts
    # Implementación iterativa para evitar límites de recursión en polígonos grandes
    keep = [False] * len(pts)
    keep[0] = True
    keep[-1] = True
    stack: List[Tuple[int, int]] = [(0, len(pts) - 1)]
    while stack:
        start, end = stack.pop()
        if end - start <= 1:
            continue
        max_dist = -1.0
        index = start
        a = pts[start]
        b = pts[end]
        for i in range(start + 1, end):
            d = point_line_distance(pts[i], a, b)
            if d > max_dist:
                max_dist = d
                index = i
        if max_dist > eps:
            keep[index] = True
            stack.append((start, index))
            stack.append((index, end))
    return [pts[i] for i in range(len(pts)) if keep[i]]


def ring_area(ring: List[Tuple[float, float]]) -> float:
    """Área con signo (fórmula del cordón) en grados cuadrados."""
    if len(ring) < 3:
        return 0.0
    s = 0.0
    for i in range(len(ring) - 1):
        s += ring[i][0] * ring[i + 1][1] - ring[i + 1][0] * ring[i][1]
    return abs(s) * 0.5


def extract_rings(
    geometry: Dict[str, Any], eps: float, min_area: float, max_rings: int, precision: int = 2
) -> Tuple[List[List[float]], List[float], List[float]]:
    """Convierte Polygon/MultiPolygon GeoJSON a listas planas [lon, lat, ...] compactas."""
    gtype = geometry.get("type")
    raw_polys: List[Any] = []
    if gtype == "Polygon":
        raw_polys = [geometry["coordinates"]]
    elif gtype == "MultiPolygon":
        raw_polys = geometry["coordinates"]

    scored: List[Tuple[float, List[Tuple[float, float]]]] = []
    for poly in raw_polys:
        if not poly:
            continue
        outer = [(float(x), float(y)) for x, y in poly[0]]
        a = ring_area(outer)
        if a >= min_area or not scored:
            scored.append((a, outer))

    scored.sort(key=lambda item: item[0], reverse=True)
    selected = scored[:max_rings]

    out_rings: List[List[float]] = []
    min_x, min_y = 180.0, 90.0
    max_x, max_y = -180.0, -90.0
    cx_acc, cy_acc, total_w = 0.0, 0.0, 0.0

    for area, ring in selected:
        simp = douglas_peucker(ring, eps)
        if len(simp) < 3:
            simp = ring[:4] if len(ring) >= 4 else ring
        # Cierra el anillo si el último vértice no coincide con el primero
        if simp and simp[0] != simp[-1]:
            simp.append(simp[0])
        flat: List[float] = []
        rx_acc, ry_acc = 0.0, 0.0
        for x, y in simp:
            xr = round(x, precision)
            yr = round(y, precision)
            flat.append(xr)
            flat.append(yr)
            min_x = min(min_x, xr)
            max_x = max(max_x, xr)
            min_y = min(min_y, yr)
            max_y = max(max_y, yr)
            rx_acc += xr
            ry_acc += yr
        if simp:
            w = max(area, 0.001)
            cx_acc += (rx_acc / len(simp)) * w
            cy_acc += (ry_acc / len(simp)) * w
            total_w += w
        out_rings.append(flat)

    if total_w <= 0.0:
        bbox = [0.0, 0.0, 0.0, 0.0]
        centroid = [0.0, 0.0]
    else:
        bbox = [round(min_x, precision), round(min_y, precision), round(max_x, precision), round(max_y, precision)]
        centroid = [round(cx_acc / total_w, precision), round(cy_acc / total_w, precision)]
    return out_rings, bbox, centroid


# Datos realistas aproximados por estado/provincia de los 3 países jugables:
# (nombre_mostrar, id_canonico, poblacion_miles, diputados_o_reps, senadores, sesgo_econ[-1..1], sesgo_social[-1..1], urbanizacion[0..1])
MEX_META: Dict[str, Tuple[str, str, int, int, int, float, float, float]] = {
    "Aguascalientes": ("Aguascalientes", "MX-AGU", 1465, 3, 3, 0.35, -0.35, 0.84),
    "Baja California": ("Baja California", "MX-BCN", 3890, 9, 3, 0.25, 0.20, 0.92),
    "Baja California Sur": ("Baja California Sur", "MX-BCS", 845, 2, 3, 0.20, 0.15, 0.86),
    "Campeche": ("Campeche", "MX-CAM", 948, 2, 3, -0.20, -0.05, 0.74),
    "Chiapas": ("Chiapas", "MX-CHP", 5740, 13, 3, -0.55, -0.35, 0.49),
    "Chihuahua": ("Chihuahua", "MX-CHH", 3850, 9, 3, 0.40, -0.15, 0.87),
    "Coahuila": ("Coahuila", "MX-COA", 3260, 8, 3, 0.30, -0.10, 0.90),
    "Colima": ("Colima", "MX-COL", 755, 2, 3, 0.10, 0.10, 0.88),
    "Distrito Federal": ("Ciudad de México", "MX-CMX", 9280, 22, 3, -0.15, 0.72, 0.99),
    "Durango": ("Durango", "MX-DUR", 1875, 4, 3, 0.05, -0.20, 0.71),
    "Guanajuato": ("Guanajuato", "MX-GUA", 6290, 15, 3, 0.45, -0.62, 0.71),
    "Guerrero": ("Guerrero", "MX-GRO", 3580, 8, 3, -0.50, -0.20, 0.60),
    "Hidalgo": ("Hidalgo", "MX-HID", 3165, 7, 3, -0.30, -0.10, 0.56),
    "Jalisco": ("Jalisco", "MX-JAL", 8560, 20, 3, 0.38, -0.25, 0.88),
    "Michoacán": ("Michoacán", "MX-MIC", 4820, 11, 3, -0.28, -0.18, 0.70),
    "Morelos": ("Morelos", "MX-MOR", 2015, 5, 3, -0.22, 0.15, 0.84),
    "México": ("Estado de México", "MX-MEX", 17350, 40, 3, -0.18, 0.05, 0.87),
    "Nayarit": ("Nayarit", "MX-NAY", 1270, 3, 3, -0.12, -0.05, 0.70),
    "Nuevo León": ("Nuevo León", "MX-NLE", 5990, 14, 3, 0.68, -0.05, 0.95),
    "Oaxaca": ("Oaxaca", "MX-OAX", 4195, 10, 3, -0.58, -0.28, 0.49),
    "Puebla": ("Puebla", "MX-PUE", 6725, 16, 3, -0.15, -0.22, 0.73),
    "Querétaro": ("Querétaro", "MX-QUE", 2495, 6, 3, 0.48, -0.32, 0.75),
    "Quintana Roo": ("Quintana Roo", "MX-ROO", 1985, 4, 3, 0.15, 0.28, 0.89),
    "San Luis Potosí": ("San Luis Potosí", "MX-SLP", 2875, 7, 3, 0.12, -0.28, 0.65),
    "Sinaloa": ("Sinaloa", "MX-SIN", 3095, 7, 3, 0.08, -0.10, 0.75),
    "Sonora": ("Sonora", "MX-SON", 3035, 7, 3, 0.25, -0.02, 0.86),
    "Tabasco": ("Tabasco", "MX-TAB", 2465, 6, 3, -0.52, -0.18, 0.59),
    "Tamaulipas": ("Tamaulipas", "MX-TAM", 3590, 8, 3, 0.20, -0.08, 0.89),
    "Tlaxcala": ("Tlaxcala", "MX-TLA", 1375, 3, 3, -0.25, -0.12, 0.81),
    "Veracruz": ("Veracruz", "MX-VER", 8155, 19, 3, -0.35, -0.10, 0.62),
    "Yucatán": ("Yucatán", "MX-YUC", 2380, 6, 3, 0.22, -0.08, 0.84),
    "Zacatecas": ("Zacatecas", "MX-ZAC", 1645, 4, 3, -0.18, -0.35, 0.61),
}

ARG_META: Dict[str, Tuple[str, str, int, int, int, float, float, float]] = {
    "Buenos Aires": ("Buenos Aires", "AR-B", 17650, 70, 3, -0.15, 0.18, 0.96),
    "Ciudad de Buenos Aires": ("CABA", "AR-C", 3125, 25, 3, 0.35, 0.75, 1.00),
    "Catamarca": ("Catamarca", "AR-K", 435, 5, 3, -0.35, -0.35, 0.77),
    "Chaco": ("Chaco", "AR-H", 1155, 7, 3, -0.45, -0.30, 0.84),
    "Chubut": ("Chubut", "AR-U", 615, 5, 3, 0.10, 0.12, 0.91),
    "Corrientes": ("Corrientes", "AR-W", 1210, 7, 3, 0.12, -0.28, 0.82),
    "Córdoba": ("Córdoba", "AR-X", 3985, 18, 3, 0.48, -0.15, 0.89),
    "Entre Ríos": ("Entre Ríos", "AR-E", 1435, 9, 3, 0.12, -0.08, 0.85),
    "Formosa": ("Formosa", "AR-P", 615, 5, 3, -0.58, -0.42, 0.81),
    "Jujuy": ("Jujuy", "AR-Y", 815, 6, 3, -0.10, -0.32, 0.87),
    "La Pampa": ("La Pampa", "AR-L", 372, 5, 3, -0.05, 0.02, 0.83),
    "La Rioja": ("La Rioja", "AR-F", 392, 5, 3, -0.42, -0.32, 0.86),
    "Mendoza": ("Mendoza", "AR-M", 2045, 10, 3, 0.42, -0.22, 0.81),
    "Misiones": ("Misiones", "AR-N", 1305, 7, 3, -0.18, -0.25, 0.74),
    "Neuquén": ("Neuquén", "AR-Q", 725, 5, 3, 0.25, 0.16, 0.91),
    "Río Negro": ("Río Negro", "AR-R", 772, 5, 3, 0.05, 0.18, 0.87),
    "Salta": ("Salta", "AR-A", 1465, 7, 3, -0.15, -0.38, 0.87),
    "San Juan": ("San Juan", "AR-J", 830, 6, 3, -0.12, -0.28, 0.87),
    "San Luis": ("San Luis", "AR-D", 548, 5, 3, 0.15, -0.15, 0.89),
    "Santa Cruz": ("Santa Cruz", "AR-Z", 342, 5, 3, -0.28, 0.08, 0.96),
    "Santa Fe": ("Santa Fe", "AR-S", 3585, 19, 3, 0.28, 0.05, 0.90),
    "Santiago del Estero": ("Santiago del Estero", "AR-G", 1075, 7, 3, -0.52, -0.38, 0.69),
    "Tierra del Fuego": ("Tierra del Fuego", "AR-V", 192, 5, 3, -0.18, 0.20, 0.97),
    "Tucumán": ("Tucumán", "AR-T", 1745, 9, 3, -0.25, -0.32, 0.81),
}

COL_META: Dict[str, Tuple[str, str, int, int, int, float, float, float]] = {
    "Amazonas": ("Amazonas", "CO-AMA", 85, 2, 0, -0.22, -0.10, 0.48),
    "Antioquia": ("Antioquia", "CO-ANT", 6880, 17, 0, 0.45, -0.35, 0.78),
    "Arauca": ("Arauca", "CO-ARA", 312, 2, 0, -0.25, -0.18, 0.65),
    "Atlántico": ("Atlántico", "CO-ATL", 2820, 7, 0, 0.18, -0.05, 0.95),
    "Bogota": ("Bogotá D.C.", "CO-DC", 7960, 18, 0, -0.12, 0.62, 0.99),
    "Bolívar": ("Bolívar", "CO-BOL", 2255, 6, 0, -0.18, -0.15, 0.76),
    "Boyacá": ("Boyacá", "CO-BOY", 1295, 6, 0, -0.05, -0.28, 0.59),
    "Caldas": ("Caldas", "CO-CAL", 1045, 5, 0, 0.22, -0.25, 0.74),
    "Caquetá": ("Caquetá", "CO-CAQ", 425, 2, 0, -0.32, -0.22, 0.64),
    "Casanare": ("Casanare", "CO-CAS", 465, 2, 0, 0.30, -0.32, 0.71),
    "Cauca": ("Cauca", "CO-CAU", 1555, 4, 0, -0.45, 0.08, 0.38),
    "Cesar": ("Cesar", "CO-CES", 1380, 4, 0, 0.02, -0.22, 0.75),
    "Chocó": ("Chocó", "CO-CHO", 595, 2, 0, -0.58, -0.08, 0.49),
    "Cundinamarca": ("Cundinamarca", "CO-CUN", 3420, 7, 0, 0.05, -0.12, 0.73),
    "Córdoba": ("Córdoba", "CO-COR", 1895, 5, 0, -0.20, -0.28, 0.54),
    "Guainía": ("Guainía", "CO-GUA", 56, 2, 0, -0.25, -0.05, 0.42),
    "Guaviare": ("Guaviare", "CO-GUV", 96, 2, 0, -0.28, -0.12, 0.56),
    "Huila": ("Huila", "CO-HUI", 1175, 4, 0, 0.12, -0.30, 0.62),
    "La Guajira": ("La Guajira", "CO-LAG", 1040, 2, 0, -0.42, -0.22, 0.49),
    "Magdalena": ("Magdalena", "CO-MAG", 1495, 5, 0, -0.22, -0.12, 0.71),
    "Meta": ("Meta", "CO-MET", 1135, 3, 0, 0.28, -0.28, 0.77),
    "Nariño": ("Nariño", "CO-NAR", 1715, 5, 0, -0.40, -0.05, 0.46),
    "Norte de Santander": ("Norte de Santander", "CO-NSA", 1685, 5, 0, 0.15, -0.35, 0.78),
    "Putumayo": ("Putumayo", "CO-PUT", 385, 2, 0, -0.42, -0.10, 0.52),
    "Quindío": ("Quindío", "CO-QUI", 572, 3, 0, 0.18, -0.15, 0.88),
    "Risaralda": ("Risaralda", "CO-RIS", 982, 4, 0, 0.16, -0.08, 0.80),
    "San Andrés y Providencia": ("San Andrés", "CO-SAP", 64, 2, 0, 0.05, 0.05, 0.72),
    "Santander": ("Santander", "CO-SAN", 2355, 7, 0, 0.20, -0.26, 0.77),
    "Sucre": ("Sucre", "CO-SUC", 995, 3, 0, -0.28, -0.24, 0.64),
    "Tolima": ("Tolima", "CO-TOL", 1375, 6, 0, 0.08, -0.25, 0.69),
    "Valle del Cauca": ("Valle del Cauca", "CO-VAC", 4640, 13, 0, -0.05, 0.18, 0.86),
    "Vaupés": ("Vaupés", "CO-VAU", 48, 2, 0, -0.30, -0.08, 0.36),
    "Vichada": ("Vichada", "CO-VID", 122, 2, 0, -0.10, -0.20, 0.42),
}

# Traducción breve para países principales en español
SPANISH_COUNTRY_NAMES: Dict[str, str] = {
    "MEX": "México",
    "ARG": "Argentina",
    "COL": "Colombia",
    "BRA": "Brasil",
    "CHL": "Chile",
    "PER": "Perú",
    "URY": "Uruguay",
    "ECU": "Ecuador",
    "BOL": "Bolivia",
    "PRY": "Paraguay",
    "VEN": "Venezuela",
    "USA": "Estados Unidos",
    "CAN": "Canadá",
    "ESP": "España",
    "FRA": "Francia",
    "DEU": "Alemania",
    "GBR": "Reino Unido",
    "ITA": "Italia",
    "PRT": "Portugal",
    "CHN": "China",
    "JPN": "Japón",
    "IND": "India",
    "RUS": "Rusia",
    "AUS": "Australia",
    "ZAF": "Sudáfrica",
    "CUB": "Cuba",
    "DOM": "República Dominicana",
    "GTM": "Guatemala",
    "HND": "Honduras",
    "SLV": "El Salvador",
    "NIC": "Nicaragua",
    "CRI": "Costa Rica",
    "PAN": "Panamá",
}

PLAYABLE_SPECS: Dict[str, Dict[str, Any]] = {
    "MEX": {
        "name": "México",
        "official_name": "República Federal Mexicana",
        "capital": "Ciudad de México",
        "currency": "MXN",
        "lower_house_name": "Cámara de Diputados",
        "lower_house_seats": 500,
        "upper_house_name": "Senado de la República",
        "upper_house_seats": 128,
        "presidential_term_years": 6,
        "electoral_system": "mixto_proporcional",
        "runoff_required": False,
        "supermajority_ratio": 0.6667,
        "meta": MEX_META,
        "eps": 0.05,
    },
    "ARG": {
        "name": "Argentina",
        "official_name": "República Federal Argentina",
        "capital": "Ciudad Autónoma de Buenos Aires",
        "currency": "ARS",
        "lower_house_name": "Cámara de Diputados",
        "lower_house_seats": 257,
        "upper_house_name": "Senado de la Nación",
        "upper_house_seats": 72,
        "presidential_term_years": 4,
        "electoral_system": "dhondt_provincial",
        "runoff_required": True,
        "supermajority_ratio": 0.6667,
        "meta": ARG_META,
        "eps": 0.06,
    },
    "COL": {
        "name": "Colombia",
        "official_name": "República de Colombia",
        "capital": "Bogotá D.C.",
        "currency": "COP",
        "lower_house_name": "Cámara de Representantes",
        "lower_house_seats": 188,
        "upper_house_name": "Senado de la República",
        "upper_house_seats": 108,
        "presidential_term_years": 4,
        "electoral_system": "dhondt_nacional_y_departamental",
        "runoff_required": True,
        "supermajority_ratio": 0.6667,
        "meta": COL_META,
        "eps": 0.045,
    },
}


def build_world_countries() -> List[Dict[str, Any]]:
    data = json.load(open(RAW_COUNTRIES, "r", encoding="utf-8"))
    americas_high_detail = {
        "USA", "CAN", "GTM", "BLZ", "HND", "SLV", "NIC", "CRI", "PAN",
        "CUB", "DOM", "HTI", "JAM", "TTO", "VEN", "GUY", "SUR", "BRA",
        "PER", "ECU", "BOL", "PRY", "CHL", "URY",
    }
    countries: List[Dict[str, Any]] = []
    for feat in data["features"]:
        props = feat.get("properties", {})
        iso3 = props.get("ADM0_A3") or props.get("ISO_A3") or ""
        if iso3 == "-99":
            iso3 = props.get("SOV_A3") or props.get("GU_A3") or "UNK"
        raw_name = props.get("NAME_ES") or props.get("NAME") or iso3
        name = SPANISH_COUNTRY_NAMES.get(iso3, raw_name)
        continent = props.get("CONTINENT") or "Other"
        pop = int(props.get("POP_EST") or 0)
        gdp_md = float(props.get("GDP_MD") or 0.0)
        geom = feat.get("geometry")
        if not geom:
            continue
        # Mayor fidelidad en América para coincidir al milímetro con los estados 10m de MEX/ARG/COL.
        if iso3 in americas_high_detail:
            rings, bbox, centroid = extract_rings(geom, eps=0.055, min_area=0.05, max_rings=10, precision=3)
        else:
            rings, bbox, centroid = extract_rings(geom, eps=0.18, min_area=0.22, max_rings=7, precision=2)
        countries.append(
            {
                "id": iso3,
                "name": name,
                "continent": continent,
                "playable": iso3 in PLAYABLE_SPECS,
                "pop": pop,
                "gdp_md": round(gdp_md, 1),
                "bbox": bbox,
                "center": centroid,
                "rings": rings,
            }
        )
    countries.sort(key=lambda c: c["id"])
    return countries


def build_states() -> Tuple[Dict[str, List[Dict[str, Any]]], Dict[str, List[Dict[str, Any]]]]:
    data = json.load(open(RAW_STATES, "r", encoding="utf-8"))
    playable_states: Dict[str, List[Dict[str, Any]]] = {k: [] for k in PLAYABLE_SPECS}
    world_states_lite: Dict[str, List[Dict[str, Any]]] = {}

    for feat in data["features"]:
        props = feat.get("properties", {})
        adm0 = props.get("adm0_a3") or ""
        raw_name = (props.get("name") or "").strip()
        iso2 = (props.get("iso_3166_2") or "").strip()
        geom = feat.get("geometry")
        if not geom or not raw_name or iso2.endswith("~"):
            continue

        if adm0 in PLAYABLE_SPECS:
            spec = PLAYABLE_SPECS[adm0]
            meta = spec["meta"].get(raw_name)
            if not meta:
                continue
            disp_name, canon_id, pop_k, lower_seats, upper_seats, econ_bias, soc_bias, urban = meta
            rings, bbox, centroid = extract_rings(
                geom, eps=spec["eps"], min_area=0.005, max_rings=4, precision=3
            )
            playable_states[adm0].append(
                {
                    "id": canon_id,
                    "name": disp_name,
                    "pop_k": pop_k,
                    "registered_voters_k": int(pop_k * 0.72),
                    "lower_seats": lower_seats,
                    "upper_seats": upper_seats,
                    "econ_bias": econ_bias,
                    "social_bias": soc_bias,
                    "urbanization": urban,
                    "bbox": bbox,
                    "center": centroid,
                    "rings": rings,
                }
            )
        else:
            # Estado/provincia ligera para el mapa político mundial
            # Excluye micro-divisiones diminutas fuera de América para mantener
            # fluidez óptima en dispositivos móviles (32/64 bits).
            rings, bbox, centroid = extract_rings(
                geom, eps=0.45, min_area=0.25, max_rings=1, precision=1
            )
            bw = bbox[2] - bbox[0]
            bh = bbox[3] - bbox[1]
            is_americas = adm0 in {
                "BRA", "CHL", "PER", "URY", "ECU", "BOL", "PRY", "VEN",
                "USA", "CAN", "GTM", "HND", "NIC", "CRI", "PAN", "CUB",
            }
            if not is_americas and (bw * bh) < 1.8:
                continue
            world_states_lite.setdefault(adm0, []).append(
                {
                    "id": iso2 or f"{adm0}-{raw_name[:4].upper()}",
                    "name": raw_name,
                    "center": centroid,
                    "rings": rings,
                }
            )

    for code in playable_states:
        playable_states[code].sort(key=lambda s: s["name"])

    return playable_states, world_states_lite


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    PLAYABLE_DIR.mkdir(parents=True, exist_ok=True)

    countries = build_world_countries()
    countries_path = OUT_DIR / "world_countries.json"
    with open(countries_path, "w", encoding="utf-8") as f:
        json.dump({"version": 1, "countries": countries}, f, ensure_ascii=False, separators=(",", ":"))

    playable_states, world_states_lite = build_states()

    lite_path = OUT_DIR / "world_states_lite.json"
    with open(lite_path, "w", encoding="utf-8") as f:
        json.dump({"version": 1, "states_by_country": world_states_lite}, f, ensure_ascii=False, separators=(",", ":"))

    for code, spec in PLAYABLE_SPECS.items():
        states = playable_states[code]
        payload = {
            "id": code,
            "name": spec["name"],
            "official_name": spec["official_name"],
            "capital": spec["capital"],
            "currency": spec["currency"],
            "lower_house_name": spec["lower_house_name"],
            "lower_house_seats": spec["lower_house_seats"],
            "upper_house_name": spec["upper_house_name"],
            "upper_house_seats": spec["upper_house_seats"],
            "presidential_term_years": spec["presidential_term_years"],
            "electoral_system": spec["electoral_system"],
            "runoff_required": spec["runoff_required"],
            "supermajority_ratio": spec["supermajority_ratio"],
            "states": states,
        }
        out_path = PLAYABLE_DIR / f"{code}.json"
        with open(out_path, "w", encoding="utf-8") as f:
            json.dump(payload, f, ensure_ascii=False, separators=(",", ":"))
        print(f"Playable {code}: {len(states)} states -> {out_path.stat().st_size / 1024:.1f} KB")

    total_lite = sum(len(v) for v in world_states_lite.values())
    print(f"World countries: {len(countries)} -> {countries_path.stat().st_size / 1024:.1f} KB")
    print(f"World states lite: {total_lite} across {len(world_states_lite)} countries -> {lite_path.stat().st_size / 1024:.1f} KB")


if __name__ == "__main__":
    main()
