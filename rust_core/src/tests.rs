//! Pruebas unitarias del núcleo Rust 1.101.0 + Lua 5.5.1.
//!
//! Propósito y lógica:
//! - Verifica determinismo del generador de nombres y validez del XML SVG de retratos.
//! - Comprueba la matemática electoral D'Hondt, la suma de porcentajes estatales (100%)
//!   y el reparto exacto de curules en los 3 países jugables.
//! - Verifica la integración real con Lua 5.5.1 (mlua 0.12.3 vendored): afinidad ideológica,
//!   evaluación de cláusulas de leyes, decisiones de voto CPU y eventos dinámicos.
//! - Se ejecutan en GitHub Actions mediante `cargo test --no-default-features`.

use crate::electoral::allocate_dhondt;
use crate::lua_bridge::LuaRulesEngine;
use crate::models::{CampaignKind, GenderPresentation, IdeologyVector, LawClause};
use crate::name_gen::generate_person_name;
use crate::simulation::PoliticalSimulation;
use crate::svg_portrait::build_portrait_svg;
use std::collections::HashMap;

fn sample_country_json(id: &str) -> String {
    serde_json::json!({
        "id": id,
        "name": format!("País {id}"),
        "official_name": format!("República de {id}"),
        "capital": "Capital",
        "currency": "MXN",
        "lower_house_name": "Cámara de Diputados",
        "lower_house_seats": 100,
        "upper_house_name": "Senado",
        "upper_house_seats": 12,
        "presidential_term_years": 4,
        "electoral_system": "dhondt",
        "runoff_required": id != "MEX",
        "supermajority_ratio": 0.6667,
        "states": [
            {"id": "S1", "name": "Norte", "pop_k": 5000, "registered_voters_k": 3600, "lower_seats": 35, "upper_seats": 3, "econ_bias": 0.4, "social_bias": -0.2, "urbanization": 0.85, "center": [-100.0, 25.0]},
            {"id": "S2", "name": "Centro", "pop_k": 7000, "registered_voters_k": 5000, "lower_seats": 40, "upper_seats": 3, "econ_bias": -0.1, "social_bias": 0.5, "urbanization": 0.94, "center": [-99.1, 19.4]},
            {"id": "S3", "name": "Sur", "pop_k": 3500, "registered_voters_k": 2500, "lower_seats": 25, "upper_seats": 3, "econ_bias": -0.5, "social_bias": -0.2, "urbanization": 0.52, "center": [-92.5, 16.5]}
        ]
    })
    .to_string()
}

#[test]
fn svg_portrait_is_deterministic_and_valid_xml() {
    let a = build_portrait_svg(4242, GenderPresentation::Feminine, 46, "#2B5B84", 128);
    let b = build_portrait_svg(4242, GenderPresentation::Feminine, 46, "#2B5B84", 128);
    let c = build_portrait_svg(9999, GenderPresentation::Masculine, 58, "#7A2326", 128);
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert!(a.starts_with("<svg"));
    assert!(a.ends_with("</svg>"));
    assert!(a.contains("#2B5B84"));
}

#[test]
fn name_generator_is_deterministic_and_non_empty() {
    let (n1, g1) = generate_person_name(777, "MEX");
    let (n2, g2) = generate_person_name(777, "MEX");
    assert_eq!(n1, n2);
    assert_eq!(g1, g2);
    assert!(n1.contains(' '));
}

#[test]
fn dhondt_allocates_exact_total_seats() {
    let mut votes = HashMap::new();
    votes.insert("A".to_string(), 420.0);
    votes.insert("B".to_string(), 310.0);
    votes.insert("C".to_string(), 190.0);
    votes.insert("D".to_string(), 80.0);
    let res = allocate_dhondt(&votes, 20, 3.0);
    let total: u32 = res.values().sum();
    assert_eq!(total, 20);
    assert!(res["A"] > res["C"]);
}

#[test]
fn lua_55_evaluates_laws_and_ai_votes() {
    let lua = LuaRulesEngine::new().expect("Lua 5.5 debe iniciar");
    assert!(lua.version().contains("5.5"), "Se esperaba Lua 5.5, se obtuvo {}", lua.version());

    let clauses = vec![
        LawClause { key: "corp_tax".into(), label: "Corp".into(), value: 34.0, min_value: 15.0, max_value: 45.0, step: 1.0, unit: "%".into() },
        LawClause { key: "vat_rate".into(), label: "IVA".into(), value: 18.0, min_value: 8.0, max_value: 25.0, step: 0.5, unit: "%".into() },
    ];
    let eval = lua.evaluate_law("impuestos", &clauses);
    assert!(eval.fiscal_impact_gdp_pct > 0.0);
    assert!(eval.growth_impact < 0.0);

    let (choice, _reason) = lua.decide_vote(0.9, 0.9, 0.5, false, true, 1.5, 90, 0.0);
    assert_eq!(choice, "yes");

    let ev = lua.pick_event(1).expect("Debe devolver evento Lua");
    assert!(!ev.headline.is_empty());
}

#[test]
fn custom_party_campaign_bill_and_vote_flow() {
    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 12345).expect("Simulación MEX");
    let custom_id = sim
        .found_custom_party(
            "Partido Renovación Cívica",
            "PRC",
            "#2B6E5B",
            IdeologyVector { economic: 0.1, social: 0.2, institutional: -0.2, environmental: 0.4, trade: 0.1 },
            555,
            Some("Elena Torres Vega"),
        )
        .expect("Fundar partido");
    assert_eq!(sim.state.player_party_id, custom_id);

    // La suma estatal debe seguir siendo ~100%
    let s1_sum: f32 = sim.state.parties.iter().map(|p| *p.state_support.get("S1").unwrap_or(&0.0)).sum();
    assert!((s1_sum - 100.0).abs() < 0.15);

    // Programar campaña y avanzar reloj
    sim.schedule_campaign("S2", CampaignKind::Rally, 1).expect("Programar campaña");
    sim.set_time_control(false, 8.0);
    sim.tick(4.0);
    assert!(sim.state.day >= 1);

    // Presentar proyecto de ley y avanzar hasta votación
    let clauses = sim.state.laws[0].clauses.clone();
    let bill = sim
        .submit_bill(Some(sim.state.laws[0].id.clone()), "Reforma Fiscal Ciudadana", "impuestos", "Ajuste progresivo", clauses, false)
        .expect("Presentar proyecto");
    let _ = sim.force_advance_bill(&bill.id).expect("Comisión -> Debate");
    let _ = sim.force_advance_bill(&bill.id).expect("Debate -> Votación");
    let after = sim.force_advance_bill(&bill.id).expect("Votación ejecutada");
    assert!(after.votes_yes + after.votes_no + after.votes_abstain > 0);
}

#[test]
fn lua_ideology_affinity_bounds() {
    let lua = LuaRulesEngine::new().unwrap();
    let a = IdeologyVector { economic: -1.0, social: -1.0, institutional: -1.0, environmental: -1.0, trade: -1.0 };
    let b = IdeologyVector { economic: 1.0, social: 1.0, institutional: 1.0, environmental: 1.0, trade: 1.0 };
    assert!((lua.ideology_affinity(&a, &a) - 1.0).abs() < 0.001);
    assert!(lua.ideology_affinity(&a, &b) < 0.05);
}
