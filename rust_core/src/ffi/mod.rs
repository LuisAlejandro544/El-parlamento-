//! Interfaz C ABI estable para conectar el núcleo Rust (`PoliticalSimulation` + Lua 5.5.1 +
//! renderizador 3D `.glb`) con la interfaz C++ `RmlUi` y el puente JNI de Android.
//!
//! Propósito y lógica:
//! - Ningún `panic` cruza la frontera FFI (`std::panic::catch_unwind`).
//! - Todas las cadenas devueltas por Rust se reservan con `CString::into_raw` y se liberan
//!   siempre con `pulso_free_string()`.
//! - Organiza las funciones exportadas en submódulos cohesivos:
//!   - `engine`: ciclo de vida del motor, simulación, partidos, campañas, leyes y Lua.
//!   - `svg`: retratos SVG procedurales, miniaturas, logos y generador de nombres.
//!   - `map_gl`: renderizador 3D `.glb` OpenGL ES 3.0 y controles compartidos del mapa.
//!   - `map_vk`: renderizador 3D `.glb` Vulkan 1.1 (`ash 0.38`).
//!   - `chamber`: sala parlamentaria 3D (lógica, picking y backends GLES 3.0 / Vulkan 1.1).

mod assets;
mod chamber;
mod engine;
mod map_gl;
mod map_vk;
mod svg;

pub use assets::*;
pub use chamber::*;
pub use engine::*;
pub use map_gl::*;
pub use map_vk::*;
pub use svg::*;

use crate::chamber_common::ChamberLogicState;
use crate::map_renderer::MapLogicState;
use crate::simulation::PoliticalSimulation;
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
use std::collections::HashMap;
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

#[cfg(feature = "gles_renderer")]
use crate::chamber_renderer::gl_backend::GlChamberRenderer;
#[cfg(feature = "vulkan_renderer")]
use crate::chamber_renderer_vk::vk_backend::ChamberVulkanRenderer;
#[cfg(feature = "gles_renderer")]
use crate::map_renderer::gl_backend::GlbMapRenderer;
#[cfg(feature = "vulkan_renderer")]
use crate::map_renderer_vk::vk_backend::GlbMapVulkanRenderer;

type LogCallbackFn = extern "C" fn(i32, *const c_char, *const c_char);
static LOG_CB_PTR: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

/// Emite un mensaje hacia la consola de logs de C++ (niveles: 0=DEBUG, 1=INFO, 2=WARN, 3=ERROR).
pub fn emit_log(level: i32, tag: &str, msg: &str) {
    let raw = LOG_CB_PTR.load(Ordering::Relaxed);
    if raw.is_null() {
        return;
    }
    let cb: LogCallbackFn = unsafe { std::mem::transmute(raw) };
    if let (Ok(c_tag), Ok(c_msg)) = (
        CString::new(tag.replace('\0', "")),
        CString::new(msg.replace('\0', "")),
    ) {
        cb(level, c_tag.as_ptr(), c_msg.as_ptr());
    }
}

/// Registra el callback nativo para enviar logs y pánicos Rust hacia la consola en pantalla.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_set_log_callback(cb: Option<LogCallbackFn>) {
    let raw = match cb {
        Some(f) => f as *mut c_void,
        None => ptr::null_mut(),
    };
    LOG_CB_PTR.store(raw, Ordering::Relaxed);

    static HOOK_SET: std::sync::Once = std::sync::Once::new();
    HOOK_SET.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            emit_log(3, "RustPanic", &format!("{info}"));
            prev(info);
        }));
    });
}

/// Estado opaco propiedad de C++ (`PulsoEngine*`).
pub struct PulsoEngine {
    pub(super) sim: Option<PoliticalSimulation>,
    pub(super) last_summary_json: String,
    pub(super) cache_dir: Option<std::path::PathBuf>,
    pub(super) map_logic: MapLogicState,
    #[cfg(feature = "gles_renderer")]
    pub(super) map_gl: Option<GlbMapRenderer>,
    #[cfg(feature = "vulkan_renderer")]
    pub(super) map_vk: Option<GlbMapVulkanRenderer>,
    pub(super) chamber_logic: ChamberLogicState,
    #[cfg(feature = "gles_renderer")]
    pub(super) chamber_gl: Option<GlChamberRenderer>,
    #[cfg(feature = "vulkan_renderer")]
    pub(super) chamber_vk: Option<ChamberVulkanRenderer>,
}

pub(super) fn cstr_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() }
}

pub(super) fn string_to_c(s: String) -> *mut c_char {
    // Reemplaza bytes nulos internos si aparecieran para garantizar CString válido.
    let sanitized = s.replace('\0', "");
    match CString::new(sanitized) {
        Ok(cs) => cs.into_raw(),
        Err(_) => CString::new("").unwrap().into_raw(),
    }
}

pub(super) fn sync_overlay_colors(engine: &mut PulsoEngine) {
    #[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
    {
        let mut party_colors: HashMap<String, [f32; 3]> = HashMap::new();
        let mut state_leaders: HashMap<String, String> = HashMap::new();
        let mut player_support: HashMap<String, f32> = HashMap::new();

        if let Some(sim) = engine.sim.as_ref() {
            let player_id = sim.state.player_party_id.clone();
            for p in &sim.state.parties {
                party_colors.insert(
                    p.id.clone(),
                    crate::map_renderer::parse_hex_rgb(&p.color_hex, [0.39, 0.45, 0.51]),
                );
                if p.id == player_id {
                    for (k, v) in &p.state_support {
                        player_support.insert(k.clone(), *v);
                    }
                }
            }
            for st in &sim.state.states {
                state_leaders.insert(st.id.clone(), st.leading_party_id.clone());
            }
        }
        #[cfg(feature = "gles_renderer")]
        if let Some(gl) = engine.map_gl.as_mut() {
            gl.update_overlay(&engine.map_logic, &party_colors, &state_leaders, &player_support);
        }
        #[cfg(feature = "vulkan_renderer")]
        if let Some(vk) = engine.map_vk.as_mut() {
            vk.update_overlay(&engine.map_logic, &party_colors, &state_leaders, &player_support);
        }
    }
    #[cfg(not(any(feature = "gles_renderer", feature = "vulkan_renderer")))]
    let _ = engine;
}
