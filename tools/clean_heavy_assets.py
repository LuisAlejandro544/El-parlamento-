"""
Script de limpieza de archivos pesados (.glb, .json de países/estados y cachés GeoJSON).

Propósito y lógica del archivo:
- Mantiene el repositorio ultraligero para descargarlo y editarlo cómodamente desde
  el teléfono sin esperar descargas grandes.
- Elimina únicamente archivos regenerables por `python3 tools/generate_map_assets.py`.
- El flujo de GitHub Actions vuelve a generar todos estos archivos desde cero antes
  de exportar el APK si no están presentes en el repositorio.

Uso:
    python3 tools/clean_heavy_assets.py
    python3 tools/clean_heavy_assets.py --dry-run
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path
from typing import List

ROOT = Path(__file__).resolve().parent.parent
MAP_DIR = ROOT / "assets" / "data" / "map"
PARLIAMENT_DIR = ROOT / "assets" / "data" / "parliament"
PACKS_DIR = ROOT / "assets" / "packs"
PLAYABLE_DIR = MAP_DIR / "playable"
RAW_DIR = ROOT / "tools" / "raw_geo"


def collect_targets() -> List[Path]:
    targets: List[Path] = []
    if MAP_DIR.exists():
        targets.extend(sorted(MAP_DIR.glob("*.glb")))
        targets.extend(sorted(MAP_DIR.glob("*.gltf")))
        targets.extend(sorted(MAP_DIR.glob("*.bin")))
        targets.extend(sorted(MAP_DIR.glob("world_*.json")))
        targets.extend(sorted(MAP_DIR.glob("glb_manifest.json")))
    if PARLIAMENT_DIR.exists():
        targets.extend(sorted(PARLIAMENT_DIR.glob("*.glb")))
        targets.extend(sorted(PARLIAMENT_DIR.glob("*.json")))
    if PLAYABLE_DIR.exists():
        targets.extend(sorted(PLAYABLE_DIR.glob("*.json")))
    if PACKS_DIR.exists():
        targets.extend(sorted(PACKS_DIR.glob("*.zst")))
    if RAW_DIR.exists():
        targets.append(RAW_DIR)
    return targets


def path_size(p: Path) -> int:
    if p.is_file():
        return p.stat().st_size
    if p.is_dir():
        return sum(f.stat().st_size for f in p.rglob("*") if f.is_file())
    return 0


def main() -> None:
    dry_run = "--dry-run" in sys.argv
    targets = collect_targets()
    if not targets:
        print("Nada pesado que limpiar. El repositorio ya está ligero.")
        return

    freed = 0
    for t in targets:
        sz = path_size(t)
        freed += sz
        rel = t.relative_to(ROOT)
        if dry_run:
            print(f"[DRY-RUN] Eliminaría: {rel} ({sz / 1024:.1f} KB)")
        else:
            if t.is_dir():
                shutil.rmtree(t, ignore_errors=True)
            else:
                t.unlink(missing_ok=True)
            print(f"Eliminado: {rel} ({sz / 1024:.1f} KB)")

    action = "Se liberarían" if dry_run else "Total liberado"
    print(f"\n{action}: {freed / 1024:.1f} KB ({freed / (1024 * 1024):.2f} MB)")


if __name__ == "__main__":
    main()
