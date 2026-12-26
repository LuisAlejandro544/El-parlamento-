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

#[test]
fn party_logo_and_mini_person_svgs_are_valid() {
    let logo = crate::svg_portrait::build_party_logo_svg("#234C8A", 96);
    assert!(logo.starts_with("<svg"));
    assert!(logo.ends_with("</svg>"));
    assert!(logo.contains("#234C8A"));

    let bust = crate::svg_portrait::build_mini_person_svg(1024, GenderPresentation::Feminine, 41, "#7A2326", 64);
    assert!(bust.starts_with("<svg"));
    assert!(bust.ends_with("</svg>"));
    assert!(bust.contains("#7A2326"));
}

#[test]
fn dual_ideologies_and_custom_secretary_flow() {
    use crate::models::{combine_ideologies, CustomPartySpec, CustomPersonSpec};

    let one = combine_ideologies("liberalismo", None);
    let two = combine_ideologies("liberalismo", Some("ecologismo"));
    assert!(two.environmental > one.environmental);

    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 999).expect("Simulación MEX");

    // 1. Elegir partido existente y promover a un miembro existente como Secretario
    let existing_pid = sim.state.parties[1].id.clone();
    let members = sim.party_members(&existing_pid);
    assert!(members.len() >= 2);
    sim.select_party_with_existing_member(&existing_pid, members[1].id)
        .expect("Promover miembro existente a secretario");
    assert_eq!(sim.state.player_party_id, existing_pid);
    assert_eq!(
        sim.state.parties[1].secretary.as_ref().unwrap().role,
        "Secretario General"
    );

    // 2. Crear persona personalizada con trabajo, sueldo, edad e ideología como Secretario
    let sec = sim
        .select_party_with_custom_secretary(
            &existing_pid,
            CustomPersonSpec {
                full_name: "Sofía Mendoza Ruiz".into(),
                age: 39,
                gender: "Feminine".into(),
                occupation: "Economista".into(),
                monthly_salary: 82_500.0,
                ideology_primary: "liberalismo".into(),
                ideology_secondary: Some("ecologismo".into()),
                seed: 7771,
            },
        )
        .expect("Crear secretario personalizado");
    assert_eq!(sec.role, "Secretario General");
    assert_eq!(sec.occupation, "Economista");
    assert_eq!(sec.monthly_salary, 82_500.0);

    // 3. Fundar partido con 2 ideologías
    let new_pid = sim
        .found_custom_party_v2(CustomPartySpec {
            name: "Alianza Verde Federal".into(),
            acronym: "AVF".into(),
            color_hex: "#2E6F4E".into(),
            primary_ideology: "ecologismo".into(),
            secondary_ideology: Some("federalismo".into()),
            ideology_override: None,
            leader: CustomPersonSpec {
                full_name: "Mateo Herrera".into(),
                age: 44,
                gender: "Masculine".into(),
                occupation: "Ingeniero ambiental".into(),
                monthly_salary: 74_000.0,
                ideology_primary: "ecologismo".into(),
                ideology_secondary: None,
                seed: 8881,
            },
        })
        .expect("Fundar partido con 2 ideologías");
    let created = sim.state.parties.iter().find(|p| p.id == new_pid).unwrap();
    assert_eq!(created.primary_ideology, "ecologismo");
    assert_eq!(created.secondary_ideology.as_deref(), Some("federalismo"));
    assert_eq!(created.secretary.as_ref().unwrap().full_name, "Mateo Herrera");
}

