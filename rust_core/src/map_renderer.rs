//! Renderizador 3D del mapa político mundial `.glb` escrito en Rust puro (`gltf` + `glam` + `glow`).
//!
//! Propósito y lógica:
//! - Reemplaza por completo `world_map_3d_view.gd` y los `SubViewport` de Godot.
//! - Separa la matemática pura (cámara, proyección, raycast al plano horizontal `Y = 0.45` y
//!   detección `point-in-polygon` contra los polígonos de `world_countries.json` y `playable/*.json`)
//!   del backend OpenGL ES 3.0 (`glow`), permitiendo ejecutar pruebas unitarias sin GPU.
//! - Reproduce exactamente los colores, iluminación y enfoque de cámara originales:
//!   océano `#B7CBD9`, sol `#FFFBF2`, ambiente `#F5F4F0`, MEX `#2E6F4E`, ARG `#2D6A9F`, COL `#B76E22`.

use glam::{Mat4, Vec2, Vec3, Vec4};
use serde::Serialize;

pub const MAP_SCALE: f32 = 0.50;
pub const PICK_PLANE_Y: f32 = 0.45;
pub const CAMERA_FOV_DEG: f32 = 42.0;
pub const CAMERA_NEAR: f32 = 0.5;
pub const CAMERA_FAR: f32 = 500.0;

/// Entrada de selección vectorial ligera (sin mallas de colisión ni física 3D).
#[derive(Debug, Clone)]
pub struct PickEntry {
    pub id: String,
    pub name: String,
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub rings: Vec<Vec<[f32; 2]>>,
}

/// Resultado de toque/clic sobre el mapa 3D.
#[derive(Debug, Clone, Serialize)]
pub struct MapPickResult {
    pub kind: &'static str, // "state" | "country" | "none"
    pub id: String,
    pub name: String,
}

/// Estado de la cámara orbital superior (2D cenital / 3D inclinado) idéntico a la versión original.
#[derive(Debug, Clone)]
pub struct MapCamera {
    pub target: Vec3,
    pub distance: f32,
    pub tilt_3d: bool,
}

impl Default for MapCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(-40.5, 0.0, 2.0),
            distance: 76.0,
            tilt_3d: false,
        }
    }
}

impl MapCamera {
    pub fn focus_americas(&mut self) {
        self.target = Vec3::new(-40.5, 0.0, 2.0);
        self.distance = 76.0;
    }

    pub fn focus_world(&mut self) {
        self.target = Vec3::new(-10.0, 0.0, -4.0);
        self.distance = 148.0;
    }

    pub fn focus_country(&mut self, country_id: &str) {
        match country_id {
            "MEX" => {
                self.target = Vec3::new(-102.0 * MAP_SCALE, 0.0, -23.2 * MAP_SCALE);
                self.distance = 27.0;
            }
            "ARG" => {
                self.target = Vec3::new(-64.5 * MAP_SCALE, 0.0, 38.0 * MAP_SCALE);
                self.distance = 31.0;
            }
            "COL" => {
                self.target = Vec3::new(-73.8 * MAP_SCALE, 0.0, -4.2 * MAP_SCALE);
                self.distance = 19.0;
            }
            _ => self.focus_world(),
        }
    }

    pub fn toggle_tilt(&mut self) -> bool {
        self.tilt_3d = !self.tilt_3d;
        self.tilt_3d
    }

    pub fn zoom_by(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.01 {
            self.distance = (self.distance / factor).clamp(9.0, 195.0);
        }
    }

    pub fn pan_pixels(&mut self, dx: f32, dy: f32) {
        let pan_scale = self.distance * 0.0014;
        self.target.x = (self.target.x - dx * pan_scale).clamp(-92.0, 92.0);
        self.target.z = (self.target.z - dy * pan_scale).clamp(-48.0, 44.0);
    }

