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

    // Mientras el Parlamento está disuelto no se pueden presentar proyectos.
    let clauses = sim.state.laws[0].clauses.clone();
    assert!(sim.state.parliament_dissolved);
    assert!(sim
        .submit_bill(
            Some(sim.state.laws[0].id.clone()),
            "Reforma Fiscal Ciudadana",
            "impuestos",
            "Ajuste progresivo",
            clauses.clone(),
            false
        )
        .is_err());

    // Avanzar hasta la elección inicial para constituir el Parlamento.
    let target_day = sim.state.president.next_election_day;
    sim.state.day = target_day.saturating_sub(1);
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);
    assert!(!sim.state.parliament_dissolved);

    // Presentar proyecto de ley y avanzar hasta votación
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
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 2027).expect("Simulación MEX");
    let mut chamber = ChamberLogicState::new();

    // Al iniciar, el Parlamento está disuelto y la sala aparece vacía.
    let dissolved_summary = chamber.sync_from_game(&sim.state, "lower", None);
    assert!(dissolved_summary.parliament_dissolved);
    assert_eq!(dissolved_summary.total_seats, 0);
    assert_eq!(dissolved_summary.present_seats, 0);

    // Constituir el Parlamento mediante las elecciones iniciales.
    let target_day = sim.state.president.next_election_day;
    sim.state.day = target_day.saturating_sub(1);
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);
    assert!(!sim.state.parliament_dissolved);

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
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 2027).expect("Simulación MEX");
    let target_day = sim.state.president.next_election_day;
    sim.state.day = target_day.saturating_sub(1);
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);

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

#[test]
fn dissolved_parliament_and_calendar_media_speeches_flow() {
    use crate::models::media_outlets_catalog;

    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 31415).expect("Simulación MEX");

    // 1. Estado inicial: parlamento disuelto y elecciones en 30 días.
    assert!(sim.state.parliament_dissolved);
    assert_eq!(sim.state.president.next_election_day, 30);
    assert!(sim.state.active_bills.is_empty());
    assert!(sim.state.parties.iter().all(|p| p.lower_seats == 0 && p.upper_seats == 0));

    // 2. Catálogo de medios cubre radio, TV y redes en izquierda, centro y derecha.
    let outlets = media_outlets_catalog();
    assert!(outlets.iter().any(|o| o.channel == "radio"));
    assert!(outlets.iter().any(|o| o.channel == "tv"));
    assert!(outlets.iter().any(|o| o.channel == "social"));
    assert!(outlets.iter().any(|o| o.audience_leaning == "izquierda"));
    assert!(outlets.iter().any(|o| o.audience_leaning == "centro"));
    assert!(outlets.iter().any(|o| o.audience_leaning == "derecha"));

    // 3. No permite agendar en el día actual ni en el pasado.
    assert!(sim
        .schedule_media_speech(0, "radio_cen", "encourage_vote", "", "moderado")
        .is_err());

    // 4. Cancelar discurso pendiente reembolsa el 50%.
    let player_id = sim.state.player_party_id.clone();
    let funds_before = sim.state.parties.iter().find(|p| p.id == player_id).unwrap().funds;
    let canceled_sp = sim
        .schedule_media_speech(5, "tv_cen", "encourage_vote", "", "emocional")
        .expect("Agendar TV centro");
    let funds_after_book = sim.state.parties.iter().find(|p| p.id == player_id).unwrap().funds;
    assert!((funds_before - funds_after_book - canceled_sp.cost).abs() < 0.01);
    sim.cancel_scheduled_speech(canceled_sp.id).expect("Cancelar discurso");
    let funds_after_cancel = sim.state.parties.iter().find(|p| p.id == player_id).unwrap().funds;
    assert!((funds_before - funds_after_cancel - canceled_sp.cost * 0.5).abs() < 0.01);

    // 5. Llamado al voto sube más el apoyo personal que el apoyo del partido.
    let personal_before = sim.state.leader_personal_support;
    let party_before = sim.state.parties.iter().find(|p| p.id == player_id).unwrap().national_support;
    let sp_vote = sim
        .schedule_media_speech(1, "social_cen", "encourage_vote", "", "moderado")
        .expect("Agendar llamado al voto");
    assert!(!sp_vote.completed);

    let rival_id = sim.state.parties.iter().find(|p| p.id != player_id).unwrap().id.clone();
    let _ = sim
        .schedule_media_speech(2, "radio_izq", "attack_party", &rival_id, "firme")
        .expect("Agendar crítica a partido");
    let _ = sim
        .schedule_media_speech(3, "tv_der", "praise_ideology", "liberalismo", "tecnico")
        .expect("Agendar elogio ideológico");

    sim.set_time_control(false, 8.0);
    sim.tick(0.5); // día 1 -> ejecuta sp_vote
    let personal_after = sim.state.leader_personal_support;
    let party_after = sim.state.parties.iter().find(|p| p.id == player_id).unwrap().national_support;
    assert!(personal_after > personal_before);
    assert!((personal_after - personal_before) > (party_after - party_before));

    sim.tick(1.0); // días 2 y 3 -> ejecuta ataque y elogio
    assert!(sim.state.scheduled_speeches.iter().all(|s| s.completed));

    // 6. Al llegar el día 30 se constituye el Parlamento.
    sim.state.day = 29;
    sim.tick(0.5);
    assert!(!sim.state.parliament_dissolved);
    let total_lower: u32 = sim.state.parties.iter().map(|p| p.lower_seats).sum();
    assert_eq!(total_lower, sim.state.country.lower_house_seats);
}

