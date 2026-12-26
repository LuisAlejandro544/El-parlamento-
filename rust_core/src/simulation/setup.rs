//! Inicialización de datos base para cada partida de Pulso Cívico.
//!
//! Propósito y lógica:
//! - Provee indicadores macroeconómicos iniciales por país (`MEX`, `ARG`, `COL`).
//! - Construye partidos políticos predeterminados (sin marcas registradas), muestra de
//!   legisladores, políticos personalizados y leyes iniciales evaluadas por Lua 5.5.1.

use super::alloc_id;
use crate::lua_bridge::LuaRulesEngine;
use crate::models::*;
use crate::name_gen::{DetRng, generate_person_name};
use std::collections::HashMap;

const DEFAULT_OCCUPATIONS: &[&str] = &[
    "Abogado constitucionalista",
    "Economista",
    "Médico cirujano",
    "Docente universitario",
    "Ingeniero civil",
    "Empresario regional",
    "Periodista político",
    "Representante sindical",
    "Productor agrícola",
    "Administrador público",
];

pub(super) fn initial_indicators(country_id: &str) -> CountryIndicators {
    let mut ind = match country_id {
        "MEX" => CountryIndicators {
            gdp_growth: 2.3,
            inflation: 4.1,
            unemployment: 2.9,
            fiscal_balance_pct: -3.2,
            equality_index: 54.0,
            environment_index: 52.0,
            institutional_trust: 46.0,
            security_index: 44.0,
            gdp_billion_usd: 1_788.0,
            population_millions: 129.8,
            gdp_per_capita_usd: 13_775.0,
            annual_revenue_b: 412.0,
            annual_expense_b: 469.0,
            national_budget_b: 92.0,
            theft_rate: 790.0,
            murder_rate: 24.8,
            immigration_net_k: 45.0,
            democracy_index: 59.0,
            happiness_index: 61.0,
        },
        "ARG" => CountryIndicators {
            gdp_growth: 1.9,
            inflation: 18.5,
            unemployment: 6.4,
            fiscal_balance_pct: -1.1,
            equality_index: 59.0,
            environment_index: 61.0,
            institutional_trust: 42.0,
            security_index: 52.0,
            gdp_billion_usd: 640.0,
            population_millions: 46.7,
            gdp_per_capita_usd: 13_704.0,
            annual_revenue_b: 148.0,
            annual_expense_b: 155.0,
            national_budget_b: 34.0,
            theft_rate: 840.0,
            murder_rate: 4.6,
            immigration_net_k: 12.0,
            democracy_index: 66.0,
            happiness_index: 54.0,
        },
        _ => CountryIndicators {
            gdp_growth: 2.6,
            inflation: 5.4,
            unemployment: 8.8,
            fiscal_balance_pct: -3.8,
            equality_index: 51.0,
            environment_index: 66.0,
            institutional_trust: 45.0,
            security_index: 47.0,
            gdp_billion_usd: 363.0,
            population_millions: 52.2,
            gdp_per_capita_usd: 6_954.0,
            annual_revenue_b: 88.0,
            annual_expense_b: 102.0,
            national_budget_b: 24.0,
            theft_rate: 720.0,
            murder_rate: 25.4,
            immigration_net_k: 85.0,
            democracy_index: 63.0,
            happiness_index: 58.0,
        },
    };
    ind.recompute_derived();
    ind
}

pub(super) fn normalize_secondary_ideology(
    primary_id: &str,
    secondary: Option<&str>,
) -> Option<String> {
    secondary
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("none")
                && !s.eq_ignore_ascii_case("ninguna")
                && !s.eq_ignore_ascii_case(primary_id)
        })
        .map(|s| find_ideology_preset(s).id)
        .filter(|sec_id| sec_id != primary_id)
}

