//! Backend OpenGL ES 3.0 (`glow`) del mapa político mundial 3D en Rust.
//!
//! Propósito y lógica:
//! - Reexporta los tipos y matemáticas compartidas desde `map_common.rs` para mantener
//!   compatibilidad total con `tests.rs` y `ffi/`.
//! - Implementa únicamente la subida a GPU, shaders GLSL ES 3.00 y dibujo con `glow`.

pub use crate::map_common::*;

/// Implementación GPU OpenGL ES 3.0 usando `glow` sobre mallas preparadas por `map_common`.
#[cfg(feature = "gles_renderer")]
pub mod gl_backend {
    use crate::map_cache::{
        fnv1a_64, fnv1a_64_chain, load_glb_meshes_cached, load_shader_binary_file,
        remove_shader_binary_file, save_shader_binary_file,
    };
    use crate::map_common::{
        compute_mesh_overlay, country_prefix, MapCamera, MapLogicState, MeshKind,
    };
    use glam::{Mat4, Vec3};
    use glow::HasContext;
    use std::collections::HashMap;
    use std::ffi::CStr;
    use std::path::Path;

    const GL_NUM_PROGRAM_BINARY_FORMATS: u32 = 0x87FE;
    const MAP_SHADER_CACHE_FILE: &str = "map_glb_v1.bin";

    #[cfg(target_os = "android")]
    #[link(name = "EGL")]
    unsafe extern "C" {
        fn eglGetProcAddress(procname: *const std::os::raw::c_char) -> *const std::ffi::c_void;
    }

    #[cfg(target_os = "android")]
    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlopen(filename: *const std::os::raw::c_char, flag: std::os::raw::c_int) -> *mut std::ffi::c_void;
        fn dlsym(handle: *mut std::ffi::c_void, symbol: *const std::os::raw::c_char) -> *mut std::ffi::c_void;
    }

    #[cfg(not(target_os = "android"))]
    unsafe fn eglGetProcAddress(_procname: *const std::os::raw::c_char) -> *const std::ffi::c_void {
        std::ptr::null()
    }

    struct GpuMesh {
        kind: MeshKind,
        id: String,
        vao: glow::NativeVertexArray,
        vbo: glow::NativeBuffer,
        ebo: glow::NativeBuffer,
        index_count: i32,
        base_model: Mat4,
        base_color: [f32; 3],
        color: [f32; 3],
        y_offset: f32,
    }

    pub struct GlbMapRenderer {
        gl: glow::Context,
        program: glow::NativeProgram,
        loc_mvp: Option<glow::UniformLocation>,
        loc_model: Option<glow::UniformLocation>,
        loc_color: Option<glow::UniformLocation>,
        meshes: Vec<GpuMesh>,
        pub country_count: usize,
        pub state_count: usize,
    }

    const VERT_SRC: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_norm;
