#version 450

// Vertex shader de RmlUi 6.2 para Vulkan 1.1.
// Push constants: mat4 transform (64 B) + vec2 translate (8 B) = 72 B (<= 128 B).

layout(location = 0) in vec2 in_pos;
layout(location = 1) in vec4 in_col;
layout(location = 2) in vec2 in_uv;

layout(push_constant) uniform PushConstants {
    mat4 transform;
    vec2 translate;
} pc;

layout(location = 0) out vec4 v_col;
layout(location = 1) out vec2 v_uv;

void main() {
    v_col = in_col;
    v_uv = in_uv;
    vec2 pos = in_pos + pc.translate;
    gl_Position = pc.transform * vec4(pos, 0.0, 1.0);
}
