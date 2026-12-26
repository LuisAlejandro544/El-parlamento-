//! Módulo principal del motor de simulación política en tiempo real de Pulso Cívico.
//!
//! Propósito y lógica:
//! - Coordina el estado global (`GameState`), el reloj político y la integración con Lua 5.5.1.
//! - Organiza la lógica en submódulos cohesivos:
//!   - `setup`: datos iniciales de países, partidos, legisladores y leyes.
//!   - `parties`: matriz de relaciones ideológicas, selección y fundación de partidos.
//!   - `campaigns`: IA territorial CPU, campañas, discursos, coaliciones y elecciones.
//!   - `legislation`: ciclo de vida completo de proyectos de ley y despacho presidencial.
//!   - `elections`: selección manual o automática de candidatos a diputados.
//!   - `persistence`: guardado y carga JSON de partidas.

mod campaigns;
pub mod custom_laws;
pub mod dialogues;
mod drafting;
mod elections;
pub mod law_catalog;
mod legislation;
mod parties;
mod persistence;
mod setup;
mod speeches;

use crate::electoral::{
    normalize_state_support, recompute_national_support, recompute_parliament_seats,
};
use crate::lua_bridge::LuaRulesEngine;
use crate::models::*;
use crate::name_gen::DetRng;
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

        let government_type = parsed["government_type"]
            .as_str()
            .unwrap_or("presidential_republic")
            .to_string();
        let chamber_layout = parsed["chamber_layout"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| default_chamber_layout(&government_type).to_string());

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
            normal_law_threshold: parsed["normal_law_threshold"]
                .as_str()
                .map(VotingThreshold::from_key)
                .unwrap_or(VotingThreshold::AbsoluteMajority),
            constitutional_law_threshold: parsed["constitutional_law_threshold"]
                .as_str()
                .map(VotingThreshold::from_key)
                .unwrap_or(VotingThreshold::TwoThirds),
            has_vice_president: parsed["has_vice_president"].as_bool().unwrap_or(true),
            government_type,
            chamber_layout,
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
        let parties = setup::build_default_parties(&meta.id, &states, &lua, &mut rng, &mut next_id);
        let player_party_id = parties
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| "P1".to_string());
        let laws = setup::build_initial_laws(&meta.id, &parties, &lua);
        let indicators = setup::initial_indicators(&meta.id);
        let term_days = (meta.presidential_term_years as u64) * 365;

        let president_party = &parties[0];
        let president = PresidentState {
            leader: president_party.leader.clone(),
            vice_president: None,
            approval_rating: rng.range_f32(47.0, 56.0),
            term_start_day: 0,
            term_end_day: term_days,
            next_election_day: 30,
            parliament_election_start_day: 0,
            presidential_election_day: 30,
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
            scheduled_speeches: Vec::new(),
            leader_personal_support: 50.0,
            parliament_dissolved: true,
            news: Vec::new(),
            deputy_slate: DeputyElectionSlate::default(),
            presidential_ticket: PresidentialTicket::default(),
            law_drafts: Vec::new(),
            committees: Vec::new(),
            active_discussion: None,
            next_id,
            lua_version: lua.version().to_string(),
            engine_version: "Pulso Cívico 0.2 (Rust 1.101 + RmlUi 6.2 + Lua 5.5.1)".to_string(),
        };

        normalize_state_support(&mut state.parties, &mut state.states);
        recompute_national_support(&mut state.parties, &state.states);
        for p in &mut state.parties {
            p.lower_seats = 0;
            p.upper_seats = 0;
            p.support_history = vec![p.national_support];
        }
        // Conserva cuadros del partido para la pantalla de configuración inicial;
        // las curules parlamentarias permanecen vacías hasta celebrarse las elecciones.
        setup::rebuild_legislators_sample(&mut state, &mut rng);

        let date_label = format_date(state.start_year, state.day);
        state.news.push(NewsItem {
            id: alloc_id(&mut state.next_id),
            day: 0,
            date_label,
            category: "Elecciones".to_string(),
            headline: format!("Parlamento disuelto en {}", state.country.name),
            impact_summary: "Las elecciones generales se celebran en 30 días. Agenda discursos en medios y elige tus candidatos.".to_string(),
        });

        let mut sim = Self { state, lua, day_accumulator: 0.0 };
        sim.recompute_all_party_relations(true);
        sim.ensure_deputy_election_pool(false);
        sim.ensure_presidential_ticket_pool();
        sim.ensure_committees();
        Ok(sim)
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

        // 3b. Ejecutar discursos agendados en medios de comunicación para hoy
        self.execute_due_speeches(day);

        // 3c. Avanzar redacción de leyes reales y abrir discusiones agendadas para hoy
        self.advance_drafts_one_day(day);

        // 4. IA de partidos CPU (campañas diversas, discursos en medios, diplomacia y leyes propias)
        if day % 5 == 0 {
            self.run_cpu_party_ai(day);
        }

        // 4b. Actualización mensual del balance presupuestario e indicadores derivados
        if day % 30 == 0 {
            let monthly_diff = (self.state.indicators.annual_revenue_b - self.state.indicators.annual_expense_b) / 12.0;
            self.state.indicators.national_budget_b += monthly_diff;
            self.state.indicators.recompute_derived();
        }

        // 5. Avanzar trámite de leyes solo si el parlamento está constituido
        if !self.state.parliament_dissolved {
            self.advance_bills();
        }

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

        // 7. Deriva suave de encuestas + recalcular escaños proyectados si no está disuelto
        if day % 3 == 0 {
            normalize_state_support(&mut self.state.parties, &mut self.state.states);
            recompute_national_support(&mut self.state.parties, &self.state.states);
            if !self.state.parliament_dissolved {
                recompute_parliament_seats(&mut self.state);
            }
        }

        // 7b. Día de inicio de elecciones parlamentarias: disuelve el Parlamento y abre candidatos.
        if day >= self.state.president.parliament_election_start_day
            && day < self.state.president.next_election_day
            && !self.state.parliament_dissolved
        {
            self.dissolve_parliament_for_election();
        }
        self.ensure_deputy_election_pool(true);
        self.ensure_presidential_ticket_pool();

        // 8. Jornadas de votación parlamentaria y presidencial programadas en el calendario.
        if day >= self.state.president.next_election_day {
            self.hold_parliamentary_election();
        }
        if day >= self.state.president.presidential_election_day {
            self.hold_presidential_election();
        }
    }

    pub(crate) fn apply_state_support_delta(&mut self, party_id: &str, state_id: &str, delta: f32) {
        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == party_id) {
            let entry = p.state_support.entry(state_id.to_string()).or_insert(5.0);
            *entry = (*entry + delta).clamp(0.5, 85.0);
        }
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
    }

    pub(crate) fn apply_national_support_delta(&mut self, party_id: &str, delta: f32) {
        let sids: Vec<String> = self.state.states.iter().map(|s| s.id.clone()).collect();
        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == party_id) {
            for sid in sids {
                let entry = p.state_support.entry(sid).or_insert(5.0);
                *entry = (*entry + delta).clamp(0.5, 85.0);
            }
        }
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
    }

    pub(crate) fn player_ideology(&self) -> IdeologyVector {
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

    pub(crate) fn push_news(&mut self, category: &str, headline: String, impact_summary: String) {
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
            vice_president_name: self
                .state
                .president
                .vice_president
                .as_ref()
                .map(|v| v.full_name.clone())
                .unwrap_or_default(),
            president_party_id: self.state.president.leader.party_id.clone(),
            president_approval: self.state.president.approval_rating,
            days_to_election: self.state.president.next_election_day as i64 - self.state.day as i64,
            parliament_election_start_day: self.state.president.parliament_election_start_day,
            presidential_election_day: self.state.president.presidential_election_day,
            parliament_dissolved: self.state.parliament_dissolved,
            leader_personal_support: self.state.leader_personal_support,
            pending_speeches_count: self
                .state
                .scheduled_speeches
                .iter()
                .filter(|s| !s.completed)
                .count(),
            active_bills_count: self.state.active_bills.len(),
            drafting_count: self
                .state
                .law_drafts
                .iter()
                .filter(|d| d.status == LawDraftStatus::Drafting)
                .count(),
            ready_drafts_count: self
                .state
                .law_drafts
                .iter()
                .filter(|d| d.status == LawDraftStatus::Ready || d.status == LawDraftStatus::Postponed)
                .count(),
            discussion_active: self.state.active_discussion.is_some(),
            indicators: self.state.indicators.clone(),
            latest_news: self.state.news.first().cloned(),
        }
    }

    pub fn reload_lua_dir(&self, dir: &str) -> Result<usize, String> {
        self.lua.reload_from_dir(Path::new(dir))
    }
}

pub(crate) fn alloc_id(next_id: &mut u64) -> u64 {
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