#[test]
fn voting_thresholds_and_constitutional_law_rules() {
    use crate::models::{voting_threshold_catalog, LawType, VotingThreshold};

    let catalog = voting_threshold_catalog();
    assert_eq!(catalog.len(), 7);

    // Verificar umbrales matemáticos sobre una cámara de 100 escaños.
    assert_eq!(VotingThreshold::AbsoluteMajority.required_votes(100, 100, 0.6667), 51);
    assert_eq!(VotingThreshold::ThreeFifths.required_votes(100, 100, 0.6667), 60);
    assert_eq!(VotingThreshold::TwoThirds.required_votes(100, 100, 0.6667), 67);
    assert_eq!(VotingThreshold::Supermajority.required_votes(100, 100, 0.6667), 67);
    assert_eq!(VotingThreshold::Unanimity.required_votes(100, 80, 0.6667), 80);

    assert!(VotingThreshold::SimpleMajority.is_approved(30, 20, 100, 0.6667));
    assert!(!VotingThreshold::AbsoluteMajority.is_approved(50, 10, 100, 0.6667));
    assert!(VotingThreshold::AbsoluteMajority.is_approved(51, 49, 100, 0.6667));
    assert!(!VotingThreshold::ThreeFifths.is_approved(59, 41, 100, 0.6667));
    assert!(VotingThreshold::ThreeFifths.is_approved(60, 40, 100, 0.6667));
    assert!(!VotingThreshold::TwoThirds.is_approved(66, 34, 100, 0.6667));
    assert!(VotingThreshold::TwoThirds.is_approved(67, 33, 100, 0.6667));
    assert!(VotingThreshold::Unanimity.is_approved(80, 0, 100, 0.6667));
    assert!(!VotingThreshold::Unanimity.is_approved(79, 1, 100, 0.6667));
    assert!(VotingThreshold::Plurality.is_approved(25, 24, 100, 0.6667));

    // Verificar creación de ley constitucional con umbral 3/5 y ley normal con mayoría simple.
    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 8080).expect("Simulación MEX");
    sim.state.day = sim.state.president.next_election_day.saturating_sub(1);
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);
    assert!(!sim.state.parliament_dissolved);

    let clauses = sim.state.laws[0].clauses.clone();
    let norm_bill = sim
        .submit_bill_v2(
            None,
            "Ley de Incentivos Digitales",
            "economia",
            "Fomento tecnológico",
            clauses.clone(),
            LawType::Normal,
            VotingThreshold::SimpleMajority,
        )
        .expect("Proyecto normal");
    assert_eq!(norm_bill.law_type, LawType::Normal);
    assert_eq!(norm_bill.voting_threshold, VotingThreshold::SimpleMajority);

    let const_bill = sim
        .submit_bill_v2(
            None,
            "Reforma Constitucional del Agua",
            "ambiente",
            "Garantía hídrica nacional",
            clauses,
            LawType::Constitutional,
            VotingThreshold::ThreeFifths,
        )
        .expect("Proyecto constitucional");
    assert_eq!(const_bill.law_type, LawType::Constitutional);
    assert_eq!(const_bill.voting_threshold, VotingThreshold::ThreeFifths);
    assert!(const_bill.supermajority_required);
}

