# Librería modular de partes SVG de referencia

Esta carpeta contiene piezas SVG individuales (cabello, rostro, traje, gafas)
que sirven como guía visual y referencia de diseño. En tiempo de ejecución, el
módulo Rust `rust_core/src/svg_portrait.rs` ensambla proceduralmente retratos
SVG completos combinando tonos de piel, formas faciales, peinados, barba/bigote,
gafas, trajes y corbatas/distintivos del partido a partir de la semilla única de
cada persona.

Godot 4.8 rasteriza cada SVG en memoria con `Image.load_svg_from_string()` y lo
cachea como `ImageTexture`, funcionando igual en **OpenGL ES 3.0** y **Vulkan 1.1**.
