#!/usr/bin/env python3
"""Convierte binarios SPIR-V (.spv) compilados por glslc en una cabecera C++ (`generated_spv.h`).

Propósito y lógica:
- Incrusta los shaders Vulkan 1.1 (`map_glb` y `rml_ui`) directamente como arreglos `uint8_t`
  alineados a 4 bytes dentro de `libpulso_native_ui.so`, evitando fallos de lectura en runtime
  en dispositivos Android de 32 y 64 bits.
"""

from __future__ import annotations

import pathlib
import sys


def format_array(symbol: str, data: bytes) -> str:
    if len(data) % 4 != 0:
        raise ValueError(f"El shader SPIR-V para {symbol} no es múltiplo de 4 bytes ({len(data)}).")
    lines = [f"alignas(4) static constexpr uint8_t {symbol}[] = {{"]
    for i in range(0, len(data), 16):
        chunk = ", ".join(f"0x{b:02x}" for b in data[i : i + 16])
        lines.append(f"    {chunk},")
    lines.append("};")
    lines.append(f"static constexpr size_t {symbol}Size = sizeof({symbol});")
    return "\n".join(lines)


def main(argv: list[str]) -> int:
    if len(argv) < 4 or (len(argv) - 2) % 2 != 0:
        print(
            "Uso: compile_shaders_header.py <salida_header.h> <Simbolo1> <ruta1.spv> [<Simbolo2> <ruta2.spv> ...]",
            file=sys.stderr,
        )
        return 2

    out_path = pathlib.Path(argv[1])
    out_path.parent.mkdir(parents=True, exist_ok=True)

    parts = [
        "#ifndef GENERATED_SPV_H",
        "#define GENERATED_SPV_H",
        "",
        "/* Archivo autogenerado por tools/compile_shaders_header.py desde GLSL 450 vía NDK glslc. */",
        "#include <cstddef>",
        "#include <cstdint>",
        "",
    ]

    for i in range(2, len(argv), 2):
        symbol = argv[i]
        spv_path = pathlib.Path(argv[i + 1])
        data = spv_path.read_bytes()
        if len(data) < 20:
            raise ValueError(f"SPIR-V demasiado pequeño o inválido: {spv_path} ({len(data)} bytes)")
        parts.append(format_array(symbol, data))
        parts.append("")

    parts.append("#endif // GENERATED_SPV_H")
    parts.append("")
    out_path.write_text("\n".join(parts), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
