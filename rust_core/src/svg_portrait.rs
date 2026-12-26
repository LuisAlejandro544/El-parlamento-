//! Generador procedural enriquecido de retratos políticos y logos en formato SVG.
//!
//! Propósito y lógica:
//! - Consume `CharacterAppearance` (`character_appearance.rs`) para garantizar que cada
//!   retrato 2D (`build_portrait_svg` y `build_mini_person_svg`) coincida exactamente con su
//!   versión 3D low-poly sentada en la sala parlamentaria (piel, cabello, traje, barba,
//!   gafas y color de bancada).
//! - Emplea capas SVG 1.1 enriquecidas (gradientes lineales/radiales, solapas, sombreado de
//!   cuello/rostro, brillo ocular, mechas/luces de cabello, pañuelo de bolsillo, aretes y
//!   variaciones de gafas/barba) 100% compatibles con **LunaSVG 3.2.1** dentro de **RmlUi 6.2**
//!   tanto en OpenGL ES 3.0 como en Vulkan 1.1 (sin filtros SVG pesados).

use crate::character_appearance::{
    sanitize_hex, shift_hex_brightness, BeardStyle, CharacterAppearance, GlassesStyle,
};
use crate::models::GenderPresentation;

/// Construye un retrato SVG cuadrado (`size` x `size`) enriquecido y determinista.
pub fn build_portrait_svg(
    seed: u64,
    gender: GenderPresentation,
    age: u8,
    accent_color_hex: &str,
    size: u32,
) -> String {
    let ap = CharacterAppearance::from_params(seed, gender, age, accent_color_hex);
    let bg_dark = shift_hex_brightness(&ap.bg_hex, -18);
    let accent_dark = shift_hex_brightness(&ap.accent_hex, -30);
    let suit_hi = shift_hex_brightness(&ap.suit_hex, 18);
    let shirt_shadow = shift_hex_brightness(&ap.shirt_hex, -18);
    let skin_hi = shift_hex_brightness(&ap.skin_hex, 12);

    let back_hair_svg = match (ap.gender, ap.hair_style) {
        (GenderPresentation::Feminine, 0..=1) => format!(
            r#"<path d="M21,42 C18,18 33,10 50,10 C67,10 82,18 79,42 L82,78 C77,84 68,85 62,81 L38,81 C32,85 23,84 18,78 Z" fill="{h}"/><path d="M24,46 C22,60 22,72 25,80 L30,78 C28,69 27,57 28,46 Z" fill="{hi}" fill-opacity="0.22"/><path d="M76,46 C78,60 78,72 75,80 L70,78 C72,69 73,57 72,46 Z" fill="{hi}" fill-opacity="0.22"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        (GenderPresentation::Feminine, 2) => format!(
            r#"<circle cx="50" cy="13" r="8.8" fill="{h}"/><circle cx="48" cy="11" r="4.4" fill="{hi}" fill-opacity="0.26"/><path d="M25,44 C24,22 36,13 50,13 C64,13 76,22 75,44 L73,63 L27,63 Z" fill="{h}"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        (GenderPresentation::Feminine, 3..=4) => format!(
            r#"<path d="M22,43 C20,21 34,12 50,12 C66,12 80,21 78,43 L77,68 C73,72 67,73 63,70 L37,70 C33,73 27,72 23,68 Z" fill="{h}"/>"#,
            h = ap.hair_hex
        ),
        (GenderPresentation::Neutral, 0..=1) => format!(
            r#"<path d="M23,44 C22,22 35,13 50,13 C65,13 78,22 77,44 L76,66 C71,69 66,69 62,67 L38,67 C34,69 29,69 24,66 Z" fill="{h}"/>"#,
            h = ap.hair_hex
        ),
        _ => String::new(),
    };

    let front_hair_svg = match (ap.gender, ap.hair_style) {
        (GenderPresentation::Feminine, 0) => format!(
            r#"<path d="M24,43 C24,21 36,13 50,13 C64,13 76,21 76,43 C72,29 61,25 51,26 C40,26 32,32 24,43 Z" fill="{h}"/><path d="M32,25 C38,18 47,16 57,18 C50,21 41,23 32,25 Z" fill="{hi}" fill-opacity="0.34"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        (GenderPresentation::Feminine, 1) => format!(
            r#"<path d="M24,44 C23,22 36,13 50,14 C65,13 77,22 76,44 C68,31 58,27 49,23 C41,28 31,32 24,44 Z" fill="{h}"/><path d="M40,21 C47,16 58,17 65,23 C57,22 48,22 40,21 Z" fill="{hi}" fill-opacity="0.34"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        (GenderPresentation::Feminine, 2) => format!(
            r#"<path d="M24,43 C24,21 36,13 50,13 C64,13 76,21 76,43 C70,29 58,24 46,26 C36,28 29,34 24,43 Z" fill="{h}"/><path d="M34,24 C42,17 55,16 64,22 C54,22 43,23 34,24 Z" fill="{hi}" fill-opacity="0.32"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        (GenderPresentation::Feminine, 3..=4) => format!(
            r#"<path d="M24,44 C23,21 36,13 50,13 C64,13 77,21 76,44 C69,31 59,27 49,27 C38,27 30,33 24,44 Z" fill="{h}"/><ellipse cx="26" cy="54" rx="5.0" ry="12.5" fill="{h}"/><ellipse cx="74" cy="54" rx="5.0" ry="12.5" fill="{h}"/><path d="M35,23 C44,17 56,17 65,22 C56,22 44,23 35,23 Z" fill="{hi}" fill-opacity="0.32"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        (GenderPresentation::Feminine, _) => format!(
            r#"<path d="M24,42 C25,20 37,13 50,13 C63,13 75,20 76,43 C68,29 57,25 45,27 C35,29 29,34 24,42 Z" fill="{h}"/><path d="M33,24 C42,17 56,17 66,23 C55,22 43,23 33,24 Z" fill="{hi}" fill-opacity="0.32"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        (_, 3) if ap.age >= 47 => format!(
            r#"<path d="M25,47 C23,35 27,27 34,25 C31,34 29,40 28,47 Z M75,47 C77,35 73,27 66,25 C69,34 71,40 72,47 Z" fill="{h}"/><path d="M38,22 Q50,18 62,22" fill="none" stroke="{sk_hi}" stroke-opacity="0.36" stroke-width="2.2" stroke-linecap="round"/>"#,
            h = ap.hair_hex,
            sk_hi = skin_hi
        ),
        (_, 1 | 4 | 6) => format!(
            r#"<path d="M25,43 C24,20 37,14 52,14 C66,15 76,23 75,43 C69,29 56,25 43,28 C34,30 29,35 25,43 Z" fill="{h}"/><path d="M33,23 C42,17 55,17 64,23 C54,22 43,22 33,23 Z" fill="{hi}" fill-opacity="0.30"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        (_, 2) => format!(
            r#"<path d="M26,45 C25,25 36,17 50,17 C64,17 75,25 74,45 C72,35 64,29 50,28 C36,29 28,35 26,45 Z" fill="{h}"/><path d="M36,24 C44,19 56,19 64,24 C55,23 45,23 36,24 Z" fill="{hi}" fill-opacity="0.28"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
        _ => format!(
            r#"<path d="M25,44 C25,23 36,16 50,16 C64,16 75,23 75,44 C71,32 62,27 50,26 C38,27 29,32 25,44 Z" fill="{h}"/><path d="M34,25 C43,19 57,19 65,25 C55,23 44,23 34,25 Z" fill="{hi}" fill-opacity="0.30"/>"#,
            h = ap.hair_hex,
            hi = ap.hair_highlight_hex
        ),
    };

    let beard_svg = match ap.beard {
        BeardStyle::Full => format!(
            r#"<path d="M28.5,55 C29.5,73 39,81 50,81 C61,81 70.5,73 71.5,55 C69,63 62,67.5 50,67.5 C38,67.5 31,63 28.5,55 Z" fill="{h}" fill-opacity="0.78"/><path d="M40,62 Q50,58.5 60,62 Q56.5,66 50,65 Q43.5,66 40,62 Z" fill="{h}" fill-opacity="0.88"/>"#,
            h = ap.hair_hex
        ),
        BeardStyle::Goatee => format!(
            r#"<path d="M42,67 C42.5,75.5 46,79 50,79 C54,79 57.5,75.5 58,67 C55.5,69.2 52.5,70 50,70 C47.5,70 44.5,69.2 42,67 Z" fill="{h}" fill-opacity="0.80"/><path d="M41.5,62 Q50,59.2 58.5,62 Q55.5,65 50,64.2 Q44.5,65 41.5,62 Z" fill="{h}" fill-opacity="0.82"/>"#,
            h = ap.hair_hex
        ),
        BeardStyle::Stubble => format!(
            r#"<path d="M30,57 C31.5,71 40,78 50,78 C60,78 68.5,71 70,57 C67,65 60,69.5 50,69.5 C40,69.5 33,65 30,57 Z" fill="{h}" fill-opacity="0.28"/>"#,
            h = ap.hair_hex
        ),
        BeardStyle::None => String::new(),
    };

    let lx = 50.0 - ap.eye_sep;
    let rx = 50.0 + ap.eye_sep;
    let gy = ap.eye_y - 4.8;

    let glasses_svg = match ap.glasses {
        GlassesStyle::Rect => {
            let glx = lx - 6.6;
            let grx = rx - 6.6;
            let bx1 = lx + 6.6;
            let bx2 = rx - 6.6;
            format!(
                r##"<g fill="#DCE8F2" fill-opacity="0.18" stroke="#252B33" stroke-width="1.65"><rect x="{glx:.1}" y="{gy:.1}" width="13.2" height="9.4" rx="2.4"/><rect x="{grx:.1}" y="{gy:.1}" width="13.2" height="9.4" rx="2.4"/></g><line x1="{bx1:.1}" y1="{ey:.1}" x2="{bx2:.1}" y2="{ey:.1}" stroke="#252B33" stroke-width="1.6"/><line x1="{tl:.1}" y1="{ey:.1}" x2="{glx:.1}" y2="{ey:.1}" stroke="#252B33" stroke-width="1.3"/><line x1="{gr_end:.1}" y1="{ey:.1}" x2="{tr:.1}" y2="{ey:.1}" stroke="#252B33" stroke-width="1.3"/>"##,
                ey = ap.eye_y,
                tl = 50.0 - ap.head_rx,
                gr_end = grx + 13.2,
                tr = 50.0 + ap.head_rx
            )
        }
        GlassesStyle::Round => {
            let bx1 = lx + 5.8;
            let bx2 = rx - 5.8;
            format!(
                r##"<g fill="#DCE8F2" fill-opacity="0.16" stroke="#3B352F" stroke-width="1.5"><circle cx="{lx:.1}" cy="{ey:.1}" r="5.9"/><circle cx="{rx:.1}" cy="{ey:.1}" r="5.9"/></g><path d="M{bx1:.1},{ey:.1} Q50,{by:.1} {bx2:.1},{ey:.1}" fill="none" stroke="#3B352F" stroke-width="1.5"/>"##,
                ey = ap.eye_y,
                by = ap.eye_y - 2.0
            )
        }
        GlassesStyle::HalfRim => {
            let glx = lx - 6.6;
            let grx = rx - 6.6;
            let bx1 = lx + 6.6;
            let bx2 = rx - 6.6;
            format!(
                r##"<g fill="#DCE8F2" fill-opacity="0.14"><rect x="{glx:.1}" y="{gy:.1}" width="13.2" height="8.8" rx="2.0"/><rect x="{grx:.1}" y="{gy:.1}" width="13.2" height="8.8" rx="2.0"/></g><path d="M{glx:.1},{top_y:.1} L{gl_end:.1},{top_y:.1} M{grx:.1},{top_y:.1} L{gr_end:.1},{top_y:.1} M{bx1:.1},{ey:.1} L{bx2:.1},{ey:.1}" stroke="#1F2933" stroke-width="2.1" stroke-linecap="round"/>"##,
                top_y = gy + 0.4,
                gl_end = glx + 13.2,
                gr_end = grx + 13.2,
                ey = ap.eye_y
            )
        }
        GlassesStyle::None => String::new(),
    };

    let tie_or_pin_svg = if ap.has_tie {
        let pocket = if ap.has_pocket_square {
            format!(
                r#"<polygon points="65,86 73,83 75,89 65,91" fill="{ac}" fill-opacity="0.92"/>"#,
                ac = ap.accent_hex
            )
        } else {
            String::new()
        };
        format!(
            r##"<polygon points="46.2,80 53.8,80 52.8,100 47.2,100" fill="{ac}"/><polygon points="46.2,80 50,80 49.4,100 47.2,100" fill="#FFFFFF" fill-opacity="0.16"/><polygon points="44.8,76 55.2,76 53.2,82.5 46.8,82.5" fill="{ad}"/>{pocket}"##,
            ac = ap.accent_hex,
            ad = accent_dark,
            pocket = pocket
        )
    } else {
        format!(
            r##"<path d="M39,77 Q50,86 61,77 L58.5,83.5 Q50,92 41.5,83.5 Z" fill="{sh}"/><circle cx="35.5" cy="87.5" r="2.9" fill="{ac}" stroke="#FFFFFF" stroke-width="0.75"/><circle cx="34.8" cy="86.8" r="0.9" fill="#FFFFFF" fill-opacity="0.5"/>"##,
            sh = ap.shirt_hex,
            ac = ap.accent_hex
        )
    };

    let earrings_svg = if ap.has_earrings {
        format!(
            r##"<circle cx="{el:.1}" cy="57.2" r="1.7" fill="#D4B05B" stroke="#FFFFFF" stroke-width="0.4"/><circle cx="{er:.1}" cy="57.2" r="1.7" fill="#D4B05B" stroke="#FFFFFF" stroke-width="0.4"/>"##,
            el = 50.0 - ap.head_rx - 0.5,
            er = 50.0 + ap.head_rx + 0.5
        )
    } else {
        String::new()
    };

    let blush_svg = if ap.has_blush {
        format!(
            r##"<ellipse cx="{bl:.1}" cy="57.2" rx="4.6" ry="2.5" fill="#D47470" fill-opacity="0.18"/><ellipse cx="{br:.1}" cy="57.2" rx="4.6" ry="2.5" fill="#D47470" fill-opacity="0.18"/>"##,
            bl = 50.0 - ap.eye_sep - 2.0,
            br = 50.0 + ap.eye_sep + 2.0
        )
    } else {
        String::new()
    };

    let wrinkle_svg = if ap.has_wrinkles {
        r##"<path d="M37,39 Q50,36.8 63,39" fill="none" stroke="#5E402B" stroke-opacity="0.22" stroke-width="1.05" stroke-linecap="round"/><path d="M40,42 Q50,40.5 60,42" fill="none" stroke="#5E402B" stroke-opacity="0.14" stroke-width="0.85" stroke-linecap="round"/>"##
    } else {
        ""
    };

    let brow_y = ap.eye_y - 6.6;
    let mouth_y = 65.5;
    let mouth_ctrl = mouth_y + ap.smile_curve;

    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 100 100">"##,
            r##"<defs>"##,
            r##"<linearGradient id="bgG" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="{bg}"/><stop offset="100%" stop-color="{bg_dark}"/></linearGradient>"##,
            r##"<radialGradient id="haloG" cx="0.5" cy="0.44" r="0.42"><stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.62"/><stop offset="100%" stop-color="#FFFFFF" stop-opacity="0.0"/></radialGradient>"##,
            r##"<linearGradient id="suitG" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="{suit_hi}"/><stop offset="55%" stop-color="{suit}"/><stop offset="100%" stop-color="{suit_sh}"/></linearGradient>"##,
            r##"<linearGradient id="faceG" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="{skin_hi}"/><stop offset="65%" stop-color="{skin}"/><stop offset="100%" stop-color="{skin_sh}"/></linearGradient>"##,
            r##"</defs>"##,
            r##"<rect width="100" height="100" rx="14" fill="url(#bgG)"/>"##,
            r##"<circle cx="50" cy="46" r="42" fill="url(#haloG)"/>"##,
            r##"<rect x="0" y="91" width="100" height="9" fill="{accent}"/>"##,
            r##"<rect x="0" y="91" width="100" height="2" fill="#FFFFFF" fill-opacity="0.28"/>"##,
            "{back_hair}",
            r##"<path d="M11,100 C13,81 27,73 50,73 C73,73 87,81 89,100 Z" fill="url(#suitG)"/>"##,
            r##"<path d="M18,99 C20,86 28,78 39,76 L35,100 Z" fill="#FFFFFF" fill-opacity="0.08"/>"##,
            r##"<polygon points="35.5,75 64.5,75 58,100 42,100" fill="{shirt}"/>"##,
            r##"<polygon points="44,75 56,75 52,86 48,86" fill="{shirt_sh}"/>"##,
            r##"<polygon points="31,75 45.5,99 36,100 25,82" fill="{suit_sh}"/>"##,
            r##"<polygon points="69,75 54.5,99 64,100 75,82" fill="{suit_sh}"/>"##,
            r##"<path d="M35.5,75 L46.5,82 L41,85 L32,76 Z" fill="#FFFFFF" fill-opacity="0.72"/>"##,
            r##"<path d="M64.5,75 L53.5,82 L59,85 L68,76 Z" fill="#FFFFFF" fill-opacity="0.72"/>"##,
            "{tie_or_pin}",
            r##"<rect x="42.2" y="63.5" width="15.6" height="15.5" rx="4.5" fill="{skin}"/>"##,
            r##"<path d="M42.2,69 C45,74 55,74 57.8,69 L57.8,74 C55,77.5 45,77.5 42.2,74 Z" fill="{skin_sh}" fill-opacity="0.55"/>"##,
            r##"<ellipse cx="{ear_lx:.1}" cy="51.2" rx="4.1" ry="6.2" fill="{skin}"/>"##,
            r##"<ellipse cx="{ear_rx:.1}" cy="51.2" rx="4.1" ry="6.2" fill="{skin}"/>"##,
            "{earrings}",
            r##"<ellipse cx="50" cy="48.5" rx="{head_rx:.1}" ry="{head_ry:.1}" fill="url(#faceG)"/>"##,
            "{blush}",
            "{wrinkles}",
            "{beard}",
            r##"<path d="M50,47.5 L48.2,57.2 L52.0,57.2" fill="none" stroke="{skin_sh}" stroke-opacity="0.75" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/>"##,
            r##"<ellipse cx="50" cy="57.6" rx="2.7" ry="1.1" fill="{skin_sh}" fill-opacity="0.28"/>"##,
            r##"<ellipse cx="{lx:.1}" cy="{eye_y:.1}" rx="3.2" ry="2.2" fill="#FFFFFF"/>"##,
            r##"<ellipse cx="{rx:.1}" cy="{eye_y:.1}" rx="3.2" ry="2.2" fill="#FFFFFF"/>"##,
            r##"<circle cx="{lx:.1}" cy="{eye_y:.1}" r="1.8" fill="{eye_color}"/>"##,
            r##"<circle cx="{rx:.1}" cy="{eye_y:.1}" r="1.8" fill="{eye_color}"/>"##,
            r##"<circle cx="{lx:.1}" cy="{eye_y:.1}" r="0.85" fill="#111111"/>"##,
            r##"<circle cx="{rx:.1}" cy="{eye_y:.1}" r="0.85" fill="#111111"/>"##,
            r##"<circle cx="{l_glint:.1}" cy="{glint_y:.1}" r="0.62" fill="#FFFFFF"/>"##,
            r##"<circle cx="{r_glint:.1}" cy="{glint_y:.1}" r="0.62" fill="#FFFFFF"/>"##,
            r##"<path d="M{lid_l1:.1},{lid_y:.1} Q{lx:.1},{lid_top:.1} {lid_l2:.1},{lid_y:.1}" fill="none" stroke="#2A201B" stroke-width="0.95" stroke-linecap="round"/>"##,
            r##"<path d="M{lid_r1:.1},{lid_y:.1} Q{rx:.1},{lid_top:.1} {lid_r2:.1},{lid_y:.1}" fill="none" stroke="#2A201B" stroke-width="0.95" stroke-linecap="round"/>"##,
            r##"<line x1="{lbx1:.1}" y1="{lby1:.1}" x2="{lbx2:.1}" y2="{lby2:.1}" stroke="{hair}" stroke-width="{brow_thick:.1}" stroke-linecap="round"/>"##,
            r##"<line x1="{rbx1:.1}" y1="{rby1:.1}" x2="{rbx2:.1}" y2="{rby2:.1}" stroke="{hair}" stroke-width="{brow_thick:.1}" stroke-linecap="round"/>"##,
            r##"<path d="M42.6,{mouth_y:.1} Q50,{mouth_ctrl:.1} 57.4,{mouth_y:.1}" fill="none" stroke="{lip}" stroke-width="2.05" stroke-linecap="round"/>"##,
            r##"<path d="M46.5,{lip_low:.1} Q50,{lip_low_c:.1} 53.5,{lip_low:.1}" fill="none" stroke="{lip}" stroke-opacity="0.34" stroke-width="1.0" stroke-linecap="round"/>"##,
            "{front_hair}",
            "{glasses}",
            r##"</svg>"##
        ),
        size = size,
        bg = ap.bg_hex,
        bg_dark = bg_dark,
        accent = ap.accent_hex,
        back_hair = back_hair_svg,
        suit_hi = suit_hi,
        suit = ap.suit_hex,
        suit_sh = ap.suit_shadow_hex,
        shirt = ap.shirt_hex,
        shirt_sh = shirt_shadow,
        tie_or_pin = tie_or_pin_svg,
        skin_hi = skin_hi,
        skin = ap.skin_hex,
        skin_sh = ap.skin_shadow_hex,
        ear_lx = 50.0 - ap.head_rx,
        ear_rx = 50.0 + ap.head_rx,
        earrings = earrings_svg,
        head_rx = ap.head_rx,
        head_ry = ap.head_ry,
        blush = blush_svg,
        wrinkles = wrinkle_svg,
        beard = beard_svg,
        lx = lx,
        rx = rx,
        eye_y = ap.eye_y,
        eye_color = ap.eye_hex,
        l_glint = lx - 0.55,
        r_glint = rx - 0.55,
        glint_y = ap.eye_y - 0.65,
        lid_l1 = lx - 3.3,
        lid_l2 = lx + 3.3,
        lid_r1 = rx - 3.3,
        lid_r2 = rx + 3.3,
        lid_y = ap.eye_y - 0.6,
        lid_top = ap.eye_y - 3.1,
        hair = ap.hair_hex,
        lbx1 = lx - 5.2,
        lby1 = brow_y + ap.brow_tilt * 0.4,
        lbx2 = lx + 4.8,
        lby2 = brow_y - ap.brow_tilt * 0.4,
        rbx1 = rx - 4.8,
        rby1 = brow_y - ap.brow_tilt * 0.4,
        rbx2 = rx + 5.2,
        rby2 = brow_y + ap.brow_tilt * 0.4,
        brow_thick = ap.brow_thick,
        mouth_y = mouth_y,
        mouth_ctrl = mouth_ctrl,
        lip = ap.lip_hex,
        lip_low = mouth_y + 2.6,
        lip_low_c = mouth_y + ap.smile_curve * 0.55 + 3.2,
        front_hair = front_hair_svg,
        glasses = glasses_svg,
    )
}