pub(super) fn build_custom_politician(
    id: u64,
    party_id: &str,
    home_state: &str,
    color_hex: &str,
    role: &str,
    spec: &CustomPersonSpec,
) -> Result<Politician, String> {
    let clean_name = spec.full_name.trim();
    if clean_name.len() < 3 {
        return Err("El nombre de la persona debe tener al menos 3 caracteres.".to_string());
    }
    let clean_occ = spec.occupation.trim();
    if clean_occ.len() < 2 {
        return Err("Indica la ocupación o trabajo de la persona.".to_string());
    }
    if !(22..=85).contains(&spec.age) {
        return Err("La edad debe estar entre 22 y 85 años.".to_string());
    }
    if spec.monthly_salary < 0.0 || !spec.monthly_salary.is_finite() {
        return Err("El sueldo mensual debe ser un monto válido mayor o igual a 0.".to_string());
    }
    let gender = match spec.gender.as_str() {
        "Feminine" | "f" | "Femenino" => GenderPresentation::Feminine,
        "Neutral" | "n" | "neutral" => GenderPresentation::Neutral,
        _ => GenderPresentation::Masculine,
    };
    let prim_id = find_ideology_preset(&spec.ideology_primary).id;
    let sec_id = normalize_secondary_ideology(&prim_id, spec.ideology_secondary.as_deref());
    let ideo = combine_ideologies(&prim_id, sec_id.as_deref());
    Ok(Politician {
        id,
        seed: spec.seed.max(1),
        full_name: clean_name.to_string(),
        gender,
        age: spec.age,
        party_id: party_id.to_string(),
        state_id: home_state.to_string(),
        role: role.to_string(),
        chamber: "Ejecutivo".to_string(),
        occupation: clean_occ.to_string(),
        monthly_salary: spec.monthly_salary.clamp(0.0, 2_000_000.0),
        ideology_primary: prim_id,
        ideology_secondary: sec_id,
        ideology: ideo,
        loyalty: 1.0,
        charisma: 0.74,
        svg_color: color_hex.to_string(),
    })
}

