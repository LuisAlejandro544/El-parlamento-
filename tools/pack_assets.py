"""
Empaquetador de assets comprimidos con Zstandard (.tar.zst y .glb.zst) para el APK.

Propósito y lógica del archivo:
- Mantiene los archivos fuente `.txt` y `.json` sueltos y legibles en `assets/data/`
  para poder editarlos cómodamente desde el teléfono.
- Al compilar el APK (en GitHub Actions o manualmente), genera 3 paquetes estándar
  compatibles con exploradores como ZArchiver, MT Manager y 7-Zip dentro de `assets/packs/`:
    1) `data.tar.zst`: todos los `.txt` y `.json` bajo `assets/data/` (con JSON minificado).
    2) `world_political_map.glb.zst`: el mapa mundial 3D pesado comprimido por separado
       para no tener que descomprimirlo al leer un diálogo o JSON.
    3) `parliament_models.tar.zst`: los `.glb` ligeros del parlamento juntos.
- Usa compresión Zstandard de un solo frame (con tamaño de contenido en cabecera)
  para máxima compatibilidad con `ruzstd` (Rust puro, 32 y 64 bits).

Uso:
    python3 tools/pack_assets.py
    python3 tools/pack_assets.py --level 12 --verify
"""

from __future__ import annotations

import argparse
import io
import json
import sys
import tarfile
from pathlib import Path
from typing import Iterable, Tuple

ROOT = Path(__file__).resolve().parent.parent
ASSETS_DIR = ROOT / "assets"
DATA_DIR = ASSETS_DIR / "data"
PACKS_DIR = ASSETS_DIR / "packs"
MAP_GLB = DATA_DIR / "map" / "world_political_map.glb"
PARLIAMENT_DIR = DATA_DIR / "parliament"


def _load_zstd_backend():
    """Usa `compression.zstd` (Python 3.14+) o el paquete `zstandard`."""
    try:
        from compression import zstd as std_zstd  # type: ignore

        def compress(data: bytes, level: int) -> bytes:
            return std_zstd.compress(data, level=level)

        def decompress(data: bytes) -> bytes:
            return std_zstd.decompress(data)

        return compress, decompress, "compression.zstd"
    except ImportError:
        pass

    try:
        import zstandard as zstd  # type: ignore

        def compress(data: bytes, level: int) -> bytes:
            cctx = zstd.ZstdCompressor(level=level, write_content_size=True)
            return cctx.compress(data)

        def decompress(data: bytes) -> bytes:
            dctx = zstd.ZstdDecompressor()
            return dctx.decompress(data)

        return compress, decompress, "zstandard"
    except ImportError as exc:
        raise RuntimeError(
            "Se requiere Python 3.14+ (compression.zstd) o instalar 'zstandard' (pip install zstandard)."
        ) from exc


def _minify_json_bytes(path: Path) -> bytes:
    raw = path.read_bytes()
    try:
        parsed = json.loads(raw.decode("utf-8"))
        return json.dumps(parsed, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    except Exception:
        return raw


def _build_tar_bytes(items: Iterable[Tuple[str, bytes]]) -> bytes:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.USTAR_FORMAT) as tf:
        for arcname, payload in sorted(items, key=lambda pair: pair[0]):
            info = tarfile.TarInfo(name=arcname)
            info.size = len(payload)
            info.mode = 0o644
            info.uid = 0
            info.gid = 0
            info.uname = ""
            info.gname = ""
            info.mtime = 0
            tf.addfile(info, io.BytesIO(payload))
    return buf.getvalue()