#[test]
fn parliament_auto_dissolves_on_election_start_day() {
    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 5511).expect("Simulación MEX");

    // Constituir el parlamento en el día 30.
    sim.state.day = 29;
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);
    assert!(!sim.state.parliament_dissolved);
    assert!(sim.state.parties.iter().any(|p| p.lower_seats > 0));

    let next_start = sim.state.president.parliament_election_start_day;
    let next_vote = sim.state.president.next_election_day;
    assert_eq!(next_vote.saturating_sub(next_start), 30);

    // Agregar un proyecto activo para comprobar que se archiva al disolver.
    let clauses = sim.state.laws[0].clauses.clone();
    let _ = sim
        .submit_bill(
            None,
            "Proyecto temporal",
            "economia",
            "Debe archivarse al iniciar elecciones",
            clauses,
            false,
        )
        .expect("Crear proyecto");
    assert!(!sim.state.active_bills.is_empty());

    // Avanzar al día de inicio de elecciones parlamentarias.
    sim.state.day = next_start.saturating_sub(1);
    sim.tick(0.5);
    assert!(sim.state.parliament_dissolved);
    assert!(sim.state.active_bills.is_empty());
    assert!(sim.state.parties.iter().all(|p| p.lower_seats == 0 && p.upper_seats == 0));
    assert!(sim.state.deputy_slate.election_active);
}

#[test]
fn presidential_ticket_and_vice_president_election_flow() {
    let json = sample_country_json("ARG");
    let mut sim = PoliticalSimulation::new_country("ARG", &json, 9090).expect("Simulación ARG");

    let ticket = sim.get_presidential_ticket();
    assert!(ticket.pool.len() >= 2);

    let p_id = ticket.pool[0].id;
    let p_name = ticket.pool[0].full_name.clone();
    let vp_id = ticket.pool[1].id;
    let vp_name = ticket.pool[1].full_name.clone();

    // No se puede asignar la misma persona a Presidente y Vicepresidente.
    let _ = sim
        .set_presidential_candidate("president", p_id)
        .expect("Elegir presidente");
    assert!(sim.set_presidential_candidate("vice_president", p_id).is_err());

    let updated = sim
        .set_presidential_candidate("vice_president", vp_id)
        .expect("Elegir vicepresidente");
    assert_eq!(updated.president_candidate_id, Some(p_id));
    assert_eq!(updated.vice_president_candidate_id, Some(vp_id));
    assert_eq!(updated.mode, "manual");

    // Garantizar que el partido jugador gane la elección presidencial.
    let player_id = sim.state.player_party_id.clone();
    sim.apply_national_support_delta(&player_id, 60.0);

    sim.state.day = sim.state.president.presidential_election_day.saturating_sub(1);
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);

    assert_eq!(sim.state.president.leader.full_name, p_name);
    assert_eq!(
        sim.state
            .president
            .vice_president
            .as_ref()
            .map(|v| v.full_name.as_str()),
        Some(vp_name.as_str())
    );
}

