//! Generador procedural de retratos políticos en formato SVG.
//!
//! Propósito y lógica:
//! - Ensambla capas SVG modulares (fondo institucional, hombros/traje/blusa, corbata o
//!   cuello, orejas, rostro, tono de piel, nariz, boca, ojos, cejas, cabello trasero/frontal,
//!   barba/bigote opcional y gafas opcionales) de forma 100% determinista desde `seed`.
//! - El SVG resultante es XML limpio compatible con `Image.load_svg_from_string()` de Godot 4.8
//!   y funciona de manera idéntica en OpenGL ES 3.0 y Vulkan 1.1.

use crate::models::GenderPresentation;
use crate::name_gen::DetRng;

const SKIN_TONES: &[&str] = &[
    "#F3D2B8", "#E8BE9E", "#D9A47F", "#C48A62", "#A9714B", "#8B5738", "#6C4028",
];

const HAIR_COLORS: &[&str] = &[
    "#1C1A19", "#2D221B", "#463123", "#64442C", "#7D5A3B", "#5B5D63", "#8B8E94",
];

const SUIT_COLORS: &[&str] = &[
    "#213142", "#2C3A47", "#3B3C42", "#47373A", "#2F4036", "#394657", "#4D483E",
];

const SHIRT_COLORS: &[&str] = &[
    "#F4F3EE", "#E6EEF5", "#EFE8DE", "#E8EFEA",
];

const BG_TINTS: &[&str] = &[
    "#EAE6DC", "#E3E8EE", "#E6EAE3", "#EFE8E2", "#E5E6EB",
];

