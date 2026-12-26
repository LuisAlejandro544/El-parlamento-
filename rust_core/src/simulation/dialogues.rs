//! Cargador y parser de diálogos parlamentarios desde archivos `.txt` moddeables.
//!
//! Propósito y lógica:
//! - Lee plantillas sencillas `ROL|POSTURA|texto` desde `assets/data/dialogues/*.txt`
//!   (incrustadas por `include_str!` como respaldo y sobrescribibles en caliente desde
//!   `<filesDir>/mods/dialogues/` mediante la API C ABI `pulso_set_dialogue_txt`).
//! - Sustituye marcadores `{nombre}`, `{partido}`, `{ley}`, `{categoria}`, `{pib}` e `{ingresos}`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone)]
pub struct DialogueTemplate {
    pub role: String,
    pub stance: String,
    pub text: String,
}

static OVERRIDES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn overrides_map() -> &'static Mutex<HashMap<String, String>> {
    OVERRIDES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registra o sobrescribe el contenido `.txt` de diálogos para una categoría (`"general"`, `"robo"`, etc.).
pub fn set_dialogue_txt_override(category: &str, txt_content: &str) {
    let key = category.trim().to_lowercase();
    if key.is_empty() || txt_content.trim().is_empty() {
        return;
    }
    if let Ok(mut guard) = overrides_map().lock() {
        guard.insert(key, txt_content.to_string());
    }
}

fn embedded_txt(category: &str) -> &'static str {
    match category {
        "robo" => include_str!("../../../assets/data/dialogues/robo.txt"),
        "asesinato" => include_str!("../../../assets/data/dialogues/asesinato.txt"),
        "pib" => include_str!("../../../assets/data/dialogues/pib.txt"),
        "inmigracion" => include_str!("../../../assets/data/dialogues/inmigracion.txt"),
        "representacion" => include_str!("../../../assets/data/dialogues/representacion.txt"),
        "inflacion" => include_str!("../../../assets/data/dialogues/inflacion.txt"),
        "impuestos" => include_str!("../../../assets/data/dialogues/impuestos.txt"),
        "justicia" => include_str!("../../../assets/data/dialogues/justicia.txt"),
        "trabajo" => include_str!("../../../assets/data/dialogues/trabajo.txt"),
        "educacion" => include_str!("../../../assets/data/dialogues/educacion.txt"),
        _ => include_str!("../../../assets/data/dialogues/general.txt"),
    }
}

fn parse_txt(raw: &str) -> Vec<DialogueTemplate> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(3, '|');
        let (Some(role), Some(stance), Some(text)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if !text.trim().is_empty() {
            out.push(DialogueTemplate {
                role: role.trim().to_uppercase(),
                stance: stance.trim().to_lowercase(),
                text: text.trim().to_string(),
            });
        }
    }
    out
}

/// Obtiene una frase para `(category, role)` combinando override `.txt`, categoría embebida y `general.txt`.
pub fn render_dialogue_line(
    category: &str,
    role: &str,
    speaker_name: &str,
    party_name: &str,
    law_title: &str,
    category_label: &str,
    gdp_delta_str: &str,
    revenue_delta_str: &str,
    seed_idx: usize,
) -> (String, String) {
    let cat_key = category.trim().to_lowercase();
    let role_key = role.trim().to_uppercase();

    let mut candidates: Vec<DialogueTemplate> = Vec::new();
    if let Ok(guard) = overrides_map().lock() {
        if let Some(custom) = guard.get(&cat_key) {
            candidates = parse_txt(custom)
                .into_iter()
                .filter(|t| t.role == role_key)
                .collect();
        }
        if candidates.is_empty() {
            if let Some(custom_gen) = guard.get("general") {
                candidates = parse_txt(custom_gen)
                    .into_iter()
                    .filter(|t| t.role == role_key)
                    .collect();
            }
        }
    }
    if candidates.is_empty() {
        candidates = parse_txt(embedded_txt(&cat_key))
            .into_iter()
            .filter(|t| t.role == role_key)
            .collect();
    }
    if candidates.is_empty() {
        candidates = parse_txt(embedded_txt("general"))
            .into_iter()
            .filter(|t| t.role == role_key)
            .collect();
    }

    let (stance, template) = if !candidates.is_empty() {
        let pick = &candidates[seed_idx % candidates.len()];
        (pick.stance.clone(), pick.text.clone())
    } else {
        ("neutral".to_string(), "{nombre} ({partido}) interviene sobre {ley}.".to_string())
    };

    let rendered = template
        .replace("{nombre}", speaker_name)
        .replace("{partido}", party_name)
        .replace("{ley}", law_title)
        .replace("{categoria}", category_label)
        .replace("{pib}", gdp_delta_str)
        .replace("{ingresos}", revenue_delta_str);
    (stance, rendered)
}