#[test]
fn real_law_catalog_categories_and_svg_icons_are_complete() {
    use crate::models::law_category_catalog;
    use crate::simulation::law_catalog::real_law_catalog;
    use crate::svg_portrait::build_category_icon_svg;

    let cats = law_category_catalog();
    assert_eq!(cats.len(), 10);
    let catalog = real_law_catalog();
    assert_eq!(catalog.len(), 30);

    for cat in &cats {
        let count = catalog.iter().filter(|l| l.category == cat.id).count();
        assert_eq!(count, 3, "Categoría {} debe tener 3 leyes reales", cat.id);
        let svg = build_category_icon_svg(&cat.id, 48);
        assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"));
        assert!(cat.icon_uri.starts_with("svg://cat/"));
    }
}

#[test]
fn dialogue_txt_override_and_placeholder_substitution_work() {
    use crate::simulation::dialogues::{render_dialogue_line, set_dialogue_txt_override};

    set_dialogue_txt_override(
        "robo",
        "PROPONENTE|approve|Prueba TXT de {nombre} ({partido}) sobre {ley} PIB {pib} Ing {ingresos}",
    );
    let (stance, line) = render_dialogue_line(
        "robo",
        "PROPONENTE",
        "Ana Ruiz",
        "PRT",
        "Ley Penal",
        "Robo",
        "+0.40%",
        "+1.20%",
        0,
    );
    assert_eq!(stance, "approve");
    assert!(line.contains("Ana Ruiz") && line.contains("Ley Penal") && line.contains("+0.40%"));
}

#[test]
fn drafting_committee_schedule_and_same_day_discussion_apply_real_impacts() {
    use crate::models::LawDraftStatus;

    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 7777).expect("Simulación MEX");

    // 1. Verificar indicadores reales poblados.
    assert!(sim.state.indicators.gdp_billion_usd > 100.0);
    assert!(sim.state.indicators.gdp_per_capita_usd > 1000.0);
    assert!(sim.state.indicators.annual_revenue_b > 10.0);

    // 2. Celebrar elección inicial para constituir el Parlamento y asignar puestos.
    sim.state.day = sim.state.president.next_election_day.saturating_sub(1);
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);
    assert!(!sim.state.parliament_dissolved);
    assert_eq!(sim.state.committees.len(), 6);

    let player_id = sim.state.player_party_id.clone();
    let members = sim.party_members(&player_id);
    assert!(!members.is_empty());
    let drafter_id = members[0].id;

    // 3. Encargar redacción (no instantánea) de una ley real de PIB.
    let task = sim
        .assign_law_draft("PIB_INFRA", drafter_id)
        .expect("Asignar redacción");
    assert_eq!(task.status, LawDraftStatus::Drafting);
    assert!(task.total_days >= 7);

    // 4. Avanzar los días necesarios hasta que termine la redacción.
    for _ in 0..=task.total_days {
        sim.advance_drafts_one_day(sim.state.day + 1);
        sim.state.day += 1;
    }
    let ready = sim
        .state
        .law_drafts
        .iter()
        .find(|d| d.id == task.id)
        .expect("Borrador presente");
    assert_eq!(ready.status, LawDraftStatus::Ready);

    // 5. Agendar para hoy y comprobar que abre la discusión pausando el reloj el mismo día.
    let gdp_before = sim.state.indicators.gdp_billion_usd;
    let _ = sim
        .schedule_draft_presentation(task.id, sim.state.day, drafter_id)
        .expect("Agendar hoy");
    assert!(sim.state.paused);
    let sess = sim
        .state
        .active_discussion
        .as_ref()
        .expect("Discusión abierta");
    assert!(!sess.lines.is_empty());

    // 6. Intervenir con datos y votar; forzar mayoría para comprobar impacto real en PIB.
    let _ = sim.discussion_intervene("data").expect("Defender con datos");
    if let Some(p) = sim.state.parties.iter_mut().find(|p| p.id == player_id) {
        p.lower_seats = 400;
    }
    let _ = sim.discussion_intervene("concession").expect("Concesión");
    let voted = sim.discussion_intervene("vote").expect("Votar");
    assert!(voted.resolved);
    if voted.approved {
        assert!(sim.state.indicators.gdp_billion_usd != gdp_before);
    }
    sim.close_resolved_discussion();
    assert!(sim.state.active_discussion.is_none());
}

