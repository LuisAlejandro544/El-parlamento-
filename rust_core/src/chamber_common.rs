//! Lógica, cámara orbital, distribución de escaños y geometría por lotes del Parlamento 3D.
//!
//! Propósito y lógica:
//! - Genera **todos** los asientos reales de la cámara (`lower_house_seats` o `upper_house_seats`)
//!   sin usar personajes `.svg`, listos para renderizarse igual en OpenGL ES 3.0 (`glow`) y
//!   Vulkan 1.1 (`ash 0.38`).
//! - Soporta 4 arquitecturas según el tipo de gobierno del país:
//!     - `Semicircle`: hemiciclo clásico (MEX, ARG, COL, repúblicas presidenciales).
//!     - `Benches`: bancadas enfrentadas (sistemas parlamentarios / Westminster).
//!     - `TieredRows`: filas escalonadas tipo anfiteatro (asambleas grandes).
//!     - `Council`: salón circular compacto (consejos ejecutivos o cámaras reducidas).
//! - Calcula asistencia real (`present_seats / total_seats`, p. ej. `68/70` cuando faltan 2),
//!   color de bancada, indicador de voto nominal y selección táctil (raycast contra AABB).
//! - Dibuja **muñecos 3D low-poly** sentados en cada curul presente sincronizados 1:1 con
//!   los retratos `.svg` mediante `character_appearance::CharacterAppearance`. Las curules
//!   ausentes permanecen vacías (p. ej. `68/70` muestra 2 sillas vacías).
//! - Agrupa la geometría dinámica de pupitres, sillas, placas de voto y diputados por color
//!   cuantizado (`ChamberBatch`) para renderizar cientos de curules con pocos draw calls.

use crate::character_appearance::{BeardStyle, CharacterAppearance, GlassesStyle, HairMeshKind};
use crate::map_common::{lighten_rgb, parse_hex_rgb};
use crate::models::{default_chamber_layout, ActiveBill, GameState, GenderPresentation, Politician};
use glam::{Mat4, Vec3, Vec4};
use serde::Serialize;
use std::collections::HashMap;
use std::f32::consts::PI;

pub const CHAMBER_FOV_DEG: f32 = 42.0;
pub const CHAMBER_NEAR: f32 = 0.5;
pub const CHAMBER_FAR: f32 = 220.0;
pub const MAX_CHAMBER_SEATS: usize = 1000;

/// Arquitectura física del salón parlamentario según el tipo de gobierno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChamberLayoutKind {
    #[default]
    Semicircle,
    Benches,
    TieredRows,
    Council,
}

impl ChamberLayoutKind {
    pub fn from_key(key: &str) -> Self {
        match key.trim().to_lowercase().as_str() {
            "benches" | "westminster" | "parliamentary" => Self::Benches,
            "tiered_rows" | "rows" | "assembly" | "amphitheater" => Self::TieredRows,
            "council" | "circle" | "executive_council" => Self::Council,
            _ => Self::Semicircle,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Semicircle => "semicircle",
            Self::Benches => "benches",
            Self::TieredRows => "tiered_rows",
            Self::Council => "council",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Semicircle => "Hemiciclo",
            Self::Benches => "Bancadas",
            Self::TieredRows => "Anfiteatro",
            Self::Council => "Consejo",
        }
    }
}

/// Representación individual de una curul / escaño físico dentro del salón 3D.
#[derive(Debug, Clone)]
pub struct ChamberSeat {
    pub index: usize,
    pub seat_number: u32,
    pub party_id: String,
    pub party_acronym: String,
    pub party_color: [f32; 3],
    pub party_color_hex: String,
    pub present: bool,
    pub vote_state: String, // "none" | "yes" | "no" | "abstain"
    pub legislator_id: Option<u64>,
    pub legislator_name: String,
    pub state_id: String,
    pub role: String,
    pub seed: u64,
    pub gender: GenderPresentation,
    pub age: u8,
    pub appearance_summary: String,
    pub pos: Vec3,
    pub yaw: f32,
    pub row: u32,
    pub scale: f32,
}

/// Resultado serializable al tocar una curul 3D.
#[derive(Debug, Clone, Serialize)]
pub struct ChamberPickResult {
    pub kind: &'static str, // "seat" | "none"
    pub seat_index: i32,
    pub seat_number: u32,
    pub present: bool,
    pub party_id: String,
    pub party_acronym: String,
    pub legislator_name: String,
    pub state_id: String,
    pub role: String,
    pub vote_state: String,
    pub seed: u64,
    pub gender: String,
    pub age: u8,
    pub appearance_summary: String,
}

/// Resumen enviado a RmlUi para actualizar asistencia, mayoría y votación.
#[derive(Debug, Clone, Serialize)]
pub struct ChamberSyncSummary {
    pub layout: String,
    pub layout_label: String,
    pub government_type: String,
    pub chamber_kind: String,
    pub chamber_name: String,
    pub total_seats: u32,
    pub present_seats: u32,
    pub absent_seats: u32,
    pub majority_required: u32,
    pub active_bill_id: String,
    pub active_bill_title: String,
    pub votes_yes: u32,
    pub votes_no: u32,
    pub votes_abstain: u32,
    pub parliament_dissolved: bool,
}

/// Lote de geometría indexada con color plano uniforme (compatible con shaders de 96 B).
#[derive(Debug, Clone)]
pub struct ChamberBatch {
    pub color: [f32; 3],
    pub interleaved: Vec<f32>, // [px, py, pz, nx, ny, nz]
    pub indices: Vec<u32>,
}

/// Malla modular neutra de una pieza `DEPUTY_*` del avatar 3D low-poly.
#[derive(Debug, Clone)]
pub struct DeputyPartMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl DeputyPartMesh {
    fn from_boxes(boxes: &[([f32; 3], [f32; 3], f32, f32)]) -> Self {
        let mut positions = Vec::with_capacity(boxes.len() * 24);
        let mut normals = Vec::with_capacity(boxes.len() * 24);
        let mut indices = Vec::with_capacity(boxes.len() * 36);
        const FACES: [([f32; 3], [[f32; 3]; 4]); 6] = [
            ([0.0, 0.0, 1.0], [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]]),
            ([0.0, 0.0, -1.0], [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]]),
            ([1.0, 0.0, 0.0], [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5]]),
            ([-1.0, 0.0, 0.0], [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5]]),
            ([0.0, 1.0, 0.0], [[-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]]),
            ([0.0, -1.0, 0.0], [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5]]),
        ];
        for &(size, center, rot_x, rot_y) in boxes {
            let rot = Mat4::from_rotation_y(rot_y) * Mat4::from_rotation_x(rot_x);
            let xf = Mat4::from_translation(Vec3::from_array(center)) * rot;
            let full = xf * Mat4::from_scale(Vec3::from_array(size));
            for (n, corners) in FACES {
                let base_idx = positions.len() as u32;
                let wn = xf.transform_vector3(Vec3::from_array(n)).normalize_or_zero();
                for c in corners {
                    let wp = full.transform_point3(Vec3::from_array(c));
                    positions.push(wp.to_array());
                    normals.push(wn.to_array());
                }
                indices.extend_from_slice(&[
                    base_idx,
                    base_idx + 1,
                    base_idx + 2,
                    base_idx,
                    base_idx + 2,
                    base_idx + 3,
                ]);
            }
        }
        Self { positions, normals, indices }
    }

    fn push_into(&self, batch: &mut ChamberBatch, seat_xf: Mat4, scale: f32) {
        let base_idx = (batch.interleaved.len() / 6) as u32;
        let scaled = seat_xf * Mat4::from_scale(Vec3::splat(scale));
        for (i, pos) in self.positions.iter().enumerate() {
            let wp = scaled.transform_point3(Vec3::from_array(*pos));
            let n = self.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
            let wn = seat_xf.transform_vector3(Vec3::from_array(n)).normalize_or_zero();
            batch.interleaved.extend_from_slice(&[wp.x, wp.y, wp.z, wn.x, wn.y, wn.z]);
        }
        for idx in &self.indices {
            batch.indices.push(base_idx + idx);
        }
    }
}

