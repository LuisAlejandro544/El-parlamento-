#version 450

// Fragment shader del mapa político 3D (.glb) para Vulkan 1.1.
// Iluminación hemisférica/direccional institucional equivalente a map_renderer.rs (GLES 3.0).

layout(location = 0) in vec3 v_normal;
layout(location = 1) in vec3 v_color;
layout(location = 2) in vec4 v_light;

layout(location = 0) out vec4 out_color;

void main() {
    vec3 n = normalize(v_normal);
    vec3 l = normalize(v_light.xyz);
    float ndl = max(dot(n, l), 0.0);
    float ambient = v_light.w;
    vec3 sun_tint = vec3(1.0, 0.984, 0.949); // #FFFBF2
    vec3 amb_tint = vec3(0.961, 0.957, 0.941); // #F5F4F0
    vec3 lit = v_color * (amb_tint * ambient + sun_tint * (0.58 * ndl));
    out_color = vec4(clamp(lit, 0.0, 1.0), 1.0);
}
