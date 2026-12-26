//! Punto de entrada de la biblioteca nativa `pulso_civico_core` (Rust 1.101.0 + Lua 5.5.1).
//!
//! Propósito y lógica:
//! - Reemplaza la antigua integración GDExtension de Godot por una C ABI estable (`ffi.rs`)
//!   consumida por la interfaz C++ **RmlUi 6.2** y el puente JNI de Android.
//! - Mantiene desacoplada la simulación política (`simulation/`, `electoral.rs`, `lua_bridge.rs`,
//!   `models.rs`, `name_gen.rs`, `svg_portrait.rs`) y el renderizador 3D `.glb` compartido
//!   (`map_common.rs`, `map_cache.rs`, `map_renderer.rs` con `glow` GLES3 y `map_renderer_vk.rs` con `ash` VK1.1).

pub mod asset_pack;
pub mod chamber_common;
pub mod chamber_renderer;
pub mod chamber_renderer_vk;
pub mod character_appearance;
pub mod electoral;
pub mod ffi;
pub mod lua_bridge;
pub mod map_cache;
pub mod map_common;
pub mod map_renderer;
pub mod map_renderer_vk;
pub mod models;
pub mod name_gen;
pub mod simulation;
pub mod svg_portrait;

#[cfg(test)]
mod tests;
