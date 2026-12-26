//! Lógica y tipos compartidos del mapa político mundial 3D entre OpenGL ES 3.0 y Vulkan 1.1.
//!
//! Propósito y lógica:
//! - Centraliza la cámara orbital (`MapCamera`), el raycast al plano horizontal `Y = 0.45`,
//!   la detección `point-in-polygon`, la clasificación/coloreado de mallas (`MeshKind`,
//!   `compute_mesh_overlay`) y la extracción de geometría `.glb` (`load_glb_meshes`).
//! - Evita duplicar reglas visuales o de selección entre `map_renderer.rs` (`glow`) y
//!   `map_renderer_vk.rs` (`ash`), y permite probar toda la matemática sin GPU.

use glam::{Mat4, Vec2, Vec3, Vec4};
use serde::Serialize;
use std::collections::HashMap;

pub const MAP_SCALE: f32 = 0.50;
pub const PICK_PLANE_Y: f32 = 0.45;
pub const CAMERA_FOV_DEG: f32 = 42.0;
pub const CAMERA_NEAR: f32 = 0.5;
pub const CAMERA_FAR: f32 = 500.0;

/// Clasificación de cada malla extraída del archivo `.glb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshKind {
    State,
    Country,
    Border,
}

/// Malla `.glb` neutral lista para subirse tanto a OpenGL ES 3.0 como a Vulkan 1.1.
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
pub struct ParsedGlbMesh {
    pub kind: MeshKind,
    pub id: String,
    pub interleaved: Vec<f32>, // [px, py, pz, nx, ny, nz]
    pub indices: Vec<u32>,
    pub base_model: Mat4,
    pub default_rgb: [f32; 3],
}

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

    /// Calcula el rayo en espacio mundo para un punto de pantalla relativo al viewport del mapa.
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

fn country_subtle_tint(base: [f32; 3], id: &str) -> [f32; 3] {
    let mut hash: u32 = 2166136261;
    for b in id.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    let delta = ((hash % 11) as f32 - 5.0) * 0.011; // ±5.5% de luminosidad cálida
    [
        (base[0] + delta).clamp(0.45, 0.90),
        (base[1] + delta * 0.92).clamp(0.45, 0.89),
        (base[2] + delta * 0.82).clamp(0.42, 0.86),
    ]
}

/// Calcula color RGB y elevación vertical (`y_offset`) compartidos por GLES 3.0 y Vulkan 1.1.
pub fn compute_mesh_overlay(
    kind: MeshKind,
    id: &str,
    base_color: [f32; 3],
    logic: &MapLogicState,
    prefix: &str,
    party_colors: &HashMap<String, [f32; 3]>,
    state_leaders: &HashMap<String, String>,
    player_support: &HashMap<String, f32>,
) -> ([f32; 3], f32) {
    match kind {
        MeshKind::Border => {
            if let Some(cid) = id.strip_prefix("STATES_") {
                if logic.preview_mode {
                    let is_hl = !logic.preview_highlight_country.is_empty()
                        && cid == logic.preview_highlight_country;
                    (
                        parse_hex_rgb("#5A5348", base_color),
                        if is_hl { 0.65 } else { 0.12 },
                    )
                } else {
                    (parse_hex_rgb("#4E483F", base_color), 0.0)
                }
            } else {
                (parse_hex_rgb("#7A7368", base_color), 0.0)
            }
        }
        MeshKind::Country => {
            let mut col = base_color;
            if logic.preview_mode {
                match id {
                    "MEX" => col = parse_hex_rgb("#2E6F4E", col),
                    "ARG" => col = parse_hex_rgb("#2D6A9F", col),
                    "COL" => col = parse_hex_rgb("#B76E22", col),
                    _ => {}
                }
                if !logic.preview_highlight_country.is_empty() && id == logic.preview_highlight_country {
                    col = lighten_rgb(col, 0.20);
                }
            }
            (col, 0.0)
        }
        MeshKind::State => {
            if logic.preview_mode {
                let cid = country_from_state_id(id);
                let col = match cid {
                    "MEX" => parse_hex_rgb("#2E6F4E", [0.78, 0.82, 0.84]),
                    "ARG" => parse_hex_rgb("#2D6A9F", [0.78, 0.82, 0.84]),
                    "COL" => parse_hex_rgb("#B76E22", [0.78, 0.82, 0.84]),
                    _ => parse_hex_rgb("#C8D0D6", [0.78, 0.82, 0.84]),
                };
                let is_hl = !logic.preview_highlight_country.is_empty() && cid == logic.preview_highlight_country;
                (if is_hl { lighten_rgb(col, 0.18) } else { col }, if is_hl { 0.65 } else { 0.12 })
            } else {
                let mut col = parse_hex_rgb("#D1CEC4", [0.82, 0.81, 0.77]);
                if !prefix.is_empty() && id.starts_with(prefix) {
                    if logic.overlay_mode == "political" {
                        col = parse_hex_rgb("#C2D3C8", col);
                    } else if logic.overlay_mode == "player_heatmap" {
                        let pct = player_support.get(id).copied().unwrap_or(0.0);
                        col = lerp_rgb(
                            parse_hex_rgb("#EAE6DC", col),
                            parse_hex_rgb("#235382", col),
                            pct / 50.0,
                        );
                    } else {
                        let lid = state_leaders.get(id).map(|s| s.as_str()).unwrap_or("");
                        let base = party_colors
                            .get(lid)
                            .copied()
                            .unwrap_or_else(|| parse_hex_rgb("#7A8692", col));
                        col = lighten_rgb(base, 0.14);
                    }
                } else if id.starts_with("MX-") {
                    col = parse_hex_rgb("#C7D4CC", col);
                } else if id.starts_with("AR-") {
                    col = parse_hex_rgb("#C7D2DE", col);
                } else if id.starts_with("CO-") {
                    col = parse_hex_rgb("#DDD3BF", col);
                }
                let is_sel = !logic.selected_state_id.is_empty() && id == logic.selected_state_id;
                (if is_sel { lighten_rgb(col, 0.16) } else { col }, if is_sel { 0.24 } else { 0.0 })
            }
        }
    }
}

