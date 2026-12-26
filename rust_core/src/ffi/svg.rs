//! Funciones FFI para generadores procedurales SVG y nombres de políticos.
//!
//! Propósito y lógica:
//! - Expone generación de retratos SVG completos, miniaturas de personas, emblemas de
//!   partidos y nombres realistas por país sin exponer panics a C++.

use super::{cstr_to_string, string_to_c};
use crate::models::GenderPresentation;
use crate::name_gen::generate_person_name;
use crate::svg_portrait::{
    build_category_icon_svg, build_mini_person_svg, build_party_logo_svg, build_portrait_svg,
};
use std::os::raw::c_char;
use std::panic::catch_unwind;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_portrait_svg(
    seed: i64,
    gender_key: *const c_char,
    age: i64,
    accent_hex: *const c_char,
    size: i64,
) -> *mut c_char {
    catch_unwind(|| {
        let g = match cstr_to_string(gender_key).as_str() {
            "Feminine" | "f" => GenderPresentation::Feminine,
            "Neutral" | "n" => GenderPresentation::Neutral,
            _ => GenderPresentation::Masculine,
        };
        string_to_c(build_portrait_svg(
            seed.max(1) as u64,
            g,
            age.clamp(22, 85) as u8,
            &cstr_to_string(accent_hex),
            size.clamp(48, 512) as u32,
        ))
    })
    .unwrap_or_else(|_| string_to_c(String::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_mini_person_svg(
    seed: i64,
    gender_key: *const c_char,
    age: i64,
    accent_hex: *const c_char,
    size: i64,
) -> *mut c_char {
    catch_unwind(|| {
        let g = match cstr_to_string(gender_key).as_str() {
            "Feminine" | "f" => GenderPresentation::Feminine,
            "Neutral" | "n" => GenderPresentation::Neutral,
            _ => GenderPresentation::Masculine,
        };
        string_to_c(build_mini_person_svg(
            seed.max(1) as u64,
            g,
            age.clamp(22, 85) as u8,
            &cstr_to_string(accent_hex),
            size.clamp(32, 256) as u32,
        ))
    })
    .unwrap_or_else(|_| string_to_c(String::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_party_logo_svg(
    color_hex: *const c_char,
    size: i64,
) -> *mut c_char {
    catch_unwind(|| {
        string_to_c(build_party_logo_svg(
            &cstr_to_string(color_hex),
            size.clamp(32, 256) as u32,
        ))
    })
    .unwrap_or_else(|_| string_to_c(String::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_category_icon_svg(
    category: *const c_char,
    size: i64,
) -> *mut c_char {
    catch_unwind(|| {
        string_to_c(build_category_icon_svg(
            &cstr_to_string(category),
            size.clamp(24, 256) as u32,
        ))
    })
    .unwrap_or_else(|_| string_to_c(String::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_random_name(
    seed: i64,
    country_id: *const c_char,
) -> *mut c_char {
    catch_unwind(|| {
        let (name, gender) = generate_person_name(seed.max(1) as u64, &cstr_to_string(country_id));
        let g = match gender {
            GenderPresentation::Feminine => "Feminine",
            GenderPresentation::Masculine => "Masculine",
            GenderPresentation::Neutral => "Neutral",
        };
        string_to_c(format!("{name}|{g}"))
    })
    .unwrap_or_else(|_| string_to_c("Ciudadano|Masculine".to_string()))
}