uniform mat4 u_mvp;
uniform mat4 u_model;
out vec3 v_norm;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    v_norm = mat3(u_model) * a_norm;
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

    impl GlbMapRenderer {
        /// Inicializa el contexto OpenGL ES 3.0 en el hilo de render actual (GLSurfaceView).
        /// Devuelve `(renderer, shader_from_cache)`.
        pub unsafe fn new_from_egl(cache_dir: Option<&Path>) -> Result<(Self, bool), String> {
            #[cfg(target_os = "android")]
            let gles_handle = unsafe {
                const RTLD_LAZY: std::os::raw::c_int = 1;
                let lib = std::ffi::CString::new("libGLESv3.so").unwrap();
                dlopen(lib.as_ptr(), RTLD_LAZY)
            };

            let gl = unsafe {
                glow::Context::from_loader_function(|s| {
                    let c = match std::ffi::CString::new(s) {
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

            let (program, shader_cached) =
                unsafe { compile_or_load_program(&gl, VERT_SRC, FRAG_SRC, cache_dir)? };
            let loc_mvp = unsafe { gl.get_uniform_location(program, "u_mvp") };
            let loc_model = unsafe { gl.get_uniform_location(program, "u_model") };
            let loc_color = unsafe { gl.get_uniform_location(program, "u_color") };

            Ok((
                Self {
                    gl,
                    program,
                    loc_mvp,
                    loc_model,
                    loc_color,
                    meshes: Vec::new(),
                    country_count: 0,
                    state_count: 0,
                },
                shader_cached,
            ))
        }

        /// Libera todos los buffers GPU y el programa (si el contexto GL aún es válido).
        pub unsafe fn destroy(&mut self) {
            unsafe {
                for m in self.meshes.drain(..) {
                    self.gl.delete_buffer(m.vbo);
                    self.gl.delete_buffer(m.ebo);
                    self.gl.delete_vertex_array(m.vao);
                }
                self.gl.delete_program(self.program);
            }
        }

        /// Carga `world_political_map.glb` (usando caché binaria si coincide) y sube mallas.
        pub unsafe fn load_glb_bytes(
            &mut self,
            bytes: &[u8],
            cache_dir: Option<&Path>,
        ) -> Result<(usize, usize, bool), String> {
            unsafe {
                for m in self.meshes.drain(..) {
                    self.gl.delete_buffer(m.vbo);
                    self.gl.delete_buffer(m.ebo);
                    self.gl.delete_vertex_array(m.vao);
                }
            }
            self.country_count = 0;
            self.state_count = 0;

            let (parsed, country_count, state_count, from_cache) =
                load_glb_meshes_cached(bytes, cache_dir)?;
            self.country_count = country_count;
            self.state_count = state_count;

            for pm in parsed {
                unsafe {
                    let Ok(vao) = self.gl.create_vertex_array() else { continue; };
                    let Ok(vbo) = self.gl.create_buffer() else { continue; };
                    let Ok(ebo) = self.gl.create_buffer() else { continue; };
                    self.gl.bind_vertex_array(Some(vao));

                    self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
                    let v_bytes = std::slice::from_raw_parts(
                        pm.interleaved.as_ptr() as *const u8,
                        pm.interleaved.len() * std::mem::size_of::<f32>(),
                    );
                    self.gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, v_bytes, glow::STATIC_DRAW);

                    self.gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
                    let i_bytes = std::slice::from_raw_parts(
                        pm.indices.as_ptr() as *const u8,
                        pm.indices.len() * std::mem::size_of::<u32>(),
                    );
                    self.gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, i_bytes, glow::STATIC_DRAW);

                    let stride = (6 * std::mem::size_of::<f32>()) as i32;
                    self.gl.enable_vertex_attrib_array(0);
                    self.gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
                    self.gl.enable_vertex_attrib_array(1);
                    self.gl.vertex_attrib_pointer_f32(
                        1,
                        3,
                        glow::FLOAT,
                        false,
                        stride,
                        (3 * std::mem::size_of::<f32>()) as i32,
                    );

                    self.gl.bind_vertex_array(None);

                    self.meshes.push(GpuMesh {
                        kind: pm.kind,
                        id: pm.id,
                        vao,
                        vbo,
                        ebo,
                        index_count: pm.indices.len() as i32,
                        base_model: pm.base_model,
                        base_color: pm.default_rgb,
                        color: pm.default_rgb,
                        y_offset: 0.0,
                    });
                }
            }
            Ok((self.country_count, self.state_count, from_cache))
        }

        /// Actualiza colores y elevación 3D de estados según vista previa o capa política activa.
        pub fn update_overlay(
            &mut self,
            logic: &MapLogicState,
            party_colors: &HashMap<String, [f32; 3]>,
            state_leaders: &HashMap<String, String>,
            player_support: &HashMap<String, f32>,
        ) {
            let prefix = country_prefix(&logic.playable_country_id);
            for m in &mut self.meshes {
                let (color, y_offset) = compute_mesh_overlay(
                    m.kind,
                    &m.id,
                    m.base_color,
                    logic,
                    prefix,
                    party_colors,
                    state_leaders,
                    player_support,
                );
                m.color = color;
                m.y_offset = y_offset;
            }
        }

        /// Dibuja el mapa dentro del rectángulo de pantalla `(vp_x, vp_y, vp_w, vp_h)` (origen abajo-izquierda).
        pub unsafe fn render(&self, camera: &MapCamera, vp_x: i32, vp_y: i32, vp_w: i32, vp_h: i32) {
            if vp_w <= 2 || vp_h <= 2 || self.meshes.is_empty() {
                return;
            }
            let vp_mat = camera.proj_matrix(vp_w as f32, vp_h as f32) * camera.view_matrix();

            unsafe {
                self.gl.enable(glow::SCISSOR_TEST);
                self.gl.scissor(vp_x, vp_y, vp_w, vp_h);
                self.gl.viewport(vp_x, vp_y, vp_w, vp_h);
                // Océano cartográfico #9FB9CE para contrastar claramente con la tierra cálida.
                self.gl.clear_color(0.624, 0.725, 0.808, 1.0);
                self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

                self.gl.enable(glow::DEPTH_TEST);
                self.gl.depth_func(glow::LEQUAL);
                self.gl.disable(glow::BLEND);
                self.gl.disable(glow::CULL_FACE);

                self.gl.use_program(Some(self.program));
                for m in &self.meshes {
                    let model = Mat4::from_translation(Vec3::new(0.0, m.y_offset, 0.0)) * m.base_model;
                    let mvp = vp_mat * model;
                    self.gl.uniform_matrix_4_f32_slice(self.loc_mvp.as_ref(), false, &mvp.to_cols_array());
                    self.gl.uniform_matrix_4_f32_slice(self.loc_model.as_ref(), false, &model.to_cols_array());
                    self.gl.uniform_3_f32(self.loc_color.as_ref(), m.color[0], m.color[1], m.color[2]);
                    self.gl.bind_vertex_array(Some(m.vao));
                    self.gl.draw_elements(glow::TRIANGLES, m.index_count, glow::UNSIGNED_INT, 0);
                }
                self.gl.bind_vertex_array(None);
                self.gl.disable(glow::DEPTH_TEST);
                self.gl.disable(glow::SCISSOR_TEST);
            }
        }
    }

    unsafe fn drain_gl_errors(gl: &glow::Context) {
        unsafe {
            for _ in 0..8 {
                if gl.get_error() == glow::NO_ERROR {
                    break;
                }
            }
        }
    }

    unsafe fn shader_cache_key(gl: &glow::Context, vert: &str, frag: &str) -> u64 {
        let renderer = unsafe { gl.get_parameter_string(glow::RENDERER) };
        let version = unsafe { gl.get_parameter_string(glow::VERSION) };
        let mut h = fnv1a_64(vert.as_bytes());
        h = fnv1a_64_chain(h, &[0]);
        h = fnv1a_64_chain(h, frag.as_bytes());
        h = fnv1a_64_chain(h, &[0]);
        h = fnv1a_64_chain(h, renderer.as_bytes());
        h = fnv1a_64_chain(h, &[0]);
        fnv1a_64_chain(h, version.as_bytes())
    }

    unsafe fn compile_or_load_program(
        gl: &glow::Context,
        vert: &str,
        frag: &str,
        cache_dir: Option<&Path>,
    ) -> Result<(glow::NativeProgram, bool), String> {
        unsafe {
            let num_formats = gl.get_parameter_i32(GL_NUM_PROGRAM_BINARY_FORMATS);
            drain_gl_errors(gl);
            let can_cache = num_formats > 0 && cache_dir.is_some();
            let key_hash = if can_cache {
                shader_cache_key(gl, vert, frag)
            } else {
                0
            };

            if can_cache {
                if let Some(root) = cache_dir {
                    if let Some((format, buffer)) =
                        load_shader_binary_file(root, MAP_SHADER_CACHE_FILE, key_hash)
                    {
                        if let Ok(program) = gl.create_program() {
                            let bin = glow::ProgramBinary { buffer, format };
                            gl.program_binary(program, &bin);
                            drain_gl_errors(gl);
                            if gl.get_program_link_status(program) {
                                return Ok((program, true));
                            }
                            gl.delete_program(program);
                            remove_shader_binary_file(root, MAP_SHADER_CACHE_FILE);
                        }
                    }
                }
            }

            let vs = compile_shader(gl, glow::VERTEX_SHADER, vert)?;
            let fs = match compile_shader(gl, glow::FRAGMENT_SHADER, frag) {
                Ok(s) => s,
                Err(e) => {
                    gl.delete_shader(vs);
                    return Err(e);
                }
            };
            let program = match gl.create_program() {
                Ok(p) => p,
                Err(e) => {
                    gl.delete_shader(vs);
                    gl.delete_shader(fs);
                    return Err(format!("create_program: {e}"));
                }
            };
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            if can_cache {
                gl.program_binary_retrievable_hint(program, true);
            }
            gl.link_program(program);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            if !gl.get_program_link_status(program) {
                let log = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(format!("link_program falló: {log}"));
            }

            if can_cache {
                if let Some(root) = cache_dir {
                    if let Some(bin) = gl.get_program_binary(program) {
                        let _ = save_shader_binary_file(
                            root,
                            MAP_SHADER_CACHE_FILE,
                            key_hash,
                            bin.format,
                            &bin.buffer,
                        );
                    }
                    drain_gl_errors(gl);
                }
            }
            Ok((program, false))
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
                return Err(format!("compile_shader falló: {log}"));
            }
            Ok(shader)
        }
    }

    #[allow(dead_code)]
    pub fn safe_c_str(ptr: *const std::os::raw::c_char) -> String {
        if ptr.is_null() {
            return String::new();
        }
        unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() }
    }
}
