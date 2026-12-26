#version 450

// Fragment shader sin textura (paneles, botones y bordes) para RmlUi 6.2 Vulkan 1.1.

layout(location = 0) in vec4 v_col;
layout(location = 1) in vec2 v_uv;

layout(location = 0) out vec4 out_col;

void main() {
    out_col = v_col;
}
