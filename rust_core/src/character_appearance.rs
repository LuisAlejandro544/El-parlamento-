//! Apariencia procedural compartida entre retratos 2D (SVG) y muñecos 3D low-poly.
//!
//! Propósito y lógica:
//! - Deriva de forma 100% determinista a partir de `(seed, gender, age, accent_hex)` todos
//!   los rasgos visuales de cualquier político o diputado: tono de piel, color y estilo de
//!   cabello (con canas y calvicie parcial según edad), traje, camisa, corbata o broche,
//!   gafas, barba/bigote, pañuelo de bolsillo y proporciones faciales.
//! - Tanto `svg_portrait.rs` (LunaSVG 3.2.1 en UI 2D) como `chamber_common.rs` (muñecos 3D
//!   low-poly sentados en el Parlamento) leen esta misma estructura para garantizar
//!   coherencia visual 1:1 entre el retrato del candidato y su avatar 3D en el escaño.

use crate::models::GenderPresentation;
use crate::name_gen::DetRng;

pub const SKIN_TONES: &[&str] = &[
    "#F3D2B8", "#E8BE9E", "#D9A47F", "#C48A62", "#A9714B", "#8B5738", "#6C4028",
];

pub const HAIR_COLORS: &[&str] = &[
    "#1C1A19", "#2D221B", "#463123", "#64442C", "#7D5A3B", "#4E4F54", "#7C7F86",
];

pub const SUIT_COLORS: &[&str] = &[
    "#213142", "#2C3A47", "#3B3C42", "#47373A", "#2F4036", "#394657", "#4D483E",
];

pub const SHIRT_COLORS: &[&str] = &[
    "#F4F3EE", "#E6EEF5", "#EFE8DE", "#E8EFEA",
];