/// Construye un retrato SVG cuadrado (`size` x `size`) determinista para cualquier persona.
pub fn build_portrait_svg(
    seed: u64,
    gender: GenderPresentation,
    age: u8,
    accent_color_hex: &str,
    size: u32,
) -> String {
    let mut rng = DetRng::new(seed ^ 0xCAFE_BABE_DEAD_BEEF);
    let accent = sanitize_hex(accent_color_hex);

    let bg = rng.pick(BG_TINTS);
    let skin = rng.pick(SKIN_TONES);
    let mut hair = rng.pick(HAIR_COLORS);
    // Mayor probabilidad de canas en políticos mayores de 54 años
    if age >= 54 && rng.next_f32() < 0.65 {
        hair = if rng.next_f32() < 0.55 { "#7A7D84" } else { "#5B5D63" };
    }
    let suit = rng.pick(SUIT_COLORS);
    let shirt = rng.pick(SHIRT_COLORS);
    let eye_color = if rng.next_f32() < 0.78 { "#2E251E" } else { "#3D5566" };

    // Parámetros anatómicos sutiles
    let head_rx = rng.range_f32(23.5, 27.0);
    let head_ry = rng.range_f32(28.5, 32.5);
    let eye_y = rng.range_f32(47.0, 50.0);
    let eye_sep = rng.range_f32(9.2, 11.2);
    let brow_thick = rng.range_f32(1.8, 2.8);
    let brow_tilt = rng.range_f32(-1.4, 1.4);
    let hair_style = rng.next_usize(5);
    let has_glasses = rng.next_f32() < (if age >= 42 { 0.45 } else { 0.22 });
    let has_tie = match gender {
        GenderPresentation::Masculine => rng.next_f32() < 0.85,
        GenderPresentation::Neutral => rng.next_f32() < 0.45,
        GenderPresentation::Feminine => false,
    };
    let has_beard = matches!(gender, GenderPresentation::Masculine) && rng.next_f32() < 0.34;
    let smile_curve = rng.range_f32(0.8, 4.2);

    let back_hair_svg = match (gender, hair_style) {
        (GenderPresentation::Feminine, 0..=2) => format!(
            r#"<path d="M22,42 C20,20 34,12 50,12 C66,12 80,20 78,42 L80,74 C76,79 68,81 62,78 L38,78 C32,81 24,79 20,74 Z" fill="{hair}"/>"#
        ),
        (GenderPresentation::Neutral, 0..=1) => format!(
            r#"<path d="M23,44 C22,22 35,14 50,14 C65,14 78,22 77,44 L76,66 L24,66 Z" fill="{hair}"/>"#
        ),
        _ => String::new(),
    };

    let front_hair_svg = match (gender, hair_style) {
        (GenderPresentation::Feminine, 0) => format!(
            r#"<path d="M24,42 C24,22 36,15 50,15 C64,15 76,22 76,42 C72,30 62,27 52,27 C41,27 32,32 24,42 Z" fill="{hair}"/>"#
        ),
        (GenderPresentation::Feminine, 1) => format!(
            r#"<path d="M24,43 C23,23 36,14 50,15 C65,14 77,23 76,43 C68,31 58,28 50,24 C42,29 31,32 24,43 Z" fill="{hair}"/>"#
        ),
        (GenderPresentation::Feminine, 2) => format!(
            r#"<path d="M23,44 C24,22 37,14 50,14 C63,14 76,22 77,44 C70,29 58,25 46,27 C36,28 28,35 23,44 Z" fill="{hair}"/><circle cx="50" cy="14" r="7" fill="{hair}"/>"#
        ),
        (GenderPresentation::Feminine, 3) => format!(
            r#"<path d="M25,44 C23,22 36,14 50,14 C64,14 77,22 75,44 C69,32 60,28 49,28 C38,28 31,34 25,44 Z" fill="{hair}"/><ellipse cx="26" cy="52" rx="5" ry="12" fill="{hair}"/><ellipse cx="74" cy="52" rx="5" ry="12" fill="{hair}"/>"#
        ),
        (GenderPresentation::Feminine, _) => format!(
            r#"<path d="M24,41 C26,20 38,14 50,14 C63,14 75,21 76,42 C68,30 57,26 45,28 C35,29 29,34 24,41 Z" fill="{hair}"/>"#
        ),
        (_, 0) => format!(
            r#"<path d="M25,44 C25,24 36,17 50,17 C64,17 75,24 75,44 C72,33 63,29 50,28 C37,29 28,34 25,44 Z" fill="{hair}"/>"#
        ),
        (_, 1) => format!(
            r#"<path d="M25,43 C24,21 37,15 51,15 C66,15 76,23 75,43 C69,30 57,26 44,29 C35,31 29,35 25,43 Z" fill="{hair}"/>"#
        ),
        (_, 2) => format!(
            r#"<path d="M26,45 C25,27 36,19 50,19 C64,19 75,27 74,45 C72,36 65,30 50,29 C35,30 28,36 26,45 Z" fill="{hair}"/>"#
        ),
        (_, 3) if age >= 48 => format!(
            r#"<path d="M25,46 C24,35 28,28 33,26 C30,34 29,40 28,46 Z M75,46 C76,35 72,28 67,26 C70,34 71,40 72,46 Z" fill="{hair}"/>"#
        ),
        (_, _) => format!(
            r#"<path d="M25,43 C26,22 39,16 53,16 C66,17 75,25 75,43 C70,31 62,27 49,26 C37,26 30,32 25,43 Z" fill="{hair}"/>"#
        ),
    };

    let beard_svg = if has_beard {
        format!(
            r#"<path d="M29,56 C30,72 39,80 50,80 C61,80 70,72 71,56 C69,63 62,67 50,67 C38,67 31,63 29,56 Z" fill="{hair}" fill-opacity="0.72"/><path d="M41,62 Q50,59 59,62 Q56,66 50,65 Q44,66 41,62 Z" fill="{hair}" fill-opacity="0.82"/>"#
        )
    } else {
        String::new()
    };

    let glasses_svg = if has_glasses {
        let lx = 50.0 - eye_sep - 6.5;
        let rx = 50.0 + eye_sep - 6.5;
        let gy = eye_y - 4.8;
        let bx1 = 50.0 - eye_sep + 6.5;
        let bx2 = 50.0 + eye_sep - 6.5;
        format!(
            r##"<g fill="none" stroke="#2B3038" stroke-width="1.6"><rect x="{lx:.1}" y="{gy:.1}" width="13" height="9.2" rx="2.5"/><rect x="{rx:.1}" y="{gy:.1}" width="13" height="9.2" rx="2.5"/><line x1="{bx1:.1}" y1="{eye_y:.1}" x2="{bx2:.1}" y2="{eye_y:.1}"/></g>"##
        )
    } else {
        String::new()
    };

    let tie_or_pin_svg = if has_tie {
        format!(
            r#"<polygon points="46.5,79 53.5,79 52.5,100 47.5,100" fill="{accent}"/><polygon points="45,76 55,76 53,82 47,82" fill="{accent}"/>"#
        )
    } else {
        format!(
            r##"<path d="M40,78 Q50,86 60,78 L58,83 Q50,91 42,83 Z" fill="{shirt}"/><circle cx="36" cy="87" r="2.6" fill="{accent}" stroke="#FFFFFF" stroke-width="0.6"/>"##
        )
    };

    let wrinkle_svg = if age >= 50 {
        r##"<path d="M37,39 Q50,37 63,39" fill="none" stroke="#5E402B" stroke-opacity="0.22" stroke-width="1.1"/>"##
    } else {
        ""
    };

    let lx = 50.0 - eye_sep;
    let rx = 50.0 + eye_sep;
    let brow_y = eye_y - 6.5;
    let mouth_y = 65.5;
    let mouth_ctrl = mouth_y + smile_curve;

    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 100 100">"##,
            r##"<rect width="100" height="100" rx="14" fill="{bg}"/>"##,
            r##"<rect x="0" y="92" width="100" height="8" fill="{accent}" fill-opacity="0.88"/>"##,
            r##"<circle cx="50" cy="48" r="38" fill="#FFFFFF" fill-opacity="0.45"/>"##,
            "{back_hair}",
            r##"<path d="M12,100 C14,82 28,74 50,74 C72,74 86,82 88,100 Z" fill="{suit}"/>"##,
            r##"<polygon points="36,76 64,76 58,100 42,100" fill="{shirt}"/>"##,
            r##"<polygon points="32,76 46,98 37,100 26,82" fill="#1C2833" fill-opacity="0.35"/>"##,
            r##"<polygon points="68,76 54,98 63,100 74,82" fill="#1C2833" fill-opacity="0.35"/>"##,
            "{tie_or_pin}",
            r##"<rect x="42.5" y="64" width="15" height="16" rx="4" fill="{skin}"/>"##,
            r##"<ellipse cx="42.5" cy="70" rx="10" ry="6" fill="#000000" fill-opacity="0.06"/>"##,
            r##"<ellipse cx="{ear_lx:.1}" cy="51" rx="4.2" ry="6.4" fill="{skin}"/>"##,
            r##"<ellipse cx="{ear_rx:.1}" cy="51" rx="4.2" ry="6.4" fill="{skin}"/>"##,
            r##"<ellipse cx="50" cy="48.5" rx="{head_rx:.1}" ry="{head_ry:.1}" fill="{skin}"/>"##,
            "{wrinkles}",
            "{beard}",
            r##"<path d="M50,48 L48.2,57.5 L52.0,57.5" fill="none" stroke="#4D3322" stroke-opacity="0.32" stroke-width="1.3" stroke-linecap="round"/>"##,
            r##"<ellipse cx="{lx:.1}" cy="{eye_y:.1}" rx="3.0" ry="2.2" fill="#FFFFFF"/>"##,
            r##"<ellipse cx="{rx:.1}" cy="{eye_y:.1}" rx="3.0" ry="2.2" fill="#FFFFFF"/>"##,
            r##"<circle cx="{lx:.1}" cy="{eye_y:.1}" r="1.7" fill="{eye_color}"/>"##,
            r##"<circle cx="{rx:.1}" cy="{eye_y:.1}" r="1.7" fill="{eye_color}"/>"##,
            r##"<line x1="{lbx1:.1}" y1="{lby1:.1}" x2="{lbx2:.1}" y2="{lby2:.1}" stroke="{hair}" stroke-width="{brow_thick:.1}" stroke-linecap="round"/>"##,
            r##"<line x1="{rbx1:.1}" y1="{rby1:.1}" x2="{rbx2:.1}" y2="{rby2:.1}" stroke="{hair}" stroke-width="{brow_thick:.1}" stroke-linecap="round"/>"##,
            r##"<path d="M42.5,{mouth_y:.1} Q50,{mouth_ctrl:.1} 57.5,{mouth_y:.1}" fill="none" stroke="#6E3B35" stroke-width="2.0" stroke-linecap="round"/>"##,
            "{front_hair}",
            "{glasses}",
            r##"</svg>"##
        ),
        size = size,
        bg = bg,
        accent = accent,
        back_hair = back_hair_svg,
        suit = suit,
        shirt = shirt,
        tie_or_pin = tie_or_pin_svg,
        skin = skin,
        ear_lx = 50.0 - head_rx,
        ear_rx = 50.0 + head_rx,
        head_rx = head_rx,
        head_ry = head_ry,
        wrinkles = wrinkle_svg,
        beard = beard_svg,
        lx = lx,
        rx = rx,
        eye_y = eye_y,
        eye_color = eye_color,
        hair = hair,
        lbx1 = lx - 5.2,
        lby1 = brow_y + brow_tilt * 0.4,
        lbx2 = lx + 4.8,
        lby2 = brow_y - brow_tilt * 0.4,
        rbx1 = rx - 4.8,
        rby1 = brow_y - brow_tilt * 0.4,
        rbx2 = rx + 5.2,
        rby2 = brow_y + brow_tilt * 0.4,
        brow_thick = brow_thick,
        mouth_y = mouth_y,
        mouth_ctrl = mouth_ctrl,
        front_hair = front_hair_svg,
        glasses = glasses_svg,
    )
}

