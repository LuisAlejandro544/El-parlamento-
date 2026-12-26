//! Punto de entrada de la biblioteca nativa `pulso_civico_core` (Rust 1.101.0 + Lua 5.5.1).
//!
//! Propósito y lógica:
//! - Reemplaza la antigua integración GDExtension de Godot por una C ABI estable (`ffi.rs`)
//!   consumida por la interfaz C++ **RmlUi 6.2** y el puente JNI de Android.
//! - Mantiene desacoplada la simulación política (`simulation.rs`, `electoral.rs`, `lua_bridge.rs`,
//!   `models.rs`, `name_gen.rs`, `svg_portrait.rs`) y suma el renderizador 3D `.glb` nativo
//!   en Rust (`map_renderer.rs` con `gltf`, `glam` y `glow` sobre OpenGL ES 3.0).

pub mod electoral;
pub mod ffi;
pub mod lua_bridge;
pub mod map_renderer;
pub mod map_renderer_vk;
pub mod models;
pub mod name_gen;
pub mod simulation;
pub mod svg_portrait;

#[cfg(test)]
mod tests;