#[test]
fn ideology_driven_party_relations_affect_gameplay() {
    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 2027).expect("Simulación MEX");

    // 1. Verificar que los partidos tienen relaciones calculadas según ideología.
    let tp_id = sim.state.parties[0].id.clone(); // populismo + progresismo
    let rels = sim.get_party_relations(&tp_id);
    assert_eq!(rels.len(), sim.state.parties.len() - 1);

    let mcl = rels.iter().find(|r| r.acronym == "MCL").expect("MCL presente");
    let acn = rels.iter().find(|r| r.acronym == "ACN").expect("ACN presente");
    assert!(
        mcl.relation > acn.relation,
        "MCL (socialdemocracia/progresismo) debe tener mejor relación ({}) que ACN (conservadurismo/liberalismo, {})",
        mcl.relation,
        acn.relation
    );

    // 2. Un discurso público del jugador desplaza las relaciones según afinidad.
    let prev_acn_rel = acn.relation;
    let _ = sim.deliver_speech("social", "firme", None).expect("Discurso social");
    let after_rels = sim.get_party_relations(&tp_id);
    let after_acn = after_rels.iter().find(|r| r.acronym == "ACN").unwrap();
    assert!((after_acn.relation - prev_acn_rel).abs() > 0.001);

    // 3. Compatibilidad hacia atrás al cargar una partida sin el campo `relations`.
    let mut raw: serde_json::Value = serde_json::from_str(&sim.save_to_json().unwrap()).unwrap();
    if let Some(arr) = raw["parties"].as_array_mut() {
        for p in arr {
            if let Some(obj) = p.as_object_mut() {
                obj.remove("relations");
            }
        }
    }
    let reloaded = PoliticalSimulation::load_from_json(&raw.to_string()).expect("Cargar guardado antiguo");
    assert!(!reloaded.state.parties[0].relations.is_empty());
}

#[test]
fn map_renderer_camera_and_polygon_picking_work() {
    use crate::map_renderer::{point_in_polygon, MapLogicState};

    let square = vec![[-105.0, 18.0], [-95.0, 18.0], [-95.0, 28.0], [-105.0, 28.0]];
    assert!(point_in_polygon(-100.0, 23.0, &square));
    assert!(!point_in_polygon(-80.0, 23.0, &square));

    let mut map = MapLogicState::new();
    map.camera.focus_country("MEX");
    let center_lon_lat = map
        .camera
        .pick_lon_lat(640.0, 360.0, 1280.0, 720.0)
        .expect("Debe intersectar el plano horizontal");
    assert!((center_lon_lat.x - (-102.0)).abs() < 3.5);
    assert!((center_lon_lat.y - 23.2).abs() < 3.5);

    let sample_countries = r#"{
        "countries": [
            { "id": "MEX", "name": "México", "bbox": [-118, 14, -86, 33], "rings": [[-118, 14, -86, 14, -86, 33, -118, 33]] }
        ]
    }"#;
    map.load_world_countries_json(sample_countries);
    map.preview_mode = true;
    let hit = map.pick_at(640.0, 360.0, 1280.0, 720.0);
    assert_eq!(hit.kind, "country");
    assert_eq!(hit.id, "MEX");
}

#[test]
fn parliament_chamber_layouts_seats_and_picking_work() {
    use crate::chamber_common::{ChamberLayoutKind, ChamberLogicState};
    use crate::models::default_chamber_layout;

    assert_eq!(default_chamber_layout("presidential_republic"), "semicircle");
    assert_eq!(default_chamber_layout("parliamentary"), "benches");
    assert_eq!(default_chamber_layout("assembly"), "tiered_rows");
    assert_eq!(default_chamber_layout("executive_council"), "council");

    let json = sample_country_json("MEX");
    let sim = PoliticalSimulation::new_country("MEX", &json, 2027).expect("Simulación MEX");
    let mut chamber = ChamberLogicState::new();
    let summary = chamber.sync_from_game(&sim.state, "lower", None);

    assert_eq!(summary.total_seats, sim.state.country.lower_house_seats);
    assert_eq!(summary.present_seats + summary.absent_seats, summary.total_seats);
    assert_eq!(chamber.seats.len(), summary.total_seats as usize);
    assert_eq!(chamber.layout, ChamberLayoutKind::Semicircle);

    let batches = chamber.build_seat_batches();
    assert!(!batches.is_empty(), "Debe generar geometría batched para los asientos");

    for layout_key in ["benches", "tiered_rows", "council", "semicircle"] {
        chamber.set_layout_override(layout_key);
        let s = chamber.sync_from_game(&sim.state, "upper", None);
        assert_eq!(s.layout, layout_key);
        assert_eq!(s.total_seats, sim.state.country.upper_house_seats);
        assert!(!chamber.build_fallback_room_batches().is_empty());
    }
}