    pub fn eye_position(&self) -> Vec3 {
        let pitch_deg = if self.tilt_3d { 52.0_f32 } else { 86.0_f32 };
        let rad = pitch_deg.to_radians();
        self.target + Vec3::new(0.0, rad.sin() * self.distance, rad.cos() * self.distance)
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye_position(), self.target, Vec3::Y)
    }

    pub fn proj_matrix(&self, viewport_w: f32, viewport_h: f32) -> Mat4 {
        let aspect = (viewport_w / viewport_h.max(1.0)).max(0.2);
        Mat4::perspective_rh_gl(CAMERA_FOV_DEG.to_radians(), aspect, CAMERA_NEAR, CAMERA_FAR)
    }

    /// Calcula el rayo en espacio mundo para un punto de pantalla en píxeles relativos al viewport del mapa.
    pub fn screen_to_ray(&self, px: f32, py: f32, viewport_w: f32, viewport_h: f32) -> (Vec3, Vec3) {
        let w = viewport_w.max(1.0);
        let h = viewport_h.max(1.0);
        let ndc_x = (2.0 * px) / w - 1.0;
        let ndc_y = 1.0 - (2.0 * py) / h;
        let inv_vp = (self.proj_matrix(w, h) * self.view_matrix()).inverse();
        let near_h = inv_vp * Vec4::new(ndc_x, ndc_y, -1.0, 1.0);
        let far_h = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let near_p = near_h.truncate() / near_h.w.max(1e-6);
        let far_p = far_h.truncate() / far_h.w.max(1e-6);
        (near_p, (far_p - near_p).normalize_or_zero())
    }

    /// Intersecta el rayo de pantalla contra el plano `Y = PICK_PLANE_Y` y convierte a `(lon, lat)`.
    pub fn pick_lon_lat(&self, px: f32, py: f32, viewport_w: f32, viewport_h: f32) -> Option<Vec2> {
        let (origin, dir) = self.screen_to_ray(px, py, viewport_w, viewport_h);
        if dir.y.abs() < 1e-5 {
            return None;
        }
        let t = (PICK_PLANE_Y - origin.y) / dir.y;
        if t <= 0.0 || !t.is_finite() {
            return None;
        }
        let hit = origin + dir * t;
        Some(Vec2::new(hit.x / MAP_SCALE, -hit.z / MAP_SCALE))
    }
}

/// Prueba estándar ray-casting 2D para saber si `(px, py)` está dentro del polígono `ring`.
pub fn point_in_polygon(px: f32, py: f32, ring: &[[f32; 2]]) -> bool {
    if ring.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let xi = ring[i][0];
        let yi = ring[i][1];
        let xj = ring[j][0];
        let yj = ring[j][1];
        let intersects = ((yi > py) != (yj > py))
            && (px < (xj - xi) * (py - yi) / ((yj - yi) + 1e-12) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Convierte una entrada JSON `{ id, name, bbox, rings }` de los archivos de mapa a `PickEntry`.
pub fn parse_pick_entries_from_json(json_str: &str, array_key: &str) -> Vec<PickEntry> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return Vec::new();
    };
    let Some(items) = root.get(array_key).and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
        let (min_x, min_y, max_x, max_y) = match item.get("bbox").and_then(|v| v.as_array()) {
            Some(b) if b.len() >= 4 => (
                b[0].as_f64().unwrap_or(-180.0) as f32,
                b[1].as_f64().unwrap_or(-90.0) as f32,
                b[2].as_f64().unwrap_or(180.0) as f32,
                b[3].as_f64().unwrap_or(90.0) as f32,
            ),
            _ => (-180.0, -90.0, 180.0, 90.0),
        };
        let mut rings = Vec::new();
        if let Some(raw_rings) = item.get("rings").and_then(|v| v.as_array()) {
            for r in raw_rings {
                if let Some(arr) = r.as_array() {
                    let count = arr.len() / 2;
                    if count < 3 {
                        continue;
                    }
                    let mut poly = Vec::with_capacity(count);
                    for i in 0..count {
                        let x = arr[i * 2].as_f64().unwrap_or(0.0) as f32;
                        let y = arr[i * 2 + 1].as_f64().unwrap_or(0.0) as f32;
                        poly.push([x, y]);
                    }
                    rings.push(poly);
                }
            }
        }
        out.push(PickEntry { id, name, min_x, min_y, max_x, max_y, rings });
    }
    out
}

