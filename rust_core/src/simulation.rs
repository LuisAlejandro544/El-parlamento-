//! Motor de simulación política en tiempo real de Pulso Cívico.
//!
//! Propósito y lógica:
//! - Inicializa los 3 países jugables de Latinoamérica (`MEX`, `ARG`, `COL`) con sus estados
//!   reales cargados desde JSON, partidos políticos (sin marcas protegidas), leyes en vigor,
//!   presidente en funciones y bancadas legislativas con nombres y retratos SVG procedurales.
//! - Permite al jugador asumir un partido existente o fundar uno nuevo desde cero.
//! - Avanza el reloj en tiempo real (pausa / 1x / 2x / 5x), ejecuta campañas programadas,
//!   procesa discursos, mueve la IA de los partidos CPU mediante Lua 5.5.1, tramita proyectos
//!   de ley en comisiones -> debate -> pase de lista nominal -> despacho presidencial (firma/veto)
//!   y celebra elecciones presidenciales y parlamentarias con balotaje cuando corresponde.

use crate::electoral::{
    normalize_state_support, ranked_national_results, recompute_national_support,
    recompute_parliament_seats,
};
use crate::lua_bridge::LuaRulesEngine;
use crate::models::*;
use crate::name_gen::{DetRng, generate_person_name};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

const MONTH_NAMES: &[&str] = &[
    "Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic",
];

pub struct PoliticalSimulation {
    pub state: GameState,
    pub lua: LuaRulesEngine,
    day_accumulator: f32,
}

impl PoliticalSimulation {
    /// Crea una simulación nueva para `country_id` ("MEX", "ARG" o "COL").
    pub fn new_country(country_id: &str, country_json: &str, seed: u64) -> Result<Self, String> {
        let lua = LuaRulesEngine::new()?;
        let parsed: Value = serde_json::from_str(country_json)
            .map_err(|e| format!("JSON de país inválido: {e}"))?;

        let meta = CountryMeta {
            id: parsed["id"].as_str().unwrap_or(country_id).to_string(),
            name: parsed["name"].as_str().unwrap_or(country_id).to_string(),
            official_name: parsed["official_name"].as_str().unwrap_or(country_id).to_string(),
            capital: parsed["capital"].as_str().unwrap_or("Capital").to_string(),
            currency: parsed["currency"].as_str().unwrap_or("USD").to_string(),
            lower_house_name: parsed["lower_house_name"].as_str().unwrap_or("Cámara Baja").to_string(),
            lower_house_seats: parsed["lower_house_seats"].as_u64().unwrap_or(200) as u32,
            upper_house_name: parsed["upper_house_name"].as_str().unwrap_or("Senado").to_string(),
            upper_house_seats: parsed["upper_house_seats"].as_u64().unwrap_or(60) as u32,
            presidential_term_years: parsed["presidential_term_years"].as_u64().unwrap_or(4) as u32,
            electoral_system: parsed["electoral_system"].as_str().unwrap_or("dhondt").to_string(),
            runoff_required: parsed["runoff_required"].as_bool().unwrap_or(true),
            supermajority_ratio: parsed["supermajority_ratio"].as_f64().unwrap_or(0.6667) as f32,
        };

        let effective_seed = if seed == 0 { rand::random::<u64>() } else { seed };
        let mut rng = DetRng::new(effective_seed);
        let mut states = Vec::new();
        if let Some(arr) = parsed["states"].as_array() {
            for s in arr {
                states.push(StateRegion {
                    id: s["id"].as_str().unwrap_or("ST").to_string(),
                    name: s["name"].as_str().unwrap_or("Estado").to_string(),
                    pop_k: s["pop_k"].as_u64().unwrap_or(500) as u32,
                    registered_voters_k: s["registered_voters_k"].as_u64().unwrap_or(350) as u32,
                    lower_seats: s["lower_seats"].as_u64().unwrap_or(3) as u32,
                    upper_seats: s["upper_seats"].as_u64().unwrap_or(2) as u32,
                    econ_bias: s["econ_bias"].as_f64().unwrap_or(0.0) as f32,
                    social_bias: s["social_bias"].as_f64().unwrap_or(0.0) as f32,
                    urbanization: s["urbanization"].as_f64().unwrap_or(0.7) as f32,
                    turnout_rate: rng.range_f32(0.58, 0.78),
                    leading_party_id: String::new(),
                    campaign_fatigue: 0.0,
                    center_lon: s["center"][0].as_f64().unwrap_or(0.0) as f32,
                    center_lat: s["center"][1].as_f64().unwrap_or(0.0) as f32,
                });
            }
        }

        let mut next_id = 1000u64;
        let parties = build_default_parties(&meta.id, &states, &lua, &mut rng, &mut next_id);
        let player_party_id = parties
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| "P1".to_string());
        let laws = build_initial_laws(&meta.id, &parties, &lua);
        let indicators = initial_indicators(&meta.id);
        let term_days = (meta.presidential_term_years as u64) * 365;

        let president_party = &parties[0];
        let president = PresidentState {
            leader: president_party.leader.clone(),
            approval_rating: rng.range_f32(47.0, 56.0),
            term_start_day: 0,
            term_end_day: term_days,
            next_election_day: 420,
            vetoes_issued: 0,
            laws_signed: 0,
            last_election_results: HashMap::new(),
            runoff_pending: false,
            runoff_candidates: Vec::new(),
        };

        let mut state = GameState {
            seed: effective_seed,
            country: meta,
            day: 0,
            hour: 9.0,
            start_year: 2027,
            paused: true,
            speed_multiplier: 1.0,
            player_party_id,
            indicators,
            president,
            states,
            parties,
            legislators: Vec::new(),
            laws,
            active_bills: Vec::new(),
            past_bills: Vec::new(),
            campaigns: Vec::new(),
            news: Vec::new(),
            next_id,
            lua_version: lua.version().to_string(),
            engine_version: "Pulso Cívico 0.1 (Rust 1.101 + Godot 4.8 + Lua 5.5.1)".to_string(),
        };

        normalize_state_support(&mut state.parties, &mut state.states);
        recompute_national_support(&mut state.parties, &state.states);
        recompute_parliament_seats(&mut state);
        for p in &mut state.parties {
            p.support_history = vec![p.national_support];
        }
        rebuild_legislators_sample(&mut state, &mut rng);

        // Noticia inaugural y un proyecto de ley de muestra en discusión parlamentaria
        let date_label = format_date(state.start_year, state.day);
        state.news.push(NewsItem {
            id: alloc_id(&mut state.next_id),
            day: 0,
            date_label,
            category: "Gobierno".to_string(),
            headline: format!("Inicia el periodo legislativo en {}", state.country.name),
            impact_summary: "Las bancadas definen agenda de reformas y alianzas.".to_string(),
        });