fn sanitize_hex(raw: &str) -> String {
    let trimmed = raw.trim();
    if (trimmed.len() == 7 || trimmed.len() == 4)
        && trimmed.starts_with('#')
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        trimmed.to_string()
    } else {
        "#2B5B84".to_string()
    }
}

/// Oscurece o aclara un color hexadecimal `#RRGGBB` para dar profundidad a las siluetas.
fn shift_hex_brightness(hex: &str, delta: i32) -> String {
    let clean = sanitize_hex(hex);
    if clean.len() != 7 {
        return clean;
    }
    let r = i32::from_str_radix(&clean[1..3], 16).unwrap_or(80);
    let g = i32::from_str_radix(&clean[3..5], 16).unwrap_or(100);
    let b = i32::from_str_radix(&clean[5..7], 16).unwrap_or(120);
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    format!("#{:02X}{:02X}{:02X}", clamp(r + delta), clamp(g + delta), clamp(b + delta))
}

/// Genera el logotipo SVG de un partido político como silueta de grupo de personas (3 figuras),
/// inspirado en la iconografía parlamentaria de referencia enviada por el usuario.
pub fn build_party_logo_svg(party_color_hex: &str, size: u32) -> String {
    let base = sanitize_hex(party_color_hex);
    let side = shift_hex_brightness(&base, -32);
    let outline = shift_hex_brightness(&base, -56);
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 100 100">"##,
            r##"<circle cx="24" cy="39" r="10.5" fill="{side}" stroke="{outline}" stroke-width="2"/>"##,
            r##"<path d="M6,82 C7,62 14,52 24,52 C34,52 41,62 42,82 Z" fill="{side}" stroke="{outline}" stroke-width="2" stroke-linejoin="round"/>"##,
            r##"<circle cx="76" cy="39" r="10.5" fill="{side}" stroke="{outline}" stroke-width="2"/>"##,
            r##"<path d="M58,82 C59,62 66,52 76,52 C86,52 93,62 94,82 Z" fill="{side}" stroke="{outline}" stroke-width="2" stroke-linejoin="round"/>"##,
            r##"<circle cx="50" cy="31" r="13.5" fill="{base}" stroke="{outline}" stroke-width="2.4"/>"##,
            r##"<path d="M25,86 C26,61 36,48 50,48 C64,48 74,61 75,86 Z" fill="{base}" stroke="{outline}" stroke-width="2.4" stroke-linejoin="round"/>"##,
            r##"<ellipse cx="46" cy="26" rx="4.5" ry="2.8" fill="#FFFFFF" fill-opacity="0.22"/>"##,
            r##"</svg>"##
        ),
        size = size,
        base = base,
        side = side,
        outline = outline,
    )
}