pub fn pick_entry(pt: Vec2, entries: &[PickEntry]) -> Option<&PickEntry> {
    for entry in entries {
        if pt.x < entry.min_x || pt.x > entry.max_x || pt.y < entry.min_y || pt.y > entry.max_y {
            continue;
        }
        for ring in &entry.rings {
            if point_in_polygon(pt.x, pt.y, ring) {
                return Some(entry);
            }
        }
    }
    None
}

pub fn country_from_state_id(sid: &str) -> &'static str {
    if sid.starts_with("MX-") {
        "MEX"
    } else if sid.starts_with("AR-") {
        "ARG"
    } else if sid.starts_with("CO-") {
        "COL"
    } else {
        ""
    }
}

pub fn country_prefix(cid: &str) -> &'static str {
    match cid {
        "MEX" => "MX-",
        "ARG" => "AR-",
        "COL" => "CO-",
        _ => "",
    }
}

pub fn parse_hex_rgb(hex: &str, fallback: [f32; 3]) -> [f32; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&clean[0..2], 16) else { return fallback; };
    let Ok(g) = u8::from_str_radix(&clean[2..4], 16) else { return fallback; };
    let Ok(b) = u8::from_str_radix(&clean[4..6], 16) else { return fallback; };
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

pub fn lighten_rgb(rgb: [f32; 3], amount: f32) -> [f32; 3] {
    [
        rgb[0] + (1.0 - rgb[0]) * amount,
        rgb[1] + (1.0 - rgb[1]) * amount,
        rgb[2] + (1.0 - rgb[2]) * amount,
    ]
}

pub fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

/// Estado lógico compartido del mapa (cámara + polígonos de toque + overlay).
#[derive(Debug, Default)]
pub struct MapLogicState {
    pub camera: MapCamera,
    pub preview_mode: bool,
    pub preview_highlight_country: String,
    pub playable_country_id: String,
    pub overlay_mode: String, // "leading_party" | "player_heatmap" | "political"
    pub selected_state_id: String,
    pub state_picks: Vec<PickEntry>,
    pub country_picks: Vec<PickEntry>,
}

impl MapLogicState {
    pub fn new() -> Self {
        Self {
            camera: MapCamera::default(),
            preview_mode: true,
            preview_highlight_country: String::new(),
            playable_country_id: "MEX".to_string(),
            overlay_mode: "leading_party".to_string(),
            selected_state_id: String::new(),
            state_picks: Vec::new(),
            country_picks: Vec::new(),
        }
    }

    pub fn load_world_countries_json(&mut self, json: &str) {
        self.country_picks = parse_pick_entries_from_json(json, "countries");
    }

    pub fn append_playable_country_json(&mut self, json: &str) {
        let mut entries = parse_pick_entries_from_json(json, "states");
        self.state_picks.append(&mut entries);
    }

    pub fn pick_at(&mut self, px: f32, py: f32, viewport_w: f32, viewport_h: f32) -> MapPickResult {
        let Some(lon_lat) = self.camera.pick_lon_lat(px, py, viewport_w, viewport_h) else {
            return MapPickResult { kind: "none", id: String::new(), name: String::new() };
        };

        // 1. Prioridad a estados/provincias jugables (MEX, ARG, COL).
        if let Some(st) = pick_entry(lon_lat, &self.state_picks) {
            if self.preview_mode {
                let cid = country_from_state_id(&st.id);
                if !cid.is_empty() {
                    let cname = self
                        .country_picks
                        .iter()
                        .find(|c| c.id == cid)
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| cid.to_string());
                    return MapPickResult { kind: "country", id: cid.to_string(), name: cname };
                }
            } else {
                self.selected_state_id = st.id.clone();
                return MapPickResult {
                    kind: "state",
                    id: st.id.clone(),
                    name: st.name.clone(),
                };
            }
        }