pub(super) fn build_default_parties(
    country_id: &str,
    states: &[StateRegion],
    lua: &LuaRulesEngine,
    rng: &mut DetRng,
    next_id: &mut u64,
) -> Vec<PoliticalParty> {
    // Arquetipos políticos realistas sin nombres comerciales ni marcas registradas (con 1 o 2 ideologías).
    let templates: Vec<(&str, &str, &str, &str, Option<&str>, f32)> = match country_id {
        "MEX" => vec![
            ("Transformación Popular", "TP", "#7A2326", "populismo", Some("progresismo"), 38.0),
            ("Alianza Cívica Nacional", "ACN", "#234C8A", "conservadurismo", Some("liberalismo"), 24.0),
            ("Frente Federal Democrático", "FFD", "#2F6F4E", "centrismo", Some("federalismo"), 16.0),
            ("Movimiento Ciudadano Libre", "MCL", "#C26D27", "socialdemocracia", Some("progresismo"), 13.0),
            ("Bloque Verde Social", "BVS", "#3E7A3F", "ecologismo", None, 9.0),
        ],
        "ARG" => vec![
            ("Unión Justicialista Federal", "UJF", "#2D6A9F", "populismo", Some("nacionalismo"), 32.0),
            ("Coalición Liberal Austral", "CLA", "#5B3E7A", "libertarismo", Some("liberalismo"), 28.0),
            ("Pacto Republicano del Sur", "PRS", "#B88A1E", "liberalismo", Some("conservadurismo"), 22.0),
            ("Frente Cívico Radical", "FCR", "#A63434", "socialdemocracia", Some("federalismo"), 11.0),
            ("Izquierda Obrera Unida", "IOU", "#7D202A", "socialismo", None, 7.0),
        ],
        _ => vec![
            ("Pacto Social Andino", "PSA", "#6E2C4C", "progresismo", Some("ecologismo"), 29.0),
            ("Centro Republicano", "CR", "#254E7C", "conservadurismo", Some("nacionalismo"), 24.0),
            ("Partido Liberal Reformista", "PLR", "#A83333", "liberalismo", Some("centrismo"), 18.0),
            ("Coalición Verde Esperanza", "CVE", "#2F7047", "ecologismo", Some("socialdemocracia"), 15.0),
            ("Unidad Conservadora", "UC", "#395276", "democracia_cristiana", Some("conservadurismo"), 14.0),
        ],
    };

    templates
        .into_iter()
        .enumerate()
        .map(|(idx, (name, acronym, color, prim_id, sec_id, base_pct))| {
            let pid = format!("{country_id}_{acronym}");
            let ideo = combine_ideologies(prim_id, sec_id);
            let seed = rng.next_u64();
            let (full_name, gender) = generate_person_name(seed, country_id);
            let home_state = states
                .get(idx % states.len().max(1))
                .map(|s| s.id.clone())
                .unwrap_or_else(|| "NAT".to_string());
            let occupation = rng.pick(DEFAULT_OCCUPATIONS).to_string();
            let salary = (48_000.0 + (rng.next_u64() % 45) as f64 * 1_500.0).round();
            let leader = Politician {
                id: alloc_id(next_id),
                seed,
                full_name,
                gender,
                age: 38 + (rng.next_u64() % 28) as u8,
                party_id: pid.clone(),
                state_id: home_state,
                role: if idx == 0 { "Presidencia / Dirigente".to_string() } else { "Dirigente Nacional".to_string() },
                chamber: "Ejecutivo".to_string(),
                occupation,
                monthly_salary: salary,
                ideology_primary: prim_id.to_string(),
                ideology_secondary: sec_id.map(str::to_string),
                ideology: ideo,
                loyalty: 1.0,
                charisma: rng.range_f32(0.55, 0.92),
                svg_color: color.to_string(),
            };

            let mut state_support = HashMap::new();
            for st in states {
                let res = lua.state_resonance(&ideo, st.econ_bias, st.social_bias, st.urbanization);
                let val = (base_pct * res * rng.range_f32(0.88, 1.14)).clamp(1.5, 68.0);
                state_support.insert(st.id.clone(), val);
            }

            PoliticalParty {
                id: pid,
                name: name.to_string(),
                acronym: acronym.to_string(),
                color_hex: color.to_string(),
                primary_ideology: prim_id.to_string(),
                secondary_ideology: sec_id.map(str::to_string),
                ideology: ideo,
                is_player: idx == 0,
                is_custom: false,
                funds: 3_500_000.0 - (idx as f64 * 320_000.0),
                monthly_income: 520_000.0 - (idx as f64 * 45_000.0),
                momentum: 0.0,
                national_support: base_pct,
                lower_seats: 0,
                upper_seats: 0,
                leader,
                secretary: None,
                state_support,
                support_history: Vec::new(),
                relation_with_player: if idx == 0 { 1.0 } else { 0.0 },
                relations: HashMap::new(),
                in_coalition: idx == 0,
            }
        })
        .collect()
}

pub(super) fn rebuild_legislators_sample(state: &mut GameState, rng: &mut DetRng) {
    // Conserva secretarios personalizados creados por el jugador.
    let preserved: Vec<Politician> = state
        .parties
        .iter()
        .filter_map(|p| p.secretary.clone())
        .collect();
    state.legislators.clear();
    let party_meta: Vec<(String, String, String, Option<String>, IdeologyVector)> = state
        .parties
        .iter()
        .map(|p| {
            (
                p.id.clone(),
                p.color_hex.clone(),
                p.primary_ideology.clone(),
                p.secondary_ideology.clone(),
                p.ideology,
            )
        })
        .collect();
    for (pid, color, prim, sec, ideo) in party_meta {
        for i in 0..6 {
            let seed = rng.next_u64();
            let (full_name, gender) = generate_person_name(seed, &state.country.id);
            let st_id = state
                .states
                .get(rng.next_usize(state.states.len().max(1)))
                .map(|s| s.id.clone())
                .unwrap_or_else(|| "NAT".to_string());
            let occupation = rng.pick(DEFAULT_OCCUPATIONS).to_string();
            let salary = (32_000.0 + (rng.next_u64() % 42) as f64 * 1_250.0).round();
            state.legislators.push(Politician {
                id: alloc_id(&mut state.next_id),
                seed,
                full_name,
                gender,
                age: 30 + (rng.next_u64() % 38) as u8,
                party_id: pid.clone(),
                state_id: st_id,
                role: if i == 0 { "Coordinador de Bancada".to_string() } else { "Legislador".to_string() },
                chamber: if i % 3 == 0 {
                    state.country.upper_house_name.clone()
                } else {
                    state.country.lower_house_name.clone()
                },
                occupation,
                monthly_salary: salary,
                ideology_primary: prim.clone(),
                ideology_secondary: sec.clone(),
                ideology: ideo,
                loyalty: rng.range_f32(0.62, 0.96),
                charisma: rng.range_f32(0.40, 0.86),
                svg_color: color.clone(),
            });
        }
    }
    for sec in preserved {
        if !state.legislators.iter().any(|l| l.id == sec.id) {
            state.legislators.push(sec);
        }
    }
}