/// Genera el logotipo SVG de un partido político como silueta de grupo de personas (3 figuras)
/// con sombreado de profundidad y contorno nítido.
pub fn build_party_logo_svg(party_color_hex: &str, size: u32) -> String {
    let base = sanitize_hex(party_color_hex);
    let light = shift_hex_brightness(&base, 26);
    let side = shift_hex_brightness(&base, -30);
    let outline = shift_hex_brightness(&base, -58);
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 100 100">"##,
            r##"<defs><linearGradient id="plG" x1="0" y1="0" x2="0" y2="1"><stop offset="0%" stop-color="{light}"/><stop offset="100%" stop-color="{base}"/></linearGradient></defs>"##,
            r##"<circle cx="24" cy="39" r="10.5" fill="{side}" stroke="{outline}" stroke-width="2"/>"##,
            r##"<path d="M6,82 C7,62 14,52 24,52 C34,52 41,62 42,82 Z" fill="{side}" stroke="{outline}" stroke-width="2" stroke-linejoin="round"/>"##,
            r##"<circle cx="76" cy="39" r="10.5" fill="{side}" stroke="{outline}" stroke-width="2"/>"##,
            r##"<path d="M58,82 C59,62 66,52 76,52 C86,52 93,62 94,82 Z" fill="{side}" stroke="{outline}" stroke-width="2" stroke-linejoin="round"/>"##,
            r##"<circle cx="50" cy="31" r="13.5" fill="url(#plG)" stroke="{outline}" stroke-width="2.4"/>"##,
            r##"<path d="M25,86 C26,61 36,48 50,48 C64,48 74,61 75,86 Z" fill="url(#plG)" stroke="{outline}" stroke-width="2.4" stroke-linejoin="round"/>"##,
            r##"<ellipse cx="46" cy="25" rx="4.8" ry="2.8" fill="#FFFFFF" fill-opacity="0.28"/>"##,
            r##"</svg>"##
        ),
        size = size,
        light = light,
        base = base,
        side = side,
        outline = outline,
    )
}