/// Biblioteca de piezas 3D low-poly (`deputy_parts.glb` de Python o respaldo puro en Rust).
#[derive(Debug, Clone)]
pub struct DeputyPartLibrary {
    pub parts: HashMap<String, DeputyPartMesh>,
    pub loaded_from_glb: bool,
}

impl Default for DeputyPartLibrary {
    fn default() -> Self {
        Self::procedural_fallback()
    }
}

impl DeputyPartLibrary {
    /// Mallas base idénticas en coordenadas a `tools/build_deputy_glb.py` para pruebas
    /// sin archivo `.glb` o arranque instantáneo antes de leer assets.
    pub fn procedural_fallback() -> Self {
        let mut parts = HashMap::new();
        parts.insert("DEPUTY_TORSO".into(), DeputyPartMesh::from_boxes(&[([0.46, 0.46, 0.25], [0.0, 0.69, -0.12], 0.0, 0.0)]));
        parts.insert("DEPUTY_SHIRT".into(), DeputyPartMesh::from_boxes(&[([0.16, 0.26, 0.06], [0.0, 0.78, -0.005], 0.0, 0.0)]));
        parts.insert("DEPUTY_TIE".into(), DeputyPartMesh::from_boxes(&[
            ([0.06, 0.20, 0.03], [0.0, 0.74, 0.025], 0.0, 0.0),
            ([0.08, 0.06, 0.035], [0.0, 0.85, 0.025], 0.0, 0.0),
        ]));
        parts.insert("DEPUTY_ARM_L".into(), DeputyPartMesh::from_boxes(&[([0.11, 0.30, 0.14], [-0.26, 0.69, -0.04], -0.55, 0.0)]));
        parts.insert("DEPUTY_ARM_R".into(), DeputyPartMesh::from_boxes(&[([0.11, 0.30, 0.14], [0.26, 0.69, -0.04], -0.55, 0.0)]));
        parts.insert("DEPUTY_HAND_L".into(), DeputyPartMesh::from_boxes(&[([0.09, 0.06, 0.10], [-0.20, 0.72, 0.16], 0.0, 0.0)]));
        parts.insert("DEPUTY_HAND_R".into(), DeputyPartMesh::from_boxes(&[([0.09, 0.06, 0.10], [0.20, 0.72, 0.16], 0.0, 0.0)]));
        parts.insert("DEPUTY_NECK".into(), DeputyPartMesh::from_boxes(&[([0.13, 0.11, 0.13], [0.0, 0.96, -0.11], 0.0, 0.0)]));
        parts.insert("DEPUTY_HEAD".into(), DeputyPartMesh::from_boxes(&[([0.30, 0.35, 0.30], [0.0, 1.15, -0.10], 0.0, 0.0)]));
        parts.insert("DEPUTY_HAIR_SHORT".into(), DeputyPartMesh::from_boxes(&[
            ([0.31, 0.11, 0.30], [0.0, 1.29, -0.11], 0.0, 0.0),
            ([0.31, 0.14, 0.12], [0.0, 1.20, -0.22], 0.0, 0.0),
        ]));
        parts.insert("DEPUTY_HAIR_PARTED".into(), DeputyPartMesh::from_boxes(&[
            ([0.32, 0.12, 0.31], [0.01, 1.29, -0.10], 0.0, 0.08),
            ([0.30, 0.15, 0.12], [0.0, 1.20, -0.22], 0.0, 0.0),
            ([0.16, 0.06, 0.10], [0.08, 1.29, 0.01], 0.0, 0.0),
        ]));
        parts.insert("DEPUTY_HAIR_LONG".into(), DeputyPartMesh::from_boxes(&[
            ([0.33, 0.12, 0.32], [0.0, 1.29, -0.11], 0.0, 0.0),
            ([0.34, 0.42, 0.13], [0.0, 1.07, -0.23], 0.0, 0.0),
            ([0.08, 0.30, 0.14], [-0.16, 1.09, -0.13], 0.0, 0.0),
            ([0.08, 0.30, 0.14], [0.16, 1.09, -0.13], 0.0, 0.0),
        ]));
        parts.insert("DEPUTY_HAIR_BOB".into(), DeputyPartMesh::from_boxes(&[
            ([0.33, 0.12, 0.32], [0.0, 1.29, -0.11], 0.0, 0.0),
            ([0.34, 0.25, 0.14], [0.0, 1.15, -0.22], 0.0, 0.0),
            ([0.08, 0.19, 0.15], [-0.16, 1.14, -0.12], 0.0, 0.0),
            ([0.08, 0.19, 0.15], [0.16, 1.14, -0.12], 0.0, 0.0),
        ]));
        parts.insert("DEPUTY_HAIR_BUN".into(), DeputyPartMesh::from_boxes(&[
            ([0.31, 0.12, 0.29], [0.0, 1.28, -0.11], 0.0, 0.0),
            ([0.16, 0.15, 0.16], [0.0, 1.32, -0.27], 0.0, 0.0),
        ]));
        parts.insert("DEPUTY_HAIR_SIDES".into(), DeputyPartMesh::from_boxes(&[
            ([0.08, 0.12, 0.18], [-0.14, 1.17, -0.13], 0.0, 0.0),
            ([0.08, 0.12, 0.18], [0.14, 1.17, -0.13], 0.0, 0.0),
            ([0.28, 0.12, 0.10], [0.0, 1.16, -0.23], 0.0, 0.0),
        ]));
        parts.insert("DEPUTY_BEARD_FULL".into(), DeputyPartMesh::from_boxes(&[([0.25, 0.13, 0.12], [0.0, 1.04, 0.005], 0.0, 0.0)]));
        parts.insert("DEPUTY_BEARD_GOATEE".into(), DeputyPartMesh::from_boxes(&[([0.12, 0.09, 0.09], [0.0, 1.02, 0.025], 0.0, 0.0)]));
        parts.insert("DEPUTY_GLASSES".into(), DeputyPartMesh::from_boxes(&[
            ([0.10, 0.055, 0.03], [-0.065, 1.16, 0.055], 0.0, 0.0),
            ([0.10, 0.055, 0.03], [0.065, 1.16, 0.055], 0.0, 0.0),
            ([0.05, 0.02, 0.025], [0.0, 1.165, 0.055], 0.0, 0.0),
        ]));
        Self { parts, loaded_from_glb: false }
    }

    pub fn get(&self, name: &str) -> Option<&DeputyPartMesh> {
        self.parts.get(name)
    }
}

/// Cámara orbital interactiva dedicada al salón legislativo 3D.
#[derive(Debug, Clone)]
pub struct ChamberCamera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub tilt_3d: bool,
}

impl Default for ChamberCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 0.9, -4.8),
            yaw: 0.0,
            pitch: 38.0_f32.to_radians(),
            distance: 28.0,
            tilt_3d: true,
        }
    }
}