pub(super) fn build_initial_laws(
    country_id: &str,
    parties: &[PoliticalParty],
    lua: &LuaRulesEngine,
) -> Vec<Law> {
    let lead_id = parties.first().map(|p| p.id.clone()).unwrap_or_default();
    let specs: Vec<(&str, &str, &str, &str, Vec<LawClause>)> = vec![
        (
            "TAX",
            "Ley General Tributaria",
            "impuestos",
            "Define las tasas del impuesto corporativo, IVA y patrimonio neto.",
            vec![
                LawClause { key: "corp_tax".into(), label: "Impuesto Corporativo".into(), value: if country_id == "ARG" { 30.0 } else { 28.0 }, min_value: 15.0, max_value: 42.0, step: 1.0, unit: "%".into() },
                LawClause { key: "vat_rate".into(), label: "IVA General".into(), value: if country_id == "ARG" { 21.0 } else if country_id == "COL" { 19.0 } else { 16.0 }, min_value: 8.0, max_value: 25.0, step: 0.5, unit: "%".into() },
                LawClause { key: "wealth_tax".into(), label: "Impuesto a Grandes Patrimonios".into(), value: 0.5, min_value: 0.0, max_value: 3.0, step: 0.25, unit: "%".into() },
            ],
        ),
        (
            "HLT",
            "Sistema Nacional de Salud",
            "salud",
            "Regula el presupuesto sanitario público y la participación privada.",
            vec![
                LawClause { key: "health_budget".into(), label: "Presupuesto de Salud".into(), value: 4.5, min_value: 2.0, max_value: 9.0, step: 0.25, unit: "% PIB".into() },
                LawClause { key: "private_participation".into(), label: "Participación Privada".into(), value: 30.0, min_value: 0.0, max_value: 80.0, step: 5.0, unit: "%".into() },
            ],
        ),
        (
            "EDU",
            "Ley Marco de Educación Pública",
            "educacion",
            "Establece financiamiento escolar, universitario e incentivos docentes.",
            vec![
                LawClause { key: "edu_budget".into(), label: "Presupuesto Educativo".into(), value: 4.8, min_value: 2.5, max_value: 9.0, step: 0.25, unit: "% PIB".into() },
                LawClause { key: "merit_bonus".into(), label: "Bono por Evaluación Docente".into(), value: 15.0, min_value: 0.0, max_value: 40.0, step: 5.0, unit: "%".into() },
            ],
        ),
        (
            "LAB",
            "Código Laboral y Salario Mínimo",
            "trabajo",
            "Fija jornada máxima semanal y política anual de ajuste salarial.",
            vec![
                LawClause { key: "min_wage_delta".into(), label: "Ajuste Salario Mínimo".into(), value: 6.0, min_value: -5.0, max_value: 20.0, step: 1.0, unit: "%".into() },
                LawClause { key: "weekly_hours".into(), label: "Jornada Semanal Máxima".into(), value: if country_id == "MEX" { 48.0 } else { 44.0 }, min_value: 35.0, max_value: 48.0, step: 1.0, unit: "hrs".into() },
            ],
        ),
        (
            "ENV",
            "Ley de Transición Energética y Clima",
            "ambiente",
            "Define impuestos al carbono y metas de energías limpias.",
            vec![
                LawClause { key: "carbon_tax".into(), label: "Impuesto al Carbono".into(), value: 18.0, min_value: 0.0, max_value: 60.0, step: 2.0, unit: "USD/t".into() },
                LawClause { key: "renewable_target".into(), label: "Meta Renovable 2035".into(), value: 35.0, min_value: 10.0, max_value: 90.0, step: 5.0, unit: "%".into() },
            ],
        ),
        (
            "SEC",
            "Ley de Seguridad y Justicia Penal",
            "seguridad",
            "Establece recursos policiales y severidad del código penal.",
            vec![
                LawClause { key: "police_budget".into(), label: "Presupuesto de Seguridad".into(), value: 2.2, min_value: 1.0, max_value: 5.0, step: 0.2, unit: "% PIB".into() },
                LawClause { key: "penalty_level".into(), label: "Rigor del Código Penal".into(), value: 5.0, min_value: 1.0, max_value: 10.0, step: 1.0, unit: "niv".into() },
            ],
        ),
        (
            "TRD",
            "Estatuto de Comercio Exterior",
            "comercio",
            "Regula aranceles promedio y grado de apertura a tratados.",
            vec![
                LawClause { key: "avg_tariff".into(), label: "Arancel Promedio".into(), value: 8.0, min_value: 0.0, max_value: 30.0, step: 1.0, unit: "%".into() },
                LawClause { key: "trade_openness".into(), label: "Apertura Comercial".into(), value: 50.0, min_value: 10.0, max_value: 95.0, step: 5.0, unit: "pts".into() },
            ],
        ),
        (
            "CIV",
            "Carta de Derechos Civiles y Transparencia",
            "derechos",
            "Amplía libertades civiles y obligaciones de rendición de cuentas.",
            vec![
                LawClause { key: "civil_liberties".into(), label: "Alcance de Libertades Civiles".into(), value: 60.0, min_value: 20.0, max_value: 100.0, step: 5.0, unit: "pts".into() },
                LawClause { key: "transparency_req".into(), label: "Transparencia de Gasto".into(), value: 55.0, min_value: 20.0, max_value: 100.0, step: 5.0, unit: "pts".into() },
            ],
        ),
        (
            "ECO",
            "Ley de Inversión Pública y Subsidios",
            "economia",
            "Controla infraestructura pública y subsidios energéticos.",
            vec![
                LawClause { key: "public_investment".into(), label: "Inversión en Infraestructura".into(), value: 4.0, min_value: 1.0, max_value: 9.0, step: 0.25, unit: "% PIB".into() },
                LawClause { key: "energy_subsidy".into(), label: "Subsidio Energético".into(), value: 1.5, min_value: 0.0, max_value: 5.0, step: 0.25, unit: "% PIB".into() },
            ],
        ),
        (
            "INS",
            "Ley Orgánica de Autonomía Regional",
            "institucional",
            "Define el equilibrio entre el gobierno central y los estados/provincias.",
            vec![
                LawClause { key: "state_autonomy".into(), label: "Autonomía Estatal/Provincial".into(), value: 50.0, min_value: 10.0, max_value: 95.0, step: 5.0, unit: "pts".into() },
                LawClause { key: "oversight_strength".into(), label: "Fuerza de Contraloría".into(), value: 60.0, min_value: 20.0, max_value: 100.0, step: 5.0, unit: "pts".into() },
            ],
        ),
    ];

    specs
        .into_iter()
        .map(|(code, title, category, summary, clauses)| {
            let eval = lua.evaluate_law(category, &clauses);
            let is_const = matches!(code, "CIV" | "INS");
            let law_type = if is_const {
                LawType::Constitutional
            } else {
                LawType::Normal
            };
            let voting_threshold = if is_const {
                VotingThreshold::TwoThirds
            } else {
                VotingThreshold::AbsoluteMajority
            };
            Law {
                id: format!("{country_id}_LAW_{code}"),
                title: title.to_string(),
                category: category.to_string(),
                law_type,
                voting_threshold,
                summary: summary.to_string(),
                version: 1,
                enacted_year: 2024,
                author_party_id: lead_id.clone(),
                ideology: eval.ideology,
                fiscal_impact_gdp_pct: eval.fiscal_impact_gdp_pct,
                approval_impact: eval.approval_impact,
                growth_impact: eval.growth_impact,
                equality_impact: eval.equality_impact,
                env_impact: eval.env_impact,
                clauses,
            }
        })
        .collect()
}
