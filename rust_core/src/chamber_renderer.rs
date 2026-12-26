//! Backend OpenGL ES 3.0 (`glow`) de la sala parlamentaria 3D en Rust.
//!
//! Propósito y lógica:
//! - Reutiliza los lotes y la cámara de `chamber_common.rs` para dibujar tanto la arquitectura
//!   `.glb` generada por Python (`CHAMBER_*`) como **todos** los escaños agrupados por color.
//! - Mantiene paridad visual y de iluminación direccional con `chamber_renderer_vk.rs` (Vulkan 1.1).

pub use crate::chamber_common::*;

#[cfg(feature = "gles_renderer")]
pub mod gl_backend {
    use crate::chamber_common::{
        load_chamber_glb_batches, ChamberBatch, ChamberCamera, ChamberLogicState,
    };
    use glam::Mat4;
    use glow::HasContext;
    use std::ffi::CString;
    use std::mem::size_of;

    #[cfg(target_os = "android")]
    #[link(name = "EGL")]
    unsafe extern "C" {
        fn eglGetProcAddress(procname: *const std::os::raw::c_char) -> *const std::ffi::c_void;
    }

    #[cfg(target_os = "android")]
    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlopen(
            filename: *const std::os::raw::c_char,
            flag: std::os::raw::c_int,
        ) -> *mut std::ffi::c_void;
        fn dlsym(
            handle: *mut std::ffi::c_void,
            symbol: *const std::os::raw::c_char,
        ) -> *mut std::ffi::c_void;
    }

    #[cfg(not(target_os = "android"))]
    unsafe fn eglGetProcAddress(_procname: *const std::os::raw::c_char) -> *const std::ffi::c_void {
        std::ptr::null()
    }

    struct GpuBatch {
        vao: glow::NativeVertexArray,
        vbo: glow::NativeBuffer,
        ebo: glow::NativeBuffer,
        index_count: i32,
        color: [f32; 3],
    }

    pub struct GlChamberRenderer {
        gl: glow::Context,
        program: glow::NativeProgram,
        loc_mvp: Option<glow::UniformLocation>,
        loc_color: Option<glow::UniformLocation>,
        room_batches: Vec<GpuBatch>,
        seat_batches: Vec<GpuBatch>,
        uploaded_seat_rev: u64,
        pub loaded_layout: String,
    }

    const VERT_SRC: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_norm;
uniform mat4 u_mvp;
out vec3 v_norm;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    v_norm = a_norm;
}
"#;

    const FRAG_SRC: &str = r#"#version 300 es