        // 2. Resto de países del mundo.
        if let Some(c) = pick_entry(lon_lat, &self.country_picks) {
            return MapPickResult { kind: "country", id: c.id.clone(), name: c.name.clone() };
        }

        MapPickResult { kind: "none", id: String::new(), name: String::new() }
    }
}

/// Implementación GPU OpenGL ES 3.0 usando `glow` y carga de `.glb` usando `gltf`.
#[cfg(feature = "gles_renderer")]
pub mod gl_backend {
    use super::*;
    use glam::Mat4;
    use glow::HasContext;
    use std::collections::HashMap;
    use std::ffi::CStr;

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

    #[derive(Clone, Copy)]
    enum MeshKind {
        State,
        Country,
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
    vec3 sun_dir = normalize(vec3(0.32, 0.85, 0.42));
    float ndl = max(dot(n, sun_dir), 0.0);
    vec3 ambient = vec3(0.96, 0.957, 0.941) * 0.70;
    vec3 diffuse = vec3(1.0, 0.984, 0.949) * (0.48 * ndl);
    o_frag = vec4(u_color * (ambient + diffuse), 1.0);
}
"#;

    impl GlbMapRenderer {
        /// Inicializa el contexto OpenGL ES 3.0 en el hilo de render actual (GLSurfaceView).
        pub unsafe fn new_from_egl() -> Result<Self, String> {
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

            let program = unsafe { compile_program(&gl, VERT_SRC, FRAG_SRC)? };
            let loc_mvp = unsafe { gl.get_uniform_location(program, "u_mvp") };
            let loc_model = unsafe { gl.get_uniform_location(program, "u_model") };
            let loc_color = unsafe { gl.get_uniform_location(program, "u_color") };

            Ok(Self {
                gl,
                program,
                loc_mvp,
                loc_model,
                loc_color,
                meshes: Vec::new(),
                country_count: 0,
                state_count: 0,
            })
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

        /// Carga los bytes crudos de `world_political_map.glb` y sube las mallas `COUNTRY_*` y `STATE_*`.
        pub unsafe fn load_glb_bytes(&mut self, bytes: &[u8]) -> Result<(usize, usize), String> {
            unsafe {
                for m in self.meshes.drain(..) {
                    self.gl.delete_buffer(m.vbo);
                    self.gl.delete_buffer(m.ebo);
                    self.gl.delete_vertex_array(m.vao);
                }
            }
            self.country_count = 0;
            self.state_count = 0;

            let gltf = gltf::Gltf::from_slice(bytes)
                .map_err(|e| format!("Error leyendo .glb en Rust: {e}"))?;
            let blob = gltf.blob.as_deref();

            for scene in gltf.document.scenes() {
                for node in scene.nodes() {
                    unsafe {
                        self.visit_node(&node, Mat4::IDENTITY, blob);
                    }
                }
            }
            Ok((self.country_count, self.state_count))
        }

        unsafe fn visit_node(
            &mut self,
            node: &gltf::Node,
            parent_mat: Mat4,
            blob: Option<&[u8]>,
        ) {
            let local = Mat4::from_cols_array_2d(&node.transform().matrix());
            let world = parent_mat * local;

            if let Some(mesh) = node.mesh() {
                let raw_name = node.name().or_else(|| mesh.name()).unwrap_or("");
                let classified = if let Some(id) = raw_name.strip_prefix("STATE_") {
                    Some((MeshKind::State, id.to_string()))
                } else if let Some(id) = raw_name.strip_prefix("COUNTRY_") {
                    Some((MeshKind::Country, id.to_string()))
                } else {
                    // Oculta WORLDSTATE_* para proteger FPS/GPU móvil, igual que en el diseño original.
                    None
                };

                if let Some((kind, id)) = classified {
                    for prim in mesh.primitives() {
                        let reader = prim.reader(|buffer| match buffer.source() {
                            gltf::buffer::Source::Bin => blob,
                            gltf::buffer::Source::Uri(_) => None,
                        });
                        let Some(positions_iter) = reader.read_positions() else { continue; };
                        let positions: Vec<[f32; 3]> = positions_iter.collect();
                        if positions.is_empty() {
                            continue;
                        }
                        let normals: Vec<[f32; 3]> = reader
                            .read_normals()
                            .map(|it| it.collect())
                            .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);

                        let indices: Vec<u32> = reader
                            .read_indices()
                            .map(|it| it.into_u32().collect())
                            .unwrap_or_else(|| (0..positions.len() as u32).collect());
                        if indices.is_empty() {
                            continue;
                        }

                        // Empaqueta vértices intercalados [px, py, pz, nx, ny, nz].
                        let mut interleaved: Vec<f32> = Vec::with_capacity(positions.len() * 6);
                        for (i, pos) in positions.iter().enumerate() {
                            let n = normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
                            interleaved.extend_from_slice(&[pos[0], pos[1], pos[2], n[0], n[1], n[2]]);
                        }

                        let mat_base = prim.material().pbr_metallic_roughness().base_color_factor();
                        let default_rgb = match kind {
                            MeshKind::State => [0.784, 0.831, 0.800], // #C8D4CC
                            MeshKind::Country => [mat_base[0].max(0.58), mat_base[1].max(0.60), mat_base[2].max(0.62)],
                        };

                        unsafe {
                            let Ok(vao) = self.gl.create_vertex_array() else { continue; };
                            let Ok(vbo) = self.gl.create_buffer() else { continue; };
                            let Ok(ebo) = self.gl.create_buffer() else { continue; };
                            self.gl.bind_vertex_array(Some(vao));

                            self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
                            let v_bytes = std::slice::from_raw_parts(
                                interleaved.as_ptr() as *const u8,
                                interleaved.len() * std::mem::size_of::<f32>(),
                            );
                            self.gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, v_bytes, glow::STATIC_DRAW);

                            self.gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
                            let i_bytes = std::slice::from_raw_parts(
                                indices.as_ptr() as *const u8,
                                indices.len() * std::mem::size_of::<u32>(),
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

                            match kind {
                                MeshKind::State => self.state_count += 1,
                                MeshKind::Country => self.country_count += 1,
                            }

                            self.meshes.push(GpuMesh {
                                kind,
                                id: id.clone(),
                                vao,
                                vbo,
                                ebo,
                                index_count: indices.len() as i32,
                                base_model: world,
                                base_color: default_rgb,
                                color: default_rgb,
                                y_offset: 0.0,
                            });
                        }
                    }
                }
            }

            for child in node.children() {
                unsafe {
                    self.visit_node(&child, world, blob);
                }
            }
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
                match m.kind {
                    MeshKind::Country => {
                        let mut col = m.base_color;
                        if logic.preview_mode {
                            match m.id.as_str() {
                                "MEX" => col = parse_hex_rgb("#2E6F4E", col),
                                "ARG" => col = parse_hex_rgb("#2D6A9F", col),
                                "COL" => col = parse_hex_rgb("#B76E22", col),
                                _ => {}
                            }
                            if !logic.preview_highlight_country.is_empty() && m.id == logic.preview_highlight_country {
                                col = lighten_rgb(col, 0.22);
                            }
                        }
                        m.color = col;
                        m.y_offset = 0.0;
                    }
                    MeshKind::State => {
                        if logic.preview_mode {
                            let cid = country_from_state_id(&m.id);
                            let col = match cid {
                                "MEX" => parse_hex_rgb("#2E6F4E", [0.78, 0.82, 0.84]),
                                "ARG" => parse_hex_rgb("#2D6A9F", [0.78, 0.82, 0.84]),
                                "COL" => parse_hex_rgb("#B76E22", [0.78, 0.82, 0.84]),
                                _ => parse_hex_rgb("#C8D0D6", [0.78, 0.82, 0.84]),
                            };
                            let is_hl = !logic.preview_highlight_country.is_empty() && cid == logic.preview_highlight_country;
                            m.color = if is_hl { lighten_rgb(col, 0.22) } else { col };
                            m.y_offset = if is_hl { 0.65 } else { 0.12 };
                        } else {
                            let mut col = parse_hex_rgb("#D1CEC4", [0.82, 0.81, 0.77]);
                            if !prefix.is_empty() && m.id.starts_with(prefix) {
                                if logic.overlay_mode == "political" {
                                    col = parse_hex_rgb("#C2D3C8", col);
                                } else if logic.overlay_mode == "player_heatmap" {
                                    let pct = player_support.get(&m.id).copied().unwrap_or(0.0);
                                    col = lerp_rgb(
                                        parse_hex_rgb("#EAE6DC", col),
                                        parse_hex_rgb("#235382", col),
                                        pct / 50.0,
                                    );
                                } else {
                                    let lid = state_leaders.get(&m.id).map(|s| s.as_str()).unwrap_or("");
                                    let base = party_colors
                                        .get(lid)
                                        .copied()
                                        .unwrap_or_else(|| parse_hex_rgb("#7A8692", col));
                                    col = lighten_rgb(base, 0.14);
                                }
                            } else if m.id.starts_with("MX-") {
                                col = parse_hex_rgb("#C7D4CC", col);
                            } else if m.id.starts_with("AR-") {
                                col = parse_hex_rgb("#C7D2DE", col);
                            } else if m.id.starts_with("CO-") {
                                col = parse_hex_rgb("#DDD3BF", col);
                            }
                            let is_sel = !logic.selected_state_id.is_empty() && m.id == logic.selected_state_id;
                            m.color = if is_sel { lighten_rgb(col, 0.16) } else { col };
                            m.y_offset = if is_sel { 0.48 } else { 0.0 };
                        }
                    }
                }
            }
        }