/// Genera un icono SVG compacto de busto de persona sincronizado con `CharacterAppearance`.
pub fn build_mini_person_svg(
    seed: u64,
    gender: GenderPresentation,
    age: u8,
    accent_color_hex: &str,
    size: u32,
) -> String {
    let ap = CharacterAppearance::from_params(seed, gender, age, accent_color_hex);
    let hair_back = match ap.gender {
        GenderPresentation::Feminine => format!(
            r#"<path d="M25,44 C23,21 35,13 50,13 C65,13 77,21 75,44 L76,69 L24,69 Z" fill="{}"/>"#,
            ap.hair_hex
        ),
        _ => String::new(),
    };
    let hair_top = match ap.gender {
        GenderPresentation::Feminine => format!(
            r#"<path d="M28,41 C28,22 38,15 50,15 C62,15 72,22 72,41 C66,28 56,25 50,23 C42,26 33,29 28,41 Z" fill="{}"/>"#,
            ap.hair_hex
        ),
        _ => format!(
            r#"<path d="M29,40 C29,23 39,17 50,17 C61,17 71,23 71,40 C67,29 59,26 50,26 C41,26 33,29 29,40 Z" fill="{}"/>"#,
            ap.hair_hex
        ),
    };
    let beard = match ap.beard {
        BeardStyle::Full | BeardStyle::Goatee => format!(
            r#"<path d="M35,51 C37,62 43,66 50,66 C57,66 63,62 65,51 C61,58 56,60 50,60 C44,60 39,58 35,51 Z" fill="{}" fill-opacity="0.72"/>"#,
            ap.hair_hex
        ),
        _ => String::new(),
    };
    let glasses = if ap.glasses != GlassesStyle::None {
        r##"<g fill="none" stroke="#252B33" stroke-width="1.8"><rect x="35" y="40" width="11" height="7.5" rx="2"/><rect x="54" y="40" width="11" height="7.5" rx="2"/><line x1="46" y1="43.5" x2="54" y2="43.5"/></g>"##
    } else {
        ""
    };
    let tie = if ap.has_tie {
        format!(
            r#"<polygon points="46,72 54,72 52.5,96 47.5,96" fill="{}"/>"#,
            ap.accent_hex
        )
    } else {
        format!(
            r#"<circle cx="38" cy="83" r="3.4" fill="{}"/>"#,
            ap.accent_hex
        )
    };
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 100 100">"##,
            r##"<rect width="100" height="100" rx="16" fill="{bg}"/>"##,
            r##"<rect x="0" y="90" width="100" height="10" rx="4" fill="{accent}"/>"##,
            "{hair_back}",
            r##"<path d="M16,96 C18,75 30,66 50,66 C70,66 82,75 84,96 Z" fill="{suit}"/>"##,
            r##"<polygon points="40,68 60,68 55,96 45,96" fill="{shirt}"/>"##,
            "{tie}",
            r##"<rect x="43" y="56" width="14" height="14" rx="4" fill="{skin}"/>"##,
            r##"<ellipse cx="50" cy="43" rx="21" ry="24" fill="{skin}"/>"##,
            "{beard}",
            "{hair_top}",
            r##"<circle cx="42" cy="44" r="2.2" fill="{eye}"/>"##,
            r##"<circle cx="58" cy="44" r="2.2" fill="{eye}"/>"##,
            r##"<circle cx="41.3" cy="43.3" r="0.7" fill="#FFFFFF"/>"##,
            r##"<circle cx="57.3" cy="43.3" r="0.7" fill="#FFFFFF"/>"##,
            "{glasses}",
            r##"<path d="M44,54 Q50,58 56,54" fill="none" stroke="{lip}" stroke-width="2" stroke-linecap="round"/>"##,
            r##"</svg>"##
        ),
        size = size,
        bg = ap.bg_hex,
        accent = ap.accent_hex,
        hair_back = hair_back,
        suit = ap.suit_hex,
        shirt = ap.shirt_hex,
        tie = tie,
        skin = ap.skin_hex,
        beard = beard,
        hair_top = hair_top,
        eye = ap.eye_hex,
        glasses = glasses,
        lip = ap.lip_hex,
    )
}