impl ChamberCamera {
    pub fn focus_default(&mut self, layout: ChamberLayoutKind) {
        self.yaw = 0.0;
        self.tilt_3d = true;
        self.pitch = 38.0_f32.to_radians();
        match layout {
            ChamberLayoutKind::Semicircle => {
                self.target = Vec3::new(0.0, 1.0, -5.2);
                self.distance = 29.0;
            }
            ChamberLayoutKind::Benches => {
                self.target = Vec3::new(0.0, 0.9, -1.0);
                self.distance = 28.0;
                self.yaw = 0.34;
                self.pitch = 40.0_f32.to_radians();
            }
            ChamberLayoutKind::TieredRows => {
                self.target = Vec3::new(0.0, 1.1, -6.5);
                self.distance = 31.0;
            }
            ChamberLayoutKind::Council => {
                self.target = Vec3::new(0.0, 0.8, 0.0);
                self.distance = 23.0;
                self.pitch = 42.0_f32.to_radians();
            }
        }
    }

    pub fn toggle_tilt(&mut self) -> bool {
        self.tilt_3d = !self.tilt_3d;
        self.pitch = if self.tilt_3d {
            38.0_f32.to_radians()
        } else {
            78.0_f32.to_radians()
        };
        self.tilt_3d
    }

    pub fn zoom_by(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.01 {
            self.distance = (self.distance / factor).clamp(10.0, 62.0);
        }
    }

    pub fn orbit_pixels(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw - dx * 0.0065).clamp(-PI * 0.95, PI * 0.95);
        self.pitch = (self.pitch + dy * 0.0055).clamp(0.28, 1.42);
        self.tilt_3d = self.pitch < 1.15;
    }

    pub fn eye_position(&self) -> Vec3 {
        let horiz = self.distance * self.pitch.cos();
        let y = self.distance * self.pitch.sin();
        let x = horiz * self.yaw.sin();
        let z = horiz * self.yaw.cos();
        self.target + Vec3::new(x, y, z)
    }

    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye_position(), self.target, Vec3::Y)
    }

    pub fn proj_matrix(&self, viewport_w: f32, viewport_h: f32) -> Mat4 {
        let aspect = (viewport_w / viewport_h.max(1.0)).max(0.2);
        Mat4::perspective_rh_gl(CHAMBER_FOV_DEG.to_radians(), aspect, CHAMBER_NEAR, CHAMBER_FAR)
    }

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
}

/// Estado lógico compartido del Parlamento 3D (independiente de GLES3/Vulkan).
#[derive(Debug)]
pub struct ChamberLogicState {
    pub layout: ChamberLayoutKind,
    pub layout_override: Option<ChamberLayoutKind>,
    pub government_type: String,
    pub chamber_kind: String, // "lower" | "upper"
    pub chamber_name: String,
    pub camera: ChamberCamera,
    pub seats: Vec<ChamberSeat>,
    pub total_seats: u32,
    pub present_seats: u32,
    pub absent_seats: u32,
    pub selected_seat: Option<usize>,
    pub active_bill_id: String,
    pub active_bill_title: String,
    pub votes_yes: u32,
    pub votes_no: u32,
    pub votes_abstain: u32,
    pub parliament_dissolved: bool,
    pub geometry_revision: u64,
    pub deputy_parts: DeputyPartLibrary,
}

impl Default for ChamberLogicState {
    fn default() -> Self {
        Self::new()
    }
}

impl ChamberLogicState {
    pub fn new() -> Self {
        let mut cam = ChamberCamera::default();
        cam.focus_default(ChamberLayoutKind::Semicircle);
        Self {
            layout: ChamberLayoutKind::Semicircle,
            layout_override: None,
            government_type: "presidential_republic".to_string(),
            chamber_kind: "lower".to_string(),
            chamber_name: "Cámara Baja".to_string(),
            camera: cam,
            seats: Vec::new(),
            total_seats: 0,
            present_seats: 0,
            absent_seats: 0,
            selected_seat: None,
            active_bill_id: String::new(),
            active_bill_title: String::new(),
            votes_yes: 0,
            votes_no: 0,
            votes_abstain: 0,
            parliament_dissolved: false,
            geometry_revision: 1,
            deputy_parts: DeputyPartLibrary::procedural_fallback(),
        }
    }

    pub fn summary(&self) -> ChamberSyncSummary {
        ChamberSyncSummary {
            layout: self.layout.key().to_string(),
            layout_label: self.layout.label().to_string(),
            government_type: self.government_type.clone(),
            chamber_kind: self.chamber_kind.clone(),
            chamber_name: self.chamber_name.clone(),
            total_seats: self.total_seats,
            present_seats: self.present_seats,
            absent_seats: self.absent_seats,
            majority_required: if self.total_seats == 0 {
                0
            } else {
                (self.total_seats / 2) + 1
            },
            active_bill_id: self.active_bill_id.clone(),
            active_bill_title: self.active_bill_title.clone(),
            votes_yes: self.votes_yes,
            votes_no: self.votes_no,
            votes_abstain: self.votes_abstain,
            parliament_dissolved: self.parliament_dissolved,
        }
    }