        let mut sim = Self { state, lua, day_accumulator: 0.0 };
        sim.recompute_all_party_relations(true);
        sim.seed_initial_bill();
        Ok(sim)
    }

    /// Recalcula la matriz simétrica de relaciones entre todos los partidos según sus ideologías.
    /// Si `reset_to_ideology` es false, mezcla ligeramente la relación previa con la afinidad ideológica actual.
    pub fn recompute_all_party_relations(&mut self, reset_to_ideology: bool) {
        let count = self.state.parties.len();
        let snapshot: Vec<PoliticalParty> = self.state.parties.clone();
        for i in 0..count {
            for j in 0..count {
                if i == j {
                    continue;
                }
                let other_id = snapshot[j].id.clone();
                let ideo_rel = compute_ideological_relation(&snapshot[i], &snapshot[j]);
                let next_val = if reset_to_ideology {
                    ideo_rel
                } else {
                    let prev = snapshot[i].relations.get(&other_id).copied().unwrap_or(ideo_rel);
                    (prev * 0.45 + ideo_rel * 0.55).clamp(-1.0, 1.0)
                };
                self.state.parties[i].relations.insert(other_id, next_val);
            }
        }
        self.sync_player_relations();
    }

    /// Sincroniza el campo `relation_with_player` con la tabla `relations` respecto al jugador actual.
    fn sync_player_relations(&mut self) {
        let player_id = self.state.player_party_id.clone();
        let player_rels = self
            .state
            .parties
            .iter()
            .find(|p| p.id == player_id)
            .map(|p| p.relations.clone())
            .unwrap_or_default();
        for p in &mut self.state.parties {
            if p.id == player_id {
                p.is_player = true;
                p.relation_with_player = 1.0;
                p.in_coalition = true;
            } else {
                p.is_player = false;
                let rel = player_rels.get(&p.id).copied().unwrap_or(p.relation_with_player);
                p.relation_with_player = rel.clamp(-1.0, 1.0);
                p.relations.insert(player_id.clone(), p.relation_with_player);
            }
        }
    }

    /// Ajusta simétricamente la relación entre dos partidos [-1.0..1.0].
    fn adjust_party_relation(&mut self, a_id: &str, b_id: &str, delta: f32) {
        if a_id == b_id || delta.abs() < 0.0001 {
            return;
        }
        if let Some(a) = self.state.parties.iter_mut().find(|p| p.id == a_id) {
            let cur = a.relations.get(b_id).copied().unwrap_or(0.0);
            a.relations.insert(b_id.to_string(), (cur + delta).clamp(-1.0, 1.0));
        }
        if let Some(b) = self.state.parties.iter_mut().find(|p| p.id == b_id) {
            let cur = b.relations.get(a_id).copied().unwrap_or(0.0);
            b.relations.insert(a_id.to_string(), (cur + delta).clamp(-1.0, 1.0));
        }
        self.sync_player_relations();
    }

    /// Mueve las relaciones entre `actor_id` y el resto de partidos según afinidad ideológica con un evento.
    fn shift_relations_by_ideology_event(&mut self, actor_id: &str, event_ideo: &IdeologyVector, weight: f32) {
        let targets: Vec<(String, f32)> = self
            .state
            .parties
            .iter()
            .filter(|p| p.id != actor_id)
            .map(|p| {
                let aff = self.lua.ideology_affinity(&p.ideology, event_ideo);
                // aff > 0.55 mejora relación; aff < 0.45 la empeora.
                let delta = (aff - 0.50) * 2.0 * weight;
                (p.id.clone(), delta)
            })
            .collect();
        for (tid, delta) in targets {
            self.adjust_party_relation(actor_id, &tid, delta);
        }
    }

    /// Devuelve la relación actual entre dos partidos [-1.0..1.0].
    fn relation_between(&self, a_id: &str, b_id: &str) -> f32 {
        if a_id == b_id {
            return 1.0;
        }
        self.state
            .parties
            .iter()
            .find(|p| p.id == a_id)
            .and_then(|p| p.relations.get(b_id).copied())
            .unwrap_or_else(|| {
                let pa = self.state.parties.iter().find(|p| p.id == a_id);
                let pb = self.state.parties.iter().find(|p| p.id == b_id);
                match (pa, pb) {
                    (Some(x), Some(y)) => compute_ideological_relation(x, y),
                    _ => 0.0,
                }
            })
    }

    /// Devuelve el listado detallado de relaciones diplomáticas/ideológicas de un partido.
    pub fn get_party_relations(&self, party_id: &str) -> Vec<PartyRelationInfo> {
        let Some(me) = self.state.parties.iter().find(|p| p.id == party_id) else {
            return Vec::new();
        };
        let mut out: Vec<PartyRelationInfo> = self
            .state
            .parties
            .iter()
            .filter(|p| p.id != party_id)
            .map(|other| {
                let rel = me
                    .relations
                    .get(&other.id)
                    .copied()
                    .unwrap_or_else(|| compute_ideological_relation(me, other));
                let aff = self.lua.ideology_affinity(&me.ideology, &other.ideology);
                PartyRelationInfo {
                    party_id: other.id.clone(),
                    name: other.name.clone(),
                    acronym: other.acronym.clone(),
                    color_hex: other.color_hex.clone(),
                    primary_ideology: other.primary_ideology.clone(),
                    secondary_ideology: other.secondary_ideology.clone(),
                    relation: rel,
                    affinity: aff,
                    tier: relation_tier(rel).to_string(),
                    in_coalition: other.in_coalition,
                }
            })
            .collect();
        out.sort_by(|a, b| b.relation.partial_cmp(&a.relation).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    pub fn select_existing_party(&mut self, party_id: &str) -> Result<(), String> {
        if !self.state.parties.iter().any(|p| p.id == party_id) {
            return Err(format!("No existe el partido {party_id}"));
        }
        self.state.player_party_id = party_id.to_string();
        for p in &mut self.state.parties {
            p.in_coalition = p.id == party_id;
        }
        self.recompute_all_party_relations(true);
        Ok(())
    }

    /// Devuelve la lista de miembros disponibles de un partido (líder + legisladores).
    pub fn party_members(&self, party_id: &str) -> Vec<Politician> {
        let mut out = Vec::new();
        if let Some(p) = self.state.parties.iter().find(|x| x.id == party_id) {
            out.push(p.leader.clone());
            if let Some(sec) = &p.secretary {
                if sec.id != p.leader.id {
                    out.push(sec.clone());
                }
            }
        }
        for leg in &self.state.legislators {
            if leg.party_id == party_id && !out.iter().any(|x| x.id == leg.id) {
                out.push(leg.clone());
            }
        }
        out
    }

    /// Selecciona un partido existente y promueve a un miembro de ese mismo partido como Secretario General.
    pub fn select_party_with_existing_member(
        &mut self,
        party_id: &str,
        member_id: u64,
    ) -> Result<(), String> {
        let member_opt = self
            .party_members(party_id)
            .into_iter()
            .find(|m| m.id == member_id);
        let mut chosen = member_opt.ok_or_else(|| "Persona no encontrada en ese partido.".to_string())?;
        chosen.role = "Secretario General".to_string();
        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == party_id) {
            p.secretary = Some(chosen.clone());
        }
        self.select_existing_party(party_id)?;
        self.push_news(
            "Partidos",
            format!("{} asume la Secretaría General", chosen.full_name),
            format!("Profesión: {} · Salario mensual: ${:.0}.", chosen.occupation, chosen.monthly_salary),
        );
        Ok(())
    }

    /// Selecciona un partido existente, crea una persona personalizada y la designa como Secretario General.
    pub fn select_party_with_custom_secretary(
        &mut self,
        party_id: &str,
        spec: CustomPersonSpec,
    ) -> Result<Politician, String> {
        let party_color = self
            .state
            .parties
            .iter()
            .find(|p| p.id == party_id)
            .map(|p| p.color_hex.clone())
            .ok_or_else(|| format!("No existe el partido {party_id}"))?;
        let home_state = self
            .state
            .states
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "NAT".to_string());
        let person = build_custom_politician(
            alloc_id(&mut self.state.next_id),
            party_id,
            &home_state,
            &party_color,
            "Secretario General",
            &spec,
        )?;
        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == party_id) {
            p.secretary = Some(person.clone());
        }
        self.state.legislators.push(person.clone());
        self.select_existing_party(party_id)?;
        self.push_news(
            "Partidos",
            format!("{} es nombrado Secretario General", person.full_name),
            format!("{} ({} años) · Sueldo ${:.0}/mes.", person.occupation, person.age, person.monthly_salary),
        );
        Ok(person)
    }

    /// Actualiza las 1 o 2 ideologías declaradas de un partido y recalcula su vector de 5 ejes.
    pub fn update_party_ideologies(
        &mut self,
        party_id: &str,
        primary: &str,
        secondary: Option<&str>,
    ) -> Result<(), String> {
        let clean_primary = find_ideology_preset(primary).id;
        let clean_secondary = normalize_secondary_ideology(&clean_primary, secondary);
        let new_vec = combine_ideologies(&clean_primary, clean_secondary.as_deref());
        let p = self
            .state
            .parties
            .iter_mut()
            .find(|x| x.id == party_id)
            .ok_or_else(|| "Partido no encontrado.".to_string())?;
        p.primary_ideology = clean_primary;
        p.secondary_ideology = clean_secondary;
        p.ideology = new_vec;
        self.recompute_all_party_relations(false);
        Ok(())
    }

    /// Funda un nuevo partido político personalizado desde cero para el jugador.
    pub fn found_custom_party(
        &mut self,
        name: &str,
        acronym: &str,
        color_hex: &str,
        mut ideology: IdeologyVector,
        leader_seed: u64,
        leader_name_override: Option<&str>,
    ) -> Result<String, String> {
        ideology.clamp_all();
        let (gen_name, gender) = generate_person_name(leader_seed, &self.state.country.id);
        let full_name = leader_name_override
            .map(str::trim)
            .filter(|s| s.len() >= 3)
            .unwrap_or(&gen_name)
            .to_string();
        let g_str = match gender {
            GenderPresentation::Feminine => "Feminine",
            GenderPresentation::Masculine => "Masculine",
            GenderPresentation::Neutral => "Neutral",
        };
        self.found_custom_party_v2(CustomPartySpec {
            name: name.to_string(),
            acronym: acronym.to_string(),
            color_hex: color_hex.to_string(),
            primary_ideology: "centrismo".to_string(),
            secondary_ideology: None,
            ideology_override: Some(ideology),
            leader: CustomPersonSpec {
                full_name,
                age: 34 + (leader_seed % 26) as u8,
                gender: g_str.to_string(),
                occupation: "Dirigente Político".to_string(),
                monthly_salary: 65_000.0,
                ideology_primary: "centrismo".to_string(),
                ideology_secondary: None,
                seed: leader_seed,
            },
        })
    }

    /// Funda un partido personalizado completo con 1 o 2 ideologías y Secretario General editable.
    pub fn found_custom_party_v2(&mut self, spec: CustomPartySpec) -> Result<String, String> {
        let clean_name = spec.name.trim();
        let clean_acronym = spec.acronym.trim().to_uppercase();
        if clean_name.len() < 3 {
            return Err("El nombre del partido debe tener al menos 3 caracteres.".to_string());
        }
        if clean_acronym.len() < 2 || clean_acronym.len() > 6 {
            return Err("Las siglas deben tener entre 2 y 6 caracteres.".to_string());
        }
        let primary_id = find_ideology_preset(&spec.primary_ideology).id;
        let secondary_id = normalize_secondary_ideology(&primary_id, spec.secondary_ideology.as_deref());
        let mut ideology = spec
            .ideology_override
            .unwrap_or_else(|| combine_ideologies(&primary_id, secondary_id.as_deref()));
        ideology.clamp_all();

        let pid = format!("CUSTOM_{}", alloc_id(&mut self.state.next_id));
        let home_state = self
            .state
            .states
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "NAT".to_string());
        let leader_seed = spec.leader.seed.max(1);
        let leader = build_custom_politician(
            alloc_id(&mut self.state.next_id),
            &pid,
            &home_state,
            spec.color_hex.trim(),
            "Secretario General",
            &spec.leader,
        )?;

        let mut state_support = HashMap::new();
        for st in &self.state.states {
            let res = self.lua.state_resonance(&ideology, st.econ_bias, st.social_bias, st.urbanization);
            state_support.insert(st.id.clone(), (8.5 * res).clamp(3.0, 15.0));
        }

        for p in &mut self.state.parties {
            p.is_player = false;
            p.in_coalition = false;
        }

        let party = PoliticalParty {
            id: pid.clone(),
            name: clean_name.to_string(),
            acronym: clean_acronym,
            color_hex: spec.color_hex.trim().to_string(),
            primary_ideology: primary_id,
            secondary_ideology: secondary_id,
            ideology,
            is_player: true,
            is_custom: true,
            funds: 2_800_000.0,
            monthly_income: 420_000.0,
            momentum: 0.35,
            national_support: 0.0,
            lower_seats: 0,
            upper_seats: 0,
            leader: leader.clone(),
            secretary: Some(leader),
            state_support,
            support_history: Vec::new(),
            relation_with_player: 1.0,
            relations: HashMap::new(),
            in_coalition: true,
        };

        self.state.parties.push(party);
        self.state.player_party_id = pid.clone();
        self.recompute_all_party_relations(true);
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
        recompute_national_support(&mut self.state.parties, &self.state.states);
        recompute_parliament_seats(&mut self.state);

        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == pid) {
            p.support_history.push(p.national_support);
        }
        let mut rng = DetRng::new(self.state.seed ^ leader_seed);
        rebuild_legislators_sample(&mut self.state, &mut rng);

        self.push_news(
            "Partidos",
            format!("Se funda {clean_name} en {}", self.state.country.name),
            "Nueva fuerza política entra en la disputa parlamentaria.".to_string(),
        );
        Ok(pid)
    }

    /// Avanza el reloj en tiempo real. Devuelve `true` si cambió de día o hubo evento relevante.
    pub fn tick(&mut self, delta_seconds: f32) -> bool {
        if self.state.paused || delta_seconds <= 0.0 {
            return false;
        }
        // A velocidad 1x: 1 día político dura 4 segundos reales; a 5x: 0.8s por día.
        let days_delta = (delta_seconds * self.state.speed_multiplier) / 4.0;
        self.state.hour += days_delta * 24.0;
        while self.state.hour >= 24.0 {
            self.state.hour -= 24.0;
        }
        self.day_accumulator += days_delta;
        let mut day_changed = false;
        while self.day_accumulator >= 1.0 {
            self.day_accumulator -= 1.0;
            self.advance_one_day();
            day_changed = true;
        }
        day_changed
    }

    pub fn set_time_control(&mut self, paused: bool, speed_multiplier: f32) {
        self.state.paused = paused;
        self.state.speed_multiplier = speed_multiplier.clamp(0.5, 8.0);
    }

    fn advance_one_day(&mut self) {
        self.state.day += 1;
        let day = self.state.day;

        // 1. Recuperación gradual de fatiga electoral en cada estado
        for st in &mut self.state.states {
            st.campaign_fatigue = (st.campaign_fatigue - 0.03).max(0.0);
        }

        // 2. Ingresos mensuales de los partidos y revisión de estabilidad de coaliciones
        if day % 30 == 0 {
            let mut breakups: Vec<String> = Vec::new();
            for p in &mut self.state.parties {
                let seat_bonus = (p.lower_seats + p.upper_seats) as f64 * 4_500.0;
                p.funds += p.monthly_income + seat_bonus;
                p.support_history.push(p.national_support);
                if p.support_history.len() > 24 {
                    p.support_history.remove(0);
                }
                if !p.is_player && p.in_coalition && p.relation_with_player <= -0.15 {
                    p.in_coalition = false;
                    breakups.push(p.name.clone());
                }
            }
            for pname in breakups {
                self.push_news(
                    "Coalición",
                    format!("{pname} abandona la coalición"),
                    "Las diferencias ideológicas y la mala relación rompieron el pacto parlamentario.".to_string(),
                );
            }
        }

        // 3. Ejecutar campañas programadas para hoy
        let mut executed_campaigns = Vec::new();
        for c in &mut self.state.campaigns {
            if !c.completed && c.scheduled_day <= day {
                c.completed = true;
                executed_campaigns.push((c.party_id.clone(), c.state_id.clone(), c.expected_boost, c.title.clone()));
            }
        }
        for (pid, sid, boost, title) in executed_campaigns {
            self.apply_state_support_delta(&pid, &sid, boost);
            if pid == self.state.player_party_id {
                self.push_news(
                    "Campaña",
                    format!("Campaña realizada: {title}"),
                    format!("Incremento estimado de +{boost:.1}% en el estado objetivo."),
                );
            }
        }

        // 4. IA de partidos CPU (Lua 5.5.1 decide campaña y proyectos)
        if day % 7 == 0 {
            self.run_cpu_party_ai(day);
        }

        // 5. Avanzar trámite de leyes en el parlamento
        self.advance_bills();

        // 6. Evento político / macroeconómico periódico desde Lua 5.5.1
        if day % 18 == 0 {
            if let Some(ev) = self.lua.pick_event((day / 18) + (self.state.seed % 11)) {
                self.state.indicators.inflation = (self.state.indicators.inflation + ev.inflation).clamp(0.5, 45.0);
                self.state.indicators.gdp_growth = (self.state.indicators.gdp_growth + ev.gdp_growth).clamp(-8.0, 12.0);
                self.state.indicators.equality_index = (self.state.indicators.equality_index + ev.equality).clamp(15.0, 95.0);
                self.state.indicators.environment_index = (self.state.indicators.environment_index + ev.environment).clamp(15.0, 95.0);
                self.state.president.approval_rating = (self.state.president.approval_rating + ev.approval).clamp(12.0, 88.0);
                let pres_party_id = self.state.president.leader.party_id.clone();
                self.apply_national_support_delta(&pres_party_id, ev.approval * 0.25);
                self.push_news(&ev.category, ev.headline, ev.impact_summary);
            }
        }

        // 7. Deriva suave de encuestas + recalcular escaños proyectados cada 3 días
        if day % 3 == 0 {
            normalize_state_support(&mut self.state.parties, &mut self.state.states);
            recompute_national_support(&mut self.state.parties, &self.state.states);
            recompute_parliament_seats(&mut self.state);
        }

        // 8. Elecciones nacionales programadas
        if day >= self.state.president.next_election_day {
            self.hold_national_election();
        }
    }

    fn run_cpu_party_ai(&mut self, day: u64) {
        let mut rng = DetRng::new(self.state.seed ^ day.wrapping_mul(31));
        let player_id = self.state.player_party_id.clone();
        let cpu_indices: Vec<usize> = self
            .state
            .parties
            .iter()
            .enumerate()
            .filter(|(_, p)| p.id != player_id && p.funds > 260_000.0)
            .map(|(i, _)| i)
            .collect();

        for idx in cpu_indices {
            if rng.next_f32() > 0.38 {
                continue;
            }
            let pid = self.state.parties[idx].id.clone();
            let mut best_state: Option<(String, String, f32)> = None;
            let mut best_score = -1.0_f32;
            for st in &self.state.states {
                let my_sup = *self.state.parties[idx].state_support.get(&st.id).unwrap_or(&0.0);
                let leader_sup = self
                    .state
                    .parties
                    .iter()
                    .find(|p| p.id == st.leading_party_id)
                    .and_then(|p| p.state_support.get(&st.id).copied())
                    .unwrap_or(my_sup);
                let score = self.lua.campaign_state_score(
                    my_sup,
                    leader_sup,
                    st.registered_voters_k,
                    st.campaign_fatigue,
                );
                if score > best_score {
                    best_score = score;
                    best_state = Some((st.id.clone(), st.name.clone(), score));
                }
            }
            if let Some((sid, sname, _)) = best_state {
                let boost = rng.range_f32(0.8, 1.9);
                self.state.parties[idx].funds -= 220_000.0;
                self.state.campaigns.push(CampaignEvent {
                    id: alloc_id(&mut self.state.next_id),
                    party_id: pid,
                    state_id: sid,
                    state_name: sname.clone(),
                    kind: CampaignKind::Rally,
                    title: format!("Acto territorial en {sname}"),
                    scheduled_day: day + 2,
                    cost: 220_000.0,
                    expected_boost: boost,
                    completed: false,
                });
            }
        }
    }

    /// Programa una campaña del partido jugador en un estado real específico.
    pub fn schedule_campaign(
        &mut self,
        state_id: &str,
        kind: CampaignKind,
        days_from_now: u64,
    ) -> Result<CampaignEvent, String> {
        let (cost, base_boost, label) = match kind {
            CampaignKind::Rally => (180_000.0, 2.2, "Mitin ciudadano"),
            CampaignKind::TvSpot => (340_000.0, 3.1, "Pauta en TV y radio"),
            CampaignKind::DoorToDoor => (120_000.0, 1.7, "Recorrido puerta a puerta"),
            CampaignKind::PublicDebate => (240_000.0, 2.8, "Foro y debate abierto"),
            CampaignKind::StateTour => (420_000.0, 3.9, "Gira estatal intensiva"),
        };

        let st_idx = self
            .state
            .states
            .iter()
            .position(|s| s.id == state_id)
            .ok_or_else(|| "Estado no encontrado".to_string())?;
        let state_name = self.state.states[st_idx].name.clone();
        let fatigue = self.state.states[st_idx].campaign_fatigue;
        let player_id = self.state.player_party_id.clone();

        let party = self
            .state
            .parties
            .iter_mut()
            .find(|p| p.id == player_id)
            .ok_or_else(|| "Partido del jugador no encontrado".to_string())?;
        if party.funds < cost {
            return Err("Fondos insuficientes para financiar esta campaña.".to_string());
        }
        party.funds -= cost;
        let boost = (base_boost * (1.0 - fatigue * 0.45)).max(0.5);
        self.state.states[st_idx].campaign_fatigue = (fatigue + 0.25).min(0.85);

        let ev = CampaignEvent {
            id: alloc_id(&mut self.state.next_id),
            party_id: player_id,
            state_id: state_id.to_string(),
            state_name: state_name.clone(),
            kind,
            title: format!("{label} en {state_name}"),
            scheduled_day: self.state.day + days_from_now.max(1),
            cost,
            expected_boost: boost,
            completed: false,
        };
        self.state.campaigns.push(ev.clone());
        Ok(ev)
    }

    /// Ejecuta un discurso público del jugador afectando ideología y apoyo porcentual.
    pub fn deliver_speech(
        &mut self,
        topic: &str,
        tone: &str,
        target_state_id: Option<&str>,
    ) -> Result<String, String> {
        let player_id = self.state.player_party_id.clone();
        let party_idx = self
            .state
            .parties
            .iter()
            .position(|p| p.id == player_id)
            .ok_or_else(|| "Partido no encontrado".to_string())?;

        let tone_mult = match tone {
            "moderado" => 1.0,
            "firme" => 1.25,
            "tecnico" => 0.9,
            "emocional" => 1.35,
            _ => 1.0,
        };

        // Ligero ajuste ideológico según el tema
        {
            let ideo = &mut self.state.parties[party_idx].ideology;
            match topic {
                "economia" => ideo.economic = (ideo.economic + 0.04).clamp(-1.0, 1.0),
                "social" => ideo.economic = (ideo.economic - 0.04).clamp(-1.0, 1.0),
                "seguridad" => ideo.social = (ideo.social - 0.03).clamp(-1.0, 1.0),
                "ambiente" => ideo.environmental = (ideo.environmental + 0.05).clamp(-1.0, 1.0),
                "derechos" => ideo.social = (ideo.social + 0.04).clamp(-1.0, 1.0),
                "federalismo" => ideo.institutional = (ideo.institutional - 0.04).clamp(-1.0, 1.0),
                _ => {}
            }
        }

        let charisma = self.state.parties[party_idx].leader.charisma;
        let speech_ideo = self.state.parties[party_idx].ideology;
        let boost = (0.75 + charisma * 1.1) * tone_mult;
        let summary = if let Some(sid) = target_state_id.filter(|s| !s.is_empty()) {
            self.apply_state_support_delta(&player_id, sid, boost * 1.8);
            let sname = self
                .state
                .states
                .iter()
                .find(|s| s.id == sid)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| sid.to_string());
            format!("Discurso sobre {topic} ({tone}) en {sname}: +{:.1}% de apoyo local.", boost * 1.8)
        } else {
            self.apply_national_support_delta(&player_id, boost * 0.65);
            format!("Mensaje nacional sobre {topic} ({tone}): +{:.1}% de impulso en encuestas.", boost * 0.65)
        };

        // El discurso acerca a partidos afines y aleja a quienes chocan ideológicamente.
        let rel_weight = match tone {
            "firme" => 0.08,
            "emocional" => 0.07,
            "moderado" => 0.04,
            _ => 0.05,
        };
        self.shift_relations_by_ideology_event(&player_id, &speech_ideo, rel_weight);

        recompute_national_support(&mut self.state.parties, &self.state.states);
        recompute_parliament_seats(&mut self.state);
        self.push_news("Discurso", format!("Alocución pública: {topic}"), summary.clone());
        Ok(summary)
    }

    /// Negocia apoyo político con otro partido para coalición o votación legislativa.
    /// Las relaciones ideológicas determinan si acepta, exige fondos diplomáticos o rechaza.
    pub fn negotiate_coalition(&mut self, target_party_id: &str) -> Result<String, String> {
        let player_id = self.state.player_party_id.clone();
        if target_party_id == player_id {
            return Err("No puedes formar coalición con tu propio partido.".to_string());
        }
        let player_ideo = self.player_ideology();
        let (target_name, target_ideo, already_in, prev_rel) = {
            let p = self
                .state
                .parties
                .iter()
                .find(|p| p.id == target_party_id)
                .ok_or_else(|| "Partido objetivo no encontrado".to_string())?;
            (p.name.clone(), p.ideology, p.in_coalition, self.relation_between(&player_id, target_party_id))
        };
        let affinity = self.lua.ideology_affinity(&player_ideo, &target_ideo);

        // Si ya existe coalición, la negociación refuerza la confianza mutua.
        if already_in {
            self.adjust_party_relation(&player_id, target_party_id, 0.08);
            let new_rel = self.relation_between(&player_id, target_party_id);
            return Ok(format!(
                "Alianza reforzada con {} ({} · {:.0}%).",
                target_name,
                relation_tier(new_rel),
                new_rel * 100.0
            ));
        }

        // Rivales ideológicos fuertes rechazan pactos o exigen fuerte inversión diplomática.
        if prev_rel <= -0.45 && affinity < 0.40 {
            let cost = 150_000.0;
            let player_funds = self
                .state
                .parties
                .iter()
                .find(|p| p.id == player_id)
                .map(|p| p.funds)
                .unwrap_or(0.0);
            if player_funds < cost {
                return Ok(format!(
                    "{} rechaza negociar: rivalidad ideológica ({} · {:.0}%). Se requieren $150k para abrir diálogo.",
                    target_name,
                    relation_tier(prev_rel),
                    prev_rel * 100.0
                ));
            }
            if let Some(pl) = self.state.parties.iter_mut().find(|p| p.id == player_id) {
                pl.funds -= cost;
            }
            self.adjust_party_relation(&player_id, target_party_id, 0.07);
            let new_rel = self.relation_between(&player_id, target_party_id);
            return Ok(format!(
                "{} acepta una tregua temporal (-$150k). Relación actual: {} ({:.0}%).",
                target_name,
                relation_tier(new_rel),
                new_rel * 100.0
            ));
        }

        // Ganancia proporcional a la afinidad ideológica entre ambos partidos.
        let gain = 0.05 + affinity * 0.17;
        self.adjust_party_relation(&player_id, target_party_id, gain);
        let new_rel = self.relation_between(&player_id, target_party_id);
        let tier = relation_tier(new_rel);

        if (affinity >= 0.48 && new_rel >= 0.28) || new_rel >= 0.55 {
            if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == target_party_id) {
                p.in_coalition = true;
            }
            let msg = format!(
                "{} se une a tu coalición ({} · relación {:.0}%).",
                target_name,
                tier,
                new_rel * 100.0
            );
            self.push_news("Coalición", msg.clone(), "Mayor respaldo proyectado en votaciones del Congreso.".to_string());
            Ok(msg)
        } else {
            Ok(format!(
                "Diálogo con {}: {} (afinidad {:.0}%, relación {:.0}%).",
                target_name,
                tier,
                affinity * 100.0,
                new_rel * 100.0
            ))
        }
    }

    /// Presenta un nuevo proyecto de ley o reforma de una ley en vigor al parlamento.
    pub fn submit_bill(
        &mut self,
        base_law_id: Option<String>,
        title: &str,
        category: &str,
        summary: &str,
        clauses: Vec<LawClause>,
        supermajority_required: bool,
    ) -> Result<ActiveBill, String> {
        if title.trim().len() < 4 {
            return Err("El título del proyecto debe tener al menos 4 caracteres.".to_string());
        }
        let eval = self.lua.evaluate_law(category, &clauses);
        let player_id = self.state.player_party_id.clone();

        let mut bill = ActiveBill {
            id: format!("BILL_{}", alloc_id(&mut self.state.next_id)),
            base_law_id,
            title: title.trim().to_string(),
            category: category.to_string(),
            summary: summary.trim().to_string(),
            proposer_party_id: player_id,
            stage: BillStage::Committee,
            days_in_stage: 0,
            supermajority_required,
            ideology: eval.ideology,
            clauses,
            fiscal_impact_gdp_pct: eval.fiscal_impact_gdp_pct,
            approval_impact: eval.approval_impact,
            growth_impact: eval.growth_impact,
            equality_impact: eval.equality_impact,
            env_impact: eval.env_impact,
            projected_yes_pct: 50.0,
            votes_yes: 0,
            votes_no: 0,
            votes_abstain: 0,
            chamber_target: self.state.country.lower_house_name.clone(),
            legislator_votes: Vec::new(),
            last_resolution_note: "Ingresado en mesa de comisiones parlamentarias.".to_string(),
        };
        bill.projected_yes_pct = self.estimate_bill_support(&bill);
        let proposer = bill.proposer_party_id.clone();
        let bill_ideo = bill.ideology;
        self.state.active_bills.push(bill.clone());
        // Presentar un proyecto alinea o tensa las relaciones según afinidad ideológica.
        self.shift_relations_by_ideology_event(&proposer, &bill_ideo, 0.06);
        self.push_news(
            "Parlamento",
            format!("Nuevo proyecto ingresado: {}", bill.title),
            format!("Apoyo proyectado inicial: {:.0}%.", bill.projected_yes_pct),
        );
        Ok(bill)
    }

    /// Adelanta inmediatamente la etapa de un proyecto para pruebas o sesiones extraordinarias.
    pub fn force_advance_bill(&mut self, bill_id: &str) -> Result<ActiveBill, String> {
        let idx = self
            .state
            .active_bills
            .iter()
            .position(|b| b.id == bill_id)
            .ok_or_else(|| "Proyecto de ley no encontrado".to_string())?;
        self.advance_bill_at(idx, true);
        if let Some(b) = self.state.active_bills.iter().find(|b| b.id == bill_id) {
            Ok(b.clone())
        } else if let Some(b) = self.state.past_bills.iter().rev().find(|b| b.id == bill_id) {
            Ok(b.clone())
        } else {
            Err("No se pudo recuperar el estado del proyecto".to_string())
        }
    }

    /// Permite que el presidente (o el jugador si controla la presidencia) firme o vete una ley.
    pub fn presidential_decision(&mut self, bill_id: &str, sign: bool) -> Result<String, String> {
        let idx = self
            .state
            .active_bills
            .iter()
            .position(|b| b.id == bill_id && b.stage == BillStage::PresidentialDesk)
            .ok_or_else(|| "Ese proyecto no está en despacho presidencial.".to_string())?;
        let mut bill = self.state.active_bills.remove(idx);
        if sign {
            bill.stage = BillStage::Enacted;
            bill.last_resolution_note = "Promulgada y publicada en el diario oficial.".to_string();
            self.enact_bill(&bill);
            self.state.president.laws_signed += 1;
            self.state.past_bills.push(bill.clone());
            Ok(format!("Ley promulgada: {}", bill.title))
        } else {
            bill.stage = BillStage::Vetoed;
            bill.last_resolution_note = "Vetada por el Poder Ejecutivo.".to_string();
            self.state.president.vetoes_issued += 1;
            let pres_party = self.state.president.leader.party_id.clone();
            let prop_party = bill.proposer_party_id.clone();
            self.adjust_party_relation(&pres_party, &prop_party, -0.22);
            self.state.past_bills.push(bill.clone());
            self.push_news("Presidencia", format!("Veto presidencial: {}", bill.title), "El Ejecutivo devolvió la norma y deterioró la relación con el proponente.".to_string());
            Ok(format!("Ley vetada: {}", bill.title))
        }
    }

    fn advance_bills(&mut self) {
        let mut i = 0;
        while i < self.state.active_bills.len() {
            self.state.active_bills[i].days_in_stage += 1;
            let ready = match self.state.active_bills[i].stage {
                BillStage::Committee => self.state.active_bills[i].days_in_stage >= 6,
                BillStage::FloorDebate => self.state.active_bills[i].days_in_stage >= 5,
                BillStage::RollCallVote => self.state.active_bills[i].days_in_stage >= 2,
                BillStage::PresidentialDesk => self.state.active_bills[i].days_in_stage >= 4,
                _ => false,
            };
            if ready {
                let removed = self.advance_bill_at(i, false);
                if !removed {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
    }

    fn advance_bill_at(&mut self, idx: usize, auto_exec: bool) -> bool {
        let stage = self.state.active_bills[idx].stage;
        match stage {
            BillStage::Committee => {
                let b = &mut self.state.active_bills[idx];
                b.stage = BillStage::FloorDebate;
                b.days_in_stage = 0;
                b.last_resolution_note = "Dictamen emitido; pasa a debate en el pleno.".to_string();
                false
            }
            BillStage::FloorDebate => {
                let proj = self.estimate_bill_support(&self.state.active_bills[idx]);
                let b = &mut self.state.active_bills[idx];
                b.projected_yes_pct = proj;
                b.stage = BillStage::RollCallVote;
                b.days_in_stage = 0;
                b.last_resolution_note = "Debate cerrado; votación nominal abierta.".to_string();
                false
            }
            BillStage::RollCallVote => {
                let (yes, no, abs, roll_call) = self.run_parliament_roll_call(&self.state.active_bills[idx]);
                let ratio_needed = if self.state.active_bills[idx].supermajority_required {
                    self.state.country.supermajority_ratio
                } else {
                    0.5001
                };
                let valid = (yes + no).max(1) as f32;
                let approved = (yes as f32 / valid) >= ratio_needed;

                let mut bill = self.state.active_bills.remove(idx);
                bill.votes_yes = yes;
                bill.votes_no = no;
                bill.votes_abstain = abs;
                bill.legislator_votes = roll_call;

                if approved {
                    bill.stage = BillStage::PresidentialDesk;
                    bill.days_in_stage = 0;
                    bill.last_resolution_note = format!("Aprobada ({yes} sí / {no} no / {abs} abst). Enviada a Presidencia.");
                    self.push_news(
                        "Parlamento",
                        format!("Aprobada en pleno: {}", bill.title),
                        bill.last_resolution_note.clone(),
                    );
                    if auto_exec {
                        // Si el usuario fuerza avance y el presidente no es el jugador, resuelve de inmediato
                        if self.state.president.leader.party_id != self.state.player_party_id {
                            self.resolve_presidential_ai(&mut bill);
                            self.state.past_bills.push(bill);
                            return true;
                        }
                    }
                    self.state.active_bills.insert(idx, bill);
                    false
                } else {
                    bill.stage = BillStage::Rejected;
                    bill.last_resolution_note = format!("Rechazada en pleno ({yes} sí / {no} no / {abs} abst).");
                    self.push_news(
                        "Parlamento",
                        format!("Rechazada: {}", bill.title),
                        bill.last_resolution_note.clone(),
                    );
                    self.state.past_bills.push(bill);
                    true
                }
            }
            BillStage::PresidentialDesk => {
                let mut bill = self.state.active_bills.remove(idx);
                self.resolve_presidential_ai(&mut bill);
                self.state.past_bills.push(bill);
                true
            }
            _ => false,
        }
    }

    fn resolve_presidential_ai(&mut self, bill: &mut ActiveBill) {
        let pres_party_id = self.state.president.leader.party_id.clone();
        let pres_ideo = self.state.president.leader.ideology;
        let aff = self.lua.ideology_affinity(&pres_ideo, &bill.ideology);
        let rel = self.relation_between(&pres_party_id, &bill.proposer_party_id);
        let should_sign = bill.proposer_party_id == pres_party_id
            || (aff >= 0.42 && rel > -0.35)
            || rel >= 0.45
            || bill.approval_impact > 1.6;
        if should_sign {
            bill.stage = BillStage::Enacted;
            bill.last_resolution_note = "Promulgada por la Presidencia.".to_string();
            self.enact_bill(bill);
            self.state.president.laws_signed += 1;
        } else {
            bill.stage = BillStage::Vetoed;
            bill.last_resolution_note = "Vetada por objeción presidencial y choque político.".to_string();
            self.state.president.vetoes_issued += 1;
            self.adjust_party_relation(&pres_party_id, &bill.proposer_party_id, -0.18);
            self.push_news(
                "Presidencia",
                format!("El Ejecutivo veta '{}'", bill.title),
                "Requiere mayoría calificada o reforma para volver a votarse.".to_string(),
            );
        }
    }

    fn enact_bill(&mut self, bill: &ActiveBill) {
        self.state.indicators.fiscal_balance_pct = (self.state.indicators.fiscal_balance_pct + bill.fiscal_impact_gdp_pct).clamp(-15.0, 10.0);
        self.state.indicators.gdp_growth = (self.state.indicators.gdp_growth + bill.growth_impact).clamp(-8.0, 12.0);
        self.state.indicators.equality_index = (self.state.indicators.equality_index + bill.equality_impact).clamp(15.0, 95.0);
        self.state.indicators.environment_index = (self.state.indicators.environment_index + bill.env_impact).clamp(15.0, 95.0);
        self.state.president.approval_rating = (self.state.president.approval_rating + bill.approval_impact * 0.45).clamp(12.0, 90.0);
        self.apply_national_support_delta(&bill.proposer_party_id, bill.approval_impact * 0.32);
        // Promulgar una ley refuerza alianzas afines y tensiona seriamente a la oposición ideológica.
        self.shift_relations_by_ideology_event(&bill.proposer_party_id, &bill.ideology, 0.14);

        if let Some(base_id) = &bill.base_law_id {
            if let Some(existing) = self.state.laws.iter_mut().find(|l| l.id == *base_id) {
                existing.version += 1;
                existing.title = bill.title.clone();
                existing.summary = bill.summary.clone();
                existing.author_party_id = bill.proposer_party_id.clone();
                existing.ideology = bill.ideology;
                existing.fiscal_impact_gdp_pct = bill.fiscal_impact_gdp_pct;
                existing.approval_impact = bill.approval_impact;
                existing.growth_impact = bill.growth_impact;
                existing.equality_impact = bill.equality_impact;
                existing.env_impact = bill.env_impact;
                existing.clauses = bill.clauses.clone();
            }
        } else {
            self.state.laws.push(Law {
                id: format!("LAW_{}", alloc_id(&mut self.state.next_id)),
                title: bill.title.clone(),
                category: bill.category.clone(),
                summary: bill.summary.clone(),
                version: 1,
                enacted_year: self.state.start_year + (self.state.day / 365) as u32,
                author_party_id: bill.proposer_party_id.clone(),
                ideology: bill.ideology,
                fiscal_impact_gdp_pct: bill.fiscal_impact_gdp_pct,
                approval_impact: bill.approval_impact,
                growth_impact: bill.growth_impact,
                equality_impact: bill.equality_impact,
                env_impact: bill.env_impact,
                clauses: bill.clauses.clone(),
            });
        }
        self.push_news(
            "Ley en vigor",
            format!("Promulgada: {}", bill.title),
            format!("Fiscal {:+.2}% PIB | Crecimiento {:+.2}% | Aprobación {:+.1}%", bill.fiscal_impact_gdp_pct, bill.growth_impact, bill.approval_impact),
        );
    }

    fn estimate_bill_support(&self, bill: &ActiveBill) -> f32 {
        let total_seats = self.state.parties.iter().map(|p| p.lower_seats).sum::<u32>().max(1) as f32;
        let mut yes_seats = 0.0_f32;
        for p in &self.state.parties {
            let aff = self.lua.ideology_affinity(&p.ideology, &bill.ideology);
            let same = p.id == bill.proposer_party_id;
            let rel = self.relation_between(&p.id, &bill.proposer_party_id);
            let coal = p.in_coalition && bill.proposer_party_id == self.state.player_party_id;
            let (choice, _) = self.lua.decide_vote(
                aff,
                0.85,
                rel,
                same,
                coal,
                bill.approval_impact,
                self.state.president.next_election_day as i64 - self.state.day as i64,
                0.0,
            );
            if choice == "yes" {
                yes_seats += p.lower_seats as f32;
            } else if choice == "abstain" {
                yes_seats += (p.lower_seats as f32) * 0.25;
            }
        }
        ((yes_seats / total_seats) * 100.0).clamp(0.0, 100.0)
    }

    fn run_parliament_roll_call(&self, bill: &ActiveBill) -> (u32, u32, u32, Vec<LegislatorVote>) {
        let mut rng = DetRng::new(self.state.seed ^ self.state.day.wrapping_mul(17) ^ bill.title.len() as u64);
        let mut yes_total = 0u32;
        let mut no_total = 0u32;
        let mut abs_total = 0u32;
        let mut sample_votes = Vec::new();
        let days_left = self.state.president.next_election_day as i64 - self.state.day as i64;

        // Voto ponderado exacto según escaños reales, afinidad ideológica y relación con el proponente.
        for p in &self.state.parties {
            let party_aff = self.lua.ideology_affinity(&p.ideology, &bill.ideology);
            let same = p.id == bill.proposer_party_id;
            let rel = self.relation_between(&p.id, &bill.proposer_party_id);
            let coal = p.in_coalition && bill.proposer_party_id == self.state.player_party_id;
            for seat_idx in 0..p.lower_seats {
                let noise = rng.range_f32(-0.08, 0.08);
                let loyalty = rng.range_f32(0.55, 0.98);
                let (choice, reason) = self.lua.decide_vote(
                    party_aff,
                    loyalty,
                    rel,
                    same,
                    coal,
                    bill.approval_impact,
                    days_left,
                    noise,
                );
                match choice.as_str() {
                    "yes" => yes_total += 1,
                    "no" => no_total += 1,
                    _ => abs_total += 1,
                }
                if seat_idx < 3 {
                    let party_legs: Vec<&Politician> = self
                        .state
                        .legislators
                        .iter()
                        .filter(|l| l.party_id == p.id)
                        .collect();
                    if let Some(leg) = party_legs.get(seat_idx as usize % party_legs.len().max(1)) {
                        sample_votes.push(LegislatorVote {
                            politician_id: leg.id,
                            politician_name: leg.full_name.clone(),
                            party_id: p.id.clone(),
                            state_id: leg.state_id.clone(),
                            choice,
                            reason,
                        });
                    }
                }
            }
        }
        (yes_total, no_total, abs_total, sample_votes)
    }

    fn hold_national_election(&mut self) {
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
        recompute_national_support(&mut self.state.parties, &self.state.states);
        recompute_parliament_seats(&mut self.state);
        let ranked = ranked_national_results(&self.state.parties);
        self.state.president.last_election_results = ranked.iter().cloned().collect();

        if let Some((winner_id, winner_pct)) = ranked.first() {
            let needs_runoff = self.state.country.runoff_required && *winner_pct < 45.0 && ranked.len() >= 2;
            let final_winner_id = if needs_runoff {
                let second_id = &ranked[1].0;
                self.state.president.runoff_pending = false;
                self.state.president.runoff_candidates = vec![winner_id.clone(), second_id.clone()];
                // Simulación simplificada de segunda vuelta por afinidad ideológica de terceros
                let w1_ideo = self.state.parties.iter().find(|p| p.id == *winner_id).map(|p| p.ideology).unwrap_or(self.player_ideology());
                let w2_ideo = self.state.parties.iter().find(|p| p.id == *second_id).map(|p| p.ideology).unwrap_or(self.player_ideology());
                let mut v1 = 0.0_f32;
                let mut v2 = 0.0_f32;
                for p in &self.state.parties {
                    let s1 = self.lua.ideology_affinity(&p.ideology, &w1_ideo) * 0.65
                        + (self.relation_between(&p.id, winner_id) + 1.0) * 0.175;
                    let s2 = self.lua.ideology_affinity(&p.ideology, &w2_ideo) * 0.65
                        + (self.relation_between(&p.id, second_id) + 1.0) * 0.175;
                    if s1 >= s2 {
                        v1 += p.national_support;
                    } else {
                        v2 += p.national_support;
                    }
                }
                if v1 >= v2 { winner_id.clone() } else { second_id.clone() }
            } else {
                winner_id.clone()
            };

            if let Some(win_party) = self.state.parties.iter().find(|p| p.id == final_winner_id) {
                let win_leader = win_party.leader.clone();
                let win_support = win_party.national_support;
                let win_party_name = win_party.name.clone();
                let win_leader_name = win_leader.full_name.clone();
                let country_name = self.state.country.name.clone();
                let term_days = (self.state.country.presidential_term_years as u64) * 365;
                self.state.president.leader = win_leader;
                self.state.president.approval_rating = (win_support + 14.0).clamp(38.0, 74.0);
                self.state.president.term_start_day = self.state.day;
                self.state.president.term_end_day = self.state.day + term_days;
                self.state.president.next_election_day = self.state.day + term_days;
                self.push_news(
                    "Elecciones",
                    format!("{} gana la presidencia de {}", win_party_name, country_name),
                    format!("Asume {} con {:.1}% de respaldo nacional.", win_leader_name, winner_pct),
                );
            }
        }
    }

    fn apply_state_support_delta(&mut self, party_id: &str, state_id: &str, delta: f32) {
        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == party_id) {
            let entry = p.state_support.entry(state_id.to_string()).or_insert(5.0);
            *entry = (*entry + delta).clamp(0.5, 85.0);
        }
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
    }

    fn apply_national_support_delta(&mut self, party_id: &str, delta: f32) {
        let sids: Vec<String> = self.state.states.iter().map(|s| s.id.clone()).collect();
        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == party_id) {
            for sid in sids {
                let entry = p.state_support.entry(sid).or_insert(5.0);
                *entry = (*entry + delta).clamp(0.5, 85.0);
            }
        }
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
    }

    fn player_ideology(&self) -> IdeologyVector {
        self.state
            .parties
            .iter()
            .find(|p| p.id == self.state.player_party_id)
            .map(|p| p.ideology)
            .unwrap_or(IdeologyVector {
                economic: 0.0,
                social: 0.0,
                institutional: 0.0,
                environmental: 0.0,
                trade: 0.0,
            })
    }

    fn seed_initial_bill(&mut self) {
        if let Some(first_law) = self.state.laws.first().cloned() {
            let mut clauses = first_law.clauses.clone();
            if let Some(c) = clauses.first_mut() {
                c.value = (c.value + c.step).min(c.max_value);
            }
            let _ = self.submit_bill(
                Some(first_law.id),
                &format!("Reforma parcial: {}", first_law.title),
                &first_law.category,
                "Actualización presupuestaria y normativa abierta al debate del pleno.",
                clauses,
                false,
            );
            // Asigna la autoría inicial al oficialismo y recalcula proyección sin conflicto de borrow
            if let Some(mut bill) = self.state.active_bills.pop() {
                bill.proposer_party_id = self.state.president.leader.party_id.clone();
                bill.projected_yes_pct = self.estimate_bill_support(&bill);
                self.state.active_bills.push(bill);
            }
        }
    }

    fn push_news(&mut self, category: &str, headline: String, impact_summary: String) {
        let item = NewsItem {
            id: alloc_id(&mut self.state.next_id),
            day: self.state.day,
            date_label: format_date(self.state.start_year, self.state.day),
            category: category.to_string(),
            headline,
            impact_summary,
        };
        self.state.news.insert(0, item);
        if self.state.news.len() > 35 {
            self.state.news.truncate(35);
        }
    }

    pub fn summary(&self) -> SimulationSummary {
        let p = self
            .state
            .parties
            .iter()
            .find(|x| x.id == self.state.player_party_id)
            .unwrap_or(&self.state.parties[0]);
        SimulationSummary {
            country_id: self.state.country.id.clone(),
            country_name: self.state.country.name.clone(),
            date_label: format_date(self.state.start_year, self.state.day),
            day: self.state.day,
            paused: self.state.paused,
            speed_multiplier: self.state.speed_multiplier,
            player_party_id: p.id.clone(),
            player_party_name: p.name.clone(),
            player_party_color: p.color_hex.clone(),
            player_primary_ideology: p.primary_ideology.clone(),
            player_secondary_ideology: p.secondary_ideology.clone(),
            player_secretary_name: p
                .secretary
                .as_ref()
                .map(|s| s.full_name.clone())
                .unwrap_or_else(|| p.leader.full_name.clone()),
            player_support: p.national_support,
            player_lower_seats: p.lower_seats,
            player_upper_seats: p.upper_seats,
            player_funds: p.funds,
            president_name: self.state.president.leader.full_name.clone(),
            president_party_id: self.state.president.leader.party_id.clone(),
            president_approval: self.state.president.approval_rating,
            days_to_election: self.state.president.next_election_day as i64 - self.state.day as i64,
            active_bills_count: self.state.active_bills.len(),
            indicators: self.state.indicators.clone(),
            latest_news: self.state.news.first().cloned(),
        }
    }

    pub fn save_to_json(&self) -> Result<String, String> {
        serde_json::to_string(&self.state).map_err(|e| format!("Error al serializar partida: {e}"))
    }

    pub fn load_from_json(json: &str) -> Result<Self, String> {
        let state: GameState = serde_json::from_str(json)
            .map_err(|e| format!("Error al cargar partida guardada: {e}"))?;
        let lua = LuaRulesEngine::new()?;
        let missing_rels = state.parties.iter().any(|p| p.relations.is_empty());
        let mut sim = Self { state, lua, day_accumulator: 0.0 };
        if missing_rels {
            sim.recompute_all_party_relations(true);
        } else {
            sim.sync_player_relations();
        }
        Ok(sim)
    }

    pub fn reload_lua_dir(&self, dir: &str) -> Result<usize, String> {
        self.lua.reload_from_dir(Path::new(dir))
    }
}

