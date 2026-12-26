"""
Orquestador de generación de salas parlamentarias 3D (.glb) para Pulso Cívico.

Propósito y lógica del archivo:
- Diseñado para ejecutarse en GitHub Actions (junto con `generate_map_assets.py`)
  y mantener el repositorio ligero sin subir binarios `.glb` a git.
- Invoca `tools/build_parliament_glb.py` cuando falta alguno de los 4 archivos `.glb`
  (`semicircle`, `benches`, `tiered_rows`, `council`) o `chamber_layouts.json`.

Uso:
    python3 tools/generate_parliament_assets.py
    python3 tools/generate_parliament_assets.py --skip-if-present
"""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "assets" / "data" / "parliament"
REQUIRED_FILES = [
    OUT_DIR / "parliament_semicircle.glb",
    OUT_DIR / "parliament_benches.glb",
    OUT_DIR / "parliament_tiered_rows.glb",
    OUT_DIR / "parliament_council.glb",
    OUT_DIR / "chamber_layouts.json",
    OUT_DIR / "deputy_parts.glb",
    OUT_DIR / "deputy_parts.json",
]


def assets_already_present() -> bool:
    return all(p.is_file() and p.stat().st_size > 100 for p in REQUIRED_FILES)


def main() -> None:
    skip_if_present = "--skip-if-present" in sys.argv[1:]
    if skip_if_present and assets_already_present():
        print("Los modelos 3D del parlamento y diputados (.glb) ya existen; omitiendo generación.")
        return

    print("Generando salas parlamentarias 3D (.glb) con numpy + trimesh...")
    subprocess.check_call(
        [sys.executable, str(ROOT / "tools" / "build_parliament_glb.py")],
        cwd=str(ROOT),
    )
    print("Generando piezas 3D low-poly de diputados (.glb) con numpy + trimesh...")
    subprocess.check_call(
        [sys.executable, str(ROOT / "tools" / "build_deputy_glb.py")],
        cwd=str(ROOT),
    )
    print("Generación de parlamento 3D y diputados completa en assets/data/parliament/.")


if __name__ == "__main__":
    main()