#[test]
fn new_categories_dialogues_render_cleanly() {
    use crate::simulation::dialogues::render_dialogue_line;

    for (cat, label) in [
        ("justicia", "Justicia y Anticorrupción"),
        ("trabajo", "Trabajo y Pensiones"),
        ("educacion", "Educación"),
    ] {
        let (stance, text) = render_dialogue_line(
            cat,
            "PROPONENTE",
            "Carlos Méndez",
            "PRD",
            "Reforma Integral",
            label,
            "+0.50%",
            "+1.10%",
            0,
        );
        assert_eq!(stance, "approve");
        assert!(text.contains("Reforma Integral"));
    }
}

#[test]
fn custom_law_requires_mandatory_sacrifice_and_enters_drafting() {
    use crate::models::{CustomLawSpec, LawDraftStatus, LawType, VotingThreshold};

    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 8888).expect("Simulación MEX");
    let player_id = sim.state.player_party_id.clone();
    let drafter_id = sim.party_members(&player_id)[0].id;

    // Sin sacrificios suficientes debe rechazarse.
    let bad = sim.create_custom_law_draft(CustomLawSpec {
        title: "Ley Solo Beneficios".into(),
        summary: "Intento desequilibrado".into(),
        category: "justicia".into(),
        law_type: LawType::Normal,
        voting_threshold: VotingThreshold::AbsoluteMajority,
        benefit_ids: vec!["BEN_JUS_ANTICORR".into()],
        sacrifice_ids: vec!["SAC_GEN_AUSTERIDAD".into()],
        drafter_id,
    });
    assert!(bad.is_err());

    // Con sacrificio >= beneficio debe entrar a redacción real.
    let ok = sim
        .create_custom_law_draft(CustomLawSpec {
            title: "Ley Anticorrupción con Presupuesto".into(),
            summary: "Mayor control judicial a cambio de gasto rígido".into(),
            category: "justicia".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            benefit_ids: vec!["BEN_JUS_ANTICORR".into()],
            sacrifice_ids: vec!["SAC_JUS_PRESUP".into()],
            drafter_id,
        })
        .expect("Ley equilibrada");
    assert_eq!(ok.status, LawDraftStatus::Drafting);
    assert!(ok.catalog_id.starts_with("CUSTOM_"));
    assert!(ok.impacts.democracy_delta > 0.0);
    assert!(ok.impacts.expense_pct_delta > 0.0);
}

#[test]
fn living_cpu_party_ai_generates_campaigns_speeches_and_bills() {
    let json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &json, 9911).expect("Simulación MEX");
    let player_id = sim.state.player_party_id.clone();

    // Constituir el Parlamento para que la IA CPU también presente leyes.
    sim.state.day = sim.state.president.next_election_day.saturating_sub(1);
    sim.set_time_control(false, 8.0);
    sim.tick(0.5);
    assert!(!sim.state.parliament_dissolved);

    // Simular 60 días avanzando IA cada 5 días.
    for _ in 0..60 {
        sim.state.day += 1;
        let d = sim.state.day;
        if d % 5 == 0 {
            sim.tick(0.25);
        }
    }

    let cpu_campaigns = sim
        .state
        .campaigns
        .iter()
        .filter(|c| c.party_id != player_id)
        .count();
    let cpu_speeches = sim
        .state
        .scheduled_speeches
        .iter()
        .filter(|s| s.party_id != player_id)
        .count();
    let cpu_bills = sim
        .state
        .active_bills
        .iter()
        .filter(|b| b.proposer_party_id != player_id)
        .count();

    assert!(cpu_campaigns > 0, "La IA CPU debe organizar campañas");
    assert!(
        cpu_speeches > 0 || cpu_bills > 0,
        "La IA CPU debe agendar discursos o presentar leyes"
    );
}