    /// Reconstruye todas las curules reales desde el estado actual de simulación.
    pub fn sync_from_game(
        &mut self,
        state: &GameState,
        chamber_kind: &str,
        bill_id: Option<&str>,
    ) -> ChamberSyncSummary {
        let prev_layout = self.layout;
        self.government_type = if state.country.government_type.trim().is_empty() {
            "presidential_republic".to_string()
        } else {
            state.country.government_type.clone()
        };
        let derived_key = if state.country.chamber_layout.trim().is_empty() {
            default_chamber_layout(&self.government_type)
        } else {
            state.country.chamber_layout.as_str()
        };
        self.layout = self
            .layout_override
            .unwrap_or_else(|| ChamberLayoutKind::from_key(derived_key));

        let is_upper = chamber_kind.eq_ignore_ascii_case("upper");
        self.chamber_kind = if is_upper { "upper" } else { "lower" }.to_string();
        self.chamber_name = if is_upper {
            state.country.upper_house_name.clone()
        } else {
            state.country.lower_house_name.clone()
        };
        self.parliament_dissolved = state.parliament_dissolved;

        if state.parliament_dissolved {
            self.total_seats = 0;
            self.present_seats = 0;
            self.absent_seats = 0;
            self.seats.clear();
            self.selected_seat = None;
            self.active_bill_id.clear();
            self.active_bill_title.clear();
            self.votes_yes = 0;
            self.votes_no = 0;
            self.votes_abstain = 0;
            if prev_layout != self.layout {
                self.camera.focus_default(self.layout);
            }
            self.geometry_revision = self.geometry_revision.wrapping_add(1);
            return self.summary();
        }

        let target_total = if is_upper {
            state.country.upper_house_seats
        } else {
            state.country.lower_house_seats
        }
        .clamp(1, MAX_CHAMBER_SEATS as u32);

        // Ordena partidos por eje económico izquierda->derecha para bancadas coherentes.
        let mut party_order: Vec<(String, String, [f32; 3], String, u32, f32)> = state
            .parties
            .iter()
            .map(|p| {
                let seats = if is_upper { p.upper_seats } else { p.lower_seats };
                (
                    p.id.clone(),
                    p.acronym.clone(),
                    parse_hex_rgb(&p.color_hex, [0.35, 0.40, 0.46]),
                    p.color_hex.clone(),
                    seats,
                    p.ideology.economic,
                )
            })
            .collect();
        party_order.sort_by(|a, b| a.5.partial_cmp(&b.5).unwrap_or(std::cmp::Ordering::Equal));

        let mut assigned_parties: Vec<(String, String, [f32; 3], String)> =
            Vec::with_capacity(target_total as usize);
        for (pid, ac, rgb, hex, count, _) in &party_order {
            for _ in 0..*count {
                if assigned_parties.len() >= target_total as usize {
                    break;
                }
                assigned_parties.push((pid.clone(), ac.clone(), *rgb, hex.clone()));
            }
        }
        if assigned_parties.is_empty() {
            assigned_parties.push((
                "IND".to_string(),
                "IND".to_string(),
                [0.46, 0.51, 0.56],
                "#75828F".to_string(),
            ));
        }
        let fallback_party = assigned_parties.last().cloned().unwrap();
        while assigned_parties.len() < target_total as usize {
            assigned_parties.push(fallback_party.clone());
        }

        // Agrupa legisladores conocidos por partido para nombrar escaños reales.
        let mut legs_by_party: HashMap<&str, Vec<&Politician>> = HashMap::new();
        for leg in &state.legislators {
            if is_upper && leg.chamber != state.country.upper_house_name {
                continue;
            }
            if !is_upper && leg.chamber != state.country.lower_house_name {
                continue;
            }
            legs_by_party.entry(leg.party_id.as_str()).or_default().push(leg);
        }
        let mut party_leg_cursor: HashMap<String, usize> = HashMap::new();

        // Selecciona el proyecto activo para reflejar votos en las placas de cada curul.
        let active_bill: Option<&ActiveBill> = bill_id
            .filter(|id| !id.is_empty())
            .and_then(|id| state.active_bills.iter().find(|b| b.id == id))
            .or_else(|| state.active_bills.first());

        let mut vote_by_leg: HashMap<u64, &str> = HashMap::new();
        let mut vote_ratio_by_party: HashMap<String, (f32, f32)> = HashMap::new();
        if let Some(bill) = active_bill {
            self.active_bill_id = bill.id.clone();
            self.active_bill_title = bill.title.clone();
            self.votes_yes = bill.votes_yes;
            self.votes_no = bill.votes_no;
            self.votes_abstain = bill.votes_abstain;
            for lv in &bill.legislator_votes {
                vote_by_leg.insert(lv.politician_id, lv.choice.as_str());
            }
            let total_v = (bill.votes_yes + bill.votes_no + bill.votes_abstain) as f32;
            let yes_share = if total_v > 0.0 {
                bill.votes_yes as f32 / total_v
            } else {
                (bill.projected_yes_pct / 100.0).clamp(0.0, 1.0)
            };
            let abstain_share = if total_v > 0.0 {
                bill.votes_abstain as f32 / total_v
            } else {
                0.06
            };
            for p in &state.parties {
                let dist = p.ideology.distance(&bill.ideology);
                let align = (1.0 - dist).clamp(0.0, 1.0);
                let py = (yes_share * 0.55 + align * 0.45).clamp(0.05, 0.96);
                let pa = abstain_share.clamp(0.02, 0.14);
                vote_ratio_by_party.insert(p.id.clone(), (py, pa));
            }
        } else {
            self.active_bill_id.clear();
            self.active_bill_title.clear();
            self.votes_yes = 0;
            self.votes_no = 0;
            self.votes_abstain = 0;
        }

        let slots = compute_seat_slots(self.layout, target_total as usize);
        let mut seats = Vec::with_capacity(slots.len());
        let mut present_count = 0u32;

        for (i, slot) in slots.into_iter().enumerate() {
            let (pid, ac, color, color_hex) = &assigned_parties[i];
            let cursor = party_leg_cursor.entry(pid.clone()).or_insert(0);
            let leg_opt = legs_by_party
                .get(pid.as_str())
                .and_then(|list| list.get(*cursor).copied());
            if leg_opt.is_some() {
                *cursor += 1;
            }

            // Asistencia determinista por semilla + día (aprox. 95–98% presentes; p.ej. 68/70).
            let att_hash = splitmix64(
                state
                    .seed
                    .wrapping_add(state.day.wrapping_mul(31))
                    .wrapping_add((i as u64).wrapping_mul(131))
                    .wrapping_add(if is_upper { 997 } else { 17 }),
            );
            let present = (att_hash % 100) >= 3; // ~97% presentes, ~3% ausentes ese día
            if present {
                present_count += 1;
            }

            let vote_state = if !present || active_bill.is_none() {
                "none".to_string()
            } else if let Some(leg) = leg_opt {
                if let Some(choice) = vote_by_leg.get(&leg.id) {
                    (*choice).to_string()
                } else {
                    classify_seat_vote(att_hash, vote_ratio_by_party.get(pid).copied())
                }
            } else {
                classify_seat_vote(att_hash, vote_ratio_by_party.get(pid).copied())
            };

            let (legislator_id, legislator_name, state_id, role, seed, gender, age) = match leg_opt
            {
                Some(leg) => (
                    Some(leg.id),
                    leg.full_name.clone(),
                    leg.state_id.clone(),
                    leg.role.clone(),
                    leg.seed,
                    leg.gender,
                    leg.age,
                ),
                None => {
                    let seat_seed = splitmix64(
                        state
                            .seed
                            .wrapping_add((i as u64).wrapping_mul(7919))
                            .wrapping_add(pid.bytes().fold(17u64, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64)))
                            .wrapping_add(if is_upper { 0x51A1 } else { 0x2027 }),
                    );
                    let gender = match seat_seed % 10 {
                        0..=4 => GenderPresentation::Masculine,
                        5..=8 => GenderPresentation::Feminine,
                        _ => GenderPresentation::Neutral,
                    };
                    let age = 28 + ((seat_seed >> 8) % 42) as u8;
                    (
                        None,
                        format!("{} #{}", if is_upper { "Senador" } else { "Diputado" }, i + 1),
                        String::new(),
                        if is_upper {
                            "Senador de Bancada".to_string()
                        } else {
                            "Diputado de Bancada".to_string()
                        },
                        seat_seed,
                        gender,
                        age,
                    )
                }
            };
            let appearance_summary = CharacterAppearance::from_params(seed, gender, age, color_hex)
                .summary_label();

            seats.push(ChamberSeat {
                index: i,
                seat_number: (i + 1) as u32,
                party_id: pid.clone(),
                party_acronym: ac.clone(),
                party_color: *color,
                party_color_hex: color_hex.clone(),
                present,
                vote_state,
                legislator_id,
                legislator_name,
                state_id,
                role,
                seed,
                gender,
                age,
                appearance_summary,
                pos: slot.pos,
                yaw: slot.yaw,
                row: slot.row,
                scale: slot.scale,
            });
        }

