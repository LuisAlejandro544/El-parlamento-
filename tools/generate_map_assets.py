"""
Script maestro para generar TODOS los archivos pesados del mapa desde cero.

Propósito y lógica del archivo:
- Diseñado para ejecutarse en GitHub Actions al compilar el APK (o manualmente si
  se desea probar en local) sin necesidad de subir archivos pesados `.glb` ni `.json`
  al repositorio.
- Pasos automáticos:
  1) Descarga los GeoJSON de dominio público (Natural Earth) si no existen en `tools/raw_geo/`.
  2) Ejecuta `tools/build_world_map.py` para producir los `.json` compactos de países y estados.
  3) Ejecuta `tools/build_world_glb.py` para construir `assets/data/map/world_political_map.glb`
     con una malla 3D independiente por cada país y estado/provincia.
  4) Limpia la carpeta temporal `tools/raw_geo/`.

Uso:
    python3 tools/generate_map_assets.py
    python3 tools/generate_map_assets.py --skip-if-present
    python3 tools/generate_map_assets.py --no-world-states
"""

from __future__ import annotations

import subprocess
import shutil
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RAW_DIR = ROOT / "tools" / "raw_geo"
RAW_COUNTRIES = RAW_DIR / "ne_10m_admin_0_countries.geojson"
RAW_STATES = RAW_DIR / "ne_10m_admin_1_states_provinces.geojson"
OUT_GLB = ROOT / "assets" / "data" / "map" / "world_political_map.glb"
PLAYABLE_MEX = ROOT / "assets" / "data" / "map" / "playable" / "MEX.json"
PLAYABLE_ARG = ROOT / "assets" / "data" / "map" / "playable" / "ARG.json"
PLAYABLE_COL = ROOT / "assets" / "data" / "map" / "playable" / "COL.json"

URL_COUNTRIES = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_admin_0_countries.geojson"
URL_STATES = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/master/geojson/ne_10m_admin_1_states_provinces.geojson"
RETRYABLE_HTTP_CODES = {429, 500, 502, 503, 504}


def download_if_missing(url: str, dest: Path, max_attempts: int = 5) -> None:
    if dest.is_file() and dest.stat().st_size > 1000:
        print(f"Usando caché local: {dest.name}")
        return
    print(f"Descargando {dest.name} desde Natural Earth (dominio público)...")
    dest.parent.mkdir(parents=True, exist_ok=True)
    last_err: Exception | None = None
    for attempt in range(1, max_attempts + 1):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "PulsoCivicoMapBuilder/1.0"})
            with urllib.request.urlopen(req, timeout=60) as resp:
                dest.write_bytes(resp.read())
            print(f"  OK ({dest.stat().st_size / 1024:.1f} KB)")
            return
        except urllib.error.HTTPError as exc:
            last_err = exc
            if exc.code not in RETRYABLE_HTTP_CODES or attempt == max_attempts:
                raise
            wait_s = 2 ** attempt
            print(f"  Aviso HTTP {exc.code} (intento {attempt}/{max_attempts}), reintentando en {wait_s}s...")
            time.sleep(wait_s)
        except (urllib.error.URLError, TimeoutError, OSError) as exc:
            last_err = exc
            if attempt == max_attempts:
                raise
            wait_s = 2 ** attempt
            print(f"  Aviso de red: {exc} (intento {attempt}/{max_attempts}), reintentando en {wait_s}s...")
            time.sleep(wait_s)
    if last_err is not None:
        raise last_err


def assets_already_present() -> bool:
    return (
        OUT_GLB.is_file()
        and PLAYABLE_MEX.is_file()
        and PLAYABLE_ARG.is_file()
        and PLAYABLE_COL.is_file()
    )


def main() -> None:
    args = sys.argv[1:]
    skip_if_present = "--skip-if-present" in args
    no_world_states = "--no-world-states" in args
    keep_raw = "--keep-raw" in args

    if skip_if_present and assets_already_present():
        print("Los archivos .glb y .json de países ya existen; omitiendo generación.")
        return

    RAW_DIR.mkdir(parents=True, exist_ok=True)
    download_if_missing(URL_COUNTRIES, RAW_COUNTRIES)
    download_if_missing(URL_STATES, RAW_STATES)

    print("\n[1/2] Generando JSONs compactos de países y estados...")
    subprocess.check_call([sys.executable, str(ROOT / "tools" / "build_world_map.py")], cwd=str(ROOT))

    print("\n[2/2] Generando modelo 3D world_political_map.glb (una malla por país/estado)...")
    glb_cmd = [sys.executable, str(ROOT / "tools" / "build_world_glb.py")]
    if no_world_states:
        glb_cmd.append("--no-world-states")
    subprocess.check_call(glb_cmd, cwd=str(ROOT))

    if not keep_raw and RAW_DIR.exists():
        shutil.rmtree(RAW_DIR, ignore_errors=True)
        print("\nCarpeta temporal tools/raw_geo eliminada.")

    print("\nGeneración completa. Los assets pesados están listos en assets/data/map/.")


if __name__ == "__main__":
    main()