/// Genera un icono SVG plano y nítido (compatible con LunaSVG 3.2.1) para cada categoría de ley real.
pub fn build_category_icon_svg(category: &str, size: u32) -> String {
    let sz = size.clamp(24, 256);
    let (bg, border, body) = match category.trim().to_lowercase().as_str() {
        "robo" => (
            "#2B2118",
            "#E08A3C",
            concat!(
                r##"<rect x="17" y="29" width="30" height="22" rx="4" fill="#E08A3C"/>"##,
                r##"<path d="M23,29 V22 C23,16.5 27,13 32,13 C37,13 41,16.5 41,22" fill="none" stroke="#F4D3AE" stroke-width="4" stroke-linecap="round"/>"##,
                r##"<circle cx="32" cy="39" r="3.4" fill="#2B2118"/>"##,
                r##"<rect x="30.3" y="40" width="3.4" height="6.2" rx="1.2" fill="#2B2118"/>"##,
                r##"<line x1="40" y1="18" x2="49" y2="12" stroke="#F26B5B" stroke-width="3" stroke-linecap="round"/>"##
            ),
        ),
        "asesinato" => (
            "#2E1719",
            "#D95353",
            concat!(
                r##"<path d="M32,10 L50,18 V32 C50,43 42,50.5 32,54 C22,50.5 14,43 14,32 V18 Z" fill="#D95353"/>"##,
                r##"<path d="M32,16 L44,21.5 V31.5 C44,39.5 38.5,45 32,48 C25.5,45 20,39.5 20,31.5 V21.5 Z" fill="#2E1719"/>"##,
                r##"<rect x="29.5" y="22" width="5" height="14" rx="2" fill="#FDE8E8"/>"##,
                r##"<circle cx="32" cy="41.5" r="2.8" fill="#FDE8E8"/>"##
            ),
        ),
        "pib" => (
            "#162822",
            "#3FB68B",
            concat!(
                r##"<rect x="14" y="39" width="8" height="13" rx="2" fill="#2B7A5E"/>"##,
                r##"<rect x="27" y="31" width="8" height="21" rx="2" fill="#369A76"/>"##,
                r##"<rect x="40" y="22" width="8" height="30" rx="2" fill="#4AD29E"/>"##,
                r##"<polyline points="14,32 28,23 36,26 48,14" fill="none" stroke="#E8FBF3" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>"##,
                r##"<polygon points="41,13 51,11 49,21" fill="#E8FBF3"/>"##
            ),
        ),
        "inmigracion" => (
            "#152533",
            "#4A9FE0",
            concat!(
                r##"<circle cx="32" cy="32" r="19" fill="none" stroke="#4A9FE0" stroke-width="3.5"/>"##,
                r##"<ellipse cx="32" cy="32" rx="9" ry="19" fill="none" stroke="#4A9FE0" stroke-width="2.4"/>"##,
                r##"<line x1="13" y1="32" x2="51" y2="32" stroke="#4A9FE0" stroke-width="2.2"/>"##,
                r##"<polyline points="18,22 10,26 18,30" fill="none" stroke="#E5F3FF" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>"##,
                r##"<line x1="12" y1="26" x2="29" y2="26" stroke="#E5F3FF" stroke-width="2.8" stroke-linecap="round"/>"##,
                r##"<polyline points="46,34 54,38 46,42" fill="none" stroke="#E5F3FF" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>"##,
                r##"<line x1="35" y1="38" x2="52" y2="38" stroke="#E5F3FF" stroke-width="2.8" stroke-linecap="round"/>"##
            ),
        ),
        "representacion" => (
            "#1D2136",
            "#7B8CEB",
            concat!(
                r##"<rect x="13" y="30" width="38" height="22" rx="4" fill="#4C5EB8"/>"##,
                r##"<rect x="20" y="34" width="24" height="4" rx="2" fill="#1D2136"/>"##,
                r##"<rect x="23" y="12" width="18" height="21" rx="2" fill="#EEF1FF"/>"##,
                r##"<polyline points="27,22 30.8,26 37.5,18" fill="none" stroke="#3B55C4" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>"##,
                r##"<rect x="18" y="42" width="28" height="3.5" rx="1.5" fill="#9AA9F5"/>"##
            ),
        ),
        "inflacion" => (
            "#301F1A",
            "#EE7A4B",
            concat!(
                r##"<circle cx="24" cy="36" r="10.5" fill="#EE7A4B"/>"##,
                r##"<circle cx="24" cy="36" r="6.8" fill="none" stroke="#FFF1EA" stroke-width="2"/>"##,
                r##"<polyline points="17,19 29,25 38,18 50,28" fill="none" stroke="#FFD6C2" stroke-width="3.4" stroke-linecap="round" stroke-linejoin="round"/>"##,
                r##"<polygon points="44,29 52,30 51,21" fill="#FFD6C2"/>"##,
                r##"<path d="M41,37 C46,41 48,45.5 48,48.5 C48,52 45,54 41.5,54 C38,54 35,51.5 35,48.2 C35,44.8 38.5,41.2 41,37 Z" fill="#F25C43"/>"##
            ),
        ),
        "impuestos" => (
            "#2B2616",
            "#DFBA4F",
            concat!(
                r##"<rect x="17" y="11" width="30" height="42" rx="4" fill="#3B331D" stroke="#DFBA4F" stroke-width="2.8"/>"##,
                r##"<line x1="25" y1="39" x2="39" y2="23" stroke="#FFF4CE" stroke-width="3.2" stroke-linecap="round"/>"##,
                r##"<circle cx="25.5" cy="24.5" r="3.4" fill="#DFBA4F"/>"##,
                r##"<circle cx="38.5" cy="37.5" r="3.4" fill="#DFBA4F"/>"##,
                r##"<line x1="23" y1="46" x2="41" y2="46" stroke="#BFA043" stroke-width="2.5" stroke-linecap="round"/>"##
            ),
        ),
        "justicia" => (
            "#261C2E",
            "#C8A45D",
            concat!(
                r##"<line x1="32" y1="13" x2="32" y2="49" stroke="#C8A45D" stroke-width="3.2" stroke-linecap="round"/>"##,
                r##"<rect x="20" y="48" width="24" height="5" rx="2.5" fill="#C8A45D"/>"##,
                r##"<line x1="15" y1="21" x2="49" y2="21" stroke="#F1E0B6" stroke-width="3" stroke-linecap="round"/>"##,
                r##"<polygon points="15,21 9,35 21,35" fill="#9E7FD1" stroke="#F1E0B6" stroke-width="1.6"/>"##,
                r##"<polygon points="49,21 43,35 55,35" fill="#9E7FD1" stroke="#F1E0B6" stroke-width="1.6"/>"##,
                r##"<circle cx="32" cy="14" r="3.2" fill="#F1E0B6"/>"##
            ),
        ),
        "trabajo" => (
            "#152A2E",
            "#4FB3BF",
            concat!(
                r##"<rect x="13" y="24" width="38" height="26" rx="4" fill="#234850" stroke="#4FB3BF" stroke-width="2.8"/>"##,
                r##"<path d="M24,24 V18 C24,15.5 26,14 28.5,14 H35.5 C38,14 40,15.5 40,18 V24" fill="none" stroke="#B6EFF5" stroke-width="3" stroke-linecap="round"/>"##,
                r##"<line x1="13" y1="35" x2="51" y2="35" stroke="#4FB3BF" stroke-width="2.4"/>"##,
                r##"<rect x="27.5" y="31" width="9" height="8" rx="2" fill="#E3FAFC"/>"##
            ),
        ),
        "educacion" => (
            "#182B20",
            "#62C370",
            concat!(
                r##"<polygon points="32,14 54,24 32,34 10,24" fill="#62C370" stroke="#E4FCE8" stroke-width="2"/>"##,
                r##"<path d="M19,30 V43 C19,46 25,49 32,49 C39,49 45,46 45,43 V30" fill="#23422E" stroke="#A6EBB0" stroke-width="2.4"/>"##,
                r##"<line x1="51" y1="25" x2="51" y2="41" stroke="#F4D36E" stroke-width="2.8" stroke-linecap="round"/>"##,
                r##"<circle cx="51" cy="43" r="2.8" fill="#F4D36E"/>"##
            ),
        ),
        _ => (
            "#1B2633",
            "#5B86B2",
            concat!(
                r##"<rect x="16" y="14" width="32" height="36" rx="4" fill="#2A3E54" stroke="#7EA7D1" stroke-width="2.6"/>"##,
                r##"<line x1="23" y1="24" x2="41" y2="24" stroke="#DCEBFF" stroke-width="2.8" stroke-linecap="round"/>"##,
                r##"<line x1="23" y1="32" x2="41" y2="32" stroke="#DCEBFF" stroke-width="2.8" stroke-linecap="round"/>"##,
                r##"<line x1="23" y1="40" x2="35" y2="40" stroke="#9FC2E6" stroke-width="2.8" stroke-linecap="round"/>"##
            ),
        ),
    };
    format!(
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{sz}" height="{sz}" viewBox="0 0 64 64">"##,
            r##"<rect x="2" y="2" width="60" height="60" rx="14" fill="{bg}" stroke="{border}" stroke-width="3"/>"##,
            "{body}",
            r##"</svg>"##
        ),
        sz = sz,
        bg = bg,
        border = border,
        body = body,
    )
}