precision mediump float;
in vec3 v_norm;
uniform vec3 u_color;
out vec4 o_frag;
void main() {
    vec3 n = normalize(v_norm + vec3(0.0, 0.0001, 0.0));
    vec3 sun_dir = normalize(vec3(0.38, 0.78, 0.49));
    float ndl = max(dot(n, sun_dir), 0.0);
    vec3 ambient = vec3(0.95, 0.94, 0.92) * 0.56;
    vec3 diffuse = vec3(1.0, 0.97, 0.92) * (0.40 * ndl);
    o_frag = vec4(clamp(u_color * (ambient + diffuse), 0.0, 1.0), 1.0);
}
"#;

    impl GlChamberRenderer {
        pub unsafe fn new_from_egl() -> Result<Self, String> {
            #[cfg(target_os = "android")]
            let gles_handle = unsafe {
                const RTLD_LAZY: std::os::raw::c_int = 1;
                let lib = CString::new("libGLESv3.so").unwrap();
                dlopen(lib.as_ptr(), RTLD_LAZY)
            };

            let gl = unsafe {
                glow::Context::from_loader_function(|s| {
                    let c = match CString::new(s) {
                        Ok(c) => c,
                        Err(_) => return std::ptr::null(),
                    };
                    #[cfg(target_os = "android")]
                    {
                        if !gles_handle.is_null() {
                            let sym = dlsym(gles_handle, c.as_ptr());
                            if !sym.is_null() {
                                return sym as *const _;
                            }
                        }
                    }
                    eglGetProcAddress(c.as_ptr() as *const _) as *const _
                })
            };

            let vs = unsafe { compile_shader(&gl, glow::VERTEX_SHADER, VERT_SRC)? };
            let fs = match unsafe { compile_shader(&gl, glow::FRAGMENT_SHADER, FRAG_SRC) } {
                Ok(s) => s,
                Err(e) => {
                    unsafe { gl.delete_shader(vs) };
                    return Err(e);
                }
            };
            let program = match unsafe { gl.create_program() } {
                Ok(p) => p,
                Err(e) => {
                    unsafe {
                        gl.delete_shader(vs);
                        gl.delete_shader(fs);
                    }
                    return Err(format!("create_program (chamber): {e}"));
                }
            };
            unsafe {
                gl.attach_shader(program, vs);
                gl.attach_shader(program, fs);
                gl.link_program(program);
                gl.delete_shader(vs);
                gl.delete_shader(fs);
                if !gl.get_program_link_status(program) {
                    let log = gl.get_program_info_log(program);
                    gl.delete_program(program);
                    return Err(format!("link_program (chamber) falló: {log}"));
                }
            }
            let loc_mvp = unsafe { gl.get_uniform_location(program, "u_mvp") };
            let loc_color = unsafe { gl.get_uniform_location(program, "u_color") };

            Ok(Self {
                gl,
                program,
                loc_mvp,
                loc_color,
                room_batches: Vec::new(),
                seat_batches: Vec::new(),
                uploaded_seat_rev: 0,
                loaded_layout: String::new(),
            })
        }

        unsafe fn clear_vec(&self, list: &mut Vec<GpuBatch>) {
            unsafe {
                for b in list.drain(..) {
                    self.gl.delete_buffer(b.vbo);
                    self.gl.delete_buffer(b.ebo);
                    self.gl.delete_vertex_array(b.vao);
                }
            }
        }

        unsafe fn upload_batches(&self, batches: &[ChamberBatch]) -> Vec<GpuBatch> {
            let mut out = Vec::with_capacity(batches.len());
            for b in batches {
                if b.interleaved.is_empty() || b.indices.is_empty() {
                    continue;
                }
                unsafe {
                    let Ok(vao) = self.gl.create_vertex_array() else { continue; };
                    let Ok(vbo) = self.gl.create_buffer() else { continue; };
                    let Ok(ebo) = self.gl.create_buffer() else { continue; };
                    self.gl.bind_vertex_array(Some(vao));

                    self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
                    let v_bytes = std::slice::from_raw_parts(
                        b.interleaved.as_ptr() as *const u8,
                        b.interleaved.len() * size_of::<f32>(),
                    );
                    self.gl
                        .buffer_data_u8_slice(glow::ARRAY_BUFFER, v_bytes, glow::STATIC_DRAW);

                    self.gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
                    let i_bytes = std::slice::from_raw_parts(
                        b.indices.as_ptr() as *const u8,
                        b.indices.len() * size_of::<u32>(),
                    );
                    self.gl
                        .buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, i_bytes, glow::STATIC_DRAW);

                    let stride = (6 * size_of::<f32>()) as i32;
                    self.gl.enable_vertex_attrib_array(0);
                    self.gl
                        .vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
                    self.gl.enable_vertex_attrib_array(1);
                    self.gl.vertex_attrib_pointer_f32(
                        1,
                        3,
                        glow::FLOAT,
                        false,
                        stride,
                        (3 * size_of::<f32>()) as i32,
                    );
                    self.gl.bind_vertex_array(None);

                    out.push(GpuBatch {
                        vao,
                        vbo,
                        ebo,
                        index_count: b.indices.len() as i32,
                        color: b.color,
                    });
                }
            }
            out
        }

        pub unsafe fn load_room_glb(&mut self, layout_key: &str, bytes: &[u8]) -> Result<usize, String> {
            let (batches, nodes) = load_chamber_glb_batches(bytes)?;
            let mut old = std::mem::take(&mut self.room_batches);
            unsafe {
                self.clear_vec(&mut old);
                self.room_batches = self.upload_batches(&batches);
            }
            self.loaded_layout = layout_key.to_string();
            Ok(nodes)
        }

        pub unsafe fn ensure_seats_uploaded(&mut self, logic: &ChamberLogicState) {
            let layout_key = logic.layout.key();
            let fallback_key = format!("fallback:{layout_key}");
            if self.loaded_layout != layout_key && self.loaded_layout != fallback_key {
                let fallback = logic.build_fallback_room_batches();
                let mut old = std::mem::take(&mut self.room_batches);
                unsafe {
                    self.clear_vec(&mut old);
                    self.room_batches = self.upload_batches(&fallback);
                }
                self.loaded_layout = fallback_key;
            }
            if self.uploaded_seat_rev != logic.geometry_revision {
                let batches = logic.build_seat_batches();
                let mut old = std::mem::take(&mut self.seat_batches);
                unsafe {
                    self.clear_vec(&mut old);
                    self.seat_batches = self.upload_batches(&batches);
                }
                self.uploaded_seat_rev = logic.geometry_revision;
            }
        }

        pub unsafe fn destroy(&mut self) {
            let mut old_r = std::mem::take(&mut self.room_batches);
            let mut old_s = std::mem::take(&mut self.seat_batches);
            unsafe {
                self.clear_vec(&mut old_r);
                self.clear_vec(&mut old_s);
                self.gl.delete_program(self.program);
            }
        }

        pub unsafe fn render(&mut self, logic: &ChamberLogicState, vp_x: i32, vp_y: i32, vp_w: i32, vp_h: i32) {
            if vp_w <= 2 || vp_h <= 2 {
                return;
            }
            unsafe { self.ensure_seats_uploaded(logic) };
            let cam: &ChamberCamera = &logic.camera;
            let vp_mat: Mat4 = cam.proj_matrix(vp_w as f32, vp_h as f32) * cam.view_matrix();

            unsafe {
                self.gl.enable(glow::SCISSOR_TEST);
                self.gl.scissor(vp_x, vp_y, vp_w, vp_h);
                self.gl.viewport(vp_x, vp_y, vp_w, vp_h);
                // Fondo arquitectónico institucional (#ECE9E1) para destacar bancadas y votos.
                self.gl.clear_color(0.925, 0.914, 0.882, 1.0);
                self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

                self.gl.enable(glow::DEPTH_TEST);
                self.gl.depth_func(glow::LEQUAL);
                self.gl.disable(glow::BLEND);
                self.gl.disable(glow::CULL_FACE);

                self.gl.use_program(Some(self.program));
                self.gl
                    .uniform_matrix_4_f32_slice(self.loc_mvp.as_ref(), false, &vp_mat.to_cols_array());

                for b in self.room_batches.iter().chain(self.seat_batches.iter()) {
                    self.gl
                        .uniform_3_f32(self.loc_color.as_ref(), b.color[0], b.color[1], b.color[2]);
                    self.gl.bind_vertex_array(Some(b.vao));
                    self.gl
                        .draw_elements(glow::TRIANGLES, b.index_count, glow::UNSIGNED_INT, 0);
                }

                self.gl.bind_vertex_array(None);
                self.gl.disable(glow::DEPTH_TEST);
                self.gl.disable(glow::SCISSOR_TEST);
            }
        }
    }

    unsafe fn compile_shader(
        gl: &glow::Context,
        kind: u32,
        src: &str,
    ) -> Result<glow::NativeShader, String> {
        unsafe {
            let shader = gl.create_shader(kind).map_err(|e| format!("create_shader: {e}"))?;
            gl.shader_source(shader, src);
            gl.compile_shader(shader);
            if !gl.get_shader_compile_status(shader) {
                let log = gl.get_shader_info_log(shader);
                gl.delete_shader(shader);
                return Err(format!("compile_shader (chamber) falló: {log}"));
            }
            Ok(shader)
        }
    }
}