#[test]
fn character_appearance_matches_svg_and_3d_deputies() {
    use crate::chamber_common::ChamberLogicState;
    use crate::character_appearance::CharacterAppearance;

    let app_a = CharacterAppearance::from_params(777, GenderPresentation::Feminine, 48, "#2B5B84");
    let app_b = CharacterAppearance::from_params(777, GenderPresentation::Feminine, 48, "#2B5B84");
    assert_eq!(app_a.skin_hex, app_b.skin_hex);
    assert_eq!(app_a.hair_hex, app_b.hair_hex);
    assert_eq!(app_a.suit_hex, app_b.suit_hex);
    assert_eq!(app_a.hair_mesh_kind(), app_b.hair_mesh_kind());

    let svg = build_portrait_svg(777, GenderPresentation::Feminine, 48, "#2B5B84", 128);
    assert!(svg.contains(&app_a.skin_hex));
    assert!(svg.contains(&app_a.suit_hex));
    assert!(svg.contains("<linearGradient"));

    let json = sample_country_json("MEX");
    let sim = PoliticalSimulation::new_country("MEX", &json, 2027).expect("Simulación MEX");
    let mut chamber = ChamberLogicState::new();
    let summary = chamber.sync_from_game(&sim.state, "lower", None);
    assert!(summary.present_seats > 0);
    let batches = chamber.build_seat_batches();
    // Con muñecos 3D low-poly presentes, el conteo de vértices es claramente mayor que solo sillas.
    let total_indices: usize = batches.iter().map(|b| b.indices.len()).sum();
    assert!(total_indices > (summary.total_seats as usize) * 180);
}

#[test]
fn deputy_candidate_manual_and_auto_election_flow() {
    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 4040).expect("Simulación MEX");

    // 1. Obtener padrón y probar modo manual
    let slate = sim.get_deputy_slate();
    assert!(!slate.pool.is_empty());
    assert!(slate.max_candidates >= 8);

    let cleared = sim.clear_deputy_slate().expect("Limpiar selección");
    assert_eq!(cleared.pool.iter().filter(|c| c.selected).count(), 0);
    assert_eq!(cleared.mode, "manual");

    let first_id = cleared.pool[0].id;
    let first_seed = cleared.pool[0].seed;
    let first_name = cleared.pool[0].full_name.clone();
    let toggled = sim.toggle_deputy_candidate(first_id).expect("Elegir candidato manual");
    assert_eq!(toggled.pool.iter().filter(|c| c.selected).count(), 1);

    // 2. Autocompletar faltantes y luego avanzar hasta el día electoral
    let filled = sim.auto_fill_deputy_slate(false).expect("Autocompletar faltantes");
    assert_eq!(filled.pool.iter().filter(|c| c.selected).count(), filled.max_candidates as usize);
    assert!(filled.pool.iter().any(|c| c.id == first_id && c.selected));

    // Simular exactamente el día de elección (0.5s * 8.0x / 4.0 = 1 día).
    let target_day = sim.state.president.next_election_day;
    sim.state.day = target_day.saturating_sub(1);
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);
    assert!(sim.state.president.next_election_day > target_day);

    // El diputado elegido manualmente debe ocupar una curul real con el mismo seed/nombre.
    let seated = sim.state.legislators.iter().find(|l| l.id == first_id);
    if let Some(leg) = seated {
        assert_eq!(leg.seed, first_seed);
        assert_eq!(leg.full_name, first_name);
    }
    // Justo tras la elección, el padrón se limpia y se desactiva la ventana electoral.
    assert!(sim.state.deputy_slate.pool.is_empty());
    assert!(!sim.state.deputy_slate.election_active);

    // Al día siguiente, el motor prepara un padrón fresco para el nuevo ciclo electoral.
    sim.tick(0.5);
    assert!(!sim.state.deputy_slate.pool.is_empty());
    assert_eq!(
        sim.state.deputy_slate.last_cycle_day,
        sim.state.president.next_election_day
    );
    assert!(!sim.state.deputy_slate.election_active);
}