        /// Dibuja el mapa dentro del rectángulo de pantalla `(vp_x, vp_y, vp_w, vp_h)` en coordenadas OpenGL (origen abajo-izquierda).
        pub unsafe fn render(&self, camera: &MapCamera, vp_x: i32, vp_y: i32, vp_w: i32, vp_h: i32) {
            if vp_w <= 2 || vp_h <= 2 || self.meshes.is_empty() {
                return;
            }
            let vp_mat = camera.proj_matrix(vp_w as f32, vp_h as f32) * camera.view_matrix();

            unsafe {
                self.gl.enable(glow::SCISSOR_TEST);
                self.gl.scissor(vp_x, vp_y, vp_w, vp_h);
                self.gl.viewport(vp_x, vp_y, vp_w, vp_h);
                // Océano #B7CBD9 idéntico a world_map_3d_view.gd
                self.gl.clear_color(0.718, 0.796, 0.851, 1.0);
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

    unsafe fn compile_program(
        gl: &glow::Context,
        vert: &str,
        frag: &str,
    ) -> Result<glow::NativeProgram, String> {
        unsafe {
            let program = gl.create_program().map_err(|e| format!("create_program: {e}"))?;
            let vs = compile_shader(gl, glow::VERTEX_SHADER, vert)?;
            let fs = compile_shader(gl, glow::FRAGMENT_SHADER, frag)?;
            gl.attach_shader(program, vs);
            gl.attach_shader(program, fs);
            gl.link_program(program);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            if !gl.get_program_link_status(program) {
                let log = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(format!("link_program falló: {log}"));
            }
            Ok(program)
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