        self.total_seats = seats.len() as u32;
        self.present_seats = present_count;
        self.absent_seats = self.total_seats.saturating_sub(present_count);
        self.seats = seats;
        if let Some(sel) = self.selected_seat {
            if sel >= self.seats.len() {
                self.selected_seat = None;
            }
        }
        if prev_layout != self.layout {
            self.camera.focus_default(self.layout);
        }
        self.geometry_revision = self.geometry_revision.wrapping_add(1);
        self.summary()
    }

    pub fn set_layout_override(&mut self, layout_key: &str) {
        if layout_key.trim().is_empty() || layout_key.eq_ignore_ascii_case("auto") {
            self.layout_override = None;
        } else {
            let kind = ChamberLayoutKind::from_key(layout_key);
            self.layout_override = Some(kind);
            self.layout = kind;
            self.camera.focus_default(kind);
        }
        self.geometry_revision = self.geometry_revision.wrapping_add(1);
    }

    /// Selecciona el asiento más cercano intersectado por el rayo táctil `(px, py)`.
    pub fn pick_at(&mut self, px: f32, py: f32, vp_w: f32, vp_h: f32) -> ChamberPickResult {
        let (origin, dir) = self.camera.screen_to_ray(px, py, vp_w, vp_h);
        let mut best_idx: Option<usize> = None;
        let mut best_t = f32::INFINITY;

        for seat in &self.seats {
            let half = 0.56 * seat.scale.max(0.45);
            let min = Vec3::new(seat.pos.x - half, seat.pos.y, seat.pos.z - half);
            let max = Vec3::new(seat.pos.x + half, seat.pos.y + 1.55 * seat.scale.max(0.65), seat.pos.z + half);
            if let Some(t) = ray_aabb(origin, dir, min, max) {
                if t > 0.0 && t < best_t {
                    best_t = t;
                    best_idx = Some(seat.index);
                }
            }
        }

        self.selected_seat = best_idx;
        if best_idx.is_some() {
            self.geometry_revision = self.geometry_revision.wrapping_add(1);
        }

        if let Some(idx) = best_idx {
            let s = &self.seats[idx];
            let gender_str = match s.gender {
                GenderPresentation::Masculine => "Masculine",
                GenderPresentation::Feminine => "Feminine",
                GenderPresentation::Neutral => "Neutral",
            };
            ChamberPickResult {
                kind: "seat",
                seat_index: s.index as i32,
                seat_number: s.seat_number,
                present: s.present,
                party_id: s.party_id.clone(),
                party_acronym: s.party_acronym.clone(),
                legislator_name: s.legislator_name.clone(),
                state_id: s.state_id.clone(),
                role: s.role.clone(),
                vote_state: s.vote_state.clone(),
                seed: s.seed,
                gender: gender_str.to_string(),
                age: s.age,
                appearance_summary: s.appearance_summary.clone(),
            }
        } else {
            ChamberPickResult {
                kind: "none",
                seat_index: -1,
                seat_number: 0,
                present: false,
                party_id: String::new(),
                party_acronym: String::new(),
                legislator_name: String::new(),
                state_id: String::new(),
                role: String::new(),
                vote_state: "none".to_string(),
                seed: 0,
                gender: "Neutral".to_string(),
                age: 0,
                appearance_summary: String::new(),
            }
        }
    }

    /// Sustituye las piezas low-poly por las cargadas desde `deputy_parts.glb` (Python).
    #[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
    pub fn load_deputy_parts_glb(&mut self, bytes: &[u8]) -> Result<usize, String> {
        let loaded = load_deputy_glb_parts(bytes)?;
        let count = loaded.len();
        if count == 0 {
            return Err("El archivo deputy_parts.glb no contiene nodos DEPUTY_*.".to_string());
        }
        self.deputy_parts.parts = loaded;
        self.deputy_parts.loaded_from_glb = true;
        self.geometry_revision = self.geometry_revision.wrapping_add(1);
        Ok(count)
    }

    /// Construye todos los lotes de geometría de pupitres, sillas y etiquetas de voto.
    pub fn build_seat_batches(&self) -> Vec<ChamberBatch> {
        let mut buckets: HashMap<[u8; 3], ChamberBatch> = HashMap::new();
        let desk_col = parse_hex_rgb("#F7F5F0", [0.96, 0.95, 0.92]);
        let desk_trim = parse_hex_rgb("#C9C2B3", [0.78, 0.76, 0.70]);
        let absent_col = parse_hex_rgb("#B5B0A4", [0.71, 0.69, 0.64]);
        let yes_col = parse_hex_rgb("#2E6F4E", [0.18, 0.44, 0.31]);
        let no_col = parse_hex_rgb("#9B2C2C", [0.61, 0.17, 0.17]);
        let abs_col = parse_hex_rgb("#77838F", [0.47, 0.51, 0.56]);
        let sel_col = parse_hex_rgb("#B76E22", [0.72, 0.43, 0.13]);

        for seat in &self.seats {
            let is_sel = self.selected_seat == Some(seat.index);
            let s = seat.scale.clamp(0.42, 1.15);
            let rot = Mat4::from_rotation_y(seat.yaw);
            let base = Mat4::from_translation(seat.pos) * rot;

            // Pupitre / escritorio delantero
            push_transformed_box(
                get_batch(&mut buckets, desk_col),
                base * Mat4::from_translation(Vec3::new(0.0, 0.34 * s, 0.34 * s)),
                Vec3::new(0.86 * s, 0.66 * s, 0.34 * s),
            );
            push_transformed_box(
                get_batch(&mut buckets, desk_trim),
                base * Mat4::from_translation(Vec3::new(0.0, 0.68 * s, 0.34 * s)),
                Vec3::new(0.92 * s, 0.06 * s, 0.40 * s),
            );

            // Base de la silla + respaldo coloreado por bancada (o neutro si está ausente).
            let seat_rgb = if is_sel {
                sel_col
            } else if seat.present {
                seat.party_color
            } else {
                absent_col
            };
            push_transformed_box(
                get_batch(&mut buckets, if seat.present { lighten_rgb(seat_rgb, 0.06) } else { absent_col }),
                base * Mat4::from_translation(Vec3::new(0.0, 0.24 * s, -0.14 * s)),
                Vec3::new(0.58 * s, 0.40 * s, 0.46 * s),
            );
            let back_h = if seat.present { 0.68 * s } else { 0.48 * s };
            push_transformed_box(
                get_batch(&mut buckets, seat_rgb),
                base * Mat4::from_translation(Vec3::new(0.0, 0.44 * s + back_h * 0.45, -0.34 * s)),
                Vec3::new(0.60 * s, back_h, 0.14 * s),
            );

            // Marcador compacto de presencia / voto sobre el frente del pupitre.
            if is_sel {
                push_transformed_box(
                    get_batch(&mut buckets, sel_col),
                    base * Mat4::from_translation(Vec3::new(0.0, 0.78 * s, 0.34 * s)),
                    Vec3::new(0.72 * s, 0.12 * s, 0.22 * s),
                );
            } else if seat.present {
                let tag_col = match seat.vote_state.as_str() {
                    "yes" => yes_col,
                    "no" => no_col,
                    "abstain" => abs_col,
                    _ => seat.party_color,
                };
                push_transformed_box(
                    get_batch(&mut buckets, tag_col),
                    base * Mat4::from_translation(Vec3::new(0.0, 0.48 * s, 0.53 * s)),
                    Vec3::new(0.32 * s, 0.22 * s, 0.06 * s),
                );
            }

            // Muñeco 3D low-poly sentado 1:1 con el retrato .svg del diputado.
            // Si el escaño está ausente (`!seat.present`), la silla queda vacía.
            if seat.present {
                self.push_deputy_avatar(&mut buckets, seat, base, s);
            }
        }

        let mut out: Vec<ChamberBatch> = buckets.into_values().collect();
        out.sort_by(|a, b| b.indices.len().cmp(&a.indices.len()));
        out
    }

    /// Añade las piezas 3D low-poly de un diputado sentado usando su `CharacterAppearance`.
    /// Cuantiza colores (paso 8) para mantener un número reducido de draw calls en móvil.
    fn push_deputy_avatar(
        &self,
        buckets: &mut HashMap<[u8; 3], ChamberBatch>,
        seat: &ChamberSeat,
        seat_xf: Mat4,
        scale: f32,
    ) {
        let app = CharacterAppearance::from_params(
            seat.seed,
            seat.gender,
            seat.age,
            &seat.party_color_hex,
        );
        let skin = parse_hex_rgb(&app.skin_hex, [0.85, 0.65, 0.50]);
        let skin_shadow = parse_hex_rgb(&app.skin_shadow_hex, [0.72, 0.54, 0.40]);
        let hair = parse_hex_rgb(&app.hair_hex, [0.18, 0.14, 0.12]);
        let suit = parse_hex_rgb(&app.suit_hex, [0.17, 0.23, 0.28]);
        let suit_shadow = parse_hex_rgb(&app.suit_shadow_hex, [0.13, 0.18, 0.22]);
        let shirt = parse_hex_rgb(&app.shirt_hex, [0.94, 0.94, 0.92]);
        let tie = parse_hex_rgb(&app.accent_hex, seat.party_color);
        let glasses_col = parse_hex_rgb("#22252A", [0.13, 0.15, 0.16]);

        let push = |buckets: &mut HashMap<[u8; 3], ChamberBatch>, name: &str, col: [f32; 3]| {
            if let Some(part) = self.deputy_parts.get(name) {
                part.push_into(get_batch_quantized(buckets, col, 8), seat_xf, scale);
            }
        };

        push(buckets, "DEPUTY_TORSO", suit);
        push(buckets, "DEPUTY_SHIRT", shirt);
        if app.has_tie {
            push(buckets, "DEPUTY_TIE", tie);
        }
        push(buckets, "DEPUTY_ARM_L", suit_shadow);
        push(buckets, "DEPUTY_ARM_R", suit_shadow);
        push(buckets, "DEPUTY_HAND_L", skin);
        push(buckets, "DEPUTY_HAND_R", skin);
        push(buckets, "DEPUTY_NECK", skin_shadow);
        push(buckets, "DEPUTY_HEAD", skin);

        let hair_node = match app.hair_mesh_kind() {
            HairMeshKind::Short => "DEPUTY_HAIR_SHORT",
            HairMeshKind::Parted => "DEPUTY_HAIR_PARTED",
            HairMeshKind::Long => "DEPUTY_HAIR_LONG",
            HairMeshKind::Bob => "DEPUTY_HAIR_BOB",
            HairMeshKind::Bun => "DEPUTY_HAIR_BUN",
            HairMeshKind::Sides => "DEPUTY_HAIR_SIDES",
        };
        push(buckets, hair_node, hair);

        match app.beard {
            BeardStyle::Full => push(buckets, "DEPUTY_BEARD_FULL", hair),
            BeardStyle::Goatee => push(buckets, "DEPUTY_BEARD_GOATEE", hair),
            BeardStyle::Stubble | BeardStyle::None => {}
        }

        if app.glasses != GlassesStyle::None {
            push(buckets, "DEPUTY_GLASSES", glasses_col);
        }
    }

    /// Genera una sala arquitectónica de respaldo en Rust si el `.glb` de Python aún no está cargado.
    pub fn build_fallback_room_batches(&self) -> Vec<ChamberBatch> {
        let mut buckets: HashMap<[u8; 3], ChamberBatch> = HashMap::new();
        let floor = parse_hex_rgb("#E8E4DA", [0.91, 0.89, 0.85]);
        let navy = parse_hex_rgb("#1F3448", [0.12, 0.20, 0.28]);
        let brass = parse_hex_rgb("#B76E22", [0.72, 0.43, 0.13]);

        match self.layout {
            ChamberLayoutKind::Semicircle => {
                push_transformed_box(
                    get_batch(&mut buckets, floor),
                    Mat4::from_translation(Vec3::new(0.0, -0.18, -3.5)),
                    Vec3::new(42.0, 0.36, 32.0),
                );
                push_transformed_box(
                    get_batch(&mut buckets, navy),
                    Mat4::from_translation(Vec3::new(0.0, 0.65, 2.0)),
                    Vec3::new(4.8, 1.0, 1.1),
                );
                push_transformed_box(
                    get_batch(&mut buckets, brass),
                    Mat4::from_translation(Vec3::new(0.0, 1.18, 2.0)),
                    Vec3::new(5.0, 0.12, 1.2),
                );
            }
            ChamberLayoutKind::Benches => {
                push_transformed_box(
                    get_batch(&mut buckets, floor),
                    Mat4::from_translation(Vec3::new(0.0, -0.18, 0.0)),
                    Vec3::new(30.0, 0.36, 34.0),
                );
                push_transformed_box(
                    get_batch(&mut buckets, navy),
                    Mat4::from_translation(Vec3::new(0.0, 0.45, 1.2)),
                    Vec3::new(2.2, 0.85, 4.6),
                );
                push_transformed_box(
                    get_batch(&mut buckets, brass),
                    Mat4::from_translation(Vec3::new(0.0, 0.90, 1.2)),
                    Vec3::new(2.3, 0.10, 4.7),
                );
            }
            ChamberLayoutKind::TieredRows => {
                push_transformed_box(
                    get_batch(&mut buckets, floor),
                    Mat4::from_translation(Vec3::new(0.0, -0.18, -3.5)),
                    Vec3::new(36.0, 0.36, 32.0),
                );
                push_transformed_box(
                    get_batch(&mut buckets, navy),
                    Mat4::from_translation(Vec3::new(0.0, 0.65, 2.2)),
                    Vec3::new(7.2, 1.0, 1.1),
                );
                push_transformed_box(
                    get_batch(&mut buckets, brass),
                    Mat4::from_translation(Vec3::new(0.0, 1.18, 2.2)),
                    Vec3::new(7.4, 0.12, 1.2),
                );
            }
            ChamberLayoutKind::Council => {
                push_transformed_box(
                    get_batch(&mut buckets, floor),
                    Mat4::from_translation(Vec3::new(0.0, -0.18, 0.0)),
                    Vec3::new(28.0, 0.36, 28.0),
                );
                push_transformed_box(
                    get_batch(&mut buckets, navy),
                    Mat4::from_translation(Vec3::new(0.0, 0.50, 0.0)),
                    Vec3::new(2.8, 0.95, 2.8),
                );
                push_transformed_box(
                    get_batch(&mut buckets, brass),
                    Mat4::from_translation(Vec3::new(0.0, 1.00, 0.0)),
                    Vec3::new(2.9, 0.10, 2.9),
                );
            }
        }
        buckets.into_values().collect()
    }
}