def _report_pack(name: str, raw_size: int, packed_size: int, count: int) -> None:
    ratio = (packed_size / raw_size * 100.0) if raw_size > 0 else 0.0
    print(
        f"OK {name}: {count} archivo(s) | "
        f"{raw_size / 1024:.1f} KB -> {packed_size / 1024:.1f} KB ({ratio:.1f}%)"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description="Empaqueta assets/data en .tar.zst y .glb.zst")
    parser.add_argument("--level", type=int, default=12, help="Nivel Zstandard (1-22, default 12)")
    parser.add_argument("--verify", action="store_true", help="Verifica descompresión tras empaquetar")
    args = parser.parse_args()

    compress, decompress, backend = _load_zstd_backend()
    print(f"Empaquetando assets con Zstandard ({backend}, nivel={args.level})...")
    PACKS_DIR.mkdir(parents=True, exist_ok=True)

    # 1. data.tar.zst (.txt y .json bajo assets/data/)
    data_items = []
    raw_total = 0
    if DATA_DIR.exists():
        for path in sorted(DATA_DIR.rglob("*")):
            if not path.is_file():
                continue
            ext = path.suffix.lower()
            if ext not in (".txt", ".json"):
                continue
            rel = path.relative_to(ASSETS_DIR).as_posix()
            raw_bytes = path.read_bytes()
            raw_total += len(raw_bytes)
            payload = _minify_json_bytes(path) if ext == ".json" else raw_bytes
            data_items.append((rel, payload))

    data_out = PACKS_DIR / "data.tar.zst"
    if data_items:
        tar_bytes = _build_tar_bytes(data_items)
        packed = compress(tar_bytes, args.level)
        data_out.write_bytes(packed)
        if args.verify:
            check = decompress(packed)
            with tarfile.open(fileobj=io.BytesIO(check), mode="r:") as tf:
                names = [m.name for m in tf.getmembers() if m.isfile()]
            assert len(names) == len(data_items), "Cantidad de entradas inválida en data.tar.zst"
        _report_pack("assets/packs/data.tar.zst", raw_total, len(packed), len(data_items))
    else:
        data_out.unlink(missing_ok=True)
        print("AVISO: No se encontraron archivos .txt/.json en assets/data/.")

    # 2. world_political_map.glb.zst
    map_out = PACKS_DIR / "world_political_map.glb.zst"
    if MAP_GLB.is_file():
        raw_map = MAP_GLB.read_bytes()
        packed_map = compress(raw_map, args.level)
        map_out.write_bytes(packed_map)
        if args.verify:
            assert decompress(packed_map) == raw_map, "Verificación falló para world_political_map.glb.zst"
        _report_pack("assets/packs/world_political_map.glb.zst", len(raw_map), len(packed_map), 1)
    else:
        map_out.unlink(missing_ok=True)
        print("AVISO: No se encontró assets/data/map/world_political_map.glb (omitido).")

    # 3. parliament_models.tar.zst
    parl_items = []
    parl_raw_total = 0
    if PARLIAMENT_DIR.exists():
        for path in sorted(PARLIAMENT_DIR.glob("*.glb")):
            if not path.is_file():
                continue
            rel = path.relative_to(ASSETS_DIR).as_posix()
            raw_bytes = path.read_bytes()
            parl_raw_total += len(raw_bytes)
            parl_items.append((rel, raw_bytes))

    parl_out = PACKS_DIR / "parliament_models.tar.zst"
    if parl_items:
        tar_bytes = _build_tar_bytes(parl_items)
        packed = compress(tar_bytes, args.level)
        parl_out.write_bytes(packed)
        if args.verify:
            check = decompress(packed)
            with tarfile.open(fileobj=io.BytesIO(check), mode="r:") as tf:
                names = [m.name for m in tf.getmembers() if m.isfile()]
            assert len(names) == len(parl_items), "Cantidad de entradas inválida en parliament_models.tar.zst"
        _report_pack("assets/packs/parliament_models.tar.zst", parl_raw_total, len(packed), len(parl_items))
    else:
        parl_out.unlink(missing_ok=True)
        print("AVISO: No se encontraron archivos .glb en assets/data/parliament/ (omitido).")


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"ERROR empaquetando assets: {exc}", file=sys.stderr)
        sys.exit(1)