fn alloc_id(next_id: &mut u64) -> u64 {
    let id = *next_id;
    *next_id += 1;
    id
}

pub fn format_date(start_year: u32, day: u64) -> String {
    let year = start_year + (day / 365) as u32;
    let doy = (day % 365) as usize;
    let month_idx = (doy / 30).min(11);
    let dom = (doy % 30) + 1;
    format!("{dom:02} {} {year}", MONTH_NAMES[month_idx])
}

fn initial_indicators(country_id: &str) -> CountryIndicators {
    match country_id {
        "MEX" => CountryIndicators {
            gdp_growth: 2.3,
            inflation: 4.1,
            unemployment: 2.9,
            fiscal_balance_pct: -3.2,
            equality_index: 54.0,
            environment_index: 52.0,
            institutional_trust: 46.0,
            security_index: 44.0,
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
        },
    }
}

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

fn normalize_secondary_ideology(primary_id: &str, secondary: Option<&str>) -> Option<String> {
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

fn build_custom_politician(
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

fn build_default_parties(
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

fn rebuild_legislators_sample(state: &mut GameState, rng: &mut DetRng) {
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

fn build_initial_laws(country_id: &str, parties: &[PoliticalParty], lua: &LuaRulesEngine) -> Vec<Law> {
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
            Law {
                id: format!("{country_id}_LAW_{code}"),
                title: title.to_string(),
                category: category.to_string(),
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
