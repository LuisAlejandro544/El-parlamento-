#version 450

// Vertex shader del mapa político 3D (.glb) para el backend Vulkan 1.1 en Rust (ash 0.38).
// Push constants totales: 64 + 16 + 16 = 96 bytes (<= 128 B mínimo garantizado en Vulkan 1.1).

layout(location = 0) in vec3 in_pos;
layout(location = 1) in vec3 in_normal;

layout(push_constant) uniform PushConstants {
    mat4 mvp;
    vec4 color;
    vec4 light_dir; // xyz: dirección normalizada de luz, w: intensidad ambiente
} pc;

layout(location = 0) out vec3 v_normal;
layout(location = 1) out vec3 v_color;
layout(location = 2) out vec4 v_light;

void main() {
    gl_Position = pc.mvp * vec4(in_pos, 1.0);
    v_normal = in_normal;
    v_color = pc.color.rgb;
    v_light = pc.light_dir;
}