struct SeatSlot {
    pos: Vec3,
    yaw: f32,
    row: u32,
    scale: f32,
}

fn compute_seat_slots(layout: ChamberLayoutKind, total: usize) -> Vec<SeatSlot> {
    if total == 0 {
        return Vec::new();
    }
    match layout {
        ChamberLayoutKind::Semicircle => layout_semicircle(total),
        ChamberLayoutKind::Benches => layout_benches(total),
        ChamberLayoutKind::TieredRows => layout_tiered_rows(total),
        ChamberLayoutKind::Council => layout_council(total),
    }
}

fn layout_semicircle(total: usize) -> Vec<SeatSlot> {
    let rows = if total <= 48 {
        4
    } else if total <= 120 {
        5
    } else if total <= 260 {
        7
    } else {
        9
    };
    let inner_r = 6.1_f32;
    let row_step = 1.48_f32;
    let sum_r: f32 = (0..rows).map(|r| inner_r + r as f32 * row_step).sum();

    let mut row_caps = Vec::with_capacity(rows);
    let mut assigned = 0usize;
    for r in 0..rows {
        let rad = inner_r + r as f32 * row_step;
        let cap = if r == rows - 1 {
            total.saturating_sub(assigned)
        } else {
            ((total as f32) * (rad / sum_r)).round().max(1.0) as usize
        };
        let clamped = cap.min(total.saturating_sub(assigned));
        row_caps.push(clamped);
        assigned += clamped;
    }

    let mut slots = Vec::with_capacity(total);
    let seat_scale = if total > 320 {
        0.54
    } else if total > 180 {
        0.68
    } else if total > 90 {
        0.82
    } else {
        0.96
    };

    for (r, count) in row_caps.into_iter().enumerate() {
        if count == 0 {
            continue;
        }
        let rad = inner_r + r as f32 * row_step;
        let y = 0.08 + r as f32 * 0.24;
        for i in 0..count {
            let t = if count == 1 {
                0.5
            } else {
                i as f32 / (count - 1) as f32
            };
            // Izquierda -> derecha (igual que la orientación del hemiciclo clásico).
            let angle = PI * (0.94 - 0.88 * t);
            let x = rad * angle.cos();
            let z = -rad * angle.sin();
            // Mira hacia el estrado central (0, y, 2.0).
            let dx = 0.0 - x;
            let dz = 2.0 - z;
            let yaw = dx.atan2(dz);
            slots.push(SeatSlot {
                pos: Vec3::new(x, y, z),
                yaw,
                row: r as u32,
                scale: seat_scale,
            });
        }
    }
    // Orden angular izquierda -> derecha para agrupar bancadas en cuñas limpias.
    slots.sort_by(|a, b| {
        let aa = (-a.pos.z).atan2(a.pos.x);
        let ab = (-b.pos.z).atan2(b.pos.x);
        ab.partial_cmp(&aa).unwrap_or(std::cmp::Ordering::Equal)
    });
    slots
}

