# Librería modular de partes SVG de referencia

Esta carpeta contiene piezas SVG individuales (cabello, rostro, traje, gafas)
que sirven como guía visual y referencia de diseño. En tiempo de ejecución, el
módulo Rust `rust_core/src/svg_portrait.rs` genera proceduralmente tres tipos de
gráficos vectoriales SVG:

1. **`build_portrait_svg`**: retrato de busto detallado (tonos de piel, formas
   faciales, peinados, barba/bigote, gafas, trajes y corbatas/distintivos) para
   tarjetas de perfil y creación del Secretario General.
2. **`build_mini_person_svg`**: icono compacto y plano de busto de persona para
   listas de miembros del partido, barra inferior, negociación de coaliciones y
   filas reducidas.
3. **`build_party_logo_svg`**: logotipo de silueta de grupo de 3 personas
   teñido dinámicamente con el color hexadecimal de cada partido para tarjetas
   de partido, barra superior, coaliciones y barras de votación parlamentaria
   (**A favor / Abstención / En contra**).

En la arquitectura nativa actual, `RmlRenderGLES3` y `RmlRenderVK11` rasterizan
cada recurso `svg://` en memoria mediante **LunaSVG 3.2.1** dentro de
**RmlUi 6.2**, funcionando igual en **OpenGL ES 3.0** y **Vulkan 1.1**.

> Nota: cada personaje comparte apariencia determinista desde
> `rust_core/src/character_appearance.rs`: el retrato SVG enriquecido
> (LunaSVG 3.2.1, usado p. ej. en `candidates_screen.rml`) se sincroniza 1:1
> con su muñeco **3D low-poly** sentado en la sala 3D del Parlamento
> (`parliament_screen.rml`, piezas generadas por `tools/build_deputy_glb.py` y
> ensambladas en `rust_core/src/chamber_common.rs`).