pub const BG_TINTS: &[&str] = &[
    "#ECE7DD", "#E3E9F0", "#E5EBE4", "#F0E8E0", "#E6E7EE",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeardStyle {
    None,
    Stubble,
    Full,
    Goatee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassesStyle {
    None,
    Rect,
    Round,
    HalfRim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HairMeshKind {
    Short,
    Parted,
    Long,
    Bob,
    Bun,
    Sides,
}

#[derive(Debug, Clone)]
pub struct CharacterAppearance {
    pub bg_hex: String,
    pub accent_hex: String,
    pub skin_hex: String,
    pub skin_shadow_hex: String,
    pub hair_hex: String,
    pub hair_highlight_hex: String,
    pub suit_hex: String,
    pub suit_shadow_hex: String,
    pub shirt_hex: String,
    pub eye_hex: String,
    pub lip_hex: String,
    pub gender: GenderPresentation,
    pub age: u8,
    pub head_rx: f32,
    pub head_ry: f32,
    pub eye_y: f32,
    pub eye_sep: f32,
    pub brow_thick: f32,
    pub brow_tilt: f32,
    pub smile_curve: f32,
    pub hair_style: usize, // 0..=6
    pub beard: BeardStyle,
    pub glasses: GlassesStyle,
    pub has_tie: bool,
    pub has_pocket_square: bool,
    pub has_earrings: bool,
    pub has_wrinkles: bool,
    pub has_blush: bool,
}

impl CharacterAppearance {
    /// Construye la apariencia determinista compartida por SVG 2D y malla 3D low-poly.
    pub fn from_params(
        seed: u64,
        gender: GenderPresentation,
        age: u8,
        accent_color_hex: &str,
    ) -> Self {
        let mut rng = DetRng::new(seed ^ 0xCAFE_BABE_DEAD_BEEF);
        let accent_hex = sanitize_hex(accent_color_hex);

        let bg_hex = (*rng.pick(BG_TINTS)).to_string();
        let skin_hex = (*rng.pick(SKIN_TONES)).to_string();
        let skin_shadow_hex = shift_hex_brightness(&skin_hex, -26);

        let mut hair_base = *rng.pick(HAIR_COLORS);
        // Mayor probabilidad de canas en políticos mayores de 52 años
        if age >= 52 && rng.next_f32() < 0.68 {
            hair_base = if rng.next_f32() < 0.50 {
                "#8A8E96"
            } else {
                "#5D6068"
            };
        }
        let hair_hex = hair_base.to_string();
        let hair_highlight_hex = shift_hex_brightness(&hair_hex, 28);

        let suit_hex = (*rng.pick(SUIT_COLORS)).to_string();
        let suit_shadow_hex = shift_hex_brightness(&suit_hex, -22);
        let shirt_hex = (*rng.pick(SHIRT_COLORS)).to_string();

        let eye_roll = rng.next_f32();
        let eye_hex = if eye_roll < 0.66 {
            "#2E251E"
        } else if eye_roll < 0.84 {
            "#4A3C2A"
        } else {
            "#375469"
        }
        .to_string();

        let lip_hex = if matches!(gender, GenderPresentation::Feminine) && rng.next_f32() < 0.55 {
            "#8A4444"
        } else {
            "#6E3D37"
        }
        .to_string();

        let head_rx = rng.range_f32(22.8, 26.2);
        let head_ry = rng.range_f32(28.0, 31.8);
        let eye_y = rng.range_f32(47.0, 50.0);
        let eye_sep = rng.range_f32(9.2, 11.2);
        let brow_thick = rng.range_f32(1.7, 2.7);
        let brow_tilt = rng.range_f32(-1.4, 1.4);
        let hair_style = rng.next_usize(7);

        let glasses_prob = if age >= 42 { 0.46 } else { 0.24 };
        let glasses = if rng.next_f32() < glasses_prob {
            match rng.next_usize(3) {
                0 => GlassesStyle::Rect,
                1 => GlassesStyle::Round,
                _ => GlassesStyle::HalfRim,
            }
        } else {
            GlassesStyle::None
        };

        let has_tie = match gender {
            GenderPresentation::Masculine => rng.next_f32() < 0.86,
            GenderPresentation::Neutral => rng.next_f32() < 0.48,
            GenderPresentation::Feminine => false,
        };

        let beard = if matches!(gender, GenderPresentation::Masculine) {
            let r = rng.next_f32();
            if r < 0.16 {
                BeardStyle::Full
            } else if r < 0.27 {
                BeardStyle::Goatee
            } else if r < 0.39 {
                BeardStyle::Stubble
            } else {
                BeardStyle::None
            }
        } else {
            BeardStyle::None
        };

        let has_pocket_square = has_tie && rng.next_f32() < 0.55;
        let has_earrings = matches!(gender, GenderPresentation::Feminine) && rng.next_f32() < 0.62;
        let has_wrinkles = age >= 49;
        let has_blush = matches!(gender, GenderPresentation::Feminine) || rng.next_f32() < 0.25;
        let smile_curve = rng.range_f32(1.0, 4.4);

        Self {
            bg_hex,
            accent_hex,
            skin_hex,
            skin_shadow_hex,
            hair_hex,
            hair_highlight_hex,
            suit_hex,
            suit_shadow_hex,
            shirt_hex,
            eye_hex,
            lip_hex,
            gender,
            age,
            head_rx,
            head_ry,
            eye_y,
            eye_sep,
            brow_thick,
            brow_tilt,
            smile_curve,
            hair_style,
            beard,
            glasses,
            has_tie,
            has_pocket_square,
            has_earrings,
            has_wrinkles,
            has_blush,
        }
    }

    /// Mapea el estilo de cabello al módulo 3D low-poly correspondiente.
    pub fn hair_mesh_kind(&self) -> HairMeshKind {
        match (self.gender, self.hair_style) {
            (GenderPresentation::Feminine, 0..=1) => HairMeshKind::Long,
            (GenderPresentation::Feminine, 2) => HairMeshKind::Bun,
            (GenderPresentation::Feminine, 3..=4) => HairMeshKind::Bob,
            (GenderPresentation::Feminine, _) => HairMeshKind::Parted,
            (GenderPresentation::Neutral, 0..=1) => HairMeshKind::Bob,
            (GenderPresentation::Neutral, 2..=3) => HairMeshKind::Parted,
            (GenderPresentation::Neutral, _) => HairMeshKind::Short,
            (GenderPresentation::Masculine, 3) if self.age >= 47 => HairMeshKind::Sides,
            (GenderPresentation::Masculine, 1 | 4 | 6) => HairMeshKind::Parted,
            _ => HairMeshKind::Short,
        }
    }

    /// Descripción compacta en español de los rasgos del personaje (útil en inspector).
    pub fn summary_label(&self) -> String {
        let mut parts = Vec::with_capacity(3);
        let hair = match self.hair_mesh_kind() {
            HairMeshKind::Long => "Cabello largo",
            HairMeshKind::Bun => "Recogido",
            HairMeshKind::Bob => "Media melena",
            HairMeshKind::Parted => "Peinado lateral",
            HairMeshKind::Sides => "Entradas",
            HairMeshKind::Short => "Cabello corto",
        };
        parts.push(hair);
        if self.glasses != GlassesStyle::None {
            parts.push("Gafas");
        }
        match self.beard {
            BeardStyle::Full => parts.push("Barba"),
            BeardStyle::Goatee => parts.push("Candado"),
            BeardStyle::Stubble => parts.push("Barba corta"),
            BeardStyle::None => {}
        }
        parts.join(" · ")
    }
}

pub fn sanitize_hex(raw: &str) -> String {
    let trimmed = raw.trim();
    if (trimmed.len() == 7 || trimmed.len() == 4)
        && trimmed.starts_with('#')
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        if trimmed.len() == 4 {
            let cs: Vec<char> = trimmed[1..].chars().collect();
            format!(
                "#{}{}{}{}{}{}",
                cs[0], cs[0], cs[1], cs[1], cs[2], cs[2]
            )
            .to_uppercase()
        } else {
            trimmed.to_uppercase()
        }
    } else {
        "#2B5B84".to_string()
    }
}

/// Oscurece o aclara un color hexadecimal `#RRGGBB` para sombras y brillos coherentes.
pub fn shift_hex_brightness(hex: &str, delta: i32) -> String {
    let clean = sanitize_hex(hex);
    if clean.len() != 7 {
        return clean;
    }
    let r = i32::from_str_radix(&clean[1..3], 16).unwrap_or(80);
    let g = i32::from_str_radix(&clean[3..5], 16).unwrap_or(100);
    let b = i32::from_str_radix(&clean[5..7], 16).unwrap_or(120);
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        clamp(r + delta),
        clamp(g + delta),
        clamp(b + delta)
    )
}
