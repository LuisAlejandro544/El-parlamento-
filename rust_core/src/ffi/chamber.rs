//! Funciones FFI para la sala parlamentaria 3D (OpenGL ES 3.0 `glow` y Vulkan 1.1 `ash 0.38`).
//!
//! Propósito y lógica:
//! - Expone inicialización, carga opcional de geometría `.glb` generada por Python (`CHAMBER_*`),
//!   sincronización de todos los escaños y asistencia real (`present/total`), cambio de distribución
//!   según tipo de gobierno, controles de cámara orbital, picking táctil y renderizado dual.
//! - Ningún `panic` cruza la frontera FFI; las cadenas se liberan siempre con `pulso_free_string()`.

#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
use super::emit_log;
use super::{cstr_to_string, string_to_c, PulsoEngine};
#[cfg(feature = "gles_renderer")]
use crate::chamber_renderer::gl_backend::GlChamberRenderer;
#[cfg(feature = "vulkan_renderer")]
use crate::chamber_renderer_vk::vk_backend::ChamberVulkanRenderer;
use std::ffi::c_void;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_init_gl(ptr_engine: *mut PulsoEngine) -> bool {
    if ptr_engine.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "gles_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            if let Some(mut old) = engine.chamber_gl.take() {
                old.destroy();
            }
            match GlChamberRenderer::new_from_egl() {
                Ok(gl) => {
                    engine.chamber_gl = Some(gl);
                    emit_log(1, "RustGL", "Renderizador 3D del Parlamento (GLES 3.0) iniciado.");
                    true
                }
                Err(e) => {
                    emit_log(3, "RustGL", &e);
                    false
                }
            }
        }
        #[cfg(not(feature = "gles_renderer"))]
        {
            false
        }
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_init_vk(
    ptr_engine: *mut PulsoEngine,
    get_instance_proc_addr: *const c_void,
    instance_raw: u64,
    phys_raw: u64,
    device_raw: u64,
    render_pass_raw: u64,
    pipeline_cache_raw: u64,
    vert_spv: *const u8,
    vert_len: usize,
    frag_spv: *const u8,
    frag_len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || vert_spv.is_null() || frag_spv.is_null() {
        return string_to_c("ERR:Parámetros Vulkan 1.1 nulos para parlamento 3D".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            if let Some(mut old) = engine.chamber_vk.take() {
                old.destroy();
            }
            let v_bytes = std::slice::from_raw_parts(vert_spv, vert_len);
            let f_bytes = std::slice::from_raw_parts(frag_spv, frag_len);
            match ChamberVulkanRenderer::new_borrowed(
                get_instance_proc_addr,
                instance_raw,
                phys_raw,
                device_raw,
                render_pass_raw,
                pipeline_cache_raw,
                v_bytes,
                f_bytes,
            ) {
                Ok(vk) => {
                    engine.chamber_vk = Some(vk);
                    emit_log(1, "RustVK", "Pipeline Vulkan 1.1 del Parlamento 3D inicializado.");
                    string_to_c("OK".to_string())
                }
                Err(e) => {
                    emit_log(3, "RustVK", &e);
                    string_to_c(format!("ERR:{e}"))
                }
            }
        }
        #[cfg(not(feature = "vulkan_renderer"))]
        {
            let _ = (
                get_instance_proc_addr,
                instance_raw,
                phys_raw,
                device_raw,
                render_pass_raw,
                pipeline_cache_raw,
                vert_len,
                frag_len,
            );
            string_to_c("ERR:Compilado sin vulkan_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción inicializando parlamento 3D Vulkan".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_load_glb(
    ptr_engine: *mut PulsoEngine,
    layout_key: *const c_char,
    bytes: *const u8,
    len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || bytes.is_null() || len == 0 {
        return string_to_c("ERR:Archivo .glb de parlamento vacío o inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "gles_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            let key = cstr_to_string(layout_key);
            let slice = std::slice::from_raw_parts(bytes, len);
            let Some(gl) = engine.chamber_gl.as_mut() else {
                return string_to_c("ERR:Renderizador GLES 3.0 del parlamento no iniciado".to_string());
            };
            match gl.load_room_glb(&key, slice) {
                Ok(nodes) => string_to_c(format!(
                    "Sala 3D ({key}) cargada desde .glb ({nodes} nodos)."
                )),
                Err(e) => string_to_c(format!("ERR:{e}")),
            }
        }
        #[cfg(not(feature = "gles_renderer"))]
        {
            let _ = layout_key;
            string_to_c("ERR:Compilado sin gles_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción cargando .glb del parlamento".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_load_glb_vk(
    ptr_engine: *mut PulsoEngine,
    layout_key: *const c_char,
    bytes: *const u8,
    len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || bytes.is_null() || len == 0 {
        return string_to_c("ERR:Archivo .glb de parlamento vacío o inválido (Vulkan)".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            let key = cstr_to_string(layout_key);
            let slice = std::slice::from_raw_parts(bytes, len);
            let Some(vk) = engine.chamber_vk.as_mut() else {
                return string_to_c("ERR:Pipeline Vulkan 1.1 del parlamento no iniciado".to_string());
            };
            match vk.load_room_glb(&key, slice) {
                Ok(nodes) => {
                    let msg = format!("Sala 3D Vulkan ({key}) cargada desde .glb ({nodes} nodos).");
                    emit_log(1, "RustVK", &msg);
                    string_to_c(msg)
                }
                Err(e) => {
                    emit_log(3, "RustVK", &e);
                    string_to_c(format!("ERR:{e}"))
                }
            }
        }
        #[cfg(not(feature = "vulkan_renderer"))]
        {
            let _ = layout_key;
            string_to_c("ERR:Compilado sin vulkan_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción cargando .glb de parlamento en Vulkan".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_load_deputy_glb(
    ptr_engine: *mut PulsoEngine,
    bytes: *const u8,
    len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || bytes.is_null() || len == 0 {
        return string_to_c("ERR:Archivo deputy_parts.glb vacío o inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
        unsafe {
            let engine = &mut *ptr_engine;
            let slice = std::slice::from_raw_parts(bytes, len);
            match engine.chamber_logic.load_deputy_parts_glb(slice) {
                Ok(count) => {
                    let msg = format!("Piezas 3D low-poly de diputados cargadas ({count} nodos GLB).");
                    emit_log(1, "RustGL", &msg);
                    string_to_c(msg)
                }
                Err(e) => {
                    emit_log(3, "RustGL", &e);
                    string_to_c(format!("ERR:{e}"))
                }
            }
        }
        #[cfg(not(any(feature = "gles_renderer", feature = "vulkan_renderer")))]
        {
            string_to_c("ERR:Compilado sin backend gráfico".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción cargando deputy_parts.glb".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_load_deputy_glb_vk(
    ptr_engine: *mut PulsoEngine,
    bytes: *const u8,
    len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || bytes.is_null() || len == 0 {
        return string_to_c("ERR:Archivo deputy_parts.glb vacío o inválido (Vulkan)".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            let slice = std::slice::from_raw_parts(bytes, len);
            match engine.chamber_logic.load_deputy_parts_glb(slice) {
                Ok(count) => {
                    let msg = format!("Piezas 3D low-poly de diputados cargadas en Vulkan ({count} nodos GLB).");
                    emit_log(1, "RustVK", &msg);
                    string_to_c(msg)
                }
                Err(e) => {
                    emit_log(3, "RustVK", &e);
                    string_to_c(format!("ERR:{e}"))
                }
            }
        }
        #[cfg(not(feature = "vulkan_renderer"))]
        {
            string_to_c("ERR:Compilado sin vulkan_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción cargando deputy_parts.glb en Vulkan".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_sync_state(
    ptr_engine: *mut PulsoEngine,
    chamber_kind: *const c_char,
    bill_id: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let kind = cstr_to_string(chamber_kind);
        let bid_raw = cstr_to_string(bill_id);
        let bid_opt = if bid_raw.trim().is_empty() {
            None
        } else {
            Some(bid_raw.as_str())
        };
        let summary = if let Some(sim) = engine.sim.as_ref() {
            engine.chamber_logic.sync_from_game(&sim.state, &kind, bid_opt)
        } else {
            engine.chamber_logic.summary()
        };
        string_to_c(serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string()))
    }))
    .unwrap_or_else(|_| string_to_c("{}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_set_layout(
    ptr_engine: *mut PulsoEngine,
    layout_key: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let key = cstr_to_string(layout_key);
        engine.chamber_logic.set_layout_override(&key);
        let summary = if let Some(sim) = engine.sim.as_ref() {
            let ck = engine.chamber_logic.chamber_kind.clone();
            let bid = engine.chamber_logic.active_bill_id.clone();
            let bid_opt = if bid.trim().is_empty() {
                None
            } else {
                Some(bid.as_str())
            };
            engine.chamber_logic.sync_from_game(&sim.state, &ck, bid_opt)
        } else {
            engine.chamber_logic.summary()
        };
        string_to_c(serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string()))
    }))
    .unwrap_or_else(|_| string_to_c("{}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_focus_default(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let layout = engine.chamber_logic.layout;
        engine.chamber_logic.camera.focus_default(layout);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_toggle_tilt(ptr_engine: *mut PulsoEngine) -> bool {
    if ptr_engine.is_null() {
        return true;
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).chamber_logic.camera.toggle_tilt()
    }))
    .unwrap_or(true)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_zoom_by(ptr_engine: *mut PulsoEngine, factor: f32) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).chamber_logic.camera.zoom_by(factor);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_orbit(ptr_engine: *mut PulsoEngine, dx: f32, dy: f32) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).chamber_logic.camera.orbit_pixels(dx, dy);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_pick_json(
    ptr_engine: *mut PulsoEngine,
    px: f32,
    py: f32,
    vp_w: f32,
    vp_h: f32,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{\"kind\":\"none\",\"seat_index\":-1}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let res = engine.chamber_logic.pick_at(px, py, vp_w, vp_h);
        string_to_c(
            serde_json::to_string(&res)
                .unwrap_or_else(|_| "{\"kind\":\"none\",\"seat_index\":-1}".to_string()),
        )
    }))
    .unwrap_or_else(|_| string_to_c("{\"kind\":\"none\",\"seat_index\":-1}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_render(
    ptr_engine: *mut PulsoEngine,
    vp_x: i32,
    vp_y: i32,
    vp_w: i32,
    vp_h: i32,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "gles_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            if let Some(gl) = engine.chamber_gl.as_mut() {
                gl.render(&engine.chamber_logic, vp_x, vp_y, vp_w, vp_h);
            }
        }
        #[cfg(not(feature = "gles_renderer"))]
        {
            let _ = (vp_x, vp_y, vp_w, vp_h);
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_render_vk(
    ptr_engine: *mut PulsoEngine,
    cmd_raw: u64,
    vp_x: i32,
    vp_y: i32,
    vp_w: i32,
    vp_h: i32,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            if let Some(vk) = engine.chamber_vk.as_mut() {
                vk.render_cmd(cmd_raw, &engine.chamber_logic, vp_x, vp_y, vp_w, vp_h);
            }
        }
        #[cfg(not(feature = "vulkan_renderer"))]
        {
            let _ = (cmd_raw, vp_x, vp_y, vp_w, vp_h);
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_chamber_destroy_vk(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            if let Some(mut vk) = (*ptr_engine).chamber_vk.take() {
                vk.destroy();
            }
        }
    }));
}