fn layout_benches(total: usize) -> Vec<SeatSlot> {
    let half_left = total.div_ceil(2);
    let half_right = total - half_left;
    let rows_per_side = if total <= 80 {
        4
    } else if total <= 220 {
        5
    } else {
        6
    };
    let seat_scale = if total > 300 {
        0.58
    } else if total > 150 {
        0.72
    } else {
        0.90
    };
    let mut slots = Vec::with_capacity(total);

    for (side_idx, side_total) in [half_left, half_right].into_iter().enumerate() {
        let sign = if side_idx == 0 { -1.0_f32 } else { 1.0_f32 };
        let yaw = if side_idx == 0 { PI * 0.5 } else { -PI * 0.5 };
        let base_cols = (side_total.div_ceil(rows_per_side)).max(1);
        let z_span = 20.5_f32;
        let z_step = if base_cols > 1 {
            z_span / (base_cols - 1) as f32
        } else {
            0.0
        };
        for i in 0..side_total {
            let r = i / base_cols;
            let c = i % base_cols;
            let x = sign * (4.2 + r as f32 * 1.45);
            let y = 0.14 + r as f32 * 0.24;
            let z = if base_cols == 1 {
                0.0
            } else {
                -z_span * 0.5 + c as f32 * z_step
            };
            slots.push(SeatSlot {
                pos: Vec3::new(x, y, z),
                yaw,
                row: r as u32,
                scale: seat_scale,
            });
        }
    }
    slots
}

fn layout_tiered_rows(total: usize) -> Vec<SeatSlot> {
    let rows = if total <= 60 {
        5
    } else if total <= 160 {
        7
    } else {
        10
    };
    let cols = total.div_ceil(rows).max(1);
    let x_span = 25.0_f32;
    let x_step = if cols > 1 {
        x_span / (cols - 1) as f32
    } else {
        0.0
    };
    let seat_scale = if total > 320 {
        0.52
    } else if total > 150 {
        0.68
    } else {
        0.86
    };

    let mut slots = Vec::with_capacity(total);
    for i in 0..total {
        let r = i / cols;
        let c = i % cols;
        let x = if cols == 1 {
            0.0
        } else {
            -x_span * 0.5 + c as f32 * x_step
        };
        let z = -2.2 - r as f32 * 1.48;
        let y = 0.14 + r as f32 * 0.25;
        slots.push(SeatSlot {
            pos: Vec3::new(x, y, z),
            yaw: 0.0, // Mira hacia el estrado (+Z)
            row: r as u32,
            scale: seat_scale,
        });
    }
    slots
}

fn layout_council(total: usize) -> Vec<SeatSlot> {
    let rings = if total <= 24 {
        1
    } else if total <= 70 {
        2
    } else {
        4
    };
    let inner_r = 5.0_f32;
    let step = 1.65_f32;
    let sum_r: f32 = (0..rings).map(|r| inner_r + r as f32 * step).sum();
    let seat_scale = if total > 160 {
        0.62
    } else if total > 70 {
        0.78
    } else {
        0.95
    };

    let mut assigned = 0usize;
    let mut slots = Vec::with_capacity(total);
    for r in 0..rings {
        let rad = inner_r + r as f32 * step;
        let cap = if r == rings - 1 {
            total.saturating_sub(assigned)
        } else {
            ((total as f32) * (rad / sum_r)).round().max(1.0) as usize
        }
        .min(total.saturating_sub(assigned));
        assigned += cap;
        let y = 0.16 + r as f32 * 0.18;
        for i in 0..cap {
            let angle = (i as f32 / cap.max(1) as f32) * 2.0 * PI;
            let x = rad * angle.cos();
            let z = rad * angle.sin();
            let yaw = (-x).atan2(-z);
            slots.push(SeatSlot {
                pos: Vec3::new(x, y, z),
                yaw,
                row: r as u32,
                scale: seat_scale,
            });
        }
    }
    slots
}