/// Genera un icono SVG plano/minimalista de busto de persona (estilo referencia compacta)
/// ideal para listas de miembros, votaciones y escaños del parlamento en formato horizontal.
pub fn build_mini_person_svg(
    seed: u64,
    gender: GenderPresentation,
    age: u8,
    accent_color_hex: &str,
    size: u32,
) -> String {
    let mut rng = DetRng::new(seed ^ 0x1357_2468_ABCD_EF01);
    let accent = sanitize_hex(accent_color_hex);
    let skin = rng.pick(SKIN_TONES);
    let mut hair = rng.pick(HAIR_COLORS);
    if age >= 55 && rng.next_f32() < 0.65 {
        hair = "#7A7D84";
    }
    let suit = rng.pick(SUIT_COLORS);
    let hair_back = if matches!(gender, GenderPresentation::Feminine) {
        format!(r#"<path d="M26,44 C24,22 36,14 50,14 C64,14 76,22 74,44 L75,68 L25,68 Z" fill="{hair}"/>"#)
    } else {
        String::new()
    };
    let hair_top = if matches!(gender, GenderPresentation::Feminine) {
        format!(r#"<path d="M28,41 C28,22 38,16 50,16 C62,16 72,22 72,41 C66,28 56,26 50,24 C42,27 33,30 28,41 Z" fill="{hair}"/>"#)
    } else {
        format!(r#"<path d="M29,40 C29,23 39,17 50,17 C61,17 71,23 71,40 C67,29 59,26 50,26 C41,26 33,29 29,40 Z" fill="{hair}"/>"#)
    };
    let tie = if matches!(gender, GenderPresentation::Feminine) {
        format!(r#"<circle cx="38" cy="83" r="3.4" fill="{accent}"/>"#)
    } else {
        format!(r#"<polygon points="46,72 54,72 52,96 48,96" fill="{accent}"/>"#)
    };
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 100 100">"##,
            r##"<rect width="100" height="100" rx="16" fill="#E8E4DA"/>"##,
            r##"<rect x="0" y="90" width="100" height="10" rx="4" fill="{accent}"/>"##,
            "{hair_back}",
            r##"<path d="M16,96 C18,75 30,66 50,66 C70,66 82,75 84,96 Z" fill="{suit}"/>"##,
            r##"<polygon points="40,68 60,68 55,96 45,96" fill="#F4F3EE"/>"##,
            "{tie}",
            r##"<rect x="43" y="56" width="14" height="14" rx="4" fill="{skin}"/>"##,
            r##"<ellipse cx="50" cy="43" rx="21" ry="24" fill="{skin}"/>"##,
            "{hair_top}",
            r##"<circle cx="42" cy="44" r="2.2" fill="#2A2420"/>"##,
            r##"<circle cx="58" cy="44" r="2.2" fill="#2A2420"/>"##,
            r##"<path d="M44,54 Q50,58 56,54" fill="none" stroke="#6E3B35" stroke-width="2" stroke-linecap="round"/>"##,
            r##"</svg>"##
        ),
        size = size,
        accent = accent,
        hair_back = hair_back,
        suit = suit,
        tie = tie,
        skin = skin,
        hair_top = hair_top,
    )
}
