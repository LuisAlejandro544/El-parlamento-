//! Funciones FFI para el renderizador 3D `.glb` sobre Vulkan 1.1 (`ash 0.38`).
//!
//! Propósito y lógica:
//! - Inicializa el pipeline Vulkan prestado desde C++, carga los vértices `.glb`,
//!   registra comandos de dibujado dentro del `VkRenderPass` activo y libera recursos.

#[cfg(feature = "vulkan_renderer")]
use super::{emit_log, sync_overlay_colors};
use super::{string_to_c, PulsoEngine};
#[cfg(feature = "vulkan_renderer")]
use crate::map_renderer_vk::vk_backend::GlbMapVulkanRenderer;
use std::ffi::c_void;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_init_vk(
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
        return string_to_c("ERR:Parámetros Vulkan 1.1 nulos".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            if let Some(mut old) = engine.map_vk.take() {
                old.destroy();
            }
            let v_bytes = std::slice::from_raw_parts(vert_spv, vert_len);
            let f_bytes = std::slice::from_raw_parts(frag_spv, frag_len);
            match GlbMapVulkanRenderer::new_borrowed(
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
                    engine.map_vk = Some(vk);
                    emit_log(1, "RustVK", "Pipeline Vulkan 1.1 (ash 0.38) inicializado correctamente.");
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
            let _ = (get_instance_proc_addr, instance_raw, phys_raw, device_raw, render_pass_raw, pipeline_cache_raw, vert_len, frag_len);
            string_to_c("ERR:Compilado sin vulkan_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción inicializando Vulkan 1.1 en Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_load_glb_vk(
    ptr_engine: *mut PulsoEngine,
    bytes: *const u8,
    len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || bytes.is_null() || len == 0 {
        return string_to_c("ERR:Archivo .glb vacío o inválido (Vulkan)".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            let slice = std::slice::from_raw_parts(bytes, len);
            let cache_dir = engine.cache_dir.clone();
            let Some(vk) = engine.map_vk.as_mut() else {
                return string_to_c("ERR:Pipeline Vulkan 1.1 no iniciado".to_string());
            };
            match vk.load_glb_bytes(slice, cache_dir.as_deref()) {
                Ok((countries, states, from_cache)) => {
                    sync_overlay_colors(engine);
                    let src = if from_cache { "caché binaria" } else { ".glb" };
                    let msg = format!("Mapa 3D Rust Vulkan listo ({countries} países · {states} estados · {src}).");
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
    .unwrap_or_else(|_| string_to_c("ERR:Excepción cargando .glb en Vulkan 1.1".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_render_vk(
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
            let engine = &*ptr_engine;
            if let Some(vk) = engine.map_vk.as_ref() {
                vk.render_cmd(cmd_raw, &engine.map_logic.camera, vp_x, vp_y, vp_w, vp_h);
            }
        }
        #[cfg(not(feature = "vulkan_renderer"))]
        {
            let _ = (cmd_raw, vp_x, vp_y, vp_w, vp_h);
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_destroy_vk(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            if let Some(mut vk) = (*ptr_engine).map_vk.take() {
                vk.destroy();
            }
        }
    }));
}