fn classify_seat_vote(hash: u64, ratio: Option<(f32, f32)>) -> String {
    let Some((yes_r, abs_r)) = ratio else {
        return "none".to_string();
    };
    let roll = ((hash >> 8) % 1000) as f32 / 1000.0;
    if roll < yes_r {
        "yes".to_string()
    } else if roll < yes_r + abs_r {
        "abstain".to_string()
    } else {
        "no".to_string()
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn ray_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;
    let axes = [(origin.x, dir.x, min.x, max.x), (origin.y, dir.y, min.y, max.y), (origin.z, dir.z, min.z, max.z)];
    for (o, d, bmin, bmax) in axes {
        if d.abs() < 1e-6 {
            if o < bmin || o > bmax {
                return None;
            }
        } else {
            let mut t1 = (bmin - o) / d;
            let mut t2 = (bmax - o) / d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmax < 0.0 {
        return None;
    }
    Some(if tmin >= 0.0 { tmin } else { tmax })
}

fn rgb_key(rgb: [f32; 3]) -> [u8; 3] {
    [
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

fn get_batch(map: &mut HashMap<[u8; 3], ChamberBatch>, color: [f32; 3]) -> &mut ChamberBatch {
    let key = rgb_key(color);
    map.entry(key).or_insert_with(|| ChamberBatch {
        color,
        interleaved: Vec::new(),
        indices: Vec::new(),
    })
}

fn get_batch_quantized(
    map: &mut HashMap<[u8; 3], ChamberBatch>,
    color: [f32; 3],
    step: u8,
) -> &mut ChamberBatch {
    let raw = rgb_key(color);
    let q = |v: u8| -> u8 {
        if step <= 1 {
            v
        } else {
            (((v as u16 + (step as u16 / 2)) / step as u16) * step as u16).min(255) as u8
        }
    };
    let key = [q(raw[0]), q(raw[1]), q(raw[2])];
    let qcol = [key[0] as f32 / 255.0, key[1] as f32 / 255.0, key[2] as f32 / 255.0];
    map.entry(key).or_insert_with(|| ChamberBatch {
        color: qcol,
        interleaved: Vec::new(),
        indices: Vec::new(),
    })
}

/// Añade un cubo unitario transformado (con normales limpias por cara) al lote destino.
fn push_transformed_box(batch: &mut ChamberBatch, xf: Mat4, size: Vec3) {
    const FACES: [([f32; 3], [[f32; 3]; 4]); 6] = [
        // +Z
        ([0.0, 0.0, 1.0], [[-0.5, -0.5, 0.5], [0.5, -0.5, 0.5], [0.5, 0.5, 0.5], [-0.5, 0.5, 0.5]]),
        // -Z
        ([0.0, 0.0, -1.0], [[0.5, -0.5, -0.5], [-0.5, -0.5, -0.5], [-0.5, 0.5, -0.5], [0.5, 0.5, -0.5]]),
        // +X
        ([1.0, 0.0, 0.0], [[0.5, -0.5, 0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [0.5, 0.5, 0.5]]),
        // -X
        ([-1.0, 0.0, 0.0], [[-0.5, -0.5, -0.5], [-0.5, -0.5, 0.5], [-0.5, 0.5, 0.5], [-0.5, 0.5, -0.5]]),
        // +Y
        ([0.0, 1.0, 0.0], [[-0.5, 0.5, 0.5], [0.5, 0.5, 0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5]]),
        // -Y
        ([0.0, -1.0, 0.0], [[-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, -0.5, 0.5], [-0.5, -0.5, 0.5]]),
    ];

    let full = xf * Mat4::from_scale(size);
    for (n, corners) in FACES {
        let base_idx = (batch.interleaved.len() / 6) as u32;
        let wn = xf.transform_vector3(Vec3::from_array(n)).normalize_or_zero();
        for c in corners {
            let wp = full.transform_point3(Vec3::from_array(c));
            batch.interleaved.extend_from_slice(&[wp.x, wp.y, wp.z, wn.x, wn.y, wn.z]);
        }
        batch.indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    }
}

/// Decodifica mallas arquitectónicas `CHAMBER_*` de los `.glb` generados con Python.
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
pub fn load_chamber_glb_batches(bytes: &[u8]) -> Result<(Vec<ChamberBatch>, usize), String> {
    let gltf = gltf::Gltf::from_slice(bytes)
        .map_err(|e| format!("Error leyendo .glb de parlamento en Rust: {e}"))?;
    let blob = gltf.blob.as_deref();
    let mut buckets: HashMap<[u8; 3], ChamberBatch> = HashMap::new();
    let mut node_count = 0usize;

    for scene in gltf.document.scenes() {
        for node in scene.nodes() {
            collect_chamber_node(&node, Mat4::IDENTITY, blob, &mut buckets, &mut node_count);
        }
    }
    Ok((buckets.into_values().collect(), node_count))
}

#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
fn collect_chamber_node(
    node: &gltf::Node,
    parent_mat: Mat4,
    blob: Option<&[u8]>,
    buckets: &mut HashMap<[u8; 3], ChamberBatch>,
    node_count: &mut usize,
) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_mat * local;

    if let Some(mesh) = node.mesh() {
        let raw_name = node.name().or_else(|| mesh.name()).unwrap_or("");
        if raw_name.is_empty() || raw_name.starts_with("CHAMBER_") {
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
                let vertex_rgb = reader
                    .read_colors(0)
                    .and_then(|c| c.into_rgba_f32().next())
                    .map(|rgba| [rgba[0], rgba[1], rgba[2]])
                    .unwrap_or([0.85, 0.83, 0.78]);

                let batch = get_batch(buckets, vertex_rgb);
                let base_idx = (batch.interleaved.len() / 6) as u32;
                for (i, pos) in positions.iter().enumerate() {
                    let wp = world.transform_point3(Vec3::from_array(*pos));
                    let n = normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
                    let wn = world.transform_vector3(Vec3::from_array(n)).normalize_or_zero();
                    batch.interleaved.extend_from_slice(&[wp.x, wp.y, wp.z, wn.x, wn.y, wn.z]);
                }
                for idx in indices {
                    batch.indices.push(base_idx + idx);
                }
                *node_count += 1;
            }
        }
    }

    for child in node.children() {
        collect_chamber_node(&child, world, blob, buckets, node_count);
    }
}

/// Decodifica piezas modulares `DEPUTY_*` desde `deputy_parts.glb` generado por Python.
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
pub fn load_deputy_glb_parts(bytes: &[u8]) -> Result<HashMap<String, DeputyPartMesh>, String> {
    let gltf = gltf::Gltf::from_slice(bytes)
        .map_err(|e| format!("Error leyendo deputy_parts.glb en Rust: {e}"))?;
    let blob = gltf.blob.as_deref();
    let mut parts: HashMap<String, DeputyPartMesh> = HashMap::new();

    for scene in gltf.document.scenes() {
        for node in scene.nodes() {
            collect_deputy_node(&node, Mat4::IDENTITY, blob, &mut parts);
        }
    }
    Ok(parts)
}

#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
fn collect_deputy_node(
    node: &gltf::Node,
    parent_mat: Mat4,
    blob: Option<&[u8]>,
    parts: &mut HashMap<String, DeputyPartMesh>,
) {
    let local = Mat4::from_cols_array_2d(&node.transform().matrix());
    let world = parent_mat * local;

    if let Some(mesh) = node.mesh() {
        let raw_name = node.name().or_else(|| mesh.name()).unwrap_or("");
        if raw_name.starts_with("DEPUTY_") {
            let mut positions = Vec::new();
            let mut normals = Vec::new();
            let mut indices = Vec::new();
            for prim in mesh.primitives() {
                let reader = prim.reader(|buffer| match buffer.source() {
                    gltf::buffer::Source::Bin => blob,
                    gltf::buffer::Source::Uri(_) => None,
                });
                let Some(pos_it) = reader.read_positions() else { continue; };
                let prim_pos: Vec<[f32; 3]> = pos_it.collect();
                if prim_pos.is_empty() {
                    continue;
                }
                let prim_norm: Vec<[f32; 3]> = reader
                    .read_normals()
                    .map(|it| it.collect())
                    .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; prim_pos.len()]);
                let prim_idx: Vec<u32> = reader
                    .read_indices()
                    .map(|it| it.into_u32().collect())
                    .unwrap_or_else(|| (0..prim_pos.len() as u32).collect());
                let base_idx = positions.len() as u32;
                for (i, pos) in prim_pos.iter().enumerate() {
                    let wp = world.transform_point3(Vec3::from_array(*pos));
                    let n = prim_norm.get(i).copied().unwrap_or([0.0, 1.0, 0.0]);
                    let wn = world.transform_vector3(Vec3::from_array(n)).normalize_or_zero();
                    positions.push(wp.to_array());
                    normals.push(wn.to_array());
                }
                for idx in prim_idx {
                    indices.push(base_idx + idx);
                }
            }
            if !positions.is_empty() && !indices.is_empty() {
                parts.insert(raw_name.to_string(), DeputyPartMesh { positions, normals, indices });
            }
        }
    }

    for child in node.children() {
        collect_deputy_node(&child, world, blob, parts);
    }
}