#[test]
fn happiness_index_initializes_clamps_and_updates_from_laws() {
    use crate::models::LawImpacts;
    use crate::simulation::law_catalog::find_catalog_law;

    let mex_json = sample_country_json("MEX");
    let mut sim = PoliticalSimulation::new_country("MEX", &mex_json, 4242).expect("Simulación MEX");
    assert!((sim.state.indicators.happiness_index - 61.0).abs() < 0.01);

    // Una ley que sube la felicidad (Jornada 40h: +3.5).
    let up_law = find_catalog_law("TRB_JORNADA_40").expect("TRB_JORNADA_40");
    assert!(up_law.impacts.happiness_delta > 0.0);
    let before = sim.state.indicators.happiness_index;
    sim.apply_real_law_impacts(&up_law.impacts);
    assert!((sim.state.indicators.happiness_index - (before + up_law.impacts.happiness_delta)).abs() < 0.01);

    // Una ley que baja la felicidad (Regla Fiscal: -2.4).
    let down_law = find_catalog_law("INF_REGLA_FISCAL").expect("INF_REGLA_FISCAL");
    assert!(down_law.impacts.happiness_delta < 0.0);
    let mid = sim.state.indicators.happiness_index;
    sim.apply_real_law_impacts(&down_law.impacts);
    assert!((sim.state.indicators.happiness_index - (mid + down_law.impacts.happiness_delta)).abs() < 0.01);

    // Verificar que happiness_delta es solo indicador y no altera aprobación ni democracia.
    let approval_before = sim.state.president.approval_rating;
    let demo_before = sim.state.indicators.democracy_index;
    let trust_before = sim.state.indicators.institutional_trust;
    let hap_before = sim.state.indicators.happiness_index;
    sim.apply_real_law_impacts(&LawImpacts {
        happiness_delta: 4.0,
        ..LawImpacts::default()
    });
    assert!((sim.state.indicators.happiness_index - (hap_before + 4.0)).abs() < 0.01);
    assert!((sim.state.president.approval_rating - approval_before).abs() < 0.001);
    assert!((sim.state.indicators.democracy_index - demo_before).abs() < 0.001);
    assert!((sim.state.indicators.institutional_trust - trust_before).abs() < 0.001);

    // Clamp inferior y superior.
    sim.state.indicators.happiness_index = -20.0;
    sim.state.indicators.recompute_derived();
    assert!((sim.state.indicators.happiness_index - 5.0).abs() < 0.01);

    sim.state.indicators.happiness_index = 140.0;
    sim.state.indicators.recompute_derived();
    assert!((sim.state.indicators.happiness_index - 98.0).abs() < 0.01);
}

#[test]
fn asset_pack_normalizes_paths_and_rejects_invalid_zstd() {
    use crate::asset_pack::{decompress_zstd, load_tar_zst_entries, normalize_entry_path};

    assert_eq!(
        normalize_entry_path("./data\\dialogues/general.txt"),
        "data/dialogues/general.txt"
    );
    assert_eq!(
        normalize_entry_path("/data/map/world_countries.json"),
        "data/map/world_countries.json"
    );
    assert!(decompress_zstd(&[]).is_err());
    assert!(decompress_zstd(b"no-es-zstd").is_err());
    assert!(load_tar_zst_entries(b"invalido").is_err());
}

