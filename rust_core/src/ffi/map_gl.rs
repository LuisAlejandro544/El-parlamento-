//! Funciones FFI para el mapa 3D `.glb` (lógica compartida de cámara/picking + GLES 3.0).
//!
//! Propósito y lógica:
//! - Expone carga de geometría `.glb` para `glow` (OpenGL ES 3.0), renderizado del mapa,
//!   modos de overlay, enfoque de cámara, zoom/pan y selección (picking) por raycasting.

use super::{cstr_to_string, emit_log, string_to_c, sync_overlay_colors, PulsoEngine};
use crate::map_cache::{load_playable_country_cached, load_world_countries_cached};
#[cfg(feature = "gles_renderer")]
use crate::map_renderer::gl_backend::GlbMapRenderer;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_init_gl(ptr_engine: *mut PulsoEngine) -> bool {
    if ptr_engine.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "gles_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            if let Some(mut old) = engine.map_gl.take() {
                old.destroy();
            }
            match GlbMapRenderer::new_from_egl(engine.cache_dir.as_deref()) {
                Ok((gl, shader_cached)) => {
                    engine.map_gl = Some(gl);
                    emit_log(
                        1,
                        "RustGL",
                        if shader_cached {
                            "Shader GLES 3.0 del mapa cargado desde caché binaria."
                        } else {
                            "Shader GLES 3.0 del mapa compilado desde GLSL."
                        },
                    );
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
pub unsafe extern "C" fn pulso_map_load_glb(
    ptr_engine: *mut PulsoEngine,
    bytes: *const u8,
    len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || bytes.is_null() || len == 0 {
        return string_to_c("ERR:Archivo .glb vacío o inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "gles_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            let slice = std::slice::from_raw_parts(bytes, len);
            let cache_dir = engine.cache_dir.clone();
            let Some(gl) = engine.map_gl.as_mut() else {
                return string_to_c("ERR:Contexto OpenGL ES 3.0 no iniciado".to_string());
            };
            match gl.load_glb_bytes(slice, cache_dir.as_deref()) {
                Ok((countries, states, from_cache)) => {
                    sync_overlay_colors(engine);
                    let src = if from_cache { "caché binaria" } else { ".glb" };
                    string_to_c(format!(
                        "Mapa 3D Rust listo ({countries} países · {states} estados · {src})."
                    ))
                }
                Err(e) => string_to_c(format!("ERR:{e}")),
            }
        }
        #[cfg(not(feature = "gles_renderer"))]
        {
            string_to_c("ERR:Compilado sin gles_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción cargando .glb".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_load_world_countries_json(
    ptr_engine: *mut PulsoEngine,
    json: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let text = cstr_to_string(json);
        let (entries, from_cache) =
            load_world_countries_cached(&text, engine.cache_dir.as_deref());
        let count = entries.len();
        engine.map_logic.country_picks = entries;
        if count > 0 {
            emit_log(
                1,
                "MapCache",
                &format!(
                    "Países mundiales listos ({count}) desde {}.",
                    if from_cache { "caché binaria" } else { "JSON" }
                ),
            );
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_append_playable_json(
    ptr_engine: *mut PulsoEngine,
    json: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let text = cstr_to_string(json);
        let (mut entries, from_cache) =
            load_playable_country_cached(&text, engine.cache_dir.as_deref());
        let count = entries.len();
        engine.map_logic.state_picks.append(&mut entries);
        if count > 0 {
            emit_log(
                0,
                "MapCache",
                &format!(
                    "Estados jugables añadidos ({count}) desde {}.",
                    if from_cache { "caché binaria" } else { "JSON" }
                ),
            );
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_set_preview_mode(ptr_engine: *mut PulsoEngine, preview: bool) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        engine.map_logic.preview_mode = preview;
        if preview {
            engine.map_logic.camera.focus_americas();
        } else {
            let cid = engine.map_logic.playable_country_id.clone();
            engine.map_logic.camera.focus_country(&cid);
        }
        sync_overlay_colors(engine);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_set_preview_highlight(
    ptr_engine: *mut PulsoEngine,
    country_id: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        engine.map_logic.preview_highlight_country = cstr_to_string(country_id);
        sync_overlay_colors(engine);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_set_overlay_mode(
    ptr_engine: *mut PulsoEngine,
    mode: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        engine.map_logic.overlay_mode = cstr_to_string(mode);
        sync_overlay_colors(engine);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_focus_country(
    ptr_engine: *mut PulsoEngine,
    country_id: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.focus_country(&cstr_to_string(country_id));
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_focus_active_country(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let cid = engine.map_logic.playable_country_id.clone();
        engine.map_logic.camera.focus_country(&cid);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_focus_americas(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.focus_americas();
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_focus_world(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.focus_world();
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_toggle_tilt(ptr_engine: *mut PulsoEngine) -> bool {
    if ptr_engine.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.toggle_tilt()
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_zoom_by(ptr_engine: *mut PulsoEngine, factor: f32) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.zoom_by(factor);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_pan(ptr_engine: *mut PulsoEngine, dx: f32, dy: f32) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.pan_pixels(dx, dy);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_pick_json(
    ptr_engine: *mut PulsoEngine,
    px: f32,
    py: f32,
    vp_w: f32,
    vp_h: f32,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{\"kind\":\"none\",\"id\":\"\",\"name\":\"\"}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let res = engine.map_logic.pick_at(px, py, vp_w, vp_h);
        sync_overlay_colors(engine);
        string_to_c(serde_json::to_string(&res).unwrap_or_else(|_| "{\"kind\":\"none\",\"id\":\"\",\"name\":\"\"}".to_string()))
    }))
    .unwrap_or_else(|_| string_to_c("{\"kind\":\"none\",\"id\":\"\",\"name\":\"\"}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_render(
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
            let engine = &*ptr_engine;
            if let Some(gl) = engine.map_gl.as_ref() {
                gl.render(&engine.map_logic.camera, vp_x, vp_y, vp_w, vp_h);
            }
        }
        #[cfg(not(feature = "gles_renderer"))]
        {
            let _ = (vp_x, vp_y, vp_w, vp_h);
        }
    }));
}
