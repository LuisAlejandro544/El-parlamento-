#version 450

// Fragment shader con textura (fuentes FreeType y SVGs rasterizados con LunaSVG) para RmlUi 6.2 Vulkan 1.1.

layout(set = 0, binding = 0) uniform sampler2D u_tex;

layout(location = 0) in vec4 v_col;
layout(location = 1) in vec2 v_uv;

layout(location = 0) out vec4 out_col;

void main() {
    out_col = texture(u_tex, v_uv) * v_col;
}