/// Decodifica mallas `COUNTRY_*` y `STATE_*` desde un `.glb` (omite `WORLDSTATE_*`).
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
pub fn load_glb_meshes(bytes: &[u8]) -> Result<(Vec<ParsedGlbMesh>, usize, usize), String> {
    let gltf = gltf::Gltf::from_slice(bytes)
        .map_err(|e| format!("Error leyendo .glb en Rust: {e}"))?;
    let blob = gltf.blob.as_deref();
    let mut out = Vec::new();
    let mut country_count = 0usize;
    let mut state_count = 0usize;

    for scene in gltf.document.scenes() {
        for node in scene.nodes() {
            collect_gltf_node(&node, Mat4::IDENTITY, blob, &mut out, &mut country_count, &mut state_count);
        }
    }
    Ok((out, country_count, state_count))
}

#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
fn collect_gltf_node(
    node: &gltf::Node,
    parent_mat: Mat4,
    blob: Option<&[u8]>,
    out: &mut Vec<ParsedGlbMesh>,
    country_count: &mut usize,
    state_count: &mut usize,
) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_mat * local;

    if let Some(mesh) = node.mesh() {
        let raw_name = node.name().or_else(|| mesh.name()).unwrap_or("");
        let classified = if let Some(id) = raw_name.strip_prefix("STATE_") {
            Some((MeshKind::State, id.to_string()))
        } else if let Some(id) = raw_name.strip_prefix("COUNTRY_") {
            Some((MeshKind::Country, id.to_string()))
        } else if let Some(id) = raw_name.strip_prefix("BORDER_") {
            Some((MeshKind::Border, id.to_string()))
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
                let Some(pos_it) = reader.read_positions() else { continue; };
                let positions: Vec<[f32; 3]> = pos_it.collect();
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

                // Lee COLOR_0 (exportado por trimesh ColorVisuals) para no caer en blanco puro [1,1,1].
                let vertex_rgb = reader
                    .read_colors(0)
                    .and_then(|c| c.into_rgba_f32().next())
                    .map(|rgba| [rgba[0], rgba[1], rgba[2]]);

                let mut interleaved = Vec::with_capacity(positions.len() * 6);
                for (i, pos) in positions.iter().enumerate() {
                    let n = normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
                    interleaved.extend_from_slice(&[pos[0], pos[1], pos[2], n[0], n[1], n[2]]);
                }

                let default_rgb = match kind {
                    MeshKind::State => vertex_rgb.unwrap_or([0.784, 0.831, 0.800]),
                    MeshKind::Country => {
                        let base = vertex_rgb.unwrap_or([0.84, 0.82, 0.77]);
                        country_subtle_tint(base, &id)
                    }
                    MeshKind::Border => vertex_rgb.unwrap_or([0.48, 0.45, 0.41]),
                };

                match kind {
                    MeshKind::State => *state_count += 1,
                    MeshKind::Country => *country_count += 1,
                    MeshKind::Border => {}
                }

                out.push(ParsedGlbMesh {
                    kind,
                    id: id.clone(),
                    interleaved,
                    indices,
                    base_model: world,
                    default_rgb,
                });
            }
        }
    }

    for child in node.children() {
        collect_gltf_node(&child, world, blob, out, country_count, state_count);
    }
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
